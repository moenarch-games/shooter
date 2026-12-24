mod playtest;
use playtest::{Drive, playtest, report};
use shooter_sim::MapId;
fn zone<const HALF: i32>([x, y, z]: [f32; 3]) -> &'static str {
    if y > 200.0 {
        "upper"
    } else if z.abs() > 2600.0 {
        "spawn"
    } else if z.abs() > 1050.0 {
        "court"
    } else if x.abs() > f32::from(i16::try_from(HALF).unwrap()) {
        "flank"
    } else {
        "underpass"
    }
}
#[test]
#[ignore = "seeded bot playtests, run in release"]
fn balance() {
    for map in [MapId::Split, MapId::Cargo] {
        for (seed, drive, slots) in [
            (31, Drive::Legs, 6),
            (71, Drive::Mixed, 6),
            (15, Drive::Legs, 4),
            (92, Drive::Mixed, 8),
        ] {
            let zone = if map == MapId::Split {
                zone::<1400>
            } else {
                zone::<1600>
            };
            let run = playtest(map, zone, slots, drive, seed, 60);
            report(&format!("{map} {drive:?} {slots}"), &run);
            assert!(run.shots > 0 && run.kills > 0);
            assert_eq!(run.stranded(), 0, "{map} {drive:?} {slots}");
        }
    }
}

#[test]
#[ignore = "seeded control-point matches, run in release"]
fn control() {
    use shooter_sim::{Mode, Rules, Session, control::Holder};
    for map in [
        MapId::Split,
        MapId::Cargo,
        MapId::Helix,
        MapId::Terminal,
        MapId::Foundry,
        MapId::Reactor,
    ] {
        let mut ticks = [0_u32; 4];
        for seed in [31, 71, 101] {
            let mut session = Session::on_map(
                map,
                Rules {
                    slots: 6,
                    handling: playtest::handling(),
                    ..Rules::deathmatch(seed).in_mode(Mode::ControlPoint)
                },
            )
            .unwrap();
            for _ in 0..60 * playtest::HZ {
                session.step().unwrap();
                ticks[match session.control.unwrap().holder {
                    Holder::Empty => 0,
                    Holder::Team(t) => 1 + usize::from(t),
                    Holder::Contested => 3,
                }] += 1;
            }
        }
        println!("{map} control ticks [empty,blue,red,contested] {ticks:?}");
        assert!(ticks[1..].iter().all(|n| *n > 0));
    }
}

#[test]
fn both_approaches_reach_the_bridge() {
    use shooter_sim::physics::Vec3i;
    for map in [MapId::Split, MapId::Cargo] {
        let ramp = map.dimensions().0 * 50 - 700;
        for sign in [-1, 1] {
            let at = |x, y, z| Vec3i::new(x * sign, y, z * sign);
            let route = [
                at(ramp, 300, 800),
                at(200, 300, 800),
                at(0, 300, 650),
                at(0, 300, 0),
            ];
            let (feet, _) = playtest::drive_route(
                map.arena(),
                Drive::Tracks.build(0).unwrap(),
                at(ramp, 0, -800),
                &route,
                35,
            );
            assert!(
                feet[1] > 270. && feet[0].abs() < 150. && feet[2].abs() < 150.,
                "{map} {sign}: {feet:?}"
            );
        }
    }
}

#[test]
fn end_courts_have_drivable_returns_to_the_upper_crossing() {
    use shooter_sim::physics::Vec3i;
    for map in [MapId::Split, MapId::Cargo] {
        for end in [-1, 1] {
            for side in [-1, 1] {
                let at = |x, y, z| Vec3i::new(x * side, y, z * end);
                let arena = map.arena();
                let from = at(600, 0, 950);
                let route = [at(600, 300, 2310), at(900, 300, 2400), at(900, 300, 800)];
                let (feet, _) =
                    playtest::drive_route(arena, Drive::Tracks.build(0).unwrap(), from, &route, 40);
                assert!(
                    feet[1] > 270.
                        && (feet[2].abs() - 800.).abs() < 150.
                        && (feet[0].abs() - 900.).abs() < 150.,
                    "{map} {side}/{end}: {feet:?}"
                );
            }
        }
    }
}

#[test]
fn hall_tracks_cross_from_either_ramp() {
    use shooter_sim::physics::Vec3i;
    for map in [MapId::Helix, MapId::Terminal, MapId::Foundry] {
        for side in [-1, 1] {
            let x = side * (map.dimensions().0 * 50 - 400);
            let route = [Vec3i::new(x, 300, 400), Vec3i::new(0, 300, 400)];
            let (feet, _) = playtest::drive_route(
                map.arena(),
                Drive::Tracks.build(0).unwrap(),
                Vec3i::new(x, 0, 2000),
                &route,
                35,
            );
            assert!(
                feet[1] > 270. && feet[0].abs() < 150. && (feet[2] - 400.).abs() < 150.,
                "{map} {side}: {feet:?}"
            );
        }
    }
}

#[test]
#[ignore = "seeded hall traversal, run in release"]
fn hall_bots_leave_starts_and_engage() {
    for map in [
        MapId::Helix,
        MapId::Terminal,
        MapId::Foundry,
        MapId::Reactor,
    ] {
        for drive in [Drive::Legs, Drive::Mixed] {
            let run = playtest(map, zone::<1200>, map.capacity().max, drive, 71, 45);
            report(&format!("{map} {drive:?}"), &run);
            assert!(run.shots > 0 && run.kills > 0);
            assert_eq!(run.stranded(), 0, "{map} {drive:?}");
        }
    }
}
