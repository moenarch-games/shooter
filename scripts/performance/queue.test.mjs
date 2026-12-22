import assert from "node:assert/strict";
import test from "node:test";
import { runInNewContext } from "node:vm";
import { observe } from "./observe.mjs";

function browser(gpuTiming) {
  const pending = [];
  class GPUQueue {
    submit() {}
    onSubmittedWorkDone() {
      return new Promise((resolve) => pending.push(resolve));
    }
  }
  let now = 0;
  const window = { GPUQueue };
  // Playwright injects the serialized observer before the game's first submission.
  runInNewContext(`(${observe})({ gpuTiming })`, { window, gpuTiming, Worker: class {},
    addEventListener() {}, document: { addEventListener() {} }, performance: { now: () => now },
    PerformanceObserver: { supportedEntryTypes: [] },
  });
  const queue = new GPUQueue();
  function draw(startMs) {
    now = startMs + 3;
    queue.submit();
    queue.submit();
    window.shooterTraceFrame(JSON.stringify({ startMs, rendered: true }));
  }
  return { window, pending, draw, setTime(t) { now = t; } };
}

test("GPU completion samples are bounded, once per frame and can arrive after a drain", async () => {
  const { window, draw, pending, setTime } = browser(true);
  for (let i = 0; i < 10; i++) draw(i * 16);
  assert.equal(pending.length, 4);
  const early = window.shooterTrace.drain(false);
  assert.ok(early.frames.every((f) => f.submits === 2));
  assert.deepEqual([...early.timings], []);
  setTime(200);
  pending.shift()();
  await Promise.resolve();
  draw(208);
  assert.equal(pending.length, 4);
  const late = window.shooterTrace.drain(true);
  assert.equal(late.timings.length, 1);
  assert.equal(late.timings[0].startMs, 0);
  assert.equal(late.timings[0].queueCompletionMs, 197);
});

test("ordinary observations do not request GPU completion callbacks", () => {
  const { pending, draw } = browser(false);
  draw(0);
  assert.equal(pending.length, 0);
});
