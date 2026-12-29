//! Hall exports. Blender owns the surfaces, Shooter owns the routes and supplies. A hall's lifts
//! and belts come with its collision and run as the arena's machinery.
use crate::{
    Arena, Piece, Spawn,
    machinery::{Belt, Lift, Machinery},
    maps::MapId,
    physics::{RampRise, Vec3i},
    pickups,
    resupply::{Resource, Station, housed},
    trig::yaw_from_vector,
};

type Bounds = ([i32; 3], [i32; 3]);
pub(crate) struct Hall {
    pub width: i32,
    depth: i32,
    blocks: &'static [Bounds],
    ramps: &'static [Bounds],
    lifts: &'static [HallLift],
    /// The middle of each belt's top, half its footprint and its speed (units a second).
    belts: &'static [([i32; 3], [i32; 2], [i32; 2])],
}
struct HallLift {
    boxes: &'static [Bounds],
    rise: i32,
    travel: u32,
    dwell: u32,
    phase: u32,
}
include!("hall_data.rs");

pub(crate) fn foundry() -> Arena {
    let mut arena = FOUNDRY.match_floor(
        MapId::Foundry,
        &[
            (700, -1900),
            (1600, -2400),
            (1250, 300),
            (1400, 1950),
            (400, 2650),
        ],
        &[
            // The lifts, the junction south of them, and the passages and their side doors.
            (1600, 0),
            (1600, 420),
            (1200, 420),
            (1600, -400),
            (1600, -1200),
            (1600, -1600),
            (1200, -400),
            (1200, -1200),
            (1200, -1600),
            // Either side of the casting line.
            (450, -700),
            (500, -1500),
            (450, 300),
            (0, 300),
            // The loading court.
            (1050, 700),
            (1100, 1450),
            (0, 1000),
            (0, 1700),
            (430, 1750),
            // Along the outer walls, where whoever drops off a roof or the gallery lands.
            (1845, 1900),
            (1845, 800),
            (1845, -400),
            (1845, -1600),
            (1845, -2900),
        ],
        [(0, 1900), (1150, -1950), (1250, 900)],
    );
    // Over the lifts, along the passage roofs and across in front of the furnace.
    for x in [-1600, 1600] {
        arena.waypoints.extend([
            Vec3i::new(x, 300, 0),
            Vec3i::new(x, 300, -600),
            Vec3i::new(x, 300, -1600),
            Vec3i::new(x / 2, 300, -1600),
        ]);
    }
    arena.waypoints.push(Vec3i::new(0, 300, -1600));
    arena
}

pub(crate) fn terminal() -> Arena {
    TERMINAL.match_floor(
        MapId::Terminal,
        &[
            (850, -2200),
            (1000, 400),
            (910, 2350),
            (150, 2570),
            (1000, -415),
        ],
        &[
            (850, -820),
            (850, -1300),
            (850, -1800),
            (1400, -500),
            (150, 1500),
            (1300, 1600),
            (800, 1750),
            (200, 700),
            // Behind the ramps, where whoever drops off the gallery lands.
            (1800, 1000),
            (1800, 1750),
        ],
        [(0, -1300), (950, 2600), (1420, 860)],
    )
}
pub(crate) fn helix() -> Arena {
    LABORATORY.match_floor(
        MapId::Helix,
        &[
            (640, -2100),
            (1230, -960),
            (900, 760),
            (640, 2050),
            (160, 2170),
        ],
        &[
            (1250, -1500),
            (620, -450),
            (650, -1000),
            (650, -1600),
            (1250, -700),
            (0, -1300),
            (0, 1400),
            (620, 1140),
            (550, 1670),
            // Behind the ramps, where whoever drops off the gallery lands.
            (1400, 1000),
            (1400, 1800),
        ],
        [(0, -1300), (1000, 2200), (775, 250)],
    )
}

fn point([x, y, z]: [i32; 3]) -> Vec3i {
    Vec3i::new(x, y, z)
}

impl Hall {
    fn match_floor(
        &self,
        map: MapId,
        starts: &[(i32, i32)],
        lanes: &[(i32, i32)],
        supplies: [(i32, i32); 3],
    ) -> Arena {
        let rooms = crate::rooms::Workshops::ends(self.width, self.depth * 50);
        let pieces = self
            .blocks
            .iter()
            .map(|&(c, h)| Piece::Block {
                center: point(c),
                half: point(h),
            })
            .chain(self.ramps.iter().map(|&(c, h)| Piece::Ramp {
                center: point(c),
                half: point(h),
                rises: RampRise::NegZ,
            }))
            .chain(crate::arena_kit::pieces(&rooms.parts))
            .collect();
        let mut spawns = Vec::new();
        let mut waypoints = Vec::new();
        let mut stations = Vec::new();
        for &(x, z) in starts {
            for side in [-1, 1] {
                spawns.push(Spawn {
                    feet: Vec3i::new(side * x, 0, z),
                    yaw: yaw_from_vector(-side * x, -z).unwrap(),
                });
            }
        }
        for &(x, z) in lanes {
            waypoints.push(Vec3i::new(x, 0, z));
            if x != 0 {
                waypoints.push(Vec3i::new(-x, 0, z));
            }
        }
        for &([x, _, z], [_, rise, run]) in self.ramps {
            // The western landing and the recessed eastern arcade open onto
            // different angles. A pair of upper starts brings the deck into small matches.
            let start_z = if x < 0 || !self.lifts.is_empty() {
                525
            } else {
                0
            };
            spawns.insert(
                2,
                Spawn {
                    feet: Vec3i::new(x, rise * 2, start_z),
                    yaw: yaw_from_vector(-x, 400 - start_z).unwrap(),
                },
            );
            waypoints.extend([
                Vec3i::new(x, 0, z + run + 100),
                Vec3i::new(x, rise * 2, z - run),
                Vec3i::new(x, rise * 2, 400),
            ]);
        }
        waypoints.push(Vec3i::new(0, 300, 400));
        for (resource, (x, z)) in [Resource::Energy, Resource::Ammo, Resource::Fuel]
            .into_iter()
            .zip(supplies)
        {
            stations.push(Station {
                resource,
                center: Vec3i::new(x, 0, z),
            });
            if x != 0 {
                stations.push(Station {
                    resource,
                    center: Vec3i::new(-x, 0, z),
                });
            }
        }
        let first = spawns.remove(0);
        housed(Arena {
            half_size: self.depth * 50,
            pieces,
            placements: rooms.parts,
            spawn: first.feet,
            spawn_yaw: first.yaw,
            spawns,
            waypoints,
            stations,
            pads: Vec::new(),
            posts: Vec::new(),
            repair_anchors: rooms.anchors,
            machinery: Machinery {
                lifts: self
                    .lifts
                    .iter()
                    .map(|lift| Lift {
                        boxes: lift
                            .boxes
                            .iter()
                            .map(|&(c, h)| (point(c), point(h)))
                            .collect(),
                        rise: lift.rise,
                        travel: lift.travel,
                        dwell: lift.dwell,
                        phase: lift.phase,
                    })
                    .collect(),
                belts: self
                    .belts
                    .iter()
                    .map(|&(center, half, speed)| Belt {
                        center: point(center),
                        half,
                        speed,
                    })
                    .collect(),
                clock: 0,
            },
            module_pads: pickups::catalogue(map),
        })
    }
}
