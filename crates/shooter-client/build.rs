//! Reduce and pack the embedded meshes and bake alternate index buffers on the host.
//! Both detail levels reference the same vertices in source order.
#[path = "src/robots/cycle_data.rs"]
mod cycle_data;
#[path = "build/near.rs"]
mod near;
#[path = "build/packed.rs"]
mod packed;

use meshopt::{SimplifyOptions, simplify_decoder};
use near::Near;
use packed::Bake;
use std::{collections::BTreeMap, env, fmt::Write, fs, path::PathBuf};

#[derive(Default)]
struct Casting {
    vertices: u32,
    source_indices: usize,
    indices: Vec<u16>,
}

impl Casting {
    fn append(&mut self, key: &str, positions: &[[f32; 3]], indices: &[u32]) {
        // At the switch a body is about 50 pixels tall, and so is a locked dock.
        let target = (indices.len() / 9).max(48) * 3;
        let reduced = simplify_decoder(
            indices,
            positions,
            target.min(indices.len()),
            0.04,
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
    let mut packed = Bake::default();
    for mesh in file.meshes() {
        let name = mesh.name().expect("casting name");
        packed.count(name.len());
        packed.bytes(name.as_bytes());
        packed.count(mesh.primitives().len());
        let key = name.split(':').next().unwrap();
        let casting: &mut Casting = result.entry(key.to_owned()).or_default();
        // Simplify each rigid piece independently. Even coincident vertices on
        // different bones must still move apart when the robot bends or fires.
        for primitive in mesh.primitives() {
            assert_eq!(primitive.mode(), gltf::mesh::Mode::Triangles);
            let reader = primitive.reader(|_| Some(bytes));
            let positions: Vec<_> = reader.read_positions().unwrap().collect();
            let indices: Vec<_> = reader.read_indices().unwrap().into_u32().collect();
            let normals: Vec<_> = reader.read_normals().unwrap().collect();
            let uvs: Vec<_> = reader
                .read_tex_coords(0)
                .into_iter()
                .flat_map(|uv| uv.into_f32())
                .collect();
            let tangents: Vec<_> = reader.read_tangents().into_iter().flatten().collect();
            let colors: Vec<_> = reader.read_colors(0).unwrap().into_rgba_f32().collect();
            let paint: Vec<_> = colors.iter().map(|&[r, g, b, _]| [r, g, b]).collect();
            let near = Near::new(name, &positions, &normals, &paint, &indices);
            let positions = near.pick(&positions);
            packed.vectors(positions.iter().copied());
            packed.vectors(near.pick(&normals));
            packed.vectors(near.pick(&uvs));
            packed.vectors(near.pick(&tangents));
            packed.vectors(near.pick(&colors));
            packed.indices(&near.indices);
            casting.append(key, &positions, &near.indices);
        }
    }
    packed.write(path.rsplit('/').next().unwrap());
    result
}

/// Art the client reads as exported ships every triangle, so it has to be within budget already.
fn check_exported(folder: &str, baked: &[&str]) {
    println!("cargo:rerun-if-changed={folder}");
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.to_str().unwrap();
        if path.extension().is_none_or(|ext| ext != "glb") || baked.contains(&name) {
            continue;
        }
        let file = gltf::Gltf::open(&path).expect("exported GLB");
        for primitive in file.meshes().flat_map(|mesh| mesh.primitives()) {
            let reader = primitive.reader(|_| file.blob.as_deref());
            let positions: Vec<_> = reader.read_positions().unwrap().collect();
            let triangles = reader.read_indices().unwrap().into_u32().count() / 3;
            let budget = near::budget(&positions);
            assert!(
                triangles <= budget,
                "{name} has a piece of {triangles} triangles, over its budget of {budget}. \
                 Bake it with castings() or simplify it (docs/performance.md, Robot detail)."
            );
        }
    }
}

fn main() {
    // As in robots::kit::shells, dedicated weapons replace the original panels.
    let baked = [
        "assets/shells.glb",
        "assets/energy-rifle.glb",
        "assets/laser.glb",
    ];
    let mut meshes = BTreeMap::new();
    for path in baked {
        meshes.extend(castings(path));
    }
    // Its key is the hinge it sits on. The saddle is appended to the wrist at both detail levels.
    let seat = "assets/arm-seat.glb";
    castings(seat);
    let baked: Vec<_> = baked.into_iter().chain([seat]).collect();
    check_exported("assets", &baked);
    check_exported("assets/halls", &[]);
    // Each animated gun piece has its own rigid transform.
    println!("cargo:rerun-if-changed=assets");
    for entry in fs::read_dir("assets").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "cycle") {
            continue;
        }
        let bytes = fs::read(&path).unwrap();
        let mut reader = cycle_data::Reader(&bytes);
        let name = path.file_name().unwrap().to_str().unwrap();
        let mut packed = Bake::default();
        let count = reader.count();
        packed.count(count);
        for i in 0..count {
            let key = format!("{name}:{i}");
            let mut positions = Vec::new();
            let mut normals = Vec::new();
            let mut colors = Vec::new();
            let (emissive, indices) = reader.read_mesh(|p, n, c| {
                positions.push(p);
                normals.push(n);
                colors.push(c);
            });
            for value in emissive {
                packed.bytes(&value.to_le_bytes());
            }
            let near = Near::new(&key, &positions, &normals, &colors, &indices);
            let positions = near.pick(&positions);
            packed.vectors(positions.iter().copied());
            packed.vectors(near.pick(&normals));
            packed.vectors(near.pick(&colors));
            packed.indices(&near.indices);
            meshes
                .entry(key.clone())
                .or_default()
                .append(&key, &positions, &near.indices);
        }
        // Keep attachment indices and every sampled transform byte-for-byte.
        packed.bytes(reader.0);
        packed.write(name);
    }
    let mut code = String::from(
        "fn reduced_indices(key: &str) -> Option<(usize, &'static [u16])> { match key {\n",
    );
    for (key, mesh) in meshes {
        // Below 300 triangles one mesh serves at every distance.
        if (mesh.source_indices >= 900 || key.starts_with("dock."))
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
