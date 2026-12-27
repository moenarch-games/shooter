//! Reassembling a robot in the middle of a match. It shares the Workshop's camera, socket picking,
//! suggestions and preview, but only the match can change the build: every edit here is an order
//! to it, and the match goes on around the person.
//!
//! There are no modes. Pick a part from the bag and it shows where it goes: where the robot lost
//! one like it, else on the best free socket. Mount puts it there. Pick a part on the robot and
//! take it off. While the person has parts the robot lost, one press puts them all back, one
//! after the other.
use super::panels::{Type, centred, fitting, outline};
use super::*;
use crate::robots::draw::Ghost;
use shooter_sim::damage::PartDamage;
use shooter_sim::robot::RawMount;
use shooter_sim::salvage::{self, Rebuild, Salvage};

pub(super) const PAGE: usize = salvage::CAPACITY;
const NUMBERS: [KeyCode; PAGE] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
];

#[derive(Clone, Debug, Default)]
pub(super) struct Field {
    pub(super) sweep: Option<crate::camera::Sweep>,
    pub(super) nearby: Vec<Salvage>,
    incompatible: Vec<u16>,
    pub(super) selected: Option<u16>,
    page: usize,
    health: u16,
    damage: PartDamage,
    close: String,
    pending: Option<Rebuild>,
    pub(super) just_changed: bool,
    waiting: Option<Rebuild>,
    installing: Option<u8>,
    /// The build the person set out with, to put back what it lost.
    blueprint: Option<Assembly>,
    /// What it had that the robot has not: the part and where it was.
    pub(super) lost: Vec<(shooter_sim::robot::Part, Placement)>,
    /// The next lost part the person can put back, and whether they asked for all of them.
    back: Option<Rebuild>,
    putting_back: bool,
}

impl Field {
    // Carried items retain their number even after dropping an earlier one.
    // Nearby floor items follow the highest occupied bag position.
    fn card(&self, index: usize) -> usize {
        let Some(item) = self.nearby.get(index) else {
            return 0;
        };
        if item.carrier.is_some() {
            return usize::from(item.bag_slot);
        }
        let stored = self
            .nearby
            .iter()
            .take_while(|i| i.carrier.is_some())
            .count();
        let start = self.nearby[..stored]
            .last()
            .map_or(0, |i| usize::from(i.bag_slot) + 1);
        start + index - stored
    }

    fn at_card(&self, n: usize) -> Option<usize> {
        (0..self.nearby.len()).find(|&index| self.card(index) == self.page * PAGE + n)
    }

    fn pages(&self) -> usize {
        self.card(self.nearby.len().saturating_sub(1)) / PAGE + 1
    }

    fn carried(&self) -> usize {
        self.nearby.iter().filter(|i| i.carrier.is_some()).count()
    }
}

/// What `blueprint` has that `build` has not, each where it was: a part of the same type at the
/// same place counts, whatever its ID.
fn lost_parts(
    blueprint: &Assembly,
    build: &Assembly,
) -> Vec<(shooter_sim::robot::Part, Placement)> {
    let now = placements(build);
    placements(blueprint)
        .into_iter()
        .filter_map(|was| Some((*blueprint.part(was.part)?, was)))
        .filter(|(part, was)| {
            part.mount.is_some() && standing(build, &now, part.kind, was.centre).is_none()
        })
        .collect()
}

/// The part of `kind` at `centre` in `build` (placed as `now`).
fn standing(
    build: &Assembly,
    now: &[Placement],
    kind: PartTypeId,
    centre: [f32; 3],
) -> Option<PartId> {
    now.iter()
        .find(|placement| {
            Vec3::from(placement.centre).distance(Vec3::from(centre)) < 1.0
                && build
                    .part(placement.part)
                    .is_some_and(|part| part.kind == kind)
        })
        .map(|placement| placement.part)
}

/// Where the lost `part` of `blueprint` goes on `build` now: its old socket and turn, on the
/// part that stands where its parent stood.
fn old_place(
    blueprint: &Assembly,
    build: &Assembly,
    part: &shooter_sim::robot::Part,
) -> Option<Pin> {
    let mount = part.mount?;
    let parent = blueprint.part(mount.parent)?;
    let was = placements(blueprint)
        .into_iter()
        .find(|placement| placement.part == mount.parent)?;
    Some(Pin {
        part: standing(build, &placements(build), parent.kind, was.centre)?,
        socket: mount.socket,
        turn: Some(mount.orientation),
    })
}

pub(super) const fn raw_mount(part: PartId, socket: SocketId, turn: Orientation) -> RawMount {
    let (yaw, pitch, roll) = turn.raw();
    RawMount {
        parent: part.0,
        socket: socket.0,
        yaw,
        pitch,
        roll,
    }
}

/// Keep the camera boom outside the scenery. If a wall shortens it, try
/// lifting the eye over the same ground point, checking the ceiling too.
pub(super) fn unobstructed(
    world: &shooter_sim::physics::World,
    target: Vec3,
    desired: Vec3,
) -> Vec3 {
    let span = desired - target;
    let length = span.length();
    let clear = crate::camera::clear_reach(world, target, desired);
    if clear + 0.001 >= length {
        return desired;
    }
    let clipped = span.normalize_or(Vec3::Z) * clear.max(0.01);
    // A grazing wall should not pitch the camera up as soon as the
    // clearance margin kicks in. Ease into the full lift as it closes in.
    let margin = shooter_sim::aim::CAMERA_CLEARANCE_UNITS * METRES_PER_UNIT;
    let full = (length * length - clipped.length_squared()).max(0.).sqrt();
    let lift = full.min(2. * (length - clear - margin).max(0.));
    let raised = clipped + Vec3::Y * lift;
    let reach = crate::camera::clear_reach(world, target, target + raised);
    if reach > clipped.length() {
        target + raised.normalize_or(Vec3::Y) * reach
    } else {
        target + clipped
    }
}

pub(crate) struct FieldView {
    pub eye: Vec3,
    pub forward: Vec3,
    pub fov: f32,
    pub overlay: Vec<Item>,
    pub build: Assembly,
    pub highlight: Option<PartId>,
    pub ghost: Option<Ghost>,
}

impl Builder {
    pub(crate) fn sweep(&mut self, sweep: Option<crate::camera::Sweep>) {
        if let Some(field) = &mut self.field {
            field.sweep = sweep;
        }
    }

    /// Keep the arena renderer, world lighting, other fighters and simulation running.
    pub(crate) fn orbit(
        &mut self,
        frames: &mut crate::robots::Frames,
        world: Option<&shooter_sim::physics::World>,
        size: (u32, u32),
        seconds: f32,
    ) -> FieldView {
        self.size = size;
        self.seconds = seconds;
        let (build, pointed) = self.prepare_view(Some(frames), world);
        let cursor = self.cursor_ghost(pointed);
        self.hover = if self.fingers { None } else { self.target() };
        let mut painter = Painter {
            quads: Vec::new(),
            scale: self.scale(),
        };
        let project = |point: Vec3| self.camera.screen(point);
        if let Some(field) = &self.field {
            // Where the robot misses something.
            for (part, was) in &field.lost {
                let pinned = self.bench.hand == Some(part.kind);
                dotted_box(
                    &mut painter,
                    &project,
                    &placed_box(*was, frames.root()),
                    srgb(TEAL, if pinned { 0.9 } else { 0.45 }),
                );
            }
        }
        self.blueprint(&mut painter, &project);
        if self.bench.hand.is_some() {
            self.mount_targets(&mut painter, cursor.is_none());
        }
        if let Some(field) = &self.field {
            self.field_overlay(&mut painter, field);
        }
        // Off a target the pin is still the keyboard shortcut, but only
        // draw the part once. The floating model never enters the assembly.
        let mounted = self
            .proposal
            .as_ref()
            .filter(|p| cursor.is_none() && p.verdict.is_ok());
        if let Some(proposal) = mounted {
            // A ghost has no simulated body. Put it on the very same frame as the socket.
            let base = frames.bodies.len();
            frames.bodies.push((
                self.preview_frame.w_axis.truncate(),
                Quat::from_mat4(&self.preview_frame),
            ));
            frames.parts.push(crate::robots::frames::PartBodies {
                part: proposal.part.id,
                base,
                moving: Vec::new(),
            });
        }
        FieldView {
            eye: self.eye,
            forward: -self.camera.back,
            fov: 2. * self.camera.focal.recip().atan(),
            overlay: painter.quads,
            build: if cursor.is_some() {
                *self.bench.draft()
            } else {
                build
            },
            ghost: cursor.or_else(|| mounted.map(|p| Ghost::Mounted(p.part.id))),
            highlight: self.field_highlight(),
        }
    }

    /// Project the pointer back through the same lens used to pick sockets.
    /// Keep a small, constant screen size with the centre just clear of the tip.
    fn cursor_ghost(&self, pointed: Option<Spot>) -> Option<Ghost> {
        let kind = self.bench.hand?;
        let field = self.field.as_ref()?;
        if self.orbit.is_some()
            || (self.fingers && !self.dragging)
            || !self.field_stage().contains(self.pointer())
            || self.on_panel()
            || (pointed.is_some() && self.placeable())
        {
            return None;
        }
        let item = field
            .nearby
            .iter()
            .find(|item| Some(item.id) == field.selected)?;
        let camera = self.camera;
        let stage = self.field_stage();
        let size = stage
            .width
            .min(stage.height)
            .min(if self.compact() { 68. } else { 100. });
        let pointer = self.pointer();
        let centre = (pointer + Vec2::new(0.5, -0.35) * size).clamp(
            Vec2::new(stage.x, stage.y) + Vec2::splat(size * 0.5),
            Vec2::new(stage.x + stage.width, stage.y + stage.height) - Vec2::splat(size * 0.5),
        );
        let ray = camera.ray(centre * camera.scale);
        let depth = 0.35;
        let centre = camera.eye + ray * (depth / -ray.dot(camera.back));
        let width = size * 2. * depth / (camera.focal * self.units_high());
        let basis = Mat4::from_cols(
            camera.right.extend(0.),
            camera.up.extend(0.),
            camera.back.extend(0.),
            centre.extend(1.),
        );
        let turn = self.bench.turn;
        let angle = std::f32::consts::TAU / 65536.;
        let frame = basis
            * Mat4::from_scale(Vec3::splat(width))
            * Mat4::from_rotation_y(-0.55)
            * Mat4::from_rotation_z(-1.28)
            * Mat4::from_rotation_y(f32::from(turn.yaw) * angle)
            * Mat4::from_rotation_z(-f32::from(turn.pitch) * angle)
            * Mat4::from_rotation_x(f32::from(turn.roll) * angle);
        Some(Ghost::Cursor {
            kind,
            modification: item.modification,
            frame,
        })
    }

    /// The part lit on the robot: the one selected, else the one under the mouse.
    fn field_highlight(&self) -> Option<PartId> {
        if self.field.as_ref()?.installing.is_some() {
            return None;
        }
        let pointed = (self.orbit.is_none() && !self.fingers)
            .then(|| self.hovered_part())
            .flatten()
            // Keep the chassis paint visible behind the socket markers.
            .filter(|id| {
                self.bench.hand.is_none()
                    || self
                        .bench
                        .draft()
                        .part(*id)
                        .is_some_and(|part| part.mount.is_some())
            });
        pointed.or(self.bench.selected)
    }

    pub(crate) fn field(build: Assembly, close: String) -> Self {
        let mut builder = Self::new(build, Stage::Field);
        builder.field = Some(Field {
            close,
            ..Field::default()
        });
        builder.bench.selected = None;
        builder
    }

    /// The build to put lost parts back to.
    #[must_use]
    pub(crate) fn with_blueprint(mut self, blueprint: Option<Assembly>) -> Self {
        if let Some(field) = &mut self.field {
            field.blueprint = blueprint;
        }
        self
    }

    pub(crate) fn take_rebuild(&mut self) -> Option<Rebuild> {
        let field = self.field.as_mut()?;
        let order = field.pending.take()?;
        field.waiting = Some(order);
        Some(order)
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn sync_field(
        &mut self,
        build: Assembly,
        damage: PartDamage,
        nearby: Vec<Salvage>,
        opening: bool,
        installing: Option<u8>,
    ) {
        let changed = *self.bench.draft() != build;
        let removed = self.bench.draft().parts().len() > build.parts().len();
        if self.field.is_none() {
            return;
        }
        if changed {
            self.let_go();
            self.bench = Workbench::new(build);
            self.proposal = None;
            self.notice = None;
        }
        if installing.is_some() {
            self.let_go();
            self.notice = None;
        }
        let Some(field) = self.field.as_mut() else {
            return;
        };
        field.just_changed |= changed;
        field.installing = installing;
        if installing.is_some() {
            field.selected = None;
        }
        let mut refused = false;
        let mut dropped = false;
        if let Some(order) = field.waiting.take()
            && !changed
            && installing.is_none()
        {
            dropped = matches!(order, Rebuild::Discard(id)
                if !nearby.iter().any(|i| i.id == id && i.carrier.is_some()));
            refused = !dropped;
        }
        let new_item = nearby
            .iter()
            .position(|item| !field.nearby.iter().any(|old| old.id == item.id));
        // Floor expiry and distance change every tick. Only revalidate new
        // items or a changed robot, using the same pose as the pickup bar.
        field
            .incompatible
            .retain(|id| !changed && nearby.iter().any(|item| item.id == *id));
        for item in &nearby {
            if (changed || !field.nearby.iter().any(|old| old.id == item.id))
                && !fits_now(&build, &damage, item)
            {
                field.incompatible.push(item.id);
            }
        }
        field.health = damage.chassis_health(&build);
        field.damage = damage;
        field.nearby = nearby;
        field.page = field.page.min(field.pages() - 1);
        if changed || opening {
            field.lost = field
                .blueprint
                .map_or_else(Vec::new, |blueprint| lost_parts(&blueprint, &build));
        }
        field.back = field.blueprint.and_then(|blueprint| {
            field.nearby.iter().find_map(|item| {
                field
                    .lost
                    .iter()
                    .filter(|(part, _)| part.kind == item.kind)
                    .find_map(|(part, _)| {
                        let pin = old_place(&blueprint, &build, part)?;
                        let at = raw_mount(pin.part, pin.socket, pin.turn?);
                        salvage::mount_at(&build, &field.damage, item, at)?;
                        Some(Rebuild::Mount { item: item.id, at })
                    })
            })
        });
        let gone = !field.nearby.iter().any(|i| Some(i.id) == field.selected);
        let offer = opening && field.back.is_none();
        let stored = removed && new_item.is_some();
        // One after the other, each once the one before has locked in.
        let idle = field.installing.is_none() && field.pending.is_none();
        if field.putting_back && (refused || idle) {
            field.pending = field.back.filter(|_| !refused);
            field.putting_back = field.pending.is_some();
            if !field.putting_back && !refused {
                self.notice = Some("All back on".into());
                return;
            }
        }
        if dropped {
            field.selected = None;
            self.let_go();
            self.notice = Some("On the floor".into());
        } else if refused {
            self.notice = Some("That did not work: the part is gone or the mount is taken".into());
        } else if offer || stored {
            let at = if opening { 0 } else { new_item.unwrap_or(0) };
            field.page = field.card(at) / PAGE;
            self.field_select(at);
            if stored {
                // It came off here: the person says where it goes next.
                self.seek = false;
                self.pinned = None;
                self.notice = Some("In your bag. Pick a new place for it, or cancel".into());
            }
        } else if changed || gone {
            if changed && !removed {
                self.notice = Some("Mounted".into());
            }
            field.selected = None;
            if changed || self.bench.hand.is_some() {
                self.let_go();
            }
        }
    }

    pub(super) fn field_select(&mut self, index: usize) {
        self.let_go();
        let Some(field) = self.field.as_mut() else {
            return;
        };
        if field.installing.is_some() {
            return;
        }
        let item = field.nearby.get(index);
        field.just_changed = false;
        field.selected = item.map(|i| i.id);
        let kind = item.map(|i| i.kind);
        if let Some(item) = item {
            self.bench.take_with_mod(item.kind, item.modification);
        }
        self.bench.turn = Orientation::IDENTITY;
        self.bench.selected = None;
        self.auto = true;
        self.seek = kind.is_some();
        self.face_pin = true;
        self.fits_for = None;
        self.notice = None;
    }

    /// Where the robot lost a part like the one picked from the bag.
    pub(super) fn lost_place(&self) -> Option<Pin> {
        let field = self.field.as_ref()?;
        let item = field.nearby.iter().find(|i| Some(i.id) == field.selected)?;
        let blueprint = field.blueprint?;
        let build = self.bench.draft();
        field
            .lost
            .iter()
            .filter(|(part, _)| part.kind == item.kind)
            .find_map(|(part, _)| {
                let pin = old_place(&blueprint, build, part)?;
                let at = raw_mount(pin.part, pin.socket, pin.turn?);
                salvage::mount_at(build, &field.damage, item, at).map(|_| pin)
            })
    }

    pub(super) fn field_key(&mut self, code: KeyCode) -> Option<Action> {
        let field = self.field.as_mut()?;
        if let Some(n) = NUMBERS.iter().position(|k| *k == code) {
            let action = self.field_act(Target::Bag(n));
            self.dragging = false;
            return action;
        }
        match code {
            KeyCode::Escape => return Some(Action::Back),
            KeyCode::Enter if self.bench.hand.is_none() => return Some(Action::Back),
            KeyCode::Enter | KeyCode::KeyV if self.bench.hand.is_some() => {
                return self.act(Target::Place);
            }
            KeyCode::KeyV => return self.field_act(Target::PutBack),
            KeyCode::KeyC => return self.field_act(Target::TakeOff),
            KeyCode::KeyQ | KeyCode::KeyE if !field.nearby.is_empty() => {
                let len = field.nearby.len();
                let current = field
                    .nearby
                    .iter()
                    .position(|i| Some(i.id) == field.selected);
                let next = if code == KeyCode::KeyE {
                    current.map_or(0, |i| (i + 1) % len)
                } else {
                    (current.unwrap_or(0) + len - 1) % len
                };
                field.page = field.card(next) / PAGE;
                self.field_select(next);
            }
            KeyCode::KeyT => return self.field_act(Target::Discard),
            KeyCode::Tab => return self.field_act(Target::Page),
            KeyCode::KeyR | KeyCode::KeyY | KeyCode::KeyF if self.bench.hand.is_some() => {
                let axis = match code {
                    KeyCode::KeyR => Axis::Yaw,
                    KeyCode::KeyY => Axis::Pitch,
                    _ => Axis::Roll,
                };
                self.act(Target::Rotate(axis, if self.shift { -1 } else { 1 }));
            }
            KeyCode::ArrowLeft => self.turn_view(Vec2::new(-22.0, 0.0) * self.density),
            KeyCode::ArrowRight => self.turn_view(Vec2::new(22.0, 0.0) * self.density),
            _ => (),
        }
        None
    }

    /// Does what a button of the live rebuild says.
    pub(super) fn field_act(&mut self, target: Target) -> Option<Action> {
        let over = self.hovered_part().filter(|_| !self.fingers);
        let field = self.field.as_mut()?;
        if target == Target::Leave {
            return Some(Action::Back);
        }
        if field.installing.is_some() {
            return None;
        }
        field.putting_back = false;
        match target {
            Target::Bag(n) => {
                let index = field.at_card(n).unwrap_or(usize::MAX);
                self.field_select(index);
                self.dragging = self.bench.hand.is_some();
            }
            Target::Page => {
                field.page = (field.page + 1) % field.pages();
                self.field_select(usize::MAX);
            }
            Target::Discard => {
                let item = field.nearby.iter().find(|i| Some(i.id) == field.selected)?;
                if item.carrier.is_some() {
                    field.pending = Some(Rebuild::Discard(item.id));
                } else {
                    self.notice = Some("That part is already on the floor".into());
                }
            }
            Target::PutBack => {
                if field.back.is_some() {
                    field.putting_back = true;
                    self.let_go();
                    self.notice = None;
                }
            }
            Target::TakeOff => {
                let Some(id) = self.bench.selected.or(over) else {
                    self.notice = Some("Pick a part of the robot first".into());
                    return None;
                };
                if field.carried() >= PAGE {
                    self.notice = Some("Your bag is full: drop something first".into());
                    return None;
                }
                if salvage::detach(self.bench.draft(), &field.damage, id).is_none() {
                    let root = self.bench.draft().part(id)?.mount.is_none();
                    self.notice = Some(
                        if root {
                            "The main chassis stays on: it is the robot"
                        } else {
                            "Take off what hangs from it first"
                        }
                        .into(),
                    );
                    return None;
                }
                field.pending = Some(Rebuild::Store(id));
                self.notice = None;
            }
            _ => {}
        }
        None
    }

    /// Asks the match to mount the picked part where it is previewed.
    pub(super) fn order_mount(&mut self, proposal: &Proposal) -> bool {
        if let Err(error) = proposal.verdict {
            self.notice = Some(describe(self.bench.draft(), error, None));
            return false;
        }
        let (Some(field), Some(mount)) = (self.field.as_mut(), proposal.part.mount) else {
            return false;
        };
        let Some(item) = field.selected.filter(|_| field.installing.is_none()) else {
            return false;
        };
        field.pending = Some(Rebuild::Mount {
            item,
            at: raw_mount(mount.parent, mount.socket, mount.orientation),
        });
        self.notice = None;
        true
    }

    #[allow(clippy::cast_precision_loss)]
    fn field_width(&self) -> f32 {
        self.size.0 as f32 / self.scale()
    }

    /// The bag's `n`th place: along the bottom, or on a low screen in two columns under the right
    /// thumb.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn field_card(&self, n: usize) -> Rect {
        let width = self.field_width();
        if self.compact() {
            let left = width - self.insets[1] * width - 2.0 * 94.0 - 4.0;
            return Rect::new(
                left + (n % 2) as f32 * 94.0,
                50.0 + (n / 2) as f32 * 70.0,
                88.0,
                64.0,
            );
        }
        let step = ((width - 24.) / 6.).min(181.);
        Rect::new(
            width / 2. + (n as f32 - 3.) * step + 3.,
            618.,
            step - 6.,
            86.,
        )
    }

    /// What can be done now, the main thing first.
    fn field_actions(&self) -> Vec<Target> {
        let Some(field) = &self.field else {
            return Vec::new();
        };
        if field.installing.is_some() || field.putting_back {
            return Vec::new();
        }
        if self.bench.hand.is_some() {
            let mut actions = vec![
                Target::Place,
                Target::Rotate(Axis::Yaw, 1),
                Target::Rotate(Axis::Pitch, 1),
            ];
            if !self.compact() {
                actions.push(Target::Rotate(Axis::Roll, 1));
            }
            actions.extend([Target::Discard, Target::Cancel]);
            return actions;
        }
        if self.bench.selected.is_some() {
            return vec![Target::TakeOff, Target::Cancel];
        }
        field.back.map_or_else(Vec::new, |_| vec![Target::PutBack])
    }

    fn field_exit(&self) -> Rect {
        let width = self.field_width();
        if self.compact() {
            Rect::new(width - self.insets[1] * width - 98.0, 4.0, 92.0, 40.0)
        } else {
            Rect::new(width - 184., 16., 168., 44.)
        }
    }

    pub(super) fn field_targets(&self) -> Vec<(Rect, Target)> {
        let Some(field) = &self.field else {
            return Vec::new();
        };
        let mut targets = vec![(self.field_exit(), Target::Leave)];
        targets.extend((0..PAGE).map(|n| (self.field_card(n), Target::Bag(n))));
        let exit = self.field_exit();
        if field.pages() > 1 {
            targets.push((
                Rect {
                    x: exit.x - 100.0,
                    width: 92.0,
                    ..exit
                },
                Target::Page,
            ));
        }
        let actions = self.field_actions();
        let first = self.field_card(0);
        let last = self.field_card(PAGE - 1);
        if self.compact() {
            // Under the bag, two a row, the main one across.
            let half = first.width;
            let full = last.x + last.width - first.x;
            let mut at = (first.x, last.y + last.height + 6.0);
            let odd = actions.len() % 2 == 1;
            for (index, target) in actions.into_iter().enumerate() {
                let wide = index == 0 && odd;
                targets.push((
                    Rect::new(at.0, at.1, if wide { full } else { half }, 39.0),
                    target,
                ));
                if wide || at.0 > first.x {
                    at = (first.x, at.1 + 44.0);
                } else {
                    at.0 = last.x;
                }
            }
            return targets;
        }
        let widths: Vec<f32> = actions
            .iter()
            .map(|target| match target {
                Target::PutBack => 280.0,
                Target::Place | Target::TakeOff => 150.0,
                _ => 112.0,
            })
            .collect();
        #[allow(clippy::cast_precision_loss)]
        let whole = widths.iter().sum::<f32>() + 8.0 * (widths.len().max(1) - 1) as f32;
        let mut x = (self.field_width() - whole) / 2.0;
        for (target, width) in actions.into_iter().zip(widths) {
            targets.push((Rect::new(x, 562.0, width, 46.0), target));
            x += width + 8.0;
        }
        targets
    }

    pub(super) fn field_covers(&self) -> Vec<Rect> {
        let top = if self.compact() { 46.0 } else { 62.0 };
        self.field_targets()
            .into_iter()
            .map(|(rect, _)| rect)
            .chain([Rect::new(0.0, 0.0, self.field_width(), top)])
            .collect()
    }

    /// The room the robot has: beside the move stick on a low screen.
    pub(super) fn field_stage(&self) -> Rect {
        let width = self.field_width();
        if self.compact() {
            let left = if self.fingers { width * 0.2 } else { 0.0 };
            let right = self.field_card(0).x;
            Rect::new(left, 48.0, right - left, self.units_high() - 48.0)
        } else {
            Rect::new(0.0, 64.0, width, 490.0)
        }
    }

    fn field_overlay(&self, p: &mut Painter, field: &Field) {
        let text = self.text_sizes();
        let compact = self.compact();
        let bg = srgb(GRAPHITE, 0.94);
        let width = self.field_width();

        // Top left: what this is, the core's health and what the robot misses.
        let left = self.insets[0] * width + if compact { 8.0 } else { 16.0 };
        let title = Rect::new(
            left,
            if compact { 4.0 } else { 16.0 },
            if compact { 190.0 } else { 300.0 },
            if compact { 40.0 } else { 44.0 },
        );
        p.round_rect(title.x, title.y, title.width, title.height, 8., bg);
        let middle = title.y + (title.height - 7.0 * text.body) / 2.0;
        p.text(
            title.x + 12.0,
            middle,
            text.body,
            "Reassemble",
            srgb(PALE, 1.),
        );
        p.text_right(
            title.x + title.width - 12.0,
            middle,
            text.body,
            &format!("{} HP", field.health),
            srgb(if field.health < 80 { RED } else { OLIVE }, 1.),
        );
        if !field.lost.is_empty() {
            let mut names: Vec<(String, usize)> = Vec::new();
            for name in field
                .lost
                .iter()
                .filter_map(|(part, _)| BETA.part_type(part.kind).map(part_name))
            {
                match names.iter_mut().find(|(seen, _)| *seen == name) {
                    Some((_, count)) => *count += 1,
                    None => names.push((name, 1)),
                }
            }
            let list: Vec<_> = names
                .into_iter()
                .map(|(name, count)| {
                    if count > 1 {
                        format!("{count} x {name}")
                    } else {
                        name
                    }
                })
                .collect();
            let line = format!("Lost: {}", list.join(", "));
            let most = if compact { 190.0 } else { 420.0 };
            p.label(
                title.x + 2.0,
                title.y + title.height + 8.0,
                fitting(p, text.small, most, &line),
                &line,
                srgb(TEAL, 1.),
            );
        }

        for (rect, target) in self.field_targets() {
            match target {
                Target::Bag(n) => self.bag_card(p, field, text, rect, n),
                Target::Leave => {
                    self.press_button(p, text, rect, target, "Done", &field.close, Look::Strong);
                }
                Target::Page => {
                    let label = format!("{} of {}", field.page + 1, field.pages());
                    self.press_button(p, text, rect, target, &label, "Tab", Look::Plain);
                }
                other => {
                    let (label, key) = self.action_label(other);
                    let look = match other {
                        Target::Place if !self.placeable() => Look::Off,
                        Target::Place | Target::TakeOff | Target::PutBack => Look::Strong,
                        _ => Look::Plain,
                    };
                    self.press_button(p, text, rect, target, label, key, look);
                }
            }
        }

        let stage = self.field_stage();
        if let Some(remaining) = field.installing {
            let progress = 1. - f32::from(remaining) / f32::from(salvage::INSTALL_TICKS);
            let wide = 260.0_f32.min(stage.width - 24.0);
            let x = stage.x + (stage.width - wide) / 2.0;
            let y = stage.y + stage.height - 52.0;
            p.round_rect(x, y, wide, 40.0, 8., bg);
            p.text(
                x + 12.0,
                y + 9.0,
                text.small,
                "Locking it in",
                srgb(PALE, 1.),
            );
            p.pill(
                x + 12.0,
                y + 27.0,
                wide - 24.0,
                5.0,
                progress,
                (srgb(STEEL, 1.), srgb(TEAL, 1.)),
            );
            return;
        }
        if let Some((note, tone)) = self.field_note(field) {
            pill(p, text, stage, &note, tone);
        }
    }

    /// What to say over the robot's feet.
    fn field_note(&self, field: &Field) -> Option<(String, u32)> {
        if let Some(notice) = &self.notice {
            return Some((notice.clone(), ORANGE));
        }
        if self.bench.hand.is_some() {
            if let Some(proposal) = &self.proposal {
                let error = proposal.verdict.err()?;
                return Some((describe(self.bench.draft(), error, None), RED));
            }
            return Some(if self.fits.iter().any(|fits| *fits) {
                ("Pick one of the lit places".to_owned(), MUTED)
            } else {
                (
                    "It fits nowhere now. Turn it, or take something off".to_owned(),
                    RED,
                )
            });
        }
        if let Some(part) = self
            .bench
            .selected
            .and_then(|id| self.bench.draft().part(id))
        {
            let kind = BETA.part_type(part.kind)?;
            let index = self
                .bench
                .draft()
                .parts()
                .iter()
                .position(|other| other.id == part.id)?;
            let health = field.damage.health().get(index)?;
            let line = format!("{}: {health} of {} HP", part_name(kind), kind.health);
            return Some((line, MUTED));
        }
        if field.nearby.is_empty() {
            return Some((
                "Nothing in your bag. Pick a part of the robot to take it off".to_owned(),
                MUTED,
            ));
        }
        (field.back.is_none()).then(|| {
            (
                "Pick a part from your bag to mount it, or one of the robot to take it off"
                    .to_owned(),
                MUTED,
            )
        })
    }

    /// A place in the bag: the part's picture, name and health, and whether it lies on the floor.
    fn bag_card(&self, p: &mut Painter, field: &Field, text: Type, r: Rect, n: usize) {
        let compact = self.compact();
        let item = field.at_card(n).map(|i| &field.nearby[i]);
        let selected = item.is_some_and(|i| Some(i.id) == field.selected);
        let lit = selected || (item.is_some() && self.hovered() == Some(Target::Bag(n)));
        p.round_rect(
            r.x,
            r.y,
            r.width,
            r.height,
            8.,
            if lit {
                srgb(STEEL, 0.98)
            } else {
                srgb(GRAPHITE, if item.is_some() { 0.94 } else { 0.55 })
            },
        );
        if selected {
            outline(p, r, 2.0, srgb(ORANGE, 1.));
        }
        if !self.fingers {
            p.text(
                r.x + 8.,
                r.y + 7.,
                text.small,
                &format!("{}", n + 1),
                srgb(MUTED, 1.),
            );
        }
        let Some((item, part)) = item.and_then(|item| Some((item, BETA.part_type(item.kind)?)))
        else {
            return;
        };
        let fits = !field.incompatible.contains(&item.id);
        let label = 8.0 * text.small;
        self.picture(
            p,
            Rect::new(
                r.x + 6.0,
                r.y + 4.0,
                r.width - 12.0,
                r.height - label - 14.0,
            ),
            part.key,
            if fits { 1.0 } else { 0.4 },
        );
        let wanted = field.lost.iter().any(|(lost, _)| lost.kind == item.kind);
        let (tag, tone) = match (item.carrier.is_some(), wanted) {
            (_, true) => (Some("Lost"), TEAL),
            (false, _) => (Some("Floor"), MUTED),
            (true, _) => (None, MUTED),
        };
        if let Some(tag) = tag {
            p.text_right(
                r.x + r.width - 7.,
                r.y + 7.,
                text.small * if compact { 0.85 } else { 1.0 },
                tag,
                srgb(tone, 1.),
            );
        }
        centred(
            p,
            r.x + r.width / 2.0,
            r.y + r.height - label - 7.0,
            text.small,
            r.width - 8.0,
            &part_name(part),
            srgb(if fits { PALE } else { MUTED }, 1.),
        );
        let hp = f32::from(item.health) / f32::from(part.health.max(1));
        p.pill(
            r.x + 8.,
            r.y + r.height - 7.,
            r.width - 16.,
            3.,
            hp,
            (
                srgb(STEEL, 1.),
                srgb(if hp < 0.5 { RED } else { OLIVE }, 1.),
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::robots::Frames;
    use shooter_sim::{
        Arena, MapId, Piece, physics::Vec3i, robot::STANDARD, scenarios::SalvageScene,
    };

    #[test]
    fn numbers_and_clicks_use_the_same_slots_after_a_gap() {
        let mut b = Builder::field(STANDARD, "G".into());
        let mut items = SalvageScene::of(MapId::DEFAULT).items();
        items[0].carrier = Some(0);
        items[0].bag_slot = 2;
        let laser = items[0].kind;
        let rail = items[1].kind;
        b.sync_field(STANDARD, PartDamage::fresh(&STANDARD), items, true, None);
        b.key(KeyCode::Digit1);
        assert_eq!(b.bench.hand, None);
        b.key(KeyCode::Digit3);
        assert_eq!(b.bench.hand, Some(laser));
        b.key(KeyCode::KeyE);
        assert_eq!(b.bench.hand, Some(rail));
        let card = b.field_card(2);
        b.cursor_moved(card.x + 10., card.y + 10.);
        b.mouse(false, true);
        assert_eq!(b.bench.hand, Some(laser));
    }

    #[test]
    fn orbit_lifts_at_a_wall_and_preserves_a_clear_view() {
        let arena = Arena {
            pieces: vec![Piece::Block {
                center: Vec3i::new(0, 200, -175),
                half: Vec3i::new(500, 200, 25),
            }],
            ..Arena::greybox()
        };
        let world = arena.build_world(Vec3i::new(0, 0, 0)).unwrap();
        let target = Vec3::new(0., 1.4, 0.);
        let open = target + Vec3::Z * 3.;
        assert_eq!(unobstructed(&world, target, open), open);
        let clipped = unobstructed(&world, target, target - Vec3::Z * 3.);
        assert!(clipped.z > -1.5 && clipped.z < 0.);
        assert!(clipped.y > target.y && clipped.distance(target) > 2.8);
        let grazing = unobstructed(&world, target, target - Vec3::Z * 1.51);
        assert!(
            grazing.y - target.y < 0.05,
            "a small zoom must not swing overhead"
        );
    }

    fn live_frames() -> Frames {
        Frames {
            build: STANDARD,
            installing: None,
            lost: 0,
            center: Vec3::new(7., 1., -5.),
            bodies: vec![(Vec3::new(7., 1.2, -5.), Quat::from_rotation_y(0.35))],
            parts: vec![],
        }
    }

    #[test]
    fn orbit_fills_the_free_stage_and_zoom_separates_the_targets() {
        for size in [(1280, 720), (915, 412)] {
            let mut b = Builder::field(STANDARD, "G".into());
            b.sync_field(
                STANDARD,
                PartDamage::fresh(&STANDARD),
                SalvageScene::of(MapId::DEFAULT).items(),
                true,
                None,
            );
            b.orbit(&mut live_frames(), None, size, 0.);
            let stage = b.field_stage();
            let mut top = stage.y + stage.height;
            let mut bottom = stage.y;
            for corner in b.parts.iter().flat_map(PartBox::corners) {
                let at = b.camera.screen(corner).unwrap();
                assert!(stage.contains(at), "{at:?} outside {stage:?}");
                top = top.min(at.y);
                bottom = bottom.max(at.y);
            }
            assert!(bottom - top > stage.height * 0.85);
            let mut lit = b.spots.iter().filter(|s| s.visible && s.fits);
            let (a, c) = (*lit.next().unwrap(), *lit.next().unwrap());
            b.wheel(2.);
            b.orbit(&mut live_frames(), None, size, 0.);
            let projected = |s: Spot| b.spot(s.part, s.socket).unwrap().at;
            assert!(projected(a).distance(projected(c)) > a.at.distance(c.at));
        }
    }

    #[test]
    fn only_visible_fits_light_up_and_nearest_wins_even_over_a_blocked_cell() {
        let mut builder = Builder::field(STANDARD, "G".into());
        let items = SalvageScene::of(MapId::DEFAULT).items();
        builder.sync_field(STANDARD, PartDamage::fresh(&STANDARD), items, true, None);
        builder.cursor_moved(210., 280.);
        let view = builder.orbit(&mut live_frames(), None, (1280, 720), 0.);
        let markers: Vec<_> = view
            .overlay
            .iter()
            .filter_map(|item| match item {
                Item::Rect {
                    position,
                    size,
                    color,
                    ..
                } if *color == srgb(TEAL, 1.) => Some(*position + *size * 0.5),
                _ => None,
            })
            .collect();
        let lit: Vec<_> = builder
            .spots
            .iter()
            .filter(|spot| spot.fits && spot.visible)
            .copied()
            .collect();
        assert!(lit.len() >= 2);
        // A hidden cell can project onto the same pixel as a visible
        // one. Check one marker per visible fit, in drawing order.
        assert_eq!(markers.len(), lit.len());
        for (marker, spot) in markers.iter().zip(&lit) {
            assert!(marker.distance(spot.at) < 1.);
        }
        // As the view turns, an occupied cell can project closer than
        // the part that fits. The lit target still owns the click.
        let mut blocked = lit[0];
        blocked.fits = false;
        let mut available = lit[1];
        available.at = blocked.at + Vec2::X * 18.;
        let mut hidden = available;
        hidden.at = blocked.at;
        hidden.visible = false;
        builder.spots = vec![blocked, hidden, available];
        builder.put_pointer(blocked.at);
        let picked = builder.pick().unwrap();
        assert_eq!(picked.at, available.at);
        assert!(picked.visible && picked.fits);
    }

    #[test]
    fn the_live_preview_marks_the_extra_socket_of_a_heavy_mod() {
        use shooter_sim::robot::{LONG_BARREL, parts::CHASSIS_L};
        let build = shooter_sim::mechanics::fixtures::biped();
        let mut b = Builder::field(build, "G".into());
        let mut laser = SalvageScene::of(MapId::DEFAULT).items()[0];
        laser.modification = Some(LONG_BARREL);
        b.sync_field(build, PartDamage::fresh(&build), vec![laser], true, None);
        let mut frames = live_frames();
        frames.build = build;
        b.look_from(0.45, 0.2);
        b.orbit(&mut frames.clone(), None, (1280, 720), 0.);
        let socket = CHASSIS_L
            .socket(shooter_sim::robot::Face::PosX, 1, 1)
            .unwrap();
        assert!(b.point_at(PartId(0), socket));
        let view = b.orbit(&mut frames, None, (1280, 720), 0.);
        let p = b.proposal().unwrap();
        assert_eq!(p.part.modification, laser.modification);
        assert_eq!(p.footprint.len(), 2);
        let other = *p.footprint.iter().find(|&&id| id != socket).unwrap();
        let at = b.spot(PartId(0), other).unwrap().at;
        assert!(view.overlay.iter().any(|item| matches!(item,
            Item::Rect {position, size, color, ..} if *color == srgb(ORANGE, 1.)
                && (*position + *size * 0.5).distance(at) < 8.
        )));
        assert_eq!(view.build, p.verdict.unwrap());
        assert_eq!(b.bench.draft(), &build);
    }

    #[test]
    fn cursor_follows_the_scaled_window_and_snaps_before_a_single_click() {
        let mut builder = Builder::field(STANDARD, "G".into());
        let items = SalvageScene::of(MapId::DEFAULT).items();
        let kind = items[1].kind;
        let id = items[1].id;
        builder.sync_field(STANDARD, PartDamage::fresh(&STANDARD), items, true, None);
        builder.resize(1920, 1080);
        builder.key(KeyCode::Digit2);
        let mut previous = None;
        for x in [300., 450.] {
            builder.cursor_moved(x, 420.);
            let mut frames = live_frames();
            let view = builder.orbit(&mut frames, None, (1280, 720), 0.);
            let Some(Ghost::Cursor {
                kind: held, frame, ..
            }) = view.ghost
            else {
                panic!("a free part follows the pointer");
            };
            assert_eq!(held, kind);
            let centre = builder.camera.screen(frame.w_axis.truncate()).unwrap();
            let offset = centre - builder.pointer();
            assert!(offset.length() < 80.);
            if let Some(last) = previous {
                assert!(offset.distance(last) < 0.01);
            }
            previous = Some(offset);
            assert!(frames.parts.is_empty());
            assert_eq!(view.build, STANDARD);
            assert!(builder.take_rebuild().is_none());
        }

        let spot = builder
            .spots
            .iter()
            .filter(|s| s.visible && s.fits)
            .min_by(|a, b| a.at.x.total_cmp(&b.at.x))
            .copied()
            .unwrap();
        // Just beyond the original 14-unit snap radius, away from other targets.
        builder.put_pointer(spot.at - Vec2::X * 21.);
        let view = builder.orbit(&mut live_frames(), None, (1280, 720), 0.);
        assert!(matches!(view.ghost, Some(Ghost::Mounted(_))));
        let mount = builder.proposal().unwrap().part.mount.unwrap();
        assert_eq!((mount.parent, mount.socket), (spot.part, spot.socket));
        assert!(builder.take_rebuild().is_none());
        builder.mouse(false, true);
        builder.mouse(false, false);
        assert_eq!(
            builder.take_rebuild(),
            Some(Rebuild::Mount {
                item: id,
                at: raw_mount(mount.parent, mount.socket, mount.orientation),
            })
        );
        assert!(builder.take_rebuild().is_none());
        assert_eq!(*builder.bench.draft(), STANDARD);
    }

    #[test]
    fn a_free_ghost_keeps_the_keyboard_suggestion_and_cancels_without_an_order() {
        let mut builder = Builder::field(STANDARD, "G".into());
        let items = SalvageScene::of(MapId::DEFAULT).items();
        builder.sync_field(STANDARD, PartDamage::fresh(&STANDARD), items, true, None);
        builder.cursor_moved(320., 300.);
        let show = |b: &mut Builder| b.orbit(&mut live_frames(), None, (1280, 720), 0.);
        assert!(matches!(
            show(&mut builder).ghost,
            Some(Ghost::Cursor { .. })
        ));
        builder.mouse(true, true);
        builder.mouse(true, false);
        assert!(show(&mut builder).ghost.is_none());
        assert!(builder.take_rebuild().is_none());

        builder.key(KeyCode::Digit1);
        assert!(matches!(
            show(&mut builder).ghost,
            Some(Ghost::Cursor { .. })
        ));
        let pin = builder.pinned.unwrap();
        builder.key(KeyCode::KeyV);
        let Some(Rebuild::Mount { at, .. }) = builder.take_rebuild() else {
            panic!("keyboard mounts the suggestion")
        };
        assert_eq!((at.parent, at.socket), (pin.part.0, pin.socket.0));
    }

    #[test]
    fn orbit_then_drag_a_card_to_a_live_socket() {
        let mut builder = Builder::field(STANDARD, "G".into());
        let items = SalvageScene::of(MapId::GreyboxYard).items();
        let selected = items[1].id;
        builder.sync_field(STANDARD, PartDamage::fresh(&STANDARD), items, true, None);
        let mut frames = live_frames();
        let before = builder.orbit(&mut frames, None, (1280, 720), 0.0);
        builder.cursor_moved(40., 200.);
        builder.mouse(true, true);
        builder.cursor_moved(112., 220.);
        builder.mouse(true, false);
        let after = builder.orbit(&mut frames, None, (1280, 720), 0.0);
        assert!(before.eye.distance(after.eye) > 0.5);
        assert!(after.eye.distance(frames.center) < 5.);
        // An installed part stays identifiable even with a loose part in hand.
        let installed = builder
            .parts
            .iter()
            .filter(|part| part.part != PartId(0))
            .find_map(|part| {
                let at = builder.camera.screen(part.centre)?;
                Some((part.part, at))
            })
            .unwrap();
        builder.put_pointer(installed.1);
        let hover = builder.orbit(&mut frames.clone(), None, (1280, 720), 0.0);
        assert_eq!(hover.highlight, Some(installed.0));
        assert!(builder.take_rebuild().is_none());
        let card = builder.field_card(1);
        builder.cursor_moved(card.x + 10., card.y + 10.);
        builder.mouse(false, true);
        builder.orbit(&mut frames, None, (1280, 720), 0.0);
        assert!(builder.point_at_a_fitting_socket());
        let spot = builder.pick().unwrap();
        let preview = builder.orbit(&mut frames.clone(), None, (1280, 720), 0.0);
        let Some(Ghost::Mounted(ghost)) = preview.ghost else {
            panic!("socket previews the loose part");
        };
        assert!(preview.build.part(ghost).is_some());
        assert!(builder.bench.draft().part(ghost).is_none());
        assert!(builder.take_rebuild().is_none());
        builder.mouse(false, false);
        let Some(Rebuild::Mount { item, at }) = builder.take_rebuild() else {
            panic!("missing mount")
        };
        assert_eq!(
            (item, at.parent, at.socket),
            (selected, spot.part.0, spot.socket.0)
        );
        assert_eq!(builder.take_rebuild(), None);
        assert_eq!(*builder.bench.draft(), STANDARD);
    }

    /// A gun off in the bag goes back on its old mount by itself, and one press puts everything
    /// lost back, one part after the other.
    #[test]
    fn lost_parts_go_back_where_they_were() {
        let blueprint = STANDARD;
        let mut candidate = STANDARD.candidate();
        candidate.parts.retain(|part| part.id != 7 && part.id != 10);
        let build = BETA.validate(&candidate).unwrap();
        let mut items = SalvageScene::of(MapId::GreyboxYard).items();
        for (slot, id) in [(0_u8, 7_u8), (1, 10)] {
            let item = &mut items[usize::from(slot)];
            item.kind = STANDARD.part(PartId(id)).unwrap().kind;
            item.modification = None;
            item.health = 40;
            item.carrier = Some(0);
            item.bag_slot = slot;
        }
        items.truncate(2);
        let mut b = Builder::field(build, "G".into()).with_blueprint(Some(blueprint));
        let damage = PartDamage::fresh(&build);
        b.sync_field(build, damage, items.clone(), true, None);
        assert_eq!(b.bench.hand, None, "putting back comes first");
        assert_eq!(b.field_actions(), [Target::PutBack]);
        let old = |id| {
            let mount = STANDARD.part(PartId(id)).unwrap().mount.unwrap();
            raw_mount(mount.parent, mount.socket, mount.orientation)
        };
        // One picked by hand shows on its old mount.
        b.key(KeyCode::Digit2);
        b.refresh_fits(&sockets(&build));
        let pin = b.pinned.unwrap();
        assert_eq!(raw_mount(pin.part, pin.socket, pin.turn.unwrap()), old(10));
        b.act(Target::Cancel);
        // All of them: one order, then the next once it is on.
        b.key(KeyCode::KeyV);
        b.sync_field(build, damage, items.clone(), false, None);
        let Some(Rebuild::Mount { item, at }) = b.take_rebuild() else {
            panic!("the first part is ordered")
        };
        assert_eq!((item, at), (items[0].id, old(7)));
        b.sync_field(build, damage, items[1..].to_vec(), false, Some(20));
        assert_eq!(b.take_rebuild(), None, "it locks in first");
        let mut candidate = STANDARD.candidate();
        candidate.parts.retain(|part| part.id != 10);
        let next = BETA.validate(&candidate).unwrap();
        b.sync_field(
            next,
            PartDamage::fresh(&next),
            items[1..].to_vec(),
            false,
            None,
        );
        let Some(Rebuild::Mount { item, at }) = b.take_rebuild() else {
            panic!("then the second")
        };
        assert_eq!((item, at), (items[1].id, old(10)));
        b.sync_field(
            STANDARD,
            PartDamage::fresh(&STANDARD),
            Vec::new(),
            false,
            None,
        );
        assert_eq!(b.take_rebuild(), None);
        assert!(b.field_actions().is_empty());
    }

    /// Without modes: a part of the robot is picked and taken off, from a finger or a key.
    #[test]
    fn a_picked_part_of_the_robot_comes_off_into_the_bag() {
        let mut b = Builder::field(STANDARD, "G".into()).with_look(None, true);
        b.sync_field(
            STANDARD,
            PartDamage::fresh(&STANDARD),
            Vec::new(),
            true,
            None,
        );
        b.select(PartId(10));
        assert_eq!(b.field_actions(), [Target::TakeOff, Target::Cancel]);
        b.act(Target::TakeOff);
        assert_eq!(b.take_rebuild(), Some(Rebuild::Store(PartId(10))));
        b.sync_field(
            STANDARD,
            PartDamage::fresh(&STANDARD),
            Vec::new(),
            false,
            None,
        );
        b.select(PartId(0));
        b.key(KeyCode::KeyC);
        assert_eq!(b.take_rebuild(), None);
        assert!(b.notice.unwrap().contains("stays on"));
    }
}
