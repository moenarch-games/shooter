//! Match detail follows projected size, including aim zoom. Both renderers
//! reuse the same skin, pose and material when an instance changes mesh.
use super::cycle_data::Reader;
use crate::{
    camera,
    gfx::{Instance, InstanceId, MeshId, World},
};
use render_engine::{
    glam::{Mat4, Vec2, Vec3, Vec4},
    mesh::MeshData,
};
use std::{collections::HashMap, sync::LazyLock};

#[derive(Clone, Copy)]
pub(crate) struct View {
    eye: Vec3,
    forward: Vec3,
    focal_pixels: f32,
    slope: f32,
    sides: Option<[Vec3; 4]>,
    local: Option<u8>,
}

impl View {
    pub(crate) fn new(pivot: Vec3, camera: camera::View, height: f32, local: Option<u8>) -> Self {
        let slope = (camera.fov * 0.5).tan();
        Self {
            eye: pivot + camera.offset,
            slope,
            sides: None,
            forward: camera.forward,
            focal_pixels: height * 0.5 / slope,
            local,
        }
    }

    /// Only for a single camera without shadows. Offscreen parts still
    /// matter to the other presets' sun views.
    pub(crate) fn with_culling(mut self, aspect: f32) -> Self {
        let (forward, right, up) = camera::basis(self.forward);
        let y = self.slope;
        let x = y * aspect;
        self.sides = Some(
            [
                forward * x + right,
                forward * x - right,
                forward * y + up,
                forward * y - up,
            ]
            .map(Vec3::normalize),
        );
        self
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

/// A rigid part's local bounds. The compact mesh only removes vertices.
#[derive(Clone, Copy)]
pub(super) struct Bounds {
    center: Vec3,
    half: Vec3,
}

impl Bounds {
    pub fn new(mesh: &MeshData) -> Self {
        let mut min = mesh.positions.first().copied().unwrap_or_default();
        let mut max = min;
        for &p in &mesh.positions {
            min = min.min(p);
            max = max.max(p);
        }
        Self {
            center: (min + max) * 0.5,
            half: (max - min) * 0.5,
        }
    }

    fn transformed(self, transform: Mat4) -> Self {
        Self {
            center: transform.transform_point3(self.center),
            half: transform.x_axis.truncate().abs() * self.half.x
                + transform.y_axis.truncate().abs() * self.half.y
                + transform.z_axis.truncate().abs() * self.half.z,
        }
    }

    fn intersects_view(self, camera: View) -> bool {
        let center = self.center - camera.eye;
        // A little slack at each plane for rounding and camera bob.
        camera.sides.is_none_or(|sides| {
            sides
                .iter()
                .all(|n| n.dot(center) + n.abs().dot(self.half) >= -0.05)
        })
    }

    fn visible(self, transform: Mat4, camera: View) -> bool {
        camera.sides.is_none() || self.transformed(transform).intersects_view(camera)
    }

    pub fn pose_visible(self, transform: Mat4, joints: &[Mat4], camera: View) -> bool {
        let Some((first, rest)) = joints.split_first() else {
            return true;
        };
        if camera.sides.is_none() {
            return true;
        }
        let first = self.transformed(transform * *first);
        if first.intersects_view(camera) {
            return true;
        }
        // A blended vertex can lie between two offscreen joints. Cull only
        // when their combined box falls outside a single side of the view.
        let mut min = first.center - first.half;
        let mut max = first.center + first.half;
        for joint in rest {
            let b = self.transformed(transform * *joint);
            min = min.min(b.center - b.half);
            max = max.max(b.center + b.half);
        }
        Self {
            center: (min + max) * 0.5,
            half: (max - min) * 0.5,
        }
        .intersects_view(camera)
    }

    pub fn place(self, world: &mut World, id: InstanceId, instance: Instance, view: Option<View>) {
        self.place_tinted(world, id, instance, view, Vec3::ONE);
    }

    pub fn place_tinted(
        self,
        world: &mut World,
        id: InstanceId,
        instance: Instance,
        view: Option<View>,
        tint: Vec3,
    ) {
        // A joint can move a skinned part beyond its rest bounds.
        let visible = instance.skin.is_some()
            || view.is_none_or(|camera| self.visible(instance.world_from_local, camera));
        world.set_instance_visible(id, instance, visible, tint);
    }
}

/// A part's meshes: up close whole or worn ([`super::wear`]), and what it is drawn as far away,
/// where wear is too small to see.
#[derive(Clone, Copy)]
pub(super) struct Levels {
    pub full: MeshId,
    pub bounds: Bounds,
    worn: MeshId,
    distant: MeshId,
}

impl Levels {
    /// `wears`: whether damage shows on it.
    pub fn upload(world: &mut World, key: &str, data: &MeshData, wears: bool) -> Self {
        Self::with_far(world, data, compact(key, data), wears)
    }

    /// The panels laid over part `key`'s model.
    pub fn upload_shell(world: &mut World, key: &str, data: &MeshData, wears: bool) -> Self {
        let far = super::fittings::distant(key, data).or_else(|| compact(key, data));
        Self::with_far(world, data, far, wears)
    }

    fn with_far(world: &mut World, data: &MeshData, far: Option<MeshData>, wears: bool) -> Self {
        let full = world.add_mesh(data);
        let worn = if wears {
            world.add_mesh(&super::wear::scarred(data))
        } else {
            full
        };
        let distant = far.map_or(full, |mesh| world.add_mesh(&mesh));
        Self {
            full,
            worn,
            distant,
            bounds: Bounds::new(data),
        }
    }

    pub fn select(self, distant: bool, damaged: bool) -> MeshId {
        match (distant, damaged) {
            (true, _) => self.distant,
            (false, true) => self.worn,
            (false, false) => self.full,
        }
    }
}

fn gather<T: Copy>(values: &[T], kept: &[usize]) -> Vec<T> {
    if values.is_empty() {
        return Vec::new();
    }
    kept.iter().map(|&i| values[i]).collect()
}

/// The coarser bodies of robots far away, by part or clip piece: for each of its rigid pieces the
/// indices of the near one and the body.
static FAR: LazyLock<HashMap<&'static str, Vec<(usize, MeshData)>>> = LazyLock::new(|| {
    let mut data = Reader(include_bytes!(concat!(env!("OUT_DIR"), "/far.packed")));
    let mut bodies = HashMap::new();
    while !data.0.is_empty() {
        let key = data.name();
        let pieces = (0..data.count())
            .map(|_| (data.count(), data.far()))
            .collect();
        bodies.insert(key, pieces);
    }
    bodies
});

/// What part `key`, drawn up close as `data`, is drawn as far away.
pub(super) fn compact(key: &str, data: &MeshData) -> Option<MeshData> {
    let mut far = MeshData::default();
    let mut at = 0;
    for (near, body) in FAR.get(key)? {
        let mut body = body.clone();
        if !data.joints.is_empty() {
            // Rigid pieces turn with one joint each.
            let joint = data.joints[data.indices[at] as usize];
            far.joints.extend(vec![joint; body.positions.len()]);
            far.weights.extend(vec![Vec4::X; body.positions.len()]);
        }
        if data.uvs.is_empty() {
            body.uvs.clear();
        } else {
            body.uvs.resize(body.positions.len(), Vec2::ZERO);
        }
        super::kit::append(&mut far, body);
        at += near;
    }
    // Wrist saddles and the folded rotor's reload port were appended to the models. Keep those
    // triangles at both levels.
    let mut place = HashMap::new();
    let mut kept = Vec::new();
    let indices = data.indices[at..]
        .iter()
        .map(|&index| {
            *place.entry(index).or_insert_with(|| {
                kept.push(index as usize);
                u32::try_from(kept.len() - 1).unwrap()
            })
        })
        .collect();
    far.joints.extend(gather(&data.joints, &kept));
    far.weights.extend(gather(&data.weights, &kept));
    super::kit::append(
        &mut far,
        MeshData {
            indices,
            positions: gather(&data.positions, &kept),
            normals: gather(&data.normals, &kept),
            uvs: gather(&data.uvs, &kept),
            uvs_1: gather(&data.uvs_1, &kept),
            tangents: gather(&data.tangents, &kept),
            colors: gather(&data.colors, &kept),
            ..Default::default()
        },
    );
    Some(far)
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
            // Light enough up close to serve at any distance.
            if full.indices.len() < 900 {
                continue;
            }
            let mesh = crate::robots::fittings::distant(&key, &full)
                .or_else(|| compact(&key, &full))
                .unwrap();
            let [near, far] = [&full, &mesh].map(|mesh| mesh.indices.len() / 3);
            println!("{near:5} -> {far:5} triangles far away {key}");
            assert!(far > 0 && far * 4 <= near * 3, "{key}: {far} of {near}");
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
    fn rigid_bounds_keep_parts_crossing_the_edge_after_rotation_and_zoom() {
        let view = |fov| {
            View::new(
                Vec3::new(1., 0., 0.),
                camera::View {
                    offset: Vec3::ZERO,
                    forward: Vec3::Z,
                    fov,
                },
                800.,
                None,
            )
            .with_culling(2.)
        };
        let wide = view(std::f32::consts::FRAC_PI_2);
        let bounds = Bounds {
            center: Vec3::ZERO,
            half: Vec3::new(0.1, 2., 0.1),
        };
        let beyond = Mat4::from_translation(Vec3::new(22., 0., 10.));
        assert!(!bounds.visible(beyond, wide));
        let rotated = beyond * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2);
        assert!(bounds.visible(rotated, wide));
        assert!(!bounds.visible(rotated, view(0.8)));
        assert!(!bounds.visible(Mat4::from_translation(-Vec3::Z), wide));
        assert!(bounds.visible(Mat4::from_translation(Vec3::new(0., 11., 10.)), wide));
    }

    #[test]
    fn a_blend_between_offscreen_joints_can_still_be_visible() {
        let camera = View::new(
            Vec3::ZERO,
            camera::View {
                offset: Vec3::ZERO,
                forward: Vec3::Z,
                fov: 1.,
            },
            720.,
            None,
        );
        let narrow = camera.with_culling(1.);
        let bounds = Bounds {
            center: Vec3::ZERO,
            half: Vec3::splat(0.5),
        };
        let part = Mat4::from_translation(Vec3::new(20., 0., 10.));
        let shift = |x| Mat4::from_translation(Vec3::X * x);
        assert!(bounds.pose_visible(part, &[shift(0.), shift(-40.)], narrow));
        assert!(bounds.pose_visible(part, &[shift(0.), shift(-20.)], narrow));
        assert!(!bounds.pose_visible(part, &[shift(0.), shift(-10.)], narrow));
        assert!(bounds.pose_visible(part, &[shift(0.), shift(-10.)], camera));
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
