//! The game's own models that the client embeds (`kits/embedded.ts`): a scene whose meshes are
//! looked up by name, and the three pictures of the one material that all its painted pieces share.

use crate::gfx::{MaterialId, StandardMaterial, World};
use render_engine::glam::Mat4;
use render_engine::mesh::MeshData;

/// The painted material out of its pictures: colour, relief, and occlusion with roughness and metal.
pub(crate) fn paint(world: &mut World, pictures: [&[u8]; 3]) -> MaterialId {
    let mut srgb = true;
    let [color, normal, orm] = pictures.map(|picture| {
        let tile = crate::robots::kit::decode_texture(picture, srgb, 0).expect("a baked texture");
        srgb = false;
        world.add_texture(&tile)
    });
    world.add_material(&StandardMaterial {
        base_color_texture: Some(color),
        normal_map_texture: Some(normal),
        metallic_roughness_texture: Some(orm),
        metallic: 1.0,
        perceptual_roughness: 1.0,
        ..StandardMaterial::default()
    })
}

/// Every mesh of the scene, by its name.
pub(crate) fn meshes(scene: &[u8]) -> Vec<(String, MeshData)> {
    let file = gltf::Gltf::from_slice(scene).expect("an embedded scene");
    file.meshes()
        .map(|mesh| {
            let name = mesh.name().expect("a named piece").to_owned();
            let primitive = mesh.primitives().next().expect("a piece's surface");
            let data = crate::robots::kit::static_mesh(&primitive, Mat4::IDENTITY, |_| {
                file.blob.as_deref()
            });
            (name, data.expect("a piece's vertices"))
        })
        .collect()
}
