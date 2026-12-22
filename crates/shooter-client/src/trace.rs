//! Optional frame observations shared by live and scripted play. All clocks live in the
//! client. The browser test installs a callback before startup, native uses SHOOTER_TRACE=1.
//! Emit after timing, including for menu frames and early returns from the game loop.
pub(crate) mod gpu;
use shooter_sim::session::StepBoundary;
use web_time::Instant;

#[derive(Default)]
pub(crate) struct Frame {
    pub ticks: u32,
    pub mirror_bytes: Option<usize>,
    pub mesh_batches: usize,
    pub shots: usize,
    pub capped: bool,
    pub locked_motion: Option<[f64; 2]>,
    pub tick_ms: f64,
    pub decode_ms: f64,
    pub render_ms: f64,
    pub rendered: bool,
    pub prepare_ms: Option<f64>,
    pub draws: Option<u32>,
    pub passes: Option<u32>,
    pub uploads: Option<u32>,
    pub writes: Option<u32>,
    decisions_ms: Option<f64>,
    physics_ms: Option<f64>,
}

pub(crate) struct Trace {
    pub frame: Frame,
    timing: Option<Box<gpu::Timing>>,
    #[cfg(target_arch = "wasm32")]
    send: js_sys::Function,
    #[cfg(not(target_arch = "wasm32"))]
    origin: Instant,
    start_ms: f64,
    started: Instant,
    section: Instant,
}

impl Trace {
    pub fn requested() -> Option<Self> {
        #[cfg(target_arch = "wasm32")]
        let send = {
            use wasm_bindgen::JsCast;
            js_sys::Reflect::get(web_sys::window()?.as_ref(), &"shooterTraceFrame".into())
                .ok()?
                .dyn_into()
                .ok()?
        };
        #[cfg(not(target_arch = "wasm32"))]
        if std::env::var("SHOOTER_TRACE").as_deref() != Ok("1") {
            return None;
        }
        let now = Instant::now();
        Some(Self {
            frame: Frame::default(),
            timing: None,
            #[cfg(target_arch = "wasm32")]
            send,
            #[cfg(not(target_arch = "wasm32"))]
            origin: now,
            start_ms: 0.,
            started: now,
            section: now,
        })
    }

    pub fn begin(&mut self) {
        self.frame = Frame::default();
        self.started = Instant::now();
        #[cfg(target_arch = "wasm32")]
        let start = crate::web::now();
        #[cfg(not(target_arch = "wasm32"))]
        let start = self.origin.elapsed().as_secs_f64() * 1000.;
        self.start_ms = start;
    }

    pub fn boundary(&mut self, point: StepBoundary) {
        match point {
            StepBoundary::DecisionsStart | StepBoundary::PhysicsStart => {
                self.section = Instant::now()
            }
            StepBoundary::DecisionsEnd => {
                *self.frame.decisions_ms.get_or_insert(0.) +=
                    self.section.elapsed().as_secs_f64() * 1000.;
            }
            StepBoundary::PhysicsEnd => {
                *self.frame.physics_ms.get_or_insert(0.) +=
                    self.section.elapsed().as_secs_f64() * 1000.;
            }
        }
    }

    pub fn finish(&self, tick: Option<u32>, assets_ready: bool, ok: bool) {
        let work = self.started.elapsed().as_secs_f64() * 1000.;
        let f = &self.frame;
        let row = serde_json::json!({
            "mirrorBytes": f.mirror_bytes, "meshBatches": f.mesh_batches, "shots": f.shots, "lockedMotion": f.locked_motion, "assetsReady": assets_ready,
            "startMs": self.start_ms, "workMs": work, "tick": tick,
            "ticks": f.ticks, "capped": f.capped, "tickMs": f.tick_ms,
            "decisionsMs": f.decisions_ms, "physicsStepMs": f.physics_ms,
            "decodeMs": f.decode_ms, "renderMs": f.render_ms, "prepareMs": f.prepare_ms,
            "draws": f.draws, "passes": f.passes, "instanceUploads": f.uploads,
            "instanceWrites": f.writes, "rendered": f.rendered, "ok": ok
        });
        #[cfg(target_arch = "wasm32")]
        let _ = self
            .send
            .call1(&wasm_bindgen::JsValue::NULL, &row.to_string().into());
        #[cfg(not(target_arch = "wasm32"))]
        eprintln!("shooter-frame {row}");
    }
}
