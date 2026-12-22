//! Short-lived scorch marks on static arena faces. A fighter hit also has a
//! normal, so only accept contacts supported by the current arena geometry.
use crate::gfx::{AlphaMode, Instance, InstanceId, MaterialId, MeshId, StandardMaterial, World};
use crate::scene::{METRES_PER_UNIT, metres};
use render_engine::{
    glam::{Mat4, Quat, Vec2, Vec3},
    material::TextureData,
    mesh::{MeshData, Shape},
    wgpu::TextureFormat,
};
use shooter_sim::{
    Arena, Event, Piece, Weapon,
    physics::RampRise,
    scenery::{PlaceableState, Scenery},
};
use std::collections::VecDeque;

const LIMIT: usize = 128;
const LIFE: f32 = 18.0;

pub(crate) struct Decals {
    mesh: MeshId,
    material: MaterialId,
    marks: VecDeque<(InstanceId, f32)>,
    surface: Option<(Arena, Scenery)>,
    broken: Vec<u16>,
    time: f32,
}

impl Decals {
    pub fn new(world: &mut World) -> Self {
        let texture = world.add_texture(&scorch());
        let mut plane = MeshData::shape(Shape::Plane(Vec2::splat(2.0)));
        plane.uvs = vec![Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
        Self {
            mesh: world.add_shadowless_mesh(&plane),
            material: world.add_material(&StandardMaterial {
                base_color_texture: Some(texture),
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 0.94,
                ..Default::default()
            }),
            marks: VecDeque::new(),
            surface: None,
            broken: Vec::new(),
            time: 0.0,
        }
    }

    pub fn arena(&mut self, world: &mut World, arena: Arena) {
        self.clear(world);
        self.broken.clear();
        let scenery = Scenery::of(&arena);
        self.surface = Some((arena, scenery));
    }

    pub fn clear(&mut self, world: &mut World) {
        for (id, _) in self.marks.drain(..) {
            world.remove_instance(id);
        }
    }

    pub fn advance(&mut self, world: &mut World, seconds: f32, state: &[PlaceableState]) {
        self.time += seconds;
        while self
            .marks
            .front()
            .is_some_and(|(_, expires)| *expires <= self.time)
        {
            self.remove_oldest(world);
        }
        let broken = || state.iter().filter(|p| p.health == 0).map(|p| p.id);
        if self.broken.iter().copied().eq(broken()) {
            return;
        }
        let Some((arena, scenery)) = &mut self.surface else {
            return;
        };
        if scenery.adopt(state).is_err() {
            return;
        }
        scenery.settle(arena);
        self.broken.clear();
        self.broken.extend(broken());
        // Retire only marks whose supporting face disappeared.
        self.marks.retain(|(id, _)| {
            let frame = world.instance(*id).world_from_local;
            let keep = supported(
                arena,
                frame.w_axis.truncate(),
                frame.y_axis.truncate().normalize(),
            );
            if !keep {
                world.remove_instance(*id);
            }
            keep
        });
    }

    fn remove_oldest(&mut self, world: &mut World) {
        if let Some((id, _)) = self.marks.pop_front() {
            world.remove_instance(id);
        }
    }

    pub fn hit(&mut self, world: &mut World, event: &Event) {
        let (point, normal, radius) = match *event {
            Event::Beam {
                weapon,
                end,
                normal,
                struck: true,
                ..
            } => {
                let radius = match weapon {
                    Weapon::EnergyRifle => 0.055_f32,
                    Weapon::RailGun => 0.18,
                    Weapon::Laser => 0.065,
                    _ => return,
                };
                (end, normal, radius)
            }
            Event::Pellet { at, normal, .. } => (at, normal, 0.045),
            _ => return,
        };
        let Some((arena, _)) = &self.surface else {
            return;
        };
        let at = Vec3::from(point) * METRES_PER_UNIT;
        let Some(n) = Vec3::from(normal).try_normalize() else {
            return;
        };
        if !supported(arena, at, n) {
            return;
        }
        // Reuse an existing mark where a held beam stays on one spot.
        if self.marks.iter().rev().take(16).any(|(id, _)| {
            world
                .instance(*id)
                .world_from_local
                .w_axis
                .truncate()
                .distance_squared(at)
                < (radius * 0.32).powi(2)
        }) {
            return;
        }
        if self.marks.len() == LIMIT {
            self.remove_oldest(world);
        }
        let spin = at.dot(Vec3::new(13.7, 7.3, 5.9));
        let rotation = Quat::from_rotation_arc(Vec3::Y, n) * Quat::from_rotation_y(spin);
        let id = world.add_instance(Instance {
            mesh: self.mesh,
            material: self.material,
            skin: None,
            world_from_local: Mat4::from_scale_rotation_translation(
                Vec3::splat(radius),
                rotation,
                at + n * 0.003,
            ),
        });
        self.marks.push_back((id, self.time + LIFE));
    }
}

fn supported(arena: &Arena, at: Vec3, n: Vec3) -> bool {
    const EPS: f32 = 0.009;
    if n.y > 0.999 && at.y.abs() < EPS {
        return true;
    }
    arena.pieces.iter().any(|piece| {
        let p = at - metres(piece.center());
        let h = metres(piece.half());
        if (p.abs() - h).max_element() > EPS {
            return false;
        }
        if let Piece::Ramp { rises, .. } = piece {
            let run = match rises {
                RampRise::PosX => Vec3::X,
                RampRise::NegX => Vec3::NEG_X,
                RampRise::PosZ => Vec3::Z,
                RampRise::NegZ => Vec3::NEG_Z,
            };
            let slope = (Vec3::Y * run.abs().dot(h) - run * h.y).normalize();
            if n.dot(slope) > 0.999 {
                return p.dot(slope).abs() < EPS;
            }
            if p.dot(slope) > EPS {
                return false;
            }
        }
        n.abs().max_element() > 0.999 && (p.dot(n) - h.dot(n.abs())).abs() < EPS
    })
}

// A chipped, heat-discoloured rim around a charcoal centre, with radial flecks.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn scorch() -> TextureData {
    let mut pixels = Vec::with_capacity(96 * 96 * 4);
    let mut seed = 1234u32;
    for y in 0..96u16 {
        for x in 0..96u16 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let grit = f32::from(seed.to_be_bytes()[0]) / 255.;
            let p = (Vec2::new(f32::from(x), f32::from(y)) - Vec2::splat(47.5)) / 48.;
            let a = p.y.atan2(p.x);
            let r =
                p.length() * (1.0 + 0.08 * (9. * a).sin() + 0.11 * (17. * a).cos() + grit * 0.23);
            let alpha = ((1. - r) * 1.6).clamp(0., 1.) * (0.78 + 0.22 * grit);
            let rgb = if r < 0.24 {
                [9, 10, 14]
            } else if r < 0.32 && grit > 0.34 {
                [174, 103, 63]
            } else {
                [30, 24, 26]
            };
            pixels.extend(rgb);
            pixels.push((alpha * 252.) as u8);
        }
    }
    TextureData {
        width: 96,
        height: 96,
        format: TextureFormat::Rgba8UnormSrgb,
        levels: vec![pixels],
        sampler: Default::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shooter_sim::arena_kit::{Module, Placement, Turn, pieces};

    fn hit(end: [f32; 3]) -> Event {
        Event::Beam {
            weapon: Weapon::EnergyRifle,
            from: [0., 200., 0.],
            end,
            normal: [0., 1., 0.],
            struck: true,
        }
    }

    #[test]
    fn only_supported_hits_survive_cover_breaks() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        let mut decals = Decals::new(&mut world);
        let mut arena = Arena::greybox();
        arena.placements =
            vec![Placement::new(Module::Crate, [0, 0, 0], Turn::None).destructible()];
        arena.pieces = pieces(&arena.placements);
        decals.arena(&mut world, arena);
        for at in [
            [0., 80., 0.],
            [0., 120., 0.],
            [150., 0., 0.],
            [150., 0., 0.],
        ] {
            decals.hit(&mut world, &hit(at));
        }
        assert_eq!(decals.marks.len(), 2);
        for &(id, _) in &decals.marks {
            assert!(!world.casts_shadow(id));
        }
        decals.advance(&mut world, 0.1, &[PlaceableState { id: 0, health: 0 }]);
        assert_eq!(decals.marks.len(), 1);
        decals.advance(&mut world, LIFE, &[]);
        assert!(decals.marks.is_empty());
    }

    #[test]
    fn sustained_fire_is_bounded_and_reset_clears_the_world() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        let mut decals = Decals::new(&mut world);
        decals.arena(&mut world, Arena::greybox());
        for i in 0..180u16 {
            decals.hit(&mut world, &hit([f32::from(i) * 10. - 900., 0., 0.]));
        }
        assert_eq!(decals.marks.len(), LIMIT);
        decals.clear(&mut world);
        assert!(decals.marks.is_empty());
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
#[ignore = "offscreen GPU render"]
fn scorch_darkens_the_floor_at_the_contact() -> Result<(), String> {
    use crate::{gpu::Gpu, scene};
    let mut gpu = Gpu::offscreen(1280, 720)?;
    let mut decals = Decals::new(&mut gpu.world);
    let arena = Arena::greybox();
    scene::build(&mut gpu.world, &arena, None);
    decals.arena(&mut gpu.world, arena);
    let focus = Vec3::new(6.5, 0., -6.5);
    let eye = focus + Vec3::new(0.1, 0.58, -0.43);
    let mut view = scene::frame(
        eye,
        (focus - eye).normalize(),
        vec![],
        &scene::Lighting::ASSEMBLY_WORKS,
    );
    gpu.render(&mut view, &[], 0)?;
    let (w, h, before) = gpu.read_frame()?;
    for (x, z, weapon) in [
        (0., 0., Weapon::EnergyRifle),
        (0.24, 0.07, Weapon::Laser),
        (-0.31, 0.04, Weapon::RailGun),
    ] {
        decals.hit(
            &mut gpu.world,
            &Event::Beam {
                weapon,
                from: [0.; 3],
                end: ((focus + Vec3::new(x, 0., z)) * 100.).to_array(),
                normal: [0., 1., 0.],
                struck: true,
            },
        );
    }
    gpu.render(&mut view, &[], 0)?;
    let (_, _, after) = gpu.read_frame()?;
    let centre = ((h / 2 * w + w / 2) * 4) as usize;
    assert!(before[centre].saturating_sub(after[centre]) > 20);
    Ok(())
}
