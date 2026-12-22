import test from "node:test";
import assert from "node:assert/strict";
import { analyze, compare, stats } from "./metrics.mjs";

const options = { renderer: "webgpu", graphics: "standard", scenario: "match" };
const frame = (intervalMs, index) => ({
  intervalMs, index, phase: "combat", workMs: 2, ticks: 1, physicsStepMs: 0.3,
  ok: true, rendered: true, submits: 1, draws: 7,
});

test("elapsed time, tail latency, deadline misses and catch-up are distinct", () => {
  const rows = [10, 10, 10, 170, 10, undefined].map(frame);
  rows[4].ticks = 8;
  rows[4].capped = true;
  const { phases: { combat }, worst, misses } = analyze(rows, options);
  assert.equal(combat.averageFps, 5000 / 210);
  assert.equal(combat.intervalMs.p99, 170);
  assert.equal(combat.intervalMs.p50, 10);
  assert.equal(combat.stallsOver100Ms, 1);
  assert.equal(combat.overBudget, 1);
  assert.equal(combat.totalTicks, 13);
  assert.equal(combat.catchUpFrames, 1);
  assert.equal(combat.cappedFrames, 1);
  assert.equal(combat.gpuMs, null);
  assert.deepEqual([worst[0].index, worst[0].from, worst[0].to], [3, 0, 5]);
  assert.ok(misses.length);
  assert.equal(stats([null, undefined]), null);
});

test("reject missing draws, skipped frame observations, missing physics and missing imports", () => {
  const rows = [16, 16, undefined].map(frame);
  for (const change of [{ draws: 0 }, { submits: 0 }, { index: 3 }, { ticks: 9 }, { ok: false }]) {
    assert.throws(() => analyze([{ ...rows[0], ...change }, ...rows.slice(1)], options));
  }
  assert.throws(() => analyze(rows, { ...options, countImports: true }), /import/);
  assert.throws(() => analyze(rows.map((row) => ({ ...row, physicsStepMs: null })), options), /physics/);
  assert.throws(() => analyze(rows, { ...options, renderer: "webgl2" }), /WebGL/);
});

test("only matched, repeated controlled runs with both noise thresholds exceeded regress", () => {
  const report = (ms) => ({
    environment: { controlledId: "desktop-1" }, workload: options, artifact: "abc", version: 1,
    runs: [ms, ms + 100, ms].map((n) => ({ summary: analyze([n, n, undefined].map(frame), options) })),
  });
  assert.equal(compare(report(10), report(12)).status, "comparable");
  assert.equal(compare(report(30), report(33)).status, "comparable");
  assert.equal(compare(report(30), report(34)).status, "regression");
  assert.equal(compare(null, report(30)).status, "incomparable");
  // The headless shell and full Chromium can share the same version but
  // produce very different frame intervals with a locked pointer.
  const shell = report(30);
  const chromium = report(30);
  shell.environment.binary = "headless-shell";
  chromium.environment.binary = "chromium";
  assert.equal(compare(shell, chromium).status, "incomparable");
  for (const change of [{ environment: {} }, { workload: {} }, { runs: [] }, { version: 2 }, { artifact: null }]) {
    assert.equal(compare(report(30), { ...report(31), ...change }).status, "incomparable");
  }
});

test("missing phases, corrupt repeats and shared hosts cannot give a passing comparison", () => {
  const valid = { environment: { controlledId: "desktop-1" }, workload: options, artifact: "abc", version: 1,
    runs: Array.from({ length: 3 }, () => ({ summary: analyze([16, 16, undefined].map(frame), options) })) };
  for (const change of [{ runs: null }, { runs: [...valid.runs, {}] }, { environment: { controlledId: "" } },
    { runs: [...valid.runs, { summary: { phases: { unrelated: {} } } }] }]) {
    const invalid = { ...valid, ...change };
    assert.equal(compare(invalid, invalid).status, "incomparable");
  }
});

test("GPU samples can arrive sparsely and switches use the destination budget", () => {
  const rows = [40, 40, undefined].map(frame);
  rows[0].phase = "switch-Potato";
  rows[0].inputToPresetMs = 50;
  rows[1].phase = "switch-Standard";
  rows[1].inputToPresetMs = 90;
  rows[1].gpuPasses = [["shadow", 1], ["shadow", 3]];
  rows[1].gpuMs = 4;
  const { all, misses } = analyze(rows, { ...options, scenario: "menu" });
  assert.equal(all.gpuMs.samples, 1);
  assert.equal(all.gpuPasses.shadow.mean, 2);
  assert.deepEqual(misses, ["switch-Standard > 33 ms"]);
});

test("WebGL applies one binary upload per kit texture plus one draw per frame", () => {
  const webgl = { ...options, renderer: "webgl2" };
  const rows = [16, undefined].map((ms, i) => ({
    ...frame(ms, i), glDraws: 3, mirrorBatches: 1, mirrorBytes: 100, mirrorBatchBytes: 10,
  }));
  const analyzeKits = () => analyze(rows, webgl, [{ textures: 2 }, { textures: 3 }]);
  assert.throws(analyzeKits, /mirror batches/);
  rows[0].mirrorBatches = 6;
  rows[0].mirrorBatchBytes = 20;
  assert.equal(analyzeKits().all.mirrorBatchBytes.max, 20);
  rows[0].mirrorBatches = 3;
  assert.throws(analyzeKits, /mirror batches/);
  rows[1].mirrorBatches = 4;
  assert.equal(analyzeKits().all.mirrorBatches.max, 4);
  rows[0].meshBatches = 2;
  assert.throws(analyzeKits, /mirror batches/);
  rows[0].mirrorBatches += 2;
  assert.equal(analyzeKits().all.meshBatches.max, 2);
  rows[0].meshBatches = -1;
  assert.throws(analyzeKits, /mirror batches/);
  rows[0].meshBatches = 2;
  rows[1].mirrorBatchBytes = 101;
  assert.throws(analyzeKits, /mirror batches/);
});

test("WebGPU idle submits no particle draws while a scripted firefight still submits them", () => {
  const rows = [16, 16, undefined].map((ms, i) => ({
    ...frame(ms, i), phase: i ? "scripted" : "startup", wasmImports: 12, shots: i, particleDraws: 0,
  }));
  const run = (scenario) => analyze(rows, { ...options, countImports: true, scenario });
  assert.equal(run("idle").phases.scripted.particleDraws.max, 0);
  assert.throws(() => run("burst"), /particle/);
  rows[1].particleDraws = 4;
  assert.equal(run("burst").phases.scripted.particleDraws.mean, 2);
  assert.throws(() => run("idle"), /particle/);
  rows[1].particleDraws = null;
  assert.throws(() => run("idle"), /particle/);
});

test("the Drydock burst reuses the WebGL Potato programs linked at startup", () => {
  const workload = { ...options, renderer: "webgl2", graphics: "potato", scenario: "burst" };
  const rows = [16, 16, undefined].map((ms, i) => ({
    ...frame(ms, i), glDraws: 3, mirrorBatches: i ? 1 : 2, mirrorBytes: 100, mirrorBatchBytes: 10,
    phase: i ? "scripted" : "startup", glPrograms: i ? 0 : 11, shots: i === 1 ? 1 : 0,
  }));
  assert.equal(analyze(rows, workload).phases.scripted.glPrograms.max, 0);
  rows[1].glPrograms = 9;
  assert.throws(() => analyze(rows, workload), /program links/);
  assert.equal(analyze(rows, { ...workload, scenario: "battle" }).phases.scripted.glPrograms.max, 9);
  rows[1].glPrograms = 0;
  rows[1].shots = 0;
  assert.throws(() => analyze(rows, workload), /shot/);
});

test("switch-match applies the current budget and requires a shot after the switch", () => {
  const phases = ["menu-idle", "switch-Standard", "join", "first-fire", "combat", "leave"];
  const rows = [30, 20, 10, 10, 30, undefined].map((ms, index) => ({
    ...frame(ms, index), phase: phases[index], shots: index === 3 ? 1 : 0, pipelines: index === 1 ? 7 : 0,
  }));
  rows[1].inputToPresetMs = 420;
  const workload = { ...options, scenario: "switch-match", initialGraphics: "potato" };
  const glRows = rows.map((row, i) => ({
    ...row, glDraws: 3, glPrograms: i === 1 ? 4 : 0,
    mirrorBatches: i ? 1 : 2, mirrorBytes: 100, mirrorBatchBytes: 10,
  }));
  const gl = { ...workload, renderer: "webgl2" };
  assert.equal(analyze(glRows, gl).phases["first-fire"].glPrograms.max, 0);
  for (const i of [2, 3]) {
    glRows[i].glPrograms = 1;
    assert.throws(() => analyze(glRows, gl), /program links/);
    glRows[i].glPrograms = 0;
  }
  const report = analyze(rows, workload);
  assert.equal(report.phases["menu-idle"].overBudget, 0);
  assert.equal(report.phases.combat.overBudget, 1);
  assert.equal(report.all.overBudget, 2);
  const balanced = analyze(rows.map((r) => r.phase === "switch-Standard" ?
    { ...r, phase: "switch-Balanced" } : r), { ...workload, graphics: "balanced" });
  assert.equal(balanced.phases.combat.overBudget, 1);
  assert.equal(balanced.phases["switch-Balanced"].inputToPresetMs.max, 420);
  assert.ok(!report.misses.some((entry) => entry.includes("menu-idle")));
  assert.throws(() => analyze(rows.map((r) => ({ ...r, shots: 0 })), workload), /shot/);
  assert.throws(() => analyze(rows.map((r) => r.phase === "first-fire" ?
    { ...r, pipelines: 1 } : r), workload), /pipeline/);
  assert.throws(() => analyze(rows, { ...workload, initialGraphics: "standard" }), /switch/);
  assert.throws(() => analyze(rows.map((r) => r.phase.startsWith("switch") ?
    { ...r, phase: "switch-Potato" } : r), workload), /switch/);
});

test("smooth switch frames cannot hide a slower response to a graphics selection", () => {
  const phase = "switch-Standard";
  const request = { ...frame(16, 0), phase, inputToSubmitMs: 8 };
  const applied = { ...frame(16, 1), phase, inputToPresetMs: 32 };
  const workload = { ...options, scenario: "menu" };
  const summarize = (ms) => analyze([request, { ...applied, inputToPresetMs: ms }, frame(16, 2)], workload);
  const report = (ms) => ({ environment: { controlledId: "desktop-1" }, workload, artifact: "abc", version: 1,
    runs: [ms, ms + 100, ms].map((n) => ({ summary: summarize(n) })) });
  const result = compare(report(32), report(60));
  assert.equal(result.status, "regression");
  assert.deepEqual(result.changes.filter((change) => change.regression),
    [{ phase, metric: "inputToPresetMs", before: 32, after: 60, regression: true }]);
  assert.throws(() => summarize(undefined), /selection/);
  assert.throws(() => summarize(-1), /selection/);
  assert.throws(() => analyze([{ ...request, inputToPresetMs: 8 }, applied], workload), /selection/);
});

test("startup compares navigation to the first submission and the first complete view independently", () => {
  const workload = { ...options, scenario: "startup" };
  const report = (start, ready, delay = 50) => ({ environment: { controlledId: "desktop-1" }, workload, artifact: "abc", version: 1,
    runs: [start, start + 1000, start].map((time) => ({ summary: analyze(
      [16, 16, undefined].map((interval, i) => ({
        ...frame(interval, i), phase: "startup", startMs: time + i * 16, assetsReady: i >= ready,
        ...(i === 0 && { queueCompletionMs: delay, queueCompletedAtMs: time + 2 + delay }),
      })), workload) })) });
  const base = report(100, 0);
  const later = compare(base, report(300, 0));
  assert.equal(later.status, "regression");
  assert.deepEqual(later.changes.filter((change) => change.regression), [
    { phase: "startup", metric: "firstFrameMs", before: 102, after: 302, regression: true },
    { phase: "startup", metric: "assetsReadyMs", before: 102, after: 302, regression: true },
    { phase: "startup", metric: "firstQueueCompletionMs", before: 152, after: 352, regression: true },
  ]);
  const delayedKit = compare(base, report(100, 2));
  assert.deepEqual(delayedKit.changes.filter((change) => change.regression),
    [{ phase: "startup", metric: "assetsReadyMs", before: 102, after: 134, regression: true }]);
  const busyQueue = compare(base, report(100, 0, 900));
  assert.deepEqual(busyQueue.changes.filter(change => change.regression),
    [{ phase: "startup", metric: "firstQueueCompletionMs", before: 152, after: 1002, regression: true }]);
  for (const change of [{ firstFrameMs: null }, { firstFrameMs: -10 }, { assetsReadyMs: 90 }, { assetsReadyMs: NaN },
    { firstQueueCompletionMs: undefined }, { firstQueueCompletionMs: 100 }]) {
    const invalid = report(100, 0);
    Object.assign(invalid.runs[1].summary, change);
    assert.equal(compare(base, invalid).status, "incomparable");
  }
});

test("interactive stalls show up even when combat meets its budget", () => {
  const phases = ["startup", "join", "first-fire", "combat", "combat", "leave"];
  const rows = [150, 277, 120, 16, 16, 100].map((interval, i) => ({ ...frame(interval, i), phase: phases[i] }));
  assert.deepEqual(analyze(rows, options).misses, ["join > 100 ms", "first-fire > 100 ms"]);
});

test("compare the slowest Start and Fire responses across both match cycles", () => {
  const workload = { ...options, cycles: 2 };
  const rows = [0, 3].flatMap(i => [
    { ...frame(16, i), phase: "join", tick: 0, inputToMatchMs: 40 },
    { ...frame(16, i + 1), phase: "first-fire", shots: 1, inputToShotMs: 30 },
    frame(16, i + 2),
  ]);
  const report = () => ({ environment: { controlledId: "desktop-1" }, workload, artifact: "abc", version: 1,
    runs: Array.from({ length: 3 }, () => ({ summary: analyze(rows, workload) })) });
  const base = report();
  rows[0].inputToMatchMs = 80;
  rows[4].inputToShotMs = 60;
  assert.deepEqual(compare(base, report()).changes.filter(c => c.regression).map(c => c.metric),
    ["inputToShotMs", "inputToMatchMs"]);
  delete rows[0].inputToMatchMs;
  assert.throws(report, /inputToMatchMs/);
  rows[0].inputToMatchMs = -1;
  assert.throws(report, /inputToMatchMs/);
  rows[0].inputToMatchMs = 40;
  rows[4].shots = 0;
  assert.throws(report, /inputToShotMs/);
});

test("WebGPU startup and timed matches require the first frame's own queue completion", () => {
  const rows = [16, 16, undefined].map((interval, i) => ({
    ...frame(interval, i), startMs: 100 + i * 16, queueCompletedAtMs: 200 + i * 16, queueCompletionMs: 98,
  }));
  for (const workload of [{ ...options, scenario: "startup" }, { ...options, gpuTiming: true }]) {
    assert.equal(analyze(rows, workload).firstQueueCompletionMs, 200);
    for (const change of [{ queueCompletedAtMs: undefined }, { queueCompletedAtMs: 100 }, { queueCompletionMs: -1 }]) {
      assert.throws(() => analyze([{ ...rows[0], ...change }, ...rows.slice(1)], workload), /first WebGPU queue/);
    }
  }
});

test("unexpected mouse motion disqualifies a capture even in a saved baseline", () => {
  const workload = { ...options, scenario: "input", cycles: 1 };
  const report = (extra = {}) => {
    const frames = [
      { ...frame(16, 0), phase: "join", tick: 0, inputToMatchMs: 40, ...extra },
      { ...frame(16, 1), phase: "pointer-burst", lockedMotion: [20, 0] },
      { ...frame(undefined, 2), phase: "pointer-burst" },
    ];
    const summary = analyze(frames, workload);
    return { environment: { controlledId: "desktop-1" }, workload, artifact: "abc", version: 1,
      runs: Array.from({ length: 3 }, () => ({ frames, summary })) };
  };
  const clean = report();
  const shifted = report({ lockedMotion: [-640, -360] });
  assert.equal(compare(clean, shifted).status, "incomparable");
  assert.equal(compare(shifted, clean).status, "incomparable");
  assert.equal(compare(clean, clean).status, "comparable");
});

test("scripted geometry budgets apply only to the reference phone fight and exclude startup", () => {
  for (const [renderer, geometry, limit] of [["webgpu", "lit", 500000], ["webgl2", "webgl", 780000]]) {
    const workload = { renderer, geometry, graphics: "potato", phone: true, scenario: "battle" };
    const rows = [16, 16, undefined].map((ms, i) => ({
      ...frame(ms, i), phase: i ? "scripted" : "startup", assetsReady: i > 0, triangles: i ? limit : limit * 2,
      glDraws: 3, glPrograms: i ? 0 : 1, shots: 1, mirrorBytes: 80, mirrorBatchBytes: 40, mirrorBatches: i ? 1 : 2,
    }));
    const run = (change = {}) => analyze(rows, { ...workload, ...change }).phases.scripted.triangles;
    assert.equal(run().mean, limit);
    rows[2].assetsReady = false;
    assert.throws(() => run(), /Missing assets/);
    rows[2].assetsReady = true;
    rows[2].triangles += 2;
    assert.throws(() => run(), /triangles.frame exceeds/);
    assert.throws(() => run({ scenario: "burst" }), /triangles.frame exceeds/);
    for (const other of [{ physical: true }, { phone: false }, { graphics: "standard" }, { scenario: "idle" }]) {
      assert.equal(run(other).mean, limit + 1);
    }
    for (const invalid of [undefined, 0, -1, 1.5, Infinity]) {
      rows[2].triangles = invalid;
      assert.throws(() => run(), /invalid scripted triangle counts/);
    }
  }
});

function battle(renderer, draws = 50) {
  const webgl = renderer === "webgl2";
  return {
    version: 1, artifact: "build", environment: { browser: "chromium", adapter: "gpu", controlledId: null },
    workload: { scenario: "battle", frames: 3, renderer, geometry: webgl ? "webgl" : "lit" },
    runs: [{ frames: Array.from({ length: 3 }, (_, index) => ({
      index, phase: index < 1 ? "startup" : "scripted", tick: index + 1, ticks: 1,
      shots: index === 1 ? 2 : 0, assetsReady: true, ok: true, rendered: true,
      triangles: index < 1 ? 999 : 120, ...(webgl
        ? { glDraws: draws, mirrorBytes: 500, glBufferBytes: 12 }
        : { draws, writeBufferBytes: 100 }),
    })) }],
  };
}

test("single shared-host replays compare scripted work without a timing verdict", () => {
  for (const renderer of ["webgl2", "webgpu"]) {
    const before = battle(renderer);
    const after = battle(renderer, 30);
    const field = renderer === "webgl2" ? "glDraws" : "draws";
    after.runs[0].frames[2][field] = 40;
    const { work } = compare(before, after);
    assert.equal(compare(before, after).status, "incomparable");
    assert.equal(work.frames, 2);
    assert.equal(work.shots, 2);
    assert.deepEqual(work.metrics[field], { meanBefore: 50, meanAfter: 35, peakBefore: 50, peakAfter: 40 });
    assert.equal(work.metrics.triangles.meanBefore, 120);
    assert.equal(work.metrics[renderer === "webgl2" ? "mirrorBytes" : "writeBufferBytes"].meanAfter,
      renderer === "webgl2" ? 500 : 100);
  }
});

test("reject mismatched replays, even when the total shot count matches", () => {
  const base = battle("webgl2");
  for (const change of [
    r => { r.environment.adapter = "other"; },
    r => { r.workload.map = "other"; },
    r => { r.runs[0].frames.pop(); },
    r => { r.runs[0].frames[1].tick++; },
    r => { r.runs[0].frames[1].shots = 0; r.runs[0].frames[2].shots = 2; },
    r => { r.runs[0].frames[2].assetsReady = false; },
    r => { delete r.runs[0].frames[2].glDraws; },
    r => { r.runs.push({ frames: [] }); },
  ]) {
    const invalid = structuredClone(base);
    change(invalid);
    assert.equal(compare(base, invalid).work, undefined);
  }
  assert.equal(compare(null, base).work, undefined);
});

test("worker comparisons take medians of run means and peaks and report transfers", () => {
  const report = battle("webgl2");
  report.workload.renderWorker = true;
  const run = report.runs[0];
  report.runs = [10, 1000, 20].map(bytes => ({
    frames: run.frames.map(row => ({ ...row, glBufferBytes: null, workerTransferBytes: bytes })),
  }));
  const { metrics } = compare(report, report).work;
  assert.equal(metrics.workerTransferBytes.meanBefore, 20);
  assert.equal(metrics.workerTransferBytes.peakAfter, 20);
  assert.ok(!("glBufferBytes" in metrics));
});

test("a controlled timing verdict also requires the same scripted fight", () => {
  const base = battle("webgl2");
  base.environment.controlledId = "desktop";
  base.runs[0].summary = { firstFrameMs: 1, assetsReadyMs: 1, phases: {
    startup: { intervalMs: { max: 30 } }, scripted: { intervalMs: { p99: 20 } },
  } };
  base.runs = Array.from({ length: 3 }, () => structuredClone(base.runs[0]));
  const candidate = structuredClone(base);
  assert.equal(compare(base, candidate).status, "comparable");
  const sampled = structuredClone(candidate);
  for (const key of ["allocations", "cpuPhase"]) {
    sampled.workload[key] = "scripted";
    assert.equal(compare(sampled, sampled).status, "incomparable");
    assert.equal(compare(base, sampled).work, undefined);
    delete sampled.workload[key];
  }
  candidate.runs[2].frames[1].shots--;
  assert.equal(compare(base, candidate).status, "incomparable");
});

test("only the two weathered atlas maps need Wasm after worker decoding", () => {
  const webgl = { ...options, renderer: "webgl2" };
  const rows = [16, undefined].map((ms, i) => ({
    ...frame(ms, i), glDraws: 3, mirrorBatches: i ? 5 : 13, mirrorBytes: 100, mirrorBatchBytes: 10,
    importedTextures: i ? 2 : 12, importedTextureBytes: i ? 20 : 60,
  }));
  const analyzeKits = () => analyze(rows, webgl, [{ textures: 12, rgbaBytes: 60 }, { textures: 4, rgbaBytes: 40 }]);
  assert.equal(analyzeKits().all.importedTextureBytes.max, 60);
  rows[1].importedTextures--;
  assert.throws(analyzeKits, /direct texture/);
  rows[1].importedTextures++;
  rows[0].importedTextureBytes = 90;
  assert.throws(analyzeKits, /direct texture/);
});
