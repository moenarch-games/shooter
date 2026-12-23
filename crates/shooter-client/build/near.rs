//! Reduces every embedded mesh to what a player can see, whatever Blender exported.
//!
//! An authored chassis carries up to 32,000 triangles: every bevel and rivet segment, nearly half
//! of them inside the shell. Here each rigid piece loses what no direction outside it sees, then
//! collapses edges while the surface, its shading and its colours stay close. Flat markings
//! (numbers, labels) are thinner than that tolerance and keep their outline. A piece still over
//! [`budget`] fails the build: raise neither limit for one asset, simplify the asset.
use meshopt::{SimplifyOptions, simplify_with_attributes_and_locks_decoder};

type V3 = [f32; 3];

/// How far the surface may move (metres): two or three pixels on the player's own robot at 1440p.
const ERROR: f32 = 0.006;
/// The same for a flat marking.
const FLAT_ERROR: f32 = 0.0005;
/// What a change of normal or colour counts for, against moving by the mesh's extent.
const SHADING: f32 = 0.1;
/// Directions a piece is looked at from, and the pixels across each view.
const VIEWS: usize = 96;
const PIXELS: usize = 640;

/// The most triangles a piece may keep: 4,500 for a metre of its longest side.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn budget(positions: &[V3]) -> usize {
    (extent(positions) * 4500.) as usize + 150
}

/// A reduced mesh over its source's vertices.
pub struct Near {
    /// The source vertices it still uses, in source order.
    kept: Vec<usize>,
    /// Its triangles, indexing `kept`.
    pub indices: Vec<u32>,
}

impl Near {
    pub fn new(
        name: &str,
        positions: &[V3],
        normals: &[V3],
        colors: &[V3],
        source: &[u32],
    ) -> Self {
        let visible = visible(positions, source);
        let (flat, solid) = markings(positions, normals, &visible);
        let mut indices = simplify(positions, normals, colors, &solid, ERROR);
        indices.extend(simplify(positions, normals, colors, &flat, FLAT_ERROR));
        // Smaller than the tolerance: keep what is seen of it.
        if indices.is_empty() {
            indices = if visible.is_empty() {
                source.to_vec()
            } else {
                visible
            };
        }
        let budget = budget(positions);
        assert!(
            indices.len() / 3 <= budget,
            "{name} still has {} of {} triangles after simplification, over its budget of {budget} \
             for {:.2} m. Simplify the model before exporting it (docs/performance.md, Robot detail).",
            indices.len() / 3,
            source.len() / 3,
            extent(positions)
        );
        let mut used = vec![false; positions.len()];
        for &index in &indices {
            used[index as usize] = true;
        }
        let kept: Vec<_> = (0..positions.len()).filter(|&i| used[i]).collect();
        let mut place = vec![0; positions.len()];
        for (at, &i) in kept.iter().enumerate() {
            place[i] = u32::try_from(at).unwrap();
        }
        for index in &mut indices {
            *index = place[*index as usize];
        }
        Self { kept, indices }
    }

    /// One attribute of the kept vertices. An attribute the source lacks stays absent.
    pub fn pick<T: Copy>(&self, values: &[T]) -> Vec<T> {
        if values.is_empty() {
            return Vec::new();
        }
        self.kept.iter().map(|&i| values[i]).collect()
    }
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: V3) -> V3 {
    let length = dot(a, a).sqrt().max(1e-12);
    a.map(|x| x / length)
}

fn bounds(positions: &[V3]) -> [V3; 2] {
    positions
        .iter()
        .fold([[f32::MAX; 3], [f32::MIN; 3]], |[low, high], p| {
            [
                std::array::from_fn(|k| low[k].min(p[k])),
                std::array::from_fn(|k| high[k].max(p[k])),
            ]
        })
}

fn extent(positions: &[V3]) -> f32 {
    let [low, high] = bounds(positions);
    sub(high, low).into_iter().fold(0., f32::max)
}

fn simplify(
    positions: &[V3],
    normals: &[V3],
    colors: &[V3],
    indices: &[u32],
    error: f32,
) -> Vec<u32> {
    if indices.is_empty() {
        return Vec::new();
    }
    let attributes: Vec<f32> = normals
        .iter()
        .zip(colors)
        .flat_map(|(n, c)| [*n, *c].concat())
        .collect();
    simplify_with_attributes_and_locks_decoder(
        indices,
        positions,
        &attributes,
        &[SHADING; 6],
        6 * size_of::<f32>(),
        &vec![false; positions.len()],
        0,
        error,
        SimplifyOptions::ErrorAbsolute | SimplifyOptions::Permissive | SimplifyOptions::Sparse,
        None,
    )
}

/// Splits `indices` into flat markings and everything else, by connected pieces: a marking faces
/// one way all over.
fn markings(positions: &[V3], normals: &[V3], indices: &[u32]) -> (Vec<u32>, Vec<u32>) {
    // Hard edges split vertices, so vertices join where they lie.
    let mut at = std::collections::HashMap::new();
    let mut parent: Vec<usize> = (0..positions.len())
        .map(|i| *at.entry(positions[i].map(f32::to_bits)).or_insert(i))
        .collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let triangles = indices.as_chunks::<3>().0;
    for triangle in triangles {
        let [a, b, c] = triangle.map(|i| root(&mut parent, i as usize));
        parent[b] = a;
        let c = root(&mut parent, c);
        let a = root(&mut parent, a);
        parent[c] = a;
    }
    let mut facing: std::collections::HashMap<usize, (V3, bool)> = std::collections::HashMap::new();
    for triangle in triangles {
        for &i in triangle {
            let normal = normals[i as usize];
            let (first, flat) = facing
                .entry(root(&mut parent, i as usize))
                .or_insert((normal, true));
            *flat &= dot(*first, normal) > 0.995;
        }
    }
    let (flat, solid) = triangles
        .iter()
        .partition::<Vec<&[u32; 3]>, _>(|t| facing[&root(&mut parent, t[0] as usize)].1);
    let join = |t: Vec<&[u32; 3]>| t.into_iter().flatten().copied().collect();
    (join(flat), join(solid))
}

/// The triangles of a rigid piece that some direction outside it sees, from either side as the
/// kits' materials draw both. Each piece is looked at alone, so what another one uncovers as it moves stays.
fn visible(positions: &[V3], indices: &[u32]) -> Vec<u32> {
    let triangles = indices.as_chunks::<3>().0;
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(VIEWS);
    let seen = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|thread| {
                scope.spawn(move || {
                    let mut seen = vec![false; triangles.len()];
                    for view in (thread..VIEWS).step_by(threads) {
                        look(positions, triangles, view, &mut seen);
                    }
                    seen
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .reduce(|a, b| a.iter().zip(&b).map(|(a, b)| a | b).collect())
            .unwrap()
    });
    triangles
        .iter()
        .zip(seen)
        .filter(|(_, seen)| *seen)
        .flat_map(|(triangle, _)| *triangle)
        .collect()
}

/// Marks what view `view` sees: draws the piece's depth from there, then tests points of every
/// triangle, so slivers between pixels count too.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
fn look(positions: &[V3], triangles: &[[u32; 3]], view: usize, seen: &mut [bool]) {
    let [low, high] = bounds(positions);
    let middle: V3 = std::array::from_fn(|k| (low[k] + high[k]) / 2.);
    let across = dot(sub(high, low), sub(high, low)).sqrt().max(1e-4);
    let scale = (PIXELS - 4) as f32 / across;
    // Directions spread evenly over the sphere (a golden spiral).
    let y = 1. - 2. * (view as f32 + 0.5) / VIEWS as f32;
    let around = view as f32 * 2.399_963;
    let ring = (1. - y * y).sqrt();
    let toward = [ring * around.cos(), y, ring * around.sin()];
    let up = if y.abs() > 0.9 {
        [1., 0., 0.]
    } else {
        [0., 1., 0.]
    };
    let right = unit(cross(up, toward));
    let up = cross(toward, right);
    let half = PIXELS as f32 / 2.;
    let points: Vec<V3> = positions
        .iter()
        .map(|&p| {
            let p = sub(p, middle);
            [
                half + dot(p, right) * scale,
                half - dot(p, up) * scale,
                dot(p, toward),
            ]
        })
        .collect();
    let area = |[a, b, c]: [V3; 3]| (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
    let mut depth = vec![f32::MIN; PIXELS * PIXELS];
    for triangle in triangles {
        let t = triangle.map(|i| points[i as usize]);
        let whole = area(t);
        if whole.abs() < 1e-6 {
            continue;
        }
        let span = |k: usize| {
            let low = t[0][k].min(t[1][k]).min(t[2][k]);
            let high = t[0][k].max(t[1][k]).max(t[2][k]);
            low as usize..=(high as usize).min(PIXELS - 1)
        };
        for y in span(1) {
            for x in span(0) {
                let p = [x as f32 + 0.5, y as f32 + 0.5, 0.];
                let w = [
                    area([p, t[1], t[2]]) / whole,
                    area([t[0], p, t[2]]) / whole,
                    area([t[0], t[1], p]) / whole,
                ];
                if w.iter().all(|&w| w >= 0.) {
                    let at = &mut depth[y * PIXELS + x];
                    *at = at.max(w[0] * t[0][2] + w[1] * t[1][2] + w[2] * t[2][2]);
                }
            }
        }
    }
    // A pixel's depth is its centre's: allow for a slope across it.
    let slack = 2. / scale;
    for (triangle, seen) in triangles.iter().zip(seen) {
        let t = triangle.map(|i| points[i as usize]);
        if *seen {
            continue;
        }
        *seen = [[1., 1., 1.], [4., 1., 1.], [1., 4., 1.], [1., 1., 4.]]
            .iter()
            .any(|w| {
                let sum: f32 = w.iter().sum();
                let p: V3 = std::array::from_fn(|k| {
                    (w[0] * t[0][k] + w[1] * t[1][k] + w[2] * t[2][k]) / sum
                });
                p[2] + slack >= depth[p[1] as usize * PIXELS + p[0] as usize]
            });
    }
}
