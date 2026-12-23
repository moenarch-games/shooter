//! The rifle shell samples eight columns: paint, five magazine cells,
//! a spare column and the tip. Share the palette across all robots.
use crate::gfx::{MaterialId, StandardMaterial, TextureId, World};
use render_engine::{glam::Vec3, material::TextureData, wgpu::TextureFormat};
use shooter_sim::weapons::{Load, RELOAD_TICKS, RIFLE_MAG};

pub(super) struct Indicators {
    loaded: [MaterialId; 6],
    reload: MaterialId,
}

impl Indicators {
    pub fn new(world: &mut World, baked: [TextureId; 2]) -> (Self, StandardMaterial) {
        let ready = material(world, baked, 5, false);
        let loaded = std::array::from_fn(|level| {
            let paint = if level == 5 {
                ready
            } else {
                material(world, baked, level, false)
            };
            world.add_material(&paint)
        });
        let paint = material(world, baked, 0, true);
        let reload = world.add_material(&paint);
        (Self { loaded, reload }, ready)
    }

    pub fn select(&self, load: Load, bullets: u16) -> MaterialId {
        // The cassette changes inside the rear chassis port. The new
        // one comes up lit even though the wrist hasn't returned to aim yet.
        let rounds = match load {
            Load::Reloading(left) if left <= RELOAD_TICKS / 2 => Load::Ready.loaded(bullets),
            Load::Reloading(_) if bullets > 0 => return self.reload,
            _ => load.loaded(bullets),
        };
        let level = (usize::from(rounds) * 5).div_ceil(usize::from(RIFLE_MAG));
        self.loaded[level]
    }
}

fn material(
    world: &mut World,
    baked: [TextureId; 2],
    level: usize,
    reloading: bool,
) -> StandardMaterial {
    let dim = [0, 0, 0, 255];
    let amber = [255, 121, 12, 255];
    let strip = if reloading || level == 1 {
        [255, 19, 1, 255]
    } else if level == 0 {
        dim
    } else {
        amber
    };
    let mut pixels = vec![0, 0, 0, 255];
    for cell in 1..=5 {
        pixels.extend(if cell <= level { strip } else { dim });
    }
    pixels.extend(strip);
    pixels.extend(dim);
    let mask = world.add_texture(&TextureData {
        width: 8,
        height: 1,
        format: TextureFormat::Rgba8Unorm,
        levels: vec![pixels],
        sampler: Default::default(),
    });
    StandardMaterial {
        metallic: 0.38,
        perceptual_roughness: 0.34,
        emissive_texture: Some(mask),
        emissive: Vec3::splat(7_500.),
        baked: Some(baked),
        ..StandardMaterial::default()
    }
}
