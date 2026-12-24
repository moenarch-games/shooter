//! Hall exports. Blender owns the surfaces, Shooter owns the routes and supplies. A hall's lifts
//! and belts come with its collision and run as the arena's machinery.
use crate::{
    Arena, Piece, Spawn,
    machinery::{Belt, Lift, Machinery},
    physics::{RampRise, Vec3i},
    pickups::{ArenaModule, ModulePad},
    resupply::{Resource, Station},
    trig::yaw_from_vector,
};

type Bounds = ([i32; 3], [i32; 3]);
type Slope = ([i32; 3], [i32; 3], RampRise);
pub(crate) struct Hall {
    pub width: i32,
    depth: i32,
    blocks: &'static [Bounds],
    ramps: &'static [Slope],
    lifts: &'static [HallLift],
    /// The middle of each belt's top, half its footprint and its speed (units a second).
    belts: &'static [([i32; 3], [i32; 2], [i32; 2])],
}
/// How one half of a hall repeats the other: what is given for one side stands on both.
#[derive(Clone, Copy)]
enum Symmetry {
    /// East mirrors west.
    Mirrored,
    /// The hall looks the same turned by half.
    Turned,
}
impl Symmetry {
    /// The other side's copy of `at`, unless it is the same place.
    fn twin(self, at: Vec3i) -> Option<Vec3i> {
        let twin = match self {
            Self::Mirrored => Vec3i::new(-at.x, at.y, at.z),
            Self::Turned => Vec3i::new(-at.x, at.y, -at.z),
        };
        (twin != at).then_some(twin)
    }
    fn both(self, at: Vec3i) -> impl Iterator<Item = Vec3i> {
        std::iter::once(at).chain(self.twin(at))
    }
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
    // The thrusters reward the ride up.
    for pad in &mut arena.module_pads {
        if pad.module == ArenaModule::Thrusters {
            pad.center = Vec3i::new(0, 300, -1600);
        }
    }
    arena
}

/// Three loops round one core: the walkway that carries its riders, the gallery above the court
/// and the aisle along the walls. Everything stands twice, half a turn apart.
pub(crate) fn reactor() -> Arena {
    let turned = Symmetry::Turned;
    let mut arena = REACTOR.arena(
        turned,
        &[
            (-1100, -2050),
            (-2000, 1300),
            (500, -1960),
            (-1650, -850),
            (1480, -2050),
        ],
        &[
            // The court, and the gates out of it below the gallery's bridges.
            (720, 0),
            (0, -720),
            (800, -920),
            (-800, -920),
            (920, -800),
            (920, 800),
            (800, -1400),
            (-800, -1440),
            (1440, -800),
            (1440, 800),
            // Through the open bays in the middle of each side.
            (0, -1200),
            (0, -1900),
            (1200, 0),
            (1550, 0),
            // The tunnels under the corners.
            (1200, -1200),
            (-1200, -1200),
            // The aisle: past the ramp's foot, behind it, and round the pumps.
            (1540, -1600),
            (500, -2050),
            (-500, -1700),
            (1500, -2080),
            (2080, -1500),
            (-1500, -2080),
            (-2080, -1500),
            // The lift, the doors on both sides of it, and the aisle past it.
            (2000, 0),
            (2000, -380),
            (2000, 720),
            (1600, 500),
        ],
        [(-1200, -1200), (-1200, 1200), (0, -2080)],
    );
    // A start on the gallery's corner on each side, second in line for small matches.
    let corner = Vec3i::new(-1200, 300, -1200);
    for (index, feet) in turned.both(corner).enumerate() {
        arena.spawns.insert(1 + index, facing_middle(feet));
    }
    let upper = [
        // The ramp's landing, the gallery's sides and corners, and a gangway toward the core.
        (0, 300, -1600),
        (0, 300, -1200),
        (-1200, 300, -1200),
        (1200, 300, -1200),
        (-1200, 300, 0),
        (0, 300, -720),
        (-720, 300, 0),
        // From the lift.
        (-2000, 300, -400),
        (-1600, 300, -400),
        (-1200, 300, -400),
        // On the walkway.
        (0, 30, -400),
        (-400, 30, 0),
    ];
    for (x, y, z) in upper {
        arena.waypoints.extend(turned.both(Vec3i::new(x, y, z)));
    }
    // Over the gallery's open bays: one kind on the ramps' sides, one on the lifts'.
    for (at, module) in [
        (Vec3i::new(0, 300, -1200), ArenaModule::RailCapacitor),
        (Vec3i::new(-1200, 300, 0), ArenaModule::Thrusters),
    ] {
        let pads = turned.both(at).map(|center| ModulePad { center, module });
        arena.module_pads.extend(pads);
    }
    arena
}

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

fn facing_middle(feet: Vec3i) -> Spawn {
    Spawn {
        feet,
        yaw: yaw_from_vector(-feet.x, -feet.z).unwrap(),
    }
}

impl Hall {
    /// The hall with its machinery, and what stands on its floor: starts, bot lanes and
    /// supplies (energy, ammunition, fuel). Its slopes' ends are lanes too.
    fn arena(
        &self,
        symmetry: Symmetry,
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
            .chain(self.ramps.iter().map(|&(c, h, rises)| Piece::Ramp {
                center: point(c),
                half: point(h),
                rises,
            }))
            .collect();
        let mut spawns = Vec::new();
        let mut waypoints = Vec::new();
        let mut stations = Vec::new();
        for &(x, z) in starts {
            let feet = Vec3i::new(x, 0, z);
            spawns.extend(symmetry.twin(feet).map(facing_middle));
            spawns.push(facing_middle(feet));
        }
        for &(x, z) in lanes {
            waypoints.extend(symmetry.both(Vec3i::new(x, 0, z)));
        }
        for &([x, y, z], half, rises) in self.ramps {
            let [dx, dz] = rises.direction();
            let run = half[0] * dx.abs() + half[2] * dz.abs();
            waypoints.extend([
                Vec3i::new(x - dx * (run + 100), 0, z - dz * (run + 100)),
                Vec3i::new(x + dx * run, y + half[1], z + dz * run),
            ]);
        }
        for (resource, (x, z)) in [Resource::Energy, Resource::Ammo, Resource::Fuel]
            .into_iter()
            .zip(supplies)
        {
            stations.extend(
                symmetry
                    .both(Vec3i::new(x, 0, z))
                    .map(|center| Station { resource, center }),
            );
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
            module_pads: Vec::new(),
        }
    }

    /// A mirrored hall with a bridge across its middle, between the landings of its two ramps.
    fn match_floor(
        &self,
        starts: &[(i32, i32)],
        lanes: &[(i32, i32)],
        supplies: [(i32, i32); 3],
    ) -> Arena {
        let mut arena = self.arena(Symmetry::Mirrored, starts, lanes, supplies);
        let last = arena.waypoints.len() - 2 * self.ramps.len();
        for (index, &([x, _, _], [_, rise, _], _)) in self.ramps.iter().enumerate() {
            // The western landing and the recessed eastern arcade open onto
            // different angles. A pair of upper starts brings the deck into small matches.
            let start_z = if x < 0 || !self.lifts.is_empty() {
                525
            } else {
                0
            };
            arena.spawns.insert(
                1,
                Spawn {
                    feet: Vec3i::new(x, rise * 2, start_z),
                    yaw: yaw_from_vector(-x, 400 - start_z).unwrap(),
                },
            );
            // Each landing follows its ramp's two ends.
            let landing = Vec3i::new(x, rise * 2, 400);
            arena.waypoints.insert(last + 3 * index + 2, landing);
        }
        arena.waypoints.push(Vec3i::new(0, 300, 400));
        arena.module_pads = vec![
            ModulePad {
                center: Vec3i::new(0, 300, 400),
                module: ArenaModule::RailCapacitor,
            },
            ModulePad {
                center: Vec3i::new(0, 0, 1100),
                module: ArenaModule::Thrusters,
            },
        ];
        arena
    }
}
