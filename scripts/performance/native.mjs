// Parse the client log after exit so asynchronous GPU samples can arrive in
// either order. The same analysis works for live play and --frames captures.
import { readFile, writeFile } from "node:fs/promises";
import { parseArgs } from "node:util";
import { budgets, analyze } from "./metrics.mjs";

const { values, positionals: [log, output] } = parseArgs({ allowPositionals: true, options: {
  graphics: { type: "string", default: "standard" }, frames: { type: "string" },
} });
if (!log || !output || !Object.hasOwn(budgets, values.graphics)) {
  throw new Error("native.mjs [--frames N] [--graphics standard|balanced|potato] LOG OUTPUT");
}
const frames = [];
const timings = new Map();
for (const line of (await readFile(log, "utf8")).split("\n")) {
  if (line.startsWith("shooter-gpu ")) {
    const row = JSON.parse(line.slice("shooter-gpu ".length));
    timings.set(row.startMs, row);
  } else if (line.startsWith("shooter-frame ")) {
    const row = JSON.parse(line.slice("shooter-frame ".length));
    const previous = frames.at(-1);
    if (previous) previous.intervalMs = row.startMs - previous.startMs;
    const phase = values.frames ? (frames.length < 60 ? "startup" : "scripted") : "live";
    frames.push({ index: frames.length, phase, ...row });
  }
}
if (values.frames && (frames.length !== Number(values.frames) || frames.some((row) => row.ticks !== 1))) {
  throw new Error("Invalid scripted cadence");
}
for (const row of frames) Object.assign(row, timings.get(row.startMs));
const summary = analyze(frames, { renderer: "native", graphics: values.graphics, scenario: "native" });
await writeFile(output, JSON.stringify({ summary, frames }));
console.log("Native frames", frames.length, "GPU samples", summary.all.gpuMs?.samples ?? 0, "budget misses", summary.misses);
