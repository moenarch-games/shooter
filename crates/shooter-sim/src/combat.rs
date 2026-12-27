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
            (-700, 600),
            (0, 2430),
            (150, end),
            (-150, end),
            (-half - 300, end - 400),
            (half + 300, end - 400),
        ] {
            for s in [-1, 1] {
                if x == 0 {
                    spawns.push(Spawn {
                        feet: Vec3i::new(0, 300, z * s),
                        yaw: yaw_from_vector(300 * s, -100 * s).unwrap(),
                    });
                    continue;
                }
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
        let half = self.depth * 50 + 1_200;
        connect_end_courts(&mut placements, &mut waypoints, half / 50);
        extend_floor(&mut placements, self.width * 50, self.depth * 50, half);
        // Stagger cover across the open space behind each gallery.
        let rooms = crate::rooms::Workshops::ends(self.width, half)
            .screens(&[(-900, -2_870, Turn::None), (1_040, -3_000, Turn::Half)]);
        placements.extend(rooms.parts);
        let spawn = spawns.remove(0);
        Arena {
            half_size: half,
            pieces: arena_kit::pieces(&placements),
            placements,
            spawn: spawn.feet,
            spawn_yaw: spawn.yaw,
            spawns,
            waypoints,
            pads: Vec::new(),
            posts: Vec::new(),
            repair_anchors: rooms.anchors,
            machinery: crate::machinery::Machinery::default(),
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
/// Join each end court to the gallery. The two outer walks sit above clear floor,
/// leaving an underpass between the spawn court and the refill stations.
fn connect_end_courts(placements: &mut Vec<Placement>, points: &mut Vec<Vec3i>, depth: i32) {
    // Shift the approach inside the ramp kerb so bots keep a clear lane to ammo.
    for p in points.iter_mut() {
        if p.x.abs() == 500 && p.z.abs() == 1200 {
            p.x = p.x.signum() * 400;
        }
    }
    // Open the existing guard rail only where a new walk continues it.
    placements
        .retain(|p| !(p.module == Module::Railing && p.at.z.abs() == 995 && p.at.x.abs() == 900));
    for end in [-1, 1] {
        let rise = if end > 0 { Turn::Half } else { Turn::None };
        for x in (-900..=900).step_by(200) {
            placements.push(Placement::new(
                Module::Walkway,
                [x, 260, end * 2400],
                Turn::None,
            ));
            placements.push(Placement::new(
                Module::Railing,
                [x, 300, end * 2595],
                Turn::None,
            ));
        }
        for side in [-1, 1] {
            let mut add = |module, x, y, z, turn| {
                placements.push(Placement::new(module, [side * x, y, end * z], turn))
            };
            add(Module::RampTall, 600, 0, 1600, rise);
            for z in [1200, 1600, 2000] {
                add(Module::Walkway, 900, 260, z, Turn::None);
            }
            for z in (1100..2600).step_by(200) {
                add(Module::Railing, 995, 300, z, Turn::Quarter);
            }
            for z in [1100, 1300, 1500, 1700, 1900, 2100] {
                add(Module::Railing, 805, 300, z, Turn::Quarter);
            }
            add(Module::Wall, 100, 300, 2230, Turn::None);
            add(Module::WallHalf, 185, 300, 2510, Turn::Quarter);
            points.push(Vec3i::new(side * 345, 300, end * 2380));
            add(Module::Railing, 300, 300, 2205, Turn::None);
            // Number the gallery and repeat the sector colour along the oncoming wall.
            let sector = if end < 0 {
                Module::SignSectorA
            } else {
                Module::SignSectorD
            };
            if side == 1 {
                add(
                    sector,
                    0,
                    415,
                    2197,
                    if end > 0 { Turn::Half } else { Turn::None },
                );
            }
            add(
                Module::Banner,
                900,
                90,
                depth * 50 - 4,
                if end > 0 { Turn::Half } else { Turn::None },
            );
            add(Module::Support, 900, 0, 2300, Turn::None);
            add(Module::Support, 900, 0, 1500, Turn::None);
            add(Module::Support, 300, 0, 2300, Turn::None);
            for (x, y, z) in [
                (600, 0, 950),
                (600, 300, 2400),
                (900, 300, 2400),
                (900, 300, 800),
            ] {
                points.push(Vec3i::new(side * x, y, end * z));
            }
        }
    }
}

/// Move the end walls and lay the extra rows of the gallery's authored floor.
/// Raise the perimeter above the new roofs.
fn extend_floor(parts: &mut Vec<Placement>, width: i32, old: i32, half: i32) {
    for p in &mut *parts {
        if matches!(p.module, Module::WallTall | Module::WallCornerTall) && p.at.z.abs() == old + 30
        {
            p.at.z = p.at.z.signum() * (half + 30);
        }
    }
    for end in [-1, 1] {
        for z in (old + 100..half).step_by(200) {
            for x in (-width + 100..width).step_by(200) {
                parts.push(Placement::new(Module::Floor, [x, 0, end * z], Turn::None));
            }
            for side in [-1, 1] {
                parts.push(Placement::new(
                    Module::WallTall,
                    [side * (width + 30), 0, end * z],
                    Turn::Quarter,
                ));
            }
        }
    }
    for i in 0..parts.len() {
        let p = parts[i];
        let upper = match p.module {
            Module::WallTall => Module::WallTallUpper,
            Module::WallCornerTall => Module::WallCornerTallUpper,
            _ => continue,
        };
        parts.push(Placement::new(upper, [p.at.x, 500, p.at.z], p.turn));
    }
}
