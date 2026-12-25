//! Fingers on the builder. One finger taps what a mouse clicks, scrolls the drawer, carries a
//! part out of it, or turns the view; two zoom and turn it. What a finger does is settled by
//! where it lands and which way it first moves.

use super::*;

/// What happened to a finger.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Finger {
    Down,
    Moved,
    Up,
    /// The system took it away.
    Cancelled,
}

/// How far a finger strays (layout units of a phone, about CSS pixels) and still taps.
const STRAY: f32 = 9.0;
/// A carried part floats this far above the finger, in sight.
const LIFT: f32 = 46.0;

/// The fingers on the screen.
#[derive(Clone, Debug, Default)]
pub(super) struct Touches {
    /// Each finger (the window's pixels), the first down first.
    down: Vec<(u64, Vec2)>,
    gesture: Option<Gesture>,
}

impl Touches {
    pub const fn none(&self) -> bool {
        self.down.is_empty()
    }
}

#[derive(Clone, Copy, Debug)]
enum Gesture {
    /// In the drawer: a tap, a scroll, or a part on its way out.
    Drawer {
        start: Vec2,
        last: Vec2,
        target: Option<Target>,
        scrolling: bool,
    },
    /// On a bag card: a tap, or the part on its way to the robot.
    Card { start: Vec2 },
    /// Carrying a part to the robot.
    Carry,
    /// On the robot or beside it: a tap, or turning the view.
    View { start: Vec2, turning: bool },
    /// Two fingers: how far apart they are and the middle between them.
    Pinch { apart: f32, middle: Vec2 },
    /// Done with, until every finger is up.
    Spent,
}

impl Builder {
    /// A finger's `phase` at (`x`, `y`) (the window's pixels); Ready or Back when it pressed them.
    pub fn touch(&mut self, id: u64, phase: Finger, x: f32, y: f32) -> Option<Action> {
        self.fingers = true;
        let at = Vec2::new(x, y);
        if self.armory.is_some() {
            return self.armory_touch(id, phase, at);
        }
        match phase {
            Finger::Down => {
                self.touches.down.retain(|(finger, _)| *finger != id);
                self.touches.down.push((id, at));
                match self.touches.down.len() {
                    1 => return self.finger_down(at),
                    2 => {
                        if self.dragging {
                            self.let_go();
                        }
                        self.touches.gesture = Some(self.pinch());
                    }
                    _ => {}
                }
            }
            Finger::Moved => {
                let first = self.touches.down.first().map(|(finger, _)| *finger);
                let finger = self.touches.down.iter_mut().find(|(f, _)| *f == id)?;
                let from = std::mem::replace(&mut finger.1, at);
                if let Some(Gesture::Pinch { .. }) = self.touches.gesture {
                    self.pinched();
                } else if first == Some(id) {
                    self.finger_moved(from, at);
                }
            }
            Finger::Up | Finger::Cancelled => {
                let first = self.touches.down.first().map(|(finger, _)| *finger);
                self.touches.down.retain(|(finger, _)| *finger != id);
                let gesture = self.touches.gesture;
                self.touches.gesture = (!self.touches.down.is_empty()).then_some(Gesture::Spent);
                if first != Some(id) {
                    return None;
                }
                return self.finger_up(gesture?, at, phase == Finger::Cancelled);
            }
        }
        None
    }

    /// On the Armory one finger presses and turns the weapon as a mouse does, and two zoom.
    fn armory_touch(&mut self, id: u64, phase: Finger, at: Vec2) -> Option<Action> {
        let first = self.touches.down.first().is_none_or(|(f, _)| *f == id);
        self.touches.gesture = None;
        match phase {
            Finger::Down => {
                self.touches.down.retain(|(finger, _)| *finger != id);
                self.touches.down.push((id, at));
                if first {
                    self.cursor = at;
                    return self.mouse(false, true);
                }
                // Two fingers zoom from here on, not turn.
                return self.mouse(false, false);
            }
            Finger::Moved => {
                let before = self.pinch();
                let finger = self.touches.down.iter_mut().find(|(f, _)| *f == id)?;
                finger.1 = at;
                if self.touches.down.len() == 1 {
                    self.cursor_moved(at.x, at.y);
                } else if let (Gesture::Pinch { apart, .. }, Gesture::Pinch { apart: wide, .. }) =
                    (before, self.pinch())
                    && let Some(armory) = &mut self.armory
                {
                    armory.zoom_by(apart / wide);
                }
            }
            Finger::Up | Finger::Cancelled => {
                self.touches.down.retain(|(finger, _)| *finger != id);
                return self.mouse(false, false);
            }
        }
        None
    }

    fn finger_down(&mut self, at: Vec2) -> Option<Action> {
        self.cursor = at;
        let drawer = self.over_drawer();
        let target = self.target();
        self.touches.gesture = Some(if drawer {
            Gesture::Drawer {
                start: at,
                last: at,
                target,
                scrolling: false,
            }
        } else if let Some(target) = target {
            let action = self.act(target);
            self.dragging = false;
            self.touches.gesture = Some(if matches!(target, Target::Bag(_)) {
                Gesture::Card { start: at }
            } else {
                Gesture::Spent
            });
            return action;
        } else if self.on_panel() {
            Gesture::Spent
        } else {
            Gesture::View {
                start: at,
                turning: false,
            }
        });
        None
    }

    fn finger_moved(&mut self, from: Vec2, at: Vec2) {
        let stray = STRAY * self.density;
        match self.touches.gesture {
            Some(Gesture::Drawer {
                start,
                last,
                target,
                mut scrolling,
            }) => {
                let moved = at - start;
                if !scrolling && moved.length() > stray {
                    let part = matches!(target, Some(Target::Catalogue(_) | Target::AimArm(_)));
                    if moved.x > moved.y.abs() && part {
                        // Out of the drawer sideways.
                        if let Some(target) = target {
                            self.act(target);
                        }
                        self.touches.gesture = Some(Gesture::Carry);
                        self.carry(at);
                        return;
                    }
                    scrolling = true;
                }
                if scrolling {
                    let scale = self.pointer_scale();
                    self.scroll_by((last.y - at.y) * scale);
                }
                self.touches.gesture = Some(Gesture::Drawer {
                    start,
                    last: at,
                    target,
                    scrolling,
                });
            }
            Some(Gesture::Card { start }) => {
                if at.distance(start) > stray && self.bench.hand.is_some() {
                    self.dragging = true;
                    self.touches.gesture = Some(Gesture::Carry);
                    self.carry(at);
                }
            }
            Some(Gesture::Carry) => self.carry(at),
            Some(Gesture::View { start, turning }) => {
                let turning = turning || at.distance(start) > stray;
                if turning {
                    self.turn_view(at - from);
                }
                self.touches.gesture = Some(Gesture::View { start, turning });
            }
            Some(Gesture::Pinch { .. } | Gesture::Spent) | None => {}
        }
    }

    fn finger_up(&mut self, gesture: Gesture, at: Vec2, cancelled: bool) -> Option<Action> {
        match gesture {
            Gesture::Drawer {
                target: Some(target),
                scrolling: false,
                ..
            } if !cancelled => {
                let action = self.act(target);
                self.dragging = false;
                self.face_pin = true;
                return action;
            }
            Gesture::Carry => {
                let spot = (!cancelled).then(|| self.pick()).flatten();
                self.dragging = false;
                if let Some(spot) = spot {
                    if self.place_at(spot) {
                        self.let_go_placed();
                    }
                } else if self.field.is_some() {
                    self.pinned = None;
                } else {
                    self.let_go();
                }
            }
            Gesture::View { turning: false, .. } if !cancelled => {
                self.cursor = at;
                return self.tap();
            }
            _ => {}
        }
        None
    }

    /// A tap beside the panels: with a part in hand it goes where the finger points, and a second
    /// tap there places it; else it selects the part under the finger.
    fn tap(&mut self) -> Option<Action> {
        if self.bench.hand.is_some() {
            if let Some(spot) = self.pick() {
                let there = self
                    .pinned
                    .is_some_and(|pin| pin.part == spot.part && pin.socket == spot.socket);
                if there {
                    return self.act(Target::Place);
                }
                self.pinned = Some(Pin {
                    part: spot.part,
                    socket: spot.socket,
                    turn: None,
                });
                self.notice = None;
                if let Some(field) = &mut self.field {
                    field.just_changed = false;
                }
            }
            return None;
        }
        match self.hovered_part() {
            Some(part) if self.bench.selected != Some(part) => self.select(part),
            _ => {
                self.act(Target::Cancel);
            }
        }
        None
    }

    /// The part in hand hangs above the finger at `at`.
    fn carry(&mut self, at: Vec2) {
        self.swing = None;
        self.cursor = at - Vec2::new(0.0, LIFT * self.density);
        if let Some(field) = &mut self.field {
            field.just_changed = false;
        }
    }

    /// Layout units a window pixel.
    fn pointer_scale(&self) -> f32 {
        #[allow(clippy::cast_precision_loss)]
        let height = self.window.unwrap_or(self.size).1.max(1) as f32;
        self.units_high() / height
    }

    fn pinch(&self) -> Gesture {
        let [a, b] = [0, 1].map(|index| self.touches.down.get(index).map_or(Vec2::ZERO, |f| f.1));
        Gesture::Pinch {
            apart: a.distance(b).max(1.0),
            middle: (a + b) / 2.0,
        }
    }

    fn pinched(&mut self) {
        let Some(Gesture::Pinch { apart, middle }) = self.touches.gesture else {
            return;
        };
        let now = self.pinch();
        if let Gesture::Pinch {
            apart: wide,
            middle: at,
        } = now
        {
            self.zoom = (self.zoom * apart / wide).clamp(0.4, 2.5);
            self.turn_view(at - middle);
        }
        self.touches.gesture = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shooter_sim::robot::STANDARD;
    use shooter_sim::robot::parts::{BATTERY, LASER, RAIL_GUN};

    /// A phone on its side: 915 by 412 CSS pixels, two device pixels each.
    const PHONE: (u32, u32) = (1830, 824);

    fn phone() -> Builder {
        let mut builder = Builder::new(STANDARD, Stage::Workshop).with_look(None, true);
        builder.resize(PHONE.0, PHONE.1);
        builder.screen(2.0, [0.0; 2]);
        draw(&mut builder);
        builder
    }

    fn draw(builder: &mut Builder) {
        builder.frame(None, PHONE.0, PHONE.1, 0.0);
    }

    /// The middle of `target` in the window's pixels.
    fn at(builder: &Builder, target: Target) -> Vec2 {
        let (rect, _) = builder
            .targets()
            .into_iter()
            .find(|(_, item)| *item == target)
            .unwrap_or_else(|| panic!("{target:?} is on screen"));
        builder.window_pixels(Vec2::new(
            rect.x + rect.width / 2.0,
            rect.y + rect.height / 2.0,
        ))
    }

    fn tap(builder: &mut Builder, at: Vec2) -> Option<Action> {
        let down = builder.touch(1, Finger::Down, at.x, at.y);
        let up = builder.touch(1, Finger::Up, at.x, at.y);
        draw(builder);
        down.or(up)
    }

    fn press(builder: &mut Builder, target: Target) -> Option<Action> {
        let at = at(builder, target);
        tap(builder, at)
    }

    fn drag(builder: &mut Builder, from: Vec2, by: Vec2) {
        builder.touch(1, Finger::Down, from.x, from.y);
        for step in 1..=8 {
            let at = from + by * (step as f32 / 8.0);
            builder.touch(1, Finger::Moved, at.x, at.y);
            draw(builder);
        }
        let end = from + by;
        builder.touch(1, Finger::Up, end.x, end.y);
        draw(builder);
    }

    /// Every button is big enough for a finger, apart from its neighbours and on the screen.
    #[test]
    fn buttons_on_a_phone_are_a_finger_wide_and_apart() {
        for (width, height, density) in [(1830, 824, 2.0), (1334, 750, 2.0), (1734, 680, 2.0)] {
            let mut builder = phone();
            builder.resize(width, height);
            builder.screen(density, [0.05, 0.05]);
            let check = |builder: &mut Builder, what: &str| {
                builder.frame(None, width, height, 0.0);
                let css = builder.scale() / density;
                let targets = builder.targets();
                #[allow(clippy::cast_precision_loss)]
                let wide = width as f32 / builder.scale();
                for (index, (rect, target)) in targets.iter().enumerate() {
                    let cut = rect.y + rect.height > COMPACT_FOOT - 1.0 || rect.y < 47.0;
                    assert!(
                        rect.width * css >= 40.0 && (cut || rect.height * css >= 23.0),
                        "{what} {target:?}: {rect:?}"
                    );
                    assert!(
                        rect.x >= 0.0 && rect.x + rect.width <= wide + 0.5,
                        "{what} {target:?}: {rect:?}"
                    );
                    for (other, name) in &targets[index + 1..] {
                        let apart = rect.x + rect.width <= other.x + 0.1
                            || other.x + other.width <= rect.x + 0.1
                            || rect.y + rect.height <= other.y + 0.1
                            || other.y + other.height <= rect.y + 0.1;
                        assert!(apart, "{what} {target:?} {rect:?} on {name:?} {other:?}");
                    }
                }
                // The robot keeps room between the panels.
                assert!(builder.layout().stage().width > 180.0, "{what}");
            };
            for tab in Tab::ALL {
                builder.open(tab);
                check(&mut builder, "tab");
            }
            builder.bench.selected = Some(PartId(7));
            check(&mut builder, "a weapon selected");
            builder.act(Target::Catalogue(LASER.id));
            check(&mut builder, "a part in hand");
        }
    }

    const COMPACT_FOOT: f32 = super::super::panels::COMPACT_HEIGHT;

    #[test]
    fn a_tapped_part_shows_where_it_fits_best_and_place_puts_it_there() {
        let mut builder = phone();
        press(&mut builder, Target::Tab(Tab::Power));
        press(&mut builder, Target::Catalogue(BATTERY.id));
        assert_eq!(builder.bench.hand, Some(BATTERY.id));
        let shown = builder.proposal().expect("a preview").clone();
        assert!(shown.verdict.is_ok());
        assert_eq!(builder.bench.draft(), &STANDARD, "only a preview");
        press(&mut builder, Target::Place);
        assert_eq!(*builder.bench.draft(), shown.verdict.unwrap());
        assert_eq!(builder.bench.hand, None);
        assert_eq!(builder.bench.selected, Some(shown.part.id));
        press(&mut builder, Target::Undo);
        assert_eq!(builder.bench.draft(), &STANDARD);
    }

    #[test]
    fn a_tap_moves_the_preview_and_a_second_tap_places_it() {
        let mut builder = phone();
        press(&mut builder, Target::Tab(Tab::Power));
        press(&mut builder, Target::Catalogue(BATTERY.id));
        // The view has turned to it.
        draw(&mut builder);
        let first = builder.pinned.unwrap();
        let other = builder
            .spots
            .iter()
            .zip(&builder.fits)
            .find(|(spot, fits)| {
                **fits && spot.visible && (spot.part, spot.socket) != (first.part, first.socket)
            })
            .map(|(spot, _)| *spot)
            .expect("another lit socket");
        let there = builder.window_pixels(other.at);
        tap(&mut builder, there);
        let pin = builder.pinned.unwrap();
        assert_eq!((pin.part, pin.socket), (other.part, other.socket));
        assert_eq!(builder.bench.draft(), &STANDARD);
        tap(&mut builder, there);
        assert_eq!(
            builder.bench.draft().parts().len(),
            STANDARD.parts().len() + 1
        );
    }

    #[test]
    fn a_finger_scrolls_the_drawer_turns_the_view_and_carries_a_part_out() {
        let mut builder = phone();
        let card = at(&builder, Target::Catalogue(RAIL_GUN.id));
        // Up and down: a scroll, nothing taken.
        drag(&mut builder, card, Vec2::new(4.0, -120.0));
        assert_eq!(builder.bench.hand, None);
        assert!(builder.scroll[3] > 20.0, "{:?}", builder.scroll);
        // Beside the robot: the view.
        let stage = builder.layout().stage();
        let beside = builder.window_pixels(Vec2::new(stage.x + 20.0, stage.y + 40.0));
        let azimuth = builder.azimuth;
        drag(&mut builder, beside, Vec2::new(90.0, 0.0));
        assert!((builder.azimuth - azimuth).abs() > 0.2);
        assert_eq!(builder.bench.draft(), &STANDARD);
        // Sideways out of the drawer and onto a lit socket.
        builder.look_from(0.4, 0.2);
        let card = at(&builder, Target::Catalogue(RAIL_GUN.id));
        builder.touch(1, Finger::Down, card.x, card.y);
        builder.touch(1, Finger::Moved, card.x + 60.0, card.y);
        draw(&mut builder);
        assert_eq!(builder.bench.hand, Some(RAIL_GUN.id));
        let spot = builder
            .spots
            .iter()
            .zip(&builder.fits)
            .find(|(spot, fits)| **fits && spot.visible)
            .map(|(spot, _)| *spot)
            .expect("a lit socket");
        let finger = builder.window_pixels(spot.at) + Vec2::new(0.0, LIFT * 2.0);
        builder.touch(1, Finger::Moved, finger.x, finger.y);
        draw(&mut builder);
        assert!(builder.placeable());
        builder.touch(1, Finger::Up, finger.x, finger.y);
        assert_eq!(
            builder.bench.draft().parts().len(),
            STANDARD.parts().len() + 1
        );
        assert_eq!(builder.bench.hand, None);
    }

    #[test]
    fn two_fingers_zoom() {
        let mut builder = phone();
        let zoom = builder.zoom;
        builder.touch(1, Finger::Down, 1000.0, 400.0);
        builder.touch(2, Finger::Down, 1100.0, 400.0);
        builder.touch(2, Finger::Moved, 1200.0, 400.0);
        assert!(builder.zoom < zoom * 0.6);
        builder.touch(1, Finger::Up, 1000.0, 400.0);
        builder.touch(2, Finger::Up, 1200.0, 400.0);
        assert_eq!(builder.bench.selected, None, "no tap");
    }
}
