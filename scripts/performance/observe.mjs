// Installed only in a test page, before wasm-bindgen loads. The WASM callback
// owns frame boundaries. A RAF callback alone cannot tell whether we drew.
export function observe({ origin, holdAfter, renderer, renderWorker, graphics, countImports, geometry, boundary, noWorkers, gpuTiming, verifyTextures, swiftshader, firstQueue }) {
  if (origin && location.origin !== origin) return;
  // Standard too: an unpicked preset steps down by itself on a slow WebGL match.
  if (graphics) localStorage.setItem("shooter.graphics", graphics);
  const workers = [];
  const checks = [];
  const practice = {};
  window.Worker = class extends Worker {
    constructor(url, options) {
      if (!String(url).endsWith("/texture-worker.js")) {
        super(url, options);
        return;
      }
      if (noWorkers) throw new DOMException("Test blocked worker", "SecurityError");
      super(url, options);
      const pending = [];
      const send = this.postMessage.bind(this);
      this.postMessage = (data, buffers) => {
        if (data.preparePractice) {
          practice.startMs = performance.now();
          send({ ...data, measure: true }, buffers);
          return;
        }
        const record = { startMs: performance.now(), inputBytes: buffers.reduce((sum, b) => sum + b.byteLength, 0) };
        workers.push(record);
        pending.push({ record, inputs: verifyTextures ? structuredClone(data.inputs) : null });
        send(data, buffers);
      };
      this.addEventListener("message", ({ data }) => {
        if (data.practiceReady) {
          Object.assign(practice, data, { endMs: performance.now() });
          return;
        }
        const { record, inputs } = pending.shift();
        // The render worker takes ownership of decoded levels. Save a copy
        // only in the explicit byte-for-byte verification run.
        if (inputs) checks.push({ inputs, data: renderWorker ? structuredClone(data) : data });
        record.endMs = performance.now();
        record.textures = data.length;
        record.rgbaBytes = data.flatMap(([, , ...levels]) => levels)
          .reduce((sum, level) => sum + level.byteLength, 0);
      });
    }
  };
  const traceWebGL = boundary && renderer === "webgl2";
  const traceWebGPU = boundary && renderer === "webgpu";
  const counters = () => ({
    ...(geometry && !renderWorker && { triangles: 0 }),
    ...(traceWebGPU && { gpuCreations: Object.create(null), bindGroups: 0 }),
    pointerPackets: 0, submits: 0, buffers: 0, textures: 0, writeBufferBytes: 0, pipelines: 0, asyncPipelines: 0,
    mirrorBatches: 0, mirrorBatchBytes: 0,
    glDraws: 0, glBufferBytes: 0, glPrograms: 0, wasmImports: countImports ? 0 : null,
  });
  let work = counters();
  const importsByName = Object.create(null);
  let frameImports = Object.create(null);
  const frames = [];
  const timings = [];
  if (gpuTiming) window.shooterTraceGpu = (json) => timings.push(JSON.parse(json));
  // The draw happens before WASM publishes the frame's start time. Associate
  // the query at that callback, then collect results on later draws or drains.
  let timerGl;
  let timerExt;
  let submittedTimer;
  const queries = [];
  function collectWebGL(final = false) {
    if (!queries.length) return;
    const gl = timerGl;
    let ready = 0;
    while (ready < queries.length && gl.getQueryParameter(queries[ready].query, gl.QUERY_RESULT_AVAILABLE)) ready++;
    // Reading the disjoint flag clears it. Drop every query spanning the event.
    const disjoint = gl.getParameter(timerExt.GPU_DISJOINT_EXT);
    const count = final || disjoint ? queries.length : ready;
    for (let i = 0; i < count; i++) {
      const { query, startMs } = queries[i];
      if (!disjoint && i < ready) {
        const ns = gl.getQueryParameter(query, gl.QUERY_RESULT);
        if (Number.isFinite(ns) && ns >= 0) timings.push({ startMs, gpuMs: ns / 1e6 });
      }
      gl.deleteQuery(query);
    }
    queries.splice(0, count);
  }
  function beginWebGL(gl) {
    if (timerGl !== gl) {
      collectWebGL(true);
      timerGl = gl;
      timerExt = gl.getExtension("EXT_disjoint_timer_query_webgl2");
    }
    if (!timerExt) return;
    collectWebGL();
    if (queries.length >= 4 || submittedTimer) return;
    const query = gl.createQuery();
    if (!query) return;
    gl.beginQuery(timerExt.TIME_ELAPSED_EXT, query);
    return () => {
      gl.endQuery(timerExt.TIME_ELAPSED_EXT);
      submittedTimer = query;
    };
  }
  let stopped = false;
  const longTasks = [];
  if (PerformanceObserver.supportedEntryTypes.includes("longtask")) {
    new PerformanceObserver((list) => {
      if (stopped) return;
      for (const { startTime, duration } of list.getEntries()) longTasks.push({ startTime, duration });
    }).observe({ type: "longtask", buffered: true });
  }
  let memory;
  const wrapped = new WeakSet();
  for (const key of ["instantiate", "instantiateStreaming"]) {
    const original = WebAssembly[key];
    WebAssembly[key] = async function (source, imports) {
      // Counting every imported call adds overhead. Mark detailed runs separately.
      if (countImports && imports && !wrapped.has(imports)) {
        wrapped.add(imports);
        for (const key of Object.keys(imports)) {
          const namespace = imports[key] = { ...imports[key] };
          for (const [name, fn] of Object.entries(namespace)) {
            if (typeof fn !== "function") continue;
            const call = boundary ? window.shooterBoundary.wrap("import", key + "." + name, fn) : fn;
            namespace[name] = function (...args) {
              work.wasmImports++;
              frameImports[name] = (frameImports[name] ?? 0) + 1;
              return call.apply(this, args);
            };
          }
        }
      }
      const result = await original.call(this, source, imports);
      const instance = result.instance ?? result;
      memory ??= instance.exports.memory;
      if (boundary) window.shooterBoundary.observeExports(instance);
      return result;
    };
  }
  const hook = (prototype, method, count) => {
    const original = prototype?.[method];
    if (!original) return;
    prototype[method] = function (...args) {
      count.call(this, ...args);
      return original.apply(this, args);
    };
  };
  // A lost device can still accept submissions. Fail on the loss itself,
  // before the next allocation raises a misleading size error in WASM.
  // Keep the adapter that created the device. Querying the browser again can
  // select a different adapter or wait behind queued rendering work.
  let adapterInfo;
  const adapter = window.GPUAdapter?.prototype;
  if (adapter) {
    const request = adapter.requestDevice;
    adapter.requestDevice = async function (...args) {
      const device = await request.apply(this, args);
      const { vendor, architecture, description, device: id } = this.info ?? {};
      adapterInfo = { vendor, architecture, description, device: id };
      device.lost.then(({ reason, message }) => {
        window.reportError(new Error(`WebGPU device lost (${reason}) ${message}`));
      });
      return device;
    };
  }
  const gpu = window.GPUDevice?.prototype;
  if (traceWebGPU) {
    // Keep label attribution separate from the ordinary allocation counters.
    for (const [method, key] of Object.entries({
      createBuffer: "buffers", createTexture: "textures", createBindGroup: "bindGroups",
    })) hook(gpu, method, (descriptor) => {
      const label = descriptor?.label || "(unlabelled)";
      const entry = work.gpuCreations[label] ??= { buffers: 0, textures: 0, bindGroups: 0 };
      entry[key]++;
      if (key === "bindGroups") work.bindGroups++;
    });
  }
  for (const [method, key] of Object.entries({
    createTexture: "textures",
    createRenderPipeline: "pipelines", createComputePipeline: "pipelines",
    createRenderPipelineAsync: "asyncPipelines", createComputePipelineAsync: "asyncPipelines",
  })) hook(gpu, method, () => work[key]++);
  const encoder = window.GPURenderPassEncoder?.prototype;
  if (geometry === "lit") {
    // The engine's lit pass draws triangle lists. Track the encoder itself
    // so shadow, particle and screen passes cannot inflate its geometry.
    const lit = new WeakSet();
    const commands = window.GPUCommandEncoder.prototype;
    const begin = commands.beginRenderPass;
    commands.beginRenderPass = function (descriptor) {
      const pass = begin.call(this, descriptor);
      if (descriptor.label === "lit") lit.add(pass);
      return pass;
    };
    for (const method of ["draw", "drawIndexed"]) hook(encoder, method, function (count, instances = 1) {
      if (lit.has(this)) work.triangles += Math.floor(count / 3) * instances;
    });
    // The draw size would live on the GPU or in a prerecorded command list.
    for (const method of ["drawIndirect", "drawIndexedIndirect", "executeBundles"]) {
      hook(encoder, method, function () {
        if (lit.has(this)) throw new Error("Cannot count lit triangles for " + method);
      });
    }
  }
  // Count commands even when the GPU would read zero live particles. Leave the
  // measurement absent until the engine creates its indirect argument buffer.
  const traceParticles = countImports && !!encoder?.drawIndirect;
  const particleLabel = "particle counters";
  let particleDraws;
  hook(gpu, "createBuffer", (descriptor) => {
    work.buffers++;
    if (traceParticles && descriptor.label === particleLabel) particleDraws ??= 0;
  });
  if (traceParticles) hook(encoder, "drawIndirect", (args) => {
    if (particleDraws != null && args.label === particleLabel) particleDraws++;
  });
  let submittedQueue;
  let pendingCompletions = 0;
  let verifyCompletion = swiftshader || firstQueue || gpuTiming;
  let gpuReady = false;
  hook(window.GPUQueue?.prototype, "submit", function () {
    work.submits++;
    if (gpuTiming || verifyCompletion) submittedQueue = this;
  });
  hook(window.GPUQueue?.prototype, "writeBuffer", (buffer, offset, data, start = 0, count) => {
    const bytes = data.BYTES_PER_ELEMENT ?? 1;
    const size = count == null ? data.byteLength - start * bytes : count * bytes;
    work.writeBufferBytes += size;
    if (boundary) window.shooterBoundary.writeBuffer(buffer, data, size);
  });
  // GPU copies can consume earlier uploads. Keep these out of the CPU byte total.
  if (boundary) hook(window.GPUCommandEncoder?.prototype, "copyBufferToBuffer", (...args) => {
    // The short overload omits both offsets. An omitted size uses the source remainder.
    if (args.length <= 3) {
      const [source, target, size] = args;
      window.shooterBoundary.copyBuffer(target, size ?? source.size);
    } else {
      const [source, offset, target, , size] = args;
      window.shooterBoundary.copyBuffer(target, size ?? source.size - offset);
    }
  });
  const gl = window.WebGL2RenderingContext?.prototype;
  for (const [method, count, copies] of [
    ["drawArrays", 2], ["drawElements", 1], ["drawArraysInstanced", 2, 3], ["drawElementsInstanced", 1, 4],
  ]) {
    hook(gl, method, geometry === "webgl" && !renderWorker ? function (...args) {
      work.glDraws++;
      if (args[0] === this.TRIANGLES) work.triangles += Math.floor(args[count] / 3) * (copies == null ? 1 : args[copies]);
    } : () => work.glDraws++);
  }
  hook(gl, "linkProgram", () => work.glPrograms++);
  hook(gl, "createBuffer", () => work.buffers++);
  hook(gl, "createTexture", () => work.textures++);
  hook(gl, "bufferData", (_, data, usage, offset = 0, length) => {
    if (data?.byteLength) work.glBufferBytes += length ? length * data.BYTES_PER_ELEMENT :
      data.byteLength - offset * (data.BYTES_PER_ELEMENT ?? 1);
  });
  hook(gl, "bufferSubData", (_, targetOffset, data, offset = 0, length) => {
    work.glBufferBytes += length ? length * data.BYTES_PER_ELEMENT :
      data.byteLength - offset * (data.BYTES_PER_ELEMENT ?? 1);
  });

  addEventListener("pointermove", () => work.pointerPackets++, { capture: true, passive: true });
  let phase = "startup";
  let hiddenInCombat = false;
  document.addEventListener("visibilitychange", () => {
    if (phase === "combat" && document.hidden) hiddenInCombat = true;
  });
  let phaseStart = 0;
  let firstStartMs;
  let input;
  let action;
  let index = 0;
  let readyFrames = 0;
  let last;
  for (const event of ["pointerdown", "keydown", "touchstart"]) {
    addEventListener(event, (e) => {
      input ??= e.timeStamp;
      if (action) action.time ??= e.timeStamp;
    }, { capture: true, passive: true });
  }
  function recordInput(stats, end, inputTime, result) {
    if (inputTime != null) stats.inputToSubmitMs = end - inputTime;
    if (result) stats[result.metric] = end - result.time;
  }
  const queued = [];
  let previousSubmission;
  window.shooterTraceFrame = (json) => {
    if (stopped) return;
    const frame = boundary ? window.shooterBoundary.parseFrame(json) : JSON.parse(json);
    if (frame.ok && frame.assetsReady && frame.rendered) readyFrames++;
    firstStartMs ??= frame.startMs;
    if (last) last.intervalMs = frame.startMs - last.startMs;
    const end = performance.now();
    const inputTime = frame.rendered ? input : undefined;
    if (inputTime != null) input = undefined;
    last = { index: index++, phase, ...frame, ...work, inputToSubmitMs: null,
      wasmMemoryBytes: memory?.buffer.byteLength ?? null,
      // Chromium's sampled JS heap is distinct from WASM linear memory.
      jsHeapBytes: performance.memory?.usedJSHeapSize ?? null };
    // An intervening draw can acknowledge the press before the game acts on it.
    // Carry the matching frame's input with it until submission on either renderer.
    let result;
    if (action?.time != null && frame.rendered && action.applied(frame)) {
      result = { metric: action.metric, time: action.time };
      action = undefined;
    }
    if (!renderWorker) recordInput(last, end, inputTime, result);
    if (submittedTimer) {
      if (frame.ok && frame.rendered) queries.push({ query: submittedTimer, startMs: frame.startMs });
      else timerGl.deleteQuery(submittedTimer);
      submittedTimer = undefined;
    }
    // Sample once after the frame's final submission. Bound outstanding callbacks
    // even if the driver stops processing work. Never wait in the drawing path.
    if (submittedQueue && frame.rendered && pendingCompletions < 4) {
      const start = performance.now();
      const { startMs } = frame;
      const first = verifyCompletion;
      verifyCompletion = false;
      pendingCompletions++;
      submittedQueue.onSubmittedWorkDone().then(() => {
        pendingCompletions--;
        if (first) gpuReady = true;
        if (gpuTiming || firstQueue) {
          const queueCompletedAtMs = performance.now();
          timings.push({ startMs, queueCompletedAtMs, queueCompletionMs: queueCompletedAtMs - start });
        }
      }, error => {
        pendingCompletions--;
        if (first) window.reportError(new Error("First WebGPU queue completion failed", { cause: error }));
      });
    }
    submittedQueue = undefined;
    if (particleDraws != null) {
      last.particleDraws = particleDraws;
      particleDraws = 0;
    }
    if (boundary) Object.assign(last, window.shooterBoundary.finishFrame());
    if (renderWorker) {
      if (!document.querySelector("canvas[data-render-worker]")) throw new Error("Requested render worker unavailable");
      // The callback marks dispatch. The worker reports when it has really
      // submitted this frame, including after a trace chunk was collected.
      queued.push({ startMs: frame.startMs, inputTime, result });
      if (queued.length > 2) throw new Error("WebGL worker backlog");
      last.buffers = last.textures = last.glBufferBytes = null;
    }
    // The game can keep calling JS while we wait for a queue callback.
    // Only include imports belonging to the recorded WASM frames.
    if (countImports) {
      for (const name in frameImports) importsByName[name] = (importsByName[name] ?? 0) + frameImports[name];
      frameImports = Object.create(null);
    }
    frames.push(last);
    if (index === holdAfter) window.holdForCapture(true);
    work = counters();
  };
  window.shooterTrace = {
    importsByName, workers, practice,
    stop() { stopped = true; },
    get idle() { return !queued.length; },
    rendered({ worker }) {
      if (!queued.length && stopped) return;
      const { startMs, inputTime, result } = queued.shift();
      const { submitted, triangles, ...stats } = worker;
      if (geometry) stats.triangles = triangles;
      const end = submitted - performance.timeOrigin;
      // Submission ends the input timer. A late reply still holds a queue slot.
      stats.workerReplyMs = Math.max(0, performance.now() - end);
      recordInput(stats, end, inputTime, result);
      // Time origins have limited precision. Clamp sub-millisecond rounding.
      stats.workerDeliveryMs = Math.max(0, stats.dispatchToSubmitMs - stats.workerMs);
      if (previousSubmission != null) stats.workerIntervalMs = end - previousSubmission;
      previousSubmission = end;
      timings.push({ ...stats, startMs });
    },
    beginWebGL: gpuTiming ? beginWebGL : undefined,
    get adapter() { return adapterInfo; },
    get gpuReady() { return gpuReady; },
    traceWebGL,
    webglFrame(stats) { Object.assign(work, stats); },
    // Optional correctness check after sampling. Re-run the same pinned inputs
    // locally and compare dimensions and every byte of every transferred mip.
    async verify() {
      const { transcodeTexture } = await import("/shooter_client.js");
      for (const { inputs, data } of checks) {
        if (data.length !== inputs.length) throw new Error("Texture count changed");
        inputs.forEach((bytes, i) => {
          const [width, height, ...mips] = transcodeTexture(bytes);
          const [w, h, ...actual] = data[i];
          if (width !== w || height !== h || mips.length !== actual.length ||
              mips.some((mip, level) => mip.length !== actual[level].length ||
                mip.some((value, j) => value !== actual[level][j]))) {
            throw new Error("Mismatched worker texture " + i);
          }
        });
      }
      return checks.reduce((count, item) => count + item.data.length, 0);
    },
    get fired() { return frames.some((row) => row.index >= phaseStart && row.shots); },
    get ready() { return last?.assetsReady; },
    get count() { return index; },
    get readyFrames() { return readyFrames; },
    expectInput(metric, applied) {
      if (action) throw new Error("Unfinished input timing " + action.metric);
      action = { metric, applied };
    },
    phase(name) {
      if (action) throw new Error("Unfinished input timing " + action.metric);
      phase = name;
      if (name.startsWith("switch-")) {
        this.expectInput("inputToPresetMs", () => window.shooterMenu?.graphics === name.slice(7) &&
          window.shooterMenu.graphicsPending === false);
      }
      phaseStart = index;
      firstStartMs = undefined;
    },
    get elapsedMs() {
      if (hiddenInCombat) return null;
      return firstStartMs == null ? 0 : last.startMs - firstStartMs;
    },
    drain(final) {
      collectWebGL(final);
      // Keep the open frame until its end timestamp is known.
      return { elapsedMs: this.elapsedMs, frames: frames.splice(0, final ? frames.length : Math.max(0, frames.length - 1)),
        timings: timings.splice(0), longTasks: longTasks.splice(0) };
    },
  };
}
