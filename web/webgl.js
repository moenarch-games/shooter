// The engine's mirror owns scene resources and rendering. Load it and its peer
// only after WebGPU fails or when a capture explicitly requests WebGL 2.
let lane;

export async function start(canvas) {
  const [three, engine, world, particles] = await Promise.all([
    import("three"),
    import("./packages/three-lighting/dist/index.js"),
    import("./packages/three-lighting/dist/world-mirror.js"),
    import("./packages/three-lighting/dist/particles.js"),
  ]);
  const renderer = new three.WebGLRenderer({ canvas, powerPreference: "high-performance" });
  if (!renderer.extensions.has("EXT_color_buffer_float")) {
    throw new Error("render-engine requires WebGL 2 with floating-point render targets");
  }
  const [luts] = await Promise.all([
    engine.loadToneMappingLuts(),
    document.fonts.load('600 18px "Barlow Semi Condensed"'),
  ]);
  const mirror = new world.WorldMirror();
  const scene = new three.Scene();
  scene.add(mirror.root);
  const hud = document.createElement("canvas");
  hud.style.pointerEvents = "none";
  hud.setAttribute("aria-hidden", "true");
  canvas.dataset.renderer = "webgl2";
  canvas.after(hud);
  lane = {
    three, engine, world, particles, renderer, luts, mirror, scene,
    hud: hud.getContext("2d"), previews: new WeakMap(),
    camera: new three.PerspectiveCamera(), emitters: [],
  };
}

export function grade(temperature, saturation, highlights) {
  lane.grade = {
    global: { temperature },
    shadows: { saturation }, midtones: { saturation },
    highlights: { saturation: saturation + highlights },
  };
}

export function add_emitter(description) {
  const emitter = new lane.particles.ParticleEmitter(JSON.parse(description));
  lane.scene.add(emitter);
  return lane.emitters.push(emitter) - 1;
}

export function burst(id, count, transform) {
  lane.emitters[id].burst(count, new lane.three.Matrix4().fromArray(transform));
}

export function draw(commands, data, sceneJson, items, [width, height], steps, dt) {
  const { renderer, mirror, camera, world, engine, scene, hud } = lane;
  if (hud.canvas.width !== width || hud.canvas.height !== height ||
      renderer.domElement.width !== width || renderer.domElement.height !== height) {
    renderer.setSize(width, height, false);
    hud.canvas.width = width;
    hud.canvas.height = height;
  }
  mirror.apply({ commands, data });
  const frame = JSON.parse(sceneJson);
  lane.lighting ??= new engine.Lighting(lane.luts, world.sceneLightingOptions(frame));
  const lighting = lane.lighting;
  world.applyScene(lighting, frame);
  if (lane.grade) lighting.colorGrading = lane.grade;
  lighting.debandDither = true;
  world.sceneCamera(camera, frame, width / height);
  for (let tick = 0; tick < steps; tick++) {
    for (const emitter of lane.emitters) emitter.step(dt);
  }
  lighting.render(renderer, scene, camera, null, width, height);
  paintHud(hud, items);
}

// WorldMirror omits the engine overlay. Preserve the game's pixel positions,
// glyph baselines and hit regions, including on high-DPI screens.
function srgb(value) {
  return Math.round(255 * (value <= 0.0031308 ? 12.92 * value : 1.055 * value ** (1 / 2.4) - 0.055));
}

function preview(texture) {
  if (!lane.previews.has(texture)) {
    const { width, height, data } = texture.image;
    const image = document.createElement("canvas");
    image.width = width;
    image.height = height;
    image.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(data), width, height), 0, 0);
    lane.previews.set(texture, image);
  }
  return lane.previews.get(texture);
}

function paintHud(ctx, items) {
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
        const texture = lane.mirror.texture(tag - 1);
        if (!texture) continue;
        ctx.save();
        ctx.clip();
        ctx.drawImage(preview(texture), x, y, w, h);
        ctx.restore();
      }
    }
  }
}
