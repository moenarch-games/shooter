import assert from "node:assert/strict";
import test from "node:test";
import { runInNewContext } from "node:vm";
import { webglCounters } from "../../web/webgl.js";
import { observe } from "./observe.mjs";
import { analyze } from "./metrics.mjs";

function browser(boundary, renderWorker = false, geometry) {
  let now = 0;
  const events = {};
  class WebGL2RenderingContext {
    TRIANGLES = 4;
    drawArrays() {}
    drawElements() {}
    drawArraysInstanced() {}
    drawElementsInstanced() {}
  }
  const window = { WebGL2RenderingContext, shooterBoundary: {
    parseFrame: JSON.parse,
    finishFrame: () => ({ wasmExports: 1, wasmExportMs: 1, jsImportMs: 12, decodedUtf8Bytes: 0,
      u8SetIntoWasmBytes: 0, u8SetFromWasmBytes: 0, utf8Ms: 0, u8SetIntoWasmMs: 0,
      u8SetFromWasmMs: 0, importJsonMs: 0, bindings: {
        "export step": { calls: 1, selfMs: 1 }, "import draw": { calls: 1, selfMs: 12 },
      }, mappedCopies: {} }),
  } };
  runInNewContext(`(${observe})({ boundary, renderWorker, geometry, renderer: "webgl2" })`, { window, boundary, renderWorker, geometry, Worker: class {},
    addEventListener(name, fn) { events[name] = fn; }, document: { addEventListener() {}, querySelector: () => renderWorker }, performance: { now: () => now, timeOrigin: 100 },
    PerformanceObserver: { supportedEntryTypes: [] } });
  return { gl: new WebGL2RenderingContext(), trace: window.shooterTrace, now: () => now, advance(ms) { now += ms; },
    press() { events.pointerdown({ timeStamp: now }); }, submit(fields = {}) {
    new WebGL2RenderingContext().drawArrays(0, 0, 1);
    window.shooterTraceFrame(JSON.stringify({ startMs: now, ticks: 1, draws: 1, mirrorBytes: 80,
      rendered: true, ok: true, workMs: 13, ...fields }));
  } };
}

test("WebGL triangles use the right count and instance arguments for each draw", () => {
  const { gl, trace, submit } = browser(false, false, "webgl");
  gl.drawArrays(gl.TRIANGLES, 12, 9);
  gl.drawElements(gl.TRIANGLES, 6, 5123, 0);
  gl.drawArraysInstanced(gl.TRIANGLES, 15, 3, 4);
  gl.drawElementsInstanced(gl.TRIANGLES, 6, 5123, 0, 5);
  gl.drawArrays(1, 0, 30);
  submit();
  submit();
  const [first, second] = trace.drain(true).frames;
  assert.equal(first.triangles, 19);
  assert.equal(first.glDraws, 6);
  assert.equal(second.triangles, 0);
});

test("WebGL counts every mirror upload and splits the draw across the WASM frame", () => {
  const { trace, now, advance, submit } = browser(true);
  const counters = webglCounters(trace.traceWebGL, now);
  counters.mirrorBatch(64, { commands: 2, rows: 0, batches: 1, drops: 0, uploadBytes: 64, ms: 3 });
  for (let i = 0; i < 2; i++) {
    const mark = counters.webglDraw();
    advance(1);
    mark("resizeMs");
    counters.mirrorBatch(8, { commands: 3, rows: 2, batches: 0, drops: 1, uploadBytes: 0, ms: 1 });
    advance(1);
    mark();
    for (const stage of ["boundsMs", "sceneMs", "particlesMs", "lightingMs", "presetMs", "hudMs"]) {
      advance(stage === "lightingMs" ? 4 : 0.5);
      mark(stage);
    }
    const passes = i ? ["main"] : ["cascade 0", "cascade 2", "main opaque", "main blended"];
    trace.webglFrame(counters.finish({ passes: passes.map((pass, index) => ({ pass, objects: index + 2 })) }));
    submit();
    trace.phase("live");
  }
  const rows = Array.from(trace.drain(true).frames, (row) => ({ ...row, wasmImports: 1 }));
  const analyzeTrace = () => analyze(rows, { renderer: "webgl2", graphics: "standard", boundary: true });
  const { all, phases } = analyzeTrace();
  assert.equal(phases.startup.webgl.commands.max, 5);
  assert.equal(phases.startup.webgl.batches.max, 1);
  assert.equal(phases.live.webgl.mirrorMs.mean, 1);
  assert.equal(phases.live.webgl.uploadBytes.max, 0);
  assert.equal(all.webgl.mirrorMs.mean, 2.5);
  assert.equal(all.webgl.lightingMs.mean, 4);
  assert.equal(phases.startup.webgl.mainPasses.max, 2);
  assert.equal(phases.live.webgl.mainPasses.max, 1);
  assert.equal(all.webgl.mainPasses.mean, 1.5);
  assert.equal(phases.startup.webgl.sunPasses.max, 2);
  assert.equal(phases.startup.webgl.sunObjects.max, 5);
  assert.equal(phases.live.webgl.sunObjects.mean, 0);
  assert.equal(all.webgl.boundsMs.mean, 0.5);
  assert.equal(all.webgl.rows.max, 2);
  assert.equal(all.webgl.drops.max, 1);
  delete rows[0].webgl.hudMs;
  assert.throws(analyzeTrace, /hudMs/);
});

test("ordinary WebGL runs do not time the draw stages", () => {
  const { trace, submit } = browser(false);
  const counters = webglCounters(trace.traceWebGL, () => assert.fail("clock read"));
  assert.equal(counters.webglDraw, undefined);
  counters.mirrorBatch(12);
  trace.webglFrame(counters.finish());
  submit();
  const [row] = trace.drain(true).frames;
  assert.equal(row.mirrorBatchBytes, 12);
  assert.equal(row.webgl, undefined);
  assert.equal(row.triangles, undefined);
});

test("worker draw stages stay with the dispatch across phases and a drain", () => {
  const { trace, now, advance, submit } = browser(true, true);
  const counters = webglCounters(trace.traceWebGL, now);
  const batch = { commands: 1, rows: 0, batches: 1, drops: 0, uploadBytes: 16, ms: 1 };
  submit();
  trace.phase("join");
  advance(15);
  submit();
  const early = trace.drain(false);
  assert.equal(early.frames[0].webgl, undefined);
  // A separate texture upload and the draw arrive before the first reply.
  counters.mirrorBatch(32, batch);
  for (const ms of [3, 5]) {
    const mark = counters.webglDraw();
    mark("resizeMs");
    counters.mirrorBatch(8, batch);
    mark();
    for (const stage of ["boundsMs", "sceneMs", "particlesMs", "lightingMs", "presetMs", "hudMs"]) {
      if (stage === "lightingMs") advance(ms);
      mark(stage);
    }
    const stats = counters.finish({ passes: [{ pass: "main" }] });
    trace.rendered({ worker: { ...stats, submitted: 100 + now(), workerMs: ms + 2, glDraws: 1,
      workerTransferBytes: stats.mirrorBatches === 2 ? 40 : 8, workerMaxTransferBytes: stats.mirrorBatchBytes,
      workerUploadMs: stats.mirrorBatches - 1, dispatchToSubmitMs: ms + 3 } });
  }
  const late = trace.drain(true);
  const rows = [...early.frames, ...late.frames].map(row => ({ ...row, wasmImports: 1 }));
  for (const timing of late.timings) Object.assign(rows.find(r => r.startMs === timing.startMs), timing);
  const run = () => analyze(rows, { renderer: "webgl2", graphics: "potato", boundary: true, renderWorker: true });
  const { phases } = run();
  assert.equal(phases.startup.webgl.lightingMs.mean, 3);
  assert.equal(phases.startup.webgl.mirrorMs.mean, 2);
  assert.equal(phases.join.webgl.lightingMs.mean, 5);
  assert.equal(phases.join.webgl.mainPasses.mean, 1);
  assert.equal(phases.join.webgl.sunPasses.mean, 0);
  assert.equal(phases.join.webgl.mirrorMs.mean, 1);
  assert.equal(phases.join.jsImportMs.mean, 12);
  delete rows[1].webgl;
  assert.throws(run, /Invalid WebGL/);
});

test("join delayed worker submissions to the right WASM frames across drains", () => {
  const { trace, advance, submit } = browser(false, true, "webgl");
  submit();
  advance(15);
  submit();
  const early = trace.drain(false);
  assert.equal(early.frames.length, 1);
  assert.equal(trace.idle, false);
  trace.stop();
  submit();
  const ack = (submitted, batches) => trace.rendered({ worker: {
    submitted, workerMs: 8, workerTransferBytes: batches * 64, workerMaxTransferBytes: 64,
    workerUploadMs: batches - 1, dispatchToSubmitMs: 10, glDraws: 5, triangles: batches * 40, mirrorBatches: batches, mirrorBatchBytes: 60,
  } });
  advance(85); // The page can be busy after both draws have been submitted.
  ack(110, 2);
  ack(130, 1);
  assert.equal(trace.idle, true);
  const late = trace.drain(true);
  const rows = [...early.frames, ...late.frames];
  assert.equal(rows.length, 2);
  for (const timing of late.timings) Object.assign(rows.find(r => r.startMs === timing.startMs), timing);
  const run = () => analyze(rows, { renderer: "webgl2", graphics: "standard", renderWorker: true });
  assert.deepEqual(rows.map(row => row.triangles), [80, 40]);
  assert.equal(run().all.workerFps, 50);
  assert.equal(run().all.averageFps, 1000 / 15);
  assert.equal(run().all.workerMaxTransferBytes.max, 64);
  assert.equal(run().all.workerUploadMs.max, 1);
  assert.deepEqual(rows.map(row => row.workerReplyMs), [90, 70]);
  assert.equal(run().all.workerReplyMs.mean, 80);
  assert.equal(run().all.workerDeliveryMs.mean, 2);
  for (const invalid of [undefined, -1, Infinity]) {
    rows[0].workerReplyMs = invalid;
    assert.throws(run, /Missing render worker/);
  }
  rows[0].workerReplyMs = 90;
  for (const invalid of [undefined, 59, 128, 129]) {
    rows[0].workerMaxTransferBytes = invalid;
    assert.throws(run, /Invalid render worker transfers/);
  }
  rows[0].workerMaxTransferBytes = 64;
  delete rows[1].workerMs;
  assert.throws(run, /Missing render worker/);
});

for (const worker of [false, true]) {
  test(`input waits for the matching submission across phase changes (worker ${worker})`, () => {
    const { trace, advance, press, submit } = browser(false, worker);
    const ack = (submitted) => {
      if (worker) trace.rendered({ worker: { submitted, workerMs: 3, dispatchToSubmitMs: 5 } });
    };
    trace.phase("join");
    trace.expectInput("inputToMatchMs", frame => frame.tick != null);
    press();
    advance(10);
    submit({ tick: null });
    assert.throws(() => trace.phase("first-fire"), /Unfinished/);
    advance(10);
    submit({ tick: 0 });
    trace.phase("first-fire");
    ack(115);
    ack(125);
    press(); // Aim
    advance(10);
    trace.expectInput("inputToShotMs", frame => frame.shots > 0);
    press(); // Fire
    advance(10);
    submit({ shots: 0 });
    advance(10);
    submit({ shots: 1 });
    trace.phase("combat");
    ack(145);
    ack(155);
    const { frames, timings } = trace.drain(true);
    for (const timing of timings) Object.assign(frames.find(r => r.startMs === timing.startMs), timing);
    assert.equal(frames[0].inputToSubmitMs, worker ? 15 : 10);
    assert.equal(frames[0].inputToMatchMs, undefined);
    assert.equal(frames[1].inputToMatchMs, worker ? 25 : 20);
    assert.equal(frames[2].inputToShotMs, undefined);
    assert.equal(frames[3].inputToShotMs, worker ? 25 : 20);
    assert.equal(frames[3].workerDeliveryMs, worker ? 2 : undefined);
    assert.equal(frames[2].workerReplyMs, worker ? 5 : undefined);
    assert.equal(frames[3].workerReplyMs, worker ? 0 : undefined);
  });
}

test("direct texture bytes count toward GPU uploads and stay out of Wasm payloads", () => {
  const counters = webglCounters(true, () => 10);
  counters.importTexture(256, 8);
  counters.importTexture(128, 9);
  const frame = counters.finish();
  assert.equal(frame.mirrorBatches, 2);
  assert.equal(frame.mirrorBatchBytes, 0);
  assert.equal(frame.importedTextureBytes, 384);
  assert.equal(frame.importedTextures, 2);
  assert.equal(frame.webgl.uploadBytes, 384);
  assert.equal(frame.webgl.mirrorMs, 3);
  assert.equal(counters.finish().importedTextures, 0);
});
