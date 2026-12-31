//! Contested module pickups on the host (`shooter_sim::pickups`): who takes a pad when several
//! reach it, the pad's respawn, a module lasting the life until its uses are spent, its drop at
//! death with its uses left, who takes a drop when several reach it, a drop's lifetime, the round
//! and map transitions, the rail capacitor's lag-compensated hits and frags, thrusters, fighters
//! of different builds, a client predicting a drop's pickup, pads holding weapons and ammunition,
//! every map's catalogue, and the wire.
// The platform's floats only check results here; the simulation uses libm (clippy.toml).
#![allow(clippy::disallowed_methods)]

use shooter_sim::aim;
use shooter_sim::damage::PartDamage;
use shooter_sim::physics::Vec3i;
use shooter_sim::pickups::{
    DROP_LIFETIME_TICKS, Drop, Entry, Item, PAD_RESPAWN_TICKS, RAIL_CAPACITOR_DAMAGE_PERCENT,
    RAIL_CAPACITOR_SHOTS, THRUSTER_JUMP_SUBUNITS_PER_TICK, THRUSTER_JUMPS,
};
use shooter_sim::player::{
    JUMP_VELOCITY_SUBUNITS_PER_TICK, KILL_HEIGHT_UNITS, PLAYER_HALF_EXTENTS,
};
use shooter_sim::robot::parts::{CHASSIS_S, RAIL_GUN};
use shooter_sim::robot::{ARMORY, BETA, HEAVY, MARKSMAN, SKIRMISHER};
use shooter_sim::salvage::{LIFETIME_TICKS, PAD_STOCK, Rebuild};
use shooter_sim::scenarios;
use shooter_sim::tour::{end_of, run_legs};
use shooter_sim::wire::Snapshot;
use shooter_sim::wire::{decode_snapshot, encode_snapshot};
use shooter_sim::{
    Arena, ArenaModule, Assembly, Carried, Event, Input, Intent, MapId, ModulePad, Phase, Rules,
    Session, Spawn, Weapon,
};

const A: u32 = 1;
const B: u32 = 2;

fn pad(at: [i32; 3], module: ArenaModule) -> ModulePad {
    ModulePad::of(Vec3i::new(at[0], at[1], at[2]), module)
}

/// An open floor with `pads`, A's spawn point 6 m south of its centre and B's 6 m north.
fn duel_arena(pads: Vec<ModulePad>) -> Arena {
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
        module_pads: pads,
        waypoints: Vec::new(),
        placements: Vec::new(),
        repair_anchors: Vec::new(),
        machinery: shooter_sim::machinery::Machinery::default(),
        stations: Vec::new(),
    }
}

/// A faces B 12 m apart on an open floor with `pads`; both people, no bots.
fn duel(pads: Vec<ModulePad>) -> Session {
    let rules = Rules {
        slots: 2,
        bots: false,
        bot_presets: false,
        local: false,
        seed: 0,
        frag_limit: 2,
        time_limit_ticks: 0,
        intermission_ticks: 60,
        respawn_ticks: 30,
        handling: shooter_sim::handling::Handling::SIMULATION,
        balance: shooter_sim::balance::Balance::STANDARD,
        mode: shooter_sim::Mode::Deathmatch,
    };
    let mut session = Session::with_rules(duel_arena(pads), rules).unwrap();
    assert_eq!(session.join(A).unwrap(), Some(0));
    assert_eq!(session.join(B).unwrap(), Some(1));
    session
}

/// `slot` is built as `build` this life and the next (a fighter fires only what it carries).
fn equip(session: &mut Session, slot: usize, build: Assembly) {
    session.fighters[slot].configured = build;
    session.rebuild(u8::try_from(slot).unwrap(), build).unwrap();
}

/// Puts `slot` standing still with its feet at `feet` (units).
fn stand_at(session: &mut Session, slot: u8, feet: [f32; 3]) {
    session.stand(slot, feet).unwrap();
    session.fighters[usize::from(slot)].arsenal.held = session.fighters[usize::from(slot)]
        .copy(Weapon::EnergyRifle)
        .unwrap_or_default();
}

fn taken(session: &Session) -> Vec<(u8, u8, ArenaModule)> {
    session
        .events
        .iter()
        .filter_map(|event| match *event {
            Event::ModuleTaken { slot, pad, module } => Some((slot, pad, module)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_contested_pad_goes_to_the_nearest_fighter_then_the_lowest_slot() {
    // Equally near: the lowest slot.
    let mut session = duel(vec![pad([0, 0, 0], ArenaModule::RailCapacitor)]);
    stand_at(&mut session, 0, [40.0, 0.0, 0.0]);
    stand_at(&mut session, 1, [-40.0, 0.0, 0.0]);
    session.step().unwrap();
    assert_eq!(taken(&session), [(0, 0, ArenaModule::RailCapacitor)]);
    assert_eq!(
        session.fighters[0].carried,
        Some(Carried::fresh(ArenaModule::RailCapacitor))
    );
    assert_eq!(session.fighters[1].carried, None);
    assert_eq!(session.pickups[0].ready_in, PAD_RESPAWN_TICKS);

    // Nearer wins whatever the slot.
    let mut session = duel(vec![pad([0, 0, 0], ArenaModule::Thrusters)]);
    stand_at(&mut session, 0, [55.0, 0.0, 0.0]);
    stand_at(&mut session, 1, [-20.0, 0.0, 30.0]);
    session.step().unwrap();
    assert_eq!(taken(&session), [(1, 0, ArenaModule::Thrusters)]);
    assert_eq!(session.fighters[0].carried, None);

    // Two pads in one tick: each to its own nearest fighter.
    let mut session = duel(vec![
        pad([0, 0, 0], ArenaModule::RailCapacitor),
        pad([500, 0, 0], ArenaModule::Thrusters),
    ]);
    stand_at(&mut session, 0, [500.0, 0.0, 0.0]);
    stand_at(&mut session, 1, [0.0, 0.0, 0.0]);
    session.step().unwrap();
    assert_eq!(
        taken(&session),
        [
            (1, 0, ArenaModule::RailCapacitor),
            (0, 1, ArenaModule::Thrusters)
        ]
    );
}

#[test]
fn a_taken_pad_comes_back_after_its_respawn_time() {
    let mut session = duel(vec![pad([0, 0, -600], ArenaModule::RailCapacitor)]);
    // A spawned on the pad and took it on the first tick.
    session.step().unwrap();
    assert_eq!(taken(&session), [(0, 0, ArenaModule::RailCapacitor)]);
    // B waits on the empty pad.
    stand_at(&mut session, 0, [0.0, 0.0, 600.0]);
    stand_at(&mut session, 1, [0.0, 0.0, -600.0]);
    let mut waited = 1;
    loop {
        session.step().unwrap();
        waited += 1;
        if !taken(&session).is_empty() {
            break;
        }
        assert!(waited <= PAD_RESPAWN_TICKS, "the pad never came back");
    }
    assert_eq!(waited, PAD_RESPAWN_TICKS + 1);
    assert_eq!(taken(&session), [(1, 0, ArenaModule::RailCapacitor)]);
}

/// One input for `id` holding `intent`, seen now.
fn send(session: &mut Session, id: u32, sequence: u32, intent: Intent) {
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

/// A module lasts the whole life, however long, until its uses run out: each thruster jump
/// spends one and the last one spends the module; the next jump is a plain one.
#[test]
fn a_module_lasts_the_life_until_its_uses_are_spent() {
    let mut session = duel(vec![pad([0, 0, -600], ArenaModule::Thrusters)]);
    session.step().unwrap();
    // Off the pad, so it is not taken again when it comes back.
    stand_at(&mut session, 0, [300.0, 0.0, -600.0]);
    // Longer than the pad's respawn: no timer runs it down.
    for _ in 0..PAD_RESPAWN_TICKS + 600 {
        session.step().unwrap();
    }
    assert_eq!(
        session.fighters[0].carried,
        Some(Carried::fresh(ArenaModule::Thrusters))
    );
    let mut sequence = 0;
    let mut jump = |session: &mut Session| {
        sequence += 1;
        let jump = Intent {
            jump: true,
            ..Intent::IDLE
        };
        send(session, A, sequence, jump);
        session.step().unwrap();
        let spent = session.events.contains(&Event::ModuleSpent {
            slot: 0,
            module: ArenaModule::Thrusters,
        });
        sequence += 1;
        send(session, A, sequence, Intent::IDLE);
        let mut peak = 0.0f32;
        for _ in 0..160 {
            session.step().unwrap();
            peak = peak.max(session.fighters[0].feet()[1]);
        }
        assert!(session.fighters[0].grounded());
        (peak, spent)
    };
    let thruster = {
        let (peak, spent) = jump(&mut session);
        assert!(!spent);
        peak
    };
    assert_eq!(
        session.fighters[0].carried.map(|c| c.uses_left),
        Some(THRUSTER_JUMPS - 1)
    );
    for left in (0..THRUSTER_JUMPS - 1).rev() {
        let (peak, spent) = jump(&mut session);
        assert!((peak - thruster).abs() < 1.0, "{peak} {thruster}");
        assert_eq!(spent, left == 0);
        assert_eq!(
            session.fighters[0].carried.map(|c| c.uses_left),
            (left > 0).then_some(left)
        );
    }
    let (plain, spent) = jump(&mut session);
    assert!(!spent);
    assert!(plain < thruster - 100.0, "{plain} {thruster}");
}

/// B (built heavy, 12 m off) rockets A, whose root chassis it first takes down to its last
/// point, until A dies; `sequence` is B's last input.
fn rocket_a(session: &mut Session, sequence: &mut u32) {
    let a = &mut session.fighters[0];
    let chassis = PartDamage::root(&a.build).unwrap();
    let build = a.build;
    a.parts
        .hurt(&build, chassis, i32::from(CHASSIS_S.health) - 1);
    for _ in 0..120 {
        *sequence += 1;
        session.queue(
            B,
            Input {
                sequence: *sequence,
                intent: Intent {
                    yaw: 32_768,
                    pitch: -1_500,
                    fire: true,
                    select: Some(Weapon::RocketLauncher.into()),
                    ..Intent::IDLE
                },
                view_tick: session.ticks(),
            },
        );
        session.step().unwrap();
        if session.events.contains(&Event::Killed {
            victim: 0,
            killer: Some(1),
            weapon: Some(Weapon::RocketLauncher),
        }) {
            return;
        }
    }
    panic!("B's rockets never killed A");
}

fn dropped(session: &Session) -> Vec<(u8, Carried)> {
    session
        .events
        .iter()
        .filter_map(|event| match *event {
            Event::ModuleDropped { slot, carried } => Some((slot, carried)),
            _ => None,
        })
        .collect()
}

fn retaken(session: &Session) -> Vec<(u8, u8, Carried)> {
    session
        .events
        .iter()
        .filter_map(|event| match *event {
            Event::DropTaken {
                slot,
                from,
                carried,
            } => Some((slot, from, carried)),
            _ => None,
        })
        .collect()
}

#[allow(clippy::cast_precision_loss)]
fn feet_of(center: Vec3i) -> [f32; 3] {
    [center.x as f32, center.y as f32, center.z as f32]
}

/// A dying carrier loses the effect and leaves its module where it fell with the uses it had
/// left; another robot of another build takes it with those uses and uses it; the pad keeps its
/// own clock throughout.
#[test]
fn death_drops_the_module_with_its_uses_left_for_any_robot_to_take() {
    let mut session = duel(vec![pad([0, 0, -600], ArenaModule::Thrusters)]);
    // B fires the heavy build's rockets.
    equip(&mut session, 1, HEAVY);
    session.step().unwrap();
    assert_eq!(taken(&session), [(0, 0, ArenaModule::Thrusters)]);
    let taken_at = session.ticks();
    // Two of its jumps spent.
    let four = Carried {
        module: ArenaModule::Thrusters,
        uses_left: THRUSTER_JUMPS - 2,
    };
    session.fighters[0].carried = Some(four);
    let mut sequence = 0;
    rocket_a(&mut session, &mut sequence);
    assert!(!session.fighters[0].alive());
    assert_eq!(session.fighters[0].carried, None);
    assert_eq!(dropped(&session), [(0, four)]);
    assert_eq!(session.drops.len(), 1);
    let drop = session.drops[0];
    assert_eq!((drop.carried, drop.from), (four, 0));
    assert!(drop.expires_in >= DROP_LIFETIME_TICKS - 1, "{drop:?}");
    // Where A fell: its spawn point, give or take the blast's shove.
    assert!(
        drop.center.x.abs() < 100 && (drop.center.z + 600).abs() < 100,
        "{drop:?}"
    );
    // The pad keeps its own clock.
    assert_eq!(
        session.pickups[0].ready_in,
        PAD_RESPAWN_TICKS - (session.ticks() - taken_at)
    );
    // B, the heavy build, takes it with its uses left, not a fresh module.
    stand_at(&mut session, 1, feet_of(drop.center));
    session.step().unwrap();
    assert_eq!(retaken(&session), [(1, 0, four)]);
    assert_eq!(session.fighters[1].carried, Some(four));
    assert!(session.drops.is_empty());
    assert_eq!(
        session.pickups[0].ready_in,
        PAD_RESPAWN_TICKS - (session.ticks() - taken_at)
    );
    // And jumps on it.
    for _ in 0..30 {
        session.step().unwrap();
    }
    sequence += 1;
    send(
        &mut session,
        B,
        sequence,
        Intent {
            jump: true,
            ..Intent::IDLE
        },
    );
    session.step().unwrap();
    assert_eq!(
        session.fighters[1].carried.map(|c| c.uses_left),
        Some(THRUSTER_JUMPS - 3)
    );
    // A respawned carrying nothing: the drop went to B, and the pad is not back.
    assert!(session.fighters[0].alive());
    assert_eq!(session.fighters[0].carried, None);
}

/// A carrier that spent its module, or that falls out of the arena, drops nothing.
#[test]
fn a_spent_module_or_a_fall_drops_nothing() {
    let mut session = duel(Vec::new());
    equip(&mut session, 1, HEAVY);
    // Its last use spent: nothing left to drop.
    session.fighters[0].carried = Carried {
        module: ArenaModule::RailCapacitor,
        uses_left: 1,
    }
    .spend();
    assert_eq!(session.fighters[0].carried, None);
    let mut sequence = 0;
    rocket_a(&mut session, &mut sequence);
    assert!(dropped(&session).is_empty());
    assert!(session.drops.is_empty());

    let mut session = duel(Vec::new());
    session.fighters[0].carried = Some(Carried::fresh(ArenaModule::Thrusters));
    #[allow(clippy::cast_precision_loss)]
    stand_at(
        &mut session,
        0,
        [0.0, (KILL_HEIGHT_UNITS - 100) as f32, 0.0],
    );
    session.step().unwrap();
    assert!(session.events.contains(&Event::Killed {
        victim: 0,
        killer: None,
        weapon: None,
    }));
    assert_eq!(session.fighters[0].carried, None);
    assert!(dropped(&session).is_empty());
    assert!(session.drops.is_empty());
}

fn lying(at: [i32; 3], carried: Carried, from: u8) -> Drop {
    Drop {
        center: Vec3i::new(at[0], at[1], at[2]),
        carried,
        from,
        expires_in: DROP_LIFETIME_TICKS,
    }
}

#[test]
fn a_contested_drop_goes_to_the_nearest_fighter_then_the_lowest_slot() {
    let two = Carried {
        module: ArenaModule::RailCapacitor,
        uses_left: 2,
    };
    // Equally near: the lowest slot.
    let mut session = duel(Vec::new());
    session.drops.push(lying([0, 0, 0], two, 1));
    stand_at(&mut session, 0, [40.0, 0.0, 0.0]);
    stand_at(&mut session, 1, [-40.0, 0.0, 0.0]);
    session.step().unwrap();
    assert_eq!(retaken(&session), [(0, 1, two)]);
    assert_eq!(session.fighters[0].carried, Some(two));
    assert_eq!(session.fighters[1].carried, None);
    assert!(session.drops.is_empty());

    // Nearer wins whatever the slot, and replaces the module it carried.
    let mut session = duel(Vec::new());
    session.drops.push(lying([0, 0, 0], two, 0));
    session.fighters[1].carried = Some(Carried::fresh(ArenaModule::Thrusters));
    stand_at(&mut session, 0, [55.0, 0.0, 0.0]);
    stand_at(&mut session, 1, [-20.0, 0.0, 30.0]);
    session.step().unwrap();
    assert_eq!(retaken(&session), [(1, 0, two)]);
    assert_eq!(session.fighters[0].carried, None);
    assert_eq!(session.fighters[1].carried, Some(two));

    // Two drops in one tick: each to its own nearest fighter, oldest first.
    let mut session = duel(Vec::new());
    let thrusters = Carried::fresh(ArenaModule::Thrusters);
    session.drops.push(lying([0, 0, 0], two, 1));
    session.drops.push(lying([500, 0, 0], thrusters, 0));
    stand_at(&mut session, 0, [500.0, 0.0, 0.0]);
    stand_at(&mut session, 1, [0.0, 0.0, 0.0]);
    session.step().unwrap();
    assert_eq!(retaken(&session), [(1, 1, two), (0, 0, thrusters)]);
}

/// An untaken drop lies its lifetime, then is gone; so are the round's drops at its end.
#[test]
fn drops_are_gone_after_their_lifetime_and_at_the_round_end() {
    let thrusters = Carried::fresh(ArenaModule::Thrusters);
    let mut session = duel(Vec::new());
    session.drops.push(lying([1_000, 0, 0], thrusters, 1));
    for _ in 1..DROP_LIFETIME_TICKS {
        session.step().unwrap();
    }
    assert_eq!(session.drops.len(), 1);
    assert_eq!(session.drops[0].expires_in, 1);
    session.step().unwrap();
    assert!(session.drops.is_empty());

    let mut session = duel(Vec::new());
    session.drops.push(lying([1_000, 0, 0], thrusters, 1));
    session.phase = Phase::Playing {
        ends_at: Some(session.ticks() + 1),
    };
    session.step().unwrap();
    assert!(
        session
            .events
            .iter()
            .any(|e| matches!(e, Event::RoundOver { .. }))
    );
    assert!(session.drops.is_empty());
    for _ in 0..61 {
        session.step().unwrap();
    }
    assert!(matches!(session.phase, Phase::Playing { .. }));
    assert!(session.drops.is_empty());
}

/// A rocket kill dropping a module, and B taking it: the snapshots from the kill on.
fn drop_scenario() -> Vec<Snapshot> {
    let mut session = duel(Vec::new());
    equip(&mut session, 1, HEAVY);
    session.fighters[0].carried = Some(Carried {
        module: ArenaModule::RailCapacitor,
        uses_left: 3,
    });
    let mut sequence = 0;
    rocket_a(&mut session, &mut sequence);
    let mut snapshots = vec![session.snapshot()];
    let center = session.drops[0].center;
    for _ in 0..10 {
        session.step().unwrap();
        snapshots.push(session.snapshot());
    }
    stand_at(&mut session, 1, feet_of(center));
    session.step().unwrap();
    snapshots.push(session.snapshot());
    snapshots
}

#[test]
fn drops_round_trip_on_the_wire_and_replay_exactly() {
    let snapshots = drop_scenario();
    assert_eq!(snapshots, drop_scenario());
    let events: Vec<&Event> = snapshots.iter().flat_map(|s| &s.events).collect();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::ModuleDropped { slot: 0, .. }))
    );
    assert!(events.iter().any(|e| matches!(
        e,
        Event::DropTaken {
            slot: 1,
            from: 0,
            carried: Carried { uses_left: 3, .. }
        }
    )));
    assert_eq!(snapshots[1].drops.len(), 1);
    assert!(snapshots.last().unwrap().drops.is_empty());
    for snapshot in &snapshots {
        assert_eq!(
            decode_snapshot(&encode_snapshot(snapshot)).unwrap(),
            *snapshot
        );
    }
    // A drop out of range is malformed.
    let mut bad = snapshots[1].clone();
    bad.drops[0].carried.uses_left = 0;
    assert!(decode_snapshot(&encode_snapshot(&bad)).is_err());
    let mut bad = snapshots[1].clone();
    bad.drops[0].expires_in = DROP_LIFETIME_TICKS + 1;
    assert!(decode_snapshot(&encode_snapshot(&bad)).is_err());
}

/// A client predicting from the host's snapshot (its drops included) takes a drop on the tick
/// the host does, with the same uses.
#[test]
fn a_client_predicts_taking_a_drop_as_the_host_does() {
    let three = Carried {
        module: ArenaModule::Thrusters,
        uses_left: 3,
    };
    let mut host = duel(Vec::new());
    // Three metres ahead of A, B's dropped thrusters.
    host.drops.push(lying([0, 0, -300], three, 1));
    host.step().unwrap();
    let snapshot = decode_snapshot(&encode_snapshot(&host.snapshot())).unwrap();
    let me = snapshot.of_player(A).unwrap().clone();
    let mut predictor = Session::new(duel_arena(Vec::new())).unwrap();
    predictor.fighters[0].parts = me.parts;
    predictor.fighters[0].ammo = me.ammo;
    predictor
        .place(0, me.robot.as_ref().unwrap(), me.motion, me.held, me.hook)
        .unwrap();
    predictor.fighters[0].energy = me.energy;
    predictor.fighters[0].carried = me.carried;
    predictor.drops.clone_from(&snapshot.drops);
    let walk = Intent {
        forward: 1,
        ..Intent::IDLE
    };
    let mut taken_at = (None, None);
    for sequence in 1..120 {
        send(&mut host, A, sequence, walk);
        host.step().unwrap();
        predictor.tick(walk).unwrap();
        let tick = host.ticks();
        if !retaken(&host).is_empty() {
            assert_eq!(retaken(&host), [(0, 1, three)]);
            taken_at.0 = Some(tick);
        }
        if !retaken(&predictor).is_empty() {
            assert_eq!(retaken(&predictor), [(0, 1, three)]);
            taken_at.1 = Some(tick);
        }
        assert_eq!(
            predictor.local().carried,
            host.fighters[0].carried,
            "tick {tick}"
        );
        assert_eq!(predictor.drops, host.drops, "tick {tick}");
    }
    assert!(taken_at.0.is_some(), "A never reached the drop");
    assert_eq!(taken_at.0, taken_at.1);
}

#[test]
fn a_fresh_round_clears_the_modules_and_readies_every_pad() {
    let mut session = duel(vec![
        pad([0, 0, -600], ArenaModule::RailCapacitor),
        pad([0, 0, 600], ArenaModule::Thrusters),
    ]);
    session.step().unwrap();
    assert!(session.fighters.iter().all(|f| f.carried.is_some()));
    assert!(session.pickups.iter().all(|p| !p.ready()));
    // Off the pads; the round ends now.
    stand_at(&mut session, 0, [400.0, 0.0, 0.0]);
    stand_at(&mut session, 1, [-400.0, 0.0, 0.0]);
    session.phase = Phase::Intermission {
        winner: None,
        restarts_at: session.ticks() + 5,
    };
    let carried: Vec<_> = session.fighters.iter().map(|f| f.carried).collect();
    for _ in 0..5 {
        session.step().unwrap();
    }
    // Nothing runs down or comes back between rounds.
    assert_eq!(
        session
            .fighters
            .iter()
            .map(|f| f.carried)
            .collect::<Vec<_>>(),
        carried
    );
    session.step().unwrap();
    assert!(matches!(session.phase, Phase::Playing { .. }));
    // Everyone is back on their spawn point, on the pads, and takes them again at once.
    assert_eq!(
        taken(&session),
        [
            (0, 0, ArenaModule::RailCapacitor),
            (1, 1, ArenaModule::Thrusters)
        ]
    );
    assert!(
        session
            .fighters
            .iter()
            .all(|f| f.carried.is_some_and(|c| c.uses_left == c.module.uses()))
    );
}

/// Every map starts with its own pads ready and nothing dropped (a match moving to another map
/// starts there afresh: no carried module or drop crosses over).
#[test]
fn every_map_starts_with_its_own_pads_ready() {
    for map in MapId::ALL {
        let arena = map.arena();
        let session = Session::on_map(map, Rules::deathmatch(1)).unwrap();
        let pads: Vec<ModulePad> = session.pickups.iter().map(|p| p.pad).collect();
        assert_eq!(pads, arena.module_pads, "{map}");
        assert!(session.pickups.iter().all(|p| p.ready()), "{map}");
        assert!(session.drops.is_empty(), "{map}");
        assert!(session.snapshot().drops.is_empty(), "{map}");
        assert!(
            session.fighters.iter().all(|f| f.carried.is_none()),
            "{map}"
        );
        let snapshot = session.snapshot();
        assert_eq!(snapshot.pickups.len(), arena.module_pads.len(), "{map}");
        for (state, pad) in snapshot.pickups.iter().zip(&arena.module_pads) {
            assert_eq!(state.center, pad.center);
            assert!(pad.items.iter().any(|entry| entry.item == state.item));
            assert_eq!(state.ready_in, 0);
        }
    }
}

/// Every map has a weapon and a movement module, all on open, standable ground away from the
/// spawn points and the jump pads.
#[test]
fn every_map_places_a_weapon_and_a_movement_module_at_contested_points() {
    use shooter_sim::pickups::{Class, REACH_UNITS};
    for map in MapId::ALL {
        let arena = map.arena();
        let classes: Vec<Class> = arena
            .module_pads
            .iter()
            .map(|p| p.module().class())
            .collect();
        assert!(
            classes.contains(&Class::Weapon) && classes.contains(&Class::Movement),
            "{map}"
        );
        for pad in &arena.module_pads {
            for spawn in arena.spawn_points() {
                let d = (spawn.feet.x - pad.center.x).abs() + (spawn.feet.z - pad.center.z).abs();
                assert!(d > 4 * REACH_UNITS, "{pad:?} next to {spawn:?}");
            }
            assert!(
                arena.pad_under(pad.center).is_none(),
                "{pad:?} on a jump pad"
            );
            // A fighter walks onto it from one side or another (or along the platform's top to
            // it).
            let sides = [(-200, 0), (200, 0), (0, -200), (0, 200)];
            assert!(
                sides.iter().any(|(x, z)| {
                    let beside = Vec3i::new(pad.center.x + x, pad.center.y, pad.center.z + z);
                    arena.clear_walk(beside, pad.center)
                }),
                "{pad:?}"
            );
        }
    }
}

/// A (slot 0) faces B 12 m away, B strafes out of the line of fire for 12 ticks, then A fires the
/// rail gun having seen B `seen_ticks_ago`; A is built as `build` and, with `capacitor`, took the
/// rail capacitor from a pad on its spawn point. The damage B took, if hit.
fn rail_duel(seen_ticks_ago: u32, build: Assembly, capacitor: bool) -> Option<i32> {
    let pads = if capacitor {
        vec![pad([0, 0, -600], ArenaModule::RailCapacitor)]
    } else {
        Vec::new()
    };
    let mut session = duel(pads);
    session.rebuild(0, build).unwrap();
    let mut sequence = 0;
    let mut step = |session: &mut Session, a: Intent, b: Intent, view_tick: u32| {
        sequence += 1;
        for (id, intent) in [(A, a), (B, Intent { yaw: 32_768, ..b })] {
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
    };
    let take = Intent {
        select: Some(Weapon::RailGun.into()),
        ..Intent::IDLE
    };
    for _ in 0..10 {
        let now = session.ticks();
        step(&mut session, take, Intent::IDLE, now);
    }
    assert_eq!(
        session.fighters[0].carried.map(|c| c.module),
        capacitor.then_some(ArenaModule::RailCapacitor)
    );
    // The reticle on B's chassis where it stands before it strafes.
    let (yaw, pitch) = at_chassis(&session);
    let aiming = Intent {
        yaw,
        pitch,
        ..Intent::IDLE
    };
    let strafe = Intent {
        strafe: 1,
        ..Intent::IDLE
    };
    for _ in 0..12 {
        let now = session.ticks();
        step(&mut session, aiming, strafe, now);
    }
    let fire = Intent {
        fire: true,
        ..aiming
    };
    let seen = session.ticks() - seen_ticks_ago;
    step(&mut session, fire, strafe, seen);
    session.events.iter().find_map(|event| match event {
        Event::Hit {
            victim: 1, damage, ..
        } => Some(*damage),
        _ => None,
    })
}

/// The rail capacitor changes the host's lag-compensated hits, not whether they land, and it
/// stacks on a build's rail mod.
#[test]
fn the_rail_capacitor_hits_harder_through_lag_compensation_on_any_build() {
    let shot = |build, capacitor| {
        (
            rail_duel(0, build, capacitor),
            rail_duel(12, build, capacitor),
        )
    };
    assert_eq!(shot(ARMORY, false), (None, Some(85)));
    let boosted = 85 * i32::from(RAIL_CAPACITOR_DAMAGE_PERCENT) / 100;
    assert_eq!(shot(ARMORY, true), (None, Some(boosted)));
    // The marksman's overcharger (125 %) and the capacitor (150 %) multiply: 187 %.
    assert_eq!(shot(MARKSMAN, false), (None, Some(106)));
    assert_eq!(shot(MARKSMAN, true), (None, Some(85 * 187 / 100)));
    // Builds without a rail mod get the same capacitor.
    assert_eq!(shot(HEAVY, true), (None, Some(boosted)));
    // A build without a rail gun cannot take one up (shooter#92): the skirmisher fires its
    // rapid-cycler rifle (9 a bolt), which the capacitor does not boost.
    assert_eq!(shot(SKIRMISHER, true), (None, Some(9)));
}

/// The yaw and pitch that put A's reticle ([`aim::at`]) on B's root chassis below the weapons on
/// its chest, where the host places it.
fn at_chassis(session: &Session) -> (u16, i16) {
    let eye = session.fighters[0].eye();
    let b = &session.fighters[1];
    let parts = b.hitboxes();
    let mut chassis = parts
        .get(PartDamage::root(&b.build).unwrap())
        .unwrap()
        .center;
    // Below the weapons on its chest.
    chassis[1] -= 20.0;
    aim::at(Some(&session.world), eye, chassis)
}

/// With the capacitor three rail hits (127 each) kill and score on B's root chassis (270; two
/// did while the chassis and then the control core had to break, before shooter#89), recharging in
/// three quarters of the time (while the pool pays); the carrier's frags count like any other.
#[test]
fn rail_capacitor_kills_score() {
    let mut session = duel(vec![pad([0, 0, -600], ArenaModule::RailCapacitor)]);
    equip(&mut session, 0, ARMORY);
    let mut shots = Vec::new();
    let mut kills = 0;
    for sequence in 1..=200 {
        let now = session.ticks();
        // The rail gun comes up while A takes the capacitor, then fires at B's root chassis.
        let (yaw, pitch) = at_chassis(&session);
        let intent = Intent {
            fire: sequence > 10,
            yaw,
            pitch,
            select: Some(Weapon::RailGun.into()),
            ..Intent::IDLE
        };
        session.queue(
            A,
            Input {
                sequence,
                intent,
                view_tick: now,
            },
        );
        session.step().unwrap();
        for event in &session.events {
            match *event {
                Event::Fired {
                    slot: 0,
                    weapon: Weapon::RailGun,
                    ..
                } => shots.push(session.ticks()),
                Event::Killed {
                    victim: 1,
                    killer: Some(0),
                    weapon: Some(Weapon::RailGun),
                } => kills += 1,
                _ => {}
            }
        }
        if kills > 0 {
            break;
        }
    }
    assert_eq!(kills, 1);
    assert_eq!(shots.len(), 3, "{shots:?}");
    // 72 ticks shipped, 54 with the capacitor; the generator's 0.4 a tick (the legs standing cost
    // nothing, shooter#128) pays the third's 45 within the refire too.
    assert_eq!(shots[1] - shots[0], 54);
    assert_eq!(shots[2] - shots[1], 54);
    assert_eq!(session.fighters[0].frags, 1);
    assert_eq!(session.fighters[1].deaths, 1);
    assert_eq!(
        session.fighters[0].carried.map(|c| c.uses_left),
        Some(RAIL_CAPACITOR_SHOTS - 3)
    );
}

/// The capacitor boosts its rail shots and no more: the last one spends it, and the gun is back
/// to the build's own pace and damage. Other weapons' shots spend nothing.
#[test]
fn the_rail_capacitor_is_spent_by_its_rail_shots() {
    let mut session = duel(vec![pad([0, 0, -600], ArenaModule::RailCapacitor)]);
    equip(&mut session, 0, ARMORY);
    // Facing away from B, at the wall.
    let shoot = |weapon: Weapon| Intent {
        yaw: 32_768,
        fire: true,
        select: Some(weapon.into()),
        ..Intent::IDLE
    };
    let mut sequence = 0;
    // The rifle fires a while first: it spends nothing.
    for _ in 0..60 {
        sequence += 1;
        send(&mut session, A, sequence, shoot(Weapon::EnergyRifle));
        session.step().unwrap();
    }
    assert_eq!(
        session.fighters[0].carried,
        Some(Carried::fresh(ArenaModule::RailCapacitor))
    );
    let mut shots = Vec::new();
    let mut spent_at = None;
    for _ in 0..1_000 {
        sequence += 1;
        send(&mut session, A, sequence, shoot(Weapon::RailGun));
        session.step().unwrap();
        for event in &session.events {
            match *event {
                Event::Fired {
                    slot: 0,
                    weapon: Weapon::RailGun,
                    ..
                } => shots.push(session.ticks()),
                Event::ModuleSpent {
                    slot: 0,
                    module: ArenaModule::RailCapacitor,
                } => spent_at = Some(session.ticks()),
                _ => {}
            }
        }
    }
    let boosted = usize::from(RAIL_CAPACITOR_SHOTS);
    assert!(shots.len() > boosted + 2, "{shots:?}");
    // Spent by the last boosted shot, as it fires.
    assert_eq!(spent_at, Some(shots[boosted - 1]));
    assert_eq!(session.fighters[0].carried, None);
    let gaps: Vec<u32> = shots.windows(2).map(|pair| pair[1] - pair[0]).collect();
    // The boosted shots recharge in 54 ticks, but each costs 45 energy (150 % of the rail
    // shot's 30) from the root chassis' 100, which its generator refills at 0.4 a tick (the legs
    // standing cost nothing, shooter#128): the second and third go out at the boosted pace, then
    // a shot waits for the pool to hold 45 again (92 ticks, then 113). Unboosted, a shot costs 30
    // and the generator pays it every 75 ticks, a little slower than the rail gun's own 72.
    assert_eq!(gaps[..boosted - 1], [54, 54, 92, 113], "{gaps:?}");
    assert!(
        gaps[boosted - 1..]
            .iter()
            .all(|gap| (74..=75).contains(gap)),
        "{gaps:?}"
    );
}

/// Any build takes any module, keeps its build (still valid), and gets the same effect: the
/// heavy robot jumps as high with thrusters as anyone, the skirmisher's rail gun is boosted.
#[test]
fn fighters_of_different_builds_take_and_use_any_module() {
    let mut session = duel(vec![
        pad([0, 0, -600], ArenaModule::Thrusters),
        pad([0, 0, 600], ArenaModule::RailCapacitor),
    ]);
    session.rebuild(0, HEAVY).unwrap();
    session.rebuild(1, SKIRMISHER).unwrap();
    session.step().unwrap();
    assert_eq!(
        taken(&session),
        [
            (0, 0, ArenaModule::Thrusters),
            (1, 1, ArenaModule::RailCapacitor)
        ]
    );
    assert_eq!(session.fighters[0].build, HEAVY);
    assert_eq!(session.fighters[1].build, SKIRMISHER);
    for fighter in &session.fighters {
        assert_eq!(BETA.validate(&fighter.build.candidate()), Ok(fighter.build));
    }
    assert_eq!(
        session.fighters[1]
            .tuning(shooter_sim::Instance::new(u8::MAX, Weapon::RailGun))
            .damage_percent,
        RAIL_CAPACITOR_DAMAGE_PERCENT
    );
    // Both jump: the thrusters leave faster.
    let jump = Intent {
        jump: true,
        ..Intent::IDLE
    };
    for (id, sequence) in [(A, 1), (B, 1)] {
        session.queue(
            id,
            Input {
                sequence,
                intent: jump,
                view_tick: 0,
            },
        );
    }
    let mut peaks = [0.0f32; 2];
    for _ in 0..60 {
        session.step().unwrap();
        for (slot, peak) in peaks.iter_mut().enumerate() {
            let y = session.fighters[slot].feet()[1];
            *peak = peak.max(y);
        }
    }
    let expected = |v: i32| {
        // v²/2g under the match's gravity, from subunits per tick.
        let units_per_second = v as f32 * 60.0 / 256.0;
        let gravity = -shooter_sim::player::GRAVITY.y as f32 * 3_600.0 / 256.0;
        units_per_second * units_per_second / (2.0 * gravity)
    };
    assert!(
        (peaks[0] - expected(THRUSTER_JUMP_SUBUNITS_PER_TICK)).abs() < 8.0,
        "{peaks:?}"
    );
    assert!(
        (peaks[1] - expected(JUMP_VELOCITY_SUBUNITS_PER_TICK)).abs() < 8.0,
        "{peaks:?}"
    );
}

#[test]
fn thrusters_lift_over_a_ledge_a_plain_jump_cannot() {
    let scenario = scenarios::THRUSTER_JUMP;
    let run = |arena: Arena| {
        let mut session = Session::new(arena).unwrap();
        run_legs(&mut session, scenario.legs).unwrap()
    };
    let half = PLAYER_HALF_EXTENTS.y as f32;
    // The thruster jump lifts the robot's feet above the 2 m ledge's top; a plain jump does not.
    // (Whether it lands on top is its build's: the standard robot's guns, 40 cm ahead of its
    // legs and 1.3 m up, meet the ledge's face just before its feet clear the lip.)
    let peak = |samples: &[shooter_sim::tour::Sample]| {
        samples
            .iter()
            .map(|sample| sample.center[1] - half)
            .fold(f32::MIN, f32::max)
    };
    let samples = run((scenario.arena)());
    assert!(peak(&samples) > 200.0, "{}", peak(&samples));
    let plain = run(Arena {
        module_pads: Vec::new(),
        waypoints: Vec::new(),
        placements: Vec::new(),
        repair_anchors: Vec::new(),
        machinery: shooter_sim::machinery::Machinery::default(),
        stations: Vec::new(),
        ..(scenario.arena)()
    });
    assert!(peak(&plain) < 200.0, "{}", peak(&plain));
    let bottom = end_of(&plain, "on the ledge").unwrap();
    assert!((bottom.center[1] - half).abs() < 3.0, "{bottom:?}");
}

#[test]
fn modules_and_pads_round_trip_on_the_wire() {
    let mut session = duel(vec![
        pad([0, 0, -600], ArenaModule::RailCapacitor),
        pad([300, 0, 0], ArenaModule::Thrusters),
    ]);
    let mut saw = (false, false);
    for _ in 0..3 {
        session.step().unwrap();
        let snapshot = session.snapshot();
        saw.0 |= snapshot
            .events
            .iter()
            .any(|e| matches!(e, Event::ModuleTaken { .. }));
        assert_eq!(
            decode_snapshot(&encode_snapshot(&snapshot)).unwrap(),
            snapshot
        );
    }
    let snapshot = session.snapshot();
    assert_eq!(
        snapshot.slot(0).unwrap().carried,
        Some(Carried {
            module: ArenaModule::RailCapacitor,
            uses_left: RAIL_CAPACITOR_SHOTS
        })
    );
    assert_eq!(snapshot.slot(1).unwrap().carried, None);
    assert_eq!(snapshot.pickups[0].ready_in, PAD_RESPAWN_TICKS - 2);
    assert_eq!(snapshot.pickups[1].ready_in, 0);
    // B jumps on its last thruster use.
    session.fighters[1].carried = Some(Carried {
        module: ArenaModule::Thrusters,
        uses_left: 1,
    });
    stand_at(&mut session, 1, [0.0, 0.0, 600.0]);
    send(
        &mut session,
        B,
        1,
        Intent {
            jump: true,
            ..Intent::IDLE
        },
    );
    session.step().unwrap();
    let snapshot = session.snapshot();
    saw.1 |= snapshot.events.contains(&Event::ModuleSpent {
        slot: 1,
        module: ArenaModule::Thrusters,
    });
    assert_eq!(
        decode_snapshot(&encode_snapshot(&snapshot)).unwrap(),
        snapshot
    );
    assert_eq!(saw, (true, true));
}

/// Pads that only ever hold one thing.
static RAIL_GUNS: [Entry; 1] = [Entry {
    item: Item::Part(RAIL_GUN.id),
    weight: 1,
    returns: 120,
}];
static BOXES: [Entry; 1] = [Entry {
    item: Item::Ammo([4, 0, 0]),
    weight: 1,
    returns: 90,
}];

fn holding(at: [i32; 3], items: &'static [Entry]) -> ModulePad {
    ModulePad {
        center: Vec3i::new(at[0], at[1], at[2]),
        items,
    }
}

/// The whole rail gun lying on the pad at `at`, by its salvage ID.
fn laid(session: &Session, at: [i32; 3]) -> Option<u16> {
    let at = Vec3i::new(at[0], at[1], at[2]);
    session
        .salvage
        .iter()
        .find(|item| item.loose() && item.from == PAD_STOCK && item.at == at)
        .inspect(|item| assert_eq!((item.kind, item.health), (RAIL_GUN.id, RAIL_GUN.health)))
        .map(|item| item.id)
}

#[test]
fn a_weapon_on_a_pad_is_picked_up_and_another_comes_after_its_time() {
    let at = [0, 0, -600];
    let mut session = duel(vec![holding(at, &RAIL_GUNS)]);
    let first = laid(&session, at).expect("ready at the start");
    // Standing on it takes nothing: it is picked up like any loose part.
    session.step().unwrap();
    assert_eq!(laid(&session, at), Some(first));
    let collect = Intent {
        rebuild: Some(Rebuild::Collect),
        ..Intent::IDLE
    };
    send(&mut session, A, 1, collect);
    session.step().unwrap();
    assert_eq!(laid(&session, at), None);
    let bag = session.salvage.iter().find(|item| item.id == first);
    assert_eq!(bag.unwrap().carrier, Some(0));
    session.step().unwrap();
    assert_eq!(session.pickups[0].ready_in, 120);
    for _ in 0..119 {
        session.step().unwrap();
        assert_eq!(laid(&session, at), None);
    }
    session.step().unwrap();
    let second = laid(&session, at).expect("the next one");
    assert_ne!(second, first);
    // Nobody wants it: it goes, and the pad moves on.
    for _ in 0..LIFETIME_TICKS + 1 {
        session.step().unwrap();
    }
    assert_eq!(laid(&session, at), None);
    assert!(!session.pickups[0].ready());
}

#[test]
fn an_ammunition_box_goes_to_a_robot_with_room_for_it() {
    let mut session = duel(vec![holding([0, 0, -600], &BOXES)]);
    equip(&mut session, 0, ARMORY);
    let capacity = session.fighters[0].magazines();
    assert!(capacity[0] >= 4, "the armory feeds a shotgun");
    // Full: it stays.
    session.fighters[0].ammo = capacity;
    session.step().unwrap();
    assert!(session.pickups[0].ready());
    session.fighters[0].ammo[0] = capacity[0] - 1;
    session.step().unwrap();
    assert_eq!(session.fighters[0].ammo, capacity);
    assert!(session.events.contains(&Event::AmmoTaken {
        slot: 0,
        from: PAD_STOCK,
        rounds: [1, 0, 0],
    }));
    // Gone whole, whatever fitted.
    assert_eq!(session.pickups[0].ready_in, 90);
}

/// Every map's catalogue comes up: over many rounds each item lies on its pad at a start, all of
/// it goes over the wire, and the same seed lays the same things.
#[test]
fn every_catalogued_item_comes_up_on_every_map() {
    for map in MapId::ALL {
        let pads = map.arena().module_pads;
        let mut seen: Vec<Vec<Item>> = vec![Vec::new(); pads.len()];
        for seed in 0..40 {
            let rules = Rules {
                slots: 1,
                bots: false,
                ..Rules::deathmatch(seed)
            };
            let snapshot = Session::on_map(map, rules).unwrap().snapshot();
            for (seen, state) in seen.iter_mut().zip(&snapshot.pickups) {
                if !seen.contains(&state.item) {
                    seen.push(state.item);
                }
                if let Item::Part(kind) = state.item {
                    let lies = snapshot.salvage.iter().any(|item| {
                        (item.kind, item.at, item.from) == (kind, state.center, PAD_STOCK)
                    });
                    assert!(lies, "{map}: {state:?}");
                }
            }
            assert_eq!(
                decode_snapshot(&encode_snapshot(&snapshot)).unwrap(),
                snapshot
            );
            if seed == 0 {
                assert_eq!(
                    Session::on_map(map, rules).unwrap().snapshot(),
                    snapshot,
                    "{map}"
                );
            }
        }
        for (pad, seen) in pads.iter().zip(seen) {
            assert_eq!(seen.len(), pad.items.len(), "{map}: {pad:?}: {seen:?}");
        }
    }
}
