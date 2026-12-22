// V8 estimates allocation volume from samples, including objects already
// collected. The page session excludes workers and Rust's linear-memory heap.
export function profileWindow(session, phase, kind = "allocations") {
  const cpu = kind === "cpu";
  let active = false;
  let profile;
  async function stop() {
    if (!active) return;
    active = false;
    const result = await session.send(cpu ? "Profiler.stop" : "HeapProfiler.stopSampling");
    profile = result.profile;
  }
  return {
    async enter(name) {
      await stop();
      if (name !== phase) return;
      if (profile) throw new Error(`Repeated ${kind} phase ${phase}`);
      if (cpu) {
        await session.send("Profiler.enable");
        await session.send("Profiler.start");
      } else {
        await session.send("HeapProfiler.startSampling", {
          samplingInterval: 16384, includeObjectsCollectedByMajorGC: true, includeObjectsCollectedByMinorGC: true,
        });
      }
      active = true;
    },
    async finish() {
      await stop();
      if (!profile) throw new Error(`No ${kind} phase ${phase}`);
      return profile;
    },
  };
}

// Chromium often omits the URL for injected scripts. Use the frame
// callback's script ID to label the observer, including its anonymous hooks.
function observerId(nodes) {
  for (const { callFrame, children } of nodes) {
    if (callFrame.functionName === "window.shooterTraceFrame" && callFrame.scriptId !== "0") return callFrame.scriptId;
    if (children && typeof children[0] === "object") {
      const id = observerId(children);
      if (id) return id;
    }
  }
}

function location(callFrame, origin, observer, caller) {
  const { functionName, url, lineNumber, columnNumber } = callFrame;
  const name = functionName || "(anonymous)";
  const path = observer && callFrame.scriptId === observer ? "shooter-harness/observe.js" :
    url.startsWith(origin + "/") ? url.slice(origin.length) : url;
  // CDP gives the function location. Attribute native builtins such as
  // slice to the nearest script caller instead of merging every use.
  return path ? `${name} ${path}:${lineNumber + 1}:${columnNumber + 1}` :
    caller ? `${name} ← ${caller}` : name;
}

export function rankAllocations({ head }, origin, frames) {
  if (!Number.isInteger(frames) || frames < 1) throw new Error("Missing allocation phase frames");
  const observer = observerId([head]);
  const totals = new Map();
  let estimatedBytes = 0;
  function visit({ callFrame, selfSize, children }, caller) {
    const site = location(callFrame, origin, observer, caller);
    if (selfSize > 0) {
      estimatedBytes += selfSize;
      const row = totals.get(site) ?? { site, estimatedBytes: 0, callers: new Map() };
      row.estimatedBytes += selfSize;
      row.callers.set(caller, (row.callers.get(caller) ?? 0) + selfSize);
      totals.set(site, row);
    }
    const script = callFrame.url || (observer && callFrame.scriptId === observer);
    for (const child of children ?? []) visit(child, script ? site : caller);
  }
  visit(head, null);
  if (!estimatedBytes) throw new Error("No allocation samples in this phase");
  const sites = Array.from(totals.values(), ({ site, estimatedBytes: bytes, callers }) => ({
    site, estimatedBytes: bytes, share: bytes / estimatedBytes,
    largestCaller: Array.from(callers).sort((a, b) => b[1] - a[1])[0][0],
  })).sort((a, b) => b.estimatedBytes - a.estimatedBytes || a.site.localeCompare(b.site));
  return { estimatedBytes, estimatedBytesPerFrame: estimatedBytes / frames, sites };
}

// A sample belongs to one executing function. Attribute it to each distinct
// function on the stack as well, even when recursive calls repeat a site.
export function rankCpu({ nodes, samples }, origin) {
  const observer = observerId(nodes);
  const parent = new Map();
  const names = new Map();
  const idle = new Set();
  const counts = new Map();
  for (const { id, callFrame, children } of nodes) {
    if (callFrame.functionName === "(idle)") idle.add(id);
    names.set(id, location(callFrame, origin, observer));
    for (const child of children ?? []) parent.set(child, id);
  }
  let activeSamples = 0;
  for (const id of samples) {
    if (idle.has(id)) continue;
    const leaf = names.get(id);
    activeSamples++;
    const stack = new Set();
    for (let n = id; parent.has(n); n = parent.get(n)) stack.add(names.get(n));
    for (const site of stack) {
      const row = counts.get(site) ?? { site, selfSamples: 0, stackSamples: 0 };
      row.stackSamples++;
      if (site === leaf) row.selfSamples++;
      counts.set(site, row);
    }
  }
  if (!activeSamples) throw new Error("No non-idle CPU samples in this phase");
  const sites = [...counts.values()].sort((a, b) => b.selfSamples - a.selfSamples || b.stackSamples - a.stackSamples);
  return { activeSamples, sites };
}
