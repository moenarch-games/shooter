//! Retained industrial scenery. Local +Z points away from the playable floor.
//! Each fixture shares one painted mesh and one bank of luminous strips across all its copies.
use crate::gfx::{Instance, InstanceId, MaterialId, MeshId, StandardMaterial, World};
use render_engine::{
    glam::{Mat4, Quat, Vec3, Vec4, vec3},
    mesh::{MeshData, Shape},
};

const STEEL: Vec3 = vec3(0.054, 0.091, 0.13);
const CLAD: Vec3 = vec3(0.28, 0.34, 0.37);
const RUST: Vec3 = vec3(0.63, 0.135, 0.035);
const ICE: Vec3 = vec3(0.22, 0.85, 1.0);
const GOLD: Vec3 = vec3(1.0, 0.38, 0.065);

#[derive(Default)]
struct Fixture {
    paint: MeshData,
    lights: MeshData,
}
impl Fixture {
    fn beam(&mut self, a: Vec3, b: Vec3, width: f32, color: Vec3) {
        let axis = b - a;
        self.part(
            (a + b) * 0.5,
            vec3(width, axis.length(), width),
            Quat::from_rotation_arc(Vec3::Y, axis.normalize()),
            color,
        );
    }
    fn block(&mut self, center: Vec3, size: Vec3, color: Vec3) {
        self.part(center, size, Quat::IDENTITY, color);
    }
    fn part(&mut self, center: Vec3, size: Vec3, rotation: Quat, color: Vec3) {
        let mesh = if color == ICE || color == GOLD {
            &mut self.lights
        } else {
            &mut self.paint
        };
        let shape = MeshData::shape(Shape::Cuboid(size));
        let base = u32::try_from(mesh.positions.len()).expect("fixture index");
        for (p, n) in shape.positions.into_iter().zip(shape.normals) {
            mesh.positions.push(center + rotation * p);
            mesh.normals.push(rotation * n);
            mesh.colors.push(color.extend(1.0));
        }
        mesh.indices
            .extend(shape.indices.into_iter().map(|i| i + base));
    }
    fn apron() -> Self {
        let mut f = Self::default();
        f.block(
            vec3(0., -1.6, 0.),
            vec3(520., 3., 520.),
            vec3(0.095, 0.12, 0.14),
        );
        for n in -5_i16..=5 {
            let at = f32::from(n) * 17.;
            f.block(vec3(at, -0.089, 0.), vec3(0.14, 0.01, 210.), STEEL);
            f.block(vec3(0., -0.09, at), vec3(210., 0.01, 0.14), STEEL);
        }
        f
    }
    fn tower() -> Self {
        let mut f = Self::default();
        f.block(vec3(0., 13., 0.), vec3(13., 29., 11.), STEEL);
        f.block(vec3(-2., 26., 0.), vec3(7., 11., 8.), CLAD);
        for x in [-5., 4.] {
            f.block(vec3(x, 15., -5.6), vec3(2., 27., 1.4), CLAD);
        }
        for y in [8., 13., 18., 23.] {
            f.block(vec3(0., y, -5.7), vec3(14., 0.46, 2.), STEEL);
            for x in [-2.7, -0.5, 1.7] {
                f.block(vec3(x, y + 0.9, -5.53), vec3(1.85, 0.54, 0.13), ICE);
            }
        }
        for (x, h) in [(-3., 41.), (-1., 35.)] {
            f.block(vec3(x, 30., 0.), vec3(0.24, (h - 30.) * 2., 0.24), STEEL);
            f.block(vec3(x, h, 0.), Vec3::splat(0.39), GOLD);
        }
        f
    }
    fn depot() -> Self {
        let mut f = Self::default();
        f.block(vec3(0., 6., 0.), vec3(34., 14., 14.), CLAD);
        f.block(vec3(-5., 14., 0.), vec3(19., 5., 12.), STEEL);
        f.block(vec3(0., 11., -7.), vec3(35., 2., 0.6), STEEL);
        for x in [-15., -10., -5., 0., 5., 10., 15.] {
            f.block(vec3(x, 11., -7.35), vec3(4.5, 0.28, 0.12), GOLD);
            f.block(vec3(x, 5., -7.), vec3(0.65, 10., 0.9), STEEL);
        }
        for y in [13., 14., 15., 16.] {
            f.block(vec3(-5., y, -6.), vec3(20., 0.3, 1.), CLAD);
        }
        for x in [9., 12., 15.] {
            f.block(vec3(x, 16., 0.), vec3(1.7, 9., 2.), STEEL);
            f.block(vec3(x, 19., 0.), vec3(1.8, 1., 2.1), RUST);
        }
        f
    }
    // A chevron stencil on each approach, in metres relative to the centre line.
    fn lane() -> Self {
        let mut f = Self::default();
        for sign in [-1., 1.] {
            for z in [0., 1.05, 2.1] {
                f.part(
                    vec3(0.39 * sign, 0.004, z),
                    vec3(0.93, 0.006, 0.17),
                    Quat::from_rotation_y(-sign * 0.53),
                    vec3(0.91, 0.56, 0.10),
                );
            }
            f.block(
                vec3(sign * 1.14, 0.004, 1.05),
                vec3(0.085, 0.006, 3.8),
                CLAD,
            );
            f.block(vec3(sign * 1.14, 0.005, -1.2), vec3(0.085, 0.007, 0.4), ICE);
        }
        f
    }
    fn crane() -> Self {
        let mut f = Self::default();
        for x in [-1.4, 1.4] {
            f.block(vec3(x, 11., 0.), vec3(0.55, 24., 1.7), RUST);
            f.beam(vec3(0., 28., 0.), vec3(x * 1.6, 22., 0.), 0.36, STEEL);
        }
        for y in [0., 5., 10., 15.] {
            for x in [-1.4, 1.4] {
                f.beam(vec3(x, y, 0.), vec3(-x, y + 5., 0.), 0.25, STEEL);
            }
        }
        for y in [20., 22.] {
            f.block(vec3(6., y, 0.), vec3(33., 0.42, 1.9), RUST);
        }
        for x in -5..11 {
            let u = f32::from(i16::try_from(x).unwrap()) * 2.;
            let dy = if x % 2 == 0 { 1. } else { -1. };
            f.beam(
                vec3(u, 21. - dy, 0.),
                vec3(u + 2., 21. + dy, 0.),
                0.23,
                RUST,
            );
        }
        for x in [-10., 9., 21.] {
            f.beam(vec3(0., 28., 0.), vec3(x, 22., 0.), 0.095, STEEL);
        }
        f.block(vec3(-8., 19., 0.), vec3(4., 3., 3.), STEEL);
        f.block(vec3(2., 19., 0.), vec3(3.5, 2.4, 2.7), CLAD);
        f.block(vec3(2., 19., -1.37), vec3(3.1, 1., 0.1), STEEL);
        f.block(vec3(2., 18.3, -1.37), vec3(3., 0.14, 0.1), GOLD);
        for x in [14., 15.] {
            f.block(vec3(x, 16., 0.), vec3(0.07, 8., 0.07), STEEL);
        }
        f.block(vec3(14.5, 12., 0.), vec3(1.7, 1., 0.8), RUST);
        f.block(vec3(0., 28., 0.), Vec3::splat(0.43), GOLD);
        f
    }
    fn upload(self, world: &mut World) -> [MeshId; 2] {
        [world.add_mesh(&self.paint), world.add_mesh(&self.lights)]
    }
}

pub(super) struct Yard {
    apron: MeshId,
    tower: [MeshId; 2],
    depot: [MeshId; 2],
    lane: [MeshId; 2],
    crane: [MeshId; 2],
    materials: [MaterialId; 2],
}
impl Yard {
    pub(super) fn new(world: &mut World) -> Self {
        Self {
            apron: world.add_mesh(&Fixture::apron().paint),
            tower: Fixture::tower().upload(world),
            depot: Fixture::depot().upload(world),
            lane: Fixture::lane().upload(world),
            crane: Fixture::crane().upload(world),
            materials: [
                world.add_material(&StandardMaterial {
                    metallic: 0.36,
                    perceptual_roughness: 0.53,
                    ..Default::default()
                }),
                world.add_material(&StandardMaterial {
                    emissive: Vec3::splat(4200.),
                    base_color: Vec4::ONE,
                    ..Default::default()
                }),
            ],
        }
    }
    pub(super) fn draw(&self, world: &mut World, half: Vec3) -> Vec<InstanceId> {
        let mut ids = vec![world.add_instance(Instance {
            mesh: self.apron,
            material: self.materials[0],
            world_from_local: Mat4::IDENTITY,
            skin: None,
        })];
        for side in 0..4_u8 {
            let yaw = Quat::from_rotation_y(f32::from(side) * std::f32::consts::FRAC_PI_2);
            let edge = if side % 2 == 0 { half.z } else { half.x };
            let sign = if side < 2 { 1. } else { -1. };
            let mut fixtures = vec![
                (self.depot, -15. * sign, 20., 0.81),
                (self.tower, -24. * sign, 42., 0.86),
                (self.tower, -13. * sign, 61., 1.49),
                (self.depot, 19. * sign, 32., 1.18),
                (self.tower, 34. * sign, 52., 1.08),
            ];
            if side % 2 == 0 {
                fixtures.push((self.crane, -9. * sign, 10., 0.80));
                for x in [-3., 3.] {
                    fixtures.push((self.lane, x, 12. - edge, 1.));
                }
            } else {
                fixtures.push((self.tower, 7. * sign, 55., 1.17));
            }
            for (meshes, x, z, h) in fixtures {
                let world_from_local = Mat4::from_scale_rotation_translation(
                    vec3(1., h, 1.),
                    yaw,
                    yaw * vec3(x, 0., z + edge),
                );
                for (mesh, material) in meshes.into_iter().zip(self.materials) {
                    ids.push(world.add_instance(Instance {
                        mesh,
                        material,
                        world_from_local,
                        skin: None,
                    }));
                }
            }
        }
        ids
    }
}

#[test]
fn industrial_fixtures_have_intact_surfaces_and_clear_the_boundary() {
    // All scenery sits at least 10 m behind the wall. A stray girder must not enter play.
    for fixture in [Fixture::crane(), Fixture::depot(), Fixture::tower()] {
        for mesh in [fixture.paint, fixture.lights] {
            assert!(!mesh.indices.is_empty());
            assert_eq!(mesh.positions.len(), mesh.colors.len());
            assert!(mesh.positions.iter().all(|p| p.is_finite() && p.z > -10.0));
            let (triangles, extra) = mesh.indices.as_chunks::<3>();
            assert!(extra.is_empty());
            for tri in triangles {
                let [a, b, c] = tri.map(|i| mesh.positions[i as usize]);
                assert!((b - a).cross(c - a).dot(mesh.normals[tri[0] as usize]) > 0.);
            }
        }
    }
    let apron = Fixture::apron();
    assert!(apron.paint.positions.iter().all(|p| p.y < 0.));
}
