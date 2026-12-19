//! Static hall exports. Blender owns the surfaces, Shooter owns the routes and supplies.
use crate::{
    Arena, Piece, Spawn,
    physics::{RampRise, Vec3i},
    pickups::{ArenaModule, ModulePad},
    resupply::{Resource, Station},
    trig::yaw_from_vector,
};

type Bounds = ([i32; 3], [i32; 3]);
pub(crate) struct Hall {
    pub width: i32,
    depth: i32,
    blocks: &'static [Bounds],
    ramps: &'static [Bounds],
}
include!("hall_data.rs");

pub(crate) fn terminal() -> Arena {
    TERMINAL.match_floor(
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
        ],
        [(0, -1300), (950, 2600), (1420, 860)],
    )
}
pub(crate) fn helix() -> Arena {
    LABORATORY.match_floor(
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
        starts: &[(i32, i32)],
        lanes: &[(i32, i32)],
        supplies: [(i32, i32); 3],
    ) -> Arena {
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
            let start_z = if x < 0 { 525 } else { 0 };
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
        Arena {
            half_size: self.depth * 50,
            pieces,
            placements: Vec::new(),
            spawn: first.feet,
            spawn_yaw: first.yaw,
            spawns,
            waypoints,
            stations,
            pads: Vec::new(),
            posts: Vec::new(),
            repair_anchors: Vec::new(),
            module_pads: vec![
                ModulePad {
                    center: Vec3i::new(0, 300, 400),
                    module: ArenaModule::RailCapacitor,
                },
                ModulePad {
                    center: Vec3i::new(0, 0, 1100),
                    module: ArenaModule::Thrusters,
                },
            ],
        }
    }
}
