//! Movement and weapon controls over the shared `input-bindings` runtime: the shooter's action
//! catalog (keyboard, mouse and gamepad defaults), physical strokes in, held semantic actions
//! out. Binding
//! resolution and held-state release belong to `input_bindings_core`.
//!
//! Look is analog and stays outside the runtime (input-bindings' Rust core has no analog axis
//! runtime yet): mouse deltas and the right stick turn the camera directly.

use input_bindings_core::{
    ActionDefinition, ActionRegistry, AxisDirection, Binding, BindingPatch, DeviceClass,
    DeviceStroke, InputRuntime, InputRuntimeOptions, InputStroke, KeyMatch, KeyStroke, Modifiers,
    Profile, Provenance, RepeatPolicy, RuntimeActionPhase, RuntimeDecision, SemanticControlState,
    WheelDirection, WhenExpr,
};
use shooter_sim::{Instance, Select, Weapon};
use std::collections::BTreeMap;
use std::fmt;
use winit::keyboard::KeyCode;

pub const MOVE_FORWARD: &str = "move.forward";
pub const MOVE_BACK: &str = "move.back";
pub const MOVE_LEFT: &str = "move.strafeLeft";
pub const MOVE_RIGHT: &str = "move.strafeRight";
pub const JUMP: &str = "move.jump";
pub const SPRINT: &str = "move.sprint";
pub const CROUCH: &str = "move.crouch";
pub const FIRE: &str = "weapon.fire";
pub const MELEE: &str = "weapon.melee";
/// One step through the carried weapons ([`shooter_sim::weapons::cycled`]): wheel down or E...
pub const NEXT: &str = "weapon.next";
/// ...and back: wheel up or Q.
pub const PREVIOUS: &str = "weapon.previous";
/// Field repair (shooter#61): R opens the quick repair menu and, pressed again, repairs the
/// part chosen there (the wheel and Q/E move through it while it is open).
pub const REPAIR: &str = "robot.repair";
/// Self-destruct (shooter#131, Atlas D2.i123.10): Backspace (out of the way of the movement keys,
/// so it is pressed on purpose) or a pad's Back button arms the robot's self-destruct countdown
/// and, pressed again during it, cancels it.
pub const SELF_DESTRUCT: &str = "robot.selfDestruct";
/// Salvage (shooter#184): G opens live rebuilding with nearby parts.
pub const COLLECT: &str = "robot.collect";
pub const SALVAGE: &str = "robot.salvage";
/// Resupply (shooter#129): X held within a station's reach refills its resource, a tick at a time.
pub const RESUPPLY: &str = "robot.resupply";
/// The grapple module (shooter#104, Atlas D2.i104.2): its own key, not a weapon in the cycle.
/// Held, the robot's mounted grapple hooks and reels; let go, the rope goes.
pub const GRAPPLE: &str = "robot.grapple";
/// Precision aim (shooter#132, Atlas D2.i123.8): held, the camera zooms in, the mouse slows and
/// the reticle becomes a scope's ([`crate::camera::Precision`]). The right mouse button by
/// default; the presets' tracking joints follow the same button through the robot's layout.
pub const AIM: &str = "weapon.aim";
/// Select actions, in [`Weapon::ROTATION`] order.
pub const SELECT: [&str; Weapon::ROTATION.len()] = [
    "weapon.energyRifle",
    "weapon.railGun",
    "weapon.rocketLauncher",
    "weapon.shotgun",
    "weapon.laser",
    "weapon.flamethrower",
    "weapon.pumpGun",
    "weapon.acidSprayer",
    "weapon.fuelGun",
];

/// W3C mouse button index of the primary (left) button...
pub const PRIMARY_BUTTON: u16 = 0;
/// ...of the secondary (right) button...
pub const SECONDARY_BUTTON: u16 = 2;
/// ...and of the thumb's back button.
pub const BACK_BUTTON: u16 = 3;

/// W3C standard gamepad layout indices.
pub mod standard {
    pub const SOUTH: u16 = 0;
    /// Back (or Select, View): the self-destruct, out of the way of play.
    pub const BACK: u16 = 8;
    pub const BUTTONS: usize = 17;
    pub const LEFT_X: u8 = 0;
    pub const LEFT_Y: u8 = 1;
    pub const RIGHT_X: usize = 2;
    pub const RIGHT_Y: usize = 3;
    pub const AXES: usize = 4;
}

/// The runtime needs no clock: the catalog has no chords.
const NO_CLOCK_MS: u64 = 0;

fn key(code: &str) -> InputStroke {
    InputStroke::Keyboard(KeyStroke {
        key: KeyMatch::Physical {
            value: code.to_owned(),
        },
        modifiers: Modifiers::default(),
    })
}

fn pad_button(button: u16) -> InputStroke {
    InputStroke::Device(DeviceStroke::GamepadButton {
        button,
        threshold: 50,
        gamepad: None,
    })
}

fn stick(axis: u8, direction: AxisDirection) -> InputStroke {
    InputStroke::Device(DeviceStroke::GamepadAxis {
        axis,
        direction,
        threshold: 50,
        deadzone: 20,
        gamepad: None,
    })
}

fn wheel(direction: WheelDirection) -> InputStroke {
    InputStroke::Device(DeviceStroke::Wheel {
        direction,
        modifiers: Modifiers::default(),
    })
}

fn mouse_button(button: u16) -> InputStroke {
    InputStroke::Device(DeviceStroke::MouseButton {
        button,
        modifiers: Modifiers::default(),
    })
}

/// The actions a person can rebind (Settings → Controls, shooter#74): everything but the
/// movement keys, which the robot's control layout reads for its actuators (the Workshop's
/// controls panel edits those), and the primary trigger, which stays on the primary button (a
/// gun's own fire bindings are the layout's too).
pub const REBINDABLE: [&str; 19] = [
    JUMP,
    SPRINT,
    CROUCH,
    MELEE,
    GRAPPLE,
    AIM,
    NEXT,
    PREVIOUS,
    REPAIR,
    SALVAGE,
    RESUPPLY,
    SELF_DESTRUCT,
    SELECT[0],
    SELECT[1],
    SELECT[2],
    SELECT[3],
    SELECT[4],
    SELECT[5],
    COLLECT,
];

/// The keys an action can be rebound to: letters, digits and a few keys out of the browser's
/// and the menu's way (not Escape, which frees the mouse, Tab, the scoreboard, or Control,
/// whose Control+W closes a browser tab).
pub const REBIND_KEYS: [KeyCode; 41] = {
    use KeyCode::{
        Backspace, Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
        Enter, KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN,
        KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ, ShiftLeft,
        ShiftRight, Space,
    };
    [
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO,
        KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ, Digit0, Digit1, Digit2,
        Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, Space, ShiftLeft, ShiftRight,
        Backspace, Enter,
    ]
};

/// A key or mouse button (W3C index) an action is bound to.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, PartialOrd, Ord)]
pub enum Stroke {
    Key(KeyCode),
    Mouse(u16),
}

impl Stroke {
    /// Its text in the preferences and the catalog: the W3C key code ("KeyX", "Space") or
    /// "Mouse" and the button's index.
    #[must_use]
    pub fn text(self) -> String {
        match self {
            Self::Key(code) => format!("{code:?}"),
            Self::Mouse(button) => format!("Mouse{button}"),
        }
    }

    /// Inverse of [`Self::text`], for the keys and buttons an action can be rebound to.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        if let Some(button) = text.strip_prefix("Mouse") {
            return button
                .parse()
                .ok()
                .filter(|button| (2..=4).contains(button))
                .map(Self::Mouse);
        }
        REBIND_KEYS
            .into_iter()
            .find(|code| format!("{code:?}") == text)
            .map(Self::Key)
    }

    /// How the HUD and Settings name it: "X", "1", "Space", "Right mouse".
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::Key(KeyCode::ShiftLeft) => "Left Shift".to_owned(),
            Self::Key(KeyCode::ShiftRight) => "Right Shift".to_owned(),
            Self::Key(code) => {
                let text = format!("{code:?}");
                text.strip_prefix("Key")
                    .or_else(|| text.strip_prefix("Digit"))
                    .map_or_else(|| text.clone(), str::to_owned)
            }
            Self::Mouse(0) => "Left mouse".to_owned(),
            Self::Mouse(1) => "Middle mouse".to_owned(),
            Self::Mouse(2) => "Right mouse".to_owned(),
            Self::Mouse(button) => format!("Mouse {}", button + 1),
        }
    }

    fn input(self) -> InputStroke {
        match self {
            Self::Key(code) => key(&format!("{code:?}")),
            Self::Mouse(button) => mouse_button(button),
        }
    }

    /// The key or button `stroke` is, if it is one.
    fn of(stroke: &InputStroke) -> Option<Self> {
        match stroke {
            InputStroke::Keyboard(KeyStroke {
                key: KeyMatch::Physical { value },
                ..
            }) => Self::parse(value),
            InputStroke::Device(DeviceStroke::MouseButton { button, .. }) => {
                Some(Self::Mouse(*button))
            }
            _ => None,
        }
    }
}

/// Why a rebinding was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rebind {
    /// The action is not one a person rebinds ([`REBINDABLE`]).
    Fixed,
    /// Not a key or button an action may take ([`REBIND_KEYS`]; the right, back and forward
    /// mouse buttons: the primary fires and the middle one is the default layout's fire-all).
    NotAllowed,
    /// Another action holds it: its title.
    Taken(&'static str),
}

impl fmt::Display for Rebind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fixed => formatter.write_str("that control is not rebound here"),
            Self::NotAllowed => formatter.write_str("that key can't be bound"),
            Self::Taken(title) => write!(formatter, "already bound to {title}"),
        }
    }
}

/// The catalog, built once.
fn catalog() -> &'static ActionRegistry {
    static CATALOG: std::sync::LazyLock<ActionRegistry> = std::sync::LazyLock::new(action_registry);
    &CATALOG
}

/// An action's title in the catalog.
#[must_use]
pub fn title(action: &str) -> &'static str {
    catalog()
        .actions
        .iter()
        .find(|definition| definition.id == action)
        .map_or("an action", |definition| definition.title.as_str())
}

/// `action`'s main default binding: its first key or mouse button (not the wheel or a pad), by
/// binding ID and stroke.
fn default_primary(action: &str) -> Option<(String, Stroke)> {
    catalog()
        .actions
        .iter()
        .find(|definition| definition.id == action)?
        .defaults
        .iter()
        .find_map(|binding| {
            let stroke = Stroke::of(binding.sequence.first()?)?;
            Some((binding.id.clone(), stroke))
        })
}

/// The person's rebound actions (Settings → Controls, shooter#74): each rebound action's main
/// key or button, in place of the catalog's default one. Its other defaults (a second key, the
/// wheel, the pad) stay. Applied as an `input_bindings_core` profile, so the runtime resolves it;
/// kept with the preferences ([`crate::prefs`]).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Keymap {
    bindings: BTreeMap<&'static str, Stroke>,
    // None selects dual fire for twin SMGs and a single trigger otherwise.
    mouse_pair: Option<bool>,
}

impl Keymap {
    pub(crate) fn uses_z(&self) -> bool {
        self.bindings
            .values()
            .any(|s| *s == Stroke::Key(KeyCode::KeyZ))
    }

    pub(crate) const fn paired(&self) -> bool {
        matches!(self.mouse_pair, Some(true))
    }

    pub(crate) const fn preference(&self) -> Option<bool> {
        self.mouse_pair
    }

    pub(crate) fn cycle_mouse(&mut self) -> Result<(), Rebind> {
        if self.mouse_pair == Some(false) {
            self.mouse_pair = None;
            Ok(())
        } else {
            self.toggle_pair()
        }
    }

    pub(crate) fn toggle_pair(&mut self) -> Result<(), Rebind> {
        if !self.paired()
            && let Some(other) = self.holder(AIM, Stroke::Mouse(SECONDARY_BUTTON))
        {
            return Err(Rebind::Taken(other));
        }
        self.mouse_pair = Some(!self.paired());
        Ok(())
    }

    /// `action`'s main key or button now: rebound, else its default.
    #[must_use]
    pub fn stroke(&self, action: &str) -> Option<Stroke> {
        // A touch Aim press must not synthesize the second gun's mouse button.
        if self.paired() && action == AIM {
            return None;
        }
        self.bindings
            .get(action)
            .copied()
            .or_else(|| default_primary(action).map(|(_, stroke)| stroke))
    }

    /// `action`'s main key or button as the HUD and Settings name it; the action's title if it
    /// has none.
    #[must_use]
    pub fn label(&self, action: &str) -> String {
        self.stroke(action)
            .map_or_else(|| title(action).to_owned(), Stroke::label)
    }

    /// Whether anything is rebound.
    #[must_use]
    pub fn is_default(&self) -> bool {
        self.mouse_pair.is_none() && self.bindings.is_empty()
    }

    /// Binds `action`'s main key or button to `stroke` (its default again forgets the
    /// rebinding).
    ///
    /// # Errors
    ///
    /// If `action` is not rebindable, `stroke` is not a key or button it may take, or another
    /// action holds it, by any of its keys and buttons.
    pub fn bind(&mut self, action: &str, stroke: Stroke) -> Result<(), Rebind> {
        let action = REBINDABLE
            .into_iter()
            .find(|id| *id == action)
            .ok_or(Rebind::Fixed)?;
        if Stroke::parse(&stroke.text()) != Some(stroke) {
            return Err(Rebind::NotAllowed);
        }
        if let Some(holder) = self.holder(action, stroke) {
            return Err(Rebind::Taken(holder));
        }
        if default_primary(action).map(|(_, default)| default) == Some(stroke) {
            self.bindings.remove(action);
        } else {
            self.bindings.insert(action, stroke);
        }
        Ok(())
    }

    /// The title of the action other than `action` that `stroke` presses now, by any of its
    /// keys and buttons, if one does.
    fn holder(&self, action: &str, stroke: Stroke) -> Option<&'static str> {
        if self.paired() && stroke == Stroke::Mouse(SECONDARY_BUTTON) {
            return Some("Gun 2");
        }
        catalog()
            .actions
            .iter()
            .filter(|definition| definition.id != action)
            .find(|definition| {
                let main = self.bindings.get(definition.id.as_str()).copied();
                let primary = default_primary(&definition.id).map(|(id, _)| id);
                main == Some(stroke)
                    || definition.defaults.iter().any(|binding| {
                        !(main.is_some() && Some(&binding.id) == primary.as_ref())
                            && binding.sequence.first().and_then(Stroke::of) == Some(stroke)
                    })
            })
            .map(|definition| definition.title.as_str())
    }

    /// Every action back on its defaults.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The `input_bindings_core` profile that puts each rebound action's key or button in place
    /// of its default one; none when nothing is rebound.
    #[must_use]
    pub fn profile(&self) -> Option<Profile> {
        if self.is_default() {
            return None;
        }
        let patches = REBINDABLE
            .into_iter()
            .filter_map(|action| {
                let stroke = self.bindings.get(action).copied()?;
                let (binding_id, _) = default_primary(action)?;
                Some(BindingPatch::Replace {
                    binding: Binding {
                        id: binding_id.clone(),
                        action: action.to_owned(),
                        sequence: vec![stroke.input()],
                        when: WhenExpr::Always,
                        priority: 0,
                    },
                    binding_id,
                })
            })
            .collect();
        Some(Profile {
            id: "shooter.keys".to_owned(),
            patches,
        })
    }

    /// Its text in the preferences: an `action=stroke` line for each rebound action (none when
    /// nothing is rebound).
    #[must_use]
    pub fn text(&self) -> Option<String> {
        (!self.is_default()).then(|| {
            let mut text: String = self
                .bindings
                .iter()
                .map(|(action, stroke)| format!("{action}={}\n", stroke.text()))
                .collect();
            if self.paired() {
                text.push_str("mouse=pair\n");
            } else if self.mouse_pair == Some(false) {
                text.push_str("mouse=single\n");
            }
            text
        })
    }

    /// Inverse of [`Self::text`], whatever order its lines are in (keys swapped between two
    /// actions included): lines it cannot take (an unknown or fixed action, a key that can't
    /// be bound, a key two actions would hold) are dropped, the rest kept.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut keymap = Self::default();
        for line in text.lines() {
            let Some((action, stroke)) = line.trim().split_once('=') else {
                continue;
            };
            let action = REBINDABLE.into_iter().find(|id| *id == action.trim());
            if let (Some(action), Some(stroke)) = (action, Stroke::parse(stroke.trim())) {
                keymap.bindings.insert(action, stroke);
            }
        }
        // Drop what clashes, a line at a time, until nothing does; one back on its default is
        // no rebinding.
        while let Some(action) = keymap
            .bindings
            .iter()
            .find(|(action, stroke)| keymap.holder(action, **stroke).is_some())
            .map(|(action, _)| *action)
        {
            keymap.bindings.remove(action);
        }
        keymap.bindings.retain(|action, stroke| {
            default_primary(action).map(|(_, default)| default) != Some(*stroke)
        });
        if text.lines().any(|line| line.trim() == "mouse=pair") {
            let _ = keymap.toggle_pair();
        } else if text.lines().any(|line| line.trim() == "mouse=single") {
            keymap.mouse_pair = Some(false);
        }
        keymap
    }
}

/// The shooter's movement and weapon catalog: id, title and default strokes.
#[must_use]
pub fn action_registry() -> ActionRegistry {
    use AxisDirection::{Negative, Positive};
    use standard::{LEFT_X, LEFT_Y, SOUTH};
    let actions: [(&str, &str, Vec<InputStroke>); 27] = [
        (
            MOVE_FORWARD,
            "Move forward",
            vec![key("KeyW"), key("ArrowUp"), stick(LEFT_Y, Negative)],
        ),
        (
            MOVE_BACK,
            "Move backward",
            vec![key("KeyS"), key("ArrowDown"), stick(LEFT_Y, Positive)],
        ),
        (
            MOVE_LEFT,
            "Strafe left",
            vec![key("KeyA"), key("ArrowLeft"), stick(LEFT_X, Negative)],
        ),
        (
            MOVE_RIGHT,
            "Strafe right",
            vec![key("KeyD"), key("ArrowRight"), stick(LEFT_X, Positive)],
        ),
        (JUMP, "Jump", vec![key("Space"), pad_button(SOUTH)]),
        // Mouse and keyboard first (Atlas D3.2): no pad defaults for the new moves yet.
        (SPRINT, "Sprint", vec![key("ShiftLeft")]),
        // C, not Control: Control+W closes the browser tab and pages cannot stop it.
        (CROUCH, "Crouch", vec![key("KeyC")]),
        (FIRE, "Fire", vec![mouse_button(PRIMARY_BUTTON)]),
        (
            MELEE,
            "Energy blade (quick melee)",
            vec![key("KeyV"), mouse_button(BACK_BUTTON)],
        ),
        (
            NEXT,
            "Next weapon",
            vec![wheel(WheelDirection::Down), key("KeyE")],
        ),
        (
            PREVIOUS,
            "Previous weapon",
            vec![wheel(WheelDirection::Up), key("KeyQ")],
        ),
        (SELECT[0], "SMG", vec![key("Digit1")]),
        (SELECT[1], "Rail gun", vec![key("Digit2")]),
        (SELECT[2], "Rocket launcher", vec![key("Digit3")]),
        (SELECT[3], "Double barrel", vec![key("Digit4")]),
        (SELECT[4], "Laser", vec![key("Digit5")]),
        (SELECT[5], "Flamethrower", vec![key("Digit6")]),
        (SELECT[6], "Pump gun", vec![key("Digit7")]),
        (SELECT[7], "Acid sprayer", vec![key("Digit8")]),
        (SELECT[8], "Fuel gun", vec![key("Digit9")]),
        (
            GRAPPLE,
            "Magnetic grapple (mounted module)",
            vec![key("KeyF")],
        ),
        (
            AIM,
            "Precision aim (hold)",
            vec![mouse_button(SECONDARY_BUTTON)],
        ),
        (
            REPAIR,
            "Repair menu / repair the chosen part",
            vec![key("KeyR")],
        ),
        (
            SELF_DESTRUCT,
            "Self-destruct (press again to cancel)",
            vec![key("Backspace"), pad_button(standard::BACK)],
        ),
        (COLLECT, "Pick up a part", vec![key("KeyB")]),
        (SALVAGE, "Rebuild and equip nearby parts", vec![key("KeyG")]),
        (RESUPPLY, "Resupply at a station (hold)", vec![key("KeyX")]),
    ];
    ActionRegistry {
        actions: actions
            .into_iter()
            .map(|(id, title, strokes)| ActionDefinition {
                id: id.to_owned(),
                title: title.to_owned(),
                description: None,
                category_path: vec![
                    if id.starts_with("weapon.") {
                        "Weapons"
                    } else if id.starts_with("robot.") {
                        "Robot"
                    } else {
                        "Movement"
                    }
                    .to_owned(),
                ],
                repeat_policy: RepeatPolicy::Never,
                allowed_devices: vec![
                    DeviceClass::Keyboard,
                    DeviceClass::Mouse,
                    DeviceClass::Gamepad,
                ],
                defaults: strokes
                    .into_iter()
                    .enumerate()
                    .map(|(index, stroke)| Binding {
                        id: format!("{id}.{index}"),
                        action: id.to_owned(),
                        sequence: vec![stroke],
                        when: WhenExpr::Always,
                        priority: 0,
                    })
                    .collect(),
                provenance: Some(Provenance {
                    source: "shooter".to_owned(),
                    version: Some("1".to_owned()),
                }),
            })
            .collect(),
    }
}

/// Every connected pad merged: the strongest reading of each standard button and axis.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadState {
    pub buttons: [f32; standard::BUTTONS],
    /// Standard axes: +X right, +Y down.
    pub axes: [f32; standard::AXES],
}

impl PadState {
    fn holds(&self, stroke: &InputStroke) -> bool {
        match stroke {
            InputStroke::Device(DeviceStroke::GamepadButton {
                button, threshold, ..
            }) => self
                .buttons
                .get(usize::from(*button))
                .is_some_and(|value| *value >= f32::from(*threshold) / 100.0),
            InputStroke::Device(DeviceStroke::GamepadAxis {
                axis,
                direction,
                threshold,
                ..
            }) => self.axes.get(usize::from(*axis)).is_some_and(|value| {
                let signed = match direction {
                    AxisDirection::Positive => *value,
                    AxisDirection::Negative => -*value,
                };
                signed >= f32::from(*threshold) / 100.0
            }),
            _ => false,
        }
    }
}

/// Held movement actions from keyboard and gamepad.
#[derive(Clone, Debug)]
pub struct Controls {
    runtime: InputRuntime,
    state: SemanticControlState,
    /// Each pad stroke the catalog binds, and whether it is down.
    pad_strokes: Vec<(InputStroke, bool)>,
    keys: BTreeMap<KeyCode, InputStroke>,
    /// Weapon steps pressed since the last tick took them: + next, - previous.
    steps: i32,
    /// Repair presses since the last tick took them.
    repairs: u32,
    /// Self-destruct presses since the last tick took them.
    destructs: u32,
    /// Salvage presses since the last tick took them.
    collect: bool,
    salvages: u32,
    wheel: Notches,
    /// The mouse buttons held (bit per W3C index), for the control layout.
    buttons: u8,
    /// Z overrides the match default until the next match.
    pub(crate) wield_override: Option<bool>,
    /// The rebound actions played ([`Keymap`]).
    keymap: Keymap,
}

impl Default for Controls {
    fn default() -> Self {
        Self::new()
    }
}

impl Controls {
    /// # Panics
    ///
    /// If the catalog does not validate.
    #[must_use]
    pub fn new() -> Self {
        let registry = action_registry();
        let mut pad_strokes: Vec<(InputStroke, bool)> = Vec::new();
        for binding in registry.actions.iter().flat_map(|action| &action.defaults) {
            for stroke in &binding.sequence {
                if matches!(
                    stroke,
                    InputStroke::Device(
                        DeviceStroke::GamepadButton { .. } | DeviceStroke::GamepadAxis { .. }
                    )
                ) && !pad_strokes.iter().any(|(known, _)| known == stroke)
                {
                    pad_strokes.push((stroke.clone(), false));
                }
            }
        }
        let runtime = InputRuntime::new(registry, None, InputRuntimeOptions::default());
        let report = runtime.validation_report();
        assert!(
            report.valid && report.diagnostics.is_empty(),
            "the shooter control catalog is invalid: {:?}",
            report.diagnostics
        );
        Self {
            runtime,
            state: SemanticControlState::new(),
            pad_strokes,
            keys: BTreeMap::new(),
            steps: 0,
            repairs: 0,
            destructs: 0,
            collect: false,
            salvages: 0,
            wheel: Notches::default(),
            buttons: 0,
            wield_override: None,
            keymap: Keymap::default(),
        }
    }

    /// The controls with `keymap`'s rebound actions (Settings → Controls).
    #[must_use]
    pub fn with_keymap(keymap: Keymap) -> Self {
        let mut controls = Self::new();
        controls.set_keymap(keymap);
        controls
    }

    /// Plays `keymap`'s rebound actions from now on: the runtime resolves its profile, and
    /// whatever was held lets go.
    pub fn set_keymap(&mut self, keymap: Keymap) {
        if keymap == self.keymap {
            return;
        }
        let decision = self.runtime.update_profile(keymap.profile());
        self.keymap = keymap;
        self.release_all();
        self.apply(&[decision]);
    }

    /// The rebound actions played.
    #[must_use]
    pub const fn keymap(&self) -> &Keymap {
        &self.keymap
    }

    /// The key or button `action` is pressed with now, as the HUD names it.
    #[must_use]
    pub fn key_label(&self, action: &str) -> String {
        self.keymap.label(action)
    }

    /// `action` pressed (`down`) or released through the key or button it is bound to now:
    /// the touch controls' buttons.
    pub fn press_action(&mut self, action: &str, down: bool) {
        match self.keymap.stroke(action) {
            Some(Stroke::Key(code)) if down => self.key_down(code, false),
            Some(Stroke::Key(code)) => self.key_up(code),
            Some(Stroke::Mouse(button)) if down => self.mouse_down(button),
            Some(Stroke::Mouse(button)) => self.mouse_up(button),
            None => {}
        }
    }

    fn apply(&mut self, decisions: &[RuntimeDecision]) {
        self.state.apply_decisions(decisions);
        // Next and previous are presses, not holds: each one is a step.
        for dispatch in decisions.iter().flat_map(|decision| &decision.dispatches) {
            if dispatch.phase == RuntimeActionPhase::Press && !dispatch.repeat {
                match dispatch.action.as_str() {
                    NEXT => self.steps += 1,
                    PREVIOUS => self.steps -= 1,
                    REPAIR => self.repairs += 1,
                    SELF_DESTRUCT => self.destructs += 1,
                    COLLECT => self.collect = true,
                    SALVAGE => self.salvages += 1,
                    _ => {}
                }
            }
        }
    }

    /// The mouse wheel turned by `delta` (winit's: positive y scrolls up, in lines or pixels)
    /// at `now_ms`: each notch ([`Notches`]) is a wheel stroke, pressed and released, so it
    /// resolves through the catalog like any other input.
    pub fn wheel(&mut self, delta: WheelDelta, now_ms: f64) {
        let Some(direction) = self.wheel.notch(delta, now_ms) else {
            return;
        };
        let stroke = wheel(direction);
        let mut decisions = self.runtime.input_down(stroke.clone(), false, NO_CLOCK_MS);
        decisions.extend(self.runtime.input_up(&stroke, NO_CLOCK_MS));
        self.apply(&decisions);
    }

    /// The weapon steps pressed since the last call: + next, - previous.
    pub fn take_steps(&mut self) -> i32 {
        std::mem::take(&mut self.steps)
    }

    /// The repair presses since the last call.
    pub fn take_repairs(&mut self) -> u32 {
        std::mem::take(&mut self.repairs)
    }

    /// The self-destruct presses since the last call.
    pub fn take_destructs(&mut self) -> u32 {
        std::mem::take(&mut self.destructs)
    }

    pub fn take_collect(&mut self) -> bool {
        std::mem::take(&mut self.collect)
    }

    /// The salvage presses since the last call.
    pub fn take_salvages(&mut self) -> u32 {
        std::mem::take(&mut self.salvages)
    }

    /// winit's `KeyCode` names are the W3C physical key codes.
    pub fn key_down(&mut self, code: KeyCode, repeat: bool) {
        let stroke = self
            .keys
            .entry(code)
            .or_insert_with(|| key(&format!("{code:?}")))
            .clone();
        let decisions = self.runtime.input_down(stroke, repeat, NO_CLOCK_MS);
        self.apply(&decisions);
    }

    pub fn key_up(&mut self, code: KeyCode) {
        let stroke = self
            .keys
            .remove(&code)
            .unwrap_or_else(|| key(&format!("{code:?}")));
        let decisions = self.runtime.input_up(&stroke, NO_CLOCK_MS);
        self.apply(&decisions);
    }

    /// Presses and releases the pad strokes whose state changed since the last poll.
    pub fn poll_pads(&mut self, pads: &PadState) {
        for index in 0..self.pad_strokes.len() {
            let (stroke, was_down) = self.pad_strokes[index].clone();
            let down = pads.holds(&stroke);
            if down == was_down {
                continue;
            }
            self.pad_strokes[index].1 = down;
            let decisions = if down {
                self.runtime.input_down(stroke, false, NO_CLOCK_MS)
            } else {
                self.runtime.input_up(&stroke, NO_CLOCK_MS)
            };
            self.apply(&decisions);
        }
    }

    /// Changing pointer modes releases actions without interrupting WASD.
    pub(crate) fn keep_movement(&mut self) {
        let held = [KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD]
            .map(|key| (key, self.keys.contains_key(&key)));
        self.release_all();
        for (code, down) in held {
            if down {
                self.key_down(code, false);
            }
        }
    }

    /// Focus left the game: every held action lets go.
    pub fn release_all(&mut self) {
        self.keys.clear();
        self.steps = 0;
        self.repairs = 0;
        self.destructs = 0;
        self.salvages = 0;
        self.collect = false;
        self.wheel = Notches::default();
        self.buttons = 0;
        for (_, down) in &mut self.pad_strokes {
            *down = false;
        }
        let decision = self.runtime.reset("focusLost");
        self.apply(&[decision]);
    }

    /// (forward, strafe) in -1..=1.
    #[must_use]
    pub fn movement(&self) -> (i8, i8) {
        (
            self.state.axis(MOVE_BACK, MOVE_FORWARD),
            self.state.axis(MOVE_LEFT, MOVE_RIGHT),
        )
    }

    #[must_use]
    pub fn jump_held(&self) -> bool {
        self.state.is_held(JUMP)
    }

    #[must_use]
    pub fn sprint_held(&self) -> bool {
        self.state.is_held(SPRINT)
    }

    #[must_use]
    pub fn crouch_held(&self) -> bool {
        self.state.is_held(CROUCH)
    }

    /// A W3C mouse button went down (0 primary).
    pub fn mouse_down(&mut self, button: u16) {
        if button < 8 {
            self.buttons |= 1 << button;
        }
        let decisions = self
            .runtime
            .input_down(mouse_button(button), false, NO_CLOCK_MS);
        self.apply(&decisions);
    }

    pub fn mouse_up(&mut self, button: u16) {
        if button < 8 {
            self.buttons &= !(1 << button);
        }
        let decisions = self.runtime.input_up(&mouse_button(button), NO_CLOCK_MS);
        self.apply(&decisions);
    }

    /// What the control layout reads this tick (shooter#74, [`shooter_sim::bindings`]): every
    /// held key by its W3C code, the held mouse buttons and the mouse's movement `mouse`
    /// (counts since the last tick). The same keys still drive the movement actions above; a
    /// layout reads them for the robot's actuators. The precision aim ([`AIM`]) held through
    /// whatever it is bound to (rebound in Settings → Controls, a pad's trigger, the touch Aim
    /// button) holds the layout's tracking button ([`shooter_sim::bindings::AIM_BUTTON`]) too,
    /// so turrets track wherever the zoom does.
    #[must_use]
    pub fn pressed(&self, mouse: [i32; 2]) -> shooter_sim::bindings::Pressed {
        let held = self.keys.keys().fold(
            shooter_sim::bindings::Pressed::default(),
            |pressed, code| pressed.with_key(&format!("{code:?}")),
        );
        let aim = if self.aim_held() {
            1 << shooter_sim::bindings::AIM_BUTTON
        } else {
            0
        };
        shooter_sim::bindings::Pressed {
            // In hip-fire mode neither physical trigger activates tracking.
            buttons: if self.keymap.paired() {
                self.buttons & !((1 << PRIMARY_BUTTON) | (1 << SECONDARY_BUTTON))
            } else {
                self.buttons
            } | aim,
            mouse,
            ..held
        }
    }

    /// Re-evaluate the live guns after a rebuild, loss or respawn. Keep the
    /// menu preference intact. A held button cannot change actions mid-press.
    pub(crate) fn wield(
        &mut self,
        guns: impl Iterator<Item = Instance>,
        preference: Option<bool>,
        toggle: bool,
    ) -> bool {
        let mut count = 0;
        let mut smgs = 0;
        for instance in guns.filter(|i| i.weapon.gun()) {
            count += 1;
            smgs += usize::from(instance.weapon == Weapon::EnergyRifle);
        }
        let available = count >= 2
            && (self.keymap.paired()
                || !self.keymap.bindings.iter().any(|(action, stroke)| {
                    *action != AIM && *stroke == Stroke::Mouse(SECONDARY_BUTTON)
                }));
        if toggle && available {
            self.wield_override = Some(!self.keymap.paired());
        }
        let paired = available && self.wield_override.or(preference).unwrap_or(smgs >= 2);
        if paired != self.keymap.paired() && self.keymap.toggle_pair().is_ok() {
            self.mouse_up(SECONDARY_BUTTON);
        }
        available
    }

    pub(crate) fn pair_triggers(
        &self,
        armed: &[Instance],
        triggers: &mut shooter_sim::weapons::Triggers,
    ) {
        if !self.keymap.paired()
            || self.buttons & ((1 << PRIMARY_BUTTON) | (1 << SECONDARY_BUTTON)) == 0
        {
            return;
        }
        let guns = shooter_sim::weapons::holdable(armed);
        for (button, gun) in [PRIMARY_BUTTON, SECONDARY_BUTTON].into_iter().zip(guns) {
            if gun.weapon.gun() && self.buttons & (1 << button) != 0 {
                triggers.press(gun.part);
            }
        }
    }

    #[must_use]
    pub fn fire_held(&self) -> bool {
        !self.keymap.paired() && self.state.is_held(FIRE)
    }

    #[must_use]
    pub fn melee_held(&self) -> bool {
        self.state.is_held(MELEE)
    }

    #[must_use]
    pub fn grapple_held(&self) -> bool {
        self.state.is_held(GRAPPLE)
    }

    /// Resupply is held ([`RESUPPLY`]).
    #[must_use]
    pub fn resupply_held(&self) -> bool {
        self.state.is_held(RESUPPLY)
    }

    /// Precision aim is held ([`AIM`]).
    #[must_use]
    pub fn aim_held(&self) -> bool {
        !self.keymap.paired() && self.state.is_held(AIM)
    }

    /// The weapon whose select key is held, if any.
    #[must_use]
    pub fn selected(&self) -> Option<Weapon> {
        SELECT
            .iter()
            .zip(Weapon::ROTATION)
            .find(|(action, _)| self.state.is_held(action))
            .map(|(_, weapon)| weapon)
    }
}

/// One mouse wheel event's vertical turn, as winit reports it natively and in the browser:
/// positive scrolls up (away from the person).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WheelDelta {
    /// In lines: a classic wheel's notch is one (Firefox reports three).
    Lines(f32),
    /// In physical pixels: browsers and touchpads (a Chromium notch is 100 CSS pixels on
    /// Windows, about 53 on Linux).
    Pixels(f64),
}

/// The wheel travel a notch takes, in lines...
pub const LINES_PER_NOTCH: f32 = 1.0;
/// ...and in pixels.
pub const PIXELS_PER_NOTCH: f64 = 50.0;
/// After a notch, further turning the same way within this long is the same notch (a burst:
/// several events for one detent, a touchpad's or a smooth-scrolling wheel's stream).
pub const NOTCH_GUARD_MS: f64 = 60.0;
/// Wheel travel that rests this long without making a notch is forgotten.
const NOTCH_RESET_MS: f64 = 250.0;

/// Wheel events in, notches out: one step per notch, whatever the device's units or burst.
/// Travel adds up until it makes a notch (at most one an event); then, for
/// [`NOTCH_GUARD_MS`], turning the same way makes nothing more.
#[derive(Clone, Debug, Default)]
struct Notches {
    /// Travel since the last notch, in notches (positive up).
    travel: f64,
    last_event_ms: f64,
    last_notch: Option<(WheelDirection, f64)>,
}

impl Notches {
    fn notch(&mut self, delta: WheelDelta, now_ms: f64) -> Option<WheelDirection> {
        let turn = match delta {
            WheelDelta::Lines(lines) => f64::from(lines / LINES_PER_NOTCH),
            WheelDelta::Pixels(pixels) => pixels / PIXELS_PER_NOTCH,
        };
        if turn == 0.0 || !turn.is_finite() {
            return None;
        }
        let direction = if turn > 0.0 {
            WheelDirection::Up
        } else {
            WheelDirection::Down
        };
        let stale = now_ms - self.last_event_ms > NOTCH_RESET_MS;
        self.last_event_ms = now_ms;
        if stale || self.travel.signum() != turn.signum() {
            self.travel = 0.0;
        }
        if let Some((last, at)) = &self.last_notch
            && *last == direction
            && now_ms - at < NOTCH_GUARD_MS
        {
            self.travel = 0.0;
            return None;
        }
        self.travel += turn;
        if self.travel.abs() < 1.0 - 1e-6 {
            return None;
        }
        self.travel = 0.0;
        self.last_notch = Some((direction.clone(), now_ms));
        Some(direction)
    }
}

/// The weapon the local fighter asks to hold: a select key held (the copy of that weapon held,
/// else its first copy, [`shooter_sim::weapons::resolve`]), or where the next and previous steps
/// lead through the weapon copies it carries and still has, every copy its own step
/// ([`shooter_sim::weapons::cycled`], shooter#125). A step's target is asked for every tick for
/// [`Selection::ASK_TICKS`] (inputs are unreliable datagrams; asking for the copy already held
/// changes nothing), and steps taken meanwhile count on from it, so quick notches add up however
/// late the host's word comes. The host decides: it refuses a copy the robot does not have.
#[derive(Clone, Copy, Debug, Default)]
pub struct Selection {
    /// The step's target and the ticks it has been asked for.
    wanted: Option<(Instance, u32)>,
}

impl Selection {
    /// Half a second: well over a round trip.
    pub const ASK_TICKS: u32 = 30;

    /// This tick's `select`: `direct` (a select key) if held, else the cycle's target `steps`
    /// on from the last target (or from `held`, the copy held as predicted), among `armed`, the
    /// copies the build still has.
    pub fn intent(
        &mut self,
        direct: Option<Weapon>,
        steps: i32,
        held: Instance,
        armed: &[Instance],
    ) -> Option<Select> {
        if let Some(weapon) = direct {
            self.wanted = None;
            return Some(Select::Weapon(weapon));
        }
        if steps != 0 {
            let from = self.wanted.map_or(held, |(instance, _)| instance);
            if let Some(target) = shooter_sim::weapons::cycled(from, steps, armed) {
                self.wanted = Some((target, 0));
            }
        }
        let (instance, asked) = self.wanted.as_mut()?;
        *asked += 1;
        let instance = *instance;
        if *asked >= Self::ASK_TICKS {
            self.wanted = None;
        }
        Some(instance.into())
    }
}

/// The aim: where the fighter looks and the third-person camera with it, turned by mouse and
/// right stick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Radians; 0 faces +Z and growing yaw turns toward +X (as `shooter_sim::trig`).
    pub yaw: f32,
    /// Radians, up positive, within ±89°.
    pub pitch: f32,
}

/// Radians per mouse count.
pub const MOUSE_SENSITIVITY: f32 = 0.0022;
const STICK_DEADZONE: f32 = 0.15;
/// How long (seconds) turning time no motion used stays available. Mouse and touch events reach
/// some frames and not others; without it a display faster than its mouse would lose the empty
/// frames' share of the turn rate.
const LOOK_SPARE_SECONDS: f32 = 0.05;
const PITCH_LIMIT: f32 = 89.0 * std::f32::consts::PI / 180.0;

/// Signed mouse and touch motion in radians since the last frame.
#[derive(Default)]
pub(crate) struct LookInput {
    right: f32,
    down: f32,
    /// Turning time (seconds) recent frames left unused, for yaw and pitch.
    spare: [f32; 2],
}

impl LookInput {
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn mouse_scaled(&mut self, dx: f64, dy: f64, share: f32) {
        let per_count = MOUSE_SENSITIVITY * share;
        self.right += dx as f32 * per_count;
        self.down += dy as f32 * per_count;
    }
}

impl Look {
    #[must_use]
    pub const fn new(yaw: f32) -> Self {
        Self { yaw, pitch: 0.0 }
    }

    /// Add transient sight rise without moving the player's intended aim.
    pub(crate) fn kicked(mut self, rise: f32) -> Self {
        self.turn(0., -rise);
        self
    }

    /// Consume this frame's motion once. Limit signed deltas before wrapping yaw
    /// so a fast swipe cannot reverse direction or spill into the next frame. The limit is
    /// `rate` over this frame and the time recent ones left unused ([`LOOK_SPARE_SECONDS`]), so
    /// the top speed is the same however input events fall on frames.
    pub(crate) fn advance(
        &mut self,
        input: &mut LookInput,
        pads: &PadState,
        rate: f32,
        seconds: f32,
    ) {
        let shape = |value: f32| {
            if value.abs() < STICK_DEADZONE {
                0.0
            } else {
                value.signum() * ((value.abs() - STICK_DEADZONE) / (1.0 - STICK_DEADZONE)).powi(2)
            }
        };
        let yaw_step = rate * seconds;
        let pitch_step = yaw_step * 0.5;
        let LookInput { right, down, spare } = std::mem::take(input);
        let right = right + shape(pads.axes[standard::RIGHT_X]) * yaw_step;
        let down = down + shape(pads.axes[standard::RIGHT_Y]) * pitch_step;
        // The motion within the time its axis has, and the time that leaves.
        let limit = |wanted: f32, spare: f32, rate: f32| {
            let most = rate * (spare + seconds);
            let turned = wanted.clamp(-most, most);
            let left = (most - turned.abs()) / rate;
            (turned, left.clamp(0., LOOK_SPARE_SECONDS))
        };
        let (right, spare_yaw) = limit(right, spare[0], rate);
        let (down, spare_pitch) = limit(down, spare[1], rate * 0.5);
        input.spare = [spare_yaw, spare_pitch];
        if right != 0. || down != 0. {
            self.turn(right, down);
        }
    }

    /// Maximum yaw speed in radians per second for the held weapon. Pitch runs at half speed.
    #[must_use]
    pub fn rate(arm: Option<shooter_sim::aim::ArmSize>) -> f32 {
        use shooter_sim::aim::ArmSize;
        match arm {
            None => 180.0_f32,
            Some(ArmSize::Small) => 340.0,
            Some(ArmSize::Large) => 680.0,
        }
        .to_radians()
    }

    fn turn(&mut self, right: f32, down: f32) {
        self.yaw = (self.yaw - right).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch - down).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// The yaw as the simulation's `u16` steps.
    #[must_use]
    pub fn sim_yaw(&self) -> u16 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = (self.yaw / std::f32::consts::TAU * 65_536.0).round() as i64;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let wrapped = steps.rem_euclid(65_536) as u16;
        wrapped
    }

    /// The pitch as the simulation's angle steps (a quarter turn is 16 384).
    #[must_use]
    pub fn sim_pitch(&self) -> i16 {
        #[allow(clippy::cast_possible_truncation)]
        let steps = (self.pitch / std::f32::consts::TAU * 65_536.0).round() as i16;
        steps
    }

    /// Unit view direction (x, y, z).
    #[must_use]
    pub fn forward(&self) -> [f32; 3] {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        [sy * cp, sp, cy * cp]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalog_validates_and_keys_move() {
        let mut controls = Controls::new();
        controls.key_down(KeyCode::KeyW, false);
        controls.key_down(KeyCode::KeyD, false);
        assert_eq!(controls.movement(), (1, 1));
        controls.key_up(KeyCode::KeyW);
        assert_eq!(controls.movement(), (0, 1));
        controls.release_all();
        assert_eq!(controls.movement(), (0, 0));
    }

    #[test]
    fn shift_sprints_and_c_crouches() {
        let mut controls = Controls::new();
        controls.key_down(KeyCode::ShiftLeft, false);
        controls.key_down(KeyCode::KeyC, false);
        assert!(controls.sprint_held() && controls.crouch_held());
        controls.key_up(KeyCode::KeyC);
        assert!(!controls.crouch_held());
        assert!(controls.sprint_held());
    }

    #[test]
    fn twin_smg_auto_pairs_and_switches_without_crossing_held_inputs() {
        use shooter_sim::robot::{BETA, TWIN_SMG};
        let guns: Vec<_> = BETA.weapons(&TWIN_SMG).collect();
        let mut controls = Controls::new();
        assert!(controls.wield(guns.iter().copied(), None, false));
        assert!(controls.keymap().paired());
        controls.key_down(KeyCode::KeyW, false);
        controls.mouse_down(PRIMARY_BUTTON);
        controls.mouse_down(SECONDARY_BUTTON);
        let mut shots = shooter_sim::weapons::Triggers::NONE;
        controls.pair_triggers(&guns, &mut shots);
        assert_eq!(shots.parts(), &[guns[0].part, guns[1].part]);
        assert!(!controls.aim_held());
        controls.wield(guns.iter().copied(), None, true);
        assert!(!controls.keymap().paired());
        assert!(!controls.aim_held());
        assert!(controls.fire_held());
        assert_eq!(controls.movement(), (1, 0));
        controls.mouse_down(SECONDARY_BUTTON);
        assert!(controls.aim_held());
        controls.wield(guns.iter().copied(), None, true);
        assert!(!controls.aim_held());
        let mut shots = shooter_sim::weapons::Triggers::NONE;
        controls.pair_triggers(&guns, &mut shots);
        assert_eq!(shots.parts(), &[guns[0].part]);
        assert!(!controls.wield(guns.iter().take(1).copied(), None, false));
        assert!(!controls.keymap().paired());
        controls.wield(guns.iter().copied(), None, false);
        assert!(controls.keymap().paired());
    }

    #[test]
    fn explicit_single_and_rebound_right_button_override_auto_pairing() {
        use shooter_sim::robot::{BETA, TWIN_SMG};
        let mut keys = Keymap::default();
        keys.cycle_mouse().unwrap();
        keys.cycle_mouse().unwrap();
        let saved = Keymap::parse(&keys.text().unwrap());
        assert_eq!(saved.preference(), Some(false));
        let mut controls = Controls::with_keymap(saved.clone());
        controls.wield(BETA.weapons(&TWIN_SMG), saved.preference(), false);
        assert!(!controls.keymap().paired());
        keys.cycle_mouse().unwrap();
        assert!(keys.is_default());
        keys.bind(AIM, Stroke::Key(KeyCode::KeyH)).unwrap();
        keys.bind(SALVAGE, Stroke::Mouse(SECONDARY_BUTTON)).unwrap();
        let mut controls = Controls::with_keymap(keys);
        assert!(!controls.wield(BETA.weapons(&TWIN_SMG), None, true));
        assert!(!controls.keymap().paired());
    }

    #[test]
    fn paired_buttons_fire_connected_guns_in_rotation_order_from_the_hip() {
        let mut keys = Keymap::default();
        keys.toggle_pair().unwrap();
        assert_eq!(Keymap::parse(&keys.text().unwrap()), keys);
        let mut controls = Controls::with_keymap(keys);
        let armed = [
            Instance::new(10, Weapon::Shotgun),
            Instance::new(7, Weapon::EnergyRifle),
        ];
        let requested = |controls: &Controls, guns: &[Instance]| {
            let mut triggers = shooter_sim::weapons::Triggers::NONE;
            controls.pair_triggers(guns, &mut triggers);
            triggers
        };
        controls.press_action(AIM, true);
        assert!(requested(&controls, &armed).is_empty());
        controls.press_action(AIM, false);
        controls.mouse_down(SECONDARY_BUTTON);
        assert_eq!(requested(&controls, &armed).parts(), &[armed[0].part]);
        assert!(requested(&controls, &armed[..1]).is_empty());
        assert!(!controls.aim_held());
        assert_eq!(controls.pressed([0, 0]).buttons, 0);
        controls.mouse_down(PRIMARY_BUTTON);
        assert_eq!(
            requested(&controls, &armed).parts(),
            &[armed[1].part, armed[0].part]
        );
        assert!(!controls.fire_held());
        controls.mouse_up(SECONDARY_BUTTON);
        assert_eq!(requested(&controls, &armed).parts(), &[armed[1].part]);
        controls.key_down(KeyCode::KeyZ, false);
        assert!(!controls.aim_held());
        assert_eq!(controls.pressed([0, 0]).buttons, 0);
        controls.release_all();
        assert!(requested(&controls, &armed).is_empty());
    }

    #[test]
    fn pairing_respects_existing_bindings() {
        let mut keys = Keymap::default();
        keys.bind(SALVAGE, Stroke::Key(KeyCode::KeyZ)).unwrap();
        keys.bind(AIM, Stroke::Key(KeyCode::KeyH)).unwrap();
        keys.toggle_pair().unwrap();
        assert!(keys.bind(AIM, Stroke::Mouse(SECONDARY_BUTTON)).is_err());
        let mut controls = Controls::with_keymap(Keymap::parse(&keys.text().unwrap()));
        controls.key_down(KeyCode::KeyH, false);
        assert!(!controls.aim_held());
        controls.key_up(KeyCode::KeyH);
        controls.press_action(AIM, true);
        assert!(!controls.aim_held());
        assert_eq!(controls.pressed([0, 0]).buttons, 0);
        keys.toggle_pair().unwrap();
        let mut single = Controls::with_keymap(keys.clone());
        single.key_down(KeyCode::KeyH, false);
        assert!(single.aim_held());
        assert_eq!(keys.label(AIM), "H");
    }

    #[test]
    fn entering_rebuild_keeps_walking_but_releases_fire() {
        let mut c = Controls::new();
        c.key_down(KeyCode::KeyW, false);
        c.key_down(KeyCode::KeyD, false);
        c.mouse_down(0);
        c.keep_movement();
        assert_eq!(c.movement(), (1, 1));
        assert!(!c.fire_held());
        c.key_up(KeyCode::KeyD);
        assert_eq!(c.movement(), (1, 0));
    }

    #[test]
    fn the_mouse_fires_and_digits_select_weapons() {
        let mut controls = Controls::new();
        controls.mouse_down(PRIMARY_BUTTON);
        assert!(controls.fire_held());
        controls.mouse_up(PRIMARY_BUTTON);
        assert!(!controls.fire_held());
        assert_eq!(controls.selected(), None);
        controls.key_down(KeyCode::Digit3, false);
        assert_eq!(controls.selected(), Some(Weapon::RocketLauncher));
        controls.key_up(KeyCode::Digit3);
        controls.key_down(KeyCode::Digit2, false);
        assert_eq!(controls.selected(), Some(Weapon::RailGun));
    }

    /// The control layout (shooter#74) reads the held keys by their W3C codes, the held mouse
    /// buttons and the mouse's movement; focus lost lets go of all of them.
    #[test]
    fn the_control_layout_reads_held_keys_buttons_and_the_mouse() {
        use shooter_sim::bindings::Pressed;
        let mut controls = Controls::new();
        controls.key_down(KeyCode::KeyW, false);
        controls.key_down(KeyCode::KeyJ, false);
        controls.mouse_down(SECONDARY_BUTTON);
        let pressed = controls.pressed([4, -2]);
        assert_eq!(
            pressed.keys,
            Pressed::default().with_key("KeyW").with_key("KeyJ").keys
        );
        assert_eq!(pressed.buttons, 1 << SECONDARY_BUTTON);
        assert_eq!(pressed.mouse, [4, -2]);
        controls.key_up(KeyCode::KeyW);
        controls.mouse_up(SECONDARY_BUTTON);
        let pressed = controls.pressed([0, 0]);
        assert_eq!(pressed.keys, Pressed::default().with_key("KeyJ").keys);
        assert_eq!(pressed.buttons, 0);
        controls.release_all();
        assert_eq!(controls.pressed([0, 0]), Pressed::default());
    }

    #[test]
    fn v_and_the_thumb_button_swing_the_blade() {
        let mut controls = Controls::new();
        controls.key_down(KeyCode::KeyV, false);
        assert!(controls.melee_held());
        controls.key_up(KeyCode::KeyV);
        assert!(!controls.melee_held());
        controls.mouse_down(BACK_BUTTON);
        assert!(controls.melee_held());
        assert_eq!(controls.selected(), None);
    }

    #[test]
    fn f_holds_the_grapple_module_and_the_right_button_aims() {
        let mut controls = Controls::new();
        // The right button is precision aim's now (shooter#132): it holds aim, not the hook.
        controls.mouse_down(SECONDARY_BUTTON);
        assert!(controls.aim_held());
        assert!(!controls.grapple_held() && !controls.fire_held());
        // Held with the trigger and the all-guns button: each is its own.
        controls.mouse_down(PRIMARY_BUTTON);
        controls.mouse_down(1);
        assert!(controls.aim_held() && controls.fire_held());
        let pressed = controls.pressed([0, 0]);
        assert_eq!(pressed.buttons, 0b111);
        controls.mouse_up(PRIMARY_BUTTON);
        controls.mouse_up(1);
        controls.mouse_up(SECONDARY_BUTTON);
        assert!(!controls.aim_held());
        // Let go of everything (focus or the pointer lock lost): precision aim ends too.
        controls.mouse_down(SECONDARY_BUTTON);
        controls.release_all();
        assert!(!controls.aim_held());
        assert_eq!(controls.pressed([0, 0]).buttons, 0);
        controls.key_down(KeyCode::KeyF, false);
        assert!(controls.grapple_held());
        // No select key makes it a held weapon.
        assert_eq!(controls.selected(), None);
        controls.key_up(KeyCode::KeyF);
        assert!(!controls.grapple_held());
    }

    #[test]
    fn the_pad_moves_and_jumps() {
        let mut controls = Controls::new();
        let mut pads = PadState::default();
        pads.axes[usize::from(standard::LEFT_Y)] = -0.9;
        pads.buttons[usize::from(standard::SOUTH)] = 1.0;
        controls.poll_pads(&pads);
        assert_eq!(controls.movement(), (1, 0));
        assert!(controls.jump_held());
        controls.poll_pads(&PadState::default());
        assert_eq!(controls.movement(), (0, 0));
        assert!(!controls.jump_held());
    }

    #[test]
    fn e_and_q_step_through_the_weapons_once_a_press() {
        let mut controls = Controls::new();
        controls.key_down(KeyCode::KeyE, false);
        // Held down, the key repeats: still one step.
        controls.key_down(KeyCode::KeyE, true);
        controls.key_up(KeyCode::KeyE);
        assert_eq!(controls.take_steps(), 1);
        assert_eq!(controls.take_steps(), 0);
        controls.key_down(KeyCode::KeyQ, false);
        controls.key_up(KeyCode::KeyQ);
        controls.key_down(KeyCode::KeyQ, false);
        controls.key_up(KeyCode::KeyQ);
        controls.key_down(KeyCode::KeyE, false);
        assert_eq!(controls.take_steps(), -1);
        assert_eq!(controls.selected(), None);
    }

    #[test]
    fn a_wheel_notch_is_one_step_in_lines_or_pixels_and_bursts_do_not_add_up() {
        let mut controls = Controls::new();
        // A classic wheel, notch by notch: down is next, up is previous.
        controls.wheel(WheelDelta::Lines(-1.0), 0.0);
        controls.wheel(WheelDelta::Lines(-1.0), 100.0);
        assert_eq!(controls.take_steps(), 2);
        controls.wheel(WheelDelta::Lines(1.0), 200.0);
        assert_eq!(controls.take_steps(), -1);
        // Firefox's three lines a notch, and a high-resolution wheel's fractions.
        controls.wheel(WheelDelta::Lines(-3.0), 400.0);
        assert_eq!(controls.take_steps(), 1);
        for (index, at) in [500.0, 510.0, 520.0].into_iter().enumerate() {
            controls.wheel(WheelDelta::Lines(-0.34), at);
            assert_eq!(controls.take_steps(), i32::from(index == 2));
        }
        // Pixels: a browser notch (100 or 53 CSS pixels) is one step...
        controls.wheel(WheelDelta::Pixels(-100.0), 1_000.0);
        controls.wheel(WheelDelta::Pixels(-53.0), 1_200.0);
        assert_eq!(controls.take_steps(), 2);
        // ...a burst of events for one notch (a smooth-scrolling wheel) is one...
        for at in 0..8 {
            controls.wheel(WheelDelta::Pixels(30.0), 1_400.0 + f64::from(at) * 5.0);
        }
        assert_eq!(controls.take_steps(), -1);
        // ...and a little touchpad drift that never makes a notch is forgotten.
        controls.wheel(WheelDelta::Pixels(-30.0), 2_000.0);
        controls.wheel(WheelDelta::Pixels(-30.0), 2_400.0);
        assert_eq!(controls.take_steps(), 0);
        controls.release_all();
        assert_eq!(controls.take_steps(), 0);
    }

    #[test]
    fn the_selection_cycles_the_carried_weapons_and_keeps_asking_for_a_while() {
        use Weapon::{EnergyBlade, EnergyRifle, Grapple, Laser, RailGun, Shotgun};
        let at = Instance::new;
        let (rifle, shotgun, laser) = (at(7, EnergyRifle), at(10, Shotgun), at(11, Laser));
        // The grapple module is carried but never in the cycle.
        let standard = [rifle, at(8, EnergyBlade), at(9, Grapple), shotgun, laser];
        let mut selection = Selection::default();
        assert_eq!(selection.intent(None, 0, rifle, &standard), None);
        assert_eq!(
            selection.intent(None, 1, rifle, &standard),
            Some(shotgun.into())
        );
        // A second notch before the switch shows counts on from the first one's target.
        assert_eq!(
            selection.intent(None, 1, rifle, &standard),
            Some(laser.into())
        );
        // Asked for until the host surely has it, then nothing.
        let mut asked = 1;
        while selection.intent(None, 0, laser, &standard).is_some() {
            asked += 1;
        }
        assert_eq!(asked, Selection::ASK_TICKS);
        // Wraps round; a select key wins over the cycle and ends it.
        assert_eq!(
            selection.intent(None, 1, laser, &standard),
            Some(rifle.into())
        );
        assert_eq!(
            selection.intent(Some(RailGun), 0, shotgun, &standard),
            Some(Select::Weapon(RailGun))
        );
        assert_eq!(selection.intent(None, 0, shotgun, &standard), None);
        // Nothing to cycle through: nothing asked.
        assert_eq!(selection.intent(None, 1, rifle, &[]), None);
    }

    #[test]
    fn the_selection_steps_through_every_copy_of_a_weapon() {
        // The twin rail (shooter#125): each rail gun is its own step.
        let at = Instance::new;
        let (left, right) = (at(7, Weapon::RailGun), at(9, Weapon::RailGun));
        let twin = [
            left,
            at(8, Weapon::EnergyBlade),
            right,
            at(10, Weapon::Grapple),
        ];
        let mut selection = Selection::default();
        assert_eq!(selection.intent(None, 1, left, &twin), Some(right.into()));
        let mut selection = Selection::default();
        assert_eq!(selection.intent(None, 1, right, &twin), Some(left.into()));
        assert_eq!(selection.intent(None, -1, right, &twin), Some(right.into()));
    }

    #[test]
    fn returning_the_stick_to_the_deadzone_stops_the_turn() {
        let mut view = Look::new(1.);
        let mut input = LookInput::default();
        let mut pads = PadState::default();
        pads.axes[standard::RIGHT_X] = 1.;
        view.advance(&mut input, &pads, Look::rate(None), 1. / 60.);
        let stopped = view;
        assert!((1. - stopped.yaw - Look::rate(None) / 60.).abs() < 1e-6);
        pads.axes[standard::RIGHT_X] = 0.1;
        view.advance(&mut input, &pads, Look::rate(None), 1. / 60.);
        assert_eq!(view, stopped);
    }

    #[test]
    fn small_mouse_events_add_across_the_yaw_seam() {
        let mut view = Look::new(MOUSE_SENSITIVITY);
        let mut input = LookInput::default();
        input.mouse_scaled(2., -2., 0.5);
        input.mouse_scaled(1., 1., 1.);
        view.advance(&mut input, &PadState::default(), Look::rate(None), 1. / 60.);
        assert!((view.yaw - (std::f32::consts::TAU - MOUSE_SENSITIVITY)).abs() < 1e-6);
        assert!(view.pitch.abs() < 1e-6);
    }

    #[test]
    fn large_turn_keeps_the_swipe_direction() {
        let mut view = Look::new(1.0);
        let mut input = LookInput::default();
        input.mouse_scaled(1800., 0., 1.);
        view.advance(&mut input, &PadState::default(), Look::rate(None), 1. / 60.);
        assert!(view.yaw < 1.);
    }

    #[test]
    fn reversing_a_fast_turn_responds_immediately() {
        let mut view = Look::new(1.0);
        let mut input = LookInput::default();
        input.mouse_scaled(500., -250., 1.);
        view.advance(&mut input, &PadState::default(), Look::rate(None), 1. / 60.);
        let first = view;
        input.mouse_scaled(-5., 5., 1.);
        view.advance(&mut input, &PadState::default(), Look::rate(None), 1. / 60.);
        assert!(view.yaw > first.yaw && view.pitch < first.pitch);
    }

    #[test]
    fn releasing_a_fast_turn_stops_the_camera_on_the_next_frame() {
        let mut view = Look::new(1.0);
        let mut input = LookInput::default();
        input.mouse_scaled(500., -250., 1.);
        view.advance(&mut input, &PadState::default(), Look::rate(None), 1. / 60.);
        let stopped = view;
        assert!(stopped.yaw < 1. && stopped.pitch > 0.);
        view.advance(&mut input, &PadState::default(), Look::rate(None), 1. / 60.);
        assert_eq!(view, stopped);
    }

    #[test]
    fn turn_speed_does_not_depend_on_how_input_events_fall_on_frames() {
        // A second's sweep faster than the limit, with an event on every frame or every few.
        for (hz, every) in [(60_u16, 1), (120, 2), (144, 3), (240, 4)] {
            let mut look = Look::new(0.0);
            let mut input = LookInput::default();
            let mut turned = 0.0;
            for frame in 1..=hz {
                if frame % every == 0 {
                    input.mouse_scaled(500., 0., 1.);
                }
                let before = look.yaw;
                look.advance(
                    &mut input,
                    &PadState::default(),
                    Look::rate(None),
                    1.0 / f32::from(hz),
                );
                turned += (before - look.yaw).rem_euclid(std::f32::consts::TAU);
            }
            let turned = turned.to_degrees();
            assert!((turned - 180.0).abs() < 0.5, "{hz} fps: {turned}");
        }
    }

    #[test]
    fn a_rest_saves_up_only_a_moment_of_turning() {
        let mut look = Look::new(3.0);
        let mut input = LookInput::default();
        let mut frame = |look: &mut Look, counts: f64| {
            input.mouse_scaled(counts, 0., 1.);
            let rate = Look::rate(None);
            look.advance(&mut input, &PadState::default(), rate, 1. / 60.);
        };
        for _ in 0..120 {
            frame(&mut look, 0.);
        }
        frame(&mut look, 5_000.);
        let most = Look::rate(None) * (LOOK_SPARE_SECONDS + 1. / 60.);
        assert!((3.0 - look.yaw - most).abs() < 1e-4, "{}", look.yaw);
    }

    #[test]
    fn camera_speed_follows_the_held_mount_on_both_axes() {
        use shooter_sim::aim::ArmSize;
        for (arm, degrees) in [
            (None, 180.0),
            (Some(ArmSize::Small), 340.0),
            (Some(ArmSize::Large), 680.0),
        ] {
            for hz in [30_u16, 60, 120] {
                let mut look = Look::new(0.0);
                let mut input = LookInput::default();
                for _ in 0..hz / 5 {
                    input.mouse_scaled(500., -500., 1.);
                    look.advance(
                        &mut input,
                        &PadState::default(),
                        Look::rate(arm),
                        1.0 / f32::from(hz),
                    );
                }
                let turned = (std::f32::consts::TAU - look.yaw).to_degrees();
                assert!((turned - degrees / 5.0).abs() < 0.01);
                assert!((look.pitch.to_degrees() - degrees / 10.0).abs() < 0.01);
            }
        }
    }

    #[test]
    fn look_yaw_matches_the_simulation() {
        let look = Look::new(std::f32::consts::PI);
        assert_eq!(look.sim_yaw(), 32_768);
        let mut down = look;
        down.pitch = -std::f32::consts::FRAC_PI_4;
        assert_eq!(down.sim_pitch(), -8_192);
        let [x, _, z] = Look::new(std::f32::consts::FRAC_PI_2).forward();
        assert!((x - 1.0).abs() < 1e-6 && z.abs() < 1e-6);
    }

    /// The prompts name the self-destruct's bound key, and a pad's Back button arms it too
    /// (shooter#182).
    #[test]
    fn the_self_destruct_is_named_by_its_binding_and_on_the_pad() {
        let controls = Controls::new();
        assert_eq!(controls.key_label(SELF_DESTRUCT), "Backspace");
        assert_eq!(controls.key_label(REPAIR), "R");
        assert_eq!(controls.key_label(AIM), "Right mouse");
        let mut controls = controls;
        let mut pads = PadState::default();
        pads.buttons[usize::from(standard::BACK)] = 1.0;
        controls.poll_pads(&pads);
        assert_eq!(controls.take_destructs(), 1);
    }

    /// Settings → Controls (shooter#74): an action rebound plays on its new key and not its old
    /// one, its other defaults (the pad, a second key) stay, the HUD names the new key, and a
    /// key another action holds, a fixed action or a reserved key is refused.
    #[test]
    fn rebound_actions_play_on_their_new_keys_and_refuse_taken_ones() {
        let mut keymap = Keymap::default();
        keymap.bind(SALVAGE, Stroke::Key(KeyCode::KeyH)).unwrap();
        keymap.bind(AIM, Stroke::Mouse(4)).unwrap();
        keymap
            .bind(SELF_DESTRUCT, Stroke::Key(KeyCode::KeyP))
            .unwrap();
        // Taken by another action's main or second key, fixed, or not a key to bind.
        assert_eq!(
            keymap.bind(SALVAGE, Stroke::Key(KeyCode::KeyR)),
            Err(Rebind::Taken(title(REPAIR)))
        );
        assert_eq!(
            keymap.bind(JUMP, Stroke::Key(KeyCode::KeyW)),
            Err(Rebind::Taken(title(MOVE_FORWARD)))
        );
        assert_eq!(
            keymap.bind(JUMP, Stroke::Key(KeyCode::KeyE)),
            Err(Rebind::Taken(title(NEXT)))
        );
        assert_eq!(
            keymap.bind(JUMP, Stroke::Key(KeyCode::KeyH)),
            Err(Rebind::Taken(title(SALVAGE)))
        );
        assert_eq!(
            keymap.bind(FIRE, Stroke::Key(KeyCode::KeyJ)),
            Err(Rebind::Fixed)
        );
        assert_eq!(
            keymap.bind(MOVE_FORWARD, Stroke::Key(KeyCode::KeyJ)),
            Err(Rebind::Fixed)
        );
        assert_eq!(
            keymap.bind(JUMP, Stroke::Key(KeyCode::Escape)),
            Err(Rebind::NotAllowed)
        );
        assert_eq!(keymap.bind(JUMP, Stroke::Mouse(0)), Err(Rebind::NotAllowed));
        assert_eq!(keymap.bind(JUMP, Stroke::Mouse(1)), Err(Rebind::NotAllowed));
        // The freed keys are free: G (salvage's old key) can go to the jump.
        keymap.bind(JUMP, Stroke::Key(KeyCode::KeyG)).unwrap();

        let mut controls = Controls::with_keymap(keymap.clone());
        controls.key_down(KeyCode::KeyH, false);
        controls.key_up(KeyCode::KeyH);
        assert_eq!(controls.take_salvages(), 1);
        controls.key_down(KeyCode::KeyG, false);
        assert!(controls.jump_held());
        assert_eq!(controls.take_salvages(), 0);
        controls.key_up(KeyCode::KeyG);
        // The jump's pad button stays.
        let mut pads = PadState::default();
        pads.buttons[usize::from(standard::SOUTH)] = 1.0;
        controls.poll_pads(&pads);
        assert!(controls.jump_held());
        controls.poll_pads(&PadState::default());
        controls.key_down(KeyCode::Space, false);
        assert!(!controls.jump_held());
        controls.key_up(KeyCode::Space);
        controls.mouse_down(2);
        assert!(!controls.aim_held());
        controls.mouse_up(2);
        controls.mouse_down(4);
        assert!(controls.aim_held());
        // Rebound, it still holds the layout's tracking button: turrets track where it zooms.
        let tracking = 1 << shooter_sim::bindings::AIM_BUTTON;
        assert_eq!(controls.pressed([0, 0]).buttons & tracking, tracking);
        controls.mouse_up(4);
        assert_eq!(controls.pressed([0, 0]).buttons & tracking, 0);
        controls.key_down(KeyCode::Backspace, false);
        assert_eq!(controls.take_destructs(), 0);
        controls.key_up(KeyCode::Backspace);
        // The pad's Back button still arms it.
        pads = PadState::default();
        pads.buttons[usize::from(standard::BACK)] = 1.0;
        controls.poll_pads(&pads);
        assert_eq!(controls.take_destructs(), 1);
        assert_eq!(controls.key_label(SALVAGE), "H");
        assert_eq!(controls.key_label(AIM), "Mouse 5");
        assert_eq!(controls.key_label(SELF_DESTRUCT), "P");
        // The touch buttons press whatever the action is on now.
        controls.press_action(SALVAGE, true);
        controls.press_action(SALVAGE, false);
        assert_eq!(controls.take_salvages(), 1);
        controls.press_action(AIM, true);
        assert!(controls.aim_held());
        assert_eq!(controls.pressed([0, 0]).buttons & tracking, tracking);
        controls.press_action(AIM, false);
        assert!(!controls.aim_held());

        // Kept as text and read back; a line it cannot take is dropped, and a key bound back to
        // its default forgets the rebinding.
        let text = keymap.text().unwrap();
        assert_eq!(Keymap::parse(&text), keymap);
        let mut read = Keymap::parse(&format!(
            "{text}weapon.fire=KeyJ\nnonsense\nrobot.repair=KeyH\nmove.jump=F13\n"
        ));
        assert_eq!(read, keymap);
        // Two actions' keys swapped come back whatever order the lines are in.
        let swapped = Keymap::parse("robot.salvage=KeyR\nrobot.repair=KeyG\n");
        assert_eq!(swapped.label(SALVAGE), "R");
        assert_eq!(swapped.label(REPAIR), "G");
        read.bind(SALVAGE, Stroke::Key(KeyCode::KeyR)).unwrap_err();
        read.bind(JUMP, Stroke::Key(KeyCode::Space)).unwrap();
        read.bind(SALVAGE, Stroke::Key(KeyCode::KeyG)).unwrap();
        read.bind(AIM, Stroke::Mouse(2)).unwrap();
        read.bind(SELF_DESTRUCT, Stroke::Key(KeyCode::Backspace))
            .unwrap();
        assert!(read.is_default());
        assert_eq!(read.text(), None);
        assert_eq!(read.profile(), None);
    }
}
