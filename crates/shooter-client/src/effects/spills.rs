//! What acid and oil give off where they strike, lie and burn: spray, fumes, spitting bubbles, the
//! acid's glow on what is around it, and the fire on burning oil.

use super::fire::{Fire, Pair, Sheets, between, over_life, smoke};
use super::{burst_emitter, facing};
use crate::gfx::{EmitterId, World};
use crate::liquid::{Lies, LiquidView};
use render_engine::glam::{Mat4, Vec2, Vec3, Vec4};
use render_engine::particles::{
    Emitter, Gradient, InitModifier, Orient, ParticleBlend, ShapeDimension,
};
use shooter_sim::TICK_HZ;

/// The acid's light.
pub(super) const GLOW: Vec3 = Vec3::new(0.34, 1.0, 0.05);
/// The acid's lamps at most, how far apart they stand (metres), and how bright a pool a metre
/// across is.
const LAMPS: usize = 4;
const APART: f32 = 1.7;
const LUMENS: f32 = 60_000.0;

/// Puffs of fume and spitting drops a second from a square metre of acid, and from all of it.
const FUMES: [f32; 2] = [0.55, 9.0];
const SPITS: [f32; 2] = [3.0, 34.0];
/// Burning spots (some twenty centimetres apart) to a tongue of flame, the most tongues at once,
/// and how long one lasts on average (seconds).
const SPOTS: f32 = 2.4;
const TONGUES: f32 = 120.0;
const TONGUE_LIFE: f32 = 0.7;
/// The same of the smoke: spots to a puff a second, and the most puffs a second.
const SMOULDER: [f32; 2] = [14.0, 9.0];

/// Events that come `rate` a second, handed out in whole ones.
#[derive(Clone, Copy, Debug, Default)]
struct Due(f32);

impl Due {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn take(&mut self, rate: f32, seconds: f32) -> usize {
        self.0 += rate * seconds;
        let whole = self.0.floor();
        self.0 -= whole;
        whole as usize
    }
}

pub(super) struct Spills {
    fume: Pair,
    mist: Pair,
    /// Vapour where acid eats a robot.
    vapour: Pair,
    spit: EmitterId,
    drops: EmitterId,
    /// Which spot is next.
    turn: usize,
    fumes: Due,
    spits: Due,
    tongues: Due,
    smoulder: Due,
}

/// Drops thrown up along the emitter's +Z, that fall back.
fn drops(seed: u32, colour: Vec3, speed: [f32; 2], blend: ParticleBlend) -> Emitter {
    let solid = colour.extend(1.0);
    Emitter {
        accel: Vec3::Y * -9.8,
        size_over_life: Some(Gradient::new(vec![
            (0.0, Vec2::new(0.075, 0.017)),
            (1.0, Vec2::new(0.03, 0.01)),
        ])),
        color_over_life: over_life(&[(0.0, solid), (0.7, solid), (1.0, colour.extend(0.0))]),
        orient: Orient::AlongVelocity,
        blend,
        ..burst_emitter(
            1_024,
            seed,
            vec![
                InitModifier::PositionSphere {
                    center: Vec3::ZERO,
                    radius: 0.04,
                    dimension: ShapeDimension::Volume,
                },
                InitModifier::VelocityCone {
                    direction: Vec3::Z,
                    spread: 0.75,
                    speed: between(speed[0], speed[1]),
                },
                InitModifier::Lifetime(between(0.2, 0.42)),
            ],
        )
    }
}

impl Spills {
    pub fn new(world: &mut World, sheets: Sheets) -> Self {
        let sheet = sheets.smoke;
        let green = |alpha| Vec4::new(0.5, 0.82, 0.2, alpha);
        Self {
            fume: smoke(
                world,
                sheet,
                [96, 71],
                green(0.3),
                [0.5, 1.9],
                [1.4, 2.6],
                0.3,
            ),
            mist: smoke(
                world,
                sheet,
                [192, 72],
                green(0.42),
                [0.16, 0.65],
                [0.3, 0.6],
                0.4,
            ),
            vapour: smoke(
                world,
                sheet,
                [384, 73],
                Vec4::new(0.64, 0.84, 0.4, 0.62),
                [0.14, 0.75],
                [0.6, 1.4],
                0.8,
            ),
            spit: world.add_emitter(&drops(
                74,
                Vec3::new(0.4, 1.25, 0.05),
                [1.2, 3.0],
                ParticleBlend::Alpha,
            )),
            drops: world.add_emitter(&drops(
                75,
                Vec3::new(0.05, 0.03, 0.012),
                [0.8, 2.2],
                ParticleBlend::Alpha,
            )),
            turn: 0,
            fumes: Due::default(),
            spits: Due::default(),
            tongues: Due::default(),
            smoulder: Due::default(),
        }
    }

    /// `ticks` more of the acid: a crown of spray where it strikes, fumes and spitting bubbles
    /// where it lies.
    pub fn acid(&mut self, world: &mut World, acid: &mut LiquidView, ticks: u16) {
        for (at, way) in acid.struck.drain(..) {
            self.turn += 1;
            world.burst(self.spit, 3, crown(at, way));
            if self.turn.is_multiple_of(2) {
                self.mist
                    .one(world, self.turn / 2, Mat4::from_translation(at));
            }
        }
        let pools: Vec<Lies> = acid.pools().collect();
        if pools.is_empty() {
            return;
        }
        let seconds = f32::from(ticks) / f32::from(TICK_HZ);
        let area: f32 = pools.iter().map(|p| 3.1 * p.radius * p.radius).sum();
        for _ in 0..(self.fumes).take((FUMES[0] * area).min(FUMES[1]), seconds) {
            let at = self.somewhere(&pools);
            self.fume
                .one(world, self.turn, facing(at + Vec3::Y * 0.12, Vec3::Z));
        }
        for _ in 0..(self.spits).take((SPITS[0] * area).min(SPITS[1]), seconds) {
            let at = self.somewhere(&pools);
            world.burst(self.spit, 2, facing(at, Vec3::Y));
        }
    }

    /// `ticks` more of the oil: drops where it strikes, and fire where it burns.
    pub fn oil(&mut self, world: &mut World, fire: &mut Fire, oil: &mut LiquidView, ticks: u16) {
        for (at, way) in oil.struck.drain(..) {
            world.burst(self.drops, 2, crown(at, way));
        }
        let spots = oil.flames.len();
        if spots == 0 {
            return;
        }
        let seconds = f32::from(ticks) / f32::from(TICK_HZ);
        #[allow(clippy::cast_precision_loss)]
        let burning = spots as f32;
        let alive = (burning / SPOTS).clamp(1.0, TONGUES);
        for _ in 0..self.tongues.take(alive / TONGUE_LIFE, seconds) {
            let at = oil.flames[self.pick(spots)];
            // Tall ones stand together.
            let gust = crate::effects::blast::noise(Vec2::new(at.x, at.z) * 0.9, 29);
            fire.tongue(world, at, 0.5 * gust + 0.65 * self.share(0.754_878));
        }
        let rate = (burning / SMOULDER[0]).clamp(1.5, SMOULDER[1]);
        for _ in 0..self.smoulder.take(rate, seconds) {
            let at = oil.flames[self.pick(spots)];
            fire.smoulder(world, at);
        }
    }

    /// A wisp of vapour at `at`, where acid eats something.
    pub fn fizz(&mut self, world: &mut World, at: Vec3) {
        self.turn += 1;
        let place = Mat4::from_translation(at);
        self.vapour.one(world, self.turn, place);
        if self.turn.is_multiple_of(3) {
            world.burst(self.spit, 1, facing(at, Vec3::Y));
        }
    }

    /// A part eaten through at `at` goes in a cloud.
    pub fn dissolve(&mut self, world: &mut World, at: Vec3) {
        let place = Mat4::from_translation(at);
        self.vapour.burst(world, 14, place);
        self.fume.burst(world, 4, place);
        world.burst(self.spit, 40, facing(at, Vec3::Y));
    }

    /// 0 to 1, evenly spread over the turns; `step` picks one of several such rows.
    #[allow(clippy::cast_precision_loss)]
    fn share(&self, step: f32) -> f32 {
        ((self.turn % 10_007) as f32 * step).fract()
    }

    /// The next of `count` places, all of them in time and neighbours seldom in turn.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss
    )]
    fn pick(&mut self, count: usize) -> usize {
        self.turn += 1;
        ((self.share(0.618_034) * count as f32) as usize).min(count - 1)
    }

    /// A place in one of `pools`, a large one more often.
    fn somewhere(&mut self, pools: &[Lies]) -> Vec3 {
        let next = |spills: &mut Self| &pools[spills.pick(pools.len())];
        let (a, b) = (next(self), next(self));
        let pool = if a.radius > b.radius { a } else { b };
        let out = 0.8 * pool.radius * self.share(0.754_878).sqrt();
        let (u, v) = pool.normal.any_orthonormal_pair();
        let (sin, cos) = (self.share(0.569_84) * std::f32::consts::TAU).sin_cos();
        pool.at + (u * cos + v * sin) * out + pool.normal * 0.03
    }
}

/// Up and back from what liquid flying `way` struck at `at`.
fn crown(at: Vec3, way: Vec3) -> Mat4 {
    facing(at, Vec3::Y - 0.7 * way.normalize_or_zero())
}

/// Where the acid of `pools` shines from, and how brightly: a few lamps over the widest pools.
pub(super) fn lamps(pools: impl Iterator<Item = Lies>) -> Vec<(Vec3, f32)> {
    let mut pools: Vec<Lies> = pools.collect();
    pools.sort_unstable_by(|a, b| b.radius.total_cmp(&a.radius));
    let mut lamps: Vec<(Vec3, f32)> = Vec::new();
    for pool in pools {
        // Further off a wall, which would show it as a hot spot.
        let steep = 1.0 - pool.normal.y.abs();
        let at = pool.at + pool.normal * (0.4 + 0.6 * steep);
        let near = lamps.iter_mut().find(|lamp| lamp.0.distance(at) < APART);
        let shine = LUMENS * (1.0 - 0.6 * steep) * pool.radius * pool.radius;
        if let Some(lamp) = near {
            lamp.1 = (lamp.1 + 0.5 * shine).min(1.4 * LUMENS);
        } else if lamps.len() < LAMPS {
            lamps.push((at, shine));
        }
    }
    lamps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acid_shines_from_a_few_lamps_apart() {
        let pool = |x: f32, radius| Lies {
            at: Vec3::X * x,
            normal: Vec3::Y,
            radius,
            burning: false,
        };
        assert!(lamps(std::iter::empty()).is_empty());
        let lying = (0..40u8).map(|k| pool(0.25 * f32::from(k), 0.4 + 0.01 * f32::from(k % 7)));
        let lamps = lamps(lying);
        assert_eq!(lamps.len(), LAMPS);
        for (k, a) in lamps.iter().enumerate() {
            assert!(a.1 > 0.0 && a.1 <= 1.4 * LUMENS);
            assert!(lamps[..k].iter().all(|b| a.0.distance(b.0) >= APART));
        }
    }

    #[test]
    fn what_is_due_adds_up_over_short_frames() {
        let mut due = Due::default();
        let taken: usize = (0..60).map(|_| due.take(9.0, 1.0 / 60.0)).sum();
        assert!((8..=9).contains(&taken), "{taken}");
    }
}
