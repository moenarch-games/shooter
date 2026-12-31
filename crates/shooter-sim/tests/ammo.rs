//! Typed ammunition (`shooter_sim::ammo`, Atlas D2.i185.1, shooter#185): the fed weapons take one
//! round of their type a granted shot and none when refused, unfed weapons and the blade take
//! none, every copy draws on one pool, a lost magazine takes its share, the wrong ammunition
//! feeds nothing, a dead robot drops what it held and the living take what fits (the nearest
//! first), and the wire, a predictor and a replay carry it.
// The platform's floats only check results here; the simulation uses libm (clippy.toml).
#![allow(clippy::disallowed_methods)]

use shooter_sim::aim;
use shooter_sim::ammo::{AmmoDrop, DROP_LIFETIME_TICKS, capacity};
use shooter_sim::physics::Vec3i;
use shooter_sim::robot::parts::ROCKET_RACK;
use shooter_sim::robot::{
    Ammo, BETA, Face, HEAVY, PartId, ROCKET_POD, RawMount, RawPart, STANDARD,
};
use shooter_sim::weapons::{Triggers, Weapon};
use shooter_sim::wire::{decode_snapshot, encode_snapshot};
use shooter_sim::{Arena, Assembly, Event, Input, Intent, Rules, Session, Spawn};

const PEOPLE: [u32; 3] = [1, 2, 3];
const SHELLS: usize = Ammo::Shells.index();
const ROCKETS: usize = Ammo::Rockets.index();

fn duel_arena() -> Arena {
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

/// A (slot 0, `a`) faces B (slot 1, `b`) 12 m apart on an open floor; a third (`c`) beside A
/// when given.
fn duel(a: Assembly, b: Assembly, c: Option<Assembly>) -> Session {
    let arena = duel_arena();
    let builds: Vec<Assembly> = [Some(a), Some(b), c].into_iter().flatten().collect();
    let rules = Rules {
        slots: u8::try_from(builds.len()).unwrap(),
        bots: false,
        bot_presets: false,
        local: false,
        seed: 0,
        frag_limit: 0,
        time_limit_ticks: 0,
        intermission_ticks: 60,
        respawn_ticks: 30,
        handling: shooter_sim::handling::Handling::SIMULATION,
        balance: shooter_sim::balance::Balance::STANDARD,
        mode: shooter_sim::Mode::Deathmatch,
    };
    let mut session = Session::with_rules(arena, rules).unwrap();
    for (slot, build) in builds.into_iter().enumerate() {
        session.join(PEOPLE[slot]).unwrap();
        session.fighters[slot].configured = build;
        session.rebuild(u8::try_from(slot).unwrap(), build).unwrap();
    }
    session.stand(0, [0.0, 0.0, -600.0]).unwrap();
    session.stand(1, [0.0, 0.0, 600.0]).unwrap();
    if session.fighters.len() > 2 {
        session.stand(2, [300.0, 0.0, -600.0]).unwrap();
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

/// A's intent with its reticle on B's chassis, asking parts `ids` to fire.
fn at_b(session: &Session, ids: &[u8]) -> Intent {
    let b = &session.fighters[1];
    let index = b
        .build
        .parts()
        .iter()
        .position(|part| part.id == PartId(0))
        .unwrap();
    let target = b
        .hitboxes()
        .get(index)
        .map_or([0.0, 100.0, 600.0], |chassis| chassis.center);
    let (yaw, pitch) = aim::at(Some(&session.world), session.fighters[0].eye(), target);
    Intent {
        yaw,
        pitch,
        triggers: ids.iter().copied().map(PartId).collect::<Triggers>(),
        ..Intent::IDLE
    }
}

/// A's shots of `weapon` in the last tick.
fn shots(session: &Session, weapon: Weapon) -> usize {
    session
        .events
        .iter()
        .filter(|event| matches!(event, Event::Fired { slot: 0, weapon: fired, .. } if *fired == weapon))
        .count()
}

/// A fires parts `ids` for `ticks`, its electricity topped up each tick (only the rounds limit
/// it): how many `weapon` shots it fired.
fn fire_for(session: &mut Session, ids: &[u8], weapon: Weapon, ticks: u32) -> usize {
    let mut fired = 0;
    for _ in 0..ticks {
        let a = &mut session.fighters[0];
        a.energy = a.pool().capacity;
        let intent = at_b(session, ids);
        step(session, &[intent]);
        fired += shots(session, weapon);
    }
    fired
}

#[test]
fn every_copy_draws_on_one_pool_and_each_shot_takes_one_round() {
    // The rocket pod's four launchers share 24 rockets: exactly 24 go, then every request is
    // refused, and a refused shot spends no energy.
    let mut session = duel(ROCKET_POD, STANDARD, None);
    assert_eq!(session.fighters[0].ammo, [0, 24, 0]);
    let fired = fire_for(&mut session, &[7, 8, 9, 10], Weapon::RocketLauncher, 900);
    assert_eq!(fired, 24);
    assert_eq!(session.fighters[0].ammo, [0, 0, 0]);
    let a = &mut session.fighters[0];
    a.energy = a.pool().capacity;
    let full = a.energy;
    let intent = at_b(&session, &[7, 8, 9, 10]);
    step(&mut session, &[intent]);
    assert_eq!(shots(&session, Weapon::RocketLauncher), 0);
    assert!(
        session.fighters[0].energy >= full,
        "a refused rocket costs nothing"
    );
}

#[test]
fn the_rifle_reloads_and_the_shotgun_keeps_its_shells() {
    // The standard build: the rifle (part 7) takes bullets, the shotgun (part 10)
    // fires both barrels on each full blast.
    let mut session = duel(STANDARD, STANDARD, None);
    assert_eq!(session.fighters[0].ammo, [16, 0, 72]);
    let rifle = fire_for(&mut session, &[7], Weapon::EnergyRifle, 120);
    assert_eq!(rifle, 18);
    assert_eq!(session.fighters[0].ammo, [16, 0, 54]);
    let blasts = fire_for(&mut session, &[10], Weapon::Shotgun, 240);
    assert!(blasts > 1);
    assert_eq!(
        usize::from(session.fighters[0].ammo[SHELLS]),
        16 - 2 * blasts
    );
}

#[test]
fn the_double_barrel_spends_its_last_single_shell_once() {
    for (available, barrels) in [(0u16, 0u8), (1, 1), (2, 2), (3, 2)] {
        let mut session = duel(STANDARD, STANDARD, None);
        session.fighters[0].ammo[SHELLS] = available;
        let intent = at_b(&session, &[10]);
        step(&mut session, &[intent]);
        let fired = session.events.iter().find_map(|e| match e {
            Event::Fired {
                slot: 0,
                weapon: Weapon::Shotgun,
                tube,
                ..
            } => Some(tube + 1),
            _ => None,
        });
        assert_eq!(fired.unwrap_or(0), barrels);
        let pellets = session.pellets.len()
            + session
                .events
                .iter()
                .filter(|e| matches!(e, Event::Pellet { .. }))
                .count();
        assert_eq!(
            pellets,
            usize::from(barrels) * shooter_sim::weapons::PELLETS.len()
        );
        assert_eq!(
            session.fighters[0].ammo[SHELLS],
            available - u16::from(barrels)
        );
        step(&mut session, &[intent]);
        assert_eq!(shots(&session, Weapon::Shotgun), 0);
        assert_eq!(
            session.fighters[0].ammo[SHELLS],
            available - u16::from(barrels)
        );
    }
}

#[test]
fn the_wrong_ammunition_feeds_nothing_and_a_lost_magazine_takes_its_share() {
    // A rocket rack on the standard build's back: rockets, but the shotgun needs shells.
    let mut candidate = STANDARD.candidate();
    candidate.parts.push(RawPart {
        id: 11,
        kind: ROCKET_RACK.id.0,
        mount: Some(RawMount {
            parent: 0,
            socket: BETA
                .part_type(STANDARD.parts()[0].kind)
                .unwrap()
                .socket(Face::NegX, 0, 0)
                .unwrap()
                .0,
            ..RawMount::default()
        }),
        modification: None,
    });
    let racked = BETA.validate(&candidate).unwrap();
    let mut session = duel(racked, STANDARD, None);
    assert_eq!(session.fighters[0].ammo, [16, 8, 72]);
    session.fighters[0].ammo[SHELLS] = 0;
    assert_eq!(fire_for(&mut session, &[10], Weapon::Shotgun, 120), 0);
    assert_eq!(session.fighters[0].ammo, [0, 8, 72]);
    // The pod loses a launcher: a quarter of its rockets go with its magazine.
    let mut session = duel(ROCKET_POD, STANDARD, None);
    let a = &mut session.fighters[0];
    let build = a.build;
    let index = build
        .parts()
        .iter()
        .position(|p| p.id == PartId(7))
        .unwrap();
    a.parts.hurt(&build, index, 1_000).unwrap();
    step(&mut session, &[]);
    let a = &session.fighters[0];
    assert_eq!(capacity(&a.build, &a.parts), [0, 18, 0]);
    assert_eq!(a.ammo, [0, 18, 0]);
}

#[test]
fn a_dead_robots_rounds_drop_and_the_nearest_takes_what_fits() {
    // A drop of B's 6 rockets lies between A (the pod, 3 short) and C (the heavy, 6 short),
    // as near to both: A, the lower slot, takes 3, C the other 3, and the drop is gone.
    let mut session = duel(ROCKET_POD, HEAVY, Some(HEAVY));
    session.fighters[0].ammo[ROCKETS] = 21;
    session.fighters[2].ammo[ROCKETS] = 0;
    let drop = AmmoDrop {
        at: Vec3i::new(25, 0, -600),
        rounds: [0, 6, 0],
        from: 1,
        expires_in: DROP_LIFETIME_TICKS,
    };
    session.stand(2, [60.0, 0.0, -600.0]).unwrap();
    session.ammo_drops.push(drop);
    step(&mut session, &[]);
    let taken: Vec<(u8, shooter_sim::ammo::Rounds)> = session
        .events
        .iter()
        .filter_map(|event| match *event {
            Event::AmmoTaken { slot, rounds, .. } => Some((slot, rounds)),
            _ => None,
        })
        .collect();
    assert_eq!(taken, [(0, [0, 3, 0]), (2, [0, 3, 0])]);
    assert_eq!(session.fighters[0].ammo[ROCKETS], 24);
    assert_eq!(session.fighters[2].ammo[ROCKETS], 3);
    assert!(session.ammo_drops.is_empty());

    // A robot that dies drops what it held, once: it holds none until it respawns.
    let mut session = duel(STANDARD, HEAVY, None);
    let destruct = Intent {
        destruct: true,
        ..Intent::IDLE
    };
    step(&mut session, &[Intent::IDLE, destruct]);
    for _ in 0..shooter_sim::destruct::COUNTDOWN_TICKS {
        step(&mut session, &[]);
    }
    assert!(!session.fighters[1].alive());
    assert_eq!(session.fighters[1].ammo, [0, 0, 0]);
    let drops: Vec<shooter_sim::ammo::Rounds> =
        session.ammo_drops.iter().map(|drop| drop.rounds).collect();
    assert_eq!(drops, [[0, 6, 0]]);
}

#[test]
fn rounds_and_drops_travel_on_the_wire_and_a_match_replays() {
    let play = || {
        let mut session = duel(ROCKET_POD, STANDARD, None);
        let mut bytes = Vec::new();
        for _ in 0..120 {
            let intent = at_b(&session, &[7, 8, 9, 10]);
            step(&mut session, &[intent]);
            bytes.extend(encode_snapshot(&session.snapshot()));
        }
        (session, bytes)
    };
    let (session, bytes) = play();
    assert!(session.fighters[0].ammo[ROCKETS] < 24);
    assert!(play().1 == bytes, "the match replays bit for bit");
    let mut snapshot = session.snapshot();
    let decoded = decode_snapshot(&encode_snapshot(&snapshot)).unwrap();
    assert_eq!(decoded.fighters[0].ammo, session.fighters[0].ammo);
    // More rounds than its magazines hold are refused.
    snapshot.fighters[0].ammo[ROCKETS] = 25;
    assert!(decode_snapshot(&encode_snapshot(&snapshot)).is_err());
}

#[test]
fn four_rifle_magazines_then_empty() {
    let mut session = duel(STANDARD, STANDARD, None);
    let intent = Intent {
        yaw: 32_768,
        fire: true,
        ..Intent::IDLE
    };
    let mut fired = Vec::new();
    for tick in 0..810 {
        let a = &mut session.fighters[0];
        a.energy = a.pool().capacity;
        step(&mut session, &[intent]);
        if shots(&session, Weapon::EnergyRifle) > 0 {
            fired.push(tick);
        }
    }
    assert_eq!(fired.len(), 72);
    for (index, magazine) in fired.as_chunks::<18>().0.iter().enumerate() {
        assert_eq!(magazine[0], index * 192);
        assert_eq!(magazine[17], index * 192 + 102);
    }
    assert_eq!(session.fighters[0].ammo, [16, 0, 0]);
}

#[test]
fn bots_move_on_when_their_last_gun_runs_dry() {
    // The walker can close in with its blade. The tank can only resume navigating.
    for build in [shooter_sim::mechanics::fixtures::armed_tank(), STANDARD] {
        assert_bot_leaves_firing_position(build);
    }
}

fn assert_bot_leaves_firing_position(build: Assembly) {
    let mut session = Session::with_rules(
        duel_arena(),
        Rules {
            slots: 2,
            ..Rules::practice(3)
        },
    )
    .unwrap();
    session.rebuild(1, build).unwrap();
    session.fighters[1].ammo[SHELLS] = 0;
    session.fighters[1].ammo[Ammo::Bullets.index()] = 1;
    for _ in 0..120 {
        session.step().unwrap();
        if session.fighters[1].ammo[Ammo::Bullets.index()] == 0 {
            break;
        }
    }
    assert_eq!(session.fighters[1].ammo[Ammo::Bullets.index()], 0);
    let at = session.fighters[1].feet();
    session.step().unwrap();
    assert_eq!(session.fighters[1].intent.select, None);
    for _ in 0..120 {
        session.step().unwrap();
    }
    let now = session.fighters[1].feet();
    assert!(
        (now[0] - at[0]).hypot(now[2] - at[2]) > 100.0,
        "{at:?} -> {now:?}"
    );
}

#[test]
fn acid_spreads_on_the_floor_eats_who_stands_in_it_and_dries_up() {
    let mut build = STANDARD.candidate();
    build.parts.iter_mut().find(|p| p.id == 10).unwrap().kind =
        shooter_sim::robot::parts::ACID_SPRAYER.id.0;
    let mut session = duel(BETA.validate(&build).unwrap(), STANDARD, None);
    session.stand(1, [0., 0., 600.]).unwrap();
    assert_eq!(fire_for(&mut session, &[10], Weapon::AcidSprayer, 40), 40);
    assert!(session.snapshot().pools.len() < 5, "most of it still flies");
    for _ in 0..90 {
        step(&mut session, &[]);
    }
    let snap = session.snapshot();
    assert!(snap.pools.len() > 1, "{:?}", snap.pools);
    assert_eq!(decode_snapshot(&encode_snapshot(&snap)).unwrap(), snap);
    let pool = snap.pools[0];
    assert!(pool.normal[1] > 0.99);
    session.stand(1, pool.at).unwrap();
    let before = session.fighters[1].parts;
    for _ in 0..31 {
        step(&mut session, &[]);
    }
    assert_ne!(session.fighters[1].parts, before);
    session.stand(1, [0., 0., 600.]).unwrap();
    for _ in 0..shooter_sim::liquid::Fluid::Acid.life_ticks() {
        step(&mut session, &[]);
    }
    assert!(session.snapshot().pools.is_empty());
}

#[test]
fn one_rail_trace_pierces_two_robots() {
    let mut session = duel(shooter_sim::robot::MARKSMAN, STANDARD, Some(STANDARD));
    session.stand(2, [0., 0., 300.]).unwrap();
    step(&mut session, &[]); // Record the moved target in the lag-compensation history.
    let before = [session.fighters[1].parts, session.fighters[2].parts];
    assert_eq!(fire_for(&mut session, &[9], Weapon::RailGun, 1), 1);
    assert_ne!(session.fighters[1].parts, before[0]);
    assert_ne!(session.fighters[2].parts, before[1]);
    assert_eq!(
        session
            .events
            .iter()
            .filter(|e| matches!(
                e,
                Event::Beam {
                    weapon: Weapon::RailGun,
                    ..
                }
            ))
            .count(),
        1
    );
}

#[test]
fn both_new_weapons_keep_independent_loads_through_snapshots() {
    use shooter_sim::robot::parts::{ACID_SPRAYER, PUMP_GUN};
    let mut build = STANDARD.candidate();
    build.parts.iter_mut().find(|p| p.id == 7).unwrap().kind = PUMP_GUN.id.0;
    build.parts.iter_mut().find(|p| p.id == 10).unwrap().kind = ACID_SPRAYER.id.0;
    let mut session = duel(BETA.validate(&build).unwrap(), STANDARD, None);
    for tick in 0..305 {
        let ids: &[u8] = if tick < 25 { &[7, 10] } else { &[10] };
        let intent = at_b(&session, ids);
        session.fighters[0].energy = session.fighters[0].pool().capacity;
        step(&mut session, &[intent]);
        if matches!(tick, 24 | 55 | 270 | 299 | 304) {
            let snapshot = session.snapshot();
            assert_eq!(
                decode_snapshot(&encode_snapshot(&snapshot)).unwrap(),
                snapshot
            );
        }
    }
    assert!(matches!(
        session.fighters[0]
            .arsenal
            .loads_at(session.ticks())
            .get(PartId(10)),
        shooter_sim::weapons::Load::Flushing(_)
    ));
}

/// A droplet eats at the first part it hits, when it gets there, and drips to the ground.
#[test]
fn an_acid_stream_eats_the_part_it_hits() {
    let mut build = STANDARD.candidate();
    build.parts.iter_mut().find(|p| p.id == 10).unwrap().kind =
        shooter_sim::robot::parts::ACID_SPRAYER.id.0;
    let mut session = duel(BETA.validate(&build).unwrap(), STANDARD, None);
    let intent = at_b(&session, &[10]);
    step(&mut session, &[intent]);
    let (from, end) = session
        .events
        .iter()
        .find_map(|event| match *event {
            Event::Beam {
                weapon: Weapon::AcidSprayer,
                from,
                end,
                ..
            } => Some((from, end)),
            _ => None,
        })
        .expect("a stream");
    // Two metres on; the target steps into it.
    let share = 200.0 / (end[2] - from[2]);
    let x = from[0] + (end[0] - from[0]) * share;
    session.stand(1, [x, 0.0, from[2] + 200.0]).unwrap();
    let total = |session: &Session| -> u32 {
        let health = session.fighters[1].parts.health();
        health.iter().map(|&part| u32::from(part)).sum()
    };
    let whole = total(&session);
    let mut arrived = 0;
    while total(&session) == whole {
        step(&mut session, &[intent]);
        assert_eq!(
            shots(&session, Weapon::AcidSprayer),
            1,
            "a stream every tick"
        );
        arrived += 1;
        assert!(arrived < 60, "the stream never arrives");
    }
    // Two metres less the robot's own depth, at eight metres a second.
    assert!((4..20).contains(&arrived), "{arrived}");
    assert_eq!(whole - total(&session), 1, "one droplet's damage");
    for _ in 0..60 {
        step(&mut session, &[intent]);
    }
    assert!(whole - total(&session) > 30);
    let feet = session.fighters[1].center();
    let near = |at: [f32; 3]| (at[0] - feet[0]).hypot(at[2] - feet[2]) < 150.0;
    assert!(
        session.snapshot().pools.iter().any(|pool| near(pool.at)),
        "it drips"
    );
}

/// `STANDARD` with the oil sprayer (10) and a flamethrower (7).
fn oiler() -> Assembly {
    use shooter_sim::robot::parts::{FLAMETHROWER, OIL_SPRAYER};
    let mut build = STANDARD.candidate();
    for (id, gun) in [(10, OIL_SPRAYER), (7, FLAMETHROWER)] {
        build.parts.iter_mut().find(|p| p.id == id).unwrap().kind = gun.id.0;
    }
    BETA.validate(&build).unwrap()
}

/// How far B coasts once it lets go of a run.
fn coasts(session: &mut Session) -> f32 {
    let run = Intent {
        forward: 1,
        yaw: 32_768,
        ..Intent::IDLE
    };
    for _ in 0..40 {
        step(session, &[Intent::IDLE, run]);
    }
    let let_go = session.fighters[1].feet();
    for _ in 0..90 {
        step(
            session,
            &[
                Intent::IDLE,
                Intent {
                    yaw: 32_768,
                    ..Intent::IDLE
                },
            ],
        );
    }
    let feet = session.fighters[1].feet();
    (feet[0] - let_go[0]).hypot(feet[2] - let_go[2])
}

#[test]
fn a_robot_slides_on_oil() {
    let mut dry = duel(oiler(), STANDARD, None);
    dry.stand(1, [0.0, 0.0, 300.0]).unwrap();
    let mut oiled = duel(oiler(), STANDARD, None);
    // Oil from B's feet to where it runs.
    oiled.stand(1, [800.0, 0.0, 0.0]).unwrap();
    for tick in 0..240 {
        #[allow(clippy::cast_precision_loss)]
        let at = [0.0, 0.0, 250.0 - tick as f32 * 2.5];
        let (yaw, pitch) = aim::at(Some(&oiled.world), oiled.fighters[0].eye(), at);
        let spray = Intent {
            yaw,
            pitch,
            triggers: std::iter::once(PartId(10)).collect(),
            ..Intent::IDLE
        };
        step(&mut oiled, &[spray]);
    }
    for _ in 0..60 {
        step(&mut oiled, &[]);
    }
    assert!(oiled.pools.len() > 4, "{:?}", oiled.pools);
    oiled.stand(1, [0.0, 0.0, 300.0]).unwrap();
    let (dry, slid) = (coasts(&mut dry), coasts(&mut oiled));
    assert!(dry < 40.0, "it stops on a dry floor: {dry}");
    assert!(slid > dry + 60.0, "{slid} after {dry}");
    let health = |session: &Session| session.fighters[1].parts.health().to_vec();
    assert_eq!(
        health(&oiled),
        shooter_sim::damage::PartDamage::fresh(&STANDARD).health(),
        "oil alone hurts nobody"
    );
}

#[test]
fn oil_catches_fire_burns_who_stands_in_it_and_is_gone() {
    let mut session = duel(oiler(), STANDARD, None);
    // Five metres off, within the flame's reach.
    let target = [0.0, 0.0, -100.0];
    let (yaw, pitch) = aim::at(Some(&session.world), session.fighters[0].eye(), target);
    let spray = Intent {
        yaw,
        pitch,
        triggers: std::iter::once(PartId(10)).collect(),
        ..Intent::IDLE
    };
    let looks = Intent {
        triggers: Triggers::default(),
        ..spray
    };
    for tick in 0..200 {
        // The gun points there before it sprays.
        step(&mut session, &[if tick < 20 { looks } else { spray }]);
    }
    for _ in 0..60 {
        step(&mut session, &[]);
    }
    let puddles = session.pools.len();
    assert!(puddles > 2, "{:?}", session.pools);
    assert!(session.pools.iter().all(|pool| !pool.burning));
    let whole = session.fighters[1].parts.health().to_vec();
    let flame = Intent {
        triggers: std::iter::once(PartId(7)).collect(),
        ..spray
    };
    let mut most = 0;
    for tick in 0..200 {
        if tick == 60 {
            // The flame itself is out by now.
            session.stand(1, target).unwrap();
        }
        step(
            &mut session,
            if tick < 40 {
                std::slice::from_ref(&flame)
            } else {
                &[]
            },
        );
        most = most.max(session.pools.iter().filter(|pool| pool.burning).count());
    }
    assert_eq!(most, puddles, "it runs through all of it");
    assert_ne!(session.fighters[1].parts.health(), whole, "it burns");
    // Every client reads the fire.
    let snapshot = session.snapshot();
    let bytes = encode_snapshot(&snapshot);
    assert_eq!(decode_snapshot(&bytes).unwrap().pools, snapshot.pools);
    for _ in 0..240 {
        step(&mut session, &[]);
    }
    assert!(session.pools.is_empty(), "burnt away: {:?}", session.pools);
}

#[test]
fn a_fixed_sprayer_hits_the_spot_under_the_reticle() {
    // Near and far, up close to its feet and off its mount's way.
    for target in [
        [0.0, 0.0, -420.0],
        [150.0, 0.0, -300.0],
        [-60.0, 0.0, 300.0],
    ] {
        let mut session = duel(oiler(), STANDARD, None);
        for tick in 0..40 {
            let (yaw, pitch) = aim::at(Some(&session.world), session.fighters[0].eye(), target);
            let intent = Intent {
                yaw,
                pitch,
                triggers: (tick == 39).then_some(PartId(10)).into_iter().collect(),
                ..Intent::IDLE
            };
            step(&mut session, &[intent]);
        }
        for _ in 0..90 {
            step(&mut session, &[]);
        }
        assert_eq!(session.pools.len(), 1, "one droplet");
        let at = session.pools[0].at;
        let off = (at[0] - target[0]).hypot(at[2] - target[2]);
        assert!(off < 12.0, "{at:?} for {target:?}");
    }
}
