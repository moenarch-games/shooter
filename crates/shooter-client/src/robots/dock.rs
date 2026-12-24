//! A keyed shoe on the incoming part and a four-dog rotating collar on the frame.
//! The shoe follows the part. Only the collar turns, so final placement stays exact.
use super::{model::Model, pose::PosedPart};
use crate::gfx::{Instance, InstanceId, MaterialId, MeshId, World};
use crate::scene::METRES_PER_UNIT;
use render_engine::{
    glam::{Mat4, Quat, Vec3},
    mesh::MeshData,
};
use shooter_sim::{
    Assembly,
    mechanics::sockets,
    robot::{Kind, PartId},
    salvage::INSTALL_TICKS,
};
use std::collections::HashMap;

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

pub(super) struct Meshes {
    pieces: [(MeshId, super::detail::Bounds); 3],
    pub locked: MeshId,
    bounds: super::detail::Bounds,
}

impl Meshes {
    pub fn upload(
        world: &mut World,
        panels: &mut HashMap<String, MeshData>,
    ) -> Result<Self, String> {
        // At motion(0) all three transforms coincide. Pack the reduced pieces
        // once and share that mesh across all builds and both render paths.
        let mut locked = MeshData::default();
        let mut piece = |key| {
            let mesh = panels.remove(key).ok_or_else(|| format!("missing {key}"))?;
            let reduced = super::detail::compact(key, &mesh)
                .ok_or_else(|| format!("missing reduced {key}"))?;
            super::kit::append(&mut locked, reduced);
            Ok::<_, String>((world.add_mesh(&mesh), super::detail::Bounds::new(&mesh)))
        };
        Ok(Self {
            pieces: [
                piece("dock.seat")?,
                piece("dock.shoe")?,
                piece("dock.lock")?,
            ],
            locked: world.add_mesh(&locked),
            bounds: super::detail::Bounds::new(&locked),
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Placement {
    pub installing: Option<(PartId, u8)>,
    pub ghost: Option<PartId>,
    pub view: Option<super::detail::View>,
    pub tint: Vec3,
}

pub(super) struct Dock {
    seat: InstanceId,
    moving: Option<[InstanceId; 2]>,
    pub(super) child: usize,
    pub(super) part: PartId,
    mesh_from_socket: Mat4,
}

impl Dock {
    pub fn spawn(
        world: &mut World,
        build: &Assembly,
        model: &Model,
        mesh: MeshId,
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
                    part: part.id,
                    mesh_from_socket: part.robot_from_local.inverse() * frame,
                    seat: world.add_instance(Instance {
                        mesh,
                        material,
                        world_from_local: super::draw::HIDDEN,
                        skin: None,
                    }),
                    moving: None,
                })
            })
            .collect()
    }

    pub fn instances(&self) -> impl Iterator<Item = InstanceId> + use<> {
        std::iter::once(self.seat).chain(self.moving.into_iter().flatten())
    }

    pub fn update(
        &mut self,
        world: &mut World,
        pose: &[PosedPart],
        meshes: &Meshes,
        placement: Placement,
    ) {
        let Placement {
            installing,
            ghost,
            view,
            tint,
        } = placement;
        let child = &pose[self.child];
        let remaining = installing
            .filter(|(part, _)| *part == self.part)
            .map_or(0, |(_, ticks)| ticks);
        let shoe = child.world_from_local * self.mesh_from_socket;
        let hidden = child.detached || ghost == Some(self.part);
        let mut placed = world.instance(self.seat);
        let small = view
            .is_some_and(|camera| camera.small_dock(shoe.w_axis.truncate(), self.moving.is_none()));
        if small && remaining == 0 {
            if let Some(pair) = self.moving.take() {
                for instance in pair {
                    world.remove_instance(instance);
                }
            }
            placed.mesh = meshes.locked;
            placed.world_from_local = if hidden { super::draw::HIDDEN } else { shoe };
            meshes
                .bounds
                .place_tinted(world, self.seat, placed, view, tint);
            return;
        }
        let [_, (foot, _), (ring, _)] = meshes.pieces;
        self.moving.get_or_insert_with(|| {
            [foot, ring].map(|mesh| world.add_instance(Instance { mesh, ..placed }))
        });
        let lock = motion(remaining);
        let seat = shoe * Mat4::from_translation(-Vec3::Z * (lock.gap + lock.recess));
        let collar = seat
            * Mat4::from_rotation_translation(
                Quat::from_rotation_z(lock.twist),
                Vec3::Z * lock.extension,
            );
        for ((instance, transform), (mesh, bounds)) in self
            .instances()
            .zip([seat, shoe, collar])
            .zip(meshes.pieces)
        {
            placed.mesh = mesh;
            placed.world_from_local = if hidden {
                super::draw::HIDDEN
            } else {
                transform
            };
            bounds.place_tinted(world, instance, placed, view, tint);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn installing_separates_the_dock_and_relocking_removes_the_extra_instances() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        let kit = crate::robots::load::read().unwrap();
        let meshes =
            Meshes::upload(&mut world, &mut crate::robots::kit::shells(&kit).unwrap()).unwrap();
        let build = shooter_sim::robot::LOADOUTS[0].1;
        let model = Model::of(&build, &kit).unwrap();
        let material = world.add_material(&crate::gfx::StandardMaterial::default());
        let mut docks = Dock::spawn(&mut world, &build, &model, meshes.locked, material);
        let dock = &mut docks[0];
        let mut pose = vec![
            PosedPart {
                world_from_local: Mat4::IDENTITY,
                palette: None,
                damaged: false,
                detached: false
            };
            model.parts.len()
        ];
        let camera = Some(super::super::detail::View::new(
            dock.mesh_from_socket.w_axis.truncate(),
            crate::camera::View {
                offset: -Vec3::Z * 1.8,
                forward: Vec3::Z,
                fov: std::f32::consts::FRAC_PI_2,
            },
            800.,
            Some(0),
        ));
        let placement = Placement {
            installing: None,
            view: camera,
            ghost: None,
            tint: Vec3::new(0.5, 0.9, 0.2),
        };
        dock.update(
            &mut world,
            &pose,
            &meshes,
            Placement {
                installing: Some((dock.part, INSTALL_TICKS)),
                ..placement
            },
        );
        for id in dock.instances() {
            assert_eq!(world.rendered_instance(id).appearance.tint, placement.tint);
        }
        let [shoe, ring] = dock.moving.unwrap();
        assert_ne!(
            world.instance(dock.seat).world_from_local,
            world.instance(shoe).world_from_local
        );
        assert_ne!(
            world.instance(dock.seat).world_from_local,
            world.instance(ring).world_from_local
        );
        let locked = world.instance(shoe).world_from_local;
        dock.update(&mut world, &pose, &meshes, placement);
        assert_eq!(dock.instances().count(), 1);
        assert_eq!(world.instance(dock.seat).mesh, meshes.locked);
        assert_eq!(world.instance(dock.seat).world_from_local, locked);
        // A body can be close with the socket on the far side, and vice versa.
        // Move only the socket, keeping the camera and body fixed.
        pose[dock.child].world_from_local = Mat4::from_translation(-Vec3::Z * 0.8);
        dock.update(&mut world, &pose, &meshes, placement);
        assert_eq!(dock.instances().count(), 3);
        pose[dock.child].world_from_local = Mat4::IDENTITY;
        pose[dock.child].detached = true;
        dock.update(&mut world, &pose, &meshes, placement);
        assert_eq!(
            world.instance(dock.seat).world_from_local,
            super::super::draw::HIDDEN
        );
    }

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
