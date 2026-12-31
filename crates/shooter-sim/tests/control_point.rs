//! The control point (shooter#59, Atlas D2.i59.1): two teams alternating by slot, one zone, a
//! team alone in it scoring a point a second, contested when both are in it, the round won at
//! the target (or on points at the time limit, a draw on equal points) and a fresh round from
//! nothing; friendly fire off; respawns as in deathmatch; bots contesting the zone on the assembly
//! works; snapshots carrying it exactly and a bot match replaying exactly. A deathmatch carries
//! none of it.
// The platform's floats only check results here; the simulation uses libm (clippy.toml).
#![allow(clippy::disallowed_methods)]

use shooter_sim::control::{self, Holder, POINT_TICKS, TARGET_POINTS};
use shooter_sim::damage::PartDamage;
use shooter_sim::physics::Vec3i;
use shooter_sim::robot::HEAVY;
use shooter_sim::wire::{decode_snapshot, encode_snapshot};
use shooter_sim::{
    Arena, Event, Input, Intent, MapId, Mode, Phase, Pilot, Rules, Session, Spawn, Weapon, aim,
};

/// An open floor with four spawn points 12 m from its middle, where the zone is.
fn floor() -> Arena {
    let spawn = |x, z, yaw| Spawn {
        feet: Vec3i::new(x, 0, z),
        yaw,
    };
    Arena {
        half_size: 2_000,
        pieces: Vec::new(),
        pads: Vec::new(),
        posts: Vec::new(),
        spawn: Vec3i::new(0, 0, -1_200),
        spawn_yaw: 0,
        spawns: vec![
            spawn(0, 1_200, 32_768),
            spawn(-1_200, 0, 16_384),
            spawn(1_200, 0, 49_152),
        ],
        module_pads: Vec::new(),
        waypoints: Vec::new(),
        placements: Vec::new(),
        repair_anchors: Vec::new(),
        machinery: shooter_sim::machinery::Machinery::default(),
        stations: Vec::new(),
    }
}

/// Four people (Blue in slots 0 and 2, Red in 1 and 3), no time limit.
fn rules() -> Rules {
    Rules {
        slots: 4,
        bots: false,
        bot_presets: false,
        local: false,
        seed: 0,
        frag_limit: 1,
        time_limit_ticks: 0,
        intermission_ticks: 60,
        respawn_ticks: 30,
        handling: shooter_sim::handling::Handling::SIMULATION,
        balance: shooter_sim::balance::Balance::STANDARD,
        mode: Mode::ControlPoint,
    }
}

fn match_of(rules: Rules) -> Session {
    let mut session = Session::with_rules(floor(), rules).unwrap();
    for id in 1..=u32::from(rules.slots) {
        session.join(id).unwrap();
    }
    session
}

/// Steps `session` `ticks` times, everyone holding still.
fn idle(session: &mut Session, ticks: u32) {
    for _ in 0..ticks {
        session.step().unwrap();
    }
}

fn points(session: &Session) -> [u16; 2] {
    let control = session.control.unwrap();
    [control.points(0), control.points(1)]
}

#[test]
fn teams_alternate_by_slot_and_a_deathmatch_has_none() {
    let session = match_of(rules());
    assert_eq!(
        (0..4).map(|slot| session.team(slot)).collect::<Vec<_>>(),
        [Some(0), Some(1), Some(0), Some(1)]
    );
    let control = session.control.unwrap();
    assert_eq!(control.target, TARGET_POINTS);
    assert_eq!(control.zone, control::zone_of(None));
    // At most two teams of six.
    let big = Session::with_rules(
        floor(),
        Rules {
            slots: 14,
            ..rules()
        },
    )
    .unwrap();
    assert_eq!(big.fighters.len(), 12);
    let deathmatch = Session::with_rules(
        floor(),
        Rules {
            mode: Mode::Deathmatch,
            ..rules()
        },
    )
    .unwrap();
    assert!(deathmatch.control.is_none());
    assert_eq!(deathmatch.team(0), None);
    assert!(deathmatch.snapshot().control.is_none());
}

#[test]
fn a_team_alone_in_the_zone_scores_a_point_a_second_and_both_contest_it() {
    let mut session = match_of(rules());
    idle(&mut session, 10);
    assert_eq!(session.control.unwrap().holder, Holder::Empty);
    assert_eq!(points(&session), [0, 0]);
    // Blue's slot 0 steps in: a point a second.
    session.stand(0, [150.0, 0.0, 150.0]).unwrap();
    idle(&mut session, 3 * POINT_TICKS);
    assert_eq!(session.control.unwrap().holder, Holder::Team(0));
    assert_eq!(points(&session), [3, 0]);
    // A second Blue robot scores no faster.
    session.stand(2, [-150.0, 0.0, -150.0]).unwrap();
    idle(&mut session, POINT_TICKS);
    assert_eq!(points(&session), [4, 0]);
    // Red's slot 1 steps in too: contested, nobody scores.
    session.stand(1, [150.0, 0.0, -150.0]).unwrap();
    let held = session.control.unwrap().held;
    idle(&mut session, 2 * POINT_TICKS);
    assert_eq!(session.control.unwrap().holder, Holder::Contested);
    assert_eq!(session.control.unwrap().held, held);
    // Blue leaves: Red holds it.
    session.stand(0, [0.0, 0.0, -1_200.0]).unwrap();
    session.stand(2, [-1_200.0, 0.0, 0.0]).unwrap();
    idle(&mut session, 2 * POINT_TICKS);
    assert_eq!(session.control.unwrap().holder, Holder::Team(1));
    assert_eq!(points(&session), [4, 2]);
    // The frag limit (1) ends no control-point round, and kills still count for frags.
    assert!(matches!(session.phase, Phase::Playing { .. }));
}

#[test]
fn the_first_team_to_the_target_wins_and_the_next_round_starts_from_nothing() {
    let mut session = match_of(rules());
    session.control.as_mut().unwrap().target = 2;
    session.stand(1, [0.0, 0.0, 200.0]).unwrap();
    let mut over = None;
    for _ in 0..3 * POINT_TICKS {
        session.step().unwrap();
        if let Some(Event::RoundOver { winner }) = session
            .events
            .iter()
            .find(|event| matches!(event, Event::RoundOver { .. }))
        {
            over = Some((*winner, session.ticks()));
            break;
        }
    }
    let (winner, at) = over.expect("no round end");
    assert_eq!(winner, None, "a team, not a fighter, wins");
    assert_eq!(at, 2 * POINT_TICKS);
    let control = session.control.unwrap();
    assert_eq!(control.won, Some(1));
    assert_eq!(points(&session), [0, 2]);
    // No scoring between rounds.
    idle(&mut session, 30);
    assert_eq!(session.control.unwrap().held, control.held);
    let Phase::Intermission { restarts_at, .. } = session.phase else {
        panic!("{:?}", session.phase);
    };
    while session.ticks() <= restarts_at {
        session.step().unwrap();
    }
    assert!(matches!(session.phase, Phase::Playing { .. }));
    let fresh = session.control.unwrap();
    assert_eq!((fresh.held, fresh.won), ([0, 0], None));
    // The target set for the match stays the default a fresh round starts with.
    assert_eq!(fresh.target, TARGET_POINTS);
    assert!(session.fighters.iter().all(|fighter| fighter.alive()));
}

#[test]
fn at_the_time_limit_more_points_win_and_equal_points_draw() {
    let timed = Rules {
        time_limit_ticks: 3 * POINT_TICKS,
        ..rules()
    };
    let mut draw = match_of(timed);
    idle(&mut draw, 3 * POINT_TICKS);
    assert!(matches!(
        draw.phase,
        Phase::Intermission { winner: None, .. }
    ));
    assert_eq!(draw.control.unwrap().won, None);

    let mut blue = match_of(timed);
    blue.stand(2, [100.0, 0.0, 0.0]).unwrap();
    idle(&mut blue, 3 * POINT_TICKS);
    assert!(matches!(blue.phase, Phase::Intermission { .. }));
    assert_eq!(points(&blue), [3, 0]);
    assert_eq!(blue.control.unwrap().won, Some(0));
}

/// The yaw and pitch that put `from`'s reticle on `to`'s root chassis.
fn at_chassis(session: &Session, from: usize, to: usize) -> (u16, i16) {
    let target = &session.fighters[to];
    let chassis = target
        .hitboxes()
        .get(PartDamage::root(&target.build).unwrap())
        .unwrap()
        .center;
    aim::at(Some(&session.world), session.fighters[from].eye(), chassis)
}

/// Slot 0 (Blue, a heavy with the rail gun) fires at `target` standing 8 m off for `ticks`:
/// the hits on it and whether it died.
fn rail_at(target: u8, ticks: u32) -> (usize, bool, Session) {
    let mut session = match_of(rules());
    let heavy = HEAVY;
    session.fighters[0].configured = heavy;
    session.rebuild(0, heavy).unwrap();
    session.stand(0, [0.0, 0.0, -400.0]).unwrap();
    session.stand(target, [0.0, 0.0, 400.0]).unwrap();
    let (mut hits, mut killed) = (0, false);
    for sequence in 1..=ticks {
        let now = session.ticks();
        let (yaw, pitch) = if session.fighters[usize::from(target)].alive() {
            at_chassis(&session, 0, usize::from(target))
        } else {
            (0, 0)
        };
        session.queue(
            1,
            Input {
                sequence,
                intent: Intent {
                    fire: true,
                    yaw,
                    pitch,
                    select: Some(Weapon::RailGun.into()),
                    ..Intent::IDLE
                },
                view_tick: now,
            },
        );
        session.step().unwrap();
        for event in &session.events {
            match *event {
                Event::Hit { victim, .. } if victim == target => hits += 1,
                Event::Killed { victim, .. } if victim == target => killed = true,
                _ => {}
            }
        }
        if killed {
            break;
        }
    }
    (hits, killed, session)
}

#[test]
fn friendly_fire_is_off_and_the_enemy_respawns_as_in_deathmatch() {
    // A teammate takes nothing.
    let (hits, killed, session) = rail_at(2, 600);
    assert_eq!((hits, killed), (0, false));
    let mate = &session.fighters[2];
    assert_eq!(mate.parts, PartDamage::fresh(&mate.build));
    // An enemy takes the rail and dies, the shooter scores the frag, and the enemy is back
    // after the respawn time.
    let (hits, killed, mut session) = rail_at(1, 600);
    assert!(hits > 0 && killed, "{hits} hits");
    assert_eq!(session.fighters[0].frags, 1);
    assert!(!session.fighters[1].alive());
    let respawn = session.fighters[1].respawn_at.unwrap();
    assert!(respawn > session.ticks() && respawn <= session.ticks() + session.rules.respawn_ticks);
    while session.ticks() < respawn + 1 {
        session.step().unwrap();
    }
    assert!(session.fighters[1].alive());
    assert!(matches!(session.phase, Phase::Playing { .. }));
}

#[test]
fn snapshots_carry_the_control_point_exactly() {
    let mut session = match_of(rules());
    session.stand(0, [150.0, 0.0, 150.0]).unwrap();
    session.stand(1, [-150.0, 0.0, 150.0]).unwrap();
    idle(&mut session, 90);
    let snapshot = session.snapshot();
    assert_eq!(snapshot.control, session.control);
    assert_eq!(snapshot.control.unwrap().holder, Holder::Contested);
    let back = decode_snapshot(&encode_snapshot(&snapshot)).unwrap();
    assert_eq!(back, snapshot);
}

/// A 12-bot control-point match on the assembly works for `seconds`.
fn bot_match(seed: u64, seconds: u32) -> (Session, [u32; 4], usize) {
    let rules = Rules {
        frag_limit: 0,
        ..Rules::deathmatch(seed).in_mode(Mode::ControlPoint)
    };
    let mut session = Session::on_map(MapId::AssemblyWorks, rules).unwrap();
    assert_eq!(
        session.control.unwrap().zone,
        control::zone_of(Some(MapId::AssemblyWorks))
    );
    // Ticks: nobody, Blue, Red, contested.
    let mut holders = [0u32; 4];
    let mut kills = 0;
    for _ in 0..seconds * POINT_TICKS {
        session.step().unwrap();
        holders[match session.control.unwrap().holder {
            Holder::Empty => 0,
            Holder::Team(team) => 1 + usize::from(team),
            Holder::Contested => 3,
        }] += 1;
        for event in &session.events {
            match *event {
                Event::Killed { .. } => kills += 1,
                // Nobody hurts a teammate.
                Event::Hit {
                    victim,
                    attacker: Some(attacker),
                    ..
                } if attacker != victim => {
                    assert_ne!(session.team(victim), session.team(attacker), "friendly hit");
                }
                _ => {}
            }
        }
    }
    (session, holders, kills)
}

#[test]
fn bots_contest_the_zone_on_the_assembly_works() {
    let (session, holders, kills) = bot_match(5, 90);
    println!(
        "holders (nobody, Blue, Red, contested) {holders:?}, points {:?}, {kills} kills",
        points(&session)
    );
    assert!(
        session
            .fighters
            .iter()
            .all(|fighter| matches!(fighter.pilot, Pilot::Bot(_)))
    );
    // Both teams reach the zone, fight over it and score.
    assert!(holders[1] > 0 && holders[2] > 0, "{holders:?}");
    assert!(holders[3] > 0, "never contested: {holders:?}");
    assert!(kills > 0);
}

#[test]
fn a_control_point_bot_match_replays_exactly() {
    let play = |seed| encode_snapshot(&bot_match(seed, 20).0.snapshot());
    assert_eq!(play(3), play(3));
    assert_ne!(play(3), play(4));
}
