//! Touch controls for phones and tablets: the page draws a move stick, a look pad and buttons
//! over the canvas (`web/index.html`) and keeps what they hold in `window.shooterTouch`; each
//! frame the client reads it ([`crate::web::touch`]) and presses and releases the same keys and
//! mouse buttons a keyboard and mouse would ([`Touch::update`]), so the control layout, the
//! weapon cycle and the host's checks see nothing new. The look pad's drag turns the camera like
//! pointer-locked mouse movement.

use winit::keyboard::KeyCode;

/// The page's button bits in `window.shooterTouch.held`.
pub mod bit {
    pub const FIRE: u32 = 1;
    pub const JUMP: u32 = 1 << 1;
    pub const SPRINT: u32 = 1 << 2;
    pub const CROUCH: u32 = 1 << 3;
    pub const MELEE: u32 = 1 << 4;
    pub const GRAPPLE: u32 = 1 << 5;
    pub const NEXT: u32 = 1 << 6;
    pub const PREVIOUS: u32 = 1 << 7;
    pub const REPAIR: u32 = 1 << 8;
    pub const BOARD: u32 = 1 << 9;
    pub const EDIT: u32 = 1 << 10;
    /// Self-destruct (shooter#131): tapped, it arms the countdown; tapped again, it cancels.
    pub const DESTRUCT: u32 = 1 << 11;
    /// Open the field workshop.
    pub const SALVAGE: u32 = 1 << 12;
    /// Resupply (shooter#129): held within a station's reach, it refills there.
    pub const RESUPPLY: u32 = 1 << 13;
    /// Precision aim (shooter#132, #74): toggled on, the view zooms and the robot's turrets
    /// track the reticle (the control layout's tracking binding); toggled off, they stop.
    pub const AIM: u32 = 1 << 14;
    /// Every gun (shooter#127, #74): held, the control layout's all-guns button, the middle
    /// mouse button, so the default layout's weapon group fires together.
    pub const ALL_GUNS: u32 = 1 << 15;
    pub const COLLECT: u32 = 1 << 16;
    /// A weapon's card: the family at each place of `Weapon::ROTATION`, from this bit up.
    pub const SELECT: u32 = 1 << 17;
}

/// The actions the buttons hold, by bit: each pressed through whatever key or button it is
/// bound to now ([`crate::controls::Controls::press_action`], shooter#74).
const ACTIONS: [(u32, &str); 22] = {
    use crate::controls::{
        AIM, COLLECT, CROUCH, GRAPPLE, JUMP, MELEE, NEXT, PREVIOUS, REPAIR, RESUPPLY, SALVAGE,
        SELECT, SELF_DESTRUCT, SPRINT,
    };
    [
        (bit::AIM, AIM),
        (bit::JUMP, JUMP),
        (bit::SPRINT, SPRINT),
        (bit::CROUCH, CROUCH),
        (bit::MELEE, MELEE),
        (bit::GRAPPLE, GRAPPLE),
        (bit::NEXT, NEXT),
        (bit::PREVIOUS, PREVIOUS),
        (bit::REPAIR, REPAIR),
        (bit::DESTRUCT, SELF_DESTRUCT),
        (bit::SALVAGE, SALVAGE),
        (bit::COLLECT, COLLECT),
        (bit::RESUPPLY, RESUPPLY),
        (bit::SELECT, SELECT[0]),
        (bit::SELECT << 1, SELECT[1]),
        (bit::SELECT << 2, SELECT[2]),
        (bit::SELECT << 3, SELECT[3]),
        (bit::SELECT << 4, SELECT[4]),
        (bit::SELECT << 5, SELECT[5]),
        (bit::SELECT << 6, SELECT[6]),
        (bit::SELECT << 7, SELECT[7]),
        (bit::SELECT << 8, SELECT[8]),
    ]
};

/// How far the move stick leans (of its radius) before it holds a direction's key.
const STICK_THRESHOLD: f32 = 0.35;

/// Mouse counts per CSS pixel the look pad is dragged: a phone's width turns the camera about
/// half round.
pub const LOOK_COUNTS_PER_PIXEL: f64 = 3.5;

/// One frame of the page's touch state.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Frame {
    /// The touch controls are playing (the page shows them and the player tapped to play).
    pub on: bool,
    /// The move stick, right and down positive, each within -1..=1.
    pub stick: [f32; 2],
    /// CSS pixels the look pad was dragged since the last frame.
    pub look: [f64; 2],
    /// The held buttons' [`bit`]s.
    pub held: u32,
    /// On a touch device, also while it is not playing: what a notch or rounded corner takes of
    /// the screen's width on the left.
    pub inset: Option<f32>,
    /// The same on the right.
    pub inset_right: f32,
}

impl Frame {
    /// The keys this frame's stick holds: its directions (the robot's layout reads W, A, S, D).
    #[must_use]
    pub fn keys(&self) -> Vec<KeyCode> {
        let [x, y] = self.stick;
        [
            (y < -STICK_THRESHOLD, KeyCode::KeyW),
            (y > STICK_THRESHOLD, KeyCode::KeyS),
            (x < -STICK_THRESHOLD, KeyCode::KeyA),
            (x > STICK_THRESHOLD, KeyCode::KeyD),
        ]
        .into_iter()
        .filter_map(|(held, key)| held.then_some(key))
        .collect()
    }

    /// The actions this frame's buttons hold.
    #[must_use]
    pub fn actions(&self) -> Vec<&'static str> {
        ACTIONS
            .iter()
            .filter(|(bit, _)| self.held & bit != 0)
            .map(|(_, action)| *action)
            .collect()
    }
}

/// What changed since the last frame, for the client to press and release.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// The stick's keys.
    pub pressed: Vec<KeyCode>,
    pub released: Vec<KeyCode>,
    /// The buttons' actions, for the client to press through their bound keys.
    pub actions_pressed: Vec<&'static str>,
    pub actions_released: Vec<&'static str>,
    /// The fire button went down (`Some(true)`) or up (`Some(false)`): the primary mouse button.
    pub fire: Option<bool>,
    /// The all-guns button went down or up: the layout's all-guns mouse button
    /// ([`shooter_sim::bindings::ALL_GUNS_BUTTON`]).
    pub all_guns: Option<bool>,
    /// The edit button was tapped: Edit Robot, when dead.
    pub edit: bool,
}

/// The touch state already applied: the keys and buttons the client holds for the page.
#[derive(Debug, Default)]
pub struct Touch {
    on: bool,
    keys: Vec<KeyCode>,
    held: u32,
    inset: Option<f32>,
    inset_right: f32,
}

/// What the page's match controls show, as JSON: the buttons that do something now
/// (`offers`, [`bit`]s) and a card for every gun.
#[must_use]
pub fn readout(vitals: Option<&crate::overlay::Vitals>, offers: u32) -> String {
    let guns = vitals
        .map(crate::overlay::Vitals::cards)
        .unwrap_or_default();
    let cards: Vec<_> = guns
        .into_iter()
        .map(|card| {
            serde_json::json!({
                "bit": bit::SELECT << card.place,
                "name": card.name,
                "ammo": card.ammo,
                "held": card.held,
                "armed": card.armed,
            })
        })
        .collect();
    serde_json::json!({ "offers": offers, "weapons": cards }).to_string()
}

impl Touch {
    /// The screen's left inset on a touch device ([`Frame::inset`]).
    #[must_use]
    pub const fn inset(&self) -> Option<f32> {
        self.inset
    }

    /// The screen's insets left and right, none off a touch device.
    #[must_use]
    pub fn insets(&self) -> [f32; 2] {
        [self.inset.unwrap_or(0.0), self.inset_right]
    }

    /// Whether the touch controls were playing at the last frame.
    #[must_use]
    pub const fn on(&self) -> bool {
        self.on
    }

    /// The presses and releases from the last frame applied to `frame`.
    pub fn update(&mut self, frame: &Frame) -> Changes {
        let keys = if frame.on { frame.keys() } else { Vec::new() };
        let held = if frame.on { frame.held } else { 0 };
        let actions = Frame { held, ..*frame }.actions();
        let was = Frame {
            held: self.held,
            ..*frame
        }
        .actions();
        let changes = Changes {
            actions_pressed: actions
                .iter()
                .filter(|action| !was.contains(action))
                .copied()
                .collect(),
            actions_released: was
                .iter()
                .filter(|action| !actions.contains(action))
                .copied()
                .collect(),
            pressed: keys
                .iter()
                .filter(|key| !self.keys.contains(key))
                .copied()
                .collect(),
            released: self
                .keys
                .iter()
                .filter(|key| !keys.contains(key))
                .copied()
                .collect(),
            fire: ((held ^ self.held) & bit::FIRE != 0).then_some(held & bit::FIRE != 0),
            all_guns: ((held ^ self.held) & bit::ALL_GUNS != 0)
                .then_some(held & bit::ALL_GUNS != 0),
            edit: held & !self.held & bit::EDIT != 0,
        };
        self.on = frame.on;
        self.inset = frame.inset;
        self.inset_right = frame.inset_right;
        self.keys = keys;
        self.held = held;
        changes
    }

    /// Whether the scoreboard button is held.
    #[must_use]
    pub const fn board(&self) -> bool {
        self.held & bit::BOARD != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stick_holds_its_directions_past_the_threshold() {
        let frame = Frame {
            on: true,
            stick: [0.8, -0.5],
            ..Frame::default()
        };
        assert_eq!(frame.keys(), vec![KeyCode::KeyW, KeyCode::KeyD]);
        let frame = Frame {
            stick: [0.2, 0.3],
            ..frame
        };
        assert!(frame.keys().is_empty());
    }

    #[test]
    fn pickup_is_a_single_press_distinct_from_rebuild() {
        let mut touch = Touch::default();
        let down = Frame {
            on: true,
            held: bit::COLLECT,
            ..Frame::default()
        };
        assert_eq!(
            touch.update(&down).actions_pressed,
            [crate::controls::COLLECT]
        );
        assert_eq!(touch.update(&down), Changes::default());
        assert_eq!(
            touch.update(&Frame::default()).actions_released,
            [crate::controls::COLLECT]
        );
    }

    #[test]
    fn buttons_press_once_and_release_when_let_go_or_off() {
        let mut touch = Touch::default();
        let jump = Frame {
            on: true,
            held: bit::JUMP | bit::FIRE,
            ..Frame::default()
        };
        let changes = touch.update(&jump);
        assert_eq!(changes.actions_pressed, vec![crate::controls::JUMP]);
        assert_eq!(changes.fire, Some(true));
        assert_eq!(touch.update(&jump), Changes::default());
        let changes = touch.update(&Frame::default());
        assert_eq!(changes.actions_released, vec![crate::controls::JUMP]);
        assert_eq!(changes.fire, Some(false));
    }

    #[test]
    fn aim_tracks_turrets_and_all_guns_fires_the_group() {
        let mut touch = Touch::default();
        let mut controls = crate::controls::Controls::new();
        let held = Frame {
            on: true,
            held: bit::AIM | bit::ALL_GUNS,
            ..Frame::default()
        };
        let changes = touch.update(&held);
        assert_eq!(changes.actions_pressed, vec![crate::controls::AIM]);
        assert_eq!(changes.all_guns, Some(true));
        for action in changes.actions_pressed {
            controls.press_action(action, true);
        }
        controls.mouse_down(u16::from(shooter_sim::bindings::ALL_GUNS_BUTTON));
        assert!(controls.aim_held());
        // What the robot's control layout reads: the tracking and all-guns buttons held.
        assert_eq!(
            controls.pressed([0, 0]).buttons,
            (1 << shooter_sim::bindings::AIM_BUTTON)
                | (1 << shooter_sim::bindings::ALL_GUNS_BUTTON)
        );
        let changes = touch.update(&Frame::default());
        assert_eq!(changes.actions_released, vec![crate::controls::AIM]);
        assert_eq!(changes.all_guns, Some(false));
    }

    #[test]
    fn a_card_takes_the_gun_it_names() {
        for (place, action) in crate::controls::SELECT.into_iter().enumerate() {
            let tapped = Frame {
                on: true,
                held: bit::SELECT << place,
                ..Frame::default()
            };
            assert_eq!(tapped.actions(), [action]);
        }
        let vitals = crate::overlay::tests::standard();
        let shown: serde_json::Value =
            serde_json::from_str(&readout(Some(&vitals), bit::MELEE)).unwrap();
        assert_eq!(shown["offers"], bit::MELEE);
        let cards = shown["weapons"].as_array().unwrap();
        // The guns alone: the blade and the grapple have buttons of their own.
        assert_eq!(cards.len(), 2);
        assert_eq!(cards.iter().filter(|card| card["held"] == true).count(), 1);
        assert_eq!(cards[0]["name"], "SMG");
        assert_eq!(cards[0]["bit"], bit::SELECT);
        assert!(cards[0]["ammo"].as_str().unwrap().contains(" / "));
        assert_eq!(readout(None, 0), r#"{"offers":0,"weapons":[]}"#);
    }

    #[test]
    fn edit_is_a_tap() {
        let mut touch = Touch::default();
        let edit = Frame {
            on: true,
            held: bit::EDIT,
            ..Frame::default()
        };
        assert!(touch.update(&edit).edit);
        assert!(!touch.update(&edit).edit);
    }
}
