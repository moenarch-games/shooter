//! The shooter's deathmatch on game-server: [`DeathmatchHost`] is the `GameSimulation` game-server
//! runs for a match, on the map the host chose for it ([`MatchSpec`]). People join a slot (an open one, or a bot's in a match with bots), every command is one tick of
//! their controls ([`shooter_sim::wire::decode_input`], rejected whole when it carries an invalid
//! robot build), and every tick goes out to all clients as one shared snapshot
//! ([`shooter_sim::wire::encode_snapshot`]). [`replay`] records scripted
//! matches in game-server's replay format; [`promote`] turns them into foundation fixtures.
//! [`status`] serves the match list and [`private`] the private matches (shooter#157).

pub mod private;
pub mod promote;
pub mod replay;
pub mod status;

use game_server::{
    GameSimulation, HostError, MatchHost, MatchId, MatchIdError, MatchRuntime, PlayerId,
    SimulationError, SimulationSnapshot,
};
use shooter_sim::Mode;
use shooter_sim::balance::Balance;
use shooter_sim::handling::Handling;
use shooter_sim::session::{DEATHMATCH_SLOTS, Fighter, Phase};
use shooter_sim::wire::{decode_input, encode_snapshot};
use shooter_sim::{Input, MapId, Rules, Session, TICK_HZ, UnknownMap};
use std::sync::{Arc, Mutex, PoisonError};

/// The maps a rotating match ([`MatchSpec::rotates`]) plays, a round each, over and over: small,
/// medium and large ones in turn.
pub const ROTATION: [MapId; 8] = [
    MapId::AssemblyWorks,
    MapId::ProvingCell,
    MapId::Terminal,
    MapId::Drydock,
    MapId::Helix,
    MapId::Split,
    MapId::Foundry,
    MapId::Cargo,
];

/// The map after `map` in the [`ROTATION`] that is laid out for `people`; the one after it when
/// none is.
#[must_use]
pub fn next_map(map: MapId, people: usize) -> MapId {
    let at = ROTATION.iter().position(|&other| other == map);
    let first = at.map_or(0, |at| at + 1);
    let mut after = (0..ROTATION.len()).map(|step| ROTATION[(first + step) % ROTATION.len()]);
    after
        .clone()
        .find(|next| people <= usize::from(next.capacity().max))
        .or_else(|| after.next())
        .unwrap_or(map)
}

/// One hosted deathmatch.
#[derive(Debug)]
pub struct DeathmatchHost {
    session: Session,
    /// Every round is on another map ([`ROTATION`]).
    rotates: bool,
    /// Where the person hosting the match leaves its new balance (a private match's).
    dial: Dial,
}

/// Where a match's new balance waits for its next tick ([`DeathmatchHost::with_dial`]).
pub type Dial = Arc<Mutex<Option<Balance>>>;

/// FNV-1a: a match's bot seed from its ID, so a match ID always plays the same bots.
#[must_use]
pub fn seed_of(match_id: &str) -> u64 {
    match_id
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325, |hash: u64, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
}

impl DeathmatchHost {
    fn playing(session: Session) -> Self {
        Self {
            session,
            rotates: false,
            dial: Dial::default(),
        }
    }

    /// A deathmatch on `map` with `slots` slots, all bots, seeded `seed`.
    ///
    /// # Errors
    ///
    /// If `slots` is 0 or more than the map's [`MapId::max_slots`], or the arena does not build.
    pub fn new(map: MapId, slots: u8, seed: u64) -> Result<Self, SimulationError> {
        if slots == 0 || slots > map.max_slots() {
            return Err(SimulationError::new(format!(
                "{slots} slots on {map} (1 to {})",
                map.max_slots()
            )));
        }
        let rules = Rules {
            slots,
            ..Rules::deathmatch(seed)
        };
        Session::on_map(map, rules)
            .map(Self::playing)
            .map_err(failed)
    }

    /// This match played with `handling` (shooter#223): everyone in it shares it, and its
    /// snapshots carry it to the clients.
    #[must_use]
    pub fn with_handling(mut self, handling: Handling) -> Self {
        self.session.rules.handling = handling.clamped();
        self
    }

    /// This match played with `balance`, and with whatever `dial` is set to while it runs, from
    /// the tick after. Made after everything that makes the match anew ([`Self::with_mode`], ...).
    #[must_use]
    pub fn with_dial(mut self, balance: Balance, dial: Dial) -> Self {
        self.session.rules.balance = balance;
        self.dial = dial;
        self
    }

    /// This match played as `mode` (shooter#59): a control-point match on the same map, its
    /// slots at most two teams of six. Made before the first tick.
    ///
    /// # Errors
    ///
    /// If the arena does not build.
    pub fn with_mode(self, mode: Mode) -> Result<Self, SimulationError> {
        let session = &self.session;
        if session.rules.mode == mode {
            return Ok(self);
        }
        let rules = session.rules.in_mode(mode);
        let map = self.map();
        Session::on_map(map, rules)
            .map(Self::playing)
            .map_err(failed)
    }

    /// This match with `bots` in the slots no person holds, or with those slots open. Made before
    /// the first tick.
    ///
    /// # Errors
    ///
    /// If the arena does not build.
    pub fn with_bots(self, bots: bool) -> Result<Self, SimulationError> {
        let session = &self.session;
        if session.rules.bots == bots {
            return Ok(self);
        }
        let rules = Rules {
            bots,
            ..session.rules
        };
        let map = self.map();
        Session::on_map(map, rules)
            .map(Self::playing)
            .map_err(failed)
    }

    /// This match with its bots on the role presets ([`Rules::bot_presets`]), as the hosted
    /// matches have them; replays keep the reference build. Made before the first tick.
    ///
    /// # Errors
    ///
    /// If the arena does not build.
    pub fn with_bot_presets(self) -> Result<Self, SimulationError> {
        let map = self.map();
        Session::on_map(map, self.session.rules.with_bot_presets())
            .map(Self::playing)
            .map_err(failed)
    }

    /// This match on another map every round ([`ROTATION`]), from the one it is on.
    ///
    /// # Errors
    ///
    /// If one of them has fewer spawn points than the match has slots.
    pub fn with_rotation(mut self) -> Result<Self, SimulationError> {
        let slots = self.session.rules.slots;
        // This also builds every arena now, not while people play.
        if let Some(map) = ROTATION.into_iter().find(|map| slots > map.max_slots()) {
            return Err(SimulationError::new(format!("{slots} slots on {map}")));
        }
        self.rotates = true;
        Ok(self)
    }

    /// The map it is played on now.
    #[must_use]
    pub fn map(&self) -> MapId {
        self.session.map.unwrap_or(MapId::DEFAULT)
    }

    #[must_use]
    pub const fn session(&self) -> &Session {
        &self.session
    }
}

fn failed(error: impl std::fmt::Display) -> SimulationError {
    SimulationError::new(error.to_string())
}

impl GameSimulation for DeathmatchHost {
    fn tick_hz(&self) -> u16 {
        TICK_HZ
    }

    fn max_players(&self) -> usize {
        usize::from(self.session.rules.slots)
    }

    fn current_tick(&self) -> u64 {
        u64::from(self.session.ticks())
    }

    fn add_player(&mut self, player_id: PlayerId) -> Result<(), SimulationError> {
        match self.session.join(player_id).map_err(failed)? {
            Some(_) => Ok(()),
            None => Err(SimulationError::new("every slot is taken")),
        }
    }

    fn remove_player(&mut self, player_id: PlayerId) -> bool {
        self.try_remove_player(player_id).unwrap_or(false)
    }

    fn try_remove_player(&mut self, player_id: PlayerId) -> Result<bool, SimulationError> {
        self.session.leave(player_id).map_err(failed)
    }

    fn apply_command(
        &mut self,
        player_id: PlayerId,
        sequence: u32,
        payload: &[u8],
    ) -> Result<(), SimulationError> {
        let mut command = decode_input(payload).map_err(failed)?;
        // Instant auto-salvage is reserved for offline scripted scenarios.
        command.intent.salvage = false;
        let input = Input {
            sequence,
            intent: command.intent,
            view_tick: command.view_tick,
        };
        if let Some(name) = command.name {
            self.session.rename(player_id, &name);
        }
        if let Some(build) = command.build {
            self.session.configure(player_id, build);
        }
        if self.session.queue(player_id, input) {
            Ok(())
        } else {
            Err(SimulationError::new("the player holds no slot"))
        }
    }

    fn advance_tick(&mut self) -> Result<(), SimulationError> {
        if let Some(balance) = self
            .dial
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            self.session.rules.balance = balance;
        }
        // Chosen up to the end of the intermission, for the people there by then.
        if self.rotates && matches!(self.session.phase, Phase::Intermission { .. }) {
            let people = self.session.fighters.iter().filter_map(Fighter::human);
            self.session.play_next(next_map(self.map(), people.count()));
        }
        self.session.step().map(|_| ()).map_err(failed)
    }

    fn snapshot(&self) -> Result<SimulationSnapshot, SimulationError> {
        Ok(SimulationSnapshot::new(
            self.current_tick(),
            encode_snapshot(&self.session.snapshot()),
        ))
    }
}

/// One match a host serves: its route ID, its map and its slot count. Written `<id>` (on
/// [`MapId::DEFAULT`]), `<id>=<map>` or `<id>=rotation` (another map every round, [`ROTATION`]),
/// each followed by `:<slots>` (default
/// [`DEATHMATCH_SLOTS`]; [`build_host`] refuses more than the map's [`MapId::max_slots`]) and
/// then by `+bots` for bots in the slots nobody holds (else only people play in it).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MatchSpec {
    pub id: String,
    /// The first round's when it [`rotates`](Self::rotates).
    pub map: MapId,
    /// Every round is on another map.
    pub rotates: bool,
    pub slots: u8,
    /// Its handling (shooter#223): the simulation preset unless the host says otherwise
    /// (`SHOOTER_HANDLING`).
    pub handling: Handling,
    /// Its mode (shooter#59): deathmatch unless the host says otherwise (`SHOOTER_MODE`).
    pub mode: Mode,
    /// Bots fill the slots nobody holds; without them those slots stay open.
    pub bots: bool,
}

/// A match spec that does not parse.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SpecError {
    Map(UnknownMap),
    /// The text after `:` is not a slot count.
    Slots(String),
}

impl std::fmt::Display for SpecError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Map(error) => error.fmt(formatter),
            Self::Slots(text) => write!(formatter, "{text:?} is no slot count"),
        }
    }
}

impl std::error::Error for SpecError {}

impl std::str::FromStr for MatchSpec {
    type Err = SpecError;

    fn from_str(spec: &str) -> Result<Self, SpecError> {
        let (spec, bots) = match spec.trim().strip_suffix("+bots") {
            Some(spec) => (spec, true),
            None => (spec, false),
        };
        let (spec, slots) = match spec.rsplit_once(':') {
            Some((spec, slots)) => (
                spec,
                slots
                    .trim()
                    .parse()
                    .map_err(|_| SpecError::Slots(slots.trim().to_owned()))?,
            ),
            None => (spec, DEATHMATCH_SLOTS),
        };
        let (id, map, rotates) = match spec.split_once('=') {
            Some((id, map)) if map.trim() == "rotation" => (id.trim(), ROTATION[0], true),
            Some((id, map)) => (
                id.trim(),
                map.trim().parse().map_err(SpecError::Map)?,
                false,
            ),
            None => (spec.trim(), MapId::DEFAULT, false),
        };
        Ok(Self {
            id: id.to_owned(),
            map,
            rotates,
            slots,
            handling: Handling::SIMULATION,
            mode: Mode::Deathmatch,
            bots,
        })
    }
}

#[derive(Debug)]
pub enum BuildError {
    MatchId(MatchIdError),
    Host(HostError),
    Simulation(SimulationError),
}

impl std::fmt::Display for BuildError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MatchId(error) => error.fmt(formatter),
            Self::Host(error) => error.fmt(formatter),
            Self::Simulation(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for BuildError {}

/// A host serving one deathmatch per spec in `matches`, each on its map and seeded from its ID.
///
/// # Errors
///
/// If an ID is not a valid game-server match ID, repeats, or the arena does not build.
pub fn build_host(
    matches: &[MatchSpec],
    reconnect_grace_ticks: u64,
) -> Result<MatchHost<DeathmatchHost>, BuildError> {
    build_host_with_room(matches, 0, reconnect_grace_ticks)
}

/// [`build_host`] with room for `extra` more matches placed while it serves (private matches,
/// [`private::Rooms`]).
///
/// # Errors
///
/// As [`build_host`].
pub fn build_host_with_room(
    matches: &[MatchSpec],
    extra: usize,
    reconnect_grace_ticks: u64,
) -> Result<MatchHost<DeathmatchHost>, BuildError> {
    let mut host = MatchHost::new(matches.len() + extra).map_err(BuildError::Host)?;
    for spec in matches {
        let route = MatchId::new(spec.id.clone()).map_err(BuildError::MatchId)?;
        let simulation = DeathmatchHost::new(spec.map, spec.slots, seed_of(&spec.id))
            .map_err(BuildError::Simulation)?
            .with_handling(spec.handling)
            .with_mode(spec.mode)
            .and_then(|simulation| simulation.with_bots(spec.bots))
            .and_then(DeathmatchHost::with_bot_presets)
            .and_then(|simulation| {
                if spec.rotates {
                    simulation.with_rotation()
                } else {
                    Ok(simulation)
                }
            })
            .map_err(BuildError::Simulation)?;
        host.insert(route, MatchRuntime::new(simulation, reconnect_grace_ticks))
            .map_err(|failure| BuildError::Host(failure.into_parts().0))?;
    }
    Ok(host)
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_server::{RECONNECT_TOKEN_BYTES, ReconnectToken};
    use shooter_sim::wire::{decode_snapshot, encode_input};
    use shooter_sim::{Controller, Event, Intent};

    #[test]
    fn two_people_join_a_bot_match_and_move() {
        let mut runtime = MatchRuntime::new(
            DeathmatchHost::new(MapId::Greybox, DEATHMATCH_SLOTS, seed_of("dm")).unwrap(),
            300,
        );
        let first = runtime
            .admit(ReconnectToken([1; RECONNECT_TOKEN_BYTES]))
            .unwrap();
        let second = runtime
            .admit(ReconnectToken([2; RECONNECT_TOKEN_BYTES]))
            .unwrap();
        let forward = Intent {
            forward: 1,
            ..Intent::IDLE
        };
        for sequence in 1..=60 {
            let payload = encode_input(forward, 0, Some("Ripley"), None);
            runtime
                .submit_command(first.player_id, first.connection_epoch, sequence, &payload)
                .unwrap();
            runtime.advance_tick().unwrap();
        }
        let snapshot = decode_snapshot(&runtime.snapshot().unwrap().payload).unwrap();
        assert_eq!(snapshot.tick, 60);
        assert_eq!(snapshot.map, Some(MapId::Greybox));
        assert_eq!(snapshot.fighters.len(), usize::from(DEATHMATCH_SLOTS));
        let me = snapshot.of_player(first.player_id).unwrap();
        assert_eq!(me.ack, 60);
        assert_eq!(snapshot.name(me.slot), Some("Ripley"));
        let other = snapshot.of_player(second.player_id).unwrap();
        assert_eq!(snapshot.name(other.slot), None);
        let bots = snapshot
            .fighters
            .iter()
            .filter(|fighter| fighter.controller == Controller::Bot)
            .count();
        assert_eq!(bots, usize::from(DEATHMATCH_SLOTS) - 2);
        assert!(runtime.disconnect(first.player_id, first.connection_epoch));
    }

    /// A match without bots is only its people: nobody in it until someone joins, a slot open
    /// again once they leave, and as many people as it has slots.
    #[test]
    fn a_match_without_bots_is_only_its_people() {
        let mut host = DeathmatchHost::new(MapId::Greybox, 2, seed_of("dm"))
            .and_then(|host| host.with_bots(false))
            .and_then(DeathmatchHost::with_bot_presets)
            .unwrap();
        let fighters = |host: &DeathmatchHost| host.session().snapshot().fighters.len();
        let run = |host: &mut DeathmatchHost| {
            for _ in 0..30 {
                host.advance_tick().unwrap();
            }
        };
        run(&mut host);
        assert_eq!(fighters(&host), 0);
        host.add_player(7).unwrap();
        run(&mut host);
        assert_eq!(fighters(&host), 1);
        host.add_player(8).unwrap();
        assert!(host.add_player(9).is_err(), "both slots are people's");
        run(&mut host);
        assert_eq!(fighters(&host), 2);
        assert!(host.remove_player(7));
        run(&mut host);
        let snapshot = host.session().snapshot();
        assert!(snapshot.of_player(8).is_some() && snapshot.fighters.len() == 1);
    }

    /// Another map every round, with the people in it keeping their slot, name and build and the
    /// ticks going on.
    #[test]
    fn a_rotating_match_plays_every_map_in_turn() {
        let mut host = DeathmatchHost::new(ROTATION[0], 4, seed_of("dm"))
            .and_then(DeathmatchHost::with_bot_presets)
            .and_then(DeathmatchHost::with_rotation)
            .unwrap();
        host.session.rules.time_limit_ticks = 40;
        host.session.rules.intermission_ticks = 5;
        host.session.phase = Phase::Playing { ends_at: Some(40) };
        host.add_player(7).unwrap();
        let build = shooter_sim::robot::SKIRMISHER;
        let payload = encode_input(Intent::IDLE, 0, Some("Ripley"), Some(&build));
        host.apply_command(7, 1, &payload).unwrap();
        let slot = host.session.slot_of_player(7);
        let mut played = vec![host.map()];
        while played.len() <= ROTATION.len() {
            let tick = host.current_tick();
            assert!(tick < 1_000, "stuck on {}", host.map());
            host.advance_tick().unwrap();
            assert_eq!(host.current_tick(), tick + 1);
            if played.last() == Some(&host.map()) {
                continue;
            }
            played.push(host.map());
            let snapshot = decode_snapshot(&host.snapshot().unwrap().payload).unwrap();
            assert_eq!(snapshot.map, Some(host.map()));
            assert!(matches!(snapshot.phase, Phase::Playing { .. }));
            assert_eq!(snapshot.fighters.len(), 4);
            assert!(snapshot.fighters.iter().all(|fighter| fighter.alive));
            let me = snapshot.of_player(7).unwrap();
            assert_eq!((Some(me.slot), me.ack), (slot, 1));
            assert_eq!(me.build, build);
            assert_eq!(snapshot.name(me.slot), Some("Ripley"));
            // The clients turn to the way their robot faces on the new map.
            assert!(
                snapshot
                    .events
                    .iter()
                    .any(|event| matches!(event, Event::Spawned { slot, .. } if *slot == me.slot))
            );
            // The lifts and belts run on the match's ticks, as the clients expect.
            let machinery = &host.session.arena.machinery;
            assert!(
                machinery.is_empty() || u64::from(machinery.clock) == host.current_tick(),
                "{} at {}",
                machinery.clock,
                host.current_tick()
            );
        }
        assert_eq!(played[..ROTATION.len()], ROTATION);
        assert_eq!(played[ROTATION.len()], ROTATION[0]);
    }

    #[test]
    fn the_rotation_passes_over_maps_too_small_for_the_people_there() {
        assert_eq!(next_map(MapId::AssemblyWorks, 6), MapId::ProvingCell);
        assert_eq!(next_map(MapId::AssemblyWorks, 7), MapId::Terminal);
        assert_eq!(next_map(MapId::AssemblyWorks, 9), MapId::Drydock);
        assert_eq!(next_map(MapId::Drydock, 12), MapId::AssemblyWorks);
        assert_eq!(next_map(MapId::Cargo, 0), MapId::AssemblyWorks);
        assert!(build_host(&specs(&["arena=rotation"]), 120).is_ok());
        assert!(build_host(&specs(&["arena=rotation:20"]), 120).is_err());
    }

    fn specs(specs: &[&str]) -> Vec<MatchSpec> {
        specs.iter().map(|spec| spec.parse().unwrap()).collect()
    }

    #[test]
    fn a_host_serves_each_match_id() {
        let host = build_host(&specs(&["dm", "dm-2=greybox"]), 120).unwrap();
        assert_eq!(host.len(), 2);
        assert!(build_host(&specs(&["bad id!"]), 120).is_err());
        assert_ne!(seed_of("dm"), seed_of("dm-2"));
        let max = MapId::DEFAULT.max_slots();
        assert!(build_host(&specs(&["duel:2", &format!("big:{max}")]), 120).is_ok());
        assert!(build_host(&specs(&["none:0"]), 120).is_err());
        assert!(build_host(&specs(&[&format!("crowd:{}", max + 1)]), 120).is_err());
        let max = MapId::Greybox.max_slots();
        assert!(build_host(&specs(&[&format!("small=greybox:{max}")]), 120).is_ok());
        assert!(build_host(&specs(&[&format!("crowd=greybox:{}", max + 1)]), 120).is_err());
    }

    #[test]
    fn a_match_takes_its_slot_count() {
        for slots in [2, 6, DEATHMATCH_SLOTS] {
            let host = DeathmatchHost::new(MapId::Greybox, slots, seed_of("dm")).unwrap();
            assert_eq!(host.max_players(), usize::from(slots));
            assert_eq!(host.session().fighters.len(), usize::from(slots));
        }
    }

    #[test]
    fn a_match_spec_names_its_map_and_slots() {
        let spec = |text: &str| text.parse::<MatchSpec>();
        assert_eq!(
            spec("dm"),
            Ok(MatchSpec {
                id: "dm".to_owned(),
                map: MapId::DEFAULT,
                rotates: false,
                slots: DEATHMATCH_SLOTS,
                handling: Handling::SIMULATION,
                mode: Mode::Deathmatch,
                bots: false,
            })
        );
        assert_eq!(spec(" arena = greybox ").unwrap().map, MapId::Greybox);
        assert_eq!(spec("dm=greybox:8").unwrap().slots, 8);
        assert_eq!(
            spec("dm:4"),
            Ok(MatchSpec {
                id: "dm".to_owned(),
                map: MapId::DEFAULT,
                rotates: false,
                slots: 4,
                handling: Handling::SIMULATION,
                mode: Mode::Deathmatch,
                bots: false,
            })
        );
        assert!(spec("dm+bots").unwrap().bots);
        let bots = spec("arena=greybox:4+bots").unwrap();
        assert_eq!((bots.map, bots.slots, bots.bots), (MapId::Greybox, 4, true));
        let rotation = spec("arena=rotation:8").unwrap();
        assert!(rotation.rotates && !bots.rotates);
        assert_eq!((rotation.map, rotation.slots), (ROTATION[0], 8));
        assert_eq!(
            spec("dm=nowhere"),
            Err(SpecError::Map(UnknownMap("nowhere".to_owned())))
        );
        assert_eq!(spec("dm:many"), Err(SpecError::Slots("many".to_owned())));
        assert!(spec("dm=").is_err());
        assert!(spec("dm:").is_err());
    }
}
