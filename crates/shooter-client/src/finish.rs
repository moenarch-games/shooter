//! Apply Blender's weather masks to the pinned arena atlas once, before upload.
//! Keep the normal, emissive, occlusion and alpha channels intact.
use crate::robots::kit::KitData;
use render_engine::material::TextureData;

const MASKS: &[u8] = include_bytes!("../assets/arena-wear.rg");
const CELL_BYTES: usize = 2 + 2 * (128 * 128 + 64 * 64 + 32 * 32 + 16 * 16 + 8 * 8 + 4 * 4);

pub(super) fn weather(kit: &mut KitData) -> Result<(), String> {
    let [metal] = kit.materials.as_slice() else {
        return Err("arena finish requires the shared arena-metal atlas".into());
    };
    for (id, orm) in [(metal.color, false), (metal.metallic_roughness, true)] {
        let texture = &mut kit.textures[id.ok_or("arena-metal lacks colour or roughness")?];
        apply(texture.pixels(), orm)?;
    }
    Ok(())
}

fn apply(texture: &mut TextureData, orm: bool) -> Result<(), String> {
    if texture.width != texture.height || !texture.width.is_power_of_two() || texture.width < 512 {
        return Err("unsupported arena-metal atlas dimensions".into());
    }
    for cell in MASKS.as_chunks::<CELL_BYTES>().0 {
        let mut masks = &cell[2..];
        let mut n = 128;
        for (i, pixels) in texture.levels.iter_mut().enumerate() {
            let width = (texture.width as usize) >> i;
            let size = width / 4;
            if size < 4 {
                break;
            }
            while n > size {
                masks = &masks[2 * n * n..];
                n /= 2;
            }
            let x0 = usize::from(cell[0]) * size;
            let y0 = usize::from(cell[1]) * size;
            for y in 0..size {
                for x in 0..size {
                    let k = 2 * ((y * n / size) * n + x * n / size);
                    let dirt = u32::from(masks[k]);
                    let chip = u32::from(masks[k + 1]) / 3;
                    let index = 4 * ((y0 + y) * width + x0 + x);
                    let p = &mut pixels[index..index + 4];
                    if orm {
                        p[1] = mix(p[1].saturating_add(masks[k] / 5), 65, chip);
                        p[2] = mix(p[2], 220, chip);
                    } else {
                        for (v, steel) in p.iter_mut().zip([136, 148, 155]) {
                            *v = mix(mix(*v, 24, dirt / 4), steel, chip);
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn mix(old: u8, new: u8, amount: u32) -> u8 {
    u8::try_from((u32::from(old) * (255 - amount) + u32::from(new) * amount) / 255)
        .expect("bounded blend")
}

#[test]
fn weather_preserves_alpha_occlusion_and_unpainted_cells() {
    let mut t = TextureData {
        width: 512,
        height: 512,
        format: render_engine::wgpu::TextureFormat::Rgba8Unorm,
        levels: vec![vec![155; 512 * 512 * 4]],
        sampler: Default::default(),
    };
    assert_eq!(MASKS.len(), 5 * CELL_BYTES);
    apply(&mut t, true).unwrap();
    let data = &t.levels[0];
    assert!(
        data.as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[0] == 155 && p[3] == 155)
    );
    assert!(
        data.as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[1] != 155 && p[2] != 155)
    );
    assert!(data[256 * 512 * 4..].iter().all(|v| *v == 155));
    t.width = 256;
    assert!(apply(&mut t, false).is_err());
}
