//! Arena module pickups (Atlas D2.i46.9): a few powerful weapon and movement modules lie on pads
//! at contested points of a map, and any robot that reaches one takes it. There is no
//! compatibility gate: whatever its build, a fighter that reaches a ready pad collects the
//! module, and the module works on top of the build (a rail capacitor stacks on a rail gun's
//! weapon mod); it never changes the build or its budgets.
//!
//! Where the pads are is map data ([`ModulePad`] anchors on [`crate::Arena::module_pads`]); the
//! host owns everything else, one fixed tick at a time ([`crate::Session`]):
//!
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
//! - **Pad respawn.** A pad comes back [`PAD_RESPAWN_TICKS`] (30 s) after it was taken.
//!
//! The module list, the uses, the respawn time and the drops' lifetime are the shooter's
//! provisional defaults (Atlas Q2.i46.3), chosen to be simple, not owner-approved balance.

use crate::fixed::subunits_per_tick;
use crate::physics::Vec3i;
use crate::player::JUMP_VELOCITY_SUBUNITS_PER_TICK;
use crate::robot::Tuning;
use crate::weapons::Weapon;

/// The rail shots a rail capacitor boosts before it is spent.
pub const RAIL_CAPACITOR_SHOTS: u8 = 5;
/// The jumps thrusters boost before they are spent.
pub const THRUSTER_JUMPS: u8 = 6;
/// How long a pad stays empty after its module was taken: 30 s.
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
    /// Weapon class, a special weapon: taking it mounts an acid sprayer with its sealed tank on
    /// the robot ([`crate::robot::PartType::special`]) instead of being carried: on a free
    /// forward socket, else in place of the held weapon, as salvage mounts
    /// ([`crate::salvage::plan`]). A robot that cannot mount it, or already has one, leaves it.
    AcidSprayer,
}

impl ArenaModule {
    pub const ALL: [Self; 3] = [Self::RailCapacitor, Self::Thrusters, Self::AcidSprayer];

    /// Its stable data ID.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::RailCapacitor => "pickup.rail-capacitor",
            Self::Thrusters => "pickup.thrusters",
            Self::AcidSprayer => "pickup.acid-sprayer",
        }
    }

    /// Its stable wire tag.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::RailCapacitor => 0,
            Self::Thrusters => 1,
            Self::AcidSprayer => 2,
        }
    }

    #[must_use]
    pub fn from_tag(tag: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|module| module.tag() == tag)
    }

    #[must_use]
    pub const fn class(self) -> Class {
        match self {
            Self::RailCapacitor | Self::AcidSprayer => Class::Weapon,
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

    /// The special weapon taking it mounts, if it is one: then it is mounted, never carried.
    #[must_use]
    pub const fn mounts(self) -> Option<crate::robot::PartType> {
        match self {
            Self::AcidSprayer => Some(crate::robot::parts::ACID_SPRAYER),
            Self::RailCapacitor | Self::Thrusters => None,
        }
    }

    /// The uses a freshly collected module holds.
    #[must_use]
    pub const fn uses(self) -> u8 {
        match self {
            Self::RailCapacitor => RAIL_CAPACITOR_SHOTS,
            Self::Thrusters => THRUSTER_JUMPS,
            Self::AcidSprayer => 1,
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
            Self::RailCapacitor | Self::AcidSprayer => JUMP_VELOCITY_SUBUNITS_PER_TICK,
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

/// Where a module lies on a map: map data, like its spawn points and jump pads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModulePad {
    /// The centre of the pad's top, on the ground it lies on (units).
    pub center: Vec3i,
    pub module: ArenaModule,
}

impl ModulePad {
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

/// A pad in a match: its anchor and the ticks until its module is back (0: ready).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Pickup {
    pub pad: ModulePad,
    pub ready_in: u32,
}

impl Pickup {
    #[must_use]
    pub const fn ready(&self) -> bool {
        self.ready_in == 0
    }
}
