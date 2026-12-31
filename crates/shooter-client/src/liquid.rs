//! The acid and the oil as they are drawn: each a liquid of the client's own
//! ([`shooter_sim::liquid`]) fed by the streams shown, its surface meshed by render-engine. The
//! host's decides what is hurt.

use crate::gfx::World;
use crate::scene::METRES_PER_UNIT;
use render_engine::fluid::{Blob, LiquidSurface, LiquidSurfaceConfig, Lying};
use render_engine::glam::Vec3;
use render_engine::material::WaterMaterial;
use shooter_sim::MapId;
use shooter_sim::damage::Hitboxes;
use shooter_sim::liquid::{DROPLET_UNITS, Drop, Fluid, Pool, Puddle, Spill, spreads};
use shooter_sim::physics;

/// Ticks between looks at the host's pools for acid missed here.
const LOOK_TICKS: u32 = 60;
/// How much deeper than it is a film is drawn: millimetres of acid would show neither colour nor
/// an edge at a fighter's distance. Its volume grows with it, so that it covers the same ground.
const BODY: f32 = 2.5;
/// How deep a puddle is drawn at most (units), before that: a droplet that has just landed is a ball.
const DEEPEST: f32 = 2.0;
/// Units between the blobs a puddle is drawn as.
const GRAIN: f32 = 20.0;
/// Metres between the blobs that draw a stream's thread from one tick's droplet to the next.
const THREAD: f32 = 0.06;
/// Ticks that a surface stays wet where a puddle slid over it, and how deep that is drawn (metres).
const WET_TICKS: u32 = 110;
const WET_DEPTH: f32 = 0.015;

pub struct LiquidView {
    fluid: Fluid,
    /// The liquid, and the map it runs over.
    liquid: Option<(Option<MapId>, Spill)>,
    surface: LiquidSurface,
    /// This tick's streams: whose, where they leave (metres) and which way.
    sprays: Vec<(u8, Vec3, Vec3)>,
    blobs: Vec<Blob>,
    /// The droplets in the air: whose, and how old.
    flying: Vec<(usize, f32, Blob)>,
    /// Puddles as last laid out over the arena.
    laid: Vec<Laid>,
    wet: Vec<Wet>,
    /// Where oil burns now (metres), some twenty centimetres apart.
    pub flames: Vec<Vec3>,
    /// Where droplets struck something since the last look, and which way they flew (metres).
    pub struck: Vec<(Vec3, Vec3)>,
    /// What has dried up or burnt away since.
    pub dried: Vec<Lies>,
    ticks: u32,
    /// Ticks flowed so far.
    clock: u32,
}

/// A pool as it lies (metres).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lies {
    pub at: Vec3,
    pub normal: Vec3,
    pub radius: f32,
    pub burning: bool,
}

impl Lies {
    fn of(pool: &Pool) -> Self {
        Self {
            at: Vec3::from(pool.at) * METRES_PER_UNIT,
            normal: pool.normal.into(),
            radius: pool.radius * METRES_PER_UNIT,
            burning: pool.burning,
        }
    }
}

/// What a puddle that slid on left behind (units), for `ticks` more.
struct Wet {
    at: [f32; 3],
    normal: [f32; 3],
    ticks: u32,
}

/// A puddle's blobs: where the arena is under its disc, and its normal there (units).
struct Laid {
    id: u32,
    pool: Pool,
    spots: Vec<([f32; 3], [f32; 3])>,
    /// Where it last left the surface wet as it slid (units).
    trailed: Vec3,
    seen: bool,
}

impl LiquidView {
    pub fn new(world: &mut World, fluid: Fluid) -> Self {
        let material = match fluid {
            // Bright veins and bursting bubbles over a murky green deep.
            Fluid::Acid => WaterMaterial {
                absorption: Vec3::new(75.0, 20.0, 130.0),
                scattering: Vec3::new(0.12, 0.4, 0.012),
                glow: Vec3::new(165.0, 620.0, 6.0),
                foam: 0.45,
                ripple_strength: 0.16,
                perceptual_roughness: 0.05,
                bubbles: 0.6,
                bubble_size: 0.13,
                marbling: 0.85,
                ..WaterMaterial::liquid()
            },
            // Engine oil: nearly black where it is deep, amber at its rim, and a mirror with a
            // rainbow on it.
            Fluid::Oil => WaterMaterial {
                absorption: Vec3::new(120.0, 190.0, 320.0),
                scattering: Vec3::new(0.02, 0.011, 0.003),
                glow: Vec3::ZERO,
                ripple_strength: 0.02,
                perceptual_roughness: 0.04,
                sheen: 0.6,
                ..WaterMaterial::liquid()
            },
        };
        let material = world.world.add_water_material(&material);
        let config = LiquidSurfaceConfig {
            cell: 0.06,
            // Creeping puddles take turns: a browser meshes on the thread that plays.
            films: 12,
            ..LiquidSurfaceConfig::default()
        };
        Self {
            fluid,
            liquid: None,
            surface: LiquidSurface::new(material, config),
            sprays: Vec::new(),
            blobs: Vec::new(),
            flying: Vec::new(),
            laid: Vec::new(),
            wet: Vec::new(),
            flames: Vec::new(),
            struck: Vec::new(),
            dried: Vec::new(),
            ticks: 0,
            clock: 0,
        }
    }

    pub fn clear(&mut self, world: &mut World) {
        self.liquid = None;
        self.laid.clear();
        self.wet.clear();
        self.sprays.clear();
        self.struck.clear();
        self.dried.clear();
        self.surface.clear(&mut world.world);
    }

    /// A tick of `slot`'s stream leaving `muzzle` (metres) along `way`.
    pub fn spray(&mut self, slot: u8, muzzle: Vec3, way: Vec3) {
        self.sprays.push((slot, muzzle, way));
    }

    /// The tick's streams leave, and the liquid flows on over `arena` (`map`'s) and `robots`.
    pub fn flow(
        &mut self,
        arena: &physics::World,
        map: Option<MapId>,
        robots: &[Option<Hitboxes>],
    ) {
        self.ticks = self.ticks.wrapping_add(1);
        self.clock = self.clock.wrapping_add(1);
        self.wet.retain_mut(|wet| {
            wet.ticks -= 1;
            wet.ticks > 0
        });
        if self.liquid.as_ref().is_none_or(|(on, _)| *on != map) {
            self.liquid = Some((map, Spill::new(self.fluid, arena)));
        }
        let Some((_, spill)) = &mut self.liquid else {
            return;
        };
        for (slot, muzzle, way) in self.sprays.drain(..) {
            let from = (muzzle / METRES_PER_UNIT).to_array();
            let way = way.normalize_or(Vec3::Z).to_array();
            if let Err(error) = spill.spray(usize::from(slot), from, way) {
                crate::log(&error.to_string());
            }
        }
        let before: Vec<Drop> = spill.drops().collect();
        if let Err(error) = spill.step(arena, robots) {
            crate::log(&error.to_string());
            spill.clear();
        }
        let after: Vec<Drop> = spill.drops().collect();
        self.struck.extend(strikes(&before, &after));
    }

    /// The pools as last drawn.
    pub fn pools(&self) -> impl Iterator<Item = Lies> {
        self.laid.iter().map(|laid| Lies::of(&laid.pool))
    }

    /// Meshes the liquid as it is now on `arena`, after a look at the host's `pools` for what it
    /// lacks; `clinging` is what sticks to the robots ([`crate::robots::Drawn::clinging`]).
    pub fn draw(
        &mut self,
        world: &mut World,
        arena: &physics::World,
        pools: &[Pool],
        clinging: impl IntoIterator<Item = Blob>,
    ) {
        let Some((_, spill)) = &mut self.liquid else {
            return;
        };
        if self.ticks >= LOOK_TICKS {
            self.ticks = 0;
            spill.adopt(pools);
        }
        spill.catch(pools);
        self.flames.clear();
        let metres = |v: [f32; 3]| Vec3::from(v) * METRES_PER_UNIT;
        self.blobs.clear();
        self.flying.clear();
        for drop in spill.drops() {
            // A pump's stream: it comes in pulses, and carries froth along.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let left = self.clock.wrapping_sub((drop.age * 60.0).round() as u32);
            let pulse = 0.6 * chance(left / 4, 3) + 0.4 * chance(left, 5);
            let blob = Blob {
                position: metres(drop.position),
                radius: DROPLET_UNITS * METRES_PER_UNIT * (0.82 + 0.34 * pulse),
                velocity: metres(drop.velocity),
                lying: None,
                foam: if self.fluid == Fluid::Acid {
                    (1.6 * pulse - 0.6).max(0.0)
                } else {
                    0.0
                },
            };
            self.flying.push((drop.owner, drop.age, blob));
            self.blobs.push(blob);
        }
        (self.flying).sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        for pair in self.flying.windows(2) {
            let [(owner, age, a), (next_owner, next_age, b)] = pair else {
                continue;
            };
            if owner == next_owner && next_age - age < 2.0 / 60.0 {
                thread(a, b, &mut self.blobs);
            }
        }
        for laid in &mut self.laid {
            laid.seen = false;
        }
        // Acid seethes, oil lies smooth.
        let uneven = if self.fluid == Fluid::Acid { 0.5 } else { 0.0 };
        for puddle in spill.puddles() {
            let laid = lay(&mut self.laid, arena, &puddle);
            let depth = puddle.depth.min(DEEPEST) * puddle.left * BODY * METRES_PER_UNIT;
            let foam = 1.2 * uneven * (1.0 - 0.5 * puddle.age).clamp(0.0, 1.0);
            let middle = Vec3::from(puddle.pool.at);
            self.blobs
                .extend(laid.spots.iter().zip(0_u32..).map(|(&(at, normal), k)| {
                    // It swells towards its middle, and lies unevenly.
                    let out = Vec3::from(at).distance(middle) / puddle.pool.radius.max(1.0);
                    let swell = 1.25 - 0.55 * out * out + uneven * (chance(puddle.id, k) - 0.5);
                    film(at, normal, depth * swell, foam)
                }));
            if puddle.pool.burning {
                (self.flames).extend(laid.spots.iter().map(|&(at, _)| metres(at)));
            }
            let slides = Vec3::from(puddle.velocity);
            if slides.length() > 10.0 && middle.distance(laid.trailed) > GRAIN {
                laid.trailed = middle;
                let way = slides.normalize();
                let half = 0.55 * puddle.pool.radius;
                let across = laid.spots.iter().filter(|(at, _)| {
                    let off = Vec3::from(*at) - middle;
                    let along = off.dot(way);
                    along.abs() < 0.7 * GRAIN && (off - way * along).length() < half
                });
                self.wet.extend(across.map(|&(at, normal)| Wet {
                    at,
                    normal,
                    ticks: WET_TICKS,
                }));
            }
        }
        #[allow(clippy::cast_precision_loss)]
        self.blobs.extend(self.wet.iter().map(|wet| {
            let left = wet.ticks as f32 / WET_TICKS as f32;
            film(wet.at, wet.normal, WET_DEPTH * left, 0.0)
        }));
        let gone = self.laid.iter().filter(|laid| !laid.seen);
        let gone: Vec<Lies> = gone.map(|laid| Lies::of(&laid.pool)).collect();
        self.laid.retain(|laid| laid.seen);
        // One that ran into another has not dried.
        let left = &self.laid;
        self.dried.extend(gone.into_iter().filter(|dry| {
            let under =
                |l: &Laid| Lies::of(&l.pool).at.distance(dry.at) < l.pool.radius * METRES_PER_UNIT;
            !left.iter().any(under)
        }));
        self.blobs.extend(clinging);
        self.surface.update(&mut world.world, &self.blobs);
    }
}

/// Where droplets of `before` met something in the tick to `after`, and which way they flew: they
/// are gone, or thrown back.
fn strikes(before: &[Drop], after: &[Drop]) -> Vec<(Vec3, Vec3)> {
    const TICK: f32 = 1.0 / 60.0;
    let on = |drop: &&Drop| {
        !after.iter().any(|next| {
            next.owner == drop.owner
                && (next.age - drop.age - TICK).abs() < 0.3 * TICK
                && Vec3::from(next.velocity).dot(drop.velocity.into())
                    > 0.5 * Vec3::from(drop.velocity).length_squared()
        })
    };
    let struck = before.iter().filter(on).map(|drop| {
        let velocity = Vec3::from(drop.velocity) * METRES_PER_UNIT;
        // About half way through the tick.
        let at = Vec3::from(drop.position) * METRES_PER_UNIT + velocity * (0.5 * TICK);
        (at, velocity)
    });
    struck.collect()
}

/// Liquid `depth` metres deep about `at` (units).
fn film(at: [f32; 3], normal: [f32; 3], depth: f32, foam: f32) -> Blob {
    let point = Vec3::from(at) * METRES_PER_UNIT;
    let volume = (GRAIN * METRES_PER_UNIT).powi(2) * depth;
    Blob {
        position: point,
        radius: (volume * 0.75 / std::f32::consts::PI).cbrt(),
        velocity: Vec3::ZERO,
        lying: Some(Lying {
            point,
            normal: normal.into(),
            depth,
        }),
        foam,
    }
}

/// 0 to 1, the same for the same two numbers.
#[allow(clippy::cast_precision_loss)]
fn chance(a: u32, b: u32) -> f32 {
    let n = (a.wrapping_mul(0x9e37_79b9) ^ b.wrapping_mul(0x85eb_ca6b)).wrapping_mul(0xc2b2_ae35);
    ((n ^ (n >> 15)) >> 8) as f32 / 16_777_216.0
}

/// `puddle`'s blobs, in a sunflower's spiral out to its rim, where `arena` is under them: a
/// puddle runs up to a wall and stops at an edge. Looked up again when it has moved or grown.
fn lay<'a>(laid: &'a mut Vec<Laid>, arena: &physics::World, puddle: &Puddle) -> &'a mut Laid {
    let pool = puddle.pool;
    let (at, normal) = (Vec3::from(pool.at), Vec3::from(pool.normal));
    let index = laid.iter().position(|l| l.id == puddle.id);
    let index = index.unwrap_or_else(|| {
        laid.push(Laid {
            id: puddle.id,
            pool: Pool {
                radius: -1.0,
                ..pool
            },
            spots: Vec::new(),
            trailed: at,
            seen: true,
        });
        laid.len() - 1
    });
    let laid = &mut laid[index];
    laid.seen = true;
    laid.pool.burning = pool.burning;
    if (laid.pool.radius - pool.radius).abs() < 0.5 && at.distance(laid.pool.at.into()) < 0.5 {
        return laid;
    }
    laid.pool = pool;
    let (u, v) = normal.any_orthonormal_pair();
    #[allow(clippy::cast_precision_loss)]
    let spots = (0_u16..).map_while(|k| {
        let turn = f32::from(k) * 2.399_963 + (puddle.id % 64) as f32;
        let out = GRAIN * (f32::from(k) / std::f32::consts::PI).sqrt();
        // The blob's own width beyond its middle.
        (k == 0 || out < pool.radius - 0.4 * GRAIN)
            .then(|| at + (u * turn.cos() + v * turn.sin()) * out)
    });
    laid.spots.clear();
    (laid.spots).extend(spots.filter_map(|p| spreads(arena, pool.at, pool.normal, p.to_array())));
    laid
}

/// The liquid between two droplets that left one nozzle a tick apart, while they still fly as a
/// stream: a tick of spray is one droplet, but a jet has no gaps.
fn thread(a: &Blob, b: &Blob, blobs: &mut Vec<Blob>) {
    let gap = a.position.distance(b.position);
    let tick = a.velocity.length().max(b.velocity.length()) / 60.0;
    let together = a
        .velocity
        .normalize_or_zero()
        .dot(b.velocity.normalize_or_zero())
        > 0.95;
    if !together || gap > 2.2 * tick {
        return;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let pieces = (gap / THREAD).ceil().clamp(1.0, 12.0) as u8;
    for piece in 1..pieces {
        let t = f32::from(piece) / f32::from(pieces);
        // Thinnest half way between the two.
        let waist = 1.0 - 0.8 * t * (1.0 - t);
        blobs.push(Blob {
            position: a.position.lerp(b.position, t),
            radius: (a.radius + (b.radius - a.radius) * t) * waist,
            velocity: a.velocity.lerp(b.velocity, t),
            ..*a
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drop(x: f32, velocity: Vec3) -> Blob {
        Blob {
            position: Vec3::new(x, 1.0, 0.0),
            radius: 0.05,
            velocity,
            lying: None,
            foam: 0.0,
        }
    }

    #[test]
    fn a_droplet_strikes_where_it_ends_or_is_thrown_back() {
        let fly = |x: f32, age: f32, speed: f32| Drop {
            position: [x, 100.0, 0.0],
            velocity: [speed, 0.0, 0.0],
            owner: 1,
            age,
        };
        let tick = 1.0 / 60.0;
        let before = [
            fly(0.0, 0.1, 600.0),
            fly(50.0, 0.2, 600.0),
            fly(90.0, 0.3, 600.0),
        ];
        let after = [fly(10.0, 0.1 + tick, 600.0), fly(95.0, 0.3 + tick, -12.0)];
        let struck = strikes(&before, &after);
        let at: Vec<f32> = struck.iter().map(|(at, _)| at.x).collect();
        assert_eq!(at.len(), 2, "{struck:?}");
        assert!((at[0] - 0.55).abs() < 1e-3 && (at[1] - 0.95).abs() < 1e-3);
    }

    #[test]
    fn a_stream_is_drawn_without_gaps_and_a_splash_is_not_joined() {
        let along = Vec3::X * 18.0;
        let mut blobs = Vec::new();
        thread(&drop(0.28, along), &drop(0.0, along), &mut blobs);
        assert_eq!(blobs.len(), 4);
        assert!(blobs.iter().all(|b| (0.04..0.05).contains(&b.radius)));
        blobs.clear();
        thread(&drop(0.28, along), &drop(0.0, Vec3::Y * 5.0), &mut blobs);
        thread(&drop(3.0, along), &drop(0.0, along), &mut blobs);
        assert!(blobs.is_empty());
    }
}
