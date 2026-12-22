import { isDeepStrictEqual } from "node:util";
import { summarizeBindings, summarizeMappedCopies } from "./boundary.mjs";

// Initial player-facing targets. Wall-clock observations are advisory even on CI.
export const budgets = {
  standard: { fps: 60, p99Ms: 25, switchMs: 33 },
  balanced: { fps: 60, p99Ms: 25, switchMs: 33 },
  potato: { fps: 30, p99Ms: 50, switchMs: 50 },
};

function summarizeGPUCreations(rows) {
  const totals = new Map();
  for (const row of rows) {
    const counts = { buffers: 0, textures: 0, bindGroups: 0 };
    if (!row.gpuCreations) throw new Error(`Missing GPU creations in frame ${row.index}`);
    for (const [label, entry] of Object.entries(row.gpuCreations)) {
      const total = totals.get(label) ?? { buffers: 0, textures: 0, bindGroups: 0 };
      for (const field of Object.keys(counts)) {
        const value = entry[field];
        if (!Number.isSafeInteger(value) || value < 0) throw new Error(`Invalid ${label} ${field} in frame ${row.index}`);
        total[field] += value;
        counts[field] += value;
      }
      totals.set(label, total);
    }
    for (const [field, count] of Object.entries(counts)) {
      if (count !== row[field]) throw new Error(`Inconsistent ${field} in frame ${row.index}`);
    }
  }
  return Object.fromEntries(totals);
}

function summarizeBufferTransfers(rows) {
  const totals = new Map();
  for (const row of rows) {
    let written = 0;
    for (const [label, transfer] of Object.entries(row.bufferTransfers ?? {})) {
      const total = totals.get(label) ?? { writes: 0, writeBytes: 0, fromWasm: 0, copies: 0, copyBytes: 0 };
      for (const field of Object.keys(total)) {
        const value = transfer[field];
        if (!Number.isSafeInteger(value) || value < 0) throw new Error(`Invalid ${label} ${field} in frame ${row.index}`);
        total[field] += value;
      }
      if (transfer.fromWasm > transfer.writeBytes || (!transfer.writes && transfer.writeBytes) ||
          (!transfer.copies && transfer.copyBytes)) throw new Error(`Inconsistent ${label} transfers in frame ${row.index}`);
      written += transfer.writeBytes;
      totals.set(label, total);
    }
    if (written !== row.writeBufferBytes) throw new Error(`Inconsistent writeBufferBytes in frame ${row.index}`);
  }
  return Object.fromEntries([...totals].sort((a, b) => b[1].writeBytes - a[1].writeBytes));
}

export function stats(values) {
  const sorted = values.filter(Number.isFinite).sort((a, b) => a - b);
  if (!sorted.length) return null;
  const at = (p) => sorted[Math.round((sorted.length - 1) * p)];
  return { samples: sorted.length, mean: sorted.reduce((a, b) => a + b) / sorted.length,
    p50: at(0.5), p95: at(0.95), p99: at(0.99), max: sorted.at(-1) };
}

function summarize(rows, graphics, boundary, renderer) {
  const target = budgets[graphics];
  const metrics = {};
  for (const field of ["intervalMs", "workMs", "tickMs", "physicsStepMs", "decisionsMs", "decodeMs",
    "workerMs", "workerTransferBytes", "workerIntervalMs", "dispatchToSubmitMs", "workerDeliveryMs", "workerReplyMs", "renderMs", "prepareMs",
    "inputToSubmitMs", "inputToPresetMs", "inputToMatchMs", "inputToShotMs", "gpuMs", "queueCompletionMs",
    "ticks", "draws", "passes", "instanceUploads", "instanceWrites", "particleDraws", "submits", "pipelines", "asyncPipelines", "buffers", "textures", "writeBufferBytes",
    "shots", "mirrorBytes", "mirrorBatches", "meshBatches", "mirrorBatchBytes", "importedTextures", "importedTextureBytes",
    "triangles", "glDraws", "glBufferBytes", "glPrograms", "workerUploadMs", "workerMaxTransferBytes",
    "pointerPackets", "wasmImports", "wasmMemoryBytes", "jsHeapBytes"]) {
    metrics[field] = stats(rows.map((row) => row[field]));
  }
  if (boundary) {
    if (renderer === "webgpu") metrics.gpuCreations = summarizeGPUCreations(rows);
    metrics.bufferTransfers = summarizeBufferTransfers(rows);
    metrics.bindings = summarizeBindings(rows);
    metrics.mappedCopies = summarizeMappedCopies(rows);
    for (const field of ["wasmExports", "jsImportMs", "wasmExportMs", "decodedUtf8Bytes", "u8SetIntoWasmBytes", "u8SetFromWasmBytes",
      "utf8Ms", "u8SetIntoWasmMs", "u8SetFromWasmMs", "importJsonMs"]) {
      if (rows.some((row) => !Number.isFinite(row[field]) || row[field] < 0)) throw new Error(`Invalid ${field}`);
      metrics[field] = stats(rows.map((row) => row[field]));
    }
  }
  if (boundary && renderer === "webgl2") {
    metrics.webgl = {};
    for (const field of ["commands", "rows", "batches", "drops", "uploadBytes", "mirrorMs", "resizeMs",
      "boundsMs", "sceneMs", "particlesMs", "mainPasses", "sunPasses", "sunObjects", "lightingMs", "presetMs", "hudMs"]) {
      const values = rows.map((row) => row.webgl?.[field]);
      if (values.some((value) => !Number.isFinite(value) || value < 0)) throw new Error(`Invalid WebGL ${field}`);
      metrics.webgl[field] = stats(values);
    }
  }
  const passes = new Map();
  for (const row of rows) {
    for (const [label, ms] of row.gpuPasses ?? []) {
      if (!passes.has(label)) passes.set(label, []);
      passes.get(label).push(ms);
    }
  }
  metrics.gpuPasses = Object.fromEntries([...passes].map(([label, times]) => [label, stats(times)]));
  const intervals = metrics.intervalMs;
  const averageFps = intervals?.mean > 0 ? 1000 / intervals.mean : null;
  const worker = metrics.workerIntervalMs;
  return { frames: rows.length, averageFps, ...metrics,
    ...(worker?.mean > 0 && { workerFps: 1000 / worker.mean }),
    overBudget: rows.filter((row) => row.intervalMs > 1000 / target.fps).length,
    stallsOver100Ms: rows.filter((row) => row.intervalMs > 100).length,
    catchUpFrames: rows.filter((row) => row.ticks > 1).length,
    cappedFrames: rows.filter((row) => row.capped).length,
    totalTicks: rows.reduce((total, row) => total + row.ticks, 0) };
}

// Short startup runs can finish collecting frames before the first queue callback.
export function measuresFirstQueue({ renderer, scenario, gpuTiming }) {
  return renderer === "webgpu" && (scenario === "startup" || !!gpuTiming);
}

export function analyze(rows, workload, workers = []) {
  const { renderer, renderWorker, graphics, initialGraphics = graphics, countImports, boundary, scenario, cycles } = workload;
  if (rows.length < 2) throw new Error("Missing frame observations");
  for (const [index, row] of rows.entries()) {
    if (!row.ok || !row.rendered || row.index !== index || !Number.isFinite(row.workMs) ||
        (index < rows.length - 1 && !(row.intervalMs >= 0)) ||
        !Number.isInteger(row.ticks) || row.ticks < 0 || row.ticks > 8) {
      throw new Error(`Invalid observation in frame ${index} ${JSON.stringify(row)}`);
    }
    if (renderer === "webgpu" && !(row.submits > 0 && row.draws > 0)) {
      throw new Error(`No WebGPU draw/submission in frame ${index}`);
    }
    if (renderer === "native" && !(row.draws > 0)) throw new Error(`Missing native draw in frame ${index}`);
    if (renderer === "webgl2" && !(row.glDraws > 0)) throw new Error(`No WebGL draw in frame ${index}`);
    if (renderWorker && (!Number.isSafeInteger(row.workerTransferBytes) || row.workerTransferBytes < 0 ||
        !Number.isFinite(row.workerMs) || row.workerMs < 0 ||
        !Number.isFinite(row.workerReplyMs) || row.workerReplyMs < 0 ||
        !Number.isFinite(row.dispatchToSubmitMs) || row.dispatchToSubmitMs < 0 ||
        (index && (!Number.isFinite(row.workerIntervalMs) || row.workerIntervalMs < 0)))) throw new Error(`Missing render worker submission in frame ${index}`);
    // Every texture travels separately. The draw carries at least the viewport size.
    if (renderWorker && (!Number.isFinite(row.workerUploadMs) || row.workerUploadMs < 0 ||
        !Number.isSafeInteger(row.workerMaxTransferBytes) || row.workerMaxTransferBytes < row.mirrorBatchBytes ||
        row.workerMaxTransferBytes > row.workerTransferBytes ||
        (row.workerMaxTransferBytes < row.workerTransferBytes) !== (row.mirrorBatches > 1))) {
      throw new Error(`Invalid render worker transfers in frame ${index}`);
    }
    if (countImports && !(row.wasmImports > 0)) throw new Error(`Missing WASM import calls in frame ${index}`);
  }
  if (renderer === "webgl2") {
    // Subtract the draw and the mesh groups reported by Rust. Each decoded
    // texture must still have its own upload, even if both kits arrive together.
    const textures = workers.reduce((sum, worker) => sum + worker.textures, 0);
    const uploads = rows.reduce((sum, row) => {
      const meshes = row.meshBatches ?? 0;
      if (!Number.isSafeInteger(meshes) || meshes < 0 || !Number.isSafeInteger(row.mirrorBatches) ||
          meshes >= row.mirrorBatches) throw new Error("Invalid WebGL mirror batches");
      return sum + row.mirrorBatches - meshes - 1;
    }, 0);
    // Two atlas maps need CPU weathering. All other decoded levels can go
    // directly to the renderer, whether on the page or in a worker.
    const decoded = workers.reduce((sum, worker) => sum + worker.rgbaBytes, 0);
    if (decoded > 0) {
      let imported = 0, bytes = 0;
      for (const row of rows) {
        const { importedTextures: count, importedTextureBytes: size } = row;
        if (!Number.isSafeInteger(count) || count < 0 || count > row.mirrorBatches - (row.meshBatches ?? 0) - 1 ||
            !Number.isSafeInteger(size) || size < 0 || (count === 0) !== (size === 0)) {
          throw new Error("Invalid WebGL direct texture counters");
        }
        imported += count;
        bytes += size;
      }
      if (imported < textures - 2 || bytes > decoded) {
        throw new Error(`Invalid WebGL direct texture uploads (${imported}/${textures}, ${bytes}/${decoded} bytes)`);
      }
    }
    if (!(uploads > 0) || (textures && uploads !== textures) ||
        rows.some((row) => !(row.mirrorBatches >= 1 && row.mirrorBatchBytes <= row.mirrorBytes)) ||
        !rows.some((row) => row.mirrorBatches > 1 && row.mirrorBatchBytes > 0)) {
      throw new Error(`Invalid WebGL mirror batches for ${textures} decoded textures (${uploads} uploads)`);
    }
  }
  const groups = new Map();
  for (const row of rows) {
    if (!groups.has(row.phase)) groups.set(row.phase, []);
    groups.get(row.phase).push(row);
  }
  const phases = {};
  const misses = [];
  let quality = initialGraphics;
  for (const [name, frames] of groups) {
    const switching = name.startsWith("switch-");
    if (switching) quality = name.slice(7).toLowerCase();
    const target = budgets[quality];
    const summary = summarize(frames, quality, boundary, renderer);
    if (switching && (summary.inputToPresetMs?.samples !== 1 || summary.inputToPresetMs.max < 0)) {
      throw new Error(`Missing or invalid graphics selection timing in ${name}`);
    }
    const longest = frames.reduce((worst, row) => (row.intervalMs ?? -1) > (worst.intervalMs ?? -1) ? row : worst);
    summary.worstFrame = longest.intervalMs == null ? null : longest.index;
    phases[name] = summary;
    if (switching && summary.intervalMs?.max > target.switchMs) misses.push(`${name} > ${target.switchMs} ms`);
    const steady = ["combat", "scripted", "menu-idle", "live"].includes(name);
    if (steady && summary.intervalMs?.p99 > target.p99Ms) misses.push(`${name} p99 > ${target.p99Ms} ms`);
    if (!switching && name !== "startup" && summary.stallsOver100Ms) misses.push(`${name} > 100 ms`);
    if (steady && summary.averageFps && summary.averageFps < target.fps * 0.99) {
      misses.push(`${name} below ${target.fps} FPS`);
    }
  }
  if (workload.geometry) {
    const scripted = phases.scripted;
    const triangles = scripted?.triangles;
    if (!triangles || triangles.samples !== scripted.frames ||
        groups.get("scripted").some(row => !row.assetsReady || !Number.isSafeInteger(row.triangles) || row.triangles <= 0)) {
      throw new Error("Missing assets or invalid scripted triangle counts");
    }
    // Only the fixed emulated viewport has reproducible LOD and culling.
    // WebGL includes all passes, WebGPU only the lit triangle lists.
    if (graphics === "potato" && workload.phone && !workload.physical && ["burst", "battle"].includes(scenario)) {
      const limit = renderer === "webgpu" ? 500_000 : 780_000;
      if (triangles.mean > limit) {
        throw new Error(`${scenario} ${renderer} mean ${triangles.mean.toFixed(1)} triangles/frame exceeds ${limit}`);
      }
    }
  }
  if (renderer === "webgpu" && countImports && ["idle", "burst", "battle"].includes(scenario)) {
    const scripted = phases.scripted;
    const draws = scripted?.particleDraws;
    if (!draws || draws.samples !== scripted.frames) throw new Error("Missing WebGPU particle draw observations");
    if (scenario === "idle" ? draws.max !== 0 : draws.max === 0) {
      throw new Error(`Unexpected WebGPU particle draws in ${scenario} (max ${draws.max})`);
    }
  }
  if (cycles) {
    const requireTiming = (phase, metric, applied) => {
      const timed = rows.filter(row => row[metric] != null);
      if (timed.length !== cycles || timed.some(row => row.phase !== phase || !applied(row) ||
          !Number.isFinite(row[metric]) || row[metric] < 0)) throw new Error("Missing or invalid " + metric);
    };
    if (scenario !== "hosted") requireTiming("join", "inputToMatchMs", frame => frame.tick != null);
    if (scenario !== "input") requireTiming("first-fire", "inputToShotMs", frame => frame.shots > 0);
  }
  if (scenario === "burst") {
    if (!(phases.scripted?.shots?.max > 0)) throw new Error("Missing shot in the Drydock burst");
    if (renderer === "webgl2" && graphics === "potato" &&
        (!(phases.startup?.glPrograms?.max > 0) || phases.scripted.glPrograms?.max !== 0)) {
      throw new Error("Expected WebGL program links only at startup during the Drydock burst");
    }
  }
  if (scenario === "switch-match") {
    if (initialGraphics === graphics || quality !== graphics) throw new Error("Missing graphics switch");
    const shot = rows.find((row) => row.phase === "first-fire" && row.shots > 0);
    if (!shot || !rows.some((row) => row.phase.startsWith("switch-") && row.index < shot.index)) {
      throw new Error("Missing first shot after graphics switch");
    }
    if (renderer === "webgl2") {
      for (const phase of ["join", "first-fire"]) {
        if (rows.some((row) => row.phase === phase && row.glPrograms !== 0)) {
          throw new Error("Expected no WebGL program links during " + phase);
        }
      }
    }
    if (renderer === "webgpu" && phases["first-fire"].pipelines?.max !== 0) {
      throw new Error("Expected no synchronous WebGPU pipeline creation during first fire");
    }
  }
  if (scenario === "input") {
    const moves = rows.filter((row) => row.phase === "pointer-burst" && row.lockedMotion);
    if (moves.length !== 1 || moves[0].lockedMotion[0] !== 20 || moves[0].lockedMotion[1] !== 0) {
      throw new Error("The client must consume the net locked mouse motion exactly once");
    }
  }
  if (["match", "soak", "switch-match"].includes(scenario) && !phases.combat?.physicsStepMs) {
    throw new Error("Missing practice physics observations");
  }
  // Reference the raw rows on either side: a hitch in i may cause catch-up in i+1.
  const worst = rows.filter((r) => r.intervalMs != null).sort((a, b) => b.intervalMs - a.intervalMs)
    .slice(0, 5).map(({ index, tick, phase, intervalMs }) => ({
      index, tick, phase, intervalMs, from: Math.max(0, index - 3), to: Math.min(rows.length - 1, index + 3),
    }));
  const submit = (row) => row ? row.startMs + row.workMs : null;
  const all = summarize(rows, graphics, boundary, renderer);
  if (boundary && !all.wasmExports?.max) throw new Error("Missing WASM export calls");
  all.overBudget = Object.values(phases).reduce((sum, phase) => sum + phase.overBudget, 0);
  const firstFrameMs = submit(rows[0]);
  const firstQueueCompletionMs = rows[0].queueCompletedAtMs;
  if (measuresFirstQueue(workload) && (!Number.isFinite(firstQueueCompletionMs) ||
      !(firstQueueCompletionMs >= firstFrameMs) || !Number.isFinite(rows[0].queueCompletionMs) ||
      rows[0].queueCompletionMs < 0)) throw new Error("Missing or invalid first WebGPU queue completion");
  return { firstFrameMs, firstQueueCompletionMs, assetsReadyMs: submit(rows.find((r) => r.assetsReady)),
    all, phases, worst, misses };
}

// Read the raw frames to catch older reports too. Only the input journey
// deliberately turns the locked camera, during its pointer burst.
export function unexpectedMotion(run, workload) {
  return !!workload.cycles && !workload.phone && Array.isArray(run?.frames) && run.frames.some(
    row => row.lockedMotion && !(workload.scenario === "input" && row.phase === "pointer-burst"));
}

function median(values) {
  if (!values.length || !values.every(value => Number.isFinite(value) && value >= 0)) return null;
  values.sort((a, b) => a - b);
  const mid = Math.floor(values.length / 2);
  return (values[mid] + values[values.length - 1 - mid]) / 2;
}

// Counts are useful on a shared host, even when timing is incomparable. Check
// the replay itself so a missing shot or shifted tick cannot look like a win.
function compareScriptedWork(base, candidate) {
  if (!base.environment.adapter) return null;
  const { frames, renderer, renderWorker, geometry } = candidate.workload;
  if (!Number.isSafeInteger(frames) || frames <= 0 || !["webgl2", "webgpu"].includes(renderer)) return null;
  const draws = renderer === "webgpu" ? "draws" : "glDraws";
  const fields = renderer === "webgpu" ? [draws, "writeBufferBytes"] :
    [draws, "mirrorBytes", renderWorker ? "workerTransferBytes" : "glBufferBytes"];
  if (geometry) fields.push("triangles");

  const reference = base.runs[0]?.frames;
  if (!Array.isArray(reference)) return null;
  const start = reference.findIndex(row => row?.phase === "scripted");
  if (start < 0) return null;
  for (const run of [...base.runs, ...candidate.runs]) {
    if (!Array.isArray(run?.frames) || run.frames.length !== frames) return null;
    for (const [i, row] of run.frames.entries()) {
      if (!row?.ok || !row.rendered || row.index !== i || row.ticks !== 1 ||
          !Number.isSafeInteger(row.tick) || row.tick !== reference[i].tick ||
          !Number.isSafeInteger(row.shots) || row.shots < 0 || row.shots !== reference[i].shots ||
          row.phase !== (i < start ? "startup" : "scripted")) return null;
      if (i < start) continue;
      if (!row.assetsReady || row[draws] <= 0 || (geometry && row.triangles <= 0) ||
          fields.some(field => !Number.isSafeInteger(row[field]) || row[field] < 0)) return null;
    }
  }
  const metrics = {};
  for (const field of fields) {
    const samples = report => report.runs.map(run => stats(run.frames.slice(start).map(row => row[field])));
    const a = samples(base);
    const b = samples(candidate);
    metrics[field] = {
      meanBefore: median(a.map(s => s.mean)), meanAfter: median(b.map(s => s.mean)),
      peakBefore: median(a.map(s => s.max)), peakAfter: median(b.map(s => s.max)),
    };
  }
  return { frames: frames - start, shots: reference.slice(start).reduce((sum, row) => sum + row.shots, 0), metrics };
}

export function compare(base, candidate) {
  const valid = r => r?.version === 1 && r.artifact && r.environment &&
    r.workload?.scenario && Array.isArray(r.runs) && r.runs.length;
  if (!valid(base) || !valid(candidate) || !isDeepStrictEqual(base.environment, candidate.environment) ||
      !isDeepStrictEqual(base.workload, candidate.workload)) return { status: "incomparable" };

  if (candidate.workload.frames) {
    const work = compareScriptedWork(base, candidate);
    return work ? { ...compareTiming(base, candidate), work } : { status: "incomparable" };
  }
  return compareTiming(base, candidate);
}

// Only compare repetitions of the same journey on the same dedicated machine.
// Require both a meaningful absolute increase and a relative one.
function compareTiming(base, candidate) {
  if (candidate.workload.allocations || candidate.workload.cpuPhase) return { status: "incomparable" };
  if (!base.environment.controlledId || [base, candidate].some(report =>
    report.runs.length < 3 || report.runs.some(run => unexpectedMotion(run, report.workload)))) {
    return { status: "incomparable" };
  }
  const changes = [];
  const names = (run) => Object.keys(run?.summary?.phases ?? {}).sort();
  const phases = names(candidate.runs[0]);
  if (!phases.length || [...base.runs, ...candidate.runs].some((run) => !isDeepStrictEqual(names(run), phases))) {
    return { status: "incomparable" };
  }
  function measure(phase, metric, select) {
    const before = median(base.runs.map(r => select(r.summary)));
    const after = median(candidate.runs.map(r => select(r.summary)));
    if (before == null || after == null) return false;
    const delta = after - before;
    changes.push({ phase, metric, before, after,
      regression: delta > 2 && delta > before * 0.1 });
    return true;
  }
  for (const phase of phases) {
    // Kit fetch, decoding and compilation may all precede the first interval.
    if (phase === "startup" &&
        (!measure(phase, "firstFrameMs", (s) => s.firstFrameMs) ||
         !measure(phase, "assetsReadyMs", (s) => s.assetsReadyMs >= s.firstFrameMs ? s.assetsReadyMs : null) ||
         (measuresFirstQueue(candidate.workload) && !measure(phase, "firstQueueCompletionMs",
           s => s.firstQueueCompletionMs >= s.firstFrameMs ? s.firstQueueCompletionMs : null)))) {
      return { status: "incomparable" };
    }
    const switching = phase.startsWith("switch-");
    const metric = switching || phase === "startup" ? "max" : "p99";
    if (!measure(phase, metric, (s) => s.phases[phase]?.intervalMs?.[metric]) ||
        (switching && !measure(phase, "inputToPresetMs", (s) => s.phases[phase]?.inputToPresetMs?.max))) {
      return { status: "incomparable" };
    }
    const action = phase === "join" && candidate.workload.scenario !== "hosted" ? "inputToMatchMs" :
      phase === "first-fire" ? "inputToShotMs" : null;
    if (action && !measure(phase, action, s => s.phases[phase]?.[action]?.max)) return { status: "incomparable" };
  }
  return { status: changes.some((change) => change.regression) ? "regression" : "comparable", changes };
}
