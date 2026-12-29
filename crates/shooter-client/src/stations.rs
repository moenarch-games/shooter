//! The resupply stations as they are drawn (shooter#129): a charger, a fuel pump and an ammunition
//! rack, each at the edge of a pad as wide as the station's reach, with its resource's icon on a
//! lit sign above and on the floor. Modelled and baked by `scripts/station-models.sh`. They have
//! no collision, as the simulation has none there, so a machine stands with its back to a wall or
//! cover where there is one ([`back`]). The arena kit's own housings, which are solid, keep the
//! stations they are placed on.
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

/// The room a machine takes (units), its back toward -Z: half its width, how far behind the pad's
/// middle its front and its back are, and its height.
const HALF_WIDTH: i32 = 78;
const FRONT: i32 = 109;
const BACK: i32 = 196;
const HEIGHT: i32 = 256;
/// How far behind a machine something solid still backs it.
const BACKING: i32 = 80;

/// The node a resource's pieces are named by.
const fn node(resource: Resource) -> &'static str {
    match resource {
        Resource::Energy => "energy",
        Resource::Fuel => "fuel",
        Resource::Ammo => "ammo",
    }
}

/// The stations drawn here: those without one of the kit's housings.
fn open(arena: &Arena) -> impl Iterator<Item = &Station> {
    arena.stations.iter().filter(|station| {
        !arena.placements.iter().any(|placement| {
            placement.at == station.center && placement.module.key().starts_with("arena.station-")
        })
    })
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
        for station in open(arena) {
            let back = metres(back(arena, station));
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

/// Whether a piece of `arena` reaches into the box from `low` to `high`.
fn solid(arena: &Arena, low: Vec3i, high: Vec3i) -> bool {
    arena.pieces.iter().any(|piece| {
        let (center, half) = (piece.center(), piece.half());
        center.x - half.x < high.x
            && center.x + half.x > low.x
            && center.y - half.y < high.y
            && center.y + half.y > low.y
            && center.z - half.z < high.z
            && center.z + half.z > low.z
    })
}

/// The side of its pad `station`'s machine stands on, as a unit step: one with room for it and
/// ground under it, best with something solid behind it, else the one farthest from the arena's
/// middle, where fewer routes pass.
fn back(arena: &Arena, station: &Station) -> Vec3i {
    let c = station.center;
    // The box between two distances out along `side`, `half` wide, between two heights.
    let reaches = |side: Vec3i, [near, far]: [i32; 2], half: i32, [low, high]: [i32; 2]| {
        let across = |a: i32, step: i32, wide: i32| {
            let (p, q) = (a + step * near, a + step * far);
            (p.min(q) - wide * half, p.max(q) + wide * half)
        };
        let (x0, x1) = across(c.x, side.x, side.z.abs());
        let (z0, z1) = across(c.z, side.z, side.x.abs());
        solid(
            arena,
            Vec3i::new(x0, c.y + low, z0),
            Vec3i::new(x1, c.y + high, z1),
        )
    };
    [(0, -1), (1, 0), (0, 1), (-1, 0)]
        .map(|(x, z)| Vec3i::new(x, 0, z))
        .into_iter()
        .max_by_key(|&side| {
            let room = !reaches(side, [FRONT, BACK], HALF_WIDTH, [10, HEIGHT]);
            // Up on a deck, its outer edge has to be over the deck too.
            let ground = c.y == 0 || reaches(side, [BACK - 10, BACK], 1, [-20, -1]);
            let backed = reaches(side, [BACK, BACK + BACKING], 1, [30, 90]);
            (room && ground, room && backed, side.x * c.x + side.z * c.z)
        })
        .expect("four sides")
}

#[cfg(test)]
mod tests {
    use super::*;
    use render_engine::glam::Vec3;
    use shooter_sim::MapId;

    /// Every drawn machine has room where it stands, and on a deck the deck under it.
    #[test]
    fn machines_stand_clear_of_the_arena() {
        let mut backed = 0;
        for map in MapId::ALL {
            let arena = map.arena();
            for station in open(&arena) {
                let side = back(&arena, station);
                let across = Vec3i::new(side.z.abs(), 0, side.x.abs());
                let corner = |out: i32, wide: i32, up: i32| {
                    Vec3i::new(
                        station.center.x + side.x * out + across.x * wide,
                        station.center.y + up,
                        station.center.z + side.z * out + across.z * wide,
                    )
                };
                let (a, b) = (
                    corner(FRONT, -HALF_WIDTH, 10),
                    corner(BACK, HALF_WIDTH, HEIGHT),
                );
                let low = Vec3i::new(a.x.min(b.x), a.y, a.z.min(b.z));
                let high = Vec3i::new(a.x.max(b.x), b.y, a.z.max(b.z));
                assert!(
                    !solid(&arena, low, high),
                    "{map}: {station:?} faces {side:?}"
                );
                let behind = corner(BACK + BACKING, 0, 60);
                backed += usize::from(solid(
                    &arena,
                    Vec3i::new(behind.x.min(low.x), behind.y, behind.z.min(low.z)),
                    Vec3i::new(behind.x.max(high.x), behind.y + 1, behind.z.max(high.z)),
                ));
            }
        }
        assert!(backed > 0, "none stands against a wall");
    }

    /// The machine a robot sees is where [`back`] looked for room, its pad is as wide as the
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
