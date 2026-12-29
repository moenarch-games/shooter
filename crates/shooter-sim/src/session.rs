//! The arena simulation: the world, the fighters in their slots (people and bots) with their
//! weapons, health and scores, the rockets in flight and the target dummies, advanced one fixed
//! tick at a time. The offline practice mode runs it in the client; game-server runs the same
//! state for a hosted match (`shooter-server`), and the clients draw it and play its [`Event`]s.
//!
//! A deathmatch: every fighter is its robot build with per-part health ([`crate::damage`]);
//! strikes land on the parts they meet, destroyed parts fall away with what hung from them, and
//! destroying the root chassis is the kill. A kill scores a frag for the killer and a death for the
//! victim (a suicide, by a fall, one's own rocket, one's own battery's blast or a self-destruct,
//! costs a frag),
//! the dead come back as their configured build, whole, at the spawn point farthest from
//! everyone else after [`Rules::respawn_ticks`], and a round ends at the frag limit or the time
//! limit, followed by an intermission and a fresh round. A dead fighter whose person holds Edit
//! Robot ([`Intent::edit`]) is in the builder: it does not come back, at a respawn or a round's
//! start, until the person releases it (Ready, Atlas D2.i70.11). A person who stops sending
//! inputs (a lost connection) lets go of it after [`HOLD_INPUT_TICKS`].
//!
//! **Mechanical robots**. Each living slot has an upright movement capsule in
//! [`Mechanics`]. The capsule supplies traction and resolves contacts with scenery and
//! other players. The articulated root follows it, carrying animated limbs and the
//! individual damage boxes ([`Fighter::hitboxes`]). A joint can never push the capsule.
//! Walkers use [`crate::player::Motion::drive`], wheels and tracks use [`crate::tank`].
//! Connected parts still determine traction, power draw and which controls work.
//!
//! **Debris** (shooter#75, Atlas D2.i70.10; collision damage dropped by shooter#251, D2.i251.1).
//! A large part a robot loses whole stays a physical body for
//! a while ([`Mechanics::break_off`], [`crate::mechanics::DebrisState`]); destroyed and small ones
//! do not; nothing a robot runs into, and no fall, damages it.
//! Debris retires deterministically (lifetime, rest, budget, its robot's respawn) at the
//! start of a tick and travels in snapshots, so a predicting client holds it exactly.
//!
//! Hitscan shots and blade swings are lag-compensated: a person's shot is checked against the
//! fighters' parts where that person saw them (where their bodies carried them at the snapshot
//! tick its command names, at most [`MAX_REWIND_TICKS`] back; the parts they have now), while
//! the arena's geometry blocks the ray as it is now. Rockets and shotgun pellets are projectiles:
//! they fly through the world as it is each tick and meet fighters' parts where they are then,
//! like the flame. Rifle rounds use the shooter’s view for the first tick and current poses thereafter.
//!
//! Module pickups lie on the map's pads and where their carriers died; the host resolves who takes
//! them, applies, expires and clears their effects, drops a dead carrier's module, removes the
//! drops and brings the pads back ([`crate::pickups`] has the rules).
//!
//! **Arena destruction** (shooter#60). A kit-built map's marked cover, barriers and crates are
//! damageable placeables ([`Session::scenery`]): a ray, a pellet or the flame that stops on one,
//! a blade swing that strikes no robot but meets one, and a rocket's blast hurt it as they hurt
//! robot parts, and at zero health it breaks. The break lands last in the tick (after the robots'
//! changes), in the arena, the physics world and the robots' world at once, so every query of
//! the next tick meets the broken pieces; a new round restores every placeable
//! ([`crate::scenery`] has the rules).
//!
//! Every fighter has its build's electricity and fuel ([`crate::energy`], shooter#128); its
//! motors, jumps, swings, shots and repairs ask for electricity first come, first served, and
//! after them each tick its generators burn fuel to refill it; nothing refills by itself. Its
//! root chassis sets its powertrain (shooter#130): an electric chassis' locomotion draws
//! electricity, a combustion chassis' burns fuel through a connected engine, and the flamethrower
//! burns fuel on either. A lost battery or tank takes its storage and its share of what it held
//! with it; a lost generator stops the recharge, a lost engine a combustion drive. Depletion
//! stops only what needed the resource.
//!
//! A person whose build mounts a repair module may repair a damaged part in its reach while the
//! match goes on ([`crate::repair`]): the host checks the order, the repair draws electricity
//! after the tick's shots and hits, a blow on the part or the module
//! pauses it, and death and respawn end it.
//!
//! Any robot may self-destruct ([`crate::destruct`], shooter#131): a press arms a warning
//! countdown (another cancels it; death and the round's end do too), and when it ends the robot
//! dies by its own kill and its volatile contents blast every other robot's parts in reach that
//! the arena does not shelter, after the tick's shots and before the repairs.

use crate::aim;
use crate::ammo::{self, AmmoDrop};
use crate::arena::{Arena, FIRST_DUMMY_BODY, FIRST_PLAYER_BODY, Spawn};
use crate::bindings::{BindingState, Bindings, Pressed};
use crate::bots::{Bot, Sight};
use crate::control::{self, ControlPoint, Mode};
use crate::damage::{BATTERY_BLAST_DAMAGE, BATTERY_BLAST_RADIUS_UNITS, Blow, Hitboxes, PartDamage};
use crate::destruct;
use crate::dummies::Dummy;
use crate::energy::{self, Flow, Pool};
mod forage;
mod magnet;
use crate::grapple::{Hook, Target as MagneticTarget};
use crate::handling::Handling;
use crate::maps::MapId;
use crate::mechanics::{self, Controls, Footing as RobotFooting, Mechanics, RobotState};
use crate::melee;
use crate::physics::articulated::Pose;
use crate::physics::{BodyId, PhysicsError, RayHit, SUBUNITS_PER_UNIT, Vec3i, World};
use crate::pickups::{self, ArenaModule, Carried, DROP_LIFETIME_TICKS, Drop, Item, Pickup};
use crate::player::{
    EYE_HEIGHT_UNITS, Footing, GRAVITY, Intent, KILL_HEIGHT_UNITS, Motion, PLAYER_HALF_EXTENTS,
    STEP_UP, Traction,
};
use crate::repair::{self, Order, Outcome, Repair};
use crate::resupply::{self, Resupplying};
use crate::rng::Rng;
use crate::robot::{Assembly, BETA, Kind, Locomotion, PartId, Tuning};
use crate::salvage::{self, Salvage};
use crate::scenery::{PlaceableState, Scenery};
use crate::weapons::{
    self, Arsenal, Delivery, Flight, Instance, Pellet, Rocket, Select, Travel, Weapon,
};
use std::collections::VecDeque;

/// Ticks a fighter stays dead: 10 s.
pub const RESPAWN_TICKS: u32 = 10 * 60;
/// A rocket's splash hurts its owner at this share of the damage (rocket jumps cost health).
pub const SELF_SPLASH_PERCENT: i32 = 50;
/// The furthest back a lag-compensated shot looks: 250 ms.
pub const MAX_REWIND_TICKS: u32 = 15;
/// Inputs a person may have queued; older ones are dropped beyond this.
pub const MAX_QUEUED_INPUTS: usize = 8;
/// A person's input backlog is judged over this many ticks (0.5 s)...
pub const BACKLOG_WINDOW_TICKS: u32 = 30;
/// ...and when at least this many more inputs stayed queued the whole window (a client whose
/// clock runs fast, or a burst after a stall), the oldest are dropped down to it: the queue adds
/// at most this many ticks of standing latency, and jitter below it is never trimmed.
pub const BACKLOG_KEEP: usize = 2;
/// A person with no input for this many ticks (250 ms: a dropped connection) stops moving and
/// shooting until inputs arrive again; shorter gaps hold the last input.
pub const HOLD_INPUT_TICKS: u32 = 15;
/// Slots in a deathmatch by default (Atlas D2.i46.12): people take them from bots. A host sets
/// another count per match, up to its map's [`MapId::max_slots`].
pub const DEATHMATCH_SLOTS: u8 = 12;
/// A round ends when someone has this many frags...
pub const FRAG_LIMIT: i32 = 15;
/// ...or after 5 minutes.
pub const TIME_LIMIT_TICKS: u32 = 5 * 60 * 60;
/// The scoreboard shows for 8 s between rounds.
pub const INTERMISSION_TICKS: u32 = 8 * 60;
/// Keeps the pads' draws ([`crate::pickups`]) apart from the bots' on the match's one seed.
const PAD_STREAM: u64 = 0x7061_6473;
/// The person playing the in-process practice match (and the scripted scenarios).
pub const LOCAL_PLAYER: u32 = 0;

/// How a match is played.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rules {
    pub slots: u8,
    /// Bots fill the slots no person holds.
    pub bots: bool,
    /// The bots play the role presets ([`crate::robot::LOADOUTS`]), one after another by slot, as
    /// the matches people play have it. Otherwise (scripts, replays and tests) each plays the
    /// fixed-gun reference build.
    pub bot_presets: bool,
    /// Slot 0 starts held by [`LOCAL_PLAYER`] (practice and scripts).
    pub local: bool,
    /// Seeds the bots.
    pub seed: u64,
    /// 0: no limit.
    pub frag_limit: i32,
    /// 0: no limit.
    pub time_limit_ticks: u32,
    pub intermission_ticks: u32,
    pub respawn_ticks: u32,
    /// How realistic the handling is (shooter#223): the same for everyone in the match.
    pub handling: Handling,
    /// Deathmatch or the control point (shooter#59, [`crate::control`]).
    pub mode: Mode,
}

impl Rules {
    /// One person alone, no bots and no end: the movement and weapon scripts.
    #[must_use]
    pub const fn solo() -> Self {
        Self {
            slots: 1,
            bots: false,
            bot_presets: false,
            local: true,
            seed: 0,
            frag_limit: 0,
            time_limit_ticks: 0,
            intermission_ticks: 0,
            respawn_ticks: RESPAWN_TICKS,
            handling: Handling::SIMULATION,
            mode: Mode::Deathmatch,
        }
    }

    /// A hosted deathmatch: every slot a bot until people join.
    #[must_use]
    pub const fn deathmatch(seed: u64) -> Self {
        Self {
            slots: DEATHMATCH_SLOTS,
            bots: true,
            bot_presets: false,
            local: false,
            seed,
            frag_limit: FRAG_LIMIT,
            time_limit_ticks: TIME_LIMIT_TICKS,
            intermission_ticks: INTERMISSION_TICKS,
            respawn_ticks: RESPAWN_TICKS,
            handling: Handling::SIMULATION,
            mode: Mode::Deathmatch,
        }
    }

    /// Offline practice: the local person in slot 0 against bots.
    #[must_use]
    pub const fn practice(seed: u64) -> Self {
        Self {
            local: true,
            ..Self::deathmatch(seed)
        }
    }

    /// These rules played as `mode` (shooter#59).
    #[must_use]
    pub const fn in_mode(self, mode: Mode) -> Self {
        Self { mode, ..self }
    }

    /// These rules with the bots on the role presets ([`Rules::bot_presets`]).
    #[must_use]
    pub const fn with_bot_presets(self) -> Self {
        Self {
            bot_presets: true,
            ..self
        }
    }

    /// The fighter `pilot` starts in `slot` with: a bot's build is its own from the start.
    fn fighter(&self, slot: u8, pilot: Pilot) -> Fighter {
        let mut fighter = Fighter::new(slot, pilot);
        if self.bot_presets && matches!(fighter.pilot, Pilot::Bot(_)) {
            // Teams alternate by slot, so each gets the same roles in turn.
            let turn = match self.mode {
                Mode::Deathmatch => slot,
                Mode::ControlPoint => slot / 2,
            };
            let presets = crate::robot::LOADOUTS;
            let (_, build) = presets[usize::from(turn) % presets.len()];
            fighter.build = build;
            fighter.configured = build;
        }
        fighter
    }
}

/// Where the round is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    /// Fighting; the round ends at `ends_at` (if there is a time limit) or at the frag limit.
    Playing { ends_at: Option<u32> },
    /// The round is over: `winner` had the most frags (in a control-point match `None`: the
    /// winning team is [`ControlPoint::won`]); the next starts at `restarts_at`.
    Intermission {
        winner: Option<u8>,
        restarts_at: u32,
    },
}

/// Who controls a slot.
#[derive(Clone, Debug, PartialEq)]
pub enum Pilot {
    /// Nobody: no body in the arena.
    Open,
    /// A person; `id` is game-server's player ID (or [`LOCAL_PLAYER`]).
    Human {
        id: u32,
    },
    Bot(Box<Bot>),
}

/// One tick of a person's controls, as their client sent it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Input {
    /// game-server's command sequence: snapshots acknowledge the last one applied.
    pub sequence: u32,
    pub intent: Intent,
    /// The snapshot tick the client showed the other fighters at: hitscan rewinds to it.
    pub view_tick: u32,
}

/// One slot of the match.
#[derive(Clone, Debug)]
pub struct Fighter {
    pub slot: u8,
    pub pilot: Pilot,
    /// The name its person picked ([`crate::names`]); cleared when the slot changes hands.
    pub name: Option<String>,
    /// Its movement state (its jump key, airborne) between ticks.
    pub motion: Motion,
    /// Where its mechanical robot is after the last tick, while it is alive.
    pub stance: Option<Stance>,
    pub arsenal: Arsenal,
    /// The robot it is built as this life ([`crate::robot`]).
    pub build: Assembly,
    /// The build it comes back as at its next spawn (D2.i46.7: rebuilt only between lives).
    pub configured: Assembly,
    /// The mass (kg) it started this life with, once a part was mounted or taken off in the
    /// field: what it carries never counts for more ([`Fighter::load`]). `None`: as it started.
    pub started_kg: Option<u16>,
    /// The grapple's hook while it is set.
    pub hook: Option<Hook>,
    /// The module pickup it carries this life, if any ([`crate::pickups`]).
    pub carried: Option<Carried>,
    /// The electricity it holds, milli-units ([`crate::energy`]; its build's [`Fighter::pool`]
    /// bounds it).
    pub energy: u32,
    /// The fuel it holds, milli-units ([`crate::energy`]; bounded likewise).
    pub fuel: u32,
    /// The rounds of each ammunition type it holds ([`crate::ammo`]; bounded by its connected
    /// magazines).
    pub ammo: ammo::Rounds,
    /// The resupply station serving it this tick and for how many ticks in a row, if any
    /// ([`crate::resupply`]).
    pub resupply: Option<Resupplying>,
    /// What its resources did in the last tick (a report for the HUD, not state).
    pub flow: Flow,
    /// Its build's part healths and lost parts this life ([`crate::damage`]); the root
    /// chassis' health is its life.
    pub parts: PartDamage,
    /// The field repair under way this life, if any ([`crate::repair`]).
    pub repair: Option<Repair>,
    /// While its self-destruct counts down: the tick it goes off ([`crate::destruct`]).
    pub destruct: Option<u32>,
    /// How unsteady it is for aiming, in thousandths ([`crate::accuracy`]): its shots stray with it.
    pub unsteady: u16,
    /// This tick's shots' strayed aims (weapon part, tube, yaw, pitch): what a predicting client
    /// shows them along (shooter#133).
    pub strays: Vec<(PartId, u8, u16, i16)>,
    /// All shots precede movement. Reconstruct their sight lines before recoil.
    firing_eye: Option<[f32; 3]>,
    /// While dead: the tick it comes back.
    pub respawn_at: Option<u32>,
    pub frags: i32,
    pub deaths: i32,
    /// The intent it acts on (a person's last input, held until the next).
    pub intent: Intent,
    /// The last input applied.
    pub ack: u32,
    pub view_tick: u32,
    inputs: VecDeque<Input>,
    /// The fewest inputs queued at any tick of the current backlog window.
    backlog: usize,
    backlog_ticks: u32,
    /// Ticks in a row without a queued input.
    starved: u32,
    grounded: bool,
}

impl Fighter {
    fn new(slot: u8, pilot: Pilot) -> Self {
        Self {
            slot,
            pilot,
            name: None,
            motion: Motion::default(),
            stance: None,
            arsenal: Arsenal::default(),
            build: Assembly::default(),
            configured: Assembly::default(),
            started_kg: None,
            hook: None,
            carried: None,
            energy: 0,
            fuel: 0,
            ammo: ammo::Rounds::default(),
            resupply: None,
            flow: Flow::default(),
            parts: PartDamage::default(),
            repair: None,
            destruct: None,
            respawn_at: None,
            unsteady: 0,
            strays: Vec::new(),
            firing_eye: None,
            frags: 0,
            deaths: 0,
            intent: Intent::IDLE,
            ack: 0,
            view_tick: 0,
            inputs: VecDeque::new(),
            backlog: usize::MAX,
            backlog_ticks: 0,
            starved: 0,
            grounded: false,
        }
    }

    /// Inputs queued for this tick and the ticks after.
    #[must_use]
    pub fn queued_inputs(&self) -> usize {
        self.inputs.len()
    }

    /// Tracks the input backlog over [`BACKLOG_WINDOW_TICKS`] and, at the end of a window in
    /// which more than [`BACKLOG_KEEP`] inputs always waited, drops the oldest down to it (a
    /// dropped weapon switch or repair order carries over to the next input).
    fn trim_backlog(&mut self) {
        self.backlog = self.backlog.min(self.inputs.len());
        self.backlog_ticks += 1;
        if self.backlog_ticks < BACKLOG_WINDOW_TICKS {
            return;
        }
        for _ in BACKLOG_KEEP..self.backlog {
            let Some(dropped) = self.inputs.pop_front() else {
                break;
            };
            if let Some(next) = self.inputs.front_mut() {
                next.intent.select = next.intent.select.or(dropped.intent.select);
                next.intent.repair = next.intent.repair.or(dropped.intent.repair);
                // Presses toggle: two dropped together cancel out.
                next.intent.destruct ^= dropped.intent.destruct;
                next.intent.salvage |= dropped.intent.salvage;
                next.intent.rebuild = next.intent.rebuild.or(dropped.intent.rebuild);
            }
        }
        self.backlog = usize::MAX;
        self.backlog_ticks = 0;
    }

    /// In the arena with a body (not dead, not an open slot).
    #[must_use]
    pub fn alive(&self) -> bool {
        self.respawn_at.is_none() && self.pilot != Pilot::Open
    }

    #[must_use]
    pub const fn human(&self) -> Option<u32> {
        match self.pilot {
            Pilot::Human { id } => Some(id),
            _ => None,
        }
    }

    /// Whether it stood on ground after the last tick.
    #[must_use]
    pub const fn grounded(&self) -> bool {
        self.grounded
    }

    /// How the weapon copy `instance` fires for it: its build's mod on that copy, then the
    /// module it carries.
    #[must_use]
    pub fn tuning(&self, instance: Instance) -> Tuning {
        tuning_of(&self.build, self.carried, instance)
    }

    /// The weapon copies it still has, in part ID order ([`PartDamage::instances`]).
    #[must_use]
    pub fn instances(&self) -> Vec<Instance> {
        self.parts.instances(&self.build).collect()
    }

    /// Its pools: its connected parts' electricity and fuel storage and generation
    /// ([`crate::energy`]).
    #[must_use]
    pub fn pool(&self) -> Pool {
        Pool::attached(&self.build, &self.parts)
    }

    /// What its connected magazines hold of each ammunition type ([`ammo::capacity`]).
    #[must_use]
    pub fn magazines(&self) -> ammo::Rounds {
        ammo::capacity(&self.build, &self.parts)
    }

    /// What it holds and can hold of each resource ([`crate::resupply`]).
    #[must_use]
    pub fn stores(&self) -> resupply::Stores {
        resupply::Stores {
            energy: self.energy,
            fuel: self.fuel,
            ammo: self.ammo,
            pool: self.pool(),
            magazines: self.magazines(),
        }
    }

    /// On stocked maps a half tank leaves room to bank fuel before a fight.
    /// Keep a full initial charge so every drive can reach its first stop.
    fn provision(&mut self, stations: &[resupply::Station]) {
        let pool = self.pool();
        self.energy = pool.capacity;
        self.fuel = if stations
            .iter()
            .any(|s| s.resource == resupply::Resource::Fuel)
        {
            pool.fuel / 2
        } else {
            pool.fuel
        };
        self.ammo = self.magazines();
    }

    /// It is `build` this life, whole: its parts and arsenal ([`Session::rebuild`] puts its
    /// robot in the world as that build).
    fn rebuild(&mut self, build: Assembly) {
        self.build = build;
        self.started_kg = None;
        self.parts = PartDamage::fresh(&build);
        self.repair = None;
        if !self.parts.holdable(&build, self.arsenal.held) {
            self.arsenal = Arsenal::holding(self.first_weapon());
        }
        // What it holds stays, as far as the new build's storage takes it (nothing refills).
        let pool = self.pool();
        self.energy = self.energy.min(pool.capacity);
        self.fuel = self.fuel.min(pool.fuel);
        // Its magazines come full with it (practice and scripts; shooter#185).
        self.arsenal.retain_loads(|_| false);
        self.ammo = self.magazines();
    }

    /// The parts a field repair may start on now (bits by index, [`repair::eligible`]): damaged,
    /// still connected and in reach of a working repair module where its robot carries them.
    /// None while dead.
    #[must_use]
    pub fn repairable(&self) -> u32 {
        if !self.alive() {
            return 0;
        }
        repair::eligible(&self.build, &self.parts, &self.hitboxes())
    }

    /// The weapon it takes up at spawn: the first gun its build lets it hold, else the blade
    /// ([`weapons::spawn_weapon`]; never the grapple module), the rifle when it has none.
    fn first_weapon(&self) -> Instance {
        weapons::spawn_weapon(&self.instances()).unwrap_or_default()
    }

    /// Its root chassis' health: its life ([`crate::damage`]).
    #[must_use]
    pub fn chassis_health(&self) -> u16 {
        self.parts.chassis_health(&self.build)
    }

    /// Its connected parts where its robot's bodies carry them now (none while dead).
    #[must_use]
    pub fn hitboxes(&self) -> Hitboxes {
        self.stance
            .as_ref()
            .map(|stance| stance.hitboxes.attached(&self.parts))
            .unwrap_or_default()
    }

    /// The weapon copy `which` names on its robot: that exact part if it is a weapon of its
    /// build, or the first copy of that weapon it still has.
    #[must_use]
    pub fn copy(&self, which: impl Into<Select>) -> Option<Instance> {
        match which.into() {
            Select::Part(part) => BETA.instance(&self.build, part),
            Select::Weapon(weapon) => self.parts.first(&self.build, weapon),
        }
    }

    /// Where the weapon copy `which` names ([`Fighter::copy`]) shoots from now
    /// ([`aim::muzzle`]): `None` while dead,
    /// or when that copy is no longer connected or the weapon has no muzzle (the blade).
    #[must_use]
    pub fn muzzle(&self, which: impl Into<Select>) -> Option<aim::Muzzle> {
        let copy = self.copy(which)?;
        aim::muzzle(&self.build, &self.hitboxes(), copy)
    }

    /// Where its grapple's rope is tied on the robot (units): the muzzle of its first grapple
    /// module still connected, where the simulation carries it now (Atlas D2.i104.2,
    /// shooter#104); `None` while dead or without a working module. [`crate::grapple::Hook`]
    /// measures the rope from here, and the clients draw it from the module's muzzle.
    #[must_use]
    pub fn rope_tie(&self) -> Option<[f32; 3]> {
        self.muzzle(Weapon::Grapple).map(|muzzle| muzzle.at)
    }

    /// The tube the weapon copy `instance` fires its next shot from (0 the first): the rocket
    /// pod's alternate launch by launch (shooter#102), every other weapon has one.
    #[must_use]
    pub fn tube(&self, instance: Instance) -> u8 {
        if instance.weapon.tubes() < 2 {
            return 0;
        }
        self.build
            .parts()
            .iter()
            .position(|part| part.id == instance.part)
            .map_or(0, |index| self.arsenal.tube(index))
    }

    /// Its feet (units): its robot's frame origin less the reach of its build standing whole
    /// ([`mechanics::stance`]); the origin while dead.
    #[must_use]
    pub fn feet(&self) -> [f32; 3] {
        self.stance.as_ref().map_or([0.0; 3], Stance::feet)
    }

    /// Its centre (units): as high above its feet as a fighter's reference box's centre
    /// ([`PLAYER_HALF_EXTENTS`]), what bots, pads and blasts measure from.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn center(&self) -> [f32; 3] {
        let [x, y, z] = self.feet();
        [x, y + PLAYER_HALF_EXTENTS.y as f32, z]
    }

    /// Where its shots leave from: the eye above its feet.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn eye(&self) -> [f32; 3] {
        let [x, y, z] = self.feet();
        [x, y + EYE_HEIGHT_UNITS as f32, z]
    }

    /// Its root body's velocity (units a second), zero while dead.
    #[must_use]
    pub fn velocity(&self) -> [f32; 3] {
        self.stance
            .as_ref()
            .map_or([0.0; 3], |stance| stance.velocity)
    }

    /// It stands on the ground and its person asks for no move: what a resupply station serves
    /// ([`crate::resupply`]).
    #[must_use]
    pub const fn stands_still(&self) -> bool {
        self.intent.forward == 0 && self.intent.strafe == 0 && !self.motion.airborne()
    }

    /// The mass (kg) its locomotion carries: its connected parts', never more than the robot it
    /// started this life with weighed, so what it mounts in the field does not slow it.
    #[must_use]
    pub fn load(&self) -> u32 {
        let load = mechanics::load(&self.build, |index| self.parts.attached(index));
        self.started_kg
            .map_or(load, |started| load.min(u32::from(started)))
    }

    /// The share of its locomotion it still has.
    #[must_use]
    pub fn traction(&self) -> Traction {
        let mut traction = Traction {
            connected: 0,
            mounted: 0,
            legs: 0,
            standing: 0,
            load: 1_000,
            stride: Some(0),
        };
        for (index, part) in self.build.parts().iter().enumerate() {
            let Some(kind) = BETA.part_type(part.kind) else {
                continue;
            };
            if let Kind::Locomotion(locomotion) = kind.kind {
                traction.mounted = traction.mounted.saturating_add(1);
                if self.parts.attached(index) {
                    traction.connected = traction.connected.saturating_add(1);
                    if locomotion == crate::robot::Locomotion::Leg {
                        traction.legs = traction.legs.saturating_add(1);
                    }
                }
            }
        }
        traction.standing =
            mechanics::grounded_drives(&self.build, |index| self.parts.attached(index));
        if traction.legs > 0 {
            traction.load = Traction::load_permille(traction.legs, self.load());
            traction.stride =
                mechanics::stride_offset(&self.build, |index| self.parts.attached(index));
        }
        traction
    }

    /// Which way its chassis faces (binary yaw): its robot frame's +X, level. On wheels or tracks
    /// alone (shooter#58) the way it rolls, not where its person looks.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn heading(&self) -> u16 {
        let Some(stance) = self.stance.as_ref() else {
            return 0;
        };
        let [x, y, z, w] = stance.origin.orientation;
        let ahead = [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * z - y * w)];
        let [ax, az] = ahead.map(|axis| (axis * 4_096.0).round() as i32);
        crate::trig::yaw_from_vector(ax, az).unwrap_or(0)
    }

    /// The arm carrying the selected, still connected gun.
    #[must_use]
    pub fn aim_arm(&self) -> Option<aim::AimArm> {
        let held = self.arsenal.held;
        if !self.parts.holdable(&self.build, held) {
            return None;
        }
        aim::AimArm::carrying(&self.build, held.part)
    }

    /// The selected arm follows independently while all its axes track.
    fn tracking_arm(&self) -> Option<aim::ArmSize> {
        let motors = &self.intent.motors;
        if !motors.tracking() {
            return None;
        }
        let arm = self.aim_arm()?;
        arm.joints()
            .all(|id| motors.get(id) == Some(mechanics::Command::Track))
            .then_some(arm.size())
    }

    /// Steering target and travel heading. Ease the chassis toward the view on every
    /// turn, closing faster as the leading arm approaches its stop.
    fn walker_yaws(&self, yaw: u16) -> (u16, u16) {
        let Some(size) = self.tracking_arm() else {
            return (yaw, yaw);
        };
        let heading = self.heading();
        let limit = i32::from(size.yaw_degrees()) * 65536 / 360;
        let delta = i32::from(yaw.wrapping_sub(heading).cast_signed());
        // The drive closes half the requested angle per tick. Follow at 180°/s,
        // easing near centre. Begin catching up with one tick of normal
        // turn left, preserving headroom to track a moving target.
        // Bound the extra turn so reversing cannot whip the opposite stop.
        let step = 65536 / i32::from(crate::TICK_HZ);
        let chase = (delta / 3).clamp(-step, step);
        let lead = limit - step / 2;
        let excess = delta - delta.clamp(-lead, lead);
        let target = if excess.abs() > chase.abs() {
            excess.clamp(-2 * step, 2 * step)
        } else {
            chase
        };
        (
            heading.wrapping_add_signed(i16::try_from(target).unwrap_or_default()),
            heading,
        )
    }

    /// An operational leg is the interim movement drive's only source of natural jump and
    /// chassis turning. Wheels, tracks and detached legs do not grant either capability.
    #[must_use]
    fn connected_leg(&self) -> bool {
        self.build.parts().iter().enumerate().any(|(index, part)| {
            self.parts.attached(index)
                && BETA
                    .part_type(part.kind)
                    .is_some_and(|part_type| part_type.kind == Kind::Locomotion(Locomotion::Leg))
        })
    }
}

/// Where a fighter's mechanical robot is after a tick.
#[derive(Clone, Debug, PartialEq)]
pub struct Stance {
    /// Its root body's authored frame.
    pub origin: Pose,
    /// Its root body's velocity (of its centre of mass), units a second.
    pub velocity: [f32; 3],
    /// How far its feet reach below the origin ([`mechanics::stance`] of its whole build).
    pub reach: f32,
    pub footing: RobotFooting,
    /// Its connected parts where its bodies carry them.
    pub hitboxes: Hitboxes,
}

impl Stance {
    #[must_use]
    pub fn feet(&self) -> [f32; 3] {
        let [x, y, z] = self.origin.position;
        [x, y - self.reach, z]
    }
}

/// Units a second of a velocity in subunits a tick.
#[allow(clippy::cast_precision_loss)]
fn per_second(velocity: Vec3i) -> [f32; 3] {
    [velocity.x, velocity.y, velocity.z]
        .map(|axis| (axis * i32::from(crate::TICK_HZ)) as f32 / SUBUNITS_PER_UNIT as f32)
}

/// The match's gravity in m/s² ([`GRAVITY`], 9.84 m/s² down): what its robots' mechanics fall
/// under ([`Mechanics::for_match`]), and what their motors are tuned for (Atlas Q2.i70.1; a
/// mechanics world of its own falls at Earth's, [`Mechanics::new`]).
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn match_gravity() -> [f32; 3] {
    per_second(GRAVITY).map(|axis| axis * f32::from(crate::TICK_HZ) / 100.0)
}

/// Subunits a tick of a velocity in units a second, rounded.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn per_tick(velocity: [f32; 3]) -> Vec3i {
    let [x, y, z] = velocity
        .map(|axis| (axis * SUBUNITS_PER_UNIT as f32 / f32::from(crate::TICK_HZ)).round() as i32);
    Vec3i::new(x, y, z)
}

/// Whole units of a position.
#[allow(clippy::cast_possible_truncation)]
fn whole(position: [f32; 3]) -> Vec3i {
    let [x, y, z] = position.map(|axis| axis.round() as i32);
    Vec3i::new(x, y, z)
}

/// How hard a robot's locomotion works to carry it as `intent` asks (thousandths,
/// [`mechanics::activity`]): `walking` (on its feet, not on a rope) toward a wished direction,
/// at its wished speed against a sprint; nothing standing, in the air or on a rope.
#[must_use]
pub fn walk_activity(intent: Intent, walking: bool) -> u32 {
    if !walking || crate::player::wish_direction(intent).is_none() {
        return 0;
    }
    let speed = crate::player::wish_speed(intent).unsigned_abs();
    let sprint = crate::player::SPRINT_SPEED_SUBUNITS_PER_TICK.unsigned_abs();
    (speed * 1_000 / sprint.max(1)).min(1_000)
}

/// The electricity (milli-units) a tick of walking at `activity` ([`walk_activity`]) takes the
/// connected locomotion of `layout` on a robot of `load_kg`: every leg's, wheel's and track's
/// [`mechanics::work`], together.
#[must_use]
pub fn walk_draw(layout: &mechanics::Layout, activity: u32, load_kg: u32) -> u32 {
    layout
        .actuators
        .iter()
        .filter(|actuator| matches!(actuator.kind, mechanics::Actuator::Locomotion(_)))
        .map(|actuator| mechanics::work(actuator.drive.draw, activity, Some(load_kg)))
        .sum()
}

/// A robot's motors ask its stores (`charge`, `fuel`) for this tick's work, its first requests
/// (shooter#128): first its locomotion for the walk `intent` asks of the movement drive
/// ([`walk_draw`], one request for all of it, `walking` on its feet) from what `pool`'s drive
/// runs on (electricity on an electric chassis, fuel through an engine on a combustion one, and
/// nothing on a combustion chassis without a connected engine, [`Pool::drive`], shooter#130),
/// then each joint for the electricity what
/// `controls` command it ([`mechanics::draw`]), in part-ID order. A refused walk does not happen:
/// the intent keeps only its aim, and its locomotion stands (free); a refused joint is idle
/// this tick. Everything else works on. The intent and controls to act on, and whether the walk
/// was refused.
fn power(
    (pool, charge, fuel): (Pool, &mut u32, &mut u32),
    load_kg: u32,
    layout: &mechanics::Layout,
    controls: Controls,
    intent: Intent,
    walking: bool,
) -> (Intent, Controls, bool) {
    let walk = walk_draw(layout, walk_activity(intent, walking), load_kg);
    let stalled = !energy::pay(pool.drive(), charge, fuel, walk);
    let intent = if stalled {
        Intent {
            yaw: intent.yaw,
            pitch: intent.pitch,
            ..Intent::IDLE
        }
    } else {
        intent
    };
    let mut controls = controls;
    for actuator in &layout.actuators {
        let at = usize::from(actuator.part.0);
        let command = &mut controls.commands[at];
        match actuator.kind {
            // A refused walk leaves the locomotion standing, which costs nothing.
            mechanics::Actuator::Locomotion(Locomotion::Leg) if stalled => {
                *command = mechanics::Command::Stride(0);
            }
            mechanics::Actuator::Locomotion(_) if stalled => {
                *command = mechanics::Command::Rate(0);
            }
            mechanics::Actuator::Locomotion(_) => {}
            mechanics::Actuator::Joint(_) => {
                // Even a zero-angle hold needs a live power supply.
                if *charge == 0
                    || !energy::spend(charge, mechanics::draw(actuator, *command, load_kg))
                {
                    *command = mechanics::Command::Idle;
                }
            }
        }
    }
    (intent, controls, stalled)
}

/// [`power`] for a robot on the tank drive (shooter#250): its wheels and tracks ask for a tick
/// of driving while it drives or turns ([`walk_draw`] at full activity, one request from what
/// `pool`'s drive runs on), then each joint for what `controls` command it, from the electricity.
/// The wheels and tracks themselves roll free under the drive ([`mechanics::Command::Idle`]); a
/// refused joint is idle this tick. The controls to act on, and whether the drive was refused
/// (it then stops the robot, which costs nothing).
fn power_tank(
    (pool, charge, fuel): (Pool, &mut u32, &mut u32),
    load_kg: u32,
    layout: &mechanics::Layout,
    controls: Controls,
    driving: bool,
) -> (Controls, bool) {
    let drive = walk_draw(layout, if driving { 1_000 } else { 0 }, load_kg);
    let stalled = !energy::pay(pool.drive(), charge, fuel, drive);
    let mut controls = controls;
    for actuator in &layout.actuators {
        let command = &mut controls.commands[usize::from(actuator.part.0)];
        match actuator.kind {
            mechanics::Actuator::Locomotion(_) => *command = mechanics::Command::Idle,
            mechanics::Actuator::Joint(_) => {
                // Even a zero-angle hold needs a live power supply.
                if *charge == 0
                    || !energy::spend(charge, mechanics::draw(actuator, *command, load_kg))
                {
                    *command = mechanics::Command::Idle;
                }
            }
        }
    }
    (controls, stalled)
}

/// How far the movement drive leans a robot's chassis, its frame at `origin`, for an aim at
/// `pitch` whose camera's target is `point` (shooter#244), nose up for an aim up, within
/// [`mechanics::MAX_LEAN`] either way: the nearer level of the aim's pitch and the pitch from
/// the chassis to the point, and level when they disagree. The camera's view from above and
/// behind looks steeply down at what is close, and the chassis sees a wall the level camera
/// meets as above it: neither leans the robot further than both agree.
fn lean(origin: [f32; 3], pitch: i16, point: [f32; 3]) -> i16 {
    let along = [0, 1, 2].map(|axis| point[axis] - origin[axis]);
    let toward = aim::angles(along).map_or(0, |(_, toward)| toward);
    let agreed = if (pitch > 0) == (toward > 0) && pitch != 0 && toward != 0 {
        if pitch.unsigned_abs() < toward.unsigned_abs() {
            pitch
        } else {
            toward
        }
    } else {
        0
    };
    agreed.clamp(-mechanics::MAX_LEAN, mechanics::MAX_LEAN)
}

/// The robot's frame facing `yaw` and leaning `lean` nose up (binary angles): its turn about
/// the world's up, then about its own right (+Z), from the integer table.
fn leaning(yaw: u16, lean: i16) -> [f32; 4] {
    let [ax, ay, az, aw] = mechanics::facing(yaw);
    // Half the lean, as a yaw step (negative leans wrap round), for the quaternion's sine and
    // cosine.
    #[allow(clippy::cast_sign_loss)]
    let (sine, cosine) = crate::trig::direction((lean / 2) as u16);
    let one = crate::trig::TRIG_ONE as f32;
    let (bz, bw) = (sine as f32 / one, cosine as f32 / one);
    // facing × about-Z.
    [
        ax * bw + ay * bz,
        ay * bw - ax * bz,
        aw * bz + az * bw,
        aw * bw - az * bz,
    ]
}

/// The angular velocity (radians a second) that turns a robot's frame from `orientation`
/// halfway to upright, facing `yaw` and leaning `lean` (shooter#244), in a tick: the movement
/// drive's balance and aim. Arithmetic only (no transcendental functions), so every platform
/// agrees.
fn steer(orientation: [f32; 4], yaw: u16, lean: i16, handling: Handling) -> [f32; 3] {
    // At most the match's turn (shooter#223): 12 rad/s in its simulation preset.
    let max_turn = f32::from(handling.turn) / 1_000.0;
    let target = leaning(yaw, lean);
    let [qx, qy, qz, qw] = orientation;
    let (cx, cy, cz, cw) = (-qx, -qy, -qz, qw);
    let [tx, ty, tz, tw] = target;
    // The rotation from here to there: target × conjugate(orientation).
    let error = [
        tw * cx + tx * cw + ty * cz - tz * cy,
        tw * cy - tx * cz + ty * cw + tz * cx,
        tw * cz + tx * cy - ty * cx + tz * cw,
        tw * cw - tx * cx - ty * cy - tz * cz,
    ];
    let sign = if error[3] < 0.0 { -1.0 } else { 1.0 };
    let rate = sign * f32::from(crate::TICK_HZ);
    let spin = [error[0] * rate, error[1] * rate, error[2] * rate];
    let speed = (spin[0] * spin[0] + spin[1] * spin[1] + spin[2] * spin[2]).sqrt();
    if speed > max_turn {
        spin.map(|axis| axis * (max_turn / speed))
    } else {
        spin
    }
}

/// How far (units) below its feet a robot still counts as standing, and the fastest it may be
/// rising then (units a second): its legs' give lifts it off the ground for a tick now and
/// then, and it does not lose its footing for that.
const GROUND_PROBE_UNITS: f32 = 4.0;
const GROUND_RISE: f32 = 60.0;

/// The scenery is right under a robot's feet and it is not rising off it.
fn on_ground(world: &World, stance: &Stance) -> bool {
    let feet = stance.feet();
    stance.velocity[1] <= GROUND_RISE
        && world
            .cast_ray(
                [feet[0], feet[1] + GROUND_PROBE_UNITS, feet[2]],
                [0.0, -2.0 * GROUND_PROBE_UNITS, 0.0],
                |body| body.0 < FIRST_PLAYER_BODY,
            )
            .is_some()
}

/// The commands the preset layout of the robot in `slot` ([`Bindings::preset`], from its
/// connected actuators) gives for the keys `intent`'s movement presses ([`Pressed::wasd`]): what
/// a bot sends, and a script or test that plays the default layout. Rest without a robot.
fn preset_motors(mechanics: &Mechanics, slot: u8, intent: Intent) -> crate::bindings::Motors {
    mechanics
        .robot(slot)
        .map_or(crate::bindings::Motors::REST, |robot| {
            Bindings::preset(&robot.layout).resolve(
                &robot.layout,
                &mut BindingState::default(),
                Pressed::wasd(intent.forward, intent.strafe),
            )
        })
}

fn tuning_of(build: &Assembly, carried: Option<Carried>, instance: Instance) -> Tuning {
    let tuning = BETA.tuning(build, instance);
    carried.map_or(tuning, |carried| {
        carried.module.tune(instance.weapon, tuning)
    })
}

/// One use of `fighter`'s module spent; the last one spends the module.
fn spend_module(fighter: &mut Fighter, events: &mut Vec<Event>) {
    let Some(carried) = fighter.carried else {
        return;
    };
    fighter.carried = carried.spend();
    if fighter.carried.is_none() {
        events.push(Event::ModuleSpent {
            slot: fighter.slot,
            module: carried.module,
        });
    }
}

/// The physics body of a slot's fighter.
#[must_use]
pub const fn body_of(slot: u8) -> BodyId {
    BodyId(FIRST_PLAYER_BODY + slot as u64)
}

/// The first thing a projectile of `owner` meets on its path from `origin` along `translation`:
/// the scenery and dummies in `world` (the fighters' capsules ignored), or a fighter's part
/// (`boxes`, by slot; the owner's own robot excepted), whichever is nearer. A part hit is
/// reported on its fighter's body, its normal against the path.
fn projectile_hit(
    world: &World,
    boxes: &[Option<Hitboxes>],
    owner: BodyId,
    origin: [f32; 3],
    translation: [f32; 3],
) -> Option<RayHit> {
    let scenery = world.cast_ray(origin, translation, |body| {
        body != owner && slot_of(body).is_none()
    });
    let mut best = scenery;
    for (slot, parts) in boxes.iter().enumerate() {
        let Some(parts) = parts else { continue };
        let body = body_of(u8::try_from(slot).unwrap_or(u8::MAX));
        if body == owner {
            continue;
        }
        if let Some(fraction) = parts.first(origin, translation)
            && best.is_none_or(|hit| fraction < hit.fraction)
        {
            let length = translation
                .iter()
                .map(|axis| axis * axis)
                .sum::<f32>()
                .sqrt()
                .max(f32::EPSILON);
            best = Some(RayHit {
                body,
                fraction,
                normal: translation.map(|axis| -axis / length),
            });
        }
    }
    best
}

/// The slot whose fighter owns `body`, if it is a fighter's.
#[must_use]
pub fn slot_of(body: BodyId) -> Option<u8> {
    (FIRST_PLAYER_BODY..FIRST_DUMMY_BODY)
        .contains(&body.0)
        .then(|| u8::try_from(body.0 - FIRST_PLAYER_BODY).ok())
        .flatten()
}

/// Observation points for a client profiling one practice tick. The simulation neither
/// reads a clock nor uses the observer's results to select any work.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepBoundary {
    DecisionsStart,
    DecisionsEnd,
    PhysicsStart,
    PhysicsEnd,
}

/// What a tick did to the local fighter (slot 0), for presentation (footsteps, landing,
/// camera) and checks.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct StepReport {
    pub grounded: bool,
    pub jumped: bool,
    /// The jump left from the air (a thruster module's, [`crate::player::Motion::act`]).
    pub air_jumped: bool,
    /// A jump pad threw the player.
    pub launched: bool,
    /// It touched down this tick after being airborne.
    pub landed: bool,
    /// The last weapon copy that fired this tick (the last of [`StepReport::volley`]).
    pub fired: Option<Instance>,
    /// Every copy that fired this tick, in the order granted: the grapple's hook, the swing,
    /// then the guns by part (shooter#127).
    pub volley: weapons::Volley,
    /// Damage dealt to others (fighters and dummies) this tick.
    pub damage: i32,
    /// A rocket exploded this tick.
    pub exploded: bool,
}

/// Something a tick did that the clients show or sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A shot (or the grapple module's hook) left `from` (units: its muzzle, the eye for the blade,
    /// [`aim`]) along `direction` (unit vector). `part` is the weapon copy that fired
    /// (shooter#125), `tube` the last tube fired. For a double barrel, 1 means both
    /// barrels discharged together and 0 means only the last shell was left.
    Fired {
        slot: u8,
        weapon: Weapon,
        part: PartId,
        tube: u8,
        from: [f32; 3],
        direction: [f32; 3],
    },
    /// A ray, one tick of rifle flight or a grapple line from `from` to `end`; `struck` when it met a body there.
    Beam {
        weapon: Weapon,
        from: [f32; 3],
        end: [f32; 3],
        normal: [f32; 3],
        struck: bool,
    },
    /// A rocket blew up at `at`.
    Exploded { at: [f32; 3] },
    /// A shotgun pellet's last stretch, from `from` to where it struck a body at `at`;
    /// `launched` when it was fired this tick (`from` is the shooter's muzzle).
    Pellet {
        from: [f32; 3],
        at: [f32; 3],
        normal: [f32; 3],
        launched: bool,
    },
    /// A dummy took damage.
    Damaged {
        dummy: usize,
        at: [f32; 3],
        damage: i32,
        downed: bool,
    },
    /// A fighter's `part` was struck for `damage` (its health stops at zero) at `at` by
    /// `attacker` (itself for its own rocket; `None`: the arena) ([`crate::damage`]).
    Hit {
        victim: u8,
        attacker: Option<u8>,
        weapon: Option<Weapon>,
        part: PartId,
        damage: i32,
        at: [f32; 3],
    },
    /// `slot`'s `part` came off its robot for the rest of the life: `destroyed` at zero
    /// health, or carried away with a destroyed part it hung from.
    Detached {
        slot: u8,
        part: PartId,
        destroyed: bool,
    },
    /// `slot` armed its self-destruct (`armed`), or cancelled its countdown, standing at `at`
    /// (units, its centre; [`crate::destruct`]).
    Destruct { slot: u8, armed: bool, at: [f32; 3] },
    /// `slot`'s self-destruct went off at `at` (units, its centre): `damage` there, falling off
    /// to nothing `radius` units away (both 0: it carried nothing volatile and only died).
    Detonated {
        slot: u8,
        at: [f32; 3],
        damage: i32,
        radius: i32,
    },
    /// A fighter died: `killer` scored (`None` or the victim itself: a suicide; `weapon` `None`
    /// with a killer other than the victim: that killer's self-destruct).
    Killed {
        victim: u8,
        killer: Option<u8>,
        weapon: Option<Weapon>,
    },
    /// A fighter appeared at a spawn point facing `yaw`.
    Spawned { slot: u8, yaw: u16 },
    /// The round is over.
    RoundOver { winner: Option<u8> },
    /// `slot` took `module` from the map's pad `pad` (its index in [`Arena::module_pads`]).
    ModuleTaken {
        slot: u8,
        pad: u8,
        module: ArenaModule,
    },
    /// `slot` spent its module's last use.
    ModuleSpent { slot: u8, module: ArenaModule },
    /// `slot` died carrying `carried`, and left it where its feet were.
    ModuleDropped { slot: u8, carried: Carried },
    /// `slot` took `carried` (the uses it had left) from where `from` dropped it.
    DropTaken {
        slot: u8,
        from: u8,
        carried: Carried,
    },
    /// An intact weapon came off `from`'s robot and lies as salvage item `id` ([`crate::salvage`]).
    SalvageDropped { id: u16, from: u8 },
    /// `slot` mounted salvage item `id` as its part `part`.
    SalvageTaken { slot: u8, id: u16, part: PartId },
    /// `slot` claimed salvage item `id` and had nowhere valid to mount it: it stays.
    SalvageRefused { slot: u8, id: u16 },
    /// `slot` died with `rounds` left, which lie where its feet were ([`crate::ammo`]).
    AmmoDropped { slot: u8, rounds: ammo::Rounds },
    /// `slot` took `rounds` from what `from` dropped, or from a pad ([`salvage::PAD_STOCK`]).
    AmmoTaken {
        slot: u8,
        from: u8,
        rounds: ammo::Rounds,
    },
}

/// What a hitscan ray struck.
#[derive(Clone, Debug)]
enum Target {
    /// A fighter's parts, each with its share of the damage.
    Fighter(usize, Vec<Blow>),
    Dummy(usize),
    /// A damageable placeable of the arena ([`Scenery::of_body`]).
    Placeable(usize),
    Nothing,
}

/// A round between ticks. Its first stretch uses the shooter's view at launch.
/// Later stretches intersect the current world, including newly crossed targets.
#[derive(Clone, Copy, Debug)]
struct Bullet {
    slot: usize,
    from: [f32; 3],
    direction: [i32; 3],
    remaining: i32,
    damage: i32,
}

/// One resolved ray segment: its beam event, what it struck and where.
#[derive(Clone, Debug)]
struct Shot {
    beam: Event,
    target: Target,
    at: [f32; 3],
}

/// The fighters' centres and part boxes after a tick (`None` while dead), for lag-compensated
/// shots.
#[derive(Clone, Debug)]
struct Frame {
    tick: u32,
    poses: Vec<Option<([f32; 3], Hitboxes)>>,
}

/// A destroyed battery's blast waiting to go off this tick: where, and who and what destroyed
/// the battery (nobody and nothing: scripted damage, [`Session::damage_part`]).
#[derive(Clone, Copy, Debug)]
struct Blast {
    at: [f32; 3],
    attacker: Option<usize>,
    weapon: Option<Weapon>,
}

fn near_patch(a: [f32; 3], b: [f32; 3], radius: f32) -> bool {
    let [x, y, z] = std::array::from_fn(|i| a[i] - b[i]);
    y.abs() < 40. && x * x + z * z <= radius * radius
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct AcidPatch {
    pub at: [f32; 3],
    pub normal: [f32; 3],
    owner: usize,
    expires: u32,
}
/// What the acid stream takes from a part it hits, a tick (provisional).
const ACID_STREAM_DAMAGE: i32 = 1;
/// What a pool takes from every part touching it, each half second (provisional).
const ACID_POOL_DAMAGE: i32 = 8;
/// How far a pool spreads about its centre and how high its film stands (units), as it is drawn.
const ACID_POOL_UNITS: (f32, f32) = (110.0, 5.0);

/// A falling stream of acid, up to the first thing it meets.
struct Stream {
    end: [f32; 3],
    /// Out of what it met; zero when it met nothing.
    normal: [f32; 3],
    /// It ended on the scenery.
    landed: bool,
    /// The robot it met, with the piece of the stream (origin and translation) that did.
    met: Option<(usize, [f32; 3], [f32; 3])>,
}

/// The stream leaving `from` along the Q16 `direction`: short straight pieces bent down by
/// gravity, so cover and the parts of `fighters`, where they are, stop it on its way.
fn stream<'a>(
    world: &World,
    from: [f32; 3],
    direction: [i32; 3],
    fighters: impl Iterator<Item = (usize, &'a Hitboxes)> + Clone,
) -> Stream {
    let mut step = aim::unit(direction).map(|d| d * 50.);
    let mut end = from;
    for _ in 0..20 {
        step[1] -= 4.;
        let scenery = world.cast_ray(end, step, |id| slot_of(id).is_none());
        let robot = fighters
            .clone()
            .filter_map(|(slot, parts)| Some((parts.first(end, step)?, slot)))
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let along = |fraction: f32| std::array::from_fn(|i| end[i] + step[i] * fraction);
        if let Some((fraction, slot)) = robot
            && scenery.is_none_or(|hit| fraction < hit.fraction)
        {
            let length = libm::sqrtf(step.iter().map(|axis| axis * axis).sum()).max(1.0);
            return Stream {
                end: along(fraction),
                normal: step.map(|axis| -axis / length),
                landed: false,
                met: Some((slot, end, step)),
            };
        }
        if let Some(hit) = scenery {
            return Stream {
                end: along(hit.fraction),
                normal: hit.normal,
                landed: true,
                met: None,
            };
        }
        end = along(1.0);
    }
    Stream {
        end,
        normal: [0.; 3],
        landed: false,
        met: None,
    }
}

#[derive(Debug)]
pub struct Session {
    pub(crate) acid: Vec<AcidPatch>,
    /// The catalogued map `arena` is ([`Session::on_map`]); `None` for a scripted arena.
    pub map: Option<MapId>,
    /// The map the next round is played on, if another ([`Session::play_next`]).
    next_map: Option<MapId>,
    /// The arena as it stands: a broken placeable's placement in its broken variant, and its
    /// broken pieces among [`Arena::pieces`] ([`crate::scenery`]).
    pub arena: Arena,
    /// The arena's damageable placeables and their health.
    pub scenery: Scenery,
    /// The arena's scenery and the target dummies: what rays, hooks and flames meet besides
    /// the robots.
    pub world: World,
    /// The fighters' robots, by slot, on the arena's statics.
    pub mechanics: Mechanics,
    pub rules: Rules,
    pub phase: Phase,
    /// The control point's zone and the teams' scores in a control-point match (shooter#59).
    pub control: Option<ControlPoint>,
    /// One per slot, in slot order.
    pub fighters: Vec<Fighter>,
    pub dummies: Vec<Dummy>,
    pub rockets: Vec<Rocket>,
    /// Shotgun pellets in flight.
    pub pellets: Vec<Pellet>,
    bullets: Vec<Bullet>,
    /// The module pads, in the map's order ([`Arena::module_pads`]).
    pub pickups: Vec<Pickup>,
    /// Draws what the pads hold ([`crate::pickups`]).
    pad_rng: Rng,
    /// The modules dead carriers dropped, oldest first.
    pub drops: Vec<Drop>,
    /// The intact weapons lying on the floor, oldest first ([`crate::salvage`]).
    pub salvage: Vec<Salvage>,
    /// The ID the next salvage item takes.
    pub next_salvage: u16,
    /// The ammunition dead robots dropped, oldest first ([`crate::ammo`]).
    pub ammo_drops: Vec<AmmoDrop>,
    /// What the last tick did, in order.
    pub events: Vec<Event>,
    tick: u32,
    history: VecDeque<Frame>,
    /// Damage each slot dealt to others this tick.
    dealt: Vec<i32>,
    /// Battery blasts set off and not yet resolved.
    blasts: VecDeque<Blast>,
}

/// The reference fighter box's half extents (units): a robot's centre is its feet plus its height.
#[allow(clippy::cast_precision_loss)]
pub const HALF: [f32; 3] = [
    PLAYER_HALF_EXTENTS.x as f32,
    PLAYER_HALF_EXTENTS.y as f32,
    PLAYER_HALF_EXTENTS.z as f32,
];

impl Session {
    /// One person alone in `arena` ([`Rules::solo`]): the movement and weapon scripts.
    pub fn new(arena: Arena) -> Result<Self, PhysicsError> {
        Self::with_rules(arena, Rules::solo())
    }

    /// A match on the catalogued `map`: its arena for every round, respawn and snapshot.
    pub fn on_map(map: MapId, rules: Rules) -> Result<Self, PhysicsError> {
        Self::create(map.arena(), rules, Some(map))
    }

    /// A match in `arena`, outside the catalog (the scripted moves and test arenas). A
    /// control-point match has at most [`control::MAX_SLOTS`].
    pub fn with_rules(arena: Arena, rules: Rules) -> Result<Self, PhysicsError> {
        Self::create(arena, rules, None)
    }

    fn create(arena: Arena, mut rules: Rules, map: Option<MapId>) -> Result<Self, PhysicsError> {
        if rules.mode == Mode::ControlPoint {
            rules.slots = rules.slots.min(control::MAX_SLOTS);
        }
        let fighters = (0..rules.slots)
            .map(|slot| {
                let pilot = if rules.local && slot == 0 {
                    Pilot::Human { id: LOCAL_PLAYER }
                } else if rules.bots {
                    Pilot::Bot(Box::new(Bot::new(rules.seed, slot, 0)))
                } else {
                    Pilot::Open
                };
                rules.fighter(slot, pilot)
            })
            .collect();
        let pad_rng = Rng::from_state(rules.seed ^ PAD_STREAM);
        Self::open(arena, rules, map, fighters, 0, pad_rng)
    }

    /// The first round in `arena` for `fighters` (one per slot, none of them in a world), from
    /// `tick` on.
    fn open(
        arena: Arena,
        rules: Rules,
        map: Option<MapId>,
        fighters: Vec<Fighter>,
        tick: u32,
        pad_rng: Rng,
    ) -> Result<Self, PhysicsError> {
        let scenery = Scenery::of(&arena);
        let mut statics = scenery.statics(&arena);
        let mut world = World::new(GRAVITY);
        for body in &statics {
            world.add_body(body.clone())?;
        }
        world.set_step_up(Some(STEP_UP));
        // Only the robots meet the map's bounds: shots, hooks and cameras pass.
        statics.extend(map.into_iter().flat_map(MapId::bounds));
        let mechanics = Mechanics::for_match(&statics, match_gravity())?;
        let mut session = Self {
            map,
            next_map: None,
            arena,
            scenery,
            world,
            mechanics,
            rules,
            phase: Phase::Playing {
                ends_at: (rules.time_limit_ticks > 0).then_some(tick + rules.time_limit_ticks),
            },
            control: (rules.mode == Mode::ControlPoint)
                .then(|| ControlPoint::new(control::zone_of(map))),
            fighters,
            dummies: Vec::new(),
            rockets: Vec::new(),
            pellets: Vec::new(),
            acid: Vec::new(),
            bullets: Vec::new(),
            pickups: Vec::new(),
            pad_rng,
            drops: Vec::new(),
            salvage: Vec::new(),
            next_salvage: 0,
            ammo_drops: Vec::new(),
            events: Vec::new(),
            tick,
            history: VecDeque::new(),
            dealt: vec![0; usize::from(rules.slots)],
            blasts: VecDeque::new(),
        };
        session.reset_pickups();
        if tick > 0 {
            // The lifts and belts run on the match's ticks.
            session.adopt_clock(tick)?;
        }
        session.spawn_everyone()?;
        session.dummies = Dummy::spawn_all(&mut session.world, &session.arena.posts)?;
        session.settle_robot_statics(false)?;
        session.record();
        Ok(session)
    }

    /// Ticks run so far.
    #[must_use]
    pub const fn ticks(&self) -> u32 {
        self.tick
    }

    /// The fighter in slot 0: the local person in practice and scripts.
    #[must_use]
    pub fn local(&self) -> &Fighter {
        &self.fighters[0]
    }

    /// `slot`'s team in a control-point match ([`control::team_of`]); `None` in a deathmatch.
    #[must_use]
    pub fn team(&self, slot: u8) -> Option<u8> {
        self.control.map(|_| control::team_of(slot))
    }

    /// Whether `attacker`'s strikes spare `victim`: a teammate's (friendly fire is off in a
    /// control-point match, shooter#59); a robot's own always land.
    fn spared(&self, victim: usize, attacker: Option<usize>) -> bool {
        let (Ok(victim), Some(Ok(attacker))) = (u8::try_from(victim), attacker.map(u8::try_from))
        else {
            return false;
        };
        victim != attacker
            && self.team(victim).is_some()
            && self.team(victim) == self.team(attacker)
    }

    /// The slot person `id` holds.
    #[must_use]
    pub fn slot_of_player(&self, id: u32) -> Option<u8> {
        self.fighters
            .iter()
            .find(|fighter| fighter.human() == Some(id))
            .map(|fighter| fighter.slot)
    }

    /// Every fighter at a spawn point of its own (slot order), at the start of a round; one whose
    /// person is in the builder waits until Ready (D2.i70.11).
    fn spawn_everyone(&mut self) -> Result<(), PhysicsError> {
        let points = self.arena.spawn_points();
        let mut robots = Vec::with_capacity(self.fighters.len());
        for slot in 0..self.fighters.len() {
            let fighter = &mut self.fighters[slot];
            if fighter.pilot == Pilot::Open {
                continue;
            }
            if fighter.intent.edit {
                fighter.respawn_at = Some(self.tick);
                continue;
            }
            robots.push(self.prepare_spawn(slot, points[slot % points.len()])?);
        }
        self.mechanics.start_round(robots)?;
        for slot in 0..self.fighters.len() {
            self.refresh(slot)?;
        }
        Ok(())
    }

    /// Puts `slot`'s fighter's robot in the world as its build, whole, standing at `feet`
    /// (units) facing `yaw`, in place of any robot it had.
    fn spawn_robot(&mut self, slot: usize, feet: [f32; 3], yaw: u16) -> Result<(), PhysicsError> {
        let id = u8::try_from(slot).unwrap_or(u8::MAX);
        let build = self.fighters[slot].build;
        self.mechanics.place(RobotState::at_spawn(
            id,
            build,
            feet,
            mechanics::facing(yaw),
        )?)?;
        self.refresh(slot)
    }

    /// Reads `slot`'s fighter's stance back from its robot (none without one).
    fn refresh(&mut self, slot: usize) -> Result<(), PhysicsError> {
        let id = u8::try_from(slot).unwrap_or(u8::MAX);
        let fighter = &mut self.fighters[slot];
        let (Some(origin), Some(velocity), Some(robot)) = (
            self.mechanics.root(slot),
            self.mechanics.velocity(id),
            self.mechanics.robot(id),
        ) else {
            fighter.stance = None;
            return Ok(());
        };
        let frames = self.mechanics.part_frames(id)?;
        fighter.stance = Some(Stance {
            origin,
            velocity,
            reach: robot.reach,
            footing: self.mechanics.footing(id),
            hitboxes: Hitboxes::posed(&fighter.build, &fighter.parts, &frames),
        });
        Ok(())
    }

    /// Adds `push` (subunits per tick) to `slot`'s robot's velocity: a blast's or a blade's
    /// knockback, on the whole robot.
    fn push(&mut self, slot: usize, push: [i32; 3]) -> Result<(), PhysicsError> {
        let id = u8::try_from(slot).unwrap_or(u8::MAX);
        let (Some(root), Some(moving)) = (
            self.mechanics.root_motion(slot),
            self.mechanics.velocity(id),
        ) else {
            return Ok(());
        };
        let added = per_second(Vec3i::new(push[0], push[1], push[2]));
        let velocity = std::array::from_fn(|axis| moving[axis] + added[axis]);
        self.mechanics.drive(id, velocity, root.angular_velocity)
    }

    /// The robots catch up with the fighters: the dead leave the world and the parts each has
    /// lost come off its bodies; the large ones carried away whole stay physical debris for a
    /// while, destroyed ones shatter ([`Mechanics::break_off`], shooter#75).
    fn settle_robots(&mut self) -> Result<(), PhysicsError> {
        for slot in 0..self.fighters.len() {
            self.salvage_lost(slot)?;
            let id = u8::try_from(slot).unwrap_or(u8::MAX);
            let fighter = &self.fighters[slot];
            if !fighter.alive() {
                if self.mechanics.despawn(id)? {
                    self.fighters[slot].stance = None;
                }
                continue;
            }
            // Never more rounds than its connected magazines hold, however it lost them.
            let magazines = fighter.magazines();
            let fighter = &mut self.fighters[slot];
            fighter.ammo = std::array::from_fn(|index| fighter.ammo[index].min(magazines[index]));
            let fighter = &self.fighters[slot];
            let lost = fighter.parts.lost();
            let intact = fighter
                .parts
                .health()
                .iter()
                .enumerate()
                .filter(|(_, health)| **health > 0)
                .fold(0u32, |mask, (index, _)| mask | (1 << index));
            if self
                .mechanics
                .robot(id)
                .is_some_and(|robot| robot.lost != lost)
                && self.mechanics.break_off(id, lost, intact)?
            {
                self.refresh(slot)?;
            }
        }
        Ok(())
    }

    /// Where something let go at `at` (units) comes to lie: on the first of the arena's surfaces
    /// below it, else where it is.
    fn landing(&self, at: [f32; 3]) -> Vec3i {
        const REACH: f32 = 6_000.0;
        let down = [0.0, -REACH, 0.0];
        let hit = self
            .world
            .cast_ray(at, down, |body| body.0 < FIRST_PLAYER_BODY);
        let [x, y, z] = at;
        whole([x, hit.map_or(y, |hit| y - REACH * hit.fraction), z])
    }

    /// The weapons `slot`'s robot loses this tick with health left lie as salvage where their
    /// parts were, on the ground below them ([`crate::salvage`]): what its robot in the world still
    /// carries and the fighter no longer does (everything when it died), while a round is played
    /// and unless it fell out of the arena. A destroyed weapon leaves nothing.
    fn salvage_lost(&mut self, slot: usize) -> Result<(), PhysicsError> {
        if !matches!(self.phase, Phase::Playing { .. }) {
            return Ok(());
        }
        let id = u8::try_from(slot).unwrap_or(u8::MAX);
        let fighter = &self.fighters[slot];
        let Some(robot) = self.mechanics.robot(id) else {
            return Ok(());
        };
        // A robot rebuilt or respawned is not a loss.
        if robot.build != fighter.build {
            return Ok(());
        }
        let gone = if fighter.alive() {
            fighter.parts.lost()
        } else {
            u32::MAX
        };
        let newly = gone & !robot.lost;
        #[allow(clippy::cast_precision_loss)]
        if newly == 0 || fighter.feet()[1] < KILL_HEIGHT_UNITS as f32 {
            return Ok(());
        }
        let frames = self.mechanics.part_frames(id)?;
        let mut fresh = Vec::new();
        for (index, part) in fighter.build.parts().iter().enumerate() {
            let health = fighter.parts.health()[index];
            let weapon = BETA
                .part_type(part.kind)
                .is_some_and(|kind| matches!(kind.kind, Kind::Weapon(_)));
            if newly & (1 << index) == 0 || health == 0 || !weapon {
                continue;
            }
            let Some((_, frame)) = frames.iter().find(|(id, _)| *id == part.id) else {
                continue;
            };
            let at = self.landing(frame.position);
            fresh.push((part.kind, health, part.modification, at));
        }
        for (kind, health, modification, at) in fresh {
            self.drop_salvage(kind, health, modification, at, id);
        }
        Ok(())
    }

    /// A salvage item of `kind` with `health` and `modification` lies at `at`, off `from`'s
    /// robot; past [`salvage::MAX_ITEMS`] the oldest goes.
    fn drop_salvage(
        &mut self,
        kind: crate::robot::PartTypeId,
        health: u16,
        modification: Option<crate::robot::ModId>,
        at: Vec3i,
        from: u8,
    ) {
        let id = self.add_part(kind, health, modification, at, from, None);
        self.limit_floor();
        self.events.push(Event::SalvageDropped { id, from });
    }

    fn add_part(
        &mut self,
        kind: crate::robot::PartTypeId,
        health: u16,
        modification: Option<crate::robot::ModId>,
        at: Vec3i,
        from: u8,
        carrier: Option<u8>,
    ) -> u16 {
        // Carried IDs may survive a full lap of the drop sequence.
        while self.salvage.iter().any(|i| i.id == self.next_salvage) {
            self.next_salvage = self.next_salvage.wrapping_add(1);
        }
        let id = self.next_salvage;
        self.next_salvage = self.next_salvage.wrapping_add(1);
        self.salvage.push(Salvage {
            carrier,
            bag_slot: carrier
                .and_then(|owner| salvage::vacant(&self.salvage, owner))
                .unwrap_or_default(),
            install: None,
            id,
            kind,
            health,
            modification,
            at,
            from,
            expires_in: salvage::LIFETIME_TICKS,
        });
        id
    }

    // A shared refill beat needs no additional snapshot timers. Unclaimed
    // stock keeps its ID so an open rebuild menu never loses its selection.
    fn stock_stations(&mut self) {
        let Some(map) = self.map else { return };
        for index in 0..self.arena.stations.len() {
            let station = self.arena.stations[index];
            let at = station.approach(Some(map));
            if self
                .salvage
                .iter()
                .any(|item| item.loose() && item.at == at)
            {
                continue;
            }
            let kind = station.weapon(self.arena.half_size);
            self.add_part(kind.id, kind.health, None, at, salvage::STATION_STOCK, None);
        }
    }

    fn limit_floor(&mut self) {
        let dropped = |i: &&Salvage| i.loose() && i.from != salvage::STATION_STOCK;
        while self.salvage.iter().filter(dropped).count() > salvage::MAX_ITEMS {
            let oldest = self
                .salvage
                .iter()
                .enumerate()
                .filter(|(_, i)| dropped(i))
                .min_by_key(|(_, i)| i.expires_in)
                .expect("excess loose parts")
                .0;
            self.salvage.remove(oldest);
        }
    }

    fn release_inventory(&mut self, slot: usize) {
        let f = &self.fighters[slot];
        let at = self.landing(f.center());
        for item in &mut self.salvage {
            if item.carrier == Some(f.slot) {
                item.release(at);
            }
        }
        self.limit_floor();
    }

    /// One tick of the dropped ammunition, after the salvage ([`crate::ammo`]): each drop, oldest
    /// first, goes to the living robots within reach with room for some of it, the nearest first
    /// (then the lowest slot), each taking what fits; an emptied drop is gone, the rest lies a
    /// tick less.
    fn run_ammo(&mut self) {
        let mut index = 0;
        while index < self.ammo_drops.len() {
            let mut takers: Vec<(i64, u8)> = self
                .fighters
                .iter()
                .filter(|fighter| fighter.alive())
                .filter_map(|fighter| {
                    Some((
                        self.ammo_drops[index].reach(whole(fighter.feet()))?,
                        fighter.slot,
                    ))
                })
                .collect();
            takers.sort_unstable();
            for (_, slot) in takers {
                let fighter = &mut self.fighters[usize::from(slot)];
                let capacity = fighter.magazines();
                let drop = &mut self.ammo_drops[index];
                let rounds = ammo::refill(&mut fighter.ammo, capacity, drop);
                if rounds.iter().any(|moved| *moved > 0) {
                    self.events.push(Event::AmmoTaken {
                        slot,
                        from: drop.from,
                        rounds,
                    });
                }
            }
            let drop = &mut self.ammo_drops[index];
            drop.expires_in -= 1;
            if drop.rounds.iter().all(|left| *left == 0) || drop.expires_in == 0 {
                self.ammo_drops.remove(index);
            } else {
                index += 1;
            }
        }
    }

    /// One tick of the resupply stations, after the dropped ammunition ([`crate::resupply`]):
    /// every living robot standing still claims the nearest station in reach whose resource it
    /// has room for; each station serves its nearest claimant (then the lowest slot), which
    /// gets that tick's refill. Every other robot is served by none.
    fn run_resupply(&mut self) {
        let stations = self.arena.stations.clone();
        let claims: Vec<(usize, i64, u8)> = self
            .fighters
            .iter()
            .filter(|fighter| fighter.alive() && fighter.stands_still())
            .filter_map(|fighter| {
                let feet = whole(fighter.feet());
                let stores = fighter.stores();
                stations
                    .iter()
                    .enumerate()
                    .filter(|(_, station)| resupply::room(&stores, station.resource))
                    .filter_map(|(index, station)| Some((index, station.reach(feet)?)))
                    .min_by_key(|&(index, distance)| (distance, index))
                    .map(|(index, distance)| (index, distance, fighter.slot))
            })
            .collect();
        let previous: Vec<Option<Resupplying>> = self
            .fighters
            .iter()
            .map(|fighter| fighter.resupply)
            .collect();
        for fighter in &mut self.fighters {
            fighter.resupply = None;
        }
        for (index, station) in stations.iter().enumerate() {
            let Some(&(_, _, slot)) = claims
                .iter()
                .filter(|claim| claim.0 == index)
                .min_by_key(|claim| (claim.1, claim.2))
            else {
                continue;
            };
            let id = u8::try_from(index).unwrap_or(u8::MAX);
            let served = match previous[usize::from(slot)] {
                Some(last) if last.station == id => last.served.saturating_add(1),
                _ => 1,
            };
            let fighter = &mut self.fighters[usize::from(slot)];
            let mut stores = fighter.stores();
            resupply::refill(&mut stores, station.resource, served);
            fighter.energy = stores.energy;
            fighter.fuel = stores.fuel;
            fighter.ammo = stores.ammo;
            fighter.resupply = Some(Resupplying {
                station: id,
                served,
            });
        }
    }

    fn refit(&mut self, slot: u8, build: Assembly, parts: PartDamage) -> Result<(), PhysicsError> {
        let index = usize::from(slot);
        let fighter = &mut self.fighters[index];
        let magazines = fighter.magazines();
        let mut tubes = 0;
        for (i, p) in build.parts().iter().enumerate() {
            if let Some(old) = fighter.build.parts().iter().position(|old| old.id == p.id) {
                tubes |= ((fighter.arsenal.tubes >> old) & 1) << i;
            }
        }
        fighter.arsenal.tubes = tubes;
        fighter.arsenal.retain_loads(|id| {
            build.part(id).is_some_and(|new| {
                fighter
                    .build
                    .part(id)
                    .is_some_and(|old| old.kind == new.kind)
            })
        });
        let started = mechanics::load(&fighter.build, |_| true);
        fighter
            .started_kg
            .get_or_insert(u16::try_from(started).unwrap_or(u16::MAX));
        fighter.build = build;
        fighter.parts = parts;
        fighter.repair = None;
        fighter.ammo = ammo::shrink(magazines, fighter.magazines(), fighter.ammo);
        let pool = fighter.pool();
        fighter.energy = fighter.energy.min(pool.capacity);
        fighter.fuel = fighter.fuel.min(pool.fuel);
        if !parts.holdable(&build, fighter.arsenal.held) {
            fighter.arsenal.held = fighter.first_weapon();
        }
        self.mechanics.refit(slot, build, parts.lost())?;
        self.refresh(index)
    }

    /// One tick of the salvage, after the pads ([`crate::salvage`]): every living robot that
    /// pressed salvage claims its nearest item in reach; each claimed item, in list order, goes
    /// to its nearest claimant (then the lowest slot), which mounts it ([`salvage::plan`]) or is
    /// refused; then every item left lies a tick less.
    fn run_salvage(&mut self) -> Result<(), PhysicsError> {
        use salvage::Rebuild;
        // A claimed item rides the robot, but contributes nothing until the latch closes.
        let busy: Vec<_> = self
            .salvage
            .iter()
            .filter_map(|s| s.install.map(|i| i.slot))
            .collect();
        for index in (0..self.salvage.len()).rev() {
            let Some(mut install) = self.salvage[index].install else {
                continue;
            };
            let fighter = &self.fighters[usize::from(install.slot)];
            let at = self.landing(fighter.center());
            let item = &mut self.salvage[index];
            item.at = at;
            let (build, parts) = salvage::connected(&fighter.build, &fighter.parts);
            if !fighter.alive() || build.part(PartId(install.at.parent)).is_none() {
                item.install = None;
                continue;
            }
            install.remaining -= 1;
            if install.remaining > 0 {
                item.install = Some(install);
                continue;
            }
            item.install = None;
            let Some(mounted) = salvage::mount_at(&build, &parts, item, install.at) else {
                continue;
            };
            let id = item.id;
            self.salvage.remove(index);
            self.refit(install.slot, mounted.build, mounted.parts)?;
            self.events.push(Event::SalvageTaken {
                slot: install.slot,
                id,
                part: mounted.part,
            });
        }
        let claims: Vec<(usize, i64, u8)> = self
            .fighters
            .iter()
            .filter(|fighter| fighter.alive() && !busy.contains(&fighter.slot))
            .filter_map(|fighter| {
                let feet = whole(fighter.feet());
                let index = match fighter.intent.rebuild {
                    Some(Rebuild::Mount { item, .. }) if !self.retrieving(item) => {
                        self.salvage.iter().position(|s| s.id == item)?
                    }
                    Some(Rebuild::Collect)
                        if salvage::carried(&self.salvage, fighter.slot) < salvage::CAPACITY =>
                    {
                        salvage::nearest_available(&self.salvage, feet, |id| !self.retrieving(id))?
                    }
                    None if fighter.intent.salvage => {
                        salvage::nearest_available(&self.salvage, feet, |id| !self.retrieving(id))?
                    }
                    _ => return None,
                };
                let item = &self.salvage[index];
                let distance = if item.carrier == Some(fighter.slot) {
                    0
                } else {
                    item.reach(feet)?
                };
                Some((index, distance, fighter.slot))
            })
            .collect();
        let mut taken = Vec::new();
        let mut released = Vec::new();
        for index in 0..self.salvage.len() {
            let Some(&(_, _, slot)) = claims
                .iter()
                .filter(|claim| claim.0 == index)
                .min_by_key(|claim| (claim.1, claim.2))
            else {
                continue;
            };
            let item = self.salvage[index];
            let fighter = &self.fighters[usize::from(slot)];
            if fighter.intent.rebuild == Some(Rebuild::Collect) {
                if let Some(position) = salvage::vacant(&self.salvage, slot) {
                    self.salvage[index].claim_stock(slot);
                    self.salvage[index].bag_slot = position;
                    self.salvage[index].carrier = Some(slot);
                }
                continue;
            }
            let held = Some(fighter.arsenal.held.part);
            let requested = match fighter.intent.rebuild {
                Some(Rebuild::Mount { at, .. }) => {
                    let (build, parts) = salvage::connected(&fighter.build, &fighter.parts);
                    salvage::mount_at(&build, &parts, &item, at)
                }
                _ => salvage::plan(&fighter.build, &fighter.parts, held, &item),
            };
            let Some(mounted) = requested else {
                self.events
                    .push(Event::SalvageRefused { slot, id: item.id });
                continue;
            };
            if let Some(Rebuild::Mount { at, .. }) = fighter.intent.rebuild {
                self.salvage[index].claim_stock(slot);
                self.salvage[index].carrier = None;
                self.salvage[index].bag_slot = 0;
                self.salvage[index].install = Some(salvage::Install {
                    slot,
                    at,
                    remaining: salvage::INSTALL_TICKS,
                });
                continue;
            }
            let at = self.landing(fighter.center());
            self.refit(slot, mounted.build, mounted.parts)?;
            let fighter = &mut self.fighters[usize::from(slot)];
            if let Some(weapon) = item.weapon()
                && mounted.replaced.is_some()
            {
                // The weapon taken in place of the held one is held.
                fighter.arsenal.held = Instance {
                    part: mounted.part,
                    weapon,
                };
            }

            taken.push(index);
            if let Some(replaced) = mounted.replaced {
                released.push((replaced, at, slot));
            }
            self.events.push(Event::SalvageTaken {
                slot,
                id: item.id,
                part: mounted.part,
            });
        }
        for index in 0..self.fighters.len() {
            let fighter = &self.fighters[index];
            if fighter.alive()
                && !busy.contains(&fighter.slot)
                && let Some(Rebuild::Drop(id) | Rebuild::Store(id)) = fighter.intent.rebuild
                && (!matches!(fighter.intent.rebuild, Some(Rebuild::Store(_)))
                    || salvage::carried(&self.salvage, fighter.slot) < salvage::CAPACITY)
                && let (live, damage) = salvage::connected(&fighter.build, &fighter.parts)
                && let Some((build, parts, health)) = salvage::detach(&live, &damage, id)
                && let Some(part) = fighter.build.part(id)
            {
                let slot = fighter.slot;
                let at = self.landing(fighter.center());
                if matches!(fighter.intent.rebuild, Some(Rebuild::Store(_))) {
                    self.add_part(part.kind, health, part.modification, at, slot, Some(slot));
                } else {
                    released.push(((part.kind, health, part.modification), at, slot));
                }
                self.refit(slot, build, parts)?;
            } else if fighter.alive()
                && let Some(Rebuild::Discard(id)) = fighter.intent.rebuild
                && let Some(index) = self
                    .salvage
                    .iter()
                    .position(|i| i.id == id && i.carrier == Some(fighter.slot))
            {
                let at = self.landing(fighter.center());
                self.salvage[index].release(at);
                self.events.push(Event::SalvageDropped {
                    id,
                    from: fighter.slot,
                });
            }
        }
        for index in taken.into_iter().rev() {
            self.salvage.remove(index);
        }
        for item in &mut self.salvage {
            if item.loose() && item.from != salvage::STATION_STOCK {
                item.expires_in -= 1;
            }
        }
        self.salvage.retain(|item| item.expires_in > 0);
        self.limit_floor();
        // A weapon let go of to make room lies at the robot's feet, never discarded.
        for ((kind, health, modification), at, slot) in released {
            self.drop_salvage(kind, health, modification, at, slot);
        }
        Ok(())
    }

    /// The arena catches up with its placeables ([`crate::scenery`]): each one that broke (or
    /// came back whole) this tick takes its new pieces in the arena and the physics world (the
    /// robots' world in [`Session::settle_robot_statics`]), and a hook set on one that broke lets
    /// go. Last in the tick, like the robots' changes: from the next tick on every query meets
    /// the new pieces. Whether any placeable changed.
    fn settle_scenery(&mut self) -> Result<bool, PhysicsError> {
        let changed = self.scenery.settle(&mut self.arena);
        if changed.is_empty() {
            return Ok(false);
        }
        for &index in &changed {
            for id in self.scenery.body_ids(index) {
                self.world.remove_body(id);
            }
            for body in self.scenery.bodies(&self.arena, index) {
                self.world.add_body(body)?;
            }
            if self.scenery.placeables()[index].broken() {
                for fighter in &mut self.fighters {
                    if fighter.hook.is_some_and(|hook| {
                        hook.target == MagneticTarget::Arena
                            && self.scenery.holds(&self.arena, index, hook.anchor_units())
                    }) {
                        fighter.hook = None;
                    }
                }
            }
        }
        Ok(true)
    }

    /// The robots' statics: the arena's pieces as they stand ([`Scenery::statics`]) and, after
    /// them in post order, every standing target dummy as a fixed box of its size where its
    /// body is, then the map's bounds ([`MapId::bounds`]). The dummies walk in the physics world ([`crate::dummies`]); the robots meet them
    /// here, so a robot driving or rolling into one stops against it as against cover.
    fn robot_statics(&self) -> Vec<crate::physics::RigidBody> {
        let mut statics = self.scenery.statics(&self.arena);
        statics.extend(self.dummies.iter().filter_map(|dummy| {
            let body = self.world.body(dummy.body)?;
            Some(crate::physics::RigidBody::fixed(
                dummy.body,
                body.position(),
                PLAYER_HALF_EXTENTS,
            ))
        }));
        statics.extend(self.map.into_iter().flat_map(MapId::bounds));
        statics
    }

    /// The robots' world catches up with the arena and the dummies ([`Session::robot_statics`]):
    /// when a placeable broke or came back, or a dummy went down, came back or walked, it is
    /// rebuilt on the new statics with the robots standing as they stood
    /// ([`Mechanics::reshape`]), so the host, a predicting client and a replay continue alike.
    /// Last in the tick, like the robots' own changes.
    fn settle_robot_statics(&mut self, scenery_changed: bool) -> Result<(), PhysicsError> {
        if !scenery_changed && self.dummies.is_empty() {
            return Ok(());
        }
        let statics = self.robot_statics();
        if statics.as_slice() == self.mechanics.statics() {
            return Ok(());
        }
        self.mechanics.reshape(&statics)
    }

    /// The host's word on the arena's placeables (a snapshot's [`crate::Snapshot::scenery`]),
    /// for a predicting client: they stand as the host has them from here on.
    ///
    /// # Errors
    ///
    /// If the state names placeables this map does not break, or the physics world refuses the
    /// new pieces.
    pub fn adopt_scenery(&mut self, state: &[PlaceableState]) -> Result<(), PhysicsError> {
        self.scenery.adopt(state).map_err(crate::physics::error)?;
        let changed = self.settle_scenery()?;
        self.settle_robot_statics(changed)
    }

    /// The lifts and belts go on to `clock` ([`crate::machinery`]): the lifts stand there in
    /// every world.
    fn set_clock(
        &mut self,
        clock: u32,
        carriers: Vec<crate::machinery::Carrier>,
    ) -> Result<(), PhysicsError> {
        let stood: Vec<_> = self.arena.machinery.bodies().collect();
        self.arena.machinery.clock = clock;
        let stand: Vec<_> = self.arena.machinery.bodies().collect();
        for (body, stood) in stand.iter().zip(&stood) {
            if body != stood {
                self.world.move_fixed(body)?;
            }
        }
        self.mechanics.run_machinery(&stand, carriers)
    }

    /// The machinery's tick, before the robots step: what lies on a deck goes along, and a hook
    /// on a lift that moves lets go.
    fn run_machinery(&mut self) -> Result<(), PhysicsError> {
        let machinery = &self.arena.machinery;
        if machinery.is_empty() {
            return Ok(());
        }
        for at in (self.drops.iter_mut().map(|drop| &mut drop.center))
            .chain(self.ammo_drops.iter_mut().map(|drop| &mut drop.at))
            .chain(self.salvage.iter_mut().map(|item| &mut item.at))
        {
            *at = machinery.carried(*at);
        }
        for fighter in &mut self.fighters {
            if fighter.hook.is_some_and(|hook| {
                hook.target == MagneticTarget::Arena && machinery.sheds(hook.anchor_units())
            }) {
                fighter.hook = None;
            }
        }
        let carriers = machinery.carriers();
        self.set_clock(machinery.clock.wrapping_add(1), carriers)
    }

    /// The machinery stands as it does on the host at `clock`, the tick of the snapshot a
    /// predicting client resumes from.
    ///
    /// # Errors
    ///
    /// If the physics world refuses a lift where it stands.
    pub fn adopt_clock(&mut self, clock: u32) -> Result<(), PhysicsError> {
        if self.arena.machinery.is_empty() || self.arena.machinery.clock == clock {
            return Ok(());
        }
        self.set_clock(clock, Vec::new())
    }

    fn prepare_spawn(&mut self, slot: usize, at: Spawn) -> Result<RobotState, PhysicsError> {
        let fighter = &mut self.fighters[slot];
        fighter.motion = Motion::default();
        fighter.build = fighter.configured;
        fighter.started_kg = None;
        fighter.hook = None;
        fighter.carried = None;
        fighter.destruct = None;
        // Respawn restores the configured build whole (D2.i70.8), with no repair under way.
        fighter.parts = PartDamage::fresh(&fighter.build);
        fighter.repair = None;
        fighter.arsenal = Arsenal::holding(fighter.first_weapon());
        fighter.provision(&self.arena.stations);
        fighter.respawn_at = None;
        fighter.intent = Intent {
            yaw: at.yaw,
            ..Intent::IDLE
        };
        if let Pilot::Bot(bot) = &mut fighter.pilot {
            bot.spawned(at.yaw);
        }
        self.events.push(Event::Spawned {
            slot: fighter.slot,
            yaw: at.yaw,
        });
        #[allow(clippy::cast_precision_loss)]
        let feet = [at.feet.x, at.feet.y, at.feet.z].map(|axis| axis as f32);
        RobotState::at_spawn(fighter.slot, fighter.build, feet, mechanics::facing(at.yaw))
    }

    fn spawn(&mut self, slot: usize, at: Spawn) -> Result<(), PhysicsError> {
        let robot = self.prepare_spawn(slot, at)?;
        // What its last life left lying about retires with it (shooter#75).
        self.mechanics.clear_debris(robot.slot)?;
        self.mechanics.place(robot)?;
        self.refresh(slot)
    }

    /// Puts `slot`'s living fighter's robot standing at rest at `feet` (units), facing its yaw:
    /// scripts and tests placing a fighter.
    ///
    /// # Errors
    ///
    /// If the physics world refuses the robot.
    pub fn stand(&mut self, slot: u8, feet: [f32; 3]) -> Result<(), PhysicsError> {
        let slot = usize::from(slot);
        self.fighters[slot].respawn_at = None;
        let yaw = self.fighters[slot].intent.yaw;
        self.spawn_robot(slot, feet, yaw)
    }

    /// `slot`'s fighter is `build` this life, whole, its robot rebuilt where it stands (practice
    /// and scripts; a hosted fighter changes build only at a spawn, [`Session::configure`]).
    ///
    /// # Errors
    ///
    /// If the physics world refuses the robot.
    pub fn rebuild(&mut self, slot: u8, build: Assembly) -> Result<(), PhysicsError> {
        let slot = usize::from(slot);
        let fighter = &mut self.fighters[slot];
        fighter.rebuild(build);
        if !fighter.alive() {
            return Ok(());
        }
        let (feet, yaw) = (fighter.feet(), fighter.intent.yaw);
        self.spawn_robot(slot, feet, yaw)
    }

    /// The spawn point farthest from every other living fighter (the first one when alone).
    fn spawn_point_for(&self, slot: usize) -> Spawn {
        let points = self.arena.spawn_points();
        let others: Vec<Vec3i> = self
            .fighters
            .iter()
            .filter(|fighter| usize::from(fighter.slot) != slot && fighter.alive())
            .map(|fighter| whole(fighter.center()))
            .collect();
        let room = |point: &Spawn| {
            others
                .iter()
                .map(|other| {
                    let d = [
                        i64::from(other.x - point.feet.x),
                        i64::from(other.y - point.feet.y),
                        i64::from(other.z - point.feet.z),
                    ];
                    d.iter().map(|axis| axis * axis).sum::<i64>()
                })
                .min()
                .unwrap_or(i64::MAX)
        };
        let mut best = points[0];
        let mut best_room = room(&best);
        for point in &points[1..] {
            let room = room(point);
            if room > best_room {
                best = *point;
                best_room = room;
            }
        }
        best
    }

    /// Person `id` takes a slot: an open one, else the first bot's. Returns the slot, or `None`
    /// when people hold every slot.
    pub fn join(&mut self, id: u32) -> Result<Option<u8>, PhysicsError> {
        if let Some(slot) = self.slot_of_player(id) {
            return Ok(Some(slot));
        }
        let Some(slot) = self
            .fighters
            .iter()
            .position(|fighter| fighter.pilot == Pilot::Open)
            .or_else(|| {
                self.fighters
                    .iter()
                    .position(|fighter| matches!(fighter.pilot, Pilot::Bot(_)))
            })
        else {
            return Ok(None);
        };
        self.replace_pilot(slot, Pilot::Human { id })?;
        Ok(u8::try_from(slot).ok())
    }

    /// Person `id` leaves: a bot takes the slot (or it opens). Whether `id` held one.
    pub fn leave(&mut self, id: u32) -> Result<bool, PhysicsError> {
        let Some(slot) = self.slot_of_player(id) else {
            return Ok(false);
        };
        let slot = usize::from(slot);
        let pilot = if self.rules.bots {
            Pilot::Bot(Box::new(Bot::new(
                self.rules.seed,
                self.fighters[slot].slot,
                self.tick,
            )))
        } else {
            Pilot::Open
        };
        self.replace_pilot(slot, pilot)?;
        Ok(true)
    }

    fn replace_pilot(&mut self, slot: usize, pilot: Pilot) -> Result<(), PhysicsError> {
        for f in &mut self.fighters {
            if matches!(f.hook,Some(Hook{target:MagneticTarget::Robot{slot:other,..},..}) if usize::from(other)==slot)
            {
                f.hook = None;
            }
        }
        self.mechanics
            .despawn(u8::try_from(slot).unwrap_or(u8::MAX))?;
        self.release_inventory(slot);
        let fighter = &mut self.fighters[slot];
        for item in &mut self.salvage {
            if item.install.is_some_and(|i| i.slot == fighter.slot) {
                item.install = None;
            }
        }
        let open = pilot == Pilot::Open;
        *fighter = self.rules.fighter(fighter.slot, pilot);
        if !open {
            let at = self.spawn_point_for(slot);
            self.spawn(slot, at)?;
        }
        Ok(())
    }

    /// Puts `slot`'s fighter alive with its robot in the exact state `robot` (its build and
    /// lost parts included, whatever slot it was in): a client resuming its prediction from a
    /// snapshot (its part damage is the caller's to set first, matching the robot's lost
    /// parts).
    ///
    /// # Errors
    ///
    /// If the robot's bodies do not match its build or the world refuses one.
    pub fn place(
        &mut self,
        slot: u8,
        robot: &RobotState,
        motion: Motion,
        held: Instance,
        hook: Option<Hook>,
    ) -> Result<(), PhysicsError> {
        self.mechanics.place(RobotState {
            slot,
            ..robot.clone()
        })?;
        let fighter = &mut self.fighters[usize::from(slot)];
        fighter.build = robot.build;
        fighter.motion = motion;
        fighter.arsenal.held = held;
        fighter.hook = hook;
        fighter.respawn_at = None;
        self.refresh(usize::from(slot))
    }

    /// Puts the match's physical debris in the exact state `debris` (a snapshot's): a client
    /// resuming its prediction among the pieces the host has.
    ///
    /// # Errors
    ///
    /// If there are more pieces than [`mechanics::MAX_DEBRIS`] or the world refuses one.
    pub fn place_debris(&mut self, debris: &[mechanics::DebrisState]) -> Result<(), PhysicsError> {
        self.mechanics.place_debris(debris)?;
        for slot in 0..self.fighters.len() {
            self.refresh(slot)?;
        }
        Ok(())
    }

    /// Sets `slot`'s living robot moving at `velocity` (units a second) as one whole, as a
    /// launch would: scripts and tests staging a collision.
    ///
    /// # Errors
    ///
    /// If the physics world refuses the velocity.
    pub fn launch(&mut self, slot: u8, velocity: [f32; 3]) -> Result<(), PhysicsError> {
        let Some(root) = self.mechanics.root_motion(usize::from(slot)) else {
            return Ok(());
        };
        self.mechanics
            .drive(slot, velocity, root.angular_velocity)?;
        self.refresh(usize::from(slot))
    }

    /// Queues one tick of person `id`'s controls; the fighter applies one queued input per tick.
    /// Whether `id` holds a slot.
    pub fn queue(&mut self, id: u32, input: Input) -> bool {
        let Some(slot) = self.slot_of_player(id) else {
            return false;
        };
        let inputs = &mut self.fighters[usize::from(slot)].inputs;
        if inputs.len() >= MAX_QUEUED_INPUTS {
            inputs.pop_front();
        }
        inputs.push_back(input);
        true
    }

    /// Names person `id`'s fighter `raw`, sanitized ([`crate::names::sanitize`]; nothing left
    /// keeps the old name). Whether `id` holds a slot.
    pub fn rename(&mut self, id: u32, raw: &str) -> bool {
        let Some(slot) = self.slot_of_player(id) else {
            return false;
        };
        if let Some(name) = crate::names::sanitize(raw) {
            self.fighters[usize::from(slot)].name = Some(name);
        }
        true
    }

    /// Person `id`'s robot comes back as `build` at its next spawn; the robot alive now keeps
    /// its build (D2.i46.7), unless it has not played yet: a robot that has applied no input
    /// since its person joined is still being set up (the builder before the match,
    /// D2.i70.11) and is `build` at once, whole. `build` is validated
    /// ([`crate::robot::Catalog::validate`]). Whether `id` holds a slot.
    pub fn configure(&mut self, id: u32, build: Assembly) -> bool {
        let Some(slot) = self.slot_of_player(id) else {
            return false;
        };
        let fighter = &mut self.fighters[usize::from(slot)];
        fighter.configured = build;
        if fighter.alive() && fighter.ack == 0 && fighter.build != build {
            // A robot the world refuses (never, for a validated build) stays as it was.
            if self.rebuild(slot, build).is_err() {
                return true;
            }
            let fighter = &mut self.fighters[usize::from(slot)];
            fighter.arsenal = Arsenal::holding(fighter.first_weapon());
            fighter.provision(&self.arena.stations);
        }
        true
    }

    /// One tick for the local person (slot 0) holding `intent`, seeing the others as they are now.
    /// `intent` as the default layout would send it for the robot in `slot`: unless it already
    /// commands motors, its movement keys through the robot's preset layout
    /// ([`crate::bindings::Bindings::preset`]), as bots do. For scripts and tests that play
    /// the default layout.
    #[must_use]
    pub fn with_preset(&self, slot: u8, intent: Intent) -> Intent {
        if intent.motors != crate::bindings::Motors::REST {
            return intent;
        }
        Intent {
            motors: preset_motors(&self.mechanics, slot, intent),
            ..intent
        }
    }

    pub fn tick(&mut self, intent: Intent) -> Result<StepReport, PhysicsError> {
        self.tick_observed(intent, &mut |_| {})
    }

    /// The same local tick as [`Self::tick`], reporting the bounds of input/bot decisions
    /// and the two physics worlds' steps to the caller.
    pub fn tick_observed(
        &mut self,
        intent: Intent,
        observe: &mut dyn FnMut(StepBoundary),
    ) -> Result<StepReport, PhysicsError> {
        let input = Input {
            sequence: self.fighters[0].ack.wrapping_add(1),
            intent,
            view_tick: self.tick,
        };
        self.queue(LOCAL_PLAYER, input);
        self.step_observed(observe)
    }

    /// One tick at [`crate::TICK_HZ`]: people apply their next input and bots think;
    /// everyone moves, the dummies walk, weapons fire, rockets fly and explode, the world
    /// steps, the fallen die, and the round may end. Reports on slot 0.
    pub fn step(&mut self) -> Result<StepReport, PhysicsError> {
        self.step_observed(&mut |_| {})
    }

    fn step_observed(
        &mut self,
        observe: &mut dyn FnMut(StepBoundary),
    ) -> Result<StepReport, PhysicsError> {
        self.events.clear();
        self.dealt.iter_mut().for_each(|dealt| *dealt = 0);
        // Debris that retired last tick leaves before anything moves a body.
        self.mechanics.retire_debris()?;
        if let Phase::Intermission { restarts_at, .. } = self.phase
            && self.tick >= restarts_at
        {
            match self.next_map.take().filter(|&map| self.map != Some(map)) {
                Some(map) => self.move_to(map)?,
                None => self.restart()?,
            }
        }
        let playing = matches!(self.phase, Phase::Playing { .. });

        observe(StepBoundary::DecisionsStart);
        self.decide();
        observe(StepBoundary::DecisionsEnd);
        for slot in 0..self.fighters.len() {
            let fighter = &self.fighters[slot];
            // In the builder (Edit Robot held), it waits until Ready, however long (D2.i70.11).
            if let Some(at) = fighter.respawn_at
                && playing
                && self.tick >= at
                && !fighter.intent.edit
            {
                let point = self.spawn_point_for(slot);
                self.spawn(slot, point)?;
            }
        }
        // Self-destruct presses arm or cancel a countdown ([`crate::destruct`]).
        self.arm_destructs(playing);

        let mut moves = crate::player::Moves::default();
        // Each robot's electricity before its first request: what the tick used of it.
        let starts: Vec<(u32, u32)> = self
            .fighters
            .iter()
            .map(|fighter| (fighter.energy, fighter.fuel))
            .collect();
        // Where each person whose joints track the aim this tick (shooter#132) has the camera's
        // target, among the others as they saw them: what those joints turn toward.
        let aim_points: Vec<Option<aim::Point>> = (0..self.fighters.len())
            .map(|slot| {
                let fighter = &self.fighters[slot];
                (playing && fighter.alive() && fighter.intent.motors.tracking())
                    .then(|| self.aim_point(slot))
            })
            .collect();
        // How far the movement drive leans each robot on legs toward its camera's target
        // (shooter#244); level between rounds.
        let leans: Vec<i16> = (0..self.fighters.len())
            .map(|slot| {
                let fighter = &self.fighters[slot];
                match fighter.stance.as_ref() {
                    Some(stance)
                        if playing
                            && fighter.alive()
                            && fighter.connected_leg()
                            && fighter.tracking_arm().is_none() =>
                    {
                        // Against the arena alone, so a predicting client, which has no
                        // others, leans its robot as the host does.
                        let point = aim::aimed_from(
                            fighter.intent.first_person,
                            &self.world,
                            fighter.eye(),
                            None,
                            fighter.intent.yaw,
                            fighter.intent.pitch,
                            body_of(fighter.slot),
                            |hit| slot_of(hit).is_none(),
                            std::iter::empty(),
                        )
                        .target
                        .end;
                        lean(stance.origin.position, fighter.intent.pitch, point)
                    }
                    _ => 0,
                }
            })
            .collect();
        // Ground traction must not cancel the incoming half of a magnetic pull.
        let mut towed = vec![false; self.fighters.len()];
        for f in &self.fighters {
            if let Some(Hook {
                target: MagneticTarget::Robot { slot, .. },
                ..
            }) = f.hook
                && f.intent.grapple
                && self.fighters.len() > 1
                && let Some(towed) = towed.get_mut(usize::from(slot))
            {
                *towed = true;
            }
        }
        // What each robot's motors are told this tick, by slot.
        let mut motors: Vec<Option<Controls>> = vec![None; self.fighters.len()];
        for (slot, fighter) in self.fighters.iter_mut().enumerate() {
            if !fighter.alive() {
                continue;
            }
            let Some(stance) = fighter.stance.as_ref() else {
                continue;
            };
            let hooked = towed[slot]
                || fighter
                    .hook
                    .is_some_and(|h| !matches!(h.target, MagneticTarget::Weapon { .. }));
            // A robot without a connected leg moves on its own wheels and tracks under the tank
            // drive (shooter#250, Atlas D2.i250.1; on its own motors since shooter#58 before it):
            // its locomotion pays for its driving, a jump press fires the thrusters it carries and
            // nothing else, and the arena's jump pads throw it. The movement drive below carries
            // the robots with a connected leg.
            if !fighter.connected_leg() {
                let id = u8::try_from(slot).unwrap_or(u8::MAX);
                let intent = if playing {
                    fighter.intent
                } else {
                    Intent {
                        yaw: fighter.intent.yaw,
                        pitch: fighter.intent.pitch,
                        ..Intent::IDLE
                    }
                };
                let footing = Footing {
                    velocity: per_tick(stance.velocity),
                    // Right after a rebuild (a client placing its robot) its contacts are not
                    // known until it steps: the scenery under its feet stands for them, as for the
                    // drive's robots.
                    grounded: stance.footing.feet || on_ground(&self.world, stance),
                    feet: whole(stance.feet()),
                };
                let (thrust, boosted) = pickups::jump(fighter.carried, fighter.energy);
                let launch = fighter.motion.act(
                    &self.arena,
                    intent,
                    footing,
                    hooked,
                    boosted.then_some(thrust),
                );
                let carried = fighter.load();
                if let Some(robot) = self.mechanics.robot(id) {
                    let commanded = if playing {
                        fighter.intent.motors
                    } else {
                        crate::bindings::Motors::REST
                    };
                    let commanded = match aim_points[slot] {
                        Some(point) => {
                            let hitboxes = fighter.hitboxes();
                            commanded.resolved(|part| {
                                aim::track(
                                    &fighter.build,
                                    &hitboxes,
                                    part,
                                    |joint| self.mechanics.joint(id, joint),
                                    point,
                                    (fighter.intent.yaw, fighter.intent.pitch),
                                )
                                .map(crate::mechanics::Command::Angle)
                            })
                        }
                        None => commanded,
                    };
                    let pool = fighter.pool();
                    let (controls, stalled) = power_tank(
                        (pool, &mut fighter.energy, &mut fighter.fuel),
                        carried,
                        &robot.layout,
                        commanded.controls(&robot.layout),
                        intent.forward != 0 || intent.strafe != 0,
                    );
                    fighter.flow.stalled = stalled;
                    motors[slot] = Some(controls);
                }
                // On the ground, the tank drive (shooter#250): W and S along its chassis, A and D
                // turning it, about half a second to its top speed, never sideways; it stops when its
                // drive is refused. Without wheels or tracks it lies where it is.
                let traction = fighter.traction();
                if traction.connected > 0
                    && footing.grounded
                    && !hooked
                    && launch.velocity.is_none()
                {
                    let tracked = fighter
                        .build
                        .parts()
                        .iter()
                        .enumerate()
                        .any(|(index, part)| {
                            fighter.parts.attached(index)
                                && BETA.part_type(part.kind).is_some_and(|kind| {
                                    kind.kind == Kind::Locomotion(Locomotion::Track)
                                })
                        });
                    let (forward, strafe) = if fighter.flow.stalled {
                        (0, 0)
                    } else {
                        (intent.forward, intent.strafe)
                    };
                    let top = crate::tank::top_speed(
                        self.rules.handling,
                        tracked,
                        traction.connected,
                        traction.mounted,
                        traction.standing,
                    );
                    if let Some(heading) = crate::tank::heading(
                        stance.origin.orientation,
                        mechanics::roll_direction(&fighter.build, |index| {
                            fighter.parts.attached(index)
                        })
                        .unwrap_or([1.0, 0.0]),
                    ) {
                        let (velocity, yaw) = crate::tank::drive(
                            heading,
                            stance.velocity,
                            (forward, strafe),
                            top,
                            carried,
                            self.rules.handling,
                        );
                        self.mechanics.drive(id, velocity, [0., yaw, 0.])?;
                    }
                } else {
                    // Without traction there is no steering torque. Keep the
                    // launch or tow momentum, but never coast on a bare chassis.
                    let velocity = if traction.connected == 0 && footing.grounded && !hooked {
                        [0.0, stance.velocity[1], 0.0]
                    } else {
                        stance.velocity
                    };
                    self.mechanics.drive(id, velocity, [0.0; 3])?;
                }
                // A thruster jump is the tick's next request; a pad's throw costs nothing.
                let mut moves_now = launch.moves;
                if let Some(velocity) = launch.velocity {
                    let thrusted = !launch.moves.launched;
                    if !thrusted
                        || energy::spend(&mut fighter.energy, pickups::THRUSTER_JUMP_ENERGY)
                    {
                        let spin = self
                            .mechanics
                            .root_motion(slot)
                            .map_or([0.0; 3], |root| root.angular_velocity);
                        self.mechanics.drive(id, per_second(velocity), spin)?;
                        if thrusted {
                            spend_module(fighter, &mut self.events);
                        }
                    } else {
                        // The motors left too little for the thrusters: no jump.
                        moves_now = crate::player::Moves::default();
                    }
                }
                if fighter.slot == 0 {
                    moves = moves_now;
                }
                continue;
            }
            // A robot with a connected leg: the interim movement drive carries it, jumps it and
            // faces it toward the aim.
            let intent = if playing && fighter.parts.mobile(&fighter.build) {
                fighter.intent
            } else {
                Intent {
                    yaw: fighter.intent.yaw,
                    pitch: fighter.intent.pitch,
                    ..Intent::IDLE
                }
            };

            let footing = Footing {
                velocity: per_tick(stance.velocity),
                grounded: stance.footing.feet
                    || (fighter.traction().connected > 0 && on_ground(&self.world, stance)),
                feet: whole(stance.feet()),
            };
            let id = u8::try_from(slot).unwrap_or(u8::MAX);
            // The motors are the tick's first requests on its electricity ([`crate::energy`],
            // shooter#128): the walk its locomotion does as the movement drive carries it, then
            // each joint as its control layout commands it ([`crate::mechanics::draw`]). Its
            // actuators take what its layout resolved (shooter#74), as far as they can: the
            // host's word on the input ([`crate::bindings::Motors::controls`]). A robot whose
            // locomotion is gone still turns its joints; between rounds everything rests.
            let (intent, controls) = match self.mechanics.robot(id) {
                Some(robot) => {
                    let commanded = if playing {
                        fighter.intent.motors
                    } else {
                        crate::bindings::Motors::REST
                    };
                    // A joint told to track the aim turns toward the angle that points the gun
                    // it carries at the camera's target, within its limits ([`aim::track`]); the
                    // host works it out from its own state, never from the input.
                    let commanded = match aim_points[slot] {
                        Some(point) => {
                            let hitboxes = fighter.hitboxes();
                            commanded.resolved(|part| {
                                aim::track(
                                    &fighter.build,
                                    &hitboxes,
                                    part,
                                    |joint| self.mechanics.joint(id, joint),
                                    point,
                                    (fighter.intent.yaw, fighter.intent.pitch),
                                )
                                .map(crate::mechanics::Command::Angle)
                            })
                        }
                        None => commanded,
                    };
                    let carried = fighter.load();
                    let pool = fighter.pool();
                    let (powered, controls, stalled) = power(
                        (pool, &mut fighter.energy, &mut fighter.fuel),
                        carried,
                        &robot.layout,
                        commanded.controls(&robot.layout),
                        intent,
                        footing.grounded && !hooked,
                    );
                    fighter.flow.stalled = stalled;
                    // Carried straight sideways on the ground by the legged assist, its legs
                    // step in place rather than striding along its forward axis (shooter#54):
                    // a leg swings only fore and aft. A robot on its last leg hops instead.
                    let sideways = powered.forward == 0 && powered.strafe != 0;
                    let controls = if sideways
                        && footing.grounded
                        && !hooked
                        && robot.layout.legs().nth(1).is_some()
                    {
                        controls.stepping(&robot.layout)
                    } else {
                        controls
                    };
                    (powered, Some(controls))
                }
                None => (intent, None),
            };
            // The chassis leans with the aim and the hips turn against it (shooter#244).
            motors[slot] = controls.map(|controls| mechanics::Controls {
                lean: leans[slot],
                ..controls
            });
            // A thruster jump is the tick's next request.
            let (jump_velocity, boosted) = pickups::jump(fighter.carried, fighter.energy);
            // The legs' own jump at the match's strength (shooter#223); thrusters are their own.
            let jump_velocity = if boosted {
                jump_velocity
            } else {
                Handling::scale(jump_velocity, self.rules.handling.jump)
            };
            let origin = stance.origin;
            let traction = fighter.traction();
            // The legs walk in the chassis frame, while the independent arm
            // and camera continue to use the original aim.
            let (turn_to, walk_yaw) = fighter.walker_yaws(intent.yaw);
            let intent = Intent {
                yaw: walk_yaw,
                ..intent
            };
            let (velocity, moved) = fighter.motion.drive(
                &self.arena,
                intent,
                footing,
                hooked,
                jump_velocity,
                traction,
                self.rules.handling,
            );
            let velocity = per_second(velocity);
            let angular_velocity = steer(
                origin.orientation,
                turn_to,
                leans[slot],
                self.rules.handling,
            );
            self.mechanics.drive(id, velocity, angular_velocity)?;
            if moved.jumped
                && boosted
                && energy::spend(&mut fighter.energy, pickups::THRUSTER_JUMP_ENERGY)
            {
                spend_module(fighter, &mut self.events);
            }
            if fighter.slot == 0 {
                moves = moved;
            }
        }
        for dummy in &mut self.dummies {
            dummy.drive(&mut self.world, self.tick)?;
        }

        // How unsteady each robot is as it fires this tick (shooter#133): from how the last step
        // left it moving, airborne or crouched.
        for fighter in &mut self.fighters {
            fighter.strays.clear();
            fighter.firing_eye = None;
            fighter.unsteady = match fighter.stance.as_ref().filter(|_| fighter.alive()) {
                Some(stance) => crate::accuracy::unsteadiness(
                    fighter.unsteady,
                    (stance.velocity[0] * stance.velocity[0]
                        + stance.velocity[2] * stance.velocity[2])
                        .sqrt(),
                    fighter.motion.airborne(),
                    fighter.intent.crouch,
                ),
                None => 0,
            };
        }
        self.fly_bullets();
        let mut local_volley = weapons::Volley::default();
        for slot in 0..self.fighters.len() {
            let fighter = &mut self.fighters[slot];
            if !fighter.alive() {
                continue;
            }
            let intent = fighter.intent;
            let (build, carried, parts) = (fighter.build, fighter.carried, fighter.parts);
            // The grapple module (Atlas D2.i104.2) on its own key, whatever gun is held: a set
            // hook holds while the key stays down and the module is still connected
            // ([`crate::damage`]); let go, or with the module lost or cut off, the rope goes. A
            // robot without a working module has no grapple: the host refuses the key. No
            // second hook until the first is let go. With several grapple modules, the first
            // still connected hooks, and a set hook holds while any is.
            let armed: Vec<Instance> = parts.instances(&build).collect();
            let grapple = parts.first(&build, Weapon::Grapple);
            let grappling = intent.grapple && playing && grapple.is_some();
            if !grappling {
                fighter.hook = None;
            }
            let hook = match grapple.filter(|_| grappling && fighter.hook.is_none()) {
                Some(grapple) => fighter
                    .arsenal
                    .hook(
                        self.tick,
                        tuning_of(&build, carried, grapple).refire_ticks(Weapon::Grapple),
                        || {
                            energy::spend(
                                &mut fighter.energy,
                                tuning_of(&build, carried, grapple).energy(Weapon::Grapple),
                            )
                        },
                    )
                    .then_some(grapple),
                None => None,
            };
            // The grapple's hook, the swing, then the guns ask the shared pool for their energy,
            // first come, first served in that order and the guns by part ID ([`crate::energy`],
            // shooter#127). The guns asked are the held copy while the primary trigger is down
            // and every copy the direct weapon bindings and groups name; each fires if it is
            // ready, its family's salvo limit allows ([`Weapon::salvo`]) and the pool grants it,
            // and a refusal refuses only that copy. A weapon part the robot has lost cannot ask
            // ([`crate::damage`]), so it neither fires nor spends a cooldown; nor can a weapon
            // the build does not carry, nor a part that is no gun. A switch to a weapon copy it
            // may not hold is refused ([`weapons::resolve`]): the host decides, the prediction
            // and replays alike. Every copy of a weapon is its own instance (shooter#125): its
            // own mod, refire and muzzle; the melee key swings the first blade still connected.
            // Each asks its own resource ([`Weapon::resource`], shooter#130): the flamethrower
            // the fuel, the rest the electricity.
            let charge = &mut fighter.energy;
            let fuel = &mut fighter.fuel;
            let rounds = &mut fighter.ammo;
            let held = fighter.arsenal.held;
            let select = intent
                .select
                .and_then(|select| weapons::resolve(select, held, &armed));
            let mut requests: Vec<Instance> = Vec::new();
            if playing {
                if intent.fire {
                    requests.push(select.unwrap_or(held));
                }
                requests.extend(
                    intent
                        .triggers
                        .parts()
                        .iter()
                        .filter_map(|part| armed.iter().find(|armed| armed.part == *part))
                        .filter(|instance| instance.weapon.gun()),
                );
            }
            // Reserve both shells together in trigger order. A later pump or
            // double barrel sees only what this copy actually left in the pool.
            let mut doubles = weapons::Triggers::NONE;
            let volley = fighter.arsenal.trigger_tuned(
                select,
                parts.blade(&build).filter(|_| intent.melee && playing),
                &requests,
                self.tick,
                |instance| tuning_of(&build, carried, instance).refire_ticks(instance.weapon),
                |instance| {
                    // A fed weapon needs a round left (shooter#185) and takes it only when its
                    // energy is granted too: a refused shot takes nothing.
                    let fed = ammo::feeds(&build, instance.part);
                    let granted = armed.contains(&instance)
                        && fed.is_none_or(|ammo| rounds[ammo.index()] > 0)
                        && energy::pay(
                            Some(instance.weapon.resource()),
                            charge,
                            fuel,
                            match instance.weapon {
                                Weapon::EnergyBlade => melee::edge(&build, instance.part).energy,
                                weapon => tuning_of(&build, carried, instance).energy(weapon),
                            },
                        )
                        && fed.is_none_or(|ammo| ammo::take(rounds, ammo));
                    if granted
                        && instance.weapon == Weapon::Shotgun
                        && ammo::take(rounds, crate::robot::Ammo::Shells)
                    {
                        doubles.press(instance.part);
                    }
                    granted
                },
            );
            if let Some(grapple) = hook {
                if slot == 0 {
                    local_volley.push(grapple);
                }
                self.fire(slot, grapple, intent, false)?;
            }
            for &instance in volley.shots() {
                if slot == 0 {
                    local_volley.push(instance);
                }
                self.fire(slot, instance, intent, doubles.contains(instance.part))?;
                // The shot went out boosted; it spends a use of the module that boosted it.
                let fighter = &mut self.fighters[slot];
                if fighter
                    .carried
                    .is_some_and(|carried| carried.module.spent_by_shot(instance.weapon))
                {
                    spend_module(fighter, &mut self.events);
                }
            }
        }
        for slot in 0..self.fighters.len() {
            self.reel(slot)?;
        }

        let mut exploded = false;
        let mut index = 0;
        let mut boxes = self.hitboxes_now();
        while index < self.rockets.len() {
            let owner = self.rockets[index].owner;
            let world = &self.world;
            let flight = self.rockets[index].fly(|origin, translation| {
                projectile_hit(world, &boxes, owner, origin, translation)
            });
            match flight {
                Flight::Flying => index += 1,
                Flight::Fizzled => {
                    self.rockets.remove(index);
                }
                Flight::Exploded { at, .. } => {
                    let owner = self.rockets.remove(index).owner;
                    exploded = true;
                    self.explode(at, owner)?;
                    boxes = self.hitboxes_now();
                }
            }
        }
        self.fly_pellets();
        self.corrode();
        // Every shot of the tick is in: the self-destructs whose countdown ends go off.
        self.detonate();
        // Every hit of the tick is in: the repairs take their orders and work.
        self.run_repairs(playing);

        // Every request of the tick is in: the generators run ([`crate::energy`]).
        for (fighter, (start, start_fuel)) in self.fighters.iter_mut().zip(starts) {
            if fighter.alive() {
                let used = start.saturating_sub(fighter.energy);
                let fueled = start_fuel.saturating_sub(fighter.fuel);
                let (burned, made) = fighter
                    .pool()
                    .generate(&mut fighter.energy, &mut fighter.fuel);
                fighter.flow = Flow {
                    used,
                    fueled,
                    made,
                    burned,
                    ..fighter.flow
                };
            } else {
                fighter.flow = Flow::default();
            }
        }

        // The robots step on the motors' paid commands. A robot that died this tick, or lost
        // parts, still steps as it was; it leaves, or they come off, right after
        // ([`Session::settle_robots`]), so no change to the world lands between the drive and the
        // step.
        let mut controls = Vec::with_capacity(self.mechanics.robots().len());
        for robot in self.mechanics.robots() {
            let slot = usize::from(robot.slot);
            controls.push(
                motors
                    .get(slot)
                    .copied()
                    .flatten()
                    .unwrap_or(Controls::IDLE),
            );
        }
        for slot in 0..self.fighters.len() {
            let (energy, fuel) = (self.fighters[slot].energy, self.fighters[slot].fuel);
            if let Some(robot) = self
                .mechanics
                .robot_mut(u8::try_from(slot).unwrap_or(u8::MAX))
            {
                robot.charge = energy;
                robot.fuel = fuel;
            }
        }
        self.mechanics.set_handling(self.rules.handling);
        observe(StepBoundary::PhysicsStart);
        self.run_machinery()?;
        self.mechanics.step(&controls)?;
        self.world.step()?;
        observe(StepBoundary::PhysicsEnd);
        self.tick += 1;
        #[allow(clippy::cast_precision_loss)]
        for slot in 0..self.fighters.len() {
            // Contact recovery must never rescue a body already below the kill plane.
            if self.fighters[slot].feet()[1] >= KILL_HEIGHT_UNITS as f32 {
                self.refresh(slot)?;
            }
            let fighter = &self.fighters[slot];
            if fighter.alive() && fighter.feet()[1] < KILL_HEIGHT_UNITS as f32 {
                self.kill(slot, None, None);
            }
        }
        self.settle_robots()?;
        let changed = self.settle_scenery()?;
        self.settle_robot_statics(changed)?;
        if playing {
            self.run_pickups();
            if self.tick.is_multiple_of(salvage::LIFETIME_TICKS) {
                self.stock_stations();
            }
            self.run_salvage()?;
            self.run_ammo();
            self.run_resupply();
            self.run_control();
        } else {
            for fighter in &mut self.fighters {
                fighter.resupply = None;
            }
        }
        // A hook lets go the tick its module goes (Atlas D2.i104.2), whatever took it after the
        // grapple step: a hit later in the tick, a salvage swap.
        for fighter in &mut self.fighters {
            if fighter.hook.is_some() && fighter.rope_tie().is_none() {
                fighter.hook = None;
            }
        }
        self.refresh_magnets();
        let mut report = StepReport {
            fired: local_volley.shots().last().copied(),
            volley: local_volley,
            damage: self.dealt.first().copied().unwrap_or(0),
            exploded,
            jumped: moves.jumped,
            air_jumped: moves.air_jumped,
            launched: moves.launched,
            ..StepReport::default()
        };
        for fighter in &mut self.fighters {
            let grounded = fighter.alive()
                && fighter
                    .stance
                    .as_ref()
                    .is_some_and(|stance| stance.footing.any);
            if fighter.slot == 0 {
                let left_ground = moves.jumped || moves.launched;
                report.grounded = grounded;
                report.landed = grounded && !fighter.grounded && !left_ground;
            }
            fighter.grounded = grounded;
        }
        self.record();
        self.check_round_end();
        Ok(report)
    }

    /// Each fighter's intent for this tick: a person's next queued input (or the last one
    /// again), a bot's decision.
    fn decide(&mut self) {
        self.forage();
        let sights: Vec<Sight> = self
            .fighters
            .iter()
            .map(|fighter| {
                let alive = fighter.alive() && fighter.stance.is_some();
                let center = alive.then(|| whole(fighter.center()));
                // Where its root chassis is now: what a bot aims at, the one part whose loss
                // kills.
                let chassis = center.and_then(|_| {
                    let boxes = fighter.hitboxes();
                    Some(whole(boxes.get(PartDamage::root(&fighter.build)?)?.center))
                });
                let movement_radius = self
                    .mechanics
                    .robot(fighter.slot)
                    .map_or(PLAYER_HALF_EXTENTS.x, |robot| robot.movement_radius);
                let supplies = if alive
                    && matches!(fighter.pilot, Pilot::Bot(_))
                    && !self.arena.stations.is_empty()
                {
                    fighter.stores().destination(
                        &self.arena,
                        self.map,
                        whole(fighter.feet()),
                        movement_radius,
                        fighter.resupply,
                    )
                } else {
                    None
                };
                let bot = alive && matches!(fighter.pilot, Pilot::Bot(_));
                let armed = Weapon::ALL.map(|weapon| {
                    fighter.parts.armed(&fighter.build, weapon)
                        && ammo::loaded(&fighter.ammo, weapon)
                        && fighter.powers(weapon)
                });
                let disarmed = !Weapon::ROTATION
                    .into_iter()
                    .any(|weapon| armed[usize::from(weapon.index())]);
                let stores = fighter.stores();
                Sight {
                    supplies,
                    depot: bot
                        .then(|| {
                            let feet = whole(fighter.feet());
                            stores.depot(&self.arena, self.map, feet, disarmed)
                        })
                        .flatten(),
                    drained: stores.drained(),
                    low: stores.low(resupply::Resource::Energy)
                        || stores.low(resupply::Resource::Fuel),
                    item: bot.then(|| self.walk_on(fighter)).flatten(),
                    pulling: fighter
                        .hook
                        .is_some_and(|hook| matches!(hook.target, MagneticTarget::Weapon { .. })),
                    center,
                    critical: fighter.chassis_health() <= 85,
                    movement_radius,
                    eye: alive.then(|| whole(fighter.eye())),
                    chassis,
                    heading: (alive && !fighter.connected_leg()).then(|| fighter.heading()),
                    // A weapon with no rounds (shooter#185) or energy left counts as gone.
                    armed,
                    turrets: Weapon::ALL.map(|weapon| {
                        let mut copies = BETA
                            .weapons(&fighter.build)
                            .filter(|copy| copy.weapon == weapon)
                            .peekable();
                        copies.peek().is_some()
                            && copies.all(|copy| {
                                aim::AimArm::carrying(&fighter.build, copy.part).is_some()
                            })
                    }),
                    team: self.control.map(|_| control::team_of(fighter.slot)),
                }
            })
            .collect();
        let goal = self.control.map(|control| control.zone);
        let tick = self.tick;
        for (slot, fighter) in self.fighters.iter_mut().enumerate() {
            match &mut fighter.pilot {
                Pilot::Open => {}
                Pilot::Human { .. } => {
                    fighter.trim_backlog();
                    if let Some(input) = fighter.inputs.pop_front() {
                        fighter.intent = input.intent;
                        fighter.ack = input.sequence;
                        fighter.view_tick = input.view_tick;
                        fighter.starved = 0;
                    } else {
                        // No input this tick (a late packet): hold the last one, but
                        // never repeat a weapon switch, repair order or self-destruct
                        // press; after a while (a lost connection), stand still looking
                        // the same way.
                        fighter.intent.select = None;
                        fighter.intent.repair = None;
                        fighter.intent.destruct = false;
                        fighter.intent.salvage = false;
                        fighter.intent.rebuild = None;
                        fighter.starved = fighter.starved.saturating_add(1);
                        if fighter.starved >= HOLD_INPUT_TICKS {
                            fighter.intent = Intent {
                                yaw: fighter.intent.yaw,
                                pitch: fighter.intent.pitch,
                                ..Intent::IDLE
                            };
                        }
                    }
                }
                Pilot::Bot(bot) => {
                    if fighter.respawn_at.is_none() {
                        // The copies it still has: what its weapon request may name.
                        let copies: Vec<Instance> =
                            fighter.parts.instances(&fighter.build).collect();
                        fighter.intent =
                            bot.think(slot, &sights, &self.world, &self.arena, &copies, goal, tick);
                        // Stagger the reach checks. An existing order continues through combat
                        // and obeys the same energy and damage pauses as a human order.
                        if bot.between_fights()
                            && fighter.repair.is_none()
                            && (tick + u32::from(fighter.slot)).is_multiple_of(30)
                        {
                            let eligible = fighter.repairable();
                            fighter.intent.repair = fighter
                                .build
                                .parts()
                                .iter()
                                .enumerate()
                                .filter(|(index, _)| eligible & (1 << index) != 0)
                                .min_by_key(|(index, _)| {
                                    (
                                        Some(*index) != PartDamage::root(&fighter.build),
                                        fighter.parts.health()[*index],
                                    )
                                })
                                .map(|(_, part)| Order::Start(part.id));
                        }
                        // Its robot's actuators through its build's preset layout, from the
                        // keys its movement would press: the same commands a person's layout
                        // sends ([`crate::bindings`]).
                        fighter.intent.motors =
                            preset_motors(&self.mechanics, fighter.slot, fighter.intent);
                        fighter.view_tick = tick;
                    }
                }
            }
        }
    }

    /// Each living fighter's repair order, then a tick of its repair ([`crate::repair`]), in slot
    /// order: after its jump, swing and shot have asked its pool and every hit of the tick has
    /// landed (a blow on the part or the module has paused it); its motors asked first. An order
    /// the host refuses (the part not eligible now) changes nothing; asking again for the part
    /// under repair keeps the work done. Repairs work only while the round is played.
    fn run_repairs(&mut self, playing: bool) {
        for fighter in &mut self.fighters {
            if !fighter.alive() {
                continue;
            }
            let build = fighter.build;
            let boxes = fighter.hitboxes();
            match fighter.intent.repair.filter(|_| playing) {
                Some(Order::Stop) => fighter.repair = None,
                Some(Order::Start(part))
                    if fighter.repair.is_none_or(|repair| repair.target != part) =>
                {
                    if let Some(started) = repair::start(&build, &fighter.parts, &boxes, part) {
                        fighter.repair = Some(started);
                    }
                }
                _ => {}
            }
            if !playing {
                continue;
            }
            let Some(work) = fighter.repair.as_mut() else {
                continue;
            };
            match work.tick(&build, &mut fighter.parts, &boxes, &mut fighter.energy) {
                Outcome::Done | Outcome::Stopped => fighter.repair = None,
                Outcome::Worked | Outcome::Paused | Outcome::Starved => {}
            }
        }
    }

    fn check_round_end(&mut self) {
        let Phase::Playing { ends_at } = self.phase else {
            return;
        };
        let timed_out = ends_at.is_some_and(|at| self.tick >= at);
        let winner = if let Some(control) = &mut self.control {
            // A control-point round ends at the target or the time limit, never the frag limit:
            // the team at the target, or ahead on points, wins; equal points are a draw.
            let reached = control.reached();
            if reached.is_none() && !timed_out {
                return;
            }
            control.won = reached.or_else(|| control.ahead());
            None
        } else {
            let limit = self.rules.frag_limit;
            let fragged = limit > 0 && self.fighters.iter().any(|f| f.frags >= limit);
            if !(fragged || timed_out) {
                return;
            }
            self.fighters
                .iter()
                .filter(|fighter| fighter.pilot != Pilot::Open)
                .fold(None::<&Fighter>, |best, fighter| match best {
                    Some(best) if best.frags >= fighter.frags => Some(best),
                    _ => Some(fighter),
                })
                .map(|fighter| fighter.slot)
        };
        self.phase = Phase::Intermission {
            winner,
            restarts_at: self.tick + self.rules.intermission_ticks,
        };
        // The round's drops end with it.
        self.drops.clear();
        self.salvage.clear();
        self.ammo_drops.clear();
        // And every self-destruct still counting down.
        for fighter in &mut self.fighters {
            fighter.destruct = None;
        }
        self.events.push(Event::RoundOver { winner });
    }

    /// One tick of the control point while a round is played ([`crate::control`]): which teams
    /// have a living robot standing in the zone, and the holder scores.
    fn run_control(&mut self) {
        let Some(control) = &mut self.control else {
            return;
        };
        let mut present = [false; control::TEAMS];
        for fighter in &self.fighters {
            if fighter.alive()
                && fighter.stance.is_some()
                && control.zone.holds(whole(fighter.feet()))
            {
                present[usize::from(control::team_of(fighter.slot))] = true;
            }
        }
        control.tick(present);
    }

    /// The next round is played on `map`, with everyone in the match (a host rotating its maps).
    pub const fn play_next(&mut self, map: MapId) {
        self.next_map = Some(map);
    }

    /// A fresh round on `map`: everyone keeps their slot, name, build and inputs, the ticks go on,
    /// and nothing of the old arena stays. The bots forget the ways they knew.
    fn move_to(&mut self, map: MapId) -> Result<(), PhysicsError> {
        self.clear_scores();
        let mut fighters = std::mem::take(&mut self.fighters);
        for fighter in &mut fighters {
            fighter.hook = None;
            if matches!(fighter.pilot, Pilot::Bot(_)) {
                let bot = Bot::new(self.rules.seed, fighter.slot, self.tick);
                fighter.pilot = Pilot::Bot(Box::new(bot));
            }
        }
        *self = Self::open(
            map.arena(),
            self.rules,
            Some(map),
            fighters,
            self.tick,
            self.pad_rng,
        )?;
        Ok(())
    }

    fn clear_scores(&mut self) {
        for fighter in &mut self.fighters {
            fighter.stance = None;
            fighter.respawn_at = None;
            fighter.frags = 0;
            fighter.deaths = 0;
        }
    }

    /// A fresh round: scores cleared, everyone back at their spawn point, no rockets.
    fn restart(&mut self) -> Result<(), PhysicsError> {
        self.clear_scores();
        self.rockets.clear();
        self.pellets.clear();
        self.acid.clear();
        self.bullets.clear();
        self.reset_pickups();
        // The teams start the round from nothing.
        if let Some(control) = &mut self.control {
            *control = ControlPoint::new(control.zone);
        }
        // Every placeable comes back whole for the new round.
        self.scenery.restore();
        let changed = self.settle_scenery()?;
        self.settle_robot_statics(changed)?;
        self.phase = Phase::Playing {
            ends_at: (self.rules.time_limit_ticks > 0)
                .then_some(self.tick + self.rules.time_limit_ticks),
        };
        self.spawn_everyone()
    }

    /// Every pad of the map ready again and nothing dropped, as at the start of a round.
    fn reset_pickups(&mut self) {
        self.drops.clear();
        self.salvage.clear();
        self.stock_stations();
        self.ammo_drops.clear();
        self.pickups = self
            .arena
            .module_pads
            .iter()
            .map(|&pad| Pickup {
                pad,
                holds: pad.roll(&mut self.pad_rng),
                ready_in: 0,
            })
            .collect();
        for index in 0..self.pickups.len() {
            self.lay_part(index);
        }
    }

    /// Lays the catalog part pad `index` holds on it, if it holds one: a loose part from
    /// [`salvage::PAD_STOCK`].
    fn lay_part(&mut self, index: usize) {
        let pickup = self.pickups[index];
        if let Item::Part(kind) = pickup.holds.item
            && let Some(part) = BETA.part_type(kind)
        {
            let at = pickup.pad.center;
            self.add_part(kind, part.health, None, at, salvage::PAD_STOCK, None);
        }
    }

    /// One tick of the pads, after the world stepped, in pad order: empty pads come back, and
    /// what a ready pad holds goes to the living fighter nearest its centre within its reach
    /// (the lowest slot on a tie; ammunition only to one with room for some). A part is claimed
    /// as salvage: once it no longer lies there, its pad is empty.
    #[allow(clippy::cast_possible_truncation)]
    fn run_pickups(&mut self) {
        for index in 0..self.pickups.len() {
            let pickup = &mut self.pickups[index];
            let empty = !pickup.ready();
            pickup.ready_in = pickup.ready_in.saturating_sub(1);
            if !pickup.ready() {
                continue;
            }
            let Pickup { pad, holds, .. } = *pickup;
            if empty {
                self.lay_part(index);
            }
            let room = |fighter: &Fighter| match holds.item {
                Item::Ammo(rounds) => std::iter::zip(rounds, fighter.magazines())
                    .zip(fighter.ammo)
                    .any(|((lies, fits), has)| lies > 0 && has < fits),
                _ => true,
            };
            let taker = self
                .fighters
                .iter()
                .filter(|fighter| fighter.alive() && room(fighter))
                .filter_map(|fighter| Some((pad.reach(whole(fighter.feet()))?, fighter.slot)))
                .min()
                .map(|(_, slot)| slot);
            match (holds.item, taker) {
                (Item::Part(_), _) => {
                    if self.salvage.iter().any(|item| {
                        item.from == salvage::PAD_STOCK && item.loose() && item.at == pad.center
                    }) {
                        continue;
                    }
                }
                (Item::Module(module), Some(slot)) => {
                    self.fighters[usize::from(slot)].carried = Some(Carried::fresh(module));
                    self.events.push(Event::ModuleTaken {
                        slot,
                        pad: index as u8,
                        module,
                    });
                }
                (Item::Ammo(rounds), Some(slot)) => {
                    let fighter = &mut self.fighters[usize::from(slot)];
                    let capacity = fighter.magazines();
                    let mut lies = AmmoDrop {
                        at: pad.center,
                        rounds,
                        from: salvage::PAD_STOCK,
                        expires_in: ammo::DROP_LIFETIME_TICKS,
                    };
                    let rounds = ammo::refill(&mut fighter.ammo, capacity, &mut lies);
                    self.events.push(Event::AmmoTaken {
                        slot,
                        from: salvage::PAD_STOCK,
                        rounds,
                    });
                }
                (_, None) => continue,
            }
            let next = pad.roll(&mut self.pad_rng);
            self.pickups[index].empty(next);
        }
        // Then the drops, oldest first, by the same rule; one not taken lies a tick less.
        let mut index = 0;
        while index < self.drops.len() {
            let drop = self.drops[index];
            let taker = self
                .fighters
                .iter()
                .filter(|fighter| fighter.alive())
                .filter_map(|fighter| Some((drop.reach(whole(fighter.feet()))?, fighter.slot)))
                .min();
            if let Some((_, slot)) = taker {
                self.drops.remove(index);
                self.fighters[usize::from(slot)].carried = Some(drop.carried);
                self.events.push(Event::DropTaken {
                    slot,
                    from: drop.from,
                    carried: drop.carried,
                });
                continue;
            }
            self.drops[index].expires_in -= 1;
            if self.drops[index].expires_in == 0 {
                self.drops.remove(index);
            } else {
                index += 1;
            }
        }
    }

    fn record(&mut self) {
        let poses = self
            .fighters
            .iter()
            .map(|fighter| {
                fighter
                    .stance
                    .as_ref()
                    .filter(|_| fighter.alive())
                    .map(|stance| (fighter.center(), stance.hitboxes.clone()))
            })
            .collect();
        if self.history.len() > MAX_REWIND_TICKS as usize {
            self.history.pop_front();
        }
        self.history.push_back(Frame {
            tick: self.tick,
            poses,
        });
    }

    /// The fighters' centres and part boxes at `tick`, or at the oldest (newest) kept tick
    /// before (after) it.
    fn poses_at(&self, tick: u32) -> &[Option<([f32; 3], Hitboxes)>] {
        let frame = self
            .history
            .iter()
            .find(|frame| frame.tick >= tick)
            .or_else(|| self.history.back());
        frame.map_or(&[], |frame| frame.poses.as_slice())
    }

    /// Every living fighter's connected parts where it is now, by slot (`None`: dead or open).
    fn hitboxes_now(&self) -> Vec<Option<Hitboxes>> {
        self.fighters
            .iter()
            .map(|fighter| fighter.alive().then(|| fighter.hitboxes()))
            .collect()
    }

    /// The other living fighters as `slot`'s person saw them (lag compensation: where their
    /// bodies carried their parts at the snapshot tick of its input, at most
    /// [`MAX_REWIND_TICKS`] back), each with its centre then and the parts it has now.
    fn seen_by(&self, slot: usize) -> Vec<(usize, [f32; 3], Hitboxes)> {
        let rewind = self
            .tick
            .saturating_sub(self.fighters[slot].view_tick)
            .min(MAX_REWIND_TICKS);
        self.poses_at(self.tick - rewind)
            .iter()
            .enumerate()
            .filter(|(other, _)| {
                *other != slot && self.fighters.get(*other).is_some_and(Fighter::alive)
            })
            .filter_map(|(other, pose)| {
                let (center, boxes) = pose.as_ref()?;
                Some((other, *center, boxes.attached(&self.fighters[other].parts)))
            })
            .collect()
    }

    fn dummy_of(&self, body: BodyId) -> Option<usize> {
        self.dummies.iter().position(|dummy| dummy.body == body)
    }

    /// What a ray that stopped on `body` (not a fighter's) strikes: a dummy, a damageable
    /// placeable or nothing that takes damage.
    fn target_of(&self, body: BodyId) -> Target {
        if let Some(dummy) = self.dummy_of(body) {
            Target::Dummy(dummy)
        } else if let Some(placeable) = self.scenery.of_body(body) {
            Target::Placeable(placeable)
        } else {
            Target::Nothing
        }
    }

    fn hurt_dummy(&mut self, index: usize, attacker: usize, damage: i32, at: [f32; 3]) {
        let dummy = &mut self.dummies[index];
        if !dummy.alive() || damage <= 0 {
            return;
        }
        let downed = dummy.hurt(&mut self.world, damage, self.tick);
        self.dealt[attacker] += damage;
        self.events.push(Event::Damaged {
            dummy: index,
            at,
            damage,
            downed,
        });
    }

    /// One strike's `blows` on `victim`'s parts from `attacker`'s `weapon`, in order, then
    /// every battery blast they set off.
    fn strike(&mut self, victim: usize, attacker: usize, blows: &[Blow], weapon: Weapon) {
        for blow in blows {
            self.hurt_part(victim, Some(attacker), *blow, Some(weapon));
        }
        self.settle_blasts();
    }

    /// One blow on one of `victim`'s parts ([`crate::damage`]) by `attacker`'s `weapon`
    /// (nobody's and none: scripted damage, [`Self::damage_part`]): its health goes down; at zero
    /// it comes off with what hung from it, a lost battery takes its capacity and its share of
    /// the charge, a destroyed one queues its blast, and a destroyed root chassis
    /// kills.
    #[allow(clippy::cast_possible_truncation)]
    fn hurt_part(
        &mut self,
        victim: usize,
        attacker: Option<usize>,
        blow: Blow,
        weapon: Option<Weapon>,
    ) {
        if !self.fighters[victim].alive() || self.spared(victim, attacker) {
            return;
        }
        // Where its parts are before this blow (a destroyed battery blasts where it was).
        let placed = self.fighters[victim]
            .stance
            .as_ref()
            .map(|stance| stance.hitboxes.clone())
            .unwrap_or_default();
        let fighter = &mut self.fighters[victim];
        let build = fighter.build;
        let before = fighter.pool();
        let magazines = fighter.magazines();
        let Some(change) = fighter.parts.hurt(&build, blow.index, blow.damage) else {
            return;
        };
        fighter.energy = before.shrink(fighter.pool(), fighter.energy);
        fighter.fuel = before.shrink_fuel(fighter.pool(), fighter.fuel);
        fighter.ammo = ammo::shrink(magazines, fighter.magazines(), fighter.ammo);
        // A direct hit on the part under repair, or on the module repairing it, pauses it.
        if let Some(repair) = fighter.repair.as_mut() {
            repair.struck(build.parts()[blow.index].id);
        }
        let vital = fighter.chassis_health() == 0;
        if let Some(attacker) = attacker.filter(|attacker| *attacker != victim) {
            self.dealt[attacker] += blow.damage;
        }
        self.events.push(Event::Hit {
            victim: victim as u8,
            attacker: attacker.map(|attacker| attacker as u8),
            weapon,
            part: build.parts()[blow.index].id,
            damage: blow.damage,
            at: blow.at,
        });
        if vital {
            self.kill(victim, attacker, weapon);
            return;
        }
        let destroyed = change.destroyed.then_some(blow.index);
        for (index, part) in build.parts().iter().enumerate() {
            if change.lost & (1 << index) == 0 {
                continue;
            }
            self.events.push(Event::Detached {
                slot: victim as u8,
                part: part.id,
                destroyed: destroyed == Some(index),
            });
        }
        let battery = destroyed.filter(|&index| {
            BETA.part_type(build.parts()[index].kind)
                .is_some_and(|part| part.kind == Kind::Battery)
        });
        if let Some(index) = battery {
            // Where the battery was: as its robot carried it before the blow.
            if let Some(part) = placed.get(index) {
                self.blasts.push_back(Blast {
                    at: part.center,
                    attacker,
                    weapon,
                });
            }
        }
    }

    /// Scripted damage, by nobody (tests and staged scenes): `damage` on part `part` of the
    /// fighter in `slot`, at its centre, under the same rules as any strike ([`Self::hurt_part`]):
    /// at zero it comes off with what hung from it, and a destroyed root chassis kills (a frag
    /// lost, as for a fall). Nothing if the fighter is dead or has no such connected part.
    pub fn damage_part(&mut self, slot: usize, part: PartId, damage: i32) {
        let Some(fighter) = self.fighters.get(slot).filter(|fighter| fighter.alive()) else {
            return;
        };
        let Some(index) = fighter.build.parts().iter().position(|p| p.id == part) else {
            return;
        };
        let Some(at) = fighter
            .hitboxes()
            .boxes
            .iter()
            .find(|placed| placed.index == index)
            .map(|placed| placed.center)
        else {
            return;
        };
        self.hurt_part(slot, None, Blow { index, damage, at }, None);
        self.settle_blasts();
    }

    /// The queued battery blasts, in order: each damages every connected part within its
    /// small radius through the same resolution as a rocket's splash, and a battery it
    /// destroys queues its own (each battery blasts at most once a life).
    fn settle_blasts(&mut self) {
        while let Some(blast) = self.blasts.pop_front() {
            self.events.push(Event::Exploded { at: blast.at });
            for (victim, parts) in self.hitboxes_now().into_iter().enumerate() {
                let Some(parts) = parts else {
                    continue;
                };
                let blows = parts.blast(blast.at, BATTERY_BLAST_RADIUS_UNITS, BATTERY_BLAST_DAMAGE);
                for blow in blows {
                    self.hurt_part(victim, blast.attacker, blow, blast.weapon);
                }
            }
        }
    }

    /// Each living fighter's self-destruct press, in slot order ([`crate::destruct`]): it arms
    /// a countdown of [`destruct::COUNTDOWN_TICKS`], or cancels the one under way. Only while
    /// the round is played; nothing else is asked of the robot (stranded, empty or airborne, it
    /// may still arm).
    fn arm_destructs(&mut self, playing: bool) {
        if !playing {
            return;
        }
        for fighter in &mut self.fighters {
            if !fighter.alive() || !fighter.intent.destruct {
                continue;
            }
            fighter.destruct = match fighter.destruct {
                Some(_) => None,
                None => Some(self.tick + destruct::COUNTDOWN_TICKS),
            };
            self.events.push(Event::Destruct {
                slot: fighter.slot,
                armed: fighter.destruct.is_some(),
                at: fighter.center(),
            });
        }
    }

    /// The self-destructs whose countdown ends this tick ([`crate::destruct`]): every one of
    /// them dies first (each its own kill), so simultaneous blasts all go off and none is
    /// cancelled by another's; then each blast, in slot order, from the robot's centre with the
    /// volatile contents it held ([`destruct::Charge`]). A blast strikes every other living
    /// robot's connected parts within reach that the arena's geometry does not shelter from it
    /// (by the falloff to each part's nearest point), the damageable placeables in reach and the
    /// dummies in sight; batteries it destroys blast in turn.
    #[allow(clippy::cast_possible_truncation)]
    fn detonate(&mut self) {
        let tick = self.tick;
        let going: Vec<(usize, [f32; 3], destruct::Charge)> = self
            .fighters
            .iter()
            .enumerate()
            .filter(|(_, fighter)| fighter.alive() && fighter.destruct.is_some_and(|at| tick >= at))
            .map(|(slot, fighter)| {
                (
                    slot,
                    fighter.center(),
                    destruct::Charge::of(
                        &fighter.build,
                        &fighter.parts,
                        fighter.energy,
                        fighter.fuel,
                    ),
                )
            })
            .collect();
        for &(slot, _, _) in &going {
            self.kill(slot, Some(slot), None);
        }
        let sheltered = |world: &World, from: [f32; 3], to: [f32; 3]| {
            let along = [0, 1, 2].map(|axis| to[axis] - from[axis]);
            world
                .cast_ray(from, along, |hit| hit.0 < FIRST_PLAYER_BODY)
                .is_some()
        };
        for (slot, at, charge) in going {
            let (damage, radius) = (charge.damage(), charge.radius_units());
            self.events.push(Event::Detonated {
                slot: slot as u8,
                at,
                damage,
                radius,
            });
            if damage <= 0 {
                continue;
            }
            for index in 0..self.scenery.placeables().len() {
                if !self.scenery.placeables()[index].damageable() {
                    continue;
                }
                let Some(point) = self.scenery.nearest(&self.arena, index, at) else {
                    continue;
                };
                if let Some(dealt) = weapons::falloff(at, point, radius, damage) {
                    self.scenery.hurt(index, dealt);
                }
            }
            for index in 0..self.dummies.len() {
                let Some(center) = self.dummies[index].center(&self.world) else {
                    continue;
                };
                if sheltered(&self.world, at, center) {
                    continue;
                }
                if let Some(dealt) = weapons::falloff(at, center, radius, damage) {
                    self.hurt_dummy(index, slot, dealt, center);
                }
            }
            for (victim, parts) in self.hitboxes_now().into_iter().enumerate() {
                let Some(parts) = parts else {
                    continue;
                };
                let blows: Vec<Blow> = parts
                    .blast(at, radius, damage)
                    .into_iter()
                    .filter(|blow| !sheltered(&self.world, at, blow.at))
                    .collect();
                for blow in blows {
                    self.hurt_part(victim, Some(slot), blow, None);
                }
                self.settle_blasts();
            }
        }
    }

    /// `victim` dies; `killer` scores unless it is the victim (or nobody): then the victim
    /// loses a frag.
    #[allow(clippy::cast_possible_truncation)]
    fn kill(&mut self, victim: usize, killer: Option<usize>, weapon: Option<Weapon>) {
        // Its robot leaves the world once this tick's step is done ([`Session::settle_robots`]).
        self.release_inventory(victim);
        // What it leaves behind lies on the ground below it, also when it dies in the air.
        let ground = self.landing(self.fighters[victim].center());
        let fighter = &mut self.fighters[victim];
        fighter.hook = None;
        fighter.repair = None;
        // Death cancels a self-destruct countdown.
        fighter.destruct = None;
        // A carried module's effect ends with its carrier, and the module (its uses left) lies
        // below it, while a round is played and unless it fell out of the arena.
        #[allow(clippy::cast_precision_loss)]
        if let Some(carried) = fighter.carried.take()
            && matches!(self.phase, Phase::Playing { .. })
            && fighter.feet()[1] >= KILL_HEIGHT_UNITS as f32
        {
            self.drops.push(Drop {
                center: ground,
                carried,
                from: fighter.slot,
                expires_in: DROP_LIFETIME_TICKS,
            });
            self.events.push(Event::ModuleDropped {
                slot: fighter.slot,
                carried,
            });
        }
        // Its rounds left lie below it, while a round is played and unless it fell
        // out of the arena (shooter#185); it holds none until it respawns.
        let fighter = &mut self.fighters[victim];
        let rounds = std::mem::take(&mut fighter.ammo);
        #[allow(clippy::cast_precision_loss)]
        if rounds.iter().any(|left| *left > 0)
            && matches!(self.phase, Phase::Playing { .. })
            && fighter.feet()[1] >= KILL_HEIGHT_UNITS as f32
        {
            let slot = fighter.slot;
            self.ammo_drops.push(AmmoDrop {
                at: ground,
                rounds,
                from: slot,
                expires_in: ammo::DROP_LIFETIME_TICKS,
            });
            if self.ammo_drops.len() > ammo::MAX_DROPS {
                self.ammo_drops.remove(0);
            }
            self.events.push(Event::AmmoDropped { slot, rounds });
        }
        let fighter = &mut self.fighters[victim];
        fighter.respawn_at = Some(self.tick + self.rules.respawn_ticks);
        fighter.deaths += 1;
        match killer.filter(|killer| *killer != victim) {
            Some(killer) => self.fighters[killer].frags += 1,
            None => self.fighters[victim].frags -= 1,
        }
        self.events.push(Event::Killed {
            victim: victim as u8,
            killer: killer.map(|killer| killer as u8),
            weapon,
        });
    }

    /// This session's last tick's own shots as a client predicting its local fighter (slot
    /// `slot` on the host) shows them at once (shooter#102): each ranged shot aimed again as
    /// the host aims it ([`aim::aimed`]), the camera picking its target among `others` (the
    /// other fighters' connected parts where the client draws them) as well as the arena, from
    /// the predicted muzzle (the tube the prediction fired). A rocket's and a shotgun blast's
    /// `Fired` turn toward that target (their projectiles fly on the host, drawn from its
    /// snapshots); a hitscan beam is traced again among `others`, a burning flame's again along
    /// the new aim. The host's hits decide the damage. Blade swings are left to the host's
    /// events; the grapple's hook keeps the prediction's own (its state is reconciled).
    #[must_use]
    pub fn predicted_shots(&self, slot: u8, others: &[Hitboxes]) -> Vec<Event> {
        let me = self.local();
        let owner = body_of(slot);
        let scenery = |body: BodyId| slot_of(body).is_none();
        let fighters = || others.iter().enumerate();
        // The beam or flame of the shot just aimed again, traced again.
        let mut again: Option<Event> = None;
        let mut shots = Vec::new();
        for event in &self.events {
            match *event {
                Event::Fired { weapon, .. } | Event::Beam { weapon, .. }
                    if weapon == Weapon::EnergyBlade => {}
                Event::Fired {
                    weapon,
                    part,
                    tube,
                    from,
                    mut direction,
                    ..
                } => {
                    let instance = Instance { part, weapon };
                    let delivery = me.tuning(instance).delivery(weapon);
                    again = None;
                    if !matches!(delivery, Delivery::Grapple | Delivery::Melee) {
                        // From where it left (a muzzle pushed into a wall already fires from
                        // the wall's face), its barrel as the predicted robot carries it: it
                        // converges only within its cone (shooter#132).
                        let muzzle = aim::Muzzle {
                            mount: from,
                            at: from,
                            axis: me.muzzle(instance).and_then(|muzzle| muzzle.axis),
                        };
                        // Strayed as its own shot strayed, as the host strays it (shooter#133).
                        let (yaw, pitch) = me
                            .strays
                            .iter()
                            .find(|(at, from, _, _)| *at == part && *from == tube)
                            .map_or((me.intent.yaw, me.intent.pitch), |&(_, _, yaw, pitch)| {
                                (yaw, pitch)
                            });
                        let shot = aim::aimed_from(
                            me.intent.first_person,
                            &self.world,
                            me.firing_eye.unwrap_or_else(|| me.eye()),
                            Some(muzzle),
                            yaw,
                            pitch,
                            owner,
                            scenery,
                            fighters(),
                        );
                        let aimed = shot.direction();
                        direction = aim::unit(aimed);
                        again = match delivery {
                            Delivery::Hitscan { range_units, .. }
                            | Delivery::Bullet { range_units, .. } => {
                                let range_units = if matches!(delivery, Delivery::Bullet { .. }) {
                                    range_units.min(weapons::BULLET_STEP)
                                } else {
                                    range_units
                                };
                                let sight = aim::sight(
                                    &self.world,
                                    from,
                                    aimed,
                                    range_units,
                                    owner,
                                    scenery,
                                    fighters().filter(|_| weapon != Weapon::RailGun),
                                );
                                Some(Event::Beam {
                                    weapon,
                                    from,
                                    end: sight.end,
                                    normal: match sight.fighter {
                                        Some(_) => direction.map(|axis| -axis),
                                        None => {
                                            sight.scenery.hit.map_or([0.0; 3], |hit| hit.normal)
                                        }
                                    },
                                    struck: sight.met(),
                                })
                            }
                            Delivery::Flame { .. } => {
                                let flame = weapons::trace(
                                    &self.world,
                                    from,
                                    aimed,
                                    weapons::FLAME_REACH_UNITS,
                                    owner,
                                    |body| self.dummy_of(body).is_none(),
                                );
                                Some(Event::Beam {
                                    weapon,
                                    from,
                                    end: flame.end,
                                    normal: flame.hit.map_or([0.0; 3], |hit| hit.normal),
                                    struck: flame.hit.is_some(),
                                })
                            }
                            Delivery::Acid => {
                                let stream = stream(&self.world, from, aimed, fighters());
                                Some(Event::Beam {
                                    weapon,
                                    from,
                                    end: stream.end,
                                    normal: stream.normal,
                                    struck: stream.landed || stream.met.is_some(),
                                })
                            }
                            _ => None,
                        };
                    }
                    shots.push(Event::Fired {
                        slot,
                        weapon,
                        part,
                        tube,
                        from,
                        direction,
                    });
                }
                Event::Beam { weapon, .. } if matches!(again, Some(Event::Beam { weapon: fired, .. }) if fired == weapon) =>
                {
                    shots.extend(again.take());
                }
                // Continuing rounds arrive from the host, independent of predicted launches.
                Event::Beam {
                    weapon: Weapon::EnergyRifle,
                    ..
                } => {}
                Event::Beam { .. } => shots.push(*event),
                _ => {}
            }
        }
        shots
    }

    /// Where `slot`'s camera's centre ray meets the arena or another fighter's part as its person
    /// saw them ([`aim::target`]): its intended target, what its tracking joints aim at
    /// (shooter#132).
    fn aim_point(&self, slot: usize) -> aim::Point {
        let fighter = &self.fighters[slot];
        let seen = self.seen_by(slot);
        let target = aim::aimed_from(
            fighter.intent.first_person,
            &self.world,
            fighter.eye(),
            None,
            fighter.intent.yaw,
            fighter.intent.pitch,
            body_of(fighter.slot),
            |hit| slot_of(hit).is_none(),
            seen.iter().map(|(other, _, parts)| (*other, parts)),
        )
        .target;
        aim::Point {
            at: target.end,
            scenery: target.fighter.is_none(),
        }
    }

    /// Fires `weapon` from `slot` ([`aim`]): the camera picks the intended target among the
    /// arena and the fighters where the shooter saw them, and a mounted ranged weapon's shot
    /// leaves its muzzle toward it. A hitscan beam resolves now (lag-compensated), a rocket or a
    /// shotgun blast's pellets start flying, a flame burns what it touches now once it has
    /// ignited. The grapple module's hook leaves its mount's muzzle toward the target too and
    /// latches on the nearest visible weapon, robot or arena surface. The blade leaves the eye
    /// along the aim.
    fn fire(
        &mut self,
        slot: usize,
        instance: Instance,
        intent: Intent,
        both_barrels: bool,
    ) -> Result<(), PhysicsError> {
        let weapon = instance.weapon;
        let shooter = &self.fighters[slot];
        // The robot is no body in the scenery's world: rays leave its muzzle and meet the other
        // robots' part boxes.
        let body = body_of(shooter.slot);
        let eye = shooter.eye();
        let delivery = shooter.tuning(instance).delivery(weapon);
        let muzzle = match delivery {
            Delivery::Melee => aim::hilt(&shooter.build, &shooter.hitboxes(), instance, eye),
            _ => shooter.muzzle(instance),
        };
        // A beam, a rocket or a blast strays as unsteady as the robot is (shooter#133).
        let (yaw, pitch) = match delivery {
            Delivery::Hitscan { .. }
            | Delivery::Bullet { .. }
            | Delivery::Rocket
            | Delivery::Pellets { .. } => crate::accuracy::stray(
                intent.yaw,
                intent.pitch,
                shooter.unsteady,
                crate::accuracy::seed(
                    intent.yaw,
                    intent.pitch,
                    instance.part,
                    shooter.tube(instance),
                    shooter.feet().map(|axis| axis.round() as i32),
                ),
                self.rules.handling.spread,
            ),
            _ => (intent.yaw, intent.pitch),
        };
        let tube = if both_barrels {
            1
        } else {
            shooter.tube(instance)
        };
        self.fighters[slot].firing_eye = Some(eye);
        self.fighters[slot]
            .strays
            .push((instance.part, tube, yaw, pitch));
        let shooter = &self.fighters[slot];
        let seen = self.seen_by(slot);
        let shot = aim::aimed_from(
            intent.first_person,
            &self.world,
            eye,
            muzzle,
            yaw,
            pitch,
            body,
            |hit| slot_of(hit).is_none(),
            seen.iter().map(|(other, _, parts)| (*other, parts)),
        );
        let (from, direction) = (shot.from, shot.direction());
        #[allow(clippy::cast_possible_truncation)]
        self.events.push(Event::Fired {
            slot: slot as u8,
            weapon,
            part: instance.part,
            tube,
            from,
            direction: aim::unit(direction),
        });
        // A launcher's next shot leaves its other tube.
        if weapon.tubes() > 1
            && let Some(index) = shooter
                .build
                .parts()
                .iter()
                .position(|part| part.id == instance.part)
        {
            self.fighters[slot].arsenal.launched(index);
        }
        // The weapon's mod in the shooter's build, if any, and the module it carries decide its
        // damage and range.
        match delivery {
            Delivery::Rocket => {
                self.rockets.push(Rocket::launch(body, from, direction));
            }
            Delivery::Grapple => {
                self.cast_magnet(slot, from, direction, &seen);
            }
            Delivery::Melee => return self.swing(slot, instance, intent.yaw, from, direction),
            Delivery::Hitscan {
                damage,
                range_units,
            } => {
                let mut remaining = seen;
                loop {
                    let shot = self.trace_segment(
                        slot,
                        &remaining,
                        weapon,
                        (from, direction),
                        range_units,
                        damage,
                    );
                    if weapon == Weapon::RailGun
                        && let Target::Fighter(victim, ref blows) = shot.target
                    {
                        self.strike(victim, slot, blows, weapon);
                        remaining.retain(|(other, _, _)| *other != victim);
                    } else {
                        self.land(slot, weapon, damage, shot);
                        break;
                    }
                }
            }
            Delivery::Bullet {
                damage,
                range_units,
            } => {
                self.advance_bullet(
                    Bullet {
                        slot,
                        from,
                        direction,
                        remaining: range_units,
                        damage,
                    },
                    &seen,
                );
            }
            Delivery::Pellets { damage } => {
                // One horizontal kick per granted blast, opposite the aim.
                // Target convergence can differ on the client and must not steer recoil.
                // Eight centimetres per tick is 4.8 m/s before traction slows it.
                let kick = |axis: i32| -axis * (8 * SUBUNITS_PER_UNIT) / crate::trig::TRIG_ONE;
                self.push(
                    slot,
                    [kick(crate::trig::sin(yaw)), 0, kick(crate::trig::cos(yaw))],
                )?;
                let mut launch = |directions: [[i32; 3]; weapons::PELLETS.len()]| {
                    self.pellets.extend(directions.map(|pellet| Pellet {
                        weapon,
                        ..Pellet::launch(body, from, pellet, damage)
                    }));
                };
                launch(weapons::pellets(shot.yaw, shot.pitch));
                if both_barrels {
                    // A quarter turn interleaves the two spreads on the same tick.
                    launch(weapons::PELLETS.map(|(x, y)| {
                        weapons::aim(
                            shot.yaw.wrapping_add_signed(y),
                            shot.pitch.saturating_sub(x),
                        )
                    }));
                }
            }
            Delivery::Acid => self.spray(slot, from, direction),
            // Still igniting: the muzzle glows, nothing burns yet.
            Delivery::Flame { .. } if !self.fighters[slot].arsenal.ignited() => {}
            Delivery::Flame { damage } => self.burn(slot, weapon, from, direction, damage)?,
        }
        Ok(())
    }

    /// Where one ray segment from `from` along the Q16 `direction` ends and what it
    /// strikes: the arena (and the dummies) as they are now, fighters' parts in the supplied
    /// poses (rewound at launch, current in flight), `damage` shared among the parts it meets
    /// ([`Hitboxes::pierce`]).
    fn trace_segment(
        &self,
        slot: usize,
        seen: &[(usize, [f32; 3], Hitboxes)],
        weapon: Weapon,
        (from, direction): ([f32; 3], [i32; 3]),
        range_units: i32,
        damage: i32,
    ) -> Shot {
        let sight = aim::sight(
            &self.world,
            from,
            direction,
            range_units,
            body_of(self.fighters[slot].slot),
            |hit| slot_of(hit).is_none(),
            seen.iter()
                .filter(|(other, _, _)| *other != slot)
                .map(|(other, _, parts)| (*other, parts)),
        );
        let unit = aim::unit(direction);
        if let Some((victim, _)) = sight.fighter
            && let Some((_, _, parts)) = seen.iter().find(|(other, _, _)| *other == victim)
        {
            // Up to the scenery: a plate passes damage on only to parts in front of the wall.
            let reach = sight.scenery.hit.map_or(1.0, |hit| hit.fraction);
            #[allow(clippy::cast_precision_loss)]
            let translation = unit.map(|axis| axis * range_units as f32 * reach);
            let blows = parts.pierce(from, translation, damage, weapon.penetration());
            return Shot {
                beam: Event::Beam {
                    weapon,
                    from,
                    end: sight.end,
                    normal: unit.map(|axis| -axis),
                    struck: true,
                },
                target: Target::Fighter(victim, blows),
                at: sight.end,
            };
        }
        let scenery = sight.scenery;
        Shot {
            beam: Event::Beam {
                weapon,
                from,
                end: scenery.end,
                normal: scenery.hit.map_or([0.0; 3], |hit| hit.normal),
                struck: scenery.hit.is_some(),
            },
            target: scenery
                .hit
                .map_or(Target::Nothing, |hit| self.target_of(hit.body)),
            at: scenery.end,
        }
    }

    /// Advance only rounds already in flight, before this tick's launches.
    fn fly_bullets(&mut self) {
        let count = self.bullets.len();
        if count == 0 {
            return;
        }
        let mut poses = Vec::new();
        for index in 0..count {
            let bullet = self.bullets[index];
            if poses.is_empty() {
                poses.extend(
                    self.fighters
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| f.alive())
                        .map(|(slot, f)| (slot, f.center(), f.hitboxes())),
                );
            }
            if self.advance_bullet(bullet, &poses) {
                // A hit may have detached a part or killed a fighter.
                poses.clear();
            }
        }
        self.bullets.drain(..count);
    }

    fn advance_bullet(&mut self, mut bullet: Bullet, seen: &[(usize, [f32; 3], Hitboxes)]) -> bool {
        let step = bullet.remaining.min(weapons::BULLET_STEP);
        let shot = self.trace_segment(
            bullet.slot,
            seen,
            Weapon::EnergyRifle,
            (bullet.from, bullet.direction),
            step,
            bullet.damage,
        );
        bullet.remaining -= step;
        let hit_robot = matches!(shot.target, Target::Fighter(..));
        if bullet.remaining > 0 && matches!(shot.beam, Event::Beam { struck: false, .. }) {
            bullet.from = shot.at;
            self.bullets.push(bullet);
        }
        self.land(bullet.slot, Weapon::EnergyRifle, bullet.damage, shot);
        hit_robot
    }

    /// One tick of every pellet's flight, in launch order: a pellet that meets a robot's part,
    /// a dummy or the arena ends there ([`Event::Pellet`]) and hurts the part or the dummy.
    fn fly_pellets(&mut self) {
        let mut boxes = self.hitboxes_now();
        let mut index = 0;
        while index < self.pellets.len() {
            let owner = self.pellets[index].owner;
            let world = &self.world;
            let travel = self.pellets[index].fly(|origin, translation| {
                projectile_hit(world, &boxes, owner, origin, translation)
            });
            match travel {
                Travel::Flying => index += 1,
                Travel::Spent => {
                    self.pellets.remove(index);
                }
                Travel::Struck {
                    at,
                    normal,
                    body,
                    damage,
                    origin,
                    translation,
                } => {
                    let pellet = self.pellets.remove(index);
                    let victim = slot_of(body).map(usize::from);
                    let blows = victim
                        .and_then(|victim| boxes.get(victim)?.as_ref())
                        .map(|parts| {
                            parts.pierce(origin, translation, damage, pellet.weapon.penetration())
                        })
                        .unwrap_or_default();
                    let at = blows.first().map_or(at, |blow| blow.at);
                    self.events.push(Event::Pellet {
                        from: pellet.from_units(),
                        at,
                        normal,
                        launched: pellet.age == 0,
                    });
                    let Some(attacker) = slot_of(pellet.owner).map(usize::from) else {
                        continue;
                    };
                    if let Some(victim) = victim {
                        self.strike(victim, attacker, &blows, pellet.weapon);
                        boxes = self.hitboxes_now();
                    } else {
                        match self.target_of(body) {
                            Target::Dummy(dummy) => self.hurt_dummy(dummy, attacker, damage, at),
                            Target::Placeable(index) => {
                                self.scenery.hurt(index, damage);
                            }
                            Target::Fighter(..) | Target::Nothing => {}
                        }
                    }
                }
            }
        }
    }

    /// Shows the shot's beam, then deals its damage to what it struck.
    fn land(&mut self, slot: usize, weapon: Weapon, damage: i32, shot: Shot) {
        self.events.push(shot.beam);
        match shot.target {
            Target::Fighter(victim, blows) => self.strike(victim, slot, &blows, weapon),
            Target::Dummy(index) => self.hurt_dummy(index, slot, damage, shot.at),
            Target::Placeable(index) => {
                self.scenery.hurt(index, damage);
            }
            Target::Nothing => {}
        }
    }

    /// One tick of `slot`'s acid stream: it eats at the first part it meets, where the shooter saw
    /// it, else leaves a pool on the ground it lands on.
    fn spray(&mut self, slot: usize, from: [f32; 3], direction: [i32; 3]) {
        let seen = self.seen_by(slot);
        let fighters = seen.iter().map(|(other, _, parts)| (*other, parts));
        let stream = stream(&self.world, from, direction, fighters);
        self.events.push(Event::Beam {
            weapon: Weapon::AcidSprayer,
            from,
            end: stream.end,
            normal: stream.normal,
            struck: stream.landed || stream.met.is_some(),
        });
        if let Some((victim, origin, step)) = stream.met {
            let blows = seen
                .iter()
                .find(|(other, _, _)| *other == victim)
                .map(|(_, _, parts)| parts.pierce(origin, step, ACID_STREAM_DAMAGE, 0))
                .unwrap_or_default();
            self.strike(victim, slot, &blows, Weapon::AcidSprayer);
        } else if stream.landed && stream.normal[1] > 0.55 {
            self.acid
                .retain(|p| p.owner != slot || !near_patch(p.at, stream.end, 45.));
            if self.acid.len() >= 128 {
                self.acid.remove(0);
            }
            self.acid.push(AcidPatch {
                at: stream.end,
                normal: stream.normal,
                owner: slot,
                expires: self.tick + 600,
            });
        }
    }

    /// Every half second the pools eat at every part standing in one, where the part is
    /// ([`Hitboxes::in_pool`]); a part in several takes the newest one's bite.
    fn corrode(&mut self) {
        self.acid.retain(|p| p.expires > self.tick);
        if self.acid.is_empty() || !self.tick.is_multiple_of(30) {
            return;
        }
        let (radius, depth) = ACID_POOL_UNITS;
        for victim in 0..self.fighters.len() {
            let fighter = &self.fighters[victim];
            if !fighter.alive() {
                continue;
            }
            let parts = fighter.hitboxes();
            let mut bites: Vec<(usize, Blow)> = Vec::new();
            for patch in self.acid.iter().rev() {
                if patch.owner == victim || self.spared(victim, Some(patch.owner)) {
                    continue;
                }
                for (index, at) in parts.in_pool(patch.at, patch.normal, radius, depth) {
                    if bites.iter().all(|(_, blow)| blow.index != index) {
                        bites.push((
                            patch.owner,
                            Blow {
                                index,
                                damage: ACID_POOL_DAMAGE,
                                at,
                            },
                        ));
                    }
                }
            }
            for (owner, blow) in bites {
                self.strike(victim, owner, &[blow], Weapon::AcidSprayer);
            }
        }
    }

    /// One tick of `slot`'s flame from `eye` along the Q16 `direction` ([`weapons::flame`]):
    /// `damage` to every dummy in it and to the part of every fighter in it nearest the eye, as
    /// they are now, the owner excepted.
    fn burn(
        &mut self,
        slot: usize,
        weapon: Weapon,
        eye: [f32; 3],
        direction: [i32; 3],
        damage: i32,
    ) -> Result<(), PhysicsError> {
        let owner = body_of(self.fighters[slot].slot);
        let (flame, burning) = weapons::flame(&self.world, eye, direction, owner, |body| {
            self.dummy_of(body).is_some()
        })?;
        self.events.push(Event::Beam {
            weapon,
            from: eye,
            end: flame.end,
            normal: flame.hit.map_or([0.0; 3], |hit| hit.normal),
            struck: flame.hit.is_some(),
        });
        // The other robots whose parts come within the flame's radius of its path, in slot
        // order, then the dummies in it.
        let axis = [0, 1, 2].map(|index| flame.end[index] - eye[index]);
        #[allow(clippy::cast_precision_loss)]
        let radius = weapons::FLAME_RADIUS_UNITS as f32;
        let mut targets: Vec<(Target, [f32; 3])> = self
            .fighters
            .iter()
            .enumerate()
            .filter(|(victim, fighter)| *victim != slot && fighter.alive())
            .filter_map(|(victim, fighter)| {
                let parts = fighter.hitboxes();
                parts.grown(radius).first(eye, axis)?;
                let (index, at) = parts.nearest(eye)?;
                let blow = Blow { index, damage, at };
                Some((Target::Fighter(victim, vec![blow]), at))
            })
            .collect();
        targets.extend(burning.into_iter().filter_map(|body| {
            let center = self.world.body(body)?.exact_position();
            Some((
                Target::Dummy(self.dummy_of(body)?),
                melee::contact(eye, center),
            ))
        }));
        // The placeable the flame stops on burns too.
        if let Some(hit) = flame.hit
            && let Some(index) = self.scenery.of_body(hit.body)
        {
            targets.push((Target::Placeable(index), flame.end));
        }
        for (target, at) in targets {
            match target {
                Target::Fighter(victim, blows) => self.strike(victim, slot, &blows, weapon),
                Target::Dummy(index) => self.hurt_dummy(index, slot, damage, at),
                Target::Placeable(index) => {
                    self.scenery.hurt(index, damage);
                }
                Target::Nothing => {}
            }
        }
        Ok(())
    }

    /// `slot`'s blade `instance` swung toward `yaw` from its `hilt` (units, where its mount carries
    /// it): every fighter (where the swinger saw it, like hitscan) and dummy it covers
    /// ([`melee::covers`]) with nothing of the arena between is struck (a fighter on its part
    /// nearest the blade), shoved and hurt; a swing that
    /// strikes nobody may still spark on a wall within reach.
    fn swing(
        &mut self,
        slot: usize,
        instance: Instance,
        yaw: u16,
        hilt: [f32; 3],
        direction: [i32; 3],
    ) -> Result<(), PhysicsError> {
        let swinger = &self.fighters[slot];
        let edge = melee::edge(&swinger.build, instance.part);
        let body = body_of(swinger.slot);
        let [x, _, z] = swinger.feet();
        let in_sight = |world: &World, at: [f32; 3]| {
            let along = [0, 1, 2].map(|axis| at[axis] - hilt[axis]);
            world
                .cast_ray(hilt, along, |hit| hit.0 < FIRST_PLAYER_BODY)
                .is_none()
        };
        let covered = |center: [f32; 3]| melee::covers([x, hilt[1], z], yaw, edge.reach, center);
        let fighters: Vec<(usize, Blow)> = self
            .seen_by(slot)
            .into_iter()
            .filter(|(_, center, _)| covered(*center))
            .filter_map(|(other, _, parts)| {
                let (index, at) = parts
                    .nearest(hilt)
                    .filter(|(_, at)| in_sight(&self.world, *at))?;
                Some((
                    other,
                    Blow {
                        index,
                        damage: edge.damage,
                        at,
                    },
                ))
            })
            .collect();
        let dummies: Vec<(usize, [f32; 3])> = (0..self.dummies.len())
            .filter_map(|index| Some((index, self.dummies[index].center(&self.world)?)))
            .filter(|(_, center)| {
                covered(*center) && in_sight(&self.world, melee::contact(hilt, *center))
            })
            .collect();
        let strike = |at: [f32; 3]| {
            let normal = [hilt[0] - at[0], 0.0, hilt[2] - at[2]];
            let length = libm::hypotf(normal[0], normal[2]).max(f32::EPSILON);
            Event::Beam {
                weapon: Weapon::EnergyBlade,
                from: hilt,
                end: at,
                normal: normal.map(|axis| axis / length),
                struck: true,
            }
        };
        if fighters.is_empty() && dummies.is_empty() {
            let wall = weapons::trace(&self.world, hilt, direction, edge.reach, body, |hit| {
                hit.0 < FIRST_PLAYER_BODY
            });
            if let Some(hit) = wall.hit {
                self.events.push(Event::Beam {
                    weapon: Weapon::EnergyBlade,
                    from: hilt,
                    end: wall.end,
                    normal: hit.normal,
                    struck: true,
                });
                // A placeable within reach takes the blade.
                if let Some(index) = self.scenery.of_body(hit.body) {
                    self.scenery.hurt(index, edge.damage);
                }
            }
            return Ok(());
        }
        for (victim, blow) in fighters {
            self.events.push(strike(blow.at));
            self.push(victim, melee::knockback(yaw))?;
            self.strike(victim, slot, &[blow], Weapon::EnergyBlade);
        }
        for (index, center) in dummies {
            let at = melee::contact(hilt, center);
            self.events.push(strike(at));
            self.hurt_dummy(index, slot, edge.damage, at);
        }
        Ok(())
    }

    /// A blast at `at` from `owner`'s rocket: splash damage and knockback to every standing
    /// dummy, and to every fighter in reach knockback (by its centre) and splash damage on each
    /// of its parts within reach ([`Hitboxes::blast`]). The owner takes [`SELF_SPLASH_PERCENT`]
    /// of its share (and the full push: rocket jumps).
    fn explode(&mut self, at: [f32; 3], owner: BodyId) -> Result<(), PhysicsError> {
        self.events.push(Event::Exploded { at });
        let attacker = slot_of(owner).map_or(0, usize::from);
        for index in 0..self.dummies.len() {
            let Some(center) = self.dummies[index].center(&self.world) else {
                continue;
            };
            if let Some((damage, _)) = weapons::splash(at, center) {
                self.hurt_dummy(index, attacker, damage, center);
            }
        }
        // Every damageable placeable in reach, by the point of its pieces nearest the blast.
        for index in 0..self.scenery.placeables().len() {
            if !self.scenery.placeables()[index].damageable() {
                continue;
            }
            let Some(point) = self.scenery.nearest(&self.arena, index, at) else {
                continue;
            };
            if let Some(damage) = weapons::falloff(
                at,
                point,
                weapons::SPLASH_RADIUS_UNITS,
                weapons::SPLASH_DAMAGE,
            ) {
                self.scenery.hurt(index, damage);
            }
        }
        for slot in 0..self.fighters.len() {
            if !self.fighters[slot].alive() {
                continue;
            }
            let center = self.fighters[slot].center();
            if let Some((_, push)) = weapons::splash(at, center) {
                self.push(slot, push)?;
            }
            let fighter = &self.fighters[slot];
            let blows: Vec<Blow> = fighter
                .hitboxes()
                .blast(at, weapons::SPLASH_RADIUS_UNITS, weapons::SPLASH_DAMAGE)
                .into_iter()
                .map(|blow| Blow {
                    damage: if slot == attacker {
                        blow.damage * SELF_SPLASH_PERCENT / 100
                    } else {
                        blow.damage
                    },
                    ..blow
                })
                .collect();
            self.strike(slot, attacker, &blows, Weapon::RocketLauncher);
        }
        Ok(())
    }
}
