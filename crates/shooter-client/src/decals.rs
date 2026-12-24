//! Short-lived scorch marks on static arena faces. A fighter hit also has a
//! normal, so only accept contacts supported by the current arena geometry.
use crate::gfx::{AlphaMode, Instance, InstanceId, MaterialId, MeshId, StandardMaterial, World};
use crate::scene::{METRES_PER_UNIT, metres};
use render_engine::{
    glam::{Mat4, Quat, Vec2, Vec3},
    material::TextureData,
    mesh::MeshData,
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
    instance: Option<InstanceId>,
    marks: VecDeque<(Mat4, f32)>,
    surface: Option<(Arena, Scenery)>,
    broken: Vec<u16>,
    time: f32,
}

impl Decals {
    pub fn new(world: &mut World) -> Self {
        let texture = world.add_texture(&scorch());
        // Blended instances sort separately. These quads lie on opaque surfaces,
        // so draw them together in impact order (newer marks over older ones).
        let mut plane = MeshData::default();
        for i in 0..LIMIT {
            let base = u32::try_from(i * 4).unwrap();
            plane.indices.extend([0, 1, 2, 0, 2, 3].map(|j| base + j));
            plane.positions.extend([Vec3::ZERO; 4]);
            plane.normals.extend([Vec3::Y; 4]);
            plane.uvs.extend([Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y]);
        }
        Self {
            mesh: world.add_shadowless_mesh(&plane),
            material: world.add_material(&StandardMaterial {
                base_color_texture: Some(texture),
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 0.94,
                ..Default::default()
            }),
            instance: None,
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
        self.marks.clear();
        if let Some(id) = self.instance.take() {
            world.remove_instance(id);
        }
    }

    /// Coalesce contact, expiry and destruction across every pending tick.
    pub fn update<'a>(
        &mut self,
        world: &mut World,
        seconds: f32,
        state: &[PlaceableState],
        events: impl Iterator<Item = &'a Event>,
    ) {
        let previous = self.marks.len();
        self.advance(seconds, state);
        let mut changed = self.marks.len() != previous;
        for event in events {
            if let Some(frame) = self.contact(event) {
                if self.marks.len() == LIMIT {
                    self.marks.pop_front();
                }
                self.marks.push_back((frame, self.time + LIFE));
                changed = true;
            }
        }
        if !changed {
            return;
        }
        let Some((first, _)) = self.marks.front() else {
            self.clear(world);
            return;
        };
        // Unused quads collapse to a point within the active bounds.
        let mut positions = [first.w_axis.truncate(); LIMIT * 4];
        let mut normals = [Vec3::Y; LIMIT * 4];
        for (i, (frame, _)) in self.marks.iter().enumerate() {
            let x = frame.x_axis.truncate();
            let z = frame.z_axis.truncate();
            let at = frame.w_axis.truncate();
            positions[4 * i..4 * i + 4].copy_from_slice(&[
                at - x + z,
                at + x + z,
                at + x - z,
                at - x - z,
            ]);
            normals[4 * i..4 * i + 4].fill(frame.y_axis.truncate().normalize());
        }
        world.set_mesh_positions_normals(self.mesh, &positions, &normals);
        self.instance.get_or_insert_with(|| {
            world.add_instance(Instance {
                mesh: self.mesh,
                material: self.material,
                skin: None,
                world_from_local: Mat4::IDENTITY,
            })
        });
    }

    fn advance(&mut self, seconds: f32, state: &[PlaceableState]) {
        self.time += seconds;
        while self
            .marks
            .front()
            .is_some_and(|(_, expires)| *expires <= self.time)
        {
            self.marks.pop_front();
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
        self.marks.retain(|(frame, _)| {
            supported(
                arena,
                frame.w_axis.truncate(),
                frame.y_axis.truncate().normalize(),
            )
        });
    }

    fn contact(&self, event: &Event) -> Option<Mat4> {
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
                    _ => return None,
                };
                (end, normal, radius)
            }
            Event::Pellet { at, normal, .. } => (at, normal, 0.045),
            _ => return None,
        };
        let (arena, _) = self.surface.as_ref()?;
        let at = Vec3::from(point) * METRES_PER_UNIT;
        let n = Vec3::from(normal).try_normalize()?;
        if !supported(arena, at, n) {
            return None;
        }
        // Reuse an existing mark where a held beam stays on one spot.
        if self.marks.iter().rev().take(16).any(|(frame, _)| {
            frame.w_axis.truncate().distance_squared(at) < (radius * 0.32).powi(2)
        }) {
            return None;
        }
        let spin = at.dot(Vec3::new(13.7, 7.3, 5.9));
        let rotation = Quat::from_rotation_arc(Vec3::Y, n) * Quat::from_rotation_y(spin);
        Some(Mat4::from_scale_rotation_translation(
            Vec3::splat(radius),
            rotation,
            at + n * 0.003,
        ))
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
        let contacts = [
            [0., 80., 0.],
            [0., 120., 0.],
            [150., 0., 0.],
            [150., 0., 0.],
        ]
        .map(hit);
        decals.update(&mut world, 0., &[], contacts.iter());
        assert_eq!(decals.marks.len(), 2);
        assert!(!world.casts_shadow(decals.instance.unwrap()));
        decals.update(
            &mut world,
            0.1,
            &[PlaceableState { id: 0, health: 0 }],
            [].iter(),
        );
        assert_eq!(decals.marks.len(), 1);
        decals.update(&mut world, LIFE, &[], [].iter());
        assert!(decals.instance.is_none());
        assert!(decals.marks.is_empty());
    }

    #[test]
    fn sustained_fire_is_bounded_and_reset_clears_the_world() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        let mut decals = Decals::new(&mut world);
        decals.arena(&mut world, Arena::greybox());
        let contacts: Vec<_> = (0..180u16)
            .map(|i| hit([f32::from(i) * 10. - 900., 0., 0.]))
            .collect();
        decals.update(&mut world, 0., &[], contacts.iter());
        assert_eq!(decals.marks.len(), LIMIT);
        let edits = world.world.mirror_changes(&[]);
        assert_eq!(edits.commands.matches("positionsNormals").count(), 1);
        assert_eq!(world.world.mirror_batches(), 1);
        decals.update(&mut world, 0.1, &[], contacts.last().into_iter());
        assert_eq!(world.world.mirror_changes(&[]).commands, "[]");
        decals.update(&mut world, 0.1, &[], contacts.first().into_iter());
        let replacement = world.world.mirror_changes(&[]);
        assert!(replacement.commands.contains("positionsNormals"));
        // Replacing a mark touches the mesh alone. Resending retained rows
        // here would also resend the static arena on every frame with a hit.
        assert_eq!(replacement.work.rows, 0);
        assert_eq!(decals.marks.len(), LIMIT);
        decals.clear(&mut world);
        world.world.mirror_changes(&[]);
        assert_eq!(world.world.mirror_batches(), 0);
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
    let contacts = [
        (0., 0., Weapon::EnergyRifle),
        (0.24, 0.07, Weapon::Laser),
        (-0.31, 0.04, Weapon::RailGun),
    ]
    .map(|(x, z, weapon)| Event::Beam {
        weapon,
        from: [0.; 3],
        end: ((focus + Vec3::new(x, 0., z)) * 100.).to_array(),
        normal: [0., 1., 0.],
        struck: true,
    });
    decals.update(&mut gpu.world, 0., &[], contacts.iter());
    gpu.render(&mut view, &[], 0)?;
    let (_, _, after) = gpu.read_frame()?;
    let centre = ((h / 2 * w + w / 2) * 4) as usize;
    assert!(before[centre].saturating_sub(after[centre]) > 20);
    Ok(())
}
