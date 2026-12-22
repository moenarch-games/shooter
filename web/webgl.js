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
    paintHud: hudPainter(hud.getContext("2d"), mirror), previews: new WeakMap(),
    camera: new three.PerspectiveCamera(), emitters: [],
    lightSlots: pointLightSlots(three),
    updateBounds: skinBounds(three),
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

export function add_emitter(description) {
  if (remote) return remote.emitter(description);
  const emitter = new lane.particles.ParticleEmitter(JSON.parse(description));
  lane.scene.add(emitter);
  return lane.emitters.push(emitter) - 1;
}

export function burst(id, count, transform) {
  if (remote) return remote.burst(id, count, transform);
  lane.emitters[id].burst(count, new lane.three.Matrix4().fromArray(transform));
}

// Keep lights whose range touches the view, in draw order. Drydock reaches
// nine visible lights on its first firefight. Reserve enough to cover that
// burst with the shaders linked at startup, then grow in steps for larger fights.
export function pointLightSlots(three) {
  const projection = new three.Matrix4();
  const view = new three.Frustum();
  const sphere = new three.Sphere();
  const sizes = [16, 32, 64, 128];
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

// The mirror supplies mesh-local joint matrices and an unposed geometry sphere.
// Enclose each joint's transformed box. Every weighted blend remains inside
// their union's bounding box, even for joints with nonuniform scale.
export function skinBounds(three) {
  const rest = new three.Box3();
  const joint = new three.Box3();
  const posed = new three.Box3();
  return (root) => {
    for (const mesh of root.children) {
      if (!mesh.isSkinnedMesh) continue;
      mesh.geometry.boundingSphere.getBoundingBox(rest);
      posed.makeEmpty();
      for (const bone of mesh.skeleton.bones) {
        posed.union(joint.copy(rest).applyMatrix4(bone.matrixWorld));
      }
      posed.getBoundingSphere(mesh.boundingSphere ??= new three.Sphere());
      mesh.frustumCulled = true;
    }
  };
}

// A kit can send resource changes before the first draw. Both paths use
// exactly the same ordered mirror and the same resource identifiers.
export function upload(commands, data) {
  if (remote) return remote.upload(commands, data);
  const applied = lane.mirror.apply({ commands, data });
  globalThis.shooterTrace?.mirrorBatch?.(data.byteLength, applied);
}

// Beams and muzzle flashes blend without a texture. Scorch marks blend with one.
// Match the mirror's tinted instances without drawing or uploading a placeholder.
function fireScene({ three, engine }) {
  const scene = new three.Scene();
  const geometry = new three.PlaneGeometry();
  for (const baseColorTexture of [null, new three.Texture()]) {
    const material = new engine.LitMaterial({ alphaMode: "blend", baseColorTexture });
    const mesh = new three.InstancedMesh(geometry, material, 1);
    mesh.setColorAt(0, new three.Color());
    scene.add(mesh);
  }
  return scene;
}

// These effects never cast shadows. Compile their colour passes once at the
// current drawing size, independently of the sky and cascade configuration.
export function prepareFire(state) {
  const { lighting, renderer, camera } = state;
  const { sun, sky } = lighting;
  const gl = renderer.getContext();
  try {
    // The first capability query can wait on the opening draw. Without
    // parallel linking, reading program status can also block on queued work.
    // Poll each fence once per draw and let the game continue in the meantime.
    if (state.fireFence) {
      if (gl.clientWaitSync(state.fireFence, 0, 0) === gl.TIMEOUT_EXPIRED) return;
      gl.deleteSync(state.fireFence);
      state.fireFence = null;
    }
    lighting.sun = lighting.sky = null;
    state.fireJob ??= lighting.prepareSteps(
      renderer, fireScene(state), camera, null, undefined, undefined, { upload: false },
    );
    const compiling = state.fireJob.phase === "programs";
    state.fireReady = state.fireJob.step(0.5);
    if (compiling && state.fireJob.phase === "links" && !renderer.extensions.has("KHR_parallel_shader_compile")) {
      state.fireFence = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
    }
  } catch (error) {
    console.warn("Preparing weapon effects failed, compiling on draw", error);
    state.fireReady = true;
  } finally {
    lighting.sun = sun;
    lighting.sky = sky;
    if (state.fireReady) state.fireJob = null;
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

export function draw(commands, data, sceneJson, items, size, scale, fullResolution, steps, dt) {
  if (remote) return remote.draw(commands, data, sceneJson, items, size, scale, fullResolution, steps, dt);
  const [width, height] = size;
  const start = lane.profiling ? performance.now() : 0;
  const { renderer, mirror, camera, world, engine, scene, paintHud } = lane;
  const mark = globalThis.shooterTrace?.webglDraw?.();
  // Only the 3D canvas is upscaled by CSS. Keep HUD and hit regions at native size.
  const sceneWidth = Math.max(1, Math.round(width * scale));
  const sceneHeight = Math.max(1, Math.round(height * scale));
  if (renderer.domElement.width !== sceneWidth || renderer.domElement.height !== sceneHeight) {
    renderer.setSize(sceneWidth, sceneHeight, false);
  }
  mark?.("resizeMs");
  upload(commands, data);
  mark?.(); // WorldMirror already times every upload, including textures before draw.
  lane.updateBounds(mirror.root);
  mark?.("boundsMs");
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
  }
  world.applyScene(lighting, frame);
  if (lane.grade) lighting.colorGrading = lane.grade;
  lighting.debandDither = true;
  mark?.("sceneMs");
  for (let tick = 0; tick < steps; tick++) {
    for (const emitter of lane.emitters) emitter.step(dt);
  }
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
    lane.fireFence = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
  } else if (!lane.fireReady) {
    prepareFire(lane);
  }
  mark?.("presetMs");
  paintHud(items, width, height);
  mark?.("hudMs");
  if (lane.profiling) performance.measure("shooter-webgl-draw", { start });
}

// WorldMirror omits the engine overlay. Preserve the game's pixel positions,
// glyph baselines and hit regions, including on high-DPI screens.
function srgb(value) {
  return Math.round(255 * (value <= 0.0031308 ? 12.92 * value : 1.055 * value ** (1 / 2.4) - 0.055));
}

function preview(texture) {
  if (!lane.previews.has(texture)) {
    const { width, height, data } = texture.image;
    const image = typeof document === "undefined" ? new OffscreenCanvas(width, height) : document.createElement("canvas");
    image.width = width;
    image.height = height;
    image.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(data), width, height), 0, 0);
    lane.previews.set(texture, image);
  }
  return lane.previews.get(texture);
}

// The 2D canvas keeps its pixels while the 3D view moves. Keep a private
// copy of the last commands because the next WASM call can reuse the view.
export function hudPainter(ctx, mirror) {
  const { canvas } = ctx;
  let previous = new Float32Array();
  let length = -1;
  canvas.addEventListener("contextrestored", () => { length = -1; });
  return (items, width, height) => {
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    } else if (length === items.length) {
      let i = 0;
      while (i < length && previous[i] === items[i]) i++;
      if (i === length) return;
    }
    length = -1;
    if (!paintItems(ctx, mirror, items)) return;
    if (previous.length < items.length) previous = new Float32Array(items.length);
    previous.set(items);
    length = items.length;
  };
}

function paintItems(ctx, mirror, items) {
  let reusable = true;
  ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
  let fontSize = 0;
  for (let i = 0; i < items.length; i += 10) {
    const tag = items[i], x = items[i+1], y = items[i+2];
    const w = items[i+3], h = items[i+4], radius = items[i+5];
    ctx.globalAlpha = items[i+9];
    ctx.fillStyle = `rgb(${srgb(items[i+6])},${srgb(items[i+7])},${srgb(items[i+8])})`;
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
        // The same command can point at a newly loaded or replaced preview.
        reusable = false;
        const texture = mirror.texture(tag - 1);
        if (!texture) continue;
        ctx.save();
        ctx.clip();
        ctx.drawImage(preview(texture), x, y, w, h);
        ctx.restore();
      }
    }
  }
  return reusable;
}

// Worker acknowledgements follow the actual draw. A performance run counts
// every Three.js pass on the context that actually submitted the frame.
export function standardReady() {
  return lane.standard === "ready";
}

export function measureRenderer() {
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
  let batches = 0;
  let largest = 0;
  globalThis.shooterTrace = {
    mirrorBatch(bytes) {
      batches++;
      largest = Math.max(largest, bytes);
    },
  };
  return {
    adapter,
    finish() {
      const stats = { glDraws: renderer.info.render.calls, glPrograms: links, mirrorBatches: batches, mirrorBatchBytes: largest };
      links = 0;
      renderer.info.reset();
      largest = batches = 0;
      return stats;
    },
  };
}
