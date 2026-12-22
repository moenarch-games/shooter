import assert from "node:assert/strict";
import test from "node:test";
import { renderQueue } from "../../web/render-queue.js";

function renderer() {
  const frames = [];
  const queue = renderQueue({
    postMessage({ calls }, transfer) {
      frames.push(structuredClone(calls, { transfer }));
    },
  });
  return { frames, queue };
}

test("WASM subarrays survive memory growth before submission, in original call order", () => {
  const memory = new WebAssembly.Memory({ initial: 1 });
  const input = new Uint8Array(memory.buffer, 5, 3);
  const transform = new Float32Array(memory.buffer, 16, 2);
  const { queue, frames } = renderer();
  input.set([12, 4, 8]);
  transform.set([6.5, 8]);
  queue.upload("textures", input);
  assert.equal(queue.emitter("first"), 0);
  assert.equal(queue.emitter("second"), 1);
  queue.burst(1, 4, transform);
  input.fill(1);
  memory.grow(1);
  const items = new Float32Array(memory.buffer, 40, 1);
  items[0] = 4;
  queue.grade(1, 2, 3);
  queue.draw("changes", new Uint8Array(0), "scene", items, new Uint32Array([10, 20]), 1, true, 3, 0.1);
  assert.equal(items[0], 4);
  items[0] = 9;
  const [calls] = frames;
  assert.deepEqual(calls.map(([name]) => name), ["upload", "add_emitter", "add_emitter", "burst", "grade", "draw"]);
  assert.deepEqual(calls[0][1][1], new Uint8Array([12, 4, 8]));
  assert.equal(calls[0][1][1].buffer.byteLength, 3);
  assert.deepEqual(calls[3][1][2], new Float32Array([6.5, 8]));
  assert.deepEqual(calls[5][1][3], new Float32Array([4]));
});

test("bound the queue, drain the final capture and keep preparation across cancellation", () => {
  const { queue, frames } = renderer();
  assert.equal(queue.busy(true), false);
  assert.equal(queue.standardPending(), true);
  queue.draw();
  assert.equal(queue.busy(true), true);
  assert.equal(queue.busy(false), false);
  queue.draw();
  assert.equal(queue.busy(false), true);
  queue.complete({ ready: false });
  assert.equal(queue.busy(false), false);
  assert.equal(queue.standardPending(), true);
  queue.draw();
  queue.complete({ ready: true });
  assert.equal(queue.standardPending(), false);
  queue.complete({ ready: true });
  assert.equal(queue.busy(true), false);
  assert.deepEqual(frames.map(calls => calls.map(([method]) => method)),
    [["standard_pending", "draw"], ["draw"], ["draw"]]);
});
