//! Bake an alternate index buffer for each detailed casting. Keep the vertex order
//! of robots::kit::load_shells so both levels share the source art in the download.
#[path = "src/robots/cycle_data.rs"]
mod cycle_data;

use meshopt::{SimplifyOptions, simplify_decoder};
use std::{collections::BTreeMap, env, fmt::Write, fs, path::PathBuf};

#[derive(Default)]
struct Casting {
    vertices: u32,
    source_indices: usize,
    indices: Vec<u16>,
}

impl Casting {
    fn append(&mut self, key: &str, positions: &[[f32; 3]], indices: &[u32]) {
        // A locked dock spans at most about 30 pixels when it switches.
        // Allow its tiny bevels a larger relative error than the body panels.
        let (ratio, error) = if key.starts_with("dock.") {
            (30, 0.04)
        } else {
            (10, 0.02)
        };
        let target = (indices.len() / (3 * ratio)).max(48) * 3;
        let reduced = simplify_decoder(
            indices,
            positions,
            target.min(indices.len()),
            error,
            SimplifyOptions::Permissive | SimplifyOptions::Prune,
            None,
        );
        assert!(!reduced.is_empty(), "lost {key} primitive");
        self.indices.extend(
            reduced
                .into_iter()
                .map(|i| u16::try_from(self.vertices + i).expect("casting index exceeds 16 bits")),
        );
        self.vertices += u32::try_from(positions.len()).unwrap();
        self.source_indices += indices.len();
    }
}

fn castings(path: &str) -> BTreeMap<String, Casting> {
    println!("cargo:rerun-if-changed={path}");
    let file = gltf::Gltf::open(path).expect("robot shell GLB");
    let bytes = file.blob.as_deref().expect("embedded geometry");
    let mut result = BTreeMap::new();
    for mesh in file.meshes() {
        let key = mesh
            .name()
            .expect("casting name")
            .split(':')
            .next()
            .unwrap();
        let casting: &mut Casting = result.entry(key.to_owned()).or_default();
        // Simplify each rigid piece independently. Even coincident vertices on
        // different bones must still move apart when the robot bends or fires.
        for primitive in mesh.primitives() {
            assert_eq!(primitive.mode(), gltf::mesh::Mode::Triangles);
            let reader = primitive.reader(|_| Some(bytes));
            let positions: Vec<_> = reader.read_positions().unwrap().collect();
            let indices: Vec<_> = reader.read_indices().unwrap().into_u32().collect();
            casting.append(key, &positions, &indices);
        }
    }
    result
}

fn main() {
    let mut meshes = castings("assets/shells.glb");
    // As in robots::kit::shells, dedicated weapons replace the original panels.
    meshes.extend(castings("assets/energy-rifle.glb"));
    meshes.extend(castings("assets/laser.glb"));
    // Each animated gun piece has its own rigid transform.
    println!("cargo:rerun-if-changed=assets");
    for entry in fs::read_dir("assets").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "cycle") {
            continue;
        }
        let bytes = fs::read(&path).unwrap();
        let mut reader = cycle_data::Reader(&bytes);
        for i in 0..reader.count() {
            let key = format!("{}:{i}", path.file_name().unwrap().to_str().unwrap());
            let mut positions = Vec::new();
            let (_, indices) = reader.read_mesh(|p, _, _| positions.push(p));
            meshes
                .entry(key.clone())
                .or_default()
                .append(&key, &positions, &indices);
        }
    }
    let mut code = String::from(
        "fn reduced_indices(key: &str) -> Option<(usize, &'static [u16])> { match key {\n",
    );
    for (key, mesh) in meshes {
        if (mesh.source_indices >= 3000 || key.contains(".cycle:") && mesh.source_indices >= 900)
            && mesh.indices.len() < mesh.source_indices
        {
            writeln!(
                code,
                "{key:?} => Some(({}, &{:?})),",
                mesh.source_indices, mesh.indices
            )
            .unwrap();
        }
    }
    code.push_str("_ => None, } }\n");
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("castings.rs"),
        code,
    )
    .unwrap();
}
