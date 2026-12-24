//! The Workshop's pictures: every catalogue part, the aim arms and the builds to start from,
//! rendered from the kits as the match draws them, cut out and packed into one sheet
//! (`parts.png`) whose cells `parts.txt` names in order. `scripts/part-pictures.sh` runs this and
//! puts both in `crates/shooter-client/assets`.

use render_engine::glam::Vec3;
use shooter_client::builder::pictures;
use shooter_client::builder::view::{Builder, Stage, arm_alone, workshop_builds};
use shooter_client::gpu::Gpu;
use shooter_client::robots::{self, Robots};
use shooter_sim::aim::ArmSize;
use shooter_sim::robot::{BETA, Kind, Power};

const SIZE: (u32, u32) = (1024, 768);
const MARGIN: usize = 5;

/// What the world shows from `eye`, rendered over black and over white, as straight-alpha RGBA:
/// where the two agree the subject covers the pixel.
fn cut_out(gpu: &mut Gpu, eye: Vec3, target: Vec3) -> Result<Vec<[f32; 4]>, String> {
    let mut shot = |clear: f32| -> Result<Vec<u8>, String> {
        let mut scene = shooter_client::scene::frame(
            eye,
            (target - eye).normalize(),
            Vec::new(),
            &shooter_client::scene::Lighting::GREYBOX,
        );
        scene.clear_color = Vec3::splat(clear);
        gpu.render(&mut scene, &[], 0)?;
        gpu.render(&mut scene, &[], 0)?;
        Ok(gpu.read_frame()?.2)
    };
    let (black, white) = (shot(0.0)?, shot(1.0)?);
    let span = (f32::from(white[0]) - f32::from(black[0])).max(1.0);
    Ok(black
        .chunks(4)
        .zip(white.chunks(4))
        .map(|(b, w)| {
            let gap: f32 = (0..3)
                .map(|c| f32::from(w[c]) - f32::from(b[c]))
                .sum::<f32>()
                / 3.0;
            let alpha = (1.0 - gap / span).clamp(0.0, 1.0);
            let colour = |c: usize| (f32::from(b[c]) / alpha.max(0.02)).min(255.0);
            [colour(0), colour(1), colour(2), alpha]
        })
        .collect())
}

/// `pixels` cropped to what shows and averaged down into one cell of the sheet.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]
fn fit(pixels: &[[f32; 4]], cell: (usize, usize)) -> Result<Vec<u8>, String> {
    let width = SIZE.0 as usize;
    let (mut low, mut high) = ((width, SIZE.1 as usize), (0, 0));
    for (index, pixel) in pixels.iter().enumerate() {
        if pixel[3] > 0.15 {
            let (x, y) = (index % width, index / width);
            low = (low.0.min(x), low.1.min(y));
            high = (high.0.max(x + 1), high.1.max(y + 1));
        }
    }
    if low.0 >= high.0 {
        return Err("nothing drawn".into());
    }
    let (w, h) = ((high.0 - low.0) as f32, (high.1 - low.1) as f32);
    let room = ((cell.0 - 2 * MARGIN) as f32, (cell.1 - 2 * MARGIN) as f32);
    let step = (w / room.0).max(h / room.1);
    let centre = (low.0 as f32 + w / 2.0, low.1 as f32 + h / 2.0);
    let mut out = Vec::with_capacity(cell.0 * cell.1 * 4);
    for y in 0..cell.1 {
        for x in 0..cell.0 {
            let left = centre.0 + (x as f32 - cell.0 as f32 / 2.0) * step;
            let top = centre.1 + (y as f32 - cell.1 as f32 / 2.0) * step;
            let (mut sum, mut count) = ([0.0_f32; 4], 0.0_f32);
            for py in top.floor() as i64..(top + step).ceil() as i64 {
                for px in left.floor() as i64..(left + step).ceil() as i64 {
                    count += 1.0;
                    if (0..i64::from(SIZE.0)).contains(&px) && (0..i64::from(SIZE.1)).contains(&py)
                    {
                        let pixel = pixels[py as usize * width + px as usize];
                        for channel in 0..3 {
                            sum[channel] += pixel[channel] * pixel[3];
                        }
                        sum[3] += pixel[3];
                    }
                }
            }
            for colour in &sum[..3] {
                out.push((colour / sum[3].max(1e-3)).round().min(255.0) as u8);
            }
            out.push((sum[3] / count.max(1.0) * 255.0).round() as u8);
        }
    }
    Ok(out)
}

fn main() -> Result<(), String> {
    let out = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "target/part-pictures".into()),
    );
    std::fs::create_dir_all(&out).map_err(|error| error.to_string())?;
    let mut gpu = Gpu::offscreen(SIZE.0, SIZE.1)?;
    let mut robots = Robots::new(&mut gpu.world, robots::load::read()?)?;
    let cell = pictures::CELL;
    let mut cells: Vec<(String, Vec<u8>)> = Vec::new();

    // The parts, lying as they lie about in a match.
    for part in BETA
        .parts
        .iter()
        .filter(|part| part.kind != Kind::Chassis(Power::Combustion))
    {
        robots.salvage(&mut gpu.world, &[(1, part.key, Vec3::ZERO, false)]);
        let longest = f32::from(*part.cells.iter().max().unwrap_or(&1)) * 0.2;
        let target = Vec3::new(0.0, 0.1, 0.0);
        let eye = target + Vec3::new(0.62, 0.5, 0.75).normalize() * (longest * 2.6 + 0.35);
        let pixels = cut_out(&mut gpu, eye, target)?;
        cells.push((part.key.to_owned(), fit(&pixels, cell)?));
        robots.salvage(&mut gpu.world, &[]);
        println!("{}", part.key);
    }

    // The aim arms and the builds to start from, standing on the bench.
    let arms = [ArmSize::Small, ArmSize::Large]
        .map(|size| (pictures::arm_name(size).to_owned(), arm_alone(size)));
    let builds = workshop_builds()
        .into_iter()
        .map(|(name, build)| (pictures::build_name(name), build));
    for (name, build) in arms.into_iter().chain(builds) {
        let mut builder = Builder::new(build, Stage::Setup);
        builder.look_from(0.6, 0.28);
        for _ in 0..2 {
            builder.frame(Some((&mut gpu.world, &mut robots)), SIZE.0, SIZE.1, 0.0);
        }
        let (eye, target) = builder.view_line();
        let pixels = cut_out(&mut gpu, eye, target)?;
        cells.push((name.clone(), fit(&pixels, cell)?));
        println!("{name}");
    }

    let columns = pictures::COLUMNS;
    let (width, height) = (columns * cell.0, cells.len().div_ceil(columns) * cell.1);
    let mut sheet = vec![0; width * height * 4];
    for (index, (_, pixels)) in cells.iter().enumerate() {
        let (left, top) = (index % columns * cell.0, index / columns * cell.1);
        for y in 0..cell.1 {
            let from = y * cell.0 * 4;
            let to = ((top + y) * width + left) * 4;
            sheet[to..to + cell.0 * 4].copy_from_slice(&pixels[from..from + cell.0 * 4]);
        }
    }
    let file = std::fs::File::create(out.join("parts.png")).map_err(|error| error.to_string())?;
    #[allow(clippy::cast_possible_truncation)]
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&sheet))
        .map_err(|error| error.to_string())?;
    let names: Vec<_> = cells.into_iter().map(|(name, _)| name).collect();
    std::fs::write(out.join("parts.txt"), names.join("\n") + "\n").map_err(|e| e.to_string())
}
