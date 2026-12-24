import assert from "node:assert/strict";
import test from "node:test";
import { runInNewContext } from "node:vm";
import { installBoundary, summarizeBindings, summarizeMappedCopies, verifyStaging } from "./boundary.mjs";
import { observe } from "./observe.mjs";
import { analyze } from "./metrics.mjs";

function page(boundary = true) {
  let now = 0;
  class GPUBuffer {
    label = "staging";
    getMappedRange() { return new ArrayBuffer(16); }
  }
  const context = { window: {
    GPUDevice: class { createBuffer() {} createTexture() {} createBindGroup() {} },
    GPUQueue: class { submit() {} writeBuffer() {} },
    GPUCommandEncoder: class { copyBufferToBuffer() {} }, GPUBuffer }, Worker: class {}, performance: { now: () => now },
    TextDecoder: class extends globalThis.TextDecoder {}, addEventListener() {},
    document: { addEventListener() {} }, PerformanceObserver: { supportedEntryTypes: [] } };
  if (boundary) runInNewContext(`(${installBoundary})()`, context);
  runInNewContext(`(${observe})({ renderer: "webgpu", countImports: true, boundary: ${boundary} })`, context);
  return { ...context.window, advance(ms) { now += ms; }, run(source) { return runInNewContext(source, context); } };
}

test("time belongs to the innermost binding, including reentry, throws and a frame split", () => {
  const { shooterBoundary: trace, advance } = page();
  const fail = trace.wrap("export", "callback", () => { advance(4); throw Error("callback"); });
  const call = trace.wrap("import", "draw", function (n) {
    advance(2);
    assert.throws(fail, /callback/);
    const first = trace.finishFrame();
    advance(3);
    return [first, this.factor * n];
  });
  const draw = trace.wrap("export", "frame", () => {
    advance(5);
    const result = call.call({ factor: 7 }, 6);
    advance(1);
    return result;
  });
  const [a, value] = draw();
  const b = trace.finishFrame();
  assert.equal(value, 42);
  assert.deepEqual([a.jsImportMs, a.wasmExportMs, a.wasmExports], [2, 9, 2]);
  assert.deepEqual([b.jsImportMs, b.wasmExportMs, b.wasmExports], [3, 1, 0]);
  assert.equal(b.bindings["import draw"].calls, 0);
  assert.equal(b.bindings["export frame"].selfMs, 1);
});

// (import "env" "draw" (func)) (memory (export "memory") 1) (func (export "step") call 0)
const drawModule = `Uint8Array.of(
    0,97,115,109,1,0,0,0, 1,4,1,96,0,0, 2,12,1,3,101,110,118,4,100,114,97,119,0,0,
    3,2,1,0, 5,3,1,0,1, 7,17,2,6,109,101,109,111,114,121,2,0,4,115,116,101,112,0,1,
    10,6,1,4,0,16,0,11)`;

test("WebGPU creations by label reconcile with frame totals and separate reused names", async () => {
  const { run, shooterTrace, shooterTraceFrame } = page();
  await run(`(async () => {
    const device = new window.GPUDevice();
    let first = true;
    const { instance } = await WebAssembly.instantiate(${drawModule}, { env: { draw() {
      device.createBuffer({ label: "material" });
      device.createTexture(first ? {} : { label: "__proto__" });
      if (first) device.createBindGroup({ label: "material" });
      device.createBindGroup({ label: first ? "material" : "" });
      first = false;
    } } });
    window.step = instance.exports.step;
  })()`);
  for (const startMs of [0, 16]) {
    if (startMs) shooterTrace.phase("join");
    run("window.step(); new window.GPUQueue().submit()");
    shooterTraceFrame(JSON.stringify({ startMs, ticks: 1, draws: 1, rendered: true, ok: true, workMs: 1 }));
  }
  const rows = Array.from(shooterTrace.drain(true).frames);
  const options = { renderer: "webgpu", graphics: "standard", countImports: true, boundary: true };
  const { all, phases } = analyze(rows, options);
  assert.deepEqual({ ...rows[0].gpuCreations.material }, { buffers: 1, textures: 0, bindGroups: 2 });
  assert.equal(rows[1].gpuCreations.material.bindGroups, 0);
  assert.deepEqual(all.gpuCreations.material, { buffers: 2, textures: 0, bindGroups: 2 });
  assert.deepEqual(phases.startup.gpuCreations["(unlabelled)"], { buffers: 0, textures: 1, bindGroups: 0 });
  assert.deepEqual(phases.join.gpuCreations["(unlabelled)"], { buffers: 0, textures: 0, bindGroups: 1 });
  assert.throws(() => analyze([{ ...rows[0], gpuCreations: undefined }, rows[1]], options), /Missing GPU creations/);
  assert.equal(all.gpuCreations.__proto__.textures, 1);
  for (const field of ["buffers", "textures", "bindGroups"]) {
    assert.throws(() => analyze([{ ...rows[0], [field]: 0 }, rows[1]], options), new RegExp(field));
    const material = { ...rows[0].gpuCreations.material, [field]: -1 };
    assert.throws(() => analyze([{ ...rows[0], gpuCreations: { material } }, rows[1]], options), /material/);
  }
});

test("ordinary WebGPU traces count buffers without probing labels or bind groups", () => {
  const { run, shooterTrace, shooterTraceFrame } = page(false);
  run(`
    const device = new window.GPUDevice();
    const descriptor = { get label() { throw Error("unexpected label probe"); } };
    device.createBuffer(descriptor);
    device.createBindGroup(descriptor);
  `);
  shooterTraceFrame(JSON.stringify({ startMs: 0, rendered: true, ok: true }));
  const [frame] = shooterTrace.drain(true).frames;
  assert.equal(frame.buffers, 1);
  assert.equal(frame.gpuCreations, undefined);
  assert.equal(frame.bindGroups, undefined);
});

test("real WASM calls back into JS and memory growth keeps the byte counters on the right buffer", async () => {
  const { run, shooterTrace, shooterTraceFrame } = page();
  await run(`(async () => {
    const bytes = ${drawModule};
    let shared;
    const imports = { env: { draw() {
      if (shared) {
        shared.set(Uint8Array.of(49, 50, 51));
        JSON.parse(new TextDecoder().decode(shared));
      }
    } } };
    const { instance } = await WebAssembly.instantiate(bytes, imports);
    const api = instance.exports;
    api.step();
    api.memory.grow(1);
    const local = new Uint8Array(new window.GPUBuffer().getMappedRange(), 4, 3);
    local.set([65, 66, 67]);
    shared = new Uint8Array(api.memory.buffer, 5, 3);
    shared.set(local);
    local.set(shared);
    shared.set(shared);
    new TextDecoder().decode(local);
    new TextDecoder().decode(shared);
    const queue = new window.GPUQueue();
    queue.writeBuffer({ label: "instances" }, 0, new Uint32Array(api.memory.buffer, 4, 8), 2, 3);
    window.step = api.step;
    window.memory = api.memory;
  })()`);
  const draw = (startMs) => {
    run("new window.GPUQueue().submit()");
    shooterTraceFrame(JSON.stringify({ startMs, ticks: 1, draws: 1,
      rendered: true, ok: true, workMs: 1 }));
  };
  draw(0);
  run(`
    window.step();
    const instances = { label: "instances" };
    const queue = new window.GPUQueue();
    queue.writeBuffer(instances, 8, window.memory.buffer, 65536);
    queue.writeBuffer(instances, 0, new Uint16Array(6), 2);
    queue.writeBuffer({}, 0, new DataView(new ArrayBuffer(16), 4), 4);
    const encoder = new window.GPUCommandEncoder();
    const source = { size: 128 };
    encoder.copyBufferToBuffer(source, 64, instances, 0);
    encoder.copyBufferToBuffer(source, 8, instances, 16, 20);
    encoder.copyBufferToBuffer(source, { label: "step" }, 32);
  `);
  draw(16);
  const rows = shooterTrace.drain(true).frames;
  const options = { renderer: "webgpu", graphics: "standard", countImports: true, boundary: true };
  const { all, phases } = analyze(Array.from(rows), options);
  assert.deepEqual({ ...rows[0].bufferTransfers.instances },
    { writes: 1, writeBytes: 12, fromWasm: 12, copies: 0, copyBytes: 0 });
  assert.deepEqual(phases.startup.bufferTransfers.instances,
    { writes: 3, writeBytes: 65556, fromWasm: 65548, copies: 2, copyBytes: 84 });
  assert.equal(all.bufferTransfers["(unlabelled)"].writeBytes, 8);
  assert.equal(all.bufferTransfers.step.copyBytes, 32);
  assert.throws(() => analyze([{ ...rows[0], writeBufferBytes: 16 }, rows[1]], options), /writeBufferBytes/);
  const transfers = (fields) => ({ instances: { ...rows[0].bufferTransfers.instances, ...fields } });
  for (const fields of [{ fromWasm: 16 }, { copies: -1 }, { writes: 0 }, { copyBytes: 1 }]) {
    assert.throws(() => analyze([{ ...rows[0], bufferTransfers: transfers(fields) }, rows[1]], options), /instances/);
  }
  assert.equal(all.bindings["import env.draw"].calls, 2);
  assert.equal(phases.startup.bindings["export step"].calls, 2);
  assert.equal(all.decodedUtf8Bytes.max, 3);
  assert.equal(all.u8SetIntoWasmBytes.max, 3);
  assert.equal(all.u8SetFromWasmBytes.max, 3);
  assert.deepEqual({ ...rows[0].mappedCopies.staging },
    { ranges: 1, mappedBytes: 16, fullWrites: 0, intoWasm: 3, fromWasm: 3 });
  assert.deepEqual(all.mappedCopies, phases.startup.mappedCopies);
  assert.deepEqual(all.mappedCopies.staging, { ...rows[0].mappedCopies.staging });
  assert.equal(rows[1].mappedCopies.staging, undefined);
  assert.equal(rows[0].bindings["import env.draw"].decodedUtf8Bytes, undefined);
  assert.equal(rows[1].bindings["import env.draw"].decodedUtf8Bytes, 3);
  assert.equal(all.bindings["import env.draw"].u8SetIntoWasmBytes, 3);
  assert.equal(all.u8SetIntoWasmBytes.mean, 3);
  assert.throws(() => analyze([rows[0], { ...rows[1], utf8Ms: undefined }], options), /utf8Ms/);
  assert.throws(() => summarizeBindings([{ ...rows[0], wasmImports: 3 }]), /inconsistent/);
  assert.throws(() => summarizeBindings([{ ...rows[0], wasmExportMs: -1 }]), /inconsistent/);
  assert.throws(() => analyze(rows.map((row) => ({ ...row, wasmExports: 0, wasmExportMs: 0,
    bindings: { "import env.draw": row.bindings["import env.draw"] } })), options), /export calls/);
});

test("only parsing inside an import is timed, excluding the observer's own frame JSON", () => {
  const { shooterBoundary: trace, run, advance } = page();
  const parse = run(`(advance) => JSON.parse('42', (key, value) => { advance(3); return value; })`);
  assert.equal(parse(advance), 42);
  const draw = trace.wrap("import", "draw", () => {
    parse(advance);
    trace.parseFrame("0", () => advance(5));
  });
  draw();
  const frame = trace.finishFrame();
  assert.equal(frame.importJsonMs, 3);
  assert.equal(frame.jsImportMs, 8);
  assert.equal(trace.finishFrame().importJsonMs, 0);
});

test("the WebGPU staging check requires one complete write per fresh mapping and no reads back", () => {
  const { shooterBoundary: trace, run } = page();
  run(`
    const instance = { exports: { memory: new WebAssembly.Memory({initial:1}) } };
    window.shooterBoundary.observeExports(instance);
    const bytes = new Uint8Array(instance.exports.memory.buffer, 0, 16);
    const range = (label = "staged buffer writes") => {
      const buffer = new window.GPUBuffer();
      buffer.label = label;
      return new Uint8Array(buffer.getMappedRange());
    };
  `);
  const capture = (code) => {
    run(code);
    return trace.finishFrame();
  };
  const upload = capture('range().set(bytes)');
  const other = capture('bytes.set(range("readback"))');
  const copies = summarizeMappedCopies([upload, other, upload]);
  assert.deepEqual(copies["staged buffer writes"],
    { ranges: 2, mappedBytes: 32, fullWrites: 2, intoWasm: 0, fromWasm: 32 });
  assert.equal(copies.readback.intoWasm, 16);
  verifyStaging(copies);
  for (const code of [
    'range("unrelated").set(bytes)',
    '{ const a = range(); bytes.set(a); a.set(bytes); }',
    'range().set(bytes.subarray(0, 8))',
    '{ const a = range(); range(); a.set(bytes); a.set(bytes); }',
    '{ const a = range(); a.set(bytes.subarray(0, 8)); a.set(bytes.subarray(0, 8)); }',
  ]) {
    assert.throws(() => verifyStaging(summarizeMappedCopies([capture(code)])), /staged buffer writes/);
  }
});

test("import totals end with the last recorded WASM frame while the GPU drains", async () => {
  const { run, shooterTrace, shooterTraceFrame } = page(false);
  await run(`(async () => {
    const { instance } = await WebAssembly.instantiate(${drawModule}, { env: { draw() {} } });
    window.step = instance.exports.step;
  })()`);
  for (const startMs of [0, 16]) {
    run("window.step()");
    shooterTraceFrame(JSON.stringify({ startMs, rendered: true, ok: true }));
  }
  run("window.step()");
  shooterTrace.stop();
  run("window.step()");
  shooterTraceFrame(JSON.stringify({ startMs: 32, rendered: true, ok: true }));
  const { frames } = shooterTrace.drain(true);
  assert.equal(frames.length, 2);
  assert.equal(shooterTrace.importsByName.draw, frames[0].wasmImports + frames[1].wasmImports);
});
