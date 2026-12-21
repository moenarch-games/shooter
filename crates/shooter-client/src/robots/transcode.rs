//! Move Basis transcoding off the browser event loop. Texture dimensions and mip
//! order come from the same decoder on both paths. Only the scene knows sRGB.
use super::{kit, load::Files};
use js_sys::{Array, Uint8Array};
use render_engine::material::{Sampler, TextureData};
use render_engine::wgpu;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(raw_module = "./textures.js")]
extern "C" {
    #[wasm_bindgen(js_name = beforeFirstUpload)]
    pub(crate) async fn before_first_upload();

    #[wasm_bindgen(catch)]
    async fn transcode(module: JsValue, inputs: Array) -> Result<JsValue, JsValue>;
}

#[wasm_bindgen(js_name = transcodeTexture)]
pub fn texture(bytes: &[u8]) -> Result<Array, JsValue> {
    let image = kit::decode_texture(bytes, false, kit::SKIPPED_MIPS)?;
    let result = Array::of2(&image.width.into(), &image.height.into());
    for bytes in image.levels {
        result.push(&Uint8Array::from(bytes.as_slice()));
    }
    Ok(result)
}

pub async fn prepare(files: &Files) -> HashMap<String, TextureData> {
    // load::fetch verified each complete archive before exposing its contents.
    let mut paths = Vec::new();
    let inputs = Array::new();
    for (path, bytes) in files {
        if path.ends_with(".ktx2") {
            paths.push(path.clone());
            inputs.push(&Uint8Array::from(bytes.as_slice()));
        }
    }
    if paths.is_empty() {
        return HashMap::new();
    }
    let Ok(result) = transcode(wasm_bindgen::module(), inputs).await else {
        crate::log("texture worker unavailable, decoding locally");
        return HashMap::new();
    };
    paths
        .into_iter()
        .zip(Array::from(&result).iter())
        .filter_map(|(path, value)| Some((path, unpack(&value)?)))
        .collect()
}

fn unpack(value: &JsValue) -> Option<TextureData> {
    let parts = value.dyn_ref::<Array>()?;
    let width = parts.get(0).as_f64()? as u32;
    let height = parts.get(1).as_f64()? as u32;
    let levels = parts
        .iter()
        .skip(2)
        .map(|v| Some(v.dyn_ref::<Uint8Array>()?.to_vec()))
        .collect::<Option<Vec<_>>>()?;
    if width == 0 || height == 0 || levels.is_empty() {
        return None;
    }
    Some(TextureData {
        width,
        height,
        levels,
        format: wgpu::TextureFormat::Rgba8Unorm,
        sampler: Sampler::default(),
    })
}
