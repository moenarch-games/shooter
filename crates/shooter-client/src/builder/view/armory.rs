//! The Armory uses a disposable bench and the match's Arsenal. No preview input
//! reaches the draft until the player takes a configuration and places it.
pub(super) mod turret;
use super::*;
use shooter_sim::{
    Instance, Weapon,
    robot::{
        ModId, STANDARD, Tuning,
        parts::{CHASSIS_L, ENERGY_RIFLE},
    },
    weapons::{self, Arsenal, Delivery},
};

use shooter_sim::salvage::INSTALL_TICKS;

/// Replaying a transition never changes the configuration on the bench.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Demo {
    Fire,
    Reload,
    Attach,
    Detach,
    Destroy,
    Damage,
    Corrode,
}

impl Demo {
    pub const ALL: [Self; 7] = [
        Self::Fire,
        Self::Reload,
        Self::Attach,
        Self::Detach,
        Self::Destroy,
        Self::Damage,
        Self::Corrode,
    ];

    fn label(self, weapon: Weapon) -> &'static str {
        match self {
            Self::Fire => match weapon {
                Weapon::Grapple => "Launch",
                Weapon::EnergyBlade => "Swing",
                _ => "Fire",
            },
            Self::Reload => match weapon {
                Weapon::Grapple | Weapon::EnergyBlade => "Retract",
                Weapon::Laser => "Cool",
                Weapon::Flamethrower => "Shut off",
                Weapon::RailGun => "Charge",
                Weapon::AcidSprayer => "Flush",
                _ => "Reload",
            },
            Self::Attach => "Attach",
            Self::Detach => "Detach",
            Self::Destroy => "Destroy",
            Self::Damage => "Damage",
            Self::Corrode => "Acid",
        }
    }
}

/// The frame's height in units, and the least width everything has room in.
pub(super) const HEIGHT: f32 = 720.;
pub(super) const WIDTH: f32 = 1030.;
const MARGIN: f32 = 16.;

/// The Armory's two panels, for a frame `width` units wide.
#[derive(Clone, Copy)]
pub(super) struct Sheet {
    width: f32,
}

impl Sheet {
    const fn weapons(self) -> Rect {
        Rect::new(MARGIN, MARGIN, 248., HEIGHT - 2. * MARGIN)
    }

    const fn mods(self) -> Rect {
        Rect::new(
            self.width - MARGIN - 272.,
            MARGIN,
            272.,
            HEIGHT - 2. * MARGIN,
        )
    }
}

fn button(p: &mut Painter, r: Rect, label: &str, lit: bool, strong: bool) {
    let (fill, colour) = match (strong, lit) {
        (true, true) => (srgb(ORANGE, 1.), GRAPHITE),
        (true, false) => (srgb(ORANGE, 0.9), GRAPHITE),
        (false, true) => (srgb(STEEL, 1.), PALE),
        (false, false) => (srgb(STEEL, 0.75), PALE),
    };
    p.round_rect(r.x, r.y, r.width, r.height, 7., fill);
    let cell = panels::fitting(
        p,
        if r.height > 40. { 2.4 } else { 2. },
        r.width - 8.,
        label,
    );
    let y = r.y + (r.height - 7. * p.snap_cell(cell)) / 2.;
    let middle = r.x + r.width / 2.;
    panels::centred(p, middle, y, cell, r.width, label, srgb(colour, 1.));
}

fn weapons() -> impl Iterator<Item = &'static PartType> {
    // A special weapon is found in a match, never chosen here.
    BETA.parts
        .iter()
        .filter(|p| weapon_of(p).is_some() && !p.special)
}

fn choices(weapon: Weapon) -> impl Iterator<Item = Option<ModId>> {
    std::iter::once(None).chain(
        BETA.mods
            .iter()
            .filter(move |m| m.fits.contains(&weapon))
            .map(|m| Some(m.id)),
    )
}

#[derive(Clone, Debug)]
pub(super) struct Armory {
    kind: &'static PartType,
    modification: Option<ModId>,
    installed: Option<PartTypeId>,
    display: Option<Assembly>,
    mode: Demo,
    worn: bool,
    arsenal: Arsenal,
    tick: u32,
    elapsed: f32,
    last: Option<u32>,
    paused: bool,
    pub(super) dragging: bool,
    angle: Vec2,
    zoom: f32,
}

impl Builder {
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn armory_sheet(&self) -> Sheet {
        Sheet {
            width: self.size.0 as f32 / self.scale(),
        }
    }

    /// The open Armory's frame.
    pub(super) fn armory_frame(
        &mut self,
        robots: Option<&mut (&mut World, &mut Robots)>,
        seconds: f32,
    ) -> Option<(Scene, Vec<Item>)> {
        let (sheet, scale, origin, hover) = (
            self.armory_sheet(),
            self.scale(),
            self.origin(),
            self.hovered(),
        );
        let armory = self.armory.as_mut()?;
        let robots = robots.map(|(world, robots)| (&mut **world, &mut **robots));
        let (mut scene, mut items) = armory.frame(robots, seconds, sheet, scale, hover);
        if origin.y > 0. {
            for item in &mut items {
                let at = match item {
                    Item::Rect { position, .. } | Item::Image { position, .. } => position,
                    Item::Glyph { pen, .. } => pen,
                };
                *at += origin;
            }
            let ratio = 1. + 2. * origin.y / (HEIGHT * scale);
            scene.camera.fov_y = 2. * ((scene.camera.fov_y * 0.5).tan() * ratio).atan();
        }
        Some((scene, items))
    }

    pub(super) fn armory_action(&mut self, target: Target) {
        let Some(a) = self.armory.as_mut() else {
            return;
        };
        match target {
            Target::Armory => self.armory = None,
            Target::Inspect(id) => {
                if let Some(kind) = weapons().find(|p| p.id == id) {
                    a.select(kind, None);
                }
            }
            Target::Configure(id) if choices(a.weapon()).any(|m| m == id) => a.select(a.kind, id),
            Target::Playback => a.paused = !a.paused,
            Target::Demo(mode) => {
                a.mode = mode;
                a.paused = false;
                a.restart();
            }
            Target::ApplyMod if a.installed == Some(a.kind.id) => {
                let changed = self.bench.set_mod(a.modification);
                self.armory = None;
                self.refused(changed);
            }
            Target::TakeWeapon => {
                let (kind, modification) = (a.kind.id, a.modification);
                self.armory = None;
                self.act(Target::Catalogue(kind));
                self.dragging = false;
                self.face_pin = true;
                self.open(Tab::Guns);
                // A long mod takes more room: what fits is worked out with it.
                self.bench.hand_mod = modification.map(|id| (kind, id));
                self.fits_for = None;
            }
            _ => {}
        }
    }
}

impl Armory {
    pub(super) fn new(bench: &Workbench) -> Self {
        let mut a = Self {
            kind: &ENERGY_RIFLE,
            modification: None,
            installed: bench
                .selected
                .and_then(|id| bench.draft().part(id))
                .filter(|_| bench.hand.is_none())
                .map(|p| p.kind),
            display: None,
            mode: Demo::Fire,
            worn: false,
            arsenal: Arsenal::default(),
            tick: 0,
            elapsed: 0.,
            last: None,
            paused: false,
            dragging: false,
            angle: Vec2::new(0.38, 0.27),
            zoom: 1.,
        };
        let selected = bench.selected.and_then(|id| bench.draft().part(id));
        let id = bench.hand.or_else(|| selected.map(|p| p.kind));
        let kind = weapons()
            .find(|p| Some(p.id) == id)
            .unwrap_or(&ENERGY_RIFLE);
        let modification = if bench.hand.is_some() {
            bench.held_mod().filter(|_| bench.hand == Some(kind.id))
        } else {
            selected.and_then(|p| p.modification)
        };
        a.select(kind, modification);
        a
    }

    fn weapon(&self) -> Weapon {
        weapon_of(self.kind).expect("Armory lists only weapon parts")
    }

    fn select(&mut self, kind: &'static PartType, modification: Option<ModId>) {
        self.worn = false;
        self.kind = kind;
        self.modification = modification;
        self.restart();
        let mut bench = Workbench::new(STANDARD);
        self.display = None;
        if bench.new_frame(CHASSIS_L.id).is_err() {
            return;
        }
        bench.hand = Some(kind.id);
        bench.hand_mod = modification.map(|m| (kind.id, m));
        self.display = sockets(bench.draft()).iter().find_map(|s| {
            bench
                .placed(kind.id, s.part, s.socket, Orientation::IDENTITY)
                .ok()
                .map(|(build, _)| build)
        });
    }

    pub(super) fn zoom_by(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(0.55, 1.8);
    }

    pub(super) fn drag(&mut self, delta: Vec2) {
        if self.dragging {
            self.angle.x -= delta.x * 0.009;
            self.angle.y = (self.angle.y + delta.y * 0.008).clamp(-1.4, 1.4);
        }
    }

    pub(super) fn key(&self, code: KeyCode) -> Option<Target> {
        fn step<T: Copy + Eq>(iter: impl Iterator<Item = T>, current: T, back: bool) -> Option<T> {
            let all: Vec<_> = iter.collect();
            let at = all.iter().position(|v| *v == current)?;
            Some(all[(at + if back { all.len() - 1 } else { 1 }) % all.len()])
        }
        match code {
            KeyCode::Escape | KeyCode::KeyU => Some(Target::Armory),
            KeyCode::Enter => Some(Target::TakeWeapon),
            KeyCode::Space => Some(Target::Playback),
            KeyCode::Digit1 => Some(Target::Demo(Demo::Fire)),
            KeyCode::Digit2 => Some(Target::Demo(Demo::Reload)),
            KeyCode::Digit3 => Some(Target::Demo(Demo::Attach)),
            KeyCode::Digit4 => Some(Target::Demo(Demo::Detach)),
            KeyCode::Digit5 => Some(Target::Demo(Demo::Destroy)),
            KeyCode::Digit6 => Some(Target::Demo(Demo::Damage)),
            KeyCode::Digit7 => Some(Target::Demo(Demo::Corrode)),
            KeyCode::ArrowUp | KeyCode::ArrowDown => step(
                weapons().map(|p| p.id),
                self.kind.id,
                code == KeyCode::ArrowUp,
            )
            .map(Target::Inspect),
            KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::KeyM => step(
                choices(self.weapon()),
                self.modification,
                code == KeyCode::ArrowLeft,
            )
            .map(Target::Configure),
            _ => None,
        }
    }

    #[allow(clippy::cast_precision_loss)]
    pub(super) fn targets(&self, sheet: Sheet) -> Vec<(Rect, Target)> {
        let right = sheet.mods().x + 12.;
        let mut rows = vec![
            (Rect::new(28., 644., 224., 48.), Target::Armory),
            (Rect::new(right, 644., 248., 48.), Target::TakeWeapon),
        ];
        let width = (sheet.mods().x - 292. - 22. - Demo::ALL.len() as f32 * 6.)
            / (Demo::ALL.len() + 1) as f32;
        for (i, target) in Demo::ALL
            .into_iter()
            .map(Target::Demo)
            .chain([Target::Playback])
            .enumerate()
        {
            rows.push((
                Rect::new(292. + (width + 6.) * i as f32, 534., width, 36.),
                target,
            ));
        }
        if self.installed == Some(self.kind.id) && choices(self.weapon()).count() > 1 {
            rows.push((
                Rect::new(sheet.mods().x - 202., 644., 184., 48.),
                Target::ApplyMod,
            ));
        }
        rows.extend(weapons().enumerate().map(|(i, p)| {
            (
                Rect::new(28., 96. + i as f32 * 51., 224., 47.),
                Target::Inspect(p.id),
            )
        }));
        rows.extend(choices(self.weapon()).enumerate().map(|(i, m)| {
            (
                Rect::new(right, 96. + i as f32 * 48., 248., 44.),
                Target::Configure(m),
            )
        }));
        rows
    }

    fn tuning(&self) -> Tuning {
        self.modification
            .and_then(|id| BETA.modification(id))
            .map_or(Tuning::BASE, |m| m.tuning)
    }

    fn restart(&mut self) {
        if matches!(self.mode, Demo::Damage | Demo::Corrode) {
            self.worn = false;
        }
        self.tick = 0;
        self.last = None;
        self.elapsed = 0.;
        self.arsenal = Arsenal::default();
    }

    fn fire_tick(&mut self, held: Instance, delay: u32, firing: bool) {
        self.tick += 1;
        let requests = if firing && held.weapon.gun() {
            std::slice::from_ref(&held)
        } else {
            &[]
        };
        let fired =
            self.arsenal
                .trigger_tuned(None, None, requests, self.tick, |_| delay, |_| true);
        if !fired.is_empty() || (firing && !held.weapon.gun()) {
            self.last = Some(self.tick);
        }
    }

    // Seek to the last shot using the same magazine, cooldown and heat
    // transitions as play. Nothing here writes a fabricated load to a weapon.
    fn timing(&self, delay: u32) -> (u32, u32) {
        match self.weapon() {
            Weapon::EnergyRifle => (
                delay * (u32::from(weapons::RIFLE_MAG) - 1) + 1,
                u32::from(weapons::RELOAD_TICKS),
            ),
            Weapon::Laser => (
                u32::from(weapons::LASER_LIMIT) - 1,
                u32::from(weapons::LASER_LIMIT),
            ),
            Weapon::AcidSprayer => (300, 301),
            Weapon::Flamethrower => (90, 30),
            Weapon::PumpGun => (delay * 2 + 1, delay + 90),
            Weapon::Grapple => (1, 70),
            _ => (1, delay),
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn demo(&mut self, build: Assembly, dt: f32, frame: Mat4) -> RobotView<'static> {
        let weapon = self.weapon();
        let held = Instance::new(1, weapon);
        let delay = self.tuning().refire_ticks(weapon);
        let (burst, recovery) = self.timing(delay);
        let skip = if self.mode == Demo::Reload {
            burst.saturating_sub(if weapon == Weapon::Flamethrower {
                30
            } else {
                1
            })
        } else {
            0
        };
        let period = match self.mode {
            Demo::Fire | Demo::Reload => 30 + burst + recovery + 36,
            Demo::Attach | Demo::Detach => u32::from(INSTALL_TICKS) + 54,
            Demo::Destroy | Demo::Damage => 105,
            Demo::Corrode => 144,
        };
        let playing = matches!(self.mode, Demo::Fire | Demo::Reload);
        let mut restart = self.tick == 0;
        self.elapsed += dt * f32::from(shooter_sim::TICK_HZ);
        while self.elapsed >= 1. {
            self.elapsed -= 1.;
            if self.tick >= period {
                if matches!(self.mode, Demo::Damage | Demo::Corrode) {
                    self.elapsed = 0.;
                    break;
                }
                restart = true;
                self.tick = 0;
                self.last = None;
                self.arsenal = Arsenal::default();
            }
            if self.tick == 29 {
                for _ in 0..skip {
                    self.fire_tick(held, delay, true);
                }
                self.last = None;
            }
            let fire = playing && (29 + skip..29 + burst).contains(&self.tick);
            self.fire_tick(held, delay, fire);
        }
        let since = self.last.map_or(f32::INFINITY, |t| {
            ((self.tick - t) as f32 + self.elapsed) / f32::from(shooter_sim::TICK_HZ)
        });
        // Single-shot weapons recover in the second part of their firing
        // clip. Open on the spent mechanism, past the muzzle flash.
        let since = if self.mode == Demo::Reload
            && matches!(
                weapon,
                Weapon::RailGun | Weapon::RocketLauncher | Weapon::Shotgun
            ) {
            let spent = if weapon == Weapon::RocketLauncher {
                0.20
            } else {
                0.14
            };
            spent + if since.is_finite() { since } else { 0. }
        } else {
            since
        };
        let hook_out = if self.mode == Demo::Reload {
            self.tick < 30
        } else {
            since < 0.7
        };
        let travel = u8::try_from(self.tick.saturating_sub(22))
            .unwrap_or(u8::MAX)
            .min(INSTALL_TICKS);
        let remaining = match self.mode {
            Demo::Attach => INSTALL_TICKS - travel,
            Demo::Detach => travel,
            _ => 0,
        };
        if self.tick >= 30 && matches!(self.mode, Demo::Damage | Demo::Corrode) {
            self.worn = true;
        }
        let broken_for = (self.mode == Demo::Destroy && self.tick >= 30)
            .then(|| ((self.tick - 30) as f32 + self.elapsed) / f32::from(shooter_sim::TICK_HZ));
        let retract =
            self.mode == Demo::Reload && weapon == Weapon::EnergyBlade && self.last.is_some();
        RobotView {
            slot: BENCH_SLOT,
            build,
            glow: 0.,
            highlight: None,
            parts: crate::robots::PartStates {
                damaged: if self.worn { &[PartId(1)] } else { &[] },
                preview: self.tick.checked_sub(30).and_then(|ticks| {
                    let cause = match self.mode {
                        Demo::Damage => crate::robots::Cause::Impact,
                        Demo::Corrode => crate::robots::Cause::Acid,
                        _ => return None,
                    };
                    let age = (ticks as f32 + self.elapsed) / f32::from(shooter_sim::TICK_HZ);
                    Some(crate::robots::Reaction::new(held.part, cause, age))
                }),
                exhibit: Some(crate::robots::pose::Exhibit {
                    part: held.part,
                    frame: Some(frame),
                    remaining,
                    broken_for,
                    ignited: self.arsenal.ignited(),
                    restart,
                }),
                loads: self.arsenal.loads_at(self.tick),
                ..Default::default()
            },
            state: RobotState {
                center: BENCH_AT,
                forward: Vec3::X,
                velocity: Vec3::ZERO,
                hook: (weapon == Weapon::Grapple && hook_out)
                    .then(|| frame.transform_point3(Vec3::Y * 0.58)),
                since_fired: since,
                fired: held,
                tube: 0,
                recent: Default::default(),
                held: if retract { Instance::default() } else { held },
                energy: 1.,
                swing: (!retract && weapon == Weapon::EnergyBlade && since < 0.5)
                    .then_some(since * 2.),
                dead_for: None,
            },
        }
    }

    pub(super) fn frame(
        &mut self,
        robots: Option<(&mut World, &mut Robots)>,
        seconds: f32,
        sheet: Sheet,
        scale: f32,
        hover: Option<Target>,
    ) -> (Scene, Vec<Item>) {
        let dt = if self.paused {
            0.
        } else {
            seconds.clamp(0., 0.25)
        };
        let width = sheet.width;
        let (center, span) = match self.weapon() {
            Weapon::RocketLauncher => (0.23, 1.21),
            Weapon::RailGun => (0.305, 1.02),
            Weapon::Shotgun => (0.18, 1.07),
            Weapon::EnergyBlade => (0.17, 0.78),
            Weapon::Grapple => (0.26, 0.82),
            _ if self.modification == Some(shooter_sim::robot::LONG_BARREL) => (0.19, 0.65),
            _ => (0.19, 0.62),
        };
        let (offset_y, span) = match self.mode {
            Demo::Attach | Demo::Detach => (0.17, span + 0.43),
            Demo::Destroy => (0., span + 0.33),
            Demo::Corrode | Demo::Damage => (0., span + 0.22),
            _ if matches!(
                self.weapon(),
                Weapon::Laser | Weapon::AcidSprayer | Weapon::Flamethrower | Weapon::RailGun
            ) =>
            {
                (0.09, span + 0.21)
            }
            _ => (0., span),
        };
        let rotation = Quat::from_rotation_x(self.angle.y)
            * Quat::from_rotation_y(-self.angle.x)
            * Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2)
            * Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let rotation = if self.weapon() == Weapon::RocketLauncher {
            rotation * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)
        } else {
            rotation
        };
        let axis = if self.weapon() == Weapon::RocketLauncher {
            Vec3::NEG_Z
        } else {
            Vec3::Y
        };
        let offset = if self.weapon() == Weapon::RocketLauncher {
            Vec3::Y * 0.095
        } else {
            Vec3::ZERO
        };
        let frame = Mat4::from_rotation_translation(
            rotation,
            BENCH_AT - rotation * (axis * center + offset + Vec3::Y * offset_y),
        );
        let mut lights = Vec::new();
        let error = match (robots, self.display) {
            (Some((world, robots)), Some(build)) => {
                let view = self.demo(build, dt, frame);
                let result = robots.update(world, &[view], dt);
                if let Ok(drawn) = &result
                    && let Some(muzzle) = drawn.first().and_then(|d| d.muzzles.first())
                    && muzzle.weapon.gun()
                    && view.state.since_fired < 0.09
                {
                    let strength = (1. - view.state.since_fired / 0.09).powi(2);
                    lights.push(render_engine::scene::PointLight {
                        position: muzzle.position + muzzle.direction * 0.055 + Vec3::Y * 0.035,
                        color: crate::effects::tint(muzzle.weapon),
                        intensity: strength * 2400.,
                        range: 0.52,
                        radius: 0.04,
                        shadows: None,
                    });
                }
                result.err()
            }
            (None, _) => Some("Loading weapon kit".into()),
            _ => Some("No display mount".into()),
        };
        let distance =
            self.zoom * span * 720. / (width - 580.).clamp(360., 770.) / (2. * (0.33_f32).tan());
        let mut scene = scene::frame(
            BENCH_AT + Vec3::Z * distance,
            Vec3::NEG_Z,
            lights,
            &scene::Lighting {
                sun_direction: Vec3::new(0.45, -0.8, -0.6),
                ambient_brightness: 5800.,
                clear_color: Vec3::new(0.042, 0.075, 0.115),
                ..scene::Lighting::GREYBOX
            },
        );
        scene.camera.fov_y = 0.66;
        let mut p = Painter {
            quads: Vec::new(),
            scale,
        };
        self.paint(&mut p, sheet, hover);
        if let Some(error) = error {
            p.text(285., 360., 2., &error, srgb(RED, 1.));
        }
        (scene, p.quads)
    }
}

impl Armory {
    fn paint(&self, p: &mut Painter, sheet: Sheet, hover: Option<Target>) {
        let white = srgb(PALE, 1.);
        let muted = srgb(MUTED, 1.);
        let accent = srgb(ORANGE, 1.);
        let width = sheet.width;
        let right = sheet.mods().x + 20.;
        for r in [sheet.weapons(), sheet.mods()] {
            p.round_rect(r.x, r.y, r.width, r.height, 10., srgb(GRAPHITE, 0.86));
        }
        let weapon = self.weapon();
        let tuning = self.tuning();
        let modification = self.modification.and_then(|id| BETA.modification(id));
        let points = self.kind.points + modification.map_or(0, |m| m.points);
        let mass = self.kind.mass + modification.map_or(0, |m| m.mass);
        p.text(38., 36., 3.5, "Armory", white);
        p.text(38., 70., 2., "Weapons", accent);
        p.text(right, 36., 3.5, "Mods", white);
        p.text(right, 70., 2., "Choose one", accent);
        let mut number = 0;
        for (r, target) in self.targets(sheet) {
            let hot = hover == Some(target);
            let (label, value, active) = match target {
                Target::Inspect(id) => {
                    let Some(kind) = BETA.part_type(id) else {
                        continue;
                    };
                    number += 1;
                    (kind.label, format!("{number:02}"), id == self.kind.id)
                }
                Target::Configure(id) => {
                    let m = id.and_then(|id| BETA.modification(id));
                    (
                        id.map_or("Stock", mod_name),
                        m.map_or_else(String::new, |m| format!("+{} PT", m.points)),
                        id == self.modification,
                    )
                }
                _ => {
                    let label = match target {
                        Target::Armory => "Back",
                        Target::ApplyMod => "Apply mod",
                        Target::Demo(mode) => mode.label(weapon),
                        Target::Playback if self.paused => "Play",
                        Target::Playback => "Pause",
                        _ => "Take weapon",
                    };
                    button(
                        p,
                        r,
                        label,
                        hot,
                        target == Target::TakeWeapon || target == Target::Demo(self.mode),
                    );
                    continue;
                }
            };
            if active || hot {
                p.round_rect(
                    r.x,
                    r.y,
                    r.width,
                    r.height,
                    5.,
                    if active {
                        srgb(ORANGE, 0.18)
                    } else {
                        srgb(PALE, 0.08)
                    },
                );
            }
            if active {
                p.rect(r.x, r.y + 6., 3., r.height - 12., accent);
            }
            p.text(
                r.x + 10.,
                r.y + 14.,
                if text_width(label, 2.5) > r.width - 50. {
                    2.
                } else {
                    2.5
                },
                label,
                if active { accent } else { white },
            );
            p.text_right(r.x + r.width - 10., r.y + 15., 2., &value, muted);
        }
        let left = 292.;
        let end = width - 316.;
        let title = self.kind.label;
        let size = (5. * (end - left) / text_width(title, 5.)).min(5.);
        p.text(left, 46., size, title, white);
        let role = match weapon {
            Weapon::EnergyRifle => "Automatic   /   Box magazine",
            Weapon::Shotgun => "Scatter   /   Break action",
            Weapon::PumpGun => "Scatter   /   Eight-shell drum",
            Weapon::Laser => "Beam   /   Thermal cutoff",
            Weapon::Flamethrower => "Area burn   /   Delayed ignition",
            Weapon::AcidSprayer => "Special   /   Sealed acid tank",
            Weapon::FuelGun => "Support   /   Refuel, soak, slick",
            Weapon::RocketLauncher => "Explosive   /   Splash damage",
            Weapon::RailGun => "Precision   /   Instant hit",
            Weapon::Grapple => "Traversal   /   Magnetic tether",
            Weapon::EnergyBlade => "Melee   /   Sweeping strike",
        };
        p.text(left, 100., 2., role, accent);
        p.text(left, 142., 2., "Drag to rotate   /   Wheel to zoom", muted);
        p.text(left, 502., 2., "Animation    1 - 7", muted);
        if let Some(m) = modification {
            p.text(left, 592., 2., "Compared with stock", accent);
            let mut changes = vec![format!("+{} kg", m.mass)];
            for (name, percent) in [
                ("damage", tuning.damage_percent),
                ("range", tuning.range_percent),
                ("energy", tuning.energy_percent),
            ] {
                if percent != 100 {
                    changes.push(format!("{:+}% {name}", i32::from(percent) - 100));
                }
            }
            if m.id.optic() {
                changes.push(format!("{} zoom", mod_name(m.id)));
            }
            p.text(left, 620., 2., &changes.join("   /   "), white);
            if tuning.refire_ticks(weapon) != weapon.refire_ticks() {
                p.text(
                    left,
                    650.,
                    2.,
                    &format!(
                        "Interval   {} to {} ticks",
                        weapon.refire_ticks(),
                        tuning.refire_ticks(weapon)
                    ),
                    white,
                );
            }
        } else {
            p.text(left, 602., 2., "Arrows   Browse weapons and mods", muted);
            p.text(left, 634., 2., "Space   Play or pause", muted);
            p.text(left, 666., 2., "Enter   Take weapon", muted);
        }
        let note = match modification {
            Some(m) if m.id.optic() => "Digital sight / single aim",
            Some(m) if m.heavy => "Two-cell mount",
            Some(_) => "Firing modification",
            None if choices(weapon).count() == 1 => "No compatible mods",
            None => "Factory configuration",
        };
        p.text(right, 442., 2., note, accent);
        let (hit, reach) = match tuning.delivery(weapon) {
            Delivery::Hitscan {
                damage,
                range_units,
            }
            | Delivery::Bullet {
                damage,
                range_units,
            } => (
                if weapon.continuous() {
                    format!("{damage} / tick")
                } else {
                    format!("{damage}")
                },
                range_units,
            ),
            Delivery::Pellets { damage } => (
                format!("{} x {damage}", weapons::PELLETS.len()),
                weapons::PELLET_RANGE_UNITS,
            ),
            Delivery::Rocket => (
                format!("{} splash", weapons::SPLASH_DAMAGE),
                i32::try_from(weapons::ROCKET_LIFETIME_TICKS).unwrap_or_default()
                    * weapons::ROCKET_SPEED_UNITS_PER_SECOND
                    / i32::from(shooter_sim::TICK_HZ),
            ),
            Delivery::Flame { damage } => (format!("{damage} / tick"), weapons::FLAME_REACH_UNITS),
            Delivery::Grapple => ("Pull".into(), shooter_sim::grapple::RANGE_UNITS),
            Delivery::Melee => (
                shooter_sim::melee::DAMAGE.to_string(),
                shooter_sim::melee::REACH_UNITS,
            ),
            Delivery::Liquid(liquid) => (
                match liquid {
                    shooter_sim::liquids::Liquid::Fuel => "Stream".into(),
                    shooter_sim::liquids::Liquid::Acid => {
                        format!("{} / drop", shooter_sim::liquids::ACID_HIT_DAMAGE)
                    }
                },
                // As far as a stream reaches at 45°.
                shooter_sim::liquids::STREAM_SPEED * shooter_sim::liquids::STREAM_SPEED
                    / -shooter_sim::player::GRAVITY.y
                    / shooter_sim::SUBUNITS_PER_UNIT,
            ),
        };
        let resource = panels::resource_text(weapon.resource());
        let energy = tuning.energy(weapon);
        let stats = [
            ("Build", format!("{points} pt   /   {mass} kg")),
            ("Impact", hit),
            (
                "Range",
                if reach > 0 {
                    format!("{:.1} m", f64::from(reach) * 0.01)
                } else {
                    "Arc".into()
                },
            ),
            (
                "Interval",
                if weapon.continuous() {
                    "Continuous".into()
                } else {
                    format!("{:.2} s", f64::from(tuning.refire_ticks(weapon)) / 60.)
                },
            ),
            (
                resource,
                if weapon.continuous() {
                    format!("{:.1} / s", f64::from(energy) * 0.06)
                } else {
                    format!("{:.1} / use", f64::from(energy) / 1000.)
                },
            ),
            (
                "Supply",
                self.kind.magazine.map_or_else(
                    || "Internal".into(),
                    |m| format!("{} {:?}", m.capacity, m.ammo),
                ),
            ),
        ];
        let mut y = 474.;
        for (key, value) in stats {
            p.text(right, y, 2., key, muted);
            p.text_right(width - 36., y, 2., &value, white);
            y += 26.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shooter_sim::robot::{LONG_BARREL, OVERCHARGER, SURVEY, parts::LASER};

    #[test]
    fn every_compatible_configuration_uses_the_bench_and_match_tuning() {
        let mut a = Armory::new(&Workbench::new(STANDARD));
        // Every weapon but the special ones, which are found in a match, never chosen.
        let special = BETA.parts.iter().filter(|kind| kind.special).count();
        assert_eq!(weapons().count(), Weapon::ALL.len() - special);
        for kind in weapons() {
            let gun = weapon_of(kind).unwrap();
            for choice in choices(gun) {
                a.select(kind, choice);
                let build = a.display.unwrap();
                let view = a.demo(build, 0.25, Mat4::IDENTITY);
                assert_eq!(
                    build.part(view.state.held.part).unwrap().modification,
                    choice
                );
                assert_eq!(a.tuning(), BETA.tuning(&build, view.state.held));
                assert_eq!(view.state.held.weapon, gun);
                a.demo(build, 0.25, Mat4::IDENTITY);
                assert_eq!(a.last, Some(30));
            }
        }
    }

    #[test]
    fn mechanical_demos_are_reversible_and_never_fire() {
        let mut a = Armory::new(&Workbench::new(STANDARD));
        for kind in weapons() {
            a.select(kind, None);
            let mut travel = Vec::new();
            for mode in [
                Demo::Attach,
                Demo::Detach,
                Demo::Destroy,
                Demo::Damage,
                Demo::Corrode,
            ] {
                a.mode = mode;
                a.restart();
                for tick in 1..=80 {
                    let view = a.demo(a.display.unwrap(), 1. / 60., Mat4::IDENTITY);
                    let preview = view.parts.exhibit.unwrap();
                    assert_eq!(a.last, None);
                    assert_eq!(
                        preview.broken_for.is_some(),
                        mode == Demo::Destroy && tick >= 30
                    );
                    match mode {
                        Demo::Attach => travel.push(preview.remaining),
                        Demo::Detach => {
                            assert_eq!(travel[tick - 1] + preview.remaining, INSTALL_TICKS)
                        }
                        Demo::Destroy => assert_eq!(preview.remaining, 0),
                        Demo::Damage | Demo::Corrode => {
                            assert_eq!(preview.remaining, 0);
                            assert_eq!(view.parts.preview.is_some(), tick >= 30);
                        }
                        Demo::Fire | Demo::Reload => unreachable!(),
                    }
                }
            }
            assert_eq!(travel[0], INSTALL_TICKS);
            assert_eq!(travel[79], 0);
        }
    }

    #[test]
    fn damage_outlasts_both_effects_and_survives_firing_until_a_fresh_preview() {
        let mut a = Armory::new(&Workbench::new(STANDARD));
        for mode in [Demo::Damage, Demo::Corrode] {
            a.select(&ENERGY_RIFLE, Some(LONG_BARREL));
            let build = a.display.unwrap();
            a.mode = mode;
            a.restart();
            assert!(a.demo(build, 0.2, Mat4::IDENTITY).parts.damaged.is_empty());
            for next in [mode, Demo::Fire, Demo::Reload] {
                a.mode = next;
                a.restart();
                let view = a.demo(build, 5., Mat4::IDENTITY);
                assert_eq!(view.parts.damaged, [view.state.held.part]);
            }
            a.select(&ENERGY_RIFLE, None);
            assert!(
                a.demo(a.display.unwrap(), 0., Mat4::IDENTITY)
                    .parts
                    .damaged
                    .is_empty()
            );
        }
    }

    #[test]
    fn recovery_reaches_the_matches_load_state() {
        use weapons::Load;
        let mut a = Armory::new(&Workbench::new(STANDARD));
        for kind in weapons() {
            a.select(kind, None);
            a.mode = Demo::Reload;
            let view = a.demo(a.display.unwrap(), 0.5, Mat4::IDENTITY);
            let load = view.parts.loads.get(PartId(1));
            let reached = match a.weapon() {
                Weapon::EnergyRifle => matches!(load, Load::Reloading(_)),
                Weapon::Laser => matches!(load, Load::Laser { locked: true, .. }),
                Weapon::PumpGun => matches!(load, Load::Drum(3)),
                _ => continue,
            };
            assert!(reached, "{:?} {load:?}", a.weapon());
        }
    }

    #[test]
    fn retract_starts_with_the_hook_out_and_charge_skips_the_flash() {
        let mut a = Armory::new(&Workbench::new(STANDARD));
        a.mode = Demo::Reload;
        for kind in weapons() {
            a.select(kind, None);
            let build = a.display.unwrap();
            let start = a.demo(build, 0., Mat4::IDENTITY);
            let recovery = a.demo(build, 0.5, Mat4::IDENTITY);
            match a.weapon() {
                Weapon::Grapple => {
                    assert!(start.state.hook.is_some());
                    assert!(recovery.state.hook.is_none());
                }
                Weapon::Shotgun | Weapon::RocketLauncher | Weapon::RailGun => {
                    assert!(recovery.state.since_fired > 0.13);
                    assert!(recovery.state.since_fired.is_finite());
                }
                _ => {}
            }
        }
    }

    #[test]
    fn browsing_and_cancelling_leave_the_draft_and_history_alone() {
        let mut b = Builder::new(STANDARD, Stage::Workshop);
        b.key(KeyCode::KeyU);
        b.act(Target::Inspect(LASER.id));
        b.act(Target::Configure(Some(OVERCHARGER)));
        assert_eq!(b.armory.as_ref().unwrap().modification, None);
        b.key(KeyCode::ArrowRight);
        b.key(KeyCode::Space);
        assert!(b.armory.as_ref().unwrap().paused);
        assert_eq!(b.key(KeyCode::Escape), None);
        assert!(b.armory.is_none());
        assert_eq!(*b.bench.draft(), STANDARD);
        assert_eq!(b.bench.history(), (false, false));
    }

    #[test]
    fn taking_a_mod_uses_its_footprint_and_applies_to_one_copy() {
        let mut b = Builder::new(STANDARD, Stage::Workshop);
        b.bench.new_frame(CHASSIS_L.id).unwrap();
        let bare = *b.bench.draft();
        b.act(Target::Armory);
        b.act(Target::Configure(Some(LONG_BARREL)));
        b.key(KeyCode::Enter);
        let proposal = sockets(&bare)
            .iter()
            .find_map(|s| {
                b.held_proposal(s.part, s.socket)
                    .filter(|p| p.verdict.is_ok())
            })
            .unwrap();
        assert_eq!(proposal.footprint.len(), 2);
        let id = b.bench.commit_proposal(&proposal).unwrap();
        assert_eq!(
            b.bench.draft().part(id).unwrap().modification,
            Some(LONG_BARREL)
        );
        b.bench.hand = None;
        b.act(Target::Armory);
        b.act(Target::Configure(Some(SURVEY)));
        b.act(Target::ApplyMod);
        assert_eq!(b.bench.draft().part(id).unwrap().modification, Some(SURVEY));
        b.bench.undo().unwrap();
        assert_eq!(*b.bench.draft(), proposal.verdict.unwrap());
        b.bench.undo().unwrap();
        assert_eq!(*b.bench.draft(), bare);
        b.act(Target::Catalogue(ENERGY_RIFLE.id));
        assert_eq!(b.bench.hand_mod, None);
    }

    #[test]
    fn clicks_follow_the_visible_catalog_at_different_surface_sizes() {
        for (w, h) in [(1280, 720), (1024, 768), (800, 900)] {
            let mut b = Builder::new(STANDARD, Stage::Workshop);
            b.resize(w * 2, h * 2);
            b.act(Target::Armory);
            b.frame(None, w, h, 0.);
            for (r, action) in b.targets() {
                let at = b.window_pixels(Vec2::new(r.x + r.width / 2., r.y + r.height / 2.));
                b.cursor_moved(at.x, at.y);
                assert_eq!(b.target(), Some(action));
            }
        }
    }
}
