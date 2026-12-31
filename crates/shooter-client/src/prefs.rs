//! The person's preferences, set in the main menu's Settings ([`crate::menu`], shooter#154): the
//! name, graphics, view and look sensitivity. Each is one small value under
//! its own key, kept where this client keeps such things: natively a file per key in the config
//! directory's `shooter/` (`$XDG_CONFIG_HOME`, else `~/.config`, or `%APPDATA%`; the name in
//! `shooter/name`, as `--name` has always remembered it), in the browser the page's
//! `localStorage` under `shooter.<key>` (the name in `shooter.name`, as the page has always kept
//! it). The active build (shooter#155) is kept here too, under `active`
//! ([`crate::builder::saved::read_active`]), and the rebound controls (shooter#74) under `keys`,
//! a line `action=key` each ([`crate::controls::Keymap`]). A store that cannot be read or written
//! only loses the memory: the defaults play.

use crate::controls::Keymap;
use shooter_sim::Mode;
use shooter_sim::balance::Balance;
use shooter_sim::handling::{Handling, Preset};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// Where preferences are kept, one text value per key.
pub trait PrefStore {
    fn read(&self, key: &str) -> Option<String>;
    /// Sets `key` to `value`, or forgets it for none.
    ///
    /// # Errors
    ///
    /// If the store cannot be written.
    fn write(&self, key: &str, value: Option<&str>) -> Result<(), String>;
}

/// Preferences that last as long as the process (tests, and a client with no config directory).
#[derive(Debug, Default)]
pub struct MemoryPrefs(RefCell<BTreeMap<String, String>>);

impl PrefStore for MemoryPrefs {
    fn read(&self, key: &str) -> Option<String> {
        self.0.borrow().get(key).cloned()
    }
    fn write(&self, key: &str, value: Option<&str>) -> Result<(), String> {
        let mut values = self.0.borrow_mut();
        match value {
            Some(value) => values.insert(key.to_owned(), value.to_owned()),
            None => values.remove(key),
        };
        Ok(())
    }
}

/// Preferences as files in the config directory's `shooter/`, one per key.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug)]
pub struct FilePrefs {
    pub dir: std::path::PathBuf,
}

#[cfg(not(target_arch = "wasm32"))]
impl FilePrefs {
    /// `shooter/` in `$XDG_CONFIG_HOME` (else `~/.config`, or `%APPDATA%` on Windows).
    #[must_use]
    pub fn platform() -> Option<Self> {
        let env = |key| std::env::var_os(key).filter(|value| !value.is_empty());
        let config = env("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| env("HOME").map(|home| std::path::Path::new(&home).join(".config")))
            .or_else(|| env("APPDATA").map(std::path::PathBuf::from))?;
        Some(Self {
            dir: config.join("shooter"),
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl PrefStore for FilePrefs {
    fn read(&self, key: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.join(key)).ok()
    }
    fn write(&self, key: &str, value: Option<&str>) -> Result<(), String> {
        let path = self.dir.join(key);
        match value {
            Some(value) => std::fs::create_dir_all(&self.dir)
                .and_then(|()| std::fs::write(&path, value))
                .map_err(|error| format!("{}: {error}", path.display())),
            None => match std::fs::remove_file(&path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    Err(format!("{}: {error}", path.display()))
                }
                _ => Ok(()),
            },
        }
    }
}

/// Preferences in the page's `localStorage`, under `shooter.<key>`.
#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy, Debug, Default)]
pub struct LocalStoragePrefs;

#[cfg(target_arch = "wasm32")]
impl LocalStoragePrefs {
    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }
}

#[cfg(target_arch = "wasm32")]
impl PrefStore for LocalStoragePrefs {
    fn read(&self, key: &str) -> Option<String> {
        Self::storage()?.get_item(&format!("shooter.{key}")).ok()?
    }
    fn write(&self, key: &str, value: Option<&str>) -> Result<(), String> {
        let storage = Self::storage().ok_or("browser storage is off")?;
        let key = format!("shooter.{key}");
        match value {
            Some(value) => storage.set_item(&key, value),
            None => storage.remove_item(&key),
        }
        .map_err(|_| "can't write browser storage".to_owned())
    }
}

/// This client's store: the page's `localStorage` in the browser, the config directory natively
/// (in memory if there is none).
#[must_use]
pub fn platform() -> Rc<dyn PrefStore> {
    #[cfg(target_arch = "wasm32")]
    {
        Rc::new(LocalStoragePrefs)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        match FilePrefs::platform() {
            Some(files) => Rc::new(files),
            None => Rc::new(MemoryPrefs::default()),
        }
    }
}

/// The look sensitivity's steps, in percent of the normal one.
pub const SENSITIVITY_STEP: u16 = 10;
pub const SENSITIVITY_MIN: u16 = 20;
pub const SENSITIVITY_MAX: u16 = 300;
pub const SENSITIVITY_DEFAULT: u16 = 100;

/// Display choices only. Match rules and tick rate are independent of graphics.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Graphics {
    #[default]
    Standard,
    Balanced,
    Potato,
}

impl Graphics {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Balanced => "Balanced",
            Self::Potato => "Potato",
        }
    }

    /// The next cheaper preset, if there is one.
    pub const fn lower(self) -> Option<Self> {
        match self {
            Self::Standard => Some(Self::Balanced),
            Self::Balanced => Some(Self::Potato),
            Self::Potato => None,
        }
    }

    /// Full-size presets share the same render targets, shaders and screen effects.
    pub const fn full_resolution(self) -> bool {
        matches!(self, Self::Standard | Self::Balanced)
    }

    /// The 3D scene's share of each axis. UI and input stay at window resolution.
    pub const fn render_scale(self) -> f32 {
        if self.full_resolution() {
            1.0
        } else {
            2.0 / 3.0
        }
    }
}

const GRAPHICS: &str = "graphics";
const VIEW: &str = "view";
const FIRST_PERSON: &str = "first-person";
const NAME: &str = "name";
const SENSITIVITY: &str = "sensitivity";
const KEYS: &str = "keys";
const HANDLING: &str = "handling";
const CUSTOM_HANDLING: &str = "custom-handling";
const MODE: &str = "mode";
const BALANCE: &str = "balance";
/// The `handling` key's value while the Custom handling is chosen.
const CUSTOM: &str = "custom";

/// What the person set.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Prefs {
    pub graphics: Graphics,
    /// The person picked [`Self::graphics`] in Settings. Until then it is the default, which a
    /// slow WebGL match lowers for the session ([`crate::app`]) without saving it.
    pub graphics_chosen: bool,
    /// Matches are seen from the robot's eye rather than over its shoulder.
    pub first_person: bool,
    /// The name they play under online ([`shooter_sim::names::sanitize`]d); none: the host
    /// shows "Player N".
    pub name: Option<String>,
    /// The mouse's (and the touch look pad's) look sensitivity, in percent of the normal one.
    pub sensitivity: u16,
    /// The actions rebound in Settings → Controls (shooter#74).
    pub keys: Keymap,
    /// The handling preset the menu's matches are played with (shooter#223).
    pub handling: Preset,
    /// The Custom handling saved from the handling panel ([`crate::tuning`], shooter#223), kept as
    /// its knobs' text under `custom-handling`.
    pub custom: Option<Handling>,
    /// The menu's matches play the Custom handling rather than [`Self::handling`].
    pub custom_chosen: bool,
    /// The mode Practice's matches are played in (shooter#59).
    pub mode: Mode,
    /// The numbers of the matches the person hosts ([`crate::balance`]), kept as their text.
    pub balance: Balance,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            graphics: Graphics::default(),
            graphics_chosen: false,
            first_person: false,
            name: None,
            sensitivity: SENSITIVITY_DEFAULT,
            keys: Keymap::default(),
            handling: Preset::Simulation,
            custom: None,
            custom_chosen: false,
            mode: Mode::Deathmatch,
            balance: Balance::STANDARD,
        }
    }
}

impl Prefs {
    /// What `store` holds; anything missing or unreadable is the default.
    #[must_use]
    pub fn load(store: &dyn PrefStore) -> Self {
        let custom = store
            .read(CUSTOM_HANDLING)
            .and_then(|text| Handling::parse(&text));
        let graphics = match store.read(GRAPHICS).as_deref().map(str::trim) {
            Some("standard") => Some(Graphics::Standard),
            Some("balanced") => Some(Graphics::Balanced),
            Some("potato") => Some(Graphics::Potato),
            _ => None,
        };
        Self {
            graphics: graphics.unwrap_or_default(),
            graphics_chosen: graphics.is_some(),
            first_person: store
                .read(VIEW)
                .is_some_and(|view| view.trim() == FIRST_PERSON),
            name: store
                .read(NAME)
                .and_then(|name| shooter_sim::names::sanitize(&name)),
            sensitivity: store
                .read(SENSITIVITY)
                .and_then(|value| value.trim().parse::<u16>().ok())
                .map_or(SENSITIVITY_DEFAULT, |value| {
                    value.clamp(SENSITIVITY_MIN, SENSITIVITY_MAX)
                }),
            keys: store
                .read(KEYS)
                .map_or_else(Keymap::default, |text| Keymap::parse(&text)),
            handling: store
                .read(HANDLING)
                .and_then(|name| Preset::parse(&name))
                .unwrap_or(Preset::Simulation),
            custom,
            custom_chosen: custom.is_some()
                && store
                    .read(HANDLING)
                    .is_some_and(|name| name.trim() == CUSTOM),
            balance: store
                .read(BALANCE)
                .and_then(|text| Balance::parse(&text).ok())
                .unwrap_or_default(),
            mode: store
                .read(MODE)
                .and_then(|name| Mode::parse(name.trim()))
                .unwrap_or_default(),
        }
    }

    /// Writes every preference to `store`.
    ///
    /// # Errors
    ///
    /// If the store cannot be written.
    pub fn save(&self, store: &dyn PrefStore) -> Result<(), String> {
        store.write(
            GRAPHICS,
            self.graphics_chosen.then_some(match self.graphics {
                Graphics::Standard => "standard",
                Graphics::Balanced => "balanced",
                Graphics::Potato => "potato",
            }),
        )?;
        store.write(VIEW, self.first_person.then_some(FIRST_PERSON))?;
        store.write(NAME, self.name.as_deref())?;
        store.write(KEYS, self.keys.text().as_deref())?;
        let chosen = if self.custom_chosen && self.custom.is_some() {
            Some(CUSTOM)
        } else {
            (self.handling != Preset::Simulation).then_some(self.handling.as_str())
        };
        store.write(HANDLING, chosen)?;
        let custom = self.custom.map(Handling::text);
        store.write(CUSTOM_HANDLING, custom.as_deref())?;
        store.write(
            MODE,
            (self.mode != Mode::Deathmatch).then_some(self.mode.as_str()),
        )?;
        let balance = self.balance.text();
        store.write(BALANCE, (!balance.is_empty()).then_some(balance.as_str()))?;
        let sensitivity = self.sensitivity.to_string();
        store.write(
            SENSITIVITY,
            (self.sensitivity != SENSITIVITY_DEFAULT).then_some(sensitivity.as_str()),
        )
    }

    /// The handling the menu's matches are played with: the Custom one while it is chosen (and
    /// saved), else the chosen preset's (shooter#223).
    #[must_use]
    pub fn match_handling(&self) -> Handling {
        match self.custom {
            Some(custom) if self.custom_chosen => custom,
            _ => self.handling.handling(),
        }
    }

    /// The look sensitivity as a share of the normal one.
    #[must_use]
    pub fn look_share(&self) -> f32 {
        f32::from(self.sensitivity) / 100.0
    }

    /// The sensitivity `steps` steps up (down, negative), within its range.
    pub fn step_sensitivity(&mut self, steps: i32) {
        let value = i32::from(self.sensitivity) + steps * i32::from(SENSITIVITY_STEP);
        self.sensitivity =
            u16::try_from(value.clamp(i32::from(SENSITIVITY_MIN), i32::from(SENSITIVITY_MAX)))
                .unwrap_or(SENSITIVITY_DEFAULT);
    }

    /// Sets the name from what the person typed ([`shooter_sim::names::sanitize`]d; nothing
    /// left of it clears it).
    pub fn set_name(&mut self, typed: &str) {
        self.name = shooter_sim::names::sanitize(typed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphics_lowered_for_a_session_are_not_saved_until_picked() {
        let store = MemoryPrefs::default();
        let mut prefs = Prefs::load(&store);
        prefs.graphics = Graphics::Potato;
        prefs.step_sensitivity(1);
        prefs.save(&store).unwrap();
        let restarted = Prefs::load(&store);
        assert_eq!(restarted.graphics, Graphics::Standard);
        assert!(!restarted.graphics_chosen);
        for graphics in [Graphics::Standard, Graphics::Balanced, Graphics::Potato] {
            prefs.graphics = graphics;
            prefs.graphics_chosen = true;
            prefs.save(&store).unwrap();
            let restarted = Prefs::load(&store);
            assert_eq!(restarted.graphics, graphics);
            assert!(restarted.graphics_chosen);
        }
    }

    #[test]
    fn preferences_come_back_from_their_store_and_default_without_one() {
        let store = MemoryPrefs::default();
        assert_eq!(Prefs::load(&store), Prefs::default());
        let mut prefs = Prefs::default();
        prefs.set_name("  Ada  Lovelace!! ");
        prefs.step_sensitivity(3);
        prefs
            .keys
            .bind(
                crate::controls::SALVAGE,
                crate::controls::Stroke::Key(winit::keyboard::KeyCode::KeyH),
            )
            .unwrap();
        assert_eq!(prefs.name.as_deref(), Some("Ada Lovelace"));
        assert_eq!(prefs.sensitivity, 130);
        prefs.balance = Balance::parse("rail_gun.damage:80,respawn:50").unwrap();
        prefs.save(&store).unwrap();
        assert_eq!(Prefs::load(&store), prefs);
        // The name under the key `--name` and the page have always used.
        assert_eq!(store.read("name").as_deref(), Some("Ada Lovelace"));
        assert_eq!(store.read("keys").as_deref(), Some("robot.salvage=KeyH\n"));
        // Within its range, and cleared back to the default.
        prefs.step_sensitivity(-100);
        assert_eq!(prefs.sensitivity, SENSITIVITY_MIN);
        prefs.step_sensitivity(100);
        assert_eq!(prefs.sensitivity, SENSITIVITY_MAX);
        prefs.set_name("!!!");
        assert_eq!(prefs.name, None);
        store.write("sensitivity", Some("9999")).unwrap();
        assert_eq!(Prefs::load(&store).sensitivity, SENSITIVITY_MAX);
        store.write("sensitivity", Some("fast")).unwrap();
        assert_eq!(Prefs::load(&store).sensitivity, SENSITIVITY_DEFAULT);
    }
}
