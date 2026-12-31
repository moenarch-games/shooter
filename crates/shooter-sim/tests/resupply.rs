//! Resupply stations (`shooter_sim::resupply`, Atlas D2.i123.6, shooter#129): a robot refills at a
//! station only while it stands still within the station's reach, a tick at a time, never
//! past its connected storage; moving, leaving, dying and the round's end stop it; a contested
//! station serves one robot at a time (the nearest, then the lowest slot) and grants nothing twice;
//! a robot without the storage, or one full, takes nothing and keeps nobody out; rounds come on
//! the station's beat; the maps place paired resources in each half; and the
//! wire, a reconnect and a replay carry it.
// The platform's floats only check results here; the simulation uses libm (clippy.toml).
#![allow(clippy::disallowed_methods)]

use shooter_sim::physics::Vec3i;
use shooter_sim::resupply::{
    AMMO_INTERVAL_TICKS, ENERGY_PER_TICK, FUEL_PER_TICK, Resource, Resupplying, Station,
};
use shooter_sim::robot::{Ammo, Assembly, BETA, PartId, STANDARD};
use shooter_sim::wire::{decode_snapshot, encode_snapshot};
use shooter_sim::{Arena, Input, Intent, MapId, Piece, Rules, Session, Spawn};

const PEOPLE: [u32; 3] = [1, 2, 3];
const SHELLS: usize = Ammo::Shells.index();
/// Standing still, and shuffling on the spot.
const STAND: Intent = Intent::IDLE;
const MOVE: Intent = Intent {
    strafe: 1,
    ..Intent::IDLE
};

/// `build` without the parts `ids` (and still valid).
fn without(build: &Assembly, ids: &[u8]) -> Assembly {
    let mut candidate = build.candidate();
    candidate.parts.retain(|part| !ids.contains(&part.id));
    BETA.validate(&candidate).unwrap()
}

/// The standard build without its generator: nothing but a station refills its electricity.
fn unpowered() -> Assembly {
    without(&STANDARD, &[21])
}

fn station(resource: Resource, x: i32, z: i32) -> Station {
    Station {
        center: Vec3i::new(x, 0, z),
        resource,
    }
}

/// A (slot 0) stands at (0, -600) and B (slot 1) at (0, 600) on an open floor with `stations`; a
/// third (slot 2) at (160, -600) when given a third build. A round lasts `time_limit_ticks` (0:
/// for ever).
fn cell(stations: Vec<Station>, builds: &[Assembly], time_limit_ticks: u32) -> Session {
    let arena = Arena {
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
        stations,
    };
    let rules = Rules {
        slots: u8::try_from(builds.len()).unwrap(),
        bots: false,
        bot_presets: false,
        local: false,
        seed: 0,
        frag_limit: 0,
        time_limit_ticks,
        intermission_ticks: 60,
        respawn_ticks: 30,
        handling: shooter_sim::handling::Handling::SIMULATION,
        balance: shooter_sim::balance::Balance::STANDARD,
        mode: shooter_sim::Mode::Deathmatch,
    };
    let mut session = Session::with_rules(arena, rules).unwrap();
    for (slot, build) in builds.iter().enumerate() {
        session.join(PEOPLE[slot]).unwrap();
        session.fighters[slot].configured = *build;
        session
            .rebuild(u8::try_from(slot).unwrap(), *build)
            .unwrap();
    }
    session.stand(0, [0.0, 0.0, -600.0]).unwrap();
    session.stand(1, [0.0, 0.0, 600.0]).unwrap();
    if session.fighters.len() > 2 {
        session.stand(2, [160.0, 0.0, -600.0]).unwrap();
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

#[test]
fn standing_still_refills_in_reach_until_full_and_moving_stops() {
    let mut session = cell(
        vec![station(Resource::Energy, 0, -600)],
        &[unpowered(), unpowered()],
        0,
    );
    session.fighters[0].energy = 0;
    // On the move the station gives nothing.
    step(&mut session, &[MOVE]);
    assert_eq!(session.fighters[0].energy, 0);
    assert_eq!(session.fighters[0].resupply, None);
    for served in 1..=30 {
        step(&mut session, &[STAND]);
        assert_eq!(
            session.fighters[0].resupply,
            Some(Resupplying { station: 0, served })
        );
        assert_eq!(
            session.fighters[0].energy,
            u32::from(served) * ENERGY_PER_TICK
        );
    }
    // Moving on stops it at once, and standing again starts the count afresh.
    step(&mut session, &[MOVE]);
    assert_eq!(session.fighters[0].resupply, None);
    assert!(session.fighters[0].energy <= 30 * ENERGY_PER_TICK);
    step(&mut session, &[STAND]);
    assert_eq!(session.fighters[0].resupply.map(|r| r.served), Some(1));
    // B, out of every station's reach, stands for nothing.
    session.fighters[1].energy = 0;
    step(&mut session, &[STAND, STAND]);
    assert_eq!(session.fighters[1].resupply, None);
    assert_eq!(session.fighters[1].energy, 0);
    // A fills up to its capacity and no further; full, it is served no more.
    let capacity = session.fighters[0].pool().capacity;
    for _ in 0..=capacity / ENERGY_PER_TICK {
        step(&mut session, &[STAND]);
    }
    assert_eq!(session.fighters[0].energy, capacity);
    assert_eq!(session.fighters[0].resupply, None);
    // Walking off the station leaves its reach.
    session.fighters[0].energy = 0;
    session.stand(0, [0.0, 0.0, -300.0]).unwrap();
    step(&mut session, &[STAND]);
    assert_eq!(session.fighters[0].resupply, None);
    assert_eq!(session.fighters[0].energy, 0);
}

#[test]
fn a_contested_station_serves_the_nearest_one_at_a_time() {
    // A (100 from the centre) and C (60) both stand at one station: C is served alone, each
    // tick's refill granted once; once C is full, A's turn comes.
    let mut session = cell(
        vec![station(Resource::Energy, 100, -600)],
        &[unpowered(), unpowered(), unpowered()],
        0,
    );
    let capacity = session.fighters[2].pool().capacity;
    session.fighters[0].energy = 0;
    session.fighters[2].energy = capacity - 3 * ENERGY_PER_TICK;
    let before = session.fighters[0].energy + session.fighters[2].energy;
    for tick in 1..=3 {
        step(&mut session, &[STAND, Intent::IDLE, STAND]);
        assert_eq!(session.fighters[2].resupply.map(|r| r.station), Some(0));
        assert_eq!(session.fighters[0].resupply, None);
        assert_eq!(
            session.fighters[0].energy + session.fighters[2].energy,
            before + tick * ENERGY_PER_TICK,
            "one refill a tick, to one robot"
        );
    }
    step(&mut session, &[STAND, Intent::IDLE, STAND]);
    assert_eq!(session.fighters[2].energy, capacity);
    assert_eq!(session.fighters[2].resupply, None);
    assert_eq!(session.fighters[0].resupply.map(|r| r.served), Some(1));
    assert_eq!(session.fighters[0].energy, ENERGY_PER_TICK);
}

#[test]
fn fuel_needs_a_tank_and_a_lost_tank_stops_it() {
    // A has no tank: it takes no fuel and keeps nobody out. B's tank fills, until it is lost.
    let tankless = without(&STANDARD, &[20, 21]);
    let mut session = cell(
        vec![
            station(Resource::Fuel, 0, -600),
            station(Resource::Fuel, 0, 600),
        ],
        &[tankless, STANDARD],
        0,
    );
    assert_eq!(session.fighters[0].pool().fuel, 0);
    session.fighters[1].fuel = 0;
    for _ in 0..20 {
        step(&mut session, &[STAND, STAND]);
    }
    assert_eq!(session.fighters[0].resupply, None);
    assert_eq!(session.fighters[0].fuel, 0);
    assert_eq!(session.fighters[1].resupply.map(|r| r.station), Some(1));
    // Its generator burns nothing while its electricity is full: the fuel is the station's.
    assert_eq!(session.fighters[1].fuel, 20 * FUEL_PER_TICK);
    let b = &mut session.fighters[1];
    let build = b.build;
    let tank = build
        .parts()
        .iter()
        .position(|part| part.id == PartId(20))
        .unwrap();
    b.parts.hurt(&build, tank, 10_000).unwrap();
    step(&mut session, &[STAND, STAND]);
    // No tank, no room: nothing more goes in (a hit's loss also takes the tank's fuel, which
    // this direct damage skips).
    assert_eq!(session.fighters[1].pool().fuel, 0);
    assert_eq!(session.fighters[1].fuel, 20 * FUEL_PER_TICK);
    assert_eq!(session.fighters[1].resupply, None);
}

#[test]
fn rounds_come_on_the_beat_up_to_the_magazines() {
    let mut session = cell(
        vec![station(Resource::Ammo, 0, -600)],
        &[STANDARD, STANDARD],
        0,
    );
    let magazines = session.fighters[0].magazines();
    assert!(magazines[SHELLS] > 3, "the standard build's shotgun is fed");
    session.fighters[0].ammo = Default::default();
    for _ in 0..AMMO_INTERVAL_TICKS * 3 {
        step(&mut session, &[STAND]);
    }
    assert_eq!(session.fighters[0].ammo[SHELLS], 3);
    assert_eq!(session.fighters[0].ammo[Ammo::Bullets.index()], 3);
    // Only the types it has a magazine for.
    for _ in 0..AMMO_INTERVAL_TICKS * magazines[Ammo::Bullets.index()] {
        step(&mut session, &[STAND]);
    }
    assert_eq!(session.fighters[0].ammo, magazines);
    assert_eq!(session.fighters[0].resupply, None);
}

#[test]
fn death_and_the_rounds_end_stop_it() {
    // B refills during its self-destruct's countdown and not once it is dead.
    let mut session = cell(
        vec![station(Resource::Energy, 0, 600)],
        &[STANDARD, unpowered()],
        0,
    );
    session.fighters[1].energy = 0;
    let destruct = Intent {
        destruct: true,
        ..Intent::IDLE
    };
    step(&mut session, &[Intent::IDLE, destruct]);
    for _ in 0..shooter_sim::destruct::COUNTDOWN_TICKS {
        step(&mut session, &[Intent::IDLE, STAND]);
    }
    assert!(!session.fighters[1].alive());
    assert_eq!(session.fighters[1].resupply, None);
    // A round that ends with A refilling stops it: nothing between rounds.
    let mut session = cell(
        vec![station(Resource::Energy, 0, -600)],
        &[unpowered(), unpowered()],
        40,
    );
    session.fighters[0].energy = 0;
    for _ in 0..40 {
        step(&mut session, &[STAND]);
    }
    assert!(!matches!(session.phase, shooter_sim::Phase::Playing { .. }));
    let energy = session.fighters[0].energy;
    step(&mut session, &[STAND]);
    assert_eq!(session.fighters[0].resupply, None);
    assert_eq!(session.fighters[0].energy, energy);
}

#[test]
fn the_wire_a_reconnect_and_a_replay_carry_it() {
    let play = || {
        let mut session = cell(
            vec![station(Resource::Energy, 0, -600)],
            &[unpowered(), unpowered()],
            0,
        );
        session.fighters[0].energy = 0;
        let mut bytes = Vec::new();
        for tick in 0..120 {
            let intent = if tick % 50 < 40 { STAND } else { MOVE };
            step(&mut session, &[intent]);
            bytes.extend(encode_snapshot(&session.snapshot()));
        }
        (session, bytes)
    };
    let (mut session, bytes) = play();
    assert!(play().1 == bytes, "the match replays bit for bit");
    step(&mut session, &[STAND]);
    let decoded = decode_snapshot(&encode_snapshot(&session.snapshot())).unwrap();
    assert_eq!(decoded.fighters[0].resupply, session.fighters[0].resupply);
    assert!(decoded.fighters[0].resupply.is_some());
    // A person who drops and comes back plays a fresh life: nothing carried over, and its
    // standing there refills again.
    assert!(session.leave(PEOPLE[0]).unwrap());
    assert_eq!(session.join(PEOPLE[0]).unwrap(), Some(0));
    assert_eq!(session.fighters[0].resupply, None);
    session.rebuild(0, unpowered()).unwrap();
    session.stand(0, [0.0, 0.0, -600.0]).unwrap();
    session.fighters[0].energy = 0;
    step(&mut session, &[STAND]);
    assert_eq!(session.fighters[0].resupply.map(|r| r.served), Some(1));
    assert_eq!(session.fighters[0].energy, ENERGY_PER_TICK);
}

#[test]
fn every_kit_built_map_places_paired_resources_clear_of_spawns() {
    for map in [
        MapId::AssemblyWorks,
        MapId::ProvingCell,
        MapId::Drydock,
        MapId::Split,
        MapId::Cargo,
    ] {
        let arena = map.arena();
        let pairs = if matches!(map, MapId::Split | MapId::Cargo) {
            1
        } else {
            2
        };
        assert_eq!(arena.stations.len(), 6 * pairs, "{map:?}");
        for resource in Resource::ALL {
            let twins: Vec<Vec3i> = arena
                .stations
                .iter()
                .filter(|station| station.resource == resource)
                .map(|station| station.center)
                .collect();
            assert_eq!(twins.len(), 2 * pairs, "{map:?} {resource:?}");
            for pair in twins.as_chunks::<2>().0 {
                assert_eq!(
                    pair[1],
                    Vec3i::new(-pair[0].x, pair[0].y, -pair[0].z),
                    "{map:?}: point-symmetric"
                );
            }
        }
        // Away from the spawn points: none within 5 m.
        for station in &arena.stations {
            for spawn in arena.spawn_points() {
                let (dx, dy, dz) = (
                    spawn.feet.x - station.center.x,
                    spawn.feet.y - station.center.y,
                    spawn.feet.z - station.center.z,
                );
                assert!(
                    i64::from(dx).pow(2) + i64::from(dy).pow(2) + i64::from(dz).pow(2) > 500 * 500,
                    "{map:?}: {station:?} by {spawn:?}"
                );
            }
        }
    }
    assert!(MapId::GreyboxYard.arena().stations.is_empty());
}

#[test]
#[allow(clippy::cast_precision_loss)]
fn station_weapons_can_be_collected_and_restock_without_renumbering() {
    use shooter_sim::salvage::{LIFETIME_TICKS, PAD_STOCK, Rebuild, STATION_STOCK};
    for map in [
        MapId::ProvingCell,
        MapId::AssemblyWorks,
        MapId::Drydock,
        MapId::Split,
        MapId::Cargo,
    ] {
        let mut game = Session::on_map(map, Rules::solo()).unwrap();
        let initial: Vec<_> = (game.salvage.iter().copied())
            .filter(|item| item.from != PAD_STOCK)
            .collect();
        assert_eq!(initial.len(), game.arena.stations.len());
        for (i, item) in initial.iter().enumerate() {
            assert!(game.arena.stations[i].reach(item.at).is_some());
            assert!(item.weapon().is_some());
            assert_eq!(item.from, STATION_STOCK);
            let at = item.at;
            assert!(game.arena.clear_walk(at, at), "{map:?} {at:?}");
            game.stand(0, [at.x as f32, at.y as f32, at.z as f32])
                .unwrap();
            game.tick(Intent {
                rebuild: Some(Rebuild::Collect),
                ..Intent::IDLE
            })
            .unwrap();
            let held = game.salvage.iter().find(|s| s.id == item.id).unwrap();
            assert_eq!(held.carrier, Some(0), "{map:?} {at:?}");
            game.tick(Intent {
                rebuild: Some(Rebuild::Discard(item.id)),
                ..Intent::IDLE
            })
            .unwrap();
            assert_ne!(
                game.salvage.iter().find(|s| s.id == item.id).unwrap().from,
                STATION_STOCK
            );
        }
    }
    let mut game = Session::on_map(MapId::ProvingCell, Rules::solo()).unwrap();
    let first = game.salvage[0];
    let other = game.salvage[1];
    let at = first.at;
    game.stand(0, [at.x as f32, at.y as f32, at.z as f32])
        .unwrap();
    game.tick(Intent {
        rebuild: Some(Rebuild::Collect),
        ..Intent::IDLE
    })
    .unwrap();
    while game.ticks() < LIFETIME_TICKS - 1 {
        game.tick(Intent::IDLE).unwrap();
    }
    assert!(!game.salvage.iter().any(|s| s.loose() && s.at == at));
    game.tick(Intent::IDLE).unwrap();
    assert!(game.salvage.contains(&other));
    assert!(
        game.salvage
            .iter()
            .any(|s| s.id != first.id && s.loose() && s.at == at)
    );
    assert!(
        game.salvage
            .iter()
            .any(|s| s.id == first.id && s.carrier == Some(0))
    );
    let snapshot = game.snapshot();
    assert_eq!(
        decode_snapshot(&encode_snapshot(&snapshot)).unwrap(),
        snapshot
    );
}

#[test]
fn bots_seek_and_hold_a_nearby_station_when_low() {
    for (map, start) in [
        (MapId::AssemblyWorks, [-1100., 0., -3200.]),
        (MapId::Split, [1700., 0., -1000.]),
    ] {
        let rules = Rules {
            slots: 1,
            ..Rules::deathmatch(14)
        };
        let mut game = Session::on_map(map, rules).unwrap();
        game.stand(0, start).unwrap();
        game.fighters[0].energy = 10_000;
        game.fighters[0].fuel = 0;
        assert!(
            (0..240).any(|_| {
                game.step().unwrap();
                game.fighters[0].resupply.is_some_and(|s| s.served >= 30)
            }),
            "{map:?}: bot did not stay to recharge"
        );
    }
}

#[test]
fn provision_matches_the_map_and_restarts_with_fresh_stock() {
    for map in [MapId::GreyboxYard, MapId::AssemblyWorks, MapId::Cargo] {
        let rules = Rules {
            time_limit_ticks: 2,
            intermission_ticks: 2,
            ..Rules::solo()
        };
        let mut game = Session::on_map(map, rules).unwrap();
        let count = game.arena.stations.len();
        let fuel = game.local().pool().fuel / if count == 0 { 1 } else { 2 };
        assert_eq!(game.local().fuel, fuel);
        assert_eq!(game.local().energy, game.local().pool().capacity);
        game.fighters[0].fuel = 0;
        game.salvage.clear();
        for _ in 0..5 {
            game.tick(Intent::IDLE).unwrap();
        }
        assert_eq!(game.local().fuel, fuel);
        let stock = game.salvage.iter();
        let stock = stock.filter(|item| item.from == shooter_sim::salvage::STATION_STOCK);
        assert_eq!(stock.count(), count);
    }
}

/// Each open station's machine is solid, has room where it stands, has its deck under it, leaves
/// the pads, pickups, spawns, bot points and lifts free, and stands alike on either half.
#[test]
fn machines_are_solid_and_stand_clear() {
    use shooter_sim::resupply::{BACK, FRONT, HALF_WIDTH, HEIGHT};
    let mut backed = 0;
    for map in MapId::ALL {
        let arena = map.arena();
        let kit = matches!(map, MapId::Split | MapId::Cargo);
        let world = arena.build_world(shooter_sim::player::GRAVITY).unwrap();
        for station in &arena.stations {
            let Some(side) = station.back(&arena) else {
                assert!(kit, "{map}: no machine at {station:?}");
                continue;
            };
            assert!(!kit, "{map}: two housings at {station:?}");
            let c = station.center;
            let within = |at: Vec3i, half: Vec3i, room: &Piece| {
                (at.x - room.center().x).abs() < half.x + room.half().x
                    && (at.y - room.center().y).abs() < half.y + room.half().y
                    && (at.z - room.center().z).abs() < half.z + room.half().z
            };
            let room = station.beside(side, HALF_WIDTH, [FRONT, BACK], [10, HEIGHT]);
            let inside = arena
                .pieces
                .iter()
                .filter(|piece| within(piece.center(), piece.half(), &room))
                .count();
            assert_eq!(inside, 2, "{map}: {station:?} on {side:?} is not alone");
            let robot = Vec3i::new(60, 90, 60);
            for at in arena
                .bot_points()
                .into_iter()
                .chain(arena.module_pads.iter().map(|pad| pad.center))
                .chain(arena.pads.iter().map(|pad| pad.center))
            {
                assert!(!within(at, robot, &room), "{map}: {station:?} on {at:?}");
            }
            for piece in arena.machinery.pieces() {
                let shaft = Vec3i::new(piece.half().x, 1_000, piece.half().z);
                assert!(
                    !within(piece.center(), shaft, &room),
                    "{map}: {station:?} in {piece:?}"
                );
            }
            if c.y > 0 {
                let edge = station.beside(side, 1, [BACK - 10, BACK], [-20, 0]);
                assert!(
                    arena
                        .pieces
                        .iter()
                        .any(|piece| within(piece.center(), piece.half(), &edge)),
                    "{map}: {station:?} off its deck"
                );
            }
            backed += usize::from(
                arena
                    .pieces
                    .iter()
                    .filter(|piece| {
                        let behind = station.beside(side, 1, [BACK, BACK + 80], [30, 90]);
                        within(piece.center(), piece.half(), &behind)
                    })
                    .count()
                    > 0,
            );
            // A shot from the pad's middle stops at the cabinet and, over it, at the sign.
            for (up, far) in [(100, 130.), (220, 176.)] {
                #[allow(clippy::cast_precision_loss)]
                let (eye, ray) = (
                    [c.x, c.y + up, c.z].map(|v| v as f32),
                    [side.x * 300, 0, side.z * 300].map(|v| v as f32),
                );
                let hit = world.cast_ray(eye, ray, |_| true).expect("a hit");
                assert!((hit.fraction * 300. - far).abs() < 1., "{map}: {hit:?}");
            }
            if !map.is_hall() {
                let twin = Station {
                    center: Vec3i::new(-c.x, c.y, -c.z),
                    ..*station
                };
                assert_eq!(
                    twin.back(&arena),
                    Some(Vec3i::new(-side.x, 0, -side.z)),
                    "{map}: {station:?}"
                );
            }
        }
    }
    assert!(backed > 0, "none stands against a wall");
}

/// A robot walking from the pad's middle into the machine stops at it and still refills there.
#[test]
#[allow(clippy::cast_precision_loss)]
fn a_machine_stops_a_robot_within_its_reach() {
    for map in [MapId::ProvingCell, MapId::AssemblyWorks, MapId::Terminal] {
        let mut game = Session::on_map(map, Rules::solo()).unwrap();
        for index in 0..game.arena.stations.len() {
            let station = game.arena.stations[index];
            let side = station.back(&game.arena).unwrap();
            let c = station.center;
            game.stand(0, [c.x, c.y + 1, c.z].map(|v| v as f32))
                .unwrap();
            let walk = Intent {
                yaw: shooter_sim::trig::yaw_from_vector(side.x, side.z).unwrap(),
                forward: i8::MAX,
                ..STAND
            };
            for _ in 0..120 {
                game.tick(walk).unwrap();
            }
            let feet = game.local().feet();
            let out =
                (feet[0] - c.x as f32) * side.x as f32 + (feet[2] - c.z as f32) * side.z as f32;
            assert!((60. ..=101.).contains(&out), "{map}: {station:?} at {out}");
            let feet = feet.map(|v| v as i32);
            assert!(
                station
                    .reach(Vec3i::new(feet[0], feet[1], feet[2]))
                    .is_some()
            );
        }
    }
}

/// Passing over a station, or in the air above it, gives nothing.
#[test]
fn a_robot_in_the_air_over_a_station_takes_nothing() {
    let mut session = cell(
        vec![station(Resource::Energy, 0, -600)],
        &[unpowered(), unpowered()],
        0,
    );
    session.fighters[0].energy = 0;
    session.stand(0, [0.0, 90.0, -600.0]).unwrap();
    // A tick to notice there is no ground under it.
    step(&mut session, &[STAND]);
    let energy = session.fighters[0].energy;
    step(&mut session, &[STAND]);
    assert_eq!(session.fighters[0].resupply, None);
    assert_eq!(session.fighters[0].energy, energy);
    for _ in 0..60 {
        step(&mut session, &[STAND]);
    }
    assert!(session.fighters[0].energy > energy, "landed, it refills");
}
