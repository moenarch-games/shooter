//! Optional render-engine timestamps. Skip a sample when all readbacks are
//! busy. A frame never waits for a measurement, even when the GPU is behind.
use render_engine::renderer::{FrameTimestamps, Viewport};
use render_engine::wgpu;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

const QUERIES: u32 = 128;

pub(crate) fn feature() -> wgpu::Features {
    #[cfg(target_arch = "wasm32")]
    let enabled = callback().is_some();
    #[cfg(not(target_arch = "wasm32"))]
    let enabled = std::env::var("SHOOTER_TRACE_GPU").as_deref() == Ok("1");
    if enabled {
        wgpu::Features::TIMESTAMP_QUERY
    } else {
        wgpu::Features::empty()
    }
}

#[cfg(target_arch = "wasm32")]
fn callback() -> Option<js_sys::Function> {
    use wasm_bindgen::JsCast;
    js_sys::Reflect::get(web_sys::window()?.as_ref(), &"shooterTraceGpu".into())
        .ok()?
        .dyn_into()
        .ok()
}

pub(crate) struct Timing {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    slots: [Readback; 4],
}

struct Readback {
    buffer: wgpu::Buffer,
    busy: Arc<AtomicBool>,
}

pub(crate) struct Sample<'a> {
    timing: &'a Timing,
    slot: &'a Readback,
    count: u32,
    start_ms: f64,
}

impl Timing {
    fn new(device: &wgpu::Device) -> Self {
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("shooter trace"),
                size: u64::from(QUERIES) * 8,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            set: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("shooter trace"),
                ty: wgpu::QueryType::Timestamp,
                count: QUERIES,
            }),
            resolve: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            slots: std::array::from_fn(|_| Readback {
                buffer: buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
                busy: Arc::default(),
            }),
        }
    }
}

impl super::Trace {
    pub fn sample(&mut self, device: &wgpu::Device, viewport: &Viewport) -> Option<Sample<'_>> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let count = viewport.timestamp_queries();
        if !(2..=QUERIES).contains(&count) {
            return None;
        }
        let timing = self
            .timing
            .get_or_insert_with(|| Box::new(Timing::new(device)));
        let slot = timing
            .slots
            .iter()
            .find(|s| !s.busy.load(Ordering::Acquire))?;
        Some(Sample {
            timing,
            slot,
            count,
            start_ms: self.start_ms,
        })
    }
}

impl Sample<'_> {
    pub fn timestamps(&self) -> FrameTimestamps<'_> {
        FrameTimestamps {
            query_set: &self.timing.set,
            first: 0,
        }
    }

    pub fn resolve(&self, encoder: &mut wgpu::CommandEncoder) {
        encoder.resolve_query_set(&self.timing.set, 0..self.count, &self.timing.resolve, 0);
        encoder.copy_buffer_to_buffer(
            &self.timing.resolve,
            0,
            &self.slot.buffer,
            0,
            u64::from(self.count) * 8,
        );
    }

    pub fn read(self, queue: &wgpu::Queue, viewport: &Viewport) {
        let period = f64::from(queue.get_timestamp_period());
        let labels = viewport.pass_labels();
        let size = u64::from(self.count) * 8;
        let start = self.start_ms;
        let buffer = self.slot.buffer.clone();
        let busy = self.slot.busy.clone();
        busy.store(true, Ordering::Release);
        self.slot
            .buffer
            .slice(..size)
            .map_async(wgpu::MapMode::Read, move |result| {
                if result.is_ok() {
                    if let Ok(data) = buffer.slice(..size).get_mapped_range() {
                        let mut passes = Vec::new();
                        for (label, pair) in labels.iter().zip(data.as_chunks::<16>().0) {
                            let [begin, end] = pair.as_chunks::<8>().0 else {
                                break;
                            };
                            #[allow(clippy::cast_precision_loss)]
                            let ns = u64::from_le_bytes(*end)
                                .saturating_sub(u64::from_le_bytes(*begin))
                                as f64
                                * period;
                            passes.push((label, ns / 1e6));
                        }
                        let row = serde_json::json!({"startMs": start, "gpuPasses": passes,
                        "gpuMs": passes.iter().map(|(_, ms)| ms).sum::<f64>()});
                        #[cfg(target_arch = "wasm32")]
                        if let Some(send) = callback() {
                            let _ =
                                send.call1(&wasm_bindgen::JsValue::NULL, &row.to_string().into());
                        }
                        #[cfg(not(target_arch = "wasm32"))]
                        eprintln!("shooter-gpu {row}");
                    }
                    buffer.unmap();
                }
                busy.store(false, Ordering::Release);
            });
    }
}
