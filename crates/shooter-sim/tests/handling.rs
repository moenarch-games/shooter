//! A match's handling (shooter#223, Atlas D2.i223.1): the presets change how legged robots move
//! (speed, turning, load and damage slowdown) for everyone in the match, the simulation preset
//! is the handling the game had, a snapshot carries it so a client predicts with it, and a match
//! under any preset replays exactly.
// The platform's floats only check results here; the simulation uses libm (clippy.toml).
#![allow(clippy::disallowed_methods)]

use shooter_sim::handling::{Handling, Preset};
use shooter_sim::physics::Vec3i;
use shooter_sim::robot::STANDARD;
use shooter_sim::robot::parts::LEG;
use shooter_sim::session::LOCAL_PLAYER;
use shooter_sim::wire::{decode_snapshot, encode_snapshot};
use shooter_sim::{Arena, Assembly, Input, Intent, MapId, Rules, Session, Spawn};

/// An open floor, one spawn.
fn floor() -> Arena {
    Arena {
        half_size: 2_000,
        pieces: Vec::new(),
        pads: Vec::new(),
        posts: Vec::new(),
        spawn: Vec3i::new(0, 0, -600),
        spawn_yaw: 0,
        spawns: vec![Spawn {
            feet: Vec3i::new(0, 0, 600),
            yaw: 32_768,
        }],
        module_pads: Vec::new(),
        waypoints: Vec::new(),
        placements: Vec::new(),
        repair_anchors: Vec::new(),
        stations: Vec::new(),
    }
}

fn solo(handling: Handling) -> Rules {
    Rules {
        handling,
        ..Rules::solo()
    }
}

/// `build` alone under `handling`, settled (and on one leg fewer if `lose_leg`), walking ahead
/// for 2 s: metres a second over the ground.
fn walk(build: Assembly, handling: Handling, lose_leg: bool) -> f32 {
    let mut session = Session::with_rules(floor(), solo(handling)).unwrap();
    assert!(session.configure(LOCAL_PLAYER, build));
    for _ in 0..30 {
        session.tick(Intent::IDLE).unwrap();
    }
    if lose_leg {
        let leg = build
            .parts()
            .iter()
            .position(|part| part.kind == LEG.id)
            .unwrap();
        session.fighters[0].parts.hurt(&build, leg, 10_000);
        for _ in 0..30 {
            session.tick(Intent::IDLE).unwrap();
        }
    }
    let start = session.local().feet();
    for _ in 0..120 {
        session
            .tick(Intent {
                forward: 1,
                ..Intent::IDLE
            })
            .unwrap();
    }
    let end = session.local().feet();
    (end[0] - start[0]).hypot(end[2] - start[2]) / 100.0 / 2.0
}

/// Ticks `build` under `handling` takes to turn its heading a half turn toward a new aim.
fn half_turn(build: Assembly, handling: Handling) -> u32 {
    let mut session = Session::with_rules(floor(), solo(handling)).unwrap();
    assert!(session.configure(LOCAL_PLAYER, build));
    for _ in 0..30 {
        session.tick(Intent::IDLE).unwrap();
    }
    let from = session.local().heading();
    let aim = from.wrapping_add(32_768);
    for tick in 1..=120 {
        session
            .tick(Intent {
                yaw: aim,
                ..Intent::IDLE
            })
            .unwrap();
        let off = session.local().heading().wrapping_sub(aim).cast_signed();
        if off.unsigned_abs() < 1_000 {
            return tick;
        }
    }
    u32::MAX
}

#[test]
fn the_presets_change_how_fast_legged_robots_walk_and_turn() {
    let walk_speed = 4.5;
    let simulation = walk(STANDARD, Handling::SIMULATION, false);
    let assisted = walk(STANDARD, Handling::ASSISTED, false);
    let arcade = walk(STANDARD, Handling::ARCADE, false);
    assert!((simulation - walk_speed).abs() < 0.2, "{simulation}");
    assert!((assisted - walk_speed * 1.15).abs() < 0.25, "{assisted}");
    assert!((arcade - walk_speed * 1.33).abs() < 0.3, "{arcade}");

    // The warden carries more than its two legs: slowed under simulation, half as much
    // assisted, not at all in arcade.
    let warden = shooter_sim::robot::loadout("warden").unwrap();
    let loaded = walk(warden, Handling::SIMULATION, false);
    let half = walk(warden, Handling::ASSISTED, false);
    let free = walk(warden, Handling::ARCADE, false);
    assert!(loaded < walk_speed * 0.8, "{loaded}");
    assert!(half / 1.15 > loaded + 0.2, "{half} against {loaded}");
    assert!((free - arcade).abs() < 0.3, "{free} against {arcade}");

    // Three of the stalker's four legs: three quarters of a walk, unless the match forgives it.
    let stalker = shooter_sim::robot::loadout("stalker").unwrap();
    let whole = walk(stalker, Handling::SIMULATION, false);
    let lame = walk(stalker, Handling::SIMULATION, true);
    let lame_arcade = walk(stalker, Handling::ARCADE, true);
    assert!((lame / whole - 0.75).abs() < 0.08, "{lame} of {whole}");
    assert!(lame_arcade > whole * 1.2, "{lame_arcade} against {whole}");

    // Arcade turns a half turn about three times as fast.
    let slow = half_turn(STANDARD, Handling::SIMULATION);
    let fast = half_turn(STANDARD, Handling::ARCADE);
    assert!(slow < 60 && fast * 2 < slow, "{slow} ticks against {fast}");
}

/// The host's snapshots carry its handling; a client that adopts it predicts its robot bit for
/// bit, under every preset.
#[test]
fn a_client_predicts_with_the_hosts_handling() {
    for preset in Preset::ALL {
        let handling = preset.handling();
        let mut host = Session::with_rules(
            floor(),
            Rules {
                slots: 1,
                bots: false,
                local: false,
                handling,
                ..Rules::solo()
            },
        )
        .unwrap();
        host.join(7).unwrap();
        let mut predictor = Session::new(floor()).unwrap();
        let intents = [
            Intent {
                forward: 1,
                yaw: 9_000,
                ..Intent::IDLE
            },
            Intent {
                strafe: 1,
                yaw: 30_000,
                ..Intent::IDLE
            },
            Intent {
                forward: -1,
                jump: true,
                yaw: 50_000,
                ..Intent::IDLE
            },
        ];
        for tick in 0..240u32 {
            let intent = intents[(tick / 40) as usize % intents.len()];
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
            let snapshot = decode_snapshot(&encode_snapshot(&host.snapshot())).unwrap();
            assert_eq!(snapshot.handling, handling);
            let me = snapshot.of_player(7).unwrap().clone();
            let robot = me.robot.clone().unwrap();
            if tick == 30 {
                predictor.rules.handling = snapshot.handling;
                predictor.fighters[0].parts = me.parts;
                predictor.fighters[0].energy = me.energy;
                predictor
                    .place(0, &robot, me.motion, me.held, me.hook)
                    .unwrap();
            } else if tick > 30 {
                predictor.tick(predictor.with_preset(0, intent)).unwrap();
                let predicted = predictor.mechanics.state().robots[0].clone();
                assert_eq!(predicted.bodies, robot.bodies, "{preset:?} tick {tick}");
                assert_eq!(
                    predictor.local().motion,
                    me.motion,
                    "{preset:?} tick {tick}"
                );
            }
        }
    }
}

/// A bot match under each preset replays exactly from its rules, and the presets play
/// differently.
#[test]
fn bot_matches_under_every_preset_replay_exactly() {
    let play = |handling: Handling| {
        let rules = Rules {
            handling,
            ..Rules::deathmatch(5)
        };
        let mut session = Session::on_map(MapId::ProvingCell, rules).unwrap();
        let mut bytes = Vec::new();
        for _ in 0..10 * 60 {
            session.step().unwrap();
            bytes.extend(encode_snapshot(&session.snapshot()));
        }
        bytes
    };
    let arcade = play(Handling::ARCADE);
    assert_eq!(play(Handling::ARCADE), arcade);
    assert_ne!(play(Handling::SIMULATION), arcade);
}
