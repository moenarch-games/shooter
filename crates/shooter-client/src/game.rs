//! Where the client's match comes from: offline practice runs the deathmatch in-process
//! (`shooter-sim`, the local player in slot 0 against bots), online play (native and in the
//! browser) follows a game-server host and predicts the local fighter. Both hand the frame the
//! same [`Snapshot`] of the match, so drawing and the HUD do not care which it is. Practice
//! plays the map it is given; online, the host's snapshots name the map.

use crate::interpolation::Interpolation;
use crate::robots::Frames;
use crate::scene::METRES_PER_UNIT;
use render_engine::glam::Vec3;
use shooter_sim::handling::Handling;
use shooter_sim::physics::World;
use shooter_sim::session::{Fighter, LOCAL_PLAYER};
use shooter_sim::{Assembly, Event, Intent, MapId, Mode, Rules, Session, Snapshot, StepReport};

/// The practice match's bot seed.
pub const PRACTICE_SEED: u64 = 1;

/// Exercise the first bot and physics step in the worker's private memory. Browsers
/// that share compiled functions across instances can reuse them when play starts.
/// Only the worker runs this throwaway two-fighter match.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(js_name = preparePractice)]
pub fn prepare_practice() -> Result<(), String> {
    let mut game = Game::bot_match(MapId::Greybox, 2, Handling::default(), Mode::Deathmatch);
    game.tick(Intent::default())?;
    // The lone bot scans on a later tick. Exercise the camera overlap query
    // here so the first fight need not compile it on the page.
    if let Game::Practice { session, .. } = game
        && let [player, bot] = session.fighters.as_slice()
    {
        std::hint::black_box(shooter_sim::aim::at(
            Some(&session.world),
            bot.eye(),
            player.eye(),
        ));
    }
    Ok(())
}

/// What one local tick produced.
pub struct Tick {
    pub report: StepReport,
    /// The match's events to show and sound since the last tick.
    pub events: Vec<Event>,
}

pub enum Game {
    Practice {
        session: Box<Session>,
        snapshot: Box<Snapshot>,
        others: Interpolation,
    },
    Online(Box<online::Online>),
}

impl Game {
    /// Offline practice against bots on `map`.
    ///
    /// # Panics
    ///
    /// If the map's arena does not build.
    #[must_use]
    pub fn practice(map: MapId) -> Self {
        Self::practice_in(map, Mode::Deathmatch)
    }

    /// [`Game::practice`] played as `mode` (shooter#59: `--mode`, `?mode=`).
    ///
    /// # Panics
    ///
    /// If the map's arena does not build.
    #[must_use]
    pub fn practice_in(map: MapId, mode: Mode) -> Self {
        Self::with_rules(map, Rules::practice(PRACTICE_SEED).in_mode(mode))
    }

    /// An in-process deathmatch on `map` with `fighters` slots, the local player in slot 0 and
    /// bots in the rest (the main menu's Play Online and Practice, [`crate::menu`]): the
    /// practice rules with that slot count, bounded by the map's spawn points.
    ///
    /// # Panics
    ///
    /// If the map's arena does not build.
    #[must_use]
    pub fn bot_match(map: MapId, fighters: u8, handling: Handling, mode: Mode) -> Self {
        Self::with_rules(
            map,
            Rules {
                slots: fighters.clamp(1, map.max_slots()),
                handling,
                mode,
                ..Rules::practice(PRACTICE_SEED)
            },
        )
    }

    fn with_rules(map: MapId, rules: Rules) -> Self {
        let session = Session::on_map(map, rules).expect("a catalogued map builds");
        let snapshot = session.snapshot();
        Self::Practice {
            session: Box::new(session),
            snapshot: Box::new(snapshot),
            // Drawn between the last two ticks; shots see the match as it is.
            others: Interpolation::new(1.0),
        }
    }

    /// An empty practice match on `map`, no bots: a staged scene's ([`Game::stage`], the
    /// profile run's `cover` and `swing` scenes, shooter#102, #104).
    ///
    /// # Panics
    ///
    /// If the map's arena does not build.
    #[must_use]
    pub fn staged(map: MapId) -> Self {
        Self::with_rules(
            map,
            Rules {
                bots: false,
                ..Rules::practice(PRACTICE_SEED)
            },
        )
    }

    /// How many slots the match has, once known (online: the host's snapshots).
    #[must_use]
    pub fn slots(&self) -> Option<usize> {
        Some(self.snapshot()?.fighters.len())
    }

    /// Whether the match runs in this process (practice and the menu's bot matches), not on a
    /// host.
    #[must_use]
    pub const fn in_process(&self) -> bool {
        matches!(self, Self::Practice { .. })
    }

    /// The match's handling (shooter#223), once known (online: the host's snapshots).
    #[must_use]
    pub fn handling(&self) -> Option<Handling> {
        match self {
            Self::Practice { session, .. } => Some(session.rules.handling),
            Self::Online(_) => self.snapshot().map(|snapshot| snapshot.handling),
        }
    }

    /// Plays `handling` from the next tick, for everyone in the match: the handling panel's
    /// live tuning ([`crate::tuning`]). Only a match in this process takes it; a hosted one is
    /// the host's.
    pub fn set_handling(&mut self, handling: Handling) -> bool {
        match self {
            Self::Practice { session, .. } => {
                session.rules.handling = handling.clamped();
                true
            }
            Self::Online(_) => false,
        }
    }

    /// Plays as `build` (a named loadout, `shooter_sim::robot::LOADOUTS`) from the start, called
    /// before the first tick ([`Game::configure`] before the robot has played).
    #[must_use]
    pub fn with_loadout(mut self, build: Assembly) -> Self {
        self.configure(build);
        self
    }

    /// Asks for the local robot to be `build` (a validated build, the builder's Ready): in
    /// practice the in-process session applies it, online it rides along with the inputs to the
    /// host. Either way the session's one rule decides when ([`Session::configure`]): at the
    /// next spawn, or at once before the robot has played.
    pub fn configure(&mut self, build: Assembly) {
        match self {
            Self::Practice {
                session, snapshot, ..
            } => {
                session.configure(LOCAL_PLAYER, build);
                **snapshot = session.snapshot();
            }
            Self::Online(online) => online.request_build(build),
        }
    }

    /// The build the local robot comes back as, as the match (the host, online) last said.
    #[must_use]
    pub fn configured(&self) -> Option<Assembly> {
        let slot = self.local_slot()?;
        Some(self.snapshot()?.slot(slot)?.configured)
    }

    /// One local tick holding `intent`.
    pub fn tick(&mut self, intent: Intent) -> Result<Tick, String> {
        self.tick_traced(intent, None)
    }

    pub(crate) fn tick_traced(
        &mut self,
        intent: Intent,
        trace: Option<&mut crate::trace::Trace>,
    ) -> Result<Tick, String> {
        match self {
            Self::Practice {
                session,
                snapshot,
                others,
            } => {
                let report = match trace {
                    Some(trace) => {
                        session.tick_observed(intent, &mut |point| trace.boundary(point))
                    }
                    None => session.tick(intent),
                }
                .map_err(|error| error.to_string())?;
                **snapshot = session.snapshot();
                others.push(snapshot);
                others.advance();
                Ok(Tick {
                    report,
                    events: session.events.clone(),
                })
            }
            Self::Online(online) => online.tick(intent),
        }
    }

    /// Practice only: stands the local fighter's robot at `feet` (units) facing `yaw`, as a
    /// staged scene places it (the profile run's `cover`, `swing` and `salvage` scenes, shooter#102,
    /// #104, #184), with the `salvage` scene's items laid in the match and, `lame` (the `hop`
    /// walk, shooter#58), its first leg shot off.
    /// Online it is the host's to place: nothing happens.
    ///
    /// # Errors
    ///
    /// If the physics world refuses the robot there.
    pub fn stage(
        &mut self,
        feet: [f32; 3],
        yaw: u16,
        salvage: &[shooter_sim::salvage::Salvage],
        lame: bool,
        build: Option<Assembly>,
    ) -> Result<(), String> {
        if let Self::Practice {
            session, snapshot, ..
        } = self
        {
            // The scene's own build, placed as a script places it, its tanks full.
            if let Some(build) = build {
                session
                    .rebuild(0, build)
                    .map_err(|error| error.to_string())?;
                let fighter = &mut session.fighters[0];
                let pool = fighter.pool();
                (fighter.energy, fighter.fuel) = (pool.capacity, pool.fuel);
            }
            session.fighters[0].intent.yaw = yaw;
            session.stand(0, feet).map_err(|error| error.to_string())?;
            if lame {
                let fighter = &mut session.fighters[0];
                let build = fighter.build;
                if let Some(leg) = build
                    .parts()
                    .iter()
                    .position(|part| part.kind == shooter_sim::robot::parts::LEG.id)
                {
                    fighter.parts.hurt(&build, leg, 10_000);
                }
            }
            // The salvage scene's items (shooter#184).
            if !salvage.is_empty() {
                session.salvage = salvage.to_vec();
            }
            session.next_salvage = session
                .next_salvage
                .max(salvage.iter().map(|item| item.id + 1).max().unwrap_or(0));
            **snapshot = session.snapshot();
        }
        Ok(())
    }

    /// The map the match is played on, once it is known (online: from the first snapshot).
    #[must_use]
    pub fn map(&self) -> Option<MapId> {
        match self {
            Self::Practice { session, .. } => session.map,
            Self::Online(online) => online.map(),
        }
    }

    /// The arena's lifts and belts as the local fighter meets them (predicted online), once the
    /// map is known.
    #[must_use]
    pub fn machinery(&self) -> Option<&shooter_sim::machinery::Machinery> {
        match self {
            Self::Practice { session, .. } => Some(&session.arena.machinery),
            Self::Online(online) => online.machinery(),
        }
    }

    /// The latest view of the match, once there is one.
    #[must_use]
    pub fn snapshot(&self) -> Option<&Snapshot> {
        match self {
            Self::Practice { snapshot, .. } => Some(snapshot),
            Self::Online(online) => online.snapshot(),
        }
    }

    /// Where another fighter is drawn `blend` (0..1) of a tick after the last local tick (units),
    /// `None` while it is dead there.
    #[must_use]
    pub fn other_center(&self, slot: u8, blend: f32) -> Option<[f32; 3]> {
        match self {
            Self::Practice { others, .. } => others.center(slot, blend),
            Self::Online(online) => online.other_center(slot, blend),
        }
    }

    /// Where `slot`'s mechanical robot's bodies are drawn `blend` (0..1) of a tick after the
    /// drawing clock (between the snapshots around it), while it is alive there.
    #[must_use]
    pub fn other_frames(&self, slot: u8, blend: f32) -> Option<Frames> {
        match self {
            Self::Practice { others, .. } => others.frames(slot, blend),
            Self::Online(online) => online.other_frames(slot, blend),
        }
    }

    pub(crate) fn local_session(&self) -> Option<&Session> {
        match self {
            Self::Practice { session, .. } => Some(session),
            Self::Online(online) => online.live(),
        }
    }

    /// Where the local fighter's mechanical robot's bodies are now (predicted online), while it
    /// is alive.
    #[must_use]
    pub fn local_frames(&self) -> Option<Frames> {
        let session = self.local_session()?;
        let fighter = session.local();
        if !fighter.alive() {
            return None;
        }
        let center = Vec3::from(fighter.center()) * METRES_PER_UNIT;
        Frames::of_robot(&session.mechanics, fighter.slot, center)
    }

    /// The physics world of the match's map, once it is known: the practice match's own, or
    /// online the 's. The camera keeps clear of its arena and the reticle traces it.
    #[must_use]
    pub fn world(&self) -> Option<&World> {
        match self {
            Self::Practice { session, .. } => Some(&session.world),
            Self::Online(online) => online.world(),
        }
    }

    /// The local player's slot.
    #[must_use]
    pub fn local_slot(&self) -> Option<u8> {
        let id = match self {
            Self::Practice { .. } => LOCAL_PLAYER,
            Self::Online(online) => online.player_id()?,
        };
        Some(self.snapshot()?.of_player(id)?.slot)
    }

    /// The local fighter's centre (units), predicted online, while it is alive.
    #[must_use]
    pub fn local_center(&self) -> Option<[f32; 3]> {
        match self {
            Self::Practice { session, .. } => {
                session.local().alive().then(|| session.local().center())
            }
            Self::Online(online) => online.local_center(),
        }
    }

    /// The local fighter as it stands now (predicted online, while it is alive) and the tick it
    /// stands at: the weapon it holds and when that may fire, its energy, its build and parts.
    /// The weapon HUD and the weapon cycle read it.
    #[must_use]
    pub fn local_fighter(&self) -> Option<(&Fighter, u32)> {
        let session = self.local_session()?;
        let fighter = session.local();
        fighter.alive().then(|| (fighter, session.ticks()))
    }

    pub(crate) fn installing(&self) -> Option<shooter_sim::salvage::Salvage> {
        let session = match self {
            Self::Practice { session, .. } => &**session,
            Self::Online(online) => online.live()?,
        };
        session
            .salvage
            .iter()
            .copied()
            .find(|item| item.install.is_some_and(|i| i.slot == session.local().slot))
    }

    /// Carried parts first, then available floor items in reach.
    pub(crate) fn nearby_parts(&self) -> Vec<shooter_sim::salvage::Salvage> {
        let session = match self {
            Self::Practice { session, .. } => Some(&**session),
            Self::Online(online) => online.live(),
        };
        let Some(session) = session else {
            return Vec::new();
        };
        #[allow(clippy::cast_possible_truncation)]
        let [x, y, z] = session.local().feet().map(|v| v.round() as i32);
        let feet = shooter_sim::physics::Vec3i::new(x, y, z);
        let mut items: Vec<_> = session
            .salvage
            .iter()
            .copied()
            .filter(|s| {
                s.carrier == Some(session.local().slot)
                    || (!session.retrieving(s.id) && s.reach(feet).is_some())
            })
            .collect();
        items.sort_by_key(|s| (s.reach(feet), s.bag_slot, s.id));
        items
    }

    /// Where the local fighter's grapple hook holds (units), predicted online, while it is set.
    #[must_use]
    pub fn local_hook(&self) -> Option<[f32; 3]> {
        match self {
            Self::Practice { session, .. } => session.local().hook.map(|hook| hook.anchor_units()),
            Self::Online(online) => online.hook(),
        }
    }

    /// A hosted match's session that ended (or never started): why, and whether the host had
    /// admitted the local fighter.
    #[must_use]
    pub fn ended(&self) -> Option<(&str, bool)> {
        match self {
            Self::Practice { .. } => None,
            Self::Online(online) => online.ended().map(|reason| (reason, online.admitted())),
        }
    }

    /// A line about the connection while there is something to say.
    #[must_use]
    pub fn status(&self) -> Option<&str> {
        match self {
            Self::Practice { .. } => None,
            Self::Online(online) => online.status(),
        }
    }
}

pub mod online {
    //! Following a hosted match: inputs go out once a tick, the local fighter is predicted by a
    //! one-fighter session of the map the host's snapshots name, and reconciled with every snapshot (reset to the
    //! server's state at the acknowledged input and the unacknowledged inputs replayed, when the
    //! prediction was off).

    use super::Tick;
    use crate::interpolation::{Interpolation, ONLINE_DELAY_TICKS};

    /// The host's `liquids` as the predictor (where the local fighter, host slot `me`, is slot
    /// zero and alone) has them: what the local robot poured or drips is its own, the rest is
    /// nobody's and passes through nothing.
    fn local_liquids(liquids: &shooter_sim::liquids::Pools, me: u8) -> shooter_sim::liquids::Pools {
        use shooter_sim::liquids::{NO_BODY, NOBODY};
        use shooter_sim::session::body_of;
        let credit = |by: u8| if by == me { 0 } else { NOBODY };
        let mut local = liquids.clone();
        for droplet in &mut local.droplets {
            droplet.by = credit(droplet.by);
            droplet.from = if droplet.from == body_of(me) {
                body_of(0)
            } else {
                NO_BODY
            };
        }
        for blob in &mut local.blobs {
            blob.by = credit(blob.by);
        }
        local
    }
    use crate::net::{Connection, NetEvent, Trust};
    use shooter_sim::damage::{Hitboxes, PartDamage};
    use shooter_sim::grapple::Hook;
    use shooter_sim::names;
    use shooter_sim::player::Motion;
    use shooter_sim::repair::Repair;
    use shooter_sim::scenery::PlaceableState;
    use shooter_sim::weapons::{Cooldowns, Instance};
    use shooter_sim::wire::encode_input;
    use shooter_sim::{
        Assembly, Event, Intent, MapId, Rules, Session, Snapshot, StepReport, Weapon,
    };
    use std::collections::VecDeque;

    /// A prediction further than this (units, any axis) from the server's state is corrected.
    const TOLERANCE_UNITS: f32 = 1.0;

    #[derive(Clone, Copy)]
    struct Pending {
        sequence: u32,
        intent: Intent,
        /// The predicted state after this input.
        position: [f32; 3],
        motion: Motion,
        hook: Option<Hook>,
        /// Its electricity and fuel (milli-units).
        energy: [u32; 2],
        /// The weapon it holds (the host may refuse a switch the prediction made).
        held: Instance,
        /// The tube each of its launchers fires next from (shooter#102).
        tubes: u32,
        /// Its field repair (the host may refuse an order, or pause it for a hit the
        /// prediction cannot see).
        repair: Option<Repair>,
        /// Its self-destruct countdown's ticks left (the host may refuse a press the prediction
        /// took, shooter#131).
        destruct: Option<u32>,
        /// What is left of its guns', blade's and grapple module's intervals (a shot, swing or
        /// hook the host refused or granted otherwise, shooter#163).
        cooldowns: Cooldowns,
    }

    pub struct Online {
        /// The host, until the first tick opens the connection to it (nobody joins while the
        /// person is still at the builder before the match, shooter#57).
        host: Option<(String, Trust)>,
        connection: Option<Connection>,
        /// The name picked for this match (sanitized as the host does).
        name: Option<String>,
        /// The loadout asked of the host, if any.
        build: Option<Assembly>,
        /// The arena's damaged placeables as the host last said (the predictor stands its arena
        /// so before every predicted tick).
        scenery: Vec<PlaceableState>,
        /// The local fighter's part damage as the host last said (the predictor keeps it).
        parts: PartDamage,
        player_id: Option<u32>,
        /// A one-fighter session on the host's map, from the first snapshot on.
        predictor: Option<Session>,
        predicting: bool,
        pending: VecDeque<Pending>,
        sequence: u32,
        latest: Option<Snapshot>,
        /// The other fighters as drawn, a little behind the newest snapshot.
        others: Interpolation,
        events: Vec<Event>,
        status: Option<String>,
        /// Why the session ended (or never started), once it has: it is not resumed.
        ended: Option<String>,
        /// Lost sessions resumed so far.
        resumed: u32,
    }

    /// The host's events without the local fighter's own shots (`Fired` and the `Beam`s right
    /// after it), which were shown and heard when predicted; blade swings stay (their strikes
    /// come from the host).
    fn without_own_shots(events: &[Event], local: Option<u8>) -> impl Iterator<Item = Event> {
        let mut skipping = false;
        events.iter().copied().filter(move |event| {
            let own = match *event {
                Event::Fired { slot, weapon, .. } => {
                    skipping = Some(slot) == local && weapon != Weapon::EnergyBlade;
                    return !skipping;
                }
                // The shot's beam (a shotgun's pellets fly on the host and land as its own
                // `Pellet` events, which stay).
                Event::Beam { .. } => return !skipping,
                _ => false,
            };
            skipping = false;
            !own
        })
    }

    impl Online {
        #[must_use]
        pub fn connect(url: String, certificate: Trust, name: Option<&str>) -> Self {
            let status = format!("connecting to {url}");
            Self {
                host: Some((url, certificate)),
                connection: None,
                name: name.and_then(names::sanitize),
                build: None,
                parts: PartDamage::default(),
                scenery: Vec::new(),
                player_id: None,
                predictor: None,
                predicting: false,
                pending: VecDeque::new(),
                sequence: 0,
                latest: None,
                others: Interpolation::new(ONLINE_DELAY_TICKS),
                events: Vec::new(),
                status: Some(status),
                ended: None,
                resumed: 0,
            }
        }

        /// Asks the host to bring the local fighter back as `build` (it rides along with the
        /// inputs until a snapshot shows it configured).
        pub const fn request_build(&mut self, build: Assembly) {
            self.build = Some(build);
        }

        /// The host's map, once a snapshot has named it.
        pub fn map(&self) -> Option<MapId> {
            self.predictor.as_ref()?.map
        }

        /// The predictor for the map `snapshot` names, made (or remade, if the map is another)
        /// on the first snapshot.
        fn follow_map(&mut self, snapshot: &Snapshot) -> Result<(), String> {
            let map = snapshot
                .map
                .ok_or("the host plays an arena outside the map catalog")?;
            if self.map() != Some(map) {
                self.predictor =
                    Some(Session::on_map(map, Rules::solo()).map_err(|error| error.to_string())?);
                self.predicting = false;
                self.pending.clear();
            }
            // It predicts with the host's handling (shooter#223).
            if let Some(predictor) = &mut self.predictor {
                predictor.rules.handling = snapshot.handling;
            }
            Ok(())
        }

        /// The predictor's world, once a snapshot has named the map.
        pub fn world(&self) -> Option<&shooter_sim::physics::World> {
            self.predictor.as_ref().map(|predictor| &predictor.world)
        }

        /// The predictor's lifts and belts, once a snapshot has named the map.
        pub fn machinery(&self) -> Option<&shooter_sim::machinery::Machinery> {
            self.predictor
                .as_ref()
                .map(|predictor| &predictor.arena.machinery)
        }

        /// The predictor while it predicts the local fighter.
        pub(super) fn live(&self) -> Option<&Session> {
            self.predictor.as_ref().filter(|_| self.predicting)
        }

        fn predictor_mut(&mut self) -> Result<&mut Session, String> {
            self.predictor
                .as_mut()
                .ok_or_else(|| "no snapshot has named the map yet".to_owned())
        }

        /// Drops the connection without closing it, as a network loss would (testing the
        /// reconnect).
        #[cfg(not(target_arch = "wasm32"))]
        #[doc(hidden)]
        pub fn sever(&self) {
            if let Some(connection) = &self.connection {
                connection.sever();
            }
        }

        pub fn other_center(&self, slot: u8, blend: f32) -> Option<[f32; 3]> {
            self.others.center(slot, blend)
        }

        pub fn other_frames(&self, slot: u8, blend: f32) -> Option<crate::robots::Frames> {
            self.others.frames(slot, blend)
        }

        fn local_slot(&self) -> Option<u8> {
            let id = self.player_id?;
            Some(self.latest.as_ref()?.of_player(id)?.slot)
        }

        /// The predicted tick's own shots, shown and heard at once, aimed again as the host
        /// aims them among the others where they are drawn ([`Session::predicted_shots`]): the
        /// muzzle flash from the tube that fired toward the target, a beam or flame stopped
        /// where the host's would be (the host's hit decides the damage). Blade swings are left
        /// to the host's events.
        fn predicted_shots(&self) -> Vec<Event> {
            let Some(local) = self.local_slot() else {
                return Vec::new();
            };
            let Some(predictor) = self.live() else {
                return Vec::new();
            };
            let others: Vec<Hitboxes> = self
                .latest
                .iter()
                .flat_map(|snapshot| &snapshot.fighters)
                .filter(|fighter| fighter.slot != local && fighter.alive)
                .filter_map(|fighter| {
                    let center = self.others.center(fighter.slot, 0.0)?;
                    Some(Hitboxes::place(
                        &fighter.build,
                        &fighter.parts,
                        center,
                        fighter.yaw,
                    ))
                })
                .collect();
            predictor.predicted_shots(local, &others)
        }

        /// Lost sessions resumed so far.
        pub const fn resumed(&self) -> u32 {
            self.resumed
        }

        pub const fn player_id(&self) -> Option<u32> {
            self.player_id
        }

        pub const fn snapshot(&self) -> Option<&Snapshot> {
            self.latest.as_ref()
        }

        pub fn status(&self) -> Option<&str> {
            self.status.as_deref()
        }

        /// Why the session ended (or never started), once it has.
        pub fn ended(&self) -> Option<&str> {
            self.ended.as_deref()
        }

        /// Whether the host admitted the local fighter (at some point).
        pub const fn admitted(&self) -> bool {
            self.player_id.is_some()
        }

        pub fn local_center(&self) -> Option<[f32; 3]> {
            self.live().map(|predictor| predictor.local().center())
        }

        fn predict(&mut self, intent: Intent) -> Result<StepReport, String> {
            let parts = self.parts;
            let scenery = self.scenery.clone();
            let predictor = self.predictor_mut()?;
            // Part damage is the host's alone: the predicted fighter keeps the host's last word.
            predictor.fighters[0].parts = parts;
            // So is the arena's destruction: what the prediction's shots did to it is dropped.
            predictor
                .adopt_scenery(&scenery)
                .map_err(|error| error.to_string())?;
            let before = predictor.local().build;
            let report = predictor.tick(intent).map_err(|error| error.to_string())?;
            if before != predictor.local().build {
                self.parts = predictor.local().parts;
            }
            Ok(report)
        }

        /// The predicted state: its centre, motion, hook, energy and fuel, the copy it holds and
        /// its launchers' next tubes.
        fn state(&self) -> ([f32; 3], Motion, Option<Hook>, [u32; 2], Instance, u32) {
            self.live().map_or(
                (
                    [0.0; 3],
                    Motion::default(),
                    None,
                    [0, 0],
                    Instance::default(),
                    0,
                ),
                |predictor| {
                    let local = predictor.local();
                    (
                        local.center(),
                        local.motion,
                        local.hook,
                        [local.energy, local.fuel],
                        local.arsenal.held,
                        local.arsenal.tubes,
                    )
                },
            )
        }
        /// The predicted field repair.
        fn repair(&self) -> Option<Repair> {
            self.live()?.local().repair
        }
        /// The predicted self-destruct countdown: the ticks left (shooter#131).
        fn destruct(&self) -> Option<u32> {
            let predictor = self.live()?;
            let at = predictor.local().destruct?;
            Some(at.saturating_sub(predictor.ticks()))
        }
        /// What is left of the predicted intervals (shooter#163).
        fn cooldowns(&self) -> Cooldowns {
            self.live().map_or_else(Cooldowns::default, |predictor| {
                predictor.local().arsenal.cooldowns(predictor.ticks())
            })
        }

        pub fn hook(&self) -> Option<[f32; 3]> {
            self.live()?.local().hook.map(|hook| hook.anchor_units())
        }

        fn reconcile(&mut self, snapshot: &Snapshot) -> Result<(), String> {
            // The arena's placeables stand as the host has them, whatever the prediction did.
            self.scenery.clone_from(&snapshot.scenery);
            if let Some(predictor) = self.predictor.as_mut() {
                predictor
                    .adopt_scenery(&self.scenery)
                    .map_err(|error| error.to_string())?;
                // Its lifts keep the host's time. While it predicts, that waits for the input
                // the snapshot answers.
                if !self.predicting {
                    predictor
                        .adopt_clock(snapshot.tick)
                        .map_err(|error| error.to_string())?;
                }
            }
            let Some(me) = self.player_id.and_then(|id| snapshot.of_player(id)) else {
                return Ok(());
            };
            if !me.alive {
                self.predicting = false;
                self.pending.clear();
                return Ok(());
            }
            // Predicted shots fire at the host's pace for this life's build (its weapon mods)
            // and module, and jumps leave as the host's do; the pads and the dropped modules are
            // as the host has them.
            // The energy pool is predicted like the body: reset to the host's charge with it. The
            // part damage is the host's: a lost weapon does not fire and a robot without
            // connected locomotion does not walk in the prediction either.
            self.parts = me.parts;
            if let Some(predictor) = self.predictor.as_mut() {
                predictor.fighters[0].build = me.build;
                predictor.fighters[0].parts = me.parts;
                predictor.fighters[0].carried = me.carried;
                for (pickup, host) in predictor.pickups.iter_mut().zip(&snapshot.pickups) {
                    pickup.ready_in = host.ready_in;
                }
                predictor.drops.clone_from(&snapshot.drops);
                // And the salvage lying about, with the next item's ID (shooter#184).
                // The predictor has just one fighter, at slot zero. Other installations
                // stay unavailable and are animated from the host snapshot.
                predictor.salvage = snapshot
                    .salvage
                    .iter()
                    .copied()
                    .filter_map(|mut item| {
                        if snapshot
                            .retrieving(item.id)
                            .is_some_and(|(slot, _)| slot != me.slot)
                        {
                            return None;
                        }
                        if let Some(slot) = &mut item.carrier {
                            if *slot != me.slot {
                                return None;
                            }
                            *slot = 0;
                        }
                        if let Some(i) = &mut item.install {
                            if i.slot != me.slot {
                                return None;
                            }
                            i.slot = 0;
                        }
                        Some(item)
                    })
                    .collect();
                predictor.next_salvage = snapshot.next_salvage;
                // And its rounds and the dropped ammunition (shooter#185).
                predictor.ammo_drops.clone_from(&snapshot.ammo_drops);
                // And the liquids, exactly, seen from slot zero: it slides on the host's slicks.
                predictor.liquids = local_liquids(&snapshot.liquids, me.slot);
            }
            let place = |predictor: &mut Session| {
                // The lifts where the host's stood, before the robot stands on one.
                predictor
                    .adopt_clock(snapshot.tick)
                    .map_err(|error| error.to_string())?;
                // Its robot resumes in the host's exact state (bodies, lost parts, gait clock).
                let robot = me
                    .robot
                    .as_ref()
                    .ok_or("the host sent a living robot without its state")?;
                predictor
                    .place(0, robot, me.motion, me.held, me.hook)
                    .map_err(|error| error.to_string())?;
                // Among the host's physical debris, exactly (shooter#75).
                predictor
                    .place_debris(&snapshot.debris)
                    .map_err(|error| error.to_string())?;
                predictor.fighters[0].energy = me.energy;
                predictor.fighters[0].fuel = me.fuel;
                predictor.fighters[0].ammo = me.ammo;
                predictor.fighters[0].soak = me.soak;
                predictor.fighters[0].burning = me.burning;
                predictor.fighters[0].repair = me.repair;
                predictor.fighters[0].arsenal.tubes = me.tubes;
                // The host's intervals before each gun copy, the blade and the grapple module
                // may fire, swing or hook again: the predictor's own clock runs ahead through
                // every correction (shooter#104, shooter#163).
                let tick = predictor.ticks();
                predictor.fighters[0].arsenal.resume(tick, &me.cooldowns);
                // And its self-destruct countdown (shooter#131).
                predictor.fighters[0].destruct = me.destruct_in.map(|left| tick + left);
                // And the station serving it, so the rounds come on the host's beat (shooter#129).
                predictor.fighters[0].resupply = me.resupply;
                // And how unsteady it is, so its shots stray as the host's do (shooter#133).
                predictor.fighters[0].unsteady = me.unsteady;
                Ok::<(), String>(())
            };
            if !self.predicting {
                place(self.predictor_mut()?)?;
                self.predicting = true;
                self.pending.clear();
                return Ok(());
            }
            while self
                .pending
                .front()
                .is_some_and(|pending| pending.sequence < me.ack)
            {
                self.pending.pop_front();
            }
            // The lifts stand as far ahead of the host as the inputs it has not answered yet.
            let unanswered = (self.pending.iter())
                .filter(|pending| pending.sequence > me.ack)
                .count();
            let clock = (snapshot.tick).wrapping_add(u32::try_from(unanswered).unwrap_or(0));
            let Some(acked) = self
                .pending
                .front()
                .copied()
                .filter(|pending| pending.sequence == me.ack)
            else {
                // The host went on without a new input: so did its lifts.
                return self
                    .predictor_mut()?
                    .adopt_clock(clock)
                    .map_err(|error| error.to_string());
            };
            self.pending.pop_front();
            let off = (0..3)
                .any(|axis| (acked.position[axis] - me.position[axis]).abs() > TOLERANCE_UNITS)
                || acked.motion != me.motion
                || acked.hook != me.hook
                || acked.energy != [me.energy, me.fuel]
                || acked.held != me.held
                || acked.tubes != me.tubes
                || acked.repair != me.repair
                || acked.destruct != me.destruct_in
                || acked.cooldowns != me.cooldowns;
            if off {
                place(self.predictor_mut()?)?;
                let replay: Vec<Pending> = self.pending.drain(..).collect();
                for mut pending in replay {
                    self.predict(pending.intent)?;
                    (
                        pending.position,
                        pending.motion,
                        pending.hook,
                        pending.energy,
                        pending.held,
                        pending.tubes,
                    ) = self.state();
                    pending.repair = self.repair();
                    pending.destruct = self.destruct();
                    pending.cooldowns = self.cooldowns();
                    self.pending.push_back(pending);
                }
            } else {
                self.predictor_mut()?
                    .adopt_clock(clock)
                    .map_err(|error| error.to_string())?;
            }
            Ok(())
        }

        pub fn tick(&mut self, intent: Intent) -> Result<Tick, String> {
            if let Some((url, certificate)) = self.host.take() {
                self.connection = Some(Connection::open(url, certificate));
            }
            let events = self
                .connection
                .as_ref()
                .map(Connection::poll)
                .unwrap_or_default();
            for event in events {
                match event {
                    NetEvent::Welcome { player_id } => {
                        if self.player_id.is_some() {
                            self.resumed += 1;
                        }
                        self.player_id = Some(player_id);
                        self.status = None;
                    }
                    NetEvent::Snapshot(snapshot) => {
                        if self
                            .latest
                            .as_ref()
                            .is_some_and(|latest| latest.tick >= snapshot.tick)
                        {
                            continue;
                        }
                        // Own shots are shown when predicted, so only while predicting.
                        let local = self
                            .player_id
                            .filter(|_| self.predicting)
                            .and_then(|id| snapshot.of_player(id))
                            .map(|me| me.slot);
                        self.events
                            .extend(without_own_shots(&snapshot.events, local));
                        self.follow_map(&snapshot)?;
                        self.reconcile(&snapshot)?;
                        self.others.push(&snapshot);
                        self.latest = Some(*snapshot);
                    }
                    NetEvent::Reconnecting(reason) => {
                        // Prediction resumes from the first snapshot after the welcome.
                        self.status = Some(format!("reconnecting ({reason})"));
                        self.predicting = false;
                        self.pending.clear();
                    }
                    NetEvent::Closed(reason) => {
                        self.ended = Some(reason.clone());
                        self.status = Some(format!("disconnected: {reason}"));
                        self.predicting = false;
                    }
                }
            }
            self.others.advance();
            let mut report = StepReport::default();
            if self.player_id.is_some() && self.status.is_none() {
                self.sequence += 1;
                let view_tick = self.others.view_tick().unwrap_or(0);
                // The name rides along until a snapshot shows it (inputs are unreliable).
                let shown = self.latest.as_ref().and_then(|latest| {
                    let me = latest.of_player(self.player_id?)?;
                    latest.name(me.slot)
                });
                let name = self.name.as_deref().filter(|name| shown != Some(*name));
                // So does the requested loadout, until a snapshot shows it configured.
                let configured = self
                    .latest
                    .as_ref()
                    .and_then(|latest| latest.of_player(self.player_id?).map(|me| me.configured));
                let build = self.build.filter(|build| configured != Some(*build));
                if let Some(connection) = &self.connection {
                    connection.send(
                        self.sequence,
                        &encode_input(intent, view_tick, name, build.as_ref()),
                    );
                }
                if self.predicting {
                    report = self.predict(intent)?;
                    let shots = self.predicted_shots();
                    self.events.extend(shots);
                    let (position, motion, hook, energy, held, tubes) = self.state();
                    self.pending.push_back(Pending {
                        sequence: self.sequence,
                        intent,
                        position,
                        motion,
                        hook,
                        energy,
                        held,
                        tubes,
                        repair: self.repair(),
                        destruct: self.destruct(),
                        cooldowns: self.cooldowns(),
                    });
                    while self.pending.len() > 120 {
                        self.pending.pop_front();
                    }
                }
            }
            Ok(Tick {
                report,
                events: std::mem::take(&mut self.events),
            })
        }
    }
}
