//! Guns on joints from the hip, with the aim button up: they stay on the reticle however the
//! robot starts, stops, strafes and steers under them, instead of swinging about.

use shooter_sim::aim::AimArm;
use shooter_sim::bindings::{AIM_BUTTON, BindingState, Bindings, Pressed};
use shooter_sim::mechanics::Layout;
use shooter_sim::robot::parts::{
    CHASSIS_S, ENERGY_RIFLE, HINGE, LASER, LEG, ROCKET_LAUNCHER, ROTOR,
};
use shooter_sim::robot::{
    Assembly, BETA, Candidate, Face, LOADOUTS, PartId, PartType, RawMount, RawPart, STARTER,
    SocketId,
};
use shooter_sim::weapons::{LASER_BURN_TICKS, LASER_COOLING, aim};
use shooter_sim::{Arena, Event, Intent, MapId, Rules, Select, Session, Weapon, trig};

/// A person on an open floor whose keys and mouse go through their build's preset layout.
struct Player {
    session: Session,
    preset: Bindings,
    state: BindingState,
    /// Where they look, turned with the mouse as the client turns it (right is negative yaw).
    yaw: u16,
    pitch: i16,
    /// The weapon they switch to on the next tick.
    select: Option<Select>,
}

impl Player {
    fn new(build: Assembly) -> Self {
        let mut arena = Arena::greybox();
        arena.pieces.clear();
        arena.pads.clear();
        arena.posts.clear();
        arena.half_size = 6_000;
        Self::on(arena, build)
    }

    fn on(arena: Arena, build: Assembly) -> Self {
        let mut session = Session::with_rules(arena, Rules::solo()).unwrap();
        assert!(session.configure(0, build));
        let yaw = session.local().heading();
        Self {
            preset: Bindings::preset(&Layout::of(&build)),
            state: BindingState::default(),
            session,
            yaw,
            pitch: 0,
            select: None,
        }
    }

    /// One tick with W/S and A/D as `forward` and `strafe` and the mouse moved by `mouse`.
    fn tick(&mut self, forward: i8, strafe: i8, mouse: [i32; 2], fire: bool) -> Vec<Event> {
        self.yaw = self
            .yaw
            .wrapping_add_signed(i16::try_from(-mouse[0] * 40).unwrap());
        self.pitch -= i16::try_from(mouse[1] * 40).unwrap();
        let pressed = Pressed {
            mouse,
            ..Pressed::wasd(forward, strafe)
        };
        assert_eq!(pressed.buttons & (1 << AIM_BUTTON), 0);
        let layout = Layout::of(&self.session.local().build);
        let actions = self.preset.act(&layout, &mut self.state, pressed);
        self.session
            .tick(Intent {
                yaw: self.yaw,
                pitch: self.pitch,
                forward,
                strafe,
                select: self.select.take(),
                fire,
                motors: actions.motors,
                ..Intent::IDLE
            })
            .unwrap();
        self.session.events.clone()
    }

    fn arms(&self) -> Vec<(PartId, AimArm)> {
        let build = &self.session.local().build;
        BETA.weapons(build)
            .filter_map(|gun| Some((gun.part, AimArm::carrying(build, gun.part)?)))
            .collect()
    }

    /// How far `gun`'s barrel points right or left of the view, in degrees.
    fn off(&self, gun: PartId) -> f32 {
        let muzzle = self.session.local().muzzle(Select::Part(gun)).unwrap();
        let [x, _, z] = muzzle.axis.unwrap();
        #[allow(clippy::cast_possible_truncation)]
        let [x, z] = [x, z].map(|axis| (axis * 65_536.0) as i32);
        let heading = trig::yaw_from_vector(x, z).unwrap();
        degrees(heading.wrapping_sub(self.yaw))
    }

    /// The angle between `gun`'s barrel and the view, in degrees, pitch included.
    fn astray(&self, gun: PartId) -> Option<f32> {
        let axis = self.session.local().muzzle(Select::Part(gun))?.axis?;
        #[allow(clippy::cast_precision_loss)]
        let view = aim(self.yaw, self.pitch).map(|axis| axis as f32 / 65_536.0);
        let along: f32 = axis.iter().zip(view).map(|(a, b)| a * b).sum();
        Some(libm::acosf(along.clamp(-1.0, 1.0)).to_degrees())
    }

    fn worst(&self) -> f32 {
        self.arms()
            .iter()
            .map(|(gun, _)| self.off(*gun).abs())
            .fold(0.0, f32::max)
    }
}

/// `build` with the first gun it has on an arm swapped for the bazooka, its barrel ahead.
fn with_bazooka(build: &Assembly) -> Assembly {
    let gun = BETA
        .weapons(build)
        .find(|gun| AimArm::carrying(build, gun.part).is_some())
        .unwrap()
        .part;
    let mut candidate = build.candidate();
    let part = candidate
        .parts
        .iter_mut()
        .find(|part| part.id == gun.0)
        .unwrap();
    part.kind = ROCKET_LAUNCHER.id.0;
    part.modification = None;
    let mount = part.mount.as_mut().unwrap();
    (mount.yaw, mount.pitch, mount.roll) = (32_768, 0, 0);
    BETA.validate(&candidate).unwrap()
}

fn degrees(turn: u16) -> f32 {
    f32::from(turn.cast_signed()) * 360.0 / 65_536.0
}

#[test]
fn guns_hold_the_aim_through_every_start_stop_and_strafe() {
    for (name, build) in LOADOUTS {
        for pitch in [0, -3_000] {
            let mut player = Player::new(build);
            player.pitch = pitch;
            for _ in 0..60 {
                player.tick(0, 0, [0; 2], false);
            }
            let settled: Vec<f32> = player
                .arms()
                .iter()
                .map(|(gun, _)| player.off(*gun))
                .collect();
            // A and D steer a robot on wheels or tracks, so it drives only ahead and back.
            let strafe = i8::from(player.session.local().traction().legs > 0);
            for (forward, strafe) in [
                (1, 0),
                (-1, 0),
                (0, strafe),
                (0, -strafe),
                (1, strafe),
                (0, 0),
            ] {
                for tick in 0..30 {
                    player.tick(forward, strafe, [0; 2], false);
                    for ((gun, _), settled) in player.arms().iter().zip(&settled) {
                        let swung = player.off(*gun) - settled;
                        assert!(
                            swung.abs() < 3.0,
                            "{name} {gun:?} swung {swung}° moving {forward}, {strafe} on tick {tick}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn guns_follow_the_mouse_and_the_steering_on_every_drive() {
    for (name, build) in LOADOUTS {
        let mut player = Player::new(build);
        for _ in 0..30 {
            player.tick(0, 0, [0; 2], false);
        }
        // 33° right, then 33° left of where it started.
        for (ticks, mouse) in [(15, 10), (30, -10)] {
            for _ in 0..ticks {
                player.tick(0, 0, [mouse, 0], false);
            }
            for _ in 0..30 {
                player.tick(0, 0, [0; 2], false);
            }
            assert!(
                player.worst() < 3.0,
                "{name} looks {}° away",
                player.worst()
            );
        }
        for _ in 0..15 {
            player.tick(0, 0, [10, 0], false);
        }
        if player.session.local().traction().legs > 0 {
            continue;
        }
        // Steering about 30° each way under a still view.
        for _ in 0..30 {
            player.tick(0, 0, [0; 2], false);
        }
        for (ticks, strafe) in [(5, 1), (10, -1), (10, 1), (5, -1)] {
            for _ in 0..ticks {
                player.tick(1, strafe, [0; 2], false);
                assert!(
                    player.worst() < 25.0,
                    "{name} looks {}° away",
                    player.worst()
                );
            }
        }
        for _ in 0..30 {
            player.tick(0, 0, [0; 2], false);
        }
        assert!(
            player.worst() < 3.0,
            "{name} looks {}° away",
            player.worst()
        );
    }
}

#[test]
fn an_arms_pitch_joints_share_the_pitch_and_never_creep() {
    let mut player = Player::new(STARTER);
    player.pitch = -4_000;
    for _ in 0..60 {
        player.tick(0, 0, [0; 2], false);
    }
    let pitch = |player: &Player| -> Vec<[f32; 2]> {
        player
            .arms()
            .iter()
            .map(|(_, arm)| {
                [arm.elbow.unwrap(), arm.wrist]
                    .map(|joint| player.session.mechanics.joint(0, joint).unwrap().0)
            })
            .collect()
    };
    let before = pitch(&player);
    for _ in 0..600 {
        player.tick(0, 0, [0; 2], false);
    }
    for (before, [elbow, wrist]) in before.iter().zip(pitch(&player)) {
        assert!((elbow - wrist).abs() < 0.05, "{elbow} and {wrist}");
        assert!((elbow - before[0]).abs() < 0.01 && (wrist - before[1]).abs() < 0.01);
    }
}

#[test]
fn looking_at_your_feet_keeps_the_guns_ahead() {
    for (name, build) in LOADOUTS {
        let mut player = Player::new(build);
        for _ in 0..120 {
            player.tick(0, 0, [0, i32::from(player.pitch > -14_000) * 5], false);
            for (gun, _) in player.arms() {
                let off = player.off(gun);
                assert!(off.abs() < 50.0, "{name} {gun:?} swung {off}°");
            }
        }
    }
}

/// `build` walks or steers and looks about at random for a minute between a real map's walls,
/// where the camera's target jumps from cover close by to the far side and back: every barrel
/// stays on the view and none jerks.
fn roam(name: &str, build: Assembly) {
    let mut player = Player::on(MapId::Foundry.arena(), build);
    let guns: Vec<PartId> = player.arms().iter().map(|(gun, _)| *gun).collect();
    assert!(!guns.is_empty(), "{name}");
    let mut last = vec![None; guns.len()];
    let mut random: u32 = 7;
    let (mut forward, mut strafe, mut mouse) = (0, 0, [0; 2]);
    for tick in 0..3_600 {
        if tick % 25 == 0 {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let pick = |shift: u32| (random >> shift) as usize & 3;
            forward = [1, 1, 0, -1][pick(16)];
            strafe = [0, 1, -1, 0][pick(18)];
            mouse = [[0, 6, -6, 0][pick(20)], [0, 1, -1, 0][pick(22)]];
        }
        if (i32::from(player.pitch) - mouse[1] * 40).abs() > 9_000 {
            mouse[1] = 0;
        }
        // Whatever its power plant: running dry has its own test.
        player.session.fighters[0].energy = 100_000;
        player.tick(forward, strafe, mouse, false);
        if tick < 60 {
            continue;
        }
        for (gun, last) in guns.iter().zip(&mut last) {
            let Some(astray) = player.astray(*gun) else {
                continue;
            };
            assert!(astray < 32.0, "{name} {gun:?} {astray}° off on tick {tick}");
            let jerk = last.map_or(0.0, |last: f32| (astray - last).abs());
            assert!(jerk < 8.0, "{name} {gun:?} jerked {jerk}° on tick {tick}");
            *last = Some(astray);
        }
    }
}

/// The heavy bazooka on an arm too.
#[test]
fn guns_stay_on_the_view_among_walls() {
    for (name, preset) in LOADOUTS {
        roam(name, preset);
        roam(name, with_bazooka(&preset));
    }
}

/// A walker on the small chassis with a laser on an arm on `face`, the arm turned `quarters`.
/// `None` where the arm does not fit.
fn side_arm(face: Face, quarters: u16, long: bool) -> Option<Assembly> {
    let part = |id: u8, kind: &PartType, mount: Option<(u8, SocketId, u16, u16)>| RawPart {
        id,
        kind: kind.id.0,
        mount: mount.map(|(parent, socket, yaw, pitch)| RawMount {
            parent,
            socket: socket.0,
            yaw,
            pitch,
            roll: 0,
        }),
        modification: None,
    };
    let top = |kind: &PartType| kind.socket(Face::PosZ, 0, 0).unwrap();
    let leg = |v| {
        CHASSIS_S
            .socket(Face::NegZ, 0, v)
            .or(CHASSIS_S.socket(Face::NegZ, v, 0))
    };
    (0..4)
        .flat_map(|u| (0..4).map(move |v| (u, v)))
        .filter_map(|(u, v)| CHASSIS_S.socket(face, u, v))
        .find_map(|socket| {
            let mut parts = vec![
                part(0, &CHASSIS_S, None),
                part(1, &LEG, Some((0, leg(0)?, 0, 0))),
                part(2, &LEG, Some((0, leg(1)?, 0, 0))),
                part(3, &ROTOR, Some((0, socket, quarters * 16_384, 0))),
                part(4, &HINGE, Some((3, top(&ROTOR), 16_384, 0))),
            ];
            if long {
                parts.push(part(5, &HINGE, Some((4, top(&HINGE), 0, 0))));
            }
            let wrist = if long { 5 } else { 4 };
            parts.push(part(6, &LASER, Some((wrist, top(&HINGE), 49_152, 16_384))));
            BETA.validate(&Candidate::of(parts)).ok()
        })
}

/// An arm need not stand on the roof with its gun resting ahead: on the narrow side of a small
/// chassis it only fits with its gun resting up or down, a quarter turn from where it aims.
#[test]
fn a_walkers_arms_follow_the_view_from_every_face() {
    for face in [Face::PosY, Face::NegY, Face::PosX, Face::NegX, Face::PosZ] {
        for long in [false, true] {
            let mut fitted = 0;
            for quarters in 0..4 {
                let Some(build) = side_arm(face, quarters, long) else {
                    continue;
                };
                fitted += 1;
                let name = format!("{face:?} turned {quarters}, long {long}");
                let mut player = Player::new(build);
                for _ in 0..120 {
                    player.tick(0, 0, [0; 2], false);
                }
                let astray = player.astray(PartId(6)).unwrap();
                assert!(astray < 3.0, "{name}: {astray}° off at rest");
                roam(&name, build);
            }
            assert!(fitted >= 2, "{face:?}, long {long}: {fitted}");
        }
    }
}

/// Out of electricity an arm brakes: its gun's weight sinks it slowly, and it never flails about.
#[test]
fn an_arm_without_power_sinks_slowly() {
    for (name, build) in LOADOUTS {
        let mut player = Player::new(build);
        for _ in 0..30 {
            player.tick(0, 0, [0; 2], false);
        }
        let angles = |player: &Player| -> Vec<f32> {
            player
                .arms()
                .iter()
                .flat_map(|(_, arm)| arm.joints())
                .map(|joint| player.session.mechanics.joint(0, joint).unwrap().0)
                .collect()
        };
        let mut before = angles(&player);
        for tick in 0..240 {
            let fighter = &mut player.session.fighters[0];
            (fighter.energy, fighter.fuel) = (0, 0);
            let strafe = if tick / 30 % 2 == 0 { 1 } else { -1 };
            player.tick(strafe, strafe, [0; 2], false);
            let after = angles(&player);
            for (before, after) in before.iter().zip(&after) {
                let moved = (before - after).to_degrees().abs();
                assert!(moved < 1.5, "{name}: a dead joint moved {moved}° in a tick");
            }
            before = after;
        }
    }
}

/// The laser burns 9 s from cold on a walking robot's own supply, then cools for 3 s.
#[test]
fn a_laser_burns_nine_seconds_on_the_move() {
    let mut candidate = STARTER.candidate();
    for part in &mut candidate.parts {
        if part.kind == ENERGY_RIFLE.id.0 {
            part.kind = LASER.id.0;
        }
    }
    let mut player = Player::new(BETA.validate(&candidate).unwrap());
    player.select = Some(Weapon::Laser.into());
    let burns = |events: &[Event]| {
        events.iter().any(|event| {
            matches!(
                event,
                Event::Fired {
                    weapon: Weapon::Laser,
                    ..
                }
            )
        })
    };
    player.tick(0, 0, [0; 2], false);
    for tick in 0..LASER_BURN_TICKS {
        // Up and down, so it never reaches a wall.
        let forward = if tick / 60 % 2 == 0 { 1 } else { -1 };
        assert!(
            burns(&player.tick(forward, 0, [0; 2], true)),
            "out after {tick} ticks"
        );
    }
    let cooling = LASER_BURN_TICKS / LASER_COOLING;
    assert_eq!(cooling, 180);
    for tick in 0..cooling {
        assert!(!burns(&player.tick(0, 0, [0; 2], true)), "back on {tick}");
    }
    assert!(burns(&player.tick(0, 0, [0; 2], true)));
}
