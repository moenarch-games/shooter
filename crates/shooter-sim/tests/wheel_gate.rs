//! What wheeled and tracked robots measure on their own motors in the match (shooter#170, the
//! owner's 2026-12-04 note on #58: measure acceleration, top speed, traction, turn radius and
//! responsiveness before tuning). The ignored report drives each wheeled and tracked loadout
//! through its preset layout under the match's gravity: speed every quarter second from rest,
//! the time to 80 % of its top speed, a 90° turn from rest (a steered car rolls as it turns), the
//! radius of a full-lock turn at speed and the time up a 1:4 ramp 2 m high.
//!
//! `cargo test -p shooter-sim --release --test wheel_gate -- --ignored --nocapture`
// The platform's floats only read results here; the simulation uses libm (clippy.toml).
#![allow(clippy::disallowed_methods)]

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

/// `build` alone on `arena`, settled.
fn session(arena: Arena, build: Assembly) -> Session {
    let mut session = Session::with_rules(arena, Rules::solo()).unwrap();
    assert!(session.configure(LOCAL_PLAYER, build));
    for _ in 0..30 {
        let intent = session.with_preset(0, Intent::IDLE);
        session.tick(intent).unwrap();
    }
    session
}

fn keys(session: &mut Session, forward: i8, strafe: i8) {
    let intent = session.with_preset(
        0,
        Intent {
            forward,
            strafe,
            ..Intent::IDLE
        },
    );
    session.tick(intent).unwrap();
}

fn flat(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[2] - b[2])
}

/// The signed turn (radians) from heading `from` to `to` (binary yaws).
fn turn(from: u16, to: u16) -> f32 {
    f32::from(to.wrapping_sub(from).cast_signed()) / 65_536.0 * std::f32::consts::TAU
}

#[test]
#[ignore = "a report: run with --release --nocapture"]
fn wheeled_and_tracked_loadouts_on_their_own_motors() {
    let ramp = || {
        arena(vec![Piece::Ramp {
            center: Vec3i::new(0, 100, -3_000),
            half: Vec3i::new(300, 100, 400),
            rises: RampRise::PosZ,
        }])
    };
    for name in ["interceptor", "rover", "steer-car", "bulwark", "mini-tank"] {
        let build = shooter_sim::robot::loadout(name).unwrap();
        let steered = name == "steer-car";
        // Straight ahead from rest: speed each quarter second (m/s).
        let mut s = session(arena(Vec::new()), build);
        let mut last = s.local().feet();
        let mut speeds = Vec::new();
        for tick in 1..=180 {
            keys(&mut s, 1, 0);
            if tick % 15 == 0 {
                let now = s.local().feet();
                speeds.push(flat(last, now) * 4.0 / 100.0);
                last = now;
            }
        }
        let top = speeds.iter().copied().fold(0.0f32, f32::max);
        let to_80 = speeds
            .iter()
            .position(|speed| *speed >= 0.8 * top)
            .map_or(f32::NAN, |index| (index + 1) as f32 * 0.25);
        // A 90° turn from rest.
        let mut s = session(arena(Vec::new()), build);
        let (mut heading, mut turned, mut quarter) = (s.local().heading(), 0.0f32, f32::NAN);
        for tick in 1..=300 {
            keys(&mut s, i8::from(steered), 1);
            let now = s.local().heading();
            turned += turn(heading, now);
            heading = now;
            if quarter.is_nan() && turned.abs() >= std::f32::consts::FRAC_PI_2 {
                quarter = tick as f32 / 60.0;
            }
        }
        // A full-lock turn at speed: 2 s ahead, then 2 s turning.
        let mut s = session(arena(Vec::new()), build);
        for _ in 0..120 {
            keys(&mut s, 1, 0);
        }
        let (mut heading, mut turned, mut travelled) = (s.local().heading(), 0.0f32, 0.0f32);
        let mut last = s.local().feet();
        for _ in 0..120 {
            keys(&mut s, 1, 1);
            let now = s.local().heading();
            turned += turn(heading, now);
            heading = now;
            let feet = s.local().feet();
            travelled += flat(last, feet);
            last = feet;
        }
        let radius = travelled / 100.0 / turned.abs().max(1e-3);
        // Up a 1:4 ramp 2 m high, 6 m ahead of the spawn.
        let mut s = session(ramp(), build);
        let mut up = f32::NAN;
        for tick in 1..=600 {
            keys(&mut s, 1, 0);
            if up.is_nan() && s.local().feet()[1] > 190.0 {
                up = tick as f32 / 60.0;
            }
        }
        println!(
            "{name:12} top {top:.1} m/s, 80 % in {to_80:.2} s, by quarter second {:?}; 90° from rest in {quarter:.2} s; full lock at speed {:.1} m/s, radius {radius:.1} m; 1:4 ramp 2 m up in {up:.1} s",
            speeds
                .iter()
                .map(|speed| (speed * 10.0).round() / 10.0)
                .collect::<Vec<_>>(),
            travelled / 2.0 / 100.0,
        );
    }
}
