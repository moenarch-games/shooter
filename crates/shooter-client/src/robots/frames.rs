//! Where the simulation has a robot's bodies (shooter#54, shooter#73): the authored frame of each
//! of its mechanical robot's bodies in the world (`shooter_sim::mechanics`), read from the exact
//! state a snapshot carries ([`Frames::of_state`]) or from a running [`Mechanics`] (the local
//! prediction, [`Frames::of_robot`]), and which bodies carry each connected part. The drawing
//! ([`super::pose`]) places every part on its body and turns legs, wheels, tracks and joints by
//! how their bodies sit against the body they hang from: the gait's stride, the wheels' roll, a
//! legless robot lying on its chassis are the simulation's, not the renderer's.
//!
//! A body's authored frame is the robot's frame (+X forward, +Y up, metres here) as that body
//! has moved: at rest every body's frame is the robot's.

use crate::scene::METRES_PER_UNIT;
use render_engine::glam::{Mat4, Quat, Vec3};
use shooter_sim::Assembly;
use shooter_sim::mechanics::{BodyKey, Layout, Mechanics, RobotState};
use shooter_sim::physics::articulated::{BodyFrame, Motion, Pose, origin_of};
use shooter_sim::robot::PartId;
use std::sync::Arc;

/// The bodies of one connected part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartBodies {
    pub part: PartId,
    /// The body it hangs from: its own for a rigid part (and for a joint's box), the body its
    /// mount turns against for a leg, wheel or track.
    pub base: usize,
    /// The bodies that turn against `base`: a leg's thigh then shin, a wheel, a track's road
    /// wheels, the body a joint's top face carries.
    pub moving: Vec<usize>,
}

/// One robot's bodies in the world.
#[derive(Clone, Debug, PartialEq)]
pub struct Frames {
    pub build: Assembly,
    /// A render-only incoming part and the remaining match ticks.
    pub installing: Option<(PartId, u8)>,
    pub lost: u32,
    /// The point the robot is drawn around (metres): its fighter's centre, where the match
    /// had it at the state's tick.
    pub center: Vec3,
    /// Each body's authored frame in the world (metres), in [`Layout::bodies`] order.
    pub bodies: Vec<(Vec3, Quat)>,
    /// Each connected part's bodies, in part-ID order.
    pub parts: Vec<PartBodies>,
}

fn frame(pose: Pose) -> (Vec3, Quat) {
    (
        Vec3::from(pose.position) * METRES_PER_UNIT,
        Quat::from_array(pose.orientation).normalize(),
    )
}

/// A buffered snapshot keeps the transforms from principal to authored frames
/// so the next snapshot can reuse them while the same parts are connected.
pub(crate) struct SnapshotPose {
    pub frames: Frames,
    pub origins: Arc<[BodyFrame]>,
}

impl SnapshotPose {
    pub fn new(state: &RobotState, center: Vec3, previous: Option<&Self>) -> Option<Self> {
        let (origins, parts) = if let Some(pose) = previous
            .filter(|pose| pose.frames.build == state.build && pose.frames.lost == state.lost)
        {
            (Arc::clone(&pose.origins), pose.frames.parts.clone())
        } else {
            let layout = state.layout();
            let origins = layout
                .bodies
                .iter()
                .map(|body| BodyFrame::new(&body.children))
                .collect::<Result<Vec<_>, _>>()
                .ok()?;
            (origins.into(), Frames::part_bodies(&layout))
        };
        if state.bodies.len() != origins.len() {
            return None;
        }
        let bodies = origins
            .iter()
            .zip(&state.bodies)
            .map(|(body, motion)| frame(body.origin(motion)))
            .collect();
        let frames = Frames {
            build: state.build,
            installing: None,
            lost: state.lost,
            center,
            bodies,
            parts,
        };
        Some(Self { frames, origins })
    }
}

impl Frames {
    /// Slide along the live socket normal, pause at the guide, then seat the latch.
    /// This extra body exists only in the rendered copy of the build.
    pub(crate) fn animate_install(
        &mut self,
        build: &mut Assembly,
        item: &shooter_sim::salvage::Salvage,
    ) {
        use shooter_sim::{
            damage::PartDamage,
            mechanics::sockets,
            robot::{BETA, Kind},
            salvage,
        };
        let Some(i) = item.install else { return };
        let Some(mounted) = salvage::mount_at(build, &PartDamage::fresh(build), item, i.at) else {
            return;
        };
        let Some(socket) = sockets(build)
            .into_iter()
            .find(|s| s.part.0 == i.at.parent && s.socket.0 == i.at.socket)
        else {
            return;
        };
        let Some(parent) = self.part(socket.part) else {
            return;
        };
        let joint = build
            .part(socket.part)
            .and_then(|p| BETA.part_type(p.kind))
            .is_some_and(|t| matches!(t.kind, Kind::Joint(_)));
        let base = if joint {
            parent.moving.first().copied().unwrap_or(parent.base)
        } else {
            parent.base
        };
        let (origin, rotation) = self.bodies[base];
        let travel = super::dock::motion(i.remaining).gap;
        self.installing = Some((mounted.part, i.remaining));
        let base = self.bodies.len();
        self.bodies.push((
            origin + rotation * Vec3::from(socket.normal) * travel,
            rotation,
        ));
        self.parts.push(PartBodies {
            part: mounted.part,
            base,
            moving: Vec::new(),
        });
        *build = mounted.build;
    }

    /// The frames of `bodies` laid out as `layout` (the connected bodies of `build` without
    /// `lost`), drawn around `center` (metres). `None` if they do not match.
    #[must_use]
    pub fn new(
        build: Assembly,
        lost: u32,
        layout: &Layout,
        bodies: &[Motion],
        center: Vec3,
    ) -> Option<Self> {
        if bodies.len() != layout.bodies.len() {
            return None;
        }
        let bodies = layout
            .bodies
            .iter()
            .zip(bodies)
            .map(|(plan, motion)| origin_of(&plan.children, motion).ok().map(frame))
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            build,
            installing: None,
            lost,
            center,
            bodies,
            parts: Self::part_bodies(layout),
        })
    }

    fn part_bodies(layout: &Layout) -> Vec<PartBodies> {
        let mut parts: Vec<PartBodies> = Vec::new();
        for segment in &layout.segments {
            match parts.last_mut() {
                Some(last) if last.part == segment.part => {
                    if !last.moving.contains(&segment.body) && last.base != segment.body {
                        last.moving.push(segment.body);
                    }
                }
                _ => {
                    let moving_part = matches!(
                        layout.bodies[segment.body].key,
                        BodyKey::Moving(part, _) if part == segment.part
                    );
                    let (base, moving) = if moving_part {
                        // A leg, wheel or track: it turns against the body its hinge hangs on.
                        let base = layout
                            .hinges
                            .iter()
                            .find(|hinge| hinge.b == segment.body)
                            .map_or(0, |hinge| hinge.a);
                        (base, vec![segment.body])
                    } else {
                        // A rigid part; a joint also turns the body its top face carries.
                        let carried = layout
                            .bodies
                            .iter()
                            .position(|body| body.key == BodyKey::Rigid(Some(segment.part)))
                            .filter(|carried| *carried != segment.body);
                        (segment.body, carried.into_iter().collect())
                    };
                    parts.push(PartBodies {
                        part: segment.part,
                        base,
                        moving,
                    });
                }
            }
        }
        parts
    }

    /// A robot's exact state (a snapshot's), its fighter's centre at `center` (metres).
    #[must_use]
    pub fn of_state(state: &RobotState, center: Vec3) -> Option<Self> {
        Self::new(
            state.build,
            state.lost,
            &state.layout(),
            &state.bodies,
            center,
        )
    }

    /// The robot in `slot` of `mechanics` as it stands now, its fighter's centre at `center`
    /// (metres).
    #[must_use]
    pub fn of_robot(mechanics: &Mechanics, slot: u8, center: Vec3) -> Option<Self> {
        let robot = mechanics.robot(slot)?;
        let bodies = (0..robot.layout.bodies.len())
            .map(|index| mechanics.world().motion(robot.body(index)))
            .collect::<Option<Vec<_>>>()?;
        Self::new(robot.build, robot.lost, &robot.layout, &bodies, center)
    }

    /// The same bodies drawn with the centre at `center` (metres): the robot moved whole.
    #[must_use]
    pub fn at(&self, center: Vec3) -> Self {
        let by = center - self.center;
        Self {
            center,
            bodies: self
                .bodies
                .iter()
                .map(|(position, rotation)| (*position + by, *rotation))
                .collect(),
            ..self.clone()
        }
    }

    /// `t` (0..1) of the way from `self` to `to`: each body between the two where both have
    /// the same bodies, else the nearer of the two.
    #[must_use]
    pub fn blend(&self, to: &Self, t: f32) -> Self {
        if self.build != to.build || self.lost != to.lost || self.bodies.len() != to.bodies.len() {
            return if t < 0.5 { self.clone() } else { to.clone() };
        }
        Self {
            center: self.center.lerp(to.center, t),
            bodies: self
                .bodies
                .iter()
                .zip(&to.bodies)
                .map(|((from, a), (to, b))| (from.lerp(*to, t), a.slerp(*b, t)))
                .collect(),
            ..self.clone()
        }
    }

    /// Body `index`'s frame: the world from its robot frame (metres).
    #[must_use]
    pub fn body(&self, index: usize) -> Mat4 {
        self.bodies.get(index).map_or(Mat4::IDENTITY, |(at, turn)| {
            Mat4::from_rotation_translation(*turn, *at)
        })
    }

    /// The root body's frame: where the robot as a whole is.
    #[must_use]
    pub fn root(&self) -> Mat4 {
        self.body(0)
    }

    /// Part `part`'s bodies, while it is connected.
    #[must_use]
    pub fn part(&self, part: PartId) -> Option<&PartBodies> {
        self.parts.iter().find(|bodies| bodies.part == part)
    }

    /// How body `to` sits against body `from`, in the robot's frame at rest: the turn of the
    /// hinge between them about its anchor (identity at the authored pose).
    #[must_use]
    pub fn relative(&self, from: usize, to: usize) -> Mat4 {
        self.body(from).inverse() * self.body(to)
    }
}
