//! Match detail follows projected size, including aim zoom. Both renderers
//! reuse the same skin, pose and material when an instance changes mesh.
use crate::{
    camera,
    gfx::{MeshId, World},
};
use render_engine::{glam::Vec3, mesh::MeshData};

include!(concat!(env!("OUT_DIR"), "/castings.rs"));

#[derive(Clone, Copy)]
pub(crate) struct View {
    eye: Vec3,
    forward: Vec3,
    focal_pixels: f32,
    local: Option<u8>,
}

impl View {
    pub(crate) fn new(pivot: Vec3, camera: camera::View, height: f32, local: Option<u8>) -> Self {
        Self {
            eye: pivot + camera.offset,
            forward: camera.forward,
            focal_pixels: height * 0.5 / (camera.fov * 0.5).tan(),
            local,
        }
    }

    pub(super) fn distant(self, slot: u8, center: Vec3, was_distant: bool) -> bool {
        Some(slot) != self.local && self.small(center, was_distant)
    }

    pub(super) fn small(self, center: Vec3, was_distant: bool) -> bool {
        self.below(center, 2., if was_distant { 80. } else { 60. })
    }

    pub(super) fn small_dock(self, center: Vec3, was_small: bool) -> bool {
        // Measure the seated connector itself. At shoulder distance its 20 cm
        // collar can still be small even though the chassis fills the view.
        self.below(center, 0., if was_small { 300. } else { 250. })
    }

    // Leave a band so a small camera bob cannot switch meshes every frame.
    fn below(self, center: Vec3, near: f32, pixels_per_metre: f32) -> bool {
        let depth = (center - self.eye).dot(self.forward);
        depth > near && depth * pixels_per_metre > self.focal_pixels
    }
}

#[derive(Clone, Copy)]
pub(super) struct Levels {
    pub full: MeshId,
    distant: MeshId,
}

impl Levels {
    pub fn upload(world: &mut World, key: &str, data: &MeshData) -> Self {
        let full = world.add_mesh(data);
        let distant = compact(key, data).map_or(full, |mesh| world.add_mesh(&mesh));
        Self { full, distant }
    }

    pub fn select(self, distant: bool) -> MeshId {
        if distant { self.distant } else { self.full }
    }
}

fn gather<T: Copy>(values: &[T], kept: &[usize]) -> Vec<T> {
    if values.is_empty() {
        return Vec::new();
    }
    kept.iter().map(|&i| values[i]).collect()
}

pub(super) fn compact(key: &str, data: &MeshData) -> Option<MeshData> {
    let (source_count, reduced) = reduced_indices(key)?;
    let mut remap = vec![u32::MAX; data.positions.len()];
    let mut kept = Vec::new();
    // Wrist saddles and the folded rotor's reload port are appended after
    // importing the GLB. Keep those triangles intact at both levels.
    let indices = reduced
        .iter()
        .copied()
        .map(u32::from)
        .chain(data.indices[source_count..].iter().copied())
        .map(|index| {
            let i = index as usize;
            if remap[i] == u32::MAX {
                remap[i] = u32::try_from(kept.len()).unwrap();
                kept.push(i);
            }
            remap[i]
        })
        .collect();
    Some(MeshData {
        indices,
        positions: gather(&data.positions, &kept),
        normals: gather(&data.normals, &kept),
        uvs: gather(&data.uvs, &kept),
        tangents: gather(&data.tangents, &kept),
        colors: gather(&data.colors, &kept),
        joints: gather(&data.joints, &kept),
        weights: gather(&data.weights, &kept),
        ..Default::default()
    })
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn distant_castings_keep_each_joint_and_stay_within_budget() {
        let kit = crate::robots::load::read().unwrap();
        let shells = crate::robots::kit::shells(&kit).unwrap();
        for (key, full) in shells {
            if full.indices.len() < 3000 {
                continue;
            }
            let mesh = compact(&key, &full).unwrap();
            let budget = if key.starts_with("dock.") {
                240
            } else if key.starts_with("robot.chassis.") {
                3300
            } else {
                1900
            };
            let triangles = mesh.indices.len() / 3;
            assert!((1..=budget).contains(&triangles), "{key}: {triangles}");
            assert!(mesh.positions.len() < full.positions.len(), "{key}");
            assert_eq!(mesh.normals.len(), mesh.positions.len());
            assert_eq!(mesh.colors.len(), mesh.positions.len());
            if !full.uvs.is_empty() {
                assert_eq!(mesh.uvs.len(), mesh.positions.len());
            }
            let joints = |m: &MeshData| m.joints.iter().copied().collect::<BTreeSet<_>>();
            assert_eq!(joints(&mesh), joints(&full), "{key}");
            for tri in mesh.indices.as_chunks::<3>().0 {
                let indices = tri.map(|i| i as usize);
                assert!(indices.iter().all(|&i| mesh.positions[i].is_finite()));
                if !mesh.joints.is_empty() {
                    let [a, b, c] = indices.map(|i| mesh.joints[i]);
                    assert!(a == b && b == c, "{key} spans bones");
                }
            }
        }
    }

    #[test]
    fn zoom_and_local_control_restore_detail_without_chatter() {
        let camera = |fov| {
            View::new(
                Vec3::ZERO,
                camera::View {
                    offset: Vec3::ZERO,
                    forward: Vec3::Z,
                    fov,
                },
                800.,
                Some(1),
            )
        };
        let wide = camera(std::f32::consts::FRAC_PI_2);
        let far = Vec3::Z * 8.;
        let between = Vec3::Z * 6.;
        assert!(wide.distant(0, far, false));
        assert!(wide.distant(0, between, true));
        assert!(!wide.distant(0, between, false));
        assert!(!wide.distant(0, Vec3::Z * 4., true));
        assert!(!wide.distant(1, far, true));
        // A 20 cm lock is about 45 pixels wide at shoulder distance.
        let shoulder = Vec3::Z * 1.8;
        assert!(wide.small_dock(shoulder, false));
        assert!(!wide.small(shoulder, true));
        assert!(!wide.small_dock(Vec3::Z * 1.4, false));
        assert!(wide.small_dock(Vec3::Z * 1.4, true));
        assert!(!wide.small_dock(Vec3::Z, true));
        assert!(!camera(0.6).small_dock(shoulder, true));
        assert!(!camera(0.6).distant(0, far, true));
    }
}
