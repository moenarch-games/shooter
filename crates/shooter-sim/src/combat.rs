//! Convert a generated gallery into a match. The game owns slot spacing and respawn cover.
use crate::{
    Arena, Spawn,
    arena_kit::{self, Module, Placement, Turn},
    physics::Vec3i,
    pickups::{ArenaModule, ModulePad},
    resupply::{Resource, Station},
    trig::yaw_from_vector,
};
type Point = [i32; 3];
struct Plan {
    width: i32,
    depth: i32,
    starts: [[Point; 2]; 2],
    parts: &'static [(&'static str, Point, u16)],
    points: &'static [Point],
    stations: &'static [(&'static str, Point)],
    pads: &'static [(&'static str, Point)],
}
include!(concat!(env!("OUT_DIR"), "/arenas.rs"));

fn point([x, y, z]: Point) -> Vec3i {
    Vec3i::new(x, y, z)
}
pub(crate) fn split() -> Arena {
    SPLIT.arena()
}
pub(crate) fn cargo() -> Arena {
    CARGO.arena()
}
pub(crate) const fn width(split: bool) -> i32 {
    if split { SPLIT.width } else { CARGO.width }
}

impl Plan {
    fn arena(&self) -> Arena {
        let mut placements: Vec<_> = self
            .parts
            .iter()
            .map(|&(key, at, yaw)| {
                let placement = Placement::new(
                    Module::ALL
                        .into_iter()
                        .find(|m| m.key() == key)
                        .expect("unknown arena module"),
                    at,
                    Turn::ALL
                        .into_iter()
                        .find(|t| t.degrees() == yaw)
                        .expect("invalid kit yaw"),
                );
                // Keep placement IDs stable. Scenery checks which candidates support other parts.
                if crate::scenery::max_health(placement.module).is_some() {
                    placement.destructible()
                } else {
                    placement
                }
            })
            .collect();
        let mut spawns = Vec::new();
        let mut waypoints: Vec<_> = self.points.iter().copied().map(point).collect();
        // Spread starts between shielded end courts, service bays and the gallery.
        // Point-symmetric pairs alternate slots for control-point teams.
        let half = (self.width - 12) * 50;
        let end = self.starts[1][0][2];
        for (x, z) in [
            (150, end),
            (half + 300, end - 400),
            (-700, 600),
            (-150, end),
            (-half - 300, end - 400),
            (700, 600),
        ] {
            for s in [-1, 1] {
                spawns.push(Spawn {
                    feet: Vec3i::new(x * s, 0, z * s),
                    // Aim through the nearest opening instead of into the shield.
                    yaw: yaw_from_vector(
                        x.signum() * s * 300,
                        if z == end {
                            -s * 150
                        } else if z == 600 {
                            0
                        } else {
                            s * 140
                        },
                    )
                    .unwrap(),
                });
            }
        }
        for s in [-1, 1] {
            placements.push(Placement::new(Module::Wall, [0, 0, s * end], Turn::Quarter));
            for d in [-1, 1] {
                let mut wall = |x, z, turn| {
                    placements.push(Placement::new(Module::Wall, [d * x, 0, s * z], turn))
                };
                wall(half - 30, end - 400, Turn::Quarter);
                wall(half + 300, end - 750, Turn::None);
                wall(half + 500, end - 750, Turn::None);
                wall(500, 600, Turn::Quarter);
                wall(500, 400, Turn::None);
                wall(half - 30, end - 600, Turn::Quarter);
                wall(700, 400, Turn::None);
                for (x, z) in [
                    (450, end - 155),
                    (half + 475, end - 200),
                    (half + 475, end - 560),
                    (half - 200, end - 300),
                    (700, 850),
                    (960, 600),
                    (700, 0),
                ] {
                    waypoints.push(Vec3i::new(d * x, 0, s * z));
                }
            }
        }
        let spawn = spawns.remove(0);
        Arena {
            half_size: self.depth * 50,
            pieces: arena_kit::pieces(&placements),
            placements,
            spawn: spawn.feet,
            spawn_yaw: spawn.yaw,
            spawns,
            waypoints,
            pads: Vec::new(),
            posts: Vec::new(),
            repair_anchors: Vec::new(),
            module_pads: self
                .pads
                .iter()
                .map(|&(key, at)| ModulePad {
                    center: point(at),
                    module: ArenaModule::ALL
                        .into_iter()
                        .find(|m| m.key() == key)
                        .expect("unknown pickup"),
                })
                .collect(),
            stations: self
                .stations
                .iter()
                .map(|&(key, at)| Station {
                    center: point(at),
                    resource: Resource::ALL
                        .into_iter()
                        .find(|r| r.key() == key)
                        .expect("unknown resource"),
                })
                .collect(),
        }
    }
}
