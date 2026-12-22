//! A keyed shoe on the incoming part and a four-dog rotating collar on the frame.
//! The shoe follows the part. Only the collar turns, so final placement stays exact.
use super::{model::Model, pose::PosedPart};
use crate::gfx::{Instance, InstanceId, MaterialId, MeshId, World};
use crate::scene::METRES_PER_UNIT;
use render_engine::glam::{Mat4, Quat, Vec3};
use shooter_sim::{
    Assembly,
    mechanics::sockets,
    robot::{Kind, PartId},
    salvage::INSTALL_TICKS,
};

pub(super) struct Motion {
    pub gap: f32,
    recess: f32,
    twist: f32,
    extension: f32,
}

pub(super) fn motion(remaining: u8) -> Motion {
    let t = 1. - f32::from(remaining) / f32::from(INSTALL_TICKS);
    let ease = |start: f32, end: f32| {
        let v = ((t - start) / (end - start)).clamp(0., 1.);
        v * v * (3. - 2. * v)
    };
    let pull = 1. - ease(0.78, 1.);
    Motion {
        gap: 0.30 * (1. - ease(0., 0.48)) + 0.043 * pull,
        recess: 0.052 * (1. - ease(0., 0.19)),
        twist: std::f32::consts::FRAC_PI_4 * (1. - ease(0.49, 0.77)),
        extension: 0.043 * ease(0.14, 0.47) * pull,
    }
}

pub(super) struct Dock {
    pub instances: [InstanceId; 3],
    child: usize,
    mesh_from_socket: Mat4,
}

impl Dock {
    pub fn spawn(
        world: &mut World,
        build: &Assembly,
        model: &Model,
        meshes: [MeshId; 3],
        material: MaterialId,
    ) -> Vec<Self> {
        let sites = sockets(build);
        model
            .parts
            .iter()
            .enumerate()
            .filter_map(|(child, part)| {
                let mount = build.part(part.id)?.mount?;
                let parent = &model.parts[part.parent?];
                if !matches!(
                    parent.kind,
                    Kind::Chassis(_) | Kind::Beam | Kind::Rail | Kind::Adapter
                ) {
                    return None;
                }
                let site = sites
                    .iter()
                    .find(|s| s.part == mount.parent && s.socket == mount.socket)?;
                let frame = Mat4::from_rotation_translation(
                    Quat::from_rotation_arc(Vec3::Z, Vec3::from(site.normal).normalize()),
                    Vec3::from(site.centre) * METRES_PER_UNIT,
                );
                Some(Self {
                    child,
                    mesh_from_socket: part.robot_from_local.inverse() * frame,
                    instances: meshes.map(|mesh| {
                        world.add_instance(Instance {
                            mesh,
                            material,
                            world_from_local: super::draw::HIDDEN,
                            skin: None,
                        })
                    }),
                })
            })
            .collect()
    }

    pub fn update(
        &self,
        world: &mut World,
        model: &Model,
        pose: &[PosedPart],
        installing: Option<(PartId, u8)>,
        meshes: [MeshId; 3],
        ghost: Option<PartId>,
    ) {
        let child = &pose[self.child];
        let id = model.parts[self.child].id;
        let remaining = installing
            .filter(|(part, _)| *part == id)
            .map_or(0, |(_, ticks)| ticks);
        let lock = motion(remaining);
        let shoe = child.world_from_local * self.mesh_from_socket;
        let seat = shoe * Mat4::from_translation(-Vec3::Z * (lock.gap + lock.recess));
        let collar = seat
            * Mat4::from_rotation_translation(
                Quat::from_rotation_z(lock.twist),
                Vec3::Z * lock.extension,
            );
        for ((instance, transform), mesh) in self
            .instances
            .into_iter()
            .zip([seat, shoe, collar])
            .zip(meshes)
        {
            let mut placed = world.instance(instance);
            placed.mesh = mesh;
            placed.world_from_local = if child.detached || ghost == Some(id) {
                super::draw::HIDDEN
            } else {
                transform
            };
            world.set_instance(instance, placed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn collar_captures_before_the_final_pull() {
        let open = motion(INSTALL_TICKS);
        let capture = motion(INSTALL_TICKS / 2);
        let locked = motion(INSTALL_TICKS / 5);
        let seated = motion(0);
        assert!(open.gap > 0.3 && open.extension == 0.);
        assert!((capture.gap - capture.extension).abs() < 0.001 && capture.twist > 0.7);
        assert!(locked.twist == 0. && locked.gap > 0.03);
        assert_eq!((seated.gap, seated.twist, seated.extension), (0., 0., 0.));
    }
}
