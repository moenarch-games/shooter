//! The shape step of the model pipeline (`scripts/bake-models.sh`): the simple body a model's
//! textures are baked onto, and the triangle budget the client's build holds it to.
//!
//! An authored chassis has up to 32,000 triangles, over half of them rivets and bolts and nearly
//! half inside the shell. Here a piece loses its small parts, collapses edges while its outline
//! stays, then loses what no direction outside it sees. The bake gets all of it back as colour
//! and relief from the authored mesh.
#![allow(dead_code)] // The build only needs the budget.
use meshopt::{SimplifyOptions, simplify_decoder, simplify_with_attributes_and_locks_decoder};
use std::collections::HashMap;

type V3 = [f32; 3];

/// How far the outline may move, as a share of the piece's longest side, and at least (metres).
/// A piece over its budget is tried again coarser, up to this many times these.
const ERROR: f32 = 0.009;
const LEAST_ERROR: f32 = 0.0022;
const COARSEST: f32 = 2.6;
/// Lights shine by triangle, so they keep closer to their shape: they may move this share of what
/// the body may, and at least (metres).
const LIGHT: f32 = 0.5;
const LIGHT_ERROR: f32 = 0.0008;
/// Connected parts shorter than this share of the piece, or this many metres, are texture.
const SMALL: f32 = 0.055;
const LEAST_SMALL: f32 = 0.014;
/// So are parts flatter than this share of the tolerance: numbers, stripes, seams.
const FLAT: f32 = 0.75;
/// A robot far away is under 60 pixels a metre: its body may move this share of its longest side.
const FAR_ERROR: f32 = 0.03;
/// What a change of normal or colour counts for there, against moving by the piece's size.
const FAR_SHADING: f32 = 0.05;
/// But a part longer than this share of the piece is part of its outline.
const SPAN: f32 = 0.6;
/// Directions a piece is looked at from, and the pixels across each view.
const VIEWS: usize = 96;
const PIXELS: usize = 640;

/// The most triangles a baked piece may have: 1,800 for a metre of its longest side, and 400.
/// Model the outline and paint the rest: don't raise this for one asset.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn budget(positions: &[V3]) -> usize {
    (extent(positions) * 1800.) as usize + 400
}

/// The simple body of one rigid piece, over its budget only where even the coarsest is. `lights` tells for each vertex which light it belongs to,
/// 0 for none. Returns triangles over the source's vertices.
pub fn reduce(positions: &[V3], normals: &[V3], lights: &[u32], source: &[u32]) -> Vec<u32> {
    let mut coarser = 1.;
    loop {
        let body = attempt(positions, normals, lights, source, coarser);
        coarser *= 1.2;
        if body.len() / 3 <= budget(positions) || coarser > COARSEST {
            return body;
        }
    }
}

/// A coarser body for a robot far away, at most `triangles` of them where the shape allows. It
/// keeps the authored colours in its vertices and reads no texture.
pub fn far(
    positions: &[V3],
    normals: &[V3],
    colors: &[V3],
    source: &[u32],
    triangles: usize,
) -> Vec<u32> {
    let tolerance = extent(positions) * ERROR;
    let mut at = HashMap::new();
    let mut place = |i: u32| {
        #[allow(clippy::cast_possible_truncation)]
        let key = positions[i as usize].map(|x| (x * 50_000.).round() as i32);
        *at.entry(key).or_insert(i)
    };
    // Parts are found by where corners lie, but each keeps its own normal and colour.
    let welded: Vec<u32> = source.iter().map(|&i| place(i)).collect();
    let keep = large(positions, &welded, tolerance);
    let mut indices: Vec<u32> = source
        .as_chunks::<3>()
        .0
        .iter()
        .zip(keep)
        .filter(|(_, keep)| *keep)
        .flat_map(|(triangle, _)| *triangle)
        .collect();
    if indices.is_empty() {
        indices = source.to_vec();
    }
    let attributes: Vec<f32> = normals
        .iter()
        .zip(colors)
        .flat_map(|(n, c)| [*n, *c].concat())
        .collect();
    let reduced = simplify_with_attributes_and_locks_decoder(
        &indices,
        positions,
        &attributes,
        &[FAR_SHADING; 6],
        6 * size_of::<f32>(),
        &vec![false; positions.len()],
        triangles * 3,
        FAR_ERROR,
        SimplifyOptions::Permissive | SimplifyOptions::Prune,
        None,
    );
    let seen = visible(positions, &reduced);
    if seen.is_empty() { indices } else { seen }
}

fn attempt(
    positions: &[V3],
    normals: &[V3],
    lights: &[u32],
    source: &[u32],
    coarser: f32,
) -> Vec<u32> {
    let tolerance = (extent(positions) * ERROR).max(LEAST_ERROR) * coarser;
    // Hard edges and texture seams split vertices. The body gets its own later, so join them.
    let mut at = HashMap::new();
    let welded: Vec<u32> = source
        .iter()
        .map(|&i| {
            // To the 50th of a millimetre: exports leave gaps of rounding.
            #[allow(clippy::cast_possible_truncation)]
            let place = positions[i as usize].map(|x| (x * 50_000.).round() as i32);
            let key = (place, lights[i as usize]);
            *at.entry(key).or_insert(i)
        })
        .collect();
    let mut groups: HashMap<u32, Vec<u32>> = HashMap::new();
    for triangle in welded.as_chunks::<3>().0 {
        let [a, b, c] = *triangle;
        if a != b && b != c && a != c {
            let light = lights[a as usize];
            groups.entry(light).or_default().extend(triangle);
        }
    }
    let mut out = Vec::new();
    let mut lights: Vec<_> = groups.keys().copied().collect();
    lights.sort_unstable();
    for light in lights {
        let indices = groups.remove(&light).unwrap();
        let mut found = parts(positions, &indices);
        if light == 0 && found.iter().any(|part| part.solid(positions, tolerance)) {
            // The rest is texture. A piece made only of small parts is not a detail of anything.
            found.retain(|part| part.solid(positions, tolerance));
        }
        for part in found {
            // A plate thinner than the tolerance can fold inside out. Risk it only over budget.
            let most = tolerance.min(part.thickness / 3. * coarser.powi(3));
            let error = if light == 0 {
                most
            } else {
                LIGHT_ERROR.max(most * LIGHT)
            };
            out.extend(collapsed(positions, part.indices, error));
        }
    }
    // Last, so that the edges collapsed above belong to closed surfaces and open no seam.
    let seen = visible(positions, &out);
    let mut out = if seen.is_empty() { out } else { seen };
    // Where thin walls did fold, the side that shows is the back. Turn it to the front.
    for triangle in out.as_chunks_mut::<3>().0 {
        let [a, b, c] = triangle.map(|i| positions[i as usize]);
        let facing = cross(sub(b, a), sub(c, a));
        let authored: f32 = triangle
            .iter()
            .map(|&i| dot(facing, normals[i as usize]))
            .sum();
        if authored < 0. {
            triangle.swap(1, 2);
        }
    }
    out
}

/// `indices` with edges collapsed within `error` metres, or less where nothing would be left.
fn collapsed(positions: &[V3], indices: Vec<u32>, mut error: f32) -> Vec<u32> {
    for _ in 0..6 {
        let reduced = simplify_decoder(
            &indices,
            positions,
            0,
            error,
            SimplifyOptions::ErrorAbsolute | SimplifyOptions::Permissive | SimplifyOptions::Prune,
            None,
        );
        if !reduced.is_empty() {
            return reduced;
        }
        error *= 0.6;
    }
    indices
}

/// Triangles that hang together.
struct Part {
    /// Their places in the piece, and their corners.
    triangles: Vec<usize>,
    indices: Vec<u32>,
    thickness: f32,
}

impl Part {
    /// Whether it shapes the piece of `positions`, rather than being drawn on it.
    fn solid(&self, positions: &[V3], tolerance: f32) -> bool {
        let points: Vec<V3> = self
            .indices
            .iter()
            .map(|&i| positions[i as usize])
            .collect();
        let [whole, own] = [extent(positions), extent(&points)];
        let small = (whole * SMALL).max(LEAST_SMALL);
        // A rail or a blade is flat too, but it reaches across the piece.
        own > whole * SPAN || own > small && self.thickness > tolerance * FLAT
    }
}

fn parts(positions: &[V3], indices: &[u32]) -> Vec<Part> {
    let mut parent: Vec<usize> = (0..positions.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let triangles = indices.as_chunks::<3>().0;
    for triangle in triangles {
        for pair in triangle.windows(2) {
            let [a, b] = [pair[0], pair[1]].map(|i| root(&mut parent, i as usize));
            parent[b] = a;
        }
    }
    let mut found: std::collections::BTreeMap<usize, Part> = std::collections::BTreeMap::new();
    for (id, triangle) in triangles.iter().enumerate() {
        let part = found
            .entry(root(&mut parent, triangle[0] as usize))
            .or_insert(Part {
                triangles: Vec::new(),
                indices: Vec::new(),
                thickness: 0.,
            });
        part.triangles.push(id);
        part.indices.extend(triangle);
    }
    let mut found: Vec<_> = found.into_values().collect();
    for part in &mut found {
        let points: Vec<V3> = part
            .indices
            .iter()
            .map(|&i| positions[i as usize])
            .collect();
        let [low, high] = bounds(&points);
        part.thickness = sub(high, low).into_iter().fold(f32::MAX, f32::min);
    }
    found
}

/// For each triangle, whether its connected part shapes the piece.
fn large(positions: &[V3], indices: &[u32], tolerance: f32) -> Vec<bool> {
    let mut keep = vec![false; indices.len() / 3];
    for part in parts(positions, indices) {
        if part.solid(positions, tolerance) {
            for id in part.triangles {
                keep[id] = true;
            }
        }
    }
    keep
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

/// The longest side of what `positions` spans (metres).
pub fn extent(positions: &[V3]) -> f32 {
    let [low, high] = bounds(positions);
    sub(high, low).into_iter().fold(0., f32::max)
}

/// The triangles of a rigid piece that some direction outside it sees, from either side as the
/// kits' materials draw both. Each piece is looked at alone, so what another one uncovers as it
/// moves stays.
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
                        look(positions, triangles, view, &mut Seen::Any(&mut seen));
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

/// For each triangle of a body, how much of it shows from outside, all directions together: 1 for
/// an outer face, little for one mostly covered by others. The bake spends its texels by it.
pub fn shown(positions: &[V3], indices: &[u32]) -> Vec<f32> {
    let triangles = indices.as_chunks::<3>().0;
    let mut pixels = vec![[0u32; 2]; triangles.len()];
    for view in 0..VIEWS {
        look(positions, triangles, view, &mut Seen::Pixels(&mut pixels));
    }
    #[allow(clippy::cast_precision_loss)]
    let share = |[front, all]: [u32; 2]| front as f32 / all.max(1) as f32;
    // Every face is hidden from half of all directions by the piece itself.
    pixels
        .into_iter()
        .map(|p| (share(p) * 2.).min(1.))
        .collect()
}

/// What to note of a view.
enum Seen<'a> {
    /// Whether a triangle shows at all.
    Any(&'a mut [bool]),
    /// Pixels where it is in front, and where it is.
    Pixels(&'a mut [[u32; 2]]),
}

/// Marks what view `view` sees: every triangle in front at some pixel (one mostly covered still
/// shows its rim), and every one with a point in front, so slivers between pixels count too.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
fn look(positions: &[V3], triangles: &[[u32; 3]], view: usize, seen: &mut Seen<'_>) {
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
    let mut front = vec![(f32::MIN, usize::MAX); PIXELS * PIXELS];
    for (id, triangle) in triangles.iter().enumerate() {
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
                    let depth = w[0] * t[0][2] + w[1] * t[1][2] + w[2] * t[2][2];
                    if let Seen::Pixels(pixels) = seen {
                        pixels[id][1] += 1;
                    }
                    let at = &mut front[y * PIXELS + x];
                    if depth > at.0 {
                        *at = (depth, id);
                    }
                }
            }
        }
    }
    let seen = match seen {
        Seen::Any(seen) => seen,
        Seen::Pixels(pixels) => {
            for &(_, id) in &front {
                if let Some(pixels) = pixels.get_mut(id) {
                    pixels[0] += 1;
                }
            }
            return;
        }
    };
    for &(_, id) in &front {
        if let Some(seen) = seen.get_mut(id) {
            *seen = true;
        }
    }
    // A pixel's depth is its centre's: allow for a slope across it.
    let slack = 2. / scale;
    for (triangle, seen) in triangles.iter().zip(seen.iter_mut()) {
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
                p[2] + slack >= front[p[1] as usize * PIXELS + p[0] as usize].0
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Boxes as an exporter writes them: each face its own four corners. Low and high corner of each.
    fn boxes(sides: &[[V3; 2]]) -> (Vec<V3>, Vec<V3>, Vec<u32>) {
        let (mut positions, mut normals, mut indices) = (Vec::new(), Vec::new(), Vec::new());
        for sides in sides {
            for axis in 0..3 {
                for side in 0..2 {
                    let base = u32::try_from(positions.len()).unwrap();
                    for (u, v) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                        let mut corner = [0.; 3];
                        corner[axis] = sides[side][axis];
                        corner[(axis + 1) % 3] = sides[u][(axis + 1) % 3];
                        corner[(axis + 2) % 3] = sides[v][(axis + 2) % 3];
                        positions.push(corner);
                        let mut normal = [0.; 3];
                        normal[axis] = if side == 1 { 1. } else { -1. };
                        normals.push(normal);
                    }
                    let turn = |t: [u32; 3]| {
                        if side == 1 { t } else { [t[0], t[2], t[1]] }
                    };
                    indices.extend(turn([0, 1, 2]).map(|i| base + i));
                    indices.extend(turn([0, 2, 3]).map(|i| base + i));
                }
            }
        }
        (positions, normals, indices)
    }

    fn body(sides: &[[V3; 2]]) -> (Vec<V3>, Vec<u32>) {
        let (positions, normals, source) = boxes(sides);
        let lights = vec![0; positions.len()];
        let body = reduce(&positions, &normals, &lights, &source);
        (positions, body)
    }

    #[test]
    fn what_is_inside_or_only_a_detail_goes_and_the_outline_stays() {
        let shell = [[0., 0., 0.], [0.4, 0.8, 0.4]];
        let inside = [[0.1, 0.1, 0.1], [0.3, 0.7, 0.3]];
        let bolt = [[0.4, 0.4, 0.2], [0.41, 0.42, 0.22]];
        let stripe = [[0.4, 0.1, 0.1], [0.402, 0.3, 0.12]];
        let (positions, body) = body(&[shell, inside, bolt, stripe]);
        assert_eq!(body.len() / 3, 12, "the shell alone");
        let [low, high] = bounds(
            &body
                .iter()
                .map(|&i| positions[i as usize])
                .collect::<Vec<_>>(),
        );
        assert_eq!([low, high], shell);
    }

    #[test]
    fn a_long_flat_rail_is_part_of_the_outline() {
        let block = [[0., 0., 0.], [0.1, 0.05, 0.05]];
        let rail = [[0., 0.06, 0.], [0.9, 0.061, 0.03]];
        let (positions, body) = body(&[block, rail]);
        let points: Vec<_> = body.iter().map(|&i| positions[i as usize]).collect();
        assert!(extent(&points) > 0.89, "{}", extent(&points));
    }

    #[test]
    fn thin_plates_keep_their_front_outside() {
        let plate = [[0., 0., 0.], [0.3, 0.3, 0.002]];
        let post = [[0.1, 0.1, 0.002], [0.2, 0.2, 0.3]];
        let boxes = [plate, post];
        let (positions, body) = body(&boxes);
        assert!(!body.is_empty());
        for triangle in body.as_chunks::<3>().0 {
            let [a, b, c] = triangle.map(|i| positions[i as usize]);
            let facing = cross(sub(b, a), sub(c, a));
            // Four corners a face, six faces a box: away from the middle of its own box is out.
            let [low, high] = boxes[triangle[0] as usize / 24];
            let out: V3 =
                std::array::from_fn(|k| (a[k] + b[k] + c[k]) / 3. - (low[k] + high[k]) / 2.);
            let authored = dot(facing, out);
            assert!(authored > 0., "{triangle:?} is inside out");
        }
    }
}
