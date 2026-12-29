//! The resupply stations as they are drawn (shooter#129): a charger, a fuel pump and an ammunition
//! rack, each at the edge of a pad as wide as the station's reach, with its resource's icon on a
//! lit sign above and on the floor. Modelled and baked by `scripts/station-models.sh`. The
//! simulation places the machines and makes them solid ([`Station::back`]).
use crate::gfx::{Instance, InstanceId, MaterialId, MeshId, StandardMaterial, World};
use crate::robots::detail::View;
use crate::scene::{glowing, metres, station_tint};
use render_engine::glam::{Mat4, Quat};
use shooter_sim::Arena;
use shooter_sim::physics::Vec3i;
use shooter_sim::resupply::{Resource, Station};

const SCENE: &[u8] = include_bytes!("../assets/stations/stations.glb");
const SURFACE: [&[u8]; 3] = [
    include_bytes!("../assets/stations/color.ktx2"),
    include_bytes!("../assets/stations/normal.ktx2"),
    include_bytes!("../assets/stations/orm.ktx2"),
];

/// The lights' glow (cd/m², like the jump pads' plates).
const NITS: f32 = 3_000.0;

/// The node a resource's pieces are named by.
const fn node(resource: Resource) -> &'static str {
    match resource {
        Resource::Energy => "energy",
        Resource::Fuel => "fuel",
        Resource::Ammo => "ammo",
    }
}

/// The stations with a machine of their own in `arena`, and the side of the pad it stands on. The
/// kit's housings keep the stations they are placed on.
fn open(arena: &Arena) -> impl Iterator<Item = (&Station, Vec3i)> {
    arena
        .stations
        .iter()
        .filter_map(|station| Some((station, station.back(arena)?)))
}

/// Whether `arena` has stations to draw here.
pub(crate) fn any(arena: &Arena) -> bool {
    open(arena).next().is_some()
}

/// The stations' meshes and materials in the GPU's world: per resource its machine, which alone
/// casts a shadow, its pad and its lights, and the machine as seen from afar.
pub(crate) struct StationArt([([(MeshId, MaterialId); 3], MeshId); Resource::ALL.len()]);

/// A machine in the GPU's world, drawn coarser where it is small on the screen.
pub(crate) struct Machine {
    id: InstanceId,
    near: Instance,
    far: MeshId,
    distant: bool,
}

impl Machine {
    /// Takes the body `view` calls for.
    pub fn follow(&mut self, world: &mut World, view: View) {
        let distant = view.small(self.near.world_from_local.w_axis.truncate(), self.distant);
        if distant != self.distant {
            self.distant = distant;
            let mesh = if distant { self.far } else { self.near.mesh };
            world.set_instance(self.id, Instance { mesh, ..self.near });
        }
    }
}

impl StationArt {
    pub fn new(world: &mut World) -> Self {
        let [color, normal, orm] = [0, 1, 2].map(|index| {
            let tile = crate::robots::kit::decode_texture(SURFACE[index], index == 0, 0)
                .expect("baked station texture");
            world.add_texture(&tile)
        });
        let paint = world.add_material(&StandardMaterial {
            base_color_texture: Some(color),
            normal_map_texture: Some(normal),
            metallic_roughness_texture: Some(orm),
            metallic: 1.,
            perceptual_roughness: 1.,
            ..StandardMaterial::default()
        });
        let file = gltf::Gltf::from_slice(SCENE).expect("embedded stations");
        let mesh = |resource, part| {
            let name = format!("{}.{part}", node(resource));
            file.meshes()
                .find(|mesh| mesh.name() == Some(&name))
                .and_then(|mesh| {
                    let primitive = mesh.primitives().next()?;
                    crate::robots::kit::static_mesh(&primitive, Mat4::IDENTITY, |_| {
                        file.blob.as_deref()
                    })
                })
                .unwrap_or_else(|| panic!("no {name} in the stations"))
        };
        Self(Resource::ALL.map(|resource| {
            let light = world.add_material(&glowing(station_tint(resource), NITS));
            (
                [
                    (world.add_mesh(&mesh(resource, "body")), paint),
                    (world.add_shadowless_mesh(&mesh(resource, "pad")), paint),
                    (world.add_shadowless_mesh(&mesh(resource, "glow")), light),
                ],
                world.add_mesh(&mesh(resource, "far")),
            )
        }))
    }

    /// Retains `arena`'s stations in `world`, but for those a kit housing stands on.
    /// Returns their machines, which [`Machine::follow`] the view.
    pub fn draw(
        &self,
        world: &mut World,
        arena: &Arena,
        instances: &mut Vec<InstanceId>,
    ) -> Vec<Machine> {
        let mut machines = Vec::new();
        for (station, back) in open(arena) {
            let back = metres(back);
            let turn = Quat::from_rotation_y((-back.x).atan2(-back.z));
            let world_from_local = Mat4::from_rotation_translation(turn, metres(station.center));
            let (parts, far) = self.0[usize::from(station.resource.tag())];
            let [body, pad, glow] = parts.map(|(mesh, material)| Instance {
                mesh,
                material,
                world_from_local,
                skin: None,
            });
            let id = world.add_instance(body);
            instances.extend([id, world.add_instance(pad), world.add_instance(glow)]);
            machines.push(Machine {
                id,
                near: body,
                far,
                distant: false,
            });
        }
        machines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use render_engine::glam::Vec3;
    use shooter_sim::MapId;
    use shooter_sim::resupply::{BACK, FRONT, HALF_WIDTH, HEIGHT};

    /// The machine a robot sees keeps to the room the simulation gave it, its pad is as wide as the
    /// station's reach, and all three cast one shadow each.
    #[test]
    fn stations_match_their_reach_and_share_batches() {
        let mut arena = MapId::Drydock.arena();
        arena.placements.clear();
        let mut world = World::engine(render_engine::world::World::mirrored());
        let art = StationArt::new(&mut world);
        let mut drawn = Vec::new();
        let mut machines = art.draw(&mut world, &arena, &mut drawn);
        assert_eq!(drawn.len(), arena.stations.len() * 3);
        for parts in drawn.chunks(3) {
            assert_eq!(
                [0, 1, 2].map(|i| world.casts_shadow(parts[i])),
                [true, false, false]
            );
        }
        let batches: std::collections::HashSet<_> = drawn
            .iter()
            .map(|&id| (world.instance(id).mesh, world.instance(id).material))
            .collect();
        assert_eq!(batches.len(), Resource::ALL.len() * 3);

        // Walking up to a machine from across the arena, it takes its full body.
        let machine = &mut machines[0];
        let place = machine.near.world_from_local.w_axis.truncate();
        for (away, mesh) in [(60., machine.far), (4., machine.near.mesh)] {
            let camera = crate::camera::View {
                offset: Vec3::ZERO,
                forward: Vec3::NEG_Z,
                fov: 1.,
            };
            let eye = place + Vec3::Z * away;
            machine.follow(&mut world, View::new(eye, camera, 390., None));
            assert_eq!(world.instance(machine.id).mesh, mesh, "{away} m away");
        }

        let file = gltf::Gltf::from_slice(SCENE).unwrap();
        for mesh in file.meshes() {
            let name = mesh.name().unwrap();
            let primitive = mesh.primitives().next().unwrap();
            let data = crate::robots::kit::static_mesh(&primitive, Mat4::IDENTITY, |_| {
                file.blob.as_deref()
            })
            .unwrap();
            assert_eq!(data.tangents.len(), data.positions.len(), "{name}");
            let low = data.positions.iter().copied().fold(Vec3::MAX, Vec3::min) * 100.;
            let high = data.positions.iter().copied().fold(Vec3::MIN, Vec3::max) * 100.;
            #[allow(clippy::cast_precision_loss)]
            let [wide, front, back, top, reach] = [
                HALF_WIDTH,
                FRONT,
                BACK,
                HEIGHT,
                shooter_sim::resupply::REACH_UNITS,
            ]
            .map(|units| units as f32 + 0.1);
            assert!(high.y < top, "{name}: {high}");
            if name.ends_with(".body") {
                assert!(low.x > -wide && high.x < wide, "{name}: {low} {high}");
                assert!(
                    low.z > -back && high.z < 0.2 - front,
                    "{name}: {low} {high}"
                );
            } else if name.ends_with(".pad") {
                assert!(high.x < reach && high.x > reach - 1., "{name}: {high}");
                assert!(data.colors.len() == data.positions.len(), "{name}");
            }
        }
    }
}
