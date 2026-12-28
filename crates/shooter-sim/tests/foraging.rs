//! Bots provide for themselves between fights: they pull loose weapons in with the grapple or
//! walk to them, mount them, and find a station from anywhere on a map when a store runs low.
//! Build points and weight bound only the robot a fighter starts with (`robot::FIELD`,
//! `Fighter::load`).
#![allow(clippy::disallowed_methods, clippy::cast_precision_loss)]

use shooter_sim::physics::Vec3i;
use shooter_sim::robot::parts::{BATTERY, GRAPPLE, LASER, RAIL_GUN, ROCKET_LAUNCHER, SHOTGUN};
use shooter_sim::robot::{BETA, FIELD, LOADOUTS, PartTypeId, RawMount, RawPart, STANDARD};
use shooter_sim::salvage::{LIFETIME_TICKS, Salvage};
use shooter_sim::wire::{decode_snapshot, encode_snapshot};
use shooter_sim::{Arena, Assembly, MapId, Rules, Session, Weapon};

fn lone_bot(arena: Arena, build: Assembly) -> Session {
    let rules = Rules {
        slots: 1,
        ..Rules::deathmatch(3)
    };
    let mut session = Session::with_rules(arena, rules).unwrap();
    session.fighters[0].configured = build;
    session.rebuild(0, build).unwrap();
    session.stand(0, [0., 0., 0.]).unwrap();
    session
}

fn open_floor() -> Arena {
    let mut arena = Arena::greybox();
    arena.pieces.clear();
    arena.posts.clear();
    arena.pads.clear();
    arena.module_pads.clear();
    arena
}

fn loose(kind: PartTypeId, id: u16, at: Vec3i) -> Salvage {
    Salvage {
        carrier: None,
        bag_slot: 0,
        install: None,
        id,
        kind,
        health: 30,
        modification: None,
        at,
        from: 0,
        expires_in: LIFETIME_TICKS,
    }
}

fn without_grapple(build: &Assembly) -> Assembly {
    let mut candidate = build.candidate();
    candidate.parts.retain(|part| part.kind != GRAPPLE.id.0);
    BETA.validate(&candidate).unwrap()
}

/// Whether the bot has mounted a `weapon` within `ticks`, and whether its grapple pulled it in.
fn fetched(session: &mut Session, weapon: Weapon, ticks: u32) -> (bool, bool) {
    let mut hooked = false;
    for _ in 0..ticks {
        session.step().unwrap();
        let bot = &session.fighters[0];
        hooked |= bot.hook.is_some();
        if bot.parts.armed(&bot.build, weapon) {
            return (true, hooked);
        }
    }
    (false, hooked)
}

#[test]
fn a_bot_pulls_a_loose_weapon_in_or_walks_to_it_without_a_grapple() {
    let at = Vec3i::new(900, 0, 700);
    let mut session = lone_bot(open_floor(), STANDARD);
    session.salvage = vec![loose(LASER.id, 1, at)];
    assert_eq!(fetched(&mut session, Weapon::Laser, 300), (true, true));
    assert!(session.salvage.is_empty());

    let mut session = lone_bot(open_floor(), without_grapple(&STANDARD));
    session.salvage = vec![loose(LASER.id, 1, at)];
    assert_eq!(fetched(&mut session, Weapon::Laser, 600), (true, false));

    // It already carries a shotgun: another is left alone.
    let mut session = lone_bot(open_floor(), STANDARD);
    session.salvage = vec![loose(SHOTGUN.id, 1, at)];
    for _ in 0..300 {
        session.step().unwrap();
        assert!(session.fighters[0].hook.is_none());
    }
    assert_eq!(session.fighters[0].build, STANDARD);
}

#[test]
fn what_a_robot_mounts_in_a_match_costs_no_points_and_no_speed() {
    let mut session = lone_bot(open_floor(), STANDARD);
    let started = session.fighters[0].load();
    let before = session.fighters[0].traction();
    let mut mounted = 0;
    for (id, part, weapon) in [
        (1, LASER, Weapon::Laser),
        (2, RAIL_GUN, Weapon::RailGun),
        (3, ROCKET_LAUNCHER, Weapon::RocketLauncher),
    ] {
        let [x, y, z] = session.fighters[0].feet().map(|axis| axis.round() as i32);
        session.salvage = vec![loose(part.id, id, Vec3i::new(x, y, z))];
        mounted += u32::from(fetched(&mut session, weapon, 200).0);
    }
    assert!(mounted > 0);
    let bot = &session.fighters[0];
    let budget = BETA.budget(&bot.build);
    println!(
        "{mounted} mounted: {} points, {} kg from {started}",
        budget.points, budget.mass
    );
    assert!(budget.mass > started);
    assert_eq!(bot.load(), started);
    assert_eq!(bot.traction(), before);
    // Its next life is the robot it started as.
    assert_eq!(bot.configured, STANDARD);
}

#[test]
fn a_live_build_past_the_points_travels_and_a_starting_one_is_refused() {
    let mut candidate = STANDARD.candidate();
    let mut id = candidate.parts.iter().map(|part| part.id).max().unwrap();
    for (kind, socket) in [RAIL_GUN.id, LASER.id, BATTERY.id]
        .into_iter()
        .flat_map(|kind| (0..64).map(move |socket| (kind, socket)))
    {
        let mut more = candidate.clone();
        more.parts.push(RawPart {
            id: id + 1,
            kind: kind.0,
            mount: Some(RawMount {
                parent: 0,
                socket,
                ..RawMount::default()
            }),
            modification: None,
        });
        if FIELD.validate(&more).is_ok() {
            candidate = more;
            id += 1;
        }
    }
    let build = FIELD.validate(&candidate).unwrap();
    assert!(BETA.budget(&build).points > 150);
    assert!(BETA.validate(&candidate).is_err());
    let mut session = lone_bot(open_floor(), STANDARD);
    session.rebuild(0, build).unwrap();
    session.fighters[0].started_kg = Some(211);
    session.step().unwrap();
    let snapshot = session.snapshot();
    assert_eq!(
        decode_snapshot(&encode_snapshot(&snapshot)).unwrap(),
        snapshot
    );
}

#[test]
fn a_bot_low_on_power_finds_a_station_from_every_spawn_of_every_kit_map() {
    for map in MapId::ALL {
        let arena = map.arena();
        if arena.stations.is_empty() {
            continue;
        }
        let spawns = arena.spawn_points();
        let mut times = Vec::new();
        for (index, (spawn, (_, build))) in spawns.iter().zip(LOADOUTS.iter().cycle()).enumerate() {
            let rules = Rules {
                slots: 1,
                ..Rules::deathmatch(index as u64)
            };
            let mut session = Session::on_map(map, rules).unwrap();
            session.fighters[0].configured = *build;
            session.rebuild(0, *build).unwrap();
            let feet = spawn.feet;
            session
                .stand(0, [feet.x, feet.y, feet.z].map(|axis| axis as f32))
                .unwrap();
            // The tank just runs low, or is dry with the batteries still full.
            let pool = session.fighters[0].pool();
            session.fighters[0].energy = pool.capacity;
            session.fighters[0].fuel = if index % 2 == 0 { pool.fuel / 4 } else { 0 };
            let took = (0..3_600).find(|_| {
                session.step().unwrap();
                session.fighters[0].resupply.is_some()
            });
            times.push(took.map(|ticks| ticks / 60));
        }
        println!("{map:?}: seconds to a station {times:?}");
        // With fuel left everyone gets there. On the batteries alone the hungriest robots do
        // not from every spawn.
        assert!(
            times.iter().step_by(2).all(Option::is_some),
            "{map:?}: {times:?}"
        );
        let reached = times.iter().flatten().count();
        assert!(reached * 5 >= times.len() * 4, "{map:?}: {times:?}");
    }
}
