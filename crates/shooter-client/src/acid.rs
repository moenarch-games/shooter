//! The acid as it is drawn: a liquid of the client's own ([`shooter_sim::acid`]) fed by the streams
//! shown, its surface meshed by render-engine. The host's decides what is hurt.

use crate::gfx::World;
use crate::scene::METRES_PER_UNIT;
use render_engine::fluid::{Blob, LiquidSurface, LiquidSurfaceConfig, Lying};
use render_engine::glam::Vec3;
use render_engine::material::WaterMaterial;
use shooter_sim::MapId;
use shooter_sim::acid::Acid;
use shooter_sim::damage::Hitboxes;
use shooter_sim::physics;

/// Ticks between looks at the host's pools for acid missed here.
const LOOK_TICKS: u32 = 60;
/// How much deeper than it is a film is drawn: millimetres of acid would show neither colour nor
/// an edge at a fighter's distance. Its volume grows with it, so that it covers the same ground.
const BODY: f32 = 2.5;
/// Metres between the blobs that draw a stream's thread from one tick's droplet to the next.
const THREAD: f32 = 0.06;

pub(crate) struct AcidView {
    /// The liquid, and the map it runs over.
    liquid: Option<(Option<MapId>, Acid)>,
    surface: LiquidSurface,
    /// This tick's streams: whose, where they leave (metres) and which way.
    sprays: Vec<(u8, Vec3, Vec3)>,
    blobs: Vec<Blob>,
    /// The droplets in the air, by the stream and tick they left in.
    flying: Vec<((usize, u32), Blob)>,
    ticks: u32,
}

impl AcidView {
    pub fn new(world: &mut World) -> Self {
        let material = world.world.add_water_material(&WaterMaterial {
            absorption: Vec3::new(75.0, 14.0, 160.0),
            scattering: Vec3::new(0.2, 0.5, 0.02),
            glow: Vec3::new(260.0, 900.0, 20.0),
            ripple_strength: 0.14,
            perceptual_roughness: 0.16,
            ..WaterMaterial::liquid()
        });
        let config = LiquidSurfaceConfig {
            cell: 0.05,
            ..LiquidSurfaceConfig::default()
        };
        Self {
            liquid: None,
            surface: LiquidSurface::new(material, config),
            sprays: Vec::new(),
            blobs: Vec::new(),
            flying: Vec::new(),
            ticks: 0,
        }
    }

    pub fn clear(&mut self, world: &mut World) {
        self.liquid = None;
        self.sprays.clear();
        self.surface.clear(&mut world.world);
    }

    /// A tick of `slot`'s stream leaving `muzzle` (metres) along `way`.
    pub fn spray(&mut self, slot: u8, muzzle: Vec3, way: Vec3) {
        self.sprays.push((slot, muzzle, way));
    }

    /// The tick's streams leave, and the acid flows on over `arena` (`map`'s) and `robots`.
    pub fn flow(
        &mut self,
        arena: &physics::World,
        map: Option<MapId>,
        robots: &[Option<Hitboxes>],
    ) {
        self.ticks = self.ticks.wrapping_add(1);
        if self.liquid.as_ref().is_none_or(|(on, _)| *on != map) {
            self.liquid = Some((map, Acid::new(arena, 0)));
        }
        let Some((_, acid)) = &mut self.liquid else {
            return;
        };
        for (slot, muzzle, way) in self.sprays.drain(..) {
            let from = (muzzle / METRES_PER_UNIT).to_array();
            let way = way.normalize_or(Vec3::Z).to_array();
            if let Err(error) = acid.spray(usize::from(slot), from, way) {
                crate::log(&error.to_string());
            }
        }
        if let Err(error) = acid.step(arena, robots) {
            crate::log(&error.to_string());
            acid.clear();
        }
    }

    /// Meshes the acid as it is now, after a look at the host's `pools` for what it lacks.
    pub fn draw(&mut self, world: &mut World, pools: &[([f32; 3], [f32; 3])]) {
        let Some((_, acid)) = &mut self.liquid else {
            return;
        };
        if self.ticks >= LOOK_TICKS {
            self.ticks = 0;
            acid.adopt(pools);
        }
        let metres = |v: [f32; 3]| Vec3::from(v) * METRES_PER_UNIT;
        let radius = acid.radius() * METRES_PER_UNIT;
        self.blobs.clear();
        self.flying.clear();
        for drop in acid.drops() {
            let velocity = metres(drop.velocity);
            let volume = drop.left.max(0.05) * drop.lying.map_or(1.0, |_| BODY);
            let blob = Blob {
                position: metres(drop.position),
                radius: radius * volume.cbrt(),
                velocity,
                lying: drop.lying.map(|(point, normal, depth)| Lying {
                    point: metres(point),
                    normal: normal.into(),
                    depth: depth * METRES_PER_UNIT * drop.left * BODY,
                }),
                foam: ((velocity.length() - 4.0) / 12.0).clamp(0.0, 0.3),
            };
            self.blobs.push(blob);
            if blob.lying.is_none() {
                self.flying.push((drop.stream, blob));
            }
        }
        self.flying.sort_unstable_by_key(|(stream, _)| *stream);
        for pair in self.flying.windows(2) {
            let [((slot, tick), a), ((next_slot, next_tick), b)] = pair else {
                continue;
            };
            if slot == next_slot && tick + 1 == *next_tick {
                thread(a, b, &mut self.blobs);
            }
        }
        self.surface.update(&mut world.world, &self.blobs);
    }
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
    if !together || gap > 2.0 * tick {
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
