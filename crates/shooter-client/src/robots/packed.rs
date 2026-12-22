//! Counterpart of build/packed.rs. Only reads data baked into this binary.
//! Delta indices wrap at 16 bits, including steps back to an earlier vertex.
use super::cycle_data::Reader;
use render_engine::{
    glam::{Mat4, Vec2, Vec3, Vec4},
    mesh::MeshData,
};

impl<'a> Reader<'a> {
    fn indices(&mut self) -> impl Iterator<Item = u16> + 'a {
        let count = self.count();
        let mut index = 0u16;
        self.take(count * 2)
            .as_chunks::<2>()
            .0
            .iter()
            .map(move |&bytes| {
                index = index.wrapping_add(u16::from_le_bytes(bytes));
                index
            })
    }

    fn vectors<const N: usize, T: Copy>(&mut self, convert: impl Fn([f32; N]) -> T) -> Vec<T> {
        let table: Vec<_> = (0..self.count())
            .map(|_| convert(std::array::from_fn(|_| f32::from_le_bytes(self.word()))))
            .collect();
        self.indices().map(|id| table[usize::from(id)]).collect()
    }

    pub(super) fn name(&mut self) -> &'a str {
        let len = self.count();
        std::str::from_utf8(self.take(len)).expect("embedded panel name")
    }

    pub(super) fn panel(&mut self) -> MeshData {
        // Match static_mesh even for signed zeros in the transformed normals.
        let normal_matrix = Mat4::IDENTITY.inverse().transpose();
        MeshData {
            positions: self.vectors(|v| Mat4::IDENTITY.transform_point3(Vec3::from_array(v))),
            normals: self.vectors(|v| {
                normal_matrix
                    .transform_vector3(Vec3::from_array(v))
                    .normalize_or(Vec3::Y)
            }),
            uvs: self.vectors(Vec2::from_array),
            tangents: self.vectors(Vec4::from_array),
            colors: self.vectors(Vec4::from_array),
            indices: self.indices().map(u32::from).collect(),
            ..Default::default()
        }
    }

    pub(super) fn packed_piece(&mut self) -> (MeshData, Vec3) {
        let emissive = Vec3::from_array(self.xyz());
        let mesh = MeshData {
            positions: self.vectors(Vec3::from_array),
            normals: self.vectors(Vec3::from_array),
            colors: self.vectors(|v| Vec3::from_array(v).extend(1.)),
            indices: self.indices().map(u32::from).collect(),
            ..Default::default()
        };
        (mesh, emissive)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::robots::kit::static_mesh;

    // Compare every float bit (including signed zero) and index in draw order.
    fn same(a: &MeshData, b: &MeshData) {
        macro_rules! field {
            ($field:ident) => {
                assert!(
                    a.$field
                        .iter()
                        .map(|v| v.to_array().map(f32::to_bits))
                        .eq(b.$field.iter().map(|v| v.to_array().map(f32::to_bits))),
                    "different {}",
                    stringify!($field)
                );
            };
        }
        field!(positions);
        field!(normals);
        field!(uvs);
        field!(colors);
        field!(tangents);
        assert!(a.indices == b.indices);
    }

    fn check_panel(bytes: &[u8], packed: &mut Reader<'_>) {
        let file = gltf::Gltf::from_slice(bytes).unwrap();
        for mesh in file.meshes() {
            assert_eq!(packed.name(), mesh.name().unwrap());
            assert_eq!(packed.count(), mesh.primitives().len());
            for primitive in mesh.primitives() {
                let original =
                    static_mesh(&primitive, Mat4::IDENTITY, |_| file.blob.as_deref()).unwrap();
                same(&original, &packed.panel());
            }
        }
    }

    fn check_clip(bytes: &[u8], packed: &mut Reader<'_>) {
        let mut source = Reader(bytes);
        let count = source.count();
        assert_eq!(packed.count(), count);
        for _ in 0..count {
            let (original, glow) = source.mesh();
            let (piece, emissive) = packed.packed_piece();
            same(&original, &piece);
            assert_eq!(
                glow.to_array().map(f32::to_bits),
                emissive.to_array().map(f32::to_bits)
            );
        }
        assert!(
            packed.0 == source.0,
            "attachments or animation samples changed"
        );
        packed.take(source.0.len());
    }

    #[test]
    fn embedded_art_preserves_every_vertex_joint_name_and_clip_sample() {
        let mut total = 0;
        let mut stored = 0;
        for path in std::fs::read_dir("assets").unwrap() {
            let path = path.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            let output = std::path::Path::new(env!("OUT_DIR")).join(format!("{name}.packed"));
            let check = match path.extension().and_then(|ext| ext.to_str()) {
                Some("cycle") => check_clip,
                Some("glb") if output.exists() => check_panel,
                _ => continue,
            };
            let source = std::fs::read(&path).unwrap();
            let packed = std::fs::read(output).unwrap();
            let mut reader = Reader(&packed);
            check(&source, &mut reader);
            assert!(reader.0.is_empty(), "unread bytes in {name}");
            total += source.len();
            stored += packed.len();
        }
        println!("embedded meshes and clips use {stored} of {total} source bytes");
        assert!(
            stored > 0 && stored * 2 < total,
            "{stored} of {total} source bytes"
        );
    }
}
