//! Marks on static arena faces: scorches of shots, burns of blasts and the glow of both. A fighter hit also has a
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
/// Burns a blast leaves, and how wide one is (metres).
const BURNS: usize = 48;
const BURN_LIFE: f32 = 40.0;
const BURN_RADIUS: f32 = 1.5;
/// Spots still glowing, and how long the hottest take to cool.
const HEATS: usize = 32;
const HEAT_LIFE: f32 = 1.6;

/// What liquids leave where they lay, and how long (seconds).
const STAINS: usize = 32;
const STAIN_LIFE: f32 = 30.0;

/// What a liquid does to a surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stain {
    /// Acid ate at it.
    Etched,
    /// Oil burnt on it.
    Burnt,
}

/// Marks of one look, drawn together.
struct Layer {
    limit: usize,
    life: f32,
    /// They shrink away as they cool instead of staying until their time is up.
    cools: bool,
    mesh: MeshId,
    material: MaterialId,
    instance: Option<InstanceId>,
    marks: VecDeque<(Mat4, f32)>,
}

impl Layer {
    fn new(world: &mut World, limit: usize, life: f32, look: &StandardMaterial) -> Self {
        // Blended instances sort separately. These quads lie on opaque surfaces,
        // so draw them together in impact order (newer marks over older ones).
        let mut plane = MeshData::default();
        for i in 0..limit {
            let base = u32::try_from(i * 4).unwrap();
            plane.indices.extend([0, 1, 2, 0, 2, 3].map(|j| base + j));
            plane.positions.extend([Vec3::ZERO; 4]);
            plane.normals.extend([Vec3::Y; 4]);
            plane.uvs.extend([Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y]);
        }
        Self {
            limit,
            life,
            cools: false,
            mesh: world.add_shadowless_mesh(&plane),
            material: world.add_material(&StandardMaterial {
                alpha_mode: AlphaMode::Blend,
                ..*look
            }),
            instance: None,
            marks: VecDeque::new(),
        }
    }

    fn clear(&mut self, world: &mut World) {
        self.marks.clear();
        if let Some(id) = self.instance.take() {
            world.remove_instance(id);
        }
    }

    fn mark(&mut self, frame: Mat4, now: f32) {
        if self.marks.len() == self.limit {
            self.marks.pop_front();
        }
        self.marks.push_back((frame, now + self.life));
    }

    /// Drops what is over at `now`, and whether it did.
    fn expire(&mut self, now: f32) -> bool {
        let before = self.marks.len();
        while (self.marks.front()).is_some_and(|(_, expires)| *expires <= now) {
            self.marks.pop_front();
        }
        self.marks.len() != before
    }

    fn draw(&mut self, world: &mut World, now: f32) {
        let Some((first, _)) = self.marks.front() else {
            self.clear(world);
            return;
        };
        // Unused quads collapse to a point within the active bounds.
        let mut positions = vec![first.w_axis.truncate(); self.limit * 4];
        let mut normals = vec![Vec3::Y; self.limit * 4];
        for (i, (frame, expires)) in self.marks.iter().enumerate() {
            let size = if self.cools {
                ((expires - now) / self.life).clamp(0.0, 1.0).sqrt()
            } else {
                1.0
            };
            let x = frame.x_axis.truncate() * size;
            let z = frame.z_axis.truncate() * size;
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
}

pub(crate) struct Decals {
    /// What shots leave, what blasts burn, and what still glows of either.
    shots: Layer,
    burns: Layer,
    heat: Layer,
    etched: Layer,
    surface: Option<(Arena, Scenery)>,
    broken: Vec<u16>,
    time: f32,
}

impl Decals {
    pub fn new(world: &mut World) -> Self {
        let [shot, burn, glow, eaten] =
            [scorch(), burn(), glow(), eaten()].map(|t| world.add_texture(&t));
        let painted = |texture| StandardMaterial {
            base_color_texture: Some(texture),
            perceptual_roughness: 0.94,
            ..Default::default()
        };
        Self {
            shots: Layer::new(world, LIMIT, LIFE, &painted(shot)),
            burns: Layer::new(world, BURNS, BURN_LIFE, &painted(burn)),
            heat: Layer {
                cools: true,
                ..Layer::new(
                    world,
                    HEATS,
                    HEAT_LIFE,
                    &StandardMaterial {
                        unlit: true,
                        base_color: Vec3::new(5.5, 1.5, 0.22).extend(1.0),
                        ..painted(glow)
                    },
                )
            },
            etched: Layer::new(world, STAINS, STAIN_LIFE, &painted(eaten)),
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
        for layer in [
            &mut self.shots,
            &mut self.burns,
            &mut self.heat,
            &mut self.etched,
        ] {
            layer.clear(world);
        }
    }

    /// The `stain` of a pool `radius` metres wide to each side that lay at `at`.
    pub fn stain(&mut self, world: &mut World, stain: Stain, at: Vec3, normal: Vec3, radius: f32) {
        let on = self.nearest_face(at, 0.15);
        let Some((spot, normal, room)) = on.filter(|(_, face, _)| face.dot(normal) > 0.99) else {
            return;
        };
        let now = self.time;
        let layer = match stain {
            Stain::Etched => &mut self.etched,
            Stain::Burnt => &mut self.burns,
        };
        layer.mark(laid(spot, normal, (1.25 * radius).min(room)), now);
        layer.draw(world, now);
    }

    /// Whether a shot that met `at` (metres) met the arena there, not a robot.
    pub fn on_arena(&self, at: Vec3, normal: Vec3) -> bool {
        let arena = self.surface.as_ref().map(|(arena, _)| arena);
        arena.is_some_and(|arena| supported(arena, at, normal))
    }

    /// The arena's face nearest to `at`, within `reach` (metres): a spot on it, its normal and how
    /// far it goes on from there.
    pub fn nearest_face(&self, at: Vec3, reach: f32) -> Option<(Vec3, Vec3, f32)> {
        nearest_face(&self.surface.as_ref()?.0, at, reach)
    }

    /// Coalesce contact, expiry and destruction across every pending tick.
    pub fn update<'a>(
        &mut self,
        world: &mut World,
        seconds: f32,
        state: &[PlaceableState],
        events: impl Iterator<Item = &'a Event>,
    ) {
        self.time += seconds;
        let now = self.time;
        let fallen = self.settle(state);
        let mut changed = [&mut self.shots, &mut self.burns, &mut self.heat]
            .map(|layer| layer.expire(now) || fallen);
        if self.etched.expire(now) || fallen {
            self.etched.draw(world, now);
        }
        for event in events {
            if let Some((frame, hot)) = self.contact(event) {
                self.shots.mark(frame, now);
                changed[0] = true;
                if hot > 0.0 {
                    self.heat.mark(raised(frame, hot, 0.002), now);
                    changed[2] = true;
                }
            }
            if let Some(frame) = self.blast(event) {
                self.burns.mark(frame, now);
                self.heat.mark(raised(frame, 0.36, 0.004), now);
                (changed[1], changed[2]) = (true, true);
            }
        }
        changed[2] |= !self.heat.marks.is_empty();
        for (layer, changed) in [&mut self.shots, &mut self.burns, &mut self.heat]
            .into_iter()
            .zip(changed)
        {
            if changed {
                layer.draw(world, now);
            }
        }
    }

    /// Follows the arena's destruction, and says whether a mark lost its face to it.
    fn settle(&mut self, state: &[PlaceableState]) -> bool {
        let broken = || state.iter().filter(|p| p.health == 0).map(|p| p.id);
        if self.broken.iter().copied().eq(broken()) {
            return false;
        }
        let Some((arena, scenery)) = &mut self.surface else {
            return false;
        };
        if scenery.adopt(state).is_err() {
            return false;
        }
        scenery.settle(arena);
        self.broken.clear();
        self.broken.extend(broken());
        // Retire only marks whose supporting face disappeared.
        for layer in [
            &mut self.shots,
            &mut self.burns,
            &mut self.heat,
            &mut self.etched,
        ] {
            layer.marks.retain(|(frame, _)| {
                supported(
                    arena,
                    frame.w_axis.truncate(),
                    frame.y_axis.truncate().normalize(),
                )
            });
        }
        true
    }

    /// The burn of an explosion, on the face nearest to it.
    fn blast(&self, event: &Event) -> Option<Mat4> {
        let at = match *event {
            Event::Exploded { at } => at,
            Event::Detonated { at, damage, .. } if damage > 0 => at,
            _ => return None,
        };
        let at = Vec3::from(at) * METRES_PER_UNIT;
        let (spot, normal, room) = self.nearest_face(at, 1.0)?;
        let near = 1.0 - 0.4 * at.distance(spot);
        let radius = (BURN_RADIUS * near).min(room);
        (radius > 0.25).then(|| laid(spot, normal, radius))
    }

    /// The mark a shot leaves on the arena, and the share of it that glows.
    fn contact(&self, event: &Event) -> Option<(Mat4, f32)> {
        let (point, normal, radius, hot) = match *event {
            Event::Beam {
                weapon,
                end,
                normal,
                struck: true,
                ..
            } => {
                let (radius, hot) = match weapon {
                    Weapon::EnergyRifle => (0.055_f32, 0.0),
                    Weapon::RailGun => (0.18, 0.55),
                    Weapon::Laser => (0.065, 0.9),
                    _ => return None,
                };
                (end, normal, radius, hot)
            }
            Event::Pellet { at, normal, .. } => (at, normal, 0.045, 0.0),
            _ => return None,
        };
        let (arena, _) = self.surface.as_ref()?;
        let at = Vec3::from(point) * METRES_PER_UNIT;
        let n = Vec3::from(normal).try_normalize()?;
        if !supported(arena, at, n) {
            return None;
        }
        // Reuse an existing mark where a held beam stays on one spot.
        if self.shots.marks.iter().rev().take(16).any(|(frame, _)| {
            frame.w_axis.truncate().distance_squared(at) < (radius * 0.32).powi(2)
        }) {
            return None;
        }
        Some((laid(at, n, radius), hot))
    }
}

/// A mark `radius` metres wide to each side on the face at `at`, turned by where it is.
fn laid(at: Vec3, normal: Vec3, radius: f32) -> Mat4 {
    let spin = at.dot(Vec3::new(13.7, 7.3, 5.9));
    Mat4::from_scale_rotation_translation(
        Vec3::splat(radius),
        Quat::from_rotation_arc(Vec3::Y, normal) * Quat::from_rotation_y(spin),
        at + normal * 0.003,
    )
}

/// `frame` drawn at `share` of its size, `higher` metres over it.
fn raised(frame: Mat4, share: f32, higher: f32) -> Mat4 {
    let normal = frame.y_axis.truncate().normalize();
    let mut raised = frame * Mat4::from_scale(Vec3::splat(share));
    raised.w_axis += (normal * higher).extend(0.0);
    raised
}

/// The face of the arena nearest to `at`: the floor, or a side of a block it is outside of.
fn nearest_face(arena: &Arena, at: Vec3, reach: f32) -> Option<(Vec3, Vec3, f32)> {
    let floor = (at.y.abs() < reach).then_some((Vec3::new(at.x, 0.0, at.z), Vec3::Y, f32::MAX));
    let sides = arena.pieces.iter().filter_map(|piece| {
        let Piece::Block { .. } = piece else {
            return None;
        };
        let (center, half) = (metres(piece.center()), metres(piece.half()));
        let off = at - center;
        let out = off.abs() - half;
        // Straight out from one side: over an edge there is no face to burn.
        let axis = [0, 1, 2]
            .into_iter()
            .filter(|&i| out[i] > -0.05)
            .max_by(|&i, &j| out[i].total_cmp(&out[j]))?;
        let across = [(axis + 1) % 3, (axis + 2) % 3];
        if out[axis] > reach || across.iter().any(|&i| out[i] > 0.0) {
            return None;
        }
        let mut normal = Vec3::ZERO;
        normal[axis] = off[axis].signum();
        let mut spot = at;
        spot[axis] = center[axis] + half[axis] * normal[axis];
        let room = across.iter().map(|&i| -out[i]).fold(f32::MAX, f32::min);
        Some((spot, normal, room))
    });
    floor
        .into_iter()
        .chain(sides)
        .min_by(|a, b| a.0.distance(at).total_cmp(&b.0.distance(at)))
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

/// A picture of `edge` pixels a side: each its colour and alpha, from where it is (-1 to 1).
fn painted(edge: u16, pixel: impl Fn(Vec2, f32) -> ([u8; 3], f32)) -> TextureData {
    let mut pixels = Vec::with_capacity(usize::from(edge) * usize::from(edge) * 4);
    let mut seed = 1234u32;
    let half = f32::from(edge) / 2.0;
    for y in 0..edge {
        for x in 0..edge {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let grit = f32::from(seed.to_be_bytes()[0]) / 255.;
            let p = (Vec2::new(f32::from(x), f32::from(y)) + 0.5 - half) / half;
            let (rgb, alpha) = pixel(p, grit);
            pixels.extend(rgb);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            pixels.push((alpha.clamp(0.0, 1.0) * 252.) as u8);
        }
    }
    TextureData {
        width: u32::from(edge),
        height: u32::from(edge),
        format: TextureFormat::Rgba8UnormSrgb,
        levels: vec![pixels],
        sampler: Default::default(),
    }
}

/// Where acid lay: bleached in blotches, pitted, and dark with what it dissolved along its rim.
fn eaten() -> TextureData {
    use crate::effects::blast::noise;
    painted(192, |p, grit| {
        let r = p.length();
        let way = p.normalize_or_zero();
        let edge = 0.62 + 0.3 * noise(way * 2.1 + 11.0, 9) - 0.1 * noise(way * 6.0 + 3.0, 13);
        let blotch = 0.6 * noise(p * 3.2 + 5.0, 17) + 0.4 * noise(p * 8.0 + 9.0, 19);
        let within = ((edge - r) / 0.12).clamp(0.0, 1.0);
        let rim = 1.0 - ((r - edge + 0.1).abs() / 0.11).clamp(0.0, 1.0);
        let pit = ((noise(p * 15.0 + 2.0, 23) - 0.62) * 6.0).clamp(0.0, 1.0);
        let pale = (blotch * 1.5 - 0.25).clamp(0.0, 1.0) * (1.0 - rim) * (1.0 - pit);
        let shade = |dark: f32, light: f32| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let value = (dark + (light - dark) * pale + 10.0 * grit) as u8;
            value
        };
        let rgb = [shade(26.0, 122.0), shade(30.0, 128.0), shade(14.0, 72.0)];
        (
            rgb,
            within * (0.45 + 0.35 * rim + 0.3 * pit + 0.15 * blotch),
        )
    })
}

/// What a blast leaves: soot in uneven tongues run outward from a bared middle.
fn burn() -> TextureData {
    use crate::effects::blast::noise;
    painted(192, |p, grit| {
        let r = p.length();
        let way = p.normalize_or_zero();
        let tongues = 0.55 * noise(way * 2.3 + 7.0, 3) + 0.45 * noise(way * 7.5 + 20.0, 5);
        let far = 0.42 + 0.62 * tongues;
        let clouds = noise(p * 4.5 + 11.0, 9);
        let soot = ((far - r) / 0.4).clamp(0., 1.) * (0.7 + 0.5 * clouds);
        let bare = ((0.17 - r + 0.14 * clouds) / 0.16).clamp(0., 1.);
        // Flecks thrown beyond the soot.
        let fleck = r > far * 0.8 && r < 0.93 && grit > 0.992;
        let rgb = if bare > 0.5 {
            [52, 47, 48]
        } else if grit > 0.8 && r < 0.4 {
            [34, 27, 23]
        } else {
            [15, 13, 13]
        };
        let alpha = soot.min(1.0) * (0.92 + 0.08 * grit) * (1. - 0.4 * bare);
        (rgb, if fleck { 0.6 } else { alpha })
    })
}

/// A spot of hot metal: only how much it glows.
fn glow() -> TextureData {
    painted(64, |p, grit| {
        let left = (1. - p.length()).clamp(0., 1.);
        ([255; 3], left * left * (0.85 + 0.15 * grit))
    })
}

// A chipped, heat-discoloured rim around a charcoal centre, with radial flecks.
fn scorch() -> TextureData {
    painted(96, |p, grit| {
        let a = p.y.atan2(p.x);
        let r = p.length() * (1.0 + 0.08 * (9. * a).sin() + 0.11 * (17. * a).cos() + grit * 0.23);
        let alpha = ((1. - r) * 1.6).clamp(0., 1.) * (0.78 + 0.22 * grit);
        let rgb = if r < 0.24 {
            [9, 10, 14]
        } else if r < 0.32 && grit > 0.34 {
            [174, 103, 63]
        } else {
            [30, 24, 26]
        };
        (rgb, alpha)
    })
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
        assert_eq!(decals.shots.marks.len(), 2);
        assert!(!world.casts_shadow(decals.shots.instance.unwrap()));
        decals.update(
            &mut world,
            0.1,
            &[PlaceableState { id: 0, health: 0 }],
            [].iter(),
        );
        assert_eq!(decals.shots.marks.len(), 1);
        decals.update(&mut world, LIFE, &[], [].iter());
        assert!(decals.shots.instance.is_none());
        assert!(decals.shots.marks.is_empty());
    }

    #[test]
    fn a_blast_burns_the_nearest_face_and_what_glows_cools() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        let mut decals = Decals::new(&mut world);
        // The greybox's platform is 8 m wide and 2 m high.
        decals.arena(&mut world, Arena::greybox());
        let normal = |at: [f32; 3]| {
            let face = decals.nearest_face(Vec3::from(at), 1.0);
            face.map(|(_, normal, _)| normal)
        };
        assert_eq!(normal([9.0, 0.3, 9.0]), Some(Vec3::Y));
        assert_eq!(normal([1.0, 2.2, 1.0]), Some(Vec3::Y));
        assert_eq!(normal([4.2, 1.0, 3.0]), Some(Vec3::X));
        assert_eq!(normal([9.0, 5.0, 9.0]), None);
        let blast = |at| Event::Exploded { at };
        let events = [blast([900.0, 20.0, 900.0]), blast([900.0, 500.0, 900.0])];
        decals.update(&mut world, 0., &[], events.iter());
        assert_eq!((decals.burns.marks.len(), decals.heat.marks.len()), (1, 1));
        decals.update(&mut world, HEAT_LIFE + 0.1, &[], [].iter());
        assert_eq!((decals.burns.marks.len(), decals.heat.marks.len()), (1, 0));
        assert!(decals.heat.instance.is_none());
        decals.clear(&mut world);
        assert!(decals.burns.instance.is_none());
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
        assert_eq!(decals.shots.marks.len(), LIMIT);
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
        assert_eq!(decals.shots.marks.len(), LIMIT);
        decals.clear(&mut world);
        world.world.mirror_changes(&[]);
        assert_eq!(world.world.mirror_batches(), 0);
        assert!(decals.shots.marks.is_empty());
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
