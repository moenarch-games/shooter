//! What the sprayers throw, acid and oil: liquids ([`physics_engine::fluid`]) beside the arena's
//! world.
//!
//! A tick of spray is one droplet. It flies until it meets something and joins the puddle there;
//! puddles spread, run down walls and slopes, pour over edges and are gone some time after the
//! newest of them left the nozzle ([`Fluid::life_ticks`]). Acid eats what is in it. Oil is slick
//! ([`slick`]) and burns once fire reaches it ([`Spill::ignite`]), from puddle to puddle, until it
//! has burnt away. The host's decides what is hurt ([`crate::Session`]); a
//! client runs one of its own from the streams it is shown, to draw, and looks for what it missed
//! among the host's pools ([`Spill::adopt`]).

use crate::damage::Hitboxes;
use crate::physics::{PhysicsError, World};
use physics_engine::approximate::{RayCast, Vector};
use physics_engine::fluid::{DropletDesc, Liquid, LiquidConfig, Nozzle};

/// What a sprayer throws.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fluid {
    Acid,
    Oil,
}

impl Fluid {
    pub const ALL: [Self; 2] = [Self::Acid, Self::Oil];

    /// Seconds it is there, from the nozzle on.
    const fn life(self) -> f32 {
        match self {
            Self::Acid => 11.0,
            Self::Oil => 25.0,
        }
    }

    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub const fn life_ticks(self) -> u32 {
        (self.life() * 60.0) as u32
    }

    /// How thick it is, m²/s: the higher, the slower it runs, spreads and drains. Water has 1e-6,
    /// olive oil 1e-4, honey 7e-3; at 5e-4 it runs down a wall at 0.9 m/s.
    const fn viscosity(self) -> f32 {
        match self {
            Self::Acid => 5e-4,
            Self::Oil => 3e-4,
        }
    }
}

/// The last seconds, in which it dries up.
const DRYING: f32 = 2.0;
/// Ticks oil burns, and how long a puddle on fire takes to light those that touch it.
const BURNS: u16 = 300;
const CATCHES: u16 = 18;
/// How far apart (units) two puddles still touch.
const TOUCH: f32 = 15.0;
/// How high flames reach over burning oil (units).
pub(crate) const FLAMES_UNITS: f32 = 45.0;
/// How fast a robot on oil changes its speed at most, units a second each second: from a run it
/// slides some three metres.
const SLIP: f32 = 400.0;
/// How fast it leaves the nozzle, units a second.
const SPEED: f32 = 1_600.0;
/// How far off it still lands where the sprayer aims ([`launch`]), units; past that it falls short.
pub const REACH_UNITS: i32 = 1_200;
/// Units a second, each second.
const GRAVITY: f32 = 981.0;
const DT: f64 = 1.0 / 60.0;
/// A droplet, one a tick: cubic metres (60 litres a second), and as a ball (units).
const DROPLET: f32 = 0.001;
pub const DROPLET_UNITS: f32 = 6.2;
/// Metres deep that it lies, and from the middle of the widest puddle to its rim.
const FILM: f32 = 0.012;
const WIDEST: f32 = 0.7;
/// The most puddles, past which the oldest go: four sprayers at it without a pause.
const PUDDLES: usize = 128;
/// How high above it a part is still in it (units).
pub(crate) const DEPTH_UNITS: f32 = 5.0;
/// The most pools of each liquid in a snapshot.
const MAX_POOLS: usize = 80;

/// In a droplet's tag, beside whose it is: a robot has met it.
const SPENT: u32 = 1 << 8;

fn owner(tag: u32) -> usize {
    (tag & 0xff) as usize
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

/// A droplet in the air, to draw (units).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drop {
    pub position: [f32; 3],
    /// Units a second.
    pub velocity: [f32; 3],
    /// Whose stream it left in, and how many seconds ago.
    pub owner: usize,
    pub age: f32,
}

/// Liquid on a surface: a disc (units).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pool {
    pub fluid: Fluid,
    pub at: [f32; 3],
    pub normal: [f32; 3],
    pub radius: f32,
    pub burning: bool,
}

/// A [`Pool`] to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Puddle {
    pub id: u32,
    pub pool: Pool,
    /// How it slides (units a second), and how deep it stands (units).
    pub velocity: [f32; 3],
    pub depth: f32,
    /// Seconds since the newest of it left the nozzle.
    pub age: f32,
    /// 1, falling to 0 as it dries up.
    pub left: f32,
}

/// All of one liquid in a match.
#[derive(Clone, Debug)]
pub struct Spill {
    fluid: Fluid,
    liquid: Liquid,
    /// Where the droplets were before the step, by id.
    before: Vec<(u32, [f32; 3])>,
    splashes: Vec<Splash>,
    /// The puddles on fire, by id, and the ticks each burns yet.
    fires: Vec<(u32, u16)>,
}

impl Spill {
    /// No `fluid` yet, over `world`.
    ///
    /// # Panics
    ///
    /// Never: its settings are valid.
    #[must_use]
    pub fn new(fluid: Fluid, world: &World) -> Self {
        let config = LiquidConfig {
            viscosity: fluid.viscosity(),
            film: FILM,
            widest: WIDEST,
            lasts: fluid.life(),
            droplets: 1_024,
            puddles: PUDDLES,
            filter: crate::physics::scenery_filter(),
            ..LiquidConfig::default()
        };
        Self {
            fluid,
            liquid: Liquid::new(world.engine(), config).expect("a liquid's settings are valid"),
            before: Vec::new(),
            splashes: Vec::new(),
            fires: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        self.liquid.clear();
        self.splashes.clear();
        self.fires.clear();
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.liquid.is_empty()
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
            radius: 0.0,
            spread: 0.0,
            rate: 60.0,
            volume: DROPLET,
            tag: slot as u32 & 0xff,
        };
        self.liquid
            .pour(&nozzle, DT)
            .map_err(|failure| crate::physics::failed("a liquid's nozzle", &failure))
    }

    /// One tick against `world` and the robots in `parts`, by slot. A droplet that meets a robot
    /// other than its owner's stops there, hurts it once ([`Self::splashes`]) and drips on down.
    ///
    /// # Errors
    ///
    /// If a query of the world fails.
    pub fn step(&mut self, world: &World, parts: &[Option<Hitboxes>]) -> Result<(), PhysicsError> {
        self.splashes.clear();
        self.before.clear();
        self.before.extend(
            (self.liquid.droplets().iter())
                .filter(|d| d.tag & SPENT == 0)
                .map(|d| (d.id, array(d.position))),
        );
        self.liquid
            .step(world.engine(), DT)
            .map_err(|failure| crate::physics::failed("a liquid's step", &failure))?;
        self.burn();
        // A ball about each robot: most droplets are near none.
        let robots: Vec<(usize, &Hitboxes, [f32; 3], f32)> = (parts.iter().enumerate())
            .filter_map(|(slot, parts)| {
                let parts = parts.as_ref()?;
                let (centre, radius) = parts.ball()?;
                Some((slot, parts, centre, radius))
            })
            .collect();
        if robots.is_empty() || self.before.is_empty() {
            return Ok(());
        }
        let before = &self.before;
        // The first robot on the way of droplet `id` to `end`, and where on it.
        let met = |id: u32, tag: u32, end: Vector| {
            let at = before.binary_search_by_key(&id, |b| b.0).ok()?;
            let origin = before[at].1;
            let translation = [0, 1, 2].map(|i| array(end)[i] - origin[i]);
            let run = libm::sqrtf(translation.iter().map(|t| t * t).sum());
            let (fraction, victim) = (robots.iter())
                .filter(|(slot, _, centre, radius)| {
                    let gap: f32 = (0..3).map(|i| (centre[i] - origin[i]).powi(2)).sum();
                    *slot != owner(tag) && gap <= (radius + run) * (radius + run)
                })
                .filter_map(|(slot, parts, ..)| Some((parts.first(origin, translation)?, *slot)))
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))?;
            let splash = Splash {
                victim,
                owner: owner(tag),
                origin,
                translation,
            };
            Some((fraction, splash))
        };
        // Those that lay down in this step passed the robot's feet on the way.
        for hit in self.liquid.impacts() {
            let flies = self
                .liquid
                .droplets()
                .binary_search_by_key(&hit.particle, |d| d.id);
            if flies.is_err()
                && let Some((_, splash)) = met(hit.particle, hit.tag, hit.point)
            {
                self.splashes.push(splash);
            }
        }
        let splashes = &mut self.splashes;
        self.liquid.retain(|d| {
            if let Some((fraction, splash)) = met(d.id, d.tag, d.position) {
                d.position =
                    vector([0, 1, 2].map(|i| splash.origin[i] + splash.translation[i] * fraction));
                // It runs off there and does not splash back.
                d.velocity = d.velocity * -0.02;
                d.tag |= SPENT;
                splashes.push(splash);
            }
            true
        });
        Ok(())
    }

    /// The fires burn on for a tick: each lights what it touches, once, and takes its puddle away.
    fn burn(&mut self) {
        if self.fires.is_empty() {
            return;
        }
        for (_, left) in &mut self.fires {
            *left -= 1;
        }
        let spreads: Vec<_> = (self.fires.iter())
            .filter(|(_, left)| *left == BURNS - CATCHES)
            .filter_map(|(id, _)| self.liquid.puddles().iter().find(|p| p.id == *id))
            .map(|p| (array(p.point), p.radius + TOUCH))
            .collect();
        for (at, radius) in spreads {
            self.ignite(at, at, radius);
        }
        let fires = &self.fires;
        (self.liquid).retain_puddles(|p| fires.iter().all(|(id, left)| *id != p.id || *left > 0));
        let puddles = self.liquid.puddles();
        (self.fires).retain(|(id, left)| *left > 0 && puddles.iter().any(|p| p.id == *id));
    }

    /// Fire along the way `from`–`to` lights the oil within `radius` units of it.
    pub fn ignite(&mut self, from: [f32; 3], to: [f32; 3], radius: f32) {
        if self.fluid != Fluid::Oil {
            return;
        }
        let way = [0, 1, 2].map(|i| to[i] - from[i]);
        let length = way.iter().map(|w| w * w).sum::<f32>().max(1e-6);
        for p in self.liquid.puddles() {
            let at = array(p.point);
            let along: f32 = (0..3).map(|i| (at[i] - from[i]) * way[i]).sum();
            let share = (along / length).clamp(0.0, 1.0);
            let gap: f32 = (0..3)
                .map(|i| (at[i] - from[i] - way[i] * share).powi(2))
                .sum();
            if gap <= (radius + p.radius).powi(2) && self.fires.iter().all(|(id, _)| *id != p.id) {
                self.fires.push((p.id, BURNS));
            }
        }
    }

    /// The droplets that met a robot in the last step.
    #[must_use]
    pub fn splashes(&self) -> &[Splash] {
        &self.splashes
    }

    fn pool(&self, p: &physics_engine::fluid::Puddle) -> Pool {
        Pool {
            fluid: self.fluid,
            at: array(p.point),
            normal: array(p.normal),
            radius: p.radius,
            burning: self.fires.iter().any(|(id, _)| *id == p.id),
        }
    }

    /// Where it lies on the arena, newest first, and whose it is.
    pub(crate) fn wet(&self) -> impl Iterator<Item = (Pool, usize)> {
        (self.liquid.puddles().iter().rev()).map(|p| (self.pool(p), owner(p.tag)))
    }

    /// Where it lies, for those who missed the spraying; radii in whole units.
    #[must_use]
    pub fn pools(&self) -> Vec<Pool> {
        self.wet()
            .map(|(pool, _)| Pool {
                radius: libm::roundf(pool.radius),
                ..pool
            })
            .take(MAX_POOLS)
            .collect()
    }

    /// What burns among the host's `pools` burns here.
    pub fn catch(&mut self, pools: &[Pool]) {
        for pool in pools.iter().filter(|pool| pool.burning) {
            self.ignite(pool.at, pool.at, 0.0);
        }
    }

    /// Adds its liquid at the host's `pools` with none near: a client that joined late or lost a
    /// stream. It stays for half a life, for nobody says how old it is.
    pub fn adopt(&mut self, pools: &[Pool]) {
        let fluid = self.fluid;
        for pool in (pools.iter()).filter(|pool| pool.fluid == fluid && !pool.burning) {
            let near = |p: Vector| {
                let gap: f32 = (0..3).map(|i| (array(p)[i] - pool.at[i]).powi(2)).sum();
                gap < (140.0 * WIDEST).powi(2)
            };
            if self.liquid.puddles().iter().any(|p| near(p.point))
                || self.liquid.droplets().iter().any(|d| near(d.position))
            {
                continue;
            }
            let radius = (pool.radius / 100.0).clamp(0.05, WIDEST);
            let droplet = DropletDesc {
                position: vector([0, 1, 2].map(|i| pool.at[i] + pool.normal[i] * 6.0)),
                velocity: vector(pool.normal.map(|n| n * -400.0)),
                volume: std::f32::consts::PI * radius * radius * FILM,
                age: 0.5 * self.fluid.life(),
                tag: SPENT | 0xff,
            };
            // A place that is no number is nothing to draw.
            let _ = self.liquid.add(droplet);
        }
    }

    /// Every droplet in the air, to draw.
    pub fn drops(&self) -> impl Iterator<Item = Drop> {
        self.liquid.droplets().iter().map(|d| Drop {
            position: array(d.position),
            velocity: array(d.velocity),
            owner: owner(d.tag),
            age: d.age,
        })
    }

    /// Every puddle, to draw.
    pub fn puddles(&self) -> impl Iterator<Item = Puddle> {
        self.liquid.puddles().iter().map(|p| Puddle {
            id: p.id,
            pool: self.pool(p),
            velocity: array(p.velocity),
            depth: p.depth,
            age: p.age,
            left: ((self.fluid.life() - p.age) / DRYING).clamp(0.0, 1.0),
        })
    }
}

/// Whether a robot whose feet are at `feet` stands on oil: `pools` as a snapshot has them, so that
/// a predicting client slides as the host does.
#[must_use]
pub fn slick(pools: &[Pool], feet: [f32; 3]) -> bool {
    pools.iter().any(|pool| {
        let off = [0, 1, 2].map(|i| feet[i] - pool.at[i]);
        let up: f32 = (0..3).map(|i| off[i] * pool.normal[i]).sum();
        let gap: f32 = off.iter().map(|o| o * o).sum::<f32>() - up * up;
        pool.fluid == Fluid::Oil
            && pool.normal[1] > 0.5
            && up.abs() < 20.0
            && gap < (pool.radius + 10.0).powi(2)
    })
}

/// The velocity a robot on oil gets that moves at `now` and would at `wanted` (units a second):
/// it can neither start, turn nor stop at once.
#[must_use]
pub fn slide(now: [f32; 3], wanted: [f32; 3]) -> [f32; 3] {
    let change = [wanted[0] - now[0], wanted[2] - now[2]];
    let much = libm::sqrtf(change[0] * change[0] + change[1] * change[1]);
    let share = (SLIP / 60.0 / much.max(1e-3)).min(1.0);
    [
        now[0] + change[0] * share,
        wanted[1],
        now[2] + change[1] * share,
    ]
}

/// The unit direction in which a jet leaves `from` to come down on `to`, by the flatter of its two
/// ways; `None` when it cannot get that far.
#[must_use]
pub fn launch(from: [f32; 3], to: [f32; 3]) -> Option<[f32; 3]> {
    let [x, y, z] = [0, 1, 2].map(|i| to[i] - from[i]);
    let far = x * x + z * z;
    let speed = SPEED * SPEED;
    let left = speed * speed - GRAVITY * (GRAVITY * far + 2.0 * y * speed);
    if left < 0.0 || far + y * y < 1.0 {
        return None;
    }
    let up = (GRAVITY * far + 2.0 * y * speed) / (speed + libm::sqrtf(left));
    // Straight up or down there is no way across to rise over.
    let up = if far < 1.0 { y } else { up };
    let length = libm::sqrtf(far + up * up);
    Some([x / length, up / length, z / length])
}

/// Whether nothing of the arena stands between a puddle's middle `at` and `to`, along the surface
/// of `normal`: a puddle is a disc, and a wall thinner than it holds it in.
#[must_use]
pub fn reaches(world: &World, at: [f32; 3], normal: [f32; 3], to: [f32; 3]) -> bool {
    let (at, normal) = (vector(at), vector(normal));
    let way = vector(to) - at;
    let way = way - normal * way.dot(normal);
    if way.length() < 1.0 {
        return true;
    }
    let ray = RayCast::new(at + normal * 3.0, way);
    (world.engine())
        .cast_ray_first(ray, crate::physics::scenery_filter())
        .is_ok_and(|hit| hit.is_none())
}

/// The arena's surface at `at`, looked at from above it along `normal`, and its own normal there;
/// `None` past an edge or inside a wall. A puddle is a disc, the arena under it may not be.
fn surface(world: &World, at: [f32; 3], normal: [f32; 3]) -> Option<([f32; 3], [f32; 3])> {
    let (at, normal) = (vector(at), vector(normal));
    let ray = RayCast::new(at + normal * 4.0, normal * -8.0);
    let hit = (world.engine())
        .cast_ray_first(ray, crate::physics::scenery_filter())
        .ok()??;
    (!hit.starts_overlapping).then(|| (array(hit.point), array(hit.normal)))
}

/// Where acid that spreads over the arena from a puddle's middle `at`, on a surface of `normal`,
/// to `to` lies, and the arena's normal there: at the foot of a wall or slope it runs out over the
/// floor. `None` past an edge or a wall it would have to climb.
#[must_use]
pub fn spreads(
    world: &World,
    at: [f32; 3],
    normal: [f32; 3],
    to: [f32; 3],
) -> Option<([f32; 3], [f32; 3])> {
    let (from, up) = (vector(at) + vector(normal) * 3.0, vector(normal));
    let way = vector(to) - vector(at);
    let way = way - up * way.dot(up);
    if way.length() < 1.0 {
        return surface(world, to, normal);
    }
    let filter = crate::physics::scenery_filter();
    let Some(hit) = (world.engine())
        .cast_ray_first(RayCast::new(from, way), filter)
        .ok()?
    else {
        return surface(world, to, normal);
    };
    // Turned about the crease: what ran along it still does, the rest runs away from the foot.
    let rest = way * (1.0 - hit.fraction);
    let away = (up - hit.normal * up.dot(hit.normal)).unit();
    let across = rest.dot(hit.normal) / away.dot(up).max(1e-3);
    let along = rest - hit.normal * rest.dot(hit.normal);
    let along = along - away * along.dot(away) + away * across.abs();
    if hit.starts_overlapping || along.1 > 0.05 * rest.length() {
        return None;
    }
    surface(world, array(hit.point + along), array(hit.normal))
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
        let mut acid = Spill::new(Fluid::Acid, &world);
        let from = [0.0, 150.0, 0.0];
        let way = launch(from, [0.0, 0.0, 800.0]).unwrap();
        for _ in 0..60 {
            acid.spray(0, from, way).unwrap();
            acid.step(&world, &[]).unwrap();
        }
        assert!(acid.drops().count() > 20, "some still fly");
        for _ in 0..120 {
            acid.step(&world, &[]).unwrap();
        }
        assert_eq!(acid.drops().count(), 0, "all on the floor");
        let pools = acid.pools();
        // 60 litres 12 mm deep: 5 m² about where it was aimed.
        assert!((3..10).contains(&pools.len()), "{pools:?}");
        for pool in &pools {
            assert!((550.0..1_050.0).contains(&pool.at[2]), "{pool:?}");
            assert!(pool.radius > 5.0 && pool.at[1].abs() < 0.1, "{pool:?}");
        }
        for _ in 0..Fluid::Acid.life_ticks() {
            acid.step(&world, &[]).unwrap();
        }
        assert!(acid.is_empty());
    }

    #[test]
    fn it_lands_exactly_where_it_is_aimed() {
        let from = [0.0, 150.0, 0.0];
        #[allow(clippy::cast_precision_loss)]
        let reach = REACH_UNITS as f32;
        for to in [
            [0.0, 0.0, 150.0],
            [400.0, 0.0, -500.0],
            [-300.0, 0.0, 1_100.0],
        ] {
            let world = floor();
            let mut acid = Spill::new(Fluid::Acid, &world);
            acid.spray(0, from, launch(from, to).unwrap()).unwrap();
            for _ in 0..90 {
                acid.step(&world, &[]).unwrap();
            }
            let pools = acid.pools();
            assert_eq!(pools.len(), 1);
            for (at, to) in pools[0].at.iter().zip(to) {
                assert!((at - to).abs() < 2.0, "{:?} for {to}", pools[0]);
            }
        }
        // In the air: a wall, a target straight overhead, one out of reach.
        assert!(launch(from, [0.0, 700.0, reach - 200.0]).is_some());
        assert!(launch(from, [0.0, 550.0, 0.0]).unwrap()[1] > 0.999);
        assert_eq!(launch(from, [0.0, 150.0, 9_000.0]), None);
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
        let mut acid = Spill::new(Fluid::Acid, &world);
        for _ in 0..30 {
            acid.spray(0, [-60.0, 240.0, 0.0], [0.0, -1.0, 0.0])
                .unwrap();
            acid.step(&world, &[]).unwrap();
        }
        assert!(
            acid.pools().iter().all(|p| p.normal[0] > 0.3),
            "on the ramp"
        );
        for _ in 0..500 {
            acid.step(&world, &[]).unwrap();
        }
        let foot = acid.pools();
        assert!(
            !foot.is_empty() && foot.iter().all(|p| p.at[0] > 190.0 && p.normal[1] > 0.99),
            "{foot:?}"
        );
    }

    #[test]
    fn a_puddle_folds_at_the_foot_of_a_wall_and_does_not_go_through_or_up_it() {
        let mut world = floor();
        // A wall 20 cm thick, 1 m high, its face at x = 100.
        world
            .add_body(RigidBody::fixed(
                BodyId(2),
                Vec3i::new(110, 50, 0),
                Vec3i::new(10, 50, 300),
            ))
            .unwrap();
        let (up, face) = ([0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]);
        let low = [100.0, 20.0, 0.0];
        // 50 down the wall from 20 above the floor: 30 out over it.
        let (at, normal) = spreads(&world, low, face, [100.0, -30.0, 10.0]).unwrap();
        assert!(normal[1] > 0.99 && at[1].abs() < 0.1, "{at:?} {normal:?}");
        assert!((60.0..75.0).contains(&at[0]), "{at:?}");
        let beside = [80.0, 0.0, 0.0];
        assert_eq!(spreads(&world, beside, up, [140.0, 0.0, 0.0]), None);
        assert!(!reaches(&world, beside, up, [140.0, 0.0, 0.0]));
        assert!(reaches(&world, beside, up, [40.0, 0.0, 0.0]));
    }

    #[test]
    fn a_client_that_joins_finds_the_pools() {
        let world = floor();
        let mut host = Spill::new(Fluid::Acid, &world);
        for _ in 0..90 {
            host.spray(2, [0.0, 100.0, 0.0], [1.0, 0.0, 0.0]).unwrap();
            host.step(&world, &[]).unwrap();
        }
        let mut late = Spill::new(Fluid::Acid, &world);
        late.adopt(&host.pools());
        for _ in 0..60 {
            late.step(&world, &[]).unwrap();
        }
        let (there, here) = (host.pools(), late.pools());
        assert!(!here.is_empty());
        for pool in &there {
            let near = |p: &Pool| libm::hypotf(p.at[0] - pool.at[0], p.at[2] - pool.at[2]) < 98.0;
            assert!(here.iter().any(near), "{pool:?} in {here:?}");
        }
        // What it has it is not given twice.
        late.adopt(&there);
        assert_eq!(late.drops().count(), 0);
    }
}
