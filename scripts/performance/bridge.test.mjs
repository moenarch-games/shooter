import test from "node:test";
import assert from "node:assert/strict";
import { accumulateMotion } from "../../web/motion.js";
import { beforeFirstUpload, preparePracticeAfterTextures, transcode } from "../../web/textures.js";

test("locked motion sums packets without visiting coalesced events or eating buttons or touch", () => {
  const canvas = {};
  const state = { lookX: 0, lookY: 0, on: false };
  let consumed = 0;
  const event = { pointerType: "mouse", button: -1, target: canvas, movementX: 30, movementY: -10,
    stopImmediatePropagation() { consumed++; }, getCoalescedEvents() { assert.fail("expanded input"); } };
  accumulateMotion(event, canvas, state, 1);
  accumulateMotion({ ...event, movementX: -5 }, canvas, state, 2);
  for (const change of [{ pointerType: "touch" }, { button: 0 }, { button: 2 }, { target: {} }]) {
    accumulateMotion({ ...event, ...change }, canvas, state, 1);
  }
  accumulateMotion(event, null, state, 1);
  state.on = true;
  accumulateMotion(event, canvas, state, 1);
  assert.equal(consumed, 2);
  assert.deepEqual([state.lookX, state.lookY], [20, -30]);
});

test("worker errors release the slot and leave the next kit able to transfer its buffers", async (t) => {
  let active = 0;
  let peak = 0;
  let finishPractice;
  let preparations = 0;
  class Worker {
    constructor() { peak = Math.max(peak, ++active); }
    postMessage(data, transfer) {
      if (data.preparePractice) {
        preparations++;
        finishPractice = () => this.onmessage({ data: { practiceReady: true } });
        return;
      }
      const { inputs } = structuredClone(data, { transfer });
      queueMicrotask(() => {
        if (inputs[0][0] === 0) this.onerror({ message: "failed", preventDefault() {} });
        else this.onmessage({ data: inputs });
      });
    }
    terminate() { active--; }
  }
  const original = globalThis.Worker;
  globalThis.Worker = Worker;
  t.after(() => { globalThis.Worker = original; });
  // Direct hosted starts release the worker without a simulation step.
  await transcode(null, [new Uint8Array([3])]);
  assert.equal(preparations, 0);
  assert.equal(active, 0);
  preparePracticeAfterTextures();
  const inputs = [new Uint8Array([7])];
  await assert.rejects(transcode(null, [new Uint8Array([0])]), /failed/);
  const first = transcode(null, [new Uint8Array([1])]);
  const next = transcode(null, inputs);
  assert.equal((await first)[0][0], 1);
  assert.equal((await next)[0][0], 7);
  assert.equal(inputs[0].byteLength, 0);
  assert.equal(preparations, 1);
  assert.equal(active, 1);
  await beforeFirstUpload();
  finishPractice();
  assert.equal(active, 0);
  assert.equal((await transcode(null, [new Uint8Array([5])]))[0][0], 5);
  assert.equal(preparations, 1);
  assert.equal(peak, 1);
  assert.equal(active, 0);
});

test("a failed practice step leaves decoded textures usable and releases the worker", async (t) => {
  let stopped = 0;
  let attempts = 0;
  const original = globalThis.Worker;
  globalThis.Worker = class {
    postMessage({ inputs }) {
      if (!inputs) {
        attempts++;
        throw new Error("worker unavailable");
      }
      queueMicrotask(() => this.onmessage({ data: inputs }));
    }
    terminate() { stopped++; }
  };
  t.after(() => { globalThis.Worker = original; });
  const warning = t.mock.method(console, "warn", () => {});
  preparePracticeAfterTextures();
  assert.equal((await transcode(null, [new Uint8Array([9])]))[0][0], 9);
  assert.equal(stopped, 1);
  assert.equal((await transcode(null, [new Uint8Array([8])]))[0][0], 8);
  assert.equal(stopped, 2);
  assert.equal(attempts, 1);
  assert.equal(warning.mock.callCount(), 1);
});

test("the latency relay accepts only explicit local WebTransport endpoints", async () => {
  const { connect } = await import("./latency.mjs");
  const url = "https://localhost:4471/shooter/matches/works";
  assert.equal((await connect(url, 0)).url, url);
  for (const unsafe of ["https://example.org:4471", "http://localhost:4471", "https://localhost"]) {
    await assert.rejects(connect(unsafe, 35), /loopback/);
  }
});
