// Serialized into the test page before wasm-bindgen runs. Only synchronous
// execution inside a binding is measured. A returned promise ends the call.
export function installBoundary(origin) {
  if (origin && location.origin !== origin) return;
  let active;
  let since;
  let frame;
  function reset() {
    frame = { wasmExports: 0, jsImportMs: 0, wasmExportMs: 0, decodedUtf8Bytes: 0,
      u8SetIntoWasmBytes: 0, u8SetFromWasmBytes: 0, utf8Ms: 0, u8SetIntoWasmMs: 0, u8SetFromWasmMs: 0,
      importJsonMs: 0, bindings: Object.create(null), mappedCopies: Object.create(null),
      bufferTransfers: Object.create(null) };
  }
  reset();

  function charge(now) {
    if (!active) return;
    const elapsed = now - since;
    frame[active.time] += elapsed;
    // The frame callback itself can split an open JS → WASM → JS stack.
    const entry = frame.bindings[active.key] ??= { calls: 0, selfMs: 0 };
    entry.selfMs += elapsed;
  }

  function wrap(direction, name, fn) {
    const binding = { key: direction + " " + name, time: direction === "import" ? "jsImportMs" : "wasmExportMs" };
    return function (...args) {
      const parent = active;
      charge(performance.now());
      active = binding;
      if (direction === "export") frame.wasmExports++;
      const entry = frame.bindings[binding.key] ??= { calls: 0, selfMs: 0 };
      entry.calls++;
      since = performance.now();
      try {
        return fn.apply(this, args);
      } finally {
        charge(performance.now());
        active = parent;
        since = performance.now();
      }
    };
  }

  const memories = new Set();
  function inWasm(view) {
    const buffer = view?.buffer ?? view;
    for (const memory of memories) if (memory.buffer === buffer) return true;
    return false;
  }
  // These are specific, observable operations. A view of WASM memory is
  // not in itself a copy. Check the current buffer after every memory growth.
  function bytes(field, size) {
    frame[field] += size;
    if (active) {
      const entry = frame.bindings[active.key] ??= { calls: 0, selfMs: 0 };
      entry[field] = (entry[field] ?? 0) + size;
    }
  }
  const decode = TextDecoder.prototype.decode;
  TextDecoder.prototype.decode = function (input, ...args) {
    if (!inWasm(input) || this.encoding !== "utf-8") return decode.call(this, input, ...args);
    const start = performance.now();
    const result = decode.call(this, input, ...args);
    frame.utf8Ms += performance.now() - start;
    bytes("decodedUtf8Bytes", input.byteLength);
    return result;
  };
  // Attribute copies involving mapped WebGPU ranges without retaining them.
  const mapped = new WeakMap();
  function copies(label) {
    return frame.mappedCopies[label] ??= { ranges: 0, mappedBytes: 0, fullWrites: 0, intoWasm: 0, fromWasm: 0 };
  }
  const gpu = window.GPUBuffer?.prototype;
  if (gpu?.getMappedRange) {
    const range = gpu.getMappedRange;
    gpu.getMappedRange = function (...args) {
      const buffer = range.apply(this, args);
      const label = this.label || "(unlabelled)";
      mapped.set(buffer, { label, filled: false });
      const copy = copies(label);
      copy.ranges++;
      copy.mappedBytes += buffer.byteLength;
      return buffer;
    };
  }
  const set = Uint8Array.prototype.set;
  Uint8Array.prototype.set = function (input, ...args) {
    if (!ArrayBuffer.isView(input)) return set.call(this, input, ...args);
    const into = inWasm(this);
    if (into === inWasm(input)) return set.call(this, input, ...args);
    const start = performance.now();
    const result = set.call(this, input, ...args);
    frame[into ? "u8SetIntoWasmMs" : "u8SetFromWasmMs"] += performance.now() - start;
    bytes(into ? "u8SetIntoWasmBytes" : "u8SetFromWasmBytes", input.length);
    const range = mapped.get(into ? input.buffer : this.buffer);
    if (range) {
      const copy = copies(range.label);
      copy[into ? "intoWasm" : "fromWasm"] += input.length;
      // Count distinct mappings. Writing one twice cannot cover a missed range.
      if (!into && !range.filled && input.length === this.buffer.byteLength) {
        range.filled = true;
        copy.fullWrites++;
      }
    }
    return result;
  };

  function destination(buffer) {
    return frame.bufferTransfers[buffer.label || "(unlabelled)"] ??=
      { writes: 0, writeBytes: 0, fromWasm: 0, copies: 0, copyBytes: 0 };
  }

  const parse = JSON.parse;
  JSON.parse = function (...args) {
    if (active?.time !== "jsImportMs") return parse(...args);
    const start = performance.now();
    const value = parse(...args);
    frame.importJsonMs += performance.now() - start;
    return value;
  };

  window.shooterBoundary = {
    parseFrame: parse,
    copyBuffer(buffer, size) {
      const transfer = destination(buffer);
      transfer.copies++;
      transfer.copyBytes += size;
    },
    writeBuffer(buffer, data, size) {
      const transfer = destination(buffer);
      transfer.writes++;
      transfer.writeBytes += size;
      if (inWasm(data)) transfer.fromWasm += size;
    },
    wrap,
    observeExports(instance) {
      const exports = { ...instance.exports };
      if (!exports.memory || memories.has(exports.memory)) return;
      memories.add(exports.memory);
      for (const [name, fn] of Object.entries(exports)) {
        if (typeof fn === "function") exports[name] = wrap("export", name, fn);
      }
      // The WebAssembly exports object is immutable. Give the JS loader a
      // facade on this instance only, retaining the actual memory and tables.
      Object.defineProperty(instance, "exports", { value: Object.freeze(exports) });
    },
    finishFrame() {
      charge(performance.now());
      const result = frame;
      reset();
      since = performance.now();
      return result;
    },
  };
}

export function summarizeBindings(rows) {
  const totals = new Map();
  for (const row of rows) {
    const counts = { import: 0, export: 0 };
    const times = { import: 0, export: 0 };
    for (const [key, { calls, selfMs }] of Object.entries(row.bindings ?? {})) {
      const direction = key.split(" ", 1)[0];
      if (!Object.hasOwn(counts, direction) || !Number.isSafeInteger(calls) || calls < 0 ||
          !Number.isFinite(selfMs) || selfMs < 0) throw new Error(`Invalid binding ${key}`);
      counts[direction] += calls;
      times[direction] += selfMs;
      const total = totals.get(key) ?? { calls: 0, selfMs: 0 };
      total.calls += calls;
      total.selfMs += selfMs;
      for (const field of ["decodedUtf8Bytes", "u8SetIntoWasmBytes", "u8SetFromWasmBytes"]) {
        const size = row.bindings[key][field];
        if (size) total[field] = (total[field] ?? 0) + size;
      }
      totals.set(key, total);
    }
    if (!counts.import || counts.import !== row.wasmImports || counts.export !== row.wasmExports ||
        !(Math.abs(times.import - row.jsImportMs) < 1e-6) || !(Math.abs(times.export - row.wasmExportMs) < 1e-6)) {
      throw new Error(`Missing or inconsistent WASM boundary observations in frame ${row.index}`);
    }
  }
  return Object.fromEntries([...totals].sort((a, b) => b[1].selfMs - a[1].selfMs));
}

export function summarizeMappedCopies(rows) {
  const totals = new Map();
  for (const row of rows) {
    for (const [label, copy] of Object.entries(row.mappedCopies)) {
      const total = totals.get(label) ?? { ranges: 0, mappedBytes: 0, fullWrites: 0, intoWasm: 0, fromWasm: 0 };
      for (const field of Object.keys(total)) {
        const value = copy[field];
        if (!Number.isSafeInteger(value) || value < 0) throw new Error(`Invalid ${label} ${field} in frame ${row.index}`);
        total[field] += value;
      }
      totals.set(label, total);
    }
  }
  return Object.fromEntries(totals);
}

// render-engine fills these write-only WebGPU mappings synchronously from WASM.
// Other mappings (including timestamp readbacks) can legitimately flow either way.
export const stagingLabel = "staged buffer writes";

export function verifyStaging(copies) {
  const staging = copies[stagingLabel];
  if (!staging?.mappedBytes || !staging.ranges || staging.intoWasm !== 0 ||
      staging.ranges !== staging.fullWrites || staging.mappedBytes !== staging.fromWasm) {
    throw new Error(`Expected one full upload and no reads per range for ${stagingLabel}, observed ${JSON.stringify(staging)}`);
  }
}
