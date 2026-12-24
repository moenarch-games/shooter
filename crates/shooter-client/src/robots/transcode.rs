//! Move Basis transcoding off the browser event loop. Texture dimensions and mip
//! order come from the same decoder on both paths. Only the scene knows sRGB.
use super::{kit, load::Files};
use crate::gfx::TextureUpload;
use js_sys::{Array, Uint8Array};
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
    let image = kit::decode_texture(bytes, false, kit::skipped_mips(bytes))?;
    let result = Array::of2(&image.width.into(), &image.height.into());
    for bytes in image.levels {
        result.push(&Uint8Array::from(bytes.as_slice()));
    }
    Ok(result)
}

/// `models`: also the embedded models' atlas, for the load that draws robots.
pub async fn prepare(files: &Files, models: bool) -> HashMap<String, TextureUpload> {
    // load::fetch verified each complete archive before exposing its contents.
    let mut paths = Vec::new();
    let inputs = Array::new();
    for (path, bytes) in files {
        if path.ends_with(".ktx2") {
            paths.push(path.clone());
            inputs.push(&Uint8Array::from(bytes.as_slice()));
        }
    }
    for (path, bytes) in kit::MODELS.into_iter().filter(|_| models) {
        paths.push(path.to_owned());
        inputs.push(&Uint8Array::from(bytes));
    }
    if paths.is_empty() {
        return HashMap::new();
    }
    let Ok(result) = transcode(wasm_bindgen::module(), inputs).await else {
        crate::log("texture worker unavailable, decoding locally");
        return HashMap::new();
    };
    let Some(images) = result
        .dyn_ref::<Array>()
        .filter(|v| v.length() as usize == paths.len())
    else {
        return HashMap::new();
    };
    paths
        .into_iter()
        .zip(images.iter())
        .filter_map(|(path, value)| Some((path, unpack(&value)?)))
        .collect()
}

// Keep the worker's owned arrays outside linear memory until the consumer is
// known. A malformed reply leaves the original pinned file for local decode.
fn unpack(value: &JsValue) -> Option<TextureUpload> {
    let parts = value.dyn_ref::<Array>()?;
    let dimension = |i| {
        let n = parts.get(i).as_f64()?;
        (n > 0. && n <= f64::from(u32::MAX) && n.fract() == 0.).then_some(n as u32)
    };
    let width = dimension(0)?;
    let height = dimension(1)?;
    let levels = parts.slice(2, parts.length());
    if levels.length() == 0 || levels.length() > width.max(height).ilog2() + 1 {
        return None;
    }
    for (i, level) in levels.iter().enumerate() {
        let len = (width >> i)
            .max(1)
            .checked_mul((height >> i).max(1))?
            .checked_mul(4)?;
        if level.dyn_ref::<Uint8Array>()?.length() != len {
            return None;
        }
    }
    Some(TextureUpload::Worker {
        width,
        height,
        levels: levels.unchecked_into(),
        srgb: false,
    })
}
