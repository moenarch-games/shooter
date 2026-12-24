//! The robots in render-engine's world: the kits' meshes, textures and materials uploaded once,
//! and per fighter slot the instances (and, for skinned parts, joint palettes) of its build and
//! its weapons' mods, rebuilt when its build changes and posed every frame ([`super::pose`]).

use super::breakup;
use super::detail::{self, Levels};
use super::kit::{Bundle, KitData, KitMaterial};
use super::model::Model;
use super::pose::{self, Muzzle, PartStates, RobotState};
use super::weapon::Memory;
use super::wear;
use crate::gfx::{AlphaMode, StandardMaterial};
use crate::gfx::{Instance, InstanceId, MaterialId, MeshId, SkinId, TextureId, World};
use render_engine::glam::{Mat4, Vec3, Vec4};
use render_engine::mesh::MeshData;
use shooter_sim::Assembly;
use shooter_sim::robot::{LOADOUTS, PartId};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// The kit's emissive factor 1 in render-engine's units (nits): its glows (the lens,
/// the charge window, the arena's light strips) read as neon under the arena's exposure (EV100 13),
/// bright enough to bloom.
const KIT_EMISSIVE_NITS: f32 = 10_000.0;
/// Where an unused instance is drawn: under the floor.
pub(crate) const HIDDEN: Mat4 =
    Mat4::from_cols(Vec4::X, Vec4::Y, Vec4::Z, Vec4::new(0.0, -100.0, 0.0, 1.0));
/// How bright a part lit for field repair glows (nits).
const HIGHLIGHT_NITS: f32 = 8_000.0;
const HIT_STEPS: u8 = 8;

/// The fighters' colourways, by slot (cycling): linear factors on the robot kit's paint, so
/// each robot in a match reads as its own, after the art direction's white, orange and teal
/// robots. The white chassis paint takes the colour; the dark parts barely change. Red is left
/// to the hit flash.
const COLOURWAYS: [Vec3; 6] = [
    Vec3::ONE,
    Vec3::new(1.0, 0.36, 0.08),
    Vec3::new(0.16, 0.66, 0.7),
    Vec3::new(1.0, 0.78, 0.16),
    Vec3::new(0.32, 0.48, 1.0),
    Vec3::new(0.62, 0.45, 1.0),
];

/// Slot `slot`'s colourway ([`COLOURWAYS`]).
#[must_use]
pub fn colourway(slot: u8) -> Vec3 {
    COLOURWAYS[usize::from(slot) % COLOURWAYS.len()]
}

/// One fighter this frame, as the match says.
#[derive(Clone, Copy, Debug)]
pub struct RobotView<'a> {
    pub slot: u8,
    pub build: Assembly,
    pub state: RobotState,
    /// Hit glow, 1 just hit and fading to 0.
    pub glow: f32,
    pub parts: PartStates<'a>,
    /// The installed part under the pointer or selected for repair.
    pub highlight: Option<PartId>,
}

/// What was drawn for a fighter.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub slot: u8,
    /// Its animation state ([`pose::Animation::label`]).
    pub label: String,
    /// Where its grapple's cable starts (the launcher's muzzle).
    pub grapple: Option<Vec3>,
    /// Its attached weapons' muzzles, where their shots are drawn from.
    pub muzzles: Vec<Muzzle>,
}

struct SlotRobot {
    live: Option<(Mat4, Vec<pose::PosedPart>)>,
    distant: bool,
    cycles: Vec<Option<super::cycle::Mounted>>,
    docks: Vec<super::dock::Dock>,
    build: Assembly,
    model: Rc<Model>,
    /// One per model part, with its skin when skinned.
    instances: Vec<(InstanceId, Option<SkinId>)>,
    /// Shells share the host part's skin and transform.
    shells: Vec<(InstanceId, InstanceId, PartId, Levels)>,
    /// One per mod ([`Model::mods`]).
    mods: Vec<InstanceId>,
    /// Its colourway ([`colourway`]).
    paint: Vec3,
    /// Its weapons' transitions, from its first frame.
    memory: Option<Memory>,
}

/// A refit removes the leaf immediately in the simulation. Keep its last
/// skin and rigid pieces together while the collar opens on the moving robot.
struct Release {
    owner: SlotRobot,
    slot: u8,
    child: usize,
    root_from_child: Mat4,
    pieces: Vec<(InstanceId, Mat4)>,
    age: f32,
}

fn live_root(view: &RobotView) -> Option<Mat4> {
    let frames = view.parts.frames?;
    (view.state.dead_for.is_none() && view.parts.exhibit.is_none()).then(|| frames.root())
}

impl SlotRobot {
    fn release_index(&self, next: &Assembly) -> Option<usize> {
        let (_, pose) = self.live.as_ref()?;
        if next
            .parts()
            .iter()
            .any(|p| self.build.part(p.id) != Some(p))
        {
            return None;
        }
        // Previously severed parts may disappear from the build in the same refit.
        let mut removed = self
            .model
            .parts
            .iter()
            .enumerate()
            .filter(|(i, part)| !pose[*i].detached && next.part(part.id).is_none());
        let (index, part) = removed.next()?;
        (removed.next().is_none() && matches!(part.kind, shooter_sim::robot::Kind::Weapon(_)))
            .then_some(index)
    }

    fn release(self, world: &mut World, slot: u8, child: usize) -> Release {
        let (root, pose) = self.live.as_ref().expect("release requires a live pose");
        let base = pose[child].world_from_local;
        let mut ids = vec![self.instances[child].0];
        if let Some(cycle) = &self.cycles[child] {
            ids.extend(cycle.carried().map(|(_, id)| id));
        }
        for (&id, attachment) in self.mods.iter().zip(&self.model.mods) {
            if attachment.part == child {
                ids.push(id);
            }
        }
        for &(host, shell, ..) in &self.shells {
            if ids.contains(&host) {
                ids.push(shell);
            }
        }
        let pieces = ids
            .into_iter()
            .filter_map(|id| {
                let frame = world.instance(id).world_from_local;
                (frame != HIDDEN).then(|| (id, base.inverse() * frame))
            })
            .collect();
        self.hide(world);
        Release {
            root_from_child: root.inverse() * base,
            owner: self,
            slot,
            child,
            pieces,
            age: 0.,
        }
    }
}

impl Release {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn advance(
        &mut self,
        world: &mut World,
        docks: &super::dock::Meshes,
        root: Mat4,
        seconds: f32,
        tint: Vec3,
    ) -> bool {
        self.age += seconds;
        let ticks = (self.age * f32::from(shooter_sim::TICK_HZ)).round() as u8;
        if ticks >= shooter_sim::salvage::INSTALL_TICKS {
            return false;
        }
        let base = root
            * self.root_from_child
            * Mat4::from_translation(Vec3::Y * super::dock::motion(ticks).gap);
        for &(id, local) in &self.pieces {
            let mut item = world.instance(id);
            item.world_from_local = base * local;
            world.set_instance(id, item);
        }
        if let Some((_, pose)) = &mut self.owner.live {
            pose[self.child].world_from_local = base;
            for dock in &mut self.owner.docks {
                if dock.child == self.child {
                    let placement = super::dock::Placement {
                        installing: Some((dock.part, ticks)),
                        ghost: None,
                        view: None,
                        tint,
                    };
                    dock.update(world, pose, docks, placement);
                }
            }
        }
        true
    }
}

impl SlotRobot {
    fn hide(&self, world: &mut World) {
        let instances = self.instances.iter().map(|(instance, _)| *instance);
        for instance in instances
            .chain(self.docks.iter().flat_map(super::dock::Dock::instances))
            .chain(
                self.cycles
                    .iter()
                    .flatten()
                    .flat_map(|m| m.ids.iter().copied()),
            )
            .chain(self.mods.iter().copied())
            .chain(self.shells.iter().map(|&(_, id, ..)| id))
        {
            let mut hidden = world.instance(instance);
            hidden.world_from_local = HIDDEN;
            world.set_instance(instance, hidden);
        }
    }
}

/// A drop location is on the floor, while a weapon's origin is its mount.
/// Centre the resting geometry on the pickup and put the lowest vertex on the floor.
fn floor_pose<'a>(pieces: impl IntoIterator<Item = (Mat4, &'a MeshData)>) -> Mat4 {
    let side = Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let mut low = Vec3::splat(f32::INFINITY);
    let mut high = Vec3::splat(f32::NEG_INFINITY);
    for (local, mesh) in pieces {
        if local == HIDDEN {
            continue;
        }
        let transform = side * local;
        for &position in &mesh.positions {
            let at = transform.transform_point3(position);
            low = low.min(at);
            high = high.max(at);
        }
    }
    if !low.is_finite() {
        return side;
    }
    let centre = (low + high) * 0.5;
    Mat4::from_translation(-Vec3::new(centre.x, low.y, centre.z)) * side
}

/// Inside-out shells share the original pose and depth test. Cache geometry per mesh
/// and reuse the instances as the nearest pickup changes.
#[derive(Default)]
struct Outline {
    meshes: HashMap<MeshId, MeshId>,
    instances: Vec<InstanceId>,
}

fn shell(source: &MeshData) -> MeshData {
    let mut mesh = source.clone();
    // Smooth split normals at hard edges so there are no gaps between faces.
    let mut sums = HashMap::new();
    let key = |p: Vec3| p.to_array().map(|x| if x == 0. { 0 } else { x.to_bits() });
    for (&p, &n) in mesh.positions.iter().zip(&mesh.normals) {
        *sums.entry(key(p)).or_insert(Vec3::ZERO) += n;
    }
    for (p, n) in mesh.positions.iter_mut().zip(&mut mesh.normals) {
        *p += sums[&key(*p)].normalize_or(*n) * 0.012;
        *n = -*n;
    }
    for tri in mesh.indices.as_chunks_mut::<3>().0 {
        tri.swap(1, 2);
    }
    mesh.colors.clear();
    mesh
}

impl Outline {
    fn show(
        &mut self,
        world: &mut World,
        sources: &[(InstanceId, &MeshData)],
        material: MaterialId,
    ) {
        for (i, &(id, data)) in sources.iter().enumerate() {
            let source = world.instance(id);
            let mesh = *self
                .meshes
                .entry(source.mesh)
                .or_insert_with(|| world.add_mesh(&shell(data)));
            let instance = Instance {
                mesh,
                material,
                ..source
            };
            if let Some(&id) = self.instances.get(i) {
                world.set_instance(id, instance);
            } else {
                self.instances.push(world.add_instance(instance));
            }
        }
        for id in self.instances.drain(sources.len()..) {
            world.remove_instance(id);
        }
    }
}

/// The kits' and the baked models' materials as drawn, shared by every fighter: its colour and hit
/// flash are its copies' tint, and only how bright they glow takes a material of its own. So
/// equal parts are one draw, whoever wears them.
struct Finishes {
    sources: Vec<StandardMaterial>,
    /// Whether each of `sources` is the robot kit's (its parts take a fighter's colourway; the
    /// weapons and the wheels and tracks keep theirs).
    painted: Vec<bool>,
    /// Made on first use, by source, skinning and glow. Skinned and rigid copies keep apart, so
    /// three.js never swaps the program a material holds.
    made: HashMap<(usize, bool, u8), MaterialId>,
}

impl Finishes {
    fn get(&mut self, world: &mut World, index: usize, skinned: bool, glow: u8) -> MaterialId {
        let source = &self.sources[index];
        // What gives no light of its own looks the same in every flash.
        let glow = if source.emissive == Vec3::ZERO {
            0
        } else {
            glow
        };
        *self.made.entry((index, skinned, glow)).or_insert_with(|| {
            world.add_material(&StandardMaterial {
                emissive: source.emissive * (1. + 3. * f32::from(glow) / f32::from(HIT_STEPS)),
                ..*source
            })
        })
    }

    /// What a copy of `index`'s is tinted on a fighter painted `paint`.
    fn tint(&self, index: usize, paint: Vec3, glow: u8) -> Vec3 {
        let flash = Vec3::ONE.lerp(
            Vec3::new(1.0, 0.45, 0.35),
            f32::from(glow) / f32::from(HIT_STEPS),
        );
        if self.painted[index] {
            paint * flash
        } else {
            flash
        }
    }
}

/// Every fighter's robot.
pub struct Robots {
    surfaces: Vec<super::reaction::Surface>,
    flashes: breakup::Flashes,
    exhibit_cable: Option<InstanceId>,
    rear: crate::overlay::rear::Panel,
    cycles: super::cycle::Library,
    indicators: super::rifle::Indicators,
    laser_active: MaterialId,
    laser_hot: MaterialId,
    laser_cooling: [MaterialId; 2],
    dock_meshes: super::dock::Meshes,
    kit: KitData,
    meshes: Vec<Levels>,
    shells: HashMap<String, Levels>,
    shell_material: usize,
    finishes: Finishes,
    /// The glow a part lit for field repair is drawn in.
    highlight_material: MaterialId,
    ghost_material: MaterialId,
    models: HashMap<Assembly, Rc<Model>>,
    slots: Vec<Option<SlotRobot>>,
    releases: Vec<Release>,
    /// The salvage lying about (shooter#184), by item ID: its kit model's instance and skin.
    loose: HashMap<u16, super::cycle::Mounted>,
    distant_items: HashSet<u16>,
    outline: Outline,
    floor_poses: HashMap<&'static str, Mat4>,
    salvage: Vec<(u16, InstanceId, Option<SkinId>)>,
    clock: f32,
}

// The laser shell uses four UV columns for paint and three light channels.
fn weapon_finish(
    world: &mut World,
    baked: [TextureId; 2],
    lights: [[u8; 3]; 3],
) -> StandardMaterial {
    let mut pixels = vec![0, 0, 0, 255];
    for [r, g, b] in lights {
        pixels.extend([r, g, b, 255]);
    }
    let texture = world.add_texture(&render_engine::material::TextureData {
        width: 4,
        height: 1,
        format: render_engine::wgpu::TextureFormat::Rgba8Unorm,
        levels: vec![pixels],
        sampler: Default::default(),
    });
    StandardMaterial {
        emissive_texture: Some(texture),
        emissive: Vec3::splat(22_000.),
        baked: Some(baked),
        metallic: 0.53,
        perceptual_roughness: 0.31,
        ..Default::default()
    }
}

fn glowing(rgba: Vec4, nits: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: rgba,
        emissive: rgba.truncate() * nits,
        perceptual_roughness: 0.5,
        alpha_mode: if rgba.w < 1.0 {
            AlphaMode::Blend
        } else {
            AlphaMode::Opaque
        },
        ..StandardMaterial::default()
    }
}

/// The kit's material with `textures` (by kit index).
pub(crate) fn material(kit: &KitMaterial, textures: &[TextureId]) -> StandardMaterial {
    let texture = |index: Option<usize>| index.and_then(|index| textures.get(index).copied());
    StandardMaterial {
        base_color: kit.base_color,
        base_color_texture: texture(kit.color),
        emissive: kit.emissive * KIT_EMISSIVE_NITS,
        emissive_texture: texture(kit.emissive_texture),
        metallic: kit.metallic,
        perceptual_roughness: kit.roughness,
        metallic_roughness_texture: texture(kit.metallic_roughness),
        normal_map_texture: texture(kit.normal),
        occlusion_texture: texture(kit.occlusion),
        double_sided: kit.double_sided,
        ..StandardMaterial::default()
    }
}

impl Robots {
    /// Uploads `kit` (both kits) into `world` and checks that every named loadout draws.
    ///
    /// # Errors
    ///
    /// If a loadout uses a part the kit cannot draw.
    pub fn new(world: &mut World, mut kit: KitData) -> Result<Self, String> {
        let textures = world.upload_textures(kit.textures.drain(..))?;
        let baked: [TextureId; 2] = world
            .upload_textures(kit.models.drain(..))?
            .try_into()
            .map_err(|_| "missing the models' atlas")?;
        let mut materials: Vec<StandardMaterial> = kit
            .materials
            .iter()
            .map(|kit| material(kit, &textures))
            .collect();
        let mut painted = vec![false; materials.len()];
        for entry in &kit.entries {
            if Bundle::Robot.holds(&entry.key) {
                painted[entry.material] = true;
            }
        }
        let mut panels = super::kit::shells(&kit)?;
        let (indicators, idle_rifle) = super::rifle::Indicators::new(world, baked);
        let rifle_material = materials.len();
        materials.push(idle_rifle);
        painted.push(false);
        let laser_material = materials.len();
        materials.push(weapon_finish(
            world,
            baked,
            [[45, 2, 6], [17, 0, 3], [72, 2, 8]],
        ));
        painted.push(false);
        let active = weapon_finish(world, baked, [[120, 2, 12], [255, 7, 33], [255, 90, 116]]);
        let laser_active = world.add_material(&active);
        let hot = weapon_finish(world, baked, [[255, 75, 1], [255, 130, 4], [255, 200, 119]]);
        let laser_hot = world.add_material(&hot);
        let laser_cooling = [40, 255].map(|intensity| {
            let paint = weapon_finish(
                world,
                baked,
                [[intensity, 5, 0], [intensity, 12, 0], [0, 0, 0]],
            );
            world.add_material(&paint)
        });
        let shell_material = materials.len();
        // These are complete skinned links. Keep the kit rig and replace the
        // geometry before upload, leaving the other panels as overlays.
        for entry in &mut kit.entries {
            if matches!(
                entry.key.as_str(),
                "robot.leg"
                    | "robot.joint.hinge"
                    | "robot.joint.rotor"
                    | "weapon.energy-rifle"
                    | "weapon.laser"
            ) {
                entry.mesh = panels
                    .remove(&entry.key)
                    .ok_or_else(|| format!("missing link mesh for {}", entry.key))?;
                entry.material = match entry.key.as_str() {
                    "weapon.energy-rifle" => rifle_material,
                    "weapon.laser" => laser_material,

                    _ => shell_material,
                };
            }
        }
        // A matched pair shares a swept-back bearing. Standalone joints keep
        // their centred geometry for steering, sideways mounts and other builds.
        for key in ["robot.joint.hinge", "robot.joint.rotor"] {
            let index = kit
                .entry(key, "default")
                .ok_or_else(|| format!("missing {key}"))?;
            let mut folded = kit.entries[index].clone();
            folded.variant = "fold".into();
            folded.mesh = panels
                .remove(&format!("{key}.fold"))
                .ok_or_else(|| format!("missing folded {key}"))?;
            kit.entries.push(folded);
        }
        super::kit::arm_seats(&mut kit)?;
        let dock_meshes = super::dock::Meshes::upload(world, &mut panels)?;
        // Electric and combustion builds share each size's two castings.
        // Flat chassis already use the small model turned on its side.
        let chassis_surfaces: HashMap<_, _> = panels
            .iter()
            .filter(|(key, _)| key.starts_with("robot.chassis."))
            .map(|(key, mesh)| (key.clone(), super::reaction::Surface::sample(mesh)))
            .collect();
        let mut shells: HashMap<_, _> = panels
            .into_iter()
            .map(|(key, mesh)| {
                let levels = Levels::upload_shell(world, &key, &mesh, wear::weapon_surface(&key));
                (key, levels)
            })
            .collect();
        world.flush_meshes()?;
        let mut damaged = Vec::new();
        for entry in &mut kit.entries {
            if entry.key.starts_with("robot.chassis.") && entry.variant == "default" {
                entry.mesh = Default::default();
                entry.material = shell_material + 1;
                let mut open = entry.clone();
                open.variant = "damaged".into();
                damaged.push(open);
            }
        }
        kit.entries.extend(damaged);
        let mut surfaces = Vec::with_capacity(kit.entries.len());
        let mut meshes = Vec::with_capacity(kit.entries.len());
        for entry in &mut kit.entries {
            let mesh = if entry.key.starts_with("robot.chassis.") {
                let mut key = entry.key.replace(".combustion.", ".");
                if entry.variant == "damaged" {
                    key.push_str(".damaged");
                }
                surfaces.push(
                    chassis_surfaces
                        .get(&key)
                        .ok_or_else(|| format!("missing chassis surface {key}"))?
                        .clone(),
                );
                *shells
                    .get(&key)
                    .ok_or_else(|| format!("missing chassis mesh {key}"))?
            } else {
                surfaces.push(super::reaction::Surface::sample(&entry.mesh));
                // Loose weapons need their source geometry for the pickup silhouette.
                let key = match entry.variant.as_str() {
                    "fold" | "fold-wrist" => format!("{}.fold", entry.key),
                    _ => entry.key.clone(),
                };
                let mesh =
                    Levels::upload(world, &key, &entry.mesh, wear::weapon_surface(&entry.key));
                if entry.variant != super::kit::VARIANTS[0]
                    || !shooter_sim::robot::BETA.parts.iter().any(|part| {
                        part.asset.key == entry.key
                            && matches!(part.kind, shooter_sim::robot::Kind::Weapon(_))
                    })
                {
                    entry.mesh = MeshData::default();
                }
                mesh
            };
            meshes.push(mesh);
        }
        world.flush_meshes()?;
        shells.retain(|key, _| !key.starts_with("robot.chassis."));
        let mut models = HashMap::new();
        for (name, build) in LOADOUTS {
            let model = Model::of(&build, &kit).map_err(|error| format!("{name}: {error}"))?;
            models.insert(build, Rc::new(model));
        }
        materials.push(StandardMaterial {
            metallic: 0.32,
            perceptual_roughness: 0.38,
            baked: Some(baked),
            ..StandardMaterial::default()
        });
        painted.push(true);
        materials.push(StandardMaterial {
            metallic: 0.31,
            perceptual_roughness: 0.52,
            baked: Some(baked),
            ..StandardMaterial::default()
        });
        painted.push(true);
        Ok(Self {
            surfaces,
            flashes: breakup::Flashes::new(world),
            exhibit_cable: None,
            cycles: super::cycle::Library::new(world, baked),
            rear: crate::overlay::rear::Panel::new(world),
            indicators,
            laser_active,
            laser_hot,
            laser_cooling,
            dock_meshes,
            shells,
            shell_material,
            meshes,
            finishes: Finishes {
                sources: materials,
                painted,
                made: HashMap::new(),
            },
            ghost_material: world.add_material(&glowing(Vec4::new(0.04, 0.64, 1., 0.42), 4200.)),
            highlight_material: world
                .add_material(&glowing(Vec4::new(0.08, 0.64, 0.38, 1.0), HIGHLIGHT_NITS)),
            kit,
            models,
            slots: Vec::new(),
            releases: Vec::new(),
            loose: HashMap::new(),
            distant_items: HashSet::new(),
            outline: Outline::default(),
            floor_poses: HashMap::new(),
            salvage: Vec::new(),
            clock: 0.0,
        })
    }

    /// The model of `build`, laid out once.
    fn model(&mut self, build: &Assembly) -> Result<Rc<Model>, String> {
        if let Some(model) = self.models.get(build) {
            return Ok(model.clone());
        }
        let model = Rc::new(Model::of(build, &self.kit)?);
        self.models.insert(*build, model.clone());
        Ok(model)
    }

    fn remove(world: &mut World, robot: SlotRobot) {
        for mounted in robot.cycles.into_iter().flatten() {
            for id in mounted.ids {
                world.remove_instance(id);
            }
        }
        for instance in robot.docks.iter().flat_map(super::dock::Dock::instances) {
            world.remove_instance(instance);
        }
        for (_, instance, ..) in robot.shells {
            world.remove_instance(instance);
        }
        for (instance, skin) in robot.instances {
            world.remove_instance(instance);
            if let Some(skin) = skin {
                world.remove_skin(skin);
            }
        }
        for instance in robot.mods {
            world.remove_instance(instance);
        }
    }

    /// Draws the salvage lying about (shooter#184): each item `(id, part key, where it lies in
    /// metres, lit)` as its weapon's kit model lying on the floor where the host has it, with
    /// a glowing outline when it is the one the local robot would claim.
    pub fn salvage(&mut self, world: &mut World, items: &[(u16, &str, Vec3, bool)]) {
        self.salvage_in_view(world, items, None);
    }

    pub(crate) fn salvage_in_view(
        &mut self,
        world: &mut World,
        items: &[(u16, &str, Vec3, bool)],
        camera: Option<detail::View>,
    ) {
        let mut outlined = Vec::new();
        self.salvage.retain(|(id, instance, skin)| {
            let kept = items.iter().any(|item| item.0 == *id);
            if !kept {
                self.distant_items.remove(id);
                world.remove_instance(*instance);
                if let Some(skin) = skin {
                    world.remove_skin(*skin);
                }
            }
            kept
        });
        self.loose.retain(|id, model| {
            let kept = items.iter().any(|item| item.0 == *id);
            if !kept {
                self.distant_items.remove(id);
                for &instance in &model.ids {
                    world.remove_instance(instance);
                }
            }
            kept
        });
        for &(id, key, at, lit) in items {
            let Some(part) = shooter_sim::robot::BETA.parts.iter().find(|p| p.key == key) else {
                continue;
            };
            // The outline and floor contact use the original geometry. A
            // claimable item must always show the same mesh as its outline.
            let was_distant = self.distant_items.contains(&id);
            let distant = !lit && camera.is_some_and(|c| c.small(at, was_distant));
            if distant && !was_distant {
                self.distant_items.insert(id);
            } else if !distant && was_distant {
                self.distant_items.remove(&id);
            }
            if let std::collections::hash_map::Entry::Vacant(slot) = self.loose.entry(id)
                && let Some(model) = self.cycles.spawn(world, part.kind)
            {
                slot.insert(model);
            }
            if let Some(model) = self.loose.get(&id) {
                let pose = self.floor_poses.entry(part.key).or_insert_with(|| {
                    model.idle(world, &self.cycles, Mat4::IDENTITY, false);
                    floor_pose(
                        model
                            .pieces()
                            .map(|(id, mesh)| (world.instance(id).world_from_local, mesh)),
                    )
                });
                model.idle(
                    world,
                    &self.cycles,
                    Mat4::from_translation(at) * *pose,
                    distant,
                );
                if lit {
                    for (id, mesh) in model.pieces() {
                        if world.instance(id).world_from_local != HIDDEN {
                            outlined.push((id, mesh));
                        }
                    }
                }
                continue;
            }
            let Some(entry) = self
                .kit
                .entry(super::kit::drawn_key(key), super::kit::VARIANTS[0])
            else {
                continue;
            };
            let kit = &self.kit.entries[entry];
            let material = self.finishes.get(world, kit.material, kit.rig.is_some(), 0);
            let placed = Instance {
                mesh: self.meshes[entry].select(distant, false),
                material,
                world_from_local: Mat4::from_translation(at)
                    * *self.floor_poses.entry(part.key).or_insert_with(|| {
                        floor_pose([(Mat4::IDENTITY, &self.kit.entries[entry].mesh)])
                    }),
                skin: None,
            };
            let instance =
                if let Some((_, instance, skin)) = self.salvage.iter().find(|item| item.0 == id) {
                    world.set_instance(
                        *instance,
                        Instance {
                            skin: *skin,
                            ..placed
                        },
                    );
                    *instance
                } else {
                    let skin = self.kit.entries[entry]
                        .rig
                        .as_ref()
                        .map(|rig| world.add_skin(&rig.palette(&rig.rest())));
                    let instance = world.add_instance(Instance { skin, ..placed });
                    self.salvage.push((id, instance, skin));
                    instance
                };
            if lit {
                outlined.push((instance, &self.kit.entries[entry].mesh));
            }
        }
        self.outline.show(world, &outlined, self.highlight_material);
    }

    fn spawn(
        &mut self,
        world: &mut World,
        slot: u8,
        build: Assembly,
        model: Rc<Model>,
    ) -> SlotRobot {
        let mut shells = Vec::new();
        let mut spawn = |world: &mut World, entry: usize, skin, owner| {
            let part = &self.kit.entries[entry];
            let rigged = part.rig.is_some();
            // An animated weapon's copies are its clip's, and this one stays hidden. It keeps the
            // kit's finish in the world, whose shaders the menu prepares for the first match.
            let material = self.finishes.get(world, part.material, rigged, 0);
            let instance = world.add_instance(Instance {
                mesh: self.meshes[entry].full,
                material,
                world_from_local: HIDDEN,
                skin,
            });
            let key = part.key.replace(".combustion.", ".");
            if let Some(&mesh) = self.shells.get(&key) {
                let material = self.finishes.get(world, self.shell_material, rigged, 0);
                let shell = world.add_instance(Instance {
                    mesh: mesh.full,
                    material,
                    world_from_local: HIDDEN,
                    skin,
                });
                shells.push((instance, shell, owner, mesh));
            }
            instance
        };
        let instances: Vec<_> = model
            .parts
            .iter()
            .map(|part| {
                let skin = self.kit.entries[part.entry]
                    .rig
                    .as_ref()
                    .map(|rig| world.add_skin(&rig.palette(&rig.rest())));
                (spawn(world, part.entry, skin, part.id), skin)
            })
            .collect();
        let mods: Vec<_> = model
            .mods
            .iter()
            .map(|part| spawn(world, part.entry, None, model.parts[part.part].id))
            .collect();
        let dock_material = self.finishes.get(world, self.shell_material, false, 0);
        SlotRobot {
            distant: false,
            cycles: model
                .parts
                .iter()
                .map(|p| self.cycles.spawn(world, p.kind))
                .collect(),
            docks: super::dock::Dock::spawn(
                world,
                &build,
                &model,
                self.dock_meshes.locked,
                dock_material,
            ),
            build,
            model,
            instances,
            shells,
            mods,
            paint: colourway(slot),
            live: None,
            memory: None,
        }
    }

    /// Draws `views` (one per fighter shown, by slot) `seconds` after the last frame; every
    /// other slot's robot is hidden.
    ///
    /// # Errors
    ///
    /// If a fighter's build uses a part the kit cannot draw.
    pub fn update(
        &mut self,
        world: &mut World,
        views: &[RobotView],
        seconds: f32,
    ) -> Result<Vec<Drawn>, String> {
        self.update_with_ghost(world, views, seconds, None, None, None)
    }

    pub(crate) fn update_with_ghost(
        &mut self,
        world: &mut World,
        views: &[RobotView],
        seconds: f32,
        ghost: Option<(u8, PartId)>,
        dashboard: Option<(u8, &crate::overlay::Vitals, bool)>,
        camera: Option<detail::View>,
    ) -> Result<Vec<Drawn>, String> {
        let mut cable = None;
        self.clock += seconds;
        let mut drawn = Vec::with_capacity(views.len());
        let mut shown = vec![false; self.slots.len()];
        for view in views {
            let slot = usize::from(view.slot);
            if self.slots.len() <= slot {
                self.slots.resize_with(slot + 1, || None);
                shown.resize(slot + 1, false);
            }
            shown[slot] = true;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let glow = (view.glow.clamp(0.0, 1.0) * f32::from(HIT_STEPS)).round() as u8;
            // The field editor may already be previewing the removed weapon
            // on a new socket. Only the simulated build can confirm a release.
            let removed = self.slots[slot].as_ref().and_then(|old| {
                let frames = view.parts.frames?;
                if old.live.is_none()
                    || old.build.parts().len() <= frames.build.parts().len()
                    || live_root(view).is_none()
                {
                    return None;
                }
                old.release_index(&frames.build)
            });
            if removed.is_some()
                || self.slots[slot]
                    .as_ref()
                    .is_none_or(|robot| robot.build != view.build)
            {
                let model = self.model(&view.build)?;
                if let Some(old) = self.slots[slot].take() {
                    if let Some(child) = removed {
                        self.releases.push(old.release(world, view.slot, child));
                    } else {
                        Self::remove(world, old);
                    }
                }
                self.slots[slot] = Some(self.spawn(world, view.slot, view.build, model));
            }
            let Some(robot) = &mut self.slots[slot] else {
                continue;
            };
            if view.parts.exhibit.is_some_and(|e| e.restart) {
                robot.memory = None;
            }
            let installing = view
                .parts
                .exhibit
                .map(|e| (e.part, e.remaining))
                .or_else(|| view.parts.frames.and_then(|f| f.installing));
            let detail = camera.filter(|_| {
                installing.is_none()
                    && view.highlight.is_none()
                    && ghost.is_none_or(|(slot, _)| slot != view.slot)
            });
            robot.distant =
                detail.is_some_and(|c| c.distant(view.slot, view.state.center, robot.distant));
            let memory = robot
                .memory
                .get_or_insert_with(|| Memory::settled(&view.state));
            memory.advance(&view.state, seconds);
            let posed = pose::pose(&robot.model, &self.kit, &view.state, &view.parts, memory);
            let highlight = |id| {
                if ghost == Some((view.slot, id)) {
                    Some(self.ghost_material)
                } else if view.highlight == Some(id) {
                    Some(self.highlight_material)
                } else {
                    None
                }
            };
            let paint = robot.paint;
            // A part's material and tint. The displays and highlights keep their own colours.
            let finishes = &mut self.finishes;
            let mut finish = |world: &mut World, id, entry: usize| {
                let part = &self.kit.entries[entry];
                let own = if let Some(material) = highlight(id) {
                    Some(material)
                } else if part.key == "weapon.energy-rifle" {
                    Some(self.indicators.select(
                        view.parts.loads.get(id),
                        view.parts.bullets.unwrap_or(u16::MAX),
                    ))
                } else if part.key == "weapon.laser" {
                    let (heat, locked) = view.parts.loads.get(id).heat();
                    if locked {
                        Some(self.laser_cooling[usize::from((heat / 12) % 2)])
                    } else if heat >= shooter_sim::weapons::LASER_LIMIT / 4 * 3 {
                        Some(self.laser_hot)
                    } else if view.state.since_shot(shooter_sim::Instance {
                        part: id,
                        weapon: shooter_sim::Weapon::Laser,
                    }) < super::weapon::CONTINUOUS_SECONDS
                    {
                        Some(self.laser_active)
                    } else {
                        None
                    }
                } else {
                    None
                };
                own.map_or_else(
                    || {
                        let index = part.material;
                        (
                            finishes.get(world, index, part.rig.is_some(), glow),
                            finishes.tint(index, paint, glow),
                        )
                    },
                    |material| (material, Vec3::ONE),
                )
            };
            let react = |flashes: &mut breakup::Flashes,
                         world: &mut World,
                         id,
                         entry: usize,
                         frame,
                         palette| {
                for hit in view
                    .parts
                    .reactions
                    .iter()
                    .copied()
                    .chain(view.parts.preview)
                    .filter(|h| h.part == id)
                {
                    flashes.react(world, &self.surfaces[entry], frame, palette, hit);
                }
            };
            for (((part, posed_part), (instance, skin)), cycle) in robot
                .model
                .parts
                .iter()
                .zip(&posed.parts)
                .zip(&robot.instances)
                .zip(&robot.cycles)
            {
                let entry = match (posed_part.damaged, part.damaged) {
                    (true, Some(damaged)) => damaged,
                    _ => part.entry,
                };
                if !posed_part.detached {
                    react(
                        &mut self.flashes,
                        world,
                        part.id,
                        entry,
                        posed_part.world_from_local,
                        posed_part.palette.as_deref(),
                    );
                }
                let broken = view
                    .parts
                    .broken_for(part.id)
                    .filter(|_| matches!(part.kind, shooter_sim::robot::Kind::Weapon(_)));
                if let Some(age) = broken
                    && age < breakup::LIFE
                {
                    let center = if part.kind
                        == shooter_sim::robot::Kind::Weapon(shooter_sim::Weapon::RocketLauncher)
                    {
                        Vec3::new(0., 0.11, -0.23)
                    } else {
                        Vec3::Y * 0.16
                    };
                    self.flashes.impact(
                        world,
                        posed_part.world_from_local.transform_point3(center),
                        age,
                    );
                }
                if broken.is_some_and(|age| age >= breakup::LIFE) {
                    for id in
                        std::iter::once(instance).chain(cycle.iter().flat_map(|m| m.ids.iter()))
                    {
                        let mut item = world.instance(*id);
                        item.world_from_local = HIDDEN;
                        world.set_instance(*id, item);
                    }
                    continue;
                }
                if let Some(cycle) = cycle
                    && let Some(mut sample) =
                        super::cycle::sample(part, &view.state, &view.parts, memory)
                {
                    let mut frame = posed_part.world_from_local;
                    if part.kind
                        == shooter_sim::robot::Kind::Weapon(shooter_sim::Weapon::RocketLauncher)
                    {
                        frame = frame
                            * super::model::PART_FROM_GLTF.inverse()
                            * Mat4::from_translation(Vec3::new(0., 0.1, 0.10))
                            * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
                    }
                    if let Some(launch) = &mut sample.launch
                        && !posed_part.detached
                        && broken.is_none()
                    {
                        launch.bore = cycle.launch_frame(launch.age, frame);
                        self.flashes.launch(world, frame, *launch);
                    }
                    // Recessed feeders stay in the chassis even while the arm tracks.
                    let deck = shooter_sim::aim::AimArm::carrying(&robot.build, part.id)
                        .and_then(|arm| arm.elbow)
                        .and_then(|elbow| robot.model.parts.iter().position(|p| p.id == elbow))
                        .filter(|_| !posed_part.detached)
                        .map(|index| {
                            let elbow = &robot.model.parts[index];
                            if let Some(feed) = sample.feed
                                && let Some(base) = elbow.parent
                            {
                                let neutral = posed.parts[base].world_from_local
                                    * robot.model.parts[base].robot_from_local.inverse()
                                    * elbow.robot_from_local;
                                feed.deck(neutral)
                            } else {
                                posed.parts[index].world_from_local
                            }
                        });
                    cycle.draw(
                        world,
                        &self.cycles,
                        &sample,
                        super::cycle::Placement {
                            distant: robot.distant && !posed_part.detached,
                            view: detail,
                            frame,
                            deck,
                            hook: memory
                                .last_hook
                                .filter(|_| view.state.hook.is_some() || memory.hook_for < 0.4)
                                .map(|target| {
                                    let t = if view.state.hook.is_some() {
                                        (memory.hook_for * 60.
                                            / f32::from(shooter_sim::grapple::LAUNCH_TICKS))
                                        .min(1.)
                                    } else {
                                        (1. - memory.hook_for / 0.4).max(0.)
                                    };
                                    let tip =
                                        frame.transform_point3(Vec3::Y * 0.393).lerp(target, t);
                                    if view.parts.exhibit.is_some() && t > 0. {
                                        cable = Some(crate::scene::cable_pose(
                                            frame.transform_point3(Vec3::Y * 0.283),
                                            tip - frame.y_axis.truncate() * 0.06,
                                        ));
                                    }
                                    tip
                                }),
                            highlight: highlight(part.id),
                            damaged: view.parts.worn(part.id),
                        },
                    );
                    if let Some(age) = broken {
                        let inverse = frame.inverse();
                        for (i, id) in cycle.carried() {
                            let mut item = world.instance(id);
                            if item.world_from_local != HIDDEN {
                                item.world_from_local = frame
                                    * breakup::scatter(i, age)
                                    * inverse
                                    * item.world_from_local;
                                world.set_instance(id, item);
                            }
                        }
                    }
                    continue;
                }
                let (material, tint) = finish(world, part.id, entry);
                let mesh = self.meshes[entry].select(
                    robot.distant && !posed_part.detached,
                    view.parts.worn(part.id),
                );
                let placed = Instance {
                    mesh,
                    material,
                    world_from_local: posed_part.world_from_local,
                    skin: *skin,
                };
                let bounds = self.meshes[entry].bounds;
                if let (Some(skin), Some(palette)) = (skin, &posed_part.palette) {
                    // A second mesh sharing the pose can extend beyond this one.
                    let visible = broken.is_some()
                        || detail.is_none_or(|camera| {
                            bounds.pose_visible(placed.world_from_local, palette, camera)
                        })
                        || robot.shells.iter().any(|(host, ..)| host == instance);
                    if let Some(age) = broken {
                        let fragments: Vec<_> = palette
                            .iter()
                            .enumerate()
                            .map(|(i, m)| breakup::scatter(i, age) * *m)
                            .collect();
                        world.set_skin(*skin, &fragments);
                    } else if visible {
                        world.set_skin(*skin, palette);
                    }
                    world.set_instance_visible(*instance, placed, visible, tint);
                } else {
                    bounds.place_tinted(world, *instance, placed, detail, tint);
                }
            }
            for ((instance, world_from_local), attachment) in
                robot.mods.iter().zip(&posed.mods).zip(&robot.model.mods)
            {
                if !posed.parts[attachment.part].detached {
                    react(
                        &mut self.flashes,
                        world,
                        robot.model.parts[attachment.part].id,
                        attachment.entry,
                        *world_from_local,
                        None,
                    );
                }
                let mut placed = world.instance(*instance);
                let owner = robot.model.parts[attachment.part].id;
                let (material, tint) = finish(world, owner, attachment.entry);
                let mesh = self.meshes[attachment.entry];
                placed.mesh = mesh.select(robot.distant, view.parts.worn(owner));
                placed.material = material;
                placed.world_from_local = match view.parts.broken_for(owner) {
                    Some(t) if t >= breakup::LIFE => HIDDEN,
                    Some(t) => *world_from_local * breakup::scatter(29, t),
                    None => *world_from_local,
                };
                mesh.bounds
                    .place_tinted(world, *instance, placed, detail, tint);
            }
            for &(host, shell, owner, levels) in &robot.shells {
                let host = world.instance(host);
                let mut placed = world.instance(shell);
                placed.mesh = levels.select(robot.distant, view.parts.worn(owner));
                placed.world_from_local = host.world_from_local;
                let tint = if host.material == self.highlight_material
                    || host.material == self.ghost_material
                {
                    placed.material = host.material;
                    Vec3::ONE
                } else {
                    let index = self.shell_material;
                    placed.material = finishes.get(world, index, placed.skin.is_some(), glow);
                    finishes.tint(index, paint, glow)
                };
                world.set_instance_visible(shell, placed, true, tint);
            }
            let placement = super::dock::Placement {
                installing,
                view: detail,
                ghost: ghost
                    .filter(|(slot, _)| *slot == view.slot)
                    .map(|(_, id)| id),
                tint: self.finishes.tint(self.shell_material, paint, glow),
            };
            for dock in &mut robot.docks {
                dock.update(world, &posed.parts, &self.dock_meshes, placement);
            }
            if let Some(exhibit) = view.parts.exhibit {
                for muzzle in &posed.muzzles {
                    self.flashes.discharge(
                        world,
                        muzzle,
                        view.state.since_fired,
                        memory.clock,
                        exhibit.ignited,
                    );
                }
            }
            robot.live = live_root(view)
                .filter(|_| {
                    view.parts
                        .frames
                        .is_some_and(|f| f.installing.is_none() && f.build == view.build)
                })
                .map(|root| (root, posed.parts));
            drawn.push(Drawn {
                slot: view.slot,
                label: posed.animation.label(),
                grapple: posed.grapple,
                muzzles: posed.muzzles,
            });
        }
        for (slot, robot) in self.slots.iter_mut().enumerate() {
            let Some(robot) = robot.as_mut().filter(|_| !shown[slot]) else {
                continue;
            };
            robot.live = None;
            robot.hide(world);
        }
        for i in (0..self.releases.len()).rev() {
            let release = &mut self.releases[i];
            let root = views
                .iter()
                .find(|view| view.slot == release.slot)
                .and_then(live_root);
            if !root.is_some_and(|root| {
                let tint = self
                    .finishes
                    .tint(self.shell_material, release.owner.paint, 0);
                release.advance(world, &self.dock_meshes, root, seconds, tint)
            }) {
                Self::remove(world, self.releases.swap_remove(i).owner);
            }
        }
        let live = dashboard.and_then(|(slot, vitals, paired)| {
            let frames = views.iter().find(|view| view.slot == slot)?.parts.frames?;
            let model = &self.slots.get(usize::from(slot))?.as_ref()?.model;
            Some((frames.root(), model.chassis_half, vitals, paired))
        });
        // The match scene supplies its own cables. The stand has no arena.
        if cable.is_some() && self.exhibit_cable.is_none() {
            let mesh = world.add_mesh(&MeshData::shape(render_engine::mesh::Shape::Cuboid(
                Vec3::new(0.009, 0.009, 1.),
            )));
            let material =
                world.add_material(&glowing(Vec3::new(0.18, 0.86, 1.).extend(1.), 4500.));
            self.exhibit_cable = Some(world.add_instance(Instance {
                mesh,
                material,
                world_from_local: HIDDEN,
                skin: None,
            }));
        }
        if let Some(id) = self.exhibit_cable {
            let mut placed = world.instance(id);
            placed.world_from_local = cable.unwrap_or(HIDDEN);
            world.set_instance(id, placed);
        }
        self.flashes.finish(world);
        self.rear.update(world, live);
        Ok(drawn)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use shooter_sim::{Arena, Intent, Session, salvage::Rebuild};

    #[test]
    #[ignore = "requires GPU and robot kits"]
    fn every_weapon_switches_finish_from_health_without_a_hit_event() {
        let mut gpu = crate::gpu::Gpu::offscreen(320, 180).unwrap();
        let world = &mut gpu.world;
        let mut robots = Robots::new(world, crate::robots::load::read().unwrap()).unwrap();
        for weapon in shooter_sim::Weapon::ALL {
            let mut arm = crate::builder::view::TurretDemo::new(weapon).unwrap();
            let mut view = arm.advance(0., 0., 0.);
            let id = view.state.held.part;
            let damaged = [id];
            let mut meshes = |hurt| {
                view.parts.damaged = if hurt { &damaged } else { &[] };
                robots.update(world, &[view], 0.).unwrap();
                let robot = robots.slots[usize::from(view.slot)].as_ref().unwrap();
                let index = robot
                    .model
                    .parts
                    .iter()
                    .position(|part| part.id == id)
                    .unwrap();
                std::iter::once(robot.instances[index].0)
                    .chain(
                        robot.cycles[index]
                            .iter()
                            .flat_map(|cycle| cycle.ids.iter().copied()),
                    )
                    .chain(robot.shells.iter().filter(|s| s.2 == id).map(|s| s.1))
                    .map(|instance| world.instance(instance))
                    .filter(|item| item.world_from_local != HIDDEN)
                    .map(|item| item.mesh)
                    .collect::<Vec<_>>()
            };
            let clean = meshes(false);
            let worn = meshes(true);
            assert_ne!(worn, clean, "{weapon:?}");
            assert_eq!(meshes(false), clean, "{weapon:?}");
        }
    }

    #[test]
    #[ignore = "requires GPU and robot kits"]
    fn storing_a_live_gun_releases_it_then_retires_its_instances() {
        let mut gpu = crate::gpu::Gpu::offscreen(320, 180).unwrap();
        let world = &mut gpu.world;
        let mut robots = Robots::new(world, crate::robots::load::read().unwrap()).unwrap();
        let mut session = Session::new(Arena::greybox()).unwrap();
        session.rebuild(0, shooter_sim::robot::STANDARD).unwrap();
        let mut draw = |robots: &mut Robots, world: &mut World, intent, seconds| {
            session.tick(intent).unwrap();
            let me = session.local();
            let center = Vec3::from(me.center()) * crate::scene::METRES_PER_UNIT;
            let frames = crate::robots::Frames::of_robot(&session.mechanics, 0, center).unwrap();
            let view = RobotView {
                slot: 0,
                build: me.build,
                glow: 0.,
                highlight: None,
                parts: PartStates {
                    frames: Some(&frames),
                    ..Default::default()
                },
                state: RobotState {
                    center,
                    forward: Vec3::Z,
                    velocity: Vec3::ZERO,
                    hook: None,
                    since_fired: f32::INFINITY,
                    fired: me.arsenal.held,
                    held: me.arsenal.held,
                    tube: 0,
                    recent: Default::default(),
                    energy: 1.,
                    swing: None,
                    dead_for: None,
                },
            };
            robots.update(world, &[view], seconds).unwrap();
        };
        draw(&mut robots, world, Intent::IDLE, 0.);
        draw(
            &mut robots,
            world,
            Intent {
                rebuild: Some(Rebuild::Store(PartId(7))),
                ..Intent::IDLE
            },
            0.,
        );
        assert_eq!(robots.releases.len(), 1);
        let id = robots.releases[0].pieces[0].0;
        let start = world.instance(id).world_from_local.w_axis;
        draw(&mut robots, world, Intent::IDLE, 0.53);
        let distance = (world.instance(id).world_from_local.w_axis - start).length();
        assert!((0.25..0.42).contains(&distance), "{distance}");
        draw(&mut robots, world, Intent::IDLE, 0.1);
        assert!(robots.releases.is_empty());
    }

    fn material_changes(world: &mut World) -> (usize, usize) {
        let changes = world.world.mirror_changes(&[]);
        let commands: Vec<serde_json::Value> = serde_json::from_str(&changes.commands).unwrap();
        let count = |op: &str| commands.iter().filter(|c| c["op"] == op).count();
        (count("material"), count("materialColors"))
    }

    #[test]
    fn salvage_and_fighters_upload_each_finish_they_show_once() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        let mut robots = Robots::new(&mut world, crate::robots::load::read().unwrap()).unwrap();
        world.world.mirror_changes(&[]);
        let laser = (1, "weapon.laser", Vec3::ZERO, false);
        let rifle = (2, "weapon.energy-rifle", Vec3::X, false);
        let second = (3, "weapon.laser", Vec3::Z, false);
        for (items, uploads) in [
            (&[laser, second][..], 1),
            (&[laser, rifle][..], 1),
            (&[][..], 0),
            (&[rifle, second][..], 0),
        ] {
            robots.salvage(&mut world, items);
            assert_eq!(robots.salvage.len(), items.len());
            assert_eq!(material_changes(&mut world), (uploads, 0));
        }
        // A second fighter of a build brings nothing new, and neither does a second hit.
        let mut view = standing(LOADOUTS[0].1);
        robots.update(&mut world, &[view], 0.).unwrap();
        assert!(material_changes(&mut world).0 > 0);
        let second = RobotView { slot: 2, ..view };
        robots.update(&mut world, &[view, second], 0.).unwrap();
        assert_eq!(material_changes(&mut world), (0, 0));
        for first in [true, false] {
            view.glow = 1.;
            robots.update(&mut world, &[view, second], 0.).unwrap();
            assert_eq!(material_changes(&mut world).0 > 0, first);
            view.glow = 0.;
            robots.update(&mut world, &[view, second], 0.).unwrap();
            assert_eq!(material_changes(&mut world), (0, 0));
        }
    }

    fn standing(build: Assembly) -> RobotView<'static> {
        RobotView {
            slot: 1,
            build,
            state: RobotState {
                center: Vec3::Y,
                forward: Vec3::Z,
                velocity: Vec3::ZERO,
                hook: None,
                since_fired: f32::INFINITY,
                fired: shooter_sim::Instance::default(),
                tube: 0,
                recent: pose::Recent::NONE,
                held: shooter_sim::robot::BETA
                    .weapons(&build)
                    .next()
                    .unwrap_or_default(),
                energy: 1.0,
                swing: None,
                dead_for: None,
            },
            glow: 0.0,
            parts: PartStates::default(),
            highlight: None,
        }
    }

    fn distant_camera() -> detail::View {
        detail::View::new(
            Vec3::ZERO,
            crate::camera::View {
                offset: -Vec3::Z * 30.,
                forward: Vec3::Z,
                fov: 1.,
            },
            720.,
            Some(0),
        )
    }

    #[test]
    fn offscreen_guns_and_connectors_stop_sending_rows_until_the_camera_turns_back() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        world.world.set_mirror_cell(f32::INFINITY);
        let mut robots = Robots::new(&mut world, crate::robots::load::read().unwrap()).unwrap();
        let mut view = standing(LOADOUTS[0].1);
        let mut draw = |camera, x, hook| {
            view.state.center.x = x;
            view.state.hook = hook;
            robots
                .update_with_ghost(&mut world, &[view], 0.5, None, None, Some(camera))
                .unwrap();
            let updates = world.world.mirror_changes(&[]);
            (updates.work.rows, world.world.mirror_batches())
        };
        let camera = distant_camera().with_culling(1.);
        let (_, shown) = draw(camera, 0., None);
        let (moving, _) = draw(camera, 1., None);
        let (_, hidden) = draw(camera, 60., None);
        let (away, _) = draw(camera, 61., None);
        assert!(away * 2 < moving, "{away} offscreen rows of {moving}");
        assert!(hidden < shown);
        // A flying magnet can be visible even when the launcher is not.
        draw(camera, 61., Some(Vec3::ZERO)); // Launch starts at the offscreen muzzle.
        assert!(draw(camera, 61., Some(Vec3::ZERO)).1 > hidden);
        draw(camera, 61., None); // Start retracting.
        assert_eq!(draw(camera, 0., None).1, shown);
        assert_eq!(draw(camera, 60., None).1, hidden);
        // Behind the camera the dock uses three full-size pieces. All
        // three must stay out of the mirror just like the locked mesh.
        let reversed = detail::View::new(
            Vec3::ZERO,
            crate::camera::View {
                offset: -Vec3::Z * 30.,
                forward: -Vec3::Z,
                fov: 1.,
            },
            720.,
            Some(0),
        )
        .with_culling(1.);
        assert_eq!(draw(reversed, 0., None).1, hidden);
        // Restore offscreen casters when switching to a preset with shadows.
        let everything = draw(distant_camera(), 0., None).1;
        assert!(everything >= shown);
        assert_eq!(draw(distant_camera(), 60., None).1, everything);
    }

    #[test]
    fn offscreen_limbs_skip_joint_uploads_and_reappear_on_return() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        world.world.set_mirror_cell(f32::INFINITY);
        let mut robots = Robots::new(&mut world, crate::robots::load::read().unwrap()).unwrap();
        let mut view = standing(LOADOUTS[0].1);
        let camera = distant_camera().with_culling(1.);
        let mut draw = |x| {
            view.state.center.x = x;
            robots
                .update_with_ghost(&mut world, &[view], 1. / 60., None, None, Some(camera))
                .unwrap();
            let work = world.world.mirror_changes(&[]).work;
            (work.skin_bytes, world.world.mirror_batches())
        };
        let (initial, shown) = draw(0.);
        assert!(initial > 0);
        let (sent, hidden) = draw(60.);
        assert_eq!(sent, 0);
        assert!(hidden < shown);
        assert_eq!(draw(61.), (0, hidden));
        assert_eq!(draw(1.).1, shown);
    }

    #[test]
    fn loose_weapons_share_their_floor_pose_and_restore_detail_for_claims() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        let mut robots = Robots::new(&mut world, crate::robots::load::read().unwrap()).unwrap();
        let items = [
            (1, "weapon.laser", Vec3::X, false),
            (2, "weapon.shotgun", Vec3::ZERO, false),
        ];
        robots.salvage(&mut world, &items);
        let laser = robots.salvage[0].1;
        let shotgun = &robots.loose[&2];
        let parts: Vec<_> = shotgun
            .ids
            .iter()
            .map(|&id| (id, world.instance(id)))
            .collect();
        let original = world.instance(laser);
        robots.salvage_in_view(&mut world, &items, Some(distant_camera()));
        assert_ne!(world.instance(laser).mesh, original.mesh);
        assert!(
            parts
                .iter()
                .any(|(id, before)| world.instance(*id).mesh != before.mesh)
        );
        for (id, before) in &parts {
            assert_eq!(
                world.instance(*id).world_from_local,
                before.world_from_local
            );
        }
        let lit = items.map(|(id, key, at, _)| (id, key, at, true));
        robots.salvage_in_view(&mut world, &lit, Some(distant_camera()));
        assert_eq!(world.instance(laser).mesh, original.mesh);
        assert_eq!(world.instance(laser).skin, original.skin);
        assert!(robots.outline.meshes.contains_key(&original.mesh));
        for (id, before) in parts {
            assert_eq!(world.instance(id).mesh, before.mesh);
        }
        robots.salvage_in_view(&mut world, &items, Some(distant_camera()));
        robots.salvage(&mut world, &[]);
        assert!(robots.distant_items.is_empty());
    }

    #[test]
    fn grappling_only_promotes_the_magnet_until_it_returns() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        let mut robots = Robots::new(&mut world, crate::robots::load::read().unwrap()).unwrap();
        let mut view = standing(LOADOUTS[0].1);
        let meshes = |robots: &Robots, world: &World, key| {
            let robot = robots.slots[1].as_ref().unwrap();
            let index = robot.model.parts.iter().position(|p| p.key == key).unwrap();
            robot.cycles[index]
                .as_ref()
                .unwrap()
                .ids
                .iter()
                .map(|&id| world.instance(id).mesh)
                .collect::<Vec<_>>()
        };
        let mut draw = |view, dt| {
            robots
                .update_with_ghost(&mut world, &[view], dt, None, None, Some(distant_camera()))
                .unwrap();
            (
                meshes(&robots, &world, "weapon.shotgun"),
                meshes(&robots, &world, "weapon.grapple-hook"),
            )
        };
        let resting = draw(view, 0.);
        view.state.hook = Some(Vec3::NEG_Z * 28.);
        let flying = draw(view, 0.1);
        assert_eq!(flying.0, resting.0);
        assert_ne!(flying.1, resting.1);
        assert!(flying.1.iter().zip(&resting.1).any(|(a, b)| a == b));
        view.state.hook = None;
        assert_eq!(draw(view, 0.1), flying);
        assert_eq!(draw(view, 0.6), resting);
    }

    #[test]
    fn shoulder_view_reduces_local_connectors_and_aim_restores_them() {
        use crate::camera::{Follow, Precision};
        let mut world = World::engine(render_engine::world::World::mirrored());
        let mut robots = Robots::new(&mut world, crate::robots::load::read().unwrap()).unwrap();
        let mut follow = Follow::default();
        let mut aim = Precision::default();
        let height = 780. * crate::prefs::Graphics::Potato.render_scale();
        for (name, build) in LOADOUTS {
            let view = standing(build);
            let pivot = view.state.center;
            let eye = follow.shoulder(None, pivot, Vec3::Z, 0.);
            let mut draw = |zoom| {
                aim.update(zoom, 1.);
                let camera = follow.combat_view(eye - pivot, Vec3::Z, aim);
                let detail = detail::View::new(pivot, camera, height, Some(view.slot));
                robots
                    .update_with_ghost(&mut world, &[view], 0., None, None, Some(detail))
                    .unwrap();
                let robot = robots.slots[1].as_ref().unwrap();
                assert!(!robot.distant);
                robot
                    .docks
                    .iter()
                    .filter(|dock| dock.instances().count() == 1)
                    .count()
            };
            assert!(draw(false) > 0, "{name} at shoulder distance");
            assert_eq!(draw(true), 0, "{name} at full zoom");
            assert!(draw(false) > 0, "{name} after zooming out");
        }
    }

    #[test]
    fn match_switches_meshes_in_place_and_workshop_restores_them() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        let mut robots = Robots::new(&mut world, crate::robots::load::read().unwrap()).unwrap();
        let view = standing(LOADOUTS[0].1);
        robots.update(&mut world, &[view], 0.).unwrap();
        let robot = robots.slots[1].as_ref().unwrap();
        let dock_parts = |robots: &Robots, world: &World| {
            robots.slots[1].as_ref().unwrap().docks[0]
                .instances()
                .map(|id| world.instance(id).mesh)
                .collect::<Vec<_>>()
        };
        let pieces = dock_parts(&robots, &world);
        assert_eq!(pieces.len(), 3);
        let mut ids = vec![robot.docks[0].instances().next().unwrap()];
        for (part, (id, _)) in robot.model.parts.iter().zip(&robot.instances) {
            let key = &robots.kit.entries[part.entry].key;
            if key.starts_with("robot.chassis.")
                || key == "robot.leg"
                || key == "weapon.energy-rifle"
            {
                ids.push(*id);
            }
        }
        assert_eq!(ids.len(), 5);
        let before: Vec<_> = ids.iter().map(|&id| world.instance(id)).collect();
        let camera = distant_camera();
        robots
            .update_with_ghost(&mut world, &[view], 0., None, None, Some(camera))
            .unwrap();
        assert_eq!(dock_parts(&robots, &world), [robots.dock_meshes.locked]);
        for (&id, full) in ids.iter().zip(&before) {
            let far = world.instance(id);
            assert_ne!(far.mesh, full.mesh);
            assert_eq!(far.skin, full.skin);
            assert_eq!(far.material, full.material);
            assert_eq!(far.world_from_local, full.world_from_local);
        }
        robots.update(&mut world, &[view], 0.).unwrap();
        assert_eq!(dock_parts(&robots, &world), pieces);
        for (&id, full) in ids.iter().zip(before) {
            assert_eq!(world.instance(id).mesh, full.mesh);
        }
    }

    #[test]
    fn paint_batches_by_brightness_and_keeps_each_fighters_colour() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        let mut robots = Robots::new(&mut world, crate::robots::load::read().unwrap()).unwrap();
        let mut views = [standing(LOADOUTS[0].1); 2];
        views[1].slot = 2;
        for (first, second) in [(0., 0.), (1., 0.), (0.5, 0.5), (0., 0.)] {
            views[0].glow = first;
            views[1].glow = second;
            robots.update(&mut world, &views, 0.).unwrap();
            let a = robots.slots[1].as_ref().unwrap();
            let b = robots.slots[2].as_ref().unwrap();
            // Whether each kind was seen: glowing, skinned and painted parts, and those that are not.
            let mut seen = [[false; 2]; 3];
            for (i, part) in a.model.parts.iter().enumerate() {
                let entry = &robots.kit.entries[part.entry];
                // The rifle shows its magazine, and the animated weapons have their own copies.
                if entry.key == "weapon.energy-rifle" || a.cycles[i].is_some() {
                    continue;
                }
                let emits = robots.finishes.sources[entry.material].emissive != Vec3::ZERO;
                let painted = robots.finishes.painted[entry.material];
                for (kind, is) in [emits, entry.rig.is_some(), painted]
                    .into_iter()
                    .enumerate()
                {
                    seen[kind][usize::from(is)] = true;
                }
                let [left, right] = [a, b].map(|r| world.rendered_instance(r.instances[i].0));
                assert_eq!(
                    left.material == right.material,
                    !emits || first == second,
                    "{}",
                    entry.key
                );
                for (instance, view) in [(left, views[0]), (right, views[1])] {
                    let flash = Vec3::ONE.lerp(Vec3::new(1., 0.45, 0.35), view.glow);
                    let paint = if painted {
                        colourway(view.slot)
                    } else {
                        Vec3::ONE
                    };
                    assert_eq!(instance.appearance.tint, paint * flash, "{}", entry.key);
                }
            }
            assert_eq!(seen, [[true; 2]; 3]);
        }
    }

    #[test]
    fn repair_and_workshop_override_rigid_paint_until_deselected() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        let mut robots = Robots::new(&mut world, crate::robots::load::read().unwrap()).unwrap();
        let mut view = standing(LOADOUTS[0].1);
        view.glow = 1.;
        robots.update(&mut world, &[view], 0.).unwrap();
        let robot = robots.slots[1].as_ref().unwrap();
        let (part, &(instance, _)) = robot
            .model
            .parts
            .iter()
            .zip(&robot.instances)
            .find(|(part, _)| {
                robots.kit.entries[part.entry]
                    .key
                    .starts_with("robot.chassis.")
            })
            .unwrap();
        let id = part.id;
        let original = world.rendered_instance(instance);
        view.highlight = Some(id);
        for (ghost, material) in [
            (None, robots.highlight_material),
            (Some((view.slot, id)), robots.ghost_material),
        ] {
            robots
                .update_with_ghost(&mut world, &[view], 0., ghost, None, None)
                .unwrap();
            assert_eq!(world.instance(instance).material, material);
            assert_eq!(world.rendered_instance(instance).appearance.tint, Vec3::ONE);
        }
        view.highlight = None;
        robots.update(&mut world, &[view], 0.).unwrap();
        let restored = world.rendered_instance(instance);
        assert_eq!(restored.material, original.material);
        assert_eq!(restored.appearance.tint, original.appearance.tint);
    }

    #[test]
    fn rigid_docks_batch_across_fighters_and_flash_independently() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        let mut robots = Robots::new(&mut world, crate::robots::load::read().unwrap()).unwrap();
        let mut views = [standing(LOADOUTS[0].1); 2];
        views[1].slot = 2;
        for glow in [0., 1., 0.] {
            views[0].glow = glow;
            robots.update(&mut world, &views, 0.).unwrap();
            let [a, b] = [1, 2].map(|slot| {
                let robot = robots.slots[slot].as_ref().unwrap();
                let dock = world.rendered_instance(robot.docks[0].instances().next().unwrap());
                let leg = robot
                    .instances
                    .iter()
                    .find(|(_, skin)| skin.is_some())
                    .unwrap()
                    .0;
                let leg = world.rendered_instance(leg);
                assert_ne!(dock.material, leg.material);
                assert_eq!(leg.appearance.tint, dock.appearance.tint);
                dock
            });
            assert_eq!(a.material, b.material);
            assert_eq!(
                a.appearance.tint,
                colourway(1) * Vec3::ONE.lerp(Vec3::new(1., 0.45, 0.35), glow)
            );
            assert_eq!(b.appearance.tint, colourway(2));
        }
    }

    /// Every fighter's legs, and everything else that bends, is one draw a mesh and finish.
    #[test]
    fn a_full_match_draws_each_posed_part_once() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        world.world.set_mirror_cell(f32::INFINITY);
        let mut robots = Robots::new(&mut world, crate::robots::load::read().unwrap()).unwrap();
        let mut batches = |fighters: u8| {
            let views: Vec<_> = (0..fighters)
                .map(|slot| RobotView {
                    slot,
                    ..standing(LOADOUTS[0].1)
                })
                .collect();
            robots.update(&mut world, &views, 0.).unwrap();
            world.world.mirror_changes(&[]);
            world.world.mirror_batches()
        };
        let one = batches(1);
        assert_eq!(batches(12), one);
    }
}
