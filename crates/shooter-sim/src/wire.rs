//! The match on the wire, inside game-server's command and snapshot frames: a person's input
//! (one per tick) and the shared snapshot every client gets each tick (the match's map, the
//! fighters with their mechanical robots' exact state (every body's motion, the parts that came
//! off, the gait clock: what a client resumes prediction from), their robot builds, the charge in each
//! one's energy pool, every part's health (what it has lost follows from them,
//! [`crate::damage`]) and the module each carries, the rockets, the shotgun pellets, the module
//! pads, the modules dropped at deaths, the arena placeables' health ([`crate::scenery`]: the
//! damaged ones, by stable ID) and the tick's events), each fighter's field repair under way
//! and the parts it may repair now ([`crate::repair`]), each fighter's self-destruct countdown
//! ([`crate::destruct`]), and the physical debris with its exact
//! motion ([`crate::mechanics::DebrisState`]). Robot builds travel as raw codes and are
//! decoded
//! through [`crate::robot::Catalog::validate`], so a tampered build is rejected, not stored; a
//! part health above its catalog health, or a charge above the capacity of the parts still
//! connected, or a repair naming a part the build lacks or a module that is none, is malformed.
//! Little-endian; positions and velocities travel as exact `f32` bits.
//!
//! The in-process practice match builds the same [`Snapshot`], so both modes draw through one
//! path.

use crate::balance::Balance;
use crate::bindings::{
    Binding, Bindings, MAX_BINDINGS, MAX_GROUP, MAX_MOTORS, Mode, Motors, Output, Source, Target,
};
use crate::control::{self, ControlPoint, Holder, Zone};
use crate::damage::PartDamage;
use crate::energy::Pool;
use crate::grapple::{Hook, Target as MagneticTarget};
use crate::handling::Handling;
use crate::maps::MapId;
use crate::mechanics::{
    Command as MechCommand, Controls, DebrisState, Gait, GaitChoice, Layout, MAX_DEBRIS,
    RobotState, State as MechState,
};
use crate::physics::Vec3i;
use crate::physics::articulated::{Child, Motion as BodyMotion, Pose, Shape};
use crate::pickups::{ArenaModule, Carried, DROP_LIFETIME_TICKS, Drop, Item};
use crate::player::{Intent, Motion};
use crate::repair::{self, Order, Repair};
use crate::robot::{
    Assembly, AssemblyError, BETA, Candidate, Catalog, FIELD, MAX_PARTS, ModId, PartId, PartTypeId,
    RawMount, RawPart,
};
use crate::salvage::Salvage;
use crate::scenery::PlaceableState;
use crate::session::{Event, Fighter, Phase, Pilot, Session};
use crate::weapons::{Cooldowns, Instance, Select, Triggers, Weapon};
use std::fmt;

/// 62: snapshots carry the numbers the host changed after the handling: a count, then each one's place
/// (u8) and percentage (u16).
/// 61: a sprayer lands its jet where it is aimed, up to twelve metres off, and there is one for oil:
/// `pools` lists acid and oil, and which oil burns; robots slide on oil.
/// 60: the acid sprayer throws four times as much, thicker acid, in wider and deeper puddles; the
/// clients run the same liquid as the host.
/// 59: acid is a liquid ([`crate::liquid`]): a sprayer's beam is its jet's first metre, not where
/// it lands, and its puddles are listed.
/// 58: an input says whether it is played in first person and no longer holds resupply. Robots
/// refill standing still, are faster on more legs and wheels, swing blades where they are mounted,
/// carry what their magnet brings, drop what they lose to the ground and stay inside the map; acid
/// eats the parts in it, rockets hurt less, and there is an energy sword.
/// 57: snapshots carry the mass a refitted robot started its life with, and a live build may be
/// past the build points.
/// 56: a pickup pad holds a module, a catalog part or ammunition.
/// 55: the resupply stations' machines are solid, which moves the breakable pieces' body IDs.
/// 54: arms that do not rest upright with their gun ahead have no yaw stops, and on
/// wheels and tracks faster hinges, which changes prediction.
/// 53: arms aim past nearby scenery, turn all the way round on wheels and tracks and brake without
/// power, which changes prediction.
/// 52: longer laser burn with 16-bit heat, and arms that follow the aim from the hip.
/// 51: larger build budget and higher leg capacity change validation and prediction.
/// 50: expanded arenas change collision and the placement IDs in snapshots.
/// 49: stable bag slots and the weapon responsible for each hit.
/// 48: carried salvage and collect, store and discard commands.
/// 47: magnetic grapple targets.
/// 46: pump drum, acid reservoir and surface patches.
/// 45: bullets, rifle magazines and laser heat in snapshots.
/// 43: snapshots carry in-progress installations.
/// 42: inputs carry an optional field rebuild action. Loose items may be non-weapon parts.
/// 41: snapshots carry the handling's twelve u16 knobs (shooter#238: the wheel and track
/// knobs and the upright assist follow the six), in [`Handling::NAMES`]' order.
/// 40: snapshots carry the control point (shooter#59) after the handling: a presence byte, then
/// its zone (base x, y, z, radius and height as i32s), target (u16), the teams' ticks held (two
/// u32s), holder byte (0 nobody, 1 Blue, 2 Red, 3 contested) and the round's winning team.
/// 39: snapshots carry the match's handling (shooter#223): six u16 knobs after the frag limit.
/// 38: a build's root part may be turned (shooter#73): its angles follow its flags like a
/// mounted part's ([`crate::robot::Assembly::root_turn`]).
/// 37: snapshots carry each fighter's unsteadiness for aiming (shooter#133).
/// 36: no slide or air jump (shooter#133): a fighter's motion byte keeps bits 0, 1 and 3 to 6
/// clear, and the same inputs move a robot otherwise, so older peers are refused.
/// 35: an input's second flags byte may hold resupply beside the salvage press, and snapshots
/// carry the station serving each fighter and for how long (shooter#129).
/// 34: snapshots carry each fighter's rounds of each ammunition type and the ammunition dead
/// robots dropped, and the `AmmoDropped` and `AmmoTaken` events (shooter#185).
/// 33: an input may carry a salvage press, snapshots the salvage items and the next item ID, and
/// the `SalvageDropped`, `SalvageTaken` and `SalvageRefused` events (shooter#184).
/// 32: snapshots carry what is left of each fighter's intervals (every gun copy's refire, the
/// rocket launchers' salvo spacing, a swing's lockout, the blade's and the grapple module's
/// refire, the flame's ignition) in place of the grapple module's alone (shooter#163).
/// 31: an input may carry a self-destruct press and snapshots each fighter's self-destruct
/// countdown and the `Destruct` and `Detonated` events (shooter#131).
/// 30: a build's pitched or rolled (or finely turned) parts are seated on their socket's face
/// and reserve the cells they lie over (shooter#124): the same bytes mean other rules, so older
/// peers are refused.
/// 29: snapshots carry each fighter's ticks until its grapple module may hook again
/// (shooter#104). 28: snapshots carry the tube each fighter's rocket pods fire next from and a
/// `Fired` event the tube it left (shooter#102). 27: builds may name the combustion chassis (codes 4 to 6)
/// and the engine (36), and the flamethrower and a combustion drive burn fuel (shooter#130): the same bytes mean other
/// rules, so older peers are refused. 26: snapshots carry each fighter's fuel beside its electricity, and a robot's state both
/// (shooter#128); 25: an input's actuator command may tell a joint to track the camera's
/// target, for the host to resolve (shooter#132, [`MechCommand::Track`]), and a layout's
/// binding may track; 24: inputs carry per-copy fire requests (shooter#127, [`Triggers`]: the guns the person's
/// direct weapon bindings and groups ask to fire) and a layout's binding may fire guns; 23:
/// weapons are addressed by mounted copy (shooter#125): an input's switch names a weapon or
/// an exact weapon part, a fighter's held weapon and a shot's `Fired` event carry the part;
/// 22: inputs carry the actuator commands the person's control layout resolved
/// ([`crate::bindings::Motors`], shooter#74); 21: inputs carry the grapple module's own key
/// (shooter#104); 20: snapshots carry the physical debris (shooter#75); 19: inputs carry a
/// repair order, snapshots each fighter's repair and repairable parts (shooter#61); 18 added
/// the dropped modules (shooter#62), 17 the placeables (shooter#60).
pub const WIRE_VERSION: u8 = 62;
const NONE: u8 = u8::MAX;
/// An input's repair byte for [`Order::Stop`] (any other but [`NONE`] is a part ID to start on).
const REPAIR_STOP: u8 = u8::MAX - 1;

/// A build part's flags: it has a parent, it is turned, it carries a mod.
const MOUNTED: u8 = 1;
const TURNED: u8 = 2;
const MODDED: u8 = 4;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WireError {
    Malformed(&'static str),
    /// A well-formed robot build that breaks a build rule.
    Build(AssemblyError),
}

impl fmt::Display for WireError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(reason) => write!(formatter, "malformed shooter message: {reason}"),
            Self::Build(error) => write!(formatter, "rejected robot build: {error}"),
        }
    }
}

impl std::error::Error for WireError {}

/// Who controls a slot, as clients see it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Controller {
    Human(u32),
    Bot,
}

/// One occupied slot.
#[derive(Clone, Debug, PartialEq)]
pub struct FighterState {
    pub slot: u8,
    pub controller: Controller,
    pub alive: bool,
    pub frags: i32,
    pub deaths: i32,
    pub held: Instance,
    /// The tube each of its launchers fires next from ([`crate::weapons::Arsenal::tubes`]):
    /// a predicting client and the drawn robot use the host's (shooter#102).
    pub tubes: u32,
    pub yaw: u16,
    pub pitch: i16,
    /// Its centre ([`Fighter::center`]), units (zero while dead).
    pub position: [f32; 3],
    /// Its robot's root body's velocity, units per tick.
    pub velocity: [f32; 3],
    pub motion: Motion,
    /// Its mechanical robot's exact state, while it is alive: every body's motion, the parts
    /// that came off and the gait clock ([`crate::mechanics::RobotState`]; the charge is
    /// `energy`). A client resumes its prediction from it and draws the parts from it
    /// ([`RobotState::part_frames`]).
    pub robot: Option<RobotState>,
    /// Its grapple hook while set (exact, for prediction and the cable).
    pub hook: Option<Hook>,
    /// What is left of its intervals ([`crate::weapons::Arsenal::cooldowns`]): each gun copy's
    /// refire, the rocket launchers' salvo spacing, a swing's lockout, the blade's and the
    /// grapple module's refire and the flame's ignition. A predicting client resumes the
    /// host's, so it refuses and grants shots, swings and hooks as the host does (shooter#104,
    /// shooter#163).
    pub cooldowns: Cooldowns,
    /// Ticks until it respawns, while dead.
    pub respawn_in: u32,
    /// The last input sequence applied (people only).
    pub ack: u32,
    /// The robot it is built as this life.
    pub build: Assembly,
    /// The build it comes back as at its next spawn.
    pub configured: Assembly,
    /// The mass (kg) it started this life with once its build changed in the field
    /// ([`Fighter::load`]): a predicting client moves it as the host does.
    pub started_kg: Option<u16>,
    /// The module pickup it carries and the uses it has left.
    pub carried: Option<Carried>,
    /// The electricity it holds, milli-units ([`crate::energy`]); the pool of its build's
    /// connected parts ([`crate::energy::Pool::attached`]) has the capacity.
    pub energy: u32,
    /// The fuel it holds, milli-units, within its connected tanks.
    pub fuel: u32,
    /// The rounds of each ammunition type it holds, within its connected magazines
    /// ([`crate::ammo`]).
    pub ammo: crate::ammo::Rounds,
    /// Its part healths this life and, following from them, the parts it has lost
    /// ([`crate::damage`]); the root chassis' health is its life.
    pub parts: PartDamage,
    /// Its field repair under way ([`crate::repair`]): the part, the module, the progress and
    /// any pause, for the HUD and a predicting client.
    pub repair: Option<Repair>,
    /// The parts it may start a repair on now (bits by index, [`Fighter::repairable`]): what
    /// its repair menu lists.
    pub repairable: u32,
    /// While its self-destruct counts down ([`crate::destruct`]): the ticks until it goes off
    /// (0: on the next tick). What every client shows and a predicting client resumes.
    pub destruct_in: Option<u32>,
    /// How unsteady it is for aiming, in thousandths (shooter#133, [`crate::accuracy`]): a
    /// predicting client strays its shots as the host does.
    pub unsteady: u16,
    /// The resupply station serving it this tick and for how many ticks in a row
    /// ([`crate::resupply`]): what every client lights and a predicting client resumes.
    pub resupply: Option<crate::resupply::Resupplying>,
}

impl FighterState {
    /// Its root chassis' health: its life.
    #[must_use]
    pub fn chassis_health(&self) -> u16 {
        self.parts.chassis_health(&self.build)
    }
}

/// A pickup pad: where it lies (units, the map's anchor), what it holds and the ticks until that
/// is there (0: ready to take).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PickupState {
    pub center: Vec3i,
    pub item: Item,
    pub ready_in: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RocketState {
    pub position: [f32; 3],
    pub age: u32,
}

/// A shotgun pellet in flight: this tick's stretch of its path, for drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PelletState {
    pub from: [f32; 3],
    pub to: [f32; 3],
    /// It was fired this tick (`from` is the shooter's muzzle).
    pub launched: bool,
}

/// The whole match after a tick.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub tick: u32,
    /// The catalogued map the match is played on (`None`: a scripted arena outside the
    /// catalog); a client builds its arena from it ([`MapId::arena`]).
    pub map: Option<MapId>,
    pub phase: Phase,
    pub frag_limit: i32,
    /// The match's handling (shooter#223): a client predicts with it.
    pub handling: crate::handling::Handling,
    /// The numbers the host changed ([`crate::balance`]): a client predicts with them.
    pub balance: Balance,
    /// The control point in a control-point match (shooter#59): what the HUD and the world's
    /// zone show.
    pub control: Option<crate::control::ControlPoint>,
    pub fighters: Vec<FighterState>,
    pub rockets: Vec<RocketState>,
    pub pellets: Vec<PelletState>,
    /// Where acid and oil lie on the arena ([`crate::liquid::Spill::pools`]).
    pub pools: Vec<crate::liquid::Pool>,
    /// The module pads, in the map's order.
    pub pickups: Vec<PickupState>,
    /// The modules dead carriers dropped, oldest first, exact (a client predicts taking them).
    pub drops: Vec<Drop>,
    /// The intact weapons lying on the floor, oldest first, exact (a client predicts claiming
    /// them), and the ID the next one takes ([`crate::salvage`]).
    pub salvage: Vec<Salvage>,
    pub next_salvage: u16,
    /// The ammunition dead robots dropped, oldest first, exact ([`crate::ammo`]).
    pub ammo_drops: Vec<crate::ammo::AmmoDrop>,
    /// The arena's damaged placeables by ascending stable ID, at what health they have left (0:
    /// broken); every other one is whole ([`crate::scenery`]).
    pub scenery: Vec<PlaceableState>,
    pub events: Vec<Event>,
    /// The names people picked, by slot (slots without one show as "Player N").
    pub names: Vec<(u8, String)>,
    /// The physical debris, in the order it came off, exactly (shooter#75): what clients draw
    /// and a predictor resumes with.
    pub debris: Vec<DebrisState>,
}

impl Snapshot {
    /// The carrier of a loose weapon being reeled in, before installation.
    #[must_use]
    pub fn retrieving(&self, id: u16) -> Option<(u8, Hook)> {
        self.fighters.iter().find_map(|f| {
            let hook = f.hook?;
            matches!(hook.target,MagneticTarget::Weapon{id:item,..} if item==id)
                .then_some((f.slot, hook))
        })
    }

    /// The name `slot`'s person picked.
    #[must_use]
    pub fn name(&self, slot: u8) -> Option<&str> {
        self.names
            .iter()
            .find(|(named, _)| *named == slot)
            .map(|(_, name)| name.as_str())
    }

    /// The fighter person `id` plays.
    #[must_use]
    pub fn of_player(&self, id: u32) -> Option<&FighterState> {
        self.fighters
            .iter()
            .find(|fighter| fighter.controller == Controller::Human(id))
    }

    #[must_use]
    pub fn slot(&self, slot: u8) -> Option<&FighterState> {
        self.fighters.iter().find(|fighter| fighter.slot == slot)
    }
}

fn state_of(session: &Session, robots: &[RobotState], fighter: &Fighter) -> Option<FighterState> {
    let controller = match fighter.pilot {
        Pilot::Open => return None,
        Pilot::Human { id } => Controller::Human(id),
        Pilot::Bot(_) => Controller::Bot,
    };
    let robot = robots
        .iter()
        .find(|robot| robot.slot == fighter.slot)
        .filter(|_| fighter.alive())
        .map(|robot| RobotState {
            charge: fighter.energy,
            fuel: fighter.fuel,
            ..robot.clone()
        });
    #[allow(clippy::cast_precision_loss)]
    let per_tick = |velocity: [f32; 3]| velocity.map(|axis| axis / f32::from(crate::TICK_HZ));
    Some(FighterState {
        slot: fighter.slot,
        controller,
        alive: fighter.alive(),
        frags: fighter.frags,
        deaths: fighter.deaths,
        held: fighter.arsenal.held,
        tubes: fighter.arsenal.tubes,
        yaw: fighter.intent.yaw,
        pitch: fighter.intent.pitch,
        position: if fighter.alive() {
            fighter.center()
        } else {
            [0.0; 3]
        },
        velocity: per_tick(fighter.velocity()),
        motion: fighter.motion,
        robot,
        hook: fighter.hook,
        cooldowns: fighter.arsenal.cooldowns(session.ticks()),
        respawn_in: fighter
            .respawn_at
            .map_or(0, |at| at.saturating_sub(session.ticks())),
        ack: fighter.ack,
        build: fighter.build,
        configured: fighter.configured,
        started_kg: fighter.started_kg,
        carried: fighter.carried,
        energy: fighter.energy,
        fuel: fighter.fuel,
        ammo: fighter.ammo,
        parts: fighter.parts,
        repair: fighter.repair,
        repairable: fighter.repairable(),
        destruct_in: fighter
            .destruct
            .map(|at| at.saturating_sub(session.ticks())),
        unsteady: fighter.unsteady,
        resupply: fighter.resupply,
    })
}

impl Session {
    /// The match as clients see it after the last tick.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        let robots = self.mechanics.state().robots;
        Snapshot {
            tick: self.ticks(),
            map: self.map,
            phase: self.phase,
            frag_limit: self.rules.frag_limit,
            handling: self.rules.handling,
            balance: self.rules.balance,
            control: self.control,
            fighters: self
                .fighters
                .iter()
                .filter_map(|fighter| state_of(self, &robots, fighter))
                .collect(),
            rockets: self
                .rockets
                .iter()
                .map(|rocket| RocketState {
                    position: rocket.position_units(),
                    age: rocket.age,
                })
                .collect(),
            pools: self.pools.clone(),
            pellets: self
                .pellets
                .iter()
                .map(|pellet| PelletState {
                    from: pellet.from_units(),
                    to: pellet.position_units(),
                    launched: pellet.age == 1,
                })
                .collect(),
            pickups: self
                .pickups
                .iter()
                .map(|pickup| PickupState {
                    center: pickup.pad.center,
                    item: pickup.holds.item,
                    ready_in: pickup.ready_in,
                })
                .collect(),
            drops: self.drops.clone(),
            salvage: self.salvage.clone(),
            next_salvage: self.next_salvage,
            ammo_drops: self.ammo_drops.clone(),
            scenery: self.scenery.state(),
            events: self.events.clone(),
            names: self
                .fighters
                .iter()
                .filter(|fighter| fighter.human().is_some())
                .filter_map(|fighter| Some((fighter.slot, fighter.name.clone()?)))
                .collect(),
            debris: self.mechanics.debris().to_vec(),
        }
    }
}

#[derive(Default)]
struct Out(Vec<u8>);

impl Out {
    fn mount(&mut self, at: RawMount) {
        self.u8(at.parent);
        self.u8(at.socket);
        self.u16(at.yaw);
        self.u16(at.pitch);
        self.u16(at.roll);
    }
    fn u8(&mut self, value: u8) {
        self.0.push(value);
    }
    fn u16(&mut self, value: u16) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }
    fn u32(&mut self, value: u32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }
    fn i32(&mut self, value: i32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }
    fn vec3(&mut self, value: [f32; 3]) {
        for axis in value {
            self.u32(axis.to_bits());
        }
    }
    fn option(&mut self, value: Option<u8>) {
        self.u8(value.unwrap_or(NONE));
    }
    fn weapon(&mut self, weapon: Weapon) {
        self.u8(weapon.index());
    }
    /// A weapon copy: its part ID, then its weapon.
    fn instance(&mut self, instance: Instance) {
        self.u8(instance.part.0);
        self.weapon(instance.weapon);
    }
    /// A switch request: [`NONE`], or 0 and a weapon, or 1 and a part ID.
    fn select(&mut self, select: Option<Select>) {
        match select {
            None => self.u8(NONE),
            Some(Select::Weapon(weapon)) => {
                self.u8(0);
                self.weapon(weapon);
            }
            Some(Select::Part(part)) => {
                self.u8(1);
                self.u8(part.0);
            }
        }
    }
    /// A fighter's intervals left (shooter#163): the guns' lockout, the blade's and the
    /// grapple module's refire (u16 each), each salvo-limited family's spacing (u16, in
    /// [`Weapon::ALL`] order), the flame's ignition (u8), then a count of the gun copies still
    /// refiring and per copy its part ID and ticks left (u16), in ascending part order.
    fn cooldowns(&mut self, cooldowns: &Cooldowns) {
        self.u16(cooldowns.guns);
        self.u16(cooldowns.blade);
        self.u16(cooldowns.grapple);
        for weapon in Weapon::ALL
            .into_iter()
            .filter(|weapon| weapon.salvo().is_some())
        {
            self.u16(cooldowns.families[usize::from(weapon.index())]);
        }
        self.u8(cooldowns.flaming);
        let loads = cooldowns.loads.entries();
        self.u8(u8::try_from(loads.len()).unwrap_or(u8::MAX));
        for &(part, load) in loads {
            use crate::weapons::Load;
            self.u8(part.0);
            let (tag, value) = match load {
                Load::Ready => unreachable!("only non-default loads are stored"),
                Load::Magazine(n) => (1, n),
                Load::Drum(n) => (5, n),
                Load::Refilling { missing, left } => (10 + missing, left),
                Load::Tank(t) => (6 + (t >> 8) as u8, t as u8),
                Load::Flushing(t) => (8 + (t >> 8) as u8, t as u8),
                Load::Reloading(t) => (2, t),
                Load::Laser { heat, locked } => (if locked { 4 } else { 3 }, heat as u8),
            };
            self.u8(tag);
            self.u8(value);
            if let Load::Laser { heat, .. } = load {
                self.u8((heat >> 8) as u8);
            }
        }
        let refiring = cooldowns.refiring();
        self.u8(u8::try_from(refiring.len()).unwrap_or(u8::MAX));
        for (part, left) in refiring {
            self.u8(part.0);
            self.u16(*left);
        }
    }
    fn module(&mut self, module: ArenaModule) {
        self.u8(module.tag());
    }
    fn item(&mut self, item: Item) {
        match item {
            Item::Module(module) => {
                self.u8(0);
                self.module(module);
            }
            Item::Part(kind) => {
                self.u8(1);
                self.u8(kind.0);
            }
            Item::Ammo(rounds) => {
                self.u8(2);
                for left in rounds {
                    self.u16(left);
                }
            }
        }
    }
    fn carried(&mut self, carried: Carried) {
        self.module(carried.module);
        self.u8(carried.uses_left);
    }
    /// A robot build's component tree in canonical (part ID) order: a part count, then per part
    /// its ID, its part type code and a flags byte, then its parent's ID and socket if it is
    /// mounted, its orientation's three angles (u16 each) if it is turned (the root's turn on
    /// the root, shooter#73), and its mod's code if it carries one.
    fn build(&mut self, build: &Assembly) {
        let candidate = build.candidate();
        self.u8(count(candidate.parts.len()));
        for part in &candidate.parts {
            self.u8(part.id);
            self.u8(part.kind);
            let angles = part.mount.map_or(candidate.root_turn, |mount| {
                (mount.yaw, mount.pitch, mount.roll)
            });
            let turned = angles != (0, 0, 0);
            self.u8([
                (part.mount.is_some(), MOUNTED),
                (turned, TURNED),
                (part.modification.is_some(), MODDED),
            ]
            .iter()
            .filter(|(set, _)| *set)
            .fold(0, |flags, (_, flag)| flags | flag));
            if let Some(mount) = part.mount {
                self.u8(mount.parent);
                self.u8(mount.socket);
            }
            if turned {
                self.u16(angles.0);
                self.u16(angles.1);
                self.u16(angles.2);
            }
            if let Some(code) = part.modification {
                self.u8(code);
            }
        }
    }
    fn gait(&mut self, gait: GaitChoice) {
        self.u8(match gait {
            GaitChoice::Suggested => GAIT_SUGGESTED,
            GaitChoice::Preset(Gait::Biped) => GAIT_BIPED,
            GaitChoice::Preset(Gait::Quadruped) => GAIT_QUADRUPED,
            GaitChoice::Unison => GAIT_UNISON,
        });
    }
    /// A command's kind and value.
    fn command(&mut self, command: MechCommand) {
        let (kind, value) = match command {
            MechCommand::Idle => (COMMAND_IDLE, 0),
            MechCommand::Rate(rate) => (COMMAND_RATE, rate),
            MechCommand::Angle(angle) => (COMMAND_ANGLE, angle),
            MechCommand::Stride(stride) => (COMMAND_STRIDE, i16::from(stride)),
            MechCommand::Track => (COMMAND_TRACK, 0),
        };
        self.u8(kind);
        self.0.extend_from_slice(&value.to_le_bytes());
    }
    /// An input's actuator commands ([`Motors`]): the gait, a count (at most [`MAX_MOTORS`]),
    /// then per part its ID and its command.
    fn motors(&mut self, motors: &Motors) {
        self.gait(motors.gait);
        self.u8(count(motors.commands().len()));
        for &(part, command) in motors.commands() {
            self.u8(part.0);
            self.command(command);
        }
    }
    /// An input's per-copy fire requests ([`Triggers`], shooter#127): a count (at most
    /// [`MAX_PARTS`]), then each part's ID, ascending.
    fn triggers(&mut self, triggers: &Triggers) {
        self.u8(count(triggers.parts().len()));
        for part in triggers.parts() {
            self.u8(part.0);
        }
    }
    /// A length byte, then up to 255 bytes of UTF-8 (cut at a character boundary).
    fn text(&mut self, text: &str) {
        let mut end = text.len().min(usize::from(u8::MAX));
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        self.u8(count(end));
        self.0.extend_from_slice(&text.as_bytes()[..end]);
    }
}

struct In<'a>(&'a [u8]);

impl In<'_> {
    fn mount(&mut self) -> Result<RawMount, WireError> {
        Ok(RawMount {
            parent: self.u8()?,
            socket: self.u8()?,
            yaw: self.u16()?,
            pitch: self.u16()?,
            roll: self.u16()?,
        })
    }
    fn take<const N: usize>(&mut self) -> Result<[u8; N], WireError> {
        let (head, rest) = self
            .0
            .split_first_chunk::<N>()
            .ok_or(WireError::Malformed("truncated"))?;
        self.0 = rest;
        Ok(*head)
    }
    fn u8(&mut self) -> Result<u8, WireError> {
        Ok(self.take::<1>()?[0])
    }
    fn u16(&mut self) -> Result<u16, WireError> {
        Ok(u16::from_le_bytes(self.take()?))
    }
    fn u32(&mut self) -> Result<u32, WireError> {
        Ok(u32::from_le_bytes(self.take()?))
    }
    fn i32(&mut self) -> Result<i32, WireError> {
        Ok(i32::from_le_bytes(self.take()?))
    }
    fn vec3(&mut self) -> Result<[f32; 3], WireError> {
        Ok([
            f32::from_bits(self.u32()?),
            f32::from_bits(self.u32()?),
            f32::from_bits(self.u32()?),
        ])
    }
    fn option(&mut self) -> Result<Option<u8>, WireError> {
        Ok(Some(self.u8()?).filter(|value| *value != NONE))
    }
    fn weapon(&mut self) -> Result<Weapon, WireError> {
        Weapon::from_index(self.u8()?).ok_or(WireError::Malformed("unknown weapon"))
    }
    fn instance(&mut self) -> Result<Instance, WireError> {
        Ok(Instance {
            part: PartId(self.u8()?),
            weapon: self.weapon()?,
        })
    }
    fn select(&mut self) -> Result<Option<Select>, WireError> {
        Ok(match self.u8()? {
            NONE => None,
            0 => Some(Select::Weapon(self.weapon()?)),
            1 => Some(Select::Part(PartId(self.u8()?))),
            _ => return Err(WireError::Malformed("unknown weapon switch")),
        })
    }
    /// Inverse of `Out::cooldowns`: the copies refiring in ascending part order, each with
    /// ticks left, at most [`MAX_PARTS`].
    fn rounds(&mut self) -> Result<crate::ammo::Rounds, WireError> {
        let mut rounds = crate::ammo::Rounds::default();
        for left in &mut rounds {
            *left = self.u16()?;
        }
        Ok(rounds)
    }

    fn cooldowns(&mut self) -> Result<Cooldowns, WireError> {
        let mut cooldowns = Cooldowns::default();
        cooldowns.guns = self.u16()?;
        cooldowns.blade = self.u16()?;
        cooldowns.grapple = self.u16()?;
        for weapon in Weapon::ALL
            .into_iter()
            .filter(|weapon| weapon.salvo().is_some())
        {
            cooldowns.families[usize::from(weapon.index())] = self.u16()?;
        }
        cooldowns.flaming = self.u8()?;
        for _ in 0..self.u8()? {
            let part = PartId(self.u8()?);
            use crate::weapons::{LASER_LIMIT, Load, RELOAD_TICKS, RIFLE_MAG};
            let tag = self.u8()?;
            let value = self.u8()?;
            let ticks = u16::from(value) + u16::from(tag & 1) * 256;
            let load = match tag {
                5 if (1..=8).contains(&value) => Load::Drum(value),
                11..=18 if (1..=(tag - 10) * 30).contains(&value) => Load::Refilling {
                    missing: tag - 10,
                    left: value,
                },
                6 | 7 if (1..300).contains(&ticks) => Load::Tank(ticks),
                8 | 9 if (1..=301).contains(&ticks) => Load::Flushing(ticks),
                1 if (1..RIFLE_MAG).contains(&value) => Load::Magazine(value),
                2 if (1..=RELOAD_TICKS).contains(&value) => Load::Reloading(value),
                3 | 4 => {
                    let heat = u16::from(value) + u16::from(self.u8()?) * 256;
                    if !(1..=LASER_LIMIT).contains(&heat) {
                        return Err(WireError::Malformed("invalid laser heat"));
                    }
                    Load::Laser {
                        heat,
                        locked: tag == 4,
                    }
                }
                _ => return Err(WireError::Malformed("invalid weapon load")),
            };
            if !cooldowns.loads.push(part, load) {
                return Err(WireError::Malformed("weapon loads out of order"));
            }
        }
        for _ in 0..self.u8()? {
            let part = PartId(self.u8()?);
            if !cooldowns.push_refire(part, self.u16()?) {
                return Err(WireError::Malformed("a gun's refire out of order"));
            }
        }
        Ok(cooldowns)
    }
    fn module(&mut self) -> Result<ArenaModule, WireError> {
        ArenaModule::from_tag(self.u8()?).ok_or(WireError::Malformed("unknown module"))
    }
    fn item(&mut self) -> Result<Item, WireError> {
        Ok(match self.u8()? {
            0 => Item::Module(self.module()?),
            1 => {
                let kind = PartTypeId(self.u8()?);
                BETA.part_type(kind)
                    .ok_or(WireError::Malformed("unknown part on a pad"))?;
                Item::Part(kind)
            }
            2 => Item::Ammo(self.rounds()?),
            _ => return Err(WireError::Malformed("unknown pickup")),
        })
    }
    /// A module and its uses left: at least one, at most a fresh one's.
    fn carried(&mut self) -> Result<Carried, WireError> {
        let module = self.module()?;
        let uses_left = self.u8()?;
        if !(1..=module.uses()).contains(&uses_left) {
            return Err(WireError::Malformed("a module's uses out of range"));
        }
        Ok(Carried { module, uses_left })
    }
    fn text(&mut self) -> Result<String, WireError> {
        let length = usize::from(self.u8()?);
        if self.0.len() < length {
            return Err(WireError::Malformed("truncated"));
        }
        let (text, rest) = self.0.split_at(length);
        self.0 = rest;
        String::from_utf8(text.to_vec()).map_err(|_| WireError::Malformed("text is not UTF-8"))
    }
    /// Inverse of `Out::build`, validated against `catalog`: [`BETA`] for a build a person asks
    /// for, [`FIELD`] for one a match already has.
    fn build(&mut self, catalog: &Catalog) -> Result<Assembly, WireError> {
        catalog
            .validate(&self.candidate()?)
            .map_err(WireError::Build)
    }
    /// Inverse of `Out::build`, not yet validated.
    fn candidate(&mut self) -> Result<Candidate, WireError> {
        let mut root_turn = None;
        let parts = (0..self.u8()?)
            .map(|_| {
                let id = self.u8()?;
                let kind = self.u8()?;
                let flags = self.u8()?;
                if flags & !(MOUNTED | TURNED | MODDED) != 0 {
                    return Err(WireError::Malformed("unknown part flags"));
                }
                let mut mount = if flags & MOUNTED == 0 {
                    None
                } else {
                    Some(RawMount {
                        parent: self.u8()?,
                        socket: self.u8()?,
                        ..RawMount::default()
                    })
                };
                if flags & TURNED != 0 {
                    let angles = (self.u16()?, self.u16()?, self.u16()?);
                    match mount.as_mut() {
                        Some(mount) => (mount.yaw, mount.pitch, mount.roll) = angles,
                        // The root's turn; a second unmounted part is the validation's to
                        // refuse, but only one turn can be carried.
                        None if root_turn.is_none() => root_turn = Some(angles),
                        None => return Err(WireError::Malformed("two root parts turned")),
                    }
                }
                let modification = if flags & MODDED == 0 {
                    None
                } else {
                    Some(self.u8()?)
                };
                Ok(RawPart {
                    id,
                    kind,
                    mount,
                    modification,
                })
            })
            .collect::<Result<Vec<_>, WireError>>()?;
        Ok(Candidate {
            parts,
            root_turn: root_turn.unwrap_or_default(),
        })
    }
    fn gait(&mut self) -> Result<GaitChoice, WireError> {
        Ok(match self.u8()? {
            GAIT_SUGGESTED => GaitChoice::Suggested,
            GAIT_BIPED => GaitChoice::Preset(Gait::Biped),
            GAIT_QUADRUPED => GaitChoice::Preset(Gait::Quadruped),
            GAIT_UNISON => GaitChoice::Unison,
            _ => return Err(WireError::Malformed("unknown gait")),
        })
    }
    /// Inverse of `Out::command`: a stride past ±100 or an unknown kind is malformed.
    fn command(&mut self) -> Result<MechCommand, WireError> {
        let kind = self.u8()?;
        let value = i16::from_le_bytes(self.take()?);
        Ok(match kind {
            COMMAND_IDLE if value == 0 => MechCommand::Idle,
            COMMAND_TRACK if value == 0 => MechCommand::Track,
            COMMAND_RATE => MechCommand::Rate(value),
            COMMAND_ANGLE => MechCommand::Angle(value),
            COMMAND_STRIDE => MechCommand::Stride(
                i8::try_from(value)
                    .ok()
                    .filter(|stride| (-100..=100).contains(stride))
                    .ok_or(WireError::Malformed("stride out of range"))?,
            ),
            _ => return Err(WireError::Malformed("unknown command")),
        })
    }
    /// Inverse of `Out::motors`: more than [`MAX_MOTORS`] commands, or a part commanded twice,
    /// is malformed (a tampered input is refused whole).
    fn motors(&mut self) -> Result<Motors, WireError> {
        let mut motors = Motors::REST;
        motors.gait = self.gait()?;
        let commanded = usize::from(self.u8()?);
        if commanded > MAX_MOTORS {
            return Err(WireError::Malformed("too many motor commands"));
        }
        for _ in 0..commanded {
            let part = PartId(self.u8()?);
            let command = self.command()?;
            if !motors.push(part, command) {
                return Err(WireError::Malformed("a part commanded twice"));
            }
        }
        Ok(motors)
    }
    /// Inverse of `Out::triggers`: more than [`MAX_PARTS`] parts, or parts not strictly
    /// ascending (one asked twice), is malformed.
    fn triggers(&mut self) -> Result<Triggers, WireError> {
        let asked = usize::from(self.u8()?);
        if asked > MAX_PARTS {
            return Err(WireError::Malformed("too many fire requests"));
        }
        let mut triggers = Triggers::NONE;
        let mut last: Option<PartId> = None;
        for _ in 0..asked {
            let part = PartId(self.u8()?);
            if last.is_some_and(|last| last >= part) {
                return Err(WireError::Malformed("fire requests out of order or twice"));
            }
            last = Some(part);
            triggers.press(part);
        }
        Ok(triggers)
    }
    fn finish(self) -> Result<(), WireError> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(WireError::Malformed("trailing bytes"))
        }
    }
}

const JUMP: u8 = 1;
const SPRINT: u8 = 2;
const CROUCH: u8 = 4;
const FIRE: u8 = 8;
const MELEE: u8 = 16;
const EDIT: u8 = 32;
const GRAPPLE: u8 = 64;
const DESTRUCT: u8 = 128;

/// A person's command as the host decoded it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Command {
    pub intent: Intent,
    /// The snapshot tick it was made against.
    pub view_tick: u32,
    /// The name as sent (the host sanitizes it).
    pub name: Option<String>,
    /// The robot build the person asks to come back as, already validated.
    pub build: Option<Assembly>,
}

/// One tick of a person's controls and the snapshot tick it was made against, and the name the
/// person picked and the build they configured while the host has not shown them yet (datagrams
/// are unreliable, so the client repeats them until a snapshot does).
#[must_use]
pub fn encode_input(
    intent: Intent,
    view_tick: u32,
    name: Option<&str>,
    build: Option<&Assembly>,
) -> Vec<u8> {
    let mut out = Out::default();
    out.u8(WIRE_VERSION);
    out.0.push(intent.forward.to_le_bytes()[0]);
    out.0.push(intent.strafe.to_le_bytes()[0]);
    out.u16(intent.yaw);
    out.0.extend_from_slice(&intent.pitch.to_le_bytes());
    out.u8([
        (intent.jump, JUMP),
        (intent.sprint, SPRINT),
        (intent.crouch, CROUCH),
        (intent.fire, FIRE),
        (intent.melee, MELEE),
        (intent.edit, EDIT),
        (intent.grapple, GRAPPLE),
        (intent.destruct, DESTRUCT),
    ]
    .iter()
    .filter(|(held, _)| *held)
    .fold(0, |flags, (_, flag)| flags | flag));
    use crate::salvage::Rebuild;
    let edit = match intent.rebuild {
        None => 0,
        Some(Rebuild::Collect) => 12,
        Some(Rebuild::Store(_)) => 16,
        Some(Rebuild::Discard(_)) => 20,
        Some(Rebuild::Drop(_)) => 4,
        Some(Rebuild::Mount { .. }) => 8,
    };
    out.u8(u8::from(intent.salvage) | u8::from(intent.first_person) << 1 | edit);
    match intent.rebuild {
        None => (),
        Some(Rebuild::Collect) => (),
        Some(Rebuild::Discard(id)) => out.u16(id),
        Some(Rebuild::Drop(part) | Rebuild::Store(part)) => out.u8(part.0),
        Some(Rebuild::Mount { item, at }) => {
            out.u16(item);
            out.mount(at);
        }
    }
    out.select(intent.select);
    out.u8(match intent.repair {
        None => NONE,
        Some(Order::Stop) => REPAIR_STOP,
        // A part ID is below MAX_PARTS in any valid build; the host refuses any other.
        Some(Order::Start(part)) => part.0.min(REPAIR_STOP - 1),
    });
    out.motors(&intent.motors);
    out.triggers(&intent.triggers);
    out.u32(view_tick);
    out.text(name.unwrap_or_default());
    match build {
        Some(build) => {
            out.u8(1);
            out.build(build);
        }
        None => out.u8(0),
    }
    out.0
}

/// Inverse of [`encode_input`]. The build goes through [`crate::robot::Catalog::validate`]: a
/// client's build is untrusted.
///
/// # Errors
///
/// [`WireError::Build`] for a well-formed build that breaks a build rule, else
/// [`WireError::Malformed`].
pub fn decode_input(bytes: &[u8]) -> Result<Command, WireError> {
    let mut input = In(bytes);
    if input.u8()? != WIRE_VERSION {
        return Err(WireError::Malformed("unknown version"));
    }
    let forward = i8::from_le_bytes(input.take()?);
    let strafe = i8::from_le_bytes(input.take()?);
    let yaw = input.u16()?;
    let pitch = i16::from_le_bytes(input.take()?);
    let flags = input.u8()?;
    // The salvage press, the view and a rebuild order.
    let presses = input.u8()?;
    use crate::salvage::Rebuild;
    let rebuild = match presses & !3 {
        0 => None,
        12 => Some(Rebuild::Collect),
        16 => Some(Rebuild::Store(PartId(input.u8()?))),
        20 => Some(Rebuild::Discard(input.u16()?)),
        4 => Some(Rebuild::Drop(PartId(input.u8()?))),
        8 => Some(Rebuild::Mount {
            item: input.u16()?,
            at: input.mount()?,
        }),
        _ => return Err(WireError::Malformed("unknown input flag")),
    };
    let (salvage, first_person) = (presses & 1 != 0, presses & 2 != 0);
    let select = input.select()?;
    let repair = match input.u8()? {
        NONE => None,
        REPAIR_STOP => Some(Order::Stop),
        part => Some(Order::Start(PartId(part))),
    };
    let motors = input.motors()?;
    let triggers = input.triggers()?;
    let view_tick = input.u32()?;
    let name = Some(input.text()?).filter(|name| !name.is_empty());
    let build = match input.u8()? {
        0 => None,
        1 => Some(input.build(&BETA)?),
        _ => return Err(WireError::Malformed("unknown build flag")),
    };
    input.finish()?;
    let intent = Intent {
        forward: forward.clamp(-1, 1),
        strafe: strafe.clamp(-1, 1),
        yaw,
        pitch: pitch.clamp(-crate::weapons::MAX_PITCH, crate::weapons::MAX_PITCH),
        jump: flags & JUMP != 0,
        sprint: flags & SPRINT != 0,
        crouch: flags & CROUCH != 0,
        fire: flags & FIRE != 0,
        melee: flags & MELEE != 0,
        edit: flags & EDIT != 0,
        grapple: flags & GRAPPLE != 0,
        destruct: flags & DESTRUCT != 0,
        salvage,
        first_person,
        rebuild,
        select,
        repair,
        motors,
        triggers,
    };
    Ok(Command {
        intent,
        view_tick,
        name,
        build,
    })
}

fn encode_event(out: &mut Out, event: &Event) {
    match *event {
        Event::Fired {
            slot,
            weapon,
            tube,
            part,
            from,
            direction,
        } => {
            out.u8(0);
            out.u8(slot);
            out.weapon(weapon);
            out.u8(part.0);
            out.u8(tube);
            out.vec3(from);
            out.vec3(direction);
        }
        Event::Beam {
            weapon,
            from,
            end,
            normal,
            struck,
        } => {
            out.u8(1);
            out.weapon(weapon);
            out.vec3(from);
            out.vec3(end);
            out.vec3(normal);
            out.u8(u8::from(struck));
        }
        Event::Exploded { at } => {
            out.u8(2);
            out.vec3(at);
        }
        Event::Pellet {
            from,
            at,
            normal,
            launched,
        } => {
            out.u8(8);
            out.vec3(from);
            out.vec3(at);
            out.vec3(normal);
            out.u8(u8::from(launched));
        }
        Event::Damaged {
            dummy,
            at,
            damage,
            downed,
        } => {
            out.u8(3);
            out.u32(u32::try_from(dummy).unwrap_or(u32::MAX));
            out.vec3(at);
            out.i32(damage);
            out.u8(u8::from(downed));
        }
        Event::Hit {
            victim,
            attacker,
            weapon,
            part,
            damage,
            at,
        } => {
            out.u8(4);
            out.u8(victim);
            out.option(attacker);
            out.option(weapon.map(Weapon::index));
            out.u8(part.0);
            out.i32(damage);
            out.vec3(at);
        }
        Event::Detached {
            slot,
            part,
            destroyed,
        } => {
            out.u8(11);
            out.u8(slot);
            out.u8(part.0);
            out.u8(u8::from(destroyed));
        }
        Event::Killed {
            victim,
            killer,
            weapon,
        } => {
            out.u8(5);
            out.u8(victim);
            out.option(killer);
            out.option(weapon.map(Weapon::index));
        }
        Event::Spawned { slot, yaw } => {
            out.u8(6);
            out.u8(slot);
            out.u16(yaw);
        }
        Event::RoundOver { winner } => {
            out.u8(7);
            out.option(winner);
        }
        Event::ModuleTaken { slot, pad, module } => {
            out.u8(9);
            out.u8(slot);
            out.u8(pad);
            out.module(module);
        }
        Event::ModuleSpent { slot, module } => {
            out.u8(10);
            out.u8(slot);
            out.module(module);
        }
        Event::ModuleDropped { slot, carried } => {
            out.u8(12);
            out.u8(slot);
            out.carried(carried);
        }
        Event::DropTaken {
            slot,
            from,
            carried,
        } => {
            out.u8(13);
            out.u8(slot);
            out.u8(from);
            out.carried(carried);
        }
        Event::Destruct { slot, armed, at } => {
            out.u8(14);
            out.u8(slot);
            out.u8(u8::from(armed));
            out.vec3(at);
        }
        Event::Detonated {
            slot,
            at,
            damage,
            radius,
        } => {
            out.u8(15);
            out.u8(slot);
            out.vec3(at);
            out.i32(damage);
            out.i32(radius);
        }
        Event::SalvageDropped { id, from } => {
            out.u8(16);
            out.u16(id);
            out.u8(from);
        }
        Event::SalvageTaken { slot, id, part } => {
            out.u8(17);
            out.u8(slot);
            out.u16(id);
            out.u8(part.0);
        }
        Event::SalvageRefused { slot, id } => {
            out.u8(18);
            out.u8(slot);
            out.u16(id);
        }
        Event::AmmoDropped { slot, rounds } => {
            out.u8(19);
            out.u8(slot);
            for left in rounds {
                out.u16(left);
            }
        }
        Event::AmmoTaken { slot, from, rounds } => {
            out.u8(20);
            out.u8(slot);
            out.u8(from);
            for moved in rounds {
                out.u16(moved);
            }
        }
    }
}

fn decode_event(input: &mut In<'_>) -> Result<Event, WireError> {
    Ok(match input.u8()? {
        0 => Event::Fired {
            slot: input.u8()?,
            weapon: input.weapon()?,
            part: PartId(input.u8()?),
            tube: input.u8()?,
            from: input.vec3()?,
            direction: input.vec3()?,
        },
        1 => Event::Beam {
            weapon: input.weapon()?,
            from: input.vec3()?,
            end: input.vec3()?,
            normal: input.vec3()?,
            struck: input.u8()? != 0,
        },
        2 => Event::Exploded { at: input.vec3()? },
        3 => Event::Damaged {
            dummy: input.u32()? as usize,
            at: input.vec3()?,
            damage: input.i32()?,
            downed: input.u8()? != 0,
        },
        4 => Event::Hit {
            victim: input.u8()?,
            attacker: input.option()?,
            weapon: input
                .option()?
                .map(|n| Weapon::from_index(n).ok_or(WireError::Malformed("unknown weapon")))
                .transpose()?,
            part: PartId(input.u8()?),
            damage: input.i32()?,
            at: input.vec3()?,
        },
        5 => Event::Killed {
            victim: input.u8()?,
            killer: input.option()?,
            weapon: match input.option()? {
                Some(index) => {
                    Some(Weapon::from_index(index).ok_or(WireError::Malformed("unknown weapon"))?)
                }
                None => None,
            },
        },
        6 => Event::Spawned {
            slot: input.u8()?,
            yaw: input.u16()?,
        },
        7 => Event::RoundOver {
            winner: input.option()?,
        },
        8 => Event::Pellet {
            from: input.vec3()?,
            at: input.vec3()?,
            normal: input.vec3()?,
            launched: input.u8()? != 0,
        },
        9 => Event::ModuleTaken {
            slot: input.u8()?,
            pad: input.u8()?,
            module: input.module()?,
        },
        10 => Event::ModuleSpent {
            slot: input.u8()?,
            module: input.module()?,
        },
        11 => Event::Detached {
            slot: input.u8()?,
            part: PartId(input.u8()?),
            destroyed: input.u8()? != 0,
        },
        12 => Event::ModuleDropped {
            slot: input.u8()?,
            carried: input.carried()?,
        },
        13 => Event::DropTaken {
            slot: input.u8()?,
            from: input.u8()?,
            carried: input.carried()?,
        },
        14 => Event::Destruct {
            slot: input.u8()?,
            armed: input.u8()? != 0,
            at: input.vec3()?,
        },
        15 => Event::Detonated {
            slot: input.u8()?,
            at: input.vec3()?,
            damage: input.i32()?,
            radius: input.i32()?,
        },
        16 => Event::SalvageDropped {
            id: input.u16()?,
            from: input.u8()?,
        },
        17 => Event::SalvageTaken {
            slot: input.u8()?,
            id: input.u16()?,
            part: PartId(input.u8()?),
        },
        18 => Event::SalvageRefused {
            slot: input.u8()?,
            id: input.u16()?,
        },
        19 => Event::AmmoDropped {
            slot: input.u8()?,
            rounds: input.rounds()?,
        },
        20 => Event::AmmoTaken {
            slot: input.u8()?,
            from: input.u8()?,
            rounds: input.rounds()?,
        },
        _ => return Err(WireError::Malformed("unknown event")),
    })
}

fn count(value: usize) -> u8 {
    u8::try_from(value).unwrap_or(u8::MAX)
}

/// The snapshot payload game-server sends every client each tick.
#[must_use]
pub fn encode_snapshot(snapshot: &Snapshot) -> Vec<u8> {
    let mut out = Out::default();
    out.u8(WIRE_VERSION);
    out.u32(snapshot.tick);
    out.u8(snapshot.map.map_or(0, MapId::tag));
    match snapshot.phase {
        Phase::Playing { ends_at } => {
            out.u8(0);
            out.u32(ends_at.unwrap_or(u32::MAX));
        }
        Phase::Intermission {
            winner,
            restarts_at,
        } => {
            out.u8(1);
            out.option(winner);
            out.u32(restarts_at);
        }
    }
    out.i32(snapshot.frag_limit);
    for knob in snapshot.handling.values() {
        out.u16(knob);
    }
    let changed = snapshot.balance.encoded();
    out.u8(count(changed.len()));
    for (index, percent) in changed {
        out.u8(index);
        out.u16(percent);
    }
    encode_control(&mut out, snapshot.control.as_ref());
    out.u8(count(snapshot.fighters.len()));
    for fighter in snapshot.fighters.iter().take(usize::from(u8::MAX)) {
        out.u8(fighter.slot);
        match fighter.controller {
            Controller::Human(id) => {
                out.u8(1);
                out.u32(id);
            }
            Controller::Bot => out.u8(2),
        }
        out.u8(u8::from(fighter.alive));
        out.i32(fighter.frags);
        out.i32(fighter.deaths);
        out.instance(fighter.held);
        out.u32(fighter.tubes);
        out.u16(fighter.yaw);
        out.0.extend_from_slice(&fighter.pitch.to_le_bytes());
        out.vec3(fighter.position);
        out.vec3(fighter.velocity);
        out.u8(fighter.motion.to_bits());
        match fighter.hook {
            Some(hook) => {
                match hook.target {
                    MagneticTarget::Arena => out.u8(1),
                    MagneticTarget::Weapon { id, launch_left } => {
                        out.u8(2);
                        out.u16(id);
                        out.u8(launch_left);
                    }
                    MagneticTarget::Robot { slot, offset, mass } => {
                        out.u8(3);
                        out.u8(slot);
                        for axis in offset {
                            out.i32(axis);
                        }
                        out.u32(mass);
                    }
                }
                hook.anchor.into_iter().for_each(|axis| out.i32(axis));
                out.i32(hook.length);
            }
            None => out.u8(0),
        }
        out.cooldowns(&fighter.cooldowns);
        out.u32(fighter.respawn_in);
        out.u32(fighter.ack);
        out.build(&fighter.build);
        if fighter.configured == fighter.build {
            out.u8(0);
        } else {
            out.u8(1);
            out.build(&fighter.configured);
        }
        // No robot weighs nothing.
        out.u16(fighter.started_kg.unwrap_or(0));
        match fighter.carried {
            Some(carried) => {
                out.u8(1);
                out.carried(carried);
            }
            None => out.u8(0),
        }
        out.u32(fighter.energy);
        out.u32(fighter.fuel);
        for health in fighter.parts.health() {
            out.u16(*health);
        }
        for left in fighter.ammo {
            out.u16(left);
        }
        match fighter.repair {
            Some(repair) => {
                out.u8(1);
                out.u8(repair.target.0);
                out.u8(repair.module.0);
                out.u16(repair.progress);
                out.u16(repair.healed);
                out.u16(repair.paused);
            }
            None => out.u8(0),
        }
        out.u32(fighter.repairable);
        out.u16(
            fighter
                .destruct_in
                .and_then(|ticks| u16::try_from(ticks).ok())
                .map_or(u16::MAX, |ticks| ticks.min(u16::MAX - 1)),
        );
        out.u16(fighter.unsteady);
        match fighter.resupply {
            Some(resupply) => {
                out.u8(resupply.station);
                out.u16(resupply.served);
            }
            None => out.u8(NONE),
        }
        match &fighter.robot {
            Some(robot) => {
                out.u8(1);
                out.robot(robot);
            }
            None => out.u8(0),
        }
    }
    out.u8(count(snapshot.rockets.len()));
    for rocket in snapshot.rockets.iter().take(usize::from(u8::MAX)) {
        out.vec3(rocket.position);
        out.u32(rocket.age);
    }
    out.u8(count(snapshot.pellets.len()));
    for pellet in snapshot.pellets.iter().take(usize::from(u8::MAX)) {
        out.vec3(pellet.from);
        out.vec3(pellet.to);
        out.u8(u8::from(pellet.launched));
    }
    out.u8(count(snapshot.pools.len()));
    for pool in snapshot.pools.iter().take(255) {
        out.vec3(pool.at);
        out.vec3(pool.normal);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        out.u8(libm::roundf(pool.radius) as u8);
        out.u8(pool.fluid as u8 | u8::from(pool.burning) << 1);
    }
    out.u8(count(snapshot.pickups.len()));
    for pickup in snapshot.pickups.iter().take(usize::from(u8::MAX)) {
        for axis in [pickup.center.x, pickup.center.y, pickup.center.z] {
            out.i32(axis);
        }
        out.item(pickup.item);
        out.u32(pickup.ready_in);
    }
    out.u8(count(snapshot.drops.len()));
    for drop in snapshot.drops.iter().take(usize::from(u8::MAX)) {
        for axis in [drop.center.x, drop.center.y, drop.center.z] {
            out.i32(axis);
        }
        out.carried(drop.carried);
        out.u8(drop.from);
        out.u32(drop.expires_in);
    }
    out.u8(count(snapshot.salvage.len()));
    for item in snapshot.salvage.iter().take(usize::from(u8::MAX)) {
        out.u16(item.id);
        out.u8(item.kind.0);
        out.u16(item.health);
        out.u8(item.modification.map_or(NONE, |id| id.0));
        for axis in [item.at.x, item.at.y, item.at.z] {
            out.i32(axis);
        }
        out.u8(item.from);
        out.u32(item.expires_in);
        out.u8(item.carrier.unwrap_or(NONE));

        out.u8(item.install.map_or(NONE, |i| i.slot));
        if let Some(i) = item.install {
            out.mount(i.at);
            out.u8(i.remaining);
        }
        if item.carrier.is_some() {
            out.u8(item.bag_slot);
        }
    }
    out.u16(snapshot.next_salvage);
    out.u8(count(snapshot.ammo_drops.len()));
    for drop in snapshot.ammo_drops.iter().take(usize::from(u8::MAX)) {
        for axis in [drop.at.x, drop.at.y, drop.at.z] {
            out.i32(axis);
        }
        for left in drop.rounds {
            out.u16(left);
        }
        out.u8(drop.from);
        out.u32(drop.expires_in);
    }
    let scenery = &snapshot.scenery[..snapshot.scenery.len().min(usize::from(u16::MAX))];
    out.u16(u16::try_from(scenery.len()).unwrap_or(u16::MAX));
    for placeable in scenery {
        out.u16(placeable.id);
        out.u16(placeable.health);
    }
    out.u8(count(snapshot.events.len()));
    for event in snapshot.events.iter().take(usize::from(u8::MAX)) {
        encode_event(&mut out, event);
    }
    out.u8(count(snapshot.names.len()));
    for (slot, name) in snapshot.names.iter().take(usize::from(u8::MAX)) {
        out.u8(*slot);
        out.text(name);
    }
    out.debris(&snapshot.debris);
    out.0
}

/// Inverse of [`encode_snapshot`].
pub fn decode_snapshot(bytes: &[u8]) -> Result<Snapshot, WireError> {
    let mut input = In(bytes);
    if input.u8()? != WIRE_VERSION {
        return Err(WireError::Malformed("unknown version"));
    }
    let tick = input.u32()?;
    let map = match input.u8()? {
        0 => None,
        tag => Some(MapId::from_tag(tag).ok_or(WireError::Malformed("unknown map"))?),
    };
    let phase = match input.u8()? {
        0 => Phase::Playing {
            ends_at: Some(input.u32()?).filter(|at| *at != u32::MAX),
        },
        1 => Phase::Intermission {
            winner: input.option()?,
            restarts_at: input.u32()?,
        },
        _ => return Err(WireError::Malformed("unknown phase")),
    };
    let frag_limit = input.i32()?;
    let mut knobs = [0; Handling::KNOBS];
    for knob in &mut knobs {
        *knob = input.u16()?;
    }
    let handling = Handling::from_values(knobs);
    let mut balance = Balance::STANDARD;
    for _ in 0..input.u8()? {
        balance = balance
            .decoded(input.u8()?, input.u16()?)
            .ok_or(WireError::Malformed("unknown balance number"))?;
    }
    let control = decode_control(&mut input)?;
    let fighters = (0..input.u8()?)
        .map(|_| {
            let mut fighter = FighterState {
                slot: input.u8()?,
                controller: match input.u8()? {
                    1 => Controller::Human(input.u32()?),
                    2 => Controller::Bot,
                    _ => return Err(WireError::Malformed("unknown controller")),
                },
                alive: input.u8()? != 0,
                frags: input.i32()?,
                deaths: input.i32()?,
                held: input.instance()?,
                tubes: input.u32()?,
                yaw: input.u16()?,
                pitch: i16::from_le_bytes(input.take()?),
                position: input.vec3()?,
                velocity: input.vec3()?,
                motion: Motion::from_bits(input.u8()?),
                hook: match input.u8()? {
                    0 => None,
                    tag @ 1..=3 => Some(Hook {
                        target: match tag {
                            1 => MagneticTarget::Arena,
                            2 => MagneticTarget::Weapon {
                                id: input.u16()?,
                                launch_left: input.u8()?,
                            },
                            _ => MagneticTarget::Robot {
                                slot: input.u8()?,
                                offset: [input.i32()?, input.i32()?, input.i32()?],
                                mass: input.u32()?,
                            },
                        },
                        anchor: [input.i32()?, input.i32()?, input.i32()?],
                        length: input.i32()?,
                    }),
                    _ => return Err(WireError::Malformed("unknown hook state")),
                },
                cooldowns: input.cooldowns()?,
                respawn_in: input.u32()?,
                ack: input.u32()?,
                build: input.build(&FIELD)?,
                configured: Assembly::default(),
                started_kg: None,
                carried: None,
                energy: 0,
                fuel: 0,
                ammo: crate::ammo::Rounds::default(),
                parts: PartDamage::default(),
                repair: None,
                repairable: 0,
                destruct_in: None,
                unsteady: 0,
                resupply: None,
                robot: None,
            };
            fighter.configured = match input.u8()? {
                0 => fighter.build,
                1 => input.build(&FIELD)?,
                _ => return Err(WireError::Malformed("unknown build state")),
            };
            fighter.started_kg = Some(input.u16()?).filter(|kg| *kg > 0);
            fighter.carried = match input.u8()? {
                0 => None,
                1 => Some(input.carried()?),
                _ => return Err(WireError::Malformed("unknown module state")),
            };
            fighter.energy = input.u32()?;
            fighter.fuel = input.u32()?;
            let health = (0..fighter.build.parts().len())
                .map(|_| input.u16())
                .collect::<Result<Vec<_>, _>>()?;
            fighter.parts =
                PartDamage::from_health(&fighter.build, &health).map_err(WireError::Malformed)?;
            let pool = Pool::attached(&fighter.build, &fighter.parts);
            if fighter.energy > pool.capacity {
                return Err(WireError::Malformed("energy above the build's capacity"));
            }
            if fighter.fuel > pool.fuel {
                return Err(WireError::Malformed("fuel above the build's tanks"));
            }
            fighter.ammo = input.rounds()?;
            let magazines = crate::ammo::capacity(&fighter.build, &fighter.parts);
            if fighter
                .ammo
                .iter()
                .zip(magazines)
                .any(|(left, room)| *left > room)
            {
                return Err(WireError::Malformed(
                    "ammunition above the build's magazines",
                ));
            }
            fighter.repair = match input.u8()? {
                0 => None,
                1 => Some(Repair {
                    target: PartId(input.u8()?),
                    module: PartId(input.u8()?),
                    progress: input.u16()?,
                    healed: input.u16()?,
                    paused: input.u16()?,
                }),
                _ => return Err(WireError::Malformed("unknown repair state")),
            };
            if let Some(repair) = fighter.repair {
                let parts = fighter.build.parts();
                let module = parts.iter().position(|part| part.id == repair.module);
                if parts.iter().all(|part| part.id != repair.target)
                    || !module.is_some_and(|module| repair::is_module(&fighter.build, module))
                    || repair.progress >= repair::TICKS_PER_HEALTH
                    || repair.paused > repair::PAUSE_TICKS
                {
                    return Err(WireError::Malformed("a repair the build cannot do"));
                }
            }
            fighter.repairable = input.u32()?;
            if fighter.repairable & !fighter.parts.everything() != 0 {
                return Err(WireError::Malformed("a repairable part the build lacks"));
            }
            fighter.destruct_in = match input.u16()? {
                u16::MAX => None,
                ticks if u32::from(ticks) < crate::destruct::COUNTDOWN_TICKS => {
                    Some(u32::from(ticks))
                }
                _ => return Err(WireError::Malformed("a self-destruct countdown too long")),
            };
            fighter.unsteady = input.u16()?;
            if fighter.unsteady > 1_000 {
                return Err(WireError::Malformed("an unsteadiness past whole"));
            }
            fighter.resupply = match input.u8()? {
                NONE => None,
                station => Some(crate::resupply::Resupplying {
                    station,
                    served: input.u16()?,
                }),
            };
            fighter.robot = match input.u8()? {
                0 => None,
                1 => Some(input.robot(fighter.slot, fighter.build)?),
                _ => return Err(WireError::Malformed("unknown robot state")),
            };
            if fighter
                .robot
                .as_ref()
                .is_some_and(|robot| robot.lost != fighter.parts.lost())
            {
                return Err(WireError::Malformed(
                    "a robot's lost parts differ from its healths",
                ));
            }
            Ok(fighter)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let rockets = (0..input.u8()?)
        .map(|_| {
            Ok(RocketState {
                position: input.vec3()?,
                age: input.u32()?,
            })
        })
        .collect::<Result<Vec<_>, WireError>>()?;
    let pellets = (0..input.u8()?)
        .map(|_| {
            Ok(PelletState {
                from: input.vec3()?,
                to: input.vec3()?,
                launched: input.u8()? != 0,
            })
        })
        .collect::<Result<Vec<_>, WireError>>()?;
    let pools = (0..input.u8()?)
        .map(|_| {
            let (at, normal) = (input.vec3()?, input.vec3()?);
            let radius = f32::from(input.u8()?);
            let state = input.u8()?;
            if state > 3 {
                return Err(WireError::Malformed("unknown liquid"));
            }
            Ok(crate::liquid::Pool {
                fluid: crate::liquid::Fluid::ALL[usize::from(state & 1)],
                at,
                normal,
                radius,
                burning: state & 2 != 0,
            })
        })
        .collect::<Result<Vec<_>, WireError>>()?;
    let pickups = (0..input.u8()?)
        .map(|_| {
            Ok(PickupState {
                center: Vec3i::new(input.i32()?, input.i32()?, input.i32()?),
                item: input.item()?,
                ready_in: input.u32()?,
            })
        })
        .collect::<Result<Vec<_>, WireError>>()?;
    let drops = (0..input.u8()?)
        .map(|_| {
            let drop = Drop {
                center: Vec3i::new(input.i32()?, input.i32()?, input.i32()?),
                carried: input.carried()?,
                from: input.u8()?,
                expires_in: input.u32()?,
            };
            if !(1..=DROP_LIFETIME_TICKS).contains(&drop.expires_in) {
                return Err(WireError::Malformed("a drop's lifetime out of range"));
            }
            Ok(drop)
        })
        .collect::<Result<Vec<_>, WireError>>()?;
    let mut occupied = [0u8; 256];
    let salvage = (0..input.u8()?)
        .map(|_| {
            let mut item = Salvage {
                id: input.u16()?,
                kind: PartTypeId(input.u8()?),
                health: input.u16()?,
                modification: match input.u8()? {
                    NONE => None,
                    id => Some(ModId(id)),
                },
                at: Vec3i::new(input.i32()?, input.i32()?, input.i32()?),
                from: input.u8()?,
                expires_in: input.u32()?,
                carrier: input.option()?,
                bag_slot: 0,
                install: match input.u8()? {
                    NONE => None,
                    slot => {
                        let at = input.mount()?;
                        let remaining = input.u8()?;
                        if !fighters.iter().any(|fighter| fighter.slot == slot)
                            || !(1..=crate::salvage::INSTALL_TICKS).contains(&remaining)
                        {
                            return Err(WireError::Malformed("invalid installation"));
                        }
                        Some(crate::salvage::Install {
                            slot,
                            at,
                            remaining,
                        })
                    }
                },
            };
            if let Some(slot) = item.carrier {
                item.bag_slot = input.u8()?;
                let used = &mut occupied[usize::from(slot)];
                if usize::from(item.bag_slot) >= crate::salvage::CAPACITY
                    || *used & (1 << item.bag_slot) != 0
                    || !fighters.iter().any(|f| f.slot == slot && f.alive)
                {
                    return Err(WireError::Malformed("invalid part carrier or bag slot"));
                }
                *used |= 1 << item.bag_slot;
            }
            let catalog = BETA.part_type(item.kind).map(|kind| kind.health);
            if (item.carrier.is_some() && item.install.is_some())
                || catalog.is_none_or(|health| item.health == 0 || item.health > health)
                || item
                    .modification
                    .is_some_and(|id| BETA.modification(id).is_none())
                || !(1..=crate::salvage::LIFETIME_TICKS).contains(&item.expires_in)
            {
                return Err(WireError::Malformed("a salvage item out of range"));
            }
            Ok(item)
        })
        .collect::<Result<Vec<_>, WireError>>()?;
    let next_salvage = input.u16()?;
    let ammo_drops = (0..input.u8()?)
        .map(|_| {
            let drop = crate::ammo::AmmoDrop {
                at: Vec3i::new(input.i32()?, input.i32()?, input.i32()?),
                rounds: input.rounds()?,
                from: input.u8()?,
                expires_in: input.u32()?,
            };
            if !(1..=crate::ammo::DROP_LIFETIME_TICKS).contains(&drop.expires_in)
                || drop.rounds.iter().all(|left| *left == 0)
            {
                return Err(WireError::Malformed("an ammunition drop out of range"));
            }
            Ok(drop)
        })
        .collect::<Result<Vec<_>, WireError>>()?;
    let scenery = (0..input.u16()?)
        .map(|_| {
            Ok(PlaceableState {
                id: input.u16()?,
                health: input.u16()?,
            })
        })
        .collect::<Result<Vec<_>, WireError>>()?;
    if scenery.windows(2).any(|pair| pair[0].id >= pair[1].id) {
        return Err(WireError::Malformed("placeables out of ID order"));
    }
    let events = (0..input.u8()?)
        .map(|_| decode_event(&mut input))
        .collect::<Result<Vec<_>, _>>()?;
    let names = (0..input.u8()?)
        .map(|_| Ok((input.u8()?, input.text()?)))
        .collect::<Result<Vec<_>, WireError>>()?;
    let debris = input.debris()?;
    input.finish()?;
    Ok(Snapshot {
        tick,
        map,
        phase,
        frag_limit,
        handling,
        balance,
        control,
        fighters,
        rockets,
        pellets,
        pools,
        pickups,
        drops,
        salvage,
        next_salvage,
        ammo_drops,
        scenery,
        events,
        names,
        debris,
    })
}

/// The control point (shooter#59), or a zero byte in a deathmatch.
fn encode_control(out: &mut Out, control: Option<&ControlPoint>) {
    let Some(control) = control else {
        out.u8(0);
        return;
    };
    out.u8(1);
    let zone = control.zone;
    for value in [
        zone.base.x,
        zone.base.y,
        zone.base.z,
        zone.radius,
        zone.height,
    ] {
        out.i32(value);
    }
    out.u16(control.target);
    for held in control.held {
        out.u32(held);
    }
    out.u8(match control.holder {
        Holder::Empty => 0,
        Holder::Team(team) => 1 + team.min(1),
        Holder::Contested => 3,
    });
    out.option(control.won);
}

fn decode_control(input: &mut In<'_>) -> Result<Option<ControlPoint>, WireError> {
    match input.u8()? {
        0 => return Ok(None),
        1 => {}
        _ => return Err(WireError::Malformed("unknown mode")),
    }
    let zone = Zone {
        base: Vec3i::new(input.i32()?, input.i32()?, input.i32()?),
        radius: input.i32()?,
        height: input.i32()?,
    };
    let target = input.u16()?;
    let held = [input.u32()?, input.u32()?];
    let holder = match input.u8()? {
        0 => Holder::Empty,
        1 => Holder::Team(0),
        2 => Holder::Team(1),
        3 => Holder::Contested,
        _ => return Err(WireError::Malformed("unknown zone holder")),
    };
    let won = input.option()?;
    if won.is_some_and(|team| usize::from(team) >= control::TEAMS) {
        return Err(WireError::Malformed("unknown team"));
    }
    Ok(Some(ControlPoint {
        zone,
        target,
        held,
        holder,
        won,
    }))
}

const GAIT_SUGGESTED: u8 = 0;
const GAIT_BIPED: u8 = 1;
const GAIT_QUADRUPED: u8 = 2;
const GAIT_UNISON: u8 = 3;
const COMMAND_IDLE: u8 = 0;
const COMMAND_RATE: u8 = 1;
const COMMAND_ANGLE: u8 = 2;
const COMMAND_STRIDE: u8 = 3;
const COMMAND_TRACK: u8 = 4;

/// A robot's mechanical controls for one tick ([`crate::mechanics::Controls`]): the gait
/// choice, then the count of commanded parts (a `u16`) and, for each in part-ID order, its ID, the
/// command's kind and its value (an `i16`).
#[must_use]
pub fn encode_controls(controls: &Controls) -> Vec<u8> {
    let mut out = Out(Vec::new());
    out.gait(controls.gait);
    let commanded: Vec<(u8, MechCommand)> = (0..=u8::MAX)
        .zip(controls.commands)
        .filter(|(_, command)| *command != MechCommand::Idle)
        .collect();
    out.u16(u16::try_from(commanded.len()).expect("at most 256 parts"));
    for (part, command) in commanded {
        out.u8(part);
        out.command(command);
    }
    out.0
}

/// Inverse of [`encode_controls`].
///
/// # Errors
///
/// If the bytes are truncated, trail, name an unknown gait or command or one part
/// twice, or a stride past ±100.
pub fn decode_controls(bytes: &[u8]) -> Result<Controls, WireError> {
    let mut input = In(bytes);
    let mut controls = Controls {
        gait: input.gait()?,
        ..Controls::IDLE
    };
    for _ in 0..input.u16()? {
        let part = usize::from(input.u8()?);
        let command = input.command()?;
        if command == MechCommand::Idle {
            return Err(WireError::Malformed("unknown command"));
        }
        let slot = controls
            .commands
            .get_mut(part)
            .ok_or(WireError::Malformed("no such part"))?;
        if *slot != MechCommand::Idle {
            return Err(WireError::Malformed("a part commanded twice"));
        }
        *slot = command;
    }
    input.finish()?;
    Ok(controls)
}

const SOURCE_KEY: u8 = 0;
const SOURCE_BUTTON: u8 = 1;
const SOURCE_MOUSE_X: u8 = 2;
const SOURCE_MOUSE_Y: u8 = 3;
const MODES: [Mode; 4] = [Mode::Hold, Mode::Toggle, Mode::Relative, Mode::Offset];
const OUTPUTS: [Output; 5] = [
    Output::Stride,
    Output::Rate,
    Output::Angle,
    Output::Fire,
    Output::Track,
];
/// A binding's flag: inverted.
const INVERTED: u8 = 1;

/// A control layout ([`crate::bindings::Bindings`]): its gait, a binding count, then per
/// binding its source (kind and index), mode, output, flags (inverted), strength and its group
/// (a count, then per part its ID and whether it is reversed).
#[must_use]
pub fn encode_bindings(bindings: &Bindings) -> Vec<u8> {
    let mut out = Out(Vec::new());
    out.gait(bindings.gait);
    out.u8(count(bindings.bindings.len()));
    for binding in &bindings.bindings {
        let (kind, index) = match binding.source {
            Source::Key(index) => (SOURCE_KEY, index),
            Source::Button(index) => (SOURCE_BUTTON, index),
            Source::MouseX => (SOURCE_MOUSE_X, 0),
            Source::MouseY => (SOURCE_MOUSE_Y, 0),
        };
        out.u8(kind);
        out.u8(index);
        out.u8(count(
            MODES
                .iter()
                .position(|mode| *mode == binding.mode)
                .unwrap_or(0),
        ));
        out.u8(count(
            OUTPUTS
                .iter()
                .position(|output| *output == binding.output)
                .unwrap_or(0),
        ));
        out.u8(if binding.invert { INVERTED } else { 0 });
        out.u8(binding.strength);
        out.u8(count(binding.targets.len()));
        for target in &binding.targets {
            out.u8(target.part.0);
            out.u8(u8::from(target.invert));
        }
    }
    out.0
}

/// Inverse of [`encode_bindings`], held to the layout's bounds
/// ([`Bindings::check_bounds`]); [`Bindings::check`] against the build it is for is the
/// caller's.
///
/// # Errors
///
/// If the bytes are truncated or trail, name an unknown source, mode, output, gait or flag, or
/// the layout breaks a bound (too many bindings or parts, a key that is none, a mode that does
/// not fit its source, a strength out of range, a part twice in a group).
pub fn decode_bindings(bytes: &[u8]) -> Result<Bindings, WireError> {
    let mut input = In(bytes);
    let gait = input.gait()?;
    let length = usize::from(input.u8()?);
    if length > MAX_BINDINGS {
        return Err(WireError::Malformed("too many bindings"));
    }
    let mut bindings = Vec::with_capacity(length);
    for _ in 0..length {
        let kind = input.u8()?;
        let index = input.u8()?;
        let source = match (kind, index) {
            (SOURCE_KEY, index) => Source::Key(index),
            (SOURCE_BUTTON, index) => Source::Button(index),
            (SOURCE_MOUSE_X, 0) => Source::MouseX,
            (SOURCE_MOUSE_Y, 0) => Source::MouseY,
            _ => return Err(WireError::Malformed("unknown binding source")),
        };
        let mode = *MODES
            .get(usize::from(input.u8()?))
            .ok_or(WireError::Malformed("unknown binding mode"))?;
        let output = *OUTPUTS
            .get(usize::from(input.u8()?))
            .ok_or(WireError::Malformed("unknown binding output"))?;
        let flags = input.u8()?;
        if flags & !INVERTED != 0 {
            return Err(WireError::Malformed("unknown binding flags"));
        }
        let strength = input.u8()?;
        let parts = usize::from(input.u8()?);
        if parts > MAX_GROUP {
            return Err(WireError::Malformed("too many parts in a group"));
        }
        let targets = (0..parts)
            .map(|_| {
                let part = PartId(input.u8()?);
                let invert = match input.u8()? {
                    0 => false,
                    1 => true,
                    _ => return Err(WireError::Malformed("unknown target flag")),
                };
                Ok(Target { part, invert })
            })
            .collect::<Result<Vec<_>, WireError>>()?;
        bindings.push(Binding {
            source,
            mode,
            output,
            invert: flags & INVERTED != 0,
            strength,
            targets,
        });
    }
    input.finish()?;
    let bindings = Bindings { gait, bindings };
    bindings
        .check_bounds()
        .map_err(|_| WireError::Malformed("a binding out of bounds"))?;
    Ok(bindings)
}

/// A robot build alone, as a snapshot or an input carries it (`Out::build`): what the client's
/// saved builds keep (shooter#140).
#[must_use]
pub fn encode_build(build: &Assembly) -> Vec<u8> {
    let mut out = Out(Vec::new());
    out.build(build);
    out.0
}

/// Inverse of [`encode_build`], before validation: the caller validates the candidate against
/// the catalog it builds with ([`crate::robot::Catalog::validate`]).
///
/// # Errors
///
/// If the bytes are truncated or trail, or a part has unknown flags or a turned root.
pub fn decode_build(bytes: &[u8]) -> Result<Candidate, WireError> {
    let mut input = In(bytes);
    let candidate = input.candidate()?;
    input.finish()?;
    Ok(candidate)
}

/// The robots' exact mechanical state ([`crate::mechanics::State`]): a robot count, then per
/// robot its slot, its build (as in a snapshot) and the robot's own state ([`Out::robot`]).
#[must_use]
pub fn encode_mechanics(state: &MechState) -> Vec<u8> {
    let mut out = Out(Vec::new());
    out.u8(count(state.robots.len()));
    for robot in &state.robots {
        out.u8(robot.slot);
        out.build(&robot.build);
        out.robot(robot);
    }
    out.debris(&state.debris);
    out.0
}

impl Out {
    /// A robot's state after its build: the parts it lost (a bit a part index), its charge and
    /// gait clock, and each of its bodies' position, orientation, velocity and angular velocity
    /// as exact `f32` bits.
    fn robot(&mut self, robot: &RobotState) {
        self.u32(robot.lost);
        self.u32(robot.charge);
        self.u32(robot.fuel);
        self.u32(robot.clock);
        self.u8(count(robot.bodies.len()));
        for body in &robot.bodies {
            self.vec3(body.pose.position);
            for value in body.pose.orientation {
                self.u32(value.to_bits());
            }
            self.vec3(body.velocity);
            self.vec3(body.angular_velocity);
        }
    }
}

impl In<'_> {
    /// Inverse of [`Out::robot`] for `slot`'s robot of `build`: its bodies must be those of
    /// what is left of the build and its charge within the whole build's pool.
    fn robot(&mut self, slot: u8, build: Assembly) -> Result<RobotState, WireError> {
        let lost = self.u32()?;
        let charge = self.u32()?;
        let fuel = self.u32()?;
        let clock = self.u32()?;
        let pool = Pool::of(&build);
        if charge > pool.capacity {
            return Err(WireError::Malformed("charge above capacity"));
        }
        if fuel > pool.fuel {
            return Err(WireError::Malformed("fuel above the tanks"));
        }
        if build.parts().len() < 32 && lost >> build.parts().len() != 0 {
            return Err(WireError::Malformed("a lost part the build does not have"));
        }
        let count = self.u8()?;
        if usize::from(count) != Layout::connected(&build, lost).bodies.len() {
            return Err(WireError::Malformed("bodies do not match the build"));
        }
        let bodies = (0..count)
            .map(|_| {
                let position = self.vec3()?;
                let orientation = [
                    f32::from_bits(self.u32()?),
                    f32::from_bits(self.u32()?),
                    f32::from_bits(self.u32()?),
                    f32::from_bits(self.u32()?),
                ];
                let velocity = self.vec3()?;
                let angular_velocity = self.vec3()?;
                let motion = BodyMotion {
                    pose: Pose {
                        position,
                        orientation,
                    },
                    velocity,
                    angular_velocity,
                };
                if [position, velocity, angular_velocity]
                    .iter()
                    .flatten()
                    .chain(&orientation)
                    .all(|value| value.is_finite())
                {
                    Ok(motion)
                } else {
                    Err(WireError::Malformed("body state not finite"))
                }
            })
            .collect::<Result<Vec<_>, WireError>>()?;
        Ok(RobotState {
            slot,
            build,
            lost,
            charge,
            fuel,
            clock,
            bodies,
        })
    }
}

/// Inverse of [`encode_mechanics`]; builds are validated, and each robot must have its build's
/// bodies and a charge within its pool.
///
/// # Errors
///
/// If the bytes are malformed, a build is invalid or a robot's bodies or charge do not fit its
/// build.
pub fn decode_mechanics(bytes: &[u8]) -> Result<MechState, WireError> {
    let mut input = In(bytes);
    let mut robots = Vec::new();
    for _ in 0..input.u8()? {
        let slot = input.u8()?;
        let build = input.build(&FIELD)?;
        let robot = input.robot(slot, build)?;
        if robots
            .last()
            .is_some_and(|last: &RobotState| last.slot >= slot)
        {
            return Err(WireError::Malformed("robots out of slot order"));
        }
        robots.push(robot);
    }
    let debris = input.debris()?;
    input.finish()?;
    Ok(MechState { robots, debris })
}

impl Out {
    /// The physical debris ([`crate::mechanics::DebrisState`]): a count, then per piece the
    /// slot and part it came off, its age and still ticks, its box (half extents, centre and
    /// orientation in its robot's frame, mass) and its body's motion, as exact `f32` bits.
    fn debris(&mut self, debris: &[DebrisState]) {
        self.u8(count(debris.len()));
        for piece in debris.iter().take(usize::from(u8::MAX)) {
            self.u8(piece.slot);
            self.u8(piece.part.0);
            self.u16(piece.age);
            self.u16(piece.rest);
            let Shape::Box(half) = piece.piece.shape else {
                unreachable!("debris pieces are boxes")
            };
            self.vec3(half);
            self.vec3(piece.piece.position);
            self.quat(piece.piece.orientation);
            self.u32(piece.piece.mass.to_bits());
            self.motion(&piece.motion);
        }
    }

    fn quat(&mut self, value: [f32; 4]) {
        for axis in value {
            self.u32(axis.to_bits());
        }
    }

    fn motion(&mut self, motion: &BodyMotion) {
        self.vec3(motion.pose.position);
        self.quat(motion.pose.orientation);
        self.vec3(motion.velocity);
        self.vec3(motion.angular_velocity);
    }
}

impl In<'_> {
    fn quat(&mut self) -> Result<[f32; 4], WireError> {
        Ok([
            f32::from_bits(self.u32()?),
            f32::from_bits(self.u32()?),
            f32::from_bits(self.u32()?),
            f32::from_bits(self.u32()?),
        ])
    }

    /// Inverse of [`Out::debris`]: at most [`MAX_DEBRIS`] pieces, every value finite, every box
    /// and mass positive.
    fn debris(&mut self) -> Result<Vec<DebrisState>, WireError> {
        let count = self.u8()?;
        if usize::from(count) > MAX_DEBRIS {
            return Err(WireError::Malformed("more debris than its budget"));
        }
        (0..count)
            .map(|_| {
                let slot = self.u8()?;
                let part = PartId(self.u8()?);
                let age = self.u16()?;
                let rest = self.u16()?;
                let half = self.vec3()?;
                let position = self.vec3()?;
                let orientation = self.quat()?;
                let mass = f32::from_bits(self.u32()?);
                let motion = BodyMotion {
                    pose: Pose {
                        position: self.vec3()?,
                        orientation: self.quat()?,
                    },
                    velocity: self.vec3()?,
                    angular_velocity: self.vec3()?,
                };
                let values = [
                    &half[..],
                    &position,
                    &orientation,
                    &[mass],
                    &motion.pose.position,
                    &motion.pose.orientation,
                    &motion.velocity,
                    &motion.angular_velocity,
                ];
                if !values
                    .iter()
                    .copied()
                    .flatten()
                    .all(|value| value.is_finite())
                {
                    return Err(WireError::Malformed("debris state not finite"));
                }
                if half.iter().any(|half| *half <= 0.0) || mass <= 0.0 {
                    return Err(WireError::Malformed("debris without size or mass"));
                }
                Ok(DebrisState {
                    slot,
                    part,
                    piece: Child {
                        shape: Shape::Box(half),
                        position,
                        orientation,
                        mass,
                    },
                    age,
                    rest,
                    motion,
                })
            })
            .collect()
    }
}
