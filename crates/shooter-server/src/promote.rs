//! Turns a recorded match ([`crate::replay`]) into fixtures for the foundation crates, in the
//! shape each foundation already uses:
//!
//! - [`game_server`]: the log itself, in game-server's replay format, cut after tick `to`, with a
//!   `key=value` manifest beside it (the format of game-server's `tests/fixtures`). A game-server
//!   log cannot start mid-match (the shooter's snapshot is not a restorable state), so it always
//!   starts at tick 0.
//! - [`physics`]: JSON for a physics A/B scenario: the arena's boxes and ramps, gravity, and per
//!   tick every fighter's intent, its mechanical robot's root body (exact, shooter#73) and the
//!   position, velocity and ground contact after it (physics-engine's consumer fixtures are JSON
//!   in `tests/fixtures`).
//! - [`render`]: JSON for one frame (`shooter/render-frame/v3`): the map and the kits with their manifests, the
//!   arena pieces, jump pads and kit module placements, every fighter's pose and each of its parts'
//!   kit model and world cuboid (shooter#180), the
//!   rockets in flight, a camera at the first person's eye, and the shots, beams and explosions
//!   of the last few ticks (the weapon lights and particles).

use crate::replay::{Error, Replay};
use shooter_sim::arena::Piece;
use shooter_sim::arena_kit::{Turn, Variant};
use shooter_sim::physics::Vec3i;
use shooter_sim::player::{EYE_HEIGHT_UNITS, GRAVITY, PLAYER_HALF_EXTENTS};
use shooter_sim::robot::{Assembly, BETA};
use shooter_sim::{Controller, Event, SUBUNITS_PER_UNIT, Session, TICK_HZ};
use std::fmt::Write;

/// Ticks of effects a render frame carries (beams and explosions fade over about this long).
pub const RENDER_EFFECT_TICKS: u32 = 6;

/// game-server's replay bytes for ticks `0..=to` and the manifest describing them.
///
/// # Errors
///
/// If the log does not reach `to` or does not re-encode.
pub fn game_server(replay: &Replay, to: u64, source: &str) -> Result<(Vec<u8>, String), Error> {
    let bytes = replay.log.encode()?;
    let cut = checkpoint_end(&bytes, to).ok_or(Error::Format("the log does not reach `to`"))?;
    let bytes = bytes[..cut].to_vec();
    let log = game_server::ReplayLog::decode(&bytes)?;
    let records = log.records();
    let count = |kind: fn(&game_server::ReplayRecord) -> bool| {
        records.iter().filter(|record| kind(record)).count()
    };
    use game_server::ReplayRecord as R;
    let mut manifest = String::new();
    let _ = writeln!(manifest, "schema=1");
    let _ = writeln!(manifest, "source_repository=moenarch-games/shooter");
    let _ = writeln!(manifest, "source={source}");
    let _ = writeln!(
        manifest,
        "description=scripted deathmatch: seeded bots in every slot no person holds, scripted people at 100 ms \
         input latency (lag-compensated shots), one leaves and is removed after the grace"
    );
    let _ = writeln!(manifest, "tick_hz={TICK_HZ}");
    let _ = writeln!(manifest, "map={}", replay.map);
    let _ = writeln!(manifest, "slots={}", replay.slots);
    let _ = writeln!(manifest, "bot_seed={}", replay.seed);
    let _ = writeln!(manifest, "replay_format_version={}", bytes[4]);
    let _ = writeln!(manifest, "replay_bytes={}", bytes.len());
    let _ = writeln!(manifest, "expected_records={}", records.len());
    let _ = writeln!(manifest, "expected_final_tick={to}");
    let _ = writeln!(
        manifest,
        "expected_admissions={}",
        count(|r| matches!(r, R::PlayerAdmitted { .. }))
    );
    let _ = writeln!(
        manifest,
        "expected_commands={}",
        count(|r| matches!(r, R::CommandApplied { .. }))
    );
    let _ = writeln!(
        manifest,
        "expected_removals={}",
        count(|r| matches!(r, R::PlayerRemoved { .. }))
    );
    let _ = writeln!(
        manifest,
        "expected_digest_checkpoints={}",
        count(|r| matches!(r, R::DigestCheckpoint { .. }))
    );
    Ok((bytes, manifest))
}

/// The byte offset just past the checkpoint record of tick `to`, walking game-server's record
/// framing (kind u8, tick u64, body length u32, body) after the 5-byte header.
fn checkpoint_end(bytes: &[u8], to: u64) -> Option<usize> {
    const CHECKPOINT_KINDS: [u8; 2] = [4, 5];
    let mut offset = 5;
    while offset + 13 <= bytes.len() {
        let kind = bytes[offset];
        let tick = u64::from_be_bytes(bytes[offset + 1..offset + 9].try_into().ok()?);
        let len = u32::from_be_bytes(bytes[offset + 9..offset + 13].try_into().ok()?) as usize;
        offset += 13 + len;
        if tick == to && CHECKPOINT_KINDS.contains(&kind) {
            return Some(offset);
        }
    }
    None
}

fn units(v: Vec3i) -> String {
    format!("[{},{},{}]", v.x, v.y, v.z)
}

fn floats(v: [f32; 3]) -> String {
    format!("[{},{},{}]", v[0], v[1], v[2])
}

/// The kits the frame's models come from: each kit of `assets/kits/` by its name and the SHA-256
/// of its manifest (`export.ref.json`), so a renderer loads the same models the shooter draws.
const KIT_REFS: [(&str, &str); 4] = [
    (
        "robot",
        include_str!("../../../assets/kits/robot/export.ref.json"),
    ),
    (
        "weapons",
        include_str!("../../../assets/kits/weapons/export.ref.json"),
    ),
    (
        "locomotion",
        include_str!("../../../assets/kits/locomotion/export.ref.json"),
    ),
    (
        "arena",
        include_str!("../../../assets/kits/arena/export.ref.json"),
    ),
];

/// A string field of a flat JSON object.
fn string_field<'a>(json: &'a str, field: &str) -> &'a str {
    let key = format!("\"{field}\"");
    json.split_once(&key)
        .and_then(|(_, rest)| rest.split_once('"'))
        .and_then(|(_, rest)| rest.split_once('"'))
        .map_or("", |(value, _)| value)
}

fn kits() -> String {
    let kits: Vec<String> = KIT_REFS
        .iter()
        .map(|(name, export_ref)| {
            format!(
                "{{\"kit\":\"{name}\",\"manifest_sha256\":\"{}\"}}",
                string_field(export_ref, "sha256")
            )
        })
        .collect();
    format!("[{}]", kits.join(","))
}

/// The arena kit's module placements as they stand (shooter#180): each module's kit key, where
/// its origin sits, its quarter turns about +Y and whether it is drawn broken.
fn placements(session: &Session) -> String {
    let placements: Vec<String> = session
        .arena
        .placements
        .iter()
        .map(|placement| {
            let quarter_turns = match placement.turn {
                Turn::None => 0,
                Turn::Quarter => 1,
                Turn::Half => 2,
                Turn::ThreeQuarter => 3,
            };
            format!(
                "{{\"module\":\"{}\",\"at\":{},\"quarter_turns\":{quarter_turns},\"broken\":{}}}",
                placement.module.key(),
                units(placement.at),
                placement.variant == Variant::Broken
            )
        })
        .collect();
    format!("[{}]", placements.join(","))
}

/// `q` turning `v` (unit quaternion x, y, z, w).
fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let [x, y, z, w] = q;
    let t = [
        2.0 * (y * v[2] - z * v[1]),
        2.0 * (z * v[0] - x * v[2]),
        2.0 * (x * v[1] - y * v[0]),
    ];
    [
        v[0] + w * t[0] + (y * t[2] - z * t[1]),
        v[1] + w * t[1] + (z * t[0] - x * t[2]),
        v[2] + w * t[2] + (x * t[1] - y * t[0]),
    ]
}

/// `a` after `b` (unit quaternions x, y, z, w).
fn compose(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let ([ax, ay, az, aw], [bx, by, bz, bw]) = (a, b);
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// Every connected part of the robot in `slot` as the simulation's mechanics have it (shooter#180):
/// its part ID, catalog key, the kit model it is drawn with and how that model is fitted, its
/// weapon mod's key if any, and its cuboid in the world: centre (centimetres), orientation (a unit
/// quaternion x, y, z, w) and half extents. A part is placed on the body that carries it (a leg
/// by its thigh, a track by its first road wheel), as the simulation's hits are; a leg's knee and
/// a road wheel's spin are not carried.
fn parts(session: &Session, slot: u8, build: &Assembly) -> Result<String, Error> {
    let frames = session
        .mechanics
        .part_frames(slot)
        .map_err(|_| Error::Format("a robot's body left the world"))?;
    let placements = shooter_sim::mechanics::placements(build);
    let parts: Vec<String> = frames
        .iter()
        .filter_map(|(id, pose)| {
            let part = build.part(*id)?;
            let placed = placements.iter().find(|placed| placed.part == *id)?;
            let offset = rotate(pose.orientation, placed.centre);
            let centre: [f32; 3] = std::array::from_fn(|axis| pose.position[axis] + offset[axis]);
            let orientation = compose(pose.orientation, placed.orientation);
            let kind = BETA.part_type(part.kind)?;
            let modification = part
                .modification
                .and_then(|id| BETA.modification(id))
                .map_or_else(|| "null".to_owned(), |m| format!("\"{}\"", m.key));
            Some(format!(
                "{{\"id\":{},\"part\":\"{}\",\"model\":\"{}\",\"fit\":\"{:?}\",\"mod\":{modification},\"centre\":{},\"orientation\":[{},{},{},{}],\"half_extents\":{}}}",
                id.0,
                kind.key,
                kind.asset.key,
                kind.asset.fit,
                floats(centre),
                orientation[0],
                orientation[1],
                orientation[2],
                orientation[3],
                floats(placed.half_extents)
            ))
        })
        .collect();
    Ok(format!("[{}]", parts.join(",")))
}

fn pieces(session: &Session) -> String {
    let pieces: Vec<String> = session
        .arena
        .pieces
        .iter()
        .map(|piece| match piece {
            Piece::Block { center, half } => format!(
                "{{\"kind\":\"block\",\"center\":{},\"half\":{}}}",
                units(*center),
                units(*half)
            ),
            Piece::Ramp {
                center,
                half,
                rises,
            } => format!(
                "{{\"kind\":\"ramp\",\"center\":{},\"half\":{},\"rises\":\"{rises:?}\"}}",
                units(*center),
                units(*half)
            ),
        })
        .collect();
    format!(
        "{{\"half_size\":{},\"floor_top\":0,\"pieces\":[{}],\"jump_pads\":[{}]}}",
        session.arena.half_size,
        pieces.join(","),
        session
            .arena
            .pads
            .iter()
            .map(|pad| format!(
                "{{\"center\":{},\"half\":[{},{}],\"launch\":{}}}",
                units(pad.center),
                pad.half[0],
                pad.half[1],
                units(pad.launch)
            ))
            .collect::<Vec<_>>()
            .join(",")
    )
}

/// The physics A/B scenario JSON for ticks `from..=to`.
///
/// # Errors
///
/// If the replay does not play.
pub fn physics(replay: &Replay, from: u64, to: u64, source: &str) -> Result<String, Error> {
    let mut arena = None;
    let mut ticks = Vec::new();
    replay.play(to, |session| {
        if arena.is_none() {
            arena = Some(pieces(session));
        }
        let tick = u64::from(session.ticks());
        if tick < from {
            return Ok(());
        }
        let snapshot = session.snapshot();
        let fighters: Vec<String> = session
            .fighters
            .iter()
            .filter_map(|fighter| {
                let state = snapshot.slot(fighter.slot)?;
                let intent = fighter.intent;
                // Its robot's root body (`null`: it had no robot).
                let root = state
                    .robot
                    .as_ref()
                    .and_then(|robot| robot.bodies.first())
                    .map_or_else(
                        || "null".to_owned(),
                        |root| {
                            let [x, y, z, w] = root.pose.orientation;
                            format!(
                                "{{\"position\":{},\"orientation\":[{x},{y},{z},{w}],\"velocity\":{},\"angular_velocity\":{}}}",
                                floats(root.pose.position),
                                floats(root.velocity),
                                floats(root.angular_velocity)
                            )
                        },
                    );
                Some(format!(
                    "{{\"slot\":{},\"alive\":{},\"intent\":{{\"forward\":{},\"strafe\":{},\"yaw\":{},\"jump\":{},\"sprint\":{},\"crouch\":{}}},\"root\":{root},\"position\":{},\"velocity\":{},\"grounded\":{}}}",
                    fighter.slot,
                    state.alive,
                    intent.forward,
                    intent.strafe,
                    intent.yaw,
                    intent.jump,
                    intent.sprint,
                    intent.crouch,
                    floats(state.position),
                    floats(state.velocity),
                    fighter.grounded(),
                ))
            })
            .collect();
        ticks.push(format!(
            "{{\"tick\":{tick},\"fighters\":[{}]}}",
            fighters.join(",")
        ));
        Ok(())
    })?;
    Ok(format!(
        "{{\"schema\":\"shooter/physics-window/v2\",\"source\":\"{source}\",\"bot_seed\":{},\"tick_hz\":{TICK_HZ},\"subunits_per_unit\":{SUBUNITS_PER_UNIT},\"units\":\"centimetres, y up; positions are fighters' centres (feet plus the reference box's half height) after the tick; velocities units per tick; root is the fighter's mechanical robot's root body after the tick (its centre of mass and principal frame, velocity in units a second, angular velocity in radians a second)\",\"gravity_subunits_per_tick2\":{},\"reference_half_extents\":{},\"arena\":{},\"ticks\":[\n{}\n]}}\n",
        replay.seed,
        units(GRAVITY),
        units(PLAYER_HALF_EXTENTS),
        arena.unwrap_or_default(),
        ticks.join(",\n")
    ))
}

fn effect(event: &Event) -> Option<String> {
    match event {
        Event::Fired {
            slot,
            weapon,
            from,
            direction,
            ..
        } => Some(format!(
            "{{\"kind\":\"fired\",\"slot\":{slot},\"weapon\":\"{weapon:?}\",\"from\":{},\"direction\":{}}}",
            floats(*from),
            floats(*direction)
        )),
        Event::Beam {
            weapon,
            from,
            end,
            struck,
            ..
        } => Some(format!(
            "{{\"kind\":\"beam\",\"weapon\":\"{weapon:?}\",\"from\":{},\"to\":{},\"struck\":{struck}}}",
            floats(*from),
            floats(*end)
        )),
        Event::Pellet { from, at, .. } => Some(format!(
            "{{\"kind\":\"beam\",\"weapon\":\"Shotgun\",\"from\":{},\"to\":{},\"struck\":true}}",
            floats(*from),
            floats(*at)
        )),
        Event::Exploded { at } => {
            Some(format!("{{\"kind\":\"explosion\",\"at\":{}}}", floats(*at)))
        }
        Event::Hit { at, damage, .. } => Some(format!(
            "{{\"kind\":\"hit\",\"at\":{},\"damage\":{damage}}}",
            floats(*at)
        )),
        _ => None,
    }
}

/// The render scene JSON for tick `at`.
///
/// # Errors
///
/// If the replay does not play to `at`.
pub fn render(replay: &Replay, at: u64, source: &str) -> Result<String, Error> {
    let mut effects = Vec::new();
    let mut frame = None;
    let mut arena = None;
    let mut placed = None;
    let first = at.saturating_sub(u64::from(RENDER_EFFECT_TICKS) - 1);
    replay.play(at, |session| {
        if arena.is_none() {
            arena = Some(pieces(session));
        }
        if u64::from(session.ticks()) == at {
            placed = Some(placements(session));
        }
        let tick = u64::from(session.ticks());
        if tick < first {
            return Ok(());
        }
        effects.extend(session.events.iter().filter_map(effect).map(|effect| {
            format!(
                "{{\"age_ticks\":{},{}",
                at - tick,
                effect.trim_start_matches('{')
            )
        }));
        if tick == at {
            let snapshot = session.snapshot();
            let viewer = snapshot
                .fighters
                .iter()
                .find(|f| f.alive && matches!(f.controller, Controller::Human(_)))
                .or_else(|| snapshot.fighters.iter().find(|f| f.alive));
            #[allow(clippy::cast_precision_loss)]
            let camera = viewer.map_or_else(
                || "null".to_owned(),
                |f| {
                    let eye = [
                        f.position[0],
                        f.position[1] - PLAYER_HALF_EXTENTS.y as f32 + EYE_HEIGHT_UNITS as f32,
                        f.position[2],
                    ];
                    format!(
                        "{{\"slot\":{},\"eye\":{},\"yaw\":{},\"pitch\":{},\"fov_degrees\":90}}",
                        f.slot,
                        floats(eye),
                        f.yaw,
                        f.pitch
                    )
                },
            );
            let fighters: Vec<String> = snapshot
                .fighters
                .iter()
                .filter(|f| f.alive)
                .map(|f| {
                    Ok(format!(
                        "{{\"slot\":{},\"center\":{},\"yaw\":{},\"pitch\":{},\"held\":\"{:?}\",\"chassis_health\":{},\"parts\":{}}}",
                        f.slot,
                        floats(f.position),
                        f.yaw,
                        f.pitch,
                        f.held.weapon,
                        f.chassis_health(),
                        parts(session, f.slot, &f.build)?
                    ))
                })
                .collect::<Result<_, Error>>()?;
            let rockets: Vec<String> = snapshot
                .rockets
                .iter()
                .map(|r| format!("{{\"at\":{},\"age_ticks\":{}}}", floats(r.position), r.age))
                .collect();
            frame = Some((camera, fighters.join(","), rockets.join(",")));
        }
        Ok(())
    })?;
    let (camera, fighters, rockets) =
        frame.ok_or(Error::Format("the replay does not reach `at`"))?;
    let arena = arena.unwrap_or_default();
    let placed = placed.unwrap_or_else(|| "[]".to_owned());
    Ok(format!(
        "{{\"schema\":\"shooter/render-frame/v3\",\"source\":\"{source}\",\"map\":\"{}\",\"kits\":{},\"tick\":{at},\"units\":\"centimetres, y up; yaw is integer trig (65536 per turn, 0 faces +Z, toward +X)\",\"character_half_extents\":{},\"camera\":{camera},\"arena\":{arena},\"placements\":{placed},\"fighters\":[{fighters}],\"rockets\":[{rockets}],\"effects\":[{}]}}\n",
        replay.map.as_str(),
        kits(),
        units(PLAYER_HALF_EXTENTS),
        effects.join(",")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay::{Script, record};

    #[test]
    fn promoted_fixtures_cover_their_window() {
        let replay = record(Script {
            ticks: 240,
            ..Script::DEFAULT
        })
        .unwrap();
        let (bytes, manifest) = game_server(&replay, 180, "test").unwrap();
        let cut = game_server::ReplayLog::decode(&bytes).unwrap();
        assert_eq!(cut.records().last().unwrap().tick(), 180);
        assert_eq!(cut.encode().unwrap(), bytes);
        assert!(manifest.contains("expected_final_tick=180"));
        assert!(manifest.contains("expected_admissions=2"));

        let physics = physics(&replay, 100, 110, "test").unwrap();
        assert_eq!(physics.matches("\"tick\":").count(), 11);
        // Every fighter carries its robot's root body (null while it has none).
        assert!(physics.contains("\"root\":{\"position\":"));
        assert_eq!(
            physics.matches("\"root\":").count(),
            physics.matches("\"slot\":").count()
        );
        let render = render(&replay, 200, "test").unwrap();
        assert!(render.contains("\"tick\":200"));
        assert!(render.contains("\"camera\":{\"slot\":"));
        // Every living fighter carries its robot's parts, each with its kit model and pose, and
        // the kits are named with their manifests (shooter#180).
        assert!(render.contains("\"schema\":\"shooter/render-frame/v3\""));
        assert_eq!(
            render.matches("\"parts\":[{").count(),
            render.matches("\"chassis_health\":").count()
        );
        assert!(render.contains("\"model\":\"robot.chassis"));
        assert!(
            render.contains("\"kit\":\"arena\",\"manifest_sha256\":\"")
                && !render.contains("\"manifest_sha256\":\"\"")
        );
    }

    /// On a kit-built map the frame carries the arena kit's module placements.
    #[test]
    fn a_kit_built_frame_places_the_arena_modules() {
        let replay = record(Script {
            ticks: 60,
            map: shooter_sim::MapId::ProvingCell,
            ..Script::DEFAULT
        })
        .unwrap();
        let render = render(&replay, 60, "test").unwrap();
        assert!(render.contains("\"map\":\"proving-cell\""));
        let placed = shooter_sim::Arena::proving_cell().placements.len();
        assert_eq!(render.matches("\"module\":\"arena.").count(), placed);
    }
}
