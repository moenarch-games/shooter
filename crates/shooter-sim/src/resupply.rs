//! Arena resupply stations (Atlas D2.i123.6, shooter#129): energy, fuel and ammunition refill
//! points placed on a map as tactical objectives. A robot refills at one only while its person
//! holds the resupply binding within the station's reach: deliberate, exposed and positional,
//! never instant collection or a passive recharge for standing near it.
//!
//! Where the stations are is map data ([`Station`] anchors on [`crate::Arena::stations`]); the
//! host owns the rest, one fixed tick at a time ([`crate::Session`]), after the module pads and
//! the salvage:
//!
//! - **Claims.** While a round is played, every living robot whose resupply is held claims the
//!   nearest station whose reach its feet are in ([`Station::reach`]; a tie goes to the lower
//!   station index), if its connected storage can take some of that station's resource now
//!   ([`room`]): a full robot, or one without the storage (no fuel tank connected, no magazine of
//!   any type), claims nothing and keeps nobody else out.
//! - **One at a time.** A station serves one robot a tick: the nearest claimant (squared whole-unit
//!   distance of the feet), then the lowest slot. The others wait their turn: a contested
//!   station is fought over, and nothing is ever granted twice.
//! - **Refill.** The robot served gets [`ENERGY_PER_TICK`] electricity, [`FUEL_PER_TICK`] fuel or,
//!   every [`AMMO_INTERVAL_TICKS`]th tick it is served in a row, one round of each ammunition type
//!   it has room for, never past what its connected batteries, tanks and magazines hold. Letting
//!   go, leaving the reach, dying, a lost tank or the end of the round stop it at once; nothing
//!   carries over but what was put in.
//! - **No restriction.** Resupplying does not lock movement or firing (the simplest option, Atlas
//!   Q2.i123.3 stays open for playtests): a robot that moves off or is pushed away just leaves
//!   the reach.
//!
//! Every station is always available (no stock, no cooldown). The rates and the reach are the
//! shooter's provisional defaults (Atlas Q2.i123.2), not owner-approved balance.

use crate::TICK_HZ;
use crate::energy::{MILLI, Pool};
use crate::physics::Vec3i;
use crate::robot::Ammo;

/// How far (units, on X and on Z) a robot's feet may be from a station's centre and refill: the
/// 2 m station's footprint and a step round it.
pub const REACH_UNITS: i32 = 200;
/// How far above (or below) the station's centre the feet may be.
pub const REACH_HEIGHT_UNITS: i32 = 100;
/// The electricity a station gives a tick: 30 units a second.
pub const ENERGY_PER_TICK: u32 = 30 * MILLI / TICK_HZ as u32;
/// The fuel a station gives a tick: 120 units a second.
pub const FUEL_PER_TICK: u32 = 120 * MILLI / TICK_HZ as u32;
/// The ticks between rounds from an ammunition station: five rounds of each type a second at
/// [`TICK_HZ`].
pub const AMMO_INTERVAL_TICKS: u16 = 12;

/// What a station refills. Its wire tag ([`Resource::tag`]) and key are stable.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, PartialOrd, Ord)]
pub enum Resource {
    /// Electricity, into the connected batteries and the chassis' own store.
    Energy,
    /// Fuel, into the connected tanks.
    Fuel,
    /// Ammunition of every type, into the connected magazines ([`crate::ammo`]).
    Ammo,
}

impl Resource {
    pub const ALL: [Self; 3] = [Self::Energy, Self::Fuel, Self::Ammo];

    /// Its stable data ID.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Energy => "station.energy",
            Self::Fuel => "station.fuel",
            Self::Ammo => "station.ammo",
        }
    }

    /// Its stable wire tag.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Energy => 0,
            Self::Fuel => 1,
            Self::Ammo => 2,
        }
    }

    #[must_use]
    pub fn from_tag(tag: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|resource| resource.tag() == tag)
    }

    /// The name the HUD shows.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Energy => "energy",
            Self::Fuel => "fuel",
            Self::Ammo => "ammunition",
        }
    }
}

/// A resupply station on a map: where its foot's centre is and what it refills.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Station {
    pub center: Vec3i,
    pub resource: Resource,
}

impl Station {
    /// The squared whole-unit distance from `feet` to its centre if they are within its reach.
    #[must_use]
    pub fn reach(&self, feet: Vec3i) -> Option<i64> {
        let (dx, dy, dz) = (
            feet.x - self.center.x,
            feet.y - self.center.y,
            feet.z - self.center.z,
        );
        if dx.abs() > REACH_UNITS || dz.abs() > REACH_UNITS || dy.abs() > REACH_HEIGHT_UNITS {
            return None;
        }
        let (dx, dy, dz) = (i64::from(dx), i64::from(dy), i64::from(dz));
        Some(dx * dx + dy * dy + dz * dz)
    }
}

/// A robot being served: the station's index on its map and how many ticks in a row it has been
/// served there (from 1; what paces the ammunition's rounds).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Resupplying {
    pub station: u8,
    pub served: u16,
}

/// `half` (one half of a point-symmetric map) and then each station's twin turned half a turn
/// round the centre.
#[must_use]
pub fn twinned(half: &[Station]) -> Vec<Station> {
    half.iter()
        .copied()
        .chain(half.iter().map(|station| Station {
            center: Vec3i::new(-station.center.x, station.center.y, -station.center.z),
            ..*station
        }))
        .collect()
}

/// The index of the station nearest `feet` among those whose reach they are in (the lower index
/// on a tie), and its distance.
#[must_use]
pub fn nearest(stations: &[Station], feet: Vec3i) -> Option<(usize, i64)> {
    stations
        .iter()
        .enumerate()
        .filter_map(|(index, station)| Some((index, station.reach(feet)?)))
        .min_by_key(|&(index, distance)| (distance, index))
}

/// What a robot holds and can hold of each resource: its pools' amounts and capacities and its
/// rounds and magazines.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Stores {
    pub energy: u32,
    pub fuel: u32,
    pub ammo: crate::ammo::Rounds,
    pub pool: Pool,
    pub magazines: crate::ammo::Rounds,
}

/// Whether `stores` have room for any of `resource` now.
#[must_use]
pub fn room(stores: &Stores, resource: Resource) -> bool {
    match resource {
        Resource::Energy => stores.energy < stores.pool.capacity,
        Resource::Fuel => stores.fuel < stores.pool.fuel,
        Resource::Ammo => stores
            .ammo
            .iter()
            .zip(stores.magazines)
            .any(|(held, room)| *held < room),
    }
}

/// One tick of refill of `resource` into `stores`, the `served`th tick in a row (from 1):
/// electricity and fuel every tick, a round of each type with room every
/// [`AMMO_INTERVAL_TICKS`]th; never past the capacity.
pub fn refill(stores: &mut Stores, resource: Resource, served: u16) {
    match resource {
        Resource::Energy => {
            stores.energy = stores
                .energy
                .saturating_add(ENERGY_PER_TICK)
                .min(stores.pool.capacity);
        }
        Resource::Fuel => {
            stores.fuel = stores
                .fuel
                .saturating_add(FUEL_PER_TICK)
                .min(stores.pool.fuel);
        }
        Resource::Ammo => {
            if !served.is_multiple_of(AMMO_INTERVAL_TICKS) {
                return;
            }
            for ammo in Ammo::ALL {
                let index = ammo.index();
                if stores.ammo[index] < stores.magazines[index] {
                    stores.ammo[index] += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stores() -> Stores {
        Stores {
            pool: Pool {
                capacity: 100 * MILLI,
                fuel: 50 * MILLI,
                ..Pool::default()
            },
            magazines: [3, 0, 3],
            ..Stores::default()
        }
    }

    #[test]
    fn reach_is_a_box_round_the_centre_and_ties_go_to_the_lower_index() {
        let at = |x, y, z| Station {
            center: Vec3i::new(x, y, z),
            resource: Resource::Energy,
        };
        let stations = [at(0, 0, 0), at(400, 0, 0), at(200, 0, 0)];
        assert_eq!(nearest(&stations, Vec3i::new(100, 0, 0)), Some((0, 10_000)));
        assert_eq!(nearest(&stations, Vec3i::new(300, 0, 0)), Some((1, 10_000)));
        assert_eq!(stations[0].reach(Vec3i::new(201, 0, 0)), None);
        assert_eq!(stations[0].reach(Vec3i::new(0, 101, 0)), None);
        assert_eq!(nearest(&stations, Vec3i::new(0, 0, 300)), None);
    }

    #[test]
    fn refill_stops_at_the_capacity_and_feeds_rounds_on_the_interval() {
        let mut full = stores();
        full.energy = full.pool.capacity - 1;
        refill(&mut full, Resource::Energy, 1);
        assert_eq!(full.energy, full.pool.capacity);
        assert!(!room(&full, Resource::Energy));
        refill(&mut full, Resource::Fuel, 1);
        assert_eq!(full.fuel, FUEL_PER_TICK);
        let mut rounds = stores();
        for served in 1..AMMO_INTERVAL_TICKS {
            refill(&mut rounds, Resource::Ammo, served);
        }
        assert_eq!(rounds.ammo, [0, 0, 0]);
        for served in AMMO_INTERVAL_TICKS..=AMMO_INTERVAL_TICKS * 5 {
            refill(&mut rounds, Resource::Ammo, served);
        }
        // Three rounds fit the shells' magazine, none the rockets' (no launcher).
        assert_eq!(rounds.ammo, [3, 0, 3]);
        assert!(!room(&rounds, Resource::Ammo));
        let tankless = Stores {
            pool: Pool::default(),
            ..stores()
        };
        assert!(!room(&tankless, Resource::Fuel));
    }
}
