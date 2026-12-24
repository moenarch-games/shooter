//! GPU resources for Blender halls. Share each module's geometry across its placements
//! and across visits to Practice. Only the selected hall needs to be uploaded.
use crate::gfx::{Instance, MaterialId, StandardMaterial, World};
use crate::scene::METRES_PER_UNIT;
use render_engine::glam::{Mat4, Vec3};
use shooter_sim::MapId;
use shooter_sim::machinery::Machinery;
use std::cell::OnceCell;

#[derive(Default)]
pub(crate) struct Halls {
    laboratory: OnceCell<Vec<Part>>,
    terminal: OnceCell<Vec<Part>>,
    foundry: OnceCell<Vec<Part>>,
    reactor: OnceCell<Vec<Part>>,
}

/// One module's mesh where it is placed, and what moves it.
pub(crate) struct Part {
    pub instance: Instance,
    pub drive: Option<Drive>,
}

/// A part the arena's machinery moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Drive {
    /// The car of this lift.
    Car(usize),
    /// The treads of a belt running at this velocity (metres a second).
    Tread(Vec3),
}

/// How far apart a belt's treads are (metres): shifted this far they look the same.
const TREAD_PITCH: f64 = 0.125;

impl Drive {
    /// Where it stands from its place in the scene, `blend` (0..1) of the way from the tick
    /// before the machinery's clock to the clock: between the ticks the fighters are drawn at.
    #[allow(clippy::cast_possible_truncation)]
    pub fn shift(self, machinery: &Machinery, blend: f32) -> Vec3 {
        let before = machinery.clock.saturating_sub(1);
        match self {
            Self::Car(index) => {
                let lift = &machinery.lifts[index];
                let low = lift.height(before);
                let height = low + (lift.height(machinery.clock) - low) * blend;
                Vec3::Y * height * METRES_PER_UNIT
            }
            Self::Tread(velocity) => {
                let speed = velocity.length();
                let seconds =
                    (f64::from(before) + f64::from(blend)) / f64::from(shooter_sim::TICK_HZ);
                let run = (seconds * f64::from(speed)).rem_euclid(TREAD_PITCH) as f32;
                velocity / speed * run
            }
        }
    }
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
    pub fn parts(&self, map: MapId, world: &mut World, metal: MaterialId) -> &[Part] {
        let (cache, data) = match map {
            MapId::Helix => (&self.laboratory, assets!("laboratory")),
            MapId::Terminal => (&self.terminal, assets!("terminal")),
            MapId::Foundry => (&self.foundry, assets!("foundry")),
            MapId::Reactor => (&self.reactor, assets!("reactor")),
            _ => unreachable!("only hall maps"),
        };
        cache.get_or_init(|| data.upload(world, metal, &map.arena_template().machinery))
    }
}

/// What moves the node `name` placed at `at` (metres). Parked modules have the same nodes.
fn drive(name: &str, at: Vec3, machinery: &Machinery) -> Option<Drive> {
    #[allow(clippy::cast_precision_loss)]
    let here = |x: i32, z: i32| {
        (at.x - x as f32 * METRES_PER_UNIT).abs() < 0.01
            && (at.z - z as f32 * METRES_PER_UNIT).abs() < 0.01
    };
    if name.contains(".car") {
        let index = machinery.lifts.iter().position(|lift| {
            let (center, _) = lift.boxes[0];
            here(center.x, center.z)
        })?;
        return Some(Drive::Car(index));
    }
    if name.contains(".tread") {
        // A tread rests a third of its pitch off its module's middle.
        let belt = machinery.belts.iter().find(|belt| {
            #[allow(clippy::cast_precision_loss)]
            let middle = Vec3::new(belt.center.x as f32, 0., belt.center.z as f32);
            (at * Vec3::new(1., 0., 1.)).distance(middle * METRES_PER_UNIT) < 0.05
        })?;
        #[allow(clippy::cast_precision_loss)]
        let velocity = Vec3::new(belt.speed[0] as f32, 0., belt.speed[1] as f32) * METRES_PER_UNIT;
        return (velocity != Vec3::ZERO).then_some(Drive::Tread(velocity));
    }
    None
}

impl Assets {
    fn upload(&self, world: &mut World, metal: MaterialId, machinery: &Machinery) -> Vec<Part> {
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
        let mut parts = Vec::new();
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
                parts.push(Part {
                    instance: Instance {
                        mesh,
                        material,
                        world_from_local,
                        skin: None,
                    },
                    drive: drive(
                        node.name().unwrap_or_default(),
                        world_from_local.w_axis.truncate(),
                        machinery,
                    ),
                });
            }
            pending.extend(node.children().map(|child| (child, world_from_local)));
        }
        parts
    }
}

#[test]
fn baked_walkways_match_physics() {
    use shooter_sim::Piece;
    for (map, data) in [
        (MapId::Helix, assets!("laboratory")),
        (MapId::Terminal, assets!("terminal")),
        (MapId::Foundry, assets!("foundry")),
        (MapId::Reactor, assets!("reactor")),
    ] {
        let scene = gltf::Gltf::from_slice(data.scene).unwrap();
        let arena = map.arena();
        let mut slopes = std::collections::BTreeSet::new();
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
            #[allow(clippy::cast_precision_loss)]
            let metres = |v: shooter_sim::physics::Vec3i| {
                Vec3::new(v.x as f32, v.y as f32, v.z as f32) * 0.01
            };
            let (index, half, rises) = (arena.pieces.iter().enumerate())
                .find_map(|(index, piece)| match *piece {
                    Piece::Ramp {
                        center,
                        half,
                        rises,
                    } if mid.distance(metres(center)) < 0.01 => Some((index, half, rises)),
                    _ => None,
                })
                .expect("a slope where the ramp is drawn");
            // It climbs the way the drawn ramp does, over the same run.
            #[allow(clippy::cast_precision_loss)]
            let [x, z] = rises.direction().map(|v| v as f32);
            let climb = metres(half) * Vec3::new(2. * x, 2., 2. * z);
            assert!((top - foot).distance(climb) < 0.01, "{map}: {foot} {top}");
            slopes.insert(index);
        }
        assert_eq!(slopes.len(), 2);
        for (index, bytes) in data.surface.iter().enumerate() {
            let tile = crate::robots::kit::decode_texture(bytes, index == 0, 0).unwrap();
            assert_eq!((tile.width, tile.height, tile.levels.len()), (512, 512, 10));
        }
    }
}

/// The Foundry's moving parts are the simulation's: one car a lift, standing where its collision
/// stands at every tick, and one row of treads a belt, running its way at its speed. The parked
/// freight cars of the other halls stay still.
#[test]
fn moving_parts_follow_the_simulation() {
    let driven = |map: MapId, data: &Assets| {
        let machinery = map.arena_template().machinery.clone();
        let glb = gltf::Gltf::from_slice(data.scene).unwrap();
        let mut found = Vec::new();
        let mut cars = 0;
        let mut pending: Vec<_> = (glb.default_scene().unwrap().nodes())
            .map(|node| (node, Mat4::IDENTITY))
            .collect();
        while let Some((node, parent)) = pending.pop() {
            let at = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
            if node.mesh().is_some() {
                let name = node.name().unwrap();
                cars += usize::from(name.contains(".car"));
                found.extend(drive(name, at.w_axis.truncate(), &machinery));
            }
            pending.extend(node.children().map(|child| (child, at)));
        }
        (machinery, found, cars)
    };
    for (map, data) in [
        (MapId::Helix, assets!("laboratory")),
        (MapId::Terminal, assets!("terminal")),
    ] {
        let (_, found, cars) = driven(map, &data);
        assert!(found.is_empty() && cars == 1, "{map}: {found:?}");
    }
    let (mut machinery, found, _) = driven(MapId::Foundry, &assets!("foundry"));
    for index in 0..machinery.lifts.len() {
        assert_eq!(
            found.iter().filter(|d| **d == Drive::Car(index)).count(),
            1,
            "lift {index}"
        );
    }
    let treads = found.iter().filter(|d| matches!(d, Drive::Tread(_)));
    assert_eq!(treads.count(), machinery.belts.len());
    let lowest: Vec<_> = machinery.lifts.iter().map(|l| l.boxes[0].0.y).collect();
    for clock in 0..machinery.lifts[0].round() {
        machinery.clock = clock;
        let mut decks = machinery.bodies();
        for (index, lift) in machinery.lifts.iter().enumerate() {
            let deck = decks.next().unwrap();
            decks.nth(lift.boxes.len() - 2);
            #[allow(clippy::cast_precision_loss)]
            let stands = (deck.exact_position()[1] - lowest[index] as f32) * METRES_PER_UNIT;
            let drawn = Drive::Car(index).shift(&machinery, 1.0).y;
            assert!((drawn - stands).abs() < 1e-4, "lift {index} at {clock}");
        }
        drop(decks);
        let tread = Drive::Tread(Vec3::Z * 3.0);
        let (from, to) = (tread.shift(&machinery, 0.0), tread.shift(&machinery, 1.0));
        let run = (to.z - from.z).rem_euclid(0.125);
        assert!(clock == 0 || (run - 0.05).abs() < 1e-4, "{clock}: {run}");
    }
}
