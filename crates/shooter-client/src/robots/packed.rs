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

    /// Every baked vertex is one of the source's, to the float bit (signed zero included): the
    /// bake drops vertices and triangles, and moves none. Returns the triangles of both.
    fn reduced(source: &MeshData, baked: &MeshData) -> [usize; 2] {
        fn keys(mesh: &MeshData) -> Vec<Vec<u32>> {
            let mut keys = vec![Vec::new(); mesh.positions.len()];
            macro_rules! field {
                ($field:ident) => {
                    assert!([0, mesh.positions.len()].contains(&mesh.$field.len()));
                    for (key, v) in keys.iter_mut().zip(&mesh.$field) {
                        key.extend(v.to_array().map(f32::to_bits));
                    }
                };
            }
            field!(positions);
            field!(normals);
            field!(uvs);
            field!(colors);
            field!(tangents);
            keys
        }
        let known: std::collections::HashSet<_> = keys(source).into_iter().collect();
        assert!(keys(baked).iter().all(|key| known.contains(key)));
        assert!(!baked.indices.is_empty());
        assert!(
            baked
                .indices
                .iter()
                .all(|&i| (i as usize) < baked.positions.len())
        );
        assert!(baked.indices.len() <= source.indices.len());
        [source.indices.len() / 3, baked.indices.len() / 3]
    }

    type Counts = std::collections::BTreeMap<String, [usize; 2]>;

    fn tally(counts: &mut Counts, key: &str, triangles: [usize; 2]) {
        let total = counts.entry(key.to_owned()).or_default();
        total[0] += triangles[0];
        total[1] += triangles[1];
    }

    fn check_panel(_: &str, bytes: &[u8], packed: &mut Reader<'_>, counts: &mut Counts) {
        let file = gltf::Gltf::from_slice(bytes).unwrap();
        for mesh in file.meshes() {
            assert_eq!(packed.name(), mesh.name().unwrap());
            assert_eq!(packed.count(), mesh.primitives().len());
            for primitive in mesh.primitives() {
                let original =
                    static_mesh(&primitive, Mat4::IDENTITY, |_| file.blob.as_deref()).unwrap();
                let key = mesh.name().unwrap().split(':').next().unwrap();
                tally(counts, key, reduced(&original, &packed.panel()));
            }
        }
    }

    fn check_clip(name: &str, bytes: &[u8], packed: &mut Reader<'_>, counts: &mut Counts) {
        let mut source = Reader(bytes);
        let count = source.count();
        assert_eq!(packed.count(), count);
        for _ in 0..count {
            let (original, glow) = source.mesh();
            let (piece, emissive) = packed.packed_piece();
            tally(counts, name, reduced(&original, &piece));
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
    fn embedded_art_drops_triangles_and_keeps_joint_names_and_clip_samples() {
        let mut counts = Counts::new();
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
            check(name, &source, &mut reader, &mut counts);
            assert!(reader.0.is_empty(), "unread bytes in {name}");
            total += source.len();
            stored += packed.len();
        }
        for (key, [source, baked]) in &counts {
            println!("{source:6} -> {baked:6} triangles {key}");
            // The build holds each piece to a budget by its size (build/near.rs). These are the
            // totals of a part's pieces.
            let budget = if key.starts_with("robot.chassis.") {
                3_500
            } else if key.ends_with(".cycle") {
                5_500
            } else {
                2_700
            };
            assert!(*baked <= budget, "{key}: {baked} triangles");
        }
        println!("embedded meshes and clips use {stored} of {total} source bytes");
        assert!(
            stored > 0 && stored * 2 < total,
            "{stored} of {total} source bytes"
        );
    }
}
