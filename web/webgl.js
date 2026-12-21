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
    lightSlots: pointLightSlots(three),
    updateBounds: skinBounds(three),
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

// three-lighting specializes each material's shader for the exact point light count.
// Keep flashes and rockets in a few shared sizes, preserving order and every light
// whose range touches the view. Spare slots emit nothing and cast no shadows.
export function pointLightSlots(three) {
  const projection = new three.Matrix4();
  const view = new three.Frustum();
  const sphere = new three.Sphere();
  const sizes = [4, 8, 16, 32, 64, 128];
  const off = {
    position: [0, -10000, 0], color: [0, 0, 0], intensity: 0, range: 1, radius: 0.05, shadows: null,
  };
  return (camera, lights) => {
    projection.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse);
    view.setFromProjectionMatrix(projection);
    const visible = lights.filter((light) => {
      sphere.center.fromArray(light.position);
      sphere.radius = light.range;
      return view.intersectsSphere(sphere);
    });
    // Don't round a crowded scene up past the WebGL 2 uniform block limit.
    const size = sizes.find((n) => n >= visible.length) ?? visible.length;
    while (visible.length < size) visible.push(off);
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

export function draw(commands, data, sceneJson, items, [width, height], steps, dt) {
  const { renderer, mirror, camera, world, engine, scene, hud } = lane;
  if (hud.canvas.width !== width || hud.canvas.height !== height ||
      renderer.domElement.width !== width || renderer.domElement.height !== height) {
    renderer.setSize(width, height, false);
    hud.canvas.width = width;
    hud.canvas.height = height;
  }
  mirror.apply({ commands, data });
  lane.updateBounds(mirror.root);
  const frame = JSON.parse(sceneJson);
  lane.lighting ??= new engine.Lighting(lane.luts, world.sceneLightingOptions(frame));
  const lighting = lane.lighting;
  world.sceneCamera(camera, frame, width / height);
  frame.pointLights = lane.lightSlots(camera, frame.pointLights);
  world.applyScene(lighting, frame);
  if (lane.grade) lighting.colorGrading = lane.grade;
  lighting.debandDither = true;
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
