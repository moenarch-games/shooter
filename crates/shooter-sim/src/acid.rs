//! The acid the sprayers throw: a liquid ([`physics_engine::fluid`]) beside the arena's world.
//!
//! A tick of spray is one droplet. It flies, splashes on what it meets, runs down walls and slopes,
//! spreads on the floor and is gone [`LIFE_TICKS`] after it left. The host's decides what is hurt
//! ([`crate::Session`]); a client runs one of its own from the streams it is shown, to draw, and
//! looks for what it missed among the host's pools ([`Acid::adopt`]).

use crate::damage::Hitboxes;
use crate::physics::{PhysicsError, World};
use physics_engine::approximate::Vector;
use physics_engine::fluid::{Droplet, DropletDesc, Liquid, LiquidConfig, Nozzle, Substance};
use std::collections::BTreeSet;

/// Ticks a droplet is there, from the nozzle on.
pub const LIFE_TICKS: u32 = 660;
/// Over its last ticks it dries up ([`Drop::left`]).
const DRYING_TICKS: u32 = 120;
/// How fast it leaves the nozzle, units a second: it reaches about six metres on level ground.
const SPEED: f32 = 783.0;
const DT: f64 = 1.0 / 60.0;
/// Most droplets at once, past which the oldest go: four sprayers at it without a pause.
const CAPACITY: usize = 1_300;
/// How far a droplet on a surface spreads about its point and how high above it a part is still
/// in it (units).
pub(crate) const REACH_UNITS: (f32, f32) = (18.0, 5.0);
/// Raster of the pools shown to those who join (units), and the most of them.
const POOL_UNITS: f32 = 50.0;
const MAX_POOLS: usize = 96;

/// A droplet's tag: whose it is, whether a robot has met it, and the tick it left.
const SPENT: u32 = 1 << 8;
const TICK_SHIFT: u32 = 9;

fn owner(tag: u32) -> usize {
    (tag & 0xff) as usize
}

fn age(tag: u32, tick: u32) -> u32 {
    (tick << TICK_SHIFT).wrapping_sub(tag >> TICK_SHIFT << TICK_SHIFT) >> TICK_SHIFT
}

const fn array(v: Vector) -> [f32; 3] {
    [v.0, v.1, v.2]
}

const fn vector(v: [f32; 3]) -> Vector {
    Vector(v[0], v[1], v[2])
}

/// A droplet that met a robot: the way it came in its last tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Splash {
    pub victim: usize,
    pub owner: usize,
    pub origin: [f32; 3],
    pub translation: [f32; 3],
}

/// A droplet to draw (units).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drop {
    pub position: [f32; 3],
    /// Units a second.
    pub velocity: [f32; 3],
    /// The point of the surface it lies on, its normal, and how deep the acid stands there.
    pub lying: Option<([f32; 3], [f32; 3], f32)>,
    /// 1, falling to 0 as it dries up.
    pub left: f32,
    /// Whose stream it left in, and at which tick.
    pub stream: (usize, u32),
}

#[derive(Clone, Debug)]
pub struct Acid {
    liquid: Liquid,
    tick: u32,
    /// Where the droplets were before the step, by id.
    before: Vec<(u32, [f32; 3], bool)>,
    splashes: Vec<Splash>,
}

impl Acid {
    /// None yet, over `world`, at `tick`.
    ///
    /// # Panics
    ///
    /// Never: its settings are valid.
    #[must_use]
    pub fn new(world: &World, tick: u32) -> Self {
        let config = LiquidConfig {
            spacing: 0.08,
            capacity: CAPACITY,
            filter: crate::physics::scenery_filter(),
            ..LiquidConfig::default()
        };
        let acid = Substance {
            viscosity: 6.0,
            friction: 10.0,
            cohesion: 4.0,
            splash: 0.3,
            boils_at: None,
            ..Substance::default()
        };
        Self {
            liquid: Liquid::new(world.engine(), config, &[acid])
                .expect("the acid's settings are valid"),
            tick,
            before: Vec::new(),
            splashes: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        self.liquid.clear();
        self.splashes.clear();
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.liquid.droplets().is_empty()
    }

    /// Droplets there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.liquid.droplets().len()
    }

    fn tag(&self, slot: usize) -> u32 {
        self.tick << TICK_SHIFT | (slot as u32 & 0xff)
    }

    /// One tick of `slot`'s sprayer at `from` along the unit `direction`.
    ///
    /// # Errors
    ///
    /// If `from` or `direction` is no number.
    pub fn spray(
        &mut self,
        slot: usize,
        from: [f32; 3],
        direction: [f32; 3],
    ) -> Result<(), PhysicsError> {
        let nozzle = Nozzle {
            position: vector(from),
            velocity: vector(direction.map(|d| d * SPEED)),
            radius: 2.0,
            spread: 0.02,
            rate: 60.0,
            substance: 0,
            temperature: None,
            tag: self.tag(slot),
        };
        self.liquid
            .pour(&nozzle, DT)
            .map_err(|failure| crate::physics::failed("the acid's nozzle", &failure))
    }

    /// One tick against `world` and the robots in `parts`, by slot. A droplet that meets a robot
    /// other than its owner's stops there, hurts it once ([`Self::splashes`]) and drips on down.
    ///
    /// # Errors
    ///
    /// If a query of the world fails.
    pub fn step(&mut self, world: &World, parts: &[Option<Hitboxes>]) -> Result<(), PhysicsError> {
        self.splashes.clear();
        self.tick = self.tick.wrapping_add(1);
        if self.is_empty() {
            return Ok(());
        }
        let tick = self.tick;
        self.liquid.retain(|d| age(d.tag, tick) <= LIFE_TICKS);
        self.before.clear();
        (self.before).extend(
            (self.liquid.droplets().iter()).map(|d| (d.id, array(d.position), d.support.is_some())),
        );
        self.liquid
            .step(world.engine(), DT)
            .map_err(|failure| crate::physics::failed("the acid's step", &failure))?;
        // A ball about each robot: most droplets are near none.
        let robots: Vec<(usize, &Hitboxes, [f32; 3], f32)> = (parts.iter().enumerate())
            .filter_map(|(slot, parts)| {
                let parts = parts.as_ref()?;
                let (centre, radius) = parts.ball()?;
                Some((slot, parts, centre, radius))
            })
            .collect();
        if robots.is_empty() {
            return Ok(());
        }
        let (before, splashes) = (&self.before, &mut self.splashes);
        let mut at = 0;
        self.liquid.retain(|d| {
            while before[at].0 != d.id {
                at += 1;
            }
            let (_, origin, lay) = before[at];
            if !lay && d.tag & SPENT == 0 {
                let translation = [0, 1, 2].map(|i| array(d.position)[i] - origin[i]);
                let run = libm::sqrtf(translation.iter().map(|t| t * t).sum());
                let met = (robots.iter())
                    .filter(|(slot, _, centre, radius)| {
                        let gap: f32 = (0..3).map(|i| (centre[i] - origin[i]).powi(2)).sum();
                        *slot != owner(d.tag) && gap <= (radius + run) * (radius + run)
                    })
                    .filter_map(|(slot, parts, ..)| {
                        Some((parts.first(origin, translation)?, *slot))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                if let Some((fraction, victim)) = met {
                    splashes.push(Splash {
                        victim,
                        owner: owner(d.tag),
                        origin,
                        translation,
                    });
                    d.position = vector([0, 1, 2].map(|i| origin[i] + translation[i] * fraction));
                    d.velocity = d.velocity * -0.08;
                    d.support = None;
                    d.tag |= SPENT;
                }
            }
            true
        });
        Ok(())
    }

    /// The droplets that met a robot in the last step.
    #[must_use]
    pub fn splashes(&self) -> &[Splash] {
        &self.splashes
    }

    fn lying(&self) -> impl DoubleEndedIterator<Item = (&Droplet, [f32; 3], [f32; 3])> {
        (self.liquid.droplets().iter())
            .filter_map(|d| Some((d, array(d.support?.point), array(d.support?.normal))))
    }

    /// Where acid lies on the arena, newest first: the point, the surface's normal and its owner.
    pub(crate) fn wet(&self) -> impl Iterator<Item = ([f32; 3], [f32; 3], usize)> {
        self.lying()
            .rev()
            .map(|(d, at, normal)| (at, normal, owner(d.tag)))
    }

    /// A coarse picture of where it lies, for those who missed the spraying.
    #[must_use]
    pub fn pools(&self) -> Vec<([f32; 3], [f32; 3])> {
        let mut cells = BTreeSet::new();
        (self.lying().rev())
            .filter(|(d, at, _)| {
                #[allow(clippy::cast_possible_truncation)]
                let cell = at.map(|x| libm::floorf(x / POOL_UNITS) as i32);
                age(d.tag, self.tick) + DRYING_TICKS < LIFE_TICKS && cells.insert(cell)
            })
            .take(MAX_POOLS)
            .map(|(_, at, normal)| (at, normal))
            .collect()
    }

    /// Adds acid at the host's `pools` with none near: a client that joined late or lost a
    /// stream. It stays for half a life, for nobody says how old it is.
    pub fn adopt(&mut self, pools: &[([f32; 3], [f32; 3])]) {
        let near = 1.7 * POOL_UNITS;
        for &(at, normal) in pools {
            let there = self.liquid.droplets().iter().any(|d| {
                (0..3)
                    .map(|i| (array(d.position)[i] - at[i]).powi(2))
                    .sum::<f32>()
                    < near * near
            });
            if there {
                continue;
            }
            let tag = (self.tick.wrapping_sub(LIFE_TICKS / 2)) << TICK_SHIFT | SPENT | 0xff;
            // A few side by side: a pool is no lone drop.
            for (x, z) in [(0.0, 0.0), (9.0, 4.0), (-7.0, 7.0), (2.0, -10.0)] {
                let lift = 6.0;
                let place = [
                    at[0] + normal[0] * lift + x,
                    at[1] + normal[1] * lift,
                    at[2] + normal[2] * lift + z,
                ];
                let droplet = DropletDesc {
                    tag,
                    ..DropletDesc::new(vector(place), vector(normal.map(|n| n * -20.0)))
                };
                // A place that is no number is nothing to draw.
                let _ = self.liquid.add(droplet);
            }
        }
    }

    /// Every droplet, to draw.
    pub fn drops(&self) -> impl Iterator<Item = Drop> {
        self.liquid.droplets().iter().map(|d| {
            let to_go = LIFE_TICKS.saturating_sub(age(d.tag, self.tick));
            #[allow(clippy::cast_precision_loss)]
            let left = (to_go as f32 / DRYING_TICKS as f32).min(1.0);
            Drop {
                position: array(d.position),
                velocity: array(d.velocity),
                lying: (d.support).map(|s| (array(s.point), array(s.normal), d.depth)),
                left,
                stream: (owner(d.tag), d.tag >> TICK_SHIFT),
            }
        })
    }

    /// Radius of a droplet as a ball (units).
    #[must_use]
    pub fn radius(&self) -> f32 {
        self.liquid.radius()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{BodyId, RampRise, RigidBody, Vec3i};

    fn floor() -> World {
        let mut world = World::new(Vec3i::new(0, 0, 0));
        world.add_body(RigidBody::floor(BodyId(1), 0)).unwrap();
        world
    }

    #[test]
    fn a_stream_lands_spreads_and_dries_up() {
        let world = floor();
        let mut acid = Acid::new(&world, 7);
        for _ in 0..60 {
            acid.spray(0, [0.0, 150.0, 0.0], [0.0, 0.0, 1.0]).unwrap();
            acid.step(&world, &[]).unwrap();
        }
        assert_eq!(acid.len(), 60);
        assert!(acid.drops().any(|d| d.lying.is_none()), "some still fly");
        for _ in 0..120 {
            acid.step(&world, &[]).unwrap();
        }
        let points: Vec<_> = acid.wet().map(|(at, _, _)| at).collect();
        assert_eq!(points.len(), 60, "all on the floor");
        let reach = points.iter().map(|p| p[2]).sum::<f32>() / 60.0;
        // √(2 · 1.5 m / g) at 7.83 m/s is 4.3 m, and then it slides.
        assert!((440.0..680.0).contains(&reach), "{reach}");
        let wide = |axis: usize| {
            let of = points.iter().map(|p| p[axis]);
            of.clone().fold(f32::MIN, f32::max) - of.fold(f32::MAX, f32::min)
        };
        assert!(wide(0) > 60.0 && wide(2) > 60.0, "{} {}", wide(0), wide(2));
        assert!(!acid.pools().is_empty() && acid.pools().len() < 60);
        for _ in 0..LIFE_TICKS {
            acid.step(&world, &[]).unwrap();
        }
        assert!(acid.is_empty());
    }

    #[test]
    fn it_runs_down_a_ramp() {
        let mut world = floor();
        world
            .add_body(RigidBody::ramp(
                BodyId(2),
                Vec3i::new(0, 100, 0),
                Vec3i::new(200, 100, 200),
                RampRise::NegX,
            ))
            .unwrap();
        let mut acid = Acid::new(&world, 0);
        for _ in 0..30 {
            acid.spray(0, [-60.0, 240.0, 0.0], [0.0, -1.0, 0.0])
                .unwrap();
            acid.step(&world, &[]).unwrap();
        }
        for _ in 0..200 {
            acid.step(&world, &[]).unwrap();
        }
        let foot = acid.wet().filter(|(at, _, _)| at[0] > 150.0).count();
        assert!(foot > 15, "{foot} of 30 reached the foot");
    }

    #[test]
    fn a_client_that_joins_finds_the_pools() {
        let world = floor();
        let mut host = Acid::new(&world, 0);
        for _ in 0..90 {
            host.spray(2, [0.0, 100.0, 0.0], [1.0, 0.0, 0.0]).unwrap();
            host.step(&world, &[]).unwrap();
        }
        let mut late = Acid::new(&world, 0);
        late.adopt(&host.pools());
        let added = late.len();
        assert!(added >= host.pools().len());
        for _ in 0..60 {
            late.step(&world, &[]).unwrap();
        }
        assert_eq!(late.wet().count(), added);
        // What it has it is not given twice.
        late.adopt(&host.pools());
        assert_eq!(late.len(), added);
    }
}
