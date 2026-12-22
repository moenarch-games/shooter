import assert from "node:assert/strict";
import test from "node:test";
import { runInNewContext } from "node:vm";
import { observe } from "./observe.mjs";

function browser(gpuTiming, swiftshader = false) {
  const pending = [];
  class GPUQueue {
    submit() {}
    onSubmittedWorkDone() {
      return new Promise((resolve) => pending.push(resolve));
    }
  }
  let now = 0;
  let lose;
  class GPUAdapter {
    info = { vendor: "google", architecture: "swiftshader", isFallbackAdapter: true };
    async requestDevice() { return { lost: new Promise((resolve) => { lose = resolve; }) }; }
  }
  const window = { GPUQueue, GPUAdapter };
  // Playwright injects the serialized observer before the game's first submission.
  runInNewContext(`(${observe})({ gpuTiming, swiftshader })`, { window, gpuTiming, swiftshader, Worker: class {},
    addEventListener() {}, document: { addEventListener() {} }, performance: { now: () => now },
    PerformanceObserver: { supportedEntryTypes: [] },
  });
  const queue = new GPUQueue();
  function draw(startMs, rendered = true) {
    now = startMs + 3;
    queue.submit();
    queue.submit();
    window.shooterTraceFrame(JSON.stringify({ startMs, rendered }));
  }
  return { window, pending, draw, loseDevice(reason) { lose(reason); }, setTime(t) { now = t; } };
}

test("GPU completion samples are bounded, once per frame and can arrive after a drain", async () => {
  const { window, draw, pending, setTime } = browser(true);
  for (let i = 0; i < 10; i++) draw(i * 16);
  assert.equal(pending.length, 4);
  const early = window.shooterTrace.drain(false);
  assert.ok(early.frames.every((f) => f.submits === 2));
  assert.deepEqual([...early.timings], []);
  setTime(200);
  pending.shift()();
  await Promise.resolve();
  draw(208);
  assert.equal(pending.length, 4);
  const late = window.shooterTrace.drain(true);
  assert.equal(late.timings.length, 1);
  assert.equal(late.timings[0].startMs, 0);
  assert.equal(late.timings[0].queueCompletionMs, 197);
});

test("ordinary observations do not request GPU completion callbacks", () => {
  const { pending, draw } = browser(false);
  draw(0);
  assert.equal(pending.length, 0);
});

test("software runs identify the game adapter and check the first completed frame once", async () => {
  const { window, draw, pending } = browser(false, true);
  const adapter = new window.GPUAdapter();
  await adapter.requestDevice();
  const trace = window.shooterTrace;
  assert.equal(trace.adapter.architecture, "swiftshader");
  draw(-16, false);
  assert.equal(pending.length, 0);
  draw(0);
  draw(16);
  assert.equal(pending.length, 1);
  assert.equal(trace.gpuReady, false);
  pending.shift()();
  await Promise.resolve();
  assert.equal(trace.gpuReady, true);
  draw(32);
  assert.equal(pending.length, 0);
});

test("device loss is reported even when the queue accepts game submissions", async () => {
  const { window, draw, loseDevice } = browser(false, true);
  const errors = [];
  window.reportError = (error) => errors.push(error.message);
  await new window.GPUAdapter().requestDevice();
  draw(0);
  loseDevice({ reason: "unknown", message: "swap chain failed" });
  await Promise.resolve();
  assert.deepEqual(errors, ["WebGPU device lost (unknown) swap chain failed"]);
  assert.equal(window.shooterTrace.gpuReady, false);
});

test("software screenshot waits count only successful draws with both kits ready", () => {
  const { window } = browser(false, true);
  const frame = (row) => window.shooterTraceFrame(JSON.stringify({
    ok: true, rendered: true, assetsReady: true, ...row,
  }));
  frame({ ok: false });
  frame({ rendered: false });
  frame({ assetsReady: false });
  assert.equal(window.shooterTrace.readyFrames, 0);
  frame();
  window.shooterTrace.drain(true);
  frame();
  assert.equal(window.shooterTrace.readyFrames, 2);
});
