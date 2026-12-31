//! The drawn HUD: the weapons and the chassis and energy, as the client's UI items
//! ([`crate::ui`]: rounded rectangles and text in a real font, drawn as the renderer's overlay),
//! the same natively and in the browser.
//!
//! The HUD has no panels: text floats over the scene on a soft shadow, bars are pills on a dark
//! track and the weapons are rounded chips. Pale grey for what matters, muted grey for the rest,
//! olive for mods and ready weapons, orange for the held weapon's key, a refire and a shot's
//! cost, blue for energy and red for what is lost or short. Everything sits in the bottom
//! corners, clear of the reticle; the layout is for 720 lines and scales with the frame's height.
//!
//! The bottom right shows a chip for every weapon copy the build carries (its select key on a
//! badge, the blade's V, its short name and copy number; lost ones red and struck out), each
//! with its own readiness bar (ready, recharging, short of energy: every copy may fire,
//! shooter#127), the held one opaque with an orange badge and glowing for a moment after a
//! switch. Under them the held weapon's name, its refire filling while it recharges, and a line
//! with its mod and, when it cannot fire, why (lost, low energy). The bottom left shows the root
//! chassis' health as a large reading over its bar and under it the robot's resources
//! (shooter#128): its electricity ("power", blue, the share one shot of the held weapon takes
//! marked on its bar) with what it used and made a second, and its fuel (amber) with what its
//! generators burn a second; in red instead, what cannot work (a walk refused for want of power,
//! a generator without fuel) or, muted, that nothing recharges it (no generator). Above them, in
//! teal, field
//! repair ([`repair_panel`], [`crate::repair_menu`]): the quick repair menu while it is open,
//! else the repair under way, else how many parts may be repaired.

pub(crate) mod rear;

pub(crate) mod combat;
use crate::ui::{self, CAP_HEIGHT, Item};
use render_engine::glam::{Vec2, Vec3, Vec4};
use shooter_sim::balance::Balance;
use shooter_sim::energy::{Flow, MILLI, Resource};
use shooter_sim::robot::{BETA, ModId};
use shooter_sim::session::Fighter;
use shooter_sim::{Assembly, Instance, TICK_HZ, Weapon};

/// An sRGB colour (0-255) with alpha as the overlay's linear colour.
pub(crate) fn srgb(hex: u32, alpha: f32) -> Vec4 {
    let channel = |shift: u32| {
        #[allow(clippy::cast_precision_loss)]
        let value = ((hex >> shift) & 0xff) as f32 / 255.0;
        if value <= 0.040_45 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    Vec4::new(channel(16), channel(8), channel(0), alpha)
}

/// The palette: the robot kits' pale grey, graphite and olive, and the orange accent.
pub(crate) mod palette {
    pub const PALE: u32 = 0xE4_E6_E1;
    pub const MUTED: u32 = 0x9A_A0_A3;
    pub const GRAPHITE: u32 = 0x1F_22_25;
    pub const STEEL: u32 = 0x3A_40_45;
    pub const OLIVE: u32 = 0x9C_AA_5C;
    pub const ORANGE: u32 = 0xFF_8A_1F;
    pub const RED: u32 = 0xE0_4A_2F;
    /// Field repair: the menu, the part under repair and its glow on the robot.
    pub const TEAL: u32 = 0x4F_D1_A5;
    /// The electricity in the HUD.
    pub const ENERGY: u32 = 0x5C_C8_FF;
    /// The fuel in the HUD.
    pub const FUEL: u32 = 0xE6_C2_4C;
    /// The control point's teams (shooter#59): Blue and Red.
    pub const BLUE_TEAM: u32 = 0x3F_8C_FF;
    pub const RED_TEAM: u32 = 0xF0_4F_3A;
    /// Behind the HUD's text and bars: a drop shadow and the empty part of a bar.
    pub const SHADOW: u32 = 0x0B_0D_0F;
}
use crate::repair_menu::{Entry, RepairView};
use palette::{ENERGY, FUEL, GRAPHITE, MUTED, OLIVE, ORANGE, PALE, RED, SHADOW, TEAL};

/// A weapon's name on the HUD.
#[must_use]
pub const fn weapon_name(weapon: Weapon) -> &'static str {
    match weapon {
        Weapon::EnergyRifle => "SMG",
        Weapon::RailGun => "Rail gun",
        Weapon::RocketLauncher => "Bazooka",
        Weapon::Grapple => "Magnet",
        Weapon::EnergyBlade => "Energy blade",
        Weapon::Shotgun => "Double barrel",
        Weapon::PumpGun => "Pump gun",
        Weapon::AcidSprayer => "Acid sprayer",
        Weapon::OilSprayer => "Oil sprayer",
        Weapon::Laser => "Laser",
        Weapon::Flamethrower => "Flamethrower",
    }
}

/// A weapon copy's name in `build`: its weapon's, numbered among its copies when `build` mounts
/// that weapon more than once ("Rail gun 2/2", shooter#125).
#[must_use]
pub fn copy_name(build: &Assembly, instance: Instance) -> String {
    let name = blade_name(build, instance).unwrap_or(weapon_name(instance.weapon));
    match BETA.copy(build, instance) {
        Some((number, of)) if of > 1 => format!("{name} {number}/{of}"),
        _ => name.to_owned(),
    }
}

/// What one activation of `instance` takes (milli-units).
fn activation_cost(
    build: &Assembly,
    tuning: shooter_sim::robot::Tuning,
    instance: Instance,
    balance: &Balance,
) -> u32 {
    match instance.weapon {
        Weapon::EnergyBlade => {
            let edge = shooter_sim::melee::edge(build, instance.part);
            balance.cost(instance.weapon, edge.energy)
        }
        weapon => tuning.energy(weapon),
    }
}

/// A sword's name in `build`: it shares the blade's weapon ([`shooter_sim::melee::edge`]).
fn blade_name(build: &Assembly, instance: Instance) -> Option<&'static str> {
    let part = build.part(instance.part)?;
    (part.kind == shooter_sim::robot::parts::ENERGY_SWORD.id).then_some("Energy sword")
}

/// A weapon mod's name, from its catalog key.
#[must_use]
pub fn mod_name(id: ModId) -> &'static str {
    match BETA.modification(id).map(|modification| modification.key) {
        Some("mod.reflex") => "Reflex 1.5x",
        Some("mod.survey") => "Survey 4x",
        Some("mod.rapid-cycler") => "rapid cycler",
        Some("mod.overcharger") => "overcharger",
        Some("mod.long-barrel") => "long barrel",
        Some("mod.efficiency-coil") => "efficiency coil",
        _ => "mod",
    }
}

/// The key that selects `weapon`: its digit, V for the blade, or F for the grapple module.
fn key_label(weapon: Weapon) -> String {
    match weapon {
        Weapon::EnergyBlade => "V".to_owned(),
        Weapon::Grapple => "F".to_owned(),
        _ => Weapon::ROTATION
            .iter()
            .position(|held| *held == weapon)
            .map_or_else(String::new, |index| (index + 1).to_string()),
    }
}

/// A weapon's short name on its HUD chip.
const fn short_name(weapon: Weapon) -> &'static str {
    match weapon {
        Weapon::EnergyRifle => "SMG",
        Weapon::RailGun => "Rail",
        Weapon::RocketLauncher => "Bazooka",
        Weapon::Grapple => "Magnet",
        Weapon::EnergyBlade => "Blade",
        Weapon::Shotgun => "Double barrel",
        Weapon::PumpGun => "Pump gun",
        Weapon::AcidSprayer => "Acid sprayer",
        Weapon::OilSprayer => "Oil sprayer",
        Weapon::Laser => "Laser",
        Weapon::Flamethrower => "Flamer",
    }
}

/// The UI's items ([`crate::ui`]) in layout units (720 lines high), scaled to the frame; shapes
/// snapped to whole pixels. Text is set in capitals, a font `cell` the seventh of its cap height
/// (the layout's unit for text sizes).
pub(crate) struct Painter {
    pub(crate) quads: Vec<Item>,
    pub(crate) scale: f32,
}

/// A text's cap height in cells.
const CAP_CELLS: f32 = 6.0;

/// The font size, in layout units, of text `cell` units a cell: six cells its cap height,
/// centred in a line box seven cells high (the layout's unit for text).
fn font_size(cell: f32) -> f32 {
    CAP_CELLS * cell / CAP_HEIGHT
}

impl Painter {
    pub(crate) fn rect(&mut self, x: f32, y: f32, width: f32, height: f32, color: Vec4) {
        self.round_rect(x, y, width, height, 0.0, color);
    }

    /// A rectangle with its corners rounded to `radius` units.
    pub(crate) fn round_rect(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        radius: f32,
        color: Vec4,
    ) {
        if width <= 0.0 || height <= 0.0 || color.w <= 0.0 {
            return;
        }
        let snap = |value: f32| (value * self.scale).round();
        let (left, top) = (snap(x), snap(y));
        let size = Vec2::new(
            (snap(x + width) - left).max(1.0),
            (snap(y + height) - top).max(1.0),
        );
        self.quads.push(Item::Rect {
            position: Vec2::new(left, top),
            size,
            radius: radius * self.scale,
            color,
        });
    }

    /// A pill: a bar with fully rounded ends, `share` of it filled with `fill` over `track`.
    pub(crate) fn pill(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        share: f32,
        (track, fill): (Vec4, Vec4),
    ) {
        let radius = height / 2.0;
        self.round_rect(x, y, width, height, radius, track);
        let filled = width * share.clamp(0.0, 1.0);
        if filled > 0.0 {
            self.round_rect(x, y, filled.max(height), height, radius, fill);
        }
    }

    /// A rectangle's outline, `line` thick.
    pub(crate) fn frame(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        line: f32,
        color: Vec4,
    ) {
        self.rect(x, y, width, line, color);
        self.rect(x, y + height - line, width, line, color);
        self.rect(x, y + line, line, height - 2.0 * line, color);
        self.rect(x + width - line, y + line, line, height - 2.0 * line, color);
    }

    /// `text` in capitals in a line box `7 × cell` units high from `y`, left-aligned at `x`;
    /// its width.
    pub(crate) fn text(&mut self, x: f32, y: f32, cell: f32, text: &str, color: Vec4) -> f32 {
        let cell = self.snap_cell(cell);
        let upper = text.to_uppercase();
        let baseline = y + (7.0 + CAP_CELLS) / 2.0 * cell;
        let pen = Vec2::new(x * self.scale, (baseline * self.scale).round());
        self.quads
            .extend(ui::glyphs(&upper, pen, font_size(cell) * self.scale, color));
        text_width(text, cell)
    }

    /// [`Self::text`] as it is written, not in capitals: for sentences.
    pub(crate) fn prose(&mut self, x: f32, y: f32, cell: f32, text: &str, color: Vec4) {
        let cell = self.snap_cell(cell);
        let baseline = y + (7.0 + CAP_CELLS) / 2.0 * cell;
        let pen = Vec2::new(x * self.scale, (baseline * self.scale).round());
        self.quads
            .extend(ui::glyphs(text, pen, font_size(cell) * self.scale, color));
    }

    /// `text` right-aligned to `right`.
    pub(crate) fn text_right(&mut self, right: f32, y: f32, cell: f32, text: &str, color: Vec4) {
        let width = text_width(text, self.snap_cell(cell));
        self.text(right - width, y, cell, text, color);
    }

    /// `text` over a soft shadow one pixel down and right, legible on any part of the scene
    /// without a panel; its width.
    pub(crate) fn label(&mut self, x: f32, y: f32, cell: f32, text: &str, color: Vec4) -> f32 {
        let offset = 1.0 / self.scale;
        let shadow = srgb(SHADOW, 0.55 * color.w);
        self.text(x + offset, y + offset, cell, text, shadow);
        self.text(x, y, cell, text, color)
    }

    /// [`Self::label`] right-aligned to `right`; its width.
    pub(crate) fn label_right(
        &mut self,
        right: f32,
        y: f32,
        cell: f32,
        text: &str,
        color: Vec4,
    ) -> f32 {
        let width = text_width(text, self.snap_cell(cell));
        self.label(right - width, y, cell, text, color)
    }

    /// A text cell as a whole number of pixels (even text sizes at any height), back in units.
    pub(crate) fn snap_cell(&self, cell: f32) -> f32 {
        (cell * self.scale * 2.0).round().max(1.0) / (2.0 * self.scale)
    }
}

/// `text`'s width in units, set in capitals at `cell` units a cell.
pub(crate) fn text_width(text: &str, cell: f32) -> f32 {
    ui::advance(&text.to_uppercase(), font_size(cell))
}

/// `text`'s width in units as [`Painter::prose`] sets it.
pub(crate) fn prose_width(text: &str, cell: f32) -> f32 {
    ui::advance(text, font_size(cell))
}

/// One weapon copy the build mounts, as the HUD lists it (shooter#125), with its own readiness
/// (shooter#127: every copy may fire, not only the held one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mounted {
    pub load: shooter_sim::weapons::Load,
    pub instance: Instance,
    /// A blade that is an energy sword.
    pub sword: bool,
    /// It is still on the robot.
    pub armed: bool,
    /// Which copy of its weapon it is and how many the build mounts (`(1, 1)` for a weapon
    /// mounted once).
    pub copy: (u8, u8),
    /// Ticks until it may fire again: its own refire, its family's salvo spacing, a swing's
    /// lockout ([`shooter_sim::weapons::Arsenal::cooldown_of`]).
    pub cooldown: u32,
    /// Length of the current firing interval, including reload or heat lockout.
    pub refire: u32,
    /// Milli-units one activation costs (a tick, for the continuous ones).
    pub cost: u32,
    /// The rounds left of the ammunition it is fed (shooter#185); `None` when no ammunition is required.
    pub rounds: Option<u16>,
}

impl Mounted {
    /// Its number among its weapon's copies, `"1/2"`, or nothing for a weapon mounted once.
    #[must_use]
    pub fn number(&self) -> Option<String> {
        let (number, of) = self.copy;
        (of > 1).then(|| format!("{number}/{of}"))
    }

    /// How ready it is to fire with what `vitals` holds of its resource (the flamethrower's
    /// fuel, the rest's electricity, shooter#130): lost, short of it, recovering (with the share
    /// of its refire already over) or ready.
    #[must_use]
    pub fn readiness(&self, vitals: &Vitals) -> Readiness {
        if !self.armed {
            Readiness::Lost
        } else if vitals.stock(self.instance.weapon.resource()) < self.cost
            || self.rounds == Some(0)
        {
            Readiness::LowEnergy
        } else if self.cooldown > 0 {
            #[allow(clippy::cast_precision_loss)]
            let over = 1.0 - self.cooldown as f32 / self.refire.max(self.cooldown).max(1) as f32;
            Readiness::Recharging(over)
        } else {
            Readiness::Ready
        }
    }
}

/// A weapon copy's readiness ([`Mounted::readiness`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Readiness {
    Lost,
    LowEnergy,
    /// The share of its refire already over (0..1).
    Recharging(f32),
    Ready,
}

/// What the drawn HUD shows of the local fighter this frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Vitals {
    pub load: shooter_sim::weapons::Load,
    /// The weapon copy held.
    pub held: Instance,
    /// Ticks until the held weapon may fire.
    pub cooldown: u32,
    /// Every weapon copy the build mounts, in part ID order, and whether it still has it.
    pub carried: Vec<Mounted>,
    pub held_mod: Option<ModId>,
    /// Milli-units one activation of the held weapon costs (a tick, for the continuous ones).
    pub cost: u32,
    /// Whether the held weapon fires every tick the trigger is held (laser, flamethrower).
    pub continuous: bool,
    /// Its electricity and storage (milli-units).
    pub energy: u32,
    pub capacity: u32,
    /// Its fuel and its tanks' storage (milli-units).
    pub fuel: u32,
    pub fuel_capacity: u32,
    /// The fuel its connected generators may burn a tick (none: nothing recharges it).
    pub burn: u32,
    /// What its locomotion runs on (shooter#130): electricity, fuel through an engine, or
    /// nothing (a combustion chassis without an engine).
    pub drive: Option<Resource>,
    /// What its resources did in the last tick: used, made, burned, a refused walk.
    pub flow: Flow,
    pub chassis: u16,
    pub chassis_whole: u16,
}

/// A gun on the touch controls.
pub struct Card {
    /// Its place in [`Weapon::ROTATION`].
    pub place: usize,
    pub name: String,
    pub ammo: Option<String>,
    pub held: bool,
    pub armed: bool,
}

impl Vitals {
    /// Every gun it mounts, in rotation order.
    #[must_use]
    pub fn cards(&self) -> Vec<Card> {
        let mut cards: Vec<Card> = self
            .carried
            .iter()
            .filter_map(|mounted| {
                let weapon = mounted.instance.weapon;
                let place = Weapon::ROTATION.iter().position(|held| *held == weapon)?;
                let name = short_name(weapon);
                let split = |loaded: u16, rest: u16| format!("{loaded} / {rest}");
                Some(Card {
                    place,
                    name: match mounted.number() {
                        Some(number) => format!("{name} {number}"),
                        None => name.to_owned(),
                    },
                    ammo: mounted.rounds.map(|rounds| match weapon {
                        Weapon::EnergyRifle => {
                            split(mounted.load.loaded(rounds).into(), smg_reserve(self))
                        }
                        Weapon::Shotgun => split(rounds.min(2), rounds - rounds.min(2)),
                        Weapon::PumpGun => {
                            let drum = mounted.load.drum_rounds(rounds);
                            split(drum, rounds - drum)
                        }
                        _ => rounds.to_string(),
                    }),
                    held: mounted.instance == self.held,
                    armed: mounted.armed,
                })
            })
            .collect();
        cards.sort_by_key(|card| card.place);
        cards
    }

    /// The local fighter's, as it stands at `tick`.
    #[must_use]
    pub fn of(fighter: &Fighter, tick: u32) -> Self {
        Self::balanced(fighter, tick, &Balance::STANDARD)
    }

    /// [`Self::of`] in a match with `balance`.
    #[must_use]
    pub fn balanced(fighter: &Fighter, tick: u32, balance: &Balance) -> Self {
        let build = &fighter.build;
        let held = fighter.arsenal.held;
        let tuning = fighter.balanced_tuning(held, balance);
        let armed = fighter.instances();
        let loads = fighter.arsenal.loads_at(tick);
        let carried = BETA
            .weapons(build)
            .map(|instance| {
                let tuning = fighter.balanced_tuning(instance, balance);
                let arsenal = &fighter.arsenal;
                Mounted {
                    load: loads.get(instance.part),
                    instance,
                    sword: blade_name(build, instance).is_some(),
                    armed: armed.contains(&instance),
                    copy: BETA.copy(build, instance).unwrap_or((1, 1)),
                    cooldown: match instance.weapon {
                        Weapon::Grapple => arsenal.grapple_cooldown(tick),
                        Weapon::EnergyBlade => arsenal.blade_cooldown(tick),
                        _ => arsenal.cooldown_of(instance, tick),
                    },
                    refire: match loads.get(instance.part) {
                        shooter_sim::weapons::Load::Refilling { missing, .. } => {
                            u32::from(missing) * 30
                        }
                        shooter_sim::weapons::Load::Flushing(_) => 300,
                        shooter_sim::weapons::Load::Reloading(_) => {
                            u32::from(shooter_sim::weapons::RELOAD_TICKS)
                        }
                        shooter_sim::weapons::Load::Laser { locked: true, .. } => u32::from(
                            shooter_sim::weapons::laser_cooldown(shooter_sim::weapons::LASER_LIMIT),
                        ),
                        _ => tuning.refire_ticks(instance.weapon),
                    },
                    cost: activation_cost(build, tuning, instance, balance),
                    rounds: shooter_sim::ammo::feeds(build, instance.part)
                        .map(|ammo| fighter.ammo[ammo.index()]),
                }
            })
            .collect();
        Self {
            held,
            load: loads.get(held.part),
            cooldown: fighter.arsenal.cooldown(tick),
            carried,
            held_mod: BETA.mod_at(build, held.part),
            cost: activation_cost(build, tuning, held, balance),
            continuous: tuning.refire_ticks(held.weapon) <= 1,
            energy: fighter.energy,
            capacity: fighter.pool().capacity,
            fuel: fighter.fuel,
            fuel_capacity: fighter.pool().fuel,
            burn: fighter.pool().burn,
            drive: fighter.pool().drive(),
            flow: fighter.flow,
            chassis: fighter.chassis_health(),
            chassis_whole: shooter_sim::damage::PartDamage::fresh(build).chassis_health(build),
        }
    }

    /// What it holds of `resource` (milli-units).
    #[must_use]
    pub const fn stock(&self, resource: Resource) -> u32 {
        match resource {
            Resource::Electricity => self.energy,
            Resource::Fuel => self.fuel,
        }
    }

    /// The resource the held weapon runs on.
    #[must_use]
    pub const fn resource(&self) -> Resource {
        self.held.weapon.resource()
    }

    /// Whether it holds less of the held weapon's resource than an activation costs.
    #[must_use]
    pub const fn short(&self) -> bool {
        self.stock(self.resource()) < self.cost
    }

    /// The held copy as listed, if the build mounts it.
    fn held(&self) -> Option<&Mounted> {
        self.carried
            .iter()
            .find(|mounted| mounted.instance == self.held)
    }

    fn armed(&self) -> bool {
        self.held().is_some_and(|mounted| mounted.armed)
    }

    /// The held weapon's name, with its copy's number when the build mounts it more than once:
    /// "Rail gun 2/2".
    #[must_use]
    pub fn held_name(&self) -> String {
        let name = weapon_name(self.held.weapon);
        match self.held().and_then(Mounted::number) {
            Some(number) => format!("{name} {number}"),
            None => name.to_owned(),
        }
    }
}

/// How long a switch's highlight lasts (seconds).
const SWITCH_SECONDS: f32 = 0.4;

/// The drawn HUD's state between frames: the switch highlight and the cooldown's length.
#[derive(Debug, Default)]
pub struct Overlay {
    /// On a touch device, the screen's left inset (layout units): the page shows the guns, and
    /// the vitals leave the bottom corner to the thumb.
    pub(crate) touch: Option<f32>,
    pub(crate) paired: bool,
    pub(crate) can_toggle: bool,
    hit_left: f32,
    pub(crate) aim: Option<Vec2>,
    pub(crate) loss: Option<(&'static str, usize, f32)>,
    held: Option<Instance>,
    since_switch: f32,
    /// The longest cooldown since the held weapon was last ready: what the refire bar fills.
    period: u32,
    last_cooldown: u32,
    /// The electricity used and made and the fuel burned a second, smoothed over the last
    /// half second or so (units a second): the HUD's consumption readings.
    rates: Rates,
}

/// Resource rates a second ([`Overlay::rates`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rates {
    pub used: f32,
    pub made: f32,
    pub burned: f32,
}

/// How long the consumption readings take to follow a change (seconds).
const RATE_SECONDS: f32 = 0.5;

impl Rates {
    /// The rates moved toward `flow` (a tick's amounts) over `seconds`.
    fn follow(&mut self, flow: Flow, seconds: f32) {
        #[allow(clippy::cast_precision_loss)]
        let per_second = |amount: u32| amount as f32 * f32::from(TICK_HZ) / MILLI as f32;
        let step = (seconds / RATE_SECONDS).clamp(0.0, 1.0);
        self.used += (per_second(flow.used) - self.used) * step;
        self.made += (per_second(flow.made) - self.made) * step;
        // Every fuel the tick burned: the generators', an engine's and a flamethrower's.
        self.burned += (per_second(flow.burned + flow.fueled) - self.burned) * step;
    }
}

/// Layout units (the frame is 720 high in them).
const MARGIN: f32 = 28.0;
const BOTTOM: f32 = 720.0 - MARGIN;
/// The chassis and energy bars' width.
const BAR_WIDTH: f32 = 240.0;
/// The top of the bottom left block (the chassis reading): the repair panel sits above it.
const VITALS_TOP: f32 = BOTTOM - 86.0;
/// Where that block starts on a touch device.
const TOUCH_VITALS_TOP: f32 = 12.0;
/// The held weapon's name, its cap top.
const NAME_TOP: f32 = BOTTOM - 46.0;
/// The weapon chips: their height, the gap between them and their top.
const CHIP_HEIGHT: f32 = 28.0;
const CHIP_GAP: f32 = 6.0;
const CHIPS_TOP: f32 = NAME_TOP - 16.0 - CHIP_HEIGHT;
/// A chip's key badge and its padding.
const BADGE: f32 = 16.0;
const CHIP_PAD: f32 = 6.0;
/// The chips' text size (a cell, layout units), the small text's elsewhere.
const SMALL: f32 = 1.85;
/// The held weapon's name and the chassis reading (cells).
const NAME: f32 = 3.5;
const READING: f32 = 4.6;
const KEY: f32 = 1.6;
/// The refire bar under the held weapon's name.
const REFIRE_WIDTH: f32 = 180.0;
/// The track under every bar.
fn track() -> Vec4 {
    srgb(SHADOW, 0.5)
}

impl Overlay {
    pub(crate) fn record_loss(&mut self, label: &'static str) {
        self.loss = Some(match self.loss {
            Some((first, count, time)) if time > 1.6 => (first, count + 1, time),
            _ => (label, 1, 1.8),
        });
    }

    pub(crate) fn confirm_hit(&mut self) {
        self.hit_left = 0.135;
    }
    /// The UI items for a `width`×`height` frame `seconds` after the last; nothing while the
    /// local fighter is not alive.
    pub fn draw(
        &mut self,
        vitals: Option<&Vitals>,
        width: u32,
        height: u32,
        seconds: f32,
    ) -> Vec<Item> {
        let Some(vitals) = vitals else {
            self.held = None;
            self.hit_left = 0.;
            self.loss = None;
            return Vec::new();
        };
        if self.held != Some(vitals.held) {
            // The first frame of a life is no switch.
            self.since_switch = if self.held.is_some() {
                0.0
            } else {
                SWITCH_SECONDS
            };
            self.held = Some(vitals.held);
        } else {
            self.since_switch += seconds;
        }
        if vitals.cooldown == 0 {
            self.period = 0;
        } else if vitals.cooldown > self.last_cooldown {
            self.period = self.period.max(vitals.cooldown);
        }
        self.last_cooldown = vitals.cooldown;
        self.rates.follow(vitals.flow, seconds);
        #[allow(clippy::cast_precision_loss)]
        let (width, height) = (width as f32, height as f32);
        let scale = height / 720.0;
        let mut painter = Painter {
            quads: Vec::with_capacity(256),
            scale,
        };
        let right = width / scale - MARGIN;
        if let Some((name, count, time)) = self.loss {
            let line = if count == 1 {
                format!("Lost {name}")
            } else {
                format!("Lost {name} +{}", count - 1)
            };
            let x = (width / scale - text_width(&line, painter.snap_cell(SMALL))) * 0.5;
            painter.text(x, 476., SMALL, &line, srgb(0xff985b, (time * 4.).min(1.)));
            self.loss = (time > seconds).then_some((name, count, time - seconds));
        }
        if self.hit_left > 0. {
            let at = self.aim.unwrap_or(Vec2::new(width, height) * 0.5) / scale;
            let fade = self.hit_left / 0.135;
            let gap = 8. + 5. * fade;
            for x in [-1., 1.] {
                for y in [-1., 1.] {
                    for i in 0..6u16 {
                        let offset = gap + f32::from(i);
                        painter.rect(
                            at.x + x * offset - 1.,
                            at.y + y * offset - 1.,
                            2.,
                            2.,
                            srgb(0xffbe66, fade),
                        );
                    }
                }
            }
            self.hit_left = (self.hit_left - seconds).max(0.);
        }
        if let Some(inset) = self.touch {
            let first = painter.quads.len();
            bars(&mut painter, vitals, self.rates, MARGIN + inset);
            for item in &mut painter.quads[first..] {
                item.shift(Vec2::new(0., TOUCH_VITALS_TOP - VITALS_TOP) * scale);
            }
            return painter.quads;
        }
        let pair = self.paired.then(|| mouse_pair(vitals));
        chips(
            &mut painter,
            vitals,
            right,
            self.highlight(),
            pair.as_deref(),
        );
        if self.can_toggle {
            let (x, y, mode, next) = if self.paired {
                (right - 356., NAME_TOP - 32., "DUAL", "SINGLE")
            } else {
                (right - 159., CHIPS_TOP - 21., "SINGLE", "DUAL")
            };
            painter.round_rect(x, y - 3., 159., 19., 4., srgb(GRAPHITE, 0.87));
            painter.text(x + 7., y, SMALL, mode, srgb(PALE, 1.));
            painter.round_rect(x + 68., y - 1., 16., 15., 3., srgb(OLIVE, 1.));
            painter.text(x + 73., y + 1., KEY, "Z", srgb(GRAPHITE, 1.));
            painter.text(x + 92., y, SMALL, next, srgb(PALE, 0.8));
        }
        if let Some(pair) = pair {
            dual_readouts(&mut painter, vitals, right, &pair);
        } else {
            self.held_weapon(&mut painter, vitals, right);
        }
        bars(&mut painter, vitals, self.rates, MARGIN);
        painter.quads
    }

    /// The switch highlight left, 1 at the switch and 0 once it is over.
    fn highlight(&self) -> f32 {
        (1.0 - self.since_switch / SWITCH_SECONDS).clamp(0.0, 1.0)
    }

    /// The held weapon, right-aligned to `right`: its name, the refire bar while it recharges,
    /// and a line with its mod and what keeps it from firing (nothing when it is ready).
    fn held_weapon(&self, painter: &mut Painter, vitals: &Vitals, right: f32) {
        let armed = vitals.armed();
        let short = vitals.short();
        let rounds = vitals.held().and_then(|m| m.rounds).unwrap_or(0);
        let (heat, locked) = vitals.load.heat();
        let mut name = vitals.held_name();
        if armed && vitals.held.weapon == Weapon::EnergyRifle {
            let n = vitals.load.loaded(rounds);
            name = format!("{name}  {n} / {}", smg_reserve(vitals));
        } else if armed && vitals.held.weapon == Weapon::Shotgun {
            let n = rounds.min(2);
            name = format!("{name}  {n} / {}", rounds - n);
        } else if armed && vitals.held.weapon == Weapon::PumpGun {
            let n = vitals.load.drum_rounds(rounds);
            name = format!("{name}  {n} / {}", rounds - n);
        } else if armed && matches!(vitals.held.weapon, Weapon::AcidSprayer | Weapon::OilSprayer) {
            name = format!("{name}  {:.0}%", vitals.load.tank_fill() * 100.);
        }
        painter.label_right(
            right,
            NAME_TOP,
            NAME,
            &name,
            srgb(if armed { PALE } else { MUTED }, 1.0),
        );
        let line = NAME_TOP + 7.0 * painter.snap_cell(NAME) + 6.0;
        if armed && vitals.held.weapon == Weapon::Laser {
            let fill = f32::from(heat) / f32::from(shooter_sim::weapons::LASER_LIMIT);
            painter.pill(
                right - REFIRE_WIDTH,
                line - 6.,
                REFIRE_WIDTH,
                3.,
                fill,
                (
                    track(),
                    srgb(if locked || fill > 0.8 { RED } else { ORANGE }, 1.),
                ),
            );
        } else if armed && !short && vitals.cooldown > 0 && self.period > 0 {
            #[allow(clippy::cast_precision_loss)]
            let over = 1.0 - vitals.cooldown as f32 / self.period as f32;
            painter.pill(
                right - REFIRE_WIDTH,
                line - 6.0,
                REFIRE_WIDTH,
                3.0,
                over,
                (track(), srgb(ORANGE, 1.0)),
            );
        }
        let state = if !armed {
            Some(("lost", RED))
        } else if vitals.held.weapon == Weapon::EnergyRifle && rounds == 0 {
            Some(("empty", RED))
        } else if matches!(
            vitals.load,
            shooter_sim::weapons::Load::Reloading(_)
                | shooter_sim::weapons::Load::Refilling { .. }
                | shooter_sim::weapons::Load::Flushing(_)
        ) {
            Some(("reloading", ORANGE))
        } else if locked {
            Some(("cooling", RED))
        } else if short {
            Some(("low energy", RED))
        } else {
            None
        };
        let mut at = right;
        if let Some((label, color)) = state {
            at -= painter.label_right(at, line, SMALL, label, srgb(color, 1.0)) + 14.0;
        }
        if let Some(id) = vitals.held_mod {
            painter.label_right(at, line, SMALL, mod_name(id), srgb(OLIVE, 1.0));
        }
    }
}

/// A chip's text: the weapon's short name, numbered among its copies.
fn chip_name(mounted: &Mounted) -> String {
    let name = if mounted.sword {
        "Sword"
    } else {
        short_name(mounted.instance.weapon)
    };
    let name = match mounted.number() {
        Some(number) => format!("{name} {number}"),
        None => name.to_owned(),
    };
    // A fed weapon shows the rounds left of its ammunition (shooter#185).
    match mounted.rounds {
        Some(rounds) if mounted.instance.weapon == Weapon::EnergyRifle => {
            format!("{name} ({})", mounted.load.loaded(rounds))
        }
        Some(rounds) => format!("{name} ({rounds})"),
        None => name,
    }
}

/// Use the same live rotation as the input bindings, including after a part is lost.
fn mouse_pair(vitals: &Vitals) -> Vec<Instance> {
    let armed: Vec<_> = vitals
        .carried
        .iter()
        .filter(|m| m.armed)
        .map(|m| m.instance)
        .collect();
    shooter_sim::weapons::holdable(&armed)
        .into_iter()
        .filter(|g| g.weapon.gun())
        .take(2)
        .collect()
}

fn smg_reserve(vitals: &Vitals) -> u16 {
    let rifles = vitals
        .carried
        .iter()
        .filter(|m| m.armed && m.instance.weapon == Weapon::EnergyRifle);
    let total = rifles.clone().find_map(|m| m.rounds).unwrap_or_default();
    let loaded = rifles.map(|m| u16::from(m.load.loaded(total))).sum();
    total.saturating_sub(loaded)
}

fn dual_readouts(painter: &mut Painter, vitals: &Vitals, right: f32, pair: &[Instance]) {
    use shooter_sim::weapons::{LASER_LIMIT, Load, RELOAD_TICKS, RIFLE_MAG};
    let width = 174.;
    if pair.iter().any(|g| g.weapon == Weapon::EnergyRifle) {
        painter.label_right(
            right,
            NAME_TOP - 32.,
            SMALL,
            &format!("Reserve  {}", smg_reserve(vitals)),
            srgb(PALE, 1.),
        );
    }
    for ((x, key), gun) in [(right - 2. * width - 8., "LMB"), (right - width, "RMB")]
        .into_iter()
        .zip([pair.first(), pair.get(1)])
    {
        let y = NAME_TOP - 12.;
        painter.round_rect(x, y, width, 58., 8., srgb(GRAPHITE, 0.89));
        let Some(m) = vitals.carried.iter().find(|m| Some(&m.instance) == gun) else {
            painter.text(
                x + 12.,
                y + 20.,
                SMALL,
                &format!("{key}   Unbound"),
                srgb(MUTED, 1.),
            );
            continue;
        };
        let weapon = m.instance.weapon;
        let ready = m.readiness(vitals);
        let (value, fill, tone) = match (m.load, ready) {
            (Load::Refilling { missing, left }, _) => (
                "Reload".into(),
                1. - f32::from(left) / f32::from(missing * 30),
                ORANGE,
            ),
            (Load::Flushing(left), _) => ("Refill".into(), 1. - f32::from(left) / 300., ORANGE),
            _ if matches!(weapon, Weapon::AcidSprayer | Weapon::OilSprayer) => {
                let fill = m.load.tank_fill();
                (format!("{:.0}%", fill * 100.), fill, PALE)
            }
            _ if weapon == Weapon::PumpGun => {
                let left = m.load.drum_rounds(m.rounds.unwrap_or(0));
                (format!("{left}/8"), f32::from(left) / 8., PALE)
            }
            (Load::Reloading(left), _) if m.rounds != Some(0) => (
                "Reload".into(),
                1. - f32::from(left) / f32::from(RELOAD_TICKS),
                ORANGE,
            ),
            (Load::Laser { heat, locked: true }, _) => (
                "Cooling".into(),
                f32::from(heat) / f32::from(LASER_LIMIT),
                RED,
            ),
            (_, Readiness::LowEnergy) => (
                if m.rounds == Some(0) { "Empty" } else { "Low" }.into(),
                0.,
                RED,
            ),
            _ if weapon == Weapon::Shotgun => {
                let n = m.rounds.unwrap_or(0).min(2);
                (
                    format!("{n}/2"),
                    f32::from(n) / 2.,
                    if n == 1 { ORANGE } else { PALE },
                )
            }
            _ if weapon == Weapon::EnergyRifle => {
                let n = m.load.loaded(m.rounds.unwrap_or(0));
                (
                    format!("{n:02}/{RIFLE_MAG}"),
                    f32::from(n) / f32::from(RIFLE_MAG),
                    if n <= 4 { ORANGE } else { PALE },
                )
            }
            _ if weapon == Weapon::Laser => {
                let heat = f32::from(m.load.heat().0) / f32::from(LASER_LIMIT);
                (
                    format!("{:.0}%", 100. * heat),
                    heat,
                    if heat > 0.8 { RED } else { ORANGE },
                )
            }
            _ => (
                m.rounds.map_or_else(
                    || {
                        if matches!(ready, Readiness::Recharging(_)) {
                            "Cycle"
                        } else {
                            "Ready"
                        }
                        .into()
                    },
                    |n| n.to_string(),
                ),
                if let Readiness::Recharging(over) = ready {
                    over
                } else {
                    1.
                },
                PALE,
            ),
        };
        painter.text(x + 10., y + 8., KEY, key, srgb(ORANGE, 1.));
        painter.text(x + 10., y + 25., SMALL, short_name(weapon), srgb(PALE, 1.));
        painter.label_right(x + width - 10., y + 17., 2.55, &value, srgb(tone, 1.));
        painter.pill(
            x + 10.,
            y + 46.,
            width - 20.,
            4.,
            fill,
            (track(), srgb(tone, 1.)),
        );
    }
}

/// The carried weapon copies as rounded chips in a row ending at `right`: each its key on a
/// badge, its short name (numbered when the build mounts its weapon more than once, shooter#125)
/// and its own readiness along its foot (shooter#127: every copy may fire, held or not): olive
/// when ready, the refire filling orange, red when the pool cannot pay it. The held one is
/// opaque with an orange badge and glows for a moment after a switch; lost ones are red and
/// struck out.
fn chips(
    painter: &mut Painter,
    vitals: &Vitals,
    right: f32,
    flash: f32,
    pair: Option<&[Instance]>,
) {
    // The guns in rotation order (copies by part), then the blade and the grapple module (on
    // their own keys).
    let mut order: Vec<Mounted> = vitals.carried.clone();
    let paired = pair.is_some();
    if let Some(pair) = pair {
        order.retain(|m| !pair.contains(&m.instance));
    }
    order.sort_by_key(|mounted| {
        let weapon = mounted.instance.weapon;
        let place = Weapon::ROTATION
            .iter()
            .position(|held| *held == weapon)
            .unwrap_or(match weapon {
                Weapon::EnergyBlade => usize::MAX - 1,
                _ => usize::MAX,
            });
        (place, mounted.instance.part)
    });
    let cell = painter.snap_cell(SMALL);
    let widths: Vec<f32> = order
        .iter()
        .map(|mounted| {
            CHIP_PAD + BADGE + CHIP_PAD + text_width(&chip_name(mounted), cell) + CHIP_PAD + 2.0
        })
        .collect();
    #[allow(clippy::cast_precision_loss)]
    let total = widths.iter().sum::<f32>() + (widths.len().max(1) - 1) as f32 * CHIP_GAP;
    let (mut x, y) = (
        right - total,
        if paired { CHIPS_TOP - 24. } else { CHIPS_TOP },
    );

    for (mounted, width) in order.iter().zip(widths) {
        let (weapon, armed) = (mounted.instance.weapon, mounted.armed);
        let held = !paired && mounted.instance == vitals.held;
        if held && flash > 0.0 {
            painter.round_rect(
                x - 4.0,
                y - 4.0,
                width + 8.0,
                CHIP_HEIGHT + 8.0,
                10.0,
                srgb(ORANGE, 0.4 * flash),
            );
        }
        let background = if held {
            srgb(GRAPHITE, 0.92)
        } else {
            srgb(SHADOW, 0.45)
        };
        painter.round_rect(x, y, width, CHIP_HEIGHT, 7.0, background);
        let badge_y = y + (CHIP_HEIGHT - BADGE) / 2.0 - 1.0;
        let (badge, key_color) = match (armed, held) {
            (false, _) => (srgb(RED, 0.35), srgb(PALE, 0.8)),
            (true, true) => (srgb(ORANGE, 1.0), srgb(GRAPHITE, 1.0)),
            (true, false) => (srgb(PALE, 0.14), srgb(PALE, 0.9)),
        };
        painter.round_rect(x + CHIP_PAD, badge_y, BADGE, BADGE, 4.0, badge);
        let key = key_label(weapon);
        let key_cell = painter.snap_cell(KEY);
        painter.text(
            x + CHIP_PAD + (BADGE - text_width(&key, key_cell)) / 2.0,
            badge_y + (BADGE - 7.0 * key_cell) / 2.0,
            KEY,
            &key,
            key_color,
        );
        let name_x = x + CHIP_PAD + BADGE + CHIP_PAD;
        let name_y = badge_y + (BADGE - 7.0 * cell) / 2.0;
        let tone = match (armed, held) {
            (false, _) => srgb(RED, 0.8),
            (true, true) => srgb(PALE, 1.0),
            (true, false) => srgb(MUTED, 1.0),
        };
        let name_width = painter.text(name_x, name_y, SMALL, &chip_name(mounted), tone);
        if !armed {
            painter.rect(
                name_x - 1.0,
                name_y + 3.5 * cell - 0.75,
                name_width + 2.0,
                1.5,
                srgb(RED, 0.9),
            );
        }
        let (bar_x, bar_y, bar_width) = (x + 8.0, y + CHIP_HEIGHT - 5.0, width - 16.0);
        match mounted.readiness(vitals) {
            Readiness::Lost => {}
            Readiness::LowEnergy => {
                painter.pill(bar_x, bar_y, bar_width, 2.0, 1.0, (track(), srgb(RED, 0.9)));
            }
            Readiness::Recharging(over) => {
                painter.pill(
                    bar_x,
                    bar_y,
                    bar_width,
                    2.0,
                    over,
                    (track(), srgb(ORANGE, 1.0)),
                );
            }
            Readiness::Ready => {
                painter.pill(
                    bar_x,
                    bar_y,
                    bar_width,
                    2.0,
                    1.0,
                    (track(), srgb(OLIVE, 0.9)),
                );
            }
        }
        x += width + CHIP_GAP;
    }
}

/// The field repair panel's width, a line's height and its padding (layout units).
const REPAIR_WIDTH: f32 = 300.0;
const REPAIR_LINE: f32 = 22.0;
const REPAIR_PAD: f32 = 12.0;

/// Precision aim's scope (shooter#132) for a frame `width` × `height` pixels, `zoom` of the way
/// in (0 to 1, [`crate::camera::Precision::zoom`]): the frame darkened outside a square sight
/// centred on the reticle, and fine cross hairs from the sight's edge toward its centre that
/// leave the middle clear for the reticle and the guns' marks. Nothing while out.
#[must_use]
pub fn scope(width: u32, height: u32, zoom: f32) -> Vec<Item> {
    sight(width, height, zoom, None)
}

pub(crate) fn sight(width: u32, height: u32, zoom: f32, optic: Option<ModId>) -> Vec<Item> {
    let zoom = zoom.clamp(0.0, 1.0);
    if zoom <= 0.0 {
        return Vec::new();
    }
    #[allow(clippy::cast_precision_loss)]
    let scale = height as f32 / 720.0;
    let mut painter = Painter {
        quads: Vec::with_capacity(12),
        scale,
    };
    #[allow(clippy::cast_precision_loss)]
    let wide = width as f32 / scale;
    let (cx, cy) = (wide / 2.0, 360.0);
    if optic == Some(shooter_sim::robot::REFLEX) {
        let amber = srgb(0xffaf55, zoom);
        for x in [cx - 46., cx + 26.] {
            painter.rect(x, cy - 1., 20., 2., amber);
        }
        painter.rect(cx - 1., cy + 26., 2., 14., amber);
        return painter.quads;
    }
    if optic == Some(shooter_sim::robot::SURVEY) {
        let cyan = srgb(0x75edf8, zoom);
        for step in 1..=6u16 {
            let d = f32::from(step) * 40.;
            let l = if step % 2 == 0 { 9. } else { 5. };
            for sign in [-1., 1.] {
                painter.rect(cx + sign * d - 1., cy - l, 2., 2. * l, cyan);
                painter.rect(cx - l, cy + sign * d - 1., 2. * l, 2., cyan);
            }
        }
        painter.text(cx + 18., cy + 253., SMALL, "4x", cyan);
    }
    // The sight: a square 600 units across, the rest of the frame shaded.
    let half = 300.0;
    let shade = Vec4::new(0.0, 0.0, 0.0, 0.55 * zoom);
    painter.rect(0.0, 0.0, wide, cy - half, shade);
    painter.rect(0.0, cy + half, wide, 720.0 - (cy + half), shade);
    painter.rect(0.0, cy - half, cx - half, 2.0 * half, shade);
    painter.rect(cx + half, cy - half, wide - (cx + half), 2.0 * half, shade);
    // Its edge and the cross hairs, leaving the middle 80 units clear.
    let line = Vec4::new(0.85, 0.95, 1.0, 0.6 * zoom);
    painter.frame(cx - half, cy - half, 2.0 * half, 2.0 * half, 1.5, line);
    let (gap, thin) = (40.0, 1.5);
    painter.rect(cx - half, cy - thin / 2.0, half - gap, thin, line);
    painter.rect(cx + gap, cy - thin / 2.0, half - gap, thin, line);
    painter.rect(cx - thin / 2.0, cy - half, thin, half - gap, line);
    painter.rect(cx - thin / 2.0, cy + gap, thin, half - gap, line);
    painter.quads
}

/// The owner's self-destruct warning (shooter#131) for a frame `width` × `height` pixels while
/// its countdown runs, `ticks` before the blast: a red banner above the reticle with the seconds
/// left, the blast's strength from what the robot carries now (`damage` at its centre,
/// [`shooter_sim::destruct::Charge`]; "empty" when it would only die) and how to cancel (`key`:
/// the bound key or the touch button, shooter#182), over a bar that drains to the blast. It
/// blinks faster in the last second.
#[must_use]
pub fn destruct_warning(ticks: u32, damage: i32, key: &str, width: u32, height: u32) -> Vec<Item> {
    #[allow(clippy::cast_precision_loss)]
    let (width, height) = (width as f32, height as f32);
    let scale = height / 720.0;
    let mut painter = Painter {
        quads: Vec::with_capacity(96),
        scale,
    };
    let centre = width / scale / 2.0;
    let (panel_width, top) = (360.0, 150.0);
    let x = centre - panel_width / 2.0;
    let period = if ticks < u32::from(TICK_HZ) { 10 } else { 30 };
    let lit = ticks % period < period / 2;
    painter.round_rect(
        x,
        top,
        panel_width,
        74.0,
        10.0,
        srgb(RED, if lit { 0.78 } else { 0.5 }),
    );
    #[allow(clippy::cast_precision_loss)]
    let seconds = ticks as f32 / f32::from(TICK_HZ);
    let line = format!("SELF-DESTRUCT {seconds:.1} S");
    let cell = painter.snap_cell(NAME);
    painter.text(
        centre - text_width(&line, cell) / 2.0,
        top + 8.0,
        NAME,
        &line,
        srgb(PALE, 1.0),
    );
    let strength = if damage > 0 {
        format!("blast {damage}   [{key}] cancel")
    } else {
        format!("empty: no blast   [{key}] cancel")
    };
    let cell = painter.snap_cell(SMALL);
    painter.text(
        centre - text_width(&strength, cell) / 2.0,
        top + 36.0,
        SMALL,
        &strength,
        srgb(PALE, 0.9),
    );
    #[allow(clippy::cast_precision_loss)]
    let share = ticks as f32 / shooter_sim::destruct::COUNTDOWN_TICKS as f32;
    painter.pill(
        x + 14.0,
        top + 60.0,
        panel_width - 28.0,
        6.0,
        share,
        (srgb(SHADOW, 0.6), srgb(PALE, 0.95)),
    );
    painter.quads
}

/// A team's colour in the control point (shooter#59).
#[must_use]
pub fn team_color(team: u8, alpha: f32) -> Vec4 {
    srgb(
        if team == 0 {
            palette::BLUE_TEAM
        } else {
            palette::RED_TEAM
        },
        alpha,
    )
}

/// The control point's scoreboard (shooter#59) for a frame `width` × `height` pixels: in the top
/// right corner, each team's points and a bar filling toward the target, Blue left and Red
/// right, the local robot's team (`mine`) outlined, and between them who has the zone (held,
/// contested or empty).
#[must_use]
pub fn control_point(
    control: &shooter_sim::ControlPoint,
    mine: Option<u8>,
    width: u32,
    height: u32,
) -> Vec<Item> {
    use shooter_sim::control::{Holder, team_name};
    #[allow(clippy::cast_precision_loss)]
    let (width, height) = (width as f32, height as f32);
    let scale = height / 720.0;
    let mut painter = Painter {
        quads: Vec::with_capacity(128),
        scale,
    };
    // In the top right corner, clear of the Leave button at the top middle.
    let (top, side, gap, tall) = (MARGIN, 150.0, 110.0, 50.0);
    let centre = width / scale - MARGIN - side - gap / 2.0;
    for team in 0..2u8 {
        let x = if team == 0 {
            centre - gap / 2.0 - side
        } else {
            centre + gap / 2.0
        };
        if mine == Some(team) {
            painter.round_rect(
                x - 3.0,
                top - 3.0,
                side + 6.0,
                tall + 6.0,
                10.0,
                srgb(PALE, 0.8),
            );
        }
        painter.round_rect(x, top, side, tall, 8.0, srgb(SHADOW, 0.7));
        let points = control.points(team);
        let label = format!("{} {points}", team_name(team).to_uppercase());
        let cell = painter.snap_cell(SMALL);
        painter.text(
            x + side / 2.0 - text_width(&label, cell) / 2.0,
            top + 8.0,
            SMALL,
            &label,
            team_color(team, 1.0),
        );
        let share = f32::from(points.min(control.target)) / f32::from(control.target.max(1));
        painter.pill(
            x + 12.0,
            top + 34.0,
            side - 24.0,
            6.0,
            share,
            (srgb(GRAPHITE, 0.9), team_color(team, 1.0)),
        );
    }
    let (state, color) = match control.holder {
        Holder::Empty => ("ZONE".to_owned(), srgb(MUTED, 1.0)),
        Holder::Team(team) => (
            format!("{} HOLDS", team_name(team).to_uppercase()),
            team_color(team, 1.0),
        ),
        Holder::Contested => ("CONTESTED".to_owned(), srgb(ORANGE, 1.0)),
    };
    let cell = painter.snap_cell(KEY);
    painter.text(
        centre - text_width(&state, cell) / 2.0,
        top + 12.0,
        KEY,
        &state,
        color,
    );
    let target = format!("to {}", control.target);
    painter.text(
        centre - text_width(&target, cell) / 2.0,
        top + 30.0,
        KEY,
        &target,
        srgb(MUTED, 1.0),
    );
    painter.quads
}

/// The self-destruct hint (shooter#182) for a frame `width` × `height` pixels while the local
/// robot is stranded ([`shooter_sim::destruct::stranded`]) and no countdown runs: a quiet line
/// where the warning banner appears, naming `key` (the bound key or the touch button), so a
/// robot that can no longer move or fight knows how to end its life.
#[must_use]
pub fn stranded_hint(key: &str, width: u32, height: u32) -> Vec<Item> {
    #[allow(clippy::cast_precision_loss)]
    let (width, height) = (width as f32, height as f32);
    let scale = height / 720.0;
    let mut painter = Painter {
        quads: Vec::with_capacity(48),
        scale,
    };
    let centre = width / scale / 2.0;
    let line = format!("STRANDED   [{key}] SELF-DESTRUCT");
    let cell = painter.snap_cell(SMALL);
    let text = text_width(&line, cell);
    let top = 150.0;
    painter.round_rect(
        centre - text / 2.0 - 14.0,
        top,
        text + 28.0,
        30.0,
        8.0,
        srgb(SHADOW, 0.55),
    );
    painter.text(
        centre - text / 2.0,
        top + 8.0,
        SMALL,
        &line,
        srgb(PALE, 0.95),
    );
    painter.quads
}

/// The self-destruct's key under the vitals for a frame `height` pixels high: any living robot may
/// use it at any time, so it is always named.
#[must_use]
pub fn destruct_hint(key: &str, height: u32) -> Vec<Item> {
    #[allow(clippy::cast_precision_loss)]
    let mut painter = Painter {
        quads: Vec::with_capacity(32),
        scale: height as f32 / 720.0,
    };
    painter.label(
        MARGIN,
        BOTTOM + 8.0,
        SMALL,
        &format!("[{key}] self-destruct"),
        srgb(MUTED, 1.0),
    );
    painter.quads
}

/// What the local robot does at the resupply station in its reach (shooter#129).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Resupply {
    /// It has room: standing still refills.
    Ready,
    /// The station is serving it.
    Refilling,
    /// It has no room for the station's resource (full, or no storage for it connected).
    Full,
}

/// The resupply prompt (shooter#129) for a frame `width` × `height` pixels while the local robot
/// stands in a station's reach: a line below the salvage prompt in the station's colour (`rgb`)
/// saying to stand still for the resource, that it is refilling, or that there is no room for
/// it.
#[must_use]
pub fn resupply_prompt(
    resource: shooter_sim::resupply::Resource,
    state: Resupply,
    rgb: Vec3,
    width: u32,
    height: u32,
) -> Vec<Item> {
    #[allow(clippy::cast_precision_loss)]
    let (width, height) = (width as f32, height as f32);
    let scale = height / 720.0;
    let mut painter = Painter {
        quads: Vec::with_capacity(48),
        scale,
    };
    let centre = width / scale / 2.0;
    let name = resource.label().to_uppercase();
    let line = match state {
        Resupply::Ready => format!("STAND STILL TO REFILL {name}"),
        Resupply::Refilling => format!("REFILLING {name}"),
        Resupply::Full => format!("NO ROOM FOR {name}"),
    };
    let cell = painter.snap_cell(SMALL);
    let text = text_width(&line, cell);
    let top = 272.0;
    painter.round_rect(
        centre - text / 2.0 - 14.0,
        top,
        text + 28.0,
        30.0,
        8.0,
        srgb(SHADOW, 0.55),
    );
    let alpha = if state == Resupply::Full { 0.6 } else { 0.95 };
    painter.text(
        centre - text / 2.0,
        top + 8.0,
        SMALL,
        &line,
        rgb.extend(alpha),
    );
    painter.quads
}

/// Current pickup and fitting keys, or the touch buttons when no keyboard is in use.
#[must_use]
pub fn pickup_action(count: usize, keys: Option<(&str, &str)>) -> String {
    let capacity = shooter_sim::salvage::CAPACITY;
    match (count >= capacity, keys) {
        (true, None) => "Bag full    Reassemble".to_owned(),
        (true, Some((_, fit))) => format!("Bag full    [{fit}] Fit"),
        (false, None) => format!("Tap Pick up   {count}/{capacity}"),
        (false, Some((pickup, fit))) => {
            format!("[{pickup}] Pick up  {count}/{capacity}    [{fit}] Fit")
        }
    }
}

/// The salvage prompt (shooter#184) for a frame `width` × `height` pixels while an intact weapon
/// lies within reach. Anchor the weapon, remaining health and pickup instructions
/// above the projected item, keeping them visible at the edges of the screen.
#[must_use]
pub fn salvage_prompt(
    item: &shooter_sim::salvage::Salvage,
    key: &str,
    anchor: Option<Vec2>,
    width: u32,
    height: u32,
) -> Vec<Item> {
    #[allow(clippy::cast_precision_loss)]
    let (width, height) = (width as f32, height as f32);
    let scale = height / 720.0;
    let mut painter = Painter {
        quads: Vec::with_capacity(48),
        scale,
    };

    let weapon = shooter_sim::robot::BETA
        .part_type(item.kind)
        .map_or("part", |p| p.label);
    let full = shooter_sim::robot::BETA
        .part_type(item.kind)
        .map_or(item.health, |kind| kind.health);
    let title = format!("{weapon}   {}/{full} HP", item.health);
    let cell = painter.snap_cell(SMALL);
    let span = text_width(&title, cell).max(text_width(key, cell)) + 28.;
    let screen = width / scale;
    let at = anchor.map_or(Vec2::new(screen * 0.5, 721.), |pixel| pixel / scale);
    let margin = (span * 0.5 + 18.).min(screen * 0.5);
    let centre = at.x.clamp(margin, screen - margin);
    let top = (at.y - 86.).clamp(100., 510.);
    painter.round_rect(centre - span * 0.5, top, span, 54., 8., srgb(SHADOW, 0.88));
    // Keep combat aim steady when walking over an item below the frame.
    // The chevron points out of the card toward the missing weapon.
    let direction = if at.y >= 720. {
        Vec2::Y
    } else if at.y < 0. {
        -Vec2::Y
    } else if at.x < 0. {
        -Vec2::X
    } else if at.x >= screen {
        Vec2::X
    } else {
        Vec2::ZERO
    };
    if direction != Vec2::ZERO {
        let middle = Vec2::new(centre, top + 27.);
        let tip = middle + direction * Vec2::new(span * 0.5 + 13., 40.);
        for side in [-1., 1.] {
            for step in 0..8u16 {
                let p = tip + (direction.perp() * side - direction) * f32::from(step);
                painter.round_rect(p.x - 2., p.y - 2., 4., 4., 2., srgb(0x82ede0, 1.));
            }
        }
    }
    for (line, y, tint) in [(title.as_str(), 8., PALE), (key, 30., 0x82ede0)] {
        painter.text(
            centre - text_width(line, cell) * 0.5,
            top + y,
            SMALL,
            line,
            srgb(tint, 1.),
        );
    }
    painter.quads
}

/// The ammunition hint (shooter#185) for a frame `width` × `height` pixels while dropped
/// ammunition lies within the local robot's reach that it has no room for (what fits it takes at
/// once): a line below the salvage prompt saying what lies there and that its magazines are full.
#[must_use]
pub fn ammo_hint(rounds: shooter_sim::ammo::Rounds, width: u32, height: u32) -> Vec<Item> {
    #[allow(clippy::cast_precision_loss)]
    let (width, height) = (width as f32, height as f32);
    let scale = height / 720.0;
    let mut painter = Painter {
        quads: Vec::with_capacity(48),
        scale,
    };
    let centre = width / scale / 2.0;
    let what: Vec<String> = shooter_sim::robot::Ammo::ALL
        .iter()
        .filter(|ammo| rounds[ammo.index()] > 0)
        .map(|ammo| format!("{} {}", rounds[ammo.index()], ammo.name()))
        .collect();
    let line = format!("AMMO HERE: {}  (MAGAZINES FULL)", what.join(", "));
    let cell = painter.snap_cell(SMALL);
    let text = text_width(&line, cell);
    let top = 276.0;
    painter.round_rect(
        centre - text / 2.0 - 14.0,
        top,
        text + 28.0,
        30.0,
        8.0,
        srgb(SHADOW, 0.55),
    );
    painter.text(
        centre - text / 2.0,
        top + 8.0,
        SMALL,
        &line,
        srgb(PALE, 0.95),
    );
    painter.quads
}

/// The field repair panel (shooter#61) for a frame `height` pixels high, bottom left above the
/// chassis and energy: the open quick repair menu (only the parts the robot may repair now, the
/// cursor's line in the accent), else the repair under way (its part's health, paused by a hit
/// in red), else a hint that the repair action has something to repair. Nothing when there is
/// none of these.
#[must_use]
pub fn repair_panel(view: &RepairView, height: u32) -> Vec<Item> {
    #[allow(clippy::cast_precision_loss)]
    let scale = height as f32 / 720.0;
    let mut painter = Painter {
        quads: Vec::with_capacity(256),
        scale,
    };
    let x = MARGIN;
    let bottom = VITALS_TOP - 16.0;
    let text_y = (REPAIR_LINE - 7.0 * SMALL) / 2.0;
    if let Some((entries, cursor)) = &view.menu {
        // The menu is a list over the scene: the one block with a backdrop.
        #[allow(clippy::cast_precision_loss)]
        let panel = REPAIR_LINE * (entries.len() + 1) as f32 + 2.0 * REPAIR_PAD - 6.0;
        let top = bottom - panel;
        painter.round_rect(x, top, REPAIR_WIDTH, panel, 10.0, srgb(SHADOW, 0.62));
        let title = top + REPAIR_PAD - 4.0;
        painter.text(
            x + REPAIR_PAD,
            title + text_y,
            SMALL,
            "repair",
            srgb(TEAL, 1.0),
        );
        painter.text_right(
            x + REPAIR_WIDTH - REPAIR_PAD,
            title + text_y,
            SMALL,
            "wheel  ·  r",
            srgb(MUTED, 1.0),
        );
        for (row, entry) in entries.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let y = title + REPAIR_LINE * (row + 1) as f32;
            let chosen = row == *cursor;
            if chosen {
                painter.round_rect(
                    x + 4.0,
                    y,
                    REPAIR_WIDTH - 8.0,
                    REPAIR_LINE,
                    6.0,
                    srgb(TEAL, 0.24),
                );
            }
            let color = srgb(if chosen { PALE } else { MUTED }, 1.0);
            entry_line(
                &mut painter,
                x + REPAIR_PAD,
                REPAIR_WIDTH - 2.0 * REPAIR_PAD,
                y + text_y,
                entry,
                color,
            );
        }
    } else if let Some((repair, entry)) = &view.active {
        let paused = repair.paused > 0;
        let top = bottom - 2.0 * REPAIR_LINE - 4.0;
        painter.label(
            x,
            top,
            SMALL,
            if paused { "repair paused" } else { "repairing" },
            srgb(if paused { RED } else { TEAL }, 1.0),
        );
        entry_line(
            &mut painter,
            x,
            BAR_WIDTH,
            top + REPAIR_LINE,
            entry,
            srgb(PALE, 1.0),
        );
        if let Entry::Part { health, whole, .. } = entry {
            #[allow(clippy::cast_precision_loss)]
            let share = f32::from(*health) / f32::from((*whole).max(1));
            painter.pill(
                x,
                bottom - 3.0,
                BAR_WIDTH,
                3.0,
                share,
                (track(), srgb(TEAL, 1.0)),
            );
        }
    } else if view.repairable > 0 {
        painter.label(
            x,
            bottom - 12.0,
            SMALL,
            &format!("r  ·  repair {}", view.repairable),
            srgb(TEAL, 1.0),
        );
    }
    painter.quads
}

/// A repair entry as a line from `x`, `width` wide: the part's name and its health, or "stop
/// repair".
fn entry_line(painter: &mut Painter, x: f32, width: f32, y: f32, entry: &Entry, color: Vec4) {
    match entry {
        Entry::Part {
            name,
            health,
            whole,
            ..
        } => {
            painter.label(x, y, SMALL, name, color);
            painter.label_right(x + width, y, SMALL, &format!("{health}/{whole}"), color);
        }
        Entry::Stop => {
            painter.label(x, y, SMALL, "stop repair", color);
        }
    }
}

/// What keeps a resource's consumers or producers from working, if anything (shooter#128).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Shortage {
    /// The locomotion was refused the electricity to walk.
    DriveStalled,
    /// A combustion drive was refused the fuel to walk (shooter#130).
    DriveNoFuel,
    /// A combustion chassis has no engine connected: it cannot walk (shooter#130).
    NoEngine,
    /// No generator is connected: nothing recharges the electricity.
    NoGenerator,
    /// The generators have no fuel left to burn.
    NoFuel,
}

impl Shortage {
    /// Its words on the HUD.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DriveStalled => "drive: no power",
            Self::DriveNoFuel => "drive: no fuel",
            Self::NoEngine => "drive: no engine",
            Self::NoGenerator => "no generator",
            Self::NoFuel => "generator: no fuel",
        }
    }
}

impl Vitals {
    /// What stops the electricity's consumers: an electric drive's refused walk.
    #[must_use]
    pub const fn power_shortage(&self) -> Option<Shortage> {
        if self.flow.stalled && matches!(self.drive, Some(Resource::Electricity)) {
            Some(Shortage::DriveStalled)
        } else {
            None
        }
    }

    /// What stops the fuel's consumers or the recharge: a combustion drive's refused walk (no
    /// engine, or no fuel), else no generator connected, or no fuel for it.
    #[must_use]
    pub const fn fuel_shortage(&self) -> Option<Shortage> {
        if self.flow.stalled && self.drive.is_none() {
            Some(Shortage::NoEngine)
        } else if self.flow.stalled && matches!(self.drive, Some(Resource::Fuel)) {
            Some(Shortage::DriveNoFuel)
        } else if self.burn == 0 {
            Some(Shortage::NoGenerator)
        } else if self.fuel == 0 {
            Some(Shortage::NoFuel)
        } else {
            None
        }
    }
}

/// A rate a second as the HUD reads it: whole units, with its sign.
fn rate(sign: char, value: f32) -> String {
    format!("{sign}{value:.0}")
}

/// One resource's row from `y`: its name and amount on the left in `color`, on the right what
/// keeps it from working (red) or its rates a second (muted), and its thin bar under them.
#[allow(clippy::too_many_arguments)]
fn resource(
    painter: &mut Painter,
    x: f32,
    y: f32,
    (name, color): (&str, u32),
    (amount, whole): (u32, u32),
    shortage: Option<Shortage>,
    rates: &str,
    track: Vec4,
) -> f32 {
    painter.label(
        x,
        y,
        SMALL,
        &format!("{name} {}", amount / MILLI),
        srgb(color, 1.0),
    );
    match shortage {
        Some(shortage) => {
            painter.label_right(x + BAR_WIDTH, y, SMALL, shortage.label(), srgb(RED, 1.0));
        }
        None if !rates.is_empty() => {
            painter.label_right(x + BAR_WIDTH, y, SMALL, rates, srgb(MUTED, 1.0));
        }
        None => {}
    }
    let bar_y = y + 7.0 * painter.snap_cell(SMALL) + 1.0;
    #[allow(clippy::cast_precision_loss)]
    let share = (amount as f32 / whole.max(1) as f32).clamp(0.0, 1.0);
    painter.pill(x, bar_y, BAR_WIDTH, 4.0, share, (track, srgb(color, 1.0)));
    bar_y
}

/// The root chassis' health (a large reading over its bar), then the robot's resources
/// (shooter#128): its electricity (a thin bar, the share one shot of the held weapon takes marked
/// at its end) and its fuel, each with its amount, its rates a second (`rates`: electricity used
/// and made, fuel burned) and what keeps it from working, from `x`.
fn bars(painter: &mut Painter, vitals: &Vitals, rates: Rates, x: f32) {
    let share = |value: u32, whole: u32| {
        #[allow(clippy::cast_precision_loss)]
        let share = value as f32 / whole.max(1) as f32;
        share.clamp(0.0, 1.0)
    };
    let health = share(u32::from(vitals.chassis), u32::from(vitals.chassis_whole));
    let tone = if health < 1.0 / 3.0 { RED } else { PALE };
    let reading = painter.label(
        x,
        VITALS_TOP,
        READING,
        &vitals.chassis.to_string(),
        srgb(tone, 1.0),
    );
    // The small text's cap bottom on the reading's.
    let small = VITALS_TOP + 6.5 * (painter.snap_cell(READING) - painter.snap_cell(SMALL));
    painter.label(
        x + reading + 6.0,
        small,
        SMALL,
        &format!("/ {}", vitals.chassis_whole),
        srgb(MUTED, 1.0),
    );
    let chassis_y = VITALS_TOP + 37.0;
    painter.pill(
        x,
        chassis_y,
        BAR_WIDTH,
        7.0,
        health,
        (track(), srgb(tone, 1.0)),
    );
    let charge = share(vitals.energy, vitals.capacity);
    let shot = if vitals.continuous {
        vitals.cost.saturating_mul(u32::from(TICK_HZ))
    } else {
        vitals.cost
    };
    let cost = share(shot.min(vitals.energy), vitals.capacity);
    let energy_track = if vitals.short() && vitals.resource() == Resource::Electricity {
        srgb(RED, 0.55)
    } else {
        track()
    };
    let energy_y = resource(
        painter,
        x,
        chassis_y + 11.0,
        ("power", ENERGY),
        (vitals.energy, vitals.capacity),
        vitals.power_shortage(),
        &format!("{}  {} /s", rate('-', rates.used), rate('+', rates.made)),
        energy_track,
    );
    let burning = if rates.burned >= 0.5 {
        format!("{} /s", rate('-', rates.burned))
    } else {
        String::new()
    };
    resource(
        painter,
        x,
        energy_y + 7.0,
        ("fuel", FUEL),
        (vitals.fuel, vitals.fuel_capacity),
        vitals.fuel_shortage(),
        &burning,
        track(),
    );
    if cost > 0.0 {
        painter.round_rect(
            x + BAR_WIDTH * (charge - cost),
            energy_y,
            (BAR_WIDTH * cost).max(4.0),
            4.0,
            2.0,
            srgb(ORANGE, 1.0),
        );
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use shooter_sim::robot::STANDARD;
    use shooter_sim::{Rules, Session};

    pub(crate) fn standard() -> Vitals {
        let session = Session::new(shooter_sim::Arena::greybox()).unwrap();
        let _ = Rules::solo();
        let fighter = session.local();
        assert_eq!(fighter.build, STANDARD);
        Vitals::of(fighter, session.ticks())
    }

    #[test]
    fn pickup_names_the_current_controls_and_only_offers_available_actions() {
        let keys = Some(("F", "J"));
        assert!(pickup_action(2, keys).contains("[F] Pick up"));
        assert!(pickup_action(2, None).contains("Tap Pick up"));
        let full = shooter_sim::salvage::CAPACITY;
        assert_eq!(pickup_action(full, keys), "Bag full    [J] Fit");
        assert_eq!(pickup_action(full, None), "Bag full    Reassemble");
    }

    #[test]
    fn pickup_hint_stays_on_screen_with_a_cue_beyond_each_edge() {
        let item =
            shooter_sim::scenarios::SalvageScene::of(shooter_sim::maps::MapId::DEFAULT).items()[0];
        let prompt = pickup_action(1, Some(("G", "B")));
        let visible = salvage_prompt(&item, &prompt, Some(Vec2::new(500., 500.)), 1280, 720);
        for at in [
            Vec2::new(-100., 300.),
            Vec2::new(1500., 300.),
            Vec2::new(600., -50.),
            Vec2::new(600., 900.),
        ] {
            let items = salvage_prompt(&item, &prompt, Some(at), 1280, 720);
            assert!(items.len() > visible.len());
            for item in items {
                let (min, max) = item.bounds();
                assert!(min.x >= 0. && min.y >= 0. && max.x <= 1280. && max.y <= 720.);
            }
        }
    }

    #[test]
    fn losses_group_a_break_and_clear_between_lives() {
        let mut overlay = Overlay::default();
        overlay.record_loss("Arm");
        overlay.record_loss("SMG");
        assert_eq!(overlay.loss, Some(("Arm", 2, 1.8)));
        overlay.draw(None, 1280, 720, 0.);
        assert!(overlay.loss.is_none());
    }

    #[test]
    fn hit_confirmation_follows_an_off_centre_reticle() {
        let mut overlay = Overlay {
            aim: Some(Vec2::new(270., 200.)),
            ..Default::default()
        };
        overlay.confirm_hit();
        let quads = overlay.draw(Some(&standard()), 1280, 720, 0.016);
        let marks: Vec<_> = quads
            .iter()
            .map(Item::bounds)
            .filter(|(min, _)| min.y < 300.)
            .collect();
        assert!(!marks.is_empty());
        for (min, max) in marks {
            assert!(min.x >= 250. && min.y >= 180. && max.x <= 290. && max.y <= 220.);
        }
    }

    #[test]
    fn the_vitals_list_the_carried_weapons_and_the_held_ones_cost() {
        let vitals = standard();
        assert_eq!(vitals.held, Instance::new(7, Weapon::EnergyRifle));
        let listed: Vec<(Instance, bool, Option<String>)> = vitals
            .carried
            .iter()
            .map(|mounted| (mounted.instance, mounted.armed, mounted.number()))
            .collect();
        assert_eq!(
            listed,
            [
                (Instance::new(7, Weapon::EnergyRifle), true, None),
                (Instance::new(8, Weapon::EnergyBlade), true, None),
                (Instance::new(9, Weapon::Grapple), true, None),
                (Instance::new(10, Weapon::Shotgun), true, None),
            ]
        );
        assert_eq!(vitals.held_name(), "SMG");
        assert_eq!(vitals.cost, 2_000);
        assert!(!vitals.continuous);
    }

    #[test]
    fn paired_rifles_reload_independently() {
        use shooter_sim::{Intent, robot::TWIN_SMG, weapons::Load};
        let mut session = Session::new(shooter_sim::Arena::greybox()).unwrap();
        session.rebuild(0, TWIN_SMG).unwrap();
        let guns = mouse_pair(&Vitals::of(session.local(), 0));
        assert_eq!(guns.len(), 2);
        assert_eq!(smg_reserve(&Vitals::of(session.local(), 0)), 108);
        for _ in 0..110 {
            let mut intent = Intent::IDLE;
            intent.triggers.press(guns[0].part);
            session.tick(intent).unwrap();
        }
        let vitals = Vitals::of(session.local(), session.ticks());
        assert!(matches!(vitals.carried[0].load, Load::Reloading(_)));
        assert_eq!(vitals.carried[1].load, Load::Ready);
        let mut lost = vitals;
        lost.carried[0].armed = false;
        assert_eq!(mouse_pair(&lost), guns[1..]);
    }

    #[test]
    fn rifle_chip_tracks_the_whole_reload() {
        let mut session = Session::new(shooter_sim::Arena::greybox()).unwrap();
        for _ in 0..148 {
            session
                .tick(shooter_sim::Intent {
                    fire: true,
                    ..shooter_sim::Intent::IDLE
                })
                .unwrap();
        }
        let vitals = Vitals::of(session.local(), session.ticks());
        let rifle = vitals.held().unwrap();
        assert_eq!(rifle.rounds, Some(54));
        let Readiness::Recharging(progress) = rifle.readiness(&vitals) else {
            panic!("expected a reloading rifle");
        };
        assert!((0.45..0.55).contains(&progress));
    }

    /// The rocket pod (shooter#125): a slot for each of its four launchers, numbered, the held
    /// one named with its number; a lost copy struck out, the others still armed.
    #[test]
    fn the_vitals_list_every_copy_of_a_weapon() {
        use shooter_sim::robot::ROCKET_POD;
        let mut session = Session::new(shooter_sim::Arena::greybox()).unwrap();
        session.rebuild(0, ROCKET_POD).unwrap();
        let vitals = Vitals::of(session.local(), session.ticks());
        assert_eq!(vitals.held, Instance::new(7, Weapon::RocketLauncher));
        assert_eq!(vitals.held_name(), "Bazooka 1/4");
        let numbers: Vec<Option<String>> = vitals.carried.iter().map(Mounted::number).collect();
        assert_eq!(
            numbers,
            ["1/4", "2/4", "3/4", "4/4"].map(|number| Some(number.to_owned()))
        );
        let fighter = &mut session.fighters[0];
        let build = fighter.build;
        fighter.parts.hurt(&build, 4, 1_000);
        let vitals = Vitals::of(session.local(), session.ticks());
        let armed: Vec<bool> = vitals.carried.iter().map(|mounted| mounted.armed).collect();
        assert_eq!(armed, [true, false, true, true]);
        assert!(vitals.armed(), "the held launcher is still on");
        let quads = Overlay::default().draw(Some(&vitals), 1280, 720, 0.016);
        assert!(!quads.is_empty());
    }

    /// Every mounted copy shows its own readiness (shooter#127): the two rail guns fired
    /// together both recharge, a launcher waits out its family's salvo spacing, and a copy the
    /// pool cannot pay shows short of energy, whichever is held.
    #[test]
    fn every_copy_shows_its_own_readiness() {
        use shooter_sim::robot::{PartId, ROCKET_POD, TWIN_RAIL};
        use shooter_sim::weapons::Triggers;
        let fire = |session: &mut Session, parts: &[u8]| {
            let triggers: Triggers = parts.iter().copied().map(PartId).collect();
            session
                .tick(shooter_sim::Intent {
                    triggers,
                    ..shooter_sim::Intent::IDLE
                })
                .unwrap();
        };
        let mut session = Session::new(shooter_sim::Arena::greybox()).unwrap();
        session.rebuild(0, TWIN_RAIL).unwrap();
        let fighter = &mut session.fighters[0];
        fighter.energy = fighter.pool().capacity;
        fire(&mut session, &[7, 9]);
        let vitals = Vitals::of(session.local(), session.ticks());
        let rails: Vec<Readiness> = vitals
            .carried
            .iter()
            .filter(|mounted| mounted.instance.weapon == Weapon::RailGun)
            .map(|mounted| mounted.readiness(&vitals))
            .collect();
        assert!(
            rails
                .iter()
                .all(|ready| matches!(ready, Readiness::Recharging(over) if *over < 0.1)),
            "{rails:?}"
        );
        // The pool drained: both short of energy.
        session.fighters[0].energy = 1_000;
        let vitals = Vitals::of(session.local(), session.ticks());
        assert!(
            vitals
                .carried
                .iter()
                .filter(|mounted| mounted.instance.weapon == Weapon::RailGun)
                .all(|mounted| mounted.readiness(&vitals) == Readiness::LowEnergy)
        );

        let mut session = Session::new(shooter_sim::Arena::greybox()).unwrap();
        session.rebuild(0, ROCKET_POD).unwrap();
        let fighter = &mut session.fighters[0];
        fighter.energy = fighter.pool().capacity;
        fire(&mut session, &[7, 8, 9, 10]);
        let vitals = Vitals::of(session.local(), session.ticks());
        let pods: Vec<(u32, Readiness)> = vitals
            .carried
            .iter()
            .map(|mounted| (mounted.cooldown, mounted.readiness(&vitals)))
            .collect();
        let spacing = Weapon::RocketLauncher.salvo().unwrap().spacing;
        // The first launched; the others wait for the family, not their own refire.
        assert_eq!(pods[0].0, 47);
        assert!(
            pods[1..]
                .iter()
                .all(|(cooldown, _)| *cooldown == spacing - 1)
        );
        let quads = Overlay::default().draw(Some(&vitals), 1280, 720, 0.016);
        assert!(!quads.is_empty());
    }

    #[test]
    fn the_hud_stays_in_the_bottom_corners_clear_of_the_reticle() {
        let vitals = standard();
        let mut overlay = Overlay::default();
        for (width, height) in [(1280, 720), (1920, 1080), (1024, 768)] {
            let quads = overlay.draw(Some(&vitals), width, height, 0.016);
            assert!(!quads.is_empty());
            #[allow(clippy::cast_precision_loss)]
            let (w, h) = (width as f32, height as f32);
            for quad in &quads {
                let (min, max) = quad.bounds();
                assert!(
                    min.x >= 0.0 && min.y >= 0.0 && max.x <= w && max.y <= h,
                    "{quad:?}"
                );
                // Nothing in the middle half of the frame, where the reticle moves.
                assert!(min.y >= h * 0.6, "{quad:?} at {width}×{height}");
            }
        }
        assert!(overlay.draw(None, 1280, 720, 0.016).is_empty());
    }

    /// The resources on the HUD (shooter#128): electricity and fuel with their storage, the rates
    /// a second following the ticks' flow, and what cannot work: a walk refused for want of
    /// power, a generator out of fuel, a robot without one.
    #[test]
    fn the_hud_shows_both_pools_their_rates_and_what_cannot_work() {
        use shooter_sim::robot::{BETA, STANDARD};
        let vitals = standard();
        assert_eq!((vitals.energy, vitals.capacity), (100_000, 100_000));
        assert_eq!((vitals.fuel, vitals.fuel_capacity), (1_000_000, 1_000_000));
        assert_eq!(vitals.burn, 200);
        assert_eq!(
            (vitals.power_shortage(), vitals.fuel_shortage()),
            (None, None)
        );

        // A tick's flow held for 10 s: 92 used, 400 made from 200 burned, at 60 ticks a second.
        let mut rates = Rates::default();
        let flow = Flow {
            used: 92,
            fueled: 0,
            made: 400,
            burned: 200,
            stalled: false,
        };
        for _ in 0..600 {
            rates.follow(flow, 1.0 / 60.0);
        }
        assert!((rates.used - 5.52).abs() < 0.05, "{rates:?}");
        assert!((rates.made - 24.0).abs() < 0.1, "{rates:?}");
        assert!((rates.burned - 12.0).abs() < 0.1, "{rates:?}");

        // Drained of both: the walk refused, the generator without fuel.
        let mut session = Session::new(shooter_sim::Arena::greybox()).unwrap();
        // On its feet first.
        for _ in 0..30 {
            session.tick(shooter_sim::Intent::IDLE).unwrap();
        }
        session.fighters[0].energy = 0;
        session.fighters[0].fuel = 0;
        session
            .tick(shooter_sim::Intent {
                forward: 1,
                ..shooter_sim::Intent::IDLE
            })
            .unwrap();
        let drained = Vitals::of(session.local(), session.ticks());
        assert_eq!(drained.power_shortage(), Some(Shortage::DriveStalled));
        assert_eq!(drained.fuel_shortage(), Some(Shortage::NoFuel));
        assert_eq!(Shortage::DriveStalled.label(), "drive: no power");
        let quads = Overlay::default().draw(Some(&drained), 1280, 720, 0.016);
        assert!(!quads.is_empty());

        // No generator at all: the standard build without its roof's tank and generator.
        let mut bare = STANDARD.candidate();
        bare.parts.retain(|part| part.id < 20);
        session.rebuild(0, BETA.validate(&bare).unwrap()).unwrap();
        let bare = Vitals::of(session.local(), session.ticks());
        assert_eq!(bare.fuel_shortage(), Some(Shortage::NoGenerator));
    }

    /// A combustion robot on the HUD (shooter#130): its drive's refusal on the fuel row (no
    /// fuel, or no engine), its flamethrower's readiness by the fuel it holds and its rifle's by
    /// the electricity.
    #[test]
    fn the_hud_reads_a_combustion_drive_and_each_weapon_by_its_resource() {
        use shooter_sim::energy::Resource;
        use shooter_sim::robot::{BETA, STOKER};
        let walk = shooter_sim::Intent {
            forward: 1,
            ..shooter_sim::Intent::IDLE
        };
        let mut session = Session::new(shooter_sim::Arena::greybox()).unwrap();
        session.rebuild(0, STOKER).unwrap();
        for _ in 0..30 {
            session.tick(shooter_sim::Intent::IDLE).unwrap();
        }
        let fighter = &mut session.fighters[0];
        fighter.fuel = 0;
        fighter.energy = fighter.pool().capacity;
        session.tick(walk).unwrap();
        let dry = Vitals::of(session.local(), session.ticks());
        assert_eq!(dry.drive, Some(Resource::Fuel));
        assert_eq!(
            (dry.power_shortage(), dry.fuel_shortage()),
            (None, Some(Shortage::DriveNoFuel))
        );
        let readiness = |vitals: &Vitals, weapon: Weapon| {
            vitals
                .carried
                .iter()
                .find(|mounted| mounted.instance.weapon == weapon)
                .unwrap()
                .readiness(vitals)
        };
        assert_eq!(
            readiness(&dry, Weapon::Flamethrower),
            Readiness::LowEnergy,
            "no fuel, no flame"
        );
        assert_ne!(readiness(&dry, Weapon::EnergyRifle), Readiness::LowEnergy);
        assert!(
            !Overlay::default()
                .draw(Some(&dry), 1280, 720, 0.016)
                .is_empty()
        );

        // Without its engine it never walks.
        let mut candidate = STOKER.candidate();
        candidate.parts.retain(|part| part.id != 22);
        session
            .rebuild(0, BETA.validate(&candidate).unwrap())
            .unwrap();
        session.fighters[0].fuel = session.fighters[0].pool().fuel;
        session.tick(walk).unwrap();
        let stuck = Vitals::of(session.local(), session.ticks());
        assert_eq!(stuck.drive, None);
        assert_eq!(stuck.fuel_shortage(), Some(Shortage::NoEngine));
        assert_eq!(Shortage::NoEngine.label(), "drive: no engine");
    }

    /// Precision aim's scope (shooter#132): nothing while out; in, it shades round a square
    /// sight and draws cross hairs that keep the reticle's middle clear, within the frame at
    /// any size.
    #[test]
    fn the_scope_frames_the_reticle_and_leaves_its_middle_clear() {
        assert!(scope(1280, 720, 0.0).is_empty());
        for (width, height) in [(1280, 720), (1920, 1080), (1024, 768)] {
            let quads = scope(width, height, 1.0);
            assert!(quads.len() >= 8);
            #[allow(clippy::cast_precision_loss)]
            let (w, h) = (width as f32, height as f32);
            let centre = Vec2::new(w / 2.0, h / 2.0);
            for quad in &quads {
                let Item::Rect { position, size, .. } = *quad else {
                    panic!("the scope is rectangles only: {quad:?}");
                };
                let (min, max) = (position, position + size);
                assert!(
                    min.x >= -1.0 && min.y >= -1.0 && max.x <= w + 1.0 && max.y <= h + 1.0,
                    "{quad:?}"
                );
                // Nothing within 5 % of the frame's height of its centre.
                let near = Vec2::new(centre.x.clamp(min.x, max.x), centre.y.clamp(min.y, max.y));
                assert!(
                    near.distance(centre) > h * 0.05,
                    "{quad:?} at {width}×{height}"
                );
            }
        }
        // Half in, half as dark.
        let (full, half) = (scope(1280, 720, 1.0), scope(1280, 720, 0.5));
        let alpha = |item: &Item| match *item {
            Item::Rect { color, .. } => color.w,
            Item::Glyph { .. } | Item::Image { .. } => panic!("the scope is rectangles only"),
        };
        assert!((alpha(&half[0]) * 2.0 - alpha(&full[0])).abs() < 1e-6);
    }

    #[test]
    fn a_switch_lights_the_panel_and_fades() {
        let mut vitals = standard();
        let mut overlay = Overlay::default();
        overlay.draw(Some(&vitals), 1280, 720, 0.016);
        vitals.held = Instance::new(10, Weapon::Shotgun);
        let switched = overlay.draw(Some(&vitals), 1280, 720, 0.016);
        let settled = overlay.draw(Some(&vitals), 1280, 720, 1.0);
        // The glow behind the held silhouette, then none.
        assert_eq!(switched.len(), settled.len() + 1);
    }
}
