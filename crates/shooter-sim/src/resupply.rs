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
use crate::arena::{Arena, Piece};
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

/// The room a station's machine takes (units): half its width, how far from the pad's middle its
/// front and its back are, and its height. The clients' models keep within it
/// (`shooter_client::stations`).
pub const HALF_WIDTH: i32 = 78;
pub const FRONT: i32 = 108;
pub const BACK: i32 = 196;
pub const HEIGHT: i32 = 256;
/// How far behind a machine something solid still backs it.
const BACKING: i32 = 80;

/// The solid parts of a machine: the cabinet and the sign over it, each as half its width, how
/// far out from the pad's middle it reaches and its heights. A hose or a charge arm sticks out.
const SOLID: [(i32, [i32; 2], [i32; 2]); 2] = [
    (64, [130, BACK], [0, 180]),
    (36, [176, BACK], [180, HEIGHT]),
];

/// The sides of a pad a machine may stand on, as unit steps from its middle.
const SIDES: [Vec3i; 4] = [
    Vec3i::new(0, 0, -1),
    Vec3i::new(1, 0, 0),
    Vec3i::new(0, 0, 1),
    Vec3i::new(-1, 0, 0),
];

impl Station {
    /// The box between two distances `out` along `side`, `half` wide to either side, between two
    /// `heights` over the pad.
    #[must_use]
    pub fn beside(&self, side: Vec3i, half: i32, out: [i32; 2], heights: [i32; 2]) -> Piece {
        let middle = (out[0] + out[1]) / 2;
        let deep = (out[1] - out[0]) / 2;
        Piece::Block {
            center: Vec3i::new(
                self.center.x + side.x * middle,
                self.center.y + (heights[0] + heights[1]) / 2,
                self.center.z + side.z * middle,
            ),
            half: Vec3i::new(
                side.x.abs() * deep + side.z.abs() * half,
                (heights[1] - heights[0]) / 2,
                side.z.abs() * deep + side.x.abs() * half,
            ),
        }
    }

    /// The solid parts of its machine standing on `side`.
    fn machine(&self, side: Vec3i) -> [Piece; 2] {
        SOLID.map(|(half, out, heights)| self.beside(side, half, out, heights))
    }

    /// The side of its pad its machine stands on in `arena`, as a unit step. None where there is
    /// no machine: the arena kit's own housing stands on the station, or it was never housed.
    #[must_use]
    pub fn back(&self, arena: &Arena) -> Option<Vec3i> {
        SIDES.into_iter().find(|&side| {
            self.machine(side)
                .iter()
                .all(|part| arena.pieces.contains(part))
        })
    }

    /// The best side of its pad for its machine: one with room for it and ground under it, if
    /// possible with something solid behind it, else the one farthest from the arena's middle,
    /// where fewer routes pass. Twins half a turn apart choose alike.
    fn side(&self, arena: &Arena) -> Vec3i {
        let c = self.center;
        let reaches = |side, half, out, heights| {
            let part = self.beside(side, half, out, heights);
            arena.pieces.iter().any(|piece| overlap(piece, &part))
        };
        SIDES
            .into_iter()
            .max_by_key(|&side| {
                let room = !reaches(side, HALF_WIDTH, [FRONT, BACK], [10, HEIGHT]);
                // Up on a deck, its outer edge has to be over the deck too.
                let ground = c.y == 0 || reaches(side, 1, [BACK - 10, BACK], [-20, 0]);
                let backed = reaches(side, 1, [BACK, BACK + BACKING], [30, 90]);
                (
                    room && ground,
                    room && backed,
                    side.x * c.x + side.z * c.z,
                    side.z * c.x - side.x * c.z,
                )
            })
            .expect("four sides")
    }
}

/// Whether the boxes round two pieces overlap, by more than a shared face.
fn overlap(a: &Piece, b: &Piece) -> bool {
    let (at, to, reach, half) = (a.center(), b.center(), a.half(), b.half());
    (at.x - to.x).abs() < reach.x + half.x
        && (at.y - to.y).abs() < reach.y + half.y
        && (at.z - to.z).abs() < reach.z + half.z
}

/// `arena` with a solid machine at every station, for the maps without the arena kit's own
/// housings. They are fixed pieces, so they go before the destructible placements'
/// ([`crate::scenery`]).
#[must_use]
pub(crate) fn housed(mut arena: Arena) -> Arena {
    let breakable: usize = arena
        .placements
        .iter()
        .filter(|placement| placement.destructible)
        .map(|placement| placement.pieces().len())
        .sum();
    let machines: Vec<Piece> = arena
        .stations
        .iter()
        .flat_map(|station| station.machine(station.side(&arena)))
        .collect();
    let fixed = arena.pieces.len() - breakable;
    arena.pieces.splice(fixed..fixed, machines);
    arena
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

/// Add a six-metre service lane outside the original combat floor. Keep the
/// inner stations first so their indices and scripted scenes remain stable.
pub(crate) fn circuit(half: i32, inner: &[Station]) -> Vec<Station> {
    let edge = half - REACH_UNITS;
    let mut stations = twinned(inner);
    stations.extend(twinned(&[
        Station {
            center: Vec3i::new(-edge / 2, 0, -edge),
            resource: Resource::Energy,
        },
        Station {
            center: Vec3i::new(edge / 2, 0, -edge),
            resource: Resource::Fuel,
        },
        Station {
            center: Vec3i::new(edge, 0, 0),
            resource: Resource::Ammo,
        },
    ]));
    stations
}

/// Break up long shots along the perimeter. Alternate the shielded side
/// so a robot can pass each screen without having to leave the lane.
pub(crate) fn screens(half: i32) -> impl Iterator<Item = crate::arena_kit::Placement> {
    use crate::arena_kit::{Module, Placement, Turn};
    let edge = half - REACH_UNITS;
    let north = [
        Placement::new(Module::Barrier, [0, 0, -half + 120], Turn::Quarter),
        Placement::new(Module::CoverLow, [-edge / 2, 0, -half + 530], Turn::None),
        Placement::new(Module::CoverLow, [edge / 2, 0, -half + 530], Turn::None),
        Placement::new(Module::Barrier, [half - 130, 0, -edge / 2], Turn::None),
        Placement::new(Module::Barrier, [half - 470, 0, edge / 2], Turn::None),
        Placement::new(Module::CoverLow, [half - 530, 0, 0], Turn::Quarter),
    ];
    north.into_iter().chain(north.map(Placement::turned_half))
}

impl Station {
    // Weapons and bots use the open apron of a solid gallery housing.
    // The trigger still covers the full station footprint.
    pub(crate) fn approach(self, map: Option<crate::MapId>) -> Vec3i {
        let mut at = self.center;
        if matches!(map, Some(crate::MapId::Split | crate::MapId::Cargo)) {
            at.z -= at.z.signum() * 180;
        }
        at
    }

    pub(crate) fn weapon(self, half: i32) -> crate::robot::PartType {
        use crate::robot::parts;
        // The service circuit still stocks the long-range guns. The new rooms
        // sit beyond it, between the circuit and the perimeter wall.
        let outside = self.center.x.abs().max(self.center.z.abs())
            == half - crate::rooms::DEPTH - REACH_UNITS;
        match self.resource {
            Resource::Energy if outside => parts::RAIL_GUN,
            Resource::Energy => parts::LASER,
            Resource::Fuel => parts::FLAMETHROWER,
            Resource::Ammo if outside => parts::ROCKET_LAUNCHER,
            Resource::Ammo => parts::SHOTGUN,
        }
    }
}

impl Stores {
    /// Keep topping up for two seconds or until out of the low band, whichever
    /// comes later. Leave the station available to others. Take a short, open
    /// detour on the same level, leaving longer routes to normal navigation.
    pub(crate) fn destination(
        &self,
        arena: &crate::Arena,
        map: Option<crate::MapId>,
        feet: Vec3i,
        radius: i32,
        service: Option<Resupplying>,
    ) -> Option<(Station, Vec3i)> {
        arena
            .stations
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(i, station)| {
                // Electricity nothing else recharges is worth the whole wait.
                let whole = station.resource == Resource::Energy && !self.recharges();
                let continuing = service
                    .is_some_and(|r| usize::from(r.station) == i && (whole || r.served < 120))
                    && room(self, station.resource);
                if !continuing && !self.low(station.resource) {
                    return None;
                }
                let at = station.approach(map);
                let d = i64::from(at.x - feet.x).pow(2) + i64::from(at.z - feet.z).pow(2);
                (station.reach(feet).is_some()
                    || (d <= 1800 * 1800
                        && (at.y - feet.y).abs() <= REACH_HEIGHT_UNITS
                        && arena.clear_walk_for(feet, at, radius)))
                .then_some((!continuing, d, (station, at)))
            })
            .min_by_key(|&(new, d, _)| (new, d))
            .map(|(_, _, s)| s)
    }

    /// The nearest station (on the ground, a level counting as a walk) for a store that runs
    /// low, wherever it is: electricity or fuel, and ammunition only for a robot with nothing
    /// else to fire (`disarmed`).
    pub(crate) fn depot(
        &self,
        arena: &crate::Arena,
        map: Option<crate::MapId>,
        feet: Vec3i,
        disarmed: bool,
    ) -> Option<Vec3i> {
        arena
            .stations
            .iter()
            .filter(|station| {
                self.low(station.resource) && (disarmed || station.resource != Resource::Ammo)
            })
            .map(|station| station.approach(map))
            .min_by_key(|at| {
                crate::trig::xz_length(at.x - feet.x, at.z - feet.z)
                    + u64::from((at.y - feet.y).unsigned_abs())
            })
    }

    /// What the robot runs on is nearly gone: electricity nothing recharges is low, or down to a
    /// twelfth in any case, or the fuel of a combustion drive is.
    pub(crate) fn drained(&self) -> bool {
        let fuel = matches!(self.pool.drive(), Some(crate::energy::Resource::Fuel));
        (!self.recharges() && self.low(Resource::Energy))
            || self.energy * 12 < self.pool.capacity
            || (fuel && self.fuel * 12 < self.pool.fuel)
    }

    /// Whether its generators can still turn fuel into electricity.
    const fn recharges(&self) -> bool {
        self.pool.burn > 0 && self.fuel > 0
    }

    /// Flag connected stores at a quarter or less, and electricity nothing
    /// recharges at three fifths: a full battery walks a robot about 40 m, and
    /// it has to get to a station on what is left. A missing tank or
    /// magazine cannot be refilled and must never attract a supply run.
    #[must_use]
    pub fn low(&self, resource: Resource) -> bool {
        let low = |held: u32, capacity: u32| capacity > 0 && held <= capacity / 4;
        match resource {
            Resource::Energy if !self.recharges() => {
                self.pool.capacity > 0 && self.energy <= self.pool.capacity / 5 * 3
            }
            Resource::Energy => low(self.energy, self.pool.capacity),
            Resource::Fuel => low(self.fuel, self.pool.fuel),
            Resource::Ammo => self
                .ammo
                .iter()
                .zip(self.magazines)
                .any(|(&n, capacity)| low(n.into(), capacity.into())),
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
