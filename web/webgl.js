// The engine's mirror owns scene resources and rendering. Load it and its peer
// only after WebGPU fails or when a capture explicitly requests WebGL 2.
let lane;
let remote;

export async function start(canvas) {
  if (new URLSearchParams(location.search).get("renderWorker") === "1") {
    try {
      const { startWorker } = await import("./render-queue.js");
      remote = await startWorker(canvas);
      canvas.dataset.renderer = "webgl2";
      return true;
    } catch (error) {
      console.warn("WebGL worker unavailable, drawing on the page", error);
    }
  }
  const hud = document.createElement("canvas");
  hud.style.pointerEvents = "none";
  hud.setAttribute("aria-hidden", "true");
  await Promise.all([initialize(canvas, hud), document.fonts.load('600 18px "Barlow Semi Condensed"')]);
  canvas.dataset.renderer = "webgl2";
  if (window.shooterTrace) lane.counters = webglCounters(window.shooterTrace.traceWebGL);
  canvas.after(hud);
  return false;
}

export function render_busy(drain) {
  return remote?.busy(drain) ?? false;
}

export async function initialize(canvas, hud) {
  const [three, engine, world, particles] = await Promise.all([
    import("./three/build/three.module.js"),
    import("./packages/three-lighting/dist/index.js"),
    import("./packages/three-lighting/dist/world-mirror.js"),
    import("./packages/three-lighting/dist/particles.js"),
  ]);
  const renderer = new three.WebGLRenderer({ canvas, powerPreference: "high-performance" });
  if (!renderer.extensions.has("EXT_color_buffer_float")) {
    throw new Error("render-engine requires WebGL 2 with floating-point render targets");
  }
  const luts = await engine.loadToneMappingLuts();
  const mirror = new world.WorldMirror();
  const scene = new three.Scene();
  scene.add(mirror.root);
  lane = {
    three, engine, world, particles, renderer, luts, mirror, scene,
    paintHud: hudPainter(hud.getContext("2d"), mirror),
    camera: new three.PerspectiveCamera(), emitters: [], sheets: [],
    lightSlots: pointLightSlots(three),
    profiling: new URLSearchParams(location.search).has("frames"),
  };
}

export function grade(temperature, saturation, highlights) {
  if (remote) return remote.grade(temperature, saturation, highlights);
  lane.grade = {
    global: { temperature },
    shadows: { saturation }, midtones: { saturation },
    highlights: { saturation: saturation + highlights },
  };
}

// A square of alphas: how thick a particle is from its middle out.
export function spriteTexture(three, sprite) {
  const edge = Math.sqrt(sprite.length);
  const pixels = new Uint8Array(sprite.length * 4);
  sprite.forEach((alpha, i) => pixels.fill(alpha, i * 4, i * 4 + 4));
  const texture = new three.DataTexture(pixels, edge, edge);
  texture.magFilter = texture.minFilter = three.LinearFilter;
  texture.needsUpdate = true;
  return texture;
}

// The frames of played particles: colour and how much of it.
export function add_sheet(width, height, pixels) {
  if (remote) return remote.sheet(width, height, pixels);
  const { three } = lane;
  const texture = new three.DataTexture(new Uint8Array(pixels), width, height);
  texture.colorSpace = three.SRGBColorSpace;
  texture.magFilter = three.LinearFilter;
  texture.minFilter = three.LinearMipmapLinearFilter;
  texture.generateMipmaps = true;
  texture.needsUpdate = true;
  return lane.sheets.push(texture) - 1;
}

export function add_emitter(description) {
  if (remote) return remote.emitter(description);
  const { sprite, sheet, ...emitting } = JSON.parse(description);
  if (sheet) {
    const { id, ...flipbook } = sheet;
    emitting.texture = { texture: lane.sheets[id], mapping: "modulate", flipbook };
  }
  if (sprite) emitting.texture = { texture: spriteTexture(lane.three, sprite), mapping: "modulateOpacityFromR" };
  const emitter = new lane.particles.ParticleEmitter(emitting);
  lane.scene.add(emitter);
  return lane.emitters.push(emitter) - 1;
}

export function burst(id, count, transform) {
  if (remote) return remote.burst(id, count, transform);
  lane.emitters[id].burst(count, new lane.three.Matrix4().fromArray(transform));
}

export function stepEmitters(emitters, steps, dt, firstFrame) {
  // Hidden emitters still advance their seeds and consume queued bursts.
  for (let tick = 0; tick < steps; tick++) {
    for (const emitter of emitters) emitter.step(dt);
  }
  // Warm every shader once. An empty depth-fading emitter would otherwise
  // force separate opaque and blended passes even on a quiet Potato frame.
  for (const emitter of emitters) emitter.visible = firstFrame || emitter.aliveCount > 0;
}

// Keep lights whose range touches the view, in draw order. Drydock reaches
// twenty visible lights on its first firefight. Reserve enough to cover that
// burst with the shaders linked at startup, then grow in steps for larger fights:
// each step links every lit shader again. Shaders loop over the lights there are,
// so spare slots only take up room in the uniform block.
export function pointLightSlots(three) {
  const projection = new three.Matrix4();
  const view = new three.Frustum();
  const sphere = new three.Sphere();
  const sizes = [32, 64, 128];
  return (camera, lights, lighting) => {
    projection.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse);
    view.setFromProjectionMatrix(projection);
    const visible = lights.filter((light) => {
      sphere.center.fromArray(light.position);
      sphere.radius = light.range;
      return view.intersectsSphere(sphere);
    });
    // Don't round a crowded scene up past the WebGL 2 uniform block limit.
    lighting.pointLightCapacity = sizes.find((n) => n >= visible.length) ?? visible.length;
    return visible;
  };
}

export function import_texture(id, width, height, srgb, levels) {
  if (remote) return remote.importTexture(id, width, height, srgb, levels);
  const start = lane.counters?.webglDraw && performance.now();
  const bytes = lane.mirror.importTexture(id, { width, height, srgb, levels });
  lane.counters?.importTexture(bytes, start);
}

// A kit can send resource changes before the first draw. Both paths use
// exactly the same ordered mirror and the same resource identifiers.
export function upload(commands, data) {
  if (remote) return remote.upload(commands, data);
  const applied = lane.mirror.apply({ commands, data });
  lane.counters?.mirrorBatch(data.byteLength, applied);
}

// Match the mirror's shader variants without drawing or uploading a placeholder.
// The menu camera can cull both the glowing instances and the posed kit parts
// until Practice moves the camera or changes the arena.
function matchScene({ three, engine }) {
  const scene = new three.Scene();
  const geometry = new three.PlaneGeometry();
  const texture = new three.Texture();
  for (const options of [
    { alphaMode: "blend" }, // Beams and muzzle flashes
    { alphaMode: "blend", baseColorTexture: texture }, // Scorch marks
    { emissiveTexture: texture },
  ]) {
    const mesh = new three.InstancedMesh(geometry, new engine.LitMaterial(options), 1);
    mesh.setColorAt(0, new three.Color());
    scene.add(mesh);
  }
  const kit = new engine.LitMaterial({
    baseColorTexture: texture, normalMapTexture: texture,
    emissiveTexture: texture, metallicRoughnessTexture: texture, doubleSided: true,
  });
  // The mirror draws every copy of a posed part at once, tinted like the rest.
  const limbs = new engine.SkinnedInstances(geometry, kit, 1, new engine.JointPalette());
  limbs.setColorAt(0, new three.Color());
  scene.add(limbs);
  return scene;
}

// Compile the colour passes once. The active preset prepares its own shadows.
export function prepareMatch(state) {
  const { lighting, renderer, camera } = state;
  const { sun, sky } = lighting;
  const gl = renderer.getContext();
  try {
    // The first capability query can wait on the opening draw. Without
    // parallel linking, reading program status can also block on queued work.
    // Poll each fence once per draw and let the game continue in the meantime.
    if (state.matchFence) {
      if (gl.clientWaitSync(state.matchFence, 0, 0) === gl.TIMEOUT_EXPIRED) return;
      gl.deleteSync(state.matchFence);
      state.matchFence = null;
    }
    lighting.sun = lighting.sky = null;
    state.matchJob ??= lighting.prepareSteps(
      renderer, matchScene(state), camera, null, undefined, undefined, { upload: false },
    );
    const compiling = state.matchJob.phase === "programs";
    state.matchReady = state.matchJob.step(0.5);
    if (compiling && state.matchJob.phase === "links" && !renderer.extensions.has("KHR_parallel_shader_compile")) {
      state.matchFence = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
    }
  } catch (error) {
    console.warn("Preparing match materials failed, compiling on draw", error);
    state.matchReady = true;
  } finally {
    lighting.sun = sun;
    lighting.sky = sky;
    if (state.matchReady) state.matchJob = null;
  }
}

// Keep drawing Potato until the first request for Standard has linked the
// shadow and sky programs. Cancelling leaves the work available to the next request.
export function standard_pending() {
  if (remote) return remote.standardPending();
  lane.standard ??= "requested";
  return lane.standard !== "ready";
}

function prepareStandard(state, shadows, sky) {
  const { lighting, renderer, scene, camera } = state;
  // Compile after submitting the current frame. The active drawing buffer
  // size keeps the live targets intact and shader programs survive a resize.
  const current = lighting.sun;
  if (shadows) lighting.sun = { ...current, shadows };
  lighting.sky = sky;
  try {
    // Potato already uploads the scene. Allow roughly a third of a 60 Hz
    // frame for programs, sky filtering and shadow caster buffers. Yield between
    // mip levels and cascades while Potato keeps drawing without them.
    state.preparation ??= lighting.prepareSteps(
      renderer, scene, camera, null, undefined, undefined, { upload: false, warmSky: true, warmSun: true },
    );
    if (state.preparation.step(6)) {
      state.standard = "ready";
      state.preparation = null;
    }
  } catch (error) {
    console.warn("Preparing Standard failed, compiling on draw", error);
    state.standard = "ready";
    state.preparation = null;
  } finally {
    lighting.sun = current;
    lighting.sky = null;
  }
}

export function draw(commands, data, sceneJson, items, size, scale, fullResolution, steps, dt, prefix, suffix) {
  if (remote) return remote.draw(commands, data, sceneJson, items, size, scale, fullResolution, steps, dt, prefix, suffix);
  const [width, height] = size;
  const start = lane.profiling ? performance.now() : 0;
  const { renderer, mirror, camera, world, engine, scene, paintHud } = lane;
  const mark = lane.counters?.webglDraw?.();
  // Only the 3D canvas is upscaled by CSS. Keep HUD and hit regions at native size.
  const sceneWidth = Math.max(1, Math.round(width * scale));
  const sceneHeight = Math.max(1, Math.round(height * scale));
  if (renderer.domElement.width !== sceneWidth || renderer.domElement.height !== sceneHeight) {
    renderer.setSize(sceneWidth, sceneHeight, false);
  }
  mark?.("resizeMs");
  upload(commands, data);
  mark?.(); // WorldMirror already times every upload, including textures before draw.
  const frame = JSON.parse(sceneJson);
  const firstFrame = !lane.lighting;
  lane.lighting ??= new engine.Lighting(lane.luts, world.sceneLightingOptions(frame));
  const lighting = lane.lighting;
  world.sceneCamera(camera, frame, width / height);
  frame.pointLights = lane.lightSlots(camera, frame.pointLights, lighting);
  const sunShadows = frame.sun?.shadows;
  const sky = frame.sky;
  if (!fullResolution) {
    // Use the map's clear colour and haze as on native and WebGPU.
    if (frame.sun) frame.sun.shadows = null;
    frame.sky = null;
  } else if (sunShadows?.numCascades === 4) {
    // Standard keeps both near maps current. The engine alternates the
    // far pair and refreshes either early when the view leaves its bounds.
    frame.cascadeUpdateIntervals.fill(2, 2);
  }
  world.applyScene(lighting, frame);
  if (lane.grade) lighting.colorGrading = lane.grade;
  lighting.debandDither = true;
  mark?.("sceneMs");
  stepEmitters(lane.emitters, steps, dt, firstFrame);
  mark?.("particlesMs");
  const endTiming = globalThis.shooterTrace?.beginWebGL?.(renderer.getContext());
  try {
    lighting.render(renderer, scene, camera, null, sceneWidth, sceneHeight);
  } finally {
    endTiming?.();
  }
  mark?.("lightingMs");
  if (fullResolution && (sunShadows || sky)) lane.standard = "ready";
  if (lane.standard === "requested") {
    if (sunShadows || sky) prepareStandard(lane, sunShadows, sky);
    else lane.standard = "ready";
  } else if (firstFrame) {
    const gl = renderer.getContext();
    lane.matchFence = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
  } else if (!lane.matchReady) {
    prepareMatch(lane);
  }
  mark?.("presetMs");
  paintHud(items, width, height, prefix, suffix);
  mark?.("hudMs");
  globalThis.shooterTrace?.webglFrame?.(lane.counters.finish(lane.lighting.frameWork));
  if (lane.profiling) performance.measure("shooter-webgl-draw", { start });
}

// WorldMirror omits the engine overlay. Preserve the game's pixel positions,
// glyph baselines and hit regions, including on high-DPI screens.
function srgb(value) {
  return Math.round(255 * (value <= 0.0031308 ? 12.92 * value : 1.055 * value ** (1 / 2.4) - 0.055));
}

// A handle can become available, change owners, or receive a region write
// without changing the HUD commands. Only retain handles in the current paint.
function hudPreviews(mirror) {
  const visible = new Map();
  const images = new WeakMap();
  return {
    current() {
      for (const [id, texture] of visible) {
        if (mirror.texture(id) !== texture || (texture && images.get(texture).version !== texture.version)) return false;
      }
      return true;
    },
    reset() { visible.clear(); },
    get(id) {
      const texture = mirror.texture(id);
      visible.set(id, texture);
      if (!texture) return;
      const cached = images.get(texture);
      if (cached && cached.version === texture.version) return cached.image;
      const { width, height, data } = texture.image;
      const image = typeof document === "undefined" ? new OffscreenCanvas(width, height) : document.createElement("canvas");
      if (image.width !== width) image.width = width;
      if (image.height !== height) image.height = height;
      // The mirror already owns these RGBA8 bytes. putImageData copies them synchronously.
      const pixels = new Uint8ClampedArray(data.buffer, data.byteOffset, data.byteLength);
      image.getContext("2d").putImageData(new ImageData(pixels, width, height), 0, 0);
      images.set(texture, { image, version: texture.version });
      return image;
    },
  };
}

// Keep packed floats independently of the borrowed WASM view. A patch
// replaces the middle, retaining prefix and suffix lengths in floats.
export function hudPainter(ctx, mirror) {
  const { canvas } = ctx;
  const previews = hudPreviews(mirror);
  let items = new Float32Array();
  let length = 0;
  let reusable = false;
  canvas.addEventListener("contextrestored", () => { reusable = false; });
  return (patch, width, height, prefix = 0, suffix = 0) => {
    const next = prefix + patch.length + suffix;
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    } else if (reusable && length === next) {
      let i = 0;
      while (i < patch.length && items[prefix + i] === patch[i]) i++;
      if (i === patch.length && previews.current()) return;
    }
    if (items.length < next) {
      const larger = new Float32Array(next);
      larger.set(items);
      items = larger;
    }
    if (suffix && length !== next) items.copyWithin(next - suffix, length - suffix, length);
    items.set(patch, prefix);
    length = next;
    reusable = false;
    previews.reset();
    paintItems(ctx, previews, items.subarray(0, length));
    reusable = true;
  };
}

function paintItems(ctx, previews, items) {
  ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
  let fontSize = 0;
  let red, green, blue, alpha;
  for (let i = 0; i < items.length; i += 10) {
    const tag = items[i], x = items[i+1], y = items[i+2];
    const w = items[i+3], h = items[i+4], radius = items[i+5];
    if (alpha !== items[i+9]) {
      alpha = items[i+9];
      ctx.globalAlpha = alpha;
    }
    if (tag <= 0 && (red !== items[i+6] || green !== items[i+7] || blue !== items[i+8])) {
      red = items[i+6];
      green = items[i+7];
      blue = items[i+8];
      ctx.fillStyle = `rgb(${srgb(red)},${srgb(green)},${srgb(blue)})`;
    }
    if (tag < 0) {
      if (fontSize !== w) {
        ctx.font = `600 ${w}px "Barlow Semi Condensed"`;
        fontSize = w;
      }
      ctx.fillText(String.fromCodePoint(-tag), x, y);
    } else {
      ctx.beginPath();
      ctx.roundRect(x, y, w, h, radius);
      if (tag === 0) {
        ctx.fill();
      } else {
        const image = previews.get(tag - 1);
        if (!image) continue;
        ctx.save();
        ctx.clip();
        ctx.drawImage(image, x, y, w, h);
        ctx.restore();
      }
    }
  }
}

// Accumulate every mirror batch up to and including the draw, even when
// textures arrive as separate worker messages. Only boundary runs read clocks.
export function webglCounters(details, now = () => performance.now()) {
  const fresh = () => ({ mirrorBatches: 0, mirrorBatchBytes: 0, importedTextureBytes: 0, importedTextures: 0,
    ...(details && { webgl: { commands: 0, rows: 0, batches: 0, drops: 0, uploadBytes: 0, mirrorMs: 0 } }) });
  let frame = fresh();
  return {
    importTexture(bytes, start) {
      frame.mirrorBatches++;
      frame.importedTextures++;
      frame.importedTextureBytes += bytes;
      if (details) {
        frame.webgl.uploadBytes += bytes;
        frame.webgl.mirrorMs += now() - start;
      }
    },
    mirrorBatch(bytes, applied) {
      frame.mirrorBatches++;
      frame.mirrorBatchBytes = Math.max(frame.mirrorBatchBytes, bytes);
      if (details) {
        const gl = frame.webgl;
        gl.commands += applied.commands;
        gl.rows += applied.rows;
        gl.batches += applied.batches;
        gl.drops += applied.drops;
        gl.uploadBytes += applied.uploadBytes;
        gl.mirrorMs += applied.ms;
      }
    },
    webglDraw: details ? () => {
      let start = now();
      return (stage) => {
        const end = now();
        if (stage) frame.webgl[stage] = end - start;
        start = end;
      };
    } : undefined,
    finish(frameWork) {
      if (details && frameWork) {
        const gl = frame.webgl;
        gl.mainPasses = 0;
        gl.sunPasses = 0;
        gl.sunObjects = 0;
        for (const { pass, objects } of frameWork.passes) {
          if (pass === "main" || pass.startsWith("main ")) gl.mainPasses++;
          if (pass.startsWith("cascade ")) {
            gl.sunPasses++;
            gl.sunObjects += objects;
          }
        }
      }
      const completed = frame;
      frame = fresh();
      return completed;
    },
  };
}

// Worker acknowledgements follow the actual draw. A performance run counts
// every Three.js pass on the context that actually submitted the frame.
export function standardReady() {
  return lane.standard === "ready";
}

export function measureRenderer(traceWebGL) {
  const { renderer } = lane;
  const gl = renderer.getContext();
  const ext = gl.getExtension("WEBGL_debug_renderer_info");
  const adapter = gl.getParameter(ext?.UNMASKED_RENDERER_WEBGL ?? gl.RENDERER);
  renderer.info.autoReset = false;
  const linkProgram = gl.linkProgram.bind(gl);
  let links = 0;
  gl.linkProgram = (program) => {
    links++;
    return linkProgram(program);
  };
  lane.counters = webglCounters(traceWebGL);
  return {
    adapter,
    finish() {
      const { calls, triangles } = renderer.info.render;
      const stats = { glDraws: calls, triangles, glPrograms: links, ...lane.counters.finish(lane.lighting.frameWork) };
      links = 0;
      renderer.info.reset();
      return stats;
    },
  };
}
