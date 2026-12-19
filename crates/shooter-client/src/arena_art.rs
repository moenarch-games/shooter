//! The kit-built arenas drawn from asset-tooling's arena kit (release `shooter-arena`, pinned in
//! `assets/arena-kit.pin.json`): every module's intact and broken mesh and the kit's one
//! material uploaded once ([`ArenaArt::new`]), then an arena's placements
//! (`shooter_sim::Arena::placements`, from which the simulation derives its collision) drawn as
//! instances of them where the simulation puts them, and its floor laid with the kit's 2 m floor
//! plates ([`ArenaArt::draw`]); each destruction candidate in the look the match's snapshot gives
//! it, intact or the kit's broken variant ([`ArenaArt::show`]: the snapshot is the only word on it,
//! shooter#60), and the kit's signs and banners hung on the perimeter ([`dressing`]). The greybox
//! maps have no placements and keep their boxes
//! (`crate::scene`).

use crate::gfx::{Instance, InstanceId, MaterialId, MeshId, TextureId, World};
use crate::robots::draw::material;
use crate::robots::kit::KitData;
use crate::scene::METRES_PER_UNIT;
use render_engine::glam::{Mat4, Quat, Vec3};
use shooter_sim::Arena;
use shooter_sim::arena_kit::{Module, Placement, Turn, Variant};
use shooter_sim::scenery::PlaceableState;
use std::collections::HashMap;

/// The floor plates' size (metres): the kit's 2 m grid.
const FLOOR_TILE: f32 = 2.0;

/// The arena kit in the GPU's world.
pub struct ArenaArt {
    halls: crate::halls::Halls,
    /// Each module's mesh and material, by module and look.
    yard: crate::yard::Yard,
    meshes: HashMap<(Module, Variant), (MeshId, MaterialId)>,
}

/// Where `placement`'s module is drawn: its origin (metres) and its yaw about +Y, a quarter
/// turn taking +Z to +X as in the kit and the simulation.
#[must_use]
pub fn transform(placement: &Placement) -> Mat4 {
    #[allow(clippy::cast_precision_loss)]
    let at = Vec3::new(
        placement.at.x as f32,
        placement.at.y as f32,
        placement.at.z as f32,
    ) * METRES_PER_UNIT;
    let yaw = f32::from(placement.turn.degrees()).to_radians();
    Mat4::from_rotation_translation(Quat::from_rotation_y(yaw), at)
}

impl ArenaArt {
    pub(crate) fn hall(&self, world: &mut World, map: shooter_sim::MapId) -> Placed {
        let metal = self.meshes[&(Module::Wall, Variant::Intact)].1;
        let plates = self
            .halls
            .instances(map, world, metal)
            .iter()
            .map(|&part| world.add_instance(part))
            .collect();
        Placed {
            plates,
            dressing: Vec::new(),
            authored: Vec::new(),
        }
    }
    /// Uploads the decoded arena kit into `world`.
    ///
    /// # Errors
    ///
    /// If a module of the simulation's table (or its broken look) is not in the kit.
    pub fn new(world: &mut World, mut kit: KitData) -> Result<Self, String> {
        crate::finish::weather(&mut kit)?;
        let textures: Vec<TextureId> = kit
            .textures
            .drain(..)
            .map(|texture| world.add_texture(&texture))
            .collect();
        let materials: Vec<MaterialId> = kit
            .materials
            .iter()
            .map(|kit| world.add_material(&material(kit, &textures)))
            .collect();
        let mut meshes = HashMap::new();
        for module in Module::ALL {
            let looks = std::iter::once(Variant::Intact)
                .chain(module.broken_proxies().map(|_| Variant::Broken));
            for variant in looks {
                let index = kit.entry(module.key(), variant.bundle()).ok_or_else(|| {
                    format!("arena kit: no {} {}", module.key(), variant.bundle())
                })?;
                let entry = &mut kit.entries[index];
                let mesh = world.add_mesh(&std::mem::take(&mut entry.mesh));
                meshes.insert((module, variant), (mesh, materials[entry.material]));
            }
        }
        Ok(Self {
            halls: crate::halls::Halls::default(),
            meshes,
            yard: crate::yard::Yard::new(world),
        })
    }

    /// The mesh and material `placement` is drawn with.
    fn look(&self, placement: &Placement) -> (MeshId, MaterialId) {
        self.meshes
            .get(&(placement.module, placement.variant))
            .or_else(|| self.meshes.get(&(placement.module, Variant::Intact)))
            .copied()
            .expect("every module is uploaded")
    }

    /// Retains `arena`'s floor plates and placed modules in `world`: they are drawn every frame.
    /// Returns the placed modules, whose looks [`ArenaArt::show`] follows.
    pub fn draw(&self, world: &mut World, arena: &Arena) -> Placed {
        let (plate, plate_material) = self.meshes[&(Module::Floor, Variant::Intact)];
        #[allow(clippy::cast_precision_loss)]
        let half = arena.half_size as f32 * METRES_PER_UNIT;
        #[allow(clippy::cast_possible_truncation)]
        let authored_floor = arena.placements.iter().any(|p| p.module == Module::Floor);
        let tiles = if authored_floor {
            0
        } else {
            (2.0 * half / FLOOR_TILE).round() as i32
        };
        let mut plates = Vec::new();
        for row in 0..tiles {
            for column in 0..tiles {
                #[allow(clippy::cast_precision_loss)]
                let center = Vec3::new(
                    -half + (column as f32 + 0.5) * FLOOR_TILE,
                    0.0,
                    -half + (row as f32 + 0.5) * FLOOR_TILE,
                );
                plates.push(world.add_instance(Instance {
                    mesh: plate,
                    material: plate_material,
                    world_from_local: Mat4::from_translation(center),
                    skin: None,
                }));
            }
        }
        let placements = arena
            .placements
            .iter()
            .map(|placement| {
                let (mesh, material) = self.look(placement);
                let id = world.add_instance(Instance {
                    mesh,
                    material,
                    world_from_local: transform(placement),
                    skin: None,
                });
                (id, *placement)
            })
            .collect();
        // Generated halls already place signs on their own rectangular walls.
        let mut dressing: Vec<_> = if authored_floor {
            Vec::new()
        } else {
            dressing(arena.half_size)
        }
        .iter()
        .map(|placement| {
            let (mesh, material) = self.look(placement);
            world.add_instance(Instance {
                mesh,
                material,
                world_from_local: transform(placement),
                skin: None,
            })
        })
        .collect();
        if authored_floor {
            let half = arena
                .placements
                .iter()
                .filter(|p| p.module == Module::Floor)
                .fold(Vec3::ZERO, |m, p| {
                    m.max(crate::scene::metres(p.at).abs() + Vec3::ONE)
                });
            dressing.extend(self.yard.draw(world, half));
        }
        Placed {
            plates,
            dressing,
            authored: placements,
        }
    }

    /// Brings the placed modules' looks to the match's word (a snapshot's
    /// `shooter_sim::Snapshot::scenery`): each placeable broken there drawn as the kit's broken
    /// variant, every other one as its map authored it. Only the changed ones are touched.
    pub fn show(&self, world: &mut World, placed: &Placed, scenery: &[PlaceableState]) {
        for (index, (id, authored)) in placed.authored.iter().enumerate() {
            // Only the map's destruction candidates ever change.
            if !authored.destructible {
                continue;
            }
            let broken = scenery
                .iter()
                .any(|placeable| usize::from(placeable.id) == index && placeable.health == 0);
            let placement = if broken { authored.broken() } else { *authored };
            let (mesh, material) = self.look(&placement);
            world.set_instance(
                *id,
                Instance {
                    mesh,
                    material,
                    world_from_local: transform(&placement),
                    skin: None,
                },
            );
        }
    }
}

/// A kit-built arena's modules in the GPU's world ([`ArenaArt::draw`]): each placement's
/// instance and the placement as its map authored it, in placement order (a placeable's stable
/// ID is its index).
pub struct Placed {
    /// The floor plates' instances.
    plates: Vec<InstanceId>,
    /// The signs' and banners' instances ([`dressing`]).
    dressing: Vec<InstanceId>,
    authored: Vec<(InstanceId, Placement)>,
}

impl Placed {
    /// Every instance the arena's modules, floor plates and dressing have in the world.
    pub fn instances(&self) -> impl Iterator<Item = InstanceId> + '_ {
        self.plates
            .iter()
            .chain(&self.dressing)
            .copied()
            .chain(self.authored.iter().map(|(id, _)| *id))
    }
}

/// The set dressing of a kit-built arena whose floor spans `±half_size` (centimetres) inside its
/// 10 m perimeter: the kit's signs and banners, which have no collision, hung on the perimeter's
/// inner faces. The simulation never sees them. On each side, a sector sign (A on the north and
/// south walls, D on the east and west) at its middle, the works' name boards either side of it on
/// the north and south walls, and banners every 12 m on the upper course. Each is centred between
/// two wall posts (the perimeter's 2 m modules are centred on odd metres).
#[must_use]
pub fn dressing(half_size: i32) -> Vec<Placement> {
    /// Where a sign's (2 cm) or a banner's (3 cm) centre stands off the wall face.
    const SIGN: i32 = 2;
    const BANNER: i32 = 3;
    let between_posts = |along: i32| along.div_euclid(200) * 200 + 100;
    // A placement on a side's inner face, facing into the arena: `side` 0 north (-Z), 1 south,
    // 2 west (-X), 3 east.
    let on = |module: Module, side: u8, along: i32, up: i32, off: i32| {
        let (at, turn) = match side {
            0 => ([along, up, -half_size + off], Turn::None),
            1 => ([along, up, half_size - off], Turn::Half),
            2 => ([-half_size + off, up, along], Turn::Quarter),
            _ => ([half_size - off, up, along], Turn::ThreeQuarter),
        };
        Placement::new(module, at, turn)
    };
    let mut out = Vec::new();
    for side in 0..4 {
        let sector = if side < 2 {
            Module::SignSectorA
        } else {
            Module::SignSectorD
        };
        out.push(on(sector, side, between_posts(0), 240, SIGN));
        if side < 2 {
            for along in [-half_size / 2, half_size / 2] {
                out.push(on(Module::SignLogo, side, between_posts(along), 280, SIGN));
            }
        }
        let mut along = -half_size + 600;
        while along <= half_size - 600 {
            out.push(on(Module::Banner, side, between_posts(along), 620, BANNER));
            along += 1_200;
        }
    }
    out
}
