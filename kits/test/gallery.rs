//! Built and run by check-gallery.sh.
use serde_json::Value;
use shooter_sim::{
    Arena,
    arena_kit::{self, Module, Placement, Turn},
    physics::Vec3i,
};
fn xyz(v: &Value) -> [i32; 3] {
    serde_json::from_value(v.clone()).unwrap()
}
type Point = [i32; 3];
fn point(v: &Value) -> Vec3i {
    let [x, y, z] = xyz(v);
    Vec3i::new(x, y, z)
}

fn depth_cm(doc: &Value) -> i32 {
    if doc["schema"] == 2 {
        return 4000;
    }
    let depth = doc["depth"].as_i64().unwrap();
    assert!((56..=80).contains(&depth) && depth % 4 == 0);
    depth as i32 * 100
}

fn equip(arena: &mut Arena, doc: &Value) {
    use shooter_sim::{
        pickups::{ArenaModule, ModulePad},
        resupply::{Resource, Station},
    };
    arena.half_size = depth_cm(doc) / 2;
    arena.module_pads = doc["modulePads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let module = ArenaModule::ALL
                .into_iter()
                .find(|m| p["key"] == m.key())
                .unwrap();
            ModulePad::of(point(&p["at"]), module)
        })
        .collect();
    arena.stations = doc["stations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let resource = Resource::ALL
                .into_iter()
                .find(|r| p["key"] == r.key())
                .unwrap();
            let key = format!("arena.{}", resource.key().replace('.', "-"));
            let center = point(&p["at"]);
            assert!(
                doc["placements"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|m| m["module"] == key
                        && m["at"] == p["at"]
                        && m["yaw"] == if center.z > 0 { 180 } else { 0 }),
                "missing or reversed station"
            );
            Station { resource, center }
        })
        .collect();
    assert_eq!(arena.module_pads.len(), 3);
    assert_eq!(arena.stations.len(), 6);
    for resource in Resource::ALL {
        let twins: Vec<_> = arena
            .stations
            .iter()
            .filter(|s| s.resource == resource)
            .map(|s| s.center)
            .collect();
        assert_eq!(twins.len(), 2);
        let [a, b] = [twins[0], twins[1]];
        assert!(a.z != 0 && a.x == -b.x && a.z == -b.z && a.y == 0 && b.y == 0);
    }
    let flank = doc["width"].as_i64().unwrap() as i32 * 50 + 500;
    for (x, y, module) in [
        (0, 300, ArenaModule::RailCapacitor),
        (-flank, 0, ArenaModule::Thrusters),
        (flank, 0, ArenaModule::Thrusters),
    ] {
        assert!(
            arena
                .module_pads
                .contains(&ModulePad::of(Vec3i::new(x, y, 0), module)),
            "missing contested pickup"
        );
    }
}

fn check_refills(arena: &Arena, doc: &Value) {
    use shooter_sim::{
        Intent,
        resupply::{AMMO_INTERVAL_TICKS, Resource},
    };
    for (i, station) in arena.stations.iter().enumerate() {
        let service = xyz(&doc["stations"][i]["service"]);
        let [x, _, z] = service;
        let mut session = play_route(arena, &[[x, 0, 1200 * z.signum()], service]);
        let robot = &mut session.fighters[0];
        match station.resource {
            Resource::Energy => robot.energy = 0,
            Resource::Ammo => robot.ammo = Default::default(),
            Resource::Fuel => robot.fuel = 0,
        }
        for _ in 0..AMMO_INTERVAL_TICKS {
            session.tick(Intent::IDLE).unwrap();
        }
        let fighter = &session.fighters[0];
        assert_eq!(fighter.resupply.unwrap().station as usize, i);
        assert!(
            match station.resource {
                Resource::Energy => fighter.energy > 0,
                Resource::Ammo => fighter.ammo.iter().any(|&count| count > 0),
                Resource::Fuel => fighter.fuel > 0,
            },
            "no refill at {station:?}"
        );
    }
}

fn visible(world: &shooter_sim::physics::World, from: Point, to: Point) -> bool {
    let mut origin = from.map(|n| n as f32);
    origin[1] += 165.;
    let delta = std::array::from_fn(|i| (to[i] - from[i]) as f32);
    world.cast_ray(origin, delta, |_| true).is_none()
}

fn check_combat(doc: &Value, world: &shooter_sim::physics::World) {
    use std::collections::{BTreeMap, BTreeSet};
    let teams: [[Point; 2]; 2] = serde_json::from_value(doc["spawns"].clone()).unwrap();
    let objective = xyz(&doc["objective"]);
    assert_eq!(objective, [0, 0, 0]);
    let mut graph = BTreeMap::<Point, BTreeSet<Point>>::new();
    for route in doc["routes"].as_array().unwrap() {
        for edge in route.as_array().unwrap().windows(2) {
            let (a, b) = (xyz(&edge[0]), xyz(&edge[1]));
            graph.entry(a).or_default().insert(b);
            graph.entry(b).or_default().insert(a);
        }
    }
    let reachable = |start, avoid| {
        let mut todo = vec![start];
        let mut seen = BTreeSet::new();
        while let Some(p) = todo.pop() {
            if Some(p) != avoid && seen.insert(p) {
                todo.extend(graph[&p].iter().copied());
            }
        }
        seen
    };
    assert_eq!(
        reachable(objective, None).len(),
        graph.len(),
        "disconnected route"
    );
    if doc["schema"] == 3 {
        for p in doc["modulePads"].as_array().unwrap() {
            assert!(graph.contains_key(&xyz(&p["at"])));
        }
        for p in doc["stations"].as_array().unwrap() {
            assert!(graph.contains_key(&xyz(&p["service"])));
        }
    }
    assert!(graph.keys().any(|p| p[1] == 300));
    assert_eq!(teams.iter().flatten().collect::<BTreeSet<_>>().len(), 4);
    for (i, team) in teams.iter().enumerate() {
        for (j, &spawn) in team.iter().enumerate() {
            assert!(
                reachable(spawn, Some(team[1 - j])).contains(&objective),
                "single exit"
            );
            for &target in teams[1 - i]
                .iter()
                .chain([&objective, &[0, 300, 800], &[0, 300, -800]])
            {
                assert!(
                    !visible(world, spawn, target),
                    "exposed spawn {spawn:?} to {target:?}"
                );
            }
        }
    }
    let lines = doc["sightlines"].as_array().unwrap();
    assert_eq!(lines.len(), 4);
    for line in lines {
        assert_eq!(
            visible(world, xyz(&line[0]), xyz(&line[1])),
            line[2].as_bool().unwrap(),
            "sightline {line}"
        );
    }
    let tiles: Vec<_> = doc["placements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["module"] == "arena.floor")
        .map(|p| xyz(&p["at"]))
        .collect();
    let edge = doc["width"].as_i64().unwrap() as i32 * 50 + 600;
    let end = depth_cm(doc) / 2;
    let expected: BTreeSet<_> = ((100 - edge)..edge)
        .step_by(200)
        .flat_map(|x| (100 - end..end).step_by(200).map(move |z| [x, 0, z]))
        .collect();
    assert_eq!(tiles.len(), expected.len(), "floor tile count");
    assert!(
        tiles.into_iter().collect::<BTreeSet<_>>() == expected,
        "floor coverage"
    );
}

// Exercise the actual default fighter, including acceleration, turning and settling.
// Each run starts once and carries its velocity through all the waypoints.
fn play_route(arena: &Arena, points: &[Point]) -> shooter_sim::Session {
    use shooter_sim::{
        Session,
        player::PLAYER_HALF_EXTENTS,
        tour::{EAST, NORTH, SOUTH, WEST, run_legs, stand, walk},
    };
    let mut map = arena.clone();
    let [x, y, z] = points[0];
    map.spawn = Vec3i::new(x, y, z);
    map.pads.clear();
    map.posts.clear();
    map.spawns.clear();

    map.waypoints.clear();
    let mut session = Session::new(map).unwrap();
    let mut sample = run_legs(&mut session, &[stand("settle", 15)])
        .unwrap()
        .pop()
        .unwrap();
    for pair in points.windows(2) {
        let [x, y, z] = pair[1];
        let (axis, yaw, sign) = if x > pair[0][0] {
            (0, EAST, 1.)
        } else if x < pair[0][0] {
            (0, WEST, -1.)
        } else if z > pair[0][2] {
            (2, SOUTH, 1.)
        } else {
            (2, NORTH, -1.)
        };
        for _ in 0..400 {
            if (pair[1][axis] as f32 - sample.center[axis]) * sign < 15. {
                break;
            }
            sample = run_legs(&mut session, &[walk("move", yaw, 1)])
                .unwrap()
                .pop()
                .unwrap();
        }
        sample = run_legs(&mut session, &[stand("settle", 16)])
            .unwrap()
            .pop()
            .unwrap();
        let [a, b, c] = sample.center;
        assert!(
            sample.grounded
                && (b - (y + PLAYER_HALF_EXTENTS.y) as f32).abs() < 6.
                && (a - x as f32).hypot(c - z as f32) < 55.,
            "failed to reach {:?} at {:?}",
            pair[1],
            sample
        );
    }
    session
}

fn play_combat(arena: &Arena, doc: &Value) {
    let half = doc["width"].as_i64().unwrap() as i32 * 50;
    let ramp = half - 100;
    let mut flanks = 0;
    for route in doc["routes"].as_array().unwrap() {
        let path: Vec<_> = route.as_array().unwrap().iter().map(xyz).collect();
        if path
            .first()
            .is_some_and(|p| p[0].abs() == half + 300 && p[2] == -800)
            && path.last().is_some_and(|p| p[2] == 800)
        {
            let run = play_route(arena, &path);
            if doc["schema"] == 3 && path.iter().any(|p| p[0].abs() == half + 500) {
                assert_eq!(
                    run.fighters[0].carried.unwrap().module,
                    shooter_sim::pickups::ArenaModule::Thrusters
                );
            }
            flanks += 1;
        }
    }
    assert_eq!(
        flanks,
        match doc["layout"].as_str() {
            Some("split") => 4,
            Some("cargo") => 2,
            _ => panic!("unknown layout"),
        }
    );
    let spawn = depth_cm(doc) / 2 - 200;
    for s in [-1, 1] {
        for exit in [-100, 100] {
            play_route(
                arena,
                &[
                    [exit, 0, spawn * s],
                    [exit * 5, 0, spawn * s],
                    [exit * 5, 0, 1200 * s],
                    [0, 0, 1200 * s],
                    [0, 0, 0],
                ],
            );
        }
        let run = play_route(
            arena,
            &[
                [-s * ramp, 0, s * 800],
                [-s * ramp, 300, -s * 800],
                [0, 300, -s * 800],
                [0, 300, s * 800],
            ],
        );
        if doc["schema"] == 3 {
            assert_eq!(
                run.fighters[0].carried.unwrap().module,
                shooter_sim::pickups::ArenaModule::RailCapacitor
            );
        }
    }
}

fn main() {
    for path in std::env::args().skip(1) {
        let doc: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(doc["units"], "cm");
        assert_eq!(doc["up"], "Y");
        let mut arena = Arena::greybox();
        arena.placements = doc["placements"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                let module = Module::ALL
                    .into_iter()
                    .find(|m| p["module"] == m.key())
                    .unwrap();
                let turn = Turn::ALL
                    .into_iter()
                    .find(|t| p["yaw"] == t.degrees())
                    .unwrap();
                Placement::new(module, xyz(&p["at"]), turn)
            })
            .collect();
        arena.module_pads.clear();
        if doc["schema"] == 3 {
            equip(&mut arena, &doc);
        }
        arena.pieces = arena_kit::pieces(&arena.placements);
        let world = arena.build_world(Vec3i::new(0, 0, 0)).unwrap();
        let mut samples = 0;
        let routes = doc["routes"].as_array().unwrap();
        match doc["schema"].as_u64() {
            Some(1) => assert_eq!(routes.len(), 4),
            Some(2 | 3) => {
                check_combat(&doc, &world);
                play_combat(&arena, &doc);
                check_refills(&arena, &doc);
            }
            _ => panic!("unknown plan version"),
        }
        for route in routes {
            let points: Vec<_> = route
                .as_array()
                .unwrap()
                .iter()
                .map(|v| {
                    let [x, y, z] = xyz(v);
                    Vec3i::new(x, y, z)
                })
                .collect();
            assert!(points.len() >= 2);
            for pair in points.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                assert!(
                    arena.clear_walk(a, b) && arena.clear_walk(b, a),
                    "blocked {a:?} to {b:?}"
                );
                // clear_walk checks obstructions only. Also check for a missing deck or reversed ramp.
                let steps = ((a.x - b.x).abs().max((a.z - b.z).abs()) / 10).max(1);
                for i in 0..=steps {
                    let at = |s: i32, e: i32| s as f32 + (e - s) as f32 * i as f32 / steps as f32;
                    let origin = [at(a.x, b.x), at(a.y, b.y) + 20., at(a.z, b.z)];
                    let hit = world
                        .cast_ray(origin, [0., -40., 0.], |_| true)
                        .expect("unsupported route");
                    assert!(
                        (hit.fraction - 0.5).abs() < 0.03,
                        "wrong elevation at {origin:?}"
                    );
                    samples += 1;
                }
            }
        }
        println!(
            "{path}: {} placements, {} collision pieces, {samples} support probes",
            arena.placements.len(),
            arena.pieces.len()
        );
    }
}
