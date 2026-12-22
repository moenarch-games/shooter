use render_engine::{material::TextureData, wgpu::TextureFormat};

/// A single decoded texture. Worker levels stay transferable until an edit or
/// a device upload needs their pixels in Rust.
#[derive(Debug)]
pub enum TextureUpload {
    Local(TextureData),
    #[cfg(target_arch = "wasm32")]
    Worker {
        width: u32,
        height: u32,
        levels: js_sys::Array<js_sys::Uint8Array>,
        srgb: bool,
    },
}

impl TextureUpload {
    pub fn width(&self) -> u32 {
        match self {
            Self::Local(image) => image.width,
            #[cfg(target_arch = "wasm32")]
            Self::Worker { width, .. } => *width,
        }
    }

    pub(crate) fn set_srgb(&mut self) {
        match self {
            Self::Local(image) => image.format = TextureFormat::Rgba8UnormSrgb,
            #[cfg(target_arch = "wasm32")]
            Self::Worker { srgb, .. } => *srgb = true,
        }
    }

    pub(crate) fn pixels(&mut self) -> &mut TextureData {
        #[cfg(target_arch = "wasm32")]
        if let Self::Worker {
            width,
            height,
            levels,
            srgb,
        } = self
        {
            *self = Self::Local(TextureData {
                width: *width,
                height: *height,
                levels: levels.iter().map(|l| l.to_vec()).collect(),
                format: if *srgb {
                    TextureFormat::Rgba8UnormSrgb
                } else {
                    TextureFormat::Rgba8Unorm
                },
                sampler: Default::default(),
            });
        }
        match self {
            Self::Local(image) => image,
            #[cfg(target_arch = "wasm32")]
            Self::Worker { .. } => unreachable!(),
        }
    }
}
