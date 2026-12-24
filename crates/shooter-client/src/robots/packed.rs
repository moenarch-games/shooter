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
            uvs_1: self.vectors(Vec2::from_array),
            tangents: self.vectors(Vec4::from_array),
            indices: self.indices().map(u32::from).collect(),
            ..Default::default()
        }
        .painted()
    }

    pub(super) fn packed_piece(&mut self) -> (MeshData, Vec3) {
        let emissive = Vec3::from_array(self.xyz());
        (self.panel(), emissive)
    }

    /// A body for robots far away: painted in its vertices, on the atlas' plain white.
    pub(super) fn far(&mut self) -> MeshData {
        let mut mesh = MeshData {
            positions: self.vectors(Vec3::from_array),
            normals: self.vectors(Vec3::from_array),
            colors: self.vectors(|v| Vec3::from_array(v).extend(1.)),
            uvs: self.vectors(Vec2::from_array),
            indices: self.indices().map(u32::from).collect(),
            ..Default::default()
        };
        mesh.uvs_1 = vec![super::kit::MODELS_WHITE; mesh.positions.len()];
        mesh.tangents = vec![Vec4::X; mesh.positions.len()];
        mesh
    }
}

/// The atlas carries a baked model's colours. Parts the client builds itself have theirs in the
/// vertices, so every mesh of a robot has both.
trait Painted {
    fn painted(self) -> Self;
}

impl Painted for MeshData {
    fn painted(mut self) -> Self {
        self.colors = vec![Vec4::ONE; self.positions.len()];
        self
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::robots::kit::static_mesh;
    use std::collections::BTreeMap;

    /// Triangles as authored and as baked, by part or clip.
    type Counts = BTreeMap<String, [usize; 2]>;

    /// The bake is a body of `source`: inside its bounds, painted from the atlas all over.
    fn check(name: &str, source: &MeshData, baked: &MeshData, counts: &mut Counts) {
        let count = baked.positions.len();
        for (what, len) in [
            ("normals", baked.normals.len()),
            ("atlas coordinates", baked.uvs_1.len()),
            ("tangents", baked.tangents.len()),
            ("colours", baked.colors.len()),
        ] {
            assert_eq!(len, count, "{name}: {what}");
        }
        assert!(baked.uvs.is_empty() || baked.uvs.len() == count, "{name}");
        assert!(!baked.indices.is_empty(), "{name}");
        assert!(
            baked.indices.iter().all(|&i| (i as usize) < count),
            "{name}"
        );
        let bounds = |mesh: &MeshData| {
            mesh.positions
                .iter()
                .fold([Vec3::MAX, Vec3::MIN], |[low, high], &p| {
                    [low.min(p), high.max(p)]
                })
        };
        let [[low, high], [from, to]] = [bounds(source), bounds(baked)];
        let slack = Vec3::splat(0.001);
        assert!(
            from.cmpge(low - slack).all() && to.cmple(high + slack).all(),
            "{name} grew: {from} to {to} from {low} to {high}"
        );
        // Small parts are texture, so an end may draw in, but not the piece as a whole.
        let kept = (to - from).max_element() / (high - low).max_element();
        assert!(kept > 0.85, "{name} shrank to {kept:.2} of its length");
        for (i, uv) in baked.uvs_1.iter().enumerate() {
            assert!(
                uv.cmpge(Vec2::ZERO).all() && uv.cmple(Vec2::ONE).all(),
                "{name}: {uv}"
            );
            let tangent = baked.tangents[i];
            assert!(
                tangent.w.abs() == 1. && (tangent.truncate().length() - 1.).abs() < 0.01,
                "{name}: tangent {tangent}"
            );
        }
        let total = counts.entry(name.to_owned()).or_default();
        total[0] += source.indices.len() / 3;
        total[1] += baked.indices.len() / 3;
    }

    #[test]
    fn baked_models_cover_every_authored_piece_and_keep_its_motion() {
        let mut counts = Counts::new();
        let mut stored = 0;
        let mut models = 0;
        for path in std::fs::read_dir("../../art/models").unwrap() {
            let path = path.unwrap().path();
            let file = path.file_name().unwrap().to_str().unwrap();
            let source = std::fs::read(&path).unwrap();
            let packed = std::path::Path::new(env!("OUT_DIR")).join(format!("{file}.packed"));
            let packed = std::fs::read(packed).unwrap();
            stored += packed.len();
            models += 1;
            let mut packed = Reader(&packed);
            if file.ends_with(".cycle") {
                let mut source = Reader(&source);
                let count = source.count();
                assert_eq!(packed.count(), count);
                for _ in 0..count {
                    let (mesh, glow) = source.mesh();
                    let (piece, emissive) = packed.packed_piece();
                    assert_eq!(glow, emissive);
                    check(file, &mesh, &piece, &mut counts);
                }
                assert!(packed.0 == source.0, "{file}: its motion changed");
                continue;
            }
            let gltf = gltf::Gltf::from_slice(&source).unwrap();
            for mesh in gltf.meshes() {
                let name = mesh.name().unwrap();
                assert_eq!(packed.name(), name);
                assert_eq!(packed.count(), mesh.primitives().len());
                for primitive in mesh.primitives() {
                    let mesh =
                        static_mesh(&primitive, Mat4::IDENTITY, |_| gltf.blob.as_deref()).unwrap();
                    let part = name.split(':').next().unwrap();
                    check(part, &mesh, &packed.panel(), &mut counts);
                }
            }
            assert!(packed.0.is_empty(), "unread bytes in {file}");
        }
        assert!(models > 0);
        for (name, [source, baked]) in &counts {
            println!("{source:6} -> {baked:5} triangles {name}");
        }
        let [source, baked] = counts
            .values()
            .fold([0; 2], |sum, count| [sum[0] + count[0], sum[1] + count[1]]);
        println!("{source} -> {baked} triangles, {stored} bytes embedded");
        assert!(baked * 6 < source);
    }
}
