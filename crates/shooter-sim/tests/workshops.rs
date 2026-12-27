//! Exercise the actual match geometry, including the hall exports, after the
//! destructible cover has gone. A workshop is shelter, never immunity.
#![allow(clippy::cast_precision_loss, clippy::disallowed_methods)]

mod playtest;
use playtest::{Drive, drive_route};
use shooter_sim::{
    Arena, MapId,
    arena_kit::Turn,
    physics::Vec3i,
    player::{EYE_HEIGHT_UNITS, GRAVITY},
    scenery::{PlaceableState, Scenery},
};

// Map dimensions in metres and the number of sheltered rooms.
const MAPS: [(MapId, (i32, i32), usize); 8] = [
    (MapId::ProvingCell, (64, 64), 8),
    (MapId::AssemblyWorks, (88, 88), 8),
    (MapId::Drydock, (112, 112), 12),
    (MapId::Split, (40, 88), 4),
    (MapId::Cargo, (44, 88), 4),
    (MapId::Helix, (32, 72), 4),
    (MapId::Terminal, (40, 80), 4),
    (MapId::Foundry, (40, 80), 4),
];

/// The sheltered spot, and the direction back out to the fight.
fn rooms(arena: &Arena) -> impl Iterator<Item = (Vec3i, Turn)> + '_ {
    arena.repair_anchors.iter().filter_map(|&p| {
        Turn::ALL.into_iter().find_map(|turn| {
            let [x, z] = turn.apply([0, -arena.half_size + 660]);
            ((x != 0 && x == p.x) || (z != 0 && z == p.z)).then_some((p, turn))
        })
    })
}

fn route(at: Vec3i, turn: Turn, side: i32) -> [Vec3i; 4] {
    [(570 * side, 440), (570 * side, -440), (0, -440), (0, 0)].map(|offset| {
        let [x, z] = turn.apply(offset.into());
        Vec3i::new(at.x + x, 0, at.z + z)
    })
}

/// Link the approaches to the patrol network without routing patrols into a room.
/// A wall can make one approach reachable only via a neighbouring entrance.
#[test]
fn the_fighting_floor_connects_to_every_entrance() {
    for (map, _, _) in MAPS {
        let arena = map.arena();
        let mut reached: Vec<_> = arena
            .bot_points()
            .into_iter()
            .filter(|p| p.y == 0)
            .collect();
        let mut doors: Vec<_> = rooms(&arena)
            .flat_map(|(at, turn)| [-1, 1].map(|side| route(at, turn, side)[0]))
            .collect();
        while !doors.is_empty() {
            let before = doors.len();
            doors.retain(|&door| {
                if reached
                    .iter()
                    .any(|&p| arena.clear_walk(p, door) && arena.clear_walk(door, p))
                {
                    reached.push(door);
                    false
                } else {
                    true
                }
            });
            assert!(
                doors.len() < before,
                "{map}: unreachable approaches {doors:?}"
            );
        }
    }
}

#[test]
fn both_entrances_lead_around_cover_and_the_roof_blocks_fire_from_above() {
    for (map, size, count) in MAPS {
        let mut arena = map.arena();
        assert_eq!(map.dimensions(), size, "{map}");
        assert_eq!(rooms(&arena).count(), count, "{map}");
        let mut scenery = Scenery::of(&arena);
        assert!(scenery.last_body() < shooter_sim::machinery::FIRST_LIFT_BODY);
        for (at, turn) in rooms(&arena) {
            for side in [-1, 1] {
                let path = route(at, turn, side);
                for [a, b] in path.array_windows() {
                    assert!(
                        arena.clear_walk(*a, *b) && arena.clear_walk(*b, *a),
                        "{map}: {a:?} to {b:?}"
                    );
                }
            }
        }
        let broken: Vec<_> = scenery
            .placeables()
            .iter()
            .filter(|p| p.damageable())
            .map(|p| PlaceableState {
                id: p.id,
                health: 0,
            })
            .collect();
        assert!(broken.len() >= 2 * count, "{map}: workshop crates missing");
        scenery.adopt(&broken).unwrap();
        scenery.settle(&mut arena);
        let world = arena.build_world(GRAVITY).unwrap();
        for (at, turn) in rooms(&arena) {
            let eye = [at.x, EYE_HEIGHT_UNITS, at.z].map(|v| v as f32);
            assert!(
                world.cast_ray(eye, [0., 500., 0.], |_| true).is_some(),
                "{map}: no roof at {at:?}"
            );
            let visible = |p: Vec3i| {
                let ray = [p.x - at.x, p.y, p.z - at.z].map(|v| v as f32);
                world.cast_ray(eye, ray, |_| true).is_none()
            };
            for p in arena
                .bot_points()
                .into_iter()
                .chain(arena.stations.iter().map(|s| s.center))
            {
                assert!(!visible(p), "{map}: exposed at {at:?} from {p:?}");
            }
            for side in [-1, 1] {
                let [door, _, inside, _] = route(at, turn, side);
                assert!(!visible(door), "{map}: exposed through {door:?}");
                assert!(visible(inside), "{map}: cannot be challenged inside {at:?}");
            }
        }
    }
}

#[test]
fn vehicles_can_drive_in_and_leave_by_the_other_door() {
    for (map, _, _) in MAPS {
        let arena = map.arena();
        let (at, turn) = rooms(&arena).next().unwrap();
        for (drive, side) in [(Drive::Tracks, -1), (Drive::Wheels, 1)] {
            let [start, a, b, _] = route(at, turn, side);
            let [exit, c, _, _] = route(at, turn, -side);
            let (feet, _) = drive_route(
                arena.clone(),
                drive.build(0).unwrap(),
                start,
                &[a, b, at, b, c, exit],
                30,
            );
            let distance = (feet[0] - exit.x as f32).hypot(feet[2] - exit.z as f32);
            assert!(
                distance < 150.,
                "{map} {drive:?}: {feet:?} short of {exit:?}"
            );
        }
    }
}
