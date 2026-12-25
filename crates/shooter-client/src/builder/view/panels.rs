//! The Workshop's panels: where everything is and how it is drawn, on a desktop and on a phone.
//!
//! The same four panels in two sizes. Along the top the way back, the build points, undo, redo,
//! mirror and Done. On the left a tab for each group of parts with its pictures, and a drawer
//! with the tab's parts. On the right the part in hand or selected: what it is, its figures, its
//! mods and what can be done with it. The robot has the middle to itself.
//!
//! A frame is 720 units high, or [`COMPACT_HEIGHT`] on a screen as low as a phone's on its side,
//! where a unit is about a CSS pixel: every button is then a finger wide. There the drawer folds
//! away with a second press on its tab, and the right panel only shows while there is a part to
//! say something about.
//!
//! Nothing clips what is drawn, so the drawer runs down to the screen's edge and the top bar is
//! drawn over it: rows scrolled out at either end are out of sight.

use super::*;
use crate::builder::pictures;
use crate::builder::purpose;
use shooter_sim::TICK_HZ;
use shooter_sim::robot::{ModId, Tuning};
use shooter_sim::weapons::{Delivery, PELLETS};

/// The frame's height in units on a low screen.
pub(super) const COMPACT_HEIGHT: f32 = 400.0;
/// A screen lower than this (CSS pixels) gets the compact panels.
const COMPACT_BELOW: f32 = 560.0;

/// A group of parts in the drawer.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Tab {
    /// Saved builds and the ones to start from.
    Builds,
    Body,
    Moving,
    #[default]
    Guns,
    Power,
    Gear,
}

impl Tab {
    pub const ALL: [Self; 6] = [
        Self::Builds,
        Self::Body,
        Self::Moving,
        Self::Guns,
        Self::Power,
        Self::Gear,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::Builds => "Robots",
            Self::Body => "Body",
            Self::Moving => "Moving",
            Self::Guns => "Weapons",
            Self::Power => "Power",
            Self::Gear => "Gear",
        }
    }

    /// The picture on it.
    const fn picture(self) -> &'static str {
        match self {
            Self::Builds => "build.standard",
            Self::Body => "robot.chassis.40x40x80",
            Self::Moving => "robot.leg",
            Self::Guns => "weapon.energy-rifle",
            Self::Power => "robot.battery",
            Self::Gear => "robot.armor.plate",
        }
    }

    /// The tab a part is in.
    #[must_use]
    pub const fn of(kind: Kind) -> Self {
        match kind {
            Kind::Chassis(_) | Kind::Beam | Kind::Rail | Kind::Adapter => Self::Body,
            Kind::Locomotion(_) | Kind::Joint(_) => Self::Moving,
            Kind::Weapon(_) => Self::Guns,
            Kind::Battery | Kind::FuelTank | Kind::Generator | Kind::Engine => Self::Power,
            Kind::Armor | Kind::Sensor | Kind::Repair | Kind::Demolition | Kind::Ammo => Self::Gear,
        }
    }

    const fn index(self) -> usize {
        self as usize
    }
}

/// Text cells ([`Painter::text`]) and the space between lines.
#[derive(Clone, Copy)]
pub(super) struct Type {
    pub small: f32,
    pub body: f32,
    pub line: f32,
}

/// One thing in the drawer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Entry {
    Heading(&'static str),
    /// A part or build with its picture.
    Card(Target),
    /// A wide row: a switch, a saved build, a button.
    Row(Target),
    /// Half a row.
    Half(Target),
}

/// The panels of a frame.
pub(super) struct Layout {
    pub compact: bool,
    pub width: f32,
    pub height: f32,
    pub text: Type,
    pub top: Rect,
    /// The tabs' column, and the drawer beside it while it is open.
    pub rail: Rect,
    pub drawer: Option<Rect>,
    /// The part in hand or selected.
    pub side: Option<Rect>,
    gap: f32,
}

impl Layout {
    /// Where the robot has room: between the panels, under the top bar.
    pub fn stage(&self) -> Rect {
        let left = self.drawer.map_or(self.rail.x + self.rail.width, |drawer| {
            drawer.x + drawer.width
        });
        let right = self.side.map_or(self.width, |side| side.x);
        let top = self.top.height;
        Rect::new(left, top, right - left, self.height - top)
    }

    fn panels(&self) -> Vec<Rect> {
        [Some(self.top), Some(self.rail), self.drawer, self.side]
            .into_iter()
            .flatten()
            .collect()
    }
}

/// The part types the catalogue lists: every one but the combustion chassis, which the
/// electric chassis' cards give while the power switch says combustion ([`Target::Power`]), and
/// the special weapons, which are found in a match and never built ([`PartType::special`]).
fn catalogue_parts() -> impl Iterator<Item = &'static PartType> {
    BETA.parts
        .iter()
        .filter(|kind| kind.kind != Kind::Chassis(Power::Combustion) && !kind.special)
}

/// The builds to start from: the match's presets and a paired-rifle build for the Workshop.
#[must_use]
pub fn workshop_builds() -> Vec<(&'static str, Assembly)> {
    LOADOUTS
        .iter()
        .copied()
        .chain([("Twin SMG", shooter_sim::robot::TWIN_SMG)])
        .collect()
}

/// An aim arm on the smallest body, for its picture.
#[must_use]
pub fn arm_alone(size: ArmSize) -> Assembly {
    let mut builder = Builder::new(LOADOUTS[0].1, Stage::Setup);
    let _ = builder
        .bench
        .new_frame(shooter_sim::robot::parts::CHASSIS_FLAT.id);
    builder.bench.hand = Some(ROTOR.id);
    builder.arm = Some(size);
    let build = *builder.bench.draft();
    sockets(&build)
        .into_iter()
        .filter(|spot| spot.normal[1] > 0.9)
        .find_map(|spot| {
            builder
                .held(spot.part, spot.socket, Orientation::IDENTITY)?
                .verdict
                .ok()
        })
        .unwrap_or(build)
}

impl Builder {
    /// The frame's height in units: the scale everything is laid out in.
    pub(super) fn units_high(&self) -> f32 {
        if self.compact() {
            COMPACT_HEIGHT
        } else {
            720.0
        }
    }

    /// Whether the screen is as low as a phone's.
    pub(super) fn compact(&self) -> bool {
        #[allow(clippy::cast_precision_loss)]
        let height = self.window.unwrap_or(self.size).1 as f32;
        height / self.density < COMPACT_BELOW
    }

    pub(super) fn text_sizes(&self) -> Type {
        if self.compact() {
            Type {
                small: 1.3,
                body: 1.5,
                line: 15.0,
            }
        } else {
            Type {
                small: 1.55,
                body: 1.8,
                line: 19.0,
            }
        }
    }

    pub(super) fn layout(&self) -> Layout {
        let compact = self.compact();
        let height = self.units_high();
        #[allow(clippy::cast_precision_loss)]
        let width = self.size.0 as f32 / self.scale();
        let [left, right] = self.insets.map(|share| share * width);
        let (top, rail, drawer, side) = if compact {
            (46.0, 60.0, 188.0, 184.0)
        } else {
            (58.0, 84.0, 264.0, 272.0)
        };
        let below = height - top;
        let rail = Rect::new(0.0, top, left + rail, below);
        let shows_side = !compact
            || self.controls_open
            || self.bench.hand.is_some()
            || self.bench.selected.is_some();
        Layout {
            compact,
            width,
            height,
            text: self.text_sizes(),
            top: Rect::new(0.0, 0.0, width, top),
            rail,
            drawer: self
                .drawer
                .then(|| Rect::new(rail.width, top, drawer, below)),
            side: shows_side.then(|| Rect::new(width - right - side, top, side + right, below)),
            gap: if compact { 6.0 } else { 8.0 },
        }
    }

    /// The panel's part free of a notch.
    fn inner(&self, panel: Rect) -> Rect {
        #[allow(clippy::cast_precision_loss)]
        let width = self.size.0 as f32 / self.scale();
        let right = (width - self.insets[1] * width).min(panel.x + panel.width);
        Rect {
            width: right - panel.x,
            ..panel
        }
    }

    /// The top bar's buttons, right to left.
    fn top_buttons(&self, layout: &Layout) -> Vec<(Rect, Target)> {
        let compact = layout.compact;
        let (pad, gap) = if compact { (4.0, 5.0) } else { (8.0, 8.0) };
        let height = layout.top.height - 2.0 * pad;
        let mut buttons = Vec::new();
        let mut right = layout.width - self.insets[1] * layout.width - gap;
        let mut push = |target, width: f32| {
            right -= width;
            buttons.push((Rect::new(right, pad, width, height), target));
            right -= gap;
        };
        push(Target::Ready, if compact { 84.0 } else { 150.0 });
        if !self.fingers_play() && !compact {
            push(Target::Controls, 112.0);
        }
        push(Target::Mirror, if compact { 66.0 } else { 104.0 });
        push(Target::Redo, if compact { 50.0 } else { 78.0 });
        push(Target::Undo, if compact { 50.0 } else { 78.0 });
        if self.stage == Stage::Workshop {
            let left = self.insets[0] * layout.width + gap;
            let width = if compact { 58.0 } else { 100.0 };
            buttons.push((Rect::new(left, pad, width, height), Target::Back));
        }
        buttons
    }

    /// The build points' meter, in the room the top bar's buttons leave.
    fn meter(&self, layout: &Layout) -> Rect {
        let buttons = self.top_buttons(layout);
        let at = |target| {
            buttons
                .iter()
                .find(|(_, item)| *item == target)
                .map(|(rect, _)| *rect)
        };
        let left = at(Target::Back).map_or(self.insets[0] * layout.width + 14.0, |back| {
            back.x + back.width + 14.0
        });
        let right = at(Target::Undo).map_or(layout.width, |undo| undo.x) - 14.0;
        let width = (right - left).min(if layout.compact { 260.0 } else { 340.0 });
        Rect::new(left, 0.0, width.max(40.0), layout.top.height)
    }

    fn tabs(layout: &Layout) -> Vec<(Rect, Target)> {
        let count = Tab::ALL.len() as f32;
        let height = (layout.rail.height / count).min(if layout.compact { 60.0 } else { 92.0 });
        let width = if layout.compact { 60.0 } else { 84.0 };
        Tab::ALL
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                #[allow(clippy::cast_precision_loss)]
                let y = layout.rail.y + height * index as f32;
                let x = layout.rail.x + layout.rail.width - width;
                (Rect::new(x, y, width, height), Target::Tab(*tab))
            })
            .collect()
    }

    /// What the open tab lists.
    fn entries(&self) -> Vec<Entry> {
        if self.tab == Tab::Builds {
            let mut entries = vec![
                Entry::Heading("Save this robot"),
                Entry::Row(Target::Name),
                Entry::Half(Target::Shelf(ShelfEdit::Save)),
                Entry::Half(Target::Shelf(ShelfEdit::Delete)),
            ];
            if !self.shelf.names.is_empty() {
                entries.push(Entry::Heading("Your robots"));
                entries.extend(
                    (0..self.shelf.names.len()).map(|index| Entry::Row(Target::Saved(index))),
                );
            }
            entries.push(Entry::Heading("Ready made"));
            entries.extend(
                (0..workshop_builds().len()).map(|index| Entry::Card(Target::Loadout(index))),
            );
            return entries;
        }
        let mut entries = Vec::new();
        if self.tab == Tab::Body {
            entries.push(Entry::Row(Target::Power));
        }
        // The Armory's text and buttons are a desktop's size.
        if self.tab == Tab::Guns && !self.compact() {
            entries.push(Entry::Row(Target::Armory));
        }
        for kind in catalogue_parts().filter(|kind| Tab::of(kind.kind) == self.tab) {
            if kind.id == ROTOR.id {
                entries.extend(
                    [ArmSize::Small, ArmSize::Large].map(|size| Entry::Card(Target::AimArm(size))),
                );
            }
            entries.push(Entry::Card(Target::Catalogue(kind.id)));
        }
        entries
    }

    /// The open tab's entries where they are now, scrolled, and how far they can scroll.
    fn drawer_entries(&self, layout: &Layout) -> (Vec<(Rect, Entry)>, f32) {
        let Some(drawer) = layout.drawer else {
            return (Vec::new(), 0.0);
        };
        let gap = layout.gap;
        let (columns, card, row, heading) = if layout.compact {
            (1.0, 50.0, 42.0, 24.0)
        } else {
            (2.0, 102.0, 36.0, 28.0)
        };
        let full = drawer.width - 2.0 * gap;
        let share = |columns: f32| (full - gap * (columns - 1.0)) / columns;
        let mut placed = Vec::new();
        let (mut x, mut y) = (0.0, gap);
        let mut tall = 0.0;
        for entry in self.entries() {
            let (width, height) = match entry {
                Entry::Heading(_) => (full, heading),
                Entry::Card(_) => (share(columns), card),
                Entry::Row(_) => (full, row),
                Entry::Half(_) => (share(2.0), row),
            };
            if x > 0.0 && x + width > full + 0.5 {
                (x, y) = (0.0, y + tall + gap);
                tall = 0.0;
            }
            placed.push((Rect::new(drawer.x + gap + x, y, width, height), entry));
            x += width + gap;
            tall = f32::max(tall, height);
        }
        let reach = (y + tall + gap - drawer.height).max(0.0);
        let scroll = self.scroll[self.tab.index()].clamp(0.0, reach);
        for (rect, _) in &mut placed {
            rect.y += drawer.y - scroll;
        }
        (placed, reach)
    }

    /// Scrolls the open tab by `by` units.
    pub(super) fn scroll_by(&mut self, by: f32) {
        let layout = self.layout();
        let (_, reach) = self.drawer_entries(&layout);
        let scroll = &mut self.scroll[self.tab.index()];
        *scroll = (scroll.clamp(0.0, reach) + by).clamp(0.0, reach);
    }

    pub(super) fn over_drawer(&self) -> bool {
        self.field.is_none()
            && self
                .layout()
                .drawer
                .is_some_and(|drawer| drawer.contains(self.pointer()))
    }

    /// The mods the selected weapon takes, none first.
    fn mods(&self) -> Vec<Option<ModId>> {
        let weapon = self
            .bench
            .selected
            .filter(|_| self.bench.hand.is_none())
            .and_then(|id| self.bench.draft().part(id))
            .and_then(|part| BETA.weapon(part));
        let Some(weapon) = weapon else {
            return Vec::new();
        };
        let fits: Vec<_> = BETA
            .mods
            .iter()
            .filter(|modification| modification.fits.contains(&weapon))
            .map(|modification| Some(modification.id))
            .collect();
        if fits.is_empty() {
            fits
        } else {
            std::iter::once(None).chain(fits).collect()
        }
    }

    /// What can be done now with the part in hand or selected, the main thing first.
    fn actions(&self, layout: &Layout) -> Vec<Target> {
        let turns = [
            Target::Rotate(Axis::Yaw, 1),
            Target::Rotate(Axis::Pitch, 1),
            Target::Rotate(Axis::Roll, 1),
        ];
        if let Some(hand) = self.bench.hand {
            let mut actions = vec![Target::Place];
            actions.extend(turns);
            if !layout.compact {
                actions.push(Target::Step);
            }
            let chassis = BETA
                .part_type(hand)
                .is_some_and(|kind| matches!(kind.kind, Kind::Chassis(_)));
            if chassis && self.moving.is_none() {
                actions.push(Target::NewFrame);
            }
            actions.push(Target::Cancel);
            return actions;
        }
        let Some(part) = self
            .bench
            .selected
            .and_then(|id| self.bench.draft().part(id))
        else {
            return Vec::new();
        };
        let mut actions = Vec::new();
        if part.mount.is_some() {
            actions.push(Target::Move);
        }
        actions.extend(turns);
        if !layout.compact {
            actions.push(Target::Step);
        }
        if part.mount.is_some() {
            actions.push(Target::Copy);
            actions.push(Target::Remove);
        }
        actions
    }

    /// The right panel's buttons: the mods, then the actions at its foot, two a row (the first
    /// across the panel when they are odd).
    fn side_buttons(&self, layout: &Layout) -> Vec<(Rect, Target)> {
        let Some(side) = layout.side else {
            return Vec::new();
        };
        let side = self.inner(side);
        let gap = layout.gap;
        let half = (side.width - 3.0 * gap) / 2.0;
        let grid = |targets: &[Target], height: f32, bottom: f32| {
            let odd = targets.len() % 2;
            let rows = targets.len().div_ceil(2);
            #[allow(clippy::cast_precision_loss)]
            let top = bottom - rows as f32 * (height + gap);
            targets
                .iter()
                .enumerate()
                .map(|(index, target)| {
                    let cell = if odd == 1 && index > 0 {
                        index + 1
                    } else {
                        index
                    };
                    #[allow(clippy::cast_precision_loss)]
                    let (column, row) = ((cell % 2) as f32, (cell / 2) as f32);
                    let width = if odd == 1 && index == 0 {
                        side.width - 2.0 * gap
                    } else {
                        half
                    };
                    (
                        Rect::new(
                            side.x + gap + column * (half + gap),
                            top + row * (height + gap),
                            width,
                            height,
                        ),
                        *target,
                    )
                })
                .collect::<Vec<_>>()
        };
        let height = if layout.compact { 40.0 } else { 38.0 };
        let mut buttons = grid(&self.actions(layout), height, side.y + side.height);
        let top = buttons
            .first()
            .map_or(side.y + side.height, |(rect, _)| rect.y);
        let mods: Vec<_> = self.mods().into_iter().map(Target::SetMod).collect();
        let height = if layout.compact { 28.0 } else { 34.0 };
        buttons.extend(grid(&mods, height, top - gap));
        buttons
    }

    /// Everything that can be pressed, what is on top first.
    pub(super) fn targets(&self) -> Vec<(Rect, Target)> {
        if self.field.is_some() {
            return self.field_targets();
        }
        if let Some(armory) = &self.armory {
            return armory.targets(self.armory_sheet());
        }
        let layout = self.layout();
        let mut targets = self.top_buttons(&layout);
        targets.extend(Self::tabs(&layout));
        targets.extend(
            self.drawer_entries(&layout)
                .0
                .into_iter()
                .filter_map(|(rect, entry)| match entry {
                    Entry::Card(target) | Entry::Row(target) | Entry::Half(target) => {
                        Some((rect, target))
                    }
                    Entry::Heading(_) => None,
                })
                // Only what is in sight: its middle clear of the top bar and the screen's edge.
                .filter(|(rect, _)| {
                    let middle = rect.y + rect.height / 2.0;
                    middle > layout.top.height && middle < layout.height
                })
                .map(|(rect, target)| {
                    let top = rect.y.max(layout.top.height);
                    let bottom = (rect.y + rect.height).min(layout.height);
                    (Rect::new(rect.x, top, rect.width, bottom - top), target)
                }),
        );
        if self.controls_open {
            let side = layout.side.unwrap_or(layout.top);
            targets.extend(control_rows(side, self.controls.layout().bindings.len()));
            targets.extend(control_buttons(side));
        } else {
            targets.extend(self.side_buttons(&layout));
        }
        targets
    }

    pub(super) fn on_panel(&self) -> bool {
        let at = self.pointer();
        self.covers().iter().any(|panel| panel.contains(at))
    }

    /// The panels over the robot.
    pub(super) fn covers(&self) -> Vec<Rect> {
        if self.field.is_some() {
            self.field_covers()
        } else {
            self.layout().panels()
        }
    }

    /// The panels over the bench.
    pub(super) fn panels(&self, painter: &mut Painter, kit_missing: Option<&str>) {
        let layout = self.layout();
        self.draw_drawer(painter, &layout);
        self.draw_rail(painter, &layout);
        if let Some(side) = layout.side {
            if self.controls_open {
                self.controls_panel(painter, side);
            } else {
                self.draw_side(painter, &layout, side);
            }
        }
        self.draw_top(painter, &layout);
        self.note(painter, &layout, kit_missing);
    }

    pub(super) fn picture(&self, painter: &mut Painter, rect: Rect, name: &str, alpha: f32) {
        let Some(texture) = self.pictures.as_ref().and_then(|all| all.get(name)) else {
            return;
        };
        // The cell's proportions within the rectangle.
        #[allow(clippy::cast_precision_loss)]
        let aspect = pictures::CELL.0 as f32 / pictures::CELL.1 as f32;
        let width = rect.width.min(rect.height * aspect);
        let height = width / aspect;
        let snap = |value: f32| (value * painter.scale).round();
        painter.quads.push(Item::Image {
            position: Vec2::new(
                snap(rect.x + (rect.width - width) / 2.0),
                snap(rect.y + (rect.height - height) / 2.0),
            ),
            size: Vec2::new(snap(width), snap(height)),
            radius: 0.0,
            texture,
            color: Vec4::new(1.0, 1.0, 1.0, alpha),
        });
    }

    fn draw_top(&self, painter: &mut Painter, layout: &Layout) {
        let top = layout.top;
        painter.rect(top.x, top.y, top.width, top.height, srgb(GRAPHITE, 1.0));
        painter.rect(0.0, top.height - 1.0, top.width, 1.0, srgb(STEEL, 1.0));

        // The points used, and what the part under the pointer would add.
        let meter = self.meter(layout);
        let budget = self.bench.budget();
        let after = self
            .proposal
            .as_ref()
            .and_then(|proposal| proposal.verdict.ok())
            .map_or(budget.points, |build| BETA.budget(&build).points);
        let over = after > budget.build_points;
        let text = layout.text;
        let middle = top.height / 2.0;
        let y = middle - 7.0 * text.body + if layout.compact { 1.0 } else { 0.0 };
        painter.text(meter.x, y, text.small, "Points", srgb(MUTED, 1.0));
        let figure = if after == budget.points {
            format!("{} / {}", budget.points, budget.build_points)
        } else {
            format!("{} > {after} / {}", budget.points, budget.build_points)
        };
        painter.text_right(
            meter.x + meter.width,
            y,
            text.body,
            &figure,
            srgb(if over { RED } else { PALE }, 1.0),
        );
        let bar = Rect::new(
            meter.x,
            middle + text.body * 2.6,
            meter.width,
            if layout.compact { 6.0 } else { 8.0 },
        );
        #[allow(clippy::cast_precision_loss)]
        let share = |points: u32| (points as f32 / budget.build_points.max(1) as f32).min(1.0);
        let radius = bar.height / 2.0;
        painter.round_rect(
            bar.x,
            bar.y,
            bar.width,
            bar.height,
            radius,
            srgb(STEEL, 1.0),
        );
        let fill = |painter: &mut Painter, share: f32, color| {
            if share > 0.0 {
                painter.round_rect(
                    bar.x,
                    bar.y,
                    (bar.width * share).max(bar.height),
                    bar.height,
                    radius,
                    color,
                );
            }
        };
        fill(
            painter,
            share(after.max(budget.points)),
            srgb(if over { RED } else { ORANGE }, 1.0),
        );
        fill(
            painter,
            share(after.min(budget.points)),
            srgb(if over { RED } else { OLIVE }, 1.0),
        );

        let (undo, redo) = self.bench.history();
        for (rect, target) in self.top_buttons(layout) {
            let (label, key, look) = match target {
                Target::Ready => (
                    match (self.ready.is_some(), self.stage) {
                        (true, _) => "Waiting",
                        (false, Stage::Workshop) => "Done",
                        (false, _) => "Ready",
                    },
                    "",
                    if self.can_ready() {
                        Look::Strong
                    } else {
                        Look::Off
                    },
                ),
                Target::Back => ("Back", "", Look::Plain),
                Target::Controls => ("Controls", "K", Look::on(self.controls_open)),
                Target::Mirror => ("Mirror", "N", Look::on(self.mirror)),
                Target::Undo => ("Undo", "Z", if undo { Look::Plain } else { Look::Off }),
                Target::Redo => ("Redo", "Y", if redo { Look::Plain } else { Look::Off }),
                _ => continue,
            };
            self.press_button(painter, layout.text, rect, target, label, key, look);
        }
    }

    fn draw_rail(&self, painter: &mut Painter, layout: &Layout) {
        let rail = layout.rail;
        painter.rect(rail.x, rail.y, rail.width, rail.height, srgb(GRAPHITE, 1.0));
        let hovered = self.hovered();
        for (rect, target) in Self::tabs(layout) {
            let Target::Tab(tab) = target else { continue };
            let open = self.drawer && self.tab == tab;
            if open || hovered == Some(target) {
                painter.rect(
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                    srgb(STEEL, if open { 0.75 } else { 0.4 }),
                );
            }
            if open {
                painter.rect(rect.x, rect.y, 3.0, rect.height, srgb(ORANGE, 1.0));
            }
            let cell = layout.text.small;
            let label = 9.0 * cell;
            self.picture(
                painter,
                Rect::new(
                    rect.x + 6.0,
                    rect.y + 5.0,
                    rect.width - 12.0,
                    rect.height - label - 9.0,
                ),
                tab.picture(),
                if open { 1.0 } else { 0.75 },
            );
            centred(
                painter,
                rect.x + rect.width / 2.0,
                rect.y + rect.height - label - 2.0,
                cell,
                rect.width - 4.0,
                tab.name(),
                srgb(if open { PALE } else { MUTED }, 1.0),
            );
        }
    }

    fn draw_drawer(&self, painter: &mut Painter, layout: &Layout) {
        let Some(drawer) = layout.drawer else { return };
        painter.rect(
            drawer.x,
            drawer.y,
            drawer.width,
            drawer.height,
            srgb(0x17_1A_1D, 0.97),
        );
        let hovered = self.hovered();
        let (entries, reach) = self.drawer_entries(layout);
        for (rect, entry) in entries {
            if rect.y + rect.height < drawer.y || rect.y > drawer.y + drawer.height {
                continue;
            }
            match entry {
                Entry::Heading(text) => {
                    painter.text(
                        rect.x + 2.0,
                        rect.y + rect.height - 9.0 * layout.text.small,
                        layout.text.small,
                        text,
                        srgb(MUTED, 1.0),
                    );
                }
                Entry::Card(target) => {
                    self.draw_card(painter, layout, rect, target, hovered == Some(target));
                }
                Entry::Row(target) | Entry::Half(target) => {
                    self.draw_row(painter, layout, rect, target, hovered == Some(target));
                }
            }
        }
        // How far down the list this is.
        if reach > 1.0 {
            let whole = drawer.height + reach;
            let scroll = self.scroll[self.tab.index()].clamp(0.0, reach);
            painter.round_rect(
                drawer.x + drawer.width - 4.0,
                drawer.y + drawer.height * scroll / whole,
                3.0,
                drawer.height * drawer.height / whole,
                1.5,
                srgb(MUTED, 0.7),
            );
        }
    }

    /// A part or build: its picture, name and points.
    fn draw_card(
        &self,
        painter: &mut Painter,
        layout: &Layout,
        rect: Rect,
        target: Target,
        hovered: bool,
    ) {
        let budget = self.bench.budget();
        let left = budget.build_points.saturating_sub(budget.points);
        let (name, picture, points, active, part) = match target {
            Target::Catalogue(id) => {
                let Some(kind) = BETA.part_type(id) else {
                    return;
                };
                let shown = with_power(id, self.bench.power());
                let name = BETA.part_type(shown).map_or_else(String::new, part_name);
                let active = self.arm.is_none() && self.bench.hand == Some(shown);
                (
                    name,
                    kind.key.to_owned(),
                    u32::from(kind.points),
                    active,
                    true,
                )
            }
            Target::AimArm(size) => (
                match size {
                    ArmSize::Small => "Small aim arm",
                    ArmSize::Large => "Large aim arm",
                }
                .to_owned(),
                pictures::arm_name(size).to_owned(),
                u32::from(ROTOR.points + size.hinges() * HINGE.points),
                self.arm == Some(size) && self.bench.hand == Some(ROTOR.id),
                true,
            ),
            Target::Loadout(index) => {
                let Some(&(name, build)) = workshop_builds().get(index) else {
                    return;
                };
                (
                    name.to_owned(),
                    pictures::build_name(name),
                    BETA.budget(&build).points,
                    *self.bench.draft() == build,
                    false,
                )
            }
            _ => return,
        };
        let active = active && self.moving.is_none();
        painter.round_rect(
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            8.0,
            srgb(STEEL, if active || hovered { 0.95 } else { 0.5 }),
        );
        if active {
            outline(painter, rect, 2.0, srgb(ORANGE, 1.0));
        }
        let text = layout.text;
        let cost = srgb(if part && points > left { RED } else { MUTED }, 1.0);
        let points = points.to_string();
        if layout.compact {
            let picture_width = 54.0;
            self.picture(
                painter,
                Rect::new(rect.x + 4.0, rect.y + 4.0, picture_width, rect.height - 8.0),
                &picture,
                1.0,
            );
            let x = rect.x + picture_width + 10.0;
            let figure = text_width(&points, painter.snap_cell(text.body));
            let room = rect.x + rect.width - 8.0 - x;
            let lines = wrap(&name.to_uppercase(), room, painter.snap_cell(text.small));
            let lines = &lines[..lines.len().min(2)];
            #[allow(clippy::cast_precision_loss)]
            let mut y = rect.y + 7.0 + if lines.len() == 1 { 5.0 } else { 0.0 };
            for line in lines {
                painter.text(x, y, text.small, line, srgb(PALE, 1.0));
                y += 11.0;
            }
            painter.text(
                rect.x + rect.width - 8.0 - figure,
                rect.y + rect.height - 8.0 * text.body - 2.0,
                text.body,
                &points,
                cost,
            );
        } else {
            self.picture(
                painter,
                Rect::new(
                    rect.x + 6.0,
                    rect.y + 6.0,
                    rect.width - 12.0,
                    rect.height - 32.0,
                ),
                &picture,
                1.0,
            );
            painter.text_right(
                rect.x + rect.width - 7.0,
                rect.y + 7.0,
                text.small,
                &points,
                cost,
            );
            centred(
                painter,
                rect.x + rect.width / 2.0,
                rect.y + rect.height - 20.0,
                text.small,
                rect.width - 8.0,
                &name,
                srgb(PALE, 1.0),
            );
        }
    }

    fn draw_row(
        &self,
        painter: &mut Painter,
        layout: &Layout,
        rect: Rect,
        target: Target,
        hovered: bool,
    ) {
        let text = layout.text;
        let middle = |cell: f32| rect.y + (rect.height - 7.0 * cell) / 2.0;
        match target {
            Target::Power => {
                painter.round_rect(
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                    8.0,
                    srgb(STEEL, 0.5),
                );
                let half = rect.width / 2.0;
                for (index, (power, name)) in
                    [(Power::Electric, "Electric"), (Power::Combustion, "Fuel")]
                        .into_iter()
                        .enumerate()
                {
                    #[allow(clippy::cast_precision_loss)]
                    let x = rect.x + half * index as f32;
                    let on = self.bench.power() == power;
                    if on {
                        painter.round_rect(
                            x + 3.0,
                            rect.y + 3.0,
                            half - 6.0,
                            rect.height - 6.0,
                            6.0,
                            srgb(OLIVE, 0.9),
                        );
                    }
                    centred(
                        painter,
                        x + half / 2.0,
                        middle(text.small),
                        text.small,
                        half,
                        name,
                        srgb(if on { GRAPHITE } else { PALE }, 1.0),
                    );
                }
            }
            Target::Name => {
                painter.round_rect(
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                    6.0,
                    srgb(GRAPHITE, 1.0),
                );
                outline(
                    painter,
                    rect,
                    1.0,
                    srgb(if self.naming { ORANGE } else { STEEL }, 1.0),
                );
                let (name, colour) = if self.shelf.name.is_empty() {
                    (
                        if self.naming {
                            "Type a name"
                        } else {
                            "Name it"
                        }
                        .to_owned(),
                        MUTED,
                    )
                } else {
                    let caret = if self.naming { "_" } else { "" };
                    (format!("{}{caret}", self.shelf.name), PALE)
                };
                painter.text(
                    rect.x + 10.0,
                    middle(text.body),
                    text.body,
                    &name,
                    srgb(colour, 1.0),
                );
            }
            Target::Saved(index) => {
                let Some(name) = self.shelf.names.get(index) else {
                    return;
                };
                let selected = self.shelf.selected == Some(index);
                painter.round_rect(
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                    6.0,
                    srgb(STEEL, if selected || hovered { 0.95 } else { 0.5 }),
                );
                if selected {
                    painter.rect(
                        rect.x,
                        rect.y + 6.0,
                        3.0,
                        rect.height - 12.0,
                        srgb(ORANGE, 1.0),
                    );
                }
                painter.text(
                    rect.x + 12.0,
                    middle(text.body),
                    text.body,
                    name,
                    srgb(PALE, 1.0),
                );
            }
            Target::Shelf(edit) => {
                let (label, look) = match (edit, &self.shelf.confirm) {
                    (ShelfEdit::Save, Some(Confirm::Overwrite(_))) => ("Overwrite?", Look::Strong),
                    (ShelfEdit::Save, _) => ("Save", Look::Plain),
                    (ShelfEdit::Delete, Some(Confirm::Delete(_))) => ("Delete?", Look::Strong),
                    (ShelfEdit::Delete, _) => (
                        "Delete",
                        if self.shelf.selected.is_some() {
                            Look::Plain
                        } else {
                            Look::Off
                        },
                    ),
                    (ShelfEdit::Load, _) => ("Load", Look::Plain),
                };
                self.press_button(painter, text, rect, target, label, "", look);
            }
            Target::Armory => {
                self.press_button(painter, text, rect, target, "Armory", "U", Look::Plain);
            }
            _ => {}
        }
    }

    /// The part in hand or selected, or, with room for it, the whole robot's figures.
    fn draw_side(&self, painter: &mut Painter, layout: &Layout, side: Rect) {
        painter.rect(
            side.x,
            side.y,
            side.width,
            side.height,
            srgb(GRAPHITE, 0.95),
        );
        let text = layout.text;
        let inner = self.inner(side);
        let x = inner.x + 2.0 * layout.gap;
        let room = inner.width - 4.0 * layout.gap;
        let draft = self.bench.draft();
        let selected = self
            .bench
            .selected
            .and_then(|id| draft.part(id))
            .filter(|_| self.bench.hand.is_none());
        let kind = self
            .bench
            .hand
            .or(selected.map(|part| part.kind))
            .and_then(|kind| BETA.part_type(kind));
        let buttons = self.side_buttons(layout);
        let floor = buttons
            .iter()
            .map(|(rect, _)| rect.y)
            .fold(side.y + side.height, f32::min);
        let mut y = side.y + 2.0 * layout.gap;
        let rows = |painter: &mut Painter, y: &mut f32, rows: &[(&str, String)]| {
            for (label, value) in rows {
                if *y + text.line > floor {
                    break;
                }
                painter.text(x, *y, text.small, label, srgb(MUTED, 1.0));
                painter.text_right(x + room, *y, text.small, value, srgb(PALE, 1.0));
                *y += text.line;
            }
        };
        let Some(kind) = kind else {
            painter.text(x, y, text.body, "Your robot", srgb(ORANGE, 1.0));
            y += text.line + 8.0;
            rows(painter, &mut y, &robot_figures(draft));
            y += 10.0;
            let guns: Vec<_> = BETA
                .weapons(draft)
                .map(|instance| crate::overlay::copy_name(draft, instance))
                .collect();
            painter.text(x, y, text.small, "Weapons", srgb(MUTED, 1.0));
            y += text.line;
            let guns = if guns.is_empty() {
                "None yet".to_owned()
            } else {
                guns.join(", ")
            };
            y = prose(painter, x, y, text.small, room, 5, &guns, srgb(PALE, 1.0)) + 12.0;
            if !self.fingers_play() {
                prose(
                    painter,
                    x,
                    y,
                    text.small,
                    room,
                    8,
                    "Click a part on the left, then a lit mount. Click a part on the robot to \
                     change it, drag it to move it. Drag anywhere else to turn the view, scroll \
                     to zoom.",
                    srgb(MUTED, 1.0),
                );
            }
            return;
        };

        let name = if self.arm.is_some() && self.bench.hand == Some(ROTOR.id) {
            match self.arm {
                Some(ArmSize::Large) => "Large aim arm".to_owned(),
                _ => "Small aim arm".to_owned(),
            }
        } else {
            // A weapon mounted more than once: which copy this one is (shooter#125).
            selected
                .and_then(|part| BETA.instance(draft, part.id))
                .map_or_else(
                    || part_name(kind),
                    |instance| crate::overlay::copy_name(draft, instance),
                )
        };
        painter.text(
            x,
            y,
            fitting(painter, text.body, room, &name),
            &name,
            srgb(ORANGE, 1.0),
        );
        y += text.line + if layout.compact { 0.0 } else { 6.0 };
        let mods = self.mods();
        // On a phone a weapon's mods take the sentence's room.
        if !layout.compact || mods.is_empty() {
            let about = if self.arm.is_some() {
                "Carries a gun and turns it toward what you look at. Put a weapon on top."
            } else {
                purpose(kind)
            };
            y = prose(painter, x, y, text.small, room, 4, about, srgb(PALE, 0.85))
                + if layout.compact { 4.0 } else { 10.0 };
        }
        let modification = selected
            .or(self.moving.and_then(|id| draft.part(id)))
            .map_or(self.bench.held_mod(), |part| part.modification);
        let mut figures = part_figures(draft, selected, modification, kind);
        if !layout.compact {
            let turn = selected
                .and_then(|part| part.mount)
                .map_or(self.bench.turn, |mount| mount.orientation);
            if selected.is_none_or(|part| part.mount.is_some()) && turn != Orientation::IDENTITY {
                let (yaw, pitch, roll) = turn.raw();
                figures.push((
                    "Turned",
                    format!("{} {} {}", degrees(yaw), degrees(pitch), degrees(roll)),
                ));
            }
        }
        if selected.is_some() && !layout.compact && !self.fingers_play() {
            figures.push(("Show a hit", "7 damage, 8 acid".to_owned()));
        }
        rows(painter, &mut y, &figures);

        for (rect, target) in buttons {
            let current = selected.and_then(|part| part.modification);
            let (label, key, look) = match target {
                Target::SetMod(choice) => (
                    choice.map_or("No mod", mod_name).to_owned(),
                    "",
                    Look::on(choice == current),
                ),
                other => {
                    let (label, key) = self.action_label(other);
                    let look = match other {
                        Target::Place if self.placeable() => Look::Strong,
                        Target::Place => Look::Off,
                        _ => Look::Plain,
                    };
                    (label.to_owned(), key, look)
                }
            };
            self.press_button(painter, text, rect, target, &label, key, look);
        }
    }

    /// An action's label and its key.
    pub(super) fn action_label(&self, target: Target) -> (&'static str, &'static str) {
        let field = self.field.is_some();
        match target {
            Target::Place if self.moving.is_some() => ("Move here", "Enter"),
            Target::Place if field => ("Mount", "V"),
            Target::Place => ("Place", "Enter"),
            Target::Rotate(Axis::Yaw, _) => ("Turn", "R"),
            Target::Rotate(Axis::Pitch, _) => ("Tilt", if field { "Y" } else { "T" }),
            Target::Rotate(Axis::Roll, _) => ("Roll", "F"),
            Target::Step => (
                match self.step {
                    Step::Quarter => "By 90 deg",
                    Step::Eighth => "By 45 deg",
                    Step::Fine => "By 1 deg",
                },
                "G",
            ),
            Target::NewFrame => ("Start with it", ""),
            Target::Cancel => ("Cancel", if field { "" } else { "Esc" }),
            Target::Move => ("Move", "V"),
            Target::Copy => ("Copy", "C"),
            Target::Remove => ("Remove", "X"),
            Target::TakeOff => ("Take off", "C"),
            Target::Discard => ("Drop", "T"),
            Target::PutBack => ("Put everything back", "V"),
            _ => ("", ""),
        }
    }

    /// A button for `target`, lit under the pointer, with its key on a desktop.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn press_button(
        &self,
        painter: &mut Painter,
        text: Type,
        rect: Rect,
        target: Target,
        label: &str,
        key: &str,
        look: Look,
    ) {
        let hovered = self.hovered() == Some(target);
        let (fill, colour) = match (look, hovered) {
            (Look::Strong, true) => (srgb(ORANGE, 1.0), GRAPHITE),
            (Look::Strong, false) => (srgb(ORANGE, 0.9), GRAPHITE),
            (Look::On, _) => (srgb(OLIVE, 0.9), GRAPHITE),
            (Look::Plain, true) => (srgb(STEEL, 1.0), PALE),
            (Look::Plain, false) => (srgb(STEEL, 0.75), PALE),
            (Look::Off, _) => (srgb(STEEL, 0.3), MUTED),
        };
        if self.field.is_some() && matches!(look, Look::Plain | Look::Off) {
            // Over the arena rather than a panel.
            painter.round_rect(
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                7.0,
                srgb(GRAPHITE, 0.94),
            );
        }
        painter.round_rect(rect.x, rect.y, rect.width, rect.height, 7.0, fill);
        let key = if self.fingers_play() || self.compact() {
            ""
        } else {
            key
        };
        let small = text.small * 0.9;
        let key_width = if key.is_empty() {
            0.0
        } else {
            text_width(key, painter.snap_cell(small)) + 8.0
        };
        let cell = fitting(painter, text.small, rect.width - 8.0 - key_width, label);
        let width = text_width(label, painter.snap_cell(cell));
        let x = rect.x + (rect.width - width - key_width) / 2.0;
        painter.text(
            x,
            rect.y + (rect.height - 7.0 * painter.snap_cell(cell)) / 2.0,
            cell,
            label,
            srgb(colour, if look == Look::Off { 0.7 } else { 1.0 }),
        );
        if !key.is_empty() {
            let tone = if matches!(look, Look::Strong | Look::On) {
                srgb(GRAPHITE, 0.7)
            } else {
                srgb(MUTED, 1.0)
            };
            painter.text(
                x + width + 8.0,
                rect.y + (rect.height - 7.0 * painter.snap_cell(small)) / 2.0,
                small,
                key,
                tone,
            );
        }
    }

    /// The controls panel in the right panel's place: the gait, a row per binding (its input,
    /// command, mode, strength and how many parts it drives), the selected binding's parts, and
    /// the edits. Parts are chosen by clicking them on the robot.
    fn controls_panel(&self, painter: &mut Painter, panel: Rect) {
        painter.rect(
            panel.x,
            panel.y,
            panel.width,
            panel.height,
            srgb(GRAPHITE, 0.95),
        );
        let x = panel.x + 10.0;
        let heading = if self.controls.custom() {
            "CONTROLS"
        } else {
            "CONTROLS: PRESET"
        };
        painter.text(x, panel.y + 10.0, SMALL, heading, srgb(MUTED, 1.0));
        let hovered = self.hovered();
        let bindings = &self.controls.layout().bindings;
        for (rect, target) in control_rows(panel, bindings.len()) {
            let Target::Binding(index) = target else {
                continue;
            };
            let binding = &bindings[index];
            let selected = self.controls.selected == Some(index);
            if selected || hovered == Some(target) {
                painter.rect(
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                    srgb(STEEL, if selected { 0.9 } else { 0.5 }),
                );
            }
            let source = if selected && self.controls.capturing {
                "PRESS".to_owned()
            } else {
                source_name(binding.source)
            };
            let sign = if binding.invert { '-' } else { '+' };
            let row = format!(
                "{source:<8}{} {}{sign}{}",
                &output_name(binding.output)[..3],
                &mode_name(binding.mode)[..1],
                binding.strength,
            );
            painter.text(rect.x + 4.0, rect.y + 2.0, SMALL, &row, srgb(PALE, 1.0));
            painter.text_right(
                rect.x + rect.width - 4.0,
                rect.y + 2.0,
                SMALL,
                &format!("{}P", binding.targets.len()),
                srgb(MUTED, 1.0),
            );
        }
        #[allow(clippy::cast_precision_loss)]
        let detail_y = panel.y + 58.0 + CONTROL_ROW * CONTROL_ROWS as f32 + 6.0;
        let detail = self
            .controls
            .selected
            .and_then(|index| bindings.get(index))
            .map_or_else(
                || {
                    if bindings.len() > CONTROL_ROWS {
                        format!("+{} MORE", bindings.len() - CONTROL_ROWS)
                    } else {
                        "CLICK A ROW, THEN A PART".to_owned()
                    }
                },
                |binding| {
                    let parts: Vec<String> = binding
                        .targets
                        .iter()
                        .map(|target| {
                            format!("{}{}", target.part.0, if target.invert { "-" } else { "" })
                        })
                        .collect();
                    format!("PARTS {}", parts.join(" "))
                },
            );
        painter.text(x, detail_y, SMALL, &detail, srgb(ORANGE, 1.0));
        let gait = format!("Gait: {}", gait_name(self.controls.layout().gait));
        for (rect, target) in control_buttons(panel) {
            let label = match target {
                Target::Edit(ControlEdit::Gait) => gait.as_str(),
                Target::Edit(ControlEdit::Preset) => "Preset",
                Target::Edit(ControlEdit::Add) => "New (part)",
                Target::Edit(ControlEdit::Key) => "Key...",
                Target::Edit(ControlEdit::Mouse) => "Mouse",
                Target::Edit(ControlEdit::Mode) => "Mode",
                Target::Edit(ControlEdit::Output) => "Command",
                Target::Edit(ControlEdit::Invert) => "Invert",
                Target::Edit(ControlEdit::Delete) => "Delete",
                Target::Edit(ControlEdit::Weaker) => "Strength -",
                Target::Edit(ControlEdit::Stronger) => "Strength +",
                Target::Edit(ControlEdit::Part) => "Part +/-",
                Target::Edit(ControlEdit::FlipPart) => "Flip part",
                _ => continue,
            };
            self.press_button(
                painter,
                self.text_sizes(),
                rect,
                target,
                label,
                "",
                Look::Plain,
            );
        }
    }

    /// What there is to say, over the robot's foot: why a placement is refused, what the last
    /// edit did, what the build breaks or lacks, or what to do next.
    fn note(&self, painter: &mut Painter, layout: &Layout, kit_missing: Option<&str>) {
        let draft = self.bench.draft();
        let refused = self.proposal.as_ref().and_then(|proposal| {
            let error = proposal.verdict.err()?;
            Some(describe(draft, error, None))
        });
        let held = self.bench.hand.is_some();
        let waiting = held && self.pinned.is_none() && self.proposal.is_none();
        let (note, tone) = if let Some(reason) = refused {
            (reason, RED)
        } else if let Some(notice) = self.notice.clone() {
            (notice, ORANGE)
        } else if waiting && !self.fits.iter().any(|fits| *fits) {
            ("It fits nowhere on this robot".to_owned(), RED)
        } else if waiting && self.moving.is_some() {
            ("Choose where it goes".to_owned(), MUTED)
        } else if let Err(error) = self.bench.check() {
            (error.to_string(), RED)
        } else if let Some(supply) = supply_line(draft).filter(|_| !held) {
            (supply, ORANGE)
        } else if let Some(kit) = kit_missing {
            (kit.to_owned(), MUTED)
        } else if self.fingers_play() && held {
            (
                "Tap a lit mount to try it there. Drag to look around".to_owned(),
                MUTED,
            )
        } else if self.fingers_play() && self.bench.selected.is_none() && !self.bench.history().0 {
            (
                "Tap a part on the left, or one on the robot".to_owned(),
                MUTED,
            )
        } else {
            return;
        };
        let stage = layout.stage();
        pill(painter, layout.text, stage, &note, tone);
    }
}

/// `note` in a box at the foot of `stage`.
pub(super) fn pill(painter: &mut Painter, text: Type, stage: Rect, note: &str, tone: u32) {
    let cell = painter.snap_cell(text.small);
    let room = (stage.width - 24.0).max(80.0);
    let mut lines = wrap_prose(note, (room - 20.0).min(520.0), cell);
    lines.truncate(3);
    let step = 9.5 * cell;
    #[allow(clippy::cast_precision_loss)]
    let height = lines.len() as f32 * step + 12.0;
    let width = lines
        .iter()
        .map(|line| prose_width(line, cell))
        .fold(0.0, f32::max)
        + 24.0;
    let x = stage.x + (stage.width - width) / 2.0;
    let y = stage.y + stage.height - height - 12.0;
    painter.round_rect(x, y, width, height, 8.0, srgb(GRAPHITE, 0.94));
    painter.rect(x, y + 8.0, 3.0, height - 16.0, srgb(tone, 1.0));
    let colour = if tone == MUTED { PALE } else { tone };
    for (index, line) in lines.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let at = y + 7.0 + index as f32 * step;
        painter.prose(x + 13.0, at, cell, line, srgb(colour, 1.0));
    }
}

/// How a button looks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Look {
    Plain,
    /// The main thing to do.
    Strong,
    /// A switch that is on.
    On,
    /// It does nothing now.
    Off,
}

impl Look {
    pub const fn on(on: bool) -> Self {
        if on { Self::On } else { Self::Plain }
    }
}

/// The largest text cell up to `cell` in which `label` fits `room`.
pub(super) fn fitting(painter: &Painter, cell: f32, room: f32, label: &str) -> f32 {
    let mut cell = painter.snap_cell(cell);
    let step = 0.5 / painter.scale;
    while cell > 2.0 * step && text_width(label, cell) > room {
        cell -= step;
    }
    cell
}

pub(super) fn centred(
    painter: &mut Painter,
    middle: f32,
    y: f32,
    cell: f32,
    room: f32,
    label: &str,
    color: Vec4,
) {
    let cell = fitting(painter, cell, room, label);
    let width = text_width(label, cell);
    painter.text(middle - width / 2.0, y, cell, label, color);
}

pub(super) fn outline(painter: &mut Painter, rect: Rect, line: f32, color: Vec4) {
    painter.frame(rect.x, rect.y, rect.width, rect.height, line, color);
}

/// Up to `most` lines of `text` in sentence case from `y`; where the next line would go.
#[allow(clippy::too_many_arguments)]
fn prose(
    painter: &mut Painter,
    x: f32,
    mut y: f32,
    cell: f32,
    room: f32,
    most: usize,
    text: &str,
    color: Vec4,
) -> f32 {
    let cell = painter.snap_cell(cell);
    for line in wrap_prose(text, room, cell).into_iter().take(most) {
        painter.prose(x, y, cell, &line, color);
        y += 9.5 * cell;
    }
    y
}

fn wrap_prose(text: &str, width: f32, cell: f32) -> Vec<String> {
    wrapped(text, width, |line| prose_width(line, cell))
}

/// `text` broken at spaces into lines at most `width` layout units wide in a font of `cell`.
fn wrap(text: &str, width: f32, cell: f32) -> Vec<String> {
    wrapped(text, width, |line| text_width(line, cell))
}

fn wrapped(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if measure(&format!("{line} {word}")) <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

/// The robot's totals, for people rather than for the validator.
fn robot_figures(build: &Assembly) -> Vec<(&'static str, String)> {
    let budget = BETA.budget(build);
    let health: u32 = build
        .parts()
        .iter()
        .filter_map(|part| BETA.part_type(part.kind))
        .map(|kind| u32::from(kind.health))
        .sum();
    let recharge = budget.burn * Pool::of(build).electricity_per_fuel();
    vec![
        (
            "Runs on",
            if budget.power == Power::Electric {
                "Electricity".to_owned()
            } else {
                "Fuel".to_owned()
            },
        ),
        ("Parts", format!("{} of {MAX_PARTS}", budget.parts)),
        ("Health", health.to_string()),
        ("Weight", format!("{} kg", budget.mass)),
        ("Electricity", budget.capacity.to_string()),
        ("Recharge", format!("{recharge} / s")),
        ("Fuel", budget.fuel.to_string()),
    ]
}

/// A part's figures, what matters most about it first.
fn part_figures(
    build: &Assembly,
    selected: Option<&shooter_sim::robot::Part>,
    modification: Option<ModId>,
    kind: &PartType,
) -> Vec<(&'static str, String)> {
    let mut rows = Vec::new();
    let modification = modification.and_then(|id| BETA.modification(id));
    if let Some(weapon) = weapon_of(kind) {
        let tuning = modification.map_or(Tuning::BASE, |modification| modification.tuning);
        let refire = tuning.refire_ticks(weapon).max(1);
        let hz = f32::from(TICK_HZ);
        #[allow(clippy::cast_precision_loss)]
        let rate = hz / refire as f32;
        #[allow(clippy::cast_precision_loss)]
        let metres = |units: i32| format!("{:.0} m", units as f32 / 100.0);
        let each = |damage: i32| {
            if refire == 1 {
                format!("{} / s", damage * i32::from(TICK_HZ))
            } else {
                damage.to_string()
            }
        };
        match tuning.delivery(weapon) {
            Delivery::Hitscan {
                damage,
                range_units,
            }
            | Delivery::Bullet {
                damage,
                range_units,
            } => {
                rows.push(("Damage", each(damage)));
                rows.push(("Range", metres(range_units)));
            }
            Delivery::Pellets { damage } => {
                rows.push(("Damage", format!("{} x {damage}", PELLETS.len())));
            }
            Delivery::Flame { damage } => rows.push(("Damage", each(damage))),
            _ => {}
        }
        if refire > 1 {
            rows.push(("Shots", format!("{rate:.1} / s")));
        }
        #[allow(clippy::cast_precision_loss)]
        let cost = tuning.energy(weapon) as f32 / shooter_sim::energy::MILLI as f32;
        let unit = resource_text(weapon.resource());
        rows.push(if refire == 1 {
            ("Uses", format!("{:.0} {unit} / s", cost * hz))
        } else {
            ("Uses", format!("{cost:.0} {unit}"))
        });
    }
    if kind.capacity > 0 || matches!(kind.kind, Kind::Chassis(_)) {
        let capacity = selected.map_or(kind.capacity, |part| {
            shooter_sim::robot::capacity(part, kind)
        });
        rows.push(("Stores", format!("{capacity} electricity")));
    }
    if kind.fuel > 0 {
        rows.push(("Stores", format!("{} fuel", kind.fuel)));
    }
    if kind.burn > 0 {
        // At the rate of the chassis on the bench (shooter#130).
        let rate = Pool::of(build).electricity_per_fuel();
        rows.push((
            "Makes",
            format!("{} electricity / s", u32::from(kind.burn) * rate),
        ));
        rows.push(("Burns", format!("{} fuel / s", kind.burn)));
    }
    if kind.drive.torque > 0 {
        rows.push(("Uses", format!("up to {} / s", kind.drive.draw)));
    }
    let points = kind.points + modification.map_or(0, |modification| modification.points);
    let mass = kind.mass + modification.map_or(0, |modification| modification.mass);
    rows.push(("Points", points.to_string()));
    rows.push(("Health", kind.health.to_string()));
    rows.push(("Weight", format!("{mass} kg")));
    rows
}

/// A resource's name in the figures.
pub(super) const fn resource_text(resource: Resource) -> &'static str {
    match resource {
        Resource::Electricity => "electricity",
        Resource::Fuel => "fuel",
    }
}

/// The binding rows the controls panel shows.
pub(super) const CONTROL_ROWS: usize = 14;
const CONTROL_ROW: f32 = 18.0;
const SMALL: f32 = 1.8;

/// The controls panel's binding rows (the first [`CONTROL_ROWS`] of `count`).
pub(super) fn control_rows(panel: Rect, count: usize) -> Vec<(Rect, Target)> {
    (0..count.min(CONTROL_ROWS))
        .map(|index| {
            #[allow(clippy::cast_precision_loss)]
            let y = panel.y + 58.0 + CONTROL_ROW * index as f32;
            (
                Rect::new(panel.x + 6.0, y, panel.width - 12.0, CONTROL_ROW),
                Target::Binding(index),
            )
        })
        .collect()
}

/// The controls panel's buttons: the gait at the top and the edits in pairs at the foot.
pub(super) fn control_buttons(panel: Rect) -> Vec<(Rect, Target)> {
    let x = panel.x + 10.0;
    let full = panel.width - 20.0;
    let half = (panel.width - 26.0) / 2.0;
    let mut buttons = vec![(
        Rect::new(x, panel.y + 28.0, full, 24.0),
        Target::Edit(ControlEdit::Gait),
    )];
    #[allow(clippy::cast_precision_loss)]
    let mut y = panel.y + 58.0 + CONTROL_ROW * CONTROL_ROWS as f32 + 30.0;
    for (left, right) in [
        (ControlEdit::Preset, ControlEdit::Add),
        (ControlEdit::Key, ControlEdit::Mouse),
        (ControlEdit::Mode, ControlEdit::Output),
        (ControlEdit::Invert, ControlEdit::Delete),
        (ControlEdit::Weaker, ControlEdit::Stronger),
        (ControlEdit::Part, ControlEdit::FlipPart),
    ] {
        buttons.push((Rect::new(x, y, half, 30.0), Target::Edit(left)));
        buttons.push((
            Rect::new(x + half + 6.0, y, half, 30.0),
            Target::Edit(right),
        ));
        y += 34.0;
    }
    buttons
}

/// The first thing `build`'s powertrain cannot supply ([`shooter_sim::robot::Catalog::notices`])
/// and how many more there are, if any.
#[must_use]
pub fn supply_line(build: &Assembly) -> Option<String> {
    let notices = BETA.notices(build);
    let first = notices.first()?;
    let more = match notices.len() - 1 {
        0 => String::new(),
        more => format!(" (+{more} more)"),
    };
    Some(format!("Supply: {first}{more}"))
}
