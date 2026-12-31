//! Weapon effects as render-engine lights and particles: muzzle flashes, beam trails, impact
//! sparks and grit, blade strikes, the laser's beam, flames and their ignition, shotgun pellet
//! tracers, rockets' flight and smoke, explosions, and a self-destruct's warning light and blast (shooter#131).
//! The simulation's [`Event`]s start them;
//! they live on their own clock (presentation only, never fed back into the simulation). A
//! ranged shot is drawn from where the simulation fired it: its weapon's authoritative muzzle
//! ([`shooter_sim::aim`]), so its flash, beam, pellets and rocket start where its hits are
//! resolved. The grapple still leaves the eye in the simulation and is drawn from the launcher's
//! muzzle frame in the weapons kit, as the fighter's robot was drawn that frame
//! ([`crate::robots::Muzzle`]; a fighter not drawn as a robot from the stand-in gun's barrel,
//! [`gun_pose`]).

pub(crate) mod blast;
mod flight;
mod laser;

use crate::gfx::{EmitterId, World};
use crate::liquid::LiquidView;
use crate::ordnance::Flying;
use crate::robots::Muzzle;
use crate::scene::{METRES_PER_UNIT, gun_pose};
use render_engine::glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use render_engine::particles::{
    ColorBlend, ColorOverLife, Emitter, Gradient, InitModifier, Orient, ParticleBlend,
    ShapeDimension, Spawner, Value,
};
use render_engine::scene::PointLight;
use shooter_sim::damage::Hitboxes;
use shooter_sim::liquid::{Fluid, Pool};
use shooter_sim::weapons::Delivery;
use shooter_sim::wire::{PelletState, RocketState};
use shooter_sim::{Event, MapId, TICK_HZ, Weapon, physics};

/// Rockets trail exhaust from this many ticks after launch (about 1.2 m out), so that it never
/// fills the shooter's view.
const EXHAUST_AFTER_TICKS: u32 = 3;

/// How far a rocket's blast is drawn to reach (metres).
const BLAST_REACH: f32 = 3.0;

/// A self-destruct's warning colour (shooter#131): a hot red.
const WARNING: Vec3 = Vec3::new(1.0, 0.08, 0.04);

/// A weapon's energy colour (linear, roughly unit brightness).
#[must_use]
pub const fn tint(weapon: Weapon) -> Vec3 {
    match weapon {
        Weapon::EnergyRifle => Vec3::new(1.0, 0.46, 0.11),
        Weapon::RailGun => Vec3::new(0.12, 0.65, 1.0),
        Weapon::RocketLauncher => Vec3::new(1.0, 0.55, 0.15),
        Weapon::Grapple => Vec3::new(0.45, 1.0, 0.55),
        Weapon::EnergyBlade => Vec3::new(1.0, 0.25, 0.6),
        Weapon::PumpGun | Weapon::Shotgun => Vec3::new(1.0, 0.85, 0.3),
        Weapon::Laser => Vec3::new(1.0, 0.018, 0.095),
        Weapon::AcidSprayer => Vec3::new(0.39, 0.83, 0.095),
        Weapon::OilSprayer => Vec3::new(0.42, 0.25, 0.07),
        Weapon::Flamethrower => Vec3::new(1.0, 0.4, 0.05),
    }
}

fn units(value: [f32; 3]) -> Vec3 {
    Vec3::from(value) * METRES_PER_UNIT
}

/// Whether the flamethrower shot `Fired` at `index` of a tick's `events` is still igniting: no
/// flame follows it (the simulation emits a burning flame's `Beam` right after its `Fired`).
#[must_use]
pub fn igniting(events: &[Event], index: usize) -> bool {
    matches!(
        events.get(index),
        Some(Event::Fired {
            weapon: Weapon::Flamethrower,
            ..
        })
    ) && !matches!(
        events.get(index + 1),
        Some(Event::Beam {
            weapon: Weapon::Flamethrower,
            ..
        })
    )
}

/// A transform whose +Z points along `direction`, at `position`.
fn facing(position: Vec3, direction: Vec3) -> Mat4 {
    let rotation = Quat::from_rotation_arc(Vec3::Z, direction.normalize_or(Vec3::Z));
    Mat4::from_rotation_translation(rotation, position)
}

fn fade(color: Vec3, brightness: f32) -> ColorOverLife {
    let lit = (color * brightness).extend(1.0);
    ColorOverLife {
        gradient: Gradient::new(vec![(0.0, lit), (1.0, (color * brightness).extend(0.0))]),
        blend: ColorBlend::Overwrite,
    }
}

/// A burst-only emitter (no spawner of its own) with additive, round, unlit particles.
fn burst_emitter(capacity: u32, seed: u32, init: Vec<InitModifier>) -> Emitter {
    Emitter {
        capacity,
        spawner: Spawner::once(0.0),
        seed,
        init,
        accel: Vec3::ZERO,
        size_over_life: None,
        color_over_life: None,
        orient: Orient::CameraPlane,
        texture: None,
        roundness: 1.0,
        depth_fade: 0.0,
        lighting: None,
        fog: false,
        blend: ParticleBlend::Add,
        active: false,
        cosmetic: false,
    }
}

fn sizes(from: f32, to: f32) -> Option<Gradient<Vec2>> {
    Some(Gradient::new(vec![
        (0.0, Vec2::splat(from)),
        (1.0, Vec2::splat(to)),
    ]))
}

/// Sparks thrown along the transform's +Z.
fn sparks(color: Vec3, capacity: u32, seed: u32, spread: f32, speed: [f32; 2]) -> Emitter {
    Emitter {
        accel: Vec3::new(0.0, -9.8, 0.0),
        size_over_life: Some(Gradient::new(vec![
            (0.0, Vec2::new(0.12, 0.025)),
            (1.0, Vec2::new(0.03, 0.01)),
        ])),
        color_over_life: Some(fade(color, 6.0)),
        orient: Orient::AlongVelocity,
        ..burst_emitter(
            capacity,
            seed,
            vec![
                InitModifier::PositionSphere {
                    center: Vec3::ZERO,
                    radius: 0.02,
                    dimension: ShapeDimension::Volume,
                },
                InitModifier::VelocityCone {
                    direction: Vec3::Z,
                    spread,
                    speed: Value::Uniform {
                        min: speed[0],
                        max: speed[1],
                    },
                },
                InitModifier::Lifetime(Value::Uniform {
                    min: 0.12,
                    max: 0.35,
                }),
            ],
        )
    }
}

/// Glowing motes left along a beam, one per burst.
fn trail(color: Vec3, capacity: u32, seed: u32, size: f32, life: f32) -> Emitter {
    Emitter {
        size_over_life: sizes(size, size * 0.3),
        color_over_life: Some(fade(color, 4.0)),
        ..burst_emitter(
            capacity,
            seed,
            vec![
                InitModifier::Velocity(Value::Uniform {
                    min: Vec3::splat(-0.08),
                    max: Vec3::splat(0.08),
                }),
                InitModifier::Lifetime(Value::Const(life)),
            ],
        )
    }
}

/// The vapour acid gives off where it eats.
fn vapour() -> Emitter {
    let colour = Vec4::new;
    Emitter {
        accel: Vec3::Y * 0.5,
        size_over_life: Some(Gradient::new(vec![
            (0.0, Vec2::splat(0.04)),
            (0.3, Vec2::splat(0.13)),
            (1.0, Vec2::splat(0.32)),
        ])),
        color_over_life: Some(ColorOverLife {
            gradient: Gradient::new(vec![
                (0.0, colour(0.62, 0.85, 0.30, 0.0)),
                (0.12, colour(0.66, 0.82, 0.42, 0.34)),
                (0.5, colour(0.62, 0.68, 0.52, 0.18)),
                (1.0, colour(0.6, 0.62, 0.58, 0.0)),
            ]),
            blend: ColorBlend::Overwrite,
        }),
        blend: ParticleBlend::Alpha,
        ..burst_emitter(
            1_024,
            71,
            vec![
                InitModifier::PositionSphere {
                    center: Vec3::ZERO,
                    radius: 0.03,
                    dimension: ShapeDimension::Volume,
                },
                InitModifier::Velocity(Value::Uniform {
                    min: Vec3::new(-0.12, 0.15, -0.12),
                    max: Vec3::new(0.12, 0.5, 0.12),
                }),
                InitModifier::Lifetime(Value::Uniform { min: 0.5, max: 1.1 }),
            ],
        )
    }
}

/// The fire on burning oil.
fn blaze() -> Emitter {
    Emitter {
        accel: Vec3::Y * 1.6,
        depth_fade: 0.12,
        size_over_life: Some(Gradient::new(vec![
            (0.0, Vec2::splat(0.12)),
            (0.35, Vec2::splat(0.34)),
            (1.0, Vec2::splat(0.08)),
        ])),
        color_over_life: Some(ColorOverLife {
            gradient: Gradient::new(vec![
                (0.0, Vec4::new(0.9, 0.3, 0.05, 0.0)),
                (0.12, Vec4::new(1.5, 0.52, 0.08, 0.5)),
                (0.55, Vec4::new(0.8, 0.17, 0.015, 0.32)),
                (1.0, Vec4::new(0.12, 0.02, 0.004, 0.0)),
            ]),
            blend: ColorBlend::Overwrite,
        }),
        ..burst_emitter(
            2_048,
            83,
            vec![
                InitModifier::PositionSphere {
                    center: Vec3::Y * 0.05,
                    radius: 0.12,
                    dimension: ShapeDimension::Volume,
                },
                InitModifier::Velocity(Value::Uniform {
                    min: Vec3::new(-0.2, 0.4, -0.2),
                    max: Vec3::new(0.2, 1.1, 0.2),
                }),
                InitModifier::Lifetime(Value::Uniform {
                    min: 0.35,
                    max: 0.8,
                }),
            ],
        )
    }
}

/// A short-lived point light.
#[derive(Clone, Copy, Debug)]
struct Flash {
    position: Vec3,
    color: Vec3,
    lumens: f32,
    range: f32,
    age: f32,
    life: f32,
}

const WEAPONS: usize = Weapon::ALL.len();

pub struct Effects {
    rail: laser::Beams,
    /// The acid and the oil, by [`Fluid`].
    liquids: [LiquidView; 2],
    beams: laser::Beams,
    tracers: laser::Beams,
    shot: laser::Beams,
    /// Keep a short moving streak visible for three simulation ticks per segment.
    streaks: Vec<(Vec3, Vec3, u8)>,
    flares: laser::Beams,
    decals: crate::decals::Decals,
    muzzle: [EmitterId; WEAPONS],
    trail: [EmitterId; WEAPONS],
    impact: EmitterId,
    flame: EmitterId,
    vapour: EmitterId,
    blaze: EmitterId,
    /// Which burning spot flares up next.
    flare: usize,
    blasts: blast::Blasts,
    flight: flight::Flight,
    /// This tick's rockets: the muzzle each left (metres) and which way.
    launched: Vec<(Vec3, Vec3)>,
    flashes: Vec<Flash>,
    /// This tick's shots: where each left (units, as the simulation fired it) and where it is
    /// drawn from (metres: there, or the grapple's launcher), so its beam starts there too.
    shots: Vec<([f32; 3], Vec3)>,
}

fn index(weapon: Weapon) -> usize {
    usize::from(weapon.index())
}

/// Spacing of trail motes along a beam (metres) and their size and life, per weapon in
/// [`Weapon::ALL`] order (hitscan beams and shotgun pellets draw trails; the rocket's, the
/// blade's and the flamethrower's entries are unused).
const TRAIL: [(f32, f32, f32); WEAPONS] = [
    (0.24, 0.023, 0.065),
    (0.12, 0.07, 0.7),
    (1.0, 0.05, 0.1),
    (0.3, 0.035, 0.25),
    (1.0, 0.05, 0.1),
    (0.6, 0.03, 0.08),
    (0.1, 0.04, 0.035),
    (1.0, 0.05, 0.1),
    (0.6, 0.03, 0.08),
    (0.055, 0.046, 0.055),
    (0.055, 0.046, 0.055),
];

/// Flame spacing along the flame (metres) and puffs per step.
const FLAME_SPACING: f32 = 0.5;
const FLAME_PUFFS: u32 = 2;

fn flame(seed: u32) -> Emitter {
    Emitter {
        accel: Vec3::new(0.0, 2.0, 0.0),
        depth_fade: 0.25,
        size_over_life: sizes(0.15, 0.6),
        color_over_life: Some(ColorOverLife {
            gradient: Gradient::new(vec![
                (0.0, Vec4::new(6.0, 3.0, 0.8, 0.9)),
                (0.5, Vec4::new(3.0, 0.8, 0.1, 0.6)),
                (1.0, Vec4::new(0.4, 0.05, 0.0, 0.0)),
            ]),
            blend: ColorBlend::Overwrite,
        }),
        ..burst_emitter(
            4_096,
            seed,
            vec![
                InitModifier::PositionSphere {
                    center: Vec3::ZERO,
                    radius: 0.15,
                    dimension: ShapeDimension::Volume,
                },
                InitModifier::Velocity(Value::Uniform {
                    min: Vec3::splat(-0.4),
                    max: Vec3::splat(0.4),
                }),
                InitModifier::Lifetime(Value::Uniform {
                    min: 0.1,
                    max: 0.25,
                }),
            ],
        )
    }
}

impl Effects {
    /// Creates the emitters in `world`.
    pub fn new(world: &mut World) -> Self {
        let muzzle = Weapon::ALL.map(|weapon| {
            world.add_emitter(&sparks(
                tint(weapon),
                256,
                11 + index(weapon) as u32,
                0.35,
                [2.0, 6.0],
            ))
        });
        let trail = Weapon::ALL.map(|weapon| {
            let (_, size, life) = TRAIL[index(weapon)];
            world.add_emitter(&trail(
                tint(weapon),
                2_048,
                21 + index(weapon) as u32,
                size,
                life,
            ))
        });
        Self {
            rail: laser::Beams::rail(world),
            liquids: Fluid::ALL.map(|fluid| LiquidView::new(world, fluid)),
            beams: laser::Beams::new(world),
            tracers: laser::Beams::tracers(world),
            shot: laser::Beams::shot(world),
            streaks: Vec::new(),
            flares: laser::Beams::flashes(world),
            decals: crate::decals::Decals::new(world),
            muzzle,
            trail,
            impact: world.add_emitter(&sparks(
                Vec3::new(1.0, 0.8, 0.5),
                1_024,
                31,
                1.2,
                [2.0, 7.0],
            )),
            flame: world.add_emitter(&flame(61)),
            vapour: world.add_soft_emitter(&vapour(), &blast::puff()),
            blaze: world.add_soft_emitter(&blaze(), &blast::puff()),
            flare: 0,
            blasts: blast::Blasts::new(world),
            flight: flight::Flight::default(),
            launched: Vec::new(),
            flashes: Vec::new(),
            shots: Vec::new(),
        }
    }

    /// The arena whose faces take the marks from now on.
    pub fn enter(&mut self, world: &mut World, arena: shooter_sim::Arena) {
        self.decals.arena(world, arena);
    }

    /// Marks what `events` hit, `seconds` after the last frame, on the arena as `scenery` has it.
    pub fn mark<'a>(
        &mut self,
        world: &mut World,
        seconds: f32,
        scenery: &[shooter_sim::scenery::PlaceableState],
        events: impl Iterator<Item = &'a Event>,
    ) {
        self.decals.update(world, seconds, scenery, events);
    }

    fn flash(&mut self, position: Vec3, color: Vec3, lumens: f32, range: f32, life: f32) {
        self.flashes.push(Flash {
            position,
            color,
            lumens,
            range,
            age: 0.0,
            life,
        });
    }

    /// Where a shot from `from` (units) is drawn from: where this tick's `Fired` from there was
    /// drawn, else there.
    fn muzzle_of(&self, from: [f32; 3]) -> Vec3 {
        self.shots
            .iter()
            .rev()
            .find(|(fired, _)| *fired == from)
            .map_or_else(|| units(from), |(_, at)| *at)
    }

    /// Release retained geometry when leaving the match between ticks.
    pub(crate) fn reset(&mut self, world: &mut World) {
        self.rail.finish_tick(world);
        self.beams.finish_tick(world);
        self.tracers.finish_tick(world);
        self.flares.finish_tick(world);
        self.shot.finish_tick(world);
        self.streaks.clear();
        for liquid in &mut self.liquids {
            liquid.clear(world);
        }
        self.decals.clear(world);
        self.blasts.clear(world);
        self.flight = flight::Flight::default();
    }

    /// Starts the effects of a tick's events, each ranged shot from the simulation's muzzle, the
    /// grapple from its launcher where `muzzle` (a slot's weapon) says the robot drew it.
    pub fn play(
        &mut self,
        world: &mut World,
        events: &[Event],
        muzzle: impl Fn(u8, Weapon) -> Option<Muzzle>,
    ) {
        self.shots.clear();
        self.launched.clear();
        // Whose shots the beams are.
        let mut firing = u8::MAX;
        for (at, event) in events.iter().enumerate() {
            match *event {
                // The blade has no muzzle: its swing is drawn by the actors.
                Event::Fired {
                    weapon: Weapon::EnergyBlade,
                    ..
                } => {}
                // A blade strike: a spray of the blade's sparks and the white impact's.
                Event::Beam {
                    weapon: Weapon::EnergyBlade,
                    end,
                    normal,
                    ..
                } => {
                    let (end, normal) = (units(end), Vec3::from(normal));
                    let blade = tint(Weapon::EnergyBlade);
                    let at = facing(end + normal * 0.02, normal);
                    world.burst(self.muzzle[index(Weapon::EnergyBlade)], 36, at);
                    world.burst(self.impact, 14, at);
                    self.flash(end + normal * 0.15, blade, 200_000.0, 5.0, 0.15);
                }
                Event::Fired {
                    slot,
                    weapon,
                    from,
                    direction,
                    tube,
                    ..
                } => {
                    firing = slot;
                    let direction = Vec3::from(direction);
                    let muzzle = if weapon == Weapon::Grapple {
                        muzzle(slot, weapon).map_or_else(
                            || gun_pose(units(from), direction).1,
                            |muzzle| muzzle.position,
                        )
                    } else {
                        units(from)
                    };
                    self.shots.push((from, muzzle));
                    if weapon == Weapon::RocketLauncher {
                        self.launched.push((muzzle, direction));
                        self.blasts.launch(world, muzzle, direction);
                    }
                    // Continuous weapons fire every tick: a light glow, not a flash.
                    let (count, lumens) = match weapon {
                        Weapon::EnergyRifle => {
                            self.flash(muzzle, tint(weapon), 155_000., 2.6, 0.055);
                            self.flares.trace(world, muzzle, muzzle + direction * 0.19);
                            continue;
                        }
                        Weapon::RailGun => (24, 400_000.0),
                        Weapon::Shotgun if tube == 1 => {
                            let side = crate::camera::basis(direction).1 * 0.055;
                            for start in [muzzle - side, muzzle + side] {
                                self.flares.trace(world, start, start + direction * 0.31);
                            }
                            (48, 520_000.)
                        }
                        Weapon::PumpGun | Weapon::Shotgun => {
                            self.flares.trace(world, muzzle, muzzle + direction * 0.24);
                            (36, 380_000.0)
                        }
                        Weapon::Laser => {
                            self.flash(muzzle, tint(weapon), 7_000., 0.65, 0.04);
                            continue;
                        }
                        Weapon::Flamethrower => (1, 40_000.0),
                        _ => (8, 150_000.0),
                    };
                    world.burst(self.muzzle[index(weapon)], count, facing(muzzle, direction));
                    if igniting(events, at) {
                        // The ignition: a small pilot flame and a pale flicker at the nozzle.
                        world.burst(self.flame, 1, Mat4::from_translation(muzzle));
                        self.flash(muzzle, Vec3::new(0.5, 0.7, 1.0), 25_000.0, 2.0, 0.05);
                    } else {
                        self.flash(muzzle, tint(weapon), lumens, 6.0, 0.07);
                    }
                }
                // The flame: puffs of fire along it, licking the wall that cuts it short.
                Event::Beam {
                    weapon: Weapon::Flamethrower,
                    from,
                    end,
                    normal,
                    struck,
                } => {
                    let end = units(end);
                    let muzzle = self.muzzle_of(from);
                    let span = end - muzzle;
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let steps = (span.length() / FLAME_SPACING).ceil().max(1.0) as u32;
                    for step in 0..=steps {
                        #[allow(clippy::cast_precision_loss)]
                        let at = muzzle + span * (step as f32 / steps as f32);
                        world.burst(self.flame, FLAME_PUFFS, Mat4::from_translation(at));
                    }
                    if struck {
                        let normal = Vec3::from(normal);
                        world.burst(self.flame, 4, facing(end + normal * 0.1, normal));
                    }
                    self.flash(end, tint(Weapon::Flamethrower), 60_000.0, 4.0, 0.05);
                }
                Event::Beam {
                    weapon,
                    from,
                    end,
                    normal,
                    struck,
                } => {
                    let end = units(end);
                    let muzzle = self.muzzle_of(from);
                    if let Delivery::Liquid(fluid) = weapon.delivery() {
                        self.liquids[fluid as usize].spray(firing, muzzle, end - units(from));
                        continue;
                    }
                    if weapon == Weapon::RailGun {
                        self.rail.trace(world, muzzle, end);
                    }
                    if weapon == Weapon::Laser {
                        self.beams.trace(world, muzzle, end);
                    } else if weapon == Weapon::Grapple {
                        // Its rope is drawn from the robot's own magnet ([`crate::ordnance::Rope`]).
                    } else if weapon == Weapon::EnergyRifle {
                        self.streaks.push((muzzle, end, 0));
                    } else {
                        let (spacing, _, _) = TRAIL[index(weapon)];
                        let span = end - muzzle;
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        let steps = (span.length() / spacing).ceil() as u32;
                        for step in 0..steps {
                            #[allow(clippy::cast_precision_loss)]
                            let at = muzzle + span * (step as f32 / steps as f32);
                            world.burst(self.trail[index(weapon)], 1, Mat4::from_translation(at));
                        }
                    }
                    if struck {
                        let normal = Vec3::from(normal);
                        let count = match weapon {
                            Weapon::RailGun => 40,
                            Weapon::Laser => 3,
                            Weapon::EnergyRifle => 5,
                            _ => 10,
                        };
                        world.burst(self.impact, count, facing(end + normal * 0.02, normal));
                        if self.decals.on_arena(end, normal) {
                            let heavy = match weapon {
                                Weapon::RailGun => 1.0,
                                Weapon::Laser => 0.0,
                                _ => 0.2,
                            };
                            self.blasts.grit(world, end, normal, heavy);
                        } else if weapon != Weapon::Laser {
                            self.blasts.splinters(world, end, normal, count);
                        }
                        // One light per beam tick would swamp the scene: the laser's spot glows
                        // dimly.
                        match weapon {
                            Weapon::Laser => {
                                self.flash(end + normal * 0.1, tint(weapon), 20_000.0, 2.0, 0.04);
                            }
                            Weapon::EnergyRifle => {
                                self.flash(end + normal * 0.03, tint(weapon), 22_000., 1.1, 0.035)
                            }
                            _ => self.flash(end + normal * 0.1, tint(weapon), 80_000.0, 4.0, 0.1),
                        }
                    }
                }
                // A pellet's last stretch and its sparks; pellets share the muzzle's light.
                Event::Pellet {
                    from,
                    at,
                    normal,
                    launched: _,
                } => {
                    let end = units(at);
                    self.tracer(world, from, end);
                    let normal = Vec3::from(normal);
                    world.burst(self.impact, 3, facing(end + normal * 0.02, normal));
                    if self.decals.on_arena(end, normal) {
                        self.blasts.grit(world, end, normal, 0.1);
                    } else {
                        self.blasts.splinters(world, end, normal, 3);
                    }
                }
                Event::Exploded { at } => {
                    let at = units(at);
                    self.blast(world, at, BLAST_REACH);
                    self.flash(at, Vec3::new(1.0, 0.55, 0.2), 3_000_000.0, 14.0, 0.4);
                }
                // A self-destruct (shooter#131): a fireball as large as its reach, or a puff of
                // smoke and a spark when it carried nothing volatile.
                Event::Detonated {
                    at, damage, radius, ..
                } => {
                    let at = units(at);
                    #[allow(clippy::cast_precision_loss)]
                    let reach = radius as f32 * METRES_PER_UNIT;
                    if damage > 0 {
                        self.blast(world, at, reach);
                        self.flash(at, Vec3::new(1.0, 0.4, 0.15), 4_000_000.0, 6.0 * reach, 0.6);
                    } else {
                        world.burst(self.impact, 30, facing(at, Vec3::Y));
                        self.blasts.grit(world, at, Vec3::Y, 1.0);
                        self.flash(at, Vec3::new(1.0, 0.3, 0.2), 300_000.0, 4.0, 0.2);
                    }
                }
                // The countdown's own light is [`Effects::lights`]; arming flashes once.
                Event::Destruct {
                    at, armed: true, ..
                } => {
                    self.flash(units(at), WARNING, 600_000.0, 5.0, 0.25);
                }
                Event::Detached {
                    slot,
                    part,
                    destroyed: true,
                } => {
                    if let Some(at) = events.iter().find_map(|event| match event {
                        Event::Hit {
                            victim,
                            part: hit,
                            at,
                            ..
                        } if *victim == slot && *hit == part => Some(units(*at)),
                        _ => None,
                    }) {
                        world.burst(self.impact, 24, facing(at, Vec3::Y));
                        self.flash(at, WARNING, 90000., 1.8, 0.12);
                    }
                }
                Event::Destruct { armed: false, .. }
                | Event::Damaged { .. }
                | Event::Hit { .. }
                | Event::Killed { .. }
                | Event::Spawned { .. }
                | Event::RoundOver { .. }
                | Event::ModuleTaken { .. }
                | Event::ModuleSpent { .. }
                | Event::ModuleDropped { .. }
                | Event::DropTaken { .. }
                | Event::SalvageDropped { .. }
                | Event::SalvageTaken { .. }
                | Event::SalvageRefused { .. }
                | Event::AmmoDropped { .. }
                | Event::AmmoTaken { .. }
                | Event::Detached { .. } => {}
            }
        }
        self.streaks.retain_mut(|(from, to, age)| {
            *age += 1;
            let head = from.lerp(*to, f32::from(*age) / 3.);
            let tail = head + (*from - head).clamp_length_max(2.3);
            self.tracers.trace(world, tail, head);
            *age < 3
        });
        self.rail.finish_tick(world);
        self.beams.finish_tick(world);
        self.tracers.finish_tick(world);
        self.flares.finish_tick(world);
    }

    /// Trail motes along a pellet's stretch from `from` (units: the muzzle when it was launched
    /// this tick) to `to` (metres).
    fn tracer(&mut self, world: &mut World, from: [f32; 3], to: Vec3) {
        let start = units(from);
        // Preserve the pellet's simulated path and stop the streak at the hit.
        let tail = to + (start - to).clamp_length_max(0.85);
        self.shot.trace(world, tail, to);
        let (spacing, _, _) = TRAIL[index(Weapon::Shotgun)];
        let span = to - start;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = (span.length() / spacing).ceil() as u32;
        for step in 0..steps {
            #[allow(clippy::cast_precision_loss)]
            let at = start + span * (step as f32 / steps as f32);
            world.burst(
                self.trail[index(Weapon::Shotgun)],
                1,
                Mat4::from_translation(at),
            );
        }
    }

    /// Tracers along each shotgun pellet's stretch this simulation tick.
    pub fn pellets(&mut self, world: &mut World, pellets: &[PelletState]) {
        for pellet in pellets {
            self.tracer(world, pellet.from, units(pellet.to));
        }
        // Include final segments queued by play() for pellets that hit this tick.
        self.shot.finish_tick(world);
    }

    /// A tick's rockets, after [`Self::play`]: each on its way, with smoke behind it.
    pub fn rockets(&mut self, world: &mut World, rockets: &[RocketState]) {
        self.flight.tick(&self.launched, rockets);
        for (from, to, age) in self.flight.stretches() {
            if age >= EXHAUST_AFTER_TICKS {
                self.blasts.exhaust(world, from, to);
            }
        }
    }

    /// The rockets as drawn `blend` (0 to 1) of the way through the last tick.
    #[must_use]
    pub fn flying(&self, blend: f32) -> Vec<Flying> {
        self.flight.at(blend)
    }

    fn blast(&mut self, world: &mut World, at: Vec3, reach: f32) {
        let face = self.decals.nearest_face(at, 1.0);
        let against = face.map(|(spot, normal, _)| (spot, normal));
        self.blasts.blast(world, at, reach, against);
    }

    /// A tick of the liquids over `arena` (`map`'s) and `robots`, after [`Self::play`].
    pub fn flow(
        &mut self,
        arena: &physics::World,
        map: Option<MapId>,
        robots: &[Option<Hitboxes>],
    ) {
        for liquid in &mut self.liquids {
            liquid.flow(arena, map, robots);
        }
    }

    /// Meshes the liquids as they are now, after a look at the host's `pools`, with the acid that
    /// sticks to `robots`, and has the oil that burns flare up.
    pub fn draw_liquids(
        &mut self,
        world: &mut World,
        arena: &physics::World,
        pools: &[Pool],
        robots: &[crate::robots::Drawn],
    ) {
        /// Flares a tick at most, and how many spots share one.
        const FLARES: usize = 24;
        const SHARE: usize = 13;
        let [acid, oil] = &mut self.liquids;
        let clinging = (robots.iter()).flat_map(|robot| robot.clinging.acid.iter().copied());
        acid.draw(world, arena, pools, clinging);
        oil.draw(world, arena, pools, []);
        let spots = oil.flames.len();
        for _ in 0..spots.div_ceil(SHARE).min(FLARES) {
            // A stride with no pattern to it, over all of them in time.
            self.flare = (self.flare + 61) % 100_003;
            let at = oil.flames[self.flare % spots];
            world.burst(self.blaze, 1, Mat4::from_translation(at));
        }
    }

    /// A wisp of vapour at each of `points` (metres), where acid eats
    /// ([`crate::robots::corrosion::Clinging`]).
    pub fn fizz<'a>(&mut self, world: &mut World, points: impl IntoIterator<Item = &'a Vec3>) {
        for &point in points {
            world.burst(self.vapour, 1, Mat4::from_translation(point));
        }
    }

    /// Runs what moves between ticks on, `seconds` after the last frame.
    pub fn run(&mut self, world: &mut World, seconds: f32) {
        self.blasts.run(world, seconds);
    }

    /// Ages the flashes by `seconds` and returns the lights to draw this frame, with one light
    /// riding on each rocket and a red warning light pulsing over each robot whose self-destruct
    /// counts down (shooter#131: its centre in metres and the ticks left; twice a second, four
    /// times in the last second) (positions in metres).
    pub fn lights(
        &mut self,
        seconds: f32,
        rockets: &[Flying],
        warnings: &[(Vec3, u32)],
    ) -> Vec<PointLight> {
        for flash in &mut self.flashes {
            flash.age += seconds;
        }
        self.flashes.retain(|flash| flash.age < flash.life);
        let rocket_color = tint(Weapon::RocketLauncher);
        // Three lights at most for all the burning oil, each flickering on its own.
        let flames = &self.liquids[Fluid::Oil as usize].flames;
        let blazes = (0..flames.len().div_ceil(40).min(3)).map(|k| {
            #[allow(clippy::cast_precision_loss)]
            let flicker = 0.8 + 0.2 * ((self.flare * (k + 1)) as f32 * 0.013).sin();
            let at = flames[flames.len() * (2 * k + 1) / 6 % flames.len()];
            let color = Vec3::new(1.0, 0.42, 0.1);
            (at + Vec3::Y * 0.5, color, 120_000.0 * flicker, 6.0)
        });
        self.flashes
            .iter()
            .map(|flash| {
                let left = 1.0 - flash.age / flash.life;
                (
                    flash.position,
                    flash.color,
                    flash.lumens * left * left,
                    flash.range,
                )
            })
            .chain(
                rockets
                    .iter()
                    .map(|rocket| (rocket.at, rocket_color, 140_000.0, 6.0)),
            )
            .chain(warnings.iter().filter_map(|&(center, ticks)| {
                let period = if ticks < u32::from(TICK_HZ) { 15 } else { 30 };
                (ticks % period < period / 2).then_some((
                    center + Vec3::Y * 0.9,
                    WARNING,
                    900_000.0,
                    6.0,
                ))
            }))
            .chain(blazes)
            .map(|(position, color, intensity, range)| PointLight {
                position,
                color,
                intensity,
                range,
                radius: 0.05,
                shadows: None,
            })
            .collect()
    }
}
