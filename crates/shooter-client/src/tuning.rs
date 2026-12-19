//! The handling panel (shooter#223, Atlas D2.i223.1): in a match running in this process
//! (practice and the menu's offline bot match), F7 opens a panel over the right of the screen
//! that tunes the match's handling live, knob by knob ([`shooter_sim::handling::Handling`]), or
//! puts one of the presets back, and saves what was found as the Custom handling the menu's
//! Practice page offers ([`crate::prefs::Prefs::custom`]). Everyone in the match, bots too,
//! plays the handling it shows from the next tick. It decides nothing itself: it hands back what
//! was clicked ([`Action`]) for the app to apply to the match.

use crate::menu::{Rect, button};
use crate::overlay::palette::{MUTED, ORANGE, PALE, SHADOW};
use crate::overlay::{Painter, srgb};
use crate::ui::Item;
use render_engine::glam::Vec2;
use shooter_sim::handling::{Handling, Preset};

/// Each knob's row: its label, its step and how it reads.
const KNOBS: [(&str, u16, Unit); Handling::KNOBS - 1] = [
    ("Leg speed", 50, Unit::Percent),
    ("Turn rate", 1_000, Unit::Rate),
    ("Load slowdown", 100, Unit::Percent),
    ("Damage slowdown", 100, Unit::Percent),
    ("Jump", 50, Unit::Percent),
    ("Shot spread moving", 50, Unit::Percent),
    ("Wheel speed", 100, Unit::Percent),
    ("Track speed", 100, Unit::Percent),
    ("Wheel torque", 100, Unit::Percent),
    ("Steering lock", 100, Unit::Percent),
];

#[derive(Clone, Copy)]
enum Unit {
    /// Thousandths, read as a percentage.
    Percent,
    /// Milliradians a second, read in radians a second.
    Rate,
}

/// What a click on the panel asks for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    /// The match plays this handling from now on.
    Play(Handling),
    /// Keep this handling as the Custom one.
    Save(Handling),
    Close,
}

/// A clickable item of the panel.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    /// A knob (by its index in [`Handling::NAMES`]) a step down or up.
    Down(usize),
    Up(usize),
    Preset(Preset),
    Save,
    Close,
}

/// The panel's layout width (of the 720-high layout).
const WIDTH: f32 = 400.0;
const ROW: f32 = 36.0;
const TOP: f32 = 116.0;

/// Whether the panel is open, and its last word.
#[derive(Clone, Debug, Default)]
pub struct Panel {
    pub open: bool,
    pub notice: Option<String>,
}

/// The layout's scale and width for a `width` × `height` frame.
#[allow(clippy::cast_precision_loss)]
fn scale(width: u32, height: u32) -> (f32, f32) {
    let scale = height.max(1) as f32 / 720.0;
    (scale, width as f32 / scale)
}

/// Every item of the panel on a `width` × `height` frame, in layout units.
fn layout(width: u32, height: u32) -> (f32, Vec<(Rect, Target)>) {
    let (_, room) = scale(width, height);
    let left = (room - WIDTH - 24.0).max(16.0);
    let mut targets = vec![(
        Rect::new(left + WIDTH - 44.0, TOP - 64.0, 40.0, 36.0),
        Target::Close,
    )];
    let each = (WIDTH - 20.0) / 3.0;
    for (index, preset) in Preset::ALL.into_iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let x = left + index as f32 * (each + 10.0);
        targets.push((Rect::new(x, TOP, each, 36.0), Target::Preset(preset)));
    }
    for knob in 0..KNOBS.len() {
        #[allow(clippy::cast_precision_loss)]
        let y = TOP + 56.0 + knob as f32 * ROW;
        targets.push((
            Rect::new(left + WIDTH - 180.0, y, 36.0, 30.0),
            Target::Down(knob),
        ));
        targets.push((
            Rect::new(left + WIDTH - 36.0, y, 36.0, 30.0),
            Target::Up(knob),
        ));
    }
    #[allow(clippy::cast_precision_loss)]
    let y = TOP + 56.0 + KNOBS.len() as f32 * ROW + 8.0;
    targets.push((Rect::new(left, y, WIDTH, 40.0), Target::Save));
    (left, targets)
}

/// The panel's item at `at` (the frame's pixels), if any.
#[must_use]
pub fn target(width: u32, height: u32, at: Vec2) -> Option<Target> {
    let (scale, _) = scale(width, height);
    layout(width, height)
        .1
        .into_iter()
        .find(|(rect, _)| rect.scaled(scale).contains_pixels(at))
        .map(|(_, target)| target)
}

/// Where `target` is on a `width` × `height` frame (its centre, the frame's pixels): scripted
/// checks click it.
#[must_use]
pub fn at(width: u32, height: u32, target: Target) -> Option<Vec2> {
    let (scale, _) = scale(width, height);
    layout(width, height)
        .1
        .into_iter()
        .find(|(_, at)| *at == target)
        .map(|(rect, _)| rect.scaled(scale).centre())
}

/// What clicking `target` does to a match playing `handling`.
#[must_use]
pub fn act(target: Target, handling: Handling) -> Action {
    let stepped = |knob: usize, up: bool| {
        let mut values = handling.values();
        let step = KNOBS[knob].1;
        values[knob] = if up {
            values[knob].saturating_add(step)
        } else {
            values[knob].saturating_sub(step)
        };
        Action::Play(Handling::from_values(values))
    };
    match target {
        Target::Down(knob) => stepped(knob, false),
        Target::Up(knob) => stepped(knob, true),
        Target::Preset(preset) => Action::Play(preset.handling()),
        Target::Save => Action::Save(handling),
        Target::Close => Action::Close,
    }
}

/// How a knob's value reads.
fn reading(knob: usize, value: u16) -> String {
    match KNOBS[knob].2 {
        Unit::Percent => format!("{} %", u32::from(value) / 10),
        Unit::Rate => format!("{:.0} rad/s", f32::from(value) / 1_000.0),
    }
}

impl Panel {
    /// The panel drawn on a `width` × `height` frame for a match playing `handling`, the
    /// pointer at `pointer` (the frame's pixels).
    #[must_use]
    pub fn items(&self, width: u32, height: u32, handling: Handling, pointer: Vec2) -> Vec<Item> {
        let (scale, _) = scale(width, height);
        let mut painter = Painter {
            quads: Vec::with_capacity(512),
            scale,
        };
        let hovered = target(width, height, pointer);
        let (left, targets) = layout(width, height);
        #[allow(clippy::cast_precision_loss)]
        let bottom = TOP + 56.0 + KNOBS.len() as f32 * ROW + 96.0;
        painter.round_rect(
            left - 16.0,
            TOP - 72.0,
            WIDTH + 32.0,
            bottom - TOP + 72.0,
            10.0,
            srgb(SHADOW, 0.86),
        );
        painter.text(left, TOP - 60.0, 2.6, "Handling", srgb(PALE, 1.0));
        let preset = handling.preset().map_or("Custom", crate::menu::preset_name);
        painter.text(
            left,
            TOP - 30.0,
            1.6,
            &format!("{preset} · everyone in this match, from now"),
            srgb(MUTED, 1.0),
        );
        let values = handling.values();
        for (rect, target) in targets {
            let lit = hovered == Some(target);
            match target {
                Target::Close => button(&mut painter, rect, "X", lit, false),
                Target::Preset(preset) => button(
                    &mut painter,
                    rect,
                    crate::menu::preset_name(preset),
                    lit,
                    handling.preset() == Some(preset),
                ),
                Target::Down(knob) => {
                    painter.text(left, rect.y + 8.0, 1.8, KNOBS[knob].0, srgb(PALE, 1.0));
                    button(&mut painter, rect, "-", lit, false);
                    let value = reading(knob, values[knob]);
                    let changed = values[knob] != Handling::SIMULATION.values()[knob];
                    painter.text(
                        rect.x + 44.0,
                        rect.y + 8.0,
                        1.8,
                        &value,
                        srgb(if changed { ORANGE } else { PALE }, 1.0),
                    );
                }
                Target::Up(_) => button(&mut painter, rect, "+", lit, false),
                Target::Save => button(&mut painter, rect, "Save as Custom", lit, true),
            }
        }
        let note = self
            .notice
            .as_deref()
            .unwrap_or("F7 closes · orange: not the simulation's value");
        painter.text(left, bottom - 30.0, 1.5, note, srgb(MUTED, 1.0));
        painter.quads
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_buttons_step_the_knobs_within_bounds_and_put_presets_back() {
        let arcade = Handling::ARCADE;
        assert_eq!(
            act(Target::Up(1), Handling::ASSISTED),
            Action::Play(Handling {
                turn: 21_000,
                ..Handling::ASSISTED
            })
        );
        assert_eq!(act(Target::Up(1), arcade), Action::Play(arcade));
        // Load slowdown is already none in arcade: it stays at none.
        assert_eq!(act(Target::Down(2), arcade), Action::Play(arcade));
        let mut handling = Handling::SIMULATION;
        for _ in 0..100 {
            let Action::Play(next) = act(Target::Up(0), handling) else {
                panic!("a step plays");
            };
            handling = next;
        }
        assert_eq!(handling.speed, Handling::MAX_PERMILLE);
        assert_eq!(
            act(Target::Preset(Preset::Assisted), handling),
            Action::Play(Handling::ASSISTED)
        );
        assert_eq!(act(Target::Save, handling), Action::Save(handling));
        assert_eq!(reading(1, 20_000), "20 rad/s");
        assert_eq!(reading(0, 1_330), "133 %");
    }

    #[test]
    fn every_item_is_found_where_it_is_drawn_on_any_screen() {
        for (width, height) in [(1280, 720), (1920, 1080), (844, 390), (390, 844)] {
            let (_, targets) = layout(width, height);
            for (_, target) in targets {
                let at = at(width, height, target).unwrap();
                assert_eq!(
                    super::target(width, height, at),
                    Some(target),
                    "{width}x{height}"
                );
            }
            let panel = Panel {
                open: true,
                notice: None,
            };
            assert!(
                !panel
                    .items(width, height, Handling::ARCADE, Vec2::ZERO)
                    .is_empty()
            );
        }
    }
}
