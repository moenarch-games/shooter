//! Lifts and belts under real robots (`machinery`): every drive rides, a rider at the deck's edge
//! clears the storey above, belts deliver, and a client predicts a ride bit for bit.
mod playtest;

use playtest::Drive;
use shooter_sim::machinery::{Machinery, Stop};
use shooter_sim::physics::Vec3i;
use shooter_sim::robot::STANDARD;
use shooter_sim::session::LOCAL_PLAYER;
use shooter_sim::wire::{decode_snapshot, encode_snapshot};
use shooter_sim::{Arena, Assembly, Input, Intent, MapId, Rules, Session};

const DRIVES: [Drive; 4] = [Drive::Legs, Drive::Wheels, Drive::Steered, Drive::Tracks];

fn alone(arena: Arena, build: Assembly, feet: [f32; 3]) -> Session {
    let mut session = Session::new(arena).unwrap();
    assert!(session.configure(LOCAL_PLAYER, build));
    session.rebuild(0, build).unwrap();
    session.stand(0, feet).unwrap();
    session
}

/// The deck's top under the west lift, where it stands.
fn deck(session: &Session) -> f32 {
    let machinery = &session.arena.machinery;
    machinery.lifts[0].deck() as f32 + machinery.lifts[0].height(machinery.clock)
}

/// The Foundry with the west lift about to rise.
fn about_to_rise() -> Arena {
    let mut arena = MapId::Foundry.arena();
    arena.machinery.clock = arena.machinery.lifts[0].dwell - 30;
    arena
}

/// A whole round at rest on the deck: the feet stay on it, on every drive.
#[test]
fn every_drive_rides_the_lift_up_and_down() {
    for drive in DRIVES {
        let build = drive.build(0).unwrap_or(STANDARD);
        let mut session = alone(about_to_rise(), build, [-1600., 0., 0.]);
        for _ in 0..30 {
            session.tick(Intent::IDLE).unwrap();
        }
        let gap = session.local().feet()[1] - deck(&session);
        let round = session.arena.machinery.lifts[0].round();
        let mut highest = 0.0_f32;
        for tick in 0..round {
            session.tick(Intent::IDLE).unwrap();
            let feet = session.local().feet();
            highest = highest.max(feet[1]);
            assert!(
                (feet[1] - deck(&session) - gap).abs() < 1.0,
                "{drive:?} {tick}: feet {feet:?}, deck {}",
                deck(&session)
            );
            assert!(session.local().grounded(), "{drive:?} {tick} airborne");
            assert!(
                session.local().velocity()[1].abs() < 1.0,
                "{drive:?} {tick} falling"
            );
        }
        assert!(
            highest > 298. && session.local().feet()[1] < 5.,
            "{drive:?} {highest}"
        );
    }
}

/// The upper landing's underside is 2.56 m up. A robot half off the deck there is drawn in and
/// arrives. One leaning on the car from outside stays on the floor.
#[test]
fn riders_at_the_edge_clear_the_storey_above() {
    for drive in DRIVES {
        let build = drive.build(0).unwrap_or(STANDARD);
        for (z, rides) in [
            (-195., true),
            (0., true),
            (195., true),
            (215., false),
            (-215., false),
        ] {
            let mut session = alone(about_to_rise(), build, [-1600., 0., z]);
            while session.arena.machinery.lifts[0].stop(session.arena.machinery.clock)
                != Stop::Upper
            {
                session.tick(Intent::IDLE).unwrap();
            }
            let feet = session.local().feet();
            if rides {
                assert!((feet[1] - 300.).abs() < 5., "{drive:?} from {z}: {feet:?}");
            } else {
                assert!(
                    feet[1] < 5. && feet[2].abs() > 200.,
                    "{drive:?} from {z}: {feet:?}"
                );
            }
        }
    }
}

/// Up on the lift, along the roofs, over the line, down onto the belt and back to the middle.
/// With the machinery parked, the same drive never leaves the floor.
#[test]
fn the_lift_and_the_line_join_the_floors() {
    let route = [
        Vec3i::new(-1600, 300, -700),
        Vec3i::new(-1600, 300, -1600),
        Vec3i::new(-1430, 300, -1600),
        Vec3i::new(-700, 300, -1600),
        Vec3i::new(0, 300, -1600),
    ];
    let run = |arena: Arena, drive: Drive| {
        let mut session = alone(arena, drive.build(0).unwrap_or(STANDARD), [-1600., 0., 0.]);
        let mut next = 0;
        let mut highest = 0.0_f32;
        for _ in 0..40 * playtest::HZ {
            let feet = session.local().feet();
            highest = highest.max(feet[1]);
            let machinery = &session.arena.machinery;
            let riding = machinery.lifts.first().is_none_or(|lift| {
                next == 0 && feet[2] > -100. && lift.stop(machinery.clock) != Stop::Upper
            });
            let intent = if riding {
                Intent::IDLE
            } else {
                let to = route[next];
                let (dx, dz) = (to.x as f32 - feet[0], to.z as f32 - feet[2]);
                if libm::hypotf(dx, dz) < 60. {
                    next += 1;
                    if next == route.len() {
                        break;
                    }
                }
                toward(&session, dx, dz)
            };
            session.tick(intent).unwrap();
        }
        (session, highest)
    };
    for drive in DRIVES {
        let (mut session, _) = run(about_to_rise(), drive);
        let feet = session.local().feet();
        assert!(
            feet[1] > 290. && feet[0].abs() < 110. && (feet[2] + 1600.).abs() < 110.,
            "{drive:?} on the crossing: {feet:?}"
        );
        // Off its open side.
        for _ in 0..10 * playtest::HZ {
            if session.local().feet()[1] < 150. {
                break;
            }
            let intent = toward(&session, 0., 100.);
            session.tick(intent).unwrap();
        }
        for _ in 0..8 * playtest::HZ {
            session.tick(Intent::IDLE).unwrap();
        }
        let feet = session.local().feet();
        assert!(
            feet[1] < 20. && feet[2] > 100. && feet[2] < 500.,
            "{drive:?} delivered to {feet:?}"
        );
    }
    let mut parked = MapId::Foundry.arena();
    parked.machinery = Machinery::default();
    let (_, highest) = run(parked, Drive::Legs);
    assert!(highest < 60., "{highest}");
}

fn toward(session: &Session, dx: f32, dz: f32) -> Intent {
    let yaw = shooter_sim::trig::yaw_from_vector(dx as i32, dz as i32).unwrap_or(0);
    let (forward, strafe) = shooter_sim::bots::steer(session.local().heading(), yaw, 1);
    session.with_preset(
        0,
        Intent {
            forward,
            strafe,
            yaw,
            ..Intent::IDLE
        },
    )
}

/// A belt takes a robot at its own pace and leaves the robot's velocity alone.
#[test]
fn a_belt_carries_at_its_speed() {
    for drive in DRIVES {
        let build = drive.build(0).unwrap_or(STANDARD);
        let mut session = alone(MapId::Foundry.arena(), build, [-60., 100., -1200.]);
        for _ in 0..30 {
            session.tick(Intent::IDLE).unwrap();
        }
        let from = session.local().feet();
        for tick in 0..120 {
            session.tick(Intent::IDLE).unwrap();
            let [x, _, z] = session.local().velocity();
            assert!(libm::hypotf(x, z) < 30., "{drive:?} {tick}: {x} {z}");
        }
        let to = session.local().feet();
        assert!(
            (to[2] - from[2] - 600.).abs() < 30. && (to[1] - from[1]).abs() < 2.,
            "{drive:?} {from:?} to {to:?}"
        );
        // Still belts carry nobody.
        let mut arena = MapId::Foundry.arena();
        for belt in &mut arena.machinery.belts {
            belt.speed = [0, 0];
        }
        let mut session = alone(arena, build, [-60., 100., -1200.]);
        for _ in 0..150 {
            session.tick(Intent::IDLE).unwrap();
        }
        assert!((session.local().feet()[2] + 1200.).abs() < 30., "{drive:?}");
    }
}

/// The Reactor's walkway is low enough to step onto, takes a resting robot all the way round the
/// core from belt to belt, and never lets go of it on the way. Stopped, it takes nobody anywhere.
#[test]
fn the_walkway_circles_the_core() {
    let lap = |arena: Arena, drive: Drive| {
        let build = drive.build(0).unwrap_or(STANDARD);
        let mut session = alone(arena, build, [900., 0., 60.]);
        // From the court toward the core, up the kerb.
        for _ in 0..6 * playtest::HZ {
            let [x, y, z] = session.local().feet();
            if y > 25. && x < 450. {
                break;
            }
            session.tick(toward(&session, -100., 60. - z)).unwrap();
        }
        let feet = session.local().feet();
        assert!(feet[1] > 25., "{drive:?} stuck at the kerb: {feet:?}");
        let mut turned = 0.0_f32;
        let mut ticks = 0;
        let mut before = feet;
        while turned.abs() < core::f32::consts::TAU && ticks < 30 * playtest::HZ {
            session.tick(Intent::IDLE).unwrap();
            ticks += 1;
            let feet = session.local().feet();
            assert!(
                feet[1] > 25. && feet[0].abs().max(feet[2].abs()) < 520.,
                "{drive:?} dropped after {turned} at {feet:?}"
            );
            let cross = before[2] * feet[0] - before[0] * feet[2];
            let dot = before[0] * feet[0] + before[2] * feet[2];
            turned += libm::atan2f(cross, dot);
            before = feet;
        }
        (turned, ticks)
    };
    for drive in DRIVES {
        let (turned, ticks) = lap(MapId::Reactor.arena(), drive);
        println!("{drive:?}: {turned:.2} rad in {ticks} ticks");
        assert!(
            ticks < 30 * playtest::HZ,
            "{drive:?} came {turned} rad round"
        );
    }
    let mut still = MapId::Reactor.arena();
    still.machinery.belts.clear();
    let (turned, _) = lap(still, Drive::Legs);
    assert!(turned.abs() < 0.2, "{turned}");
}

/// A client resuming from a snapshot mid-ride goes on exactly as the host does, with its own
/// clock started at another time. Without the host's clock it does not.
#[test]
fn a_client_predicts_a_ride_exactly() {
    for (build, feet) in [
        (STANDARD, [-1600., 0., 60.]),
        (Drive::Tracks.build(0).unwrap(), [-1600., 0., 60.]),
        (STANDARD, [-60., 100., -1500.]),
    ] {
        for adopts in [true, false] {
            let mut host = Session::on_map(
                MapId::Foundry,
                Rules {
                    slots: 1,
                    bots: false,
                    local: false,
                    ..Rules::solo()
                },
            )
            .unwrap();
            host.join(7).unwrap();
            assert!(host.configure(7, build));
            host.rebuild(0, build).unwrap();
            host.stand(0, feet).unwrap();
            let mut predictor = Session::on_map(MapId::Foundry, Rules::solo()).unwrap();
            assert!(predictor.configure(LOCAL_PLAYER, build));
            for _ in 0..77 {
                predictor.tick(Intent::IDLE).unwrap();
            }
            let start = if feet[1] > 0. { 60 } else { 260 };
            let mut exact = true;
            for tick in 0..start + 300u32 {
                let intent = Intent {
                    // A few steps on the deck and back.
                    forward: i8::from(tick % 120 < 8) - i8::from((60..68).contains(&(tick % 120))),
                    yaw: 9_000,
                    ..Intent::IDLE
                };
                let view_tick = host.ticks();
                host.queue(
                    7,
                    Input {
                        sequence: tick + 1,
                        intent: host.with_preset(0, intent),
                        view_tick,
                    },
                );
                host.step().unwrap();
                if tick == start && feet[1] == 0. {
                    let at = host.fighters[0].feet()[1];
                    assert!(
                        at > 50. && (at - deck(&host)).abs() < 2.,
                        "not riding at {at}"
                    );
                }
                let snapshot = decode_snapshot(&encode_snapshot(&host.snapshot())).unwrap();
                let me = snapshot.of_player(7).unwrap().clone();
                let robot = me.robot.clone().unwrap();
                if tick == start {
                    predictor.rules.handling = snapshot.handling;
                    predictor.fighters[0].parts = me.parts;
                    predictor.fighters[0].ammo = me.ammo;
                    predictor.fighters[0].energy = me.energy;
                    predictor.fighters[0].fuel = me.fuel;
                    if adopts {
                        predictor.adopt_clock(snapshot.tick).unwrap();
                    }
                    predictor
                        .place(0, &robot, me.motion, me.held, me.hook)
                        .unwrap();
                } else if tick > start {
                    predictor.tick(predictor.with_preset(0, intent)).unwrap();
                    exact &= predictor.mechanics.state().robots[0].bodies == robot.bodies;
                    if adopts {
                        assert!(exact, "from {feet:?} at tick {tick}");
                    }
                }
            }
            // Belts run alike at every hour. A lift does not.
            assert_eq!(exact, adopts || feet[1] > 0., "from {feet:?}");
        }
    }
}

/// Bots board the lifts on their own and come out upstairs, on legs and on mixed drives.
#[test]
#[ignore = "seeded bot matches, run in release"]
fn bots_use_the_lifts() {
    for map in [MapId::Foundry, MapId::Reactor] {
        let mut total = 0;
        for (drive, seed) in [
            (Drive::Legs, 71),
            (Drive::Legs, 15),
            (Drive::Mixed, 71),
            (Drive::Mixed, 92),
        ] {
            let mut session = Session::on_map(
                map,
                Rules {
                    slots: 8,
                    handling: playtest::handling(),
                    ..Rules::deathmatch(seed)
                },
            )
            .unwrap();
            for slot in 0..8 {
                if let Some(build) = drive.build(slot) {
                    session.rebuild(slot, build).unwrap();
                }
            }
            let shaft = session.arena.machinery.lifts[0].boxes[0].0.x.abs() as f32;
            let belts = session.arena.machinery.belts.clone();
            let mut boarded = [false; 8];
            let (mut up, mut above, mut carried) = (0, 0, 0);
            for _ in 0..120 * playtest::HZ {
                session.step().unwrap();
                for (slot, fighter) in session.fighters.iter().enumerate() {
                    let [x, y, z] = fighter.feet();
                    let inside = (x.abs() - shaft).abs() < 159. && z.abs() < 200.;
                    if !fighter.alive() || !inside {
                        boarded[slot] = false;
                    } else if y < 5. {
                        boarded[slot] = true;
                    } else if y > 295. && boarded[slot] {
                        boarded[slot] = false;
                        up += 1;
                    }
                    above += u32::from(fighter.alive() && y > 295. && !inside);
                    let on = |belt: &shooter_sim::machinery::Belt| {
                        (x - belt.center.x as f32).abs() <= belt.half[0] as f32
                            && (z - belt.center.z as f32).abs() <= belt.half[1] as f32
                            && (y - belt.center.y as f32).abs() < 5.
                    };
                    carried += u32::from(fighter.alive() && belts.iter().any(on));
                }
            }
            println!(
                "{map} {drive:?} {seed}: {up} rides up, {above} ticks upstairs, {carried} on belts"
            );
            total += up;
        }
        assert!(total > 0, "{map}");
    }
}
