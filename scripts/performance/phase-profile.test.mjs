import test from "node:test";
import assert from "node:assert/strict";
import { profileWindow, rankAllocations, rankCpu } from "./phase-profile.mjs";

const node = (fn, selfSize, children = [], lineNumber = 0, url = "http://game/app.js") => ({
  callFrame: { functionName: fn, lineNumber, columnNumber: 1, url }, selfSize, children,
});

test("charge each byte once, combining the same function under different callers", () => {
  const head = node("(root)", 0, [
    node("setup", 10, [node("pack", 90)]),
    node("draw", 0, [node("pack", 20), node("pack", 80, [], 4)]),
  ]);
  const result = rankAllocations({ head }, "http://game", 2);
  assert.equal(result.estimatedBytes, 200);
  assert.equal(result.estimatedBytesPerFrame, 100);
  assert.deepEqual(result.sites.map(s => [s.site, s.estimatedBytes, s.share]), [
    ["pack /app.js:1:2", 110, 0.55], ["pack /app.js:5:2", 80, 0.4], ["setup /app.js:1:2", 10, 0.05],
  ]);
  assert.equal(result.sites[0].largestCaller, "setup /app.js:1:2");
});

test("keep different owners of builtins separate and expose unattributed work", () => {
  const head = node("(root)", 0, [
    node("first", 0, [node("slice", 30, [], -1, "")]),
    node("second", 0, [node("slice", 20, [], -1, "")]),
    node("(GC)", 10, [], -1, ""),
  ], -1, "");
  const result = rankAllocations({ head }, "http://game", 1);
  assert.deepEqual(result.sites.map(s => s.site), ["slice ← first /app.js:1:2", "slice ← second /app.js:1:2", "(GC)"]);
  assert.throws(() => rankAllocations({ head }, "http://game", 0), /frames/);
  assert.throws(() => rankAllocations({ head: node("empty", 0) }, "http://game", 2), /samples/);
});

test("sample one named phase, including garbage collected objects, and refuse a missing phase", async () => {
  const calls = [];
  const profile = { head: node("tick", 20) };
  const session = { async send(method, params) { calls.push([method, params]); return { profile }; } };
  const window = profileWindow(session, "switch-Standard");
  await window.enter("startup");
  await window.enter("switch-Standard");
  await window.enter("back");
  await window.enter("join");
  assert.equal(await window.finish(), profile);
  assert.deepEqual(calls.map(([method]) => method), ["HeapProfiler.startSampling", "HeapProfiler.stopSampling"]);
  assert.equal(calls[0][1].includeObjectsCollectedByMinorGC, true);
  assert.equal(calls[0][1].includeObjectsCollectedByMajorGC, true);
  await assert.rejects(profileWindow(session, "missing").finish(), /missing/);
});

test("a scripted phase that lasts until the end stops exactly once", async () => {
  const calls = [];
  const session = { async send(method) { calls.push(method); return { profile: {} }; } };
  const window = profileWindow(session, "scripted");
  await window.enter("startup");
  await window.enter("scripted");
  await window.finish();
  assert.deepEqual(calls, ["HeapProfiler.startSampling", "HeapProfiler.stopSampling"]);
});

test("scripted sampling can start while animation frames are held", async () => {
  const { play, warmupFrames } = await import("./journeys.mjs");
  const calls = [];
  const page = {
    async goto() {},
    async waitForFunction(test, arg, options) {
      if (arg === warmupFrames) {
        // RAF polling would deadlock against the held animation frame.
        assert.ok(options.polling > 0);
        calls.push("held");
      }
      return { dispose() {}, jsonValue() { return { frames: 600, map: "drydock" }; } };
    },
    async evaluate() { calls.push("resume"); },
  };
  await play(page, "http://game", { scenario: "battle" }, null, null, {
    async enter(phase) { calls.push(phase); },
  });
  assert.deepEqual(calls, ["held", "scripted", "resume"]);
});

test("CPU self samples exclude idle time and recursive calls count once per stack", async () => {
  const calls = [];
  const session = { async send(method) { calls.push(method); return { profile: {} }; } };
  const window = profileWindow(session, "scripted", "cpu");
  await window.enter("scripted");
  await window.finish();
  assert.deepEqual(calls, ["Profiler.enable", "Profiler.start", "Profiler.stop"]);
  const frame = (id, name, children) => ({ id, callFrame: node(name, 0).callFrame, children });
  const result = rankCpu({ nodes: [
    frame(1, "(root)", [2, 5]), frame(2, "visit", [3]), frame(3, "visit", [4]),
    frame(4, "paint"), frame(5, "(idle)"),
  ], samples: [5, 4, 4, 3, 5] }, "http://game");
  assert.equal(result.activeSamples, 3);
  assert.deepEqual(result.sites.map(s => [s.site, s.selfSamples, s.stackSamples]), [
    ["paint /app.js:1:2", 2, 2], ["visit /app.js:1:2", 1, 3],
  ]);
});

test("identify the injected observer even when the browser omits script URLs", () => {
  const callback = node("window.shooterTraceFrame", 8, [], 17, "");
  const hook = node("hook", 16, [], 23, "");
  callback.callFrame.scriptId = hook.callFrame.scriptId = "7";
  const head = node("game", 4, [hook, callback]);
  const result = rankAllocations({ head }, "http://game", 1);
  assert.equal(result.sites[0].site, "hook shooter-harness/observe.js:24:2");
  assert.equal(result.sites[2].site, "game /app.js:1:2");
});
