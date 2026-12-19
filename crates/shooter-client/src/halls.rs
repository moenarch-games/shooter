//! GPU resources for Blender halls. Share each module's geometry across its placements
//! and across visits to Practice. Only the selected hall needs to be uploaded.
use crate::gfx::{Instance, MaterialId, StandardMaterial, World};
use render_engine::glam::Mat4;
use shooter_sim::MapId;
use std::cell::OnceCell;

#[derive(Default)]
pub(crate) struct Halls {
    laboratory: OnceCell<Vec<Instance>>,
    terminal: OnceCell<Vec<Instance>>,
}

struct Assets {
    scene: &'static [u8],
    surface: [&'static [u8]; 3],
}

macro_rules! assets {
    ($name:literal) => {
        Assets {
            scene: include_bytes!(concat!("../assets/halls/", $name, ".glb")),
            surface: [
                include_bytes!(concat!("../assets/halls/", $name, "-color.ktx2")),
                include_bytes!(concat!("../assets/halls/", $name, "-normal.ktx2")),
                include_bytes!(concat!("../assets/halls/", $name, "-orm.ktx2")),
            ],
        }
    };
}

impl Halls {
    pub fn instances(&self, map: MapId, world: &mut World, metal: MaterialId) -> &[Instance] {
        let (cache, data) = match map {
            MapId::Helix => (&self.laboratory, assets!("laboratory")),
            MapId::Terminal => (&self.terminal, assets!("terminal")),
            _ => unreachable!("only hall maps"),
        };
        cache.get_or_init(|| data.upload(world, metal))
    }
}

impl Assets {
    fn upload(&self, world: &mut World, metal: MaterialId) -> Vec<Instance> {
        let [color, normal, orm] = [0, 1, 2].map(|index| {
            let tile = crate::robots::kit::decode_texture(self.surface[index], index == 0, 0)
                .expect("baked hall texture");
            world.add_texture(&tile)
        });
        let finish = world.add_material(&StandardMaterial {
            base_color_texture: Some(color),
            normal_map_texture: Some(normal),
            metallic_roughness_texture: Some(orm),
            metallic: 1.,
            perceptual_roughness: 1.,
            double_sided: true,
            ..StandardMaterial::default()
        });
        let glb = gltf::Gltf::from_slice(self.scene).expect("embedded hall");
        let meshes: Vec<_> = glb
            .meshes()
            .map(|mesh| {
                let mut primitives = mesh.primitives();
                let part = primitives.next().expect("nonempty module");
                assert!(primitives.next().is_none());
                let data =
                    crate::robots::kit::static_mesh(&part, Mat4::IDENTITY, |_| glb.blob.as_deref())
                        .expect("hall positions");
                let material = if part.material().name() == Some("arena-metal") {
                    metal
                } else {
                    finish
                };
                (world.add_mesh(&data), material)
            })
            .collect();
        let mut instances = Vec::new();
        let mut pending: Vec<_> = glb
            .default_scene()
            .expect("assembled scene")
            .nodes()
            .map(|n| (n, Mat4::IDENTITY))
            .collect();
        while let Some((node, parent)) = pending.pop() {
            let world_from_local = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
            if let Some(part) = node.mesh() {
                let (mesh, material) = meshes[part.index()];
                instances.push(Instance {
                    mesh,
                    material,
                    world_from_local,
                    skin: None,
                });
            }
            pending.extend(node.children().map(|child| (child, world_from_local)));
        }
        instances
    }
}

#[test]
fn baked_walkways_match_physics() {
    use render_engine::glam::Vec3;
    use shooter_sim::Piece;
    for (map, data) in [
        (MapId::Helix, assets!("laboratory")),
        (MapId::Terminal, assets!("terminal")),
    ] {
        let scene = gltf::Gltf::from_slice(data.scene).unwrap();
        let arena = map.arena();
        let mut slopes = Vec::new();
        for placement in scene.default_scene().unwrap().nodes() {
            if !placement.name().unwrap().ends_with("-ramp-tall") {
                continue;
            }
            let world = Mat4::from_cols_array_2d(&placement.transform().matrix());
            let module = placement.children().next().unwrap();
            let socket = |name: &str| {
                let child = module
                    .children()
                    .find(|n| n.name().unwrap().ends_with(name))
                    .unwrap();
                world.transform_point3(Vec3::from(child.transform().decomposed().0))
            };
            let foot = socket(".foot");
            let top = socket(".top");
            let mid = (foot + top) * 0.5;
            let ramp = arena
                .pieces
                .iter()
                .find(|p| matches!(p, Piece::Ramp { .. }) && (p.center().x < 0) == (mid.x < 0.))
                .unwrap();
            #[allow(clippy::cast_precision_loss)]
            let metres = |v: shooter_sim::physics::Vec3i| {
                Vec3::new(v.x as f32, v.y as f32, v.z as f32) * 0.01
            };
            assert!(mid.distance(metres(ramp.center())) < 0.01);
            assert!(
                (top - foot)
                    .abs()
                    .distance(metres(ramp.half()) * Vec3::new(0., 2., 2.))
                    < 0.01
            );
            slopes.push(ramp.center().x);
        }
        slopes.sort_unstable();
        assert_eq!(slopes.len(), 2);
        assert!(slopes[0] < 0 && slopes[1] > 0);
        for (index, bytes) in data.surface.iter().enumerate() {
            let tile = crate::robots::kit::decode_texture(bytes, index == 0, 0).unwrap();
            assert_eq!((tile.width, tile.height, tile.levels.len()), (512, 512, 10));
        }
    }
}
