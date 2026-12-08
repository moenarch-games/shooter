//! What wheeled and tracked robots measure on their own motors in the match (shooter#170, the
//! owner's 2026-12-04 note on #58: measure acceleration, top speed, traction, turn radius and
//! responsiveness before tuning), under each handling preset beside a legged robot's walk and
//! sprint (shooter#238). The ignored report drives each wheeled and tracked loadout through its
//! preset layout under the match's gravity: speed every quarter second from rest, the time to
//! 80 % of its top speed, a 90° turn from rest (a steered car rolls as it turns), the radius of
//! a full-lock turn at speed and how far it leaned in it, and the time up a 1:4 ramp 2 m high.
//! The standard build's row is its walk (and sprint) on the legged assist, turning toward its
//! aim.
//!
//! `cargo test -p shooter-sim --release --test wheel_gate -- --ignored --nocapture`
// The platform's floats only read results here; the simulation uses libm (clippy.toml).
#![allow(clippy::disallowed_methods)]

use shooter_sim::handling::{Handling, Preset};
use shooter_sim::physics::{RampRise, Vec3i};
use shooter_sim::session::LOCAL_PLAYER;
use shooter_sim::{Arena, Assembly, Intent, Piece, Rules, Session};

fn arena(pieces: Vec<Piece>) -> Arena {
    Arena {
        half_size: 6_000,
        pieces,
        pads: Vec::new(),
        posts: Vec::new(),
        spawn: Vec3i::new(0, 0, -5_000),
        spawn_yaw: 0,
        spawns: Vec::new(),
        module_pads: Vec::new(),
        waypoints: Vec::new(),
        placements: Vec::new(),
        repair_anchors: Vec::new(),
        stations: Vec::new(),
    }
}

/// `build` alone on `arena` under `handling`, settled.
fn session(arena: Arena, build: Assembly, handling: Handling) -> Session {
    let rules = Rules {
        handling,
        ..Rules::solo()
    };
    let mut session = Session::with_rules(arena, rules).unwrap();
    assert!(session.configure(LOCAL_PLAYER, build));
    for _ in 0..30 {
        let intent = session.with_preset(0, Intent::IDLE);
        session.tick(intent).unwrap();
    }
    session
}

fn drive(session: &mut Session, intent: Intent) {
    let intent = session.with_preset(0, intent);
    session.tick(intent).unwrap();
}

fn keys(forward: i8, strafe: i8) -> Intent {
    Intent {
        forward,
        strafe,
        ..Intent::IDLE
    }
}

fn flat(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[2] - b[2])
}

/// The signed turn (radians) from heading `from` to `to` (binary yaws).
fn turn(from: u16, to: u16) -> f32 {
    f32::from(to.wrapping_sub(from).cast_signed()) / 65_536.0 * std::f32::consts::TAU
}

/// How upright the local robot stands: its up axis's height (1 upright, 0 on its side).
fn up(session: &Session) -> f32 {
    let [x, _, z, _] = session.local().stance.as_ref().unwrap().origin.orientation;
    1.0 - 2.0 * (x * x + z * z)
}

/// Speed each quarter second (m/s) over 5 s from rest under `intent`.
fn speeds(build: Assembly, handling: Handling, intent: Intent) -> Vec<f32> {
    let mut s = session(arena(Vec::new()), build, handling);
    let mut last = s.local().feet();
    let mut speeds = Vec::new();
    for tick in 1..=300 {
        drive(&mut s, intent);
        if tick % 15 == 0 {
            let now = s.local().feet();
            speeds.push(flat(last, now) * 4.0 / 100.0);
            last = now;
        }
    }
    speeds
}

/// The top of `speeds` and the time (s) to 80 % of it.
fn top(speeds: &[f32]) -> (f32, f32) {
    let top = speeds.iter().copied().fold(0.0f32, f32::max);
    let to_80 = speeds
        .iter()
        .position(|speed| *speed >= 0.8 * top)
        .map_or(f32::NAN, |index| (index + 1) as f32 * 0.25);
    (top, to_80)
}

/// What a loadout measures under a handling.
#[derive(Clone, Copy, Debug)]
pub struct Gate {
    pub top: f32,
    pub to_80: f32,
    pub quarter: f32,
    pub lock_speed: f32,
    pub radius: f32,
    /// The least height of its up axis in the full-lock turn.
    pub lean: f32,
    pub ramp: f32,
}

/// `name`'s loadout on its own wheels or tracks under `handling`.
fn rolling(name: &str, handling: Handling) -> Gate {
    let build = shooter_sim::robot::loadout(name).unwrap();
    let steered = name == "steer-car";
    let (top, to_80) = top(&speeds(build, handling, keys(1, 0)));
    // A 90° turn from rest.
    let mut s = session(arena(Vec::new()), build, handling);
    let (mut heading, mut turned, mut quarter) = (s.local().heading(), 0.0f32, f32::NAN);
    for tick in 1..=300 {
        drive(&mut s, keys(i8::from(steered), 1));
        let now = s.local().heading();
        turned += turn(heading, now);
        heading = now;
        if quarter.is_nan() && turned.abs() >= std::f32::consts::FRAC_PI_2 {
            quarter = tick as f32 / 60.0;
        }
    }
    // A full-lock turn at speed: 2 s ahead, then 2 s turning.
    let mut s = session(arena(Vec::new()), build, handling);
    for _ in 0..120 {
        drive(&mut s, keys(1, 0));
    }
    let (mut heading, mut turned, mut travelled) = (s.local().heading(), 0.0f32, 0.0f32);
    let mut last = s.local().feet();
    let mut lean = 1.0f32;
    for _ in 0..120 {
        drive(&mut s, keys(1, 1));
        let now = s.local().heading();
        turned += turn(heading, now);
        heading = now;
        let feet = s.local().feet();
        travelled += flat(last, feet);
        last = feet;
        lean = lean.min(up(&s));
    }
    let radius = travelled / 100.0 / turned.abs().max(1e-3);
    Gate {
        top,
        to_80,
        quarter,
        lock_speed: travelled / 2.0 / 100.0,
        radius,
        lean,
        ramp: ramp(build, handling, Some(steered)),
    }
}

/// Seconds `build` takes 2 m up a 1:4 ramp 6 m ahead of the spawn under `handling`, held toward
/// the middle of its top as a person would: a legged robot (`rolling` none) by its aim, one on
/// its own locomotion by its keys ([`shooter_sim::bots::steer`]; the steer-car's through
/// [`shooter_sim::bots::steered`] if `rolling` says it is one).
fn ramp(build: Assembly, handling: Handling, rolling: Option<bool>) -> f32 {
    let ramp = arena(vec![Piece::Ramp {
        center: Vec3i::new(0, 100, -3_000),
        half: Vec3i::new(300, 100, 400),
        rises: RampRise::PosZ,
    }]);
    let mut s = session(ramp, build, handling);
    for tick in 1..=600 {
        let feet = s.local().feet();
        #[allow(clippy::cast_possible_truncation)]
        let toward =
            shooter_sim::trig::yaw_from_vector(-feet[0] as i32, (-2_600.0 - feet[2]) as i32)
                .unwrap_or(0);
        let intent = match rolling {
            None => Intent {
                yaw: toward,
                ..keys(1, 0)
            },
            Some(steered) => {
                let (forward, side) = shooter_sim::bots::steer(s.local().heading(), toward, 1);
                let (forward, side) = if steered {
                    shooter_sim::bots::steered(forward, side)
                } else {
                    (forward, side)
                };
                keys(forward, side)
            }
        };
        drive(&mut s, intent);
        if s.local().feet()[1] > 190.0 {
            return tick as f32 / 60.0;
        }
    }
    f32::NAN
}

/// The standard build on its legs under `handling`: its walk and sprint (top and to 80 %), a
/// 90° turn toward its aim from rest and the ramp at a walk.
fn legged(handling: Handling) -> (Gate, f32) {
    let build = shooter_sim::robot::STANDARD;
    let (walk, to_80) = top(&speeds(build, handling, keys(1, 0)));
    let (sprint, _) = top(&speeds(
        build,
        handling,
        Intent {
            sprint: true,
            ..keys(1, 0)
        },
    ));
    let mut s = session(arena(Vec::new()), build, handling);
    let aim = s.local().heading().wrapping_add(16_384);
    let mut quarter = f32::NAN;
    for tick in 1..=300 {
        drive(
            &mut s,
            Intent {
                yaw: aim,
                ..Intent::IDLE
            },
        );
        if s.local()
            .heading()
            .wrapping_sub(aim)
            .cast_signed()
            .unsigned_abs()
            < 1_000
        {
            quarter = tick as f32 / 60.0;
            break;
        }
    }
    let gate = Gate {
        top: walk,
        to_80,
        quarter,
        lock_speed: f32::NAN,
        radius: f32::NAN,
        lean: 1.0,
        ramp: ramp(build, handling, None),
    };
    (gate, sprint)
}

const ROLLING: [&str; 5] = ["interceptor", "rover", "steer-car", "bulwark", "mini-tank"];

#[test]
#[ignore = "a report: run with --release --nocapture"]
fn wheeled_and_tracked_loadouts_on_their_own_motors() {
    for preset in Preset::ALL {
        let handling = preset.handling();
        let (legs, sprint) = legged(handling);
        println!("{}:", preset.as_str());
        println!(
            "  {:12} walk {:.1} m/s, sprint {sprint:.1} m/s, 80 % in {:.2} s; 90° toward the aim in {:.2} s; 1:4 ramp 2 m up in {:.1} s",
            "standard", legs.top, legs.to_80, legs.quarter, legs.ramp,
        );
        for name in ROLLING {
            let gate = rolling(name, handling);
            println!(
                "  {name:12} top {:.1} m/s, 80 % in {:.2} s; 90° from rest in {:.2} s; full lock at speed {:.1} m/s, radius {:.1} m, leaned to {:.0}°; 1:4 ramp 2 m up in {:.1} s",
                gate.top,
                gate.to_80,
                gate.quarter,
                gate.lock_speed,
                gate.radius,
                gate.lean.clamp(-1.0, 1.0).acos().to_degrees(),
                gate.ramp,
            );
        }
    }
}
