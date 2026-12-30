//! Window and offscreen rendering through render-engine.
use crate::gfx::World;
use crate::prefs::Graphics;
use crate::ui::Atlas;
use crate::ui::Item;
use render_engine::renderer::{
    AmbientOcclusion, AmbientOcclusionDepth, AmbientOcclusionQuality, Bloom, Msaa, Renderer,
    Viewport, Warmup,
};
use render_engine::scene::Scene;
use render_engine::wgpu;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use winit::window::Window;

#[cfg(target_arch = "wasm32")]
pub(crate) mod webgl;

/// Where frames go.
enum Target {
    /// A window's surface, presented each frame.
    Surface {
        surface: wgpu::Surface<'static>,
        config: wgpu::SurfaceConfiguration,
    },
    /// The offscreen profile run's texture (`--frames`): it waits for each frame, and
    /// `--capture` reads some back ([`Gpu::read_frame`]).
    #[cfg(not(target_arch = "wasm32"))]
    Offscreen(wgpu::Texture),
}

struct Device {
    ui: Atlas,
    target: Target,
    /// The sRGB view of the target the renderer writes (WebGPU canvases are not sRGB).
    view_format: wgpu::TextureFormat,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Box<Renderer>,
    viewport: Box<Viewport>,
    alternate: GraphicsWarmup,
}

/// The renderer caches pipelines across viewports. Keep one tiny preview while
/// preparing Standard's synchronous effects, at most one family per menu frame.
/// Each flag belongs to its own request so a late callback after a kit reload
/// cannot release a newer request.
enum GraphicsWarmup {
    Cold,
    PrepareBloom(Box<Viewport>, Arc<AtomicBool>),
    PrepareOcclusion(Box<Viewport>, Arc<AtomicBool>),
    /// Both sample counts have been requested for the currently loaded kits.
    Queued,
}

enum Output {
    Device(Box<Device>),
    #[cfg(target_arch = "wasm32")]
    WebGl {
        worker: bool,
        hud: webgl::Hud,
    },
}

pub struct Gpu {
    graphics: Graphics,
    output: Output,
    pub world: World,
    size: (u32, u32),
}

/// The adapter's device, with unclipped sun-shadow depth and the ambient occlusion's depth
/// formats and storage textures where it has them (render-engine falls back, or leaves the
/// occlusion off, otherwise).
async fn device(adapter: &wgpu::Adapter) -> Result<(wgpu::Device, wgpu::Queue), String> {
    // The ambient occlusion's passes bind 5 storage textures; the default limits allow 4.
    let storage = adapter
        .limits()
        .max_storage_textures_per_shader_stage
        .min(8);
    adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("shooter"),
            required_features: adapter.features()
                & (crate::trace::gpu::feature()
                    | wgpu::Features::DEPTH_CLIP_CONTROL
                    | wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES
                    | wgpu::Features::FLOAT32_FILTERABLE),
            required_limits: wgpu::Limits {
                max_storage_textures_per_shader_stage: storage
                    .max(wgpu::Limits::default().max_storage_textures_per_shader_stage),
                ..wgpu::Limits::default()
            },
            ..Default::default()
        })
        .await
        .map_err(|error| format!("no GPU device: {error}"))
}

/// The render-engine backend and its world for `view_format` at `width`×`height`.
fn engine(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    view_format: wgpu::TextureFormat,
    width: u32,
    height: u32,
    graphics: Graphics,
) -> (Box<Renderer>, Box<Viewport>, World) {
    let renderer = Renderer::new(device, queue, view_format);
    let world = World::engine(render_engine::world::World::new(&renderer));
    // A saved Potato preference should never allocate a full-size multisampled
    // scene just to discard it before the first frame.
    let mut viewport = if graphics.full_resolution() {
        Viewport::new(&renderer, width, height)
    } else {
        Viewport::new(&renderer, 1, 1)
    };
    configure_graphics(&renderer, &mut viewport, graphics);
    viewport.resize(&renderer, width, height);
    (Box::new(renderer), Box::new(viewport), world)
}

/// The glow over emissive parts, flashes and tracers: only light exposed brighter than a sunlit
/// panel blooms, added on top, so lit surfaces neither glow nor dim.
const BLOOM: Bloom = Bloom {
    intensity: 0.3,
    threshold: 0.5,
    threshold_softness: 0.5,
    ..Bloom::EMISSIVE
};

/// Contact shadows where robots stand, in corners and under cover, from the main pass's depth
/// (no second geometry pass).
const AMBIENT_OCCLUSION: AmbientOcclusion = AmbientOcclusion {
    quality: AmbientOcclusionQuality::High,
    radius: 0.9,
    thickness: 0.3,
    depth: AmbientOcclusionDepth::MainPass,
};

fn samples(graphics: Graphics) -> Msaa {
    if graphics.full_resolution() {
        Msaa::Sample4
    } else {
        Msaa::Off
    }
}

/// Keep the overlay at output resolution. Drop the expensive effects before
/// resizing down, and restore them only after the full-size targets are ready.
fn configure_graphics(renderer: &Renderer, viewport: &mut Viewport, graphics: Graphics) {
    if graphics == Graphics::Potato {
        viewport.set_bloom(renderer, None);
        if let Err(error) = viewport.set_ambient_occlusion(renderer, None) {
            crate::log(&format!("disabling ambient occlusion: {error}"));
        }
        viewport.set_msaa(renderer, samples(graphics));
    }
    viewport.set_render_scale(renderer, graphics.render_scale());
    if graphics.full_resolution() {
        viewport.set_msaa(renderer, samples(graphics));
        viewport.set_bloom(renderer, Some(BLOOM));
        if let Err(error) = viewport.set_ambient_occlusion(renderer, Some(AMBIENT_OCCLUSION)) {
            crate::log(&format!("no ambient occlusion: {error}"));
        }
    }
    viewport.set_deband_dither(true);
}

/// Whether the page has `navigator.gpu`.
#[cfg(target_arch = "wasm32")]
fn has_webgpu() -> bool {
    web_sys::window().is_some_and(|window| {
        js_sys::Reflect::get(&window.navigator(), &"gpu".into())
            .is_ok_and(|gpu| !gpu.is_undefined() && !gpu.is_null())
    })
}

impl Gpu {
    pub async fn new(window: Arc<Window>, graphics: Graphics) -> Result<Self, String> {
        #[cfg(target_arch = "wasm32")]
        {
            // A canvas cannot switch context types. Probe the device before creating a surface.
            if !has_webgpu() || webgl::requested() {
                return Self::webgl(&window, graphics).await;
            }
        }
        #[cfg(target_arch = "wasm32")]
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        #[cfg(not(target_arch = "wasm32"))]
        let instance = wgpu::Instance::default();
        let request = async {
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    ..Default::default()
                })
                .await
                .map_err(|error| format!("no GPU adapter: {error}"))?;
            let (device, queue) = device(&adapter).await?;
            Ok::<_, String>((adapter, device, queue))
        }
        .await;
        #[cfg(target_arch = "wasm32")]
        if let Err(error) = &request {
            crate::log(&format!("WebGPU unavailable ({error}), trying WebGL 2"));
            return Self::webgl(&window, graphics).await;
        }
        let (adapter, device, queue) = request?;
        let surface = instance
            .create_surface(window.clone())
            .map_err(|error| format!("no GPU surface: {error}"))?;
        let size = window.inner_size();
        let info = adapter.get_info();
        crate::log(&format!(
            "render-engine on {} ({:?})",
            info.name, info.backend
        ));
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("the surface has no format the adapter supports")?;
        let capabilities = surface.get_capabilities(&adapter);
        if let Some(srgb) = capabilities.formats.iter().copied().find(|f| f.is_srgb()) {
            config.format = srgb;
        }
        let view_format = config.format.add_srgb_suffix();
        if view_format != config.format {
            config.view_formats = vec![view_format];
        }
        config.present_mode = wgpu::PresentMode::AutoVsync;
        let size = (config.width, config.height);
        surface.configure(&device, &config);
        let (renderer, viewport, mut world) = engine(
            &device,
            &queue,
            view_format,
            config.width,
            config.height,
            graphics,
        );
        let ui = Atlas::new(&mut world);
        Ok(Self {
            graphics,
            size,
            output: Output::Device(Box::new(Device {
                target: Target::Surface { surface, config },
                view_format,
                device,
                queue,
                renderer,
                viewport,
                alternate: GraphicsWarmup::Cold,
                ui,
            })),
            world,
        })
    }

    #[cfg(target_arch = "wasm32")]
    async fn webgl(window: &Window, graphics: Graphics) -> Result<Self, String> {
        use winit::platform::web::WindowExtWebSys;
        let canvas = window.canvas().ok_or("Missing game canvas")?;
        let worker = webgl::start(canvas.into())
            .await
            .map_err(webgl::error)?
            .as_bool()
            .unwrap_or(false);
        let size = window.inner_size();
        let mut mirror = render_engine::world::World::mirrored();
        // Batch matching parts across the arena. Splitting at cell boundaries multiplies
        // draw calls in every pass, and the engine already culls individual shadow casters.
        mirror.set_mirror_cell(f32::INFINITY);
        let world = World::engine(mirror);
        crate::log("render-engine on WebGL 2");
        Ok(Self {
            graphics,
            output: Output::WebGl {
                worker,
                hud: webgl::Hud::default(),
            },
            size: (size.width.max(1), size.height.max(1)),
            world,
        })
    }

    /// A `width`×`height` offscreen target on the adapter wgpu picks without a window. As in
    /// render-engine's headless renderer, `WGPU_FORCE_FALLBACK_ADAPTER=1` picks the software
    /// one (lavapipe on a GPU-less Linux runner).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn offscreen(width: u32, height: u32) -> Result<Self, String> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let force_fallback_adapter = std::env::var("WGPU_FORCE_FALLBACK_ADAPTER")
            .is_ok_and(|v| !(v.is_empty() || v == "0" || v == "false"));
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter,
            ..Default::default()
        }))
        .map_err(|error| format!("no GPU adapter: {error}"))?;
        let info = adapter.get_info();
        crate::log(&format!(
            "offscreen render-engine on {} ({:?}, {})",
            info.name, info.backend, info.driver
        ));
        let (device, queue) = pollster::block_on(device(&adapter))?;
        let view_format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen frame"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: view_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let (renderer, viewport, mut world) = engine(
            &device,
            &queue,
            view_format,
            width,
            height,
            Graphics::Standard,
        );
        let ui = Atlas::new(&mut world);
        Ok(Self {
            graphics: Graphics::Standard,
            output: Output::Device(Box::new(Device {
                target: Target::Offscreen(texture),
                view_format,
                device,
                queue,
                renderer,
                viewport,
                alternate: GraphicsWarmup::Cold,
                ui,
            })),
            world,
            size: (width, height),
        })
    }

    /// The drawn frame's width and height in pixels.
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Whether the WebGL 2 fallback draws, which costs far more CPU time than WebGPU or native.
    pub(crate) fn is_webgl(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        return matches!(self.output, Output::WebGl { .. });
        #[cfg(not(target_arch = "wasm32"))]
        false
    }

    pub(crate) fn graphics(&self) -> Graphics {
        self.graphics
    }

    /// Keep a slow WebGL worker from queuing unbounded world changes. Captures
    /// drain the last submission too, before announcing the final picture.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn render_busy(&self, drain: bool) -> bool {
        matches!(self.output, Output::WebGl { worker: true, .. }) && webgl::render_busy(drain)
    }

    /// An offscreen target keeps its size.
    #[cfg_attr(target_arch = "wasm32", allow(irrefutable_let_patterns))]
    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        match &mut self.output {
            Output::Device(gpu) => {
                let Target::Surface { surface, config } = &mut gpu.target else {
                    return;
                };
                let limit = gpu.device.limits().max_texture_dimension_2d;
                self.size = (width.min(limit), height.min(limit));
                (config.width, config.height) = self.size;
                surface.configure(&gpu.device, config);
                gpu.viewport
                    .resize(&gpu.renderer, config.width, config.height);
            }
            #[cfg(target_arch = "wasm32")]
            Output::WebGl { .. } => self.size = (width, height),
        }
    }

    /// Prepare the other preset's shaders while the menu is open. Even with
    /// async pipelines, creating modules can stall the browser's GPU queue.
    pub(crate) fn prime_menu_graphics(&self) {
        match &self.output {
            Output::Device(gpu) if self.graphics.full_resolution() => {
                gpu.prepare_graphics(
                    Graphics::Potato,
                    [Warmup {
                        particles: Warmup::of(&self.world.world).particles,
                        ..Warmup::default()
                    }],
                );
            }
            Output::Device(gpu) => {
                if cfg!(target_arch = "wasm32") && gpu.renderer.capabilities().sky {
                    gpu.warm_pipelines(
                        &gpu.viewport,
                        [Warmup {
                            sky: true,
                            ..Warmup::default()
                        }],
                        true,
                    );
                }
            }
            #[cfg(target_arch = "wasm32")]
            Output::WebGl { .. } => {}
        }
    }

    /// Submit the Settings frame first. While the player chooses a preset, the
    /// browser can compile the other sample count without changing live targets.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn prime_settings(&mut self) {
        if let Output::Device(gpu) = &mut self.output
            && matches!(gpu.alternate, GraphicsWarmup::Cold)
        {
            let alternate = if self.graphics.full_resolution() {
                Graphics::Potato
            } else {
                Graphics::Standard
            };
            gpu.alternate = gpu.start_preparing(alternate, &self.world);
        }
    }

    /// Returns true while the requested quality is still being prepared. Keep drawing the
    /// current viewport in full until the new pipelines are ready. Choosing the current
    /// setting again cancels the switch without discarding any background work.
    pub(crate) fn set_graphics(&mut self, graphics: Graphics) -> bool {
        // Standard and Balanced use the same targets, pipelines and screen effects.
        // Switching between them only changes the next scene's shadow settings.
        if self.graphics.full_resolution() == graphics.full_resolution() {
            self.graphics = graphics;
            return false;
        }
        match &mut self.output {
            Output::Device(gpu) => {
                if gpu.preparing(graphics, &self.world) {
                    return true;
                }
                configure_graphics(&gpu.renderer, &mut gpu.viewport, graphics);
            }
            #[cfg(target_arch = "wasm32")]
            Output::WebGl { .. } => {
                if graphics.full_resolution() && webgl::standard_pending() {
                    return true;
                }
            }
        }
        self.graphics = graphics;
        false
    }

    /// Update and clear viewport effects together when switching from one hall to another.
    pub fn set_lighting(&mut self, lighting: crate::scene::Lighting) {
        self.set_grade(lighting.grade);
        match &mut self.output {
            Output::Device(gpu) => {
                gpu.viewport
                    .set_height_fog(lighting.mist.map(|(color, density)| {
                        render_engine::height_fog::HeightFog {
                            color,
                            density,
                            base_height: 3.,
                            falloff: 0.038,
                            ..Default::default()
                        }
                    }))
            }
            #[cfg(target_arch = "wasm32")]
            Output::WebGl { .. } => {}
        }
    }

    pub fn set_grade(&mut self, grade: crate::scene::Grade) {
        match &mut self.output {
            Output::Device(gpu) => gpu.viewport.set_color_grading(grade.grading()),
            #[cfg(target_arch = "wasm32")]
            Output::WebGl { .. } => webgl::grade(
                grade.temperature,
                grade.saturation,
                crate::scene::Grade::SKY_SATURATION,
            ),
        }
    }

    /// Starts preparing the world's draw variants and the sky where supported.
    /// Returns how many pipelines were requested, including background work on
    /// WebGPU. Called again as kits arrive to cover new materials and meshes.
    pub fn warm_up(&mut self) -> usize {
        match &mut self.output {
            Output::Device(gpu) => {
                gpu.alternate = GraphicsWarmup::Cold;
                let warmup = Warmup {
                    // Browser Potato only needs the sky to switch presets in the menu.
                    sky: gpu.renderer.capabilities().sky
                        && (self.graphics.full_resolution() || !cfg!(target_arch = "wasm32")),
                    ..Warmup::of(&self.world.world)
                };
                // Synchronous WebGPU warm-up queues even unseen variants ahead
                // of the first frame. Native startup already compiles in parallel.
                gpu.warm_pipelines(
                    &gpu.viewport,
                    lighting_requests(warmup, &self.world),
                    cfg!(target_arch = "wasm32"),
                )
            }
            #[cfg(target_arch = "wasm32")]
            Output::WebGl { .. } => 0,
        }
    }

    /// Draws `scene` and over it the UI `ui` ([`crate::ui`], as the overlay: `scene.overlay` is
    /// replaced), first stepping the particles
    /// `particle_steps` simulation ticks (they run at the simulation's fixed rate, so effects look
    /// the same at any frame rate).
    pub fn render(
        &mut self,
        scene: &mut Scene,
        ui: &[Item],
        particle_steps: u32,
    ) -> Result<(), String> {
        self.render_traced(scene, ui, particle_steps, None)
    }

    pub(crate) fn render_traced(
        &mut self,
        scene: &mut Scene,
        ui: &[Item],
        particle_steps: u32,
        mut trace: Option<&mut crate::trace::Trace>,
    ) -> Result<(), String> {
        let start = trace.as_ref().map(|_| web_time::Instant::now());
        if self.graphics == Graphics::Balanced {
            // The WebGL mirror creates its lighting once. Keep its map sizes
            // across switches, even when the first frame uses Balanced.
            #[cfg(target_arch = "wasm32")]
            let maps = scene.shadow_maps;
            render_engine::quality::QualityProfile::Low
                .settings()
                .apply(scene);
            #[cfg(target_arch = "wasm32")]
            if matches!(self.output, Output::WebGl { .. }) {
                scene.shadow_maps = maps;
            }
        }
        let result = match &mut self.output {
            Output::Device(gpu) => {
                if self.graphics == Graphics::Potato {
                    // Keep the map's own clear colour and linear haze, as on a
                    // device without atmospheric scattering.
                    scene.sky = None;
                    if let Some(sun) = &mut scene.sun {
                        sun.shadows = None;
                    }
                }
                gpu.render(
                    &mut self.world,
                    scene,
                    ui,
                    particle_steps,
                    trace.as_deref_mut(),
                )
            }
            #[cfg(target_arch = "wasm32")]
            Output::WebGl { hud, .. } => webgl::render(
                hud,
                &mut self.world,
                scene,
                ui,
                self.size,
                self.graphics,
                particle_steps,
                trace.as_deref_mut(),
            ),
        };
        if let (Some(trace), Some(start)) = (trace, start) {
            trace.frame.render_ms = start.elapsed().as_secs_f64() * 1000.;
            trace.frame.rendered = result.is_ok();
        }
        result
    }

    /// The last offscreen frame: width, height and tightly packed sRGB RGBA8 rows.
    ///
    /// # Errors
    ///
    /// If this is no offscreen GPU or the read-back fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_frame(&self) -> Result<(u32, u32, Vec<u8>), String> {
        let Output::Device(gpu) = &self.output;
        let Target::Offscreen(texture) = &gpu.target else {
            return Err("only an offscreen frame can be read back".into());
        };
        let (width, height) = (texture.width(), texture.height());
        let row = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame read-back"),
            size: u64::from(row * height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(height),
                },
            },
            texture.size(),
        );
        gpu.queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|error| format!("frame read-back failed: {error}"))?;
        let mapped = slice
            .get_mapped_range()
            .map_err(|error| format!("frame read-back failed: {error:?}"))?;
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for line in mapped.chunks(row as usize) {
            pixels.extend_from_slice(&line[..(width * 4) as usize]);
        }
        Ok((width, height, pixels))
    }
}

// Warmup crosses every enabled face and alpha mode. The kits use double-sided
// surfaces, while beams, decals and the placement ghost blend on one side.
// Keep every mesh variant (including skinning) in both requests. The renderer
// deduplicates shared pipelines, including those still compiling.
fn lighting_requests(mut all: Warmup, world: &World) -> impl Iterator<Item = Warmup> {
    let separate = all.double_sided && all.blended && !world.has_double_sided_blend;
    let single_sided = separate.then(|| Warmup {
        double_sided: false,
        ..all.clone()
    });
    if separate {
        all.blended = false;
    }
    std::iter::once(all).chain(single_sided)
}

impl Device {
    // Give the GPU time to finish submitted work between shader families.
    // The menu keeps drawing and accepting input while the callback is pending.
    fn queue_progress(&self) -> Arc<AtomicBool> {
        let ready = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&ready);
        self.queue
            .on_submitted_work_done(move || signal.store(true, Ordering::Relaxed));
        ready
    }

    fn start_preparing(&self, graphics: Graphics, world: &World) -> GraphicsWarmup {
        let requests = lighting_requests(Warmup::of(&world.world), world);
        let preview = self.prepare_graphics(graphics, requests);
        if graphics.full_resolution() {
            GraphicsWarmup::PrepareBloom(Box::new(preview), self.queue_progress())
        } else {
            GraphicsWarmup::Queued
        }
    }

    fn preparing(&mut self, graphics: Graphics, world: &World) -> bool {
        use GraphicsWarmup::*;
        if let PrepareBloom(_, ready) | PrepareOcclusion(_, ready) = &self.alternate
            && !ready.load(Ordering::Relaxed)
        {
            return true;
        }
        match std::mem::replace(&mut self.alternate, Queued) {
            Cold => {
                self.alternate = self.start_preparing(graphics, world);
                if graphics.full_resolution() {
                    return true;
                }
            }
            PrepareBloom(mut preview, _) => {
                // Use the smallest mip chain. The real chain is sized only on apply.
                preview.set_bloom(
                    &self.renderer,
                    Some(Bloom {
                        max_mip_dimension: 4,
                        ..BLOOM
                    }),
                );
                self.alternate = PrepareOcclusion(preview, self.queue_progress());
                return true;
            }
            PrepareOcclusion(mut preview, _) => {
                // The live viewport reports unsupported devices when applying the setting.
                let _ = preview.set_ambient_occlusion(&self.renderer, Some(AMBIENT_OCCLUSION));
                return true;
            }
            Queued => {}
        }
        self.renderer.pipelines_compiling() != 0
    }

    // Background compilation is only for warm-up. Ordinary draws must take
    // a finished pipeline or build it immediately, never omit visible geometry.
    fn warm_pipelines(
        &self,
        viewport: &Viewport,
        requests: impl IntoIterator<Item = Warmup>,
        background: bool,
    ) -> usize {
        self.renderer.set_async_pipelines(background);
        let started = requests
            .into_iter()
            .map(|request| self.renderer.warm_up(viewport, &request))
            .sum();
        self.renderer.set_async_pipelines(false);
        started
    }

    fn prepare_graphics(
        &self,
        graphics: Graphics,
        requests: impl IntoIterator<Item = Warmup>,
    ) -> Viewport {
        // Only the sample count selects the scene pipelines. Avoid allocating
        // a second full-size set of targets or changing the live viewport.
        let mut preview = Viewport::new(&self.renderer, 1, 1);
        preview.set_msaa(&self.renderer, samples(graphics));
        self.warm_pipelines(&preview, requests, true);
        // A preview uses the engine default. Warm both scales of the live
        // camera's tone mapper so switching to Potato needs no first-draw compile.
        self.warm_pipelines(&self.viewport, [Warmup::default()], true);
        preview
    }

    fn render(
        &mut self,
        world: &mut World,
        scene: &mut Scene,
        ui: &[Item],
        particle_steps: u32,
        trace: Option<&mut crate::trace::Trace>,
    ) -> Result<(), String> {
        let overlay = self.ui.quads(world, ui, 1.0);
        scene.overlay = world.engine_overlay(&overlay);
        let view_of = |texture: &wgpu::Texture| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                format: Some(self.view_format),
                ..Default::default()
            })
        };
        let (view, frame) = match &self.target {
            Target::Surface { surface, config } => match surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(frame)
                | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                    (view_of(&frame.texture), Some(frame))
                }
                wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                    return Ok(());
                }
                wgpu::CurrentSurfaceTexture::Outdated => {
                    surface.configure(&self.device, config);
                    return Ok(());
                }
                wgpu::CurrentSurfaceTexture::Lost => return Err("GPU surface lost".into()),
                wgpu::CurrentSurfaceTexture::Validation => {
                    return Err("GPU surface validation failed".into());
                }
            },
            #[cfg(not(target_arch = "wasm32"))]
            Target::Offscreen(texture) => (view_of(texture), None),
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let tick = 1.0 / f32::from(shooter_sim::TICK_HZ);
        let renderer = &self.renderer;
        let viewport = &mut self.viewport;
        // The sky's aerial perspective hazes the distance in place of the map's linear
        // haze; a device without the sky keeps the haze and the clear colour.
        if scene.sky.is_some() {
            if renderer.capabilities().sky {
                scene.fog = None;
            } else {
                scene.sky = None;
            }
        }
        let start = trace.as_ref().map(|_| web_time::Instant::now());
        renderer.prepare(viewport, &world.world, scene, &[]);
        let prepared = start.map(|start| start.elapsed().as_secs_f64() * 1000.);
        for _ in 0..particle_steps {
            world.world.step_particles(&mut encoder, tick, None);
        }
        let mut trace = trace;
        if let Some(trace) = trace.as_deref_mut() {
            trace.frame.prepare_ms = prepared;
            trace.frame.uploads = Some(viewport.work().instance_uploads);
            trace.frame.writes = Some(viewport.work().instance_writes);
        }
        let sample = trace
            .as_deref_mut()
            .and_then(|trace| trace.sample(&self.device, viewport));
        let encoded = renderer.encode(
            &mut encoder,
            viewport,
            &world.world,
            &view,
            sample.as_ref().map(crate::trace::gpu::Sample::timestamps),
        );
        if let Some(sample) = &sample {
            sample.resolve(&mut encoder);
        }
        self.queue.submit([encoder.finish()]);
        if let Some(sample) = sample {
            sample.read(&self.queue, viewport);
        }
        if let Some(trace) = trace {
            trace.frame.draws = Some(encoded.draws);
            trace.frame.passes = Some(encoded.passes);
        }
        match frame {
            Some(frame) => self.queue.present(frame),
            // Nothing presents an offscreen frame, so wait for it as presenting would.
            None => {
                self.device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .map_err(|error| format!("GPU frame failed: {error}"))?;
            }
        }
        Ok(())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
#[ignore = "offscreen GPU render"]
fn graphics_preparation_survives_cancellation_and_new_kits() -> Result<(), String> {
    use crate::scene;
    use render_engine::glam::Vec3;
    use std::time::{Duration, Instant};

    fn switch(gpu: &mut Gpu, graphics: Graphics) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(20);
        while gpu.set_graphics(graphics) {
            assert!(Instant::now() < deadline, "graphics switch stalled");
            let mut view = scene::frame(
                Vec3::Y,
                Vec3::NEG_Z,
                vec![],
                &scene::Lighting::ASSEMBLY_WORKS,
            );
            gpu.render(&mut view, &[], 0)?;
        }
        assert_eq!(gpu.graphics, graphics);
        let Output::Device(device) = &gpu.output;
        let atmosphere = graphics.full_resolution() && device.renderer.capabilities().sky;
        for lighting in [scene::Lighting::DRYDOCK, scene::Lighting::PROVING_CELL] {
            let mut view = scene::frame(Vec3::Y, Vec3::NEG_Z, vec![], &lighting);
            let hazy = view.fog.is_some();
            gpu.render(&mut view, &[], 0)?;
            assert_eq!(view.sky.is_some(), atmosphere);
            let shadows = view.sun.unwrap().shadows;
            match graphics {
                Graphics::Standard => {
                    assert_eq!(view.shadow_maps.directional, 2048);
                    assert_eq!(shadows.unwrap().num_cascades, 4);
                }
                Graphics::Balanced => {
                    assert_eq!(view.shadow_maps.directional, 1024);
                    let budget = shadows.unwrap();
                    assert_eq!(budget.num_cascades, 2);
                    assert_eq!(budget.cascade_update_intervals[..2], [1, 2]);
                    assert_eq!(
                        view.camera.shadow_filter,
                        render_engine::scene::ShadowFilter::Hardware2x2
                    );
                }
                Graphics::Potato => assert!(shadows.is_none()),
            }
            assert_eq!(view.fog.is_some(), hazy && !atmosphere);
            assert_eq!(view.clear_color, lighting.clear_color);
        }
        Ok(())
    }

    let mut gpu = Gpu::offscreen(320, 180)?;
    switch(&mut gpu, Graphics::Potato)?;
    gpu.warm_up();
    assert!(gpu.set_graphics(Graphics::Standard));
    assert!(!gpu.set_graphics(Graphics::Potato));
    // A kit arriving while the old callback is in flight invalidates its preview.
    scene::build(&mut gpu.world, &shooter_sim::Arena::greybox(), None);
    gpu.warm_up();
    assert!(gpu.set_graphics(Graphics::Standard));
    assert_eq!(gpu.graphics, Graphics::Potato);
    switch(&mut gpu, Graphics::Balanced)?;
    assert!(!gpu.set_graphics(Graphics::Standard));
    switch(&mut gpu, Graphics::Standard)?;
    assert!(!gpu.set_graphics(Graphics::Balanced));
    switch(&mut gpu, Graphics::Balanced)?;
    switch(&mut gpu, Graphics::Potato)?;
    switch(&mut gpu, Graphics::Standard)?;
    let Output::Device(device) = &gpu.output;
    assert_eq!(device.viewport.bloom(), Some(BLOOM));
    assert_eq!(device.viewport.render_scale(), 1.);
    Ok(())
}

#[test]
fn lighting_covers_separate_and_combined_materials() {
    use crate::gfx::{AlphaMode, StandardMaterial};
    let mut world = World::engine(render_engine::world::World::mirrored());
    let surface = StandardMaterial {
        double_sided: true,
        ..StandardMaterial::default()
    };
    let ghost = StandardMaterial {
        alpha_mode: AlphaMode::Blend,
        ..StandardMaterial::default()
    };
    let combined = StandardMaterial {
        double_sided: true,
        ..ghost
    };
    world.add_material(&surface);
    let id = world.add_material(&ghost);
    let all = || Warmup {
        skinned: true,
        double_sided: true,
        blended: true,
        ..Warmup::default()
    };
    let requests = lighting_requests(all(), &world).collect::<Vec<_>>();
    assert_eq!(
        requests,
        [
            Warmup {
                blended: false,
                ..all()
            },
            Warmup {
                double_sided: false,
                ..all()
            },
        ]
    );
    world.set_material(id, &combined);
    assert!(lighting_requests(all(), &world).eq([all()]));
    let mut other = World::engine(render_engine::world::World::mirrored());
    other.add_material(&combined);
    assert!(lighting_requests(all(), &other).eq([all()]));
}
