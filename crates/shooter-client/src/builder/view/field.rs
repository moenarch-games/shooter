//! Live refitting shares the Workshop camera, socket picking and ghost preview.
//! Only the match can change the build. The bar lists carried and nearby parts.
use super::*;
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
    detach: bool,
    waiting: Option<Rebuild>,
    installing: Option<u8>,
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
    let lift = (length * length - clipped.length_squared()).max(0.).sqrt();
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
    pub ghost: Option<PartId>,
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
    ) -> FieldView {
        self.size = size;
        let build = self.prepare_view(Some(frames), world);
        let mut painter = Painter {
            quads: Vec::new(),
            scale: self.scale(),
        };
        self.blueprint(&mut painter, &|point| self.camera.screen(point));
        if let Some(field) = &self.field {
            self.field_overlay(&mut painter, field);
        }
        let ghost = self.proposal.as_ref().filter(|p| p.verdict.is_ok());
        if let Some(proposal) = ghost {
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
            build,
            ghost: ghost.map(|p| p.part.id),
            highlight: self.field_hover(),
        }
    }

    fn field_hover(&self) -> Option<PartId> {
        if self.orbit.is_some() || self.field.as_ref()?.installing.is_some() {
            return None;
        }
        let id = self.hovered_part()?;
        // Keep the chassis paint visible behind the socket markers.
        (self.bench.hand.is_none() || self.bench.draft().part(id)?.mount.is_some()).then_some(id)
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

    pub(crate) fn take_rebuild(&mut self) -> Option<Rebuild> {
        let field = self.field.as_mut()?;
        let order = field.pending.take()?;
        field.waiting = Some(order);
        Some(order)
    }

    pub(crate) fn sync_field(
        &mut self,
        build: Assembly,
        damage: PartDamage,
        nearby: Vec<Salvage>,
        opening: bool,
        installing: Option<u8>,
    ) {
        let Some(field) = self.field.as_mut() else {
            return;
        };
        let changed = *self.bench.draft() != build;
        let removed = self.bench.draft().parts().len() > build.parts().len();
        field.just_changed |= changed;
        if changed {
            self.bench = Workbench::new(build);
            self.bench.selected = None;
            self.proposal = None;
            self.notice = None;
        }

        field.installing = installing;
        if installing.is_some() {
            self.notice = None;
            self.bench.hand = None;
            field.selected = None;
        }
        if let Some(order) = field.waiting.take()
            && !changed
            && installing.is_none()
        {
            if let Rebuild::Discard(id) = order
                && !nearby.iter().any(|i| i.id == id && i.carrier.is_some())
            {
                field.selected = None;
                self.bench.hand = None;
                self.notice = Some("Part dropped".into());
            } else {
                self.notice = Some("Part unavailable or mount refused".into());
            }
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
        if opening || (removed && new_item.is_some()) {
            let at = if opening { 0 } else { new_item.unwrap_or(0) };
            field.page = field.card(at) / PAGE;
            self.field_select(at);
            if removed {
                if let Some(field) = &mut self.field {
                    field.just_changed = true;
                }
                self.notice =
                    Some("Part stored    Choose a new mount or press C to detach another".into());
            }
        } else if changed || !field.nearby.iter().any(|i| Some(i.id) == field.selected) {
            if changed && !removed {
                self.notice = Some("Mounted    C to detach".into());
            }
            field.selected = None;
            self.bench.hand = None;
        }
    }

    pub(super) fn field_select(&mut self, index: usize) {
        let Some(field) = self.field.as_mut() else {
            return;
        };
        if field.installing.is_some() {
            return;
        }
        let item = field.nearby.get(index);
        field.detach = false;
        field.just_changed = false;
        field.selected = item.map(|i| i.id);
        self.bench.hand = item.map(|i| i.kind);
        self.bench.turn = Orientation::IDENTITY;
        self.fits_for = None;
        self.notice = None;
    }

    pub(super) fn field_key(&mut self, code: KeyCode) -> Option<Action> {
        let field = self.field.as_mut()?;
        if let Some(n) = NUMBERS.iter().position(|k| *k == code) {
            let index = field.at_card(n).unwrap_or(usize::MAX);
            self.field_select(index);
            return None;
        }
        match code {
            KeyCode::Escape | KeyCode::Enter => return Some(Action::Back),
            KeyCode::KeyC if field.installing.is_none() => {
                let detach = !field.detach;
                self.field_select(usize::MAX);
                self.field.as_mut()?.detach = detach;
            }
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
            KeyCode::KeyT => {
                let item = field.nearby.iter().find(|i| Some(i.id) == field.selected)?;
                if item.carrier.is_some() {
                    field.pending = Some(Rebuild::Discard(item.id));
                } else {
                    self.notice = Some("That part is already on the ground".into());
                }
            }
            KeyCode::Tab => {
                field.page = (field.page + 1) % field.pages();
                self.field_select(usize::MAX);
            }
            KeyCode::KeyR | KeyCode::KeyY | KeyCode::KeyF if self.bench.hand.is_some() => {
                let axis = match code {
                    KeyCode::KeyR => Axis::Yaw,
                    KeyCode::KeyY => Axis::Pitch,
                    _ => Axis::Roll,
                };
                let angle = if self.ctrl {
                    FINE
                } else {
                    Orientation::QUARTER
                };
                let _ = self
                    .bench
                    .rotate(axis, i32::from(angle) * if self.shift { -1 } else { 1 });
                self.notice = None;
            }
            KeyCode::ArrowLeft => self.azimuth += 0.18,
            KeyCode::ArrowRight => self.azimuth -= 0.18,
            _ => (),
        }
        None
    }

    pub(super) fn field_card(&self, n: usize) -> Rect {
        #[allow(clippy::cast_precision_loss)]
        let width = self.size.0 as f32 / self.scale();
        let step = ((width - 24.) / 6.).min(181.);
        #[allow(clippy::cast_precision_loss)]
        Rect::new(
            width / 2. + (n as f32 - 3.) * step + 3.,
            624.,
            step - 6.,
            78.,
        )
    }

    pub(super) fn field_click(&mut self) -> Option<Action> {
        let at = self.pointer();
        if Self::mode_button().contains(at) {
            return self.field_key(KeyCode::KeyC);
        }
        if self.field_exit().contains(at) {
            return Some(Action::Back);
        }
        if self.field.as_ref()?.installing.is_some() {
            return None;
        }
        if let Some(n) = (0..PAGE).find(|n| self.field_card(*n).contains(at)) {
            let index = self.field.as_ref()?.at_card(n).unwrap_or(usize::MAX);
            self.field_select(index);
            return None;
        }
        let field = self.field.as_ref()?;
        let order = if let Some(item) = field.selected {
            let Some(spot) = self.pick() else {
                self.notice = Some("Choose a mount or right click to clear".into());
                return None;
            };
            let preview = self.held_proposal(spot.part, spot.socket)?;
            if let Err(e) = preview.verdict {
                self.notice = Some(describe(self.bench.draft(), e, None));
                return None;
            }
            let m = preview.part.mount?;
            let (yaw, pitch, roll) = m.orientation.raw();
            Rebuild::Mount {
                item,
                at: RawMount {
                    parent: m.parent.0,
                    socket: m.socket.0,
                    yaw,
                    pitch,
                    roll,
                },
            }
        } else {
            if !field.detach {
                self.notice = Some("Press C to detach a part".into());
                return None;
            }
            if field.nearby.iter().filter(|i| i.carrier.is_some()).count() >= PAGE {
                self.notice =
                    Some("Bag full    Select a carried part and press T to drop it".into());
                return None;
            }
            let id = self.hovered_part()?;
            if salvage::detach(self.bench.draft(), &field.damage, id).is_none() {
                self.notice = Some(
                    if self.bench.draft().part(id)?.mount.is_none() {
                        "The root chassis stays attached"
                    } else {
                        "Remove the parts attached to this one first"
                    }
                    .into(),
                );
                return None;
            }
            Rebuild::Store(id)
        };
        self.field.as_mut()?.pending = Some(order);
        self.notice = Some("Waiting for the match".into());
        None
    }

    fn mode_button() -> Rect {
        Rect::new(16., 16., 303., 44.)
    }

    fn field_exit(&self) -> Rect {
        #[allow(clippy::cast_precision_loss)]
        let width = self.size.0 as f32 / self.scale();
        Rect::new(width - 184., 16., 168., 44.)
    }

    pub(super) fn field_overlay(&self, p: &mut Painter, field: &Field) {
        let bg = srgb(GRAPHITE, 0.96);
        let fg = srgb(PALE, 1.);
        let accent = srgb(ORANGE, 1.);
        let exit = self.field_exit();
        let mode = Self::mode_button();
        p.round_rect(
            mode.x,
            mode.y,
            mode.width,
            mode.height,
            9.,
            if field.detach { srgb(STEEL, 1.) } else { bg },
        );
        p.text(
            30.,
            31.,
            CELL,
            &format!(
                "[C]  {}    /    {} HP",
                if field.detach { "DETACH" } else { "MOUNT" },
                field.health
            ),
            fg,
        );
        p.round_rect(exit.x, exit.y, exit.width, exit.height, 9., bg);
        p.text(
            exit.x + 12.,
            31.,
            CELL,
            &format!("[{}] RETURN", field.close),
            accent,
        );
        let x = self.field_card(0).x;
        let width = self.field_card(PAGE - 1).x + self.field_card(0).width - x;
        p.round_rect(x, 548., width, 69., 9., bg);
        if let Some(remaining) = field.installing {
            let progress = 1. - f32::from(remaining) / f32::from(salvage::INSTALL_TICKS);
            p.text(x + 14., 558., CELL, "Locking part into place", fg);
            p.round_rect(x + 14., 591., width - 28., 5., 2., srgb(STEEL, 1.));
            p.round_rect(
                x + 14.,
                591.,
                (width - 28.) * progress,
                5.,
                2.,
                srgb(0x65F3D0, 1.),
            );
        }
        let hint = if field.detach {
            "Click an attached part to store it    C to mount"
        } else if field.selected.is_some() && !self.fits.iter().any(|f| *f) {
            "No fit    R / Y / F to rotate    C to detach"
        } else if field.selected.is_some() {
            "Click a mount or drag a part    R / Y / F rotate    Right click clears"
        } else {
            "Select a part with Q / E or 1 - 6    C to detach"
        };
        let hover = self
            .field_hover()
            .and_then(|id| self.bench.draft().part(id))
            .and_then(|part| {
                let label = BETA.part_type(part.kind)?.label;
                if !field.detach {
                    return Some(format!("{label}    Installed    C to detach"));
                }
                Some(if part.mount.is_none() {
                    format!("{label}    Root chassis stays attached")
                } else if self
                    .bench
                    .draft()
                    .parts()
                    .iter()
                    .any(|p| p.mount.is_some_and(|m| m.parent == part.id))
                {
                    format!("{label}    Remove attached parts first")
                } else {
                    format!("Click to store {label}")
                })
            });
        if field.installing.is_none() {
            p.text(
                x + 14.,
                558.,
                CELL,
                self.notice.as_deref().or(hover.as_deref()).unwrap_or(hint),
                if self.notice.is_some() { accent } else { fg },
            );
            let stored = field.nearby.iter().filter(|i| i.carrier.is_some()).count();
            let page = if field.pages() > 1 {
                format!("   Tab  {}/{}", field.page + 1, field.pages())
            } else {
                String::new()
            };
            let line = format!(
                "Bag  {stored}/6    Q / E cycle    T drop    C mode    WASD move    Drag to orbit{page}"
            );
            p.text(x + 14., 586., SMALL, &line, srgb(MUTED, 1.));
        }
        for n in 0..PAGE {
            let r = self.field_card(n);
            let item = field.at_card(n).map(|i| &field.nearby[i]);
            let selected = item.is_some_and(|i| Some(i.id) == field.selected);
            p.round_rect(
                r.x,
                r.y,
                r.width,
                r.height,
                9.,
                if selected { srgb(STEEL, 1.) } else { bg },
            );
            if selected || r.contains(self.pointer()) {
                p.rect(r.x + 5., r.y, r.width - 10., 3., accent);
            }
            p.text(r.x + 10., r.y + 10., SMALL, &format!("{}", n + 1), accent);
            if let Some(item) = item
                && let Some(part) = BETA.part_type(item.kind)
            {
                let fg = if field.incompatible.contains(&item.id) {
                    srgb(MUTED, 1.)
                } else {
                    fg
                };
                let info = format!(
                    "{}   {} HP",
                    if item.carrier.is_some() {
                        "BAG"
                    } else {
                        "FLOOR"
                    },
                    item.health
                );
                p.text(r.x + 36., r.y + 10., SMALL, &info, fg);
                let mut name = part_name(part);
                while text_width(&name, SMALL) > r.width - 15. && !name.is_empty() {
                    name.pop();
                }
                p.text(r.x + 9., r.y + 42., CELL, &name, fg);
                let hp = f32::from(item.health) / f32::from(part.health.max(1));
                p.rect(
                    r.x + 8.,
                    r.y + r.height - 9.,
                    (r.width - 16.) * hp,
                    3.,
                    if hp < 1. { srgb(0xffad48, 1.) } else { accent },
                );
            }
        }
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
    }

    #[test]
    fn orbit_then_drag_a_card_to_a_live_socket() {
        let mut builder = Builder::field(STANDARD, "G".into());
        let items = SalvageScene::of(MapId::GreyboxYard).items();
        let selected = items[1].id;
        builder.sync_field(STANDARD, PartDamage::fresh(&STANDARD), items, true, None);
        let mut frames = Frames {
            build: STANDARD,
            installing: None,
            lost: 0,
            center: Vec3::new(7., 1., -5.),
            bodies: vec![(Vec3::new(7., 1.2, -5.), Quat::from_rotation_y(0.35))],
            parts: vec![],
        };
        let before = builder.orbit(&mut frames, None, (1280, 720));
        builder.cursor_moved(40., 200.);
        builder.mouse(true, true);
        builder.cursor_moved(112., 220.);
        builder.mouse(true, false);
        let after = builder.orbit(&mut frames, None, (1280, 720));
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
        let hover = builder.orbit(&mut frames.clone(), None, (1280, 720));
        assert_eq!(hover.highlight, Some(installed.0));
        assert!(builder.take_rebuild().is_none());
        let card = builder.field_card(1);
        builder.cursor_moved(card.x + 10., card.y + 10.);
        builder.mouse(false, true);
        builder.orbit(&mut frames, None, (1280, 720));
        assert!(builder.point_at_a_fitting_socket());
        let spot = builder.pick().unwrap();
        let preview = builder.orbit(&mut frames.clone(), None, (1280, 720));
        let ghost = preview.ghost.expect("socket previews the loose part");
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
}
