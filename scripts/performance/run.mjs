// Run after scripts/build-web.sh --pages. Usage and budget semantics in docs/performance.md.
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { mkdir, readFile, readdir, writeFile } from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { parseArgs } from "node:util";
import { chromium } from "playwright";
import { profileWindow, rankAllocations, rankCpu } from "./phase-profile.mjs";
import { confirmSwiftShader, graphicsArgs, installCaptureHold, waitForFirstQueue } from "./browser.mjs";
import { installBoundary, stagingLabel, verifyStaging } from "./boundary.mjs";
import { endurance } from "./endurance.mjs";
import { android } from "./android.mjs";
import { journeyBrowser, journeys, play, warmupFrames } from "./journeys.mjs";
import { budgets, analyze, compare, measuresFirstQueue, unexpectedMotion } from "./metrics.mjs";
import { connect } from "./latency.mjs";
import { observe } from "./observe.mjs";
import { serve } from "./serve.mjs";

const { values, positionals } = parseArgs({ allowPositionals: true, options: {
  renderer: { type: "string", default: "webgpu" }, graphics: { type: "string", default: "standard" },
  "render-worker": { type: "boolean" }, "gpu-timing": { type: "boolean" }, "no-workers": { type: "boolean" },
  browser: { type: "string" },
  android: { type: "boolean" }, phone: { type: "boolean" }, details: { type: "boolean" }, swiftshader: { type: "boolean" },
  cpu: { type: "string", default: "1" }, repeats: { type: "string", default: "1" },
  delay: { type: "string", default: "0" }, seconds: { type: "string", default: "900" },
  "verify-staging": { type: "boolean" }, allocations: { type: "string" }, "cpu-phase": { type: "string" },
  boundary: { type: "boolean" }, "cpu-profile": { type: "boolean" }, "verify-textures": { type: "boolean" },
  baseline: { type: "string" }, out: { type: "string", default: "target/performance" },
} });
const { renderer, graphics, out, baseline } = values;
const phase = values.allocations ?? values["cpu-phase"];
if (phase !== undefined && (!phase || values["cpu-profile"] || (values.allocations && values["cpu-phase"]))) {
  throw new Error("Choose one of --allocations PHASE, --cpu-phase PHASE or --cpu-profile");
}
const renderWorker = !!values["render-worker"];
if (renderWorker && (renderer !== "webgl2" || values["no-workers"] || values["gpu-timing"])) {
  throw new Error("--render-worker requires WebGL 2 with workers enabled and --gpu-timing disabled");
}
const repeats = Number(values.repeats);
const cpu = Number(values.cpu);
const delay = Number(values.delay);
const seconds = Number(values.seconds);
const physical = !!values.android;
const scenarios = positionals.length ? positionals : ["menu", "match"];
const binary = journeyBrowser(scenarios, values);
if (physical && values.browser) throw new Error("--android uses the phone's installed Chrome");
if (!["headless-shell", "chromium"].includes(binary)) throw new Error("Expected --browser headless-shell or chromium");
if (values["verify-staging"] && renderer !== "webgpu") throw new Error("--verify-staging requires WebGPU");
if (physical && (values.phone || values.swiftshader || cpu !== 1 || scenarios.includes("hosted") || scenarios.includes("input"))) {
  throw new Error("--android uses the phone's own GPU, touch, CPU and offline journeys");
}
if (!["webgpu", "webgl2"].includes(renderer) || !Object.hasOwn(budgets, graphics) ||
    !Number.isInteger(repeats) || repeats < 1 || repeats > 15 || !(cpu >= 1 && cpu <= 20) ||
    !(delay >= 0 && delay <= 500) || (delay && !scenarios.includes("hosted")) ||
    !Number.isInteger(seconds) || seconds < 1 || seconds > 3600 ||
    (values["no-workers"] && values["verify-textures"]) || (values.phone && scenarios.includes("input")) ||
    scenarios.some((name) => !Object.hasOwn(journeys, name))) {
  throw new Error(`Expected webgpu/webgl2, standard/balanced/potato, 1–15 repeats, CPU 1–20 and scenarios ${Object.keys(journeys)}`);
}
if (baseline && path.resolve(baseline) === path.resolve(out)) throw new Error("Use a separate baseline directory");
const root = path.resolve("web/dist");
await readFile(path.join(root, "shooter_client_bg.wasm"));
const hash = createHash("sha256");
for (const entry of (await readdir(root, { recursive: true, withFileTypes: true }))
  .filter((e) => e.isFile()).map((e) => path.join(e.parentPath, e.name)).sort()) {
  hash.update(path.relative(root, entry)).update("\0").update(createHash("sha256").update(await readFile(entry)).digest());
}
const artifact = hash.digest("hex");
const git = (...args) => execFileSync("git", args, { encoding: "utf8" }).trim();
const source = { revision: git("rev-parse", "HEAD"), dirty: !!git("status", "--porcelain") };
const phone = physical || !!values.phone;
const swiftshader = !!values.swiftshader;
// Full headless Chromium on Linux can lose the first adapter when it
// initializes the display surface. Keep WebGPU/ANGLE on the requested adapter.
// WebGL on hardware composites on the GPU, as in a player's browser.
const args = graphicsArgs(renderer, swiftshader);
if (binary === "chromium" && process.platform === "linux" && renderer === (swiftshader ? "webgl2" : "webgpu")) {
  args.push("--disable-gpu-compositing");
}
const softwareCompositing = args.includes("--disable-gpu-compositing");
const boundary = !!values.boundary || !!values["verify-staging"];
const countImports = !!values.details || boundary;
const viewport = physical ? null : phone ? { width: 844, height: 390 } : { width: 1280, height: 720 };
await mkdir(out, { recursive: true });
const server = await serve(root);
let browser, device;
try {
  if (physical) device = await android(server.address().port, chromium);
  browser = device?.browser ?? await chromium.launch({
    channel: binary === "chromium" ? "chromium" : undefined,
    args: ["--enable-precise-memory-info", ...args],
  });
} catch (error) {
  server.close();
  throw error;
}
const origin = device?.origin ?? `http://127.0.0.1:${server.address().port}`;

async function sample(options, repeat) {
  const page = device ? await device.newPage() : await browser.newPage({ viewport, hasTouch: phone, isMobile: phone, deviceScaleFactor: phone ? 2 : 1 });
  const errors = [];
  const frames = [];
  const timings = new Map();
  const longTasks = [];
  const logs = [];
  let connection, profiler;
  try {
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (log) => { if (logs.length < 50) logs.push(log.text()); });
    if (options.scenario === "hosted") {
      const host = process.env.SHOOTER_MENU_CONNECT;
      if (!host || !process.env.SHOOTER_MENU_CERTHASH) {
        throw new Error("hosted needs a loopback SHOOTER_MENU_CONNECT and SHOOTER_MENU_CERTHASH");
      }
      connection = await connect(host, delay);
    }
    const kind = options.cpuPhase ? "cpu" : "allocations";
    const sampling = phase && profileWindow(await page.context().newCDPSession(page), phase, kind);
    if (sampling && options.frames) await page.addInitScript(installCaptureHold);
    if (options.cpuProfile) {
      profiler = await page.context().newCDPSession(page);
      await profiler.send("Profiler.enable");
      await profiler.send("Profiler.start");
    }
    if (cpu > 1) {
      const session = await page.context().newCDPSession(page);
      await session.send("Emulation.setCPUThrottlingRate", { rate: cpu });
    }
    if (options.boundary) await page.addInitScript(installBoundary, origin);
    const firstQueue = measuresFirstQueue(options);
    const observation = { ...options, origin, firstQueue, graphics: options.initialGraphics ?? graphics };
    if (sampling && options.frames) observation.holdAfter = warmupFrames;
    await page.addInitScript(observe, observation);
    const drain = async (final) => {
      const chunk = await page.evaluate((final) => {
        // Keep the frame list and the import totals read later in sync even
        // on a live page with no worker or queue completion to wait for.
        if (final) window.shooterTrace.stop();
        return window.shooterTrace.drain(final);
      }, final);
      frames.push(...chunk.frames);
      // Pass timestamps and queue completions can arrive in different chunks.
      for (const timing of chunk.timings) {
        timings.set(timing.startMs, { ...timings.get(timing.startMs), ...timing });
      }
      longTasks.push(...chunk.longTasks);
      return chunk.elapsedMs;
    };
    // Keep the partial trace on page errors, even when the game stops producing frames.
    const failure = new Promise((_, reject) => page.once("pageerror", reject));
    if (sampling) await sampling.enter("startup");
    const result = await Promise.race([failure, play(page, origin, options, drain, connection?.url, sampling)]);
    const profile = sampling && await sampling.finish();
    // Freeze the sample before waiting. A slow GPU must not add menu frames
    // to the journey, and its first callback must reach the final drain.
    if (renderWorker || firstQueue || (swiftshader && renderer === "webgpu")) {
      const adapter = await page.evaluate(() => {
        window.shooterTrace.stop();
        return window.shooterTrace.adapter;
      });
      if (renderWorker) await page.waitForFunction(() => window.shooterTrace.idle, null, { timeout: 30000 });
      else if (swiftshader) await Promise.race([failure, confirmSwiftShader(page)]);
      else if (adapter) await Promise.race([failure, waitForFirstQueue(page)]);
    }
    await drain(true);
    if (options.verifyTextures) {
      // Only after sampling, check that the worker also finished its final WASM job.
      const ready = await Promise.race([failure, page.waitForFunction(
        () => window.shooterTrace.practice.practiceReady, null, { polling: 50, timeout: 10000 },
      )]);
      await ready.dispose();
    }
    const info = await page.evaluate(() => {
      const canvas = document.querySelector("canvas[data-renderer=webgl2]");
      const workerAdapter = canvas?.dataset.workerAdapter;
      const gl = workerAdapter ? null : canvas?.getContext("webgl2");
      const ext = gl?.getExtension("WEBGL_debug_renderer_info");
      const gpu = window.shooterTrace.adapter;
      const resources = performance.getEntriesByType("resource").map((entry) => ({
        path: new URL(entry.name).pathname, duration: entry.duration, transferSize: entry.transferSize,
      }));
      return { screen: { width: innerWidth, height: innerHeight, dpr: devicePixelRatio,
        threads: navigator.hardwareConcurrency }, practice: window.shooterTrace.practice,
        workers: window.shooterTrace.workers, importsByName: window.shooterTrace.importsByName,
        renderer: gl || workerAdapter ? "webgl2" : "webgpu", resources, workerAdapter,
        adapter: workerAdapter || (gl ? (ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER)) :
          [gpu?.vendor, gpu?.architecture, gpu?.description].join(" ").trim()) };
    });
    if (renderWorker && !info.workerAdapter) throw new Error("Requested render worker unavailable");
    if (info.renderer !== renderer || errors.length || logs.some((s) => /box placeholders|drawn as boxes|panicked/.test(s))) {
      throw new Error(`Expected ${renderer}, got ${info.renderer}: ${errors.join(", ")}`);
    }
    if (result) {
      if (frames.length !== result.frames || frames.some((row) => row.ticks !== 1)) throw new Error("Invalid scripted cadence");
      for (const row of frames.slice(warmupFrames)) row.phase = "scripted";
    }
    if (!frames.some((row) => row.assetsReady) || (!options.noWorkers &&
        (info.workers.length !== 2 || info.workers.some((w) => !w.rgbaBytes)))) {
      throw new Error("Missing kits or texture worker results " + JSON.stringify(info.workers));
    }
    const verifiedTextures = options.verifyTextures ? await page.evaluate(() => window.shooterTrace.verify()) : null;
    if (options.verifyTextures && !verifiedTextures) throw new Error("No textures verified");
    for (const row of frames) Object.assign(row, timings.get(row.startMs));
    if (countImports && Object.values(info.importsByName).reduce((sum, n) => sum + n, 0) !==
        frames.reduce((sum, frame) => sum + frame.wasmImports, 0)) throw new Error("Inconsistent WASM import totals");
    const summary = analyze(frames, options, info.workers);
    if (profile) {
      const extension = options.cpuPhase ? "cpuprofile" : "heapprofile";
      const file = `${options.scenario}-${renderer}-${graphics}-${phase}-${repeat}.${extension}`;
      const count = frames.filter(row => row.phase === phase).length;
      if (!count) throw new Error(`No frames recorded for ${phase}`);
      const ranking = options.cpuPhase ? rankCpu(profile, origin) : rankAllocations(profile, origin, count);
      await writeFile(path.join(out, file), JSON.stringify(profile));
      summary[kind] = { phase, file, frames: count, ...ranking };
      const measure = options.cpuPhase ? `${ranking.activeSamples} non-idle CPU samples` :
        `estimated ${Math.round(ranking.estimatedBytesPerFrame)} JS heap B/frame`;
      console.log(`${phase} page, ${count} frames, ${measure}`);
      console.table(ranking.sites.slice(0, 10));
    }
    if (options.verifyStaging) verifyStaging(summary.all.mappedCopies);
    if (options.seconds) summary.endurance = endurance(frames, options.seconds);
    return { screen: info.screen, verifiedTextures, practice: info.practice, workers: info.workers,
      adapter: info.adapter, importsByName: info.importsByName, summary, frames, longTasks,
      resources: info.resources, result, logs };
  } catch (error) {
    const partial = await page.evaluate(() => ({
      ...window.shooterTrace?.drain(true), importsByName: window.shooterTrace?.importsByName,
    })).catch(() => null);
    if (partial) {
      partial.frames = frames.concat(partial.frames ?? []);
      partial.longTasks = longTasks.concat(partial.longTasks ?? []);
    }
    if (partial) await writeFile(path.join(out, `${options.scenario}-failed.json`),
      JSON.stringify({ artifact, source, workload: options, partial }));
    console.error(errors, logs.slice(-10), await page.evaluate(() => {
      const s = window.shooterMenu;
      return [s?.screen, s?.map, s?.fighters, s?.captured, window.shooterTrace?.count];
    }).catch(() => null));
    throw error;
  } finally {
    connection?.close();
    if (profiler) {
      const result = await profiler.send("Profiler.stop").catch(() => null);
      if (result) await writeFile(path.join(out, `${options.scenario}-${repeat}.cpuprofile`), JSON.stringify(result.profile));
    }
    if (device) {
      await page.evaluate((origin) => {
        if (location.origin === origin) localStorage.removeItem("shooter.graphics");
      }, origin).catch(() => {});
    }
    await page.close();
  }
}

try {
  for (const scenario of scenarios) {
    const workload = { scenario, ...journeys[scenario],
      ...(scenario === "soak" && { seconds }), ...(scenario === "hosted" && { delay }),
      ...(scenario === "switch-match" && { initialGraphics: graphics === "potato" ? "standard" : "potato" }),
      graphics, renderer, phone, ...(physical && { physical }), viewport, cpu, swiftshader, countImports,
      ...(countImports && journeys[scenario].frames && { geometry: renderer === "webgpu" ? "lit" : "webgl" }),
      ...(renderWorker && { renderWorker }), ...(boundary && { boundary }), ...(values["verify-staging"] && { verifyStaging: true }),
      ...(values.allocations && { allocations: values.allocations }),
      ...(values["cpu-phase"] && { cpuPhase: values["cpu-phase"] }),
      cpuProfile: !!values["cpu-profile"], verifyTextures: !!values["verify-textures"],
      gpuTiming: !!values["gpu-timing"], noWorkers: !!values["no-workers"] };
    const report = { version: 1, artifact, source, workload, runs: [] };
    for (let i = 0; i < repeats; i++) {
      const run = await sample(workload, i + 1);
      const environment = { browser: browser.version(),
        ...(device ? { ...device.environment, ...run.screen } : { binary, softwareCompositing, args,
          os: os.platform(), release: os.release(),
          arch: os.arch(), cpu: os.cpus()[0]?.model, threads: os.cpus().length }),
        adapter: run.adapter, node: process.version,
        controlledId: process.env.SHOOTER_PERF_MACHINE ?? null };
      if (report.environment && JSON.stringify(report.environment) !== JSON.stringify(environment)) {
        throw new Error("Environment changed between samples");
      }
      report.environment = environment;
      report.runs.push(run);
      if (unexpectedMotion(run, workload)) {
        console.warn("Unexpected locked mouse motion. Excluding this report from comparisons.", { binary });
      }
      const { firstFrameMs, assetsReadyMs, firstQueueCompletionMs } = run.summary;
      const queue = firstQueueCompletionMs == null ? "" : `, first queue completion in ${firstQueueCompletionMs.toFixed(1)} ms`;
      console.log(`${scenario} first frame in ${firstFrameMs.toFixed(1)} ms, kits ready in ${assetsReadyMs.toFixed(1)} ms${queue}`);
      for (const [phase, s] of Object.entries(run.summary.phases)) {
        const applied = [["applied", s.inputToPresetMs], ["match", s.inputToMatchMs], ["shot", s.inputToShotMs]]
          .map(([label, sample]) => sample ? `, ${label} in ${sample.max.toFixed(1)} ms` : "").join("");
        console.log(`${scenario} ${phase}: ${s.frames} frames, ${s.averageFps?.toFixed(1)} fps, p99 ${s.intervalMs?.p99.toFixed(1)} ms, max ${s.intervalMs?.max.toFixed(1)} ms, catch-up ${s.catchUpFrames}, capped ${s.cappedFrames}${applied}`);
        if (s.triangles) {
          console.log(`  ${workload.geometry} triangles/frame mean ${s.triangles.mean.toFixed(0)}, max ${s.triangles.max}`);
        }
        if (s.workerFps) {
          console.log(`  worker ${s.workerFps.toFixed(1)} fps, dispatch to submission p99 ${s.dispatchToSubmitMs.p99.toFixed(1)} ms, reply p99 ${s.workerReplyMs.p99.toFixed(1)} ms`);
        }
        if (s.webgl) {
          const { mainPasses, sunPasses, sunObjects } = s.webgl;
          console.log(`  WebGL passes/frame main ${mainPasses.mean.toFixed(2)}, sun ${sunPasses.mean.toFixed(2)}, sun objects/frame ${sunObjects.mean.toFixed(1)}`);
          const stages = Object.entries(s.webgl).filter(([key]) => key.endsWith("Ms"));
          console.log("  WebGL ms/frame", stages.map(([key, stat]) => `${key.slice(0, -2)} ${stat.mean.toFixed(2)}`).join(", "));
        }
        if (s.bindings) {
          const staging = s.mappedCopies[stagingLabel];
          if (staging) console.log(`  staging: ${staging.ranges} ranges, ${staging.intoWasm} bytes into WASM, ${staging.fromWasm} bytes out`);
          const top = Object.entries(s.bindings).filter(([key]) => key.startsWith("import ")).slice(0, 3);
          console.log(`  ${s.wasmImports.mean.toFixed(1)} imports and ${s.wasmExports.mean.toFixed(1)} exports/frame, JS ${s.jsImportMs.mean.toFixed(2)} ms/frame, WASM ${s.wasmExportMs.mean.toFixed(2)} ms/frame`,
            top.map(([key, value]) => `${key} ${value.selfMs.toFixed(1)} ms total`));
        }
      }
      console.log("Advisory budget misses", run.summary.misses);
    }
    const filename = `${scenario}-${renderer}-${graphics}-${physical ? "android" : phone ? "phone" : "desktop"}.json`;
    if (baseline) {
      const previous = await readFile(path.join(baseline, filename), "utf8").catch((e) => {
        if (e.code !== "ENOENT") throw e;
        return "null";
      });
      report.comparison = compare(JSON.parse(previous), report);
      const { work, ...timing } = report.comparison;
      console.log("Timing", timing);
      if (work) {
        console.log(`Matched ${work.frames} scripted frames and ${work.shots} shots`);
        console.table(work.metrics);
      } else if (workload.frames) console.log("No matching scripted work baseline");
    }
    await writeFile(path.join(out, filename), JSON.stringify(report));
  }
} finally {
  server.close();
  if (device) await device.close();
  else await browser.close();
}
