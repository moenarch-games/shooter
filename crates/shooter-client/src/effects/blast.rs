//! Fire, smoke and what flies off when something is hit or blows up.

use super::{burst_emitter, facing, sparks};
use crate::gfx::{AlphaMode, EmitterId, Instance, InstanceId, MaterialId, MeshId};
use crate::gfx::{StandardMaterial, World};
use render_engine::glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use render_engine::mesh::MeshData;
use render_engine::particles::{
    ColorBlend, ColorOverLife, Emitter, Gradient, InitModifier, Orient, ParticleBlend,
    ShapeDimension, Value,
};
use std::f32::consts::TAU;

/// The edge of a puff's picture.
const EDGE: u16 = 64;
/// How long a pressure wave runs out over the floor (seconds).
const WAVE_SECONDS: f32 = 0.32;

fn lattice(x: i32, y: i32, seed: u32) -> f32 {
    #[allow(clippy::cast_sign_loss)]
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263) ^ seed;
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    #[allow(clippy::cast_precision_loss)]
    let value = ((h ^ (h >> 16)) & 0xffff) as f32 / 65_535.0;
    value
}

/// A smooth, uneven number from 0 to 1 for each place.
pub(crate) fn noise(at: Vec2, seed: u32) -> f32 {
    let cell = at.floor();
    let t = at - cell;
    let t = t * t * (3.0 - 2.0 * t);
    #[allow(clippy::cast_possible_truncation)]
    let (x, y) = (cell.x as i32, cell.y as i32);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    mix(
        mix(lattice(x, y, seed), lattice(x + 1, y, seed), t.x),
        mix(lattice(x, y + 1, seed), lattice(x + 1, y + 1, seed), t.x),
        t.y,
    )
}

/// A billow: thick in its middle, uneven, gone before its edge.
pub(super) fn puff() -> Vec<u8> {
    let pixel = |x: u16, y: u16| {
        let half = f32::from(EDGE) / 2.0;
        let at = (Vec2::new(f32::from(x), f32::from(y)) + 0.5 - half) / half;
        let billow = 0.6 * noise(at * 2.6 + 9.0, 7) + 0.4 * noise(at * 6.0 + 3.0, 11);
        let round = 1.0 - at.length() * (0.92 + 0.45 * (1.0 - billow));
        let thick = (round * 2.0).clamp(0.0, 1.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let alpha = (thick * thick * (3.0 - 2.0 * thick) * (0.55 + 0.45 * billow) * 255.0) as u8;
        alpha
    };
    (0..EDGE)
        .flat_map(|y| (0..EDGE).map(move |x| pixel(x, y)))
        .collect()
}

fn over_life(keys: &[(f32, Vec4)]) -> Option<ColorOverLife> {
    Some(ColorOverLife {
        gradient: Gradient::new(keys.to_vec()),
        blend: ColorBlend::Overwrite,
    })
}

fn grows(from: f32, half: f32, to: f32) -> Option<Gradient<Vec2>> {
    Some(Gradient::new(vec![
        (0.0, Vec2::splat(from)),
        (0.35, Vec2::splat(half)),
        (1.0, Vec2::splat(to)),
    ]))
}

fn between(min: f32, max: f32) -> Value<f32> {
    Value::Uniform { min, max }
}

fn ball(radius: f32, speed: Value<f32>, life: Value<f32>) -> Vec<InitModifier> {
    vec![
        InitModifier::PositionSphere {
            center: Vec3::ZERO,
            radius,
            dimension: ShapeDimension::Volume,
        },
        InitModifier::VelocitySphere {
            center: Vec3::ZERO,
            speed,
        },
        InitModifier::Lifetime(life),
    ]
}

/// Along the emitter's +Z.
fn jet(spread: f32, speed: Value<f32>, life: Value<f32>) -> Vec<InitModifier> {
    vec![
        InitModifier::PositionSphere {
            center: Vec3::ZERO,
            radius: 0.03,
            dimension: ShapeDimension::Volume,
        },
        InitModifier::VelocityCone {
            direction: Vec3::Z,
            spread,
            speed,
        },
        InitModifier::Lifetime(life),
    ]
}

pub(super) struct Blasts {
    fire: EmitterId,
    soot: EmitterId,
    embers: EmitterId,
    rubble: EmitterId,
    dust: EmitterId,
    chips: EmitterId,
    smoke: EmitterId,
    waves: Waves,
}

/// The pressure waves running out over what a blast went off against.
struct Waves {
    ring: MeshId,
    running: Vec<Wave>,
}

/// A pressure wave running out over a surface.
struct Wave {
    id: InstanceId,
    material: MaterialId,
    at: Mat4,
    reach: f32,
    age: f32,
}

impl Blasts {
    pub fn new(world: &mut World) -> Self {
        let sprite = puff();
        let round = |capacity, seed, init| Emitter {
            roundness: 0.0,
            depth_fade: 0.35,
            ..burst_emitter(capacity, seed, init)
        };
        let alpha = ParticleBlend::Alpha;
        let fire = Emitter {
            accel: Vec3::Y * 2.0,
            size_over_life: grows(0.45, 1.35, 1.9),
            color_over_life: over_life(&[
                (0.0, Vec4::new(11.0, 8.0, 3.6, 1.0)),
                (0.22, Vec4::new(6.5, 2.7, 0.5, 0.85)),
                (0.55, Vec4::new(2.2, 0.6, 0.08, 0.3)),
                (1.0, Vec4::new(0.3, 0.06, 0.0, 0.0)),
            ]),
            ..round(768, 41, ball(0.3, between(0.8, 6.0), between(0.16, 0.46)))
        };
        let soot = Emitter {
            accel: Vec3::Y * 0.9,
            size_over_life: grows(0.55, 1.35, 2.3),
            color_over_life: over_life(&[
                (0.0, Vec4::new(0.5, 0.2, 0.06, 0.0)),
                (0.08, Vec4::new(0.07, 0.05, 0.042, 0.95)),
                (0.4, Vec4::new(0.075, 0.072, 0.072, 0.7)),
                (1.0, Vec4::new(0.2, 0.2, 0.21, 0.0)),
            ]),
            blend: alpha,
            ..round(512, 42, ball(0.35, between(0.3, 1.9), between(0.9, 2.1)))
        };
        let embers = Emitter {
            accel: Vec3::Y * -9.8,
            size_over_life: Some(Gradient::new(vec![
                (0.0, Vec2::new(0.22, 0.026)),
                (1.0, Vec2::new(0.05, 0.012)),
            ])),
            color_over_life: over_life(&[
                (0.0, Vec4::new(9.0, 6.0, 2.4, 1.0)),
                (0.5, Vec4::new(6.0, 1.9, 0.25, 1.0)),
                (1.0, Vec4::new(1.2, 0.12, 0.0, 0.0)),
            ]),
            orient: Orient::AlongVelocity,
            ..burst_emitter(1_024, 43, ball(0.15, between(4.0, 13.0), between(0.3, 1.0)))
        };
        let rubble = Emitter {
            accel: Vec3::Y * -13.0,
            size_over_life: Some(Gradient::new(vec![
                (0.0, Vec2::new(0.11, 0.06)),
                (1.0, Vec2::new(0.08, 0.045)),
            ])),
            color_over_life: over_life(&[
                (0.0, Vec4::new(0.05, 0.05, 0.055, 1.0)),
                (0.85, Vec4::new(0.05, 0.05, 0.055, 1.0)),
                (1.0, Vec4::new(0.05, 0.05, 0.055, 0.0)),
            ]),
            orient: Orient::AlongVelocity,
            blend: alpha,
            roundness: 0.35,
            ..burst_emitter(512, 44, jet(1.25, between(2.5, 8.5), between(0.5, 1.1)))
        };
        let dust = Emitter {
            accel: Vec3::Y * -0.25,
            size_over_life: grows(0.05, 0.26, 0.48),
            color_over_life: over_life(&[
                (0.0, Vec4::new(0.46, 0.44, 0.40, 0.5)),
                (0.4, Vec4::new(0.40, 0.385, 0.36, 0.26)),
                (1.0, Vec4::new(0.36, 0.35, 0.33, 0.0)),
            ]),
            blend: alpha,
            depth_fade: 0.12,
            ..round(1_536, 45, jet(0.75, between(0.25, 1.7), between(0.3, 0.8)))
        };
        let smoke = Emitter {
            accel: Vec3::Y * 0.35,
            size_over_life: grows(0.12, 0.42, 0.85),
            color_over_life: over_life(&[
                (0.0, Vec4::new(4.2, 1.9, 0.5, 0.75)),
                (0.05, Vec4::new(0.95, 0.72, 0.58, 0.6)),
                (0.3, Vec4::new(0.52, 0.51, 0.51, 0.34)),
                (1.0, Vec4::new(0.55, 0.55, 0.57, 0.0)),
            ]),
            blend: alpha,
            ..round(
                2_048,
                51,
                vec![
                    InitModifier::Velocity(Value::Uniform {
                        min: Vec3::splat(-0.28),
                        max: Vec3::splat(0.28),
                    }),
                    InitModifier::Lifetime(between(0.6, 1.25)),
                ],
            )
        };
        Self {
            fire: world.add_soft_emitter(&fire, &sprite),
            soot: world.add_soft_emitter(&soot, &sprite),
            dust: world.add_soft_emitter(&dust, &sprite),
            smoke: world.add_soft_emitter(&smoke, &sprite),
            embers: world.add_emitter(&embers),
            rubble: world.add_emitter(&rubble),
            chips: world.add_emitter(&sparks(
                Vec3::new(1.0, 0.93, 0.82),
                1_024,
                46,
                1.0,
                [3.0, 9.0],
            )),
            waves: Waves::new(world),
        }
    }

    /// A blast at `at` that hurts as far as `reach` (metres), on the surface it went off against.
    pub fn blast(
        &mut self,
        world: &mut World,
        at: Vec3,
        reach: f32,
        against: Option<(Vec3, Vec3)>,
    ) {
        let size = (reach / 3.0).clamp(0.6, 2.5);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let count = |n: f32| (n * size) as u32;
        // The surface throws it back.
        let normal = against.map_or(Vec3::Y, |(_, normal)| normal);
        let middle = at + normal * 0.25;
        let place =
            Mat4::from_scale_rotation_translation(Vec3::splat(size), Quat::IDENTITY, middle);
        world.burst(self.fire, count(34.0), place);
        world.burst(self.soot, count(24.0), place);
        world.burst(self.embers, count(46.0), place);
        if let Some((spot, normal)) = against {
            world.burst(
                self.rubble,
                count(18.0),
                facing(spot + normal * 0.05, normal),
            );
            world.burst(self.dust, count(26.0), facing(spot + normal * 0.05, normal));
            self.waves.start(world, spot, normal, reach * 1.15);
        }
    }

    /// Runs the waves on, `seconds` after the last frame.
    pub fn run(&mut self, world: &mut World, seconds: f32) {
        self.waves.run(world, seconds);
    }

    pub fn clear(&mut self, world: &mut World) {
        self.waves.run(world, WAVE_SECONDS);
    }

    /// A hit on the arena: grit from its panels. `heavy` 0 to 1.
    pub fn grit(&self, world: &mut World, at: Vec3, normal: Vec3, heavy: f32) {
        let place = facing(at + normal * 0.02, normal);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let dust = 1 + (heavy * 11.0) as u32;
        world.burst(self.dust, dust, place);
        if heavy >= 0.5 {
            world.burst(self.rubble, 5, place);
        }
    }

    /// A hit on a robot: bright splinters of metal.
    pub fn splinters(&self, world: &mut World, at: Vec3, normal: Vec3, count: u32) {
        world.burst(self.chips, count, facing(at + normal * 0.02, normal));
    }

    /// Smoke along the way a rocket covered.
    pub fn exhaust(&self, world: &mut World, from: Vec3, to: Vec3) {
        for step in 0..3_u8 {
            let at = from.lerp(to, f32::from(step) / 3.0);
            world.burst(self.smoke, 1, Mat4::from_translation(at));
        }
    }

    /// The cloud a launcher leaves behind it.
    pub fn launch(&self, world: &mut World, muzzle: Vec3, forward: Vec3) {
        world.burst(
            self.smoke,
            5,
            Mat4::from_translation(muzzle - forward * 0.1),
        );
        world.burst(self.dust, 10, facing(muzzle, forward));
    }
}

impl Waves {
    fn new(world: &mut World) -> Self {
        Self {
            ring: world.add_shadowless_mesh(&ring()),
            running: Vec::new(),
        }
    }

    /// One from `spot` as far as `reach` (metres).
    fn start(&mut self, world: &mut World, spot: Vec3, normal: Vec3, reach: f32) {
        let material = world.add_material(&wave_look(0.0));
        let at = Mat4::from_rotation_translation(
            Quat::from_rotation_arc(Vec3::Y, normal),
            spot + normal * 0.03,
        );
        let id = world.add_instance(Instance {
            mesh: self.ring,
            material,
            world_from_local: at * Mat4::from_scale(Vec3::splat(0.01)),
            skin: None,
        });
        self.running.push(Wave {
            id,
            material,
            at,
            reach,
            age: 0.0,
        });
    }

    fn run(&mut self, world: &mut World, seconds: f32) {
        self.running.retain_mut(|wave| {
            wave.age += seconds;
            let t = wave.age / WAVE_SECONDS;
            if t >= 1.0 {
                world.remove_instance(wave.id);
                world.remove_material(wave.material);
                return false;
            }
            let look = wave_look(t);
            world.set_material_colors(wave.material, look.base_color, look.emissive);
            let mut instance = world.instance(wave.id);
            let radius = wave.reach * (0.12 + 0.88 * (1.0 - (1.0 - t).powi(2)));
            instance.world_from_local = wave.at * Mat4::from_scale(Vec3::new(radius, 1.0, radius));
            world.set_instance(wave.id, instance);
            true
        });
    }
}

fn wave_look(t: f32) -> StandardMaterial {
    let left = 1.0 - t;
    StandardMaterial {
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        base_color: (Vec3::new(3.4, 2.2, 1.3) * left + 0.4).extend(0.75 * left * left),
        ..StandardMaterial::default()
    }
}

/// A ring of radius 1 on the floor, thickest near its outer edge.
fn ring() -> MeshData {
    const SIDES: u16 = 40;
    let mut mesh = MeshData::default();
    for i in 0..=SIDES {
        let (sine, cosine) = (TAU * f32::from(i) / f32::from(SIDES)).sin_cos();
        for (radius, alpha) in [(0.55, 0.0), (0.88, 0.55), (0.96, 1.0), (1.0, 0.0)] {
            mesh.positions
                .push(Vec3::new(cosine * radius, 0.0, sine * radius));
            mesh.normals.push(Vec3::Y);
            mesh.colors.push(Vec4::new(1.0, 1.0, 1.0, alpha));
        }
    }
    for i in 0..u32::from(SIDES) {
        for k in 0..3 {
            let (a, b) = (i * 4 + k, i * 4 + 4 + k);
            mesh.indices.extend([a, b, b + 1, a, b + 1, a + 1]);
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_puff_has_no_edge_and_the_ring_faces_up() {
        let sprite = puff();
        let edge = usize::from(EDGE);
        assert_eq!(sprite.len(), edge * edge);
        assert!(sprite[..edge].iter().all(|a| *a == 0));
        assert!(sprite[edge * edge / 2 + edge / 2] > 120);
        let ring = ring();
        let [a, b, c] = [0, 1, 2].map(|i| ring.positions[ring.indices[i] as usize]);
        assert!((b - a).cross(c - a).y > 0.0);
    }

    #[test]
    fn a_wave_runs_out_and_is_gone() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        let mut waves = Waves::new(&mut world);
        waves.start(&mut world, Vec3::ZERO, Vec3::Y, 3.0);
        let mut width = 0.0;
        for _ in 0..3 {
            waves.run(&mut world, 0.1);
            let now = world.instance(waves.running[0].id).world_from_local;
            assert!(now.x_axis.x > width);
            width = now.x_axis.x;
        }
        waves.run(&mut world, 0.1);
        assert!(waves.running.is_empty());
    }
}
