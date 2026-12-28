//! Arena module pickups (Atlas D2.i46.9): a few powerful weapon and movement modules lie on pads
//! at contested points of a map, and any robot that reaches one takes it. There is no
//! compatibility gate: whatever its build, a fighter that reaches a ready pad collects the
//! module, and the module works on top of the build (a rail capacitor stacks on a rail gun's
//! weapon mod); it never changes the build or its budgets.
//!
//! Where the pads are and what can spawn on each is map data ([`catalogue`]: one file per map in
//! `content/pickups/`, on [`crate::Arena::module_pads`]); the host owns everything else, one
//! fixed tick at a time ([`crate::Session`]):
//!
//! - **Catalogue.** A pad lists its possible items ([`Entry`]): modules, whole weapons or other
//!   catalog parts, and ammunition boxes, each with a weight and the time the pad stays empty
//!   after it was taken. The host draws one by weight from the match's seeded stream at the
//!   round's start and each time the pad is emptied; what lies there is the same for everyone.
//! - **Parts and ammunition.** A part lies on its pad as a loose part and is picked up like one
//!   ([`crate::salvage`]); left alone for [`crate::salvage::LIFETIME_TICKS`] it goes, so a pad
//!   moves on when nobody wants its weapon. An ammunition box goes whole to the nearest living
//!   robot in reach with room for some of it, which takes what fits.
//! - **Spawn.** Every pad is ready at the start of a round (and of a match on a fresh map).
//! - **Collection.** While a round is being played, after the world steps, a ready pad is taken
//!   by the living fighter whose feet are within its reach ([`ModulePad::reach`]); when several
//!   are, the one whose feet are nearest the pad's centre (squared whole-unit distance) wins, and
//!   on a tie the lowest slot. Pads resolve in the map's pad order, so one fighter taking two pads
//!   in a tick keeps the later one.
//! - **Lifetime.** A collected module lasts for the rest of its carrier's life, until the carrier
//!   dies or the round ends (owner decision on #62, 14 Nov 2026), not on a timer. A fighter
//!   carries at most one; taking another replaces it with a full one.
//! - **Uses and energy.** A powerful module is not free: it holds a limited number of uses
//!   ([`ArenaModule::uses`]), and each boost is paid from the robot's shared energy pool
//!   ([`crate::energy`], owner option B on #62). The rail capacitor boosts
//!   [`RAIL_CAPACITOR_SHOTS`] rail shots, each costing [`RAIL_CAPACITOR_ENERGY_PERCENT`] of the
//!   shot's energy (a shot the pool cannot pay does not fire); the thrusters boost
//!   [`THRUSTER_JUMPS`] jumps for [`THRUSTER_JUMP_ENERGY`] each (a jump the pool cannot pay is a
//!   plain jump and spends no use). Each boosted shot or jump spends one use, and the last one
//!   spends the module ([`crate::Event::ModuleSpent`]).
//! - **Death drops.** A fighter that dies carrying a module loses its effect at once and leaves it
//!   where its feet were, with the uses it had left (owner decision on #62, 14 Nov 2026), as a
//!   [`Drop`]; a fighter that falls out of the arena takes its module with it. Any living fighter
//!   collects a drop as it would a pad, whatever its build: within [`REACH_UNITS`] of where it
//!   lies, the nearest, then the lowest slot. Drops resolve after the pads, oldest first, and a
//!   collected one carries the uses it had, not a fresh module's. A drop lies for at most
//!   [`DROP_LIFETIME_TICKS`] (30 s) and is gone after that; dropping never touches a pad's clock.
//! - **Round end.** The end of a round removes every drop; the fresh round (or a match on another
//!   map) clears every carried module and readies every pad.
//! - **Pad respawn.** A pad comes back after the taken item's [`Entry::returns`].
//!
//! The module list, the uses, the respawn time and the drops' lifetime are the shooter's
//! provisional defaults (Atlas Q2.i46.3), chosen to be simple, not owner-approved balance.

use crate::ammo::Rounds;
use crate::fixed::subunits_per_tick;
use crate::maps::MapId;
use crate::physics::Vec3i;
use crate::player::JUMP_VELOCITY_SUBUNITS_PER_TICK;
use crate::rng::Rng;
use crate::robot::{PartTypeId, Tuning};
use crate::weapons::Weapon;

/// The rail shots a rail capacitor boosts before it is spent.
pub const RAIL_CAPACITOR_SHOTS: u8 = 5;
/// The jumps thrusters boost before they are spent.
pub const THRUSTER_JUMPS: u8 = 6;
/// How long a pad that only holds a module ([`ModulePad::of`]) stays empty after it was taken:
/// 30 s. A map's catalogue says it for each of its items.
pub const PAD_RESPAWN_TICKS: u32 = 30 * 60;
/// How long a dropped module lies before it is gone: 30 s.
pub const DROP_LIFETIME_TICKS: u32 = 30 * 60;
/// How far (units, on X and on Z) a fighter's feet may be from a pad's centre and take it.
pub const REACH_UNITS: i32 = 60;
/// How far above (or below) a pad's centre the feet may be and take it: a fighter jumping low
/// over a pad still takes it.
pub const REACH_HEIGHT_UNITS: i32 = 100;
/// A thruster jump: 6.75 m/s up instead of 4.2 m/s, a 2.31 m jump under [`crate::player::GRAVITY`]
/// (onto the greybox's 2 m platform).
pub const THRUSTER_JUMP_UNITS_PER_SECOND: i32 = 675;
pub const THRUSTER_JUMP_SUBUNITS_PER_TICK: i32 = subunits_per_tick(THRUSTER_JUMP_UNITS_PER_SECOND);
/// The rail capacitor's rail gun: 150 % damage...
pub const RAIL_CAPACITOR_DAMAGE_PERCENT: u16 = 150;
/// ...and 75 % of the time between shots...
pub const RAIL_CAPACITOR_REFIRE_PERCENT: u16 = 75;
/// ...for 150 % of the energy a shot.
pub const RAIL_CAPACITOR_ENERGY_PERCENT: u16 = 150;
/// The energy (milli-units, [`crate::energy`]) a thruster jump costs: 15.
pub const THRUSTER_JUMP_ENERGY: u32 = 15_000;

/// What a module changes.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Class {
    Weapon,
    Movement,
}

/// A module a pad holds. Its wire tag ([`ArenaModule::tag`]) and key are stable.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, PartialOrd, Ord)]
pub enum ArenaModule {
    /// Weapon class: the rail gun hits harder and recharges faster
    /// ([`RAIL_CAPACITOR_DAMAGE_PERCENT`], [`RAIL_CAPACITOR_REFIRE_PERCENT`]).
    RailCapacitor,
    /// Movement class: every jump leaves at
    /// [`THRUSTER_JUMP_UNITS_PER_SECOND`].
    Thrusters,
}

impl ArenaModule {
    pub const ALL: [Self; 2] = [Self::RailCapacitor, Self::Thrusters];

    /// Its stable data ID.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::RailCapacitor => "pickup.rail-capacitor",
            Self::Thrusters => "pickup.thrusters",
        }
    }

    /// Its stable wire tag.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::RailCapacitor => 0,
            Self::Thrusters => 1,
        }
    }

    #[must_use]
    pub fn from_tag(tag: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|module| module.tag() == tag)
    }

    #[must_use]
    pub const fn class(self) -> Class {
        match self {
            Self::RailCapacitor => Class::Weapon,
            Self::Thrusters => Class::Movement,
        }
    }

    /// How `weapon` fires with this module carried, from how it fires in the build (`tuning`,
    /// its weapon mod's or the shipped weapon's): the module's percentages multiply the mod's.
    #[must_use]
    pub fn tune(self, weapon: Weapon, tuning: Tuning) -> Tuning {
        let scale = |value: u16, percent: u16| {
            u16::try_from(u32::from(value) * u32::from(percent) / 100).unwrap_or(u16::MAX)
        };
        match (self, weapon) {
            (Self::RailCapacitor, Weapon::RailGun) => Tuning {
                damage_percent: scale(tuning.damage_percent, RAIL_CAPACITOR_DAMAGE_PERCENT),
                refire_percent: scale(tuning.refire_percent, RAIL_CAPACITOR_REFIRE_PERCENT),
                energy_percent: scale(tuning.energy_percent, RAIL_CAPACITOR_ENERGY_PERCENT),
                ..tuning
            },
            _ => tuning,
        }
    }

    /// The uses a freshly collected module holds.
    #[must_use]
    pub const fn uses(self) -> u8 {
        match self {
            Self::RailCapacitor => RAIL_CAPACITOR_SHOTS,
            Self::Thrusters => THRUSTER_JUMPS,
        }
    }

    /// Whether firing `weapon` spends one of its uses.
    #[must_use]
    pub const fn spent_by_shot(self, weapon: Weapon) -> bool {
        matches!((self, weapon), (Self::RailCapacitor, Weapon::RailGun))
    }

    /// Whether a jump spends one of its uses.
    #[must_use]
    pub const fn spent_by_jump(self) -> bool {
        matches!(self, Self::Thrusters)
    }

    /// The upward velocity a jump sets (subunits per tick).
    #[must_use]
    pub const fn jump_velocity(self) -> i32 {
        match self {
            Self::Thrusters => THRUSTER_JUMP_SUBUNITS_PER_TICK,
            Self::RailCapacitor => JUMP_VELOCITY_SUBUNITS_PER_TICK,
        }
    }
}

/// A module a fighter carries and the uses it has left (at least one: a spent module is gone).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Carried {
    pub module: ArenaModule,
    pub uses_left: u8,
}

impl Carried {
    /// Just collected.
    #[must_use]
    pub const fn fresh(module: ArenaModule) -> Self {
        Self {
            module,
            uses_left: module.uses(),
        }
    }

    /// One use spent; `None` once the last one is.
    #[must_use]
    pub const fn spend(self) -> Option<Self> {
        match self.uses_left {
            0 | 1 => None,
            left => Some(Self {
                module: self.module,
                uses_left: left - 1,
            }),
        }
    }
}

/// The upward velocity a jump sets for a fighter carrying `carried` with `charge` milli-units of
/// energy, and whether it is a boosted jump (the module's use and energy are spent if it
/// happens): a boost the pool cannot pay leaves a plain jump.
#[must_use]
pub const fn jump(carried: Option<Carried>, charge: u32) -> (i32, bool) {
    match carried {
        Some(carried) if carried.module.spent_by_jump() => {
            if charge >= THRUSTER_JUMP_ENERGY {
                (carried.module.jump_velocity(), true)
            } else {
                (JUMP_VELOCITY_SUBUNITS_PER_TICK, false)
            }
        }
        Some(carried) => (carried.module.jump_velocity(), false),
        None => (JUMP_VELOCITY_SUBUNITS_PER_TICK, false),
    }
}

/// Something a pad can hold.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Item {
    Module(ArenaModule),
    /// A whole part of this catalog type, laid on the pad as a loose part ([`crate::salvage`]).
    Part(PartTypeId),
    /// A box of ammunition ([`crate::ammo`]).
    Ammo(Rounds),
}

/// One line of a pad's catalogue.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Entry {
    pub item: Item,
    /// How often it comes: its share of the pad's total weight.
    pub weight: u32,
    /// The ticks the pad stays empty after it was taken.
    pub returns: u32,
}

/// Where pickups spawn on a map and which: map data, like its spawn points and jump pads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModulePad {
    /// The centre of the pad's top, on the ground it lies on (units).
    pub center: Vec3i,
    /// Its catalogue, a module first.
    pub items: &'static [Entry],
}

include!(concat!(env!("OUT_DIR"), "/pickups.rs"));

/// The pads of `map`, from its catalogue (`content/pickups/<map ID>.json`).
#[must_use]
pub fn catalogue(map: MapId) -> Vec<ModulePad> {
    match map {
        MapId::Greybox => GREYBOX,
        MapId::GreyboxYard => GREYBOX_YARD,
        MapId::AssemblyWorks => ASSEMBLY_WORKS,
        MapId::ProvingCell => PROVING_CELL,
        MapId::Drydock => DRYDOCK,
        MapId::Split => SPLIT,
        MapId::Cargo => CARGO,
        MapId::Helix => HELIX,
        MapId::Terminal => TERMINAL,
        MapId::Foundry => FOUNDRY,
    }
    .to_vec()
}

impl ModulePad {
    /// A pad that only ever holds `module` (scripts and tests).
    #[must_use]
    pub const fn of(center: Vec3i, module: ArenaModule) -> Self {
        const fn only(module: ArenaModule) -> [Entry; 1] {
            [Entry {
                item: Item::Module(module),
                weight: 1,
                returns: PAD_RESPAWN_TICKS,
            }]
        }
        const RAIL_CAPACITOR: [Entry; 1] = only(ArenaModule::RailCapacitor);
        const THRUSTERS: [Entry; 1] = only(ArenaModule::Thrusters);
        Self {
            center,
            items: match module {
                ArenaModule::RailCapacitor => &RAIL_CAPACITOR,
                ArenaModule::Thrusters => &THRUSTERS,
            },
        }
    }

    /// The module it is known for, whatever lies on it now: the first in its catalogue.
    #[must_use]
    pub fn module(&self) -> ArenaModule {
        self.items
            .iter()
            .find_map(|entry| match entry.item {
                Item::Module(module) => Some(module),
                _ => None,
            })
            .expect("every pad lists a module")
    }

    /// What spawns next, by weight: exactly one draw.
    pub(crate) fn roll(&self, rng: &mut Rng) -> Entry {
        let mut left = rng.below(self.items.iter().map(|entry| entry.weight).sum());
        for entry in self.items {
            if left < entry.weight {
                return *entry;
            }
            left -= entry.weight;
        }
        unreachable!("the draw is below the total weight")
    }

    /// The squared distance (whole units) from the pad's centre to feet at `feet`, when they are
    /// within its reach.
    #[must_use]
    pub fn reach(&self, feet: Vec3i) -> Option<i64> {
        reach(self.center, feet)
    }
}

/// The squared distance (whole units) from `center` to feet at `feet`, when they are within a
/// pickup's reach of it ([`REACH_UNITS`], [`REACH_HEIGHT_UNITS`]).
#[must_use]
pub fn reach(center: Vec3i, feet: Vec3i) -> Option<i64> {
    let d = [feet.x - center.x, feet.y - center.y, feet.z - center.z];
    (d[0].abs() <= REACH_UNITS && d[2].abs() <= REACH_UNITS && d[1].abs() <= REACH_HEIGHT_UNITS)
        .then(|| {
            d.iter()
                .map(|axis| i64::from(*axis) * i64::from(*axis))
                .sum()
        })
}

/// A module a fighter dropped at its death, lying where its feet were with the uses it had left
/// ([`crate::pickups`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Drop {
    /// Where it lies (whole units): the dead fighter's feet.
    pub center: Vec3i,
    pub carried: Carried,
    /// The slot that dropped it.
    pub from: u8,
    /// The ticks it still lies (at most [`DROP_LIFETIME_TICKS`]).
    pub expires_in: u32,
}

impl Drop {
    /// The squared distance (whole units) from where it lies to feet at `feet`, when they are
    /// within its reach.
    #[must_use]
    pub fn reach(&self, feet: Vec3i) -> Option<i64> {
        reach(self.center, feet)
    }
}

/// A pad in a match: its anchor, what lies on it (or comes next while it is empty) and the ticks
/// until it does (0: ready).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Pickup {
    pub pad: ModulePad,
    pub holds: Entry,
    pub ready_in: u32,
}

impl Pickup {
    /// What it held was taken: it stays empty for that item's time, and `next` comes after.
    pub(crate) const fn empty(&mut self, next: Entry) {
        self.ready_in = self.holds.returns;
        self.holds = next;
    }

    /// Takes the state the host has: `item`, back in `ready_in` ticks.
    pub fn adopt(&mut self, item: Item, ready_in: u32) {
        if let Some(entry) = self.pad.items.iter().find(|entry| entry.item == item) {
            self.holds = *entry;
        }
        self.ready_in = ready_in;
    }

    #[must_use]
    pub const fn ready(&self) -> bool {
        self.ready_in == 0
    }
}
