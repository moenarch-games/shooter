//! Liquids (`shooter_sim::liquids`): the fuel gun and the acid sprayer pour droplets on an arc
//! that comes down where the reticle points; on the floor liquid is a shallow fluid that spreads
//! to a film, stops at walls, pours off ledges and runs down ramps; fuel refuels a teammate,
//! soaks anyone else, slides robots and burns; acid eats hard and its sprayer is a special
//! weapon with one sealed tank, found on its pad and never built. The wire carries all of it.
// The platform's floats only check results here; the simulation uses libm (clippy.toml).
#![allow(clippy::disallowed_methods)]

use shooter_sim::liquids::{self, Liquid, NOBODY};
use shooter_sim::physics::{RampRise, Vec3i};
use shooter_sim::robot::parts::{ACID_SPRAYER, FUEL_GUN};
use shooter_sim::robot::{BETA, PartId, STANDARD};
use shooter_sim::weapons::{Triggers, Weapon};
use shooter_sim::wire::{decode_snapshot, encode_snapshot};
use shooter_sim::{
    Arena, ArenaModule, Assembly, Event, Input, Intent, Mode, ModulePad, Rules, Session, Spawn,
    aim, arena::Piece,
};

const PEOPLE: [u32; 3] = [1, 2, 3];
/// The standard build's shotgun, high on its front: the part the tests turn into a liquid gun.
const GUN: u8 = 10;

fn arena(pieces: Vec<Piece>, module_pads: Vec<ModulePad>) -> Arena {
    Arena {
        half_size: 2_000,
        pieces,
        pads: Vec::new(),
        posts: Vec::new(),
        spawn: Vec3i::new(0, 0, -600),
        spawn_yaw: 0,
        spawns: vec![Spawn {
            feet: Vec3i::new(0, 0, 600),
            yaw: 32_768,
        }],
        module_pads,
        waypoints: Vec::new(),
        placements: Vec::new(),
        repair_anchors: Vec::new(),
        stations: Vec::new(),
        machinery: Default::default(),
    }
}

/// The standard build with its shotgun turned into `gun`.
fn armed(gun: shooter_sim::robot::PartType) -> Assembly {
    let mut build = STANDARD.candidate();
    build
        .parts
        .iter_mut()
        .find(|part| part.id == GUN)
        .unwrap()
        .kind = gun.id.0;
    BETA.validate(&build).unwrap()
}

/// People in slots 0.. on `arena` in `mode`, built as `builds`, standing at `at`.
fn session(arena: Arena, mode: Mode, builds: &[Assembly], at: &[[f32; 3]]) -> Session {
    let rules = Rules {
        slots: u8::try_from(builds.len()).unwrap(),
        bots: false,
        local: false,
        seed: 0,
        frag_limit: 0,
        time_limit_ticks: 0,
        intermission_ticks: 60,
        respawn_ticks: 30,
        handling: shooter_sim::handling::Handling::SIMULATION,
        mode,
    };
    let mut session = Session::with_rules(arena, rules).unwrap();
    for (slot, build) in builds.iter().enumerate() {
        session.join(PEOPLE[slot]).unwrap();
        session.fighters[slot].configured = *build;
        session
            .rebuild(u8::try_from(slot).unwrap(), *build)
            .unwrap();
        session
            .stand(u8::try_from(slot).unwrap(), at[slot])
            .unwrap();
    }
    for _ in 0..10 {
        step(&mut session, &[]);
    }
    session
}

fn step(session: &mut Session, intents: &[Intent]) {
    for slot in 0..session.fighters.len() {
        let intent = intents.get(slot).copied().unwrap_or(Intent::IDLE);
        let sequence = session.fighters[slot].ack + 1;
        let view_tick = session.ticks();
        session.queue(
            PEOPLE[slot],
            Input {
                sequence,
                intent,
                view_tick,
            },
        );
    }
    session.step().unwrap();
}

/// Slot 0's intent with its reticle on `target` (units), its liquid gun's trigger held.
fn pouring_at(session: &Session, target: [f32; 3]) -> Intent {
    let (yaw, pitch) = aim::at(Some(&session.world), session.fighters[0].eye(), target);
    Intent {
        yaw,
        pitch,
        triggers: [PartId(GUN)].into_iter().collect::<Triggers>(),
        ..Intent::IDLE
    }
}

/// The volume-weighted centre of the pools' blobs (units, x and z) and their volume.
fn centroid(session: &Session) -> ([f32; 2], u64) {
    let mut sum = [0.0f64; 2];
    let mut total = 0u64;
    for blob in &session.liquids.blobs {
        let [x, _, z] = blob.position_units();
        let volume = u64::from(blob.volume());
        sum[0] += f64::from(x) * volume as f64;
        sum[1] += f64::from(z) * volume as f64;
        total += volume;
    }
    let total_f = total.max(1) as f64;
    (
        [(sum[0] / total_f) as f32, (sum[1] / total_f) as f32],
        total,
    )
}

fn chassis_center(session: &Session, slot: usize) -> [f32; 3] {
    let fighter = &session.fighters[slot];
    let index = fighter
        .build
        .parts()
        .iter()
        .position(|part| part.id == PartId(0))
        .unwrap();
    fighter.hitboxes().get(index).unwrap().center
}

#[test]
fn a_fuel_stream_comes_down_where_the_reticle_points_and_costs_the_robots_own_fuel() {
    let mut session = session(
        arena(Vec::new(), Vec::new()),
        Mode::Deathmatch,
        &[armed(FUEL_GUN)],
        &[[0.0, 0.0, -600.0]],
    );
    let fuel = session.fighters[0].fuel;
    for target in [[0.0, 0.0, 300.0], [-500.0, 0.0, 0.0]] {
        session.liquids.clear();
        for _ in 0..20 {
            let intent = pouring_at(&session, target);
            step(&mut session, &[intent]);
        }
        for _ in 0..60 {
            step(&mut session, &[]);
        }
        let ([x, z], total) = centroid(&session);
        assert!(total > 0, "{target:?}: nothing landed");
        let miss = (x - target[0]).hypot(z - target[2]);
        assert!(miss < 120.0, "{target:?}: the pool lies at {x}, {z}");
    }
    assert!(session.fighters[0].fuel <= fuel - 40 * liquids::FUEL_PER_TICK);
}

#[test]
fn a_pool_spreads_to_a_film_with_momentum_and_keeps_its_volume() {
    let mut session = session(
        arena(Vec::new(), Vec::new()),
        Mode::Deathmatch,
        &[STANDARD],
        &[[0.0, 0.0, -1_500.0]],
    );
    let poured = 400_000;
    session.liquids.deposit(
        &session.world,
        |body| body.0 < 1_000,
        [0.0, 0.0, 0.0],
        Liquid::Fuel,
        poured,
        [0; 3],
        NOBODY,
    );
    let reach = |session: &Session| {
        session
            .liquids
            .blobs
            .iter()
            .map(|blob| {
                let [x, _, z] = blob.position_units();
                x.hypot(z)
            })
            .fold(0.0f32, f32::max)
    };
    let landed = reach(&session);
    for _ in 0..240 {
        step(&mut session, &[]);
    }
    let (_, total) = centroid(&session);
    let spread = reach(&session);
    assert!(
        spread > landed + 60.0,
        "it spread from {landed} to {spread}"
    );
    // Evaporation takes a little; nothing else is lost.
    assert!(total > u64::from(poured) * 8 / 10, "{total} of {poured}");
    // A film stops spreading: nothing ran off across the arena, and it is no grid.
    assert!(spread < 600.0, "{spread}");
    for blob in &session.liquids.blobs {
        assert!(blob.volume() <= liquids::BLOB_MAX, "{blob:?}");
    }
    let off_grid = session
        .liquids
        .blobs
        .iter()
        .filter(|blob| blob.position[0] % (40 * 256) != 0 && blob.position[2] % (40 * 256) != 0)
        .count();
    assert!(off_grid * 2 > session.liquids.blobs.len());
    // A stream's momentum carries its pool the way it was going.
    let mut pushed = session.liquids.clone();
    pushed.clear();
    std::mem::swap(&mut session.liquids, &mut pushed);
    session.liquids.deposit(
        &session.world,
        |body| body.0 < 1_000,
        [0.0, 0.0, 0.0],
        Liquid::Fuel,
        poured,
        [liquids::STREAM_SPEED, 0, 0],
        NOBODY,
    );
    for _ in 0..60 {
        step(&mut session, &[]);
    }
    let ([x, _], _) = centroid(&session);
    assert!(x > 15.0, "the pushed pool's centre: {x}");
}

#[test]
fn a_wall_holds_liquid_back_and_a_ledge_pours_it_down() {
    let wall = Piece::Block {
        center: Vec3i::new(100, 100, 0),
        half: Vec3i::new(10, 100, 400),
    };
    let deck = Piece::Block {
        center: Vec3i::new(-500, 50, 0),
        half: Vec3i::new(200, 50, 200),
    };
    let mut session = session(
        arena(vec![wall, deck], Vec::new()),
        Mode::Deathmatch,
        &[STANDARD],
        &[[0.0, 0.0, -1_500.0]],
    );
    for (at, floor) in [([40.0, 0.0, 0.0], 0.0), ([-650.0, 100.0, 0.0], 100.0)] {
        session.liquids.deposit(
            &session.world,
            |body| body.0 < 1_000,
            at,
            Liquid::Fuel,
            300_000,
            [0; 3],
            NOBODY,
        );
        assert!(session.liquids.under([at[0], floor, at[2]]).is_some());
    }
    let mut below = false;
    for _ in 0..360 {
        step(&mut session, &[]);
        for blob in &session.liquids.blobs {
            let [x, y, _] = blob.position_units();
            assert!(x < 100.0, "past the wall: {blob:?}");
            below |= y.abs() < 1.0 && x < -700.0;
        }
    }
    assert!(below, "nothing poured off the deck's edge");
    assert!(
        session
            .liquids
            .blobs
            .iter()
            .any(|blob| (blob.position_units()[1] - 100.0).abs() < 1.0),
        "the deck kept its film"
    );
}

#[test]
fn a_puddle_runs_down_a_ramp() {
    let ramp = Piece::Ramp {
        center: Vec3i::new(0, 50, 0),
        half: Vec3i::new(400, 50, 200),
        rises: RampRise::PosX,
    };
    let mut session = session(
        arena(vec![ramp], Vec::new()),
        Mode::Deathmatch,
        &[STANDARD],
        &[[0.0, 0.0, -1_500.0]],
    );
    let top = session
        .world
        .cast_ray([200.0, 300.0, 0.0], [0.0, -400.0, 0.0], |body| {
            body.0 < 1_000
        })
        .unwrap();
    let at = [200.0, 300.0 - 400.0 * top.fraction, 0.0];
    session.liquids.deposit(
        &session.world,
        |body| body.0 < 1_000,
        at,
        Liquid::Fuel,
        300_000,
        [0; 3],
        NOBODY,
    );
    for _ in 0..240 {
        step(&mut session, &[]);
    }
    let ([x, _], total) = centroid(&session);
    assert!(total > 0);
    assert!(x < 60.0, "it stayed up the ramp at {x}");
}

/// How far slot 0 slides (units) in the half second after it stops walking, having walked for
/// a second.
fn coast(session: &mut Session) -> f32 {
    let walk = Intent {
        forward: 1,
        ..Intent::IDLE
    };
    for _ in 0..60 {
        let intent = session.with_preset(0, walk);
        step(session, &[intent]);
    }
    let at = session.fighters[0].feet();
    for _ in 0..30 {
        step(session, &[]);
    }
    let now = session.fighters[0].feet();
    (now[0] - at[0]).hypot(now[2] - at[2])
}

#[test]
fn a_slick_slides_a_robot_on() {
    let dry = coast(&mut session(
        arena(Vec::new(), Vec::new()),
        Mode::Deathmatch,
        &[STANDARD],
        &[[0.0, 0.0, -1_200.0]],
    ));
    let mut wet = session(
        arena(Vec::new(), Vec::new()),
        Mode::Deathmatch,
        &[STANDARD],
        &[[0.0, 0.0, -1_200.0]],
    );
    // A lane of fuel 3 m wide and 13 m long ahead of it, within the most blobs.
    for x in (-3..=3).map(|x| x as f32 * 45.0) {
        for z in (-32..=0).map(|z| z as f32 * 40.0) {
            wet.liquids.deposit(
                &wet.world,
                |body| body.0 < 1_000,
                [x, 0.0, z],
                Liquid::Fuel,
                12_000,
                [0; 3],
                NOBODY,
            );
        }
    }
    let slid = coast(&mut wet);
    assert!(slid > dry * 3.0 + 40.0, "dry {dry}, on the slick {slid}");
}

#[test]
fn fuel_refuels_a_teammate_and_soaks_an_enemy() {
    // Teams by slot: 0 and 2 against 1.
    let mut session = session(
        arena(Vec::new(), Vec::new()),
        Mode::ControlPoint,
        &[armed(FUEL_GUN), STANDARD, STANDARD],
        &[
            [0.0, 0.0, -600.0],
            [500.0, 0.0, 200.0],
            [-500.0, 0.0, 200.0],
        ],
    );
    session.fighters[2].fuel = 0;
    let mut refueled = 0;
    for _ in 0..60 {
        let intent = pouring_at(&session, chassis_center(&session, 2));
        step(&mut session, &[intent]);
        refueled += session
            .events
            .iter()
            .filter_map(|event| match *event {
                Event::Refueled {
                    slot: 2,
                    by: 0,
                    fuel,
                } => Some(fuel),
                _ => None,
            })
            .sum::<u32>();
    }
    assert!(refueled > 20_000, "{refueled}");
    assert_eq!(session.fighters[2].fuel, refueled);
    let enemy_fuel = session.fighters[1].fuel;
    for _ in 0..60 {
        let intent = pouring_at(&session, chassis_center(&session, 1));
        step(&mut session, &[intent]);
    }
    assert!(
        session.fighters[1].soak > 10_000,
        "{}",
        session.fighters[1].soak
    );
    assert_eq!(session.fighters[1].fuel, enemy_fuel);
    // Soaked, its feet are oily.
    assert!(
        session
            .liquids
            .grip([5_000.0, 0.0, 5_000.0], session.fighters[1].soak)
            < 1_000
    );
}

#[test]
fn fire_runs_across_a_slick_and_burns_a_soaked_robot() {
    let mut session = session(
        arena(Vec::new(), Vec::new()),
        Mode::Deathmatch,
        &[STANDARD, STANDARD],
        &[[0.0, 0.0, -1_500.0], [300.0, 0.0, 0.0]],
    );
    for x in (-10..=10).map(|x| x as f32 * 40.0) {
        session.liquids.deposit(
            &session.world,
            |body| body.0 < 1_000,
            [x, 0.0, 0.0],
            Liquid::Fuel,
            40_000,
            [0; 3],
            NOBODY,
        );
    }
    session.fighters[1].soak = liquids::SOAK_MAX;
    let health = session.fighters[1].chassis_health();
    assert!(session.liquids.ignite([-400.0, 0.0, 0.0], 30.0));
    let mut reached = false;
    let mut lit = false;
    for _ in 0..240 {
        step(&mut session, &[]);
        reached |= session
            .liquids
            .blobs
            .iter()
            .any(|blob| blob.burning() && blob.position_units()[0] > 200.0);
        lit |= session.fighters[1].burning > 0;
    }
    assert!(reached, "the fire never crossed the slick");
    assert!(lit, "the soaked robot in it never caught");
    assert!(session.fighters[1].chassis_health() < health);
    assert!(session.fighters[1].soak < liquids::SOAK_MAX);
}

#[test]
fn acid_eats_hard_pools_and_eats_what_stands_in_it() {
    let mut session = session(
        arena(Vec::new(), Vec::new()),
        Mode::Deathmatch,
        &[armed(ACID_SPRAYER), STANDARD],
        &[[0.0, 0.0, -600.0], [0.0, 0.0, 400.0]],
    );
    let health = session.fighters[1].chassis_health();
    for _ in 0..60 {
        let intent = pouring_at(&session, chassis_center(&session, 1));
        step(&mut session, &[intent]);
    }
    let lost = health - session.fighters[1].chassis_health();
    assert!(lost >= 60, "a second of acid took {lost}");
    // What runs off it pools under it and keeps eating its lowest parts.
    for _ in 0..40 {
        step(&mut session, &[]);
    }
    let feet = session.fighters[1].feet();
    assert!(
        session
            .liquids
            .under(feet)
            .is_some_and(|cell| cell.corrosive())
    );
    let parts = session.fighters[1].parts;
    for _ in 0..30 {
        step(&mut session, &[]);
    }
    assert_ne!(session.fighters[1].parts, parts);
}

#[test]
fn an_acid_sprayer_pours_one_sealed_tank_then_falls_off() {
    let mut session = session(
        arena(Vec::new(), Vec::new()),
        Mode::Deathmatch,
        &[armed(ACID_SPRAYER)],
        &[[0.0, 0.0, -600.0]],
    );
    let mut spent = false;
    for _ in 0..u32::from(liquids::ACID_TANK_TICKS) + 5 {
        session.fighters[0].energy = session.fighters[0].pool().capacity;
        let intent = pouring_at(&session, [0.0, 0.0, 400.0]);
        step(&mut session, &[intent]);
        spent |= session.events.contains(&Event::ModuleSpent {
            slot: 0,
            module: ArenaModule::AcidSprayer,
        });
    }
    assert!(spent);
    assert_eq!(session.fighters[0].build.special(), None);
    assert!(session.salvage.is_empty(), "a spent sprayer leaves nothing");
}

#[test]
fn the_acid_pad_mounts_a_sprayer_and_no_build_can_choose_one() {
    let pad = ModulePad {
        center: Vec3i::new(0, 0, 0),
        module: ArenaModule::AcidSprayer,
    };
    let mut session = session(
        arena(Vec::new(), vec![pad]),
        Mode::Deathmatch,
        &[STANDARD],
        &[[0.0, 0.0, -600.0]],
    );
    // A person cannot choose it.
    assert!(session.configure(PEOPLE[0], armed(ACID_SPRAYER)));
    assert_eq!(session.fighters[0].configured, STANDARD);
    assert!(
        !shooter_sim::robot::BETA
            .parts
            .iter()
            .filter(|kind| kind.special)
            .any(|kind| kind.points > 0),
        "a special part costs no build points"
    );
    session.stand(0, [0.0, 0.0, 0.0]).unwrap();
    step(&mut session, &[]);
    let part = session.fighters[0].build.special().expect("mounted");
    assert_eq!(session.fighters[0].arsenal.held.part, part);
    assert_eq!(session.fighters[0].arsenal.held.weapon, Weapon::AcidSprayer);
    assert!(session.fighters[0].carried.is_none());
    // Its pad is empty until it comes back.
    assert!(!session.pickups[0].ready());
}

#[test]
fn snapshots_carry_the_liquids_and_the_soak_exactly() {
    let mut session = session(
        arena(Vec::new(), Vec::new()),
        Mode::Deathmatch,
        &[armed(FUEL_GUN), STANDARD],
        &[[0.0, 0.0, -600.0], [0.0, 0.0, 400.0]],
    );
    let mut flowing = false;
    for tick in 0..150 {
        let intent = pouring_at(&session, chassis_center(&session, 1));
        step(&mut session, &[intent]);
        flowing |= session
            .liquids
            .blobs
            .iter()
            .any(|blob| blob.velocity != [0; 2]);
        if tick % 15 == 14 {
            let snapshot = session.snapshot();
            assert!(!snapshot.liquids.is_empty());
            assert_eq!(
                decode_snapshot(&encode_snapshot(&snapshot)).unwrap(),
                snapshot
            );
        }
    }
    let snapshot = session.snapshot();
    assert!(snapshot.fighters[1].soak > 0);
    assert!(flowing, "the pool under it never flowed");
}
