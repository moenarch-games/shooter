// Use frame starts on the page's monotonic clock. Draining over USB can take
// several frames, so sample boundaries must be independent of host poll time.
import { stats } from "./metrics.mjs";

export function endurance(rows, seconds) {
  const combat = rows.filter((row) => row.phase === "combat" && Number.isFinite(row.intervalMs));
  const first = combat[0];
  const last = combat.at(-1);
  const durationMs = last && last.startMs + last.intervalMs - first.startMs;
  if (!Number.isFinite(durationMs) || durationMs < seconds * 1000) {
    throw new Error("Incomplete combat interval during endurance run");
  }
  const buckets = new Map();
  for (const frame of combat) {
    const start = Math.floor((frame.startMs - first.startMs) / 60000) * 60;
    if (!buckets.has(start)) buckets.set(start, []);
    buckets.get(start).push(frame);
  }
  const windows = [];
  for (const [startSeconds, samples] of buckets) {
    const intervals = stats(samples.map((f) => f.intervalMs));
    const total = samples.reduce((sum, f) => sum + f.ticks, 0);
    const elapsedMs = intervals.mean * intervals.samples;
    windows.push({
      startSeconds, elapsedMs, frames: samples.length, averageFps: 1000 / intervals.mean,
      ticksPerSecond: total * 1000 / elapsedMs,
      p99Ms: intervals.p99, maxMs: intervals.max,
      cappedFrames: samples.filter((f) => f.capped).length,
      wasmMemoryBytes: samples.at(-1).wasmMemoryBytes,
      jsHeapBytes: stats(samples.map((f) => f.jsHeapBytes))?.p50 ?? null,
    });
  }
  return { durationMs, windows };
}
