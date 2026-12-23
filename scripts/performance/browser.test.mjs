import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { runInNewContext } from "node:vm";
import { journeyBrowser, play } from "./journeys.mjs";
import { confirmSwiftShader, graphicsArgs, installCaptureHold, softwareScreenshot, waitForProfile, waitForSoftwareFrames, waitForSoftwarePreset } from "./browser.mjs";

test("the Linux profiler and live runner use the same SwiftShader presentation path", () => {
  const scenario = readFileSync(new URL("../../profiles/web-client.yaml", import.meta.url), "utf8");
  const flags = Array.from(scenario.matchAll(/^    - (--\S+)$/gm), (match) => match[1]);
  const args = graphicsArgs("webgpu", true, "linux");
  assert.ok(args.includes("--use-webgpu-adapter=swiftshader"));
  assert.ok(args.includes("--use-vulkan=swiftshader"));
  assert.ok(args.includes("--disable-vulkan-surface"));
  assert.ok(!args.includes("--disable-gpu-compositing"));
  assert.ok(args.includes("--use-angle=vulkan"));
  assert.deepEqual(flags, args);
});

test("hardware, WebGL software and non-Linux WebGPU keep their own backends", () => {
  for (const renderer of ["webgpu", "webgl2"]) {
    const hardware = graphicsArgs(renderer, false, "linux");
    assert.ok(hardware.includes("--use-angle=vulkan"));
    assert.ok(!hardware.some((arg) => arg.includes("swiftshader")));
  }
  // The feature composites in software and reads every WebGL frame back.
  assert.ok(graphicsArgs("webgpu", false, "linux").includes("--enable-features=Vulkan"));
  assert.ok(!graphicsArgs("webgl2", false, "linux").includes("--enable-features=Vulkan"));
  const webgl = graphicsArgs("webgl2", true, "linux");
  assert.ok(webgl.includes("--use-angle=swiftshader"));
  assert.ok(!webgl.some((arg) => arg.includes("vulkan")));
  const webgpu = graphicsArgs("webgpu", true, "darwin");
  assert.ok(webgpu.includes("--use-webgpu-adapter=swiftshader"));
  assert.ok(!webgpu.some((arg) => arg.includes("vulkan")));
});

test("the software profiler rejects missing or hardware devices before waiting for a submission", async () => {
  for (const adapter of [undefined, { vendor: "nvidia", architecture: "ampere" }]) {
    await assert.rejects(confirmSwiftShader({ evaluate: async () => adapter }), /Expected SwiftShader/);
  }
  const stalled = {
    evaluate: async () => ({ vendor: "google", architecture: "swiftshader" }),
    waitForFunction: async () => { throw new Error("queue stalled"); },
  };
  await assert.rejects(confirmSwiftShader(stalled), /queue stalled/);
});

function profilePage(samples) {
  const calls = [];
  return {
    calls,
    async goto() {},
    async waitForFunction(test, argument, { timeout }) {
      calls.push({ previous: argument?.previous ?? argument, timeout });
      // Exercise the serialized predicate with a window like the page's.
      const window = samples.shift();
      const value = runInNewContext(`(${test})(argument)`, { window, argument });
      if (!value) throw new Error("no progress");
      return { async jsonValue() { return value; }, async dispose() {} };
    },
  };
}

test("hardware battles renew the stall timeout on frame progress and still need the result", async () => {
  const progress = { shooterTrace: { count: 600 } };
  const page = profilePage([{ shooterTrace: { count: 320 } }, progress,
    { shooterProfile: { frames: 600, map: "drydock" } }]);
  const run = (page) => play(page, "http://localhost", { scenario: "battle", renderer: "webgl2" });
  assert.equal((await run(page)).frames, 600);
  assert.deepEqual(page.calls, [0, 320, 600].map(previous => ({ previous, timeout: 30_000 })));
  const stalled = profilePage([progress, progress]);
  await assert.rejects(run(stalled), /600 of 600.*no progress/);
});

test("software profiles wait for the game's result even after the last frame callback", async () => {
  const page = profilePage([{ shooterTrace: { count: 2 } }, { shooterTrace: { count: 120 } },
    { shooterProfile: { frames: 120 } }]);
  assert.equal((await waitForProfile(page, 120, { swiftshader: true })).frames, 120);
  assert.deepEqual(page.calls.map((call) => call.previous), [0, 2, 120]);
  assert.ok(page.calls.every((call) => call.timeout === 240_000));
});

test("a stopped software profile identifies the last frame and propagates game errors", async () => {
  const frame = { shooterTrace: { count: 5 } };
  await assert.rejects(waitForProfile(profilePage([frame, frame]), 120, { swiftshader: true }), /5 of 120.*no progress/);
  const error = profilePage([{ shooterProfile: { error: "lost device" } }]);
  assert.equal((await waitForProfile(error, 120, { swiftshader: true })).error, "lost device");
});

test("frame progress cannot renew the overall profile deadline", async () => {
  for (const [swiftshader, deadline, stall] of [[false, 600_000, 30_000], [true, 5_400_000, 240_000]]) {
    const page = profilePage([{ shooterTrace: { count: 1 } }, { shooterTrace: { count: 2 } }]);
    const times = [0, 0, deadline - 1000, deadline];
    await assert.rejects(waitForProfile(page, 120, { swiftshader, now: () => times.shift() }), /2 of 120.*deadline/);
    assert.deepEqual(page.calls.map((call) => call.timeout), [stall, 1000]);
  }
});

test("software frame waits require fresh draws and allow a multi-frame wait to make progress", async () => {
  const at = (readyFrames) => ({ shooterTrace: { readyFrames } });
  const page = profilePage([at(5), at(8)]);
  page.evaluate = async () => 4;
  await waitForSoftwareFrames(page, 4);
  assert.deepEqual(page.calls.map((call) => call.previous), [4, 5]);
  const stale = profilePage([at(4)]);
  stale.evaluate = page.evaluate;
  await assert.rejects(waitForSoftwareFrames(stale, 1), /no progress/);
});

test("software captures hold callbacks until the next real frame, including cancellation", () => {
  const frames = new Map();
  let next = 0;
  const window = {
    requestAnimationFrame(callback) { frames.set(++next, callback); return next; },
    cancelAnimationFrame(id) { frames.delete(id); },
  };
  function tick(time) {
    for (const [id, draw] of [...frames]) {
      if (frames.delete(id)) draw(time);
    }
  }
  runInNewContext(`(${installCaptureHold})()`, { window });
  const calls = [];
  const draw = (t) => calls.push(t);
  window.requestAnimationFrame(draw);
  tick(1);
  window.requestAnimationFrame(draw);
  window.holdForCapture(true);
  const cancelled = window.requestAnimationFrame(draw);
  tick(2);
  window.cancelAnimationFrame(cancelled);
  tick(3);
  assert.deepEqual(calls, [1]);
  window.holdForCapture(false);
  tick(4);
  tick(5);
  assert.deepEqual(calls, [1, 4]);
});

test("a failed software screenshot releases the game and propagates the capture error", async () => {
  const holds = [];
  const page = {
    evaluate: (fn, value) => runInNewContext(`(${fn})(value)`, {
      window: { holdForCapture: (hold) => holds.push(hold) }, value,
    }),
    screenshot: async () => { throw new Error("capture failed"); },
  };
  await assert.rejects(softwareScreenshot(page, "failed.png"), /capture failed/);
  assert.deepEqual(holds, [true, false]);
});

test("software switches allow slow compilation but require the selected preset to finish", async () => {
  const state = (readyFrames, graphics, graphicsPending) => ({
    shooterTrace: { readyFrames }, shooterMenu: { graphics, graphicsPending },
  });
  const slow = profilePage([state(8, "Standard", false), state(9, "Potato", true),
    state(10, "Potato", true), state(11, "Potato", false)]);
  await waitForSoftwarePreset(slow, "Potato");
  assert.equal(slow.calls.length, 4);
  assert.ok(slow.calls.every(({ timeout }) => timeout === 120_000));
  const pending = state(9, "Standard", true);
  await assert.rejects(waitForSoftwarePreset(profilePage([pending, pending]), "Standard"),
    /Standard.*9.*no progress/);
  const times = [0, 0, 1_199_000, 1_200_000];
  const stuck = profilePage([pending, state(10, "Standard", true)]);
  await assert.rejects(waitForSoftwarePreset(stuck, "Standard", () => times.shift()),
    /Standard.*10.*overall deadline/);
  assert.deepEqual(stuck.calls.map(({ timeout }) => timeout), [120_000, 1000]);
});

test("Linux hardware runs with mouse capture use full Chromium for the entire invocation", () => {
  const select = (names, options = {}, platform = "linux") =>
    journeyBrowser(names, options, platform);
  for (const name of ["match", "input", "switch-match", "hosted", "soak"]) {
    assert.equal(select(["menu", name]), "chromium");
    assert.equal(select([name], { browser: "headless-shell" }), "headless-shell");
    assert.equal(select([name], { swiftshader: true }), "headless-shell");
    assert.equal(select([name], { phone: true }), "headless-shell");
    assert.equal(select([name], {}, "darwin"), "headless-shell");
  }
  assert.equal(select(["menu", "battle"]), "headless-shell");
  assert.equal(select(["startup"], { browser: "chromium" }), "chromium");
});
