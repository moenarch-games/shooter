import assert from "node:assert/strict";
import test from "node:test";
import { runInNewContext } from "node:vm";
import { observe } from "./observe.mjs";
import { analyze } from "./metrics.mjs";

function browser(boundary) {
  let now = 0;
  class WebGL2RenderingContext { drawArrays() {} }
  const window = { WebGL2RenderingContext, shooterBoundary: {
    parseFrame: JSON.parse,
    finishFrame: () => ({ wasmExports: 1, wasmExportMs: 1, jsImportMs: 12, decodedUtf8Bytes: 0,
      u8SetIntoWasmBytes: 0, u8SetFromWasmBytes: 0, utf8Ms: 0, u8SetIntoWasmMs: 0,
      u8SetFromWasmMs: 0, importJsonMs: 0, bindings: {
        "export step": { calls: 1, selfMs: 1 }, "import draw": { calls: 1, selfMs: 12 },
      }, mappedCopies: {} }),
  } };
  runInNewContext(`(${observe})({ boundary, renderer: "webgl2" })`, { window, boundary, Worker: class {},
    addEventListener() {}, document: { addEventListener() {} }, performance: { now: () => now },
    PerformanceObserver: { supportedEntryTypes: [] } });
  return { trace: window.shooterTrace, advance(ms) { now += ms; }, submit() {
    new WebGL2RenderingContext().drawArrays();
    window.shooterTraceFrame(JSON.stringify({ startMs: now, ticks: 1, draws: 1, mirrorBytes: 80,
      rendered: true, ok: true, workMs: 13 }));
  } };
}

test("WebGL counts every mirror upload and splits the draw across the WASM frame", () => {
  const { trace, advance, submit } = browser(true);
  trace.mirrorBatch(64, { commands: 2, rows: 0, batches: 1, drops: 0, uploadBytes: 64, ms: 3 });
  for (let i = 0; i < 2; i++) {
    const mark = trace.webglDraw();
    advance(1);
    mark("resizeMs");
    trace.mirrorBatch(8, { commands: 3, rows: 2, batches: 0, drops: 1, uploadBytes: 0, ms: 1 });
    advance(1);
    mark();
    for (const stage of ["boundsMs", "sceneMs", "particlesMs", "lightingMs", "presetMs", "hudMs"]) {
      advance(stage === "lightingMs" ? 4 : 0.5);
      mark(stage);
    }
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
  assert.equal(all.webgl.boundsMs.mean, 0.5);
  assert.equal(all.webgl.rows.max, 2);
  assert.equal(all.webgl.drops.max, 1);
  delete rows[0].webgl.hudMs;
  assert.throws(analyzeTrace, /hudMs/);
});

test("ordinary WebGL runs do not time the draw stages", () => {
  const { trace, submit } = browser(false);
  assert.equal(trace.webglDraw, undefined);
  trace.mirrorBatch(12);
  submit();
  const [row] = trace.drain(true).frames;
  assert.equal(row.mirrorBatchBytes, 12);
  assert.equal(row.webgl, undefined);
});
