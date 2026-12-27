//! A match's handling (shooter#223, Atlas D2.i223.1): the presets change how legged robots move
//! (speed, turning, load and damage slowdown) for everyone in the match, the simulation preset
//! is the default, a snapshot carries it so a client predicts with it, and a match
//! under any preset replays exactly.
// The platform's floats only check results here; the simulation uses libm (clippy.toml).
#![allow(clippy::disallowed_methods)]

mod playtest;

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
        machinery: shooter_sim::machinery::Machinery::default(),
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
    let walk_speed = 5.4;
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
    assert!((0.88..0.96).contains(&(loaded / walk_speed)), "{loaded}");
    assert!(
        (half / 1.15 - (loaded + walk_speed) * 0.5).abs() < 0.12,
        "{half} against {loaded}"
    );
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
    let assisted = half_turn(STANDARD, Handling::ASSISTED);
    assert!((15..=19).contains(&slow), "{slow} ticks");
    assert!((9..=13).contains(&assisted), "{assisted} ticks");
    assert!((5..=8).contains(&fast), "{fast} ticks");
}

#[test]
fn ordinary_jump_is_a_short_hop() {
    let mut session = settled(floor(), STANDARD, Handling::SIMULATION);
    let start = session.local().feet()[1];
    let mut peak = 0.0_f32;
    for tick in 0..60 {
        session
            .tick(Intent {
                jump: tick == 0,
                ..Intent::IDLE
            })
            .unwrap();
        peak = peak.max(session.local().feet()[1] - start);
        if peak > 0.0 && session.local().grounded() {
            break;
        }
    }
    assert!((80.0..94.0).contains(&peak), "{peak} cm");
    assert!(session.local().grounded());
}

/// A hard hit, as the tests deal it (units a second, radians a second): a blast's push
/// sideways and up ([`shooter_sim::weapons::splash`] pushes at most about that) with the roll an
/// off-centre one gives a robot as it is thrown (the match's blasts push without spin; its
/// bodies then catch on the ground and turn over).
const KICK: [f32; 3] = [400.0, 300.0, 0.0];
const SPIN: [f32; 3] = [0.0, 0.0, 9.0];

/// How upright the local robot stands: its up axis's height (1 upright, 0 on its side).
fn up(session: &Session) -> f32 {
    let [x, _, z, _] = session.local().stance.as_ref().unwrap().origin.orientation;
    1.0 - 2.0 * (x * x + z * z)
}

/// `build` alone on `arena` under `handling`, settled.
fn settled(arena: Arena, build: Assembly, handling: Handling) -> Session {
    let mut session = Session::with_rules(arena, solo(handling)).unwrap();
    assert!(session.configure(LOCAL_PLAYER, build));
    for _ in 0..30 {
        session.tick(session.with_preset(0, Intent::IDLE)).unwrap();
    }
    session
}

fn keys(forward: i8, strafe: i8) -> Intent {
    Intent {
        forward,
        strafe,
        ..Intent::IDLE
    }
}

/// `build`'s top speed over the ground (m/s, each half second's) in 5 s from rest under
/// `handling`, driving `intent` through its preset.
fn top_speed(build: Assembly, handling: Handling, intent: Intent) -> f32 {
    let mut session = settled(floor(), build, handling);
    let mut last = session.local().feet();
    let mut top = 0.0f32;
    for tick in 1..=300 {
        session.tick(session.with_preset(0, intent)).unwrap();
        if tick % 30 == 0 {
            let now = session.local().feet();
            top = top.max((now[0] - last[0]).hypot(now[2] - last[2]) / 100.0 * 2.0);
            last = now;
        }
    }
    top
}

/// The presets cover every locomotion (shooter#238): under each, wheels roll faster than the
/// legs sprint and tracks at least as fast as the legs walk.
#[test]
fn wheels_outrun_the_legs_sprint_and_tracks_keep_up_with_their_walk_under_every_preset() {
    for preset in Preset::ALL {
        let handling = preset.handling();
        let walk = top_speed(STANDARD, handling, keys(1, 0));
        let sprint = top_speed(
            STANDARD,
            handling,
            Intent {
                sprint: true,
                ..keys(1, 0)
            },
        );
        for name in ["interceptor", "rover", "steer-car"] {
            let wheels = top_speed(
                shooter_sim::robot::loadout(name).unwrap(),
                handling,
                keys(1, 0),
            );
            assert!(
                wheels > sprint,
                "{preset:?} {name}: {wheels} against a {sprint} sprint"
            );
        }
        for name in ["bulwark", "mini-tank"] {
            let tracks = top_speed(
                shooter_sim::robot::loadout(name).unwrap(),
                handling,
                keys(1, 0),
            );
            assert!(
                tracks >= walk,
                "{preset:?} {name}: {tracks} against a {walk} walk"
            );
        }
    }
}

/// How far `build` leans at most (the least height of its up axis) and how it stands at the
/// end, under `handling`, in each of the ways a robot tips over (shooter#238): rolling at top
/// speed into a full-lock turn, driven off a 2 m ledge at top speed, and thrown by a hard hit.
fn tipping(build: Assembly, handling: Handling) -> [(f32, f32); 3] {
    let ledge = Arena {
        pieces: vec![shooter_sim::Piece::Block {
            center: Vec3i::new(0, 100, -5_150),
            half: Vec3i::new(600, 100, 750),
        }],
        spawn: Vec3i::new(0, 200, -5_800),
        half_size: 6_000,
        spawns: Vec::new(),
        ..floor()
    };
    let course = |arena: Arena, at: &dyn Fn(u32, &mut Session) -> Intent| {
        let mut session = settled(arena, build, handling);
        let mut least = 1.0f32;
        for tick in 0..360 {
            let intent = at(tick, &mut session);
            session.tick(session.with_preset(0, intent)).unwrap();
            least = least.min(up(&session));
        }
        // Off the ledge (or on the floor all along).
        assert!(
            session.local().feet()[1] < 50.0,
            "{:?}",
            session.local().feet()
        );
        (least, up(&session))
    };
    let open = || Arena {
        half_size: 6_000,
        spawn: Vec3i::new(0, 0, -5_000),
        spawns: Vec::new(),
        ..floor()
    };
    [
        course(open(), &|tick, _| {
            if tick < 150 { keys(1, 0) } else { keys(1, 1) }
        }),
        course(ledge, &|tick, _| {
            if tick < 240 { keys(1, 0) } else { Intent::IDLE }
        }),
        course(open(), &|tick, session| {
            if tick == 60 {
                session.mechanics.drive(0, KICK, SPIN).unwrap();
            }
            Intent::IDLE
        }),
    ]
}

/// No living robot tips over (shooter#249, superseding shooter#238's Simulation-only tumbling):
/// under every preset the capsule keeps every wheeled and tracked loadout level
/// through a full-lock turn at top speed, a drive off a ledge and a hard hit, and a custom
/// handling cannot switch it off.
#[test]
fn no_preset_lets_wheels_and_tracks_tumble() {
    // Allow only rounding in the up axis of a level chassis.
    let level = 0.9999;
    let custom = Handling {
        upright: 0,
        ..Handling::SIMULATION
    }
    .clamped();
    assert_eq!(custom.upright, Handling::MIN_UPRIGHT);
    for name in ["interceptor", "rover", "steer-car", "bulwark", "mini-tank"] {
        let build = shooter_sim::robot::loadout(name).unwrap();
        for handling in [
            Preset::Arcade.handling(),
            Preset::Assisted.handling(),
            Preset::Simulation.handling(),
            custom,
        ] {
            for (way, (least, end)) in ["full lock", "ledge", "hit"]
                .into_iter()
                .zip(tipping(build, handling))
            {
                assert!(
                    least > level && end > level,
                    "{handling:?} {name} {way}: leaned to {least}, ended at {end}"
                );
            }
        }
    }
}

/// The host's snapshots carry its handling; a client that adopts it predicts its robot bit for
/// bit, under every preset: on legs, on wheels (differential and steered, shooter#238: their
/// knobs and the upright assist) and on tracks.
#[test]
fn a_client_predicts_with_the_hosts_handling() {
    let builds = [
        ("standard", STANDARD),
        ("rover", shooter_sim::robot::loadout("rover").unwrap()),
        ("steer-car", shooter_sim::robot::STEER_CAR),
        (
            "mini-tank",
            shooter_sim::robot::loadout("mini-tank").unwrap(),
        ),
    ];
    for (preset, (name, build)) in Preset::ALL
        .into_iter()
        .flat_map(|preset| builds.map(|build| (preset, build)))
    {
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
        assert!(host.configure(7, build));
        let mut predictor = Session::new(floor()).unwrap();
        assert!(predictor.configure(LOCAL_PLAYER, build));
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
            if tick == 120 {
                // Knocked over alike on both: the upright assist rights it alike.
                for session in [&mut host, &mut predictor] {
                    session.mechanics.drive(0, KICK, SPIN).unwrap();
                }
            }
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
                predictor.fighters[0].ammo = me.ammo;
                predictor.fighters[0].energy = me.energy;
                predictor.fighters[0].fuel = me.fuel;
                predictor
                    .place(0, &robot, me.motion, me.held, me.hook)
                    .unwrap();
            } else if tick > 30 {
                predictor.tick(predictor.with_preset(0, intent)).unwrap();
                let predicted = predictor.mechanics.state().robots[0].clone();
                assert_eq!(
                    predicted.bodies, robot.bodies,
                    "{preset:?} {name} tick {tick}"
                );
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

/// Whether a robot can walk straight from `from` to `to`: [`Arena::clear_walk`] along the line
/// and along lines 35 cm to either side of it (a robot is wider than the fighter it assumes).
fn wide_walk(arena: &Arena, from: Vec3i, to: Vec3i) -> bool {
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    let side = {
        let (dx, dz) = ((to.x - from.x) as f32, (to.z - from.z) as f32);
        let length = dx.hypot(dz).max(1.0);
        Vec3i::new((-dz / length * 35.0) as i32, 0, (dx / length * 35.0) as i32)
    };
    let shifted = |point: Vec3i, sign: i32| {
        Vec3i::new(point.x + sign * side.x, point.y, point.z + sign * side.z)
    };
    [0, 1, -1]
        .into_iter()
        .all(|sign| arena.clear_walk(shifted(from, sign), shifted(to, sign)))
}

/// A traversal route on `arena` (feet, units): from the bot point that gives the longest such
/// route, six legs, each to the
/// farthest bot point ([`Arena::bot_points`]) on the ground floor not yet visited that a fighter
/// can walk to
/// straight to ([`Arena::clear_walk`]). The same route under every preset.
fn traversal_route(arena: &Arena) -> Vec<Vec3i> {
    let points = arena.bot_points();
    let route_from = |start: Vec3i| {
        let mut at = start;
        let mut route = vec![at];
        for _ in 0..6 {
            let far = |point: &&Vec3i| {
                i64::from(point.x - at.x).pow(2) + i64::from(point.z - at.z).pow(2)
            };
            let Some(next) = points
                .iter()
                .filter(|point| {
                    !route.contains(point) && point.y.abs() <= 30 && wide_walk(arena, at, **point)
                })
                .max_by_key(far)
            else {
                break;
            };
            route.push(*next);
            at = *next;
        }
        route
    };
    // From whichever bot point gives the longest route (the first of equals).
    let length = |route: &Vec<Vec3i>| -> i64 {
        route
            .windows(2)
            .map(|pair| {
                let (dx, dz) = (
                    i64::from(pair[1].x - pair[0].x),
                    i64::from(pair[1].z - pair[0].z),
                );
                i64::try_from(shooter_sim::trig::isqrt(
                    u64::try_from(dx * dx + dz * dz).unwrap_or(0),
                ))
                .unwrap_or(0)
            })
            .sum()
    };
    points
        .iter()
        .filter(|start| start.y.abs() <= 30)
        .map(|start| route_from(*start))
        .rev()
        .max_by_key(length)
        .unwrap_or_default()
}

/// `build` walked along `route` from its first point under `handling`, facing each next point
/// in turn (or, `rolling` on its own wheels and tracks, steering toward it; on the steer-car's
/// servos if it says so): the ticks to reach the last (within 1.5 m of each, as a bot reaches a
/// waypoint), or none within 90 s.
fn walk_route(
    arena: &Arena,
    (build, rolling): (Assembly, Option<bool>),
    route: &[Vec3i],
    handling: Handling,
) -> Option<u32> {
    let first = route[0];
    let arena = Arena {
        spawn: first,
        spawn_yaw: shooter_sim::trig::yaw_from_vector(route[1].x - first.x, route[1].z - first.z)
            .unwrap_or(0),
        spawns: Vec::new(),
        ..arena.clone()
    };
    let mut session = Session::with_rules(arena, solo(handling)).unwrap();
    assert!(session.configure(LOCAL_PLAYER, build));
    let mut next = 1;
    for tick in 0..90 * 60 {
        let feet = session.local().feet();
        let goal = route[next];
        let (dx, dz) = (goal.x as f32 - feet[0], goal.z as f32 - feet[2]);
        #[allow(clippy::cast_precision_loss)]
        if dx.hypot(dz) < shooter_sim::bots::WAYPOINT_REACH_UNITS as f32 {
            next += 1;
            if next == route.len() {
                return Some(tick);
            }
            continue;
        }
        #[allow(clippy::cast_possible_truncation)]
        let yaw = shooter_sim::trig::yaw_from_vector(dx as i32, dz as i32).unwrap_or(0);
        // On legs it faces where it aims; on its own wheels and tracks it turns there with A and
        // D, as a bot does (the tank drive, shooter#250).
        let (forward, strafe) = match rolling {
            None => (1, 0),
            Some(_) => shooter_sim::bots::steer(session.local().heading(), yaw, 1),
        };
        let intent = Intent {
            forward,
            strafe,
            yaw,
            ..Intent::IDLE
        };
        session.tick(session.with_preset(0, intent)).unwrap();
    }
    eprintln!(
        "stuck before leg {next} at {:?}, route {route:?}",
        session.local().feet()
    );
    None
}

/// The route's length (m) as a robot covers it: each leg ends where its point is reached, 1.5 m
/// short of it.
#[allow(clippy::cast_precision_loss)]
fn route_length(route: &[Vec3i]) -> f32 {
    route
        .windows(2)
        .map(|pair| {
            (((pair[1].x - pair[0].x) as f32).hypot((pair[1].z - pair[0].z) as f32)
                - shooter_sim::bots::WAYPOINT_REACH_UNITS as f32)
                .max(0.0)
        })
        .sum::<f32>()
        / 100.0
}

/// One row of the traversal: `build` round `route` on `arena` under each preset, printed; on
/// legs Arcade gets round no slower than Simulation.
fn traverse(
    arena: &Arena,
    route: &[Vec3i],
    (name, build): (&str, (Assembly, Option<bool>)),
) -> [Option<u32>; 3] {
    let length = route_length(route);
    let times = Preset::ALL.map(|preset| walk_route(arena, build, route, preset.handling()));
    let row: Vec<String> = Preset::ALL
        .iter()
        .zip(&times)
        .map(|(preset, ticks)| match ticks {
            #[allow(clippy::cast_precision_loss)]
            Some(ticks) => {
                let seconds = *ticks as f32 / 60.0;
                format!(
                    "{} {seconds:.1} s ({:.1} m/s)",
                    preset.as_str(),
                    length / seconds
                )
            }
            None => format!("{} not round in 90 s", preset.as_str()),
        })
        .collect();
    println!("  {name:9} {}", row.join(", "));
    if let (None, [Some(arcade), _, Some(simulation)]) = (build.1, times) {
        assert!(
            arcade <= simulation,
            "{name}: {arcade} > {simulation} ticks"
        );
    }
    times
}

/// Traversal per preset (shooter#223's comparison): the same route across each kit-built map
/// ([`traversal_route`]) walked by a light biped (the standard build), a loaded one (the warden)
/// and a quadruped (the stalker) under each preset: seconds and average speed over the route.
/// Since shooter#238 also an open course (a slalom of six legs, about 30 m each, turning 110°
/// to 150° at each point) walked by the standard build and driven by a wheeled loadout (the
/// rover) and a tracked one (the mini-tank); the maps' routes are walked ones (step-ups and kerbs
/// wheels do not climb), and the steer-car's turning circle at speed (about 10 m) never meets a
/// point within 1.5 m. On legs Arcade gets round no slower than Simulation; the rolling rows are
/// a report (steering as a bot does, they overshoot the points at speed and circle back).
///
/// `cargo test -p shooter-sim --release --test handling traversal -- --nocapture` prints them.
#[test]
fn traversal_per_preset() {
    let loadout = |name| shooter_sim::robot::loadout(name).unwrap();
    let legged = [
        ("standard", (STANDARD, None)),
        ("warden", (loadout("warden"), None)),
        ("stalker", (loadout("stalker"), None)),
    ];
    for map in [MapId::ProvingCell, MapId::AssemblyWorks, MapId::Drydock] {
        let arena = map.arena();
        let route = traversal_route(&arena);
        println!(
            "{map}: a route of {} legs, {:.0} m",
            route.len() - 1,
            route_length(&route)
        );
        for build in legged {
            traverse(&arena, &route, build);
        }
    }
    let open = Arena {
        half_size: 6_000,
        spawns: Vec::new(),
        ..floor()
    };
    let course = [
        Vec3i::new(0, 0, -4_500),
        Vec3i::new(1_500, 0, -2_000),
        Vec3i::new(-1_500, 0, -500),
        Vec3i::new(1_500, 0, 1_000),
        Vec3i::new(-1_500, 0, 2_500),
        Vec3i::new(1_500, 0, 4_000),
        Vec3i::new(-1_000, 0, 4_500),
    ];
    println!(
        "open course: {} legs, {:.0} m",
        course.len() - 1,
        route_length(&course)
    );
    traverse(&open, &course, legged[0]);
    for build in [
        ("rover", (loadout("rover"), Some(false))),
        ("mini-tank", (loadout("mini-tank"), Some(false))),
    ] {
        traverse(&open, &course, build);
    }
}

fn through_door(name: &str, half_width: i32) -> [f32; 3] {
    let build = shooter_sim::robot::loadout(name).unwrap();
    let mut arena = floor();
    for x in [-(100 + half_width), 100 + half_width] {
        arena.pieces.push(shooter_sim::Piece::Block {
            center: Vec3i::new(x, 150, 0),
            half: Vec3i::new(100, 150, 200),
        });
    }
    arena.pieces.push(shooter_sim::Piece::Block {
        center: Vec3i::new(0, 150, 410),
        half: Vec3i::new(500, 150, 10),
    });
    let mut session = settled(arena, build, Handling::SIMULATION);
    for _ in 0..300 {
        session.tick(session.with_preset(0, keys(1, 0))).unwrap();
    }
    session.local().feet()
}

#[test]
fn build_spread_changes_clearance_but_every_drive_fits_a_ninety_cm_door() {
    for name in [
        "standard",
        "heavy",
        "interceptor",
        "rover",
        "steer-car",
        "bulwark",
        "mini-tank",
    ] {
        let [x, y, z] = through_door(name, 45);
        assert!(
            (358.0..=371.0).contains(&z) && x.abs() < 2. && y.abs() < 2.,
            "{name}: {x}, {y}, {z}"
        );
    }
    // A compact walker fits a 70 cm gap. A wide track base stops at its entrance.
    assert!(through_door("standard", 35)[2] > 368.);
    assert!(through_door("mini-tank", 35)[2] < -200.);
}

#[test]
fn glancing_contact_slides_past_the_corner_without_releasing_forward() {
    for name in ["standard", "rover", "mini-tank"] {
        let mut arena = floor();
        arena.spawn_yaw = 8192;
        arena.pieces.push(shooter_sim::Piece::Block {
            center: Vec3i::new(200, 150, -300),
            half: Vec3i::new(100, 150, 300),
        });
        let build = shooter_sim::robot::loadout(name).unwrap();
        let mut session = settled(arena, build, Handling::SIMULATION);
        let diagonal = Intent {
            yaw: 8192,
            ..keys(1, 0)
        };
        for tick in 1..=180 {
            session.tick(session.with_preset(0, diagonal)).unwrap();
            let [x, y, z] = session.local().feet();
            if tick == 60 {
                assert!(
                    (58.0..=71.0).contains(&x) && z < 0.,
                    "{name}: {x}, {y}, {z}"
                );
            }
            if tick == 180 {
                assert!(
                    x > 150. && z > 100. && y.abs() < 2.,
                    "{name}: {x}, {y}, {z}"
                );
            }
        }
    }
}

#[test]
fn a_robot_can_walk_out_of_the_gap_between_the_cradle_and_bridge() {
    let mut session = Session::new(Arena::assembly_works()).unwrap();
    // A recorded position touching the cradle, the adjacent arm base and the deck above.
    session.stand(0, [130.25, 79.497_33, -85.12]).unwrap();
    for _ in 0..60 {
        session.tick(keys(-1, 0)).unwrap();
    }
    assert!(
        session.local().feet()[1] < 1.0,
        "{:?}",
        session.local().feet()
    );
}

#[test]
fn boxed_in_drives_can_pivot_and_leave_without_backing_up() {
    for name in ["rover", "mini-tank"] {
        let mut arena = floor();
        arena.spawn_yaw = 8192;
        for (center, half) in [
            (Vec3i::new(310, 150, -300), Vec3i::new(10, 150, 500)),
            (Vec3i::new(300, 150, -290), Vec3i::new(500, 150, 10)),
        ] {
            arena
                .pieces
                .push(shooter_sim::Piece::Block { center, half });
        }
        let build = shooter_sim::robot::loadout(name).unwrap();
        let mut session = settled(arena, build, Handling::SIMULATION);
        let mut drive = |ticks, intent| {
            for _ in 0..ticks {
                session.tick(session.with_preset(0, intent)).unwrap();
            }
            session.local().feet()
        };
        let [x, _, z] = drive(100, keys(1, 0));
        assert!(
            (258.0..=271.0).contains(&x) && (-342.0..=-329.0).contains(&z),
            "{name}: {x}, {z}"
        );
        let [px, _, pz] = drive(31, keys(0, 1));
        assert!((px - x).hypot(pz - z) < 2., "{name}: {px}, {pz}");
        let [ex, _, ez] = drive(60, keys(1, 0));
        assert!(ex < x - 200. && ez < z - 200., "{name}: {ex}, {ez}");
    }
}
