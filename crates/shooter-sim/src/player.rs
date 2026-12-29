//! How a fighter moves: walk, sprint, jump, jump pads, air control and the grapple's rope (no
//! slide or air jump since shooter#133, Atlas D2.i133.2). Since shooter#73 the body these rules move is the fighter's mechanical robot
//! ([`crate::mechanics`]): [`Motion::drive`] turns the intent and the velocity its root body
//! realized into the velocity the movement drive sets ([`crate::mechanics::Mechanics::drive`]);
//! the articulated world (physics-engine) resolves
//! contact, slopes and support.
//!
//! Every rule is integer: velocities are subunits per tick, directions Q16
//! (`crate::trig`), lengths integer square roots.

use crate::arena::Arena;
use crate::fixed::subunits_per_tick;
use crate::handling::Handling;
use crate::physics::{StepUp, Vec3i};
use crate::trig;
use crate::weapons::{Select, Triggers};

/// The reference fighter box, 0.6 m × 1.8 m × 0.6 m: the dummies' bodies, and how high above its feet
/// a robot's centre is.
pub const PLAYER_HALF_EXTENTS: Vec3i = Vec3i::new(30, 90, 30);
/// Eye height above the feet.
pub const EYE_HEIGHT_UNITS: i32 = 165;
/// Walking speed in every direction: 5.4 m/s before load and handling.
pub const WALK_SPEED_UNITS_PER_SECOND: i32 = 540;
pub const WALK_SPEED_SUBUNITS_PER_TICK: i32 = subunits_per_tick(WALK_SPEED_UNITS_PER_SECOND);
/// Sprinting speed, forward (or forward-diagonal) only: 6 m/s (10.5 before shooter#133,
/// provisional).
pub const SPRINT_SPEED_UNITS_PER_SECOND: i32 = 600;
pub const SPRINT_SPEED_SUBUNITS_PER_TICK: i32 = subunits_per_tick(SPRINT_SPEED_UNITS_PER_SECOND);
/// Air control: as strong as [`GRAVITY`] (9.84 m/s²) toward the wished direction, never past the
/// faster of the current speed and the wished speed; it scales with gravity, so a flight bends as
/// far as it did under the old 18 m/s² (shooter#58). Its cap is the (slower, shooter#133) wished
/// speed, so a flight goes no faster than a walk unless it already was; it is also what steps a
/// robot hung on a lip off it, so it stays this strong.
pub const AIR_ACCEL_SUBUNITS_PER_TICK: i32 = -GRAVITY.y;
/// Ordinary jump: 4.2 m/s, about 0.9 m under arena gravity.
pub const JUMP_VELOCITY_UNITS_PER_SECOND: i32 = 420;
pub const JUMP_VELOCITY_SUBUNITS_PER_TICK: i32 = subunits_per_tick(JUMP_VELOCITY_UNITS_PER_SECOND);
/// Below this rise (0.6 m/s) a body on a jump pad still stands on it and is thrown: a walking
/// robot's gait bobs its centre of mass up and down by centimetres a second, and a pad must not
/// wait for it to stop (nor its throw hang on which way the bob went that tick); a body a pad
/// or a jump threw rises at metres a second.
pub const PAD_RISE_SUBUNITS_PER_TICK: i32 = subunits_per_tick(60);
/// Arena gravity, 70 subunits per tick² down: 9.84 m/s², the exact fixed-point value nearest Earth's
/// 9.81 m/s² (Atlas Q2.i58.1, shooter#58; it was 18 m/s²). Jumps, pads, thrusters, the grapple and
/// the impact threshold are scaled with it so their arcs and landings stay where they were.
pub const GRAVITY: Vec3i = Vec3i::new(0, -70, 0);
/// Step-up: a grounded player running into a ledge up to 35 cm high, with at least 20 cm of
/// room on top, climbs it without jumping (stairs, kerbs, low lips). Crates (80 cm) and cover
/// (1.2 m) stay jumps.
pub const STEP_UP: StepUp = StepUp {
    max_height: 35,
    min_width: 20,
};
/// Below this height a player has fallen out of the arena and respawns.
pub const KILL_HEIGHT_UNITS: i32 = -2_000;

/// What a player wants this tick.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Intent {
    /// +1 forward, -1 backward.
    pub forward: i8,
    /// +1 right, -1 left.
    pub strafe: i8,
    /// The direction the player looks (`crate::trig` yaw).
    pub yaw: u16,
    /// Jump held: jumps from ground while held (no air jump since shooter#133).
    pub jump: bool,
    /// Sprint held.
    pub sprint: bool,
    /// Crouch held (it no longer starts a slide since shooter#133).
    pub crouch: bool,
    /// Where the player aims up (positive) or down, in `trig` angle steps within
    /// ±[`crate::weapons::MAX_PITCH`].
    pub pitch: i16,
    /// The primary trigger held: fires the held weapon copy whenever it is ready (a convenience
    /// beside the direct weapon bindings, shooter#127).
    pub fire: bool,
    /// Melee held: swings the energy blade whenever it is ready ([`crate::melee`]).
    pub melee: bool,
    /// Grapple held (Atlas D2.i104.2): the robot's mounted grapple module hooks whenever it is
    /// ready, and a set hook holds (reeling and swinging) until this is let go
    /// ([`crate::grapple`]). Its own key, whatever gun is held.
    pub grapple: bool,
    /// Switch to this weapon copy, or to a copy of this weapon ([`crate::weapons::resolve`]); it
    /// stays held until another is selected.
    pub select: Option<Select>,
    /// Edit Robot held (Atlas D2.i70.11): while its robot is dead, the person is in the builder
    /// and it does not come back until this is released (Ready). It does nothing while the
    /// robot is alive: a living robot is never rebuilt (D2.i46.7).
    pub edit: bool,
    /// Start or stop a field repair ([`crate::repair`]): sent once, like a weapon switch; the
    /// host checks it and refuses a part that is not eligible.
    pub repair: Option<crate::repair::Order>,
    /// Arm the robot's self-destruct, or cancel its countdown ([`crate::destruct`]): a press,
    /// sent once like a repair order; the host decides.
    pub destruct: bool,
    /// Claim the nearest intact weapon lying in reach and mount it ([`crate::salvage`]): a press,
    /// sent once like a repair order; the host decides.
    pub salvage: bool,
    /// An exact loose item and socket, or a leaf to drop, consumed once.
    pub rebuild: Option<crate::salvage::Rebuild>,
    /// It is played in first person: its shots go where the eye looks, not the shoulder camera
    /// ([`crate::aim::aimed_from`]).
    pub first_person: bool,
    /// What the person's control layout tells the robot's actuators this tick (Atlas D2.i70.7,
    /// [`crate::bindings`]): its joints, legs, wheels and tracks. The host keeps only commands
    /// its connected actuators take ([`crate::bindings::Motors::controls`]); the rest stand at
    /// rest.
    pub motors: crate::bindings::Motors,
    /// The weapon copies its direct weapon bindings and weapon groups ask to fire this tick
    /// (shooter#127, [`crate::bindings`]), beside the primary trigger: each fires if it is ready,
    /// its family's salvo limit allows and the pool grants its energy
    /// ([`crate::weapons::Arsenal::trigger_tuned`]).
    pub triggers: Triggers,
}

impl Intent {
    /// Standing still, facing yaw 0, looking level.
    pub const IDLE: Self = Self {
        forward: 0,
        strafe: 0,
        yaw: 0,
        jump: false,
        sprint: false,
        crouch: false,
        pitch: 0,
        fire: false,
        melee: false,
        grapple: false,
        select: None,
        edit: false,
        repair: None,
        destruct: false,
        salvage: false,
        rebuild: None,
        first_person: false,
        motors: crate::bindings::Motors::REST,
        triggers: Triggers::NONE,
    };
}

/// The movement state a player carries between ticks: part of the simulation state a server
/// owns and a client predicts.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Motion {
    jump_held: bool,
    /// It was off its feet last tick: on the tick it lands, its legs do not throw it back up.
    airborne: bool,
}

impl Motion {
    /// It was off its feet as of the last tick (a jump, a fall, a throw).
    #[must_use]
    pub const fn airborne(self) -> bool {
        self.airborne
    }

    /// The state packed in a byte, for snapshots: a client predicting the player resumes from it.
    /// Bits 0, 1 and 3 to 6 held the slide and the air jumps before shooter#133 and stay clear.
    #[must_use]
    pub const fn to_bits(self) -> u8 {
        (self.jump_held as u8) << 2 | (self.airborne as u8) << 7
    }

    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        Self {
            jump_held: bits & 4 != 0,
            airborne: bits & 0x80 != 0,
        }
    }
}

/// What [`Motion::drive`] did this tick.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Moves {
    pub jumped: bool,
    pub air_jumped: bool,
    pub launched: bool,
}

/// How much of its locomotion a robot still has, and what it carries (Atlas D2.i58.2: the legged
/// assist is scaled by the robot's actual legs): the connected legs, wheels and tracks out of
/// those its build mounts ([`crate::damage`]), its connected legs, and its load against what
/// they carry. The wished walking and sprinting speeds scale by the share it still has (a robot
/// on three of its four legs walks at three quarters) and by its load ([`LEG_CAPACITY_KG`] a
/// leg; at most halved). On one leg it hops ([`Traction::hops`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Traction {
    pub connected: u8,
    pub mounted: u8,
    /// Its connected legs.
    pub legs: u8,
    /// Its connected legs, wheels and tracks that reach the ground
    /// ([`crate::mechanics::grounded_drives`]).
    pub standing: u8,
    /// Its speed for its load, in thousandths ([`Traction::load_permille`]).
    pub load: u16,
    /// Which way its connected legs stride, a yaw offset from its forward
    /// ([`crate::mechanics::stride_offset`]; shooter#73, Atlas D2.i73.2): the walk and the hop
    /// go that way from the wished move, so legs turned a quarter walk sideways and legs turned
    /// half walk backward. `None`: the legs' directions cancel out and they carry it nowhere.
    pub stride: Option<u16>,
}

/// What a leg carries at full speed (kg, provisional, shooter#58): a robot heavier than its
/// connected legs carry walks slower in proportion, down to half speed.
pub const LEG_CAPACITY_KG: u32 = 150;
/// A robot on one leg hops (Atlas D2.i74.1, D2.i58.2): each hop leaves the ground at 1.8 m/s
/// (about 16 cm up and 0.37 s in the air)...
pub const HOP_RISE_SUBUNITS_PER_TICK: i32 = subunits_per_tick(180);
/// ...0.9 m/s toward where it means to go: about 0.8 m/s over the ground, hop after hop.
pub const HOP_SPEED_SUBUNITS_PER_TICK: i32 = subunits_per_tick(90);

impl Traction {
    pub const FULL: Self = Self {
        connected: 1,
        mounted: 1,
        legs: 2,
        standing: 2,
        load: 1_000,
        stride: Some(0),
    };

    /// What the legs, wheels and tracks on the ground make of its speed, in thousandths: two
    /// carry it at its full speed, each one more is 5 % faster, up to eight.
    #[must_use]
    pub const fn standing_permille(standing: u8) -> u16 {
        900 + 50 * if standing > 8 { 8 } else { standing as u16 }
    }

    /// Mass in kg carried without load slowdown in Simulation handling.
    #[must_use]
    pub fn capacity_kg(legs: u8) -> u32 {
        u32::from(legs) * LEG_CAPACITY_KG
    }

    /// Its speed for carrying `load_kg` on `legs` legs, in thousandths: all of it within
    /// [`LEG_CAPACITY_KG`] a leg, less in proportion beyond, never under half.
    #[must_use]
    pub fn load_permille(legs: u8, load_kg: u32) -> u16 {
        let capacity = Self::capacity_kg(legs);
        let permille = (capacity * 1_000).checked_div(load_kg).unwrap_or(1_000);
        u16::try_from(permille.clamp(500, 1_000)).unwrap_or(1_000)
    }

    /// On one leg it hops rather than walks.
    #[must_use]
    pub const fn hops(self) -> bool {
        self.legs == 1
    }

    /// `speed` at the match's `handling` (shooter#223): its speed knob, then the share of its
    /// locomotion it still has and its load, each slowing it by the knob's part of its full
    /// slowdown, then what it has on the ground ([`Traction::standing_permille`]).
    const fn scale(self, speed: i32, handling: Handling) -> i32 {
        if self.mounted == 0 {
            return 0;
        }
        let speed = Handling::scale(speed, handling.speed);
        let speed = if handling.damage == 1_000 {
            speed * self.connected as i32 / self.mounted as i32
        } else {
            let lost = 1_000 * (self.mounted - self.connected) as u32 / self.mounted as u32;
            speed * (1_000 - Handling::soften(lost, handling.damage)) as i32 / 1_000
        };
        let load = if handling.load == 1_000 {
            self.load as i32
        } else {
            1_000 - Handling::soften(1_000 - self.load as u32, handling.load) as i32
        };
        let speed = speed * load / 1_000;
        speed * Self::standing_permille(self.standing) as i32 / 1_000
    }
}

/// What the movement rules see of a body this tick.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Footing {
    /// The velocity the last step realized, subunits per tick.
    pub velocity: Vec3i,
    /// It stands on its feet (legs, wheels or tracks on ground).
    pub grounded: bool,
    /// Its feet, in whole units.
    pub feet: Vec3i,
}

/// The yaw offset of a forward/strafe combination: strafing right turns away from +X, the way
/// yaw grows (right of yaw 0, which faces +Z, is -X).
const fn move_offset(forward: i8, strafe: i8) -> Option<u16> {
    const EIGHTH: u16 = trig::YAW_EIGHTH_TURN;
    Some(match (forward.signum(), strafe.signum()) {
        (0, 0) => return None,
        (1, 0) => 0,
        (1, 1) => 0u16.wrapping_sub(EIGHTH),
        (0, 1) => 0u16.wrapping_sub(2 * EIGHTH),
        (-1, 1) => 0u16.wrapping_sub(3 * EIGHTH),
        (-1, 0) => 4 * EIGHTH,
        (-1, -1) => 3 * EIGHTH,
        (0, -1) => 2 * EIGHTH,
        _ => EIGHTH,
    })
}

/// The Q16 unit direction `intent` asks to move in, if any.
#[must_use]
pub fn wish_direction(intent: Intent) -> Option<(i32, i32)> {
    move_offset(intent.forward, intent.strafe)
        .map(|offset| trig::direction(intent.yaw.wrapping_add(offset)))
}

/// The speed (subunits per tick) `intent` asks for: sprinting needs forward input.
#[must_use]
pub const fn wish_speed(intent: Intent) -> i32 {
    if intent.sprint && intent.forward > 0 {
        SPRINT_SPEED_SUBUNITS_PER_TICK
    } else {
        WALK_SPEED_SUBUNITS_PER_TICK
    }
}

fn scale((x, z): (i32, i32), speed: i32) -> [i32; 2] {
    let scale = |unit| trig::checked_scale(speed, unit).unwrap_or(0);
    [scale(x), scale(z)]
}

/// The horizontal velocity (subunits per tick) `intent` asks for on ground.
#[must_use]
pub fn walk_velocity(intent: Intent) -> [i32; 2] {
    wish_direction(intent).map_or([0, 0], |direction| scale(direction, wish_speed(intent)))
}

fn length([x, z]: [i32; 2]) -> i32 {
    i32::try_from(trig::xz_length(x, z)).unwrap_or(i32::MAX)
}

/// `velocity` turned to `speed` along its own direction (zero stays zero).
fn with_speed(velocity: [i32; 2], speed: i32) -> [i32; 2] {
    let current = i64::from(length(velocity));
    if current == 0 {
        return velocity;
    }
    velocity.map(|axis| {
        let scaled = i64::from(axis) * i64::from(speed.max(0));
        // Round half away from zero so opposite velocities stay exactly negated.
        let rounded = (scaled.abs() + current / 2) / current * scaled.signum();
        i32::try_from(rounded).unwrap_or(0)
    })
}

/// Air control: accelerate toward the wished direction without exceeding the faster of the
/// current speed and the wished speed. No input keeps the momentum.
fn air_control(velocity: [i32; 2], intent: Intent) -> [i32; 2] {
    let Some(direction) = wish_direction(intent) else {
        return velocity;
    };
    let [ax, az] = scale(direction, AIR_ACCEL_SUBUNITS_PER_TICK);
    let steered = [velocity[0] + ax, velocity[1] + az];
    let cap = length(velocity).max(wish_speed(intent));
    if length(steered) > cap {
        with_speed(steered, cap)
    } else {
        steered
    }
}

impl Motion {
    /// The velocity (subunits per tick) a body standing as `footing` says asks for this tick,
    /// with `intent`: the movement rules, whatever body carries them (the match's mechanical
    /// robots, [`crate::mechanics::Mechanics::drive`]).
    ///
    /// - A jump pad under a grounded body throws it with the pad's velocity.
    /// - On ground: walking or sprinting sets the horizontal velocity outright (at the share of
    ///   its locomotion it still has, [`Traction`], at the match's `handling`, shooter#223). A jump
    ///   keeps the horizontal velocity.
    /// - In the air: air control steers. There is no air jump and no slide (shooter#133, Atlas
    ///   D2.i133.2): a jump module or the world's devices give a robot more than its legs' jump.
    /// - On a grapple's rope (`hooked`), it moves as in the air even on ground: the rope's pull
    ///   drags it along instead of the feet stopping it.
    /// - A jump leaves upward at `jump_velocity` (subunits per tick:
    ///   [`JUMP_VELOCITY_SUBUNITS_PER_TICK`], or more with thrusters, [`crate::pickups`]).
    #[allow(clippy::too_many_arguments)] // each is one of the movement rules' inputs
    pub fn drive(
        &mut self,
        arena: &Arena,
        intent: Intent,
        footing: Footing,
        hooked: bool,
        jump_velocity: i32,
        traction: Traction,
        handling: Handling,
    ) -> (Vec3i, Moves) {
        let current = footing.velocity;
        let grounded = footing.grounded && !hooked;
        let landed = grounded && self.airborne;
        self.airborne = !grounded;
        self.jump_held = intent.jump;

        let mut moves = Moves::default();
        let mut horizontal = [current.x, current.z];
        let mut vertical = current.y;
        let pad = arena
            .pad_under(footing.feet)
            .filter(|_| grounded && current.y <= PAD_RISE_SUBUNITS_PER_TICK);
        if let Some(pad) = pad {
            let launch = pad.launch_velocity();
            horizontal = [launch.x, launch.z];
            vertical = launch.y;
            moves.launched = true;
        } else if grounded {
            // The legs carry it the way they stride (Atlas D2.i73.2), or nowhere.
            let striding = traction.stride.and_then(|offset| {
                wish_direction(Intent {
                    yaw: intent.yaw.wrapping_add(offset),
                    ..intent
                })
            });
            horizontal = striding.map_or([0, 0], |direction| {
                scale(direction, traction.scale(wish_speed(intent), handling))
            });
            if landed {
                // Touching down: the legs' give does not bounce it back up.
                vertical = vertical.min(0);
            }
            if traction.hops() {
                // On one leg it hops where it means to go, each hop from the ground (Atlas
                // D2.i74.1, D2.i58.2).
                horizontal = [0, 0];
                if let Some(direction) = striding {
                    horizontal = scale(direction, HOP_SPEED_SUBUNITS_PER_TICK);
                    vertical = vertical.max(HOP_RISE_SUBUNITS_PER_TICK);
                }
            }
            if intent.jump {
                vertical = jump_velocity;
                moves.jumped = true;
            }
        } else {
            // A hop is not steered in the air: it lands where it was thrown.
            if !traction.hops() {
                horizontal = air_control(horizontal, intent);
            }
        }
        (Vec3i::new(horizontal[0], vertical, horizontal[1]), moves)
    }
}

/// A pad's throw or a thruster jump: the velocity (subunits per tick) it sets on the whole
/// robot, and what happened.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Launch {
    pub velocity: Option<Vec3i>,
    pub moves: Moves,
}

impl Motion {
    /// One tick of the world's devices and a jump mechanism for a robot that moves only on its
    /// own wheels and tracks (shooter#58, Atlas D2.i74.1): no drive walks or turns it,
    /// and wheels and tracks do not jump. A jump pad (a world device) under it while it stands
    /// on them throws it with the pad's velocity; a jump press while it carries thrusters
    /// (`thrust`, subunits per tick up: a dedicated jump mechanism, [`crate::pickups`]) leaves
    /// upward at that speed, on the ground or not. Without thrusters a jump press does nothing.
    /// On a grapple's rope (`hooked`) it stands on nothing: the rope carries it.
    pub fn act(
        &mut self,
        arena: &Arena,
        intent: Intent,
        footing: Footing,
        hooked: bool,
        thrust: Option<i32>,
    ) -> Launch {
        let grounded = footing.grounded && !hooked;
        self.airborne = !grounded;
        let pressed = intent.jump && !self.jump_held;
        self.jump_held = intent.jump;
        let current = footing.velocity;
        let mut launch = Launch::default();
        if let Some(pad) = arena
            .pad_under(footing.feet)
            .filter(|_| grounded && current.y <= PAD_RISE_SUBUNITS_PER_TICK)
        {
            launch.velocity = Some(pad.launch_velocity());
            launch.moves.launched = true;
        } else if let Some(thrust) = thrust.filter(|_| pressed) {
            launch.velocity = Some(Vec3i::new(current.x, current.y.max(thrust), current.z));
            launch.moves.jumped = true;
            launch.moves.air_jumped = !grounded;
        }
        launch
    }
}
