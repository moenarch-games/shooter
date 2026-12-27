//! Guns on joints from the hip, with the aim button up: they stay on the reticle however the
//! robot starts, stops, strafes and steers under them, instead of swinging about.

use shooter_sim::aim::AimArm;
use shooter_sim::bindings::{AIM_BUTTON, BindingState, Bindings, Pressed};
use shooter_sim::mechanics::Layout;
use shooter_sim::robot::parts::{ENERGY_RIFLE, LASER};
use shooter_sim::robot::{Assembly, BETA, LOADOUTS, PartId, STARTER};
use shooter_sim::weapons::{LASER_BURN_TICKS, LASER_COOLING};
use shooter_sim::{Arena, Event, Intent, Select, Session, Weapon, trig};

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
        let mut session = Session::new(arena).unwrap();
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

    fn worst(&self) -> f32 {
        self.arms()
            .iter()
            .map(|(gun, _)| self.off(*gun).abs())
            .fold(0.0, f32::max)
    }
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
                    player.worst() < 45.0,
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
