//! The first half of `scripts/bake-models.sh`: reads the authored models (`art/models`) and
//! writes each rigid piece as authored beside its simple body, for Blender to unwrap and bake
//! (`scripts/bake-models.py`).
//!
//! `cargo run --release -p model-shapes -- OUT FAR MODEL...`
//!
//! FAR gets a coarser body of each piece for robots far away, which keeps its colours in its
//! vertices and skips the bake.
#[path = "../../shooter-client/src/robots/cycle_data.rs"]
mod cycle_data;
mod shape;

fn main() {
    use std::io::Write;
    let mut args = std::env::args().skip(1);
    let out = args.next().expect("model-shapes OUT FAR MODEL...");
    let mut out = std::io::BufWriter::new(std::fs::File::create(out).unwrap());
    let far = args.next().expect("model-shapes OUT FAR MODEL...");
    let mut far = std::io::BufWriter::new(std::fs::File::create(far).unwrap());
    let [mut before, mut after, mut distant] = [0; 3];
    let mut over = Vec::new();
    for path in args {
        let name = std::path::Path::new(&path).file_name().unwrap();
        for piece in pieces(&path, name.to_str().unwrap()) {
            // A piece that shines all over is a lamp: it keeps its light and its shape.
            let body = shape::reduce(
                &piece.positions,
                &piece.normals,
                &piece.lights(),
                &piece.indices,
            );
            let budget = shape::budget(&piece.positions);
            if body.len() / 3 > budget {
                over.push(piece.name.clone());
            }
            before += piece.indices.len() / 3;
            after += body.len() / 3;
            println!(
                "{:6} -> {:5} of {:5} triangles  {}",
                piece.indices.len() / 3,
                body.len() / 3,
                budget,
                piece.name
            );
            piece.write(&mut out, &body).unwrap();
            for shown in shape::shown(&piece.positions, &body) {
                out.write_all(&shown.to_le_bytes()).unwrap();
            }
            let Piece {
                positions,
                normals,
                colors,
                indices,
                ..
            } = &piece;
            let coarse = shape::far(positions, normals, colors, indices, body.len() / 3 * 2 / 5);
            piece.write_far(&mut far, &coarse).unwrap();
            distant += coarse.len() / 3;
        }
    }
    out.flush().unwrap();
    far.flush().unwrap();
    println!("{before} -> {after} triangles, {distant} far away");
    if !over.is_empty() {
        eprintln!(
            "Over budget even at the coarsest: {}. Simplify them in Blender (docs/performance.md, Models).",
            over.join(", ")
        );
        std::process::exit(1);
    }
}

#[derive(Default)]
struct Piece {
    /// The file it is in, and its name or number there.
    name: String,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 3]>,
    /// Texture coordinates the game reads lights by (empty without).
    uvs: Vec<[f32; 2]>,
    emissive: [f32; 3],
    indices: Vec<u32>,
}

impl Piece {
    /// Each vertex's light: the column of the game's light strip it reads, 0 for paint.
    fn lights(&self) -> Vec<u32> {
        if self.uvs.is_empty() {
            return vec![0; self.positions.len()];
        }
        let paint = self.uvs.iter().map(|uv| uv[0]).fold(f32::MAX, f32::min);
        // A lamp has no paint of its own.
        let lamp = paint > 0.13;
        self.uvs
            .iter()
            .map(|uv| {
                if !lamp && uv[0] <= paint {
                    0
                } else {
                    uv[0].to_bits()
                }
            })
            .collect()
    }

    /// The vertices `indices` uses, with the attributes the client draws them by.
    fn write_far(&self, out: &mut impl std::io::Write, indices: &[u32]) -> std::io::Result<()> {
        let count = |n: usize| u32::try_from(n).unwrap().to_le_bytes();
        let mut order = Vec::new();
        let mut place = vec![u32::MAX; self.positions.len()];
        let triangles: Vec<u32> = indices
            .iter()
            .map(|&i| {
                let at = &mut place[i as usize];
                if *at == u32::MAX {
                    *at = u32::try_from(order.len()).unwrap();
                    order.push(i as usize);
                }
                *at
            })
            .collect();
        out.write_all(&count(self.name.len()))?;
        out.write_all(self.name.as_bytes())?;
        out.write_all(&count(order.len()))?;
        for &i in &order {
            let light = self.uvs.get(i).copied().unwrap_or_default();
            let vertex = [self.positions[i], self.normals[i], self.colors[i]];
            for x in vertex.as_flattened().iter().chain(&light) {
                // To 10 micrometres, and about as fine for the rest.
                out.write_all(&((x * 100_000.).round() / 100_000.).to_le_bytes())?;
            }
        }
        out.write_all(&count(triangles.len()))?;
        for i in triangles {
            out.write_all(&i.to_le_bytes())?;
        }
        Ok(())
    }

    fn write(&self, out: &mut impl std::io::Write, body: &[u32]) -> std::io::Result<()> {
        let count = |n: usize| u32::try_from(n).unwrap().to_le_bytes();
        out.write_all(&count(self.name.len()))?;
        out.write_all(self.name.as_bytes())?;
        for v in self.emissive {
            out.write_all(&v.to_le_bytes())?;
        }
        out.write_all(&count(self.positions.len()))?;
        for v in [&self.positions, &self.normals, &self.colors] {
            for x in v.as_flattened() {
                out.write_all(&x.to_le_bytes())?;
            }
        }
        out.write_all(&count(self.uvs.len()))?;
        for x in self.uvs.as_flattened() {
            out.write_all(&x.to_le_bytes())?;
        }
        for indices in [&self.indices[..], body] {
            out.write_all(&count(indices.len()))?;
            for i in indices {
                out.write_all(&i.to_le_bytes())?;
            }
        }
        Ok(())
    }
}

fn pieces(path: &str, file: &str) -> Vec<Piece> {
    let bytes = std::fs::read(path).unwrap();
    if file.ends_with(".cycle") {
        let mut reader = cycle_data::Reader(&bytes);
        return (0..reader.count())
            .map(|index| {
                let mut piece = Piece {
                    name: format!("{file}:{index}"),
                    ..Piece::default()
                };
                (piece.emissive, piece.indices) = reader.read_mesh(|p, n, c| {
                    piece.positions.push(p);
                    piece.normals.push(n);
                    piece.colors.push(c);
                });
                piece
            })
            .collect();
    }
    let model = gltf::Gltf::from_slice(&bytes).unwrap();
    let blob = model.blob.as_deref();
    // Only guns read lights by their texture coordinates.
    let lit = file.starts_with("energy-rifle") || file.starts_with("laser");
    model
        .meshes()
        .flat_map(|mesh| {
            mesh.primitives()
                .map(|primitive| {
                    let reader = primitive.reader(|_| blob);
                    Piece {
                        name: format!("{file}:{}", mesh.name().unwrap()),
                        positions: reader.read_positions().unwrap().collect(),
                        normals: reader.read_normals().unwrap().collect(),
                        colors: reader.read_colors(0).unwrap().into_rgb_f32().collect(),
                        uvs: reader
                            .read_tex_coords(0)
                            .filter(|_| lit)
                            .into_iter()
                            .flat_map(|uv| uv.into_f32())
                            .collect(),
                        emissive: [0.; 3],
                        indices: reader.read_indices().unwrap().into_u32().collect(),
                    }
                })
                .collect::<Vec<_>>()
        })
        .collect()
}
