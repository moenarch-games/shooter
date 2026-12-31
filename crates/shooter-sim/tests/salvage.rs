//! Battlefield weapon salvage on the host (`shooter_sim::salvage`, Atlas D2.i184.1, shooter#184):
//! intact weapons that come off a robot (support lost, or the robot destroyed) lie as items and
//! destroyed ones do not; a press within reach mounts the nearest item on a free forward socket
//! with its health and mod, or in place of the held weapon (which drops, never discarded), or is
//! refused; contested claims resolve once; the mounted copy is held and fires; items expire and
//! the round's end clears them; the wire carries presses, items and events; a match with salvage
//! replays bit for bit.
// The platform's floats only check results here; the simulation uses libm (clippy.toml).
#![allow(clippy::disallowed_methods)]

use shooter_sim::bindings::{
    ALL_GUNS_BUTTON, Binding, BindingState, Bindings, Mode, Output, Pressed, Source, Target,
};
use shooter_sim::mechanics::Layout;
use shooter_sim::physics::Vec3i;
use shooter_sim::robot::parts::{LASER, RAIL_GUN};
use shooter_sim::robot::{BETA, FULL_FRONT, PartId, RAIL_RACK, STANDARD};
use shooter_sim::salvage::{LIFETIME_TICKS, Salvage};
use shooter_sim::weapons::{Select, cycled};
use shooter_sim::wire::{decode_input, decode_snapshot, encode_input, encode_snapshot};
use shooter_sim::{Arena, Assembly, Event, Input, Intent, Rules, Session, Spawn};

const PEOPLE: [u32; 3] = [1, 2, 3];
/// The rail rack's long rail, carrying the rifle, shotgun, blade and grapple (parts 4 to 7).
const LONG_RAIL: PartId = PartId(3);

fn arena() -> Arena {
    Arena {
        half_size: 3_000,
        pieces: Vec::new(),
        pads: Vec::new(),
        posts: Vec::new(),
        spawn: Vec3i::new(0, 0, -600),
        spawn_yaw: 0,
        spawns: vec![
            Spawn {
                feet: Vec3i::new(0, 0, 600),
                yaw: 32_768,
            },
            Spawn {
                feet: Vec3i::new(-1_500, 0, 0),
                yaw: 0,
            },
        ],
        module_pads: Vec::new(),
        waypoints: Vec::new(),
        placements: Vec::new(),
        repair_anchors: Vec::new(),
        machinery: shooter_sim::machinery::Machinery::default(),
        stations: Vec::new(),
    }
}

/// `slots` people, slot 1 the rail rack (weapons on a rail to cut loose), the others `build`.
fn match_of(slots: u8, build: Assembly) -> Session {
    match_in(slots, build, arena())
}

fn match_in(slots: u8, build: Assembly, map: Arena) -> Session {
    let rules = Rules {
        slots,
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
    let mut session = Session::with_rules(map, rules).unwrap();
    for (slot, id) in PEOPLE.iter().take(usize::from(slots)).enumerate() {
        session.join(*id).unwrap();
        let build = if slot == 1 { RAIL_RACK } else { build };
        session.fighters[slot].configured = build;
        session.rebuild(u8::try_from(slot).unwrap(), build).unwrap();
    }
    session.stand(0, [0.0, 0.0, -800.0]).unwrap();
    session.stand(1, [0.0, 0.0, 0.0]).unwrap();
    if slots > 2 {
        session.stand(2, [0.0, 0.0, 800.0]).unwrap();
    }
    idle(&mut session, 10);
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

fn idle(session: &mut Session, ticks: u32) {
    for _ in 0..ticks {
        step(session, &[]);
    }
}

const PRESS: Intent = Intent {
    salvage: true,
    ..Intent::IDLE
};

/// `slots` press salvage this tick (the others idle).
fn press(session: &mut Session, slots: &[usize]) {
    let mut intents = vec![Intent::IDLE; session.fighters.len()];
    for slot in slots {
        intents[*slot] = PRESS;
    }
    step(session, &intents);
}

fn index_of(build: &Assembly, part: PartId) -> usize {
    build.parts().iter().position(|p| p.id == part).unwrap()
}

/// Slot 1's part `part` takes `amount` damage now (and whatever it carries comes off).
fn hurt(session: &mut Session, part: PartId, amount: i32) {
    let b = &mut session.fighters[1];
    let build = b.build;
    b.parts
        .hurt(&build, index_of(&build, part), amount)
        .unwrap();
}

/// Cuts the rail rack's long rail away: its four weapons come off whole.
fn cut_rail(session: &mut Session) -> Vec<Salvage> {
    hurt(session, LONG_RAIL, 1_000);
    step(session, &[]);
    session.salvage.clone()
}

/// Stands `slot` with its feet where `item` lies.
fn beside(session: &mut Session, slot: u8, item: &Salvage) {
    #[allow(clippy::cast_precision_loss)]
    let feet = [item.at.x as f32, item.at.y as f32, item.at.z as f32];
    session.stand(slot, feet).unwrap();
}

#[test]
fn battered_guns_survive_the_loss_of_their_support_with_remaining_health() {
    let mut session = match_of(2, STANDARD);
    for id in [4, 5] {
        hurt(&mut session, PartId(id), 45);
    }
    let items = cut_rail(&mut session);
    assert_eq!(items.len(), 4);
    for item in &items[..2] {
        assert_eq!(item.health, 15);
    }
}

#[test]
fn intact_weapons_that_come_off_lie_as_items_and_destroyed_ones_do_not() {
    let mut session = match_of(2, STANDARD);
    // The rifle on the rail is destroyed first: it leaves nothing.
    hurt(&mut session, PartId(4), 1_000);
    step(&mut session, &[]);
    assert!(session.salvage.is_empty(), "{:?}", session.salvage);
    let items = cut_rail(&mut session);
    let kinds: Vec<_> = items.iter().map(|item| item.kind).collect();
    let rack = |id| RAIL_RACK.part(PartId(id)).unwrap().kind;
    assert_eq!(
        kinds,
        [rack(5), rack(6), rack(7)],
        "the shotgun, blade and grapple"
    );
    for item in &items {
        assert_eq!(item.from, 1);
        assert_eq!(item.expires_in, LIFETIME_TICKS - 1);
        assert_eq!(item.health, BETA.part_type(item.kind).unwrap().health);
        assert!(item.at.y.abs() < 20, "on the floor: {:?}", item.at);
    }
    let dropped = session
        .events
        .iter()
        .any(|event| matches!(event, Event::SalvageDropped { from: 1, .. }));
    assert!(dropped, "announced as they came off");
    // IDs are stable and distinct.
    let mut ids: Vec<u16> = items.iter().map(|item| item.id).collect();
    ids.dedup();
    assert_eq!(ids.len(), 3);
}

#[test]
fn weapons_lost_in_the_air_lie_on_the_ground_below() {
    let mut session = match_of(2, STANDARD);
    session.stand(1, [0.0, 700.0, 0.0]).unwrap();
    let items = cut_rail(&mut session);
    assert_eq!(items.len(), 4);
    assert!(session.fighters[1].feet()[1] > 600.0, "it still flies");
    for item in &items {
        assert!(item.at.y.abs() < 20, "on the floor: {:?}", item.at);
    }
}

#[test]
fn a_robot_destroyed_leaves_its_intact_weapons() {
    let mut session = match_of(2, STANDARD);
    // The rifle is damaged first: its item keeps what it has left.
    hurt(&mut session, PartId(4), 25);
    // It self-destructs: everything it carries comes off with it.
    let destruct = Intent {
        destruct: true,
        ..Intent::IDLE
    };
    step(&mut session, &[Intent::IDLE, destruct]);
    idle(&mut session, shooter_sim::destruct::COUNTDOWN_TICKS);
    assert!(!session.fighters[1].alive());
    let rifle = session
        .salvage
        .iter()
        .find(|item| item.kind == RAIL_RACK.part(PartId(4)).unwrap().kind)
        .expect("the rifle lies there");
    assert_eq!(
        rifle.health,
        BETA.part_type(rifle.kind).unwrap().health - 25
    );
    assert_eq!(session.salvage.len(), 6, "every weapon of the rack");
}

#[test]
fn a_claim_mounts_the_weapon_with_its_health_and_it_is_held_and_fires() {
    let mut session = match_of(2, STANDARD);
    hurt(&mut session, PartId(5), 7);
    let items = cut_rail(&mut session);
    let damaged = *items
        .iter()
        .find(|item| item.kind == RAIL_RACK.part(PartId(5)).unwrap().kind)
        .unwrap();
    assert_eq!(
        damaged.health,
        BETA.part_type(damaged.kind).unwrap().health - 7
    );
    beside(&mut session, 0, &damaged);
    idle(&mut session, 5);
    let before = session.fighters[0].build;
    press(&mut session, &[0]);
    let taken = session.events.iter().find_map(|event| match *event {
        Event::SalvageTaken { slot: 0, id, part } => Some((id, part)),
        _ => None,
    });
    let (id, part) = taken.expect("A took it");
    // The rail's weapons lie on one spot: the tie goes to the lowest ID.
    let shotgun = *items.iter().find(|item| item.id == id).unwrap();
    assert_eq!(id, items.iter().map(|item| item.id).min().unwrap());
    let a = &session.fighters[0];
    assert_eq!(a.build.parts().len(), before.parts().len() + 1);
    let index = index_of(&a.build, part);
    assert_eq!(a.parts.health()[index], shotgun.health);
    assert!(a.parts.attached(index));
    assert!(session.salvage.iter().all(|item| item.id != shotgun.id));
    // It is A's to hold and fire, its own copy.
    let select = Intent {
        select: Some(Select::Part(part)),
        ..Intent::IDLE
    };
    step(&mut session, &[select]);
    assert_eq!(session.fighters[0].arsenal.held.part, part);
    let fire = Intent {
        fire: true,
        ..Intent::IDLE
    };
    let mut fired = false;
    for _ in 0..60 {
        step(&mut session, &[fire]);
        fired |= session.events.iter().any(
            |event| matches!(event, Event::Fired { slot: 0, part: fired, .. } if *fired == part),
        );
    }
    assert!(fired, "the salvaged shotgun fires");
    // It is A's for this life only: it respawns as its configured build.
    assert_eq!(session.fighters[0].configured, STANDARD);
}

#[test]
fn with_no_free_mount_the_held_weapon_is_swapped_or_the_claim_refused() {
    // Its front is full. A laser replaces the turret shotgun, which drops.
    let mut session = match_of(2, FULL_FRONT);
    let mut laser = Salvage {
        carrier: None,
        bag_slot: 0,
        install: None,
        id: 900,
        kind: LASER.id,
        health: 30,
        modification: None,
        at: Vec3i::new(0, 0, -800),
        from: 1,
        expires_in: LIFETIME_TICKS,
    };
    session.salvage.push(laser);
    let held = session.fighters[0].arsenal.held;
    press(&mut session, &[0]);
    let a = &session.fighters[0];
    let index = index_of(&a.build, held.part);
    assert_eq!(a.build.parts()[index].kind, LASER.id);
    assert_eq!(a.parts.health()[index], 30);
    assert_eq!(a.arsenal.held.part, held.part);
    let dropped = session.salvage.last().expect("the held weapon lies there");
    assert_eq!(
        BETA.part_type(dropped.kind).unwrap().id,
        FULL_FRONT.part(held.part).unwrap().kind
    );
    assert_eq!(dropped.from, 0);
    // The arm can carry the larger rail gun too. On the fixed flamethrower
    // mount the neighbouring blade blocks its second cell.
    let mut session = match_of(2, FULL_FRONT);
    laser.kind = RAIL_GUN.id;
    laser.health = 60;
    session.salvage.push(laser);
    press(&mut session, &[0]);
    assert_eq!(
        session.fighters[0].build.part(held.part).unwrap().kind,
        RAIL_GUN.id
    );
    // Select the fixed gun and try the same swap.
    let mut session = match_of(2, FULL_FRONT);
    step(
        &mut session,
        &[Intent {
            select: Some(Select::Weapon(shooter_sim::Weapon::Flamethrower)),
            ..Intent::IDLE
        }],
    );
    assert_eq!(
        session.fighters[0].arsenal.held.weapon,
        shooter_sim::Weapon::Flamethrower
    );
    session.salvage.push(laser);
    let before = session.fighters[0].build;
    press(&mut session, &[0]);
    assert!(
        session
            .events
            .iter()
            .any(|event| matches!(event, Event::SalvageRefused { slot: 0, id: 900 }))
    );
    assert_eq!(session.fighters[0].build, before);
    assert_eq!(session.salvage.len(), 1);
}

#[test]
fn two_claims_on_one_item_resolve_once_to_the_nearer() {
    let mut session = match_of(3, STANDARD);
    let item = Salvage {
        carrier: None,
        bag_slot: 0,
        install: None,
        id: 7,
        kind: LASER.id,
        health: 40,
        modification: None,
        at: Vec3i::new(0, 0, 0),
        from: 1,
        expires_in: LIFETIME_TICKS,
    };
    // B (the rack) out of the way; A and C both in reach, C nearer.
    session.stand(1, [1_500.0, 0.0, 1_500.0]).unwrap();
    session.stand(0, [-120.0, 0.0, 0.0]).unwrap();
    session.stand(2, [60.0, 0.0, 0.0]).unwrap();
    idle(&mut session, 3);
    session.salvage = vec![item];
    let (a, c) = (session.fighters[0].build, session.fighters[2].build);
    press(&mut session, &[0, 2]);
    let taken: Vec<u8> = session
        .events
        .iter()
        .filter_map(|event| match *event {
            Event::SalvageTaken { slot, id: 7, .. } => Some(slot),
            _ => None,
        })
        .collect();
    assert_eq!(taken, [2]);
    assert_eq!(session.fighters[0].build, a, "A got nothing");
    assert_ne!(session.fighters[2].build, c);
    assert!(session.salvage.is_empty());
}

#[test]
fn items_expire_and_the_round_end_clears_them() {
    let mut session = match_of(2, STANDARD);
    cut_rail(&mut session);
    assert_eq!(
        session.salvage.len(),
        4,
        "the rifle, shotgun, blade and grapple"
    );
    idle(&mut session, LIFETIME_TICKS);
    assert!(session.salvage.is_empty());
}

#[test]
fn presses_items_and_events_travel_on_the_wire() {
    let sent = encode_input(PRESS, 3, None, None);
    assert!(decode_input(&sent).unwrap().intent.salvage);
    let mut session = match_of(2, STANDARD);
    cut_rail(&mut session);
    let snapshot = session.snapshot();
    let decoded = decode_snapshot(&encode_snapshot(&snapshot)).unwrap();
    assert_eq!(decoded.salvage, session.salvage);
    assert_eq!(decoded.next_salvage, session.next_salvage);
    // A forged item (a destroyed weapon, health 0) is refused.
    let mut forged = snapshot.clone();
    forged.salvage[0].health = 0;
    assert!(decode_snapshot(&encode_snapshot(&forged)).is_err());
}

#[test]
fn a_salvage_match_replays_bit_for_bit() {
    let play = || {
        let mut session = match_of(2, STANDARD);
        let items = cut_rail(&mut session);
        beside(&mut session, 0, &items[0]);
        let mut bytes = Vec::new();
        for tick in 0..120 {
            let a = if tick % 20 == 0 { PRESS } else { Intent::IDLE };
            step(&mut session, &[a]);
            bytes.extend(encode_snapshot(&session.snapshot()));
        }
        (session.fighters[0].build, bytes)
    };
    let (build, bytes) = play();
    assert_ne!(build, STANDARD, "A mounted salvage");
    assert!(play().1 == bytes, "the match replays bit for bit");
}

/// What slot 0's control layout `layout` fires this tick with `buttons` held, on its build now.
fn group_fires(session: &Session, layout: &Bindings, buttons: u8) -> Vec<PartId> {
    let a = &session.fighters[0];
    let actuators = Layout::connected(&a.build, a.parts.lost());
    let actions = layout.pruned(&actuators).act(
        &actuators,
        &mut BindingState::default(),
        Pressed {
            buttons,
            ..Pressed::default()
        },
    );
    actions.triggers.parts().to_vec()
}

#[test]
fn the_weapon_cycle_and_groups_after_a_live_salvage() {
    // shooter#74's follow-up: the cycle (wheel, Q/E) reaches a salvaged copy like any other,
    // and the layout's weapon groups keep firing the copies they name.
    let mut session = match_of(2, STANDARD);
    let layout = Bindings::preset_of(&STANDARD);
    let configured_guns = Layout::of(&STANDARD).guns;
    assert_eq!(
        group_fires(&session, &layout, 1 << ALL_GUNS_BUTTON),
        configured_guns
    );
    let items = cut_rail(&mut session);
    beside(&mut session, 0, &items[0]);
    idle(&mut session, 5);
    press(&mut session, &[0]);
    let part = session
        .events
        .iter()
        .find_map(|event| match *event {
            Event::SalvageTaken { slot: 0, part, .. } => Some(part),
            _ => None,
        })
        .expect("A took it");
    assert!(STANDARD.part(part).is_none(), "on a new socket: a new part");

    // The cycle steps through every copy it carries now, the salvaged one among them.
    let armed = session.fighters[0].instances();
    let mut at = session.fighters[0].arsenal.held;
    let mut visited = Vec::new();
    for _ in 0..armed.len() {
        at = cycled(at, 1, &armed).unwrap();
        visited.push(at.part);
    }
    assert!(visited.contains(&part), "{visited:?} misses {part:?}");
    let select = Intent {
        select: Some(Select::Part(part)),
        ..Intent::IDLE
    };
    step(&mut session, &[select]);
    assert_eq!(session.fighters[0].arsenal.held.part, part);

    // The layout made for the configured build: its all-guns group still fires the copies it
    // names, not the salvaged one (no group grows by itself); a group naming it fires it.
    assert_eq!(
        group_fires(&session, &layout, 1 << ALL_GUNS_BUTTON),
        configured_guns
    );
    let mut own = layout.clone();
    own.bindings.push(Binding {
        source: Source::Button(4),
        mode: Mode::Hold,
        output: Output::Fire,
        invert: false,
        strength: 100,
        targets: vec![Target {
            part,
            invert: false,
        }],
    });
    let a = &session.fighters[0];
    assert_eq!(
        own.check(&Layout::connected(&a.build, a.parts.lost())),
        Ok(())
    );
    assert_eq!(group_fires(&session, &own, 1 << 4), [part]);
    let mut fired = false;
    for _ in 0..60 {
        let triggers = group_fires(&session, &own, 1 << 4).into_iter().collect();
        step(
            &mut session,
            &[Intent {
                triggers,
                ..Intent::IDLE
            }],
        );
        fired |= session.events.iter().any(
            |event| matches!(event, Event::Fired { slot: 0, part: fired, .. } if *fired == part),
        );
    }
    assert!(fired, "its group fires the salvaged copy");

    // A salvaged copy that takes the held weapon's place keeps its part ID, so every group
    // naming that part fires the new weapon.
    let mut session = match_of(2, FULL_FRONT);
    let layout = Bindings::preset_of(&FULL_FRONT);
    let held = session.fighters[0].arsenal.held.part;
    session.salvage.push(Salvage {
        carrier: None,
        bag_slot: 0,
        install: None,
        id: 900,
        kind: LASER.id,
        health: 30,
        modification: None,
        at: Vec3i::new(0, 0, -800),
        from: 1,
        expires_in: LIFETIME_TICKS,
    });
    press(&mut session, &[0]);
    let a = &session.fighters[0];
    assert_eq!(a.build.parts()[index_of(&a.build, held)].kind, LASER.id);
    assert!(group_fires(&session, &layout, 1 << ALL_GUNS_BUTTON).contains(&held));
}

#[test]
fn field_edits_keep_damage_and_restore_moving_bodies_through_the_wire() {
    use shooter_sim::salvage::Rebuild;
    let mut session = match_of(2, STANDARD);
    let intent = |command| {
        let input = Intent {
            rebuild: Some(command),
            ..Intent::IDLE
        };
        let decoded = decode_input(&encode_input(input, 7, None, None))
            .unwrap()
            .intent;
        assert_eq!(decoded, input);
        decoded
    };
    for part in [PartId(0), PartId(20)] {
        step(&mut session, &[intent(Rebuild::Drop(part))]);
        assert!(session.salvage.is_empty(), "root and occupied support stay");
    }
    for id in [5, 7, 21, 6] {
        let part = PartId(id);
        let before = session.fighters[0].build;
        let old = before.part(part).unwrap();
        let index = before.parts().iter().position(|p| p.id == part).unwrap();
        session.fighters[0].parts.hurt(&before, index, 7);
        let health = session.fighters[0].parts.health()[index];
        let at = before
            .candidate()
            .parts
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .mount
            .unwrap();
        step(&mut session, &[intent(Rebuild::Drop(part))]);
        assert!(session.fighters[0].build.part(part).is_none());
        let item = session.salvage[0];
        assert_eq!(
            (item.kind, item.health, item.modification),
            (old.kind, health, old.modification)
        );
        let snapshot = session.snapshot();
        assert_eq!(
            decode_snapshot(&encode_snapshot(&snapshot))
                .unwrap()
                .salvage,
            snapshot.salvage
        );
        step(
            &mut session,
            &[intent(Rebuild::Mount {
                item: item.id,
                at: shooter_sim::robot::RawMount { socket: 255, ..at },
            })],
        );
        assert_eq!(session.salvage.len(), 1);
        step(
            &mut session,
            &[intent(Rebuild::Mount { item: item.id, at })],
        );
        for remaining in (1..=shooter_sim::salvage::INSTALL_TICKS).rev() {
            let pending = session.salvage[0];
            assert_eq!(pending.install.unwrap().remaining, remaining);
            assert!(pending.reach(pending.at).is_none());
            assert!(session.fighters[0].build.part(part).is_none());
            let snapshot = session.snapshot();
            assert_eq!(
                decode_snapshot(&encode_snapshot(&snapshot))
                    .unwrap()
                    .salvage,
                snapshot.salvage
            );
            step(
                &mut session,
                &[intent(Rebuild::Mount { item: item.id, at })],
            );
        }
        assert!(session.salvage.is_empty());
        let me = &session.fighters[0];
        let new_index = me
            .build
            .parts()
            .iter()
            .position(|p| p.mount == old.mount)
            .unwrap();
        assert_eq!(me.parts.health()[new_index], health);
        assert_eq!(me.configured, STANDARD);
        idle(&mut session, 4);
    }
}

#[test]
fn losing_a_support_while_installing_releases_the_part() {
    use shooter_sim::salvage::Rebuild;
    let mut session = match_of(2, STANDARD);
    let edit = |action| Intent {
        rebuild: Some(action),
        ..Intent::IDLE
    };
    let at = STANDARD
        .candidate()
        .parts
        .into_iter()
        .find(|p| p.id == 21)
        .unwrap()
        .mount
        .unwrap();
    step(&mut session, &[edit(Rebuild::Drop(PartId(21)))]);
    let item = session.salvage[0];
    step(&mut session, &[edit(Rebuild::Mount { item: item.id, at })]);
    assert!(session.salvage[0].install.is_some());
    session.damage_part(0, PartId(20), 200);
    step(&mut session, &[]);
    let released = session.salvage.iter().find(|s| s.id == item.id).unwrap();
    assert!(released.install.is_none());
    assert_eq!(released.health, item.health);
    assert!(released.reach(released.at).is_some());
}

fn magnetic_aim(session: &Session, at: [f32; 3]) -> Intent {
    let (yaw, pitch) = shooter_sim::aim::at(Some(&session.world), session.local().eye(), at);
    Intent {
        yaw,
        pitch,
        grapple: true,
        ..Intent::IDLE
    }
}

#[test]
fn magnet_tows_both_robots_and_releases() {
    let mut session = match_of(2, STANDARD);
    let at = session.fighters[1].hitboxes().get(0).unwrap().center;
    let intent = magnetic_aim(&session, at);
    step(&mut session, &[intent]);
    let hook = session.local().hook.unwrap();
    assert!(
        matches!(
            hook.target,
            shooter_sim::grapple::Target::Robot { slot: 1, .. }
        ),
        "{hook:?}"
    );
    let snapshot = session.snapshot();
    assert_eq!(
        decode_snapshot(&encode_snapshot(&snapshot)).unwrap(),
        snapshot
    );
    let a = session.local().feet()[2];
    let b = session.fighters[1].feet()[2];
    for _ in 0..22 {
        step(&mut session, &[intent]);
    }
    let da = session.local().feet()[2] - a;
    let db = b - session.fighters[1].feet()[2];
    assert!(da > 10. && db > 10., "{da} {db}");
    assert!(session.local().hook.unwrap().anchor[2] < hook.anchor[2]);
    step(&mut session, &[]);
    assert!(session.local().hook.is_none());
}

fn loose_laser() -> Salvage {
    Salvage {
        id: 53,
        at: Vec3i::new(0, 0, -260),
        health: 25,
        from: 1,
        kind: LASER.id,
        modification: None,
        expires_in: LIFETIME_TICKS,
        carrier: None,
        bag_slot: 0,
        install: None,
    }
}

#[test]
fn magnet_hits_cover_before_a_weapon_or_robot() {
    let mut map = arena();
    map.pieces.push(shooter_sim::Piece::Block {
        center: Vec3i::new(0, 200, -500),
        half: Vec3i::new(250, 200, 12),
    });
    let mut session = match_in(2, STANDARD, map);
    session.salvage.push(loose_laser());
    let intent = magnetic_aim(&session, [0., 0., -260.]);
    step(&mut session, &[intent]);
    assert_eq!(
        session.local().hook.unwrap().target,
        shooter_sim::grapple::Target::Arena
    );
    assert_eq!(session.salvage[0].at, loose_laser().at);
}

#[test]
fn releasing_the_magnet_cancels_the_pickup() {
    let mut session = match_of(2, STANDARD);
    let item = loose_laser();
    session.salvage.push(item);
    let intent = magnetic_aim(&session, [0., 0., -260.]);
    step(&mut session, &[intent]);
    assert!(session.retrieving(item.id));
    idle(&mut session, 20);
    assert!(!session.retrieving(item.id));
    assert_eq!(session.salvage[0].at, item.at);
    assert!(session.salvage[0].install.is_none());
}

#[test]
fn full_robot_retrieves_the_weapon_without_swapping() {
    let mut session = match_of(2, FULL_FRONT);
    session.salvage.push(loose_laser());
    let intent = magnetic_aim(&session, [0., 0., -260.]);
    for _ in 0..25 {
        step(&mut session, &[intent]);
    }
    assert!(session.local().hook.is_none());
    assert_eq!(session.local().build, FULL_FRONT);
    // No socket is free: it is carried, never swapped in.
    let item = session.salvage[0];
    assert!(item.install.is_none());
    assert_eq!(item.carrier, Some(0));
    assert_eq!(shooter_sim::salvage::carried(&session.salvage, 0), 1);
}

#[test]
fn magnet_returns_the_weapon_under_the_reticle_and_uses_the_install_lock() {
    let mut session = match_of(2, STANDARD);
    let item = loose_laser();
    session.salvage.push(Salvage {
        id: 52,
        at: Vec3i::new(110, 0, -750),
        ..item
    });
    session.salvage.push(item);
    let intent = magnetic_aim(&session, [0., 0., -260.]);
    step(&mut session, &[intent]);
    assert!(
        matches!(
            session.local().hook.map(|h| h.target),
            Some(shooter_sim::grapple::Target::Weapon { id: 53, .. })
        ),
        "{:?}",
        session.events
    );
    let snapshot = session.snapshot();
    assert_eq!(
        decode_snapshot(&encode_snapshot(&snapshot)).unwrap(),
        snapshot
    );
    let start = session.local().hook.unwrap().anchor;
    for _ in 1..shooter_sim::grapple::LAUNCH_TICKS {
        step(&mut session, &[intent]);
        assert_eq!(session.local().hook.unwrap().anchor, start);
    }
    for _ in 0..20 {
        step(&mut session, &[intent]);
    }
    assert!(session.local().hook.is_none());
    assert!(
        session.salvage[1].install.is_some(),
        "{:?}",
        session.salvage
    );
    idle(&mut session, 40);
    assert_eq!(session.salvage.len(), 1);
    assert_eq!(session.salvage[0].id, 52);
    let at = session
        .local()
        .build
        .parts()
        .iter()
        .position(|p| p.kind == LASER.id)
        .unwrap();
    assert_eq!(session.local().parts.health()[at], 25);
}

fn inventory(order: shooter_sim::salvage::Rebuild) -> Intent {
    let intent = Intent {
        rebuild: Some(order),
        ..Intent::IDLE
    };
    assert_eq!(
        decode_input(&encode_input(intent, 1, None, None))
            .unwrap()
            .intent,
        intent
    );
    intent
}

#[test]
fn carrying_six_parts_blocks_overflow_and_other_claims_until_dropped() {
    use shooter_sim::salvage::{CAPACITY, Rebuild, carried};
    let mut s = match_of(2, STANDARD);
    let at = Vec3i::new(0, 0, -800);
    for id in 0..=6 {
        s.salvage.push(Salvage {
            id,
            at,
            expires_in: 15,
            ..loose_laser()
        });
    }
    for _ in 0..7 {
        step(&mut s, &[inventory(Rebuild::Collect)]);
    }
    assert_eq!(carried(&s.salvage, 0), CAPACITY);
    assert_eq!(s.fighters[0].build, STANDARD);
    step(
        &mut s,
        &[
            inventory(Rebuild::Store(PartId(7))),
            inventory(Rebuild::Discard(0)),
        ],
    );
    assert_eq!(s.fighters[0].build, STANDARD);
    idle(&mut s, 20);
    assert_eq!(s.salvage.len(), CAPACITY);
    assert!(
        s.salvage
            .iter()
            .all(|i| i.carrier == Some(0) && i.reach(at).is_none())
    );
    let snap = s.snapshot();
    assert_eq!(
        decode_snapshot(&encode_snapshot(&snap)).unwrap().salvage,
        s.salvage
    );
    s.stand(0, [500., 0., -800.]).unwrap();
    step(&mut s, &[inventory(Rebuild::Discard(0))]);
    let dropped = s.salvage[0];
    assert!(dropped.loose() && dropped.at.x > 450);
    assert_eq!(dropped.health, 25);
    step(&mut s, &[inventory(Rebuild::Collect)]);
    assert_eq!(carried(&s.salvage, 0), CAPACITY);
    s.damage_part(0, PartId(0), 10000);
    step(&mut s, &[]);
    assert_eq!(carried(&s.salvage, 0), 0);
    assert!(s.salvage.iter().filter(|i| i.id < 6).all(Salvage::loose));
}

#[test]
fn a_stored_part_can_only_be_fitted_by_its_owner_after_moving_away() {
    use shooter_sim::salvage::{INSTALL_TICKS, Rebuild};
    let mut s = match_of(2, STANDARD);
    let at = STANDARD
        .candidate()
        .parts
        .into_iter()
        .find(|p| p.id == 7)
        .unwrap()
        .mount
        .unwrap();
    step(&mut s, &[inventory(Rebuild::Store(PartId(7)))]);
    let part = s.salvage[0];
    assert_eq!(part.carrier, Some(0));
    s.stand(0, [500., 0., -800.]).unwrap();
    beside(&mut s, 1, &part);
    step(&mut s, &[Intent::IDLE, inventory(Rebuild::Collect)]);
    assert_eq!(s.salvage[0], part);
    step(&mut s, &[inventory(Rebuild::Mount { item: part.id, at })]);
    assert_eq!(s.salvage[0].install.unwrap().slot, 0);
    idle(&mut s, u32::from(INSTALL_TICKS));
    assert!(s.salvage.is_empty());
    assert!(
        s.fighters[0]
            .build
            .parts()
            .iter()
            .any(|p| p.kind == part.kind)
    );
}

#[test]
fn bag_numbers_survive_gaps_and_snapshots_and_new_items_fill_the_gap() {
    use shooter_sim::salvage::Rebuild;
    let mut s = match_of(2, STANDARD);
    for id in [5, 3, 7] {
        s.salvage.push(Salvage {
            id,
            at: Vec3i::new(0, 0, -800),
            ..loose_laser()
        });
        step(&mut s, &[inventory(Rebuild::Collect)]);
    }
    let slots = |s: &Session| {
        s.salvage
            .iter()
            .filter(|i| i.carrier.is_some())
            .map(|i| (i.id, i.bag_slot))
            .collect::<Vec<_>>()
    };
    assert_eq!(slots(&s), [(5, 0), (3, 1), (7, 2)]);
    step(&mut s, &[inventory(Rebuild::Discard(3))]);
    assert_eq!(slots(&s), [(5, 0), (7, 2)]);
    let mut snap = s.snapshot();
    assert_eq!(
        decode_snapshot(&encode_snapshot(&snap)).unwrap().salvage,
        s.salvage
    );
    snap.salvage[2].bag_slot = 0;
    assert!(decode_snapshot(&encode_snapshot(&snap)).is_err());
    step(&mut s, &[inventory(Rebuild::Collect)]);
    assert_eq!(slots(&s), [(5, 0), (3, 1), (7, 2)]);
}
