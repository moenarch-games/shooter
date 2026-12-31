//! The client's meshes, materials, instances and effects on render-engine.

mod texture;
pub use texture::TextureUpload;

use render_engine::glam::{Mat4, UVec2, Vec2, Vec3, Vec4};
pub use render_engine::material::AlphaMode;
use render_engine::material::{TextureData, UvChannel};
use render_engine::mesh::MeshData;
use render_engine::particles::{Emitter, Flipbook, ParticleTexture, TextureMapping};
use render_engine::world as engine;

/// A mesh in a [`World`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MeshId(u32);

/// A texture in a [`World`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TextureId(u32);

/// A material in a [`World`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MaterialId(u32);

/// A particle emitter in a [`World`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EmitterId(u32);

/// A picture of `grid` frames across and down that particles of a [`World`] play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sheet {
    pub(crate) id: u32,
    pub(crate) grid: UVec2,
    pub(crate) frames: u32,
}

/// A joint palette in a [`World`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SkinId(u32);

/// A retained client instance, including while outside the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InstanceId(u32);

/// A rectangle drawn over the frame (render-engine's `OverlayQuad` under the client's texture
/// handle): pixels of the frame's layout size from its top-left corner, a linear colour with
/// straight alpha, corners rounded to `corner_radius` pixels, and optionally a part of a texture
/// tinted by the colour.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OverlayQuad {
    pub position: Vec2,
    pub size: Vec2,
    pub color: Vec4,
    pub corner_radius: f32,
    pub image: Option<OverlayImage>,
}

/// The part of a texture an [`OverlayQuad`] shows, in normalised texture coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayImage {
    pub texture: TextureId,
    pub uv_min: Vec2,
    pub uv_max: Vec2,
}

/// One drawn copy of a mesh (render-engine's `Instance`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instance {
    pub mesh: MeshId,
    pub material: MaterialId,
    /// Model matrix; a negative determinant (mirroring) flips the winding.
    pub world_from_local: Mat4,
    /// The joint palette of a skinned mesh, in the mesh's local space.
    pub skin: Option<SkinId>,
}

/// A metallic-roughness material (render-engine's `StandardMaterial`, with the client's
/// texture handles).
#[derive(Clone, Copy, Debug)]
pub struct StandardMaterial {
    pub base_color: Vec4,
    pub base_color_texture: Option<TextureId>,
    /// Emitted radiance in cd/m² (exposed like the rest).
    pub emissive: Vec3,
    pub emissive_texture: Option<TextureId>,
    pub metallic: f32,
    pub perceptual_roughness: f32,
    /// Metallic in blue, roughness in green.
    pub metallic_roughness_texture: Option<TextureId>,
    pub reflectance: f32,
    pub normal_map_texture: Option<TextureId>,
    pub occlusion_texture: Option<TextureId>,
    pub alpha_mode: AlphaMode,
    pub blend_shadow_alpha_cutoff: f32,
    pub double_sided: bool,
    pub unlit: bool,
    /// The colour and relief baked for the mesh, on its second set of texture coordinates. Takes
    /// the place of the base colour texture and the normal map.
    pub baked: Option<[TextureId; 2]>,
}

impl Default for StandardMaterial {
    fn default() -> Self {
        let engine = render_engine::material::StandardMaterial::default();
        Self {
            base_color: engine.base_color,
            base_color_texture: None,
            emissive: engine.emissive,
            emissive_texture: None,
            metallic: engine.metallic,
            perceptual_roughness: engine.perceptual_roughness,
            metallic_roughness_texture: None,
            reflectance: engine.reflectance,
            normal_map_texture: None,
            occlusion_texture: None,
            alpha_mode: engine.alpha_mode,
            blend_shadow_alpha_cutoff: engine.blend_shadow_alpha_cutoff,
            double_sided: engine.double_sided,
            unlit: engine.unlit,
            baked: None,
        }
    }
}

impl StandardMaterial {
    /// An untextured material of `base_color`.
    #[must_use]
    pub fn color(base_color: Vec3) -> Self {
        Self {
            base_color: base_color.extend(1.0),
            ..Self::default()
        }
    }
}

/// Values under stable `u32` keys, freed keys reused.
struct Slab<T> {
    items: Vec<Option<T>>,
    free: Vec<u32>,
}

impl<T> Default for Slab<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            free: Vec::new(),
        }
    }
}

impl<T> Slab<T> {
    pub(crate) fn insert(&mut self, value: T) -> u32 {
        if let Some(key) = self.free.pop() {
            self.items[key as usize] = Some(value);
            key
        } else {
            self.items.push(Some(value));
            u32::try_from(self.items.len() - 1).expect("fewer than 2^32 items")
        }
    }

    pub(crate) fn remove(&mut self, key: u32) -> Option<T> {
        let value = self.items.get_mut(key as usize)?.take();
        if value.is_some() {
            self.free.push(key);
        }
        value
    }

    pub(crate) fn get(&self, key: u32) -> Option<&T> {
        self.items.get(key as usize)?.as_ref()
    }

    pub(crate) fn get_mut(&mut self, key: u32) -> Option<&mut T> {
        self.items.get_mut(key as usize)?.as_mut()
    }
}

/// render-engine's world under the client's handles.
pub struct World {
    pub(crate) world: engine::World,
    /// Resource payloads already sent before the frame's draw.
    #[cfg(target_arch = "wasm32")]
    pub(crate) pending_upload_bytes: usize,
    #[cfg(target_arch = "wasm32")]
    pub(crate) pending_mesh_batches: usize,
    meshes: Slab<(engine::MeshId, engine::ShadowCasting)>,
    textures: Slab<engine::TextureId>,
    materials: Slab<engine::MaterialId>,
    /// Sticky like the renderer's pipeline cache, even after a material is removed.
    pub(crate) has_double_sided_blend: bool,
    emitters: Slab<engine::EmitterId>,
    sheets: Slab<engine::TextureId>,
    skins: Slab<engine::SkinId>,
    /// While set, what is placed is kept but not drawn: the local robot in first person.
    pub(crate) unseen: bool,
    /// The client's instance beside render-engine's, for [`World::instance`].
    instances: Slab<(Option<engine::InstanceId>, Instance)>,
}

impl World {
    fn texture(&self, id: Option<TextureId>) -> Option<engine::TextureId> {
        id.and_then(|id| self.textures.get(id.0).copied())
    }

    fn material(&mut self, m: &StandardMaterial) -> render_engine::material::StandardMaterial {
        self.has_double_sided_blend |= m.double_sided && m.alpha_mode == AlphaMode::Blend;
        let baked = m.baked.map(|maps| maps.map(|id| self.texture(Some(id))));
        let channel = if baked.is_some() {
            UvChannel::Uv1
        } else {
            UvChannel::Uv0
        };
        let [color, normal] = baked.unwrap_or([
            self.texture(m.base_color_texture),
            self.texture(m.normal_map_texture),
        ]);
        render_engine::material::StandardMaterial {
            base_color: m.base_color,
            base_color_texture: color,
            base_color_channel: channel,
            emissive: m.emissive,
            emissive_texture: self.texture(m.emissive_texture),
            metallic: m.metallic,
            perceptual_roughness: m.perceptual_roughness,
            metallic_roughness_texture: self.texture(m.metallic_roughness_texture),
            reflectance: m.reflectance,
            normal_map_texture: normal,
            normal_map_channel: channel,
            occlusion_texture: self.texture(m.occlusion_texture),
            alpha_mode: m.alpha_mode,
            blend_shadow_alpha_cutoff: m.blend_shadow_alpha_cutoff,
            double_sided: m.double_sided,
            unlit: m.unlit,
            ..Default::default()
        }
    }

    fn engine_instance(&self, instance: Instance) -> engine::Instance {
        let &(mesh, shadow) = self
            .meshes
            .get(instance.mesh.0)
            .expect("instance of a removed mesh");
        engine::Instance {
            mesh,
            material: *self
                .materials
                .get(instance.material.0)
                .expect("instance of a removed material"),
            world_from_local: instance.world_from_local,
            skin: instance
                .skin
                .map(|skin| *self.skins.get(skin.0).expect("instance of a removed skin")),
            shadow,
            appearance: Default::default(),
            previous_world_from_local: None,
        }
    }
}

impl World {
    pub(crate) fn engine(world: engine::World) -> Self {
        Self {
            world,
            #[cfg(target_arch = "wasm32")]
            pending_upload_bytes: 0,
            #[cfg(target_arch = "wasm32")]
            pending_mesh_batches: 0,
            meshes: Slab::default(),
            textures: Slab::default(),
            materials: Slab::default(),
            has_double_sided_blend: false,
            emitters: Slab::default(),
            sheets: Slab::default(),
            skins: Slab::default(),
            unseen: false,
            instances: Slab::default(),
        }
    }

    pub fn add_mesh(&mut self, mesh: &MeshData) -> MeshId {
        self.add_mesh_with_shadows(mesh, engine::ShadowCasting::ALL)
    }

    /// Light and surface effects never occlude the light, even at full opacity.
    pub(crate) fn add_shadowless_mesh(&mut self, mesh: &MeshData) -> MeshId {
        self.add_mesh_with_shadows(mesh, engine::ShadowCasting::NONE)
    }

    /// A mesh whose sun shadow a simpler one of the same place casts.
    pub(crate) fn add_mesh_with_shadow_of(&mut self, mesh: &MeshData, shadow: &MeshData) -> MeshId {
        let caster = self.world.add_mesh(shadow);
        self.add_mesh_with_shadows(mesh, engine::ShadowCasting::proxy(caster))
    }

    /// Update a fixed mesh without resending its indices, UVs and other static attributes.
    pub(crate) fn set_mesh_positions_normals(
        &mut self,
        mesh: MeshId,
        positions: &[Vec3],
        normals: &[Vec3],
    ) {
        let &(id, _) = self.meshes.get(mesh.0).expect("updating a removed mesh");
        self.world
            .set_mesh_positions_normals(id, positions, normals);
    }

    fn add_mesh_with_shadows(&mut self, mesh: &MeshData, shadow: engine::ShadowCasting) -> MeshId {
        let id = self.world.add_mesh(mesh);
        MeshId(self.meshes.insert((id, shadow)))
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn mirror_texture(&self, id: TextureId) -> Option<u32> {
        self.world.mirror_texture_id(*self.textures.get(id.0)?)
    }

    /// Both kits can arrive before the first frame. In a mirrored world, flush
    /// each texture in order instead of growing a single staging buffer to fit
    /// all mip chains. WASM linear memory cannot shrink after the draw.
    pub(crate) fn upload_textures(
        &mut self,
        images: impl Iterator<Item = TextureUpload>,
    ) -> Result<Vec<TextureId>, String> {
        images
            .map(|mut image| {
                #[cfg(target_arch = "wasm32")]
                if self.world.is_mirrored()
                    && let TextureUpload::Worker {
                        width,
                        height,
                        levels,
                        srgb,
                    } = image
                {
                    let (id, serial) = self.world.reserve_mirror_texture();
                    crate::gpu::webgl::import_texture(serial, width, height, srgb, levels)
                        .map_err(crate::gpu::webgl::error)?;
                    return Ok(TextureId(self.textures.insert(id)));
                }
                let id = self.add_texture(image.pixels());
                self.flush_uploads()?;
                Ok(id)
            })
            .collect()
    }

    /// Bound the mirror's temporary Wasm buffer between groups of large assets.
    pub(crate) fn flush_meshes(&mut self) -> Result<(), String> {
        self.flush_uploads()?;
        #[cfg(target_arch = "wasm32")]
        if self.world.is_mirrored() {
            self.pending_mesh_batches += 1;
        }
        Ok(())
    }

    fn flush_uploads(&mut self) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        if self.world.is_mirrored() {
            let changes = self.world.mirror_changes(&[]);
            crate::gpu::webgl::upload(&changes.commands, &changes.data.contiguous())
                .map_err(crate::gpu::webgl::error)?;
            self.pending_upload_bytes += changes.commands.len() + changes.data.len();
        }
        Ok(())
    }

    pub fn add_texture(&mut self, texture: &TextureData) -> TextureId {
        let id = self.world.add_texture(texture);
        TextureId(self.textures.insert(id))
    }

    /// Overwrites a `size` region of `texture`'s level 0 at `origin` with tightly packed
    /// `pixels` in its format (a glyph added to the UI's atlas).
    pub fn write_texture(
        &mut self,
        texture: TextureId,
        origin: (u32, u32),
        size: (u32, u32),
        pixels: &[u8],
    ) {
        if let Some(id) = self.textures.get(texture.0).copied() {
            self.world.write_texture(id, origin, size, pixels);
        }
    }

    /// The overlay as render-engine draws it: the client's quads with their textures as
    /// render-engine's.
    pub(crate) fn engine_overlay(
        &self,
        quads: &[OverlayQuad],
    ) -> Vec<render_engine::scene::OverlayQuad> {
        quads
            .iter()
            .map(|q| render_engine::scene::OverlayQuad {
                position: q.position,
                size: q.size,
                color: q.color,
                corner_radius: q.corner_radius,
                image: q.image.and_then(|image| {
                    Some(render_engine::scene::OverlayImage {
                        texture: self.textures.get(image.texture.0).copied()?,
                        uv_min: image.uv_min,
                        uv_max: image.uv_max,
                    })
                }),
            })
            .collect()
    }

    pub fn add_material(&mut self, material: &StandardMaterial) -> MaterialId {
        let converted = self.material(material);
        let id = self.world.add_material(&converted);
        MaterialId(self.materials.insert(id))
    }

    pub fn set_material(&mut self, id: MaterialId, material: &StandardMaterial) {
        let converted = self.material(material);
        let engine_id = *self
            .materials
            .get(id.0)
            .expect("set_material on a removed material");
        self.world.set_material(engine_id, &converted);
    }

    /// Change the tint and glow while keeping the material's maps and shading.
    pub fn set_material_colors(&mut self, id: MaterialId, base_color: Vec4, emissive: Vec3) {
        let engine_id = *self
            .materials
            .get(id.0)
            .expect("set_material_colors on a removed material");
        self.world
            .set_material_colors(engine_id, base_color, emissive);
    }

    pub fn remove_material(&mut self, id: MaterialId) {
        if let Some(engine_id) = self.materials.remove(id.0) {
            self.world.remove_material(engine_id);
        }
    }

    pub fn add_skin(&mut self, joints: &[Mat4]) -> SkinId {
        let id = self.world.add_skin(joints);
        SkinId(self.skins.insert(id))
    }

    pub fn set_skin(&mut self, id: SkinId, joints: &[Mat4]) {
        let engine_id = *self.skins.get(id.0).expect("set_skin on a removed skin");
        self.world.set_skin(engine_id, joints);
    }

    pub fn remove_skin(&mut self, id: SkinId) {
        if let Some(engine_id) = self.skins.remove(id.0) {
            self.world.remove_skin(engine_id);
        }
    }

    pub fn add_instance(&mut self, instance: Instance) -> InstanceId {
        let id = self.world.add_instance(self.engine_instance(instance));
        InstanceId(self.instances.insert((Some(id), instance)))
    }

    pub fn set_instance(&mut self, id: InstanceId, instance: Instance) {
        self.set_instance_visible(id, instance, true, Vec3::ONE);
    }

    /// Keep the latest client pose even when no render pass needs this copy.
    pub(crate) fn set_instance_visible(
        &mut self,
        id: InstanceId,
        instance: Instance,
        visible: bool,
        tint: Vec3,
    ) {
        let converted = (visible && !self.unseen).then(|| {
            let mut placed = self.engine_instance(instance);
            placed.appearance.tint = tint;
            placed
        });
        let slot = self
            .instances
            .get_mut(id.0)
            .expect("set_instance on a removed instance");
        slot.1 = instance;
        match (slot.0, converted) {
            (Some(key), Some(pose)) => self.world.set_instance(key, pose),
            (None, Some(pose)) => slot.0 = Some(self.world.add_instance(pose)),
            (Some(key), None) => {
                self.world.remove_instance(key);
                slot.0 = None;
            }
            (None, None) => {}
        }
    }

    #[cfg(test)]
    pub(crate) fn rendered_instance(&self, id: InstanceId) -> engine::Instance {
        self.world
            .instance(self.instances.get(id.0).unwrap().0.expect("visible"))
    }

    #[cfg(test)]
    pub(crate) fn is_drawn(&self, id: InstanceId) -> bool {
        self.instances.get(id.0).unwrap().0.is_some()
    }

    #[cfg(test)]
    pub(crate) fn casts_shadow(&self, id: InstanceId) -> bool {
        self.rendered_instance(id).shadow.casts
    }

    /// The instance as last added or set.
    #[must_use]
    pub fn instance(&self, id: InstanceId) -> Instance {
        self.instances
            .get(id.0)
            .expect("instance of a removed instance")
            .1
    }

    pub fn remove_instance(&mut self, id: InstanceId) {
        if let Some((Some(engine_id), _)) = self.instances.remove(id.0) {
            self.world.remove_instance(engine_id);
        }
    }

    pub fn add_emitter(&mut self, emitter: &Emitter) -> EmitterId {
        self.emitter(emitter, None, None)
    }

    /// `picture` as the frames of a [`Self::add_played_emitter`], `grid` of them across and down.
    pub(crate) fn add_sheet(&mut self, picture: &TextureData, grid: UVec2) -> Sheet {
        let frames = grid.x * grid.y;
        #[cfg(target_arch = "wasm32")]
        if self.world.is_mirrored() {
            let id = crate::gpu::webgl::sheet(picture);
            return Sheet { id, grid, frames };
        }
        let id = self.world.add_texture(picture);
        let id = self.sheets.insert(id);
        Sheet { id, grid, frames }
    }

    /// As [`Self::add_emitter`], each particle playing `sheet` once over its life.
    pub(crate) fn add_played_emitter(&mut self, emitter: &Emitter, sheet: Sheet) -> EmitterId {
        self.emitter(emitter, None, Some(sheet))
    }

    /// As [`Self::add_emitter`], each particle as thick as `sprite` (a square of alphas) says:
    /// smoke and fire have no edge.
    pub(crate) fn add_soft_emitter(&mut self, emitter: &Emitter, sprite: &[u8]) -> EmitterId {
        self.emitter(emitter, Some(sprite), None)
    }

    fn emitter(
        &mut self,
        emitter: &Emitter,
        sprite: Option<&[u8]>,
        sheet: Option<Sheet>,
    ) -> EmitterId {
        #[cfg(target_arch = "wasm32")]
        if self.world.is_mirrored() {
            return EmitterId(crate::gpu::webgl::emitter(emitter, sprite, sheet));
        }
        let texture = sprite.map(|alphas| {
            let edge = alphas.len().isqrt();
            let texture = self.world.add_texture(&TextureData {
                width: u32::try_from(edge).expect("small sprite"),
                height: u32::try_from(edge).expect("small sprite"),
                format: render_engine::wgpu::TextureFormat::Rgba8Unorm,
                levels: vec![alphas.iter().flat_map(|a| [*a; 4]).collect()],
                sampler: render_engine::material::Sampler::default(),
            });
            ParticleTexture {
                texture,
                mapping: TextureMapping::ModulateOpacityFromR,
                flipbook: None,
            }
        });
        let played = sheet.map(|sheet| ParticleTexture {
            texture: *self.sheets.get(sheet.id).expect("a sheet of this world"),
            mapping: TextureMapping::Modulate,
            flipbook: Some(Flipbook {
                grid: sheet.grid,
                frames: sheet.frames,
            }),
        });
        let emitter = &Emitter {
            texture: texture.or(played).or(emitter.texture),
            ..emitter.clone()
        };
        let id = self.world.add_emitter(emitter);
        EmitterId(self.emitters.insert(id))
    }

    /// `count` particles spawned at `world_from_emitter` in the next particle step.
    pub fn burst(&mut self, id: EmitterId, count: u32, world_from_emitter: Mat4) {
        #[cfg(target_arch = "wasm32")]
        if self.world.is_mirrored() {
            crate::gpu::webgl::burst(id.0, count, &world_from_emitter.to_cols_array());
            return;
        }
        let engine_id = *self.emitters.get(id.0).expect("burst on a removed emitter");
        self.world.burst(engine_id, count, world_from_emitter);
    }
}
