//! Regression checks and optional timing runs on physics-engine.
mod playtest;
use shooter_sim::robot::{ARMORY, MARKSMAN, SKIRMISHER};
use shooter_sim::scenarios::{self, Scenario};
use shooter_sim::{Arena, Assembly, Session, Weapon};

fn session_on(arena: Arena) -> Session {
    let mut session = Session::new(arena).expect("arena builds");
    session.rules.handling = playtest::handling();
    session
}

/// Mean time for a full bot match tick on the default map.
#[test]
#[ignore = "a timing run, not a check"]
fn twelve_robots_in_a_match_a_tick() {
    let mut session = Session::on_map(
        shooter_sim::MapId::DEFAULT,
        shooter_sim::Rules {
            handling: playtest::handling(),
            mode: shooter_sim::Mode::Deathmatch,
            ..shooter_sim::Rules::deathmatch(7)
        },
    )
    .expect("map builds");
    for _ in 0..60 {
        session.step().unwrap();
    }
    let started = std::time::Instant::now();
    for _ in 0..600 {
        session.step().unwrap();
    }
    println!(
        "{} robots in the match: {:.1} µs a tick",
        session.mechanics.robots().len(),
        started.elapsed().as_secs_f64() * 1e6 / 600.0
    );
}

#[test]
fn broken_cover_stops_rays_and_supports_the_robot_on_its_remains() {
    use shooter_sim::arena_kit::{self, Module, Placement, Turn};
    use shooter_sim::robot::STANDARD;
    use shooter_sim::scenery::PlaceableState;
    fn arena() -> Arena {
        let placements = vec![
            Placement::new(Module::Barrier, [0, 0, 0], Turn::None).destructible(),
            Placement::new(Module::CoverLow, [600, 0, 0], Turn::Quarter).destructible(),
        ];
        Arena {
            pieces: arena_kit::pieces(&placements),
            placements,
            ..Arena::greybox()
        }
    }
    // Over the barrier's base and through its stub; over the cover's base and through its stub
    // (a quarter turn puts its -x end at +z).
    let rays: [([f32; 3], [f32; 3]); 4] = [
        ([0.0, 150.0, -300.0], [0.0, 0.0, 600.0]),
        ([75.0, 150.0, -300.0], [0.0, 0.0, 600.0]),
        ([300.0, 90.0, -40.0], [600.0, 0.0, 0.0]),
        ([300.0, 90.0, 70.0], [600.0, 0.0, 0.0]),
    ];
    let mut session = session_on(arena());
    session.rebuild(0, STANDARD).unwrap();
    let before: Vec<_> = rays
        .iter()
        .map(|(from, along)| {
            session
                .world
                .cast_ray(*from, *along, |_| true)
                .map(|hit| hit.body)
        })
        .collect();
    session
        .adopt_scenery(&[
            PlaceableState { id: 0, health: 0 },
            PlaceableState { id: 1, health: 0 },
        ])
        .unwrap();
    let after: Vec<_> = rays
        .iter()
        .map(|(from, along)| {
            session
                .world
                .cast_ray(*from, *along, |_| true)
                .map(|hit| hit.body)
        })
        .collect();
    let mut levels = Vec::new();
    for feet in [[-25.0, 110.0, 0.0], [630.0, 66.0, 30.0]] {
        session.stand(0, feet).unwrap();
        for _ in 0..90 {
            session.tick(shooter_sim::Intent::IDLE).unwrap();
        }
        levels.push(session.local().feet()[1]);
    }
    // Intact, every ray meets cover; broken, only the stubs stop them.
    assert!(before.iter().all(Option::is_some));
    assert_eq!(
        after.iter().map(Option::is_some).collect::<Vec<_>>(),
        [false, true, false, true]
    );
    // On the remains: the barrier's 1 m base and the cover's 56 cm one, not their intact tops.
    assert!((90.0..130.0).contains(&levels[0]), "{:?}", levels);
    assert!((46.0..80.0).contains(&levels[1]), "{:?}", levels);
}

fn combat(scenario: Scenario, build: Assembly) -> Vec<(u32, Option<Weapon>, i32)> {
    let mut session = session_on((scenario.arena)());
    session.rebuild(0, build).unwrap();
    shooter_sim::tour::run_legs(&mut session, scenario.legs)
        .unwrap()
        .iter()
        .filter(|s| s.fired.is_some() || s.damage > 0)
        .map(|s| (s.tick, s.fired, s.damage))
        .collect()
}

#[test]
fn modded_loadouts_change_the_fire() {
    for build in [SKIRMISHER, MARKSMAN] {
        assert_ne!(
            combat(scenarios::SHOOTING_RANGE, build),
            combat(scenarios::SHOOTING_RANGE, ARMORY),
            "{build:?} changes the fire"
        );
    }
    // The efficiency coil slows the shotgun's blasts.
    assert_ne!(
        combat(scenarios::CLOSE_RANGE, SKIRMISHER),
        combat(scenarios::CLOSE_RANGE, ARMORY)
    );
}

#[test]
#[ignore = "a timing run, not a check"]
fn twelve_robots_a_tick() {
    use shooter_sim::mechanics::fixtures::{self, HINGE_PART, ROTOR_PART, binary, floor, wheels};
    use shooter_sim::mechanics::{Command, Controls, Mechanics};
    let builds = [
        fixtures::dog(false),
        fixtures::paired_turret(),
        fixtures::strafer(),
        fixtures::biped(),
    ];
    let mut mechanics = Mechanics::new(&floor()).unwrap();
    for index in 0..12u8 {
        let at = [
            f32::from(index % 4) * 400.0,
            0.0,
            f32::from(index / 4) * 400.0,
        ];
        mechanics
            .spawn(builds[usize::from(index % 4)], at, 0)
            .unwrap();
    }
    let started = std::time::Instant::now();
    for tick in 0..600u32 {
        let rate = i16::try_from((tick % 120) * 50).unwrap();
        let controls: Vec<Controls> = mechanics
            .robots()
            .iter()
            .map(|robot| {
                if robot.layout.suggested_gait().is_some() {
                    Controls::IDLE.walk(&robot.layout, 100, 0)
                } else {
                    wheels(rate, -rate)
                        .with(ROTOR_PART, Command::Rate(1_000))
                        .with(HINGE_PART, Command::Angle(binary(0.4)))
                }
            })
            .collect();
        mechanics.step(&controls).unwrap();
    }
    let joints: usize = mechanics
        .robots()
        .iter()
        .map(|robot| robot.layout.hinges.len())
        .sum();
    println!(
        "12 robots, {joints} joints: {:.1} µs a tick",
        started.elapsed().as_secs_f64() * 1e6 / 600.0
    );
}
