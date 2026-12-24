//! Retained geometry for beams, short tracers and one-tick flashes.
//! Retain each pair across ticks so a sustained beam only changes transforms.
use crate::gfx::{AlphaMode, Instance, InstanceId, MaterialId, MeshId, StandardMaterial, World};
use render_engine::{
    glam::{Mat4, Quat, Vec3},
    mesh::MeshData,
};

pub(super) struct Beams {
    mesh: MeshId,
    layers: [(MaterialId, f32); 2],
    active: Vec<[InstanceId; 2]>,
    used: usize,
}

impl Beams {
    pub fn new(world: &mut World) -> Self {
        Self::with_layers(
            world,
            [
                (Vec3::new(95_000., 17_000., 29_000.), 0.98, 0.005),
                (Vec3::new(52_000., 350., 3_500.), 0.33, 0.013),
            ],
        )
    }

    pub fn rail(world: &mut World) -> Self {
        Self::with_layers(
            world,
            [
                (Vec3::new(145000., 230000., 280000.), 0.98, 0.024),
                (Vec3::new(8500., 65000., 220000.), 0.44, 0.085),
            ],
        )
    }
    pub fn tracers(world: &mut World) -> Self {
        Self::with_layers(
            world,
            [
                (Vec3::new(190_000., 130_000., 48_000.), 1., 0.014),
                (Vec3::new(95_000., 28_000., 1_200.), 0.4, 0.029),
            ],
        )
    }

    pub fn shot(world: &mut World) -> Self {
        Self::with_layers(
            world,
            [
                (Vec3::new(145_000., 82_000., 24_000.), 1., 0.008),
                (Vec3::new(86_000., 23_000., 800.), 0.36, 0.017),
            ],
        )
    }

    pub fn flashes(world: &mut World) -> Self {
        Self::layered(
            world,
            flare(),
            [
                (Vec3::new(108_000., 74_000., 27_000.), 0.96, 0.014),
                (Vec3::new(64_000., 12_000., 330.), 0.36, 0.033),
            ],
        )
    }

    fn with_layers(world: &mut World, colors: [(Vec3, f32, f32); 2]) -> Self {
        Self::layered(world, tube(), colors)
    }

    fn layered(world: &mut World, shape: MeshData, colors: [(Vec3, f32, f32); 2]) -> Self {
        let mesh = world.add_shadowless_mesh(&shape);
        let layers = colors.map(|(color, alpha, radius)| {
            let material = world.add_material(&StandardMaterial {
                base_color: Vec3::ZERO.extend(alpha),
                // Solid rifle and pellet cores can instance together and write depth.
                // Keep translucent layers sorted independently, including beam cores.
                alpha_mode: if alpha < 1. {
                    AlphaMode::Blend
                } else {
                    AlphaMode::Opaque
                },
                emissive: color,
                ..Default::default()
            });
            (material, radius)
        });
        Self {
            mesh,
            layers,
            active: Vec::new(),
            used: 0,
        }
    }

    pub fn trace(&mut self, world: &mut World, from: Vec3, end: Vec3) {
        let span = end - from;
        let Some(direction) = span.try_normalize() else {
            return;
        };
        let rotation = Quat::from_rotation_arc(Vec3::Z, direction);
        let layers = self.layers.map(|(material, radius)| Instance {
            mesh: self.mesh,
            material,
            skin: None,
            world_from_local: Mat4::from_scale_rotation_translation(
                Vec3::new(radius, radius, span.length()),
                rotation,
                from,
            ),
        });
        if let Some(pair) = self.active.get(self.used) {
            for (&id, instance) in pair.iter().zip(layers) {
                world.set_instance(id, instance);
            }
        } else {
            self.active
                .push(layers.map(|instance| world.add_instance(instance)));
        }
        self.used += 1;
    }

    pub fn finish_tick(&mut self, world: &mut World) {
        for id in self.active.drain(self.used..).flatten() {
            world.remove_instance(id);
        }
        self.used = 0;
    }
}

/// A short, irregular crown with a pointed centre, aligned to local +Z.
fn flare() -> MeshData {
    let mut mesh = MeshData::default();
    let tips = [1., 0.67, 0.86, 0.51, 0.93, 0.74, 0.61];
    for (i, length) in (0u16..).zip(tips) {
        let a = std::f32::consts::TAU * f32::from(i) / 7.;
        let radial = Vec3::new(a.cos(), a.sin(), 0.);
        let width = radial.cross(Vec3::Z) * 0.26;
        let edge = radial * 0.39 + Vec3::Z * 0.15;
        let tip = radial * length + Vec3::Z * (1. - length * 0.76);
        let start = u32::from(i) * 4;
        mesh.positions
            .extend([edge - width, edge + width, tip, Vec3::Z]);
        mesh.normals.extend([radial; 4]);
        for [a, b, c] in [[0, 1, 2], [0, 1, 3]] {
            mesh.indices.extend([
                start + a,
                start + b,
                start + c,
                start + c,
                start + b,
                start + a,
            ]);
        }
    }
    mesh
}

fn tube() -> MeshData {
    let mut mesh = MeshData::default();
    const SIDES: u16 = 12;
    for i in 0..SIDES {
        let a = std::f32::consts::TAU * f32::from(i) / f32::from(SIDES);
        let normal = Vec3::new(a.cos(), a.sin(), 0.);
        mesh.positions.extend([normal, normal + Vec3::Z]);
        mesh.normals.extend([normal; 2]);
        let a = u32::from(i) * 2;
        let b = u32::from((i + 1) % SIDES) * 2;
        mesh.indices.extend([a, b, a + 1, b, b + 1, a + 1]);
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solid_tracer_cores_share_a_batch_while_glows_sort_individually() {
        for make in [Beams::shot, Beams::tracers] {
            let mut world = World::engine(render_engine::world::World::mirrored());
            let mut beams = make(&mut world);
            for count in [20_u16, 3, 0] {
                for i in 0..count {
                    let end = Vec3::new(f32::from(i), 0., 1.);
                    beams.trace(&mut world, Vec3::ZERO, end);
                }
                beams.finish_tick(&mut world);
                world.world.mirror_changes(&[]);
                assert_eq!(beams.active.len(), usize::from(count));
                assert_eq!(
                    world.world.mirror_batches(),
                    usize::from(count) + usize::from(count != 0)
                );
            }
        }
    }

    #[test]
    fn translucent_beams_and_flashes_keep_both_layers_sorted() {
        for make in [Beams::new, Beams::rail, Beams::flashes] {
            let mut world = World::engine(render_engine::world::World::mirrored());
            let mut beams = make(&mut world);
            beams.trace(&mut world, Vec3::ZERO, Vec3::X);
            beams.trace(&mut world, Vec3::ZERO, Vec3::Y);
            beams.finish_tick(&mut world);
            world.world.mirror_changes(&[]);
            assert_eq!(world.world.mirror_batches(), 4);
        }
    }

    #[test]
    fn beams_follow_both_endpoints_and_retire_independently() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        let mut beams = Beams::new(&mut world);
        let from = Vec3::new(0.5, 1.0, 3.2);
        let end = Vec3::new(-7.0, 1.6, 8.0);
        beams.trace(&mut world, from, end);
        beams.trace(&mut world, Vec3::X, Vec3::NEG_Z);
        beams.finish_tick(&mut world);
        assert_eq!(beams.active.len(), 2);
        let first = beams.active[0];
        for id in first {
            let frame = world.instance(id).world_from_local;
            assert!(frame.transform_point3(Vec3::ZERO).distance(from) < 1e-5);
            assert!(frame.transform_point3(Vec3::Z).distance(end) < 1e-5);
        }
        beams.trace(&mut world, from, from);
        beams.trace(&mut world, end, from);
        beams.finish_tick(&mut world);
        assert_eq!(beams.active, [first]);
        for id in first {
            assert!(!world.casts_shadow(id));
        }
        let frame = world.instance(first[0]).world_from_local;
        assert!(frame.transform_point3(Vec3::Z).distance(from) < 1e-5);
        beams.finish_tick(&mut world);
        assert!(beams.active.is_empty());
    }
}
