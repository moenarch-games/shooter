// The runtime-profiler browser journey for profiles/web-client.yaml: serves web/dist on
// loopback, opens the page's profile run (?frames=120: a scripted practice match, one tick per
// animation frame, as the native `--frames`) and waits for the frame times the page sets on
// `window.shooterProfile`. They go to $SHOOTER_WEB_PROFILE_OUT when it is set (the profiler
// keeps the trace, not the journey's output). See docs/foundation-data.md.
import { confirmSwiftShader } from "./performance/browser.mjs";
import { observe } from "./performance/observe.mjs";
import { analyze } from "./performance/metrics.mjs";
import { serve } from "./performance/serve.mjs";
import { readFile, writeFile } from "node:fs/promises";
import path from "node:path";

const FRAMES = 120;
const RESULT_TIMEOUT_MS = 240_000;
const root = path.resolve("web/dist");
export async function run({ page }) {
  await readFile(path.join(root, "shooter_client_bg.wasm")).catch(() => {
    throw new Error("web/dist has no wasm build: run scripts/build-web.sh first");
  });
  const options = { graphics: "standard", renderer: "webgpu", scenario: "profile", swiftshader: true };
  await page.addInitScript(observe, options);
  // SwiftShader intermittently refuses mapped-at-creation buffers. Reject the
  // renderer's immutable uploads even on lucky runs, including material and sky.
  await page.addInitScript(() => {
    const createBuffer = GPUDevice.prototype.createBuffer;
    GPUDevice.prototype.createBuffer = function (descriptor) {
      const label = descriptor.label ?? "";
      const rendererUpload =
        label.startsWith("mesh ") || label === "material" || label === "environment filter constants";
      if (rendererUpload && descriptor.mappedAtCreation) {
        throw new Error(`renderer upload '${label}' must not map its GPU buffer at creation`);
      }
      return createBuffer.call(this, descriptor);
    };
  });
  const server = await serve(root);
  try {
    const { port } = server.address();
    const logs = [];
    page.on("console", (message) => logs.push(message.text()));
    const failure = new Promise((_, reject) => page.once("pageerror", reject));
    let result;
    try {
      await Promise.race([failure, page.goto(`http://127.0.0.1:${port}/?frames=${FRAMES}`, { waitUntil: "load" })]);
      const handle = await Promise.race([failure, page.waitForFunction(() => window.shooterProfile, null, {
        timeout: RESULT_TIMEOUT_MS, polling: 500,
      })]);
      result = await handle.jsonValue();
      if (!result.error) await Promise.race([failure, confirmSwiftShader(page)]);
    } catch (error) {
      result = { error: String(error.message ?? error).split("\n")[0] };
    }
    const adapter = await page.evaluate(() => window.shooterTrace?.adapter ?? null).catch(() => null);
    if (process.env.SHOOTER_WEB_PROFILE_OUT && !result.error) {
      const trace = await page.evaluate(() => window.shooterTrace.drain(true));
      for (const row of trace.frames.slice(60)) row.phase = "scripted";
      const summary = analyze(trace.frames, options);
      const file = path.join(path.dirname(process.env.SHOOTER_WEB_PROFILE_OUT), "trace.json");
      await writeFile(file, JSON.stringify({ ...trace, summary, adapter }));
    }
    if (process.env.SHOOTER_WEB_PROFILE_OUT) {
      await writeFile(
        process.env.SHOOTER_WEB_PROFILE_OUT,
        JSON.stringify({ ...result, adapter, console: logs.slice(-50) }, null, 2) + "\n",
      );
    }
    if (result.error) throw new Error(`the profile run failed: ${result.error}`);
    if (result.frames !== FRAMES) throw new Error(`expected ${FRAMES} frames, got ${result.frames}`);
    return result;
  } finally {
    server.close();
    server.closeAllConnections();
  }
}
