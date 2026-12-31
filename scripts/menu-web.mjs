// The main menu clicked through in a real browser (shooter#154): serves web/dist on loopback,
// opens the page with no query (the main menu) in headless Chromium at 1280x720 on WebGPU and
// drives it with the mouse as a person would: Practice on each of its three arenas, a fighter
// count chosen and the match started, Leave back to the menu, Play Online unable to join (its public
// host is the page's own server) and Play Offline's bot match and back (SHOOTER_MENU_PUBLIC=1: Play
// Online joins the deployed public host, shooter#156),
// the Robot Workshop and its Back, the Workshop's active build (shooter#155: a loadout saved as
// SCOUT, made active with Done, an edit dropped with Back, still active after a reload and played
// by a practice match), and Settings with the developer connection. Every step checks
// what the page's readout (`window.shooterMenu`: the menu's page, its choice and where its items
// are, or the match's map, fighters and label) says against what the step should do, and
// screenshots the page into OUT. Nothing connects anywhere: the page makes no network request
// beyond its own files. Then (shooter#74, `controlsInMatch`; alone with SHOOTER_MENU_ONLY=controls)
// rebound keys, precision aim's turret tracking, the all-guns group, pointer lock through a
// resize and a second match, and the touch AIM and ALL buttons on an emulated phone, each
// checked against what the match readout says the client sent.
//
// SHOOTER_MENU_ONLY=graphics checks Standard, Balanced and Potato with mouse and phone touch,
// including background compilation, rendered dimensions, reload, resize, a match and its average FPS.
//
// Usage (after scripts/build-web.sh): node scripts/menu-web.mjs OUT
// e.g. node scripts/menu-web.mjs docs/captures/154
// It exits non-zero on the first step that does not do what it should.
// SHOOTER_MENU_CONNECT and SHOOTER_MENU_CERTHASH join a running host at the end;
// SHOOTER_MENU_PEOPLE=<n> then waits until that match holds n people (with the native
// menu_views example joining the same match: a native and a browser client in one match,
// shooter#63), and SHOOTER_MENU_PLAY_SHOT=1 clicks into it (the pointer locked) before its shot.
//
// Private Match (shooter#157): the default run checks its refusals with no host (the page's own
// server makes no rooms: creating says so, a typo and an unknown code are refused).
// SHOOTER_MENU_ONLY=private with SHOOTER_MENU_PRIVATE_HOST=https://127.0.0.1:4433/shooter (a
// local shooter-server, its certificate trusted by SHOOTER_MENU_SPKI=<base64 SHA-256 of its public
// key> for its HTTPS, SHOOTER_MENU_CERTHASH=<hex SHA-256 of the certificate> for WebTransport)
// or SHOOTER_MENU_PUBLIC=1 (the deployed host, from the Pages origin) walks a real one: a
// 2-fighter room created on the proving cell, a second page joining from its invitation link
// (`?room=`), a third refused as full and a fourth for an unknown code, then both leave.
//
// WebGPU runs on the machine's GPU (Vulkan), as scripts/capture-web.mjs; `?renderer=webgl2` (the
// WebGL 2 renderer) by SHOOTER_MENU_RENDERER=webgl2.
import { createServer } from "node:http";
import { mkdir, readFile } from "node:fs/promises";
import path from "node:path";
import { chromium } from "playwright";
import { confirmSwiftShader, graphicsArgs, installCaptureHold, softwareScreenshot, waitForSoftwareFrames } from "./performance/browser.mjs";
import { observe } from "./performance/observe.mjs";

const root = path.resolve("web/dist");
const types = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".wasm": "application/wasm",
};

function serve() {
  const server = createServer(async (request, response) => {
    const name = new URL(request.url ?? "/", "http://localhost").pathname;
    const file = path.join(root, name === "/" ? "index.html" : name);
    if (!file.startsWith(root + path.sep)) {
      response.writeHead(403).end();
      return;
    }
    try {
      const body = await readFile(file);
      response.writeHead(200, {
        "content-type": types[path.extname(file)] ?? "application/octet-stream",
      });
      response.end(body);
    } catch {
      response.writeHead(404).end();
    }
  });
  return new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => resolve(server));
  });
}

const [out] = process.argv.slice(2);
if (!out) {
  console.error("usage: node scripts/menu-web.mjs OUT");
  process.exit(2);
}
await readFile(path.join(root, "shooter_client_bg.wasm")).catch(() => {
  console.error("web/dist has no wasm build: run scripts/build-web.sh first");
  process.exit(2);
});
await mkdir(out, { recursive: true });

// SHOOTER_MENU_SWIFTSHADER=1 uses the profile lane's software backend. Its screenshots
// can have a blank canvas, so the checks read the game's published state.
const software = !!process.env.SHOOTER_MENU_SWIFTSHADER;
const softwareWebGpu = software && process.env.SHOOTER_MENU_RENDERER !== "webgl2";
const browser = await chromium.launch({
  args: [
    ...graphicsArgs(process.env.SHOOTER_MENU_RENDERER, software),
    // A local private-match host's self-signed certificate (shooter#157), for fetch and WebTransport.
    ...(process.env.SHOOTER_MENU_SPKI ? [`--ignore-certificate-errors-spki-list=${process.env.SHOOTER_MENU_SPKI}`] : []),
  ],
});
const server = await serve();
const { port } = server.address();
const logs = [];
let pageError;
// SHOOTER_MENU_PUBLIC=1: Play Online against the deployed public host (shooter#156). The menu
// page is then this build served as if from the Pages origin (each request under `pages` answered
// from the local server), the one browser origin the public host admits.
const publicHost = process.env.SHOOTER_MENU_PUBLIC ? "https://moenarch.com:4433/shooter/" : null;
// SHOOTER_MENU_PRIVATE_HOST: a local host for Private Match (shooter#157), its own requests allowed.
const privateHost = process.env.SHOOTER_MENU_PRIVATE_HOST?.replace(/\/$/, "") ?? null;
const pages = "https://moenarch-games.github.io/shooter/";
// Every request stays on the page's own server: no host, no connection attempt.
const foreign = [];
/** A fresh page (its own storage) watched for logs and requests off the page's server. */
async function open(options) {
  const context = await browser.newContext(options);
  if (publicHost) {
    await context.route(`${pages}**`, async (route) => {
      const url = new URL(route.request().url());
      const local = `http://127.0.0.1:${port}/${url.pathname.slice(new URL(pages).pathname.length)}${url.search}`;
      await route.fulfill({ response: await route.fetch({ url: local }) });
    });
  }
  const opened = await context.newPage();
  if (softwareWebGpu) {
    // Exercise the real low-end preset on the CPU renderer. The graphics
    // journey starts from fresh defaults and checks all presets itself.
    const graphics = process.env.SHOOTER_MENU_ONLY === "graphics" ? undefined : "potato";
    await opened.addInitScript(observe, { swiftshader: true, graphics });
    await opened.addInitScript(installCaptureHold);
  }
  opened.on("console", (message) => logs.push(message.text()));
  // The game draws its own text fields: no dialog of the browser's opens.
  opened.on("dialog", (dialog) => {
    pageError ??= new Error(`the browser opened a dialog: ${dialog.message()}`);
    return dialog.dismiss();
  });
  opened.on("pageerror", (error) => {
    logs.push(`page error: ${error.message}`);
    if (softwareWebGpu) pageError ??= error;
  });
  opened.on("request", (request) => {
    const url = request.url();
    // With SHOOTER_MENU_PUBLIC=1 Play Online asks the deployed public host.
    const allowed =
      url.startsWith(`http://127.0.0.1:${port}/`) ||
      // The page's own memory (a texture worker's), no request at all.
      url.startsWith(`blob:http://127.0.0.1:${port}/`) ||
      (publicHost && (url.startsWith(publicHost) || url.startsWith(pages))) ||
      (privateHost && url.startsWith(`${privateHost}/`));
    if (!allowed) foreign.push(url);
  });
  return opened;
}
// The helpers below drive whichever page is current; the controls checks open their own.
let page = await open({ viewport: { width: 1280, height: 720 } });

let shots = 0;
function check(condition, what, state) {
  if (pageError) throw pageError;
  if (!condition) {
    throw new Error(`${what}\n${state ? JSON.stringify({ ...state, targets: undefined }) : ""}`);
  }
  console.log(`ok: ${what}`);
}

const read = () => page.evaluate(() => Reflect.get(window, "shooterMenu") ?? null);
const builder = () => page.evaluate(() => Reflect.get(window, "shooterBuilder") ?? null);

/** The readout once `ready(state)` holds. */
async function until(ready, what, source = read) {
  const deadline = Date.now() + (softwareWebGpu ? 120_000 : 20_000);
  let state = await source();
  while (!(state && ready(state))) {
    if (pageError || Date.now() > deadline) check(false, `timed out: ${what}`, state);
    await page.waitForTimeout(50);
    state = await source();
  }
  check(true, what);
  return state;
}

async function shoot(name, timeout = 30_000) {
  shots += 1;
  const file = path.join(out, `browser-${String(shots).padStart(2, "0")}-${name}.png`);
  if (softwareWebGpu) await softwareScreenshot(page, file);
  else await page.screenshot({ path: file, timeout });
  console.log(`   ${file}`);
}

/** Clicks the readout's item called `name` (its position is in the window's device pixels). */
async function click(state, name, touch = false) {
  const target = state.targets.find((item) => item.name === name);
  check(target, `${name} is on the ${state.screen} page`, state);
  const ratio = await page.evaluate(() => devicePixelRatio);
  const [x, y] = target.at.map((value) => value / ratio);
  if (touch) return page.touchscreen.tap(x, y);
  await page.mouse.move(x, y, { steps: 3 });
  await page.mouse.down();
  await page.mouse.up();
}

/** `text` typed into the menu's field `name` in place of what it held, then Enter. */
async function type(state, name, text) {
  await click(state, name);
  await until((s) => s.editing === name, `${name} is typed into`);
  await page.keyboard.press("ControlOrMeta+A");
  if (text) await page.keyboard.type(text);
  else await page.keyboard.press("Delete");
  await page.keyboard.press("Enter");
  return until((s) => s.editing === null, `Enter ends typing into ${name}`);
}

// Explicit counts exercise the graphics checks. For ordinary screenshots a
// new draw with the kits loaded is a stronger signal than 30 animation callbacks.
async function settle(frames) {
  if (softwareWebGpu && frames === undefined) {
    await waitForSoftwareFrames(page, 1);
    await confirmSwiftShader(page);
    return;
  }
  await page.evaluate(
    (count) =>
      new Promise((done) => {
        const step = (left) => (left <= 0 ? done() : requestAnimationFrame(() => step(left - 1)));
        step(count);
      }),
    frames ?? 30,
  );
}

/** Holds `key` down until the match readout says `ready`, then lets go. */
async function holding(key, ready, what) {
  await page.keyboard.down(key);
  const state = await until(ready, what);
  await page.keyboard.up(key);
  return state;
}

// Observe the actual targets on the JS side of wasm-bindgen, independently of
// the menu's reported preference. WebGPU renders into scaled depth and colour
// targets while WebGL has separate 3D and HUD canvases.
async function graphicsSettings(touch) {
  const renderer = process.env.SHOOTER_MENU_RENDERER;
  const webgl = renderer === "webgl2";
  page = await open(touch
    ? { viewport: { width: 844, height: 390 }, hasTouch: true, isMobile: true, deviceScaleFactor: 2 }
    : { viewport: { width: 1280, height: 720 } });
  if (webgl) await page.addInitScript(() => {
    // Count actual sun-map storage. Descriptors alone cost no GPU memory.
    window.sunMaps = 0;
    for (const method of ["texImage2D", "texStorage2D"]) {
      const gl = WebGL2RenderingContext.prototype;
      const allocate = gl[method];
      gl[method] = function (...args) {
        if (args[2] === this.DEPTH_COMPONENT32F && args[3] === 2048 && args[4] === 2048) window.sunMaps++;
        return allocate.apply(this, args);
      };
    }
  });
  await page.addInitScript(() => {
    window.depthSizes = [];
    window.maxShadows = 0;
    if (!window.GPUDevice) return;
    let shadows = 0;
    const pass = GPUCommandEncoder.prototype.beginRenderPass;
    GPUCommandEncoder.prototype.beginRenderPass = function (descriptor) {
      if (descriptor.label === "shadow") shadows++;
      return pass.call(this, descriptor);
    };
    // Hold background lighting on a saved Potato load. Visible geometry must
    // still draw, while the unused shadow pipelines stay off the GPU queue.
    window.startup = { shadows: 0, background: 0, lit: 0 };
    if (localStorage.getItem("shooter.graphics") === "potato") {
      window.startupLighting = new Promise(resolve => { window.releaseLighting = resolve; });
    }
    window.skyPrograms = 0;
    window.occlusionModules = [];
    window.skyDraws = 0;
    const setPipeline = GPURenderPassEncoder.prototype.setPipeline;
    GPURenderPassEncoder.prototype.setPipeline = function (pipeline) {
      if (pipeline.label === "lit") window.startup.lit++;
      if (pipeline.label === "overlay") window.startup.overlay = true;
      if (pipeline.label === "render sky") window.skyDraws++;
      return setPipeline.call(this, pipeline);
    };
    window.resetPipelines = (samples) => {
      window.alternateSamples = samples;
      window.alternateLit = 0;
      window.syncTonemaps = 0;
      window.lit = { sync: 0, async: 0, modules: 0, blended: 0, doubleSided: 0, combined: 0 };
      window.effects = { particles: 0, shaded: 0, waits: 0, bloom: 0, live: false, late: [] };
    };
    window.resetPipelines();
    const complete = GPUQueue.prototype.onSubmittedWorkDone;
    GPUQueue.prototype.onSubmittedWorkDone = function () {
      const result = complete.call(this);
      if (!window.holdPipelines) return result;
      window.effects.waits++;
      return Promise.all([result, window.holdPipelines]).then(() => undefined);
    };
    const submit = GPUQueue.prototype.submit;
    GPUQueue.prototype.submit = function (buffers) {
      // Uploads can submit before a frame. The menu overlay also draws
      // when the robot and arena kits are still loading.
      if (window.startup.overlay) window.startup.submitted = true;
      window.maxShadows = Math.max(window.maxShadows, shadows);
      shadows = 0;
      if (window.shooterMenu?.graphicsPending) window.drewWhilePending = true;
      return submit.call(this, buffers);
    };
    const shader = GPUDevice.prototype.createShaderModule;
    GPUDevice.prototype.createShaderModule = function (descriptor) {
      if (descriptor.label?.startsWith("lit")) {
        window.lit.modules++;
        if (window.startup.submitted) window.startup.lightingAfterSubmit = true;
      }
      if (descriptor.label === "shaded particles") window.effects.shaded++;
      if (descriptor.label?.startsWith("ssao")) window.occlusionModules.push(descriptor.label);
      return shader.call(this, descriptor);
    };
    for (const [method, kind] of [["createRenderPipeline", "sync"], ["createRenderPipelineAsync", "async"],
      ["createComputePipeline", "sync"]]) {
      const original = GPUDevice.prototype[method];
      GPUDevice.prototype[method] = function (descriptor) {
        const result = original.call(this, descriptor);
        if (kind === "async" && ["fragment", "fragment_soft"].includes(descriptor.label)) window.effects.particles++;
        if (descriptor.label === "sun shadow") {
          if (kind === "async") window.startup.background++;
          else window.startup.shadows++;
        }
        if (descriptor.label === "render sky") window.skyPrograms++;
        if (descriptor.label?.startsWith("bloom ")) window.effects.bloom++;
        if (kind === "sync" && window.effects.live) window.effects.late.push(descriptor.label);
        if (kind === "sync" && descriptor.label === "tonemap") window.syncTonemaps++;
        if (descriptor.label !== "lit") return result;
        const alternate = (descriptor.multisample?.count ?? 1) === window.alternateSamples;
        window.lit[kind]++;
        const blend = !!descriptor.fragment?.targets?.[0]?.blend;
        const doubleSided = descriptor.primitive?.cullMode === "none";
        // The menu already primes plain opaque lighting at startup.
        const kitVariant = alternate && (blend || doubleSided);
        if (kind === "async" && kitVariant) window.alternateLit++;
        if (blend) window.lit.blended++;
        if (doubleSided) window.lit.doubleSided++;
        if (blend && doubleSided) window.lit.combined++;
        const held = window.startupLighting ?? (kitVariant && window.holdPipelines);
        if (kind === "async" && held) {
          return Promise.all([result, held]).then(([pipeline]) => pipeline);
        }
        return result;
      };
    }
    const create = GPUDevice.prototype.createTexture;
    GPUDevice.prototype.createTexture = function (descriptor) {
      const texture = create.call(this, descriptor);
      // Full-size depth marks the replacement of the live targets after preparation.
      if (texture.format.startsWith("depth") && texture.width > 1 && texture.sampleCount === 4) window.effects.live = true;
      if (texture.format.startsWith("depth")) window.depthSizes.push({
        size: [texture.width, texture.height], samples: texture.sampleCount, layers: texture.depthOrArrayLayers,
      });
      return texture;
    };
  });
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  const query = new URLSearchParams({ loadout: "warden" });
  if (webgl) query.set("renderer", "webgl2");
  if (touch) query.set("touch", "1");
  await page.goto(`http://127.0.0.1:${port}/?${query}`);
  let state = await until((s) => s.screen === "Main" && s.graphics === "Standard", "Standard is the default");
  const press = (name) => click(state, name, touch);
  async function dimensions(scale) {
    await settle(3);
    const sizes = await page.evaluate(async () => {
      const canvas = document.querySelector("canvas");
      // Read the same output box as winit. Emulation can scale input coordinates
      // without changing the device pixels in the canvas's content box.
      const output = await new Promise((resolve) => {
        const observer = new ResizeObserver(([entry]) => {
          observer.disconnect();
          const box = entry.devicePixelContentBoxSize[0];
          resolve([box.inlineSize, box.blockSize]);
        });
        observer.observe(canvas, { box: "device-pixel-content-box" });
      });
      const gl = canvas.dataset.renderer === "webgl2";
      const hud = gl ? canvas.nextElementSibling : canvas;
      const depth = window.depthSizes.splice(0);
      return { gl, depth, canvas: [canvas.width, canvas.height], hud: [hud.width, hud.height], output };
    });
    const matches = (size, factor) => size.every((n, i) => n === Math.round(sizes.output[i] * factor));
    check(sizes.gl === webgl && matches(sizes.hud, 1), "the selected renderer keeps the full HUD", sizes);
    const samples = scale === 1 ? 4 : 1;
    check(webgl ? matches(sizes.canvas, scale) :
      sizes.depth.some((entry) => matches(entry.size, scale) && entry.samples === samples),
      `the 3D scene uses scale ${scale.toFixed(2)} and the expected sample count`, sizes);
  }
  // Include opening Settings in the trace so moving the stall one click earlier fails too.
  async function firstSwitch(name, scale) {
    await settle(30);
    // Hold real preparation work for each direction that compiles on demand,
    // even on a machine whose pipeline cache is hot.
    const cancel = touch && (!webgl || name === "Standard");
    if (webgl && name === "Standard") {
      await page.evaluate(async () => {
        const { Lighting } = await import("./packages/three-lighting/dist/index.js");
        const prepare = Lighting.prototype.prepareSteps;
        const render = Lighting.prototype.render;
        const trace = window.standardTrace = {
          requests: 0, steps: 0, programs: 0, draws: 0, links: 0, skies: 0, preparedSky: false,
          potatoSkies: 0, preparedMaps: 0, filtered: 0, lateFilters: 0, casterViews: 0,
          sunPasses: [],
        };
        Lighting.prototype.prepareSteps = function (...args) {
          trace.requests++;
          const job = prepare.apply(this, args);
          const step = job.step.bind(job);
          // Hold a real, partially completed preparation across cancellation.
          let released = !window.holdPipelines;
          window.holdPipelines?.then(() => { released = true; });
          job.step = (budget) => {
            if (!released && trace.steps) return false;
            trace.preparedSky ||= Boolean(this.sky);
            // Only count offscreen shadow passes inside the preparation step.
            const renderer = args[0];
            const renderScene = renderer.render;
            renderer.render = (scene, camera) => {
              if (camera === this.shadowCamera && renderer.getRenderTarget()?.width === 1) trace.casterViews++;
              return renderScene.call(renderer, scene, camera);
            };
            let done;
            try { done = step(budget); }
            finally { renderer.render = renderScene; }
            if (done) {
              trace.preparedMaps = window.sunMaps;
              if (this.sky) trace.filtered = this.skyPasses.environmentFilters;
            }
            trace.programs = job.work.programs;
            trace.steps = job.work.steps;
            return released && done;
          };
          return job;
        };
        Lighting.prototype.render = function (renderer, ...args) {
          const before = renderer.info.programs.length;
          const result = render.call(this, renderer, ...args);
          if (this.sun?.shadows) {
            window.maxShadows = Math.max(window.maxShadows, this.sun.shadows.numCascades);
            if (trace.sunPasses.length < 10) {
              trace.sunPasses.push(this.frameWork.passes
                .filter(({ pass }) => pass.startsWith("cascade "))
                .map(({ pass }) => pass.slice("cascade ".length)).join(""));
            }
            trace.draws++;
            if (this.sky) {
              if (trace.draws === 1) trace.lateFilters = this.skyPasses.environmentFilters - trace.filtered;
              trace.skies++;
            }
            trace.links += renderer.info.programs.length - before;
          } else {
            if (this.sky) trace.potatoSkies++;
            if (window.shooterMenu?.graphicsPending) window.drewWhilePending = true;
          }
          return result;
        };
      });
    }
    await page.evaluate(({ hold, samples }) => {
      window.resetPipelines?.(samples);
      if (hold) window.holdPipelines = new Promise((resolve) => { window.releasePipelines = resolve; });
      let last = performance.now();
      window.switchGap = 0;
      const frame = () => {
        const now = performance.now();
        window.switchGap = Math.max(window.switchGap, now - last);
        last = now;
        window.switchFrame = requestAnimationFrame(frame);
      };
      frame();
    }, { hold: cancel, samples: scale === 1 ? 4 : 1 });
    await press("Settings");
    state = await until((s) => s.screen === "Settings", "Settings opens");
    if (!webgl) {
      await page.waitForFunction(() => window.alternateLit > 0);
      check(await page.evaluate(() => !window.shooterMenu.graphicsPending && window.effects.bloom === 0),
        "Settings starts alternate lighting before selection and leaves effects alone");
    }
    await press(name);
    if (cancel) {
      const current = name === "Standard" ? "Potato" : "Standard";
      await until((s) => s.graphics === name && s.graphicsPending, "the change waits for compilation");
      await page.waitForFunction(() => window.drewWhilePending);
      await press(current);
      await until((s) => s.graphics === current && !s.graphicsPending, "input cancels the pending switch");
      if (webgl) {
        await dimensions(2 / 3);
        check(await page.evaluate(() => window.standardTrace.draws === 0), "no shadows before Standard is ready");
      } else {
        check(await page.evaluate(() => window.depthSizes.every(({ size }) => size[0] === 1)),
          "frames keep submitting without replacing the live targets");
      }
      await press(name);
      await until((s) => s.graphics === name && s.graphicsPending, "the new selection still waits");
      if (!webgl && name === "Standard") {
        await settle(4);
        const effects = await page.evaluate(() => window.effects);
        check(effects.waits > 0 && effects.bloom === 0, "effect preparation waits for the busy queue after cancellation", effects);
      }
      await page.evaluate(() => window.releasePipelines());
    }
    state = await until((s) => s.graphics === name && !s.graphicsPending, `${name} applies live`);
    await dimensions(scale);
    await settle(10);
    const trace = await page.evaluate(() => {
      cancelAnimationFrame(window.switchFrame);
      return { maxGapMs: Math.round(window.switchGap), lit: window.lit, effects: window.effects, standard: window.standardTrace };
    });
    console.log(`First switch to ${name}`, trace);
    if (webgl && name === "Standard") {
      const { requests, steps, programs, draws, links, skies, preparedSky, potatoSkies } = trace.standard;
      check(requests === 1 && steps > 0 && programs > 0 && draws > 0 && links === 0,
        "WebGL links the Standard programs once before the first full draw", trace);
      check(trace.standard.preparedMaps === 4 && await page.evaluate(() => window.sunMaps === 4),
        "WebGL allocates four Standard sun maps during preparation and none on first draw", trace);
      check(trace.standard.filtered === 1 && trace.standard.lateFilters === 0,
        "WebGL filters the environment once before the first full draw", trace);
      check(trace.standard.casterViews === 4, "WebGL prepares all four caster views offscreen", trace);
      const [first, ...later] = trace.standard.sunPasses;
      check(first === "0123" && later.includes("012") && later.includes("013") &&
        later.every((views, i) => views === "0123" ||
          (["012", "013"].includes(views) && views !== later[i - 1])),
        "WebGL Standard draws every sun map first and alternates distant updates", trace);
      check(preparedSky && skies === draws && potatoSkies === 0,
        "WebGL prepares the sky while Potato keeps drawing without it", trace);
    }
    if (!webgl) check(await page.evaluate(() => window.syncTonemaps === 0),
      "the first frames use a prepared tone mapper");
    if (!webgl && name === "Standard") {
      const { particles, shaded, live, late, bloom, waits } = trace.effects;
      check(bloom > 0 && (!cancel || waits >= 2), "Standard schedules its effects after queue progress", trace);
      check(live && late.length === 0, "the first full-size frames create no synchronous pipelines", trace);
      check(particles > 0 && shaded === 0, "only the particle shaders used by the game are requested", trace);
    }
    if (!webgl) check(trace.lit.blended > 0 && trace.lit.doubleSided > 0 && trace.lit.combined === 0,
      "the menu kits need blended and double-sided lighting separately", trace);
    if (!webgl) check(trace.lit.modules === 0 && trace.lit.sync === 0 && trace.lit.async > 0,
      "the lighting shader is ready and new pipelines compile asynchronously", trace);
  }
  async function checkOcclusion(supported) {
    // Unsupported adapters have no SSAO. On others, both the initial Standard
    // load and the switch from saved Potato read the main pass's depth.
    if (webgl) return;
    const modules = await page.evaluate(() => window.occlusionModules);
    const expected = ["ssao", "ssao main-pass depth", "ssao main-pass denoise"];
    const enabled = supported ?? modules.length > 0;
    const matches = modules.length === expected.length && expected.every((name) => modules.includes(name));
    check(enabled ? matches : modules.length === 0,
      "Standard prepares only main-pass occlusion shaders", { modules, enabled });
    return enabled;
  }
  await dimensions(1);
  if (!webgl) {
    check(await page.evaluate(() => window.startup.lightingAfterSubmit),
      "Standard submits a menu frame before preparing single-sample lighting");
  }
  const occlusionSupported = await checkOcclusion();
  await firstSwitch("Potato", 2 / 3);
  const skySupported = !webgl && await page.evaluate(() => window.skyPrograms > 0);
  await shoot("potato-settings");
  await press("Standard");
  state = await until((s) => s.graphics === "Standard" && !s.graphicsPending, "Standard restores full resolution");
  await dimensions(1);
  await press("Potato");
  await until((s) => s.graphics === "Potato" && !s.graphicsPending, "Potato selected again");
  await page.reload();
  state = await until((s) => s.screen === "Main" && s.graphics === "Potato", "reload keeps Potato");
  await dimensions(2 / 3);
  if (webgl) {
    check(await page.evaluate(() => window.sunMaps === 0), "saved Potato allocates no full-size sun maps");
  } else {
    await settle(5);
    await page.waitForFunction(() => window.startup.shadows + window.startup.background > 0);
    const startup = await page.evaluate(() => {
      window.releaseLighting();
      window.startupLighting = null;
      return window.startup;
    });
    check(startup.shadows === 0 && startup.background > 0 && startup.lit > 0,
      "Potato draws lit geometry while shadow pipelines compile in the background", startup);
    check(await page.evaluate((sky) => window.skyDraws === 0 && window.skyPrograms === Number(sky), skySupported),
      "saved Potato skips the sky pass but keeps the Standard pipeline ready");
  }
  await firstSwitch("Standard", 1);
  await checkOcclusion(occlusionSupported);
  if (skySupported) {
    check(await page.evaluate(() => window.skyPrograms === 1 && window.skyDraws > 0),
      "Standard draws the atmospheric sky with the prepared pipeline");
  }
  // Switching between full-resolution presets should only change shadow work.
  for (const [name, cascades, size] of [["Balanced", 2, 1024], ["Standard", 4, 2048]]) {
    await page.evaluate(() => { window.depthSizes.length = 0; });
    await press(name);
    state = await until((s) => s.graphics === name && !s.graphicsPending, `${name} applies live`);
    await page.evaluate(() => { window.maxShadows = 0; });
    await settle(6);
    const observed = await page.evaluate(() => ({
      shadows: window.maxShadows, depthTargets: window.depthSizes,
      saved: localStorage.getItem("shooter.graphics"),
    }));
    const [target] = observed.depthTargets;
    const mapsOnly = observed.depthTargets.length === 1 && target.layers === cascades &&
      target.samples === 1 && target.size.every((n) => n === size);
    check(observed.shadows === cascades && (webgl || mapsOnly),
      `${name} uses ${cascades} cascades and keeps the full-size scene targets`, observed);
    check(observed.saved === name.toLowerCase(), `${name} persists`, observed);
    if (name === "Balanced") await shoot("balanced-settings");
  }
  await press("Potato");
  state = await until((s) => s.graphics === "Potato" && !s.graphicsPending, "return to Potato");
  await press("Back");
  state = await until((s) => s.screen === "Main", "return to main");
  await page.setViewportSize(touch ? { width: 812, height: 375 } : { width: 1152, height: 648 });
  await settle(30);
  await dimensions(2 / 3);
  state = await read();
  await press("Practice");
  state = await until((s) => s.screen === "Practice", "Practice opens after resizing");
  await press("Start");
  state = await until((s) => s.screen === "Match" && s.graphics === "Potato" && !s.graphicsPending && s.averageFps > 0,
    "the match reports average FPS to JavaScript");
  if (touch) {
    await page.locator("#touch-play").tap();
    await until((s) => s.captured, "touch play captures input");
    await page.locator("#touch .aim").tap();
    await until((s) => s.aim && s.sent.tracking, "touch aim reaches the WASM simulation");
  }
  await settle(70);
  console.log(`avg FPS ${(await read()).averageFps.toFixed(1)}`);
  if (webgl) {
    check(await page.evaluate(() => window.standardTrace.potatoSkies === 0),
      "WebGL draws no atmospheric sky after returning to Potato and joining a match");
  }
  await shoot("potato-match");
  if (skySupported && !touch) {
    query.set("map", "proving-cell");
    await page.goto(`http://127.0.0.1:${port}/?${query}`);
    const bench = await until((s) => s.valid && s.sockets?.length > 0, "direct start opens the builder", builder);
    await page.evaluate(() => window.releaseLighting());
    await click({ ...bench, screen: "builder" }, "Ready");
    state = await until((s) => s.screen === "Match" && s.graphics === "Potato" && s.averageFps > 0 &&
      s.targets.some(t => t.name === "Leave"), "direct Potato match offers Leave");
    check(await page.evaluate(() => window.skyPrograms === 0 && window.skyDraws === 0),
      "direct Potato play skips atmosphere compilation");
    await press("Leave");
    state = await until((s) => s.screen === "Main", "Leave opens the menu");
    check(await page.evaluate(() => window.skyPrograms === 1 && window.skyDraws === 0),
      "the first menu prepares the sky after a direct match");
    await firstSwitch("Standard", 1);
    check(await page.evaluate(() => window.skyPrograms === 1 && window.skyDraws > 0),
      "Standard reuses the prepared sky after a direct match");
  }
  check(!errors.length, "no browser exceptions", { errors });
  await page.context().close();
}

/**
 * shooter#74 in a match (Settings → Controls, the control layout, the touch buttons): on the
 * warden (`?loadout=warden`, its roof turret on a rotor), jump rebound to J and precision aim to
 * Z in Settings → Controls play in a practice match; Z zooms and holds the layout's aim button,
 * and the turret tracks the view with it and without (the input sent says so, shooter#374); the
 * middle button fires the all-guns group; the pointer lock survives a window resize, the drawn size follows it; Escape frees the
 * pointer, Leave and a second Start play the rebound keys again. Then on an emulated phone
 * (`?touch=1`, touch input) the AIM button toggles precision aim and ALL held fires every gun.
 */
async function controlsInMatch() {
  // Guns track from the hip too (shooter#374): only the zoom and the layout's aim button (4) end.
  const hip = (s) => !s.aim && s.zoom < 0.05 && (s.buttons & 4) === 0 && s.sent.tracking;
  // The preceding menu keeps submitting frames even after leaving the match.
  // Release that device before asking the same adapter to start the controls run.
  await page.context().close();
  page = await open({ viewport: { width: 1280, height: 720 } });
  const renderer = process.env.SHOOTER_MENU_RENDERER ? `&renderer=${process.env.SHOOTER_MENU_RENDERER}` : "";
  await page.goto(`http://127.0.0.1:${port}/?loadout=warden${renderer}`, { waitUntil: "load" });
  let state = await until((s) => s.screen === "Main", "the page opens on the main menu (the warden)");
  await click(state, "Settings");
  state = await until((s) => s.screen === "Settings", "Settings opens");
  await click(state, "Controls");
  state = await until((s) => s.screen === "Controls", "Settings → Controls opens");
  for (const [action, key, label] of [
    ["move.jump", "KeyJ", "J"],
    ["weapon.aim", "KeyZ", "Z"],
  ]) {
    await click(state, `Rebind:${action}`);
    state = await until((s) => s.capturing === action, `${action} waits for a key`);
    await page.keyboard.press(key);
    state = await until((s) => s.capturing === null && s.keys[action] === label, `${action} is rebound to ${label}`);
  }
  await settle();
  await shoot("controls-rebound");
  check(
    /move\.jump=KeyJ/.test((await page.evaluate(() => localStorage.getItem("shooter.keys"))) ?? ""),
    "the rebinding is kept in the page's storage",
  );
  await click(state, "Back");
  state = await until((s) => s.screen === "Settings", "Back to Settings");
  await click(state, "Back");
  state = await until((s) => s.screen === "Main", "Back to the menu");

  const start = async (what) => {
    await click(state, "Practice");
    state = await until((s) => s.screen === "Practice", "Practice opens");
    await click(state, "Map:proving-cell");
    state = await until((s) => s.map === "proving-cell", "the proving cell is chosen");
    await click(state, "Start");
    state = await until((s) => s.screen === "Match" && s.inProcess && s.size, what);
    await page.waitForTimeout(1_500);
    // The click that captures the pointer (as a person clicks into the game).
    const [width, height] = [page.viewportSize().width, page.viewportSize().height];
    await page.mouse.click(width / 2, height / 2);
    state = await until((s) => s.captured, "a click locks the pointer");
    check(
      await page.evaluate(() => document.pointerLockElement?.tagName === "CANVAS"),
      "the canvas holds the pointer lock",
    );
  };
  await start("a practice match plays on the warden");
  state = await holding("KeyJ", (s) => s.sent.jump, "J (rebound) jumps in the match");
  // Keep Space down until a fresh input confirms Z is tracking. On a slow
  // renderer even 300 ms can still leave the previous J press in sent.
  await page.keyboard.down("Space");
  await page.keyboard.down("KeyZ");
  state = await until(
    (s) => s.aim && s.zoom > 0.95 && (s.buttons & 4) !== 0 && s.sent.tracking,
    "Z (rebound precision aim) zooms and the warden's turret tracks",
  );
  check(!state.sent.jump, "Space (no longer jump) does not", state);
  await page.keyboard.up("Space");
  await page.waitForTimeout(500);
  await shoot("match-rebound-aim");
  await page.keyboard.up("KeyZ");
  state = await until(hip, "letting go of Z ends the zoom, and the turret still tracks");
  await page.mouse.down({ button: "middle" });
  state = await until((s) => s.sent.triggers >= 2, "the middle button fires the all-guns group");
  await page.mouse.up({ button: "middle" });

  // A window resize: the drawn size follows and the pointer stays locked.
  const before = state.size;
  await page.setViewportSize({ width: 960, height: 600 });
  state = await until(
    (s) => s.size && (s.size[0] !== before[0] || s.size[1] !== before[1]),
    "the drawn size follows a resize",
  );
  check(state.captured, "the pointer stays locked through the resize", state);
  await holding("KeyZ", (s) => s.aim && s.sent.tracking, "precision aim still tracks after the resize");
  await page.waitForTimeout(300);
  await shoot("match-resized");

  // Escape frees the pointer; Leave, and a second match plays the rebound keys again.
  await page.keyboard.press("Escape");
  state = await until((s) => !s.captured && s.targets.some((t) => t.name === "Leave"), "Escape frees the pointer");
  check(!(await page.evaluate(() => document.pointerLockElement)), "no pointer lock once freed");
  await click(state, "Leave");
  state = await until((s) => s.screen === "Main", "Leave returns to the menu");
  await start("a second practice match starts");
  await holding("KeyJ", (s) => s.sent.jump, "J still jumps in the next match");
  await holding("KeyZ", (s) => s.aim && s.sent.tracking, "Z still tracks in the next match");
  await page.keyboard.press("Escape");
  state = await until((s) => s.targets.some((t) => t.name === "Leave"), "the match offers Leave");
  await click(state, "Leave");
  await until((s) => s.screen === "Main", "Leave returns to the menu");
  await page.context().close();

  // An emulated phone in landscape: the touch controls' AIM and ALL buttons.
  page = await open({ viewport: { width: 844, height: 390 }, hasTouch: true, isMobile: true, deviceScaleFactor: 2 });
  await page.goto(`http://127.0.0.1:${port}/?loadout=warden&touch=1${renderer}`, { waitUntil: "load" });
  state = await until((s) => s.screen === "Main", "the phone opens on the main menu");
  const tap = (name) => click(state, name, true);
  await tap("Practice");
  state = await until((s) => s.screen === "Practice", "a tap opens Practice");
  await tap("Map:proving-cell");
  state = await until((s) => s.map === "proving-cell", "the proving cell is chosen");
  await tap("Start");
  state = await until((s) => s.screen === "Match" && s.inProcess, "a tap starts the match");
  await page.waitForTimeout(1_500);
  await page.locator("#touch-play").tap();
  state = await until((s) => s.captured, "Tap to play starts the touch controls");
  const centre = async (selector) => {
    const box = await page.locator(selector).boundingBox();
    check(box, `${selector} is shown`);
    return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  };
  const aim = await centre("#touch .aim");
  await page.touchscreen.tap(aim.x, aim.y);
  state = await until((s) => s.aim && s.zoom > 0.95 && (s.buttons & 4) !== 0 && s.sent.tracking, "AIM toggles precision aim on: the turret tracks");
  await page.waitForTimeout(300);
  await shoot("touch-aim");
  await page.touchscreen.tap(aim.x, aim.y);
  state = await until(hip, "AIM again toggles it off, and the turret still tracks");
  // ALL held: a finger down on it (CDP touch events), then lifted.
  const all = await centre("#touch .all-guns");
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: all.x, y: all.y }] });
  state = await until((s) => (s.buttons & 2) !== 0 && s.sent.triggers >= 2, "ALL held fires the all-guns group");
  await shoot("touch-all");
  await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  state = await until((s) => (s.buttons & 2) === 0 && s.sent.triggers === 0, "letting go of ALL stops it");
  await page.context().close();
}

/**
 * Private Match against a real host (shooter#157): a 2-fighter room on the proving cell created
 * from the menu, a second page joining it from the invitation link (`?room=<code>`), a third
 * refused because people hold both slots, a fourth refused for an unknown code; both leave.
 */
async function privateMatches() {
  const host = publicHost ? publicHost.replace(/\/$/, "") : privateHost;
  check(host, "SHOOTER_MENU_PRIVATE_HOST or SHOOTER_MENU_PUBLIC names the host");
  const base = publicHost ? pages : `http://127.0.0.1:${port}/`;
  const renderer = process.env.SHOOTER_MENU_RENDERER ? `&renderer=${process.env.SHOOTER_MENU_RENDERER}` : "";
  // A local host's development certificate for WebTransport, by its hash (SHOOTER_MENU_CERTHASH).
  const hash = process.env.SHOOTER_MENU_CERTHASH ? `&certHash=${process.env.SHOOTER_MENU_CERTHASH}` : "";
  const opened = async (query) => {
    page = await open({ viewport: { width: 1280, height: 720 } });
    await page.addInitScript(() => localStorage.setItem("shooter.name", "Tester"));
    await page.goto(`${base}?publicHost=${encodeURIComponent(host)}${renderer}${hash}${query}`, { waitUntil: "load" });
    return page;
  };
  const creator = await opened("");
  let state = await until((s) => s.screen === "Main", "the creator's page opens on the main menu");
  await click(state, "PrivateMatch");
  state = await until((s) => s.screen === "Private", "Private Match opens");
  await click(state, "Map:proving-cell");
  state = await until((s) => s.map === "proving-cell" && s.fighters === 6, "the proving cell is chosen, 6 fighters");
  for (let fighters = 5; fighters >= 2; fighters -= 1) {
    await click(state, "Fewer");
    state = await until((s) => s.fighters === fighters, `${fighters} fighters`);
  }
  await page.waitForTimeout(1_000);
  await settle();
  await shoot("private-page");
  await click(state, "CreatePrivate");
  state = await until(
    (s) => s.screen === "Match" && !s.inProcess && s.map === "proving-cell" && s.fighters === 1 && s.people === 1,
    "Create makes a room on the proving cell and joins it, no bot in its other slot",
  );
  const code = /Private match ([0-9A-Z]{4}-[0-9A-Z]{4})/.exec(state.label ?? "")?.[1];
  check(code, "its label names the room code", state);
  check(state.label.includes(`?room=${code}`), "and the invitation link", state);
  console.log(`   room ${code}: ${state.label}`);
  await page.waitForTimeout(2_000);
  await shoot("private-created");

  // A friend opens the invitation link: straight into the room.
  const friend = await opened(`&room=${code}`);
  state = await until(
    (s) => s.screen === "Match" && !s.inProcess && s.map === "proving-cell" && s.people === 2,
    "the invitation link joins the same room (2 people)",
  );
  await page.waitForTimeout(2_000);
  await shoot("private-joined");

  // Both slots are people's: a third is told it is full; an unknown code is refused.
  await opened(`&room=${code}`);
  state = await until((s) => s.screen === "Private" && s.private === "failed", "a third page cannot join");
  check(/is full \(2 of 2 slots held by people\)/.test(state.notice ?? ""), "it says the room is full", state);
  await settle();
  await shoot("private-full");
  await page.context().close();
  const unknown = code === "2222-2222" ? "3333-3333" : "2222-2222";
  await opened(`&room=${unknown}`);
  state = await until((s) => s.screen === "Private" && s.private === "failed", "an unknown code cannot join");
  check(/no private match has the code/.test(state.notice ?? ""), "it says no room has the code", state);
  await page.context().close();

  for (const [which, opened] of [["the friend", friend], ["the creator", creator]]) {
    page = opened;
    await page.keyboard.press("Escape");
    state = await until((s) => s.targets?.some((t) => t.name === "Leave"), `${which}'s match offers Leave`);
    await click(state, "Leave");
    await until((s) => s.screen === "Main", `${which} leaves the room`);
    await page.context().close();
  }
}

try {
  // SHOOTER_MENU_ONLY=controls (shooter#74) or private (shooter#157): only those checks.
  if (process.env.SHOOTER_MENU_ONLY === "graphics") {
    await graphicsSettings(false);
    await graphicsSettings(true);
    check(foreign.length === 0, `no request left the page's server (${foreign.join(", ")})`);
  } else if (process.env.SHOOTER_MENU_ONLY === "private") {
    await privateMatches();
    check(foreign.length === 0, `no request left the page's server and the host (${foreign.join(", ")})`);
  } else if (process.env.SHOOTER_MENU_ONLY === "controls") {
    await controlsInMatch();
    check(foreign.length === 0, `no request left the page's server (${foreign.join(", ")})`);
  } else {
  const query = new URLSearchParams();
  if (process.env.SHOOTER_MENU_RENDERER) query.set("renderer", process.env.SHOOTER_MENU_RENDERER);
  if (!publicHost) query.set("publicHost", `http://127.0.0.1:${port}/no-public-host`);
  const base = publicHost ? pages : `http://127.0.0.1:${port}/`;
  await page.goto(`${base}?${query}`, { waitUntil: "load" });
  const adapter = await page.evaluate(async () => {
    const info = (await navigator.gpu?.requestAdapter())?.info;
    return info ? `${info.vendor} ${info.architecture} ${info.description}`.trim() : "no WebGPU";
  });
  console.log(`adapter: ${adapter}`);

  // 1. The main menu, nothing playing, the page's own overlay hidden.
  let state = await until((s) => s.screen === "Main", "the page opens on the main menu");
  check(
    await page.evaluate(() => document.body.hasAttribute("data-menu")),
    "the page marks the menu (its click-to-play overlay hidden)",
  );
  // The arena and robot kits in, the live view drawn.
  await page.waitForTimeout(2_500);
  await settle();
  await shoot("menu");

  // 2. Practice: each arena chosen, the live view following.
  await click(state, "Practice");
  state = await until((s) => s.screen === "Practice", "Practice opens");
  for (const map of ["proving-cell", "assembly-works", "split", "cargo", "drydock"]) {
    await click(state, `Map:${map}`);
    state = await until((s) => s.map === map, `Practice has ${map} chosen`);
    await page.waitForTimeout(1_000);
    await settle();
    await shoot(`practice-${map}`);
  }
  check(
    JSON.stringify(state.range) === "[8,12]" && state.fighters === 12,
    "the drydock offers 8 to 12 fighters, 12 by default",
    state,
  );

  // 3. The proving cell with three fighters, started: the match plays it.
  await click(state, "Map:proving-cell");
  state = await until((s) => s.map === "proving-cell" && s.fighters === 6, "the proving cell starts at 6");
  for (const fewer of [5, 4, 3]) {
    await click(state, "Fewer");
    state = await until((s) => s.fighters === fewer, `${fewer} fighters`);
  }
  await click(state, "Start");
  state = await until(
    (s) => s.screen === "Match" && s.map === "proving-cell" && s.fighters === 3 && s.inProcess,
    "Start plays the proving cell with three fighters, in the page",
  );
  check(
    !(await page.evaluate(() => document.body.hasAttribute("data-menu"))),
    "the page shows the match (its click-to-play overlay back)",
  );
  await page.waitForTimeout(2_000);
  await shoot("practice-match");

  // 4. Leave (the pointer is free): back on the menu.
  state = await until((s) => s.targets.some((t) => t.name === "Leave"), "the match offers Leave");
  await click(state, "Leave");
  state = await until((s) => s.screen === "Main", "Leave returns to the main menu");

  // 5. Play Online (shooter#156): with SHOOTER_MENU_PUBLIC=1 it joins a match on the deployed
  // public host; otherwise its public host is the page's own server, which lists no matches, so
  // the menu says it could not join and offers Play Offline: a 12-fighter bot match on the
  // assembly works in the page, labelled as not online.
  await click(state, "PlayOnline");
  state = await until((s) => s.screen === "Online" && s.bots === false, "Play Online opens, players only");
  await until((s) => s.editing === "Name", "its name field is typed into at once");
  await click(state, "FindMatch");
  state = await until((s) => /player name/.test(s.notice ?? ""), "no match is looked for without a player name");
  check(state.online === "idle", "nothing is asked of the host yet", state);
  await type(state, "Name", "Tester");
  state = await until((s) => s.name === "Tester" && !s.notice, "the name is typed into the menu's own field");
  await settle();
  await shoot("play-online-page");
  await click(state, "FindMatch");
  if (publicHost) {
    state = await until(
      (s) => s.screen === "Match" && !s.inProcess && s.map !== null && s.fighters > 0,
      "Play Online joins a public match (its map and slots arrive)",
    );
    console.log(`   public: ${state.map}, ${state.fighters} slots, ${state.people} people`);
    check(/public match/i.test(state.label ?? ""), "it says it is a public match", state);
    await page.waitForTimeout(2_000);
    await shoot("play-online-public");
    state = await until((s) => s.targets.some((t) => t.name === "Leave"), "the public match offers Leave");
    await click(state, "Leave");
    state = await until((s) => s.screen === "Main", "Leave ends the public match");
    // And Play Online again joins again.
    await click(state, "PlayOnline");
    state = await until((s) => s.screen === "Online" && s.name === "Tester", "Play Online keeps the name");
    await click(state, "FindMatch");
    state = await until(
      (s) => s.screen === "Match" && !s.inProcess && s.map !== null && s.fighters > 0,
      "Play Online joins a public match again",
    );
    state = await until((s) => s.targets.some((t) => t.name === "Leave"), "the public match offers Leave");
    await click(state, "Leave");
    state = await until((s) => s.screen === "Main", "Leave ends it again");
  } else {
    state = await until((s) => s.online === "failed", "Play Online says it could not join");
    check(/^Could not join a public match/.test(state.notice ?? ""), "it says why", state);
    await settle();
    await shoot("play-online-failed");
    await click(state, "PlayOffline");
    state = await until(
      (s) => s.screen === "Match" && s.map === "assembly-works" && s.fighters === 12 && s.inProcess,
      "Play Offline is an in-page 12-fighter match on the assembly works",
    );
    check(/not online/i.test(state.label ?? ""), "it says it is not online", state);
    check(
      /not online/i.test(await page.evaluate(() => document.getElementById("mode")?.textContent ?? "")),
      "the page's click-to-play line says so too",
    );
    await page.waitForTimeout(2_000);
    await shoot("play-offline");
    await click(state, "Leave");
    state = await until((s) => s.screen === "Main", "Leave returns to the main menu again");
  }

  // 5b. Private Match (shooter#157) with no host that makes rooms (the page's own server, or the
  // deployed host with SHOOTER_MENU_PUBLIC=1 for the code checks): it says why it cannot.
  await click(state, "PrivateMatch");
  state = await until((s) => s.screen === "Private", "Private Match opens");
  if (!publicHost) {
    await click(state, "CreatePrivate");
    state = await until((s) => s.private === "failed", "creating a room without a host that makes them fails");
    check(/^Private match: /.test(state.notice ?? ""), "it says why", state);
  }
  await type(state, "Code", "hello");
  state = await until((s) => s.code === "hello", "a code is typed into the menu's own field");
  await click(state, "JoinPrivate");
  state = await until((s) => /"hello" is not a room code/.test(s.notice ?? ""), "a typo is refused before any request");
  await type(state, "Code", "2222-2222");
  state = await until((s) => s.code === "2222-2222", "a well-formed code is typed");
  await click(state, "JoinPrivate");
  state = await until(
    (s) => s.private === "failed" && /no private match has the code 2222-2222/.test(s.notice ?? ""),
    "an unknown code is refused: no such room",
  );
  await settle();
  await shoot("private-refused");
  await click(state, "Back");
  state = await until((s) => s.screen === "Main", "Back from Private Match is the menu");

  // 6. The Robot Workshop: the builder with no match, and Back.
  await click(state, "Workshop");
  let bench = await until((s) => s.sockets?.length > 0, "the Workshop opens the builder", builder);
  state = await until((s) => s.screen === "Workshop" && s.map === null, "no match plays in the Workshop");
  await settle();
  await shoot("workshop");
  {
    const back = bench.targets.find((item) => item.name === "Back");
    check(back, "the Workshop has Back", bench);
    const ratio = await page.evaluate(() => devicePixelRatio);
    await page.mouse.move(back.at[0] / ratio, back.at[1] / ratio, { steps: 3 });
    await page.mouse.down();
    await page.mouse.up();
  }
  state = await until((s) => s.screen === "Main", "Back from the Workshop is the menu");

  // 6b. The Workshop's active build (shooter#155): the stalker loadout saved as SCOUT and made
  // active with Done, an edit dropped with Back, and after a reload (a restart) the menu and a
  // practice match still play it.
  const clickBench = async (bench, name) => {
    const target = bench.targets.find((item) => item.name === name);
    check(target, `${name} is on the builder`, bench);
    const ratio = await page.evaluate(() => devicePixelRatio);
    await page.mouse.move(target.at[0] / ratio, target.at[1] / ratio, { steps: 3 });
    await page.mouse.down();
    await page.mouse.up();
  };
  await click(state, "Workshop");
  bench = await until((s) => s.sockets?.length > 0 && !s.ready, "the Workshop opens again", builder);
  await clickBench(bench, "Tab(Builds)");
  bench = await until((s) => s.tab === "Builds", "the robots' tab opens", builder);
  await clickBench(bench, "Loadout(3)");
  bench = await until((s) => s.parts > 0 && s.valid && s.build !== bench.build, "the stalker loadout is on the bench", builder);
  const scout = bench.build;
  await page.evaluate(() => document.querySelector("canvas")?.focus());
  await page.keyboard.press("KeyB");
  for (const key of ["KeyS", "KeyC", "KeyO", "KeyU", "KeyT", "Enter"]) await page.keyboard.press(key);
  bench = await until((s) => s.notice === "saved SCOUT", "it is saved as SCOUT", builder);
  await settle();
  await shoot("workshop-saved");
  await page.keyboard.press("Escape");
  bench = await builder();
  await clickBench(bench, "Ready");
  state = await until(
    (s) => s.screen === "Main" && /^Your robot: SCOUT/.test(s.robot ?? ""),
    "Done makes SCOUT the active build and returns to the menu",
  );
  check(
    (await page.evaluate(() => localStorage.getItem("shooter.active")))?.startsWith("53484244"),
    "the active build is kept in the page's storage",
  );
  await click(state, "Workshop");
  bench = await until((s) => s.sockets?.length > 0 && s.build === scout, "the Workshop opens on SCOUT", builder);
  await clickBench(bench, "Tab(Builds)");
  bench = await until((s) => s.tab === "Builds", "the robots' tab opens", builder);
  await clickBench(bench, "Loadout(1)");
  bench = await until((s) => s.build !== scout, "another loadout is on the bench", builder);
  await clickBench(bench, "Back");
  state = await until(
    (s) => s.screen === "Main" && /^Your robot: SCOUT/.test(s.robot ?? ""),
    "Back drops the edit, SCOUT stays active",
  );
  await page.reload({ waitUntil: "load" });
  state = await until(
    (s) => s.screen === "Main" && /^Your robot: SCOUT/.test(s.robot ?? ""),
    "after a reload the menu still plays SCOUT",
  );
  await page.waitForTimeout(2_500);
  await settle();
  await shoot("menu-active-build");
  await click(state, "Practice");
  state = await until((s) => s.screen === "Practice", "Practice opens");
  await click(state, "Map:proving-cell");
  state = await until((s) => s.map === "proving-cell", "the proving cell is chosen");
  await click(state, "Start");
  state = await until(
    (s) => s.screen === "Match" && s.map === "proving-cell" && s.inProcess && s.build === scout,
    "the practice match plays SCOUT, in the page",
  );
  await page.waitForTimeout(2_000);
  await shoot("practice-active-build");
  state = await until((s) => s.targets.some((t) => t.name === "Leave"), "the match offers Leave");
  await click(state, "Leave");
  state = await until((s) => s.screen === "Main", "Leave returns to the main menu");

  // 7. Settings: the developer connection only under Advanced.
  await click(state, "Settings");
  state = await until((s) => s.screen === "Settings", "Settings opens");
  check(!state.targets.some((t) => t.name === "Url"), "no server URL before Advanced", state);
  await click(state, "Faster");
  state = await until((s) => s.sensitivity === 110, "the look sensitivity steps up");
  await click(state, "Advanced");
  state = await until((s) => s.targets.some((t) => t.name === "Url"), "Advanced shows the developer connection");
  await settle();
  await shoot("settings");
  check(
    (await page.evaluate(() => localStorage.getItem("shooter.sensitivity"))) === "110",
    "the sensitivity is kept in the page's storage",
  );

  check(foreign.length === 0, `no request left the page's server (${foreign.join(", ")})`);

  // 8. With SHOOTER_MENU_CONNECT=<match url> and SHOOTER_MENU_CERTHASH=<sha-256> (a host running
  // as scripts/dev.sh starts it): the developer connection joins it, typed into the menu's fields.
  const url = process.env.SHOOTER_MENU_CONNECT;
  if (url) {
    await type(state, "Url", url);
    await type(state, "Certificate", process.env.SHOOTER_MENU_CERTHASH ?? "");
    await click(state, "Connect");
    state = await until(
      (s) => s.screen === "Match" && !s.inProcess && s.map !== null && s.fighters > 0,
      "the developer connection joins the host (its map and slots arrive)",
    );
    console.log(`   hosted: ${state.map}, ${state.fighters} slots`);
    // With SHOOTER_MENU_PEOPLE=<n>: until the match holds n people, the other clients joining
    // the same host (the native menu_views, shooter#63) among them.
    const people = Number(process.env.SHOOTER_MENU_PEOPLE ?? 0);
    if (people > 0) {
      state = await until((s) => (s.people ?? 0) >= people, `${people} people share the hosted match`);
      console.log(`   people: ${state.people}`);
    }
    // With SHOOTER_MENU_PLAY_SHOT=1, into the game as a person clicks into it (shooter#63: the
    // shot shows play, not the "click to play" prompt), then the pointer freed again for Leave.
    // A screenshot of a pointer-locked hosted match can stall headless Chromium (on the assembly
    // works it never finished in 4 runs, 2026-12-08), so this is opt-in.
    if (process.env.SHOOTER_MENU_PLAY_SHOT === "1") {
      // Up to three clicks: a loaded machine sometimes drops the first pointer-lock request.
      for (let attempt = 0; attempt < 3 && !state.captured; attempt += 1) {
        await page.waitForTimeout(1_500);
        await page.mouse.click(640, 360);
        for (let wait = 0; wait < 50 && !state.captured; wait += 1) {
          await page.waitForTimeout(100);
          state = (await read()) ?? state;
        }
      }
      state = await until((s) => s.captured, "a click locks the pointer in the hosted match");
      await page.waitForTimeout(2_000);
      await shoot("hosted-match", 120_000);
      await page.keyboard.press("Escape");
      state = await until((s) => s.targets.some((t) => t.name === "Leave"), "the hosted match offers Leave");
    } else {
      await page.waitForTimeout(2_000);
      await shoot("hosted-match");
    }
    await click(state, "Leave");
    state = await until((s) => s.screen === "Main", "Leave ends the hosted match");
    // Rejoined (shooter#74): the connection again from Settings, the pointer locked by a click,
    // and precision aim and the fire-all group playing on the hosted match.
    await click(state, "Settings");
    state = await until((s) => s.screen === "Settings", "Settings opens again");
    if (!state.targets.some((t) => t.name === "Connect")) {
      await click(state, "Advanced");
      state = await until((s) => s.targets.some((t) => t.name === "Connect"), "Advanced again");
    }
    await click(state, "Connect");
    state = await until(
      (s) => s.screen === "Match" && !s.inProcess && s.map !== null && s.fighters > 0,
      "the connection rejoins the host",
    );
    await page.waitForTimeout(1_500);
    await page.mouse.click(640, 360);
    state = await until((s) => s.captured, "a click locks the pointer in the rejoined match");
    await page.mouse.down({ button: "right" });
    state = await until((s) => s.aim && s.zoom > 0.95, "precision aim zooms in the rejoined match");
    await page.mouse.up({ button: "right" });
    await page.mouse.down({ button: "middle" });
    state = await until((s) => s.sent.triggers >= 1, "the all-guns group fires in the rejoined match");
    await page.mouse.up({ button: "middle" });
    await page.keyboard.press("Escape");
    state = await until((s) => s.targets.some((t) => t.name === "Leave"), "the rejoined match offers Leave");
    await page.waitForTimeout(1_000);
    await shoot("hosted-rejoined");
    await click(state, "Leave");
    state = await until((s) => s.screen === "Main", "Leave ends the rejoined match");
  }
  await controlsInMatch();
  }
  if (pageError) throw pageError;
} catch (error) {
  console.error(String(error.message ?? error));
  console.error(logs.slice(-30).join("\n"));
  await shoot("failed").catch(() => {});
  process.exitCode = 1;
} finally {
  await browser.close();
  server.close();
}
