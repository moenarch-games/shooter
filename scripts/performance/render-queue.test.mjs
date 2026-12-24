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
  assert.equal(frames.length, 2);
  const calls = frames.flat();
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

test("texture transfers preserve preceding edits and only draws occupy the frame queue", () => {
  const messages = [];
  const queue = renderQueue({
    postMessage(message, transfer) {
      messages.push(structuredClone(message, { transfer }));
    },
  }, true);
  const texture = new Uint8Array([5, 6, 7]);
  queue.grade(1, 2, 3);
  queue.upload("first", texture);
  assert.equal(messages.length, 1);
  assert.equal(queue.busy(true), false);
  texture.fill(8);
  queue.upload("second", texture);
  assert.equal(messages.length, 2);
  assert.equal(queue.busy(true), false);
  queue.draw("scene", new Uint8Array(9));
  assert.equal(queue.busy(true), true);
  assert.equal(queue.busy(false), false);
  assert.deepEqual(messages.map(m => m.calls.map(([method]) => method)), [["grade", "upload"], ["upload"], ["draw"]]);
  assert.deepEqual(messages.map(m => m.draw), [false, false, true]);
  assert.deepEqual(messages.map(m => m.bytes), [3, 3, 9]);
  assert.deepEqual(messages[0].calls[1][1][1], new Uint8Array([5, 6, 7]));
  assert.deepEqual(messages[1].calls[0][1][1], new Uint8Array([8, 8, 8]));
  queue.complete({ ready: false });
  assert.equal(queue.busy(true), false);
});

test("owned mip levels transfer without a frame slot or a staging copy", () => {
  const messages = [];
  const queue = renderQueue({
    postMessage(message, transfer) {
      messages.push(structuredClone(message, { transfer }));
    },
  }, true);
  const levels = [new Uint8Array(16).fill(5), new Uint8Array(4).fill(7)];
  queue.grade(1, 2, 3);
  queue.importTexture(42, 2, 2, true, levels);
  assert.deepEqual(levels.map(level => level.byteLength), [0, 0]);
  assert.equal(queue.busy(true), false);
  assert.equal(messages[0].bytes, 20);
  assert.deepEqual(messages[0].calls, [
    ["grade", [1, 2, 3]],
    ["import_texture", [42, 2, 2, true, [new Uint8Array(16).fill(5), new Uint8Array(4).fill(7)]]],
  ]);
});
