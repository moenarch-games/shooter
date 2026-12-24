//! Packs the models `scripts/bake-models.sh` baked (`assets/models.bin`) with the authored clips'
//! motion, and the coarser bodies of robots far away (`assets/models-far.bin`). Refuses a bake
//! that is older than its source or over the triangle budget.
#[path = "src/robots/cycle_data.rs"]
mod cycle_data;
#[path = "build/packed.rs"]
mod packed;
#[path = "../model-shapes/src/shape.rs"]
mod shape;

use packed::Bake;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs};

/// A rigid piece as baked: unique corners of position, normal, light column, atlas coordinates
/// and tangent.
struct Piece {
    name: String,
    emissive: [f32; 3],
    corners: Vec<[f32; 14]>,
    indices: Vec<u32>,
}

impl Piece {
    fn read(data: &mut cycle_data::Reader<'_>) -> Self {
        let length = data.count();
        let name = String::from_utf8(data.take(length).to_vec()).unwrap();
        let emissive = data.xyz();
        let corners = (0..data.count())
            .map(|_| std::array::from_fn(|_| f32::from_le_bytes(data.word())))
            .collect();
        let indices = (0..data.count())
            .map(|_| u32::from_le_bytes(data.word()))
            .collect();
        Self {
            name,
            emissive,
            corners,
            indices,
        }
    }

    fn part<const N: usize>(&self, at: usize) -> impl Iterator<Item = [f32; N]> {
        self.corners
            .iter()
            .map(move |corner| std::array::from_fn(|k| corner[at + k]))
    }

    fn pack(&self, packed: &mut Bake) {
        let positions: Vec<[f32; 3]> = self.part(0).collect();
        let triangles = self.indices.len() / 3;
        let budget = shape::budget(&positions);
        assert!(
            triangles <= budget,
            "{} has {triangles} triangles, over its budget of {budget}. Model its outline and \
             leave the detail to the texture (docs/performance.md, Models).",
            self.name
        );
        packed.vectors(positions.iter().copied());
        packed.vectors(self.part::<3>(3));
        // Only guns with lights read a column of their own.
        let lit = self.part::<2>(6).any(|uv| uv != [0.; 2]);
        packed.vectors(self.part::<2>(6).filter(|_| lit));
        packed.vectors(self.part::<2>(8));
        packed.vectors(self.part::<4>(10));
        packed.indices(&self.indices);
    }
}

/// The authored model `file`, which has to be the one baked: `lock` lists what was.
fn authored(file: &str, lock: &str) -> Vec<u8> {
    let path = format!("../../art/models/{file}");
    println!("cargo:rerun-if-changed={path}");
    let bytes = fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    let digest = Sha256::digest(&bytes)
        .iter()
        .fold(String::new(), |hex, byte| format!("{hex}{byte:02x}"));
    assert!(
        lock.lines().any(|line| line == format!("{digest}  {file}")),
        "art/models/{file} changed since its last bake. Run scripts/bake-models.sh and look at \
         the review sheet (docs/performance.md, Models)."
    );
    bytes
}

/// Art the client reads as exported ships every triangle, so it has to be within budget already:
/// a detailed model belongs in `art/models`, which the pipeline bakes.
fn check_exported(folder: &str) {
    println!("cargo:rerun-if-changed={folder}");
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.to_str().unwrap();
        if path.extension().is_none_or(|ext| ext != "glb") {
            continue;
        }
        let file = gltf::Gltf::open(&path).expect("exported GLB");
        for primitive in file.meshes().flat_map(|mesh| mesh.primitives()) {
            let reader = primitive.reader(|_| file.blob.as_deref());
            let positions: Vec<_> = reader.read_positions().unwrap().collect();
            let triangles = reader.read_indices().unwrap().into_u32().count() / 3;
            let budget = shape::budget(&positions);
            assert!(
                triangles <= budget,
                "{name} has a piece of {triangles} triangles, over its budget of {budget}. \
                 Put it in art/models and bake it (docs/performance.md, Models)."
            );
        }
    }
}

fn main() {
    for path in [
        "assets/models.bin",
        "assets/models.lock",
        "../../art/models",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    let lock = fs::read_to_string("assets/models.lock").unwrap();
    let bytes = fs::read("assets/models.bin").unwrap();
    let mut data = cycle_data::Reader(&bytes);
    let mut files: BTreeMap<String, Vec<Piece>> = BTreeMap::new();
    while !data.0.is_empty() {
        let mut piece = Piece::read(&mut data);
        let (file, name) = piece.name.split_once(':').expect("FILE:PIECE");
        let (file, name) = (file.to_owned(), name.to_owned());
        piece.name = name;
        files.entry(file).or_default().push(piece);
    }
    for entry in fs::read_dir("../../art/models").unwrap() {
        let file = entry.unwrap().file_name().into_string().unwrap();
        assert!(
            files.contains_key(&file),
            "art/models/{file} is not baked yet. Run scripts/bake-models.sh."
        );
    }
    let mut far = far();
    let mut coarse: BTreeMap<String, Vec<(usize, Far)>> = BTreeMap::new();
    for (file, pieces) in &files {
        let source = authored(file, &lock);
        let mut packed = Bake::default();
        if file.ends_with(".cycle") {
            packed.count(pieces.len());
            for piece in pieces {
                for value in piece.emissive {
                    packed.bytes(&value.to_le_bytes());
                }
                piece.pack(&mut packed);
                let key = format!("{file}:{}", piece.name);
                let far = far.next().expect("a far body for each piece");
                assert_eq!(far.name, key);
                coarse
                    .entry(key)
                    .or_default()
                    .push((piece.indices.len(), far));
            }
            // The pieces' places and motion, byte for byte: only their meshes were baked.
            let mut motion = cycle_data::Reader(&source);
            assert_eq!(motion.count(), pieces.len(), "{file}");
            for _ in pieces {
                motion.read_mesh(|_, _, _| ());
            }
            packed.bytes(motion.0);
        } else {
            // A mesh of several pieces has them one after another.
            for same in pieces.chunk_by(|a, b| a.name == b.name) {
                let name = &same[0].name;
                packed.count(name.len());
                packed.bytes(name.as_bytes());
                packed.count(same.len());
                let key = name.split(':').next().unwrap();
                for piece in same {
                    piece.pack(&mut packed);
                    let far = far.next().expect("a far body for each piece");
                    assert_eq!(far.name, format!("{file}:{name}"));
                    // The seat's key is the hinge it sits on, and it is part of the wrist at any
                    // distance. The shells' own rifle panels gave way to the whole gun.
                    if file != "arm-seat.glb"
                        && (file != "shells.glb" || key != "weapon.energy-rifle")
                    {
                        let bodies = coarse.entry(key.to_owned()).or_default();
                        bodies.push((piece.indices.len(), far));
                    }
                }
            }
        }
        packed.write(file);
    }
    check_exported("assets");
    check_exported("assets/halls");
    let mut packed = Bake::default();
    for (key, bodies) in coarse {
        let [near, distant] = bodies.iter().fold([0; 2], |sum, (near, far)| {
            [sum[0] + near / 3, sum[1] + far.indices.len() / 3]
        });
        // Below 200 triangles one mesh serves at every distance.
        if (near < 200 || distant * 4 > near * 3) && !key.starts_with("dock.") {
            continue;
        }
        packed.count(key.len());
        packed.bytes(key.as_bytes());
        packed.count(bodies.len());
        for (near, far) in bodies {
            packed.count(near);
            far.pack(&mut packed);
        }
    }
    packed.write("far");
}

/// A piece for robots far away: position, normal, colour and light column of each vertex.
struct Far {
    name: String,
    vertices: Vec<[f32; 11]>,
    indices: Vec<u32>,
}

impl Far {
    fn pack(&self, packed: &mut Bake) {
        let part = |at: usize| {
            self.vertices
                .iter()
                .map(move |vertex| std::array::from_fn::<_, 3, _>(|k| vertex[at + k]))
        };
        packed.vectors(part(0));
        packed.vectors(part(3));
        packed.vectors(part(6));
        let lights = self.vertices.iter().map(|vertex| [vertex[9], vertex[10]]);
        let lit = lights.clone().any(|uv| uv != [0.; 2]);
        packed.vectors(lights.filter(|_| lit));
        packed.indices(&self.indices);
    }
}

/// The far bodies in the order of the models' pieces.
fn far() -> impl Iterator<Item = Far> {
    let path = "assets/models-far.bin";
    println!("cargo:rerun-if-changed={path}");
    let bytes = fs::read(path).unwrap();
    let mut data = cycle_data::Reader(&bytes);
    let mut bodies = Vec::new();
    while !data.0.is_empty() {
        let length = data.count();
        let name = String::from_utf8(data.take(length).to_vec()).unwrap();
        let vertices = (0..data.count())
            .map(|_| std::array::from_fn(|_| f32::from_le_bytes(data.word())))
            .collect();
        let indices = (0..data.count())
            .map(|_| u32::from_le_bytes(data.word()))
            .collect();
        bodies.push(Far {
            name,
            vertices,
            indices,
        });
    }
    bodies.into_iter()
}
