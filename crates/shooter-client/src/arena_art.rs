//! The kit-built arenas drawn from the arena kit (`kits/arena.ts`, committed in
//! `assets/kits/arena`): every module's intact and broken mesh and the kit's one
//! material uploaded once ([`ArenaArt::new`]), then an arena's placements
//! (`shooter_sim::Arena::placements`, from which the simulation derives its collision) drawn as
//! instances of them where the simulation puts them, and its floor laid with the kit's 2 m floor
//! plates ([`ArenaArt::draw`]); each destruction candidate in the look the match's snapshot gives
//! it, intact or the kit's broken variant ([`ArenaArt::show`]: the snapshot is the only word on it,
//! shooter#60), and the kit's signs and banners hung on the perimeter ([`dressing`]). The greybox
//! maps have no placements: each of their pieces is filled with the module nearest to it
//! ([`ArenaArt::dress`]).

use crate::gfx::{Instance, InstanceId, MaterialId, MeshId, World};
use crate::robots::detail::{Bounds, View};
use crate::robots::draw::material;
use crate::robots::kit::KitData;
use crate::scene::METRES_PER_UNIT;
use render_engine::glam::{Mat4, Quat, Vec3, Vec4};
use render_engine::mesh::MeshData;
use shooter_sim::arena_kit::{Module, Placement, Turn, Variant};
use shooter_sim::physics::RampRise;
use shooter_sim::scenery::PlaceableState;
use shooter_sim::{Arena, MapId, Piece};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};

mod cells;

/// The floor plates' size (metres): the kit's 2 m grid.
const FLOOR_TILE: f32 = 2.0;

/// The modules that are boxes to the sun: their collision boxes cast their shadow, a dozen
/// triangles for a wall's 670, and every sun cascade draws every one of them again. With each
/// how deep in its box the drawn surface lies (metres, from its low and high sides). A box that
/// stood out would shade the module's own face, and one drawn in at a joint would let light
/// through between two walls, so these are the kit's own measures: the test below takes them.
const BOXES: [(Module, [Vec3; 2]); 13] = {
    const FACES: Vec3 = Vec3::new(0.0, 0.0, 0.04);
    const POST: Vec3 = Vec3::new(0.02, 0.0, 0.02);
    const EDGE: Vec3 = Vec3::new(0.03, 0.0, 0.03);
    // A deck's box reaches below its underside.
    const DECK: [Vec3; 2] = [Vec3::new(0.03, 0.15, 0.03), EDGE];
    [
        (Module::Floor, [Vec3::ZERO; 2]),
        (Module::Wall, [FACES; 2]),
        (Module::WallHalf, [FACES; 2]),
        (Module::WallTall, [FACES; 2]),
        (Module::WallTallUpper, [FACES; 2]),
        (Module::WallCorner, [POST; 2]),
        (Module::WallCornerTall, [POST; 2]),
        (Module::WallCornerTallUpper, [POST; 2]),
        (Module::Doorway, [FACES; 2]),
        (Module::Crate, [Vec3::splat(0.02); 2]),
        (Module::Platform, DECK),
        (Module::PlatformHalf, DECK),
        (Module::HullDeck, [Vec3::ZERO; 2]),
    ]
};

/// What `module` casts its sun shadow with, if its boxes do.
fn shadow_boxes(module: Module) -> Option<MeshData> {
    let (_, [low, high]) = BOXES.into_iter().find(|(boxed, _)| *boxed == module)?;
    let mut mesh = MeshData::default();
    for proxy in module.proxies() {
        #[allow(clippy::cast_precision_loss)]
        let metres = |v: [i32; 3]| Vec3::from(v.map(|x| x as f32)) * METRES_PER_UNIT;
        let (center, half) = (metres(proxy.center), metres(proxy.half));
        let (from, to) = (center - half + low, center + half - high);
        for axis in 0..3 {
            for (side, at) in [(-1.0, from), (1.0, to)] {
                let mut normal = Vec3::ZERO;
                normal[axis] = side;
                let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                let corner = |a: Vec3, b: Vec3| {
                    let mut corner = at;
                    corner[u] = a[u];
                    corner[v] = b[v];
                    corner
                };
                crate::scene::quad(
                    &mut mesh,
                    [
                        corner(from, from),
                        corner(to, from),
                        corner(to, to),
                        corner(from, to),
                    ],
                    normal,
                    Vec4::ONE,
                );
            }
        }
    }
    Some(mesh)
}

/// The arena kit in the GPU's world.
pub struct ArenaArt {
    halls: crate::halls::Halls,
    /// Uploaded for the first arena with stations of its own, and shared by the rest.
    stations: std::cell::OnceCell<crate::stations::StationArt>,
    /// Uploaded for the first open yard.
    skyline: std::cell::OnceCell<crate::skyline::Skyline>,
    /// Each module's mesh and material, by module and look.
    meshes: HashMap<(Module, Variant), (MeshId, MaterialId)>,
    /// How large each of those meshes is.
    bounds: HashMap<MeshId, Bounds>,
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
    pub(crate) fn hall(&self, world: &mut World, map: MapId, arena: &Arena) -> Placed {
        let metal = self.meshes[&(Module::Wall, Variant::Intact)].1;
        let mut plates = Vec::new();
        let mut driven = Vec::new();
        for part in self.halls.parts(map, world, metal) {
            let id = world.add_instance(part.instance);
            plates.push(id);
            driven.extend(part.drive.map(|drive| (id, part.instance, drive)));
        }
        let authored = self.place(world, arena);
        self.placed(world, plates, driven, Vec::new(), authored)
    }

    /// Retains `arena`'s resupply stations in `world` ([`crate::stations`]).
    pub(crate) fn stations(
        &self,
        world: &mut World,
        arena: &Arena,
        instances: &mut Vec<InstanceId>,
    ) -> Vec<crate::stations::Machine> {
        if !crate::stations::any(arena) {
            return Vec::new();
        }
        self.stations
            .get_or_init(|| crate::stations::StationArt::new(world))
            .draw(world, arena, instances)
    }

    /// Brings the arena's lifts and belts to where `machinery` has them, `blend` (0..1) of the
    /// way through its last tick.
    pub fn run(
        world: &mut World,
        placed: &Placed,
        machinery: &shooter_sim::machinery::Machinery,
        blend: f32,
    ) {
        for &(id, instance, drive) in &placed.driven {
            let shift = Mat4::from_translation(drive.shift(machinery, blend));
            world.set_instance(
                id,
                Instance {
                    world_from_local: shift * instance.world_from_local,
                    ..instance
                },
            );
        }
    }

    /// Uploads the decoded arena kit into `world`.
    ///
    /// # Errors
    ///
    /// If a module of the simulation's table (or its broken look) is not in the kit.
    pub fn new(world: &mut World, mut kit: KitData) -> Result<Self, String> {
        crate::finish::weather(&mut kit)?;
        let textures = world.upload_textures(kit.textures.drain(..))?;
        let materials: Vec<MaterialId> = kit
            .materials
            .iter()
            .map(|kit| world.add_material(&material(kit, &textures)))
            .collect();
        let mut meshes = HashMap::new();
        let mut bounds = HashMap::new();
        for module in Module::ALL {
            let looks = std::iter::once(Variant::Intact)
                .chain(module.broken_proxies().map(|_| Variant::Broken));
            for variant in looks {
                let index = kit.entry(module.key(), variant.bundle()).ok_or_else(|| {
                    format!("arena kit: no {} {}", module.key(), variant.bundle())
                })?;
                let entry = &mut kit.entries[index];
                let mesh = std::mem::take(&mut entry.mesh);
                let size = Bounds::new(&mesh);
                let boxes = shadow_boxes(module).filter(|_| variant == Variant::Intact);
                let mesh = match boxes {
                    Some(boxes) => world.add_mesh_with_shadow_of(&mesh, &boxes),
                    None => world.add_mesh(&mesh),
                };
                bounds.insert(mesh, size);
                meshes.insert((module, variant), (mesh, materials[entry.material]));
            }
        }
        Ok(Self {
            halls: crate::halls::Halls::default(),
            stations: std::cell::OnceCell::new(),
            skyline: std::cell::OnceCell::new(),
            meshes,
            bounds,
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

    fn place(&self, world: &mut World, arena: &Arena) -> Vec<(InstanceId, Placement)> {
        arena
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
            .collect()
    }

    /// What stands in `world`, the modules among it in [`cells`] but for those a match can break
    /// (few, and [`Self::show`] sets them every tick). A hall's own parts and the skyline
    /// are no modules and always drawn.
    fn placed(
        &self,
        world: &World,
        plates: Vec<InstanceId>,
        driven: Vec<(InstanceId, Instance, crate::halls::Drive)>,
        dressing: Vec<InstanceId>,
        authored: Vec<(InstanceId, Placement)>,
    ) -> Placed {
        let fixed = authored
            .iter()
            .filter(|(_, placement)| !placement.destructible)
            .map(|(id, _)| id);
        let modules = plates.iter().chain(&dressing).chain(fixed);
        let cells = cells::Cells::new(modules.filter_map(|&id| {
            let instance = world.instance(id);
            let bounds = self.bounds.get(&instance.mesh)?;
            Some((id, bounds.limits(instance.world_from_local)))
        }));
        Placed {
            plates,
            driven,
            dressing,
            authored,
            cells,
        }
    }

    fn stand(&self, world: &mut World, module: Module, at: Mat4) -> InstanceId {
        let (mesh, material) = self.meshes[&(module, Variant::Intact)];
        world.add_instance(Instance {
            mesh,
            material,
            world_from_local: at,
            skin: None,
        })
    }

    /// A square floor of the kit's plates, `half_size` units to each side of the middle.
    fn floor(&self, world: &mut World, half_size: i32) -> Vec<InstanceId> {
        #[allow(clippy::cast_precision_loss)]
        let half = half_size as f32 * METRES_PER_UNIT;
        #[allow(clippy::cast_possible_truncation)]
        let tiles = (2.0 * half / FLOOR_TILE).round() as i32;
        let mut plates = Vec::new();
        for row in 0..tiles {
            for column in 0..tiles {
                #[allow(clippy::cast_precision_loss)]
                let center = Vec3::new(
                    -half + (column as f32 + 0.5) * FLOOR_TILE,
                    0.0,
                    -half + (row as f32 + 0.5) * FLOOR_TILE,
                );
                plates.push(self.stand(world, Module::Floor, Mat4::from_translation(center)));
            }
        }
        plates
    }

    /// Retains a map that is only pieces (the greybox ones) in `world` in the kit's modules, each
    /// piece filled by the module nearest to its shape ([`fitted`]). The pieces stay what counts.
    pub fn dress(&self, world: &mut World, arena: &Arena) -> Placed {
        let plates = self.floor(world, arena.half_size);
        let mut dressing: Vec<_> = arena
            .pieces
            .iter()
            .flat_map(|piece| fitted(*piece))
            .map(|(module, at)| self.stand(world, module, at))
            .collect();
        for pad in &arena.pads {
            let at = Mat4::from_translation(crate::scene::metres(pad.center));
            dressing.push(self.stand(world, Module::JumpPad, at));
        }
        self.placed(world, plates, Vec::new(), dressing, Vec::new())
    }

    /// Retains `arena`'s floor plates and placed modules in `world`: they are drawn every frame.
    /// Round an open yard stands the skyline, lit for `map`.
    /// Returns the placed modules, whose looks [`ArenaArt::show`] follows.
    pub fn draw(&self, world: &mut World, arena: &Arena, map: Option<MapId>) -> Placed {
        let authored_floor = arena.placements.iter().any(|p| p.module == Module::Floor);
        let plates = if authored_floor {
            Vec::new()
        } else {
            self.floor(world, arena.half_size)
        };
        let placements = self.place(world, arena);
        // Generated halls already place signs on their own rectangular walls.
        let mut dressing: Vec<_> = if authored_floor {
            Vec::new()
        } else {
            dressing(arena.half_size)
        }
        .iter()
        .map(|placement| self.stand(world, placement.module, transform(placement)))
        .collect();
        if authored_floor {
            let half = arena
                .placements
                .iter()
                .filter(|p| p.module == Module::Floor)
                .fold(Vec3::ZERO, |m, p| {
                    m.max(crate::scene::metres(p.at).abs() + Vec3::ONE)
                });
            let skyline = self
                .skyline
                .get_or_init(|| crate::skyline::Skyline::new(world));
            dressing.extend(skyline.draw(world, half, map));
        }
        self.placed(world, plates, Vec::new(), dressing, placements)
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

/// The kit's modules that fill `piece`, stretched to it: a wall takes wall panels of its height, a
/// deck walkway plates, a ramp the ramp, a container the container, and any other block a stack of
/// platform blocks.
fn fitted(piece: Piece) -> Vec<(Module, Mat4)> {
    let (center, half) = (
        crate::scene::metres(piece.center()),
        crate::scene::metres(piece.half()),
    );
    let foot = center - Vec3::Y * half.y;
    let size = half * 2.0;
    // Everything along the longer side is laid out along X, then turned.
    let (turn, long, thick) = match piece {
        Piece::Ramp { rises, .. } => match rises {
            RampRise::NegZ => (0.0, size.x, size.z),
            RampRise::PosZ => (PI, size.x, size.z),
            RampRise::NegX => (FRAC_PI_2, size.z, size.x),
            RampRise::PosX => (-FRAC_PI_2, size.z, size.x),
        },
        Piece::Block { .. } if size.z > size.x => (FRAC_PI_2, size.z, size.x),
        Piece::Block { .. } => (0.0, size.x, size.z),
    };
    let ramp = matches!(piece, Piece::Ramp { .. });
    let high = size.y;
    let (module, stacked) = if ramp {
        (
            if high > 2.5 {
                Module::RampTall
            } else {
                Module::Ramp
            },
            false,
        )
    } else if long < 1.0 && high < 1.0 {
        (Module::Crate, false)
    } else if high < 0.6 {
        (Module::Walkway, false)
    } else if long <= 1.3 {
        let slim = high < 3.0;
        (
            if slim {
                Module::Support
            } else {
                Module::Pillar
            },
            false,
        )
    } else if thick <= 1.0 {
        let panel = match high {
            h if h < 1.5 => Module::CoverLow,
            h if h < 3.0 => Module::Barrier,
            h if h < 4.5 => Module::Wall,
            _ => Module::WallTall,
        };
        (panel, false)
    } else if (long - 8.0).abs() < 0.1 && (thick - 3.0).abs() < 0.1 {
        (Module::Container, false)
    } else {
        (Module::Platform, true)
    };
    let [min, max] = module.placement_box();
    #[allow(clippy::cast_precision_loss)]
    let whole = Vec3::from([0, 1, 2].map(|i| (max[i] - min[i]) as f32)) * METRES_PER_UNIT;
    let count = |length: f32, one: f32| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let count = (length / one).round().max(1.0) as u16;
        count
    };
    // A walkway plate runs across its deck, its long side along it.
    let across = if module == Module::Walkway {
        whole.z
    } else {
        whole.x
    };
    let columns = count(long, across);
    let rows = if stacked || module == Module::Walkway {
        count(thick, if stacked { whole.z } else { whole.x })
    } else {
        1
    };
    let floors = if stacked { count(high, whole.y) } else { 1 };
    let cell = Vec3::new(
        long / f32::from(columns),
        high / f32::from(floors),
        thick / f32::from(rows),
    );
    let turned = Mat4::from_rotation_translation(Quat::from_rotation_y(turn), foot);
    let mut placed = Vec::new();
    for floor in 0..floors {
        for row in 0..rows {
            for column in 0..columns {
                let at = Vec3::new(
                    (f32::from(column) + 0.5) * cell.x - long / 2.0,
                    f32::from(floor) * cell.y,
                    (f32::from(row) + 0.5) * cell.z - thick / 2.0,
                );
                let fit = if module == Module::Walkway {
                    Mat4::from_rotation_y(FRAC_PI_2)
                        * Mat4::from_scale(Vec3::new(cell.z, cell.y, cell.x) / whole)
                } else {
                    Mat4::from_scale(cell / whole)
                };
                placed.push((module, turned * Mat4::from_translation(at) * fit));
            }
        }
    }
    placed
}

/// A kit-built arena's modules in the GPU's world ([`ArenaArt::draw`]): each placement's
/// instance and the placement as its map authored it, in placement order (a placeable's stable
/// ID is its index).
pub struct Placed {
    /// The floor plates' instances.
    plates: Vec<InstanceId>,
    /// Those among them the arena's machinery moves, as the scene has them.
    driven: Vec<(InstanceId, Instance, crate::halls::Drive)>,
    /// The signs' and banners' instances ([`dressing`]).
    dressing: Vec<InstanceId>,
    authored: Vec<(InstanceId, Placement)>,
    cells: cells::Cells,
}

impl Placed {
    /// Leaves out the modules outside `view` where that saves work ([`cells`]); all are drawn
    /// without one.
    pub(crate) fn follow(&mut self, world: &mut World, view: Option<View>) {
        self.cells.follow(world, view);
    }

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

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    /// How far `from` is from `mesh` along `toward`.
    fn distance(mesh: &MeshData, from: Vec3, toward: Vec3) -> f32 {
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter_map(|triangle| {
                let [a, b, c] = triangle.map(|i| mesh.positions[i as usize]);
                let (ab, ac) = (b - a, c - a);
                let p = toward.cross(ac);
                let det = ab.dot(p);
                let s = from - a;
                let q = s.cross(ab);
                let (u, v, d) = (s.dot(p) / det, toward.dot(q) / det, ac.dot(q) / det);
                (det.abs() > 1e-9 && u >= 0. && v >= 0. && u + v <= 1. && d > 0.).then_some(d)
            })
            .fold(f32::INFINITY, f32::min)
    }

    /// What is drawn for a greybox piece fills the piece and nothing beside it.
    #[test]
    fn dressed_pieces_fill_what_is_solid() {
        for arena in [Arena::greybox(), Arena::greybox_yard()] {
            for piece in &arena.pieces {
                let placed = fitted(*piece);
                let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
                for (module, at) in &placed {
                    let [min, max] = module.placement_box();
                    for corner in 0..8 {
                        let pick = |i: usize| if corner >> i & 1 == 0 { min[i] } else { max[i] };
                        #[allow(clippy::cast_precision_loss)]
                        let corner = Vec3::from([0, 1, 2].map(|i| pick(i) as f32));
                        let corner = at.transform_point3(corner * METRES_PER_UNIT);
                        low = low.min(corner);
                        high = high.max(corner);
                    }
                }
                let (center, half) = (
                    crate::scene::metres(piece.center()),
                    crate::scene::metres(piece.half()),
                );
                assert!(low.abs_diff_eq(center - half, 1e-3), "{piece:?}: {low}");
                assert!(high.abs_diff_eq(center + half, 1e-3), "{piece:?}: {high}");
                assert!(placed.len() <= 40, "{piece:?}: {}", placed.len());
            }
        }
    }

    /// The boxes lie just under what is drawn: never outside it, where they would shade it, and
    /// nowhere much deeper, where its shadow would shrink. The underside of a module that stands
    /// on something is not drawn, and nothing sees its shadow.
    #[test]
    fn shadow_boxes_lie_just_under_the_drawn_surface() {
        const STEPS: u8 = 14;
        let kit = crate::robots::load::read_arena().unwrap();
        for (module, _) in BOXES {
            let mesh = &kit.entries[kit.entry(module.key(), "default").unwrap()].mesh;
            let boxes = shadow_boxes(module).unwrap();
            assert!(
                boxes.indices.len() * 2 < mesh.indices.len(),
                "{} saves nothing",
                module.key()
            );
            for face in boxes.indices.as_chunks::<6>().0 {
                let corners = face.map(|i| boxes.positions[i as usize]);
                let normal = boxes.normals[face[0] as usize];
                if normal.y < 0. {
                    continue;
                }
                let low = corners.into_iter().fold(Vec3::MAX, Vec3::min);
                let high = corners.into_iter().fold(Vec3::MIN, Vec3::max);
                let mut gaps = Vec::new();
                for i in 0..STEPS {
                    for j in 0..STEPS {
                        let part = |k: u8| (f32::from(k) + 0.5) / f32::from(STEPS);
                        // One of the three is flat, so either part serves it.
                        let share = if normal.x == 0. {
                            Vec3::new(part(i), part(j), part(j))
                        } else {
                            Vec3::new(0., part(i), part(j))
                        };
                        let at = low + (high - low) * share;
                        // Outward from the box, how much of the module is in the way.
                        gaps.push(0.3 - distance(mesh, at + normal * 0.3, -normal));
                    }
                }
                gaps.sort_by(f32::total_cmp);
                let [deepest, middle] = [gaps[gaps.len() / 50], gaps[gaps.len() / 2]];
                assert!(
                    // A bevel at a joint, about a texel of the nearest cascade.
                    deepest > -0.015,
                    "{}: a face toward {normal} stands {:.0} mm out",
                    module.key(),
                    -deepest * 1000.
                );
                assert!(
                    middle < 0.021,
                    "{}: a face toward {normal} lies {:.0} mm in",
                    module.key(),
                    middle * 1000.
                );
            }
        }
    }
}
