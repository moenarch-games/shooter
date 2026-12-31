//! Browser bridge to render-engine's WorldMirror and ParticleEmitter.
//! The mirror owns the scene. The page paints UI items over it in frame pixels.
use crate::{
    gfx::{Sheet, World},
    prefs::Graphics,
    ui::Item,
};
use render_engine::{
    material::TextureData,
    particles::{ColorBlend, Emitter, InitModifier, Orient, ParticleBlend, ShapeDimension, Value},
    scene::Scene,
};
use serde_json::{Value as Json, json};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(raw_module = "./webgl.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    pub async fn start(canvas: JsValue) -> Result<JsValue, JsValue>;
    pub fn render_busy(drain: bool) -> bool;
    pub fn standard_pending() -> bool;
    pub fn grade(temperature: f32, saturation: f32, highlights: f32);
    fn add_sheet(width: u32, height: u32, pixels: Vec<u8>) -> u32;
    fn add_emitter(description: &str) -> u32;
    pub fn burst(id: u32, count: u32, transform: &[f32]);
    #[wasm_bindgen(catch)]
    pub fn import_texture(
        id: u32,
        width: u32,
        height: u32,
        srgb: bool,
        levels: js_sys::Array<js_sys::Uint8Array>,
    ) -> Result<(), JsValue>;
    #[wasm_bindgen(catch)]
    pub fn upload(commands: &str, data: &[u8]) -> Result<(), JsValue>;
    #[wasm_bindgen(catch)]
    fn draw(
        commands: &str,
        data: &[u8],
        scene: &str,
        ui: &[f32],
        size: &[u32],
        scale: f32,
        full_resolution: bool,
        steps: u32,
        dt: f32,
        prefix: usize,
        suffix: usize,
    ) -> Result<(), JsValue>;
}

pub fn requested() -> bool {
    crate::web::query("renderer").as_deref() == Some("webgl2")
}

pub fn error(reason: JsValue) -> String {
    format!("WebGL 2: {}", js_sys::Error::from(reason).to_string())
}

fn scalar(value: Value<f32>) -> Json {
    mapped(value, |v| json!(v))
}

fn mapped<T>(value: Value<T>, encode: impl Fn(T) -> Json) -> Json {
    match value {
        Value::Const(v) => encode(v),
        Value::Uniform { min, max } => json!({"min":encode(min),"max":encode(max)}),
    }
}

/// The page keeps `picture` (sRGB) for the emitters that play it.
pub fn sheet(picture: &TextureData) -> u32 {
    add_sheet(picture.width, picture.height, picture.levels[0].clone())
}

// Shipped effects use burst-only emitters with overwrite colour gradients.
pub fn emitter(e: &Emitter, sprite: Option<&[u8]>, sheet: Option<Sheet>) -> u32 {
    let init: Vec<_> = e.init.iter().map(|&modifier| match modifier {
        InitModifier::PositionSphere { center, radius, dimension } => {
            let dimension = if dimension == ShapeDimension::Volume { "volume" } else { "surface" };
            json!({"kind": "positionSphere", "center": center.to_array(), "radius": radius, "dimension": dimension})
        }
        InitModifier::VelocitySphere { center, speed } => {
            json!({"kind": "velocitySphere", "center": center.to_array(), "speed": scalar(speed)})
        }
        InitModifier::VelocityCone { direction, spread, speed } => {
            json!({"kind": "velocityCone", "direction": direction.to_array(), "spread": spread, "speed": scalar(speed)})
        }
        InitModifier::Velocity(v) => json!({"kind":"velocity","value":mapped(v, |x| json!(x.to_array()))}),
        InitModifier::Position(v) => json!({"kind":"position","value":mapped(v, |x| json!(x.to_array()))}),
        InitModifier::Color(v) => json!({"kind":"color","value":mapped(v, |x| json!(x.to_array()))}),
        InitModifier::Lifetime(v) => json!({"kind":"lifetime","value":scalar(v)}),
        InitModifier::Size(v) => json!({"kind":"size","value":scalar(v)}),
        InitModifier::Age(v) => json!({"kind":"age","value":scalar(v)}),
    }).collect();
    let sizes = e.size_over_life.as_ref().map(|g| {
        g.keys
            .iter()
            .map(|(t, v)| (*t, v.to_array()))
            .collect::<Vec<_>>()
    });
    let colors = e.color_over_life.as_ref().map(|g| {
        let gradient = g
            .gradient
            .keys
            .iter()
            .map(|(t, v)| (*t, v.to_array()))
            .collect::<Vec<_>>();
        let blend = match g.blend {
            ColorBlend::Overwrite => "overwrite",
            ColorBlend::Multiply => "multiply",
            ColorBlend::Add => "add",
        };
        json!({"gradient": gradient, "blend": blend})
    });
    add_emitter(&json!({
        "capacity":e.capacity,"seed":e.seed,"init":init,"active":e.active,
        "spawner":{"count":e.spawner.count,"spawnDuration":e.spawner.spawn_duration,"period":e.spawner.period,"cycles":e.spawner.cycles},
        "accel":e.accel.to_array(),"roundness":e.roundness,"depthFade":e.depth_fade,
        "orient":if e.orient==Orient::AlongVelocity {"alongVelocity"}else{"cameraPlane"},
        "blend":if e.blend==ParticleBlend::Alpha {"alpha"}else{"add"},
        "sizeOverLife":sizes,"colorOverLife":colors,"sprite":sprite,
        "sheet":sheet.map(|s| json!({"id":s.id,"grid":s.grid.to_array(),"frames":s.frames}))
    }).to_string())
}

/// Keep the last submitted HUD and reuse both packing buffers. The page and
/// worker consume the same ordered edits, even with two draws outstanding.
#[derive(Default)]
pub(super) struct Hud {
    previous: Vec<f32>,
    next: Vec<f32>,
}

fn common_prefix(a: &[f32], b: &[f32]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

#[allow(clippy::cast_precision_loss, clippy::too_many_arguments)]
pub(super) fn render(
    hud: &mut Hud,
    world: &mut World,
    scene: &Scene,
    ui: &[Item],
    size: (u32, u32),
    graphics: Graphics,
    steps: u32,
    trace: Option<&mut crate::trace::Trace>,
) -> Result<(), String> {
    let changes = world.world.mirror_changes(&[]);
    // Ten floats per item. A negative tag encodes a glyph, zero a filled
    // rectangle, and a positive tag the mirror's texture id plus one.
    let items = &mut hud.next;
    items.clear();
    items.reserve(ui.len() * 10);
    for &item in ui {
        let (tag, at, extent, radius, color) = match item {
            Item::Glyph {
                pen,
                character,
                size,
                color,
            } => (
                -(character as u32 as f32),
                pen,
                render_engine::glam::Vec2::splat(size),
                0.,
                color,
            ),
            Item::Rect {
                position,
                size,
                radius,
                color,
            } => (0., position, size, radius, color),
            Item::Image {
                position,
                size,
                radius,
                color,
                texture,
            } => {
                let Some(id) = world.mirror_texture(texture) else {
                    continue;
                };
                (id as f32 + 1., position, size, radius, color)
            }
        };
        items.extend([
            tag, at.x, at.y, extent.x, extent.y, radius, color.x, color.y, color.z, color.w,
        ]);
    }
    // Send only the changed span. Matching from both ends retains the
    // tail even when inserting or removing a variable number of items.
    let prefix = common_prefix(&hud.previous, items);
    let suffix = hud.previous[prefix..]
        .iter()
        .rev()
        .zip(items[prefix..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let patch = &items[prefix..items.len() - suffix];
    let description = render_engine::mirror::scene_json(scene);
    let uploads = std::mem::take(&mut world.pending_upload_bytes);
    let mesh_batches = std::mem::take(&mut world.pending_mesh_batches);
    if let Some(trace) = trace {
        trace.frame.mesh_batches = mesh_batches;
        trace.frame.mirror_bytes = Some(
            uploads
                + changes.commands.len()
                + changes.data.len()
                + description.len()
                + std::mem::size_of_val(patch)
                + 16, // width, height and two 32-bit retained lengths
        );
    }
    let result = draw(
        &changes.commands,
        &changes.data.contiguous(),
        &description,
        patch,
        &[size.0, size.1],
        graphics.render_scale(),
        graphics.full_resolution(),
        steps,
        1. / f32::from(shooter_sim::TICK_HZ),
        prefix,
        suffix,
    );
    if result.is_ok() {
        std::mem::swap(&mut hud.previous, &mut hud.next);
    } else {
        hud.previous.clear();
    }
    result.map_err(error)
}
