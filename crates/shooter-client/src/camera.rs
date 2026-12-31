//! The third-person follow camera and its reticle, the same on native and in the browser.
//!
//! Combat prefers the right shoulder. When blocked it slides across or above the robot,
//! testing every offset with the simulation's [`shooter_sim::aim::clear_reach`], a little ahead of
//! the robot's way and the view's turn, and goes round or over the robot without a jump. Only
//! presentation moves. The reticle still projects the shared aim solution from the new view.
//!
//! The camera picks the target, the weapon's muzzle fires ([`shooter_sim::aim`], Atlas
//! D2.i102.1): the reticle projects the simulation's target, and a shot leaves the
//! held weapon's muzzle toward it. When the muzzle's own line meets cover short of that point
//! (cover beside the robot the camera sees past), a second, blocked marker is drawn where the
//! shot will really land: the camera cannot shoot past cover the muzzle cannot.
//!
//! The rig's client-side tuning lives here, in one place.

use render_engine::glam::{Quat, Vec2, Vec3};
use shooter_sim::aim;
use shooter_sim::physics::World;

use crate::scene::METRES_PER_UNIT;

/// Vertical field of view (radians).
pub const FOV_Y: f32 = 1.2;
/// Tighter framing only for combat. Workshop hit testing uses the scene lens.
pub const COMBAT_FOV_Y: f32 = 1.09;
/// How far the camera stays from anything it is pulled in by (metres).
pub const CLEARANCE: f32 = aim::CAMERA_CLEARANCE_UNITS * METRES_PER_UNIT;
/// How fast the camera eases back out once the way clears (metres per second).
pub const RECOVER: f32 = 6.0;
/// How fast it draws in before a wall it is about to meet (metres per second).
const DRAW_IN: f32 = 12.0;
/// How far ahead it looks for one while the robot moves and the view turns (seconds), and how far
/// round at most (radians).
const LOOK_AHEAD: f32 = 0.3;
const LOOK_ROUND: f32 = 0.7;
/// How quickly it picks up speed (metres per second a second), and slows as it gets near (its
/// speed in the distances left a second).
const GATHER: f32 = 200.0;
const EASE: f32 = 14.0;
/// How quickly it turns to what the reticle lies on, near or far (shares of the way a second).
const GAZE: f32 = 12.0;
/// Where else it may stand when the usual place has cover in the way (right, up and back of the
/// eye, metres), best first.
const VIEWS: [Vec3; 11] = [
    Vec3::new(0., 0.3, 1.8),
    Vec3::new(-0.6, 0.3, 1.8),
    Vec3::new(0.6, 1.2, 1.6),
    Vec3::new(0., 1.4, 1.4),
    Vec3::new(1.3, 0.4, 1.3),
    Vec3::new(-1.3, 0.4, 1.3),
    Vec3::new(0.9, 1.1, 0.08),
    Vec3::new(-0.9, 1.1, 0.08),
    Vec3::new(0., 1.4, 0.08),
    Vec3::new(1.2, 0., 0.08),
    Vec3::new(-1.2, 0., 0.08),
];
/// Closer than this (metres) to the eye, the local fighter is not drawn: the camera would be
/// inside it.
pub const HIDE_WITHIN: f32 = 0.6;
/// How far ahead of the camera the reticle is drawn (metres).
pub const RETICLE_DISTANCE: f32 = 0.3;

/// The camera's basis for a view direction: forward, right (yaw 0 faces +Z, its right is -X)
/// and up.
#[must_use]
pub fn basis(forward: Vec3) -> (Vec3, Vec3, Vec3) {
    let [forward, right, up] = aim::basis(forward.to_array());
    (Vec3::from(forward), Vec3::from(right), Vec3::from(up))
}

fn units(metres: Vec3) -> [f32; 3] {
    (metres / METRES_PER_UNIT).to_array()
}

/// Where the camera wants to be for an eye and view direction (metres), nothing in the way.
#[must_use]
pub fn desired(eye: Vec3, forward: Vec3) -> Vec3 {
    Vec3::from(aim::desired_camera(units(eye), forward.to_array())) * METRES_PER_UNIT
}

/// How far (metres) from `eye` toward `to` the camera can go and keep [`CLEARANCE`] from the
/// arena (fighters ignored).
#[must_use]
pub fn clear_reach(world: &World, eye: Vec3, to: Vec3) -> f32 {
    aim::clear_reach(world, units(eye), units(to)) * METRES_PER_UNIT
}

/// A view relative to the moving robot. Keeping the offset local to its centre
/// lets the camera follow a walking robot throughout the handoff.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub offset: Vec3,
    pub forward: Vec3,
    pub fov: f32,
}

impl View {
    /// Project a point in metres into the rendered frame, including shoulder shifts and zoom.
    #[allow(clippy::cast_precision_loss)]
    pub fn project(self, pivot: Vec3, point: Vec3, width: u32, height: u32) -> Option<Vec2> {
        let delta = point - (pivot + self.offset);
        let (forward, right, up) = basis(self.forward);
        let depth = delta.dot(forward);
        if depth <= 0.01 {
            return None;
        }
        let centre = Vec2::new(width as f32, height as f32) * 0.5;
        Some(
            centre
                + Vec2::new(delta.dot(right), -delta.dot(up))
                    * (centre.y / (depth * (self.fov * 0.5).tan())),
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sweep {
    start: View,
    t: f32,
}

impl Sweep {
    pub fn toward(self, end: View, center: Vec3, world: Option<&World>) -> View {
        let start = self.start;
        let t = self.t;
        // Sweep around world up, never straight through the chassis or over a pole.
        let angles = |p: Vec3| (p.z.atan2(p.x), p.y.atan2(p.x.hypot(p.z)));
        let (az, el) = angles(start.offset);
        let (to_az, to_el) = angles(end.offset);
        let turn = to_az - az;
        let yaw = az + t * turn.sin().atan2(turn.cos());
        let elevation = el + t * (to_el - el);
        let dir = Vec3::new(
            yaw.cos() * elevation.cos(),
            elevation.sin(),
            yaw.sin() * elevation.cos(),
        );
        let radius = start.offset.length() * (1. - t) + end.offset.length() * t;
        let reach = world.map_or(radius, |w| clear_reach(w, center, center + dir * radius));
        // Ease the focal point off the reticle and onto the build.
        let focus = |v: View| v.offset + v.forward * v.offset.length();
        let offset = dir * reach;
        View {
            offset,
            forward: (focus(start).lerp(focus(end), t) - dir * radius).normalize_or(-dir),
            fov: start.fov + (end.fov - start.fov) * t,
        }
    }
}

#[derive(Default)]
pub(crate) struct Handoff {
    last: Option<View>,
    field: bool,
    progress: Option<f32>,
}

impl Handoff {
    pub fn begin_frame(&mut self, field: bool, seconds: f32) -> Option<Sweep> {
        if self.field != field {
            self.field = field;
            self.progress = self.last.map(|_| 0.);
        }
        let previous = self.progress?;
        let next = previous + seconds / if field { 0.48 } else { 0.32 };
        self.progress = (next < 1.).then_some(next);
        // Apply just this frame's share of the remaining smoothstep arc.
        // A drag across the antipode of the original camera then continues
        // from the last rendered angle instead of flipping to the other side.
        let remaining = |t: f32| (1. - t).powi(2) * (1. + 2. * t);
        Some(Sweep {
            start: self.last?,
            t: 1. - remaining(self.progress?) / remaining(previous),
        })
    }
    pub fn record(&mut self, view: View) {
        self.last = Some(view);
    }
}

/// `from` moved up to `step` toward `to` round the origin, never nearer it than the nearer of them.
fn swing(from: Vec3, to: Vec3, step: f32) -> Vec3 {
    let (near, far) = (from.length().max(HIDE_WITHIN), to.length());
    let angle = from.angle_between(to);
    if from.length() < 0.001 || far < 0.001 || angle < 0.001 {
        return from.move_towards(to, step);
    }
    let turn = (step / near).min(angle);
    let length = near + (far - near).clamp(-step, step) * (turn / angle);
    from.normalize().rotate_towards(to.normalize(), turn) * length
}

/// The follow camera: how far along its boom it is, easing out after being pulled in.
#[derive(Clone, Copy, Debug)]
pub struct Follow {
    reach: f32,
    // In the aim basis, so quick mouse turns never drag the camera through the robot.
    offset: Option<Vec3>,
    obstruction: f32,
    previous_eye: Option<Vec3>,
    previous_forward: Option<Vec3>,
    // Which way it looks, in the aim basis, and the way that itself eases after.
    gaze: Option<(Vec3, Vec3)>,
    // How fast the offset moves (metres per second).
    pace: Vec3,
}

impl Default for Follow {
    fn default() -> Self {
        Self {
            reach: f32::INFINITY,
            offset: None,
            obstruction: 0.,
            previous_eye: None,
            previous_forward: None,
            gaze: None,
            pace: Vec3::ZERO,
        }
    }
}

impl Follow {
    /// This frame's camera for the eye and view direction (metres), `seconds` after the last,
    /// held clear of `world`'s arena (without a world yet, where it wants to be).
    pub fn place(&mut self, world: Option<&World>, eye: Vec3, forward: Vec3, seconds: f32) -> Vec3 {
        let wanted = desired(eye, forward);
        let boom = wanted - eye;
        let length = boom.length();
        let clear = world.map_or(length, |world| clear_reach(world, eye, wanted));
        self.reach = clear.min(self.reach + RECOVER * seconds).min(length);
        if length <= f32::EPSILON {
            return eye;
        }
        eye + boom * (self.reach / length)
    }

    /// Keep the normal combat framing whenever it fits. Prefer depth over
    /// shoulder offset, then trade depth for height or lateral clearance.
    pub fn shoulder(
        &mut self,
        world: Option<&World>,
        eye: Vec3,
        forward: Vec3,
        seconds: f32,
    ) -> Vec3 {
        let (forward, right, up) = basis(forward);
        let local = |v: Vec3| Vec3::new(v.dot(right), v.dot(up), -v.dot(forward));
        let offset = |v: Vec3| right * v.x + up * v.y - forward * v.z;
        let advance = aim::CAMERA_DISTANCE_UNITS * METRES_PER_UNIT - 1.8;
        let preferred = local(desired(eye, forward) - eye + forward * advance);
        // Look a little ahead when strafing toward a post, backing into cover
        // or turning a wall in behind. Never extrapolate a spawn or correction.
        let travel = eye - self.previous_eye.replace(eye).unwrap_or(eye);
        let ahead = if seconds > 0. && travel.length() < 0.4 {
            (travel * (LOOK_AHEAD / seconds)).clamp_length_max(0.8)
        } else {
            Vec3::ZERO
        };
        let was = self.previous_forward.replace(forward).unwrap_or(forward);
        let (axis, angle) = Quat::from_rotation_arc(was, forward).to_axis_angle();
        let round = if seconds > 0. {
            Quat::from_axis_angle(axis, (angle * LOOK_AHEAD / seconds).min(LOOK_ROUND))
        } else {
            Quat::IDENTITY
        };
        let clear_at = |origin: Vec3, v: Vec3, round: Quat| {
            let Some(world) = world else { return v };
            // The test widens along the boom: a short one beside a wall reads tighter than the
            // same way out at full length.
            let reach = |v: Vec3| clear_reach(world, origin, origin + round * offset(v));
            let short = reach(v);
            if short >= v.length() - 0.001 || v.length() >= 1.7 {
                return v.clamp_length_max(short);
            }
            v.clamp_length_max(short.max(reach(v.normalize_or_zero() * 1.8)))
        };
        let clear = |v| clear_at(eye, v, Quat::IDENTITY);
        let moving = ahead.length_squared() > 0.0001 || round.w < 0.99999;
        let predicted = |v| {
            if moving {
                let halfway = clear_at(eye + ahead * 0.5, v, Quat::IDENTITY.slerp(round, 0.5));
                clear_at(eye + ahead, halfway, round)
            } else {
                v
            }
        };
        let mut best = clear(preferred);
        if predicted(best).distance(preferred) > 0.01 {
            // A small preference for the current side prevents switching back
            // and forth at the edge of a pillar. Earlier candidates win ties.
            let score = |v: Vec3| {
                let v = v.lerp(predicted(v), 0.8);
                v.z + 0.65 * v.length() + 0.55 * v.x.abs().min(0.6)
                    - 0.15 * v.distance(preferred)
                    - 0.2 * self.offset.map_or(0., |last| v.distance(last))
            };
            let mut best_score = score(best);
            for candidate in VIEWS {
                let candidate = clear(candidate);
                let value = score(candidate);
                if value > best_score {
                    best_score = value;
                    best = candidate;
                }
            }
        }
        // Draw in before the wall arrives rather than when it does.
        best = best.clamp_length_max(predicted(best).length().max(HIDE_WITHIN * 1.2));
        if let Some(last) = self.offset.filter(|_| seconds > 0.) {
            // Straight there, else round the robot or over it where the straight way would enter
            // it or meet cover (two safe endpoints can straddle solid cover).
            let off = best.distance(last);
            let fast = best.length() < last.length();
            let step = if off < 0.01 {
                off
            } else {
                (if fast { DRAW_IN } else { RECOVER }).min(off * EASE) * seconds
            };
            let straight = last.move_towards(best, step);
            let way = [
                straight,
                swing(last, best, step),
                swing(last, Vec3::Y * 1.4, step),
            ]
            .into_iter()
            .find(|way| way.length() >= HIDE_WITHIN && clear(*way).distance(*way) < 0.001)
            .unwrap_or(straight);
            let wanted = (way - last) / seconds;
            self.pace = if off < 0.01 {
                wanted
            } else {
                self.pace.move_towards(wanted, GATHER * seconds)
            };
            let moved = clear(last + self.pace * seconds);
            best = if moved.length() < HIDE_WITHIN {
                // A wall left it no room: the nearest place that has some.
                self.pace = Vec3::ZERO;
                std::iter::once(preferred)
                    .chain(VIEWS)
                    .map(|view| clear(view.clamp_length_max(HIDE_WITHIN * 1.3)))
                    .filter(|view| view.length() >= HIDE_WITHIN)
                    .min_by(|a, b| a.distance(last).total_cmp(&b.distance(last)))
                    .unwrap_or(moved)
            } else {
                self.pace = ((moved - last) / seconds).clamp_length_max(DRAW_IN);
                moved
            };
        }
        self.obstruction = (best.distance(preferred) / 0.6).min(1.);
        self.offset = Some(best);
        self.reach = best.length();
        eye + offset(best)
    }

    /// Which way it looks to centre `aim`, the way to the reticle's target. Seen from beside the
    /// robot, a near target lies well off a far one: it turns between them, and a target the
    /// reticle only brushes does not move it.
    pub fn gaze(&mut self, forward: Vec3, aim: Vec3, seconds: f32) -> Vec3 {
        let (forward, right, up) = basis(forward);
        let to = Vec3::new(aim.dot(right), aim.dot(up), aim.dot(forward));
        let (first, second) = self.gaze.unwrap_or((to, to));
        let share = 1. - (-GAZE * seconds).exp();
        let first = first.lerp(to, share);
        let second = second.lerp(first, share);
        self.gaze = Some((first, second));
        (right * second.x + up * second.y + forward * second.z).normalize_or(aim)
    }

    /// How far the camera is from the eye (metres).
    #[must_use]
    pub const fn reach(&self) -> f32 {
        self.reach
    }

    /// Snaps back to full length (a respawn: the old way's walls are elsewhere).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Keep the chassis and the projected shot in frame when the wall leaves no
    /// room behind the robot. Precision aim progressively centres the target.
    pub fn combat_view(&self, offset: Vec3, aim: Vec3, precision: Precision) -> View {
        let toward_robot = (-offset).normalize_or(aim);
        let angle = aim.angle_between(toward_robot);
        let half = COMBAT_FOV_Y * 0.5;
        // Leave open-space framing alone. As the boom shortens, share the
        // extra angle between the reticle and the chassis.
        let blend = self.obstruction * (1. - precision.zoom());
        let shift = (angle - half + 0.12).clamp(0., angle * 0.5) * blend;
        let forward = if shift > 0.001 {
            aim.slerp(toward_robot, shift / angle)
        } else {
            aim
        };
        let wide = (angle * 0.5 + 0.12).clamp(half, 1.);
        let fov = precision.fov_y() + 2. * (wide - half) * blend;
        View {
            offset,
            forward,
            fov,
        }
    }
}

/// Where a marker is drawn (metres) for a camera and the point it marks: on the line between
/// them, so it covers that point on screen.
#[must_use]
pub fn reticle(camera: Vec3, at: Vec3, forward: Vec3) -> Vec3 {
    camera + (at - camera).normalize_or(forward) * RETICLE_DISTANCE
}

/// What a gun's mark on the reticle says ([`aim::Lands`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mark {
    /// Its shot lands on the camera's target.
    Target,
    /// Something short of the target stops it.
    Blocked,
    /// Its mount cannot point at the target (shooter#132): the shot flies along the mount.
    Unreachable,
}

/// This frame's reticle (metres): on the camera's target, the blocked marker where the held
/// weapon's shot stops short of it, if it does, and for every gun a mark where its own shot
/// would land and what that says (shooter#132): the guns a weapon group fires together each
/// show their own.
#[derive(Clone, Debug, PartialEq)]
pub struct Reticle {
    pub at: Vec3,
    pub blocked: Option<Vec3>,
    pub guns: Vec<(Vec3, Mark)>,
}

impl Reticle {
    /// The reticle for `shot` ([`aim::aimed`]) and its own ray from the muzzle (`actual`), seen
    /// from `camera` looking along `forward`.
    #[must_use]
    pub fn of(camera: Vec3, forward: Vec3, shot: &aim::Shot, actual: &aim::Sight) -> Self {
        let metres = |units: [f32; 3]| Vec3::from(units) * METRES_PER_UNIT;
        Self {
            at: reticle(camera, metres(shot.target.end), forward),
            blocked: shot
                .blocked(actual)
                .map(|at| reticle(camera, metres(at), forward)),
            guns: Vec::new(),
        }
    }

    /// This reticle with a gun's mark: where its `shot` (and its own ray, `actual`) lands.
    #[must_use]
    pub fn with_gun(
        mut self,
        camera: Vec3,
        forward: Vec3,
        shot: &aim::Shot,
        actual: &aim::Sight,
    ) -> Self {
        let metres = |units: [f32; 3]| Vec3::from(units) * METRES_PER_UNIT;
        let (at, mark) = match shot.lands(actual) {
            aim::Lands::Target => (actual.end, Mark::Target),
            aim::Lands::Blocked(at) => (at, Mark::Blocked),
            aim::Lands::Unreachable(at) => (at, Mark::Unreachable),
        };
        self.guns.push((reticle(camera, metres(at), forward), mark));
        self
    }
}

/// What the local fighter aims at now: the camera's view from `camera` along `forward`.
#[derive(Clone, Copy, Debug)]
pub struct Aiming<'a> {
    /// The arena's physics world.
    pub world: &'a World,
    /// The local fighter as predicted, if it is known.
    pub fighter: Option<&'a shooter_sim::Fighter>,
    /// Its eye as drawn (units): its muzzles move with it.
    pub eye: [f32; 3],
    /// The weapon copy it holds.
    pub held: shooter_sim::Instance,
    pub yaw: u16,
    pub pitch: i16,
    /// The others' parts where they are drawn (slot, boxes).
    pub others: &'a [(usize, shooter_sim::damage::Hitboxes)],
    pub camera: Vec3,
    pub forward: Vec3,
    /// Seen from the eye itself: the target is straight ahead of it.
    pub first_person: bool,
}

impl Reticle {
    /// The reticle `aiming` gives ([`aim::aimed`]): on the camera's target, with the held
    /// weapon's blocked marker and every gun the fighter still has marking where its own shot
    /// would land (shooter#132), so a weapon group's guns each show whether their mounts reach
    /// the target. The simulation's rule for the aim it gets, against the arena and the others
    /// as drawn.
    #[must_use]
    pub fn aimed(aiming: &Aiming<'_>) -> Self {
        use shooter_sim::session::{body_of, slot_of};
        use shooter_sim::weapons::Delivery;
        let owner = body_of(aiming.fighter.map_or(0, |fighter| fighter.slot));
        let parts = aiming.fighter.map(shooter_sim::Fighter::hitboxes);
        // A copy's muzzle on the predicted robot, moved with the drawn eye.
        let muzzle_of = |instance: shooter_sim::Instance| {
            let fighter = aiming.fighter?;
            let muzzle = aim::muzzle(&fighter.build, parts.as_ref()?, fighter.copy(instance)?)?;
            let at = fighter.eye();
            let shift =
                |point: [f32; 3]| [0, 1, 2].map(|axis| point[axis] - at[axis] + aiming.eye[axis]);
            Some(aim::Muzzle {
                mount: shift(muzzle.mount),
                at: shift(muzzle.at),
                axis: muzzle.axis,
                swivels: muzzle.swivels,
            })
        };
        let others = || aiming.others.iter().map(|(slot, parts)| (*slot, parts));
        let aim_gun = aim::aim_for_muzzles(
            aiming.first_person,
            aiming.world,
            aiming.eye,
            aiming.yaw,
            aiming.pitch,
            owner,
            |body| slot_of(body).is_none(),
            others(),
        );
        let shoot = |muzzle| {
            let shot = aim_gun(muzzle);
            let actual = aim::sight(
                aiming.world,
                shot.from,
                shot.direction(),
                aim::RETICLE_RANGE_UNITS,
                owner,
                |body| slot_of(body).is_none(),
                others(),
            );
            (shot, actual)
        };
        let muzzle = match aiming.held.weapon.delivery() {
            Delivery::Grapple | Delivery::Melee => None,
            _ => muzzle_of(aiming.held),
        };
        let (shot, actual) = shoot(muzzle);
        let mut reticle = Self::of(aiming.camera, aiming.forward, &shot, &actual);
        let Some(fighter) = aiming.fighter else {
            return reticle;
        };
        for gun in fighter
            .parts
            .instances(&fighter.build)
            .filter(|gun| gun.weapon.gun())
        {
            let (shot, actual) = if gun == aiming.held && muzzle.is_some() {
                (shot, actual)
            } else if let Some(at) = muzzle_of(gun) {
                shoot(Some(at))
            } else {
                continue;
            };
            reticle = reticle.with_gun(aiming.camera, aiming.forward, &shot, &actual);
        }
        reticle
    }
}

/// How far precision aim zooms (shooter#132; provisional, Atlas Q2.i123.2): the field of view's
/// half-angle tangent divided by this.
pub const PRECISION_ZOOM: f32 = 2.0;
/// The mouse's sensitivity while zoomed, as a share of the normal one: the look turns as much
/// on screen per count as it does unzoomed.
pub const PRECISION_SENSITIVITY: f32 = 1.0 / PRECISION_ZOOM;
/// How long the zoom takes to go in or out (seconds).
pub const PRECISION_EASE: f32 = 0.12;

/// Precision aim (Atlas D2.i123.8, shooter#132): held (the right mouse button by default, with
/// the pointer captured), the camera zooms in, the mouse slows and the reticle turns into a
/// scope's. The view centres on the simulation's target even when the camera shifted around
/// scenery. The tracking joints follow the same button through
/// the robot's control layout.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Precision {
    optic: Option<shooter_sim::robot::ModId>,
    held: bool,
    /// How far in the zoom is, 0 (out) to 1 (in).
    zoom: f32,
}

impl Precision {
    pub fn equip(&mut self, modification: Option<shooter_sim::robot::ModId>) {
        self.optic = modification.filter(|id| id.optic());
    }

    /// This frame, `seconds` after the last, with precision aim held or not.
    pub fn update(&mut self, held: bool, seconds: f32) {
        self.held = held;
        let step = if PRECISION_EASE > 0.0 {
            seconds / PRECISION_EASE
        } else {
            1.0
        };
        self.zoom = if held {
            (self.zoom + step).min(1.0)
        } else {
            (self.zoom - step).max(0.0)
        };
    }

    /// Whether precision aim is held.
    #[must_use]
    pub const fn held(&self) -> bool {
        self.held
    }

    /// How far in the zoom is, 0 to 1.
    #[must_use]
    pub const fn zoom(&self) -> f32 {
        self.zoom * self.zoom * (3. - 2. * self.zoom)
    }

    /// The zoom factor from the normal view to the equipped sight's full power.
    #[must_use]
    pub fn factor(&self) -> f32 {
        let power = match self.optic {
            Some(shooter_sim::robot::REFLEX) => 1.5,
            Some(shooter_sim::robot::SURVEY) => 4.,
            _ => PRECISION_ZOOM,
        };
        1.0 + (power - 1.0) * self.zoom()
    }

    /// The vertical field of view now (radians): [`COMBAT_FOV_Y`] narrowed by [`Self::factor`].
    #[must_use]
    pub fn fov_y(&self) -> f32 {
        2.0 * ((0.5 * COMBAT_FOV_Y).tan() / self.factor()).atan()
    }

    /// The mouse's sensitivity now, as a share of the normal one.
    #[must_use]
    pub fn sensitivity(&self) -> f32 {
        1.0 / self.factor()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shooter_sim::aim::{Muzzle, RETICLE_RANGE_UNITS, aimed, sight};
    use shooter_sim::arena::FIRST_PLAYER_BODY;
    use shooter_sim::physics::{BodyId, RigidBody, Vec3i};
    use shooter_sim::{Arena, Piece};

    const OWNER: BodyId = BodyId(FIRST_PLAYER_BODY);

    /// The floor and the given blocks (centre and half extents in units).
    fn world(blocks: &[([i32; 3], [i32; 3])]) -> World {
        let arena = Arena {
            pieces: blocks
                .iter()
                .map(|&(center, half)| Piece::Block {
                    center: Vec3i::new(center[0], center[1], center[2]),
                    half: Vec3i::new(half[0], half[1], half[2]),
                })
                .collect(),
            ..Arena::greybox()
        };
        let mut world = arena.build_world(Vec3i::new(0, 0, 0)).unwrap();
        // A fighter right behind the eye: the camera ignores it.
        world
            .add_body(RigidBody::fixed(
                BodyId(FIRST_PLAYER_BODY + 1),
                Vec3i::new(0, 165, -150),
                Vec3i::new(30, 90, 30),
            ))
            .unwrap();
        world
    }

    fn metres(units: [f32; 3]) -> Vec3 {
        Vec3::from(units) * METRES_PER_UNIT
    }

    /// Projects `point` onto the screen of a camera at `camera` looking along `forward`:
    /// (right, up) over depth.
    fn screen(camera: Vec3, forward: Vec3, point: Vec3) -> (f32, f32) {
        let (forward, right, up) = basis(forward);
        let offset = point - camera;
        let depth = offset.dot(forward);
        (offset.dot(right) / depth, offset.dot(up) / depth)
    }

    #[test]
    fn dragging_across_the_back_of_the_orbit_keeps_the_sweep_continuous() {
        let view = |x| {
            let offset = Vec3::new(x, 0., 2.);
            View {
                offset,
                forward: -offset.normalize(),
                fov: FOV_Y,
            }
        };
        let mut h = Handoff::default();
        h.record(View {
            offset: Vec3::NEG_Z * 2.,
            forward: Vec3::Z,
            fov: FOV_Y,
        });
        let mid = h
            .begin_frame(true, 0.24)
            .unwrap()
            .toward(view(0.01), Vec3::ZERO, None);
        h.record(mid);
        let dragged = h
            .begin_frame(true, 1. / 60.)
            .unwrap()
            .toward(view(-0.01), Vec3::ZERO, None);
        assert!(mid.offset.distance(dragged.offset) < 0.4);
    }

    #[test]
    fn reversing_a_rebuild_sweep_starts_at_the_current_orbit() {
        let mut h = Handoff::default();
        let start = View {
            offset: Vec3::NEG_Z * 2.,
            forward: Vec3::Z,
            fov: COMBAT_FOV_Y,
        };
        let end = View {
            offset: Vec3::Z * 3.,
            forward: Vec3::NEG_Z,
            fov: FOV_Y,
        };
        h.record(start);
        let mid = h
            .begin_frame(true, 0.24)
            .unwrap()
            .toward(end, Vec3::ZERO, None);
        assert!((mid.offset.length() - 2.5).abs() < 0.001);
        assert!(mid.offset.x.abs() > 2.45);
        assert!(mid.forward.dot(-mid.offset.normalize()) > 0.999);
        h.record(mid);
        let back = h
            .begin_frame(false, 0.)
            .unwrap()
            .toward(start, Vec3::ZERO, None);
        assert!(back.offset.distance(mid.offset) < 0.001);
        assert_eq!(back.fov, mid.fov);
        assert!(h.begin_frame(false, 0.33).is_none());
    }

    #[test]
    fn combat_framing_keeps_the_host_ray_and_respects_cover() {
        let eye = Vec3::new(0., 1.65, 0.);
        let forward = Vec3::Z;
        let open = desired(eye, forward);
        let shoulder = Follow::default().shoulder(None, eye, forward, 0.016);
        assert!(shoulder.distance(eye) < open.distance(eye) * 0.6);
        assert!((shoulder - open).cross(forward).length() < 0.0001);
        let blocked = world(&[([0, 200, -135], [300, 200, 10])]);
        let close = Follow::default().shoulder(Some(&blocked), eye, forward, 0.016);
        assert!(close.z > -1.25 && close.z < 0.);
    }

    #[test]
    fn shoulder_finds_space_beside_a_wall_under_a_ceiling_and_behind_a_pillar() {
        let eye = Vec3::new(0., 1.65, 0.);
        let back = ([0, 200, -40], [500, 200, 10]);
        let ceiling = ([0, 215, 0], [500, 10, 500]);
        let side = ([-40, 200, 0], [10, 200, 500]);
        let pillar = ([-30, 200, -90], [20, 200, 10]);
        for blocks in [
            vec![back],
            vec![back, ceiling, side],
            vec![side],
            vec![pillar],
        ] {
            let world = world(&blocks);
            let mut follow = Follow::default();
            let at = follow.shoulder(Some(&world), eye, Vec3::Z, 1. / 60.);
            assert!(at.distance(eye) > 1., "{blocks:?}: {at}");
            assert!(
                clear_reach(&world, eye, at) >= at.distance(eye) - 0.001,
                "{blocks:?}: {at}"
            );
            let target = metres(
                aimed(&world, units(eye), None, 0, 0, OWNER, |_| true, [])
                    .target
                    .end,
            );
            let pivot = eye - Vec3::Y * 0.75;
            let sight = (target - at).normalize();
            let view = follow.combat_view(at - pivot, sight, Precision::default());
            for point in [pivot, target] {
                assert!(
                    view.forward.angle_between(point - at) < view.fov * 0.5,
                    "{blocks:?}: {view:?}"
                );
            }
            let mut zoom = Precision::default();
            zoom.update(true, 1.);
            assert!(
                follow
                    .combat_view(at - pivot, sight, zoom)
                    .forward
                    .abs_diff_eq(sight, 1e-5)
            );
        }
    }

    #[test]
    fn shoulder_starts_moving_before_the_post_blocks_it() {
        let world = world(&[([-60, 160, -170], [12, 160, 12])]);
        let mut follow = Follow::default();
        let eye = Vec3::new(0.5, 1.65, 0.);
        let preferred = Follow::default().shoulder(None, eye, Vec3::Z, 1. / 60.);
        assert_eq!(
            Follow::default().shoulder(Some(&world), eye, Vec3::Z, 1. / 60.),
            preferred
        );
        follow.shoulder(Some(&world), eye + Vec3::X * 0.08, Vec3::Z, 1. / 60.);
        let camera = follow.shoulder(Some(&world), eye, Vec3::Z, 1. / 60.);
        assert!(camera.x > preferred.x + 0.01, "{preferred} {camera}");
        follow.reset();
        assert_eq!(
            follow.shoulder(Some(&world), eye, Vec3::Z, 1. / 60.),
            preferred
        );
    }

    #[test]
    fn walking_along_a_wall_and_past_a_post_keeps_the_camera_clear() {
        let world = world(&[
            ([-55, 180, 0], [20, 180, 400]),
            ([45, 180, 0], [10, 180, 20]),
        ]);
        for hz in [30., 120.] {
            let mut follow = Follow::default();
            for frame in 0..(2. * hz) as u32 {
                let eye = Vec3::new(0., 1.65, -3. + frame as f32 * 3. / hz);
                let camera = follow.shoulder(Some(&world), eye, Vec3::Z, 1. / hz);
                assert!(camera.distance(eye) > HIDE_WITHIN, "{frame}: {camera}");
                assert!(
                    camera.x > -0.35
                        && (camera.z.abs() + 0.001 >= 0.2 + CLEARANCE || camera.x < 0.35),
                    "{frame}: {camera}"
                );
                assert!(clear_reach(&world, eye, camera) + 0.001 >= camera.distance(eye));
            }
        }
    }

    #[test]
    fn a_target_the_reticle_brushes_does_not_twitch_the_view() {
        let (far, near) = (Vec3::Z, Vec3::new(0.25, 0., 1.).normalize());
        let mut follow = Follow::default();
        assert!(follow.gaze(Vec3::Z, far, 1. / 60.).abs_diff_eq(far, 1e-6));
        let mut last = far;
        for frame in 0..60 {
            let aim = if frame == 5 || frame >= 20 { near } else { far };
            let looks = follow.gaze(Vec3::Z, aim, 1. / 60.);
            let turned = looks.angle_between(last);
            assert!(
                turned < if frame < 20 { 0.01 } else { 0.03 },
                "{frame}: {turned}"
            );
            last = looks;
        }
        assert!(last.angle_between(near) < 0.01);
        // Turning the view itself is never held back.
        let looks = follow.gaze(Vec3::X, Vec3::X, 1. / 60.);
        assert!(looks.angle_between(Vec3::X) < 0.25);
    }

    /// Turning on the spot with a wall behind, the camera goes round or over the robot: never
    /// through it, never across in a frame.
    #[test]
    fn turning_beside_a_wall_never_throws_the_camera_across() {
        let world = world(&[([0, 200, -110], [500, 200, 10])]);
        let eye = Vec3::new(0., 1.65, 0.);
        let mut follow = Follow::default();
        let mut last: Option<Vec3> = None;
        for frame in 0..360 {
            // There and back at up to 270° a second.
            let yaw = 1.5 * (frame as f32 / 60. * std::f32::consts::PI).sin();
            let forward = Vec3::new(yaw.sin(), 0., yaw.cos());
            let at = follow.shoulder(Some(&world), eye, forward, 1. / 60.) - eye;
            let (forward, right, up) = basis(forward);
            let at = Vec3::new(at.dot(right), at.dot(up), -at.dot(forward));
            assert!(at.length() >= HIDE_WITHIN, "{frame}: {at}");
            if let Some(last) = last {
                assert!(at.distance(last) < 0.3, "{frame}: {last} to {at}");
            }
            last = Some(at);
        }
    }

    #[test]
    fn shoulder_recovers_smoothly_after_a_corner_and_resets_on_respawn() {
        let eye = Vec3::new(0., 1.65, 0.);
        let wall = world(&[([0, 200, -40], [500, 200, 10])]);
        let mut follow = Follow::default();
        let mut previous = follow.shoulder(Some(&wall), eye, Vec3::Z, 0.016);
        let open = Follow::default().shoulder(None, eye, Vec3::Z, 0.016);
        for _ in 0..60 {
            let next = follow.shoulder(None, eye, Vec3::Z, 0.016);
            assert!(next.distance(previous) <= RECOVER * 0.016 + 1e-5);
            previous = next;
        }
        assert!(previous.abs_diff_eq(open, 1e-5));
        follow.shoulder(Some(&wall), eye, Vec3::Z, 0.016);
        follow.reset();
        assert!(
            follow
                .shoulder(None, eye, Vec3::Z, 0.016)
                .abs_diff_eq(open, 1e-5)
        );
    }

    #[test]
    fn the_held_optic_controls_both_magnification_and_sensitivity() {
        use shooter_sim::robot::{REFLEX, SURVEY};
        let mut p = Precision::default();
        for (optic, power) in [(Some(REFLEX), 1.5), (Some(SURVEY), 4.), (None, 2.)] {
            p.equip(optic);
            p.update(true, 1.);
            assert!((p.factor() - power).abs() < 0.001);
            assert!((p.sensitivity() * power - 1.).abs() < 0.001);
            p.update(false, 1.);
            assert!((p.factor() - 1.).abs() < 0.001);
        }
    }

    #[test]
    fn in_the_open_the_camera_is_behind_and_over_the_shoulder() {
        let world = world(&[]);
        let eye = Vec3::new(0.0, 1.65, 0.0);
        let mut follow = Follow::default();
        let camera = follow.place(Some(&world), eye, Vec3::Z, 1.0 / 60.0);
        assert!((camera - desired(eye, Vec3::Z)).length() < 1e-4);
        assert!(
            camera.z < -3.0 && camera.x < 0.0 && camera.y > eye.y,
            "{camera}"
        );
        // Where the simulation has it.
        let sim = aim::camera(&world, units(eye), shooter_sim::weapons::aim(0, 0));
        assert!((camera - metres(sim)).length() < 1e-4);
    }

    #[test]
    fn a_wall_behind_pulls_the_camera_in_front_of_it_and_it_eases_back_out() {
        // A wall 1.5 m behind the eye (its face at z = -1.5 m).
        let world = world(&[([0, 200, -175], [500, 200, 25])]);
        let eye = Vec3::new(0.0, 1.65, 0.0);
        let mut follow = Follow::default();
        let camera = follow.place(Some(&world), eye, Vec3::Z, 1.0 / 60.0);
        assert!(camera.z > -1.5 + CLEARANCE * 0.5, "{camera}");
        assert!(camera.z < 0.0, "{camera}");
        // Turned away from the wall, the camera does not jump back: it eases out.
        let turned = follow.place(Some(&world), eye, Vec3::NEG_Z, 1.0 / 60.0);
        assert!((turned - eye).length() < follow.reach() + 1e-4);
        assert!(follow.reach() < (desired(eye, Vec3::NEG_Z) - eye).length());
        for _ in 0..60 {
            follow.place(Some(&world), eye, Vec3::NEG_Z, 1.0 / 60.0);
        }
        assert!((follow.reach() - (desired(eye, Vec3::NEG_Z) - eye).length()).abs() < 1e-4);
    }

    #[test]
    fn in_a_narrow_corridor_the_camera_stays_between_the_walls() {
        // Walls 0.5 m either side of the eye along +Z.
        let world = world(&[
            ([-75, 200, 0], [25, 200, 2_000]),
            ([75, 200, 0], [25, 200, 2_000]),
        ]);
        let eye = Vec3::new(0.0, 1.65, 0.0);
        let camera = Follow::default().place(Some(&world), eye, Vec3::Z, 1.0 / 60.0);
        assert!(camera.x.abs() < 0.5, "{camera}");
    }

    #[test]
    fn looking_straight_up_keeps_the_camera_above_the_floor() {
        let world = world(&[]);
        let eye = Vec3::new(0.0, 0.5, 0.0);
        let up = Vec3::new(0.0, 1.0, 0.02).normalize();
        let camera = Follow::default().place(Some(&world), eye, up, 1.0 / 60.0);
        assert!(camera.y >= CLEARANCE * 0.5, "{camera}");
    }

    #[test]
    fn the_reticle_sits_on_the_cameras_target_at_the_screens_centre() {
        // A wall 4 m ahead of the eye, the aim straight at it.
        let world = world(&[([0, 200, 450], [500, 200, 50])]);
        let eye = [0.0, 165.0, 0.0];
        let shot = aimed(&world, eye, None, 0, 0, OWNER, |_| true, []);
        let actual = sight(
            &world,
            shot.from,
            shot.direction(),
            RETICLE_RANGE_UNITS,
            OWNER,
            |_| true,
            [],
        );
        let camera = Follow::default().place(Some(&world), metres(eye), Vec3::Z, 1.0 / 60.0);
        let reticle = Reticle::of(camera, Vec3::Z, &shot, &actual);
        assert_eq!(reticle.blocked, None);
        let (a, b) = (
            screen(camera, Vec3::Z, reticle.at),
            screen(camera, Vec3::Z, metres(shot.target.end)),
        );
        assert!((a.0 - b.0).abs() < 1e-5 && (a.1 - b.1).abs() < 1e-5);
        assert!(a.0.abs() < 1e-4 && a.1.abs() < 1e-4, "{a:?}");
        assert!((shot.target.end[2] - 400.0).abs() < 1.0);
    }

    #[test]
    fn cover_beside_the_muzzle_shows_a_blocked_marker_though_the_camera_sees_past_it() {
        // A pillar right in front of a muzzle on the robot's chest, left of and below the
        // camera's line of sight. A fighter 10 m ahead is in plain view of the camera, but the
        // shot meets the pillar.
        let world = world(&[([0, 110, 50], [10, 10, 10])]);
        let eye = [0.0, 165.0, 0.0];
        let muzzle = Muzzle {
            mount: [0.0, 110.0, 10.0],
            at: [0.0, 110.0, 25.0],
            axis: Some([0.0, 0.0, 1.0]),
            swivels: false,
        };
        let enemy = [0.0, 90.0, 1_000.0];
        let build = shooter_sim::Assembly::default();
        let parts = shooter_sim::damage::Hitboxes::place(
            &build,
            &shooter_sim::damage::PartDamage::fresh(&build),
            enemy,
            32_768,
        );
        // The reticle on it.
        let (yaw, pitch) = aim::at(Some(&world), eye, enemy);
        let forward = Vec3::from(aim::unit(shooter_sim::weapons::aim(yaw, pitch)));
        let shot = aimed(
            &world,
            eye,
            Some(muzzle),
            yaw,
            pitch,
            OWNER,
            |_| true,
            [(1, &parts)],
        );
        assert!(shot.target.fighter.is_some(), "the camera sees the fighter");
        let actual = sight(
            &world,
            shot.from,
            shot.direction(),
            RETICLE_RANGE_UNITS,
            OWNER,
            |_| true,
            [(1, &parts)],
        );
        assert_eq!(actual.fighter, None, "the pillar stops the shot");
        assert!((actual.end[2] - 40.0).abs() < 1.0, "{:?}", actual.end);
        let camera = Follow::default().place(Some(&world), metres(eye), forward, 1.0 / 60.0);
        let reticle = Reticle::of(camera, forward, &shot, &actual);
        let blocked = reticle.blocked.expect("a blocked marker");
        let on_target = screen(camera, forward, reticle.at);
        let on_pillar = screen(camera, forward, blocked);
        let pillar = screen(camera, forward, metres(actual.end));
        assert!((on_pillar.0 - pillar.0).abs() < 1e-5 && (on_pillar.1 - pillar.1).abs() < 1e-5);
        assert!(
            (on_target.0 - on_pillar.0).abs() > 0.05,
            "{on_target:?} {on_pillar:?}"
        );
        // The gun's own mark says the same: blocked, on the pillar.
        let marked = reticle.with_gun(camera, forward, &shot, &actual);
        assert_eq!(marked.guns, [(blocked, Mark::Blocked)]);
    }

    #[test]
    fn the_reticle_matches_individual_shots_with_the_last_copy_held() {
        use shooter_sim::{MapId, Rules, Session, robot};
        let mut game = Session::on_map(MapId::Drydock, Rules::solo()).unwrap();
        for build in [robot::TWIN_RAIL, robot::ROCKET_POD] {
            game.rebuild(0, build).unwrap();
            let me = game.local();
            let guns: Vec<_> = me
                .instances()
                .into_iter()
                .filter(|gun| gun.weapon.gun())
                .collect();
            let held = *guns.last().unwrap();
            let mut eye = me.eye();
            eye[0] += 12.5;
            let (yaw, pitch) = (4000, 7500);
            let forward = Vec3::from(aim::unit(shooter_sim::weapons::aim(yaw, pitch)));
            let camera = desired(metres(eye), forward);
            let view = Aiming {
                world: &game.world,
                fighter: Some(me),
                eye,
                held,
                yaw,
                pitch,
                others: &[],
                camera,
                forward,
                first_person: false,
            };
            let single = |gun| {
                let mut muzzle = me.muzzle(gun).unwrap();
                for at in [&mut muzzle.mount, &mut muzzle.at] {
                    *at = [0, 1, 2].map(|i| at[i] - me.eye()[i] + eye[i]);
                }
                let shot = aimed(
                    view.world,
                    eye,
                    Some(muzzle),
                    yaw,
                    pitch,
                    OWNER,
                    |_| true,
                    [],
                );
                let actual = sight(
                    view.world,
                    shot.from,
                    shot.direction(),
                    RETICLE_RANGE_UNITS,
                    OWNER,
                    |_| true,
                    [],
                );
                (shot, actual)
            };
            let (shot, actual) = single(held);
            let mut expected = Reticle::of(camera, forward, &shot, &actual);
            for gun in guns {
                let (shot, actual) = single(gun);
                expected = expected.with_gun(camera, forward, &shot, &actual);
            }
            assert_ne!(expected.guns.first(), expected.guns.last());
            assert_eq!(Reticle::aimed(&view), expected);
        }
    }

    /// Precision aim eases the field of view in by its zoom and back out, slows the mouse by the
    /// same factor, and never moves the camera: its centre ray (the reticle at the screen's
    /// centre, at any field of view) and so every shot stay the simulation's.
    #[test]
    fn precision_aim_zooms_the_view_and_slows_the_mouse_but_never_moves_the_camera() {
        let mut precision = Precision::default();
        assert!((precision.fov_y() - COMBAT_FOV_Y).abs() < 1e-6);
        assert!((precision.sensitivity() - 1.0).abs() < 1e-6);
        precision.update(true, PRECISION_EASE / 2.0);
        assert!(precision.held());
        assert!(precision.zoom() > 0.4 && precision.zoom() < 0.6);
        assert!(precision.fov_y() < COMBAT_FOV_Y);
        precision.update(true, 1.0);
        assert!((precision.factor() - PRECISION_ZOOM).abs() < 1e-6);
        // Fully in: the half-angle's tangent is the zoom's share of the normal one.
        let ratio = (0.5 * precision.fov_y()).tan() / (0.5 * COMBAT_FOV_Y).tan();
        assert!((ratio - 1.0 / PRECISION_ZOOM).abs() < 1e-5, "{ratio}");
        assert!((precision.sensitivity() - PRECISION_SENSITIVITY).abs() < 1e-6);
        // Let go: back out.
        precision.update(false, 1.0);
        assert!(!precision.held());
        assert!((precision.fov_y() - COMBAT_FOV_Y).abs() < 1e-6);

        // The camera, a wall behind it and a target ahead: the same rig zoomed or not, the
        // target at the centre either way, and a mark beside it twice as far out zoomed.
        let world = world(&[
            ([0, 200, -175], [500, 200, 25]),
            ([0, 200, 1_050], [500, 200, 50]),
        ]);
        let eye = [0.0, 165.0, 0.0];
        let shot = aimed(&world, eye, None, 0, 0, OWNER, |_| true, []);
        let camera = Follow::default().place(Some(&world), metres(eye), Vec3::Z, 1.0 / 60.0);
        let beside = metres([80.0, 165.0, 1_000.0]);
        let ndc = |fov: f32, point: Vec3| {
            let (x, y) = screen(camera, Vec3::Z, point);
            let half = (0.5 * fov).tan();
            (x / half, y / half)
        };
        for fov in [COMBAT_FOV_Y, precision_in().fov_y()] {
            let centre = ndc(fov, metres(shot.target.end));
            assert!(centre.0.abs() < 1e-4 && centre.1.abs() < 1e-4, "{centre:?}");
        }
        let (out, zoomed) = (
            ndc(COMBAT_FOV_Y, beside),
            ndc(precision_in().fov_y(), beside),
        );
        assert!(
            (zoomed.0 / out.0 - PRECISION_ZOOM).abs() < 1e-3,
            "{out:?} {zoomed:?}"
        );
    }

    fn precision_in() -> Precision {
        let mut precision = Precision::default();
        precision.update(true, 1.0);
        precision
    }

    /// A gun whose mount cannot point at the target marks where its shot really lands, apart
    /// from the reticle: a fixed gun pointing ahead, the target high above.
    #[test]
    fn an_unreachable_target_gets_its_own_mark_where_the_mount_sends_the_shot() {
        let world = world(&[([0, 500, 1_050], [500, 500, 50])]);
        let eye = [0.0, 165.0, 0.0];
        let muzzle = Muzzle {
            mount: [0.0, 110.0, 10.0],
            at: [0.0, 110.0, 25.0],
            axis: Some([0.0, 0.0, 1.0]),
            swivels: false,
        };
        // The reticle 6 m up the wall 10 m ahead: 30° above the gun's mount.
        let (yaw, pitch) = aim::at(Some(&world), eye, [0.0, 700.0, 1_000.0]);
        let forward = Vec3::from(aim::unit(shooter_sim::weapons::aim(yaw, pitch)));
        let shot = aimed(&world, eye, Some(muzzle), yaw, pitch, OWNER, |_| true, []);
        assert_eq!(shot.reach, aim::Reach::Mount);
        let actual = sight(
            &world,
            shot.from,
            shot.direction(),
            RETICLE_RANGE_UNITS,
            OWNER,
            |_| true,
            [],
        );
        // Along the mount: on the wall level with the muzzle.
        assert!((actual.end[1] - 110.0).abs() < 1.0, "{:?}", actual.end);
        let camera = Follow::default().place(Some(&world), metres(eye), forward, 1.0 / 60.0);
        let reticle =
            Reticle::of(camera, forward, &shot, &actual).with_gun(camera, forward, &shot, &actual);
        let [(mark, kind)] = reticle.guns[..] else {
            panic!("{reticle:?}");
        };
        assert_eq!(kind, Mark::Unreachable);
        let (on_target, on_mark) = (
            screen(camera, forward, reticle.at),
            screen(camera, forward, mark),
        );
        assert!(on_mark.1 < on_target.1 - 0.1, "{on_target:?} {on_mark:?}");
    }
}
