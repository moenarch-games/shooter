//! The balance menu: where whoever hosts a match changes its numbers
//! ([`shooter_sim::balance::Balance`]), each in percent of the shipped one with what that makes
//! of it beside it. It is a page of the main menu (from Practice and Private Match,
//! [`crate::menu`]), whose numbers the next match starts with, and a panel over a match (F8 or
//! its button), whose numbers everyone in it plays from the next tick: in a match in this process
//! and in a private match the person made ([`crate::private::Hosting`]). In any other match the
//! panel only shows them. It decides nothing itself: it hands back the balance asked for.

use crate::menu::{Rect, button};
use crate::overlay::palette::{MUTED, ORANGE, PALE, SHADOW};
use crate::overlay::{Painter, srgb, text_width, weapon_name};
use crate::ui::Item;
use render_engine::glam::Vec2;
use shooter_sim::Weapon;
use shooter_sim::balance::{Balance, General, Knob, Stat};
use shooter_sim::robot::Tuning;
use shooter_sim::session::{ACID_POOL_DAMAGE, OIL_FIRE_DAMAGE, RESPAWN_TICKS};
use shooter_sim::weapons::Delivery;

/// The pages the numbers are on.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Tab {
    #[default]
    Damage,
    Interval,
    Energy,
    Match,
}

impl Tab {
    pub const ALL: [Self; 4] = [Self::Damage, Self::Interval, Self::Energy, Self::Match];

    const fn name(self) -> &'static str {
        match self {
            Self::Damage => "Damage",
            Self::Interval => "Fire time",
            Self::Energy => "Energy",
            Self::Match => "Match",
        }
    }

    const fn of(knob: Knob) -> Self {
        match knob {
            Knob::Weapon(_, Stat::Damage) => Self::Damage,
            Knob::Weapon(_, Stat::Interval) => Self::Interval,
            Knob::Weapon(_, Stat::Energy) => Self::Energy,
            Knob::General(_) => Self::Match,
        }
    }

    fn knobs(self) -> impl Iterator<Item = Knob> {
        Knob::all().filter(move |knob| Self::of(*knob) == self)
    }
}

/// A clickable item.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    Tab(Tab),
    /// A number a step down or up.
    Down(Knob),
    Up(Knob),
    /// Every number as shipped.
    Reset,
    /// Closes the panel over a match.
    Close,
}

impl Target {
    /// Its name in the menu's readout.
    #[must_use]
    pub fn name(self) -> String {
        match self {
            Self::Tab(tab) => format!("Tab:{tab:?}"),
            Self::Down(knob) => format!("Down:{}", knob.key()),
            Self::Up(knob) => format!("Up:{}", knob.key()),
            Self::Reset => "Reset".to_owned(),
            Self::Close => "Close".to_owned(),
        }
    }
}

/// Where the numbers are drawn, in layout units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub left: f32,
    pub top: f32,
    pub width: f32,
}

/// The widest the numbers are drawn.
pub const WIDTH: f32 = 400.0;
const ROW: f32 = 40.0;
/// The most rows a page has: a weapon each.
#[allow(clippy::cast_precision_loss)]
const ROWS: f32 = Weapon::ALL.len() as f32;
/// The rows' top, and their end, below the place's top.
const FIRST: f32 = 48.0;
const END: f32 = FIRST + ROWS * ROW;
/// The panel's top over a match.
const TOP: f32 = 124.0;

/// The items at `place` on the page `tab`; only its pages unless `editable`.
#[must_use]
pub fn layout(place: Place, tab: Tab, editable: bool) -> Vec<(Rect, Target)> {
    let Place { left, top, width } = place;
    let each = (width - 24.0) / 4.0;
    let mut x = left;
    let mut targets = Vec::new();
    for tab in Tab::ALL {
        targets.push((Rect::new(x, top, each, 36.0), Target::Tab(tab)));
        x += each + 8.0;
    }
    if !editable {
        return targets;
    }
    let mut y = top + FIRST;
    for knob in tab.knobs() {
        let right = left + width;
        targets.push((Rect::new(right - 138.0, y, 36.0, 32.0), Target::Down(knob)));
        targets.push((Rect::new(right - 36.0, y, 36.0, 32.0), Target::Up(knob)));
        y += ROW;
    }
    targets.push((Rect::new(left, top + END + 4.0, width, 36.0), Target::Reset));
    targets
}

/// `percent` a step up or down: fine below the shipped value, coarser far above it.
const fn stepped(percent: u16, up: bool) -> u16 {
    if up {
        percent
            + match percent {
                0..100 => 5,
                100..200 => 10,
                _ => 25,
            }
    } else {
        percent.saturating_sub(match percent {
            0..=100 => 5,
            101..=200 => 10,
            _ => 25,
        })
    }
}

/// The balance clicking `target` asks for of a match playing `balance`; none if it changes no
/// number.
#[must_use]
pub fn changed(target: Target, balance: Balance) -> Option<Balance> {
    match target {
        Target::Down(knob) => Some(balance.with(knob, stepped(balance.get(knob), false))),
        Target::Up(knob) => Some(balance.with(knob, stepped(balance.get(knob), true))),
        Target::Reset => Some(Balance::STANDARD),
        Target::Tab(_) | Target::Close => None,
    }
}

const fn general_name(general: General) -> &'static str {
    match general {
        General::PartHealth => "Part health",
        General::MoveSpeed => "Move speed",
        General::Jump => "Jump",
        General::Generators => "Generators",
        General::Resupply => "Resupply",
        General::Repair => "Field repair",
        General::SelfDestruct => "Self-destruct",
        General::Respawn => "Respawn",
        General::Pads => "Pickup pads",
    }
}

fn label(knob: Knob) -> &'static str {
    match knob {
        Knob::Weapon(weapon, _) => weapon_name(weapon),
        Knob::General(general) => general_name(general),
    }
}

/// `value` with at most one decimal.
fn short(value: f32) -> String {
    let text = format!("{value:.1}");
    text.strip_suffix(".0").map_or(text.clone(), str::to_owned)
}

/// What `knob` comes to in the game's own units with `balance` (an unmodded weapon).
#[allow(clippy::cast_precision_loss)]
fn figure(knob: Knob, balance: &Balance) -> String {
    let share = f32::from(balance.get(knob)) / 100.0;
    match knob {
        Knob::Weapon(weapon, Stat::Damage) => {
            let (damage, unit) = match weapon.delivery() {
                Delivery::Bullet { damage, .. } => (damage, "a bullet"),
                Delivery::Hitscan { damage, .. } | Delivery::Flame { damage }
                    if weapon.continuous() =>
                {
                    (damage * i32::from(shooter_sim::TICK_HZ), "a second")
                }
                Delivery::Hitscan { damage, .. } | Delivery::Flame { damage } => (damage, "a shot"),
                Delivery::Pellets { damage } => (damage, "a pellet"),
                Delivery::Rocket => (shooter_sim::weapons::SPLASH_DAMAGE, "at most"),
                Delivery::Melee => (shooter_sim::melee::BLADE.damage, "a swing"),
                Delivery::Liquid(shooter_sim::liquid::Fluid::Acid) => {
                    (ACID_POOL_DAMAGE * 2, "a second")
                }
                Delivery::Liquid(shooter_sim::liquid::Fluid::Oil) => {
                    (OIL_FIRE_DAMAGE * 2, "a second")
                }
                Delivery::Grapple => (0, ""),
            };
            format!("{} {unit}", short(damage as f32 * share))
        }
        Knob::Weapon(weapon, Stat::Interval) => {
            let ticks = balance.tune(weapon, Tuning::BASE).refire_ticks(weapon);
            format!("{:.2} s", ticks as f32 / f32::from(shooter_sim::TICK_HZ))
        }
        Knob::Weapon(weapon, Stat::Energy) => {
            let one = balance.cost(weapon, weapon.energy()) as f32 / 1_000.0;
            if weapon.continuous() {
                format!("{} a second", short(one * f32::from(shooter_sim::TICK_HZ)))
            } else {
                format!("{} a shot", short(one))
            }
        }
        Knob::General(General::Respawn) => {
            let ticks = balance.scaled(General::Respawn, RESPAWN_TICKS);
            format!(
                "{} s",
                short(ticks as f32 / f32::from(shooter_sim::TICK_HZ))
            )
        }
        Knob::General(general) => match general {
            General::PartHealth => "Damage a part takes",
            General::MoveSpeed => "Legs, wheels, tracks",
            General::Jump => "From the legs",
            General::Generators => "Energy made",
            General::Resupply => "Filling at stations",
            General::Repair => "Speed",
            General::SelfDestruct => "Damage",
            General::Pads | General::Respawn => "Wait for the next item",
        }
        .to_owned(),
    }
}

/// Draws the numbers of `balance` at `place` on the page `tab`, the pointer on `hovered`.
pub(crate) fn draw(
    painter: &mut Painter,
    place: Place,
    tab: Tab,
    balance: &Balance,
    hovered: Option<Target>,
    editable: bool,
) {
    let right = place.left + place.width;
    let cell = painter.snap_cell(1.8);
    for (row, knob) in (0_u8..).zip(tab.knobs()) {
        let y = place.top + FIRST + f32::from(row) * ROW;
        painter.text(place.left, y + 1.0, 1.8, label(knob), srgb(PALE, 1.0));
        let note = figure(knob, balance);
        painter.text(place.left, y + 19.0, 1.4, &note, srgb(MUTED, 1.0));
        let percent = balance.get(knob);
        let value = format!("{percent} %");
        let colour = if percent == 100 { PALE } else { ORANGE };
        // Centred between its buttons.
        let x = right - 69.0 - text_width(&value, cell) / 2.0;
        painter.text(x, y + 9.0, 1.8, &value, srgb(colour, 1.0));
    }
    for (rect, target) in layout(place, tab, editable) {
        let lit = hovered == Some(target);
        match target {
            Target::Tab(other) => button(painter, rect, other.name(), lit, other == tab),
            Target::Down(_) => button(painter, rect, "-", lit, false),
            Target::Up(_) => button(painter, rect, "+", lit, false),
            Target::Reset => button(painter, rect, "Reset all to 100 %", lit, false),
            Target::Close => {}
        }
    }
}

/// The panel over a match: whether it is open, its page, and its last word.
#[derive(Clone, Debug, Default)]
pub struct Panel {
    pub open: bool,
    pub tab: Tab,
    pub notice: Option<String>,
}

/// A `width` × `height` frame's layout scale, and the panel's place on it.
#[allow(clippy::cast_precision_loss)]
fn over_match(width: u32, height: u32) -> (f32, Place) {
    let scale = height.max(1) as f32 / 720.0;
    let room = width as f32 / scale;
    let width = WIDTH.min(room - 40.0);
    let place = Place {
        left: (room - width - 24.0).max(20.0),
        top: TOP,
        width,
    };
    (scale, place)
}

/// Where a match's Balance button is on a `width` × `height` frame, in its pixels: beside the
/// Leave button, or under the match's label on a narrow screen.
#[must_use]
pub fn open_button(width: u32, height: u32) -> Rect {
    #[allow(clippy::cast_precision_loss)]
    let scale = height.max(1) as f32 / 720.0;
    #[allow(clippy::cast_precision_loss)]
    let room = width as f32 / scale;
    let rect = if room >= 500.0 {
        Rect::new(room / 2.0 + 110.0, 18.0, 130.0, 44.0)
    } else {
        Rect::new(room / 2.0 - 65.0, 108.0, 130.0, 40.0)
    };
    rect.scaled(scale)
}

/// The Balance button drawn at `rect` ([`open_button`]) on a frame `height` high.
#[must_use]
pub fn open_button_items(rect: Rect, height: u32, lit: bool) -> Vec<Item> {
    #[allow(clippy::cast_precision_loss)]
    let scale = height.max(1) as f32 / 720.0;
    let mut painter = Painter {
        quads: Vec::new(),
        scale,
    };
    button(
        &mut painter,
        rect.scaled(1.0 / scale),
        "Balance",
        lit,
        false,
    );
    painter.quads
}

impl Panel {
    /// Its items on a `width` × `height` frame, in the frame's pixels.
    fn targets(&self, width: u32, height: u32, editable: bool) -> Vec<(Rect, Target)> {
        let (scale, place) = over_match(width, height);
        let close = Rect::new(place.left + place.width - 40.0, TOP - 48.0, 40.0, 36.0);
        let mut targets = vec![(close, Target::Close)];
        targets.extend(layout(place, self.tab, editable));
        targets
            .into_iter()
            .map(|(rect, target)| (rect.scaled(scale), target))
            .collect()
    }

    /// Its item at `at` (the frame's pixels), if any.
    #[must_use]
    pub fn target(&self, width: u32, height: u32, at: Vec2, editable: bool) -> Option<Target> {
        self.targets(width, height, editable)
            .into_iter()
            .find(|(rect, _)| rect.contains_pixels(at))
            .map(|(_, target)| target)
    }

    /// Where `target` is on a `width` × `height` frame (its centre, the frame's pixels): scripted
    /// checks click it.
    #[must_use]
    pub fn at(&self, width: u32, height: u32, target: Target) -> Option<Vec2> {
        self.targets(width, height, true)
            .into_iter()
            .find(|(_, at)| *at == target)
            .map(|(rect, _)| rect.centre())
    }

    /// The panel drawn on a `width` × `height` frame over a match playing `balance`, which the
    /// person may change if it is `editable`, the pointer at `pointer` (the frame's pixels).
    #[must_use]
    pub fn items(
        &self,
        width: u32,
        height: u32,
        balance: &Balance,
        editable: bool,
        pointer: Vec2,
    ) -> Vec<Item> {
        let (scale, place) = over_match(width, height);
        let mut painter = Painter {
            quads: Vec::with_capacity(1_024),
            scale,
        };
        let hovered = self.target(width, height, pointer, editable);
        painter.round_rect(
            place.left - 16.0,
            TOP - 60.0,
            place.width + 32.0,
            60.0 + END + 72.0,
            10.0,
            srgb(SHADOW, 0.86),
        );
        painter.text(place.left, TOP - 46.0, 2.6, "Balance", srgb(PALE, 1.0));
        let close = Rect::new(place.left + place.width - 40.0, TOP - 48.0, 40.0, 36.0);
        let lit = hovered == Some(Target::Close);
        button(&mut painter, close, "X", lit, false);
        draw(&mut painter, place, self.tab, balance, hovered, editable);
        let note = self.notice.as_deref().unwrap_or(if editable {
            "For everyone in this match, from now"
        } else {
            "Only the host can change these"
        });
        painter.text(place.left, TOP + END + 48.0, 1.5, note, srgb(MUTED, 1.0));
        painter.quads
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RAIL: Knob = Knob::Weapon(Weapon::RailGun, Stat::Damage);

    #[test]
    fn its_buttons_step_a_number_and_put_every_one_back() {
        let up = changed(Target::Up(RAIL), Balance::STANDARD).unwrap();
        assert_eq!(up.get(RAIL), 110);
        assert_eq!(figure(RAIL, &up), "93.5 a shot");
        // Down again is where it was, and on from there.
        let back = changed(Target::Down(RAIL), up).unwrap();
        assert_eq!(back, Balance::STANDARD);
        assert_eq!(changed(Target::Down(RAIL), back).unwrap().get(RAIL), 95);
        let most = (0..100).fold(up, |balance, _| changed(Target::Up(RAIL), balance).unwrap());
        assert_eq!(most.get(RAIL), 500);
        let none = (0..100).fold(up, |balance, _| {
            changed(Target::Down(RAIL), balance).unwrap()
        });
        assert_eq!(none.get(RAIL), 0);
        assert_eq!(changed(Target::Reset, most), Some(Balance::STANDARD));
        assert_eq!(changed(Target::Close, most), None);
        let respawn = Knob::General(General::Respawn);
        assert_eq!(figure(respawn, &most.with(respawn, 50)), "5 s");
    }

    #[test]
    fn every_number_is_found_where_it_is_drawn_on_any_screen() {
        let mut found = 0;
        for (width, height) in [(1280, 720), (1920, 1080), (844, 390), (390, 844)] {
            for tab in Tab::ALL {
                let panel = Panel {
                    open: true,
                    tab,
                    notice: None,
                };
                #[allow(clippy::cast_precision_loss)]
                let frame = Vec2::new(width as f32, height as f32);
                for (_, target) in panel.targets(width, height, true) {
                    let at = panel.at(width, height, target).unwrap();
                    assert!(at.cmpge(Vec2::ZERO).all() && at.cmple(frame).all());
                    assert_eq!(panel.target(width, height, at, true), Some(target));
                    found += usize::from(matches!(target, Target::Up(_)));
                    if matches!(target, Target::Up(_) | Target::Reset) {
                        assert_eq!(panel.target(width, height, at, false), None, "a guest's");
                    }
                }
                assert!(
                    !panel
                        .items(width, height, &Balance::STANDARD, true, Vec2::ZERO)
                        .is_empty()
                );
            }
        }
        assert_eq!(found, 4 * Knob::all().count(), "every number has a row");
    }
}
