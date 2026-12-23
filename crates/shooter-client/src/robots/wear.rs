//! Two finishes per weapon mesh. Sample in bind space once so the metal
//! exposed on a moving slide stays on that slide through recoil and reload.
use crate::gfx::{MeshId, World};
use render_engine::{
    glam::{Vec3, Vec4},
    mesh::MeshData,
};

#[derive(Clone, Copy)]
pub(super) struct Finish {
    pub clean: MeshId,
    worn: MeshId,
}

impl Finish {
    pub fn upload(world: &mut World, mesh: &MeshData, weapon: bool) -> Self {
        let clean = world.add_mesh(mesh);
        let worn = if weapon {
            world.add_mesh(&scarred(mesh))
        } else {
            clean
        };
        Self { clean, worn }
    }

    pub fn select(self, damaged: bool) -> MeshId {
        if damaged { self.worn } else { self.clean }
    }
}

pub(super) fn weapon_surface(key: &str) -> bool {
    key.starts_with("weapon.") || key.starts_with("mod.")
}

fn scarred(source: &MeshData) -> MeshData {
    let mut mesh = source.clone();
    mesh.colors.resize(mesh.positions.len(), Vec4::ONE);
    for (&p, colour) in mesh.positions.iter().zip(&mut mesh.colors) {
        // Broad patches of scorched paint and narrow chips through to steel.
        // Equal positions on either side of a UV seam get the same treatment.
        let grain = (p.dot(Vec3::new(371., 139., 237.))).sin();
        let scorch = (p.dot(Vec3::new(27., 46., -18.)) + 0.6 * grain).sin()
            + (p.dot(Vec3::new(-59., 22., 35.))).cos();
        let edge = (p.dot(Vec3::new(95., -41., 190.)) + 0.3 * grain).sin();
        let base = colour.truncate();
        let steel = Vec3::new(0.39, 0.42, 0.43);
        let soot = Vec3::new(0.018, 0.011, 0.009);
        let rgb = if edge > 0.91 && scorch > -0.5 {
            steel * (0.85 + 0.15 * grain)
        } else {
            base.lerp(soot, 0.19 + 0.8 * super::pose::ramp(scorch, -0.65, 0.8))
        };
        *colour = rgb.extend(colour.w);
    }
    gouges(source, &mut mesh);
    mesh
}

/// Cut a tapered dark line beside a bright lip on broad faces. All four
/// points lie inside the same triangle and follow the same rigid link.
fn gouges(source: &MeshData, mesh: &mut MeshData) {
    for (index, &[a, b, c]) in source.indices.as_chunks::<3>().0.iter().enumerate() {
        let [a, b, c] = [a, b, c].map(|i| i as usize);
        let [p, q, r] = [a, b, c].map(|i| source.positions[i]);
        let face = (q - p).cross(r - p);
        if face.length_squared() < 0.0007_f32.powi(2) || index % 3 == 1 {
            continue;
        }
        if !source.joints.is_empty()
            && [b, c].iter().any(|&i| {
                source.joints[i] != source.joints[a] || source.weights[i] != source.weights[a]
            })
        {
            continue;
        }
        let normal = face.normalize();
        let start = p.lerp(q, 0.28).lerp(r, 0.11);
        let end = q.lerp(r, 0.58).lerp(p, 0.12);
        let middle = start.lerp(end, 0.44);
        let across = normal.cross(end - start).normalize() * 0.0016;
        let Ok(first) = u32::try_from(mesh.positions.len()) else {
            break;
        };
        for (point, intensity) in [
            (start, 0.03),
            (middle - across, 0.006),
            (end, 0.04),
            (middle + across, 0.82),
        ] {
            mesh.positions.push(point + normal * 0.00035);
            mesh.normals.push(normal);
            mesh.colors.push(Vec3::splat(intensity).extend(1.));
            if let Some(&uv) = source.uvs.get(a) {
                mesh.uvs.push(uv);
            }
            if let Some(&tangent) = source.tangents.get(a) {
                mesh.tangents.push(tangent);
            }
            if let Some(&joint) = source.joints.get(a) {
                mesh.joints.push(joint);
                mesh.weights.push(source.weights[a]);
            }
        }
        mesh.indices
            .extend([first, first + 1, first + 2, first, first + 2, first + 3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use render_engine::mesh::Shape;

    #[test]
    fn scratches_preserve_rigid_skin_and_leave_the_clean_mesh_alone() {
        let mut clean = MeshData::shape(Shape::Cuboid(Vec3::splat(0.1)));
        clean.joints.resize(clean.positions.len(), [3, 0, 0, 0]);
        clean.weights.resize(clean.positions.len(), Vec4::X);
        let worn = scarred(&clean);
        assert!(worn.positions.len() > clean.positions.len());
        assert_eq!(worn.normals.len(), worn.positions.len());
        assert_eq!(worn.colors.len(), worn.positions.len());
        assert_eq!(worn.joints.len(), worn.positions.len());
        assert_eq!(worn.weights.len(), worn.positions.len());
        assert!(worn.joints.iter().all(|j| j[0] == 3));
        assert!(clean.colors.is_empty());
    }
}
