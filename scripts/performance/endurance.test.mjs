import test from "node:test";
import assert from "node:assert/strict";
import { endurance } from "./endurance.mjs";

test("minute windows retain a boundary stall and distinguish lost ticks from frame rate", () => {
  const rows = Array.from({ length: 3600 }, (_, i) => ({
    phase: "combat", startMs: 2000 + i * 1000 / 60, intervalMs: 1000 / 60, ticks: 1,
  }));
  rows.at(-1).intervalMs += 250;
  rows.push({ phase: "combat", startMs: 62250, intervalMs: 50, ticks: 1, capped: true, wasmMemoryBytes: 42 });
  const result = endurance(rows, 60);
  assert.equal(result.durationMs, 60300);
  assert.equal(result.windows.length, 2);
  assert.ok(result.windows[0].maxMs > 250);
  const second = result.windows[1];
  assert.equal(second.startSeconds, 60);
  assert.equal(second.averageFps, 20);
  assert.equal(second.ticksPerSecond, 20);
  assert.equal(second.cappedFrames, 1);
  assert.equal(second.wasmMemoryBytes, 42);
  assert.equal(second.jsHeapBytes, null);
});

test("elapsed time outside gameplay cannot complete a soak", () => {
  const frames = [
    { phase: "join", startMs: 0, intervalMs: 5000 },
    { phase: "combat", startMs: 5000, intervalMs: 10 },
    { phase: "leave", startMs: 5010, intervalMs: 90000 },
  ];
  assert.throws(() => endurance(frames, 1), /Incomplete/);
  assert.throws(() => endurance([], 1), /Incomplete/);
});
