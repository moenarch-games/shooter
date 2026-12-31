//! A match's balance (`shooter_sim::balance`) in play: weapon damage, time between shots and
//! energy, part health, respawns, repairs and speed follow the host's numbers from the tick they
//! change, small hits add up to their share, and the wire carries them to a predictor.
// The platform's floats only check results here; the simulation uses libm (clippy.toml).
#![allow(clippy::disallowed_methods)]

use shooter_sim::balance::{Balance, General, Knob, Stat};
use shooter_sim::physics::Vec3i;
use shooter_sim::robot::STANDARD;
use shooter_sim::session::LOCAL_PLAYER;
use shooter_sim::wire::{decode_snapshot, encode_snapshot};
use shooter_sim::{Arena, Event, Input, Intent, MapId, Rules, Session, Spawn, Weapon, aim};

const A: u32 = 1;
const B: u32 = 2;

fn floor() -> Arena {
    Arena {
        half_size: 2_000,
        pieces: Vec::new(),
        pads: Vec::new(),
        posts: Vec::new(),
        spawn: Vec3i::new(0, 0, -300),
        spawn_yaw: 0,
        spawns: vec![Spawn {
            feet: Vec3i::new(0, 0, 300),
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

/// A and B face each other 6 m apart on an open floor, in a match with `balance`.
fn duel(balance: Balance) -> Session {
    let rules = Rules {
        slots: 2,
        bots: false,
        frag_limit: 0,
        time_limit_ticks: 0,
        balance,
        ..Rules::deathmatch(0)
    };
    let mut session = Session::with_rules(floor(), rules).unwrap();
    assert_eq!(session.join(A).unwrap(), Some(0));
    assert_eq!(session.join(B).unwrap(), Some(1));
    for _ in 0..30 {
        step(&mut session, false);
    }
    session
}

/// One tick: A aims at B's middle and fires its held gun if told to.
fn step(session: &mut Session, fire: bool) {
    let target = session.fighters[1].center();
    let (yaw, pitch) = aim::at(Some(&session.world), session.fighters[0].eye(), target);
    let facing = Intent {
        yaw: 32_768,
        ..Intent::IDLE
    };
    let aimed = Intent {
        yaw,
        pitch,
        fire,
        ..Intent::IDLE
    };
    for (id, slot, intent) in [(A, 0, aimed), (B, 1, facing)] {
        let sequence = session.fighters[slot].ack + 1;
        let view_tick = session.ticks();
        session.queue(
            id,
            Input {
                sequence,
                intent,
                view_tick,
            },
        );
    }
    session.step().unwrap();
}

/// What A's held gun did in `ticks` of firing: its shots, the damage they dealt, and the energy
/// they took.
fn firing(session: &mut Session, ticks: u32) -> (usize, i32) {
    let (mut shots, mut dealt) = (0, 0);
    for _ in 0..ticks {
        step(session, true);
        for event in &session.events {
            match event {
                Event::Fired { slot: 0, .. } => shots += 1,
                Event::Hit {
                    victim: 1, damage, ..
                } => dealt += damage,
                _ => {}
            }
        }
    }
    (shots, dealt)
}

#[test]
fn a_weapon_hits_and_fires_as_its_numbers_say() {
    let mut shipped = duel(Balance::STANDARD);
    let held = shipped.fighters[0].arsenal.held.weapon;
    let (shots, dealt) = firing(&mut shipped, 60);
    assert!(shots >= 5 && dealt > 0, "{shots} shots, {dealt} dealt");

    let half = Balance::STANDARD.with(Knob::Weapon(held, Stat::Damage), 50);
    let (same, less) = firing(&mut duel(half), 60);
    assert_eq!(same, shots, "only its damage changed");
    assert!((less - dealt / 2).abs() <= 1, "{less} of {dealt}");

    // Another weapon's numbers do not touch it.
    let other = Balance::STANDARD.with(Knob::Weapon(Weapon::RailGun, Stat::Damage), 500);
    assert_eq!(firing(&mut duel(other), 60), (shots, dealt));

    let slow = Balance::STANDARD.with(Knob::Weapon(held, Stat::Interval), 200);
    let (fewer, _) = firing(&mut duel(slow), 60);
    assert!(fewer * 2 <= shots + 1, "{fewer} of {shots} shots");

    // None at all, and from the tick it changes.
    let mut match_ = duel(Balance::STANDARD);
    match_.rules.balance = Balance::STANDARD.with(Knob::Weapon(held, Stat::Damage), 0);
    assert_eq!(firing(&mut match_, 60).1, 0);
    match_.rules.balance = Balance::STANDARD;
    assert!(firing(&mut match_, 60).1 > 0);
}

/// B's chassis health after `hits` scripted blows of `damage`.
fn battered(balance: Balance, hits: u32, damage: i32) -> u16 {
    let mut session = duel(balance);
    let root = session.fighters[1].build.parts()[0].id;
    for _ in 0..hits {
        session.damage_part(1, root, damage);
    }
    session.fighters[1].chassis_health()
}

#[test]
fn parts_with_more_health_take_less() {
    let whole = battered(Balance::STANDARD, 0, 0);
    assert_eq!(battered(Balance::STANDARD, 10, 3), whole - 30);
    let health = |percent| Balance::STANDARD.with(Knob::General(General::PartHealth), percent);
    assert_eq!(battered(health(200), 10, 3), whole - 15);
    assert_eq!(battered(health(50), 10, 3), whole - 60);
}

#[test]
fn respawns_wait_as_long_as_the_host_says() {
    for (percent, wait) in [(100, 600), (50, 300), (0, 0)] {
        let balance = Balance::STANDARD.with(Knob::General(General::Respawn), percent);
        let mut session = duel(balance);
        let root = session.fighters[1].build.parts()[0].id;
        session.damage_part(1, root, 10_000);
        assert!(!session.fighters[1].alive());
        let died = session.ticks();
        while !session.fighters[1].alive() {
            step(&mut session, false);
        }
        let waited = session.ticks() - died;
        assert!(waited.abs_diff(wait) <= 1, "{percent} %: {waited} ticks");
    }
}

#[test]
fn robots_move_as_fast_as_the_host_says() {
    let walk = |percent| {
        let rules = Rules {
            balance: Balance::STANDARD.with(Knob::General(General::MoveSpeed), percent),
            ..Rules::solo()
        };
        let mut session = Session::with_rules(floor(), rules).unwrap();
        assert!(session.configure(LOCAL_PLAYER, STANDARD));
        let ahead = Intent {
            forward: 1,
            ..Intent::IDLE
        };
        for _ in 0..30 {
            session.tick(ahead).unwrap();
        }
        let from = session.local().feet();
        for _ in 0..60 {
            session.tick(ahead).unwrap();
        }
        let to = session.local().feet();
        (to[0] - from[0]).hypot(to[2] - from[2])
    };
    let (shipped, half) = (walk(100), walk(50));
    assert!((half / shipped - 0.5).abs() < 0.05, "{half} of {shipped}");
}

#[test]
fn snapshots_carry_the_numbers() {
    let mut session = Session::on_map(MapId::DEFAULT, Rules::practice(1)).unwrap();
    session.step().unwrap();
    let shipped = encode_snapshot(&session.snapshot());
    assert_eq!(
        decode_snapshot(&shipped).unwrap().balance,
        Balance::STANDARD
    );
    let balance = Knob::all().fold(Balance::STANDARD, |balance, knob| balance.with(knob, 150));
    session.rules.balance = balance;
    let bytes = encode_snapshot(&session.snapshot());
    assert_eq!(decode_snapshot(&bytes).unwrap().balance, balance);
    // Only what changed goes over the wire.
    assert_eq!(bytes.len() - shipped.len(), 3 * Knob::all().count());
}
