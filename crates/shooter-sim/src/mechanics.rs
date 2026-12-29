//! Robots that move mechanically (Atlas D2.i70.5): a build's component tree becomes compound
//! rigid bodies on motorised revolute joints in the articulated world
//! ([`crate::physics::articulated`], physics-engine), driven by per-actuator commands that draw
//! from the robot's shared energy pool ([`crate::energy`]).
//!
//! **Placement.** Every part is a cuboid of 20 cm cells placed in its robot's frame (+Y up, +X
//! forward, +Z the robot's right) from the tree alone ([`placements`]): the root chassis is
//! centred on the origin with its own +Z up and +X forward; a child's base cell `(0, 0)` sits
//! centred on its parent's socket cell, its own X and Y along the face's `u` and `v`, its +Z out
//! of the face, then turned on that socket cell by its exact orientation (yaw about the face
//! normal, pitch, roll: [`crate::robot::Orientation`]).
//!
//! **Bodies** ([`Layout`]). Rigidly joined parts form one compound body: each part a box child
//! with its own mass (a weapon's mod included) where it is mounted, so the centre of mass,
//! inertia and stability are the real ones. A joint part ([`Joint`]) belongs to its parent's
//! body and starts a new body for what is mounted on its top face, joined at the centre of that
//! face: a hinge about its own X axis within a quarter turn either way, a rotor about its own
//! Z axis (its mount normal) without limits. Locomotion parts are their own bodies joined to
//! their parent's body: a wheel is a sphere spinning about its mount normal; a track is two
//! road wheels along its length spinning about its mount normal; a leg ([`Locomotion::Leg`]) is
//! one self-contained module, a thigh on a hip and a shin with a flat foot on a knee, both
//! about the leg's own X axis. Wheel spheres stand in for discs: physics-engine has no
//! cylinders.
//!
//! **Orientation is authoritative.** Nothing about a part's direction is corrected: a wheel
//! turns about its own mount normal, so wheels on a robot's two sides turn opposite ways for the
//! same command (a binding inverts one side, [`crate::bindings`]), a wheel mounted on the front drives
//! the robot sideways, a mismatched drive spins it and lopsided mass tips it.
//!
//! **Commands** ([`Controls`]): one [`Command`] an actuator (joint or locomotion part) a tick,
//! in integers so they travel and replay exactly: a rate (a velocity motor, at most the part's
//! torque and top rate), an angle (a servo, likewise), a leg's stride, or idle (the motor is
//! off and the joint turns freely, within its limits). Legs step through a gait: the preset is
//! suggested from the attached legs ([`Layout::suggested_gait`]: two legs walk as a biped, four
//! as a quadruped) and can be overridden ([`GaitChoice`]); a stride commands each leg's hip and
//! knee servos along the gait's cycle, so legs move the robot only through their contacts, can
//! push it over and never place it.
//!
//! **Energy** (D2.i70.3 as D2.i123.2 amends it, shooter#128): every commanded actuator asks the
//! robot for its work each tick ([`draw`]), a joint its electricity and locomotion its chassis'
//! drive (electricity, or fuel through an engine, [`crate::energy::Pool::drive`], shooter#130):
//! its part's rated draw scaled by how hard the command drives it (a stride's length, a rate
//! against the top rate, a servo angle away from centre) and, for locomotion, by the mass the robot carries ([`load`]). A motor at rest (a
//! zero stride, rate or angle) or idle costs nothing. Actuators ask in part-ID order; one that is
//! refused is off that tick, and only it. The generators run after the requests
//! ([`crate::energy::Pool::generate`]).
//!
//! **Stalls.** After the step each actuator reports its joint's angle, rate and motor torque;
//! it stalls when its motor gives its most torque yet the rate stays far from the command (or
//! the servo far from its angle).
//!
//! **Exactness.** The articulated world runs without warm starting or sleep, so [`State`] (the
//! builds, the pools, the gait clocks and every body's exact [`Motion`]) restored with
//! [`Mechanics::restore`] steps on bit for bit like the original under the same controls: the
//! host, a client's rollback prediction and a replay agree.
//!
//! **In the match** ([`crate::session`]): every living fighter is a robot here, in its slot
//! ([`Robot::slot`]; its bodies' ids follow from it). Every lifecycle change (a spawn, a death,
//! a part shot off, a client putting its robot in the host's state) edits the [`State`] and
//! rebuilds the world from it, so the host, a predicting client and a replay hold the same world.
//! A part shot off leaves the bodies ([`Layout::connected`], [`Mechanics::sever`]): it no longer
//! weighs, touches or drives anything, and the bodies that stay keep their pose and motion
//! ([`crate::physics::articulated::rebase`]). Its actuators take the commands its person's control
//! layout resolved ([`crate::bindings::Motors::controls`]). One upright capsule moves each
//! robot. The root follows that sweep and the other bodies animate without collision response.
//! Part transforms still determine damage and detachment.
//!
//! **Debris** (shooter#75, Atlas D2.i70.10). In the match a part carried away whole (its parent
//! broke) and at least [`DEBRIS_MIN_MASS_KG`] heavy becomes a body of its own where its robot
//! carried it, moving as that point did ([`Mechanics::break_off`], [`DebrisState`]): one box with
//! the part's mass and friction, colliding with the arena and other debris. It
//! retires after [`DEBRIS_LIFETIME_TICKS`], or after lying still [`DEBRIS_REST_TICKS`], or when
//! it falls out of the arena ([`Mechanics::retire_debris`]), or when its robot respawns
//! ([`Mechanics::clear_debris`]); past [`MAX_DEBRIS`] the oldest piece retires. Debris is part of
//! the [`State`], restored and continued exactly like the robots.

pub mod fixtures;

use std::f32::consts::{FRAC_PI_2, PI};

use crate::TICK_HZ;
use crate::energy::{MILLI, Pool, Resource, pay};
use crate::handling::Handling;
use crate::machinery::Carrier;
use crate::physics::articulated::{
    Articulated, BodySpec, Child, Drive as MotorDrive, Hinge, HingeId, HingeState, Motion, Pose,
    Shape,
};
use crate::physics::{BodyId, PhysicsError, RigidBody};
use crate::robot::{
    Assembly, BETA, CELL_MM, Drive, Face, Joint, Kind, Locomotion, MAX_PARTS, Orientation, Part,
    PartId, PartType, SocketId,
};
use crate::trig::{TRIG_ONE, cos, sin};
use crate::weapons::Instance;

/// A cell's edge in units (centimetres).
#[allow(clippy::cast_precision_loss)]
const CELL: f32 = CELL_MM as f32 / 10.0;
/// The first robot's first body; each robot has [`BODIES_PER_ROBOT`] ids.
pub const FIRST_ROBOT_BODY: u64 = 10_000;
/// Body ids a robot reserves: every part could be two bodies (a leg, a track), plus its root.
pub const BODIES_PER_ROBOT: u64 = 2 * MAX_PARTS as u64 + 1;
/// Friction of tracks and feet; other bodies keep the default.
const GRIP: f32 = 1.0;
/// Friction of a wheel's tyre (provisional, Atlas Q2.i70.1): 0.8, 0.65 with the arena's 0.5
/// averaged. shooter#174 set 1.5 (1.0 averaged) so the 60 N·m wheels' unloaded front wheels
/// gripped under 18 m/s²; under 9.84 m/s² with 33 N·m wheels that much grip let no skid-steered
/// car turn on the spot (shooter#170: the scrub took more torque than its wheels have), and 0.8
/// turns the rover 90° in about 2 s with a 1.7 m radius at speed while it still climbs the 1:4
/// ramps. A steered car's turns widen with it (about 4 m to 9 m at speed).
const TYRE: f32 = 0.8;
const FRICTION: f32 = 0.5;
/// A hinge part turns within a quarter turn either way.
const HINGE_LIMITS: [f32; 2] = [-FRAC_PI_2, FRAC_PI_2];
/// How much stronger an aim arm's joints are on wheels or tracks, for a heavy gun to keep up with
/// the chassis turning under it.
const TURRET_TORQUE: u16 = 6;
/// How long (seconds) a position servo trails a target moving steadily: a turret's rotor leads its
/// chassis' turn by as much, so its gun stays on the view while the robot steers.
const SERVO_LAG: f32 = 0.075;
/// A leg's hip and knee limits (radians, about its own X axis; positive swings the foot
/// toward the leg's −Y).
const HIP_LIMITS: [f32; 2] = [-1.2, 1.2];
const KNEE_LIMITS: [f32; 2] = [0.0, 2.2];
/// A leg's hip and knee limits in the match ([`Mechanics::for_match`]): the gait presets' own
/// range (their widest stride and highest step), so the movement drive's bumps and landings
/// cannot fold a leg its servos could not straighten again under the robot's weight. A hip
/// turned against the chassis' lean (shooter#244) strides only within what is left of it.
const CARRIED_HIP: [f32; 2] = [-0.4, 0.4];
const CARRIED_KNEE: [f32; 2] = [0.0, 0.8];
/// A leg's radius, and its foot's half extents along its X and Y and half thickness.
const LEG_RADIUS: f32 = 8.0;
const FOOT: [f32; 3] = [9.0, 14.0, 3.0];
/// A wheel's sphere is this much (units) inside its cell footprint, so neighbouring wheels do
/// not rub.
const WHEEL_INSET: f32 = 2.0;
/// How far (units) a track's road wheels reach past its cuboid (shooter#58): a track mounted
/// level with its hull's bottom holds the hull this far off flat ground.
pub const TRACK_CLEARANCE: f32 = 4.0;
/// Spawned robots start this far (units) above the ground.
const SPAWN_GAP: f32 = 0.5;

/// The first debris body's id: debris ids follow the robots' (every slot's) and run in
/// [`State::debris`] order.
pub const FIRST_DEBRIS_BODY: u64 = FIRST_ROBOT_BODY + 256 * BODIES_PER_ROBOT;
/// At most this many pieces of debris are physical at once in a world; a newer piece past the
/// budget retires the oldest (Atlas Q2.i70.6, provisional).
pub const MAX_DEBRIS: usize = 16;
/// A piece of debris retires this many ticks (5 s) after it came off...
pub const DEBRIS_LIFETIME_TICKS: u16 = 300;
/// ...or once it has lain still this many ticks in a row (1 s)...
pub const DEBRIS_REST_TICKS: u16 = 60;
/// ...still meaning slower than this (units a second) and turning slower than
/// [`DEBRIS_REST_SPIN`] (radians a second).
pub const DEBRIS_REST_SPEED: f32 = 5.0;
pub const DEBRIS_REST_SPIN: f32 = 0.5;
/// A lost part this heavy (kg, its mod included) or heavier stays physical debris for a while;
/// a lighter one is a cosmetic shard only, which clients draw falling on their own (Atlas
/// D2.i70.10, provisional).
pub const DEBRIS_MIN_MASS_KG: f32 = 12.0;

// ---------------------------------------------------------------------------------------------
// Geometry: exact rotations from binary angles, in `f32`.

type V3 = [f32; 3];

/// A rotation: the images of X, Y and Z.
#[derive(Clone, Copy, Debug, PartialEq)]
struct M3([V3; 3]);

const fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

const fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

const fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

impl M3 {
    fn apply(self, v: V3) -> V3 {
        add(
            add(scale(self.0[0], v[0]), scale(self.0[1], v[1])),
            scale(self.0[2], v[2]),
        )
    }

    fn then(self, inner: Self) -> Self {
        Self(inner.0.map(|column| self.apply(column)))
    }

    /// A unit quaternion `[x, y, z, w]` of the rotation.
    fn quaternion(self) -> [f32; 4] {
        let [[m00, m10, m20], [m01, m11, m21], [m02, m12, m22]] = self.0;
        let trace = m00 + m11 + m22;
        let q = if trace > 0.0 {
            let s = (trace + 1.0).sqrt() * 2.0;
            [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s]
        } else if m00 > m11 && m00 > m22 {
            let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
            [0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s]
        } else if m11 > m22 {
            let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
            [(m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s]
        } else {
            let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
            [(m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s]
        };
        let length = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        q.map(|value| value / length)
    }
}

/// `sin` and `cos` of a binary angle (65 536 a turn), exact from the integer table.
#[allow(clippy::cast_precision_loss)]
fn sin_cos(angle: u16) -> (f32, f32) {
    let one = TRIG_ONE as f32;
    (sin(angle) as f32 / one, cos(angle) as f32 / one)
}

fn about_x(angle: u16) -> M3 {
    let (s, c) = sin_cos(angle);
    M3([[1.0, 0.0, 0.0], [0.0, c, s], [0.0, -s, c]])
}

fn about_y(angle: u16) -> M3 {
    let (s, c) = sin_cos(angle);
    M3([[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]])
}

fn about_z(angle: u16) -> M3 {
    let (s, c) = sin_cos(angle);
    M3([[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]])
}

/// A part's frame: its cuboid's minimum corner and axes, in the robot's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Frame {
    rotation: M3,
    origin: V3,
}

impl Frame {
    fn point(self, local: V3) -> V3 {
        add(self.origin, self.rotation.apply(local))
    }

    fn direction(self, local: V3) -> V3 {
        self.rotation.apply(local)
    }

    fn then(self, inner: Self) -> Self {
        Self {
            rotation: self.rotation.then(inner.rotation),
            origin: self.point(inner.origin),
        }
    }
}

/// A cuboid's size in units.
#[allow(clippy::cast_precision_loss)]
fn size(cells: [u8; 3]) -> V3 {
    cells.map(|count| f32::from(count) * CELL)
}

/// The socket cell `(u, v)` of `face` on a cuboid of `cells`: its centre on the face and the
/// face's `u`, `v` and outward normal as part axes ([`Face::grid`]).
#[allow(clippy::cast_precision_loss)]
fn socket_frame(face: Face, u: u8, v: u8, cells: [u8; 3]) -> Frame {
    let [x, y, z] = size(cells);
    let (cu, cv) = ((f32::from(u) + 0.5) * CELL, (f32::from(v) + 0.5) * CELL);
    let (columns, origin) = match face {
        Face::PosX => ([[0., 1., 0.], [0., 0., 1.], [1., 0., 0.]], [x, cu, cv]),
        Face::NegX => ([[0., 0., 1.], [0., 1., 0.], [-1., 0., 0.]], [0.0, cv, cu]),
        Face::PosY => ([[0., 0., 1.], [1., 0., 0.], [0., 1., 0.]], [cv, y, cu]),
        Face::NegY => ([[1., 0., 0.], [0., 0., 1.], [0., -1., 0.]], [cu, 0.0, cv]),
        Face::PosZ => ([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]], [cu, cv, z]),
        Face::NegZ => ([[0., 1., 0.], [1., 0., 0.], [0., 0., -1.]], [cv, cu, 0.0]),
    };
    Frame {
        rotation: M3(columns),
        origin,
    }
}

/// How `orientation` turns a part on its socket cell: yaw about the normal, then pitch, then
/// roll (intrinsic Z-Y-X).
fn turn(orientation: Orientation) -> M3 {
    let (yaw, pitch, roll) = orientation.raw();
    about_z(yaw).then(about_y(pitch)).then(about_x(roll))
}

fn part_type(part: &Part) -> &'static PartType {
    BETA.part_type(part.kind)
        .expect("validated parts are in the catalog")
}

/// A part's cuboid in cells: a heavy mod lengthens a weapon to at least two cells, as its
/// footprint.
fn cells_of(part: &Part) -> [u8; 3] {
    let mut cells = part_type(part).cells;
    if part
        .modification
        .and_then(|id| BETA.modification(id))
        .is_some_and(|modification| modification.heavy)
    {
        cells[1] = cells[1].max(2);
    }
    cells
}

/// A part's mass (kg) with its mod's.
fn mass_of(part: &Part) -> f32 {
    f32::from(whole_mass(part))
}

/// A part's mass (whole kg) with its mod's.
fn whole_mass(part: &Part) -> u16 {
    let modification = part
        .modification
        .and_then(|id| BETA.modification(id))
        .map_or(0, |modification| modification.mass);
    part_type(part).mass + modification
}

/// The mass (kg) at which a locomotion part draws its rated draw (provisional, Atlas Q2.i70.1):
/// a heavier robot costs its legs, wheels and tracks proportionally more to move.
pub const RATED_LOAD_KG: u32 = 200;

/// The mass (whole kg) of `build`'s parts that are still `attached` (by index): what its
/// locomotion carries.
pub fn load(build: &Assembly, attached: impl Fn(usize) -> bool) -> u32 {
    build
        .parts()
        .iter()
        .enumerate()
        .filter(|(index, _)| attached(*index))
        .map(|(_, part)| u32::from(whole_mass(part)))
        .sum()
}

/// Which way `build`'s connected legs (those `attached` says are) stride, as the legged assist
/// carries the robot (shooter#73, Atlas D2.i73.2): the binary yaw offset, in the robot's frame,
/// of the sum of their level stride directions (a forward stride pushes a leg's robot along the
/// leg's own +Y, [`leg_targets`]), as [`crate::player::wish_direction`] offsets a move: 0 for
/// legs mounted to walk forward, a quarter turn either way for legs turned a quarter, a half
/// for legs turned half. Each leg counts as a unit direction rounded to 1/4096. `None` when the
/// directions cancel out: their sum is shorter than half one leg's, or there is no leg.
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn stride_offset(build: &Assembly, attached: impl Fn(usize) -> bool) -> Option<u16> {
    const ONE: f32 = 4_096.0;
    let (mut forward, mut right) = (0_i32, 0_i32);
    for (index, ((_, frame), part)) in frames(build).into_iter().zip(build.parts()).enumerate() {
        let leg = part_type(part).kind == Kind::Locomotion(Locomotion::Leg);
        if !leg || !attached(index) {
            continue;
        }
        let [x, _, z] = frame.direction([0.0, 1.0, 0.0]);
        let level = libm::sqrtf(x * x + z * z);
        if level <= f32::EPSILON {
            continue;
        }
        forward += (x / level * ONE).round() as i32;
        right += (z / level * ONE).round() as i32;
    }
    if crate::trig::xz_length(forward, right) < u64::from(ONE as u32 / 2) {
        return None;
    }
    // Robot-frame +X is the move's yaw 0 and its right (+Z) a quarter turn back.
    crate::trig::yaw_from_vector(-right, forward)
}

/// How many of `build`'s connected legs, wheels and tracks (those `attached` says are) reach the
/// ground it stands on: their lowest point at rest is within 10 cm of the lowest of them. A
/// wheel on the roof carries nothing. Whether the robot is on the ground at all is its footing.
#[must_use]
pub fn grounded_drives(build: &Assembly, attached: impl Fn(usize) -> bool) -> u8 {
    const SLACK_UNITS: f32 = 10.0;
    let bottoms: Vec<f32> = placements(build)
        .iter()
        .zip(build.parts())
        .enumerate()
        .filter(|(index, (_, part))| {
            matches!(part_type(part).kind, Kind::Locomotion(_)) && attached(*index)
        })
        .map(|(_, (placement, _))| {
            let rotation = rotation_of(placement.orientation);
            let reach: f32 = (0..3)
                .map(|axis| rotation.0[axis][1].abs() * placement.half_extents[axis])
                .sum();
            placement.centre[1] - reach
        })
        .collect();
    let ground = bottoms.iter().copied().fold(f32::INFINITY, f32::min) + SLACK_UNITS;
    let standing = bottoms.iter().filter(|bottom| **bottom <= ground).count();
    u8::try_from(standing).unwrap_or(u8::MAX)
}

/// Which way `build`'s connected wheels and tracks (those `attached` says are) roll, as the tank
/// drive carries the robot (shooter#250): the level line each rolls along (square to its axle,
/// its part's +Z) turned toward the robot's front (or, square to it, toward its right), summed,
/// as a unit vector in the robot's frame (x forward, z right). `None` when they cancel out or
/// there is none: the drive then goes along the chassis.
#[must_use]
pub fn roll_direction(build: &Assembly, attached: impl Fn(usize) -> bool) -> Option<[f32; 2]> {
    let (mut forward, mut right) = (0.0_f32, 0.0_f32);
    for (index, ((_, frame), part)) in frames(build).into_iter().zip(build.parts()).enumerate() {
        let rolls = matches!(
            part_type(part).kind,
            Kind::Locomotion(Locomotion::Wheel | Locomotion::Track)
        );
        if !rolls || !attached(index) {
            continue;
        }
        let [x, _, z] = frame.direction([0.0, 0.0, 1.0]);
        // Up × the axle: the way it rolls, laid flat.
        let (mut along, mut across) = (z, -x);
        let level = libm::sqrtf(along * along + across * across);
        if level <= f32::EPSILON {
            continue;
        }
        (along, across) = (along / level, across / level);
        if along < -1e-3 || (along.abs() <= 1e-3 && across < 0.0) {
            (along, across) = (-along, -across);
        }
        forward += along;
        right += across;
    }
    let length = libm::sqrtf(forward * forward + right * right);
    (length > 0.5).then_some([forward / length, right / length])
}

/// How hard `command` works an actuator of `kind` turning at most `drive`'s top rate, in
/// thousandths: a stride's length (a leg's), a rate against the top rate, a servo's angle away
/// from centre against a quarter turn; nothing idle or at rest.
#[must_use]
pub fn activity(kind: Actuator, drive: Drive, command: Command) -> u32 {
    let full = 1_000;
    match command {
        // Unresolved tracking is idle (resolved, it is an angle).
        Command::Idle | Command::Track => 0,
        Command::Stride(stride) if kind == Actuator::Locomotion(Locomotion::Leg) => {
            (u32::from(stride.unsigned_abs()) * 10).min(full)
        }
        Command::Stride(_) => 0,
        // Milliradians a second against the top rate's tenths of a radian a second.
        Command::Rate(rate) => {
            (u32::from(rate.unsigned_abs()) * 10 / u32::from(drive.rate.max(1))).min(full)
        }
        Command::Angle(angle) => {
            (u32::from(angle.unsigned_abs()) * full / u32::from(Orientation::QUARTER)).min(full)
        }
    }
}

/// The electricity (milli-units) a part rated to draw `draw` a second ([`Drive::draw`]) uses in
/// one tick working at `activity` thousandths while carrying `load_kg` (locomotion) or its rated
/// load (`None`: joints). Rounded up, so any work costs something; nothing at no activity.
#[must_use]
pub fn work(draw: u16, activity: u32, load_kg: Option<u32>) -> u32 {
    let load = u64::from(load_kg.unwrap_or(RATED_LOAD_KG));
    let numerator = u64::from(draw) * u64::from(MILLI) * u64::from(activity) * load;
    let denominator = u64::from(TICK_HZ) * 1_000 * u64::from(RATED_LOAD_KG);
    u32::try_from(numerator.div_ceil(denominator)).unwrap_or(u32::MAX)
}

/// What `actuator` draws (milli-units) for one tick of `command` on a robot of `load_kg`
/// ([`activity`], [`work`]): locomotion scales with the load, joints do not.
#[must_use]
pub fn draw(actuator: &ActuatorPlan, command: Command, load_kg: u32) -> u32 {
    let load = matches!(actuator.kind, Actuator::Locomotion(_)).then_some(load_kg);
    work(
        actuator.drive.draw,
        activity(actuator.kind, actuator.drive, command),
        load,
    )
}

/// Each part's frame, in part-ID order.
fn frames(build: &Assembly) -> Vec<(PartId, Frame)> {
    let parts = build.parts();
    let mut frames: Vec<Option<Frame>> = vec![None; parts.len()];
    let index = |id: PartId| parts.iter().position(|part| part.id == id);
    fn resolve(
        at: usize,
        build: &Assembly,
        frames: &mut [Option<Frame>],
        index: &dyn Fn(PartId) -> Option<usize>,
    ) -> Frame {
        if let Some(frame) = frames[at] {
            return frame;
        }
        let parts = build.parts();
        let part = &parts[at];
        let frame = match part.mount {
            None => {
                // Upright, the root's +Z is up and its +Y the robot's left; it is turned in that
                // frame by its orientation (shooter#73) and centred on the origin.
                let rotation = M3([[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]])
                    .then(turn(build.root_turn()));
                let centre = scale(size(cells_of(part)), 0.5);
                Frame {
                    rotation,
                    origin: scale(rotation.apply(centre), -1.0),
                }
            }
            Some(mount) => {
                let parent_at = index(mount.parent).expect("validated parents exist");
                let parent = resolve(parent_at, build, frames, index);
                mounted(
                    parent,
                    &parts[parent_at],
                    mount.socket,
                    mount.orientation,
                    cells_of(part),
                    part_type(part).seat[0],
                )
                .expect("validated sockets exist")
            }
        };
        frames[at] = Some(frame);
        frame
    }
    (0..parts.len())
        .map(|at| (parts[at].id, resolve(at, build, &mut frames, &index)))
        .collect()
}

/// Where a part is in its robot's frame: its cuboid's centre, orientation and half extents
/// (units).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub part: PartId,
    pub centre: [f32; 3],
    pub orientation: [f32; 4],
    pub half_extents: [f32; 3],
}

/// The frame of a part of `cells` mounted on `socket` of `parent` (whose frame is `at`), turned
/// `orientation`, if `parent` has that socket: turned about the centre of its first cell (along
/// y its seat's first, shooter#247; the
/// cube standing on the socket cell), then lifted along the face's normal until its lowest
/// corner rests on the face (shooter#124). A part turned only about the normal stands on the
/// face as before; a pitched or rolled one stays seated on the face instead of sinking into its
/// parent, and at quarter turns its first cell still covers the socket cell.
fn mounted(
    at: Frame,
    parent: &Part,
    socket: SocketId,
    orientation: Orientation,
    cells: [u8; 3],
    seat: u8,
) -> Option<Frame> {
    let site = part_type(parent).site(socket)?;
    let socket = socket_frame(site.face, site.u, site.v, cells_of(parent));
    let turned = turn(orientation);
    // The centre of the cell that stands on the socket: its first, or along y its seat's first.
    let pivot = [CELL / 2.0, CELL * (f32::from(seat) + 0.5), CELL / 2.0];
    let lowest = corners(size(cells))
        .into_iter()
        .map(|corner| turned.apply(sub(corner, pivot))[2])
        .fold(f32::INFINITY, f32::min);
    let rotation = socket.rotation.then(turned);
    Some(at.then(Frame {
        rotation,
        origin: add(
            sub(socket.origin, rotation.apply(pivot)),
            scale(socket.direction([0.0, 0.0, 1.0]), -lowest),
        ),
    }))
}

/// The eight corners of a cuboid of `size` from the origin.
const fn corners([x, y, z]: V3) -> [V3; 8] {
    [
        [0.0, 0.0, 0.0],
        [x, 0.0, 0.0],
        [0.0, y, 0.0],
        [x, y, 0.0],
        [0.0, 0.0, z],
        [x, 0.0, z],
        [0.0, y, z],
        [x, y, z],
    ]
}

/// `part`'s placement in the frame `frame`.
fn placed(part: &Part, frame: Frame) -> Placement {
    let half = scale(size(cells_of(part)), 0.5);
    Placement {
        part: part.id,
        centre: frame.point(half),
        orientation: frame.rotation.quaternion(),
        half_extents: half,
    }
}

/// Every part of `build` placed in its robot's frame, in part-ID order.
#[must_use]
pub fn placements(build: &Assembly) -> Vec<Placement> {
    frames(build)
        .into_iter()
        .zip(build.parts())
        .map(|((_, frame), part)| placed(part, frame))
        .collect()
}

/// `vector` turned by the quaternion `[x, y, z, w]`.
fn turned_by([x, y, z, w]: [f32; 4], vector: [f32; 3]) -> [f32; 3] {
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let twice = cross([x, y, z], vector).map(|v| 2.0 * v);
    let again = cross([x, y, z], twice);
    [0, 1, 2].map(|k| vector[k] + w * twice[k] + again[k])
}

/// Whether `gun` points ahead while the joints under it rest.
fn rests_ahead(build: &Assembly, gun: Instance) -> bool {
    let at = build.parts().iter().position(|part| part.id == gun.part);
    at.is_some_and(|at| {
        let mut barrel = [0.0; 3];
        barrel[gun.weapon.barrel()] = 1.0;
        turned_by(placements(build)[at].orientation, barrel)[0] > 0.9
    })
}

/// Where `part` (its kind, mod and mount, whatever its ID) would be placed in `build`'s frame
/// if it were mounted as its mount says, valid or not: the same placement [`placements`] gives
/// it once a build holds it (the builder's preview of a placement the rules refuse,
/// shooter#124). `None` if the part is the root, its parent is not in `build`, the parent has no
/// such socket or the part type is not in the catalog.
#[must_use]
pub fn placement_of(build: &Assembly, part: &Part) -> Option<Placement> {
    let mount = part.mount?;
    BETA.part_type(part.kind)?;
    let (_, at) = frames(build)
        .into_iter()
        .find(|(id, _)| *id == mount.parent)?;
    let parent = build.part(mount.parent)?;
    let frame = mounted(
        at,
        parent,
        mount.socket,
        mount.orientation,
        cells_of(part),
        part_type(part).seat[0],
    )?;
    Some(placed(part, frame))
}

/// Where a socket is in its robot's frame (units): the centre of its cell on its part's face and
/// the face's outward normal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SocketSpot {
    pub part: PartId,
    pub socket: SocketId,
    pub centre: [f32; 3],
    pub normal: [f32; 3],
}

/// Every socket of every part of `build` in its robot's frame (part-ID order, then socket
/// order), except those on a mounted part's own mount face, which rests on its parent (the
/// builder's targets, shooter#57). Whether a socket is free for a part is
/// [`crate::robot::Catalog::validate`]'s to say.
#[must_use]
pub fn sockets(build: &Assembly) -> Vec<SocketSpot> {
    let mut spots = Vec::new();
    for ((id, frame), part) in frames(build).into_iter().zip(build.parts()) {
        let kind = part_type(part);
        let cells = cells_of(part);
        for socket in 0..kind.socket_count() {
            let socket = SocketId(u8::try_from(socket).unwrap_or(u8::MAX));
            let Some(site) = kind.site(socket) else {
                continue;
            };
            if site.face == Face::NegZ && part.mount.is_some() {
                continue;
            }
            let at = frame.then(socket_frame(site.face, site.u, site.v, cells));
            spots.push(SocketSpot {
                part: id,
                socket,
                centre: at.origin,
                normal: at.direction([0.0, 0.0, 1.0]),
            });
        }
    }
    spots
}

// ---------------------------------------------------------------------------------------------
// Layout: the bodies, hinges and actuators of a build.

/// What an actuator is.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Actuator {
    Joint(Joint),
    Locomotion(Locomotion),
}

/// One motorised part: its kind, its drive, the hinges it turns and, for a leg, where its hip
/// is in the robot's frame (for the gait presets).
#[derive(Clone, Debug, PartialEq)]
pub struct ActuatorPlan {
    pub part: PartId,
    pub kind: Actuator,
    pub drive: Drive,
    /// Indices into [`Layout::hinges`]: a leg's hip then knee, a track's road wheels.
    pub hinges: Vec<usize>,
    pub hip: [f32; 3],
}

/// Which body of a build a body is, whatever else the build has lost: the root's rigid group,
/// a joint's rigid group (what its top face carries), or a locomotion part's `n`th body (a
/// wheel; a track's road wheels; a leg's thigh, then shin and foot).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum BodyKey {
    Rigid(Option<PartId>),
    Moving(PartId, u8),
}

/// One body of a robot: what it is, its children (robot frame) and its friction.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyPlan {
    pub key: BodyKey,
    pub children: Vec<Child>,
    pub friction: f32,
}

/// One hinge between two of a robot's bodies (indices into [`Layout::bodies`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HingePlan {
    pub a: usize,
    pub b: usize,
    pub anchor: [f32; 3],
    pub axis: [f32; 3],
    pub limits: Option<[f32; 2]>,
}

/// A steering motor ([`Layout::steering_joints`]): its actuator and hinge, and whether the
/// wheels it turns are behind the line it steers about (rear steering).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steering<'a> {
    pub actuator: &'a ActuatorPlan,
    pub hinge: &'a HingePlan,
    pub rear: bool,
}

/// Which body and child carry a piece of a part: a part's box, a wheel, a road wheel, a thigh,
/// a shin or a foot.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Segment {
    pub part: PartId,
    pub body: usize,
    pub child: usize,
}

/// A build as bodies, hinges and actuators, authored in the robot's frame. Body 0 holds the root.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub bodies: Vec<BodyPlan>,
    pub hinges: Vec<HingePlan>,
    pub actuators: Vec<ActuatorPlan>,
    /// Every piece of every part, in part-ID order.
    pub segments: Vec<Segment>,
    /// The guns among its parts (not the blade or the grapple module), in part-ID order: what
    /// a fire binding may name (shooter#127).
    pub guns: Vec<PartId>,
    /// Connected joints carrying a gun, which follow the view in the preset even from the hip.
    pub(crate) aim_joints: Vec<PartId>,
    /// The joints of its aim arms, with or without a gun on them: without power these brake.
    arm_joints: Vec<PartId>,
}

/// The quaternion that turns a capsule's local Y onto a part's local Z.
fn capsule_along_z(frame: Frame) -> [f32; 4] {
    frame
        .rotation
        .then(about_x(Orientation::QUARTER))
        .quaternion()
}

impl Layout {
    /// The layout of a validated `build`.
    #[must_use]
    pub fn of(build: &Assembly) -> Self {
        Self::connected(build, 0)
    }

    /// The layout of what is left of a validated `build` once the parts in `lost` (bit `i`:
    /// the part at index `i` in part-ID order, [`crate::damage`]; a lost part's subtree is
    /// lost too) have come off: they no longer weigh, touch or drive anything. Every part keeps
    /// its place in the robot's frame.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn connected(build: &Assembly, lost: u32) -> Self {
        let all = build.parts();
        let kept: Vec<Part> = all
            .iter()
            .enumerate()
            .filter(|(index, _)| *index >= 32 || lost & (1 << index) == 0)
            .map(|(_, part)| *part)
            .collect();
        let parts = kept.as_slice();
        let frames = frames(build);
        let frame_of = |id: PartId| {
            frames
                .iter()
                .find(|(part, _)| *part == id)
                .map(|(_, frame)| *frame)
                .expect("every part has a frame")
        };
        let is_joint = |id: PartId| {
            build
                .part(id)
                .is_some_and(|part| matches!(part_type(part).kind, Kind::Joint(_)))
        };
        // The rigid group of a part: the root's, or the joint whose top face it is on.
        let group = |part: &Part| {
            let mut at = part;
            while let Some(mount) = at.mount {
                if is_joint(mount.parent) {
                    return Some(mount.parent);
                }
                at = build.part(mount.parent).expect("validated parents exist");
            }
            None
        };
        let mut groups: Vec<Option<PartId>> = vec![None];
        for part in parts {
            if let Some(joint) = group(part)
                && !groups.contains(&Some(joint))
            {
                groups.push(Some(joint));
            }
        }
        groups[1..].sort();
        let mut layout = Self {
            bodies: groups
                .iter()
                .map(|key| BodyPlan {
                    key: BodyKey::Rigid(*key),
                    children: Vec::new(),
                    friction: FRICTION,
                })
                .collect(),
            hinges: Vec::new(),
            actuators: Vec::new(),
            segments: Vec::new(),
            guns: Vec::new(),
            aim_joints: Vec::new(),
            arm_joints: parts
                .iter()
                .filter_map(|part| crate::aim::AimArm::at(build, part.id))
                .flat_map(crate::aim::AimArm::joints)
                .collect(),
        };
        let body_of = |part: &Part| {
            groups
                .iter()
                .position(|key| *key == group(part))
                .expect("every rigid part's group is a body")
        };
        for part in parts {
            let kind = part_type(part);
            let frame = frame_of(part.id);
            let [x, y, z] = size(cells_of(part));
            let mass = mass_of(part);
            let mut moving = 0u8;
            let mut new_body = |layout: &mut Self, children: Vec<Child>, friction: f32| {
                layout.bodies.push(BodyPlan {
                    key: BodyKey::Moving(part.id, moving),
                    children,
                    friction,
                });
                moving += 1;
                layout.bodies.len() - 1
            };
            match kind.kind {
                Kind::Locomotion(locomotion) => {
                    let parent = body_of(part);
                    let axis_x = frame.direction([1.0, 0.0, 0.0]);
                    let axis_z = frame.direction([0.0, 0.0, 1.0]);
                    let mut hinges = Vec::new();
                    let mut hip = [0.0; 3];
                    let mut joint = |layout: &mut Self,
                                     a: usize,
                                     b: usize,
                                     anchor: V3,
                                     axis: V3,
                                     limits: Option<[f32; 2]>| {
                        layout.hinges.push(HingePlan {
                            a,
                            b,
                            anchor,
                            axis,
                            limits,
                        });
                        hinges.push(layout.hinges.len() - 1);
                    };
                    match locomotion {
                        Locomotion::Wheel => {
                            let centre = frame.point([x / 2.0, y / 2.0, z / 2.0]);
                            let wheel = Child {
                                shape: Shape::Sphere(x.min(y) / 2.0 - WHEEL_INSET),
                                position: centre,
                                orientation: frame.rotation.quaternion(),
                                mass,
                            };
                            let body = new_body(&mut layout, vec![wheel], TYRE);
                            layout.segments.push(Segment {
                                part: part.id,
                                body,
                                child: 0,
                            });
                            joint(&mut layout, parent, body, centre, axis_z, None);
                        }
                        Locomotion::Track => {
                            // Its road wheels reach a little past its cuboid, so a track
                            // mounted level with its hull's bottom holds the hull off the
                            // ground and drives it (shooter#58's ground clearance).
                            let inset = x.min(z) / 2.0;
                            let radius = inset + TRACK_CLEARANCE;
                            for along in [inset, y - inset] {
                                let centre = frame.point([x / 2.0, along, z / 2.0]);
                                let road = Child {
                                    shape: Shape::Sphere(radius),
                                    position: centre,
                                    orientation: frame.rotation.quaternion(),
                                    mass: mass / 2.0,
                                };
                                let body = new_body(&mut layout, vec![road], GRIP);
                                layout.segments.push(Segment {
                                    part: part.id,
                                    body,
                                    child: 0,
                                });
                                joint(&mut layout, parent, body, centre, axis_z, None);
                            }
                        }
                        Locomotion::Leg => {
                            // A thigh over the upper half and a shin over the lower half
                            // down to a flat foot: the hip on the mount face, the knee half
                            // way.
                            let (cx, cy) = (x / 2.0, y / 2.0);
                            let knee = z / 2.0;
                            let shin_end = z - 2.0 * FOOT[2];
                            let orientation = capsule_along_z(frame);
                            let thigh = Child {
                                shape: Shape::Capsule {
                                    half_segment: knee / 2.0 - LEG_RADIUS,
                                    radius: LEG_RADIUS,
                                },
                                position: frame.point([cx, cy, knee / 2.0]),
                                orientation,
                                mass: mass * 0.4,
                            };
                            let shin = Child {
                                shape: Shape::Capsule {
                                    half_segment: (shin_end - knee) / 2.0 - LEG_RADIUS,
                                    radius: LEG_RADIUS,
                                },
                                position: frame.point([cx, cy, (knee + shin_end) / 2.0]),
                                orientation,
                                mass: mass * 0.4,
                            };
                            let foot = Child {
                                shape: Shape::Box(FOOT),
                                position: frame.point([cx, cy, z - FOOT[2]]),
                                orientation: frame.rotation.quaternion(),
                                mass: mass * 0.2,
                            };
                            let upper = new_body(&mut layout, vec![thigh], FRICTION);
                            let lower = new_body(&mut layout, vec![shin, foot], GRIP);
                            for (body, child) in [(upper, 0), (lower, 0), (lower, 1)] {
                                layout.segments.push(Segment {
                                    part: part.id,
                                    body,
                                    child,
                                });
                            }
                            hip = frame.point([cx, cy, 0.0]);
                            joint(&mut layout, parent, upper, hip, axis_x, Some(HIP_LIMITS));
                            let knee_at = frame.point([cx, cy, knee]);
                            joint(
                                &mut layout,
                                upper,
                                lower,
                                knee_at,
                                axis_x,
                                Some(KNEE_LIMITS),
                            );
                        }
                    }
                    layout.actuators.push(ActuatorPlan {
                        part: part.id,
                        kind: Actuator::Locomotion(locomotion),
                        drive: kind.drive,
                        hinges,
                        hip,
                    });
                }
                _ => {
                    // A joint carrying only locomotion (a wheel on a steering hinge, shooter#170)
                    // has no rigid part on its top face to turn: the joint itself is what turns,
                    // its whole mass the carrier its locomotion hangs from (nothing
                    // added). Half of an 8 kg hinge between a 150 kg chassis and a 20 kg wheel
                    // let the wheel fold under the chassis at the match's gravity; whole, it
                    // holds (the solver's mass ratio).
                    let carries_only_locomotion = groups.contains(&Some(part.id))
                        && !parts.iter().any(|child| {
                            group(child) == Some(part.id)
                                && !matches!(part_type(child).kind, Kind::Locomotion(_))
                        });
                    let body = if carries_only_locomotion {
                        groups
                            .iter()
                            .position(|key| *key == Some(part.id))
                            .expect("a carrying joint's group is a body")
                    } else {
                        body_of(part)
                    };
                    // Its collider then is its output flange, the outer eighth of its cuboid, so
                    // turning it never swings its housing's corners into its neighbours (the
                    // rest of it sits against its parent).
                    let (half, centre) = if carries_only_locomotion {
                        let flange = z / 16.0;
                        ([x / 2.0, y / 2.0, flange], [x / 2.0, y / 2.0, z - flange])
                    } else {
                        ([x / 2.0, y / 2.0, z / 2.0], [x / 2.0, y / 2.0, z / 2.0])
                    };
                    layout.bodies[body].children.push(Child {
                        shape: Shape::Box(half),
                        position: frame.point(centre),
                        orientation: frame.rotation.quaternion(),
                        mass,
                    });
                    layout.segments.push(Segment {
                        part: part.id,
                        body,
                        child: layout.bodies[body].children.len() - 1,
                    });
                }
            }
        }
        // Joints that carry something turn it: one hinge from the joint's body to the body on
        // its top face, at that face's centre.
        for part in parts {
            let Kind::Joint(joint) = part_type(part).kind else {
                continue;
            };
            let Some(moving) = groups.iter().position(|key| *key == Some(part.id)) else {
                continue;
            };
            let frame = frame_of(part.id);
            let [x, y, z] = size(cells_of(part));
            let (axis, limits) = match joint {
                Joint::Hinge => (frame.direction([1.0, 0.0, 0.0]), Some(HINGE_LIMITS)),
                Joint::Rotor => (frame.direction([0.0, 0.0, 1.0]), None),
            };
            layout.hinges.push(HingePlan {
                a: body_of(part),
                b: moving,
                anchor: frame.point([x / 2.0, y / 2.0, z]),
                axis,
                limits,
            });
            layout.actuators.push(ActuatorPlan {
                part: part.id,
                kind: Actuator::Joint(joint),
                drive: part_type(part).drive,
                hinges: vec![layout.hinges.len() - 1],
                hip: [0.0; 3],
            });
        }
        layout.actuators.sort_by_key(|actuator| actuator.part);
        layout.segments.sort_by_key(|segment| segment.part);
        // The guns a fire binding may name (shooter#127, [`crate::bindings::Output::Fire`]).
        layout.guns = parts
            .iter()
            .filter(|part| matches!(part_type(part).kind, Kind::Weapon(weapon) if weapon.gun()))
            .map(|part| part.id)
            .collect();
        layout.aim_joints = layout
            .actuators
            .iter()
            .filter(|actuator| matches!(actuator.kind, Actuator::Joint(_)))
            .map(|actuator| actuator.part)
            .filter(|&joint| {
                layout
                    .guns
                    .iter()
                    .any(|&gun| crate::aim::carries(build, joint, gun))
            })
            .collect();
        layout
    }

    /// The wheel axles (hinges) a joint's output carries, as far down its subtree as they go.
    fn axles_under(&self, joint: &HingePlan) -> impl Iterator<Item = &HingePlan> {
        self.actuators
            .iter()
            .filter(|actuator| actuator.kind == Actuator::Locomotion(Locomotion::Wheel))
            .filter_map(|wheel| self.hinges.get(*wheel.hinges.first()?))
            .filter(move |axle| {
                let mut body = axle.a;
                loop {
                    if body == joint.b {
                        return true;
                    }
                    match self.hinges.iter().find(|hinge| hinge.b == body) {
                        Some(parent) if body != 0 => body = parent.a,
                        _ => return false,
                    }
                }
            })
    }

    /// The steering motors (shooter#170), in part-ID order: joints turning about the robot's
    /// vertical that carry a wheel with a level axle, so turning them changes which way the
    /// wheel rolls rather than its speed or a weapon's aim. Each with whether its wheels are
    /// behind the line it steers about (rear steering: they turn the robot the other way), that
    /// line being the robot's other wheels' and tracks' axles (their mean, front to back), or
    /// every steered wheel's when it has no other.
    #[must_use]
    pub fn steering_joints(&self) -> Vec<Steering<'_>> {
        let steering: Vec<(&ActuatorPlan, &HingePlan, f32)> = self
            .actuators
            .iter()
            .filter(|actuator| matches!(actuator.kind, Actuator::Joint(_)))
            .filter_map(|actuator| {
                let joint = self.hinges.get(*actuator.hinges.first()?)?;
                if joint.axis[1].abs() < 0.9 {
                    return None;
                }
                let along: Vec<f32> = self
                    .axles_under(joint)
                    .filter(|axle| axle.axis[1].abs() <= 0.1)
                    .map(|axle| axle.anchor[0])
                    .collect();
                #[allow(clippy::cast_precision_loss)]
                let mean = along.iter().sum::<f32>() / along.len().max(1) as f32;
                (!along.is_empty()).then_some((actuator, joint, mean))
            })
            .collect();
        let steered: Vec<&HingePlan> = steering
            .iter()
            .flat_map(|(_, joint, _)| self.axles_under(joint))
            .collect();
        let fixed: Vec<f32> = self
            .actuators
            .iter()
            .filter(|actuator| {
                matches!(
                    actuator.kind,
                    Actuator::Locomotion(Locomotion::Wheel | Locomotion::Track)
                )
            })
            .flat_map(|actuator| actuator.hinges.iter())
            .filter_map(|&at| self.hinges.get(at))
            .filter(|axle| !steered.iter().any(|steered| std::ptr::eq(*steered, *axle)))
            .map(|axle| axle.anchor[0])
            .collect();
        let line: Vec<f32> = if fixed.is_empty() {
            steering.iter().map(|(_, _, along)| *along).collect()
        } else {
            fixed
        };
        #[allow(clippy::cast_precision_loss)]
        let line = line.iter().sum::<f32>() / line.len().max(1) as f32;
        steering
            .into_iter()
            .map(|(actuator, hinge, along)| Steering {
                actuator,
                hinge,
                rear: along < line,
            })
            .collect()
    }

    /// The legs' gait preset the build suggests: two legs walk as a biped, four as a quadruped,
    /// any other count has none.
    #[must_use]
    pub fn suggested_gait(&self) -> Option<Gait> {
        match self.legs().count() {
            2 => Some(Gait::Biped),
            4 => Some(Gait::Quadruped),
            _ => None,
        }
    }

    /// Its legs' actuators, in layout order.
    pub(crate) fn legs(&self) -> impl Iterator<Item = &ActuatorPlan> {
        self.actuators
            .iter()
            .filter(|actuator| actuator.kind == Actuator::Locomotion(Locomotion::Leg))
    }

    /// Blend the compact chassis clearance with the spread of the load. Use rest
    /// positions so turning, aiming and striding never wedge a robot. Keeping the
    /// original mass in the denominator means shedding parts can only shrink it.
    fn movement_radius(&self, build: &Assembly) -> i32 {
        let mass: f32 = build.parts().iter().map(mass_of).sum();
        let moment: f32 = self
            .bodies
            .iter()
            .flat_map(|body| &body.children)
            .map(|child| {
                let [x, _, z] = child.position;
                child.mass * (x * x + z * z)
            })
            .sum();
        // Each 2 cm of spread beyond 18 cm costs 1 cm of clearance per side.
        let spread = (moment / mass).sqrt();
        crate::player::PLAYER_HALF_EXTENTS.x
            + ((spread - 18.0) * 0.5).clamp(0.0, 10.0).round() as i32
    }

    /// The lowest point of any child in the robot's frame (its Y).
    fn lowest(&self) -> f32 {
        self.bodies
            .iter()
            .flat_map(|body| &body.children)
            .map(|child| {
                let rotation = rotation_of(child.orientation);
                let reach = match child.shape {
                    Shape::Box(half) => (0..3)
                        .map(|axis| rotation.0[axis][1].abs() * half[axis])
                        .sum(),
                    Shape::Sphere(radius) => radius,
                    Shape::Capsule {
                        half_segment,
                        radius,
                    } => rotation.0[1][1].abs() * half_segment + radius,
                };
                child.position[1] - reach
            })
            .fold(f32::INFINITY, f32::min)
    }
}

/// Traction control (shooter#170, Atlas D2.i170.1): a wheel's motor turns at most this much
/// (radians a second) faster or slower than its hub's speed over the ground would roll it, so it
/// ramps to its commanded rate as fast as its tyre grips instead of spinning up at once. It adds
/// no force: the motor's torque, the robot's mass and its power still bound everything.
pub const TRACTION_SLIP: f32 = 2.0;

/// The rate (radians a second) wheel hinge `hinge` of `robot` would turn at to roll without
/// slipping at its hub's speed: the hub's velocity along the way the wheel rolls (its axle across
/// the world's up) over its radius. `None` for an axle near upright or a hub not a sphere.
fn ground_rate(world: &Articulated, robot: &Robot, hinge: usize) -> Option<f32> {
    let plan = robot.layout.hinges.get(hinge)?;
    let Shape::Sphere(radius) = robot.layout.bodies.get(plan.b)?.children.first()?.shape else {
        return None;
    };
    let parent = world.motion(robot.body(plan.a))?;
    let origin =
        crate::physics::articulated::origin_of(&robot.layout.bodies.get(plan.a)?.children, &parent)
            .ok()?;
    let axle = rotation_of(origin.orientation).apply(plan.axis);
    // The axle across the world's up.
    let roll = [-axle[2], axle[0]];
    let length = (roll[0] * roll[0] + roll[1] * roll[1]).sqrt();
    if length < 0.5 || radius <= 0.0 {
        return None;
    }
    let hub = world.motion(robot.body(plan.b))?.velocity;
    Some((hub[0] * roll[0] + hub[2] * roll[1]) / (length * radius))
}

/// The rotation of a unit quaternion.
fn rotation_of([x, y, z, w]: [f32; 4]) -> M3 {
    M3([
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y + z * w),
            2.0 * (x * z - y * w),
        ],
        [
            2.0 * (x * y - z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z + x * w),
        ],
        [
            2.0 * (x * z + y * w),
            2.0 * (y * z - x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ])
}

// ---------------------------------------------------------------------------------------------
// Controls and gaits.

/// The legs' gait preset.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Gait {
    /// Legs alternate in pairs, half a cycle apart, each stepping quickly (a sixth of the
    /// cycle) so both feet are down most of the time.
    Biped,
    /// A crawl: one leg steps at a time (left hind, left fore, right hind, right fore), three
    /// on the ground.
    Quadruped,
}

impl Gait {
    const fn cycle(self) -> Cycle {
        match self {
            Self::Biped => Cycle {
                period: 36,
                swing: 6,
                stride: 0.2,
                lift: 0.6,
            },
            Self::Quadruped => Cycle {
                period: 48,
                swing: 12,
                stride: 0.35,
                lift: 0.8,
            },
        }
    }
}

/// A gait's cycle: its ticks, the ticks of it a leg spends in the air, the hip's swing either
/// way at a full stride and the knee's bend at the top of a step (radians).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cycle {
    period: u32,
    swing: u32,
    stride: f32,
    lift: f32,
}

/// Which gait the legs use: the build's suggestion, an override, or none (every leg steps at
/// once).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum GaitChoice {
    #[default]
    Suggested,
    Preset(Gait),
    Unison,
}

/// What one actuator is told this tick.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum Command {
    /// Motor off; the joint turns freely within its limits. Draws nothing.
    #[default]
    Idle,
    /// Turn at this many milliradians a second (at most the part's top rate).
    Rate(i16),
    /// Turn to this binary angle (65 536 a turn, within half a turn either way) and hold it.
    /// A leg holds its hip there and its knee straight.
    Angle(i16),
    /// A leg's stride through its gait, in percent of the full stride (negative walks back);
    /// zero stands. Other actuators treat it as idle.
    Stride(i8),
    /// A joint aims the gun it carries at its person's camera target (shooter#132,
    /// [`crate::bindings::Output::Track`]). The match resolves it into an [`Command::Angle`]
    /// within the joint's limits before the step ([`crate::aim::track`]); unresolved, every
    /// actuator treats it as idle.
    Track,
}

/// Part IDs a robot's controls address: every `u8`.
pub const PART_IDS: usize = 256;

/// A robot's commands for one tick: one per part ID (non-actuators ignore theirs), the legs'
/// gait, and whether its legs step in place.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Controls {
    pub commands: [Command; PART_IDS],
    pub gait: GaitChoice,
    /// The legs step in place (shooter#54): each leg's stride keeps its gait's timing and lifts
    /// its foot as far, but its hip does not sweep, so a robot the legged assist carries sideways
    /// steps on the spot instead of striding along its own forward axis. The match sets it
    /// ([`Self::stepping`]); it is not a person's command and travels on no wire.
    pub in_place: bool,
    /// How far the movement drive leans the chassis with the aim (shooter#244: binary angle,
    /// 65 536 a turn, positive nose up, within [`MAX_LEAN`]): each leg's hip turns the other way
    /// as far, so the legs stay under the robot. The match sets it from the aim's pitch; it
    /// travels on no wire.
    pub lean: i16,
}

/// How far the movement drive leans a legged robot's chassis back or forward with the aim's
/// pitch (shooter#244, the owner's 20°): its fixed guns point that much up or down.
pub const MAX_LEAN: i16 = 3_641;

impl Default for Controls {
    fn default() -> Self {
        Self::IDLE
    }
}

impl Controls {
    pub const IDLE: Self = Self {
        commands: [Command::Idle; PART_IDS],
        gait: GaitChoice::Suggested,
        in_place: false,
        lean: 0,
    };

    /// These controls with every leg of `layout` stepping in place at a full step
    /// ([`Self::in_place`]): what a legged robot's legs do while the legged assist moves it
    /// sideways. Its other actuators keep their commands.
    #[must_use]
    pub fn stepping(mut self, layout: &Layout) -> Self {
        for leg in layout.legs() {
            self = self.with(leg.part, Command::Stride(100));
        }
        Self {
            in_place: true,
            ..self
        }
    }

    /// These controls with `part` told `command`.
    #[must_use]
    pub fn with(mut self, part: PartId, command: Command) -> Self {
        if let Some(slot) = self.commands.get_mut(usize::from(part.0)) {
            *slot = command;
        }
        self
    }

    /// The fixtures' fixed walking mapping (the presets bind the same, [`crate::bindings`]):
    /// every leg strides `forward` percent, plus `turn` on the robot's left side and minus it on
    /// its right (positive turns right).
    #[must_use]
    pub fn walk(mut self, layout: &Layout, forward: i8, turn: i8) -> Self {
        for leg in layout.legs() {
            let side = if leg.hip[2] < 0.0 {
                turn
            } else {
                turn.saturating_neg()
            };
            self = self.with(
                leg.part,
                Command::Stride(forward.saturating_add(side).clamp(-100, 100)),
            );
        }
        self
    }
}

/// A binary angle in radians.
fn radians(angle: i16) -> f32 {
    f32::from(angle) * (PI / 32_768.0)
}

/// A leg's hip and knee targets at `tick` of a gait `cycle` for a stride of `stride` percent: the foot sweeps back on the ground, then lifts and swings forward. In place
/// ([`Controls::in_place`]) the hip stays at rest and only the knee lifts the foot, on the same
/// timing and as high.
#[allow(clippy::cast_precision_loss)]
fn leg_targets(stride: i8, tick: u32, cycle: Cycle, in_place: bool, carried: bool) -> (f32, f32) {
    let Cycle {
        period,
        swing,
        stride: full,
        lift,
    } = cycle;
    if stride == 0 {
        return (0.0, 0.0);
    }
    let amplitude = if in_place {
        0.0
    } else {
        full * f32::from(stride) / 100.0
    };
    let stance = period - swing;
    let phase = tick % period;
    if phase < stance {
        let t = phase as f32 / stance as f32;
        (amplitude * (2.0 * t - 1.0), 0.0)
    } else {
        let t = (phase - stance) as f32 / swing as f32;
        if !carried {
            return (
                amplitude * (1.0 - 2.0 * t),
                lift * (1.0 - (2.0 * t - 1.0).abs()),
            );
        }
        (
            amplitude * (1.0 - 2.0 * t * t * (3.0 - 2.0 * t)),
            lift * 4.0 * t * (1.0 - t),
        )
    }
}

/// Each leg's phase offset in ticks (in the layout's leg order) for `gait`.
fn offsets(layout: &Layout, gait: Option<Gait>, period: u32) -> Vec<u32> {
    let legs: Vec<_> = layout.legs().collect();
    let Some(gait) = gait else {
        return vec![0; legs.len()];
    };

    match gait {
        Gait::Biped => (0..legs.len())
            .map(|index| if index % 2 == 0 { 0 } else { period / 2 })
            .collect(),
        Gait::Quadruped if legs.len() == 4 => {
            // Fore legs are the two furthest forward (+X); left is −Z. Crawl order: left hind,
            // left fore, right hind, right fore.
            let mut by_x: Vec<usize> = (0..4).collect();
            by_x.sort_by(|&a, &b| legs[b].hip[0].total_cmp(&legs[a].hip[0]).then(a.cmp(&b)));
            let fore = [by_x[0], by_x[1]];
            (0..4)
                .map(|index| {
                    let left = legs[index].hip[2] < 0.0;
                    let order = match (fore.contains(&index), left) {
                        (false, true) => 0,
                        (true, true) => 1,
                        (false, false) => 2,
                        (true, false) => 3,
                    };
                    order * period / 4
                })
                .collect()
        }
        Gait::Quadruped => {
            let count = u32::try_from(legs.len()).unwrap_or(1).max(1);
            (0..count).map(|index| index * period / count).collect()
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Robots in the world.

/// An actuator after the last tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ActuatorState {
    pub part: PartId,
    /// Whether it was commanded and its energy granted.
    pub powered: bool,
    /// Its first joint: angle (radians), rate (radians a second) and motor torque (N·m).
    pub angle: f32,
    pub rate: f32,
    pub torque: f32,
    /// Whether any of its motors gave its most torque.
    pub saturated: bool,
    /// Saturated yet far from its command.
    pub stalled: bool,
}

/// One robot: its slot, its build and the parts it has lost, its layout, its body ids, its
/// energy and its gait clock.
#[derive(Clone, Debug)]
pub struct Robot {
    /// Its stable identity: a match's fighter slot. Its bodies' ids follow from it.
    pub slot: u8,
    pub build: Assembly,
    /// The parts that came off ([`Layout::connected`]).
    pub lost: u32,
    pub layout: Layout,
    pub pool: Pool,
    /// Electricity, milli-units ([`crate::energy`]).
    pub charge: u32,
    /// Fuel, milli-units.
    pub fuel: u32,
    /// Ticks since it spawned: the gait's clock.
    pub clock: u32,
    /// The first body id.
    base: u64,
    supported: bool,
    pub(crate) reach: f32,
    pub(crate) movement_radius: i32,
    hinges: Vec<HingeId>,
    /// Each actuator's state after the last tick, in [`Layout::actuators`] order.
    pub actuators: Vec<ActuatorState>,
    /// What each actuator was told last tick (for stall detection).
    commanded: Vec<MotorDrive>,
}

impl Robot {
    /// The physics id of its body `index`.
    #[must_use]
    pub const fn body(&self, index: usize) -> BodyId {
        BodyId(self.base + index as u64)
    }
}

/// A robot's exact state.
#[derive(Clone, Debug, PartialEq)]
pub struct RobotState {
    pub slot: u8,
    pub build: Assembly,
    pub lost: u32,
    pub charge: u32,
    pub fuel: u32,
    pub clock: u32,
    /// Every body's motion, in [`Layout::bodies`] order (of [`Layout::connected`]).
    pub bodies: Vec<Motion>,
}

impl RobotState {
    pub(crate) fn at_spawn(
        slot: u8,
        build: Assembly,
        feet: [f32; 3],
        orientation: [f32; 4],
    ) -> Result<Self, PhysicsError> {
        let layout = Layout::of(&build);
        let origin = Pose {
            position: [feet[0], feet[1] - layout.lowest() + SPAWN_GAP, feet[2]],
            orientation,
        };
        let bodies = layout
            .bodies
            .iter()
            .map(|body| crate::physics::articulated::motion_at(&body.children, origin))
            .collect::<Result<Vec<_>, _>>()?;
        let pool = Pool::of(&build);
        Ok(Self {
            slot,
            build,
            lost: 0,
            charge: pool.capacity,
            fuel: pool.fuel,
            clock: 0,
            bodies,
        })
    }

    /// The layout its bodies follow.
    #[must_use]
    pub fn layout(&self) -> Layout {
        Layout::connected(&self.build, self.lost)
    }

    /// Where each connected part is: the pose of the authored (robot) frame of the body that
    /// carries it (a leg's thigh, for a track the body its road wheels hang on), in part-ID order. With
    /// [`placements`] that is the part's cuboid in the world: what strikes meet and what a
    /// client draws.
    ///
    /// # Errors
    ///
    /// If its bodies do not match its layout.
    pub fn part_frames(&self) -> Result<Vec<(PartId, Pose)>, PhysicsError> {
        part_frames(&self.layout(), &self.bodies)
    }
}

/// Each part of `layout` with the authored-frame pose of the body its box is on in `bodies`.
fn part_frames(layout: &Layout, bodies: &[Motion]) -> Result<Vec<(PartId, Pose)>, PhysicsError> {
    if bodies.len() != layout.bodies.len() {
        return Err(crate::physics::error(
            "a robot's bodies do not match its build",
        ));
    }
    let origins = layout
        .bodies
        .iter()
        .zip(bodies)
        .map(|(plan, motion)| crate::physics::articulated::origin_of(&plan.children, motion))
        .collect::<Result<Vec<_>, _>>()?;
    let mut frames: Vec<(PartId, Pose)> = Vec::new();
    for segment in &layout.segments {
        if frames.last().is_none_or(|(part, _)| *part != segment.part) {
            // A track's road wheels spin; its box is on the body they hang on.
            let hull = layout
                .actuators
                .iter()
                .find(|plan| {
                    plan.part == segment.part
                        && plan.kind == Actuator::Locomotion(Locomotion::Track)
                })
                .and_then(|plan| Some(layout.hinges.get(*plan.hinges.first()?)?.a));
            frames.push((segment.part, origins[hull.unwrap_or(segment.body)]));
        }
    }
    Ok(frames)
}

/// A large part that came off a robot (Atlas D2.i70.10, shooter#75): for a while a body of its
/// own in the world, collidable and falling, until it retires ([`DEBRIS_LIFETIME_TICKS`],
/// [`DEBRIS_REST_TICKS`], [`MAX_DEBRIS`]). It weighs, touches and drives nothing of its robot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebrisState {
    /// The slot of the robot it came off.
    pub slot: u8,
    pub part: PartId,
    /// The part's box with its mass, authored in its robot's frame as it was when it came off:
    /// the body's authored frame is that robot frame ([`DebrisState::frame`]).
    pub piece: Child,
    /// Ticks since it came off.
    pub age: u16,
    /// Ticks in a row it has lain still.
    pub rest: u16,
    pub motion: Motion,
}

impl DebrisState {
    /// Where the robot frame it was authored in is now: with [`placements`] of its robot's
    /// build, where its part is (what a client draws).
    ///
    /// # Errors
    ///
    /// If its piece has no valid mass properties.
    pub fn frame(&self) -> Result<Pose, PhysicsError> {
        crate::physics::articulated::origin_of(&[self.piece], &self.motion)
    }

    /// Whether it retires after this tick: past its lifetime, still long enough, or fallen out
    /// of the arena.
    #[must_use]
    pub fn retired(&self) -> bool {
        #[allow(clippy::cast_precision_loss)]
        let fallen = self.motion.pose.position[1] < crate::player::KILL_HEIGHT_UNITS as f32;
        self.age >= DEBRIS_LIFETIME_TICKS || self.rest >= DEBRIS_REST_TICKS || fallen
    }
}

/// Everything [`Mechanics::restore`] needs besides the static arena: the robots in slot order
/// and the debris in the order it came off.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub robots: Vec<RobotState>,
    pub debris: Vec<DebrisState>,
}

/// A unit quaternion turning the robot's frame (+X forward) to face `yaw` (the game's binary
/// yaw, [`crate::trig::direction`]), upright: exact from the integer table.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn facing(yaw: u16) -> [f32; 4] {
    let (x, z) = crate::trig::direction(yaw);
    let one = TRIG_ONE as f32;
    let (fx, fz) = (x as f32 / one, z as f32 / one);
    M3([[fx, 0.0, fz], [0.0, 1.0, 0.0], [-fz, 0.0, fx]]).quaternion()
}

/// How far (units) a robot of `build` standing whole at rest reaches below its frame's origin:
/// where its feet are.
#[must_use]
pub fn stance(build: &Assembly) -> f32 {
    -Layout::of(build).lowest()
}

/// A ray's hit on a robot's part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartHit {
    pub robot: usize,
    pub part: PartId,
    pub fraction: f32,
    pub normal: [f32; 3],
}

/// What a robot stood on after the last step ([`Mechanics::footing`]).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Footing {
    /// A connected leg, wheel or track touched ground.
    pub feet: bool,
    /// Any of its bodies did.
    pub any: bool,
}

/// The world pose of one piece of a part (its box, wheel, thigh, shin or foot).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartPose {
    pub segment: Segment,
    pub pose: Pose,
}

/// The robots in the articulated world, in slot order.
///
/// **Lifecycle.** A robot is added ([`Mechanics::spawn_at`]), removed ([`Mechanics::despawn`]),
/// loses parts ([`Mechanics::sever`]) or is put in an exact state ([`Mechanics::place`]) by
/// editing the [`State`] and rebuilding the world from it ([`Mechanics::restore`]): the world
/// after any change is the one a client or a replay restores from the same state, so the host,
/// the prediction and replays continue alike.
#[derive(Debug)]
pub struct Mechanics {
    world: Articulated,
    robots: Vec<Robot>,
    statics: Vec<RigidBody>,
    gravity: [f32; 3],
    /// Whether [`Mechanics::step`] meters the robots' resources itself: pays each commanded
    /// actuator's draw and runs the generators. The match meters them itself ([`crate::session`]):
    /// it pays the motors first in the tick and passes a refused one as idle, and runs the
    /// generators after every request.
    pub metered: bool,
    /// Match movement is swept as upright capsules. The articulated world
    /// animates their parts and simulates detached debris independently.
    characters: Option<Box<crate::physics::World>>,
    /// The match's handling (shooter#238): its wheel and track knobs scale the locomotion motors'
    /// top rates, torque and traction control, and the steering servos' angle, as
    /// [`Mechanics::step`] sets them. [`Handling::AUTHORED`] (the parts as authored) until the
    /// match sets its own ([`Mechanics::set_handling`]).
    handling: Handling,
    /// The physical debris, in the order it came off; motions as of the last step or rebuild.
    debris: Vec<DebrisState>,
    /// What carries the robots over the next step ([`Mechanics::run_machinery`]).
    carriers: Vec<Carrier>,
}

fn spec<'a>(id: BodyId, body: &'a BodyPlan) -> BodySpec<'a> {
    BodySpec {
        id,
        children: &body.children,
        friction: body.friction,
    }
}

impl Mechanics {
    /// An empty world on `statics` (the arena's, [`crate::Arena::statics`]).
    ///
    /// # Errors
    ///
    /// If the physics world refuses a static body.
    pub fn new(statics: &[RigidBody]) -> Result<Self, PhysicsError> {
        Self::with_gravity(statics, crate::physics::articulated::EARTH_GRAVITY)
    }

    /// [`Self::new`] under `gravity` (m/s²): the arena's for the match.
    ///
    /// # Errors
    ///
    /// If the physics world refuses a static body.
    pub fn with_gravity(statics: &[RigidBody], gravity: [f32; 3]) -> Result<Self, PhysicsError> {
        Ok(Self {
            world: Articulated::with_gravity(statics, gravity)?,
            robots: Vec::new(),
            statics: statics.to_vec(),
            gravity,
            metered: true,
            characters: None,
            handling: Handling::AUTHORED,
            debris: Vec::new(),
            carriers: Vec::new(),
        })
    }

    /// The robots, in slot order.
    #[must_use]
    pub fn robots(&self) -> &[Robot] {
        &self.robots
    }

    /// The robot in `slot`.
    #[must_use]
    pub fn robot(&self, slot: u8) -> Option<&Robot> {
        self.robots.iter().find(|robot| robot.slot == slot)
    }

    /// The joint `part` of the robot in `slot` as its bodies stand now: its angle (radians,
    /// from its bodies' poses, so a restored world reads the same) and its limits, if any.
    /// `None` when that robot has no such connected joint.
    #[must_use]
    pub fn joint(&self, slot: u8, part: PartId) -> Option<(f32, Option<[f32; 2]>)> {
        let robot = self.robot(slot)?;
        let actuator = robot.layout.actuators.iter().find(|actuator| {
            actuator.part == part && matches!(actuator.kind, Actuator::Joint(_))
        })?;
        let at = *actuator.hinges.first()?;
        let state = self.world.hinge(*robot.hinges.get(at)?)?;
        Some((state.angle, robot.layout.hinges.get(at)?.limits))
    }

    /// Its robots' motors from now on at `handling`'s wheel and track knobs (shooter#238).
    pub const fn set_handling(&mut self, handling: Handling) {
        self.handling = handling;
    }

    /// The arena's machinery goes a tick on: its lifts stand as `bodies` from here, and the next
    /// step carries the robots with `carriers`.
    ///
    /// # Errors
    ///
    /// If a body is not among the statics.
    pub(crate) fn run_machinery(
        &mut self,
        bodies: &[RigidBody],
        carriers: Vec<Carrier>,
    ) -> Result<(), PhysicsError> {
        for body in bodies {
            let known = self
                .statics
                .iter_mut()
                .rev()
                .find(|known| known.id() == body.id())
                .ok_or_else(|| crate::physics::error("missing lift"))?;
            if known == body {
                continue;
            }
            self.world.move_fixed(body)?;
            if let Some(world) = &mut self.characters {
                world.move_fixed(body)?;
            }
            known.clone_from(body);
        }
        self.carriers = carriers;
        Ok(())
    }

    /// The robot in `slot`, to set its charge before a step.
    pub fn robot_mut(&mut self, slot: u8) -> Option<&mut Robot> {
        self.robots.iter_mut().find(|robot| robot.slot == slot)
    }

    /// The world rebuilt from `state` (the same statics and gravity): every lifecycle change.
    fn rebuild(&mut self, state: &State) -> Result<(), PhysicsError> {
        let mut fresh = Self {
            world: Articulated::with_gravity(&self.statics, self.gravity)?,
            robots: Vec::new(),
            statics: Vec::new(),
            gravity: self.gravity,
            metered: self.metered,
            // Between ticks the movement world only contains the arena. Admission
            // reads its presence to select match joints but never moves a capsule.
            characters: self.characters.take(),
            handling: self.handling,
            debris: Vec::new(),
            carriers: Vec::new(),
        };
        if let Err(error) = fresh.admit_all(state) {
            self.characters = fresh.characters;
            return Err(error);
        }
        fresh.statics = std::mem::take(&mut self.statics);
        *self = fresh;
        Ok(())
    }

    /// The same robots on new `statics` (an arena placeable broke or came back whole,
    /// [`crate::scenery`]): the world rebuilt from its exact state.
    ///
    /// # Errors
    ///
    /// If the physics world refuses a static body or a robot; the world is as it was then.
    pub fn reshape(&mut self, statics: &[RigidBody]) -> Result<(), PhysicsError> {
        let state = self.state();
        let mut fresh = if self.characters.is_some() {
            Self::restore_for_match(statics, self.gravity, &state)?
        } else {
            Self::restore_with(statics, self.gravity, &state)?
        };
        fresh.metered = self.metered;
        fresh.handling = self.handling;
        *self = fresh;
        Ok(())
    }

    fn characters(
        statics: &[RigidBody],
        gravity: [f32; 3],
    ) -> Result<Box<crate::physics::World>, PhysicsError> {
        // The articulated world takes m/s², the capsule controller takes
        // subunits per tick squared.
        let gravity = crate::session::per_tick(gravity.map(|a| a * 100.0 / f32::from(TICK_HZ)));
        let mut world = Box::new(crate::physics::World::new(gravity));
        world.set_step_up(Some(crate::player::STEP_UP));
        for body in statics {
            world.add_body(body.clone())?;
        }
        Ok(world)
    }

    /// Build the complete batch from the serialized root poses each tick.
    /// No hidden character state survives a rollback or a change of loadout.
    fn move_characters(&mut self) -> Result<(), PhysicsError> {
        let Some(world) = &mut self.characters else {
            return Ok(());
        };
        let hz = f32::from(TICK_HZ);
        let half_height = crate::player::PLAYER_HALF_EXTENTS.y;
        let height = crate::session::HALF[1];
        let carriers = std::mem::take(&mut self.carriers);
        let mut carried = Vec::with_capacity(self.robots.len());
        for robot in &self.robots {
            let root = robot.body(0);
            let mut center = self
                .world
                .origin(root)
                .ok_or_else(|| crate::physics::error("missing robot pivot"))?
                .position;
            center[1] += height - robot.reach;
            let own = self
                .world
                .motion(root)
                .ok_or_else(|| crate::physics::error("missing robot motion"))?
                .velocity
                .map(|v| v / hz);
            // A lift or a belt under it takes it along, on top of its own move.
            let feet = [center[0], center[1] - height, center[2]];
            #[allow(clippy::cast_precision_loss)]
            let radius = robot.movement_radius as f32;
            let mut drift = [0.0_f32; 2];
            for carrier in &carriers {
                let (rise, along) = carrier.ride(feet, radius, own[1]);
                center[1] += rise;
                for axis in 0..2 {
                    // Two belts side by side carry whoever straddles them once.
                    if along[axis].abs() > drift[axis].abs() {
                        drift[axis] = along[axis];
                    }
                }
            }
            carried.push((own, drift));
            world.add_body(RigidBody::moving(
                crate::session::body_of(robot.slot),
                center,
                [own[0] + drift[0], own[1], own[2] + drift[1]],
                crate::physics::Vec3i::new(
                    robot.movement_radius,
                    half_height,
                    robot.movement_radius,
                ),
            ))?;
        }
        world.step()?;
        for (robot, (own, drift)) in self.robots.iter_mut().zip(carried) {
            let id = crate::session::body_of(robot.slot);
            robot.supported = world.grounded(id);
            let capsule = world
                .remove_body(id)
                .ok_or_else(|| crate::physics::error("missing robot capsule"))?;
            let mut position = capsule.exact_position();
            position[1] += robot.reach - height;
            let mut velocity = capsule.exact_velocity();
            // The robot's own velocity is what it realized without the carrier's share. Held
            // back by a wall, that share is spent on the wall instead.
            for (axis, drift) in [(0, drift[0]), (2, drift[1])] {
                let without = velocity[axis] - drift;
                if drift != 0.0 && (without - own[axis]).abs() <= (velocity[axis] - own[axis]).abs()
                {
                    velocity[axis] = without;
                }
            }
            let before = self.world.motion(robot.body(0));
            self.world.follow(
                robot.body(0),
                position,
                velocity.map(|v| v * hz),
                robot.layout.legs().next().is_none(),
            )?;
            Self::carry(&mut self.world, robot, before)?;
        }
        Ok(())
    }

    /// The match meters resources and drives one capsule per living robot.
    /// Animated joints keep their travel limits without making contact.
    ///
    /// # Errors
    ///
    /// If the physics world refuses a static body.
    pub fn for_match(statics: &[RigidBody], gravity: [f32; 3]) -> Result<Self, PhysicsError> {
        let mut mechanics = Self::with_gravity(statics, gravity)?;
        mechanics.metered = false;
        mechanics.characters = Some(Self::characters(statics, gravity)?);
        Ok(mechanics)
    }

    /// Adds a robot of `build` to `slot` at rest, its lowest point just above `feet` (units),
    /// turned to `orientation` (a unit quaternion of its frame, [`facing`]), with a full pool.
    ///
    /// # Errors
    ///
    /// If the slot is taken or the physics world refuses a body or a hinge.
    pub fn spawn_at(
        &mut self,
        slot: u8,
        build: Assembly,
        feet: [f32; 3],
        orientation: [f32; 4],
    ) -> Result<(), PhysicsError> {
        if self.robot(slot).is_some() {
            return Err(crate::physics::error(format!("robot slot {slot} is taken")));
        }
        self.place(RobotState::at_spawn(slot, build, feet, orientation)?)
    }

    /// Replace the previous round's robots in one rebuild. A slot waiting in the
    /// builder keeps its debris until the fighter actually spawns.
    pub(crate) fn start_round(&mut self, robots: Vec<RobotState>) -> Result<(), PhysicsError> {
        let debris = self
            .debris
            .iter()
            .copied()
            .filter(|piece| !robots.iter().any(|robot| robot.slot == piece.slot))
            .collect();
        self.rebuild(&State { robots, debris })
    }

    /// Takes the robot in `slot` out of the world (a death, a slot changing hands). Whether
    /// there was one.
    ///
    /// # Errors
    ///
    /// If the rebuilt world refuses a body.
    pub fn despawn(&mut self, slot: u8) -> Result<bool, PhysicsError> {
        let mut state = self.state();
        let before = state.robots.len();
        state.robots.retain(|robot| robot.slot != slot);
        if state.robots.len() == before {
            return Ok(false);
        }
        self.rebuild(&state)?;
        Ok(true)
    }

    /// Puts the robot of `robot.slot` in the exact state `robot` (a client resuming its
    /// prediction from a snapshot), replacing whatever was in that slot.
    ///
    /// # Errors
    ///
    /// If its bodies do not match its build or the world refuses one.
    pub fn place(&mut self, robot: RobotState) -> Result<(), PhysicsError> {
        let mut state = self.state();
        state.robots.retain(|other| other.slot != robot.slot);
        state.robots.push(robot);
        state.robots.sort_by_key(|robot| robot.slot);
        self.rebuild(&state)
    }

    /// The robot in `slot` has lost the parts in `lost` (every part lost so far, by index,
    /// [`Layout::connected`]): they come off and stop weighing, touching and driving, while
    /// every body that stays keeps its authored pose, velocity field and spin
    /// ([`crate::physics::articulated::rebase`] when its children changed). Whether anything
    /// changed. Nothing it lost stays physical ([`Mechanics::break_off`] leaves debris).
    ///
    /// # Errors
    ///
    /// If the rebuilt world refuses a body.
    pub fn sever(&mut self, slot: u8, lost: u32) -> Result<bool, PhysicsError> {
        self.break_off(slot, lost, 0)
    }

    /// The robot in `slot` is `build` from now on, its parts' lost mask kept (shooter#184: a
    /// salvaged weapon mounted on a new part after every other, or in place of a part with the
    /// same ID): every body keeps its pose, velocity field and spin, rebased onto its new
    /// children ([`crate::physics::articulated::rebase`]). Whether it has a robot.
    ///
    /// # Errors
    ///
    /// If the new build would give it another body than it has, or the world refuses one.
    pub fn reassemble(&mut self, slot: u8, build: Assembly) -> Result<bool, PhysicsError> {
        let Some(robot) = self.robot(slot) else {
            return Ok(false);
        };
        self.refit(slot, build, robot.lost)
    }

    /// Rebuild with the new part indices. New moving bodies inherit the
    /// root's velocity field instead of spawning at rest in world space.
    pub(crate) fn refit(
        &mut self,
        slot: u8,
        build: Assembly,
        lost: u32,
    ) -> Result<bool, PhysicsError> {
        let mut state = self.state();
        let Some(robot) = state.robots.iter_mut().find(|robot| robot.slot == slot) else {
            return Ok(false);
        };
        let old = robot.layout();
        let new = Layout::connected(&build, lost);
        robot.lost = lost;
        let mut bodies = Vec::with_capacity(new.bodies.len());
        for plan in &new.bodies {
            let at = old
                .bodies
                .iter()
                .position(|body| body.key == plan.key)
                .unwrap_or(0);
            let motion = &robot.bodies[at];
            bodies.push(if old.bodies[at].children == plan.children {
                *motion
            } else {
                crate::physics::articulated::rebase(
                    &old.bodies[at].children,
                    motion,
                    &plan.children,
                )?
            });
        }
        robot.build = build;
        robot.bodies = bodies;
        self.rebuild(&state)?;
        Ok(true)
    }

    /// [`Mechanics::sever`], and each newly lost part in `intact` (by index: the parts carried
    /// away whole, not destroyed ones, which shatter) at least [`DEBRIS_MIN_MASS_KG`] heavy
    /// becomes physical debris where its robot carried it (Atlas D2.i70.10): the match's way.
    /// Past [`MAX_DEBRIS`] the oldest pieces retire.
    ///
    /// # Errors
    ///
    /// If the rebuilt world refuses a body.
    pub fn break_off(&mut self, slot: u8, lost: u32, intact: u32) -> Result<bool, PhysicsError> {
        let mut state = self.state();
        let Some(robot) = state.robots.iter_mut().find(|robot| robot.slot == slot) else {
            return Ok(false);
        };
        let lost = lost | robot.lost;
        if lost == robot.lost {
            return Ok(false);
        }
        let old = robot.layout();
        let fresh = Self::debris_of(robot, &old, lost & !robot.lost & intact)?;
        let new = Layout::connected(&robot.build, lost);
        let mut bodies = Vec::with_capacity(new.bodies.len());
        for plan in &new.bodies {
            let Some(at) = old.bodies.iter().position(|body| body.key == plan.key) else {
                return Err(crate::physics::error("a severed robot gained a body"));
            };
            let motion = &robot.bodies[at];
            bodies.push(if old.bodies[at].children == plan.children {
                *motion
            } else {
                crate::physics::articulated::rebase(
                    &old.bodies[at].children,
                    motion,
                    &plan.children,
                )?
            });
        }
        robot.lost = lost;
        robot.bodies = bodies;
        state.debris.extend(fresh);
        while state.debris.len() > MAX_DEBRIS {
            // Past the budget the oldest piece retires (ties: the one that came off first).
            let oldest = (0..state.debris.len())
                .rev()
                .max_by_key(|&at| state.debris[at].age)
                .unwrap_or(0);
            state.debris.remove(oldest);
        }
        self.rebuild(&state)?;
        Ok(true)
    }

    /// The debris the parts `newly` lost leave behind `robot` (laid out as `layout`): each
    /// newly lost part at least [`DEBRIS_MIN_MASS_KG`] heavy becomes a body of its own where
    /// its robot carried it, moving as that point of its body moved.
    fn debris_of(
        robot: &RobotState,
        layout: &Layout,
        newly: u32,
    ) -> Result<Vec<DebrisState>, PhysicsError> {
        if newly == 0 {
            return Ok(Vec::new());
        }
        let frames = part_frames(layout, &robot.bodies)?;
        let placed = placements(&robot.build);
        let mut debris = Vec::new();
        for (index, part) in robot.build.parts().iter().enumerate() {
            let mass = mass_of(part);
            if newly & (1 << index) == 0 || mass < DEBRIS_MIN_MASS_KG {
                continue;
            }
            let (Some((_, frame)), Some(segment)) = (
                frames.iter().find(|(id, _)| *id == part.id),
                layout
                    .segments
                    .iter()
                    .find(|segment| segment.part == part.id),
            ) else {
                continue;
            };
            let placement = placed[index];
            let piece = Child {
                shape: Shape::Box(placement.half_extents),
                position: placement.centre,
                orientation: placement.orientation,
                mass,
            };
            let mut motion = crate::physics::articulated::motion_at(&[piece], *frame)?;
            let carrier = robot.bodies[segment.body];
            let lever = sub(motion.pose.position, carrier.pose.position);
            let spin = carrier.angular_velocity;
            let swing = [
                spin[1] * lever[2] - spin[2] * lever[1],
                spin[2] * lever[0] - spin[0] * lever[2],
                spin[0] * lever[1] - spin[1] * lever[0],
            ];
            motion.velocity = add(carrier.velocity, swing);
            motion.angular_velocity = spin;
            debris.push(DebrisState {
                slot: robot.slot,
                part: part.id,
                piece,
                age: 0,
                rest: 0,
                motion,
            });
        }
        Ok(debris)
    }

    /// The physical debris, in the order it came off.
    #[must_use]
    pub fn debris(&self) -> &[DebrisState] {
        &self.debris
    }

    /// Retires the debris that came off the robot in `slot` (its next life starts). Whether any
    /// did.
    ///
    /// # Errors
    ///
    /// If the rebuilt world refuses a body.
    pub fn clear_debris(&mut self, slot: u8) -> Result<bool, PhysicsError> {
        if self.debris.iter().all(|piece| piece.slot != slot) {
            return Ok(false);
        }
        let mut state = self.state();
        state.debris.retain(|piece| piece.slot != slot);
        self.rebuild(&state)?;
        Ok(true)
    }

    /// Puts the world's debris in the exact state `debris` (a client resuming its prediction
    /// from a snapshot).
    ///
    /// # Errors
    ///
    /// If there is more than [`MAX_DEBRIS`] or the rebuilt world refuses a body.
    pub fn place_debris(&mut self, debris: &[DebrisState]) -> Result<(), PhysicsError> {
        if self.debris == debris {
            return Ok(());
        }
        let mut state = self.state();
        state.debris = debris.to_vec();
        self.rebuild(&state)
    }

    /// The robot in `slot`'s bodies' motions with their masses.
    fn masses(&self, slot: u8) -> Vec<(BodyId, Motion, f32)> {
        let Some(robot) = self.robot(slot) else {
            return Vec::new();
        };
        robot
            .layout
            .bodies
            .iter()
            .enumerate()
            .filter_map(|(index, body)| {
                let id = robot.body(index);
                let mass = body.children.iter().map(|child| child.mass).sum();
                Some((id, self.world.motion(id)?, mass))
            })
            .collect()
    }

    /// The whole robot in `slot`'s centre of mass and its velocity (units, units a second).
    fn centre(bodies: &[(BodyId, Motion, f32)]) -> ([f32; 3], [f32; 3]) {
        let total: f32 = bodies.iter().map(|(_, _, mass)| mass).sum();
        if total <= 0.0 {
            return ([0.0; 3], [0.0; 3]);
        }
        let weigh = |of: fn(&Motion) -> [f32; 3]| {
            std::array::from_fn(|axis| {
                bodies
                    .iter()
                    .map(|(_, motion, mass)| of(motion)[axis] * mass)
                    .sum::<f32>()
                    / total
            })
        };
        (
            weigh(|motion| motion.pose.position),
            weigh(|motion| motion.velocity),
        )
    }

    /// Match capsule velocity or standalone centre-of-mass velocity, in units per second.
    #[must_use]
    pub fn velocity(&self, slot: u8) -> Option<[f32; 3]> {
        if self.characters.is_some() {
            return self
                .world
                .motion(self.robot(slot)?.body(0))
                .map(|motion| motion.velocity);
        }
        let bodies = self.masses(slot);
        (!bodies.is_empty()).then(|| Self::centre(&bodies).1)
    }

    /// Sets the capsule velocity (units per second) and pivot spin (radians per second).
    /// Standalone mechanics distributes the change across the whole articulated body.
    ///
    /// # Errors
    ///
    /// If the physics world refuses a velocity.
    pub fn drive(
        &mut self,
        slot: u8,
        velocity: [f32; 3],
        angular_velocity: [f32; 3],
    ) -> Result<(), PhysicsError> {
        if self.characters.is_some()
            && let Some(robot) = self.robots.iter().find(|robot| robot.slot == slot)
        {
            let before = self.world.motion(robot.body(0));
            self.world
                .set_velocity(robot.body(0), velocity, angular_velocity)?;
            return Self::carry(&mut self.world, robot, before);
        }
        let bodies = self.masses(slot);
        let Some(&(_, root, _)) = bodies.first() else {
            return Ok(());
        };
        let (centre, moving) = Self::centre(&bodies);
        let dv = sub(velocity, moving);
        let dw = sub(angular_velocity, root.angular_velocity);
        for (id, motion, _) in bodies {
            let lever = sub(motion.pose.position, centre);
            let swing = [
                dw[1] * lever[2] - dw[2] * lever[1],
                dw[2] * lever[0] - dw[0] * lever[2],
                dw[0] * lever[1] - dw[1] * lever[0],
            ];
            self.world.set_velocity(
                id,
                add(add(motion.velocity, dv), swing),
                add(motion.angular_velocity, dw),
            )?;
        }
        Ok(())
    }

    /// Gives every body jointed to `robot`'s pivot the pivot's change of velocity since `before`.
    /// The movement drive reaches full speed in a tick, and without this the arms' inertia whips
    /// their guns round against servos far too weak to hold them. Turns are left to the servos:
    /// an arm that lags its turning chassis stays where it aims.
    fn carry(
        world: &mut Articulated,
        robot: &Robot,
        before: Option<Motion>,
    ) -> Result<(), PhysicsError> {
        let (Some(before), Some(after)) = (before, world.motion(robot.body(0))) else {
            return Ok(());
        };
        let change = sub(after.velocity, before.velocity);
        if change == [0.0; 3] {
            return Ok(());
        }
        for index in 1..robot.layout.bodies.len() {
            let id = robot.body(index);
            if let Some(motion) = world.motion(id) {
                let velocity = add(motion.velocity, change);
                world.set_velocity(id, velocity, motion.angular_velocity)?;
            }
        }
        Ok(())
    }

    /// Whether the robot in `slot` stood on anything after the last step: `feet` when one of
    /// its connected locomotion parts' bodies did (it has footing to walk, roll and jump),
    /// `any` when any of its bodies did.
    #[must_use]
    pub fn footing(&self, slot: u8) -> Footing {
        let Some(robot) = self.robot(slot) else {
            return Footing::default();
        };
        if self.characters.is_some() {
            return Footing {
                feet: robot.supported,
                any: robot.supported,
            };
        }
        let mut footing = Footing::default();
        for (index, body) in robot.layout.bodies.iter().enumerate() {
            if self.world.supported(robot.body(index)) {
                footing.any = true;
                footing.feet |= matches!(body.key, BodyKey::Moving(..));
            }
        }
        footing
    }

    /// Each connected part of the robot in `slot` with its body's authored-frame pose
    /// ([`RobotState::part_frames`]).
    ///
    /// # Errors
    ///
    /// If a body has left the world.
    pub fn part_frames(&self, slot: u8) -> Result<Vec<(PartId, Pose)>, PhysicsError> {
        let Some(robot) = self.robot(slot) else {
            return Ok(Vec::new());
        };
        let bodies = (0..robot.layout.bodies.len())
            .map(|index| {
                self.world
                    .motion(robot.body(index))
                    .ok_or_else(|| crate::physics::error("a robot's body left the world"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        part_frames(&robot.layout, &bodies)
    }

    /// The world's gravity (m/s²).
    #[must_use]
    pub const fn gravity(&self) -> [f32; 3] {
        self.gravity
    }

    /// The static bodies the robots stand among ([`Mechanics::reshape`] sets them).
    #[must_use]
    pub fn statics(&self) -> &[RigidBody] {
        &self.statics
    }

    #[must_use]
    pub const fn world(&self) -> &Articulated {
        &self.world
    }

    fn admit(&mut self, robot: &RobotState) -> Result<(), PhysicsError> {
        let RobotState {
            slot,
            build,
            lost,
            charge,
            fuel,
            clock,
            ..
        } = *robot;
        let mut layout = robot.layout();
        if layout.bodies.len() != robot.bodies.len() {
            return Err(crate::physics::error(
                "a robot's bodies do not match its build",
            ));
        }
        if self
            .robots
            .last()
            .is_some_and(|last| last.slot >= robot.slot)
        {
            return Err(crate::physics::error("robots out of slot order"));
        }
        // Install travel stops on the actual match joints. They also constrain
        // manual bindings. Standalone mechanics measures the raw authored parts.
        // A walker's chassis turns after its view and brings the arm along; on wheels or tracks
        // it goes its own way under the guns, so an arm there is a turret: no travel stops, and
        // quick enough to stay on the view through the drive's sharpest turn. Nor has an arm any
        // stops that does not rest upright with its gun ahead (one on the chassis' side, say):
        // its rotor has further to turn just to face forward.
        if self.characters.is_some() {
            let turret = layout.legs().next().is_none();
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let steering = (crate::tank::TURN_RATE * 10.0) as u16;
            for gun in BETA.weapons(&build) {
                let Some(arm) = crate::aim::AimArm::carrying(&build, gun.part) else {
                    continue;
                };
                let upright = layout.actuators.iter().any(|actuator| {
                    actuator.part == arm.rotor && layout.hinges[actuator.hinges[0]].axis[1] > 0.9
                });
                for actuator in &mut layout.actuators {
                    if actuator.part == arm.rotor {
                        let yaw = f32::from(arm.size().yaw_degrees()).to_radians();
                        let ahead = upright && rests_ahead(&build, gun);
                        layout.hinges[actuator.hinges[0]].limits =
                            (!turret && ahead).then_some([-yaw, yaw]);
                    }
                    if arm.size() == crate::aim::ArmSize::Large
                        && arm.joints().any(|id| id == actuator.part)
                    {
                        actuator.drive.rate *= 2;
                        // The two pitch stages share a quarter turn. Without
                        // these stops a reversal can fold the gun over backwards.
                        if actuator.part != arm.rotor {
                            let pitch = std::f32::consts::FRAC_PI_4;
                            layout.hinges[actuator.hinges[0]].limits = Some([-pitch, pitch]);
                        }
                    }
                    if turret && arm.joints().any(|id| id == actuator.part) {
                        // Off the upright its hinges have to keep up with the steering too.
                        if actuator.part == arm.rotor || !upright {
                            actuator.drive.rate += steering;
                        }
                        actuator.drive.torque *= TURRET_TORQUE;
                    }
                }
            }
        }
        let base = FIRST_ROBOT_BODY + u64::from(slot) * BODIES_PER_ROBOT;
        for (index, body) in layout.bodies.iter().enumerate() {
            let spec = spec(BodyId(base + index as u64), body);
            if self.characters.is_some() {
                self.world
                    .restore_link(spec, robot.bodies[index], index == 0)?;
            } else {
                self.world.restore_body(spec, robot.bodies[index])?;
            }
        }
        // In the match a leg's hip and knee stay within its gaits' range ([`CARRIED_HIP`],
        // [`CARRIED_KNEE`]): bumps and landings cannot fold it past what a step uses.
        let carried = self.characters.is_some();
        let leg_limits = |at: usize| {
            layout
                .legs()
                .find_map(|leg| leg.hinges.iter().position(|&hinge| hinge == at))
                .map(|joint| {
                    if joint == 0 {
                        CARRIED_HIP
                    } else {
                        CARRIED_KNEE
                    }
                })
        };
        let mut hinges = Vec::with_capacity(layout.hinges.len());
        for (at, hinge) in layout.hinges.iter().enumerate() {
            let limits = match leg_limits(at) {
                Some(limits) if carried => Some(limits),
                _ => hinge.limits,
            };
            hinges.push(self.world.add_hinge(Hinge {
                a: BodyId(base + hinge.a as u64),
                b: BodyId(base + hinge.b as u64),
                anchor: hinge.anchor,
                axis: hinge.axis,
                limits,
            })?);
        }
        let actuators = layout
            .actuators
            .iter()
            .map(|actuator| ActuatorState {
                part: actuator.part,
                ..ActuatorState::default()
            })
            .collect();
        let commanded = vec![MotorDrive::Off; layout.actuators.len()];
        self.robots.push(Robot {
            slot,
            pool: Pool::connected(&build, |index| index >= 32 || lost & (1 << index) == 0),
            build,
            lost,
            reach: -layout.lowest(),
            movement_radius: layout.movement_radius(&build),
            layout,
            charge,
            fuel,
            clock,
            base,
            supported: false,
            hinges,
            actuators,
            commanded,
        });
        Ok(())
    }

    /// Spawns a robot of `build` at rest, its lowest point just above `feet` (units), turned
    /// `yaw` (binary angle) about +Y, with a full pool. Its index comes back.
    ///
    /// # Errors
    ///
    /// If the physics world refuses a body or a hinge.
    pub fn spawn(
        &mut self,
        build: Assembly,
        feet: [f32; 3],
        yaw: u16,
    ) -> Result<usize, PhysicsError> {
        let slot = self
            .robots
            .last()
            .map_or(0, |robot| robot.slot.saturating_add(1));
        self.spawn_at(slot, build, feet, about_y(yaw).quaternion())?;
        Ok(self.robots.len() - 1)
    }

    /// A world on `statics` holding the robots of `state` exactly as they were.
    ///
    /// # Errors
    ///
    /// If a robot's bodies do not match its build, or the physics world refuses one.
    pub fn restore(statics: &[RigidBody], state: &State) -> Result<Self, PhysicsError> {
        Self::restore_with(statics, crate::physics::articulated::EARTH_GRAVITY, state)
    }

    /// [`Self::restore`] under `gravity` (m/s²).
    ///
    /// # Errors
    ///
    /// As [`Self::restore`], or if two robots share a slot or are out of slot order.
    pub fn restore_with(
        statics: &[RigidBody],
        gravity: [f32; 3],
        state: &State,
    ) -> Result<Self, PhysicsError> {
        let mut mechanics = Self::with_gravity(statics, gravity)?;
        mechanics.admit_all(state)?;
        Ok(mechanics)
    }

    /// [`Self::for_match`] holding the robots and debris of `state` exactly as they were: a
    /// match's world resumed (a client's prediction, a replay).
    ///
    /// # Errors
    ///
    /// As [`Self::restore_with`].
    pub fn restore_for_match(
        statics: &[RigidBody],
        gravity: [f32; 3],
        state: &State,
    ) -> Result<Self, PhysicsError> {
        let mut mechanics = Self::for_match(statics, gravity)?;
        mechanics.admit_all(state)?;
        Ok(mechanics)
    }

    /// The robots of `state` into this world, which has none.
    fn admit_all(&mut self, state: &State) -> Result<(), PhysicsError> {
        for robot in &state.robots {
            self.admit(robot)?;
        }
        if state.debris.len() > MAX_DEBRIS {
            return Err(crate::physics::error("more debris than its budget"));
        }
        for (at, piece) in state.debris.iter().enumerate() {
            self.world.restore_body(
                BodySpec {
                    id: BodyId(FIRST_DEBRIS_BODY + at as u64),
                    children: std::slice::from_ref(&piece.piece),
                    friction: FRICTION,
                },
                piece.motion,
            )?;
        }
        self.debris.clone_from(&state.debris);
        Ok(())
    }

    /// Every robot's exact state.
    ///
    /// # Panics
    ///
    /// If a robot's body has left the world (never: bodies are not removed).
    #[must_use]
    pub fn state(&self) -> State {
        State {
            robots: self
                .robots
                .iter()
                .map(|robot| RobotState {
                    slot: robot.slot,
                    build: robot.build,
                    lost: robot.lost,
                    charge: robot.charge,
                    fuel: robot.fuel,
                    clock: robot.clock,
                    bodies: (0..robot.layout.bodies.len())
                        .map(|index| {
                            self.world
                                .motion(robot.body(index))
                                .expect("a robot's bodies stay in the world")
                        })
                        .collect(),
                })
                .collect(),
            debris: self.debris.clone(),
        }
    }

    /// One tick: each robot's actuators set their motors from `controls` (one per robot, in
    /// order; missing ones idle), the world steps, and every actuator's state is read back.
    /// [`Mechanics::metered`]: each actuator first asks its robot's electricity for its
    /// [`draw`] (a refused one is off) and the generators run after them; otherwise (the match)
    /// every command given is already paid for.
    ///
    /// # Errors
    ///
    /// If the physics world fails.
    pub fn step(&mut self, controls: &[Controls]) -> Result<(), PhysicsError> {
        for (index, robot) in self.robots.iter_mut().enumerate() {
            let controls = controls.get(index).copied().unwrap_or(Controls::IDLE);
            let lost = robot.lost;
            let carried = load(&robot.build, |index| {
                index >= 32 || lost & (1 << index) == 0
            });
            let gait = match controls.gait {
                GaitChoice::Suggested => robot.layout.suggested_gait(),
                GaitChoice::Preset(gait) => Some(gait),
                GaitChoice::Unison => None,
            };
            // The match drive supplies balance. Give the returning foot time to clear
            // the ground and reach forward, keeping the other foot in stance.
            let cycle = match gait.unwrap_or(Gait::Biped) {
                Gait::Biped if self.characters.is_some() => Cycle {
                    period: 28,
                    swing: 13,
                    stride: 0.27,
                    lift: 0.62,
                },
                gait => gait.cycle(),
            };
            let offsets = offsets(&robot.layout, gait, cycle.period);
            let handling = self.handling;
            // The joints that steer its wheels, their angle at the match's lock (shooter#238).
            let steering: Vec<PartId> = if handling.steer == 1_000 {
                Vec::new()
            } else {
                robot
                    .layout
                    .steering_joints()
                    .iter()
                    .map(|steering| steering.actuator.part)
                    .collect()
            };
            let spin = self
                .world
                .motion(robot.body(0))
                .map_or(0.0, |root| root.angular_velocity[1]);
            let mut leg = 0;
            for (at, actuator) in robot.layout.actuators.iter().enumerate() {
                let command = controls.commands[usize::from(actuator.part.0)];
                let is_leg = actuator.kind == Actuator::Locomotion(Locomotion::Leg);
                let offset = if is_leg {
                    leg += 1;
                    offsets[leg - 1]
                } else {
                    0
                };
                let active = match command {
                    Command::Idle | Command::Track => false,
                    Command::Stride(_) => is_leg,
                    Command::Rate(_) | Command::Angle(_) => true,
                };
                // Locomotion runs on the chassis' drive (electricity, or fuel through an engine),
                // joints on electricity (shooter#130).
                let resource = match actuator.kind {
                    Actuator::Locomotion(_) => robot.pool.drive(),
                    Actuator::Joint(_) => Some(Resource::Electricity),
                };
                let powered = active
                    && (!self.metered
                        || pay(
                            resource,
                            &mut robot.charge,
                            &mut robot.fuel,
                            draw(actuator, command, carried),
                        ));
                // Wheels and tracks at the match's top rate and torque (shooter#238): a full
                // command turns them at the scaled top rate.
                let (rate_scale, torque_scale) = match actuator.kind {
                    Actuator::Locomotion(Locomotion::Wheel) => {
                        (handling.wheel_speed, handling.wheel_torque)
                    }
                    Actuator::Locomotion(Locomotion::Track) => (handling.track_speed, 1_000),
                    _ => (1_000, 1_000),
                };
                let max_torque = Handling::scaled(f32::from(actuator.drive.torque), torque_scale);
                let max_rate = Handling::scaled(f32::from(actuator.drive.rate) / 10.0, rate_scale);
                let servo = |angle: f32| MotorDrive::Angle {
                    angle,
                    max_rate,
                    max_torque,
                };
                let drives: Vec<MotorDrive> = if powered {
                    match command {
                        // A leg turns its hip so, holding its knee straight; a track's road wheels turn together.
                        Command::Rate(rate) => {
                            let mut rate = Handling::scaled(f32::from(rate) / 1000.0, rate_scale)
                                .clamp(-max_rate, max_rate);
                            // A wheel's traction control (shooter#170).
                            if actuator.kind == Actuator::Locomotion(Locomotion::Wheel)
                                && let Some(ground) = actuator
                                    .hinges
                                    .first()
                                    .and_then(|&hinge| ground_rate(&self.world, robot, hinge))
                            {
                                rate = rate.clamp(ground - TRACTION_SLIP, ground + TRACTION_SLIP);
                            }
                            let drive = MotorDrive::Rate { rate, max_torque };
                            if is_leg {
                                vec![drive, servo(0.0)]
                            } else {
                                vec![drive; actuator.hinges.len()]
                            }
                        }
                        Command::Angle(angle) => {
                            let angle = radians(angle);
                            let angle = if steering.contains(&actuator.part) {
                                Handling::scaled(angle, handling.steer)
                            } else {
                                angle
                            };
                            let turret = self.characters.is_some()
                                && robot.layout.legs().next().is_none()
                                && actuator.kind == Actuator::Joint(Joint::Rotor)
                                && robot.layout.arm_joints.contains(&actuator.part);
                            let angle = if turret {
                                // Only as far as it turns about the chassis' own axis.
                                let along = robot.layout.hinges[actuator.hinges[0]].axis[1];
                                angle - spin * along * SERVO_LAG
                            } else {
                                angle
                            };
                            let drive = servo(angle);
                            if is_leg {
                                vec![drive, servo(0.0)]
                            } else {
                                vec![drive; actuator.hinges.len()]
                            }
                        }
                        Command::Stride(stride) => {
                            let (hip, knee) = leg_targets(
                                stride,
                                robot.clock.wrapping_add(offset),
                                cycle,
                                controls.in_place,
                                self.characters.is_some(),
                            );
                            // Against the chassis' lean (shooter#244): the lean turns the
                            // robot about its right (+Z), so a hip on that axis turns back as
                            // far and the leg stays as upright as the gait has it.
                            let counter = actuator
                                .hinges
                                .first()
                                .and_then(|&hinge| robot.layout.hinges.get(hinge))
                                .map_or(0.0, |hinge| -radians(controls.lean) * hinge.axis[2]);
                            // Its stride within what the match's hip range leaves it
                            // ([`CARRIED_HIP`]): a leaning robot takes shorter steps.
                            let room = (CARRIED_HIP[1] - counter.abs()).max(0.0);
                            let hip = if cycle.stride > room {
                                hip * room / cycle.stride
                            } else {
                                hip
                            };
                            vec![servo(hip + counter), servo(knee)]
                        }
                        Command::Idle | Command::Track => {
                            unreachable!("idle actuators are not powered")
                        }
                    }
                } else if self.characters.is_some()
                    && matches!(
                        actuator.kind,
                        Actuator::Locomotion(Locomotion::Wheel | Locomotion::Track)
                    )
                {
                    // Without contact friction, roll each hub at the speed
                    // the capsule achieved, including opposite sides of a turn.
                    actuator
                        .hinges
                        .iter()
                        .map(|&hinge| MotorDrive::Rate {
                            rate: ground_rate(&self.world, robot, hinge).unwrap_or(0.),
                            max_torque,
                        })
                        .collect()
                } else if self.characters.is_some()
                    && robot.layout.arm_joints.contains(&actuator.part)
                {
                    // An aim arm brakes without power and sinks slowly: hanging loose, it
                    // flailed about with every move of the chassis.
                    let brake = MotorDrive::Rate {
                        rate: 0.0,
                        max_torque,
                    };
                    vec![brake; actuator.hinges.len()]
                } else {
                    vec![MotorDrive::Off; actuator.hinges.len()]
                };
                for (&hinge, &drive) in actuator.hinges.iter().zip(&drives) {
                    self.world.set_drive(robot.hinges[hinge], drive)?;
                }
                robot.commanded[at] = drives.first().copied().unwrap_or_default();
                robot.actuators[at].powered = powered;
            }
            if self.metered {
                robot.pool.generate(&mut robot.charge, &mut robot.fuel);
            }
            robot.clock = robot.clock.wrapping_add(1);
        }
        if let Err(error) = self.move_characters() {
            // A partial batch can leave capsules behind. Restore the arena before
            // another step or robot change can reuse the movement world.
            self.characters = Some(Self::characters(&self.statics, self.gravity)?);
            return Err(error);
        }
        self.world.step()?;
        for robot in &mut self.robots {
            for (at, actuator) in robot.layout.actuators.iter().enumerate() {
                let states: Vec<HingeState> = actuator
                    .hinges
                    .iter()
                    .map(|&hinge| self.world.hinge(robot.hinges[hinge]).unwrap_or_default())
                    .collect();
                let first = states.first().copied().unwrap_or_default();
                let saturated = states.iter().any(|state| state.saturated);
                let stalled = saturated
                    && match robot.commanded[at] {
                        MotorDrive::Off => false,
                        MotorDrive::Rate { rate, .. } => {
                            (first.rate - rate).abs() > 0.5 * rate.abs() + 0.2
                        }
                        MotorDrive::Angle { angle, .. } => {
                            (first.angle - angle).abs() > 0.05 && first.rate.abs() < 0.2
                        }
                    };
                robot.actuators[at] = ActuatorState {
                    part: actuator.part,
                    powered: robot.actuators[at].powered,
                    angle: first.angle,
                    rate: first.rate,
                    torque: first.torque,
                    saturated,
                    stalled,
                };
            }
        }
        self.age_debris();
        Ok(())
    }

    /// After a step: every piece of debris reads its motion back and ages.
    fn age_debris(&mut self) {
        let length = |value: [f32; 3]| {
            (value[0] * value[0] + value[1] * value[1] + value[2] * value[2]).sqrt()
        };
        for (at, piece) in self.debris.iter_mut().enumerate() {
            if let Some(motion) = self.world.motion(BodyId(FIRST_DEBRIS_BODY + at as u64)) {
                piece.motion = motion;
            }
            piece.age = piece.age.saturating_add(1);
            let still = length(piece.motion.velocity) < DEBRIS_REST_SPEED
                && length(piece.motion.angular_velocity) < DEBRIS_REST_SPIN;
            piece.rest = if still {
                piece.rest.saturating_add(1)
            } else {
                0
            };
        }
    }

    /// The pieces of debris that have retired ([`DebrisState::retired`]) leave the world: the
    /// match does this first thing every tick, before anything moves a body, so the step that
    /// follows finds every robot's footing again. Whether any left.
    ///
    /// # Errors
    ///
    /// If the rebuilt world refuses a body.
    pub fn retire_debris(&mut self) -> Result<bool, PhysicsError> {
        if self.debris.iter().any(DebrisState::retired) {
            let mut state = self.state();
            state.debris.retain(|piece| !piece.retired());
            // The robots' actuators read back this step stay what they were.
            let actuators: Vec<_> = self
                .robots
                .iter()
                .map(|robot| (robot.actuators.clone(), robot.commanded.clone()))
                .collect();
            self.rebuild(&state)?;
            for (robot, (actuators, commanded)) in self.robots.iter_mut().zip(actuators) {
                robot.actuators = actuators;
                robot.commanded = commanded;
            }
            return Ok(true);
        }
        Ok(false)
    }

    fn in_slot(&self, slot: usize) -> Option<&Robot> {
        self.robot(u8::try_from(slot).ok()?)
    }

    /// The pose of the authored frame of the robot in `slot` as its root body carries it.
    #[must_use]
    pub fn root(&self, slot: usize) -> Option<Pose> {
        self.world.origin(self.in_slot(slot)?.body(0))
    }

    /// The motion of the root body (its centre of mass) of the robot in `slot`.
    #[must_use]
    pub fn root_motion(&self, slot: usize) -> Option<Motion> {
        self.world.motion(self.in_slot(slot)?.body(0))
    }

    /// The world pose of every piece of every part of the robot in `slot`, in part-ID order.
    #[must_use]
    pub fn part_poses(&self, slot: usize) -> Vec<PartPose> {
        let Some(robot) = self.in_slot(slot) else {
            return Vec::new();
        };
        robot
            .layout
            .segments
            .iter()
            .filter_map(|&segment| {
                Some(PartPose {
                    segment,
                    pose: self
                        .world
                        .child_pose(robot.body(segment.body), segment.child)?,
                })
            })
            .collect()
    }

    /// The first robot part on the segment from `origin` along `translation` (units), unless
    /// static geometry is nearer: per-part hit attribution (shooter#56).
    #[must_use]
    pub fn cast_ray(&self, origin: [f32; 3], translation: [f32; 3]) -> Option<PartHit> {
        let hit = self.world.cast_ray(origin, translation)?;
        let offset = hit.body.0.checked_sub(FIRST_ROBOT_BODY)?;
        let robot = usize::try_from(offset / BODIES_PER_ROBOT).ok()?;
        let body = usize::try_from(offset % BODIES_PER_ROBOT).ok()?;
        let child = hit.child?;
        let segment = self
            .in_slot(robot)?
            .layout
            .segments
            .iter()
            .find(|segment| segment.body == body && segment.child == child)?;
        Some(PartHit {
            robot,
            part: segment.part,
            fraction: hit.fraction,
            normal: hit.normal,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn robot_corrections_reuse_the_movement_world_and_match_a_fresh_restore() {
        let statics = crate::Arena::greybox().statics();
        let gravity = crate::session::match_gravity();
        let mut game = Mechanics::for_match(&statics, gravity).unwrap();
        let arena = std::ptr::from_ref(game.characters.as_deref().unwrap());
        for slot in [1, 3] {
            game.spawn_at(
                slot,
                crate::robot::STANDARD,
                [f32::from(slot) * 200., 30., 0.],
                facing(0),
            )
            .unwrap();
        }
        for _ in 0..10 {
            game.step(&[]).unwrap();
        }
        let state = game.state();
        let mut invalid = state.robots[1].clone();
        invalid.bodies.pop();
        assert!(game.place(invalid).is_err());
        assert_eq!(game.state(), state);
        assert_eq!(
            std::ptr::from_ref(game.characters.as_deref().unwrap()),
            arena
        );

        let mut fresh = Mechanics::restore_for_match(&statics, gravity, &state).unwrap();
        for tick in 0..60 {
            if tick % 5 == 0 {
                let snapshot = fresh.state();
                game.place(snapshot.robots[1].clone()).unwrap();
                fresh = Mechanics::restore_for_match(&statics, gravity, &snapshot).unwrap();
            }
            game.step(&[]).unwrap();
            fresh.step(&[]).unwrap();
            assert_eq!(game.state(), fresh.state(), "tick {tick}");
        }
        assert_eq!(
            std::ptr::from_ref(game.characters.as_deref().unwrap()),
            arena
        );
    }

    #[test]
    fn failed_movement_does_not_leave_capsules_in_the_reused_world() {
        // The second capsule collides with an existing static ID after the first was added.
        let floor = RigidBody::floor(crate::session::body_of(1), 0);
        let mut game = Mechanics::for_match(&[floor], crate::session::match_gravity()).unwrap();
        for slot in [0, 1] {
            game.spawn_at(
                slot,
                crate::robot::STANDARD,
                [f32::from(slot) * 200., 30., 0.],
                facing(0),
            )
            .unwrap();
        }
        assert!(game.step(&[]).is_err());
        game.despawn(1).unwrap();
        game.step(&[]).unwrap();
    }

    #[test]
    fn changed_scenery_replaces_both_worlds_only_after_validation() {
        let gravity = crate::session::match_gravity();
        let floor = RigidBody::floor(BodyId(1), 0);
        let mut game = Mechanics::for_match(std::slice::from_ref(&floor), gravity).unwrap();
        game.set_handling(Handling::ARCADE);
        game.spawn_at(0, crate::robot::STEER_CAR, [0., 0., 0.], facing(0))
            .unwrap();
        let state = game.state();
        assert!(game.reshape(&[floor.clone(), floor.clone()]).is_err());
        assert_eq!(game.statics(), &[floor]);
        assert!(game.characters.as_ref().unwrap().body(BodyId(1)).is_some());
        assert_eq!(game.state(), state);

        let changed = [RigidBody::floor(BodyId(2), -100)];
        game.reshape(&changed).unwrap();
        assert_eq!(game.handling, Handling::ARCADE);
        assert!(!game.metered);
        let movement = game.characters.as_ref().unwrap();
        assert!(movement.body(BodyId(1)).is_none());
        assert_eq!(movement.body(BodyId(2)), Some(&changed[0]));
        let mut fresh = Mechanics::restore_for_match(&changed, gravity, &state).unwrap();
        fresh.set_handling(Handling::ARCADE);
        for _ in 0..45 {
            game.step(&[]).unwrap();
            fresh.step(&[]).unwrap();
            assert_eq!(game.state(), fresh.state());
        }
    }

    #[test]
    fn round_spawn_matches_individual_spawns_and_keeps_waiting_slots_debris() {
        let mut individual = Mechanics::new(&[]).unwrap();
        for slot in [1, 3] {
            individual
                .spawn_at(
                    slot,
                    crate::robot::STANDARD,
                    [f32::from(slot) * 400., 0., 0.],
                    facing(0),
                )
                .unwrap();
            let weapons = 0b1111_0000;
            individual.break_off(slot, weapons, weapons).unwrap();
            assert!(individual.debris().iter().any(|piece| piece.slot == slot));
        }
        let mut batch = Mechanics::restore(&[], &individual.state()).unwrap();
        individual.despawn(1).unwrap();
        individual.despawn(3).unwrap();
        let mut robots = Vec::new();
        for (slot, build) in [(1, crate::robot::STANDARD), (5, crate::robot::STEER_CAR)] {
            let at = [f32::from(slot) * 300., 200., 30.];
            let orientation = facing(12345);
            individual.clear_debris(slot).unwrap();
            individual.spawn_at(slot, build, at, orientation).unwrap();
            robots.push(RobotState::at_spawn(slot, build, at, orientation).unwrap());
        }
        batch.start_round(robots).unwrap();
        assert_eq!(batch.state(), individual.state());
        batch.step(&[]).unwrap();
        individual.step(&[]).unwrap();
        assert_eq!(batch.state(), individual.state());
        batch.start_round(Vec::new()).unwrap();
        assert!(batch.state().robots.is_empty());
        assert_eq!(batch.debris(), individual.debris());
    }

    #[test]
    fn quaternions_round_trip_quarter_turns() {
        for yaw in [0, 8_192, 16_384, 32_768, 49_152] {
            let rotation = about_z(yaw).then(about_x(16_384));
            let back = rotation_of(rotation.quaternion());
            for (a, b) in rotation.0.iter().flatten().zip(back.0.iter().flatten()) {
                assert!((a - b).abs() < 1e-5, "{rotation:?} {back:?}");
            }
        }
        assert_eq!(about_z(0).quaternion(), [0.0, 0.0, 0.0, 1.0]);
    }
}
