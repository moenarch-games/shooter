import assert from "node:assert/strict";
import test from "node:test";
import { hudPainter } from "../../web/webgl.js";

function fixture() {
  const calls = [];
  const canvas = Object.assign(new EventTarget(), { width: 100, height: 50 });
  const ctx = {
    canvas, beginPath() {}, roundRect() {},
    clearRect(...rect) { calls.push(["clear", ...rect]); },
    fillText(text) { calls.push(["text", text]); },
    fill() { calls.push(["fill", this.globalAlpha]); },
  };
  const mirror = { texture(id) { calls.push(["texture", id]); } };
  return { calls, canvas, draw: hudPainter(ctx, mirror) };
}

const glyph = () => new Float32Array([-65, 10, 20, 12, 12, 0, 1, 1, 1, 1]);

test("HUD compares the packed commands even when WASM reuses or replaces the input view", () => {
  const { calls, draw } = fixture();
  const items = glyph();
  draw(items, 100, 50);
  draw(glyph(), 100, 50);
  items[0] = -66;
  draw(items, 100, 50);
  items[0] = 0;
  draw(items, 100, 50);
  items[9] = 0.5;
  draw(items, 100, 50);
  draw(items, 100, 50);
  assert.deepEqual(calls.filter(([kind]) => kind !== "clear"), [
    ["text", "A"], ["text", "B"], ["fill", 1], ["fill", 0.5],
  ]);
  assert.equal(calls.length, 8);
});

test("HUD repaints after resize or restoration and clears removed commands", () => {
  const { calls, canvas, draw } = fixture();
  draw(glyph(), 100, 50);
  draw(glyph(), 200, 80);
  canvas.dispatchEvent(new Event("contextrestored"));
  draw(glyph(), 200, 80);
  draw(new Float32Array(), 200, 80);
  draw(new Float32Array(), 200, 80);
  assert.deepEqual([canvas.width, canvas.height], [200, 80]);
  assert.deepEqual(calls.filter(([kind]) => kind === "clear"), [
    ["clear", 0, 0, 100, 50], ["clear", 0, 0, 200, 80], ["clear", 0, 0, 200, 80], ["clear", 0, 0, 200, 80],
  ]);
});

test("a preview can become available without changing its texture handle", () => {
  const { calls, draw } = fixture();
  const image = glyph();
  image[0] = 3;
  draw(glyph(), 100, 50);
  draw(image, 100, 50);
  draw(image, 100, 50);
  draw(glyph(), 100, 50);
  assert.deepEqual(calls.filter(([kind]) => kind !== "clear"), [
    ["text", "A"], ["texture", 2], ["texture", 2], ["text", "A"],
  ]);
});
