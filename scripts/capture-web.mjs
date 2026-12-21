// Browser (WebGPU) captures: serves web/dist on loopback, opens the page's profile run
// (?frames=<n>&map=<id>: a scripted practice match, one tick per animation frame, the local
// fighter played by the replays' scripted person 0) in headless Chromium at 1280x720, waits
// for the run to finish and screenshots the page (its last frame stays on the canvas) as a
// PNG. The run is deterministic: the same map and frame count draw the same frame. The
// result names the cover broken by then (shooter#60).
//
// Usage (after scripts/build-web.sh): node scripts/capture-web.mjs OUT MAP:FRAMES[:NAME[:SCENE[:LOADOUT]]] ...
// e.g. node scripts/capture-web.mjs docs/captures/53 proving-cell:120:browser-match
// writes docs/captures/53/browser-match.png. SCENE stages the run (&scene=<name>: `cover`, the
// standard build firing its rifle past the map's arena cover, shooter#102; `swing`, the standard
// build hooking the map's high geometry with its grapple module and reeled up on the rope,
// shooter#104; `resupply`, the standard build spending shells and refilling them at the map's
// ammunition station, shooter#129; `walk` and `hop`, a build walking a circle, or hopping on
// one leg, shooter#58; `turn` and `stand`, the camera flicking round at 360° a second or
// still, shooter#180). LOADOUT plays that named loadout (&loadout=<name>).
//
// WebGPU runs on the machine's GPU (Vulkan). SHOOTER_CAPTURE_SWIFTSHADER=1 uses the profile
// lane's SwiftShader adapter (profiles/web-client.yaml) instead: it renders, but its frames
// do not reach the page's screenshot (the canvas comes out blank), so it only checks the run.
// See docs/foundation-data.md. SHOOTER_CAPTURE_RENDERER=webgl2 forces the render-engine WebGL 2 fallback
// (&renderer=webgl2). SHOOTER_CAPTURE_GRAPHICS=potato starts with the saved low-end setting.
// SHOOTER_CAPTURE_CPU_RATE=3 asks Chromium to slow the CPU by a factor of three.
// FPS measures start-to-start intervals. Work, tick and render are CPU times within a frame.
// WebGL draw is the JS part of render, including the mirror, GPU submission and HUD.
import { createServer } from "node:http";
import { mkdir, readFile } from "node:fs/promises";
import path from "node:path";
import { chromium } from "playwright";

const RESULT_TIMEOUT_MS = 300_000;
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

const [out, ...shots] = process.argv.slice(2);
if (!out || shots.length === 0) {
  console.error("usage: node scripts/capture-web.mjs OUT MAP:FRAMES[:NAME[:SCENE[:LOADOUT]]] ...");
  process.exit(2);
}
await readFile(path.join(root, "shooter_client_bg.wasm")).catch(() => {
  console.error("web/dist has no wasm build: run scripts/build-web.sh first");
  process.exit(2);
});
await mkdir(out, { recursive: true });

const args = ["--enable-unsafe-webgpu", "--disable-gpu-watchdog"];
// The local GPU-timing shim (docs/captures/180/browser-gpu-timing.patch) reads timestamps;
// WebGPU developer features keep them unquantized.
if (process.env.SHOOTER_CAPTURE_GPU_TIMING) args.push("--enable-webgpu-developer-features");
if (process.env.SHOOTER_CAPTURE_SWIFTSHADER) args.push("--use-webgpu-adapter=swiftshader");
else args.push("--enable-features=Vulkan", "--use-angle=vulkan");
const graphics = process.env.SHOOTER_CAPTURE_GRAPHICS ?? "standard";
if (!["standard", "potato"].includes(graphics)) throw new Error("Expected standard or potato");
const rate = Number(process.env.SHOOTER_CAPTURE_CPU_RATE ?? 1);
if (!Number.isFinite(rate) || rate < 1) throw new Error("Expected CPU slowdown >= 1");
const browser = await chromium.launch({ args });
const server = await serve();
let failed = false;
try {
  const { port } = server.address();
  for (const shot of shots) {
    const [map, frames, name = `browser-${map}-${frames}`, scene, loadout] = shot.split(":");
    const staged = (scene ? `&scene=${scene}` : "") + (loadout ? `&loadout=${loadout}` : "");
    const renderer = process.env.SHOOTER_CAPTURE_RENDERER;
    const forced = renderer ? `&renderer=${renderer}` : "";
    const page = await browser.newPage({ viewport: { width: 1280, height: 720 } });
    if (rate > 1) {
      const cdp = await page.context().newCDPSession(page);
      await cdp.send("Emulation.setCPUThrottlingRate", { rate });
    }
    await page.addInitScript((graphics) => {
      if (graphics === "potato") localStorage.setItem("shooter.graphics", graphics);
      if (!window.GPUQueue) return;
      const submit = GPUQueue.prototype.submit;
      GPUQueue.prototype.submit = function (buffers) {
        submit.call(this, buffers);
        performance.mark("shooter-webgpu-submit");
      };
    }, graphics);
    const logs = [];
    page.on("console", (message) => logs.push(message.text()));
    await page.goto(`http://127.0.0.1:${port}/?frames=${frames}&map=${map}${staged}${forced}`, {
      waitUntil: "load",
    });
    const result = await page
      .waitForFunction(() => Reflect.get(window, "shooterProfile"), null, {
        timeout: RESULT_TIMEOUT_MS,
        polling: 250,
      })
      .then((handle) => handle.jsonValue())
      .catch((error) => ({ error: String(error.message ?? error).split("\n")[0] }));
    if (result.error) {
      failed = true;
      console.error(`${shot}: ${result.error}\n${logs.slice(-20).join("\n")}`);
    } else {
      const file = path.join(out, `${name}.png`);
      await page.screenshot({ path: file });
      const adapter = await page.evaluate(async () => {
        if (document.querySelector('canvas[data-renderer="webgl2"]')) return "render-engine WebGL 2";
        const info = (await navigator.gpu?.requestAdapter())?.info;
        return info ? `${info.vendor} ${info.architecture} ${info.description}`.trim() : "?";
      });
      if (renderer === "webgl2" && adapter !== "render-engine WebGL 2") {
        throw new Error("Requested WebGL 2 but the fallback did not start");
      }
      // Each WASM frame calls back into webgl.js or submits to the browser's GPU queue.
      const webgl = adapter === "render-engine WebGL 2";
      const trace = await page.evaluate((webgl) => {
        const frames = performance.getEntriesByName("runtime-profiler:js-to-wasm:frame", "measure");
        const draws = performance.getEntriesByName("shooter-webgl-draw", "measure");
        const calls = webgl ? draws : performance.getEntriesByName("shooter-webgpu-submit", "mark");
        // WebGPU may also submit uploads during startup or between frames.
        let next = 0;
        const inFrame = frames.every((frame) => {
          while (calls[next]?.startTime < frame.startTime) next++;
          const call = calls[next++];
          return call && call.startTime + call.duration <= frame.startTime + frame.duration + 0.001;
        });
        const warm = frames.slice(60);
        const warmFps = warm.length > 1
          ? 1000 * (warm.length - 1) / (warm.at(-1).startTime - warm[0].startTime) : null;
        const durations = draws.map((draw) => draw.duration).sort((a, b) => a - b);
        return { frames: frames.length, draws: draws.length, inFrame, warmFps,
          drawMs: durations[Math.round((durations.length - 1) / 2)],
          graphics: window.shooterMenu?.graphics };
      }, webgl);
      if (trace.frames !== Number(frames) || trace.draws !== (webgl ? trace.frames : 0) ||
          !trace.inFrame || trace.graphics?.toLowerCase() !== graphics) {
        throw new Error(`Unexpected browser frame trace: ${JSON.stringify(trace)}`);
      }
      if (result.frames > 1 && !(result.averageFps > 0 &&
          Math.abs(result.averageFps * result.intervalMs.mean - 1000) < 1)) {
        throw new Error(`Invalid FPS or frame intervals: ${JSON.stringify(result)}`);
      }
      const cadence = `, ${graphics}, CPU slowdown ${rate}x, avg FPS ${result.averageFps}` +
        (trace.warmFps ? `, after 60 frames ${trace.warmFps.toFixed(1)}` : "");
      const phases = `, p50 ms tick ${result.tickMs.p50} render ${result.renderMs.p50}` +
        (webgl ? ` (JS draw ${trace.drawMs.toFixed(2)})` : "");
      const broken = result.broken?.length ? `, broken cover: ${result.broken.join(" ")}` : "";
      const work = result.workMs
        ? `, work ms mean ${result.workMs.mean} p50 ${result.workMs.p50} p95 ${result.workMs.p95}`
        : "";
      const gpu = await page.evaluate(() => Reflect.get(window, "shooterGpu") ?? null);
      const timing = gpu ? `, GPU ${JSON.stringify(gpu)}` : "";
      console.log(`${file}: ${result.frames} frames on ${result.map}${broken} (${adapter})${cadence}${work}${phases}${timing}`);
    }
    await page.close();
  }
} finally {
  await browser.close();
  server.close();
  server.closeAllConnections();
}
process.exit(failed ? 1 : 0);
