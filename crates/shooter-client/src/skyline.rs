//! What stands outside the open yards (Split and Cargo): works and towers behind the wall, the far
//! city round them and the ground they stand on (`kits/skyline.md`). Nobody ever gets there. What
//! counts is the outline and the light, so the pieces are few, have no back and share one material.
use crate::gfx::{Instance, InstanceId, MaterialId, MeshId, StandardMaterial, World};
use render_engine::glam::{Mat4, Quat, Vec3, vec3};
use shooter_sim::MapId;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};

const SCENE: &[u8] = include_bytes!("../../../assets/kits/skyline/skyline.glb");
const SURFACE: [&[u8]; 3] = [
    include_bytes!("../../../assets/kits/skyline/color.ktx2"),
    include_bytes!("../../../assets/kits/skyline/normal.ktx2"),
    include_bytes!("../../../assets/kits/skyline/orm.ktx2"),
];

/// Behind a short wall: the piece, how far along the wall and behind it its middle stands
/// (metres), and its size.
const ENDS: [(&str, f32, f32, f32); 6] = [
    ("crane", -11.0, 11.0, 0.85),
    ("works", 20.0, 24.0, 1.0),
    ("tower", -24.0, 30.0, 1.0),
    ("spire", 3.0, 58.0, 1.0),
    ("tower", 38.0, 52.0, 1.3),
    ("reactor", -52.0, 50.0, 1.2),
];
/// Behind a long wall.
const SIDES: [(&str, f32, f32, f32); 6] = [
    ("works", -14.0, 20.0, 1.0),
    ("reactor", 27.0, 27.0, 1.0),
    ("tower", 4.0, 38.0, 1.15),
    ("spire", -37.0, 46.0, 0.85),
    ("tower", -12.0, 62.0, 1.45),
    ("spire", 44.0, 66.0, 1.1),
];
/// How far away the city is, and how many of its pieces close the circle.
const CITY: (f32, u8) = (165.0, 8);
/// The ground's tiles: how long one is, and how many lie in a row.
const GROUND: (f32, i8) = (60.0, 9);
/// How far the ground lies under the yard's own floor.
const GROUND_DEPTH: f32 = 0.09;

/// What shines: lit windows, and the lamps that warn of masts.
const ICE: Vec3 = vec3(0.55, 1.5, 1.9);
const AMBER: Vec3 = vec3(2.2, 1.15, 0.42);
const WARNING: Vec3 = vec3(3.2, 0.34, 0.12);

pub(super) struct Skyline {
    /// The painted meshes, and the `.glow` and `.beacon` of those that have them.
    meshes: HashMap<String, MeshId>,
    paint: MaterialId,
    light: MaterialId,
}

impl Skyline {
    pub(super) fn new(world: &mut World) -> Self {
        let (shadows, scene): (Vec<_>, Vec<_>) = crate::embedded::meshes(SCENE)
            .into_iter()
            .partition(|(name, _)| name.ends_with(".shadow"));
        let shadows: HashMap<_, _> = shadows.into_iter().collect();
        let meshes = scene
            .into_iter()
            .map(|(name, mesh)| {
                let id = match shadows.get(&format!("{name}.shadow")) {
                    Some(shadow) => world.add_mesh_with_shadow_of(&mesh, shadow),
                    None => world.add_shadowless_mesh(&mesh),
                };
                (name, id)
            })
            .collect();
        Self {
            meshes,
            paint: crate::embedded::paint(world, SURFACE),
            light: world.add_material(&StandardMaterial {
                unlit: true,
                ..StandardMaterial::color(Vec3::ONE)
            }),
        }
    }

    /// Stands `piece` at `at` with its windows lit in `glow`.
    fn stand(
        &self,
        world: &mut World,
        ids: &mut Vec<InstanceId>,
        piece: &str,
        at: Mat4,
        glow: Vec3,
    ) {
        for (part, material, tint) in [
            ("", self.paint, Vec3::ONE),
            (".glow", self.light, glow),
            (".beacon", self.light, WARNING),
        ] {
            let Some(&mesh) = self.meshes.get(&format!("{piece}{part}")) else {
                continue;
            };
            let instance = Instance {
                mesh,
                material,
                world_from_local: at,
                skin: None,
            };
            let id = world.add_instance(instance);
            world.set_instance_visible(id, instance, true, tint);
            ids.push(id);
        }
    }

    /// Everything round a yard that reaches `half` metres from its middle to its walls.
    pub(super) fn draw(
        &self,
        world: &mut World,
        half: Vec3,
        map: Option<MapId>,
    ) -> Vec<InstanceId> {
        // The blue yard has cold light in its windows, the one in the evening sun warm light.
        let glow = if map == Some(MapId::Cargo) {
            AMBER
        } else {
            ICE
        };
        let mut ids = Vec::new();
        let (tile, row) = GROUND;
        for x in -(row / 2)..=row / 2 {
            for z in -(row / 2)..=row / 2 {
                let at = vec3(f32::from(x) * tile, -GROUND_DEPTH, f32::from(z) * tile);
                self.stand(world, &mut ids, "ground", Mat4::from_translation(at), glow);
            }
        }
        for side in 0..4_u8 {
            let yaw = Quat::from_rotation_y(f32::from(side) * FRAC_PI_2);
            let (edge, pieces) = if side % 2 == 0 {
                (half.z, ENDS)
            } else {
                (half.x, SIDES)
            };
            // The far half of the yard sees the same skyline the other way round.
            let sign = if side < 2 { 1.0 } else { -1.0 };
            for (piece, along, behind, size) in pieces {
                let at = yaw * vec3(along * sign, -GROUND_DEPTH, edge + behind);
                let at = Mat4::from_scale_rotation_translation(Vec3::splat(size), yaw, at);
                self.stand(world, &mut ids, piece, at, glow);
            }
            if side % 2 == 0 {
                for x in [-3.0, 3.0] {
                    let at = Mat4::from_rotation_translation(yaw, yaw * vec3(x, 0.0, 12.0));
                    self.stand(world, &mut ids, "lane", at, glow);
                }
            }
        }
        let (away, count) = CITY;
        for index in 0..count {
            let yaw = Quat::from_rotation_y(f32::from(index) * TAU / f32::from(count));
            let size = if index % 2 == 0 { 1.0 } else { 1.2 };
            let at = yaw * vec3(0.0, -GROUND_DEPTH, away * size);
            let at = Mat4::from_scale_rotation_translation(Vec3::splat(size), yaw, at);
            self.stand(world, &mut ids, "city", at, glow);
        }
        ids
    }
}

#[test]
fn the_skyline_has_every_piece_and_stays_behind_the_walls() {
    let meshes: HashMap<_, _> = crate::embedded::meshes(SCENE).into_iter().collect();
    for (piece, _, behind, size) in ENDS.into_iter().chain(SIDES) {
        for part in ["", ".glow", ".beacon", ".shadow"] {
            let mesh = &meshes[&format!("{piece}{part}")];
            let reach = mesh.positions.iter().map(|p| -p.z).fold(0.0, f32::max) * size;
            assert!(
                reach + 1.0 < behind,
                "{piece}{part} reaches {reach} m toward a wall {behind} m away"
            );
        }
    }
    for piece in ["city", "ground", "lane"] {
        assert!(meshes.contains_key(piece), "{piece}");
    }
}
