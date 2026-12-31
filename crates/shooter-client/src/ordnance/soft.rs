//! Light without a surface: shapes whose vertices say how bright and how thick they are, drawn on
//! one unlit see-through material. Both sides of each face are in the mesh.

use crate::gfx::{MeshId, World};
use render_engine::glam::Vec3;
use render_engine::mesh::MeshData;
use std::f32::consts::TAU;

/// How far a swung blade dips under the level it is swung at (radians).
pub(super) const DIP: f32 = 0.2;
/// What a trail's length grows by from one mesh to the next (radians), and how many there are.
const TRAIL_STEP: f32 = 0.24;
const TRAILS: u8 = 6;

pub(super) struct Shapes {
    /// A flame a metre long, licking along -Z.
    pub flame: MeshId,
    /// Over a pad with something on it, and round a pack of ammunition.
    pub column: MeshId,
    pub beacon: MeshId,
    /// A wall of light round a circle of radius 1.
    pub curtain: MeshId,
    trails: Vec<MeshId>,
}

impl Shapes {
    pub fn new(world: &mut World) -> Self {
        let mut add = |mesh: &MeshData| world.add_shadowless_mesh(mesh);
        Self {
            flame: add(&flame()),
            column: add(&beam(0.27, 0.34, 1.7, 0.22)),
            beacon: add(&beacon()),
            curtain: add(&beam(1.0, 1.0, 1.05, 0.34)),
            trails: (1..=TRAILS)
                .map(|step| add(&trail(f32::from(step) * TRAIL_STEP)))
                .collect(),
        }
    }

    /// The trail of a blade that has swept `angle` radians so far.
    pub fn trail(&self, angle: f32) -> Option<MeshId> {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = (angle / TRAIL_STEP) as usize;
        let last = self.trails.len();
        steps
            .checked_sub(1)
            .map(|step| self.trails[step.min(last - 1)])
    }
}

/// Appends a row-by-row surface, `width` vertices to a row, seen from both sides.
fn weave(mesh: &mut MeshData, width: u32, vertices: impl Iterator<Item = (Vec3, Vec3, f32)>) {
    let base = u32::try_from(mesh.positions.len()).expect("small mesh");
    for (at, color, alpha) in vertices {
        mesh.positions.push(at);
        mesh.normals.push(Vec3::Y);
        mesh.colors.push(color.extend(alpha));
    }
    let rows = (u32::try_from(mesh.positions.len()).expect("small mesh") - base) / width;
    for row in 1..rows {
        for i in 1..width {
            let (a, b) = (base + (row - 1) * width + i - 1, base + row * width + i - 1);
            let face = [a, a + 1, b + 1, a, b + 1, b];
            mesh.indices.extend(face);
            mesh.indices.extend(face.into_iter().rev());
        }
    }
}

/// Turned rings: each a radius, a place along `axis`, a colour and how thick it is.
fn turned<const N: usize>(sides: u16, rings: [(f32, f32, Vec3, f32); N], z: bool) -> MeshData {
    let mut mesh = MeshData::default();
    let vertices = rings.into_iter().flat_map(|(radius, along, color, alpha)| {
        (0..=sides).map(move |i| {
            let (sine, cosine) = (TAU * f32::from(i) / f32::from(sides)).sin_cos();
            let at = if z {
                Vec3::new(cosine * radius, sine * radius, -along)
            } else {
                Vec3::new(cosine * radius, along, sine * radius)
            };
            (at, color, alpha)
        })
    });
    weave(&mut mesh, u32::from(sides) + 1, vertices);
    mesh
}

fn join(mut mesh: MeshData, more: MeshData) -> MeshData {
    let base = u32::try_from(mesh.positions.len()).expect("small mesh");
    mesh.positions.extend(more.positions);
    mesh.normals.extend(more.normals);
    mesh.colors.extend(more.colors);
    mesh.indices
        .extend(more.indices.into_iter().map(|i| i + base));
    mesh
}

/// White at the bell, orange along its length, gone at the tip; a hotter one inside it.
fn flame() -> MeshData {
    let (hot, warm, cool) = (
        Vec3::new(9.0, 7.0, 4.2),
        Vec3::new(6.0, 2.3, 0.45),
        Vec3::new(1.8, 0.35, 0.04),
    );
    let outer = turned(
        12,
        [
            (0.034, 0.0, warm, 0.75),
            (0.062, 0.12, warm, 0.62),
            (0.052, 0.34, warm, 0.42),
            (0.028, 0.66, cool, 0.20),
            (0.004, 1.0, cool, 0.0),
        ],
        true,
    );
    let inner = turned(
        8,
        [
            (0.026, 0.0, hot, 1.0),
            (0.032, 0.08, hot, 0.95),
            (0.018, 0.27, hot, 0.7),
            (0.002, 0.48, warm, 0.0),
        ],
        true,
    );
    join(outer, inner)
}

/// An open tube of light that fades upward.
fn beam(foot: f32, top: f32, height: f32, alpha: f32) -> MeshData {
    let sides = if foot >= 1.0 { 64 } else { 20 };
    let ring = |t: f32, thick: f32| {
        let radius = foot + (top - foot) * t;
        (radius, 0.05 + height * t, Vec3::ONE, alpha * thick)
    };
    let rings = [
        ring(0.0, 1.0),
        ring(0.14, 0.55),
        ring(0.45, 0.2),
        ring(1.0, 0.0),
    ];
    turned(sides, rings, false)
}

/// A pool of light on the floor and a thin beam out of it, to be seen from across a hall.
fn beacon() -> MeshData {
    let pool = turned(
        24,
        [
            (0.02, 0.012, Vec3::ONE, 0.30),
            (0.30, 0.012, Vec3::ONE, 0.34),
            (0.36, 0.012, Vec3::ONE, 0.20),
            (0.60, 0.012, Vec3::ONE, 0.0),
        ],
        false,
    );
    join(pool, beam(0.02, 0.02, 1.3, 0.3))
}

/// What a blade a metre long leaves behind it, `arc` radians of its way: brightest at its edge
/// and its tip. The blade points along +Z and moves toward +X.
fn trail(arc: f32) -> MeshData {
    const SPOKES: u16 = 14;
    const RADII: [(f32, f32); 5] = [
        (0.24, 0.0),
        (0.50, 0.16),
        (0.80, 0.42),
        (0.97, 0.85),
        (1.0, 0.0),
    ];
    let mut mesh = MeshData::default();
    let vertices = (0..=SPOKES).flat_map(|spoke| {
        let back = f32::from(spoke) / f32::from(SPOKES);
        let (sine, cosine) = (-back * arc).sin_cos();
        let left = (1.0 - back).powf(1.6);
        RADII.into_iter().map(move |(radius, bright)| {
            // The far end narrows to the tip's line.
            let radius = radius + (0.97 - radius).max(0.0) * back * 0.75;
            let level = DIP.cos() * radius;
            let at = Vec3::new(sine * level, -DIP.sin() * radius, cosine * level);
            (at, Vec3::ONE, bright * left)
        })
    });
    weave(&mut mesh, 5, vertices);
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use render_engine::glam::Vec4;

    #[test]
    fn shapes_fade_to_nothing_and_are_closed_index_lists() {
        for mesh in [flame(), beacon(), beam(1.0, 1.0, 1.05, 0.34), trail(1.2)] {
            let count = u32::try_from(mesh.positions.len()).unwrap();
            assert!(mesh.indices.iter().all(|i| *i < count));
            assert_eq!(mesh.colors.len(), mesh.positions.len());
            let alpha = |c: &Vec4| (0.0..=1.0).contains(&c.w);
            assert!(mesh.colors.iter().all(alpha));
            assert!(mesh.colors.iter().any(|c| c.w == 0.0));
        }
    }

    #[test]
    fn a_trail_grows_with_the_swing_and_lies_behind_it() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        let shapes = Shapes::new(&mut world);
        assert!(shapes.trail(0.1).is_none());
        assert_ne!(shapes.trail(0.3), shapes.trail(1.0));
        assert_eq!(shapes.trail(2.0), shapes.trail(2.6));
        assert!(trail(1.0).positions.iter().all(|p| p.x <= 1e-6));
    }
}
