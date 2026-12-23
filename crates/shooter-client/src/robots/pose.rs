//! Posing a drawn robot for one frame from what the match says about its fighter: where its
//! mechanical robot's bodies are and what it does. Presentation only: nothing here decides a rule.
//!
//! **The simulation's pose.** A living fighter is its mechanical robot (`shooter_sim::mechanics`,
//! shooter#73) and every frame comes with where that robot's bodies are ([`PartStates::frames`]:
//! the predicted local robot, the others between their snapshots). Each part is drawn on the body
//! that carries it, so the legs, wheels, tracks and joints are where the simulation has them:
//!
//! | What | Drawn from |
//! | --- | --- |
//! | the robot as a whole (standing, tilting, lying on its chassis without legs) | its root body |
//! | a leg's stride | the simulated hip and knee angles give the foot pose. The longer visual links bend between the hip and ankle |
//! | a wheel's or track's roll | the kit's `roll` clip at the angle its body (a track's first road wheel) has turned about its axle (the descriptor's rule: `(angle mod 2π) / 2π` of its second) |
//! | a hinge's or rotor's turn | its moving piece (and everything on it, which rides the carried body) turned as the carried body is against the joint's |
//! | weapons | the weapons kit's states ([`super::weapon`]): no mechanics pose |
//! | death | the robot topples over backwards until it respawns: procedural (a dead fighter has no mechanical robot) |
//! | lost parts | where [`PartStates::detached`] puts them ([`super::track`] lets them fall to the floor) |
//!
//! Without frames (the builder's bench, a gallery's still) every part is drawn at rest, the
//! robot's lowest point on the fighter's feet.
//!
//! The kit turns a joint's moving piece about the cube's centre, the simulation joins the child at
//! the centre of the top face; both share the axis, and the drawing follows the simulation, so
//! the plate stays flush under the child. The kit's leg clips (`walk-biped`, `walk-quadruped`)
//! are not played: the simulation's gait strides the legs.
//!
//! The weapons play the weapons kit's states: a shot's recoil and flash, the continuous weapons'
//! loops, the rail gun's recharge and the bazooka's reload, the grapple's launch and retract
//! (its hook flying to where the host set it), the blade's extend, retract and quick-melee swing
//! (the kit's `swing` about the blade's wrist), and their glow channels; each mod sits on its
//! weapon's anchor and moves with it. A legged robot moving sideways steps in place: the
//! simulation's legs lift their feet on the gait's timing without sweeping (shooter#54,
//! `mechanics::Controls::in_place`), drawn where its bodies are like every other step.

use super::frames::Frames;
use super::kit::{KitData, Rig};
use super::model::{Model, ModelPart};
use super::weapon::{self, Memory};
use render_engine::glam::{Mat3, Mat4, Quat, Vec3};
use shooter_sim::robot::{Joint, Kind, Locomotion, PartId};
use shooter_sim::weapons::{Instance, Weapon};

impl RobotState {
    /// Each mounted copy plays its own shot even when several fire together.
    pub(super) fn since_shot(&self, instance: Instance) -> f32 {
        self.recent
            .since(instance.part)
            .unwrap_or(if self.fired == instance {
                self.since_fired
            } else {
                f32::INFINITY
            })
    }
}

/// Horizontal speed (metres a second) above which a robot runs rather than idles.
pub const RUN_SPEED: f32 = 0.5;
/// A fall or rise faster than this (metres a second) is airborne.
pub const AIRBORNE_SPEED: f32 = 1.0;
/// How long after a shot the robot is labelled firing (seconds).
pub const RECOIL_SECONDS: f32 = 0.1;
/// How long a death's topple takes (seconds).
pub const TOPPLE_SECONDS: f32 = 0.7;
/// The fighter's reference half height (metres): its feet are this far below its centre.
#[allow(clippy::cast_precision_loss)]
pub const HALF_HEIGHT: f32 =
    shooter_sim::player::PLAYER_HALF_EXTENTS.y as f32 * crate::scene::METRES_PER_UNIT;
/// The leg's sole in its glTF frame: the descriptor's `sole` anchor on the `ankle` joint.
pub const SOLE: Vec3 = Vec3::new(0.0, 0.8, -0.01);

/// What the match says about one fighter this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RobotState {
    /// Its centre (metres): its feet are [`HALF_HEIGHT`] below.
    pub center: Vec3,
    /// Where it looks (its horizontal part turns the robot).
    pub forward: Vec3,
    /// Metres a second.
    pub velocity: Vec3,
    /// Where its grapple hook holds (metres), while it does.
    pub hook: Option<Vec3>,
    /// Seconds since its last shot (or swing, or hook), and the weapon copy that made it
    /// (shooter#125: only that copy shows the shot).
    pub since_fired: f32,
    pub fired: Instance,
    /// The tube its last shot left (0 the first; always 0 since the bazooka, shooter#243; the
    /// twin rocket pod alternated, shooter#102).
    pub tube: u8,
    /// Seconds since each of its copies that fired lately last did (shooter#127: copies fire
    /// together, each showing its own shot); a copy not in it shows `fired`'s.
    pub recent: Recent,
    /// The weapon copy it holds.
    pub held: Instance,
    /// Its energy pool's share of its capacity (0..=1): the weapons' charge glow.
    pub energy: f32,
    /// How far through a blade swing it is (0..=1), while swinging.
    pub swing: Option<f32>,
    /// Seconds since it died, while dead.
    pub dead_for: Option<f32>,
}

/// Seconds since each weapon copy last fired, by part, for the most recent few.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recent {
    len: u8,
    entries: [(PartId, f32); RECENT],
}

/// How many copies [`Recent`] remembers.
const RECENT: usize = 8;

impl Default for Recent {
    fn default() -> Self {
        Self::NONE
    }
}

impl Recent {
    /// No copy has fired.
    pub const NONE: Self = Self {
        len: 0,
        entries: [(PartId(0), f32::INFINITY); RECENT],
    };

    /// Seconds since the copy on `part` last fired, if it is remembered.
    #[must_use]
    pub fn since(&self, part: PartId) -> Option<f32> {
        self.entries[..usize::from(self.len)]
            .iter()
            .find(|(at, _)| *at == part)
            .map(|(_, since)| *since)
    }

    /// The copy on `part` fired now: it replaces its own entry, else the oldest.
    pub fn fired(&mut self, part: PartId) {
        let len = usize::from(self.len);
        let at = self.entries[..len]
            .iter()
            .position(|(at, _)| *at == part)
            .unwrap_or_else(|| {
                if len < RECENT {
                    self.len += 1;
                    len
                } else {
                    (0..RECENT)
                        .max_by(|a, b| self.entries[*a].1.total_cmp(&self.entries[*b].1))
                        .unwrap_or(0)
                }
            });
        self.entries[at] = (part, 0.0);
    }

    /// `seconds` later.
    pub fn advance(&mut self, seconds: f32) {
        for (_, since) in &mut self.entries[..usize::from(self.len)] {
            *since += seconds;
        }
    }
}

/// What its legs and body do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Idle,
    Run,
    Strafe,
    Airborne,
    Grapple,
    Death,
}

/// What its weapons do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Fire,
    Blade,
}

/// A fighter's animation state this frame: what it does, for the HUD and the weapons (its legs
/// and body are where the simulation has them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Animation {
    pub activity: Activity,
    pub action: Action,
}

impl Animation {
    #[must_use]
    pub fn of(state: &RobotState) -> Self {
        let horizontal = Vec3::new(state.velocity.x, 0.0, state.velocity.z);
        let look = Vec3::new(state.forward.x, 0.0, state.forward.z).normalize_or(Vec3::Z);
        let activity = if state.dead_for.is_some() {
            Activity::Death
        } else if state.hook.is_some() {
            Activity::Grapple
        } else if state.velocity.y.abs() > AIRBORNE_SPEED {
            Activity::Airborne
        } else if horizontal.length() > RUN_SPEED {
            if horizontal.normalize().dot(look).abs() < 0.5 {
                Activity::Strafe
            } else {
                Activity::Run
            }
        } else {
            Activity::Idle
        };
        let action = if activity == Activity::Death {
            Action::None
        } else if state.swing.is_some() {
            Action::Blade
        } else if state.since_fired < RECOIL_SECONDS {
            Action::Fire
        } else {
            Action::None
        };
        Self { activity, action }
    }

    /// "run + fire", "strafe", "death (procedural topple)".
    #[must_use]
    pub fn label(self) -> String {
        let activity = match self.activity {
            Activity::Idle => "idle",
            Activity::Run => "run",
            Activity::Strafe => "strafe",
            Activity::Airborne => "jump/fall",
            Activity::Grapple => "grapple",
            Activity::Death => "death (procedural topple)",
        };
        let action = match self.action {
            Action::None => "",
            Action::Fire => " + fire",
            Action::Blade => " + blade (kit swing)",
        };
        format!("{activity}{action}")
    }
}

/// One model isolated on the Armory stand. The socket remains fixed while
/// the weapon travels along its normal and the collar locks or releases.
#[derive(Clone, Copy, Debug)]
pub struct Exhibit {
    pub part: PartId,
    /// An isolated stand overrides the mount. A turret keeps the arm pose.
    pub frame: Option<Mat4>,
    pub remaining: u8,
    pub broken_for: Option<f32>,
    pub ignited: bool,
    pub restart: bool,
}

/// Per-part state from the authoritative match: where its bodies are, lost parts and damaged
/// armor.
#[derive(Clone, Copy, Debug, Default)]
pub struct PartStates<'a> {
    /// Isolate one part on a display stand, retaining its skin, cycle and attachments.
    pub exhibit: Option<Exhibit>,
    pub reactions: &'a [super::Reaction],
    pub preview: Option<super::Reaction>,
    /// Seconds since direct destruction, excluding severed but intact parts.
    pub breaks: &'a [(PartId, f32)],
    /// Arena surface for visual suspension and foot placement during play.
    pub terrain: Option<&'a shooter_sim::physics::World>,
    /// Magazine and thermal states by mounted part.
    pub loads: shooter_sim::weapons::Loads,
    /// Total rifle rounds. Workshop previews default to full.
    pub bullets: Option<u16>,
    /// A spent shotgun only docks when a replacement shell is available.
    pub shells: Option<u16>,
    /// Where the simulation has its mechanical robot's bodies, while it has one: the pose every
    /// connected part is drawn in.
    pub frames: Option<&'a Frames>,
    /// Each lost part (every one, not only the root of a lost branch), with where its robot
    /// frame is in the world.
    pub detached: &'a [(PartId, Mat4)],
    /// Parts drawn in their damaged variant, where the kit has one.
    pub damaged: &'a [PartId],
}

impl PartStates<'_> {
    pub(super) fn worn(&self, id: PartId) -> bool {
        self.damaged.contains(&id) || self.preview.is_some_and(|hit| hit.part == id)
    }

    pub(super) fn broken_for(&self, id: PartId) -> Option<f32> {
        self.exhibit
            .filter(|e| e.part == id)
            .and_then(|e| e.broken_for)
            .or_else(|| {
                self.breaks
                    .iter()
                    .find(|(part, _)| *part == id)
                    .map(|(_, age)| *age)
            })
    }
}

/// One part as drawn this frame.
#[derive(Clone, Debug, PartialEq)]
pub struct PosedPart {
    pub world_from_local: Mat4,
    /// A skinned part's joint palette.
    pub palette: Option<Vec<Mat4>>,
    /// Drawn in its damaged variant.
    pub damaged: bool,
    /// Detached from the robot.
    pub detached: bool,
}

/// Where a weapon's shots are drawn from: its muzzle (or emitter, launcher; the long barrel's
/// when it has one), metres, and the way it points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Muzzle {
    pub weapon: Weapon,
    /// The weapon part it is the muzzle of: every mounted copy has its own (shooter#125).
    pub part: PartId,
    pub position: Vec3,
    pub direction: Vec3,
}

/// A robot as drawn this frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Posed {
    pub animation: Animation,
    /// Its root body's frame (at rest without the simulation's frames).
    pub world_from_robot: Mat4,
    pub parts: Vec<PosedPart>,
    /// Where its grapple's cable starts (the launcher's muzzle), if it has one attached.
    pub grapple: Option<Vec3>,
    /// Each mod's mesh frame ([`Model::mods`] order).
    pub mods: Vec<Mat4>,
    /// Its attached weapons' muzzles.
    pub muzzles: Vec<Muzzle>,
}

/// A rotation of `angle` about `axis` through `pivot`.
fn about(pivot: Vec3, axis: Vec3, angle: f32) -> Mat4 {
    Mat4::from_translation(pivot)
        * Mat4::from_axis_angle(axis, angle)
        * Mat4::from_translation(-pivot)
}

/// `motion` (a turn in the robot's frame at rest) in `part`'s glTF frame.
fn local(part: &ModelPart, motion: Mat4) -> Mat4 {
    part.robot_from_local.inverse() * motion * part.robot_from_local
}

/// The angle (radians, right-handed, within ±π) `motion`'s rotation turns about `axis`.
fn angle_about(motion: Mat4, axis: Vec3) -> f32 {
    let (_, rotation, _) = motion.to_scale_rotation_translation();
    let rotation = if rotation.w < 0.0 {
        -rotation
    } else {
        rotation
    };
    2.0 * Vec3::new(rotation.x, rotation.y, rotation.z)
        .dot(axis)
        .atan2(rotation.w)
}

/// A leg's hip and knee angles (radians about the leg's own X, in its glTF frame) where
/// `frames` have its thigh and shin: the thigh against the body it hangs from, the shin against
/// the thigh.
#[must_use]
pub fn leg_angles(part: &ModelPart, frames: &Frames) -> Option<[f32; 2]> {
    let bodies = frames.part(part.id)?;
    let (thigh, shin) = (*bodies.moving.first()?, *bodies.moving.get(1)?);
    Some([
        angle_about(local(part, frames.relative(bodies.base, thigh)), Vec3::X),
        angle_about(local(part, frames.relative(thigh, shin)), Vec3::X),
    ])
}

/// A wheel's or track's angle (radians about its axle, [`super::model::Roll::axis`]) where
/// `frames` have its rolling body (a track's first road wheel).
#[must_use]
pub fn roll_angle(part: &ModelPart, frames: &Frames) -> Option<f32> {
    let roll = part.roll.as_ref()?;
    let bodies = frames.part(part.id)?;
    let wheel = *bodies.moving.first()?;
    Some(angle_about(frames.relative(bodies.base, wheel), roll.axis))
}

/// How a joint's moving piece is turned (in its glTF frame) where `frames` have the body its top
/// face carries.
#[must_use]
pub fn joint_turn(part: &ModelPart, frames: &Frames) -> Option<Mat4> {
    let bodies = frames.part(part.id)?;
    let carried = *bodies.moving.first()?;
    Some(local(part, frames.relative(bodies.base, carried)))
}

/// The leg rig's rotations for hip, knee and ankle angles about its own X.
fn leg_rotations(rig: &Rig, [hip, knee, ankle]: [f32; 3]) -> Vec<Quat> {
    let mut rotations = rig.rest();
    for (name, angle) in [("hip", hip), ("knee", knee), ("ankle", ankle)] {
        if let Some(joint) = rig.joint(name) {
            rotations[joint] = Quat::from_rotation_x(angle);
        }
    }
    rotations
}

fn ground_offset(world: &shooter_sim::physics::World, sole: Vec3) -> Option<f32> {
    // Probe only near the contact point. Ignore fighters, steep faces and
    // distant floors so a wheel cannot stretch down a ledge.
    let start = sole + Vec3::Y * 0.16;
    let hit = world.cast_ray((start * 100.).to_array(), [0., -32., 0.], |id| {
        id.0 < shooter_sim::arena::FIRST_PLAYER_BODY
    })?;
    (hit.normal[1] > 0.7).then_some(0.16 - 0.32 * hit.fraction)
}

/// The curved shells have longer links than the straight kit leg. Solve the
/// triangle in the leg's sagittal plane, keeping both ends and the sole on
/// the simulation's pose. In the glTF frame +Y runs down and -Z is forward.
fn leg_palette(
    rig: &Rig,
    hip: f32,
    knee: f32,
    contact: Option<(&shooter_sim::physics::World, Mat4)>,
) -> Vec<Mat4> {
    let mut palette = rig.palette(&leg_rotations(rig, [hip, knee, 0.0]));
    let (Some(thigh), Some(shin), Some(foot)) =
        (rig.joint("hip"), rig.joint("knee"), rig.joint("ankle"))
    else {
        return palette;
    };
    let hip_at = Vec3::new(0.0, 0.08, 0.0);
    let pivot = Vec3::new(0.0, 0.43, -0.115);
    let ankle = Vec3::new(0.0, 0.73, 0.0);
    if let Some((world, frame)) = contact {
        let sole = frame.transform_point3(palette[foot].transform_point3(Vec3::new(0., 0.8, 0.)));
        if let Some(height) = ground_offset(world, sole) {
            // Keep the swing phase free. Only the supporting foot settles.
            let correction = height.clamp(-0.025, 0.075) * (1. - ramp(-height, 0.025, 0.085));
            let shift = frame.inverse().transform_vector3(Vec3::Y * correction);
            palette[foot] = Mat4::from_translation(shift) * palette[foot];
        }
    }
    let end = palette[foot].transform_point3(ankle);
    let distance = hip_at.distance(end);
    let axis = (end - hip_at).normalize_or(Vec3::Y);
    let upper = hip_at.distance_squared(pivot);
    let lower = pivot.distance_squared(ankle);
    let along = (upper - lower + distance * distance) / (2.0 * distance.max(1e-6));
    let offset = (upper - along * along).max(0.0).sqrt();
    let bent = hip_at + axis * along + axis.cross(Vec3::X) * offset;
    let link = |a: Vec3, b: Vec3, c: Vec3, d: Vec3| {
        let turn = Quat::from_rotation_arc((b - a).normalize(), (d - c).normalize());
        Mat4::from_rotation_translation(turn, c - turn * a)
    };
    palette[thigh] = link(hip_at, pivot, hip_at, bent);
    palette[shin] = link(pivot, ankle, bent, end);
    palette
}

/// The robot's turn for a look direction: +X along its horizontal part.
fn facing(forward: Vec3) -> Mat3 {
    let forward = Vec3::new(forward.x, 0.0, forward.z).normalize_or(Vec3::Z);
    Mat3::from_cols(forward, Vec3::Y, forward.cross(Vec3::Y))
}

/// Where a robot without the simulation's frames stands: at rest on the fighter's feet, facing
/// its look; toppling over backwards once dead.
fn rest_frame(model: &Model, state: &RobotState, animation: Animation) -> Mat4 {
    let feet = state.center - Vec3::Y * HALF_HEIGHT;
    let mut world_from_robot =
        Mat4::from_mat3_translation(facing(state.forward), feet - Vec3::Y * model.floor);
    if let (Activity::Death, Some(dead_for)) = (animation.activity, state.dead_for) {
        let t = (dead_for / TOPPLE_SECONDS).clamp(0.0, 1.0);
        let eased = t * t * (3.0 - 2.0 * t);
        // Backwards over its heels: +Y turns toward −X about +Z.
        world_from_robot *= about(
            Vec3::new(model.back, model.floor, 0.0),
            Vec3::Z,
            eased * std::f32::consts::FRAC_PI_2,
        );
    }
    world_from_robot
}

// A short compression and a damped return. Travel is local to the mount, so
// the attachment and emitter follow it even when the wrist turns during firing.
fn recoil(weapon: Weapon, age: f32, refire: f32) -> Mat4 {
    let (travel, lift, settle) = match weapon {
        Weapon::EnergyRifle => (0.046, 0.063, 0.115_f32),
        Weapon::Shotgun => (0.032, 0.078, 0.23),
        Weapon::PumpGun => (0.023, 0.049, 0.16),
        Weapon::RailGun => (0.038, 0.028, 0.32),
        _ => return Mat4::IDENTITY,
    };
    let duration = settle.min(refire);
    if age >= duration || duration <= 0. {
        return Mat4::IDENTITY;
    }
    let phase = age / duration;
    let compression = ramp(phase, 0., 0.13) - ramp(phase, 0.13, 0.76);
    let recovery = ramp(phase, 0.52, 0.76) - ramp(phase, 0.76, 1.);
    let kick = compression - 0.065 * recovery;
    Mat4::from_translation(Vec3::NEG_Y * (travel * kick)) * Mat4::from_rotation_x(-lift * kick)
}

pub(super) fn ramp(t: f32, start: f32, end: f32) -> f32 {
    let x = ((t - start) / (end - start)).clamp(0., 1.);
    x * x * (3. - 2. * x)
}

/// Motion in the elbow frame (Y up, Z forward). The rear bearing and wrist
/// are fixed points on rigid links. Both arm lengths reach the same port.
struct Dock {
    lower: Mat4,
    link: Mat4,
    forearm: Mat4,
    seat: Mat4,
}

impl Dock {
    fn at(t: f32, short: bool, elbow_pitch: f32, wrist_pitch: f32) -> Self {
        use std::f32::consts::{FRAC_PI_2, PI};
        let fold = ramp(t, 0.035, 0.32) * (1. - ramp(t, 0.65, 0.92));
        let flip = ramp(t, 0.09, 0.33) * (1. - ramp(t, 0.67, 0.90));
        // Take up the slack, then catch the wrist on the return stroke.
        // Both kicks are outside the exchange so the guide stays aligned.
        let kick = -0.20 * (ramp(t, 0., 0.07) - ramp(t, 0.07, 0.14))
            - 0.28 * (ramp(t, 0.85, 0.91) - ramp(t, 0.91, 0.97))
            + 0.06 * (ramp(t, 0.95, 0.97) - ramp(t, 0.97, 1.));
        // Lift before swinging the barrel past the turntable. Hold the
        // inverted receiver stationary throughout the exchange.
        let lift = ramp(t, 0., 0.14) * (1. - ramp(t, 0.31, 0.378))
            + ramp(t, 0.62, 0.69) * (1. - ramp(t, 0.80, 0.92));
        let shoulder = Vec3::new(0., -0.14, 0.);
        let bearing = Vec3::new(0., 0., -0.17);
        let tip = Vec3::Y * 0.2;
        // The rotor faces aft at contact. Solve the two rigid links to put
        // the magazine cap 24 mm above the deck, on the rear cell centre.
        let lower_angle = if short { 1.057_627 } else { 0.074_270_2 } * fold;
        let link_angle = if short { 0.953_405 } else { 0.706_485_6 } * fold - 0.245 * lift;
        let lower = about(shoulder, Vec3::X, lower_angle);
        let link = lower * about(bearing, Vec3::X, link_angle - lower_angle);
        let pitch = wrist_pitch * (1. - flip) + PI * flip + kick;
        let forearm_angle = if short {
            pitch
        } else {
            elbow_pitch * (1. - fold) + FRAC_PI_2 * fold
        };
        let forearm = link * about(tip, Vec3::X, forearm_angle - link_angle);
        let seat = if short {
            forearm
        } else {
            forearm * about(Vec3::Y * 0.4, Vec3::X, pitch - forearm_angle)
        };
        Self {
            lower,
            link,
            forearm,
            seat,
        }
    }
}

enum ArmMotion {
    Cassette(f32),
    Clip(Vec3, f32, Option<super::cycle::Feed>),
}

/// Convert the absolute link poses to the kit's skinning palettes.
fn dock_arm(
    model: &Model,
    kit: &KitData,
    gun: usize,
    motion: ArmMotion,
    bases: &mut [Mat4],
    palettes: &mut [Option<Vec<Mat4>>],
) -> Option<()> {
    let wrist = model.parts[gun].parent?;
    let elbow = match kit.entries[model.parts[wrist].entry].variant.as_str() {
        "fold-wrist" => wrist,
        "wrist" => model.parts[wrist].parent?,
        _ => return None,
    };
    let link = &model.parts[elbow];
    let entry = &kit.entries[link.entry];
    if !entry.variant.starts_with("fold") || link.kind != Kind::Joint(Joint::Hinge) {
        return None;
    }
    let short = elbow == wrist;
    let rotor = link.parent?;
    let frame = bases[elbow] * link.robot_from_local;
    let inverse = frame.inverse();
    let pitch = |i: usize| angle_about(inverse * bases[i] * link.robot_from_local, Vec3::X);
    // Turn away from the other arm and cancel tracking at contact.
    let mut swivel = Mat4::IDENTITY;
    let mut turn_back = |turn: f32| {
        let neutral = bases[rotor] * link.robot_from_local;
        let yaw = angle_about(neutral.inverse() * frame, Vec3::Y);
        let side = if link.robot_from_local.w_axis.z > 0. {
            -1.
        } else {
            1.
        };
        swivel = Mat4::from_rotation_y((side * std::f32::consts::PI - yaw) * turn);
    };
    let mut dock = match motion {
        ArmMotion::Cassette(t) => {
            turn_back(ramp(t, 0., 0.34) * (1. - ramp(t, 0.66, 1.)));
            Dock::at(t, short, pitch(wrist), pitch(gun))
        }
        ArmMotion::Clip(mut angles, tracking, feed) => {
            if let Some(feed) = feed.filter(|_| !short) {
                turn_back(ramp(feed.travel, 0., 0.82));
                angles = feed.fold(angles);
            }
            let a = angles.x;
            let b = angles.y + tracking * pitch(wrist);
            let c = angles.z + tracking * pitch(gun);
            let tilt = if model.parts[gun].kind == Kind::Weapon(Weapon::RocketLauncher) {
                0.17f32.atan2(0.14)
                    * ((-angles.z - 0.13) / (std::f32::consts::FRAC_PI_2 - 0.13)).clamp(0., 1.)
            } else {
                0.
            };
            let lower = about(Vec3::new(0., -0.14, 0.), Vec3::X, tilt);
            let link = lower * about(Vec3::new(0., 0., -0.17), Vec3::X, a - tilt);
            let forearm = link * about(Vec3::Y * 0.2, Vec3::X, if short { c - a } else { b - a });
            let seat = if short {
                forearm
            } else {
                forearm * about(Vec3::Y * 0.4, Vec3::X, c - b)
            };
            Dock {
                lower,
                link,
                forearm,
                seat,
            }
        }
    };
    dock.lower = swivel * dock.lower;
    dock.link = swivel * dock.link;
    dock.forearm = swivel * dock.forearm;
    dock.seat = swivel * dock.seat;
    let joint = |i: usize, name: &str| kit.entries[model.parts[i].entry].rig.as_ref()?.joint(name);
    {
        let local = inverse * bases[rotor] * model.parts[rotor].robot_from_local;
        let moving = &mut palettes[rotor].as_mut()?[joint(rotor, "rotor")?];
        *moving = local.inverse() * dock.lower * local * *moving;
    }
    if !short {
        let local = link.robot_from_local.inverse() * model.parts[wrist].robot_from_local;
        bases[wrist] = frame * dock.forearm * link.robot_from_local.inverse();
        palettes[wrist].as_mut()?[joint(wrist, "hinge")?] =
            local.inverse() * dock.forearm.inverse() * dock.seat * local;
    }
    let palette = palettes[elbow].as_mut()?;
    palette[joint(elbow, "base")?] = dock.link;
    palette[joint(elbow, "hinge")?] = dock.forearm;
    bases[gun] = frame * dock.seat * link.robot_from_local.inverse();
    Some(())
}

/// The cap is already inside the port lip before the internal exchange.
/// The stroke never exposes the inner end of the magazine above the port.
fn cassette_travel(t: f32) -> f32 {
    0.095 * (ramp(t, 0.40, 0.475) - ramp(t, 0.525, 0.589))
}

/// `model` posed for `state`, with `parts`' per-part state (the simulation's frames, lost and
/// damaged parts) and its weapons' `memory`.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn pose(
    model: &Model,
    kit: &KitData,
    state: &RobotState,
    parts: &PartStates,
    memory: &Memory,
) -> Posed {
    let animation = Animation::of(state);
    let count = model.parts.len();
    // Lost parts.
    let mut lost: Vec<Option<Mat4>> = vec![None; count];
    for (part, world_from_robot) in parts.detached {
        if let Some(index) = model.parts.iter().position(|p| p.id == *part) {
            lost[index] = Some(*world_from_robot);
        }
    }
    // The root body, and each part on the body it hangs from (all at rest without frames).
    let frames = parts
        .frames
        .filter(|_| animation.activity != Activity::Death);
    let world_from_robot = frames.map_or_else(|| rest_frame(model, state, animation), Frames::root);
    let mut bases: Vec<Mat4> = model
        .parts
        .iter()
        .map(|part| {
            frames
                .and_then(|frames| Some(frames.body(frames.part(part.id)?.base)))
                .unwrap_or(world_from_robot)
        })
        .collect();
    let mut palettes: Vec<Option<Vec<Mat4>>> = vec![None; count];
    // Attached weapons' joints, posed once their place in the world is known (the hook).
    let mut weapons = vec![None; count];
    for (index, part) in model.parts.iter().enumerate() {
        let entry = part.entry;
        let Some(rig) = &kit.entries[entry].rig else {
            continue;
        };
        let attached = lost[index].is_none();
        palettes[index] = Some(match part.kind {
            Kind::Locomotion(Locomotion::Leg) if attached => {
                let [hip, knee] = frames
                    .and_then(|frames| leg_angles(part, frames))
                    .unwrap_or_default();
                let contact = parts
                    .terrain
                    .map(|world| (world, bases[index] * part.robot_from_local));
                leg_palette(rig, hip, knee, contact)
            }
            Kind::Weapon(held) if attached && kit.entries[entry].gear.is_some() => {
                let gear = kit.entries[entry]
                    .gear
                    .as_ref()
                    .unwrap_or_else(|| unreachable!());
                let instance = Instance {
                    part: part.id,
                    weapon: held,
                };
                weapons[index] = Some(weapon::locals(
                    rig,
                    gear,
                    instance,
                    part.refire,
                    state,
                    memory,
                ));
                continue;
            }
            Kind::Locomotion(Locomotion::Wheel | Locomotion::Track) if attached => {
                // The kit's roll clip at the axle's angle: (angle mod 2π) / 2π through it.
                let angle = frames
                    .and_then(|frames| roll_angle(part, frames))
                    .unwrap_or_default();
                let rolling = kit.entries[entry].rolling.as_ref();
                match rolling.and_then(|rolling| Some((rolling, rig.clip(&rolling.clip)?))) {
                    Some((rolling, clip)) => {
                        let mut locals = rig.rest_locals();
                        clip.pose(
                            rolling.time(angle.rem_euclid(std::f32::consts::TAU)),
                            &mut locals,
                        );
                        rig.palette_of(&locals)
                    }
                    None => rig.palette(&rig.rest()),
                }
            }
            Kind::Joint(joint) if attached => {
                let turn = frames
                    .and_then(|frames| joint_turn(part, frames))
                    .unwrap_or(Mat4::IDENTITY);
                let moving = rig.joint(match joint {
                    Joint::Hinge => "hinge",
                    Joint::Rotor => "rotor",
                });
                rig.palette(&rig.rest())
                    .into_iter()
                    .enumerate()
                    .map(|(j, m)| if Some(j) == moving { turn * m } else { m })
                    .collect()
            }
            _ => rig.palette(&rig.rest()),
        });
    }

    let mut feeds = vec![None; count];
    for (index, part) in model.parts.iter().enumerate() {
        if lost[index].is_some() {
            continue;
        }
        let t = match part.kind {
            Kind::Weapon(Weapon::EnergyRifle) if parts.bullets != Some(0) => {
                let shooter_sim::weapons::Load::Reloading(left) = parts.loads.get(part.id) else {
                    continue;
                };
                1. - f32::from(left) / f32::from(shooter_sim::weapons::RELOAD_TICKS)
            }
            Kind::Weapon(_) => {
                if let Some(sample) = super::cycle::sample(part, state, parts, memory)
                    && sample.angles.length_squared() > 0.000001
                {
                    dock_arm(
                        model,
                        kit,
                        index,
                        ArmMotion::Clip(sample.angles, sample.tracking, sample.feed),
                        &mut bases,
                        &mut palettes,
                    );
                }
                continue;
            }
            _ => continue,
        };
        if (0.0..1.0).contains(&t)
            && dock_arm(
                model,
                kit,
                index,
                ArmMotion::Cassette(t),
                &mut bases,
                &mut palettes,
            )
            .is_some()
        {
            feeds[index] = Some(cassette_travel(t));
        }
    }
    let mut grapple = None;
    let mut muzzles = Vec::new();
    let mut posed = Vec::with_capacity(count);
    for (index, part) in model.parts.iter().enumerate() {
        let mut world_from_local = match lost[index] {
            Some(world) => world * part.robot_from_local,
            None => bases[index] * part.robot_from_local,
        };
        if let Some(exhibit) = parts.exhibit {
            if part.id == exhibit.part {
                world_from_local = exhibit.frame.unwrap_or(world_from_local)
                    * Mat4::from_translation(Vec3::Y * super::dock::motion(exhibit.remaining).gap);
            } else if exhibit.frame.is_some() {
                world_from_local = super::draw::HIDDEN;
            }
        }
        if let (Some(world), Some(roll), None) = (parts.terrain, &part.roll, lost[index]) {
            // Each wheel travels independently. A track rests on the higher
            // of its two road-wheel contacts. Keep its tread out of the ramp.
            let radius = roll.radius
                - if part.kind == Kind::Locomotion(Locomotion::Track) {
                    shooter_sim::mechanics::TRACK_CLEARANCE * crate::scene::METRES_PER_UNIT
                } else {
                    0.
                };
            let lift = roll
                .centres
                .iter()
                .filter_map(|hub| {
                    ground_offset(
                        world,
                        bases[index].transform_point3(*hub) - Vec3::Y * radius,
                    )
                })
                .reduce(f32::max)
                .unwrap_or_default()
                .clamp(-0.08, 0.08);
            world_from_local.w_axis.y += lift;
        }
        if let Kind::Weapon(weapon) = part.kind
            && lost[index].is_none()
            && parts.broken_for(part.id).is_none()
        {
            let age = state.since_shot(Instance {
                part: part.id,
                weapon,
            });
            world_from_local *= recoil(weapon, age, part.refire);
        }
        if let Some((mut locals, reach)) = weapons[index].take() {
            let entry = part.entry;
            let kit_entry = &kit.entries[entry];
            if let (Some(rig), Some(gear), Kind::Weapon(held)) =
                (&kit_entry.rig, &kit_entry.gear, part.kind)
            {
                if let Some(reach) = reach {
                    let target = world_from_local.inverse().transform_point3(reach.target);
                    weapon::reach_hook(rig, gear, &mut locals, target, reach.reach);
                }
                if matches!(held, Weapon::EnergyRifle | Weapon::Shotgun)
                    && let Some(joint) = rig.joint("glow-charge")
                {
                    locals[joint].scale = rig.joints[joint].scale;
                    if let Some(travel) = feeds[index] {
                        locals[joint].translation.x -= travel;
                    } else if held == Weapon::EnergyRifle
                        && parts.bullets != Some(0)
                        && let shooter_sim::weapons::Load::Reloading(left) =
                            parts.loads.get(part.id)
                    {
                        // A fixed mount cycles its own catch without breaking contact.
                        let t =
                            1. - f32::from(left) / f32::from(shooter_sim::weapons::RELOAD_TICKS);
                        // Extract the empty cassette, rotate through the exchange,
                        // then seat the charged one with a short spring catch.
                        let lift = ramp(t, 0.07, 0.36) - ramp(t, 0.64, 0.89);
                        let catch = ramp(t, 0.89, 0.94) - ramp(t, 0.94, 1.);
                        locals[joint].translation.x -= 0.081 * lift + 0.006 * catch;
                        locals[joint].rotation *=
                            Quat::from_rotation_x(std::f32::consts::TAU * ramp(t, 0.31, 0.69));
                    }
                }
                let palette = rig.palette_of(&locals);
                // A mod's muzzle replaces the weapon's; the rocket pod shows the tube that fired.
                let mod_muzzle = model.mods.iter().find_map(|modification| {
                    let muzzle = modification.muzzle.as_ref()?;
                    (modification.part == index).then(|| {
                        let frame = world_from_local
                            * anchored(rig, &palette, &modification.anchor)
                            * modification.anchor.frame();
                        (frame, muzzle)
                    })
                });
                let found = mod_muzzle.or_else(|| {
                    let anchor = gear.anchor("muzzle")?;
                    Some((world_from_local * anchored(rig, &palette, anchor), anchor))
                });
                if let Some((frame, anchor)) = found {
                    let muzzle = Muzzle {
                        weapon: held,
                        part: part.id,
                        position: frame.transform_point3(anchor.position),
                        direction: frame.transform_vector3(anchor.normal).normalize_or(Vec3::X),
                    };
                    if held == Weapon::Grapple {
                        grapple = Some(muzzle.position);
                    }
                    muzzles.push(muzzle);
                }
                palettes[index] = Some(palette);
            }
        }
        posed.push(PosedPart {
            world_from_local,
            palette: palettes[index].take(),
            damaged: parts.damaged.contains(&part.id) && part.damaged.is_some(),
            detached: lost[index].is_some(),
        });
    }
    // Each mod on its weapon's anchor, moving with the node it rides (at rest on a lost weapon).
    let mods = model
        .mods
        .iter()
        .map(|modification| {
            let weapon = &posed[modification.part];
            let host = &model.parts[modification.part];
            // The replacement rail cycle is centred on the bearing and has
            // 605 mm rails. Only the visible fittings use its casing dimensions.
            // Keep the kit muzzle above in the simulation's coordinate system.
            if host.kind == Kind::Weapon(Weapon::RailGun) {
                let mut mount = modification.anchor.frame();
                mount.w_axis = if modification.muzzle.is_some() {
                    Vec3::Y * 0.59
                } else {
                    Vec3::new(-0.078, 0.102, 0.)
                }
                .extend(1.);
                return weapon.world_from_local * mount;
            }
            let entry = host.entry;
            let at = kit.entries[entry]
                .rig
                .as_ref()
                .map_or(Mat4::IDENTITY, |rig| {
                    let palette = weapon
                        .palette
                        .clone()
                        .unwrap_or_else(|| rig.palette(&rig.rest()));
                    anchored(rig, &palette, &modification.anchor)
                });
            weapon.world_from_local * at * modification.anchor.frame()
        })
        .collect();
    Posed {
        animation,
        world_from_robot,
        parts: posed,
        grapple,
        mods,
        muzzles,
    }
}

/// The skinning transform of the node `anchor` rides (its weapon's glTF frame, posed).
fn anchored(rig: &Rig, palette: &[Mat4], anchor: &super::kit::Anchor) -> Mat4 {
    anchor
        .node
        .as_deref()
        .and_then(|node| rig.joint(node))
        .and_then(|joint| palette.get(joint).copied())
        .unwrap_or(Mat4::IDENTITY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recoil_starts_on_aim_and_settles_before_the_next_shot() {
        for gun in [
            Weapon::Shotgun,
            Weapon::PumpGun,
            Weapon::EnergyRifle,
            Weapon::RailGun,
        ] {
            for delay in [0.066, 0.9] {
                assert_eq!(recoil(gun, 0., delay), Mat4::IDENTITY);
                assert!(recoil(gun, 0.012, delay).w_axis.y < 0.);
                assert_eq!(recoil(gun, delay, delay), Mat4::IDENTITY);
                assert_eq!(recoil(gun, f32::INFINITY, delay), Mat4::IDENTITY);
            }
        }
    }

    #[test]
    fn suspension_only_follows_nearby_ground() {
        let mut arena = shooter_sim::Arena::greybox();
        arena.pieces.clear();
        arena.posts.clear();
        let world = arena
            .build_world(shooter_sim::physics::Vec3i::new(0, 0, 0))
            .unwrap();
        for height in [-0.06, 0.06] {
            assert!((ground_offset(&world, Vec3::Y * height).unwrap() + height).abs() < 0.001);
        }
        assert_eq!(ground_offset(&world, Vec3::Y * 0.3), None);
    }

    #[test]
    fn inverted_magazine_stays_in_the_rear_port_until_locked() {
        for short in [false, true] {
            let mount = Vec3::new(0., if short { 0.30 } else { 0.50 }, -0.1);
            let cap = mount + Vec3::new(0., 0.13, 0.2);
            for tick in 36_u8..=54 {
                let t = f32::from(tick) / 90.;
                let dock = Dock::at(t, short, -0.23, 0.41);
                let end = dock
                    .seat
                    .transform_point3(cap + Vec3::Y * cassette_travel(t));
                assert!(
                    end.abs_diff_eq(Vec3::new(0., -0.176 - cassette_travel(t), 0.2), 0.0001),
                    "{end:?}"
                );
                assert!(
                    dock.seat
                        .transform_vector3(Vec3::Z)
                        .abs_diff_eq(Vec3::NEG_Z, 0.0001)
                );
            }
            for t in [0., 1.] {
                assert!(
                    Dock::at(t, short, 0., 0.)
                        .seat
                        .abs_diff_eq(Mat4::IDENTITY, 0.0001)
                );
            }
        }
    }
}
