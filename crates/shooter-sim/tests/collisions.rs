//! Collisions and physical debris (shooter#75, Atlas D2.i70.10; collision damage dropped by
//! shooter#251, D2.i251.1): nothing a robot runs into and no fall damages it (a ram, a wall at
//! speed, 60 m falls); a parent part broken (scripted damage) and its branch coming off as debris
//! that falls, collides and retires; the debris budget, exact continuation and the wire; a robot
//! dropping past a ledge despite its overhanging chassis (and a legless one staying
//! put); and a bounded multi-robot scene measuring active debris and update cost.
//!
//! `cargo test -p shooter-sim --test collisions`; the scene:
//! `cargo test --release -p shooter-sim --test collisions -- --ignored --nocapture`
// The platform's floats only check results here; the simulation uses libm (clippy.toml).
#![allow(clippy::disallowed_methods)]

use shooter_sim::damage::PartDamage;
use shooter_sim::mechanics::{
    DEBRIS_LIFETIME_TICKS, DebrisState, MAX_DEBRIS, Mechanics, placements,
};
use shooter_sim::physics::Vec3i;
use shooter_sim::robot::parts::{BATTERY, BEAM_LONG};
use shooter_sim::robot::{BETA, Face, PartId, RawMount, RawPart, STANDARD};
use shooter_sim::session::match_gravity;
use shooter_sim::wire::{decode_mechanics, decode_snapshot, encode_mechanics, encode_snapshot};
use shooter_sim::{Arena, Assembly, Event, Input, Intent, Piece, Rules, Session};

/// Facing +Z (yaw 0).
const NORTH: u16 = 0;

type Blows = Vec<(u8, PartId, i32)>;

/// An open floor 60 m across, with a wall across +Z when `wall` (its face at z = 500).
fn arena(wall: bool) -> Arena {
    Arena {
        half_size: 3_000,
        pieces: if wall {
            vec![Piece::Block {
                center: Vec3i::new(0, 400, 600),
                half: Vec3i::new(1_500, 400, 100),
            }]
        } else {
            Vec::new()
        },
        pads: Vec::new(),
        posts: Vec::new(),
        spawn: Vec3i::new(0, 0, -600),
        spawn_yaw: 0,
        spawns: Vec::new(),
        module_pads: Vec::new(),
        waypoints: Vec::new(),
        placements: Vec::new(),
        repair_anchors: Vec::new(),
        machinery: shooter_sim::machinery::Machinery::default(),
        stations: Vec::new(),
    }
}

/// `builds.len()` people in a match on [`arena`], each built as its build.
fn match_of(builds: &[Assembly], wall: bool) -> Session {
    let rules = Rules {
        slots: u8::try_from(builds.len()).unwrap(),
        bots: false,
        bot_presets: false,
        local: false,
        seed: 0,
        frag_limit: 0,
        time_limit_ticks: 0,
        intermission_ticks: 60,
        respawn_ticks: 600,
        handling: shooter_sim::handling::Handling::SIMULATION,
        balance: shooter_sim::balance::Balance::STANDARD,
        mode: shooter_sim::Mode::Deathmatch,
    };
    let mut session = Session::with_rules(arena(wall), rules).unwrap();
    for (slot, build) in builds.iter().enumerate() {
        let id = u32::try_from(slot).unwrap() + 1;
        assert_eq!(session.join(id).unwrap(), Some(u8::try_from(slot).unwrap()));
        session.fighters[slot].configured = *build;
        session
            .rebuild(u8::try_from(slot).unwrap(), *build)
            .unwrap();
    }
    session
}

/// `slot` stands facing `yaw` with its feet at `feet` (units): in the air when above the floor.
fn place(session: &mut Session, slot: u8, feet: [f32; 3], yaw: u16) {
    session.fighters[usize::from(slot)].intent.yaw = yaw;
    session.stand(slot, feet).unwrap();
}

/// One tick: each person keeps `intents[slot]`.
fn step(session: &mut Session, intents: &[Intent]) {
    for (slot, intent) in intents.iter().enumerate() {
        let id = u32::try_from(slot).unwrap() + 1;
        let ack = session.fighters[slot].ack;
        session.queue(
            id,
            Input {
                sequence: ack + 1,
                intent: *intent,
                view_tick: session.ticks(),
            },
        );
    }
    session.step().unwrap();
}

fn facing(yaw: u16) -> Intent {
    Intent {
        yaw,
        ..Intent::IDLE
    }
}

/// The blows of `events` by nobody (what collision damage was, shooter#251): victim, part, damage.
fn impacts(events: &[Event]) -> Blows {
    events
        .iter()
        .filter_map(|event| match *event {
            Event::Hit {
                victim,
                attacker: None,
                part,
                damage,
                ..
            } => Some((victim, part, damage)),
            _ => None,
        })
        .collect()
}

/// Runs `ticks` ticks of `intents`, collecting every blow by nobody.
fn run(session: &mut Session, intents: &[Intent], ticks: u32) -> Blows {
    let mut all = Vec::new();
    for _ in 0..ticks {
        step(session, intents);
        all.extend(impacts(&session.events));
    }
    all
}

/// The standard robot without its legs: the root chassis is its lowest part.
fn legless() -> Assembly {
    let mut candidate = STANDARD.candidate();
    candidate.parts.retain(|part| part.id != 5 && part.id != 6);
    BETA.validate(&candidate).unwrap()
}

/// The first leg socket, on the chassis' underside.
fn underside() -> u8 {
    STANDARD
        .candidate()
        .parts
        .iter()
        .find(|part| part.id == 5)
        .and_then(|part| part.mount)
        .unwrap()
        .socket
}

/// [`legless`] standing on a long beam (part 3, 60 health) with a battery (part 4, 20 kg) on the
/// beam's side near the chassis: the beam's foot is the lowest point.
fn pole() -> Assembly {
    let mut candidate = legless().candidate();
    candidate.parts.push(RawPart {
        id: 3,
        kind: BEAM_LONG.id.0,
        mount: Some(RawMount {
            parent: 0,
            socket: underside(),
            ..RawMount::default()
        }),
        modification: None,
    });
    candidate.parts.push(RawPart {
        id: 4,
        kind: BATTERY.id.0,
        mount: Some(RawMount {
            parent: 3,
            socket: BEAM_LONG.socket(Face::PosX, 0, 0).unwrap().0,
            ..RawMount::default()
        }),
        modification: None,
    });
    BETA.validate(&candidate).unwrap()
}

/// Two standard robots 6 m apart in the air, both facing north, driven broadside into each other
/// along X at `speed` (units a second) each; the blows over half a second.
fn ram(speed: f32) -> (Session, Blows) {
    let mut session = match_of(&[STANDARD, STANDARD], false);
    place(&mut session, 0, [-300.0, 100.0, 0.0], NORTH);
    place(&mut session, 1, [300.0, 100.0, 0.0], NORTH);
    session.launch(0, [speed, 0.0, 0.0]).unwrap();
    session.launch(1, [-speed, 0.0, 0.0]).unwrap();
    let blows = run(&mut session, &[facing(NORTH), facing(NORTH)], 30);
    (session, blows)
}

/// Drops `build` with its feet `height` units above the floor; the blows over `ticks`.
fn drop(build: Assembly, height: f32, ticks: u32) -> (Session, Blows) {
    let mut session = match_of(&[build], false);
    place(&mut session, 0, [0.0, height, 0.0], NORTH);
    let blows = run(&mut session, &[facing(NORTH)], ticks);
    (session, blows)
}

/// No collision damage (shooter#251, Atlas D2.i251.1): two robots rammed together at 30 m/s
/// each, a robot thrown into a wall at 30 m/s, a 60 m fall on its feet and one on its bare
/// chassis hurt nothing and kill nobody.
#[test]
fn nothing_a_robot_runs_into_and_no_fall_damages_it() {
    let (session, blows) = ram(3_000.0);
    assert!(blows.is_empty(), "{blows:?}");
    assert!(
        session
            .fighters
            .iter()
            .all(|fighter| fighter.parts == PartDamage::fresh(&STANDARD))
    );
    let mut session = match_of(&[STANDARD], true);
    place(&mut session, 0, [0.0, 150.0, 420.0], NORTH);
    session.launch(0, [0.0, 0.0, 3_000.0]).unwrap();
    let blows = run(&mut session, &[facing(NORTH)], 30);
    assert!(blows.is_empty(), "{blows:?}");
    for build in [STANDARD, legless()] {
        let (session, blows) = drop(build, 6_000.0, 240);
        assert!(blows.is_empty(), "{blows:?}");
        let fighter = &session.fighters[0];
        assert!(fighter.alive() && fighter.frags == 0);
        assert_eq!(fighter.parts, PartDamage::fresh(&build));
    }
}

/// [`pole`] standing, its beam (part 3) broken by scripted damage: the battery (part 4) hanging
/// from it comes off whole, as debris.
fn broken_pole() -> (Session, Vec<Event>) {
    let mut session = match_of(&[pole()], false);
    place(&mut session, 0, [0.0, 0.0, 0.0], NORTH);
    for _ in 0..30 {
        step(&mut session, &[facing(NORTH)]);
    }
    session.events.clear();
    session.damage_part(0, PartId(3), 1_000);
    let events = session.events.clone();
    (session, events)
}

#[test]
fn a_broken_parent_takes_its_branch_offline_and_the_branch_falls_as_debris() {
    let (mut session, events) = broken_pole();
    // The beam breaks; the battery hanging from it comes off whole and stays a physical body.
    assert!(events.contains(&Event::Detached {
        slot: 0,
        part: PartId(3),
        destroyed: true,
    }));
    assert!(events.contains(&Event::Detached {
        slot: 0,
        part: PartId(4),
        destroyed: false,
    }));
    step(&mut session, &[facing(NORTH)]);
    let fighter = &session.fighters[0];
    assert!(fighter.alive());
    let battery = fighter
        .build
        .parts()
        .iter()
        .position(|part| part.id == PartId(4))
        .unwrap();
    assert!(!fighter.parts.attached(battery), "offline with its parent");
    assert!(fighter.parts.health()[battery] > 0, "but not destroyed");
    let debris = session.mechanics.debris();
    assert_eq!(debris.len(), 1);
    assert_eq!((debris[0].slot, debris[0].part), (0, PartId(4)));
    // It falls, collides with the floor (and the robot) and comes to rest on it, then retires
    // deterministically: after lying still a second, at the latest at the end of its lifetime.
    let half = placements(&pole())
        .iter()
        .find(|placement| placement.part == PartId(4))
        .unwrap()
        .half_extents;
    let thinnest = half.iter().copied().fold(f32::MAX, f32::min);
    let mut lowest = f32::MAX;
    let mut ticks = 0;
    while let Some(piece) = session.mechanics.debris().first().copied() {
        lowest = lowest.min(piece.motion.pose.position[1]);
        step(&mut session, &[facing(NORTH)]);
        ticks += 1;
        assert!(ticks <= u32::from(DEBRIS_LIFETIME_TICKS) + 1, "it retires");
    }
    assert!(lowest >= thinnest - 2.0, "it lies on the floor: {lowest}");
    assert!(lowest < 40.0, "it fell to the floor: {lowest}");
    println!("the battery's debris retired after {ticks} ticks");
    assert!(session.fighters[0].alive());
}

#[test]
fn debris_stays_within_its_budget_oldest_first_and_continues_exactly() {
    // 20 standard robots in a row, each losing its four weapons whole (each at least 12 kg
    // becomes debris) a tick apart.
    let statics = arena(false).statics();
    let mut mechanics = Mechanics::for_match(&statics, match_gravity()).unwrap();
    for slot in 0..20u8 {
        let x = f32::from(slot) * 200.0 - 2_000.0;
        mechanics
            .spawn_at(slot, STANDARD, [x, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0])
            .unwrap();
    }
    let weapons: u32 = (4..8).map(|index| 1 << index).sum();
    let mut most = 0;
    for slot in 0..20u8 {
        mechanics.break_off(slot, weapons, weapons).unwrap();
        mechanics.step(&[]).unwrap();
        most = most.max(mechanics.debris().len());
        assert!(mechanics.debris().len() <= MAX_DEBRIS);
    }
    assert_eq!(most, MAX_DEBRIS);
    // The newest are kept: the last robot's pieces are there, the first's retired.
    let slots: Vec<u8> = mechanics.debris().iter().map(|piece| piece.slot).collect();
    assert!(slots.contains(&19) && !slots.contains(&0), "{slots:?}");
    // A world restored from the state (a client's, a replay's) continues bit for bit, debris and
    // all, through the pieces' landing and retirement.
    let state = decode_mechanics(&encode_mechanics(&mechanics.state())).unwrap();
    assert_eq!(state, mechanics.state());
    let mut copy = Mechanics::restore_for_match(&statics, match_gravity(), &state).unwrap();
    for _ in 0..400 {
        for world in [&mut mechanics, &mut copy] {
            world.retire_debris().unwrap();
            world.step(&[]).unwrap();
        }
        assert_eq!(copy.state(), mechanics.state());
    }
    assert!(mechanics.debris().is_empty(), "all retired");
}

#[test]
fn debris_travels_in_snapshots_and_replays_exactly() {
    let play = || {
        let (mut session, _) = broken_pole();
        let mut snapshots = Vec::new();
        for _ in 0..200 {
            step(&mut session, &[facing(NORTH)]);
            snapshots.push(encode_snapshot(&session.snapshot()));
        }
        snapshots
    };
    let first = play();
    assert_eq!(first, play(), "the same match replays bit for bit");
    let with_debris = first
        .iter()
        .map(|bytes| decode_snapshot(bytes).unwrap())
        .find(|snapshot| !snapshot.debris.is_empty())
        .expect("a snapshot carries the debris");
    assert_eq!(
        decode_snapshot(&encode_snapshot(&with_debris)).unwrap(),
        with_debris
    );
    // A predictor put among the host's pieces holds them exactly.
    let mut predictor = match_of(&[pole()], false);
    predictor.place_debris(&with_debris.debris).unwrap();
    assert_eq!(predictor.mechanics.debris(), &with_debris.debris[..]);
    // Malformed debris is refused: past the budget, not finite, without mass.
    let mut many = with_debris.clone();
    many.debris = vec![with_debris.debris[0]; MAX_DEBRIS + 1];
    assert!(decode_snapshot(&encode_snapshot(&many)).is_err());
    let mut broken = with_debris.clone();
    broken.debris[0].motion.velocity[0] = f32::NAN;
    assert!(decode_snapshot(&encode_snapshot(&broken)).is_err());
    let mut massless: DebrisState = with_debris.debris[0];
    massless.piece.mass = 0.0;
    broken.debris = vec![massless];
    assert!(decode_snapshot(&encode_snapshot(&broken)).is_err());
}

/// 12 robots in a ring on the greybox floor lose their four weapons (whole) once a second and
/// are rebuilt whole half a second later, with the lost weapons left as debris or not; every
/// tick is timed whole (lifecycle rebuilds, retirements and the step). Prints the active debris
/// and the cost; asserts only the budget.
#[test]
#[ignore = "a measured scene: run with --release --ignored --nocapture"]
fn twelve_robots_shedding_debris_a_tick() {
    use std::time::Instant;
    let statics = Arena::greybox().statics();
    let ring = |slot: u8| {
        let angle = f32::from(slot) * std::f32::consts::TAU / 12.0;
        [angle.cos() * 800.0, 0.0, angle.sin() * 800.0]
    };
    let weapons: u32 = (4..8).map(|index| 1 << index).sum();
    let run = |debris: bool| {
        let mut mechanics = Mechanics::for_match(&statics, match_gravity()).unwrap();
        for slot in 0..12u8 {
            mechanics
                .spawn_at(slot, STANDARD, ring(slot), [0.0, 0.0, 0.0, 1.0])
                .unwrap();
        }
        let (mut total, mut worst, mut active, mut peak) = (0.0f64, 0.0f64, 0usize, 0usize);
        let ticks = 1_200u32;
        for tick in 0..ticks {
            let started = Instant::now();
            let phase = u8::try_from(tick % 60).unwrap();
            if phase < 12 {
                let intact = if debris { weapons } else { 0 };
                mechanics.break_off(phase, weapons, intact).unwrap();
            } else if (30..42).contains(&phase) {
                let slot = phase - 30;
                mechanics.despawn(slot).unwrap();
                mechanics
                    .spawn_at(slot, STANDARD, ring(slot), [0.0, 0.0, 0.0, 1.0])
                    .unwrap();
            }
            mechanics.retire_debris().unwrap();
            mechanics.step(&[]).unwrap();
            let spent = started.elapsed().as_secs_f64() * 1_000.0;
            total += spent;
            worst = worst.max(spent);
            active += mechanics.debris().len();
            peak = peak.max(mechanics.debris().len());
            assert!(mechanics.debris().len() <= MAX_DEBRIS);
        }
        #[allow(clippy::cast_precision_loss)]
        let mean = active as f64 / f64::from(ticks);
        (total / f64::from(ticks), worst, mean, peak)
    };
    let (bare, bare_worst, _, _) = run(false);
    let (shed, shed_worst, mean, peak) = run(true);
    println!(
        "12 robots shedding 4 weapons a second each: {bare:.3} ms/tick (worst {bare_worst:.3}) \
         with the weapons shattered; {shed:.3} ms/tick (worst {shed_worst:.3}) with them as \
         debris, {mean:.1} pieces active on average, {peak} at most (budget {MAX_DEBRIS})"
    );
}

/// The interactions with field repair (shooter#61), module drops (shooter#62) and breakable
/// placeables (shooter#60).
mod interactions {
    use super::*;
    use shooter_sim::arena_kit::{self, Module, Placement, Turn};
    use shooter_sim::scenery::PlaceableState;
    use shooter_sim::{ArenaModule, Carried};

    #[test]
    fn a_carrier_killed_by_nobody_drops_its_module() {
        let mut session = match_of(&[legless()], false);
        place(&mut session, 0, [0.0, 0.0, 0.0], NORTH);
        session.fighters[0].carried = Some(Carried {
            module: ArenaModule::Thrusters,
            uses_left: 3,
        });
        step(&mut session, &[facing(NORTH)]);
        // Its root chassis broken by scripted damage (collision damage is gone, shooter#251).
        session.damage_part(0, PartId(0), 10_000);
        assert!(!session.fighters[0].alive(), "the blow killed it");
        assert_eq!(session.drops.len(), 1, "{:?}", session.drops);
        assert_eq!(session.drops[0].carried.module, ArenaModule::Thrusters);
        assert_eq!(session.drops[0].from, 0);
    }

    #[test]
    fn debris_on_a_crate_falls_when_the_crate_breaks() {
        let placements = vec![Placement::new(Module::Crate, [0, 0, 0], Turn::None).destructible()];
        let mut arena = arena(false);
        arena.pieces = arena_kit::pieces(&placements);
        arena.placements = placements;
        let rules = Rules {
            slots: 1,
            bots: false,
            bot_presets: false,
            local: false,
            seed: 0,
            frag_limit: 0,
            time_limit_ticks: 0,
            intermission_ticks: 60,
            respawn_ticks: 600,
            handling: shooter_sim::handling::Handling::SIMULATION,
            balance: shooter_sim::balance::Balance::STANDARD,
            mode: shooter_sim::Mode::Deathmatch,
        };
        let mut session = Session::with_rules(arena, rules).unwrap();
        // A battery's worth of debris dropped onto the crate (80 units tall).
        let (mut host, _) = broken_pole();
        step(&mut host, &[facing(NORTH)]);
        let mut piece = host.mechanics.debris()[0];
        piece.motion.pose.position = [0.0, 200.0, 0.0];
        piece.motion.velocity = [0.0; 3];
        piece.motion.angular_velocity = [0.0; 3];
        session.place_debris(&[piece]).unwrap();
        for _ in 0..40 {
            session.step().unwrap();
        }
        let on_crate = session.mechanics.debris()[0].motion.pose.position[1];
        assert!(on_crate > 80.0, "it lies on the crate: {on_crate}");
        // The crate breaks: the world is rebuilt on the broken pieces with the debris kept.
        session
            .adopt_scenery(&[PlaceableState { id: 0, health: 0 }])
            .unwrap();
        assert_eq!(session.mechanics.debris().len(), 1);
        let mut lowest = on_crate;
        for _ in 0..40 {
            session.step().unwrap();
            if let Some(piece) = session.mechanics.debris().first() {
                lowest = lowest.min(piece.motion.pose.position[1]);
            }
        }
        assert!(lowest < on_crate - 20.0, "{on_crate} -> {lowest}");
    }
}

/// One robot on an open floor with a 1.6 m block (2 m by 1.2 m, its north face at z = 60): the
/// drydock's generator, where a bot once came to hang on the lip by its guns for good.
fn by_a_block(build: Assembly) -> Session {
    let mut session = match_of(&[build], false);
    let mut arena = arena(false);
    arena.pieces = vec![Piece::Block {
        center: Vec3i::new(0, 80, 0),
        half: Vec3i::new(100, 80, 60),
    }];
    let rules = session.rules;
    session = Session::with_rules(arena, rules).unwrap();
    assert_eq!(session.join(1).unwrap(), Some(0));
    session.fighters[0].configured = build;
    session.rebuild(0, build).unwrap();
    session
}

/// Facing -Z (yaw a half turn).
const SOUTH: u16 = 32_768;

#[test]
fn overhanging_parts_cannot_suspend_a_robot_on_a_ledge() {
    let mut session = by_a_block(STANDARD);
    place(&mut session, 0, [0.0, 40.0, 90.0], SOUTH);
    run(&mut session, &[facing(SOUTH)], 120);
    let fighter = &session.fighters[0];
    let landed = fighter.feet();
    assert!(fighter.stance.as_ref().unwrap().footing.feet);
    assert!(landed[1].abs() < 2., "{landed:?}");
    assert!((landed[2] - 90.).abs() < 2., "{landed:?}");
    let back = Intent {
        forward: -1,
        ..facing(SOUTH)
    };
    run(&mut session, &[back], 120);
    run(&mut session, &[facing(SOUTH)], 30);
    let fighter = &session.fighters[0];
    let footing = fighter.stance.as_ref().unwrap().footing;
    assert!(footing.feet, "{footing:?} at {:?}", fighter.feet());
    assert!(fighter.feet()[1].abs() < 5.0, "{:?}", fighter.feet());
    assert!(
        fighter.feet()[2] > landed[2] + 50.0,
        "{landed:?} -> {:?}",
        fighter.feet()
    );
}

#[test]
fn a_legless_robot_resting_on_its_body_stays_put_when_steered() {
    // Without its legs nothing walks it: steered at the lip or lying on the floor, it stays

    let steer = Intent {
        forward: -1,
        strafe: 1,
        ..facing(SOUTH)
    };
    for feet in [[0.0, 40.0, 90.0], [0.0, 0.0, 400.0]] {
        let mut session = by_a_block(legless());
        place(&mut session, 0, feet, SOUTH);
        run(&mut session, &[facing(SOUTH)], 240);
        let rest = session.fighters[0].feet();
        run(&mut session, &[steer], 120);
        let moved = session.fighters[0].feet();
        let drift = (moved[0] - rest[0]).hypot(moved[2] - rest[2]);
        assert!(drift < 5.0, "{rest:?} -> {moved:?}");
    }
}

#[test]
fn a_wide_robot_slides_past_a_walker_without_interlocking() {
    for (name, walker, separation) in [
        ("mini-tank", STANDARD, 70.0),
        ("bulwark", STANDARD, 68.0),
        ("bulwark", shooter_sim::robot::STARTER, 68.0),
    ] {
        let mut world = Mechanics::for_match(&arena(false).statics(), match_gravity()).unwrap();
        let tracked = shooter_sim::robot::loadout(name).unwrap();
        let upright = [0.0, 0.0, 0.0, 1.0];
        world
            .spawn_at(0, tracked, [-300.0, 0.0, 0.0], upright)
            .unwrap();
        world.spawn_at(1, walker, [0.0; 3], upright).unwrap();
        let mut closest = f32::MAX;
        for _ in 0..100 {
            world.drive(0, [500.0, 0.0, 0.0], [0.0; 3]).unwrap();
            world.step(&[]).unwrap();
            let [x, _, z] = world.root(0).unwrap().position;
            let [other_x, _, other_z] = world.root(1).unwrap().position;
            closest = closest.min((x - other_x).hypot(z - other_z));
        }
        assert!(
            (separation - 0.1..separation + 2.0).contains(&closest),
            "{name} separation {closest} (expected {separation})"
        );
        assert!(world.root(0).unwrap().position[0] > 300.0);
    }
}
