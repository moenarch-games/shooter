//! The energy blade swings where it is mounted, not at the robot's eye, and the energy sword is a
//! longer, stronger blade (`shooter_sim::melee`; owner, 2026-12-29).
// The platform's floats only check results here; the simulation uses libm (clippy.toml).
#![allow(clippy::disallowed_methods)]

use shooter_sim::mechanics::placements;
use shooter_sim::melee::{BLADE, SWORD};
use shooter_sim::physics::Vec3i;
use shooter_sim::robot::parts::{ENERGY_BLADE, ENERGY_SWORD};
use shooter_sim::robot::{FIELD, PartId, PartType, RawMount, RawPart, STANDARD};
use shooter_sim::{Arena, Assembly, Event, Input, Intent, Rules, Session, Spawn, Weapon};

const PEOPLE: [u32; 2] = [1, 2];
const SWUNG: PartId = PartId(100);

/// The standard build with `blades` instead of its own, each by itself, at every socket it fits,
/// with the height of the blade's centre at rest.
fn mounted(blade: &PartType) -> Vec<(f32, Assembly)> {
    let mut bare = STANDARD.candidate();
    bare.parts.retain(|part| part.kind != ENERGY_BLADE.id.0);
    let parents: Vec<u8> = bare.parts.iter().map(|part| part.id).collect();
    let mut found = Vec::new();
    for parent in parents {
        for socket in 0..=u8::MAX {
            let mut candidate = bare.clone();
            candidate.parts.push(RawPart {
                id: SWUNG.0,
                kind: blade.id.0,
                mount: Some(RawMount {
                    parent,
                    socket,
                    ..RawMount::default()
                }),
                modification: None,
            });
            if let Ok(build) = FIELD.validate(&candidate) {
                let at = build.parts().iter().position(|p| p.id == SWUNG).unwrap();
                found.push((placements(&build)[at].centre[1], build));
            }
        }
    }
    assert!(!found.is_empty(), "{} fits nowhere", blade.key);
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found
}

/// A (slot 0, `build`) swings once at B (the standard build) `away` units ahead: the strike's
/// start and end, and what B's parts lost.
fn swing(build: Assembly, away: f32) -> Option<([f32; 3], [f32; 3], i32)> {
    let arena = Arena {
        half_size: 2_000,
        pieces: Vec::new(),
        pads: Vec::new(),
        posts: Vec::new(),
        spawn: Vec3i::new(0, 0, 0),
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
    };
    let rules = Rules {
        slots: 2,
        bots: false,
        local: false,
        ..Rules::solo()
    };
    let mut session = Session::with_rules(arena, rules).unwrap();
    for (slot, build) in [build, STANDARD].into_iter().enumerate() {
        session.join(PEOPLE[slot]).unwrap();
        session.fighters[slot].configured = build;
        session.rebuild(u8::try_from(slot).unwrap(), build).unwrap();
    }
    session.stand(0, [0.0, 0.0, 0.0]).unwrap();
    session.stand(1, [0.0, 0.0, away]).unwrap();
    let step = |session: &mut Session, melee: bool| {
        for (slot, id) in PEOPLE.into_iter().enumerate() {
            let intent = Intent {
                melee: melee && slot == 0,
                ..Intent::IDLE
            };
            let input = Input {
                sequence: session.fighters[slot].ack + 1,
                intent,
                view_tick: session.ticks(),
            };
            session.queue(id, input);
        }
        session.step().unwrap();
    };
    for _ in 0..20 {
        step(&mut session, false);
    }
    let health = |session: &Session| -> i32 {
        let health = session.fighters[1].parts.health();
        health.iter().map(|&part| i32::from(part)).sum()
    };
    let before = health(&session);
    step(&mut session, true);
    let strike = session.events.iter().find_map(|event| match *event {
        Event::Beam {
            weapon: Weapon::EnergyBlade,
            from,
            end,
            ..
        } => Some((from, end)),
        _ => None,
    })?;
    Some((strike.0, strike.1, before - health(&session)))
}

#[test]
fn a_blade_strikes_at_the_height_it_is_mounted() {
    let builds = mounted(&ENERGY_BLADE);
    let (low, high) = (builds.first().unwrap(), builds.last().unwrap());
    assert!(high.0 - low.0 > 50.0, "{} to {}", low.0, high.0);
    let (low_from, low_end, _) = swing(low.1, 150.0).unwrap();
    let (high_from, high_end, _) = swing(high.1, 150.0).unwrap();
    assert!(
        high_from[1] - low_from[1] > 40.0,
        "{low_from:?} {high_from:?}"
    );
    assert!(high_end[1] - low_end[1] > 30.0, "{low_end:?} {high_end:?}");
    // It meets the other robot level with the blade as far as that robot reaches.
    assert!((low_end[1] - low_from[1]).abs() < 30.0);
}

#[test]
fn the_sword_reaches_further_and_cuts_deeper() {
    let blade = mounted(&ENERGY_BLADE).last().unwrap().1;
    let sword = mounted(&ENERGY_SWORD).last().unwrap().1;
    let (_, _, blade_cut) = swing(blade, 200.0).unwrap();
    let (_, _, sword_cut) = swing(sword, 200.0).unwrap();
    assert!(blade_cut > 0 && blade_cut <= BLADE.damage);
    assert!(sword_cut > blade_cut && sword_cut <= SWORD.damage);
    assert!(swing(blade, 330.0).is_none(), "out of the blade's reach");
    assert!(swing(sword, 330.0).is_some());
}
