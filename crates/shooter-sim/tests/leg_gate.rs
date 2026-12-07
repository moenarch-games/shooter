//! Q2.i58.1's gate before the interim movement drive retires for legs (shooter#58): legged
//! builds on their own servos alone, no drive carrying them, under the match's gravity, driven
//! through their preset layout (W, S, D) as a person's keys would. The ignored report measures
//! what the gate asks: sustained speed, time to the first fall, turning on the spot and backing
//! up, on flat ground, with every leg and with one shot off.
//!
//! `cargo test -p shooter-sim --release --test leg_gate -- --ignored --nocapture`
// The platform's floats only read results here; the simulation uses libm (clippy.toml).
#![allow(clippy::disallowed_methods)]

use shooter_sim::bindings::{BindingState, Bindings, Pressed};
use shooter_sim::mechanics::Mechanics;
use shooter_sim::mechanics::fixtures::{self, floor};
use shooter_sim::robot::{self, Assembly, PartId};
use shooter_sim::session::match_gravity;

/// What `ticks` of `pressed` did to `build` (one leg, `lost`, shot off first).
struct Run {
    /// Metres travelled over the ground.
    travelled: f32,
    /// Seconds until the frame first leaned past 60°, if it did.
    fell: Option<f32>,
    /// Radians turned about the vertical.
    turned: f32,
}

fn run(build: Assembly, lost: Option<PartId>, pressed: Pressed, ticks: u32) -> Run {
    let mut world = Mechanics::with_gravity(&floor(), match_gravity()).unwrap();
    world.spawn(build, [0.0, 0.0, 0.0], 0).unwrap();
    if let Some(index) = lost.and_then(|part| build.parts().iter().position(|p| p.id == part)) {
        world.sever(0, 1 << index).unwrap();
    }
    let layout = world.robots()[0].layout.clone();
    let preset = Bindings::preset(&layout);
    let mut state = BindingState::default();
    let start = world.root(0).unwrap().position;
    let heading = |world: &Mechanics| {
        let [x, y, z, w] = world.root(0).unwrap().orientation;
        (2.0 * (x * z + y * w)).atan2(1.0 - 2.0 * (x * x + y * y))
    };
    let (mut last, mut turned, mut fell) = (heading(&world), 0.0f32, None);
    for tick in 0..ticks {
        if let Some(robot) = world.robot_mut(0) {
            robot.charge = robot.pool.capacity;
        }
        let motors = preset.resolve(&layout, &mut state, pressed);
        world.step(&[motors.controls(&layout)]).unwrap();
        let [x, _, z, _] = world.root(0).unwrap().orientation;
        if fell.is_none() && 1.0 - 2.0 * (x * x + z * z) < 0.5 {
            fell = Some(tick as f32 / 60.0);
        }
        let now = heading(&world);
        let mut delta = now - last;
        if delta > std::f32::consts::PI {
            delta -= std::f32::consts::TAU;
        } else if delta < -std::f32::consts::PI {
            delta += std::f32::consts::TAU;
        }
        turned += delta;
        last = now;
    }
    let end = world.root(0).unwrap().position;
    Run {
        travelled: (end[0] - start[0]).hypot(end[2] - start[2]) / 100.0,
        fell,
        turned,
    }
}

fn key(code: &str) -> Pressed {
    Pressed::default().with_key(code)
}

#[test]
#[ignore = "a report: run with --release --nocapture"]
fn legged_builds_on_their_own_servos() {
    let mut builds: Vec<(&str, Assembly)> = robot::LOADOUTS
        .iter()
        .copied()
        .filter(|(_, build)| {
            build
                .parts()
                .iter()
                .any(|part| part.kind == robot::parts::LEG.id)
        })
        .collect();
    builds.push(("robo-dog", robot::loadout("robo-dog").unwrap()));
    builds.push(("biped fixture", fixtures::biped()));
    builds.push(("dog fixture", fixtures::dog(false)));
    let fell = |run: &Run| {
        run.fell
            .map_or_else(|| "never".to_owned(), |s| format!("{s:.1} s"))
    };
    for (name, build) in builds {
        let walk = run(build, None, key("KeyW"), 600);
        let back = run(build, None, key("KeyS"), 180);
        let turn = run(build, None, key("KeyD"), 180);
        let leg = build
            .parts()
            .iter()
            .find(|part| part.kind == robot::parts::LEG.id)
            .map(|part| part.id);
        let hop = run(build, leg, key("KeyW"), 600);
        println!(
            "{name:14} W 10 s: {:.2} m/s, fell {}; S 3 s: {:.2} m/s, fell {}; D 3 s: {:.0}° turned, fell {}; one leg off, W 10 s: {:.2} m/s, fell {}",
            walk.travelled / 10.0,
            fell(&walk),
            back.travelled / 3.0,
            fell(&back),
            turn.turned.abs().to_degrees(),
            fell(&turn),
            hop.travelled / 10.0,
            fell(&hop),
        );
    }
}
