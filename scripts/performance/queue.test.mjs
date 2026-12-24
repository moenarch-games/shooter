import assert from "node:assert/strict";
import test from "node:test";
import { runInNewContext } from "node:vm";
import { observe } from "./observe.mjs";

function browser(gpuTiming, swiftshader = false, countImports = false, firstQueue = false, geometry) {
  const pending = [];
  class GPUQueue {
    submit() {}
    onSubmittedWorkDone() {
      return new Promise((resolve, reject) => pending.push(Object.assign(resolve, { reject })));
    }
  }
  let now = 0;
  let lose;
  class GPUAdapter {
    info = { vendor: "google", architecture: "swiftshader", isFallbackAdapter: true };
    async requestDevice() { return { lost: new Promise((resolve) => { lose = resolve; }) }; }
  }
  class GPUDevice {
    createBuffer(descriptor) { return descriptor; }
  }
  class GPUCommandEncoder {
    beginRenderPass() { return new GPURenderPassEncoder(); }
  }
  class GPURenderPassEncoder {
    draw() {}
    drawIndexed() {}
    drawIndexedIndirect() {}
    executeBundles() {}
    drawIndirect(buffer, offset) { this.last = [buffer, offset]; }
  }
  const window = { GPUQueue, GPUAdapter, GPUDevice, GPURenderPassEncoder, GPUCommandEncoder };
  // Playwright injects the serialized observer before the game's first submission.
  runInNewContext(`(${observe})({ gpuTiming, swiftshader, countImports, firstQueue, geometry })`, {
    window, gpuTiming, swiftshader, countImports, firstQueue, geometry, Worker: class {},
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

test("lit triangles count direct instances and exclude other passes even with interleaved encoders", () => {
  const { window, draw } = browser(false, false, false, false, "lit");
  const lit = new window.GPUCommandEncoder().beginRenderPass({ label: "lit" });
  const shadow = new window.GPUCommandEncoder().beginRenderPass({ label: "shadow" });
  lit.draw(9);
  shadow.drawIndexed(900);
  shadow.drawIndirect({}, 0);
  lit.drawIndexed(12, 3, 5, 12, 1);
  lit.draw(15, 0);
  draw(0);
  new window.GPUCommandEncoder().beginRenderPass({ label: "lit" }).draw(12, 2);
  draw(16);
  assert.deepEqual(Array.from(window.shooterTrace.drain(true).frames, row => row.triangles), [15, 8]);
  for (const method of ["drawIndirect", "drawIndexedIndirect", "executeBundles"]) {
    assert.throws(() => lit[method]([], 0), /Cannot count lit triangles/);
  }
});

test("detailed WebGPU traces distinguish missing counters, inactive emitters and indirect draws", () => {
  for (const detailed of [false, true]) {
    const { window, draw } = browser(false, false, detailed);
    const device = new window.GPUDevice();
    const pass = new window.GPURenderPassEncoder();
    draw(0);
    const args = device.createBuffer({ label: "particle counters" });
    pass.drawIndirect(args, 0);
    pass.drawIndirect(args, 32);
    assert.deepEqual(pass.last, [args, 32]);
    draw(16);
    pass.drawIndirect(device.createBuffer({ label: "other geometry" }), 0);
    draw(32);
    const rows = window.shooterTrace.drain(true).frames;
    assert.deepEqual(Array.from(rows, (row) => row.particleDraws ?? null),
      detailed ? [null, 2, 0] : [null, null, null]);
    assert.deepEqual(Array.from(rows, (row) => row.buffers), [0, 1, 1]);
  }
});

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

test("startup keeps one late callback without extending the recorded journey", async () => {
  const { window, draw, pending, setTime } = browser(false, false, false, true);
  const trace = window.shooterTrace;
  draw(100);
  draw(116);
  draw(132);
  trace.stop();
  draw(148);
  assert.equal(pending.length, 1);
  assert.equal(trace.gpuReady, false);
  setTime(1100);
  pending.shift()();
  await Promise.resolve();
  const { frames, timings } = trace.drain(true);
  assert.equal(trace.gpuReady, true);
  assert.equal(frames.length, 3);
  assert.equal(timings.length, 1);
  assert.equal(timings[0].startMs, 100);
  assert.equal(timings[0].queueCompletedAtMs, 1100);
  assert.equal(timings[0].queueCompletionMs, 997);
});

test("a later completion cannot replace a rejected first submission", async () => {
  const { window, draw, pending } = browser(true);
  const errors = [];
  window.reportError = error => errors.push(error.message);
  draw(0);
  draw(16);
  pending[1]();
  await Promise.resolve();
  assert.equal(window.shooterTrace.gpuReady, false);
  pending[0].reject(new Error("lost"));
  await Promise.resolve();
  assert.deepEqual(errors, ["First WebGPU queue completion failed"]);
  assert.equal(window.shooterTrace.gpuReady, false);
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

function webgl(enabled = true, supported = true) {
  const { window } = browser(enabled);
  const trace = window.shooterTrace;
  const pending = new Set();
  const ext = { TIME_ELAPSED_EXT: 1, GPU_DISJOINT_EXT: 2 };
  let disjoint = false;
  let active;
  const gl = {
    QUERY_RESULT_AVAILABLE: 3, QUERY_RESULT: 4,
    getExtension(name) {
      assert.equal(name, "EXT_disjoint_timer_query_webgl2");
      return supported ? ext : null;
    },
    createQuery() {
      const query = {};
      pending.add(query);
      return query;
    },
    beginQuery(type, query) {
      assert.equal(type, ext.TIME_ELAPSED_EXT);
      assert.equal(active, undefined);
      active = query;
    },
    endQuery(type) {
      assert.equal(type, ext.TIME_ELAPSED_EXT);
      assert.ok(active);
      active = undefined;
    },
    getParameter(key) {
      assert.equal(key, ext.GPU_DISJOINT_EXT);
      const lost = disjoint;
      disjoint = false;
      return lost;
    },
    getQueryParameter(query, key) {
      if (key === this.QUERY_RESULT_AVAILABLE) return query.ns != null;
      assert.equal(key, this.QUERY_RESULT);
      assert.ok(query.ns != null, "never request an unfinished result");
      return query.ns;
    },
    deleteQuery(query) { assert.ok(pending.delete(query)); },
  };
  function render(startMs, rendered = true) {
    const end = trace.beginWebGL?.(gl);
    end?.();
    window.shooterTraceFrame(JSON.stringify({ startMs, rendered, ok: true }));
  }
  return { trace, render, pending, invalidate() { disjoint = true; } };
}

test("WebGL GPU timers stay bounded and late results keep the original frame", () => {
  const { trace, render, pending } = webgl();
  for (let i = 0; i < 10; i++) render(i * 16);
  assert.equal(pending.size, 4);
  assert.equal(trace.drain(false).timings.length, 0);
  const [first, second] = pending;
  first.ns = 2_500_000;
  second.ns = 800_000;
  render(160);
  assert.equal(pending.size, 3);
  assert.deepEqual(Array.from(trace.drain(false).timings, t => [t.startMs, t.gpuMs]), [[0, 2.5], [16, 0.8]]);
  trace.drain(true);
  assert.equal(pending.size, 0);
});

test("disjoint WebGL timers discard the whole outstanding batch and recover", () => {
  const { trace, render, pending, invalidate } = webgl();
  render(0);
  render(16);
  for (const q of pending) q.ns = 99_000_000;
  invalidate();
  render(32);
  assert.equal(trace.drain(false).timings.length, 0);
  assert.equal(pending.size, 1);
  for (const q of pending) q.ns = 300_000;
  render(48);
  assert.deepEqual(Array.from(trace.drain(true).timings, t => [t.startMs, t.gpuMs]), [[32, 0.3]]);
});

test("unsupported and disabled WebGL timings leave no samples", () => {
  for (const { trace, render, pending } of [webgl(false), webgl(true, false)]) {
    render(0);
    assert.equal(pending.size, 0);
    assert.equal(trace.drain(true).timings.length, 0);
  }
});

test("failed draws and invalid GPU samples cannot be attributed to a later frame", () => {
  const { trace, render, pending } = webgl();
  render(0, false);
  assert.equal(pending.size, 0);
  render(16);
  render(32);
  render(48);
  const [negative, invalid, valid] = pending;
  negative.ns = -1;
  invalid.ns = NaN;
  valid.ns = 2_000_000;
  assert.deepEqual(Array.from(trace.drain(true).timings, t => [t.startMs, t.gpuMs]), [[48, 2]]);
  assert.equal(pending.size, 0);
});
