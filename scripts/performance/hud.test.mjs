import assert from "node:assert/strict";
import test from "node:test";
import { hudPainter } from "../../web/webgl.js";

function fixture() {
  const calls = [];
  const canvas = Object.assign(new EventTarget(), { width: 100, height: 50 });
  const ctx = {
    canvas, beginPath() {}, roundRect() {}, save() {}, clip() {}, restore() {},
    drawImage(image) { calls.push(["image", image.pixel]); },
    clearRect(...rect) { calls.push(["clear", ...rect]); },
    fillText(text) { calls.push(["text", text]); },
    fill() { calls.push(["fill", this.globalAlpha]); },
  };
  const mirror = { texture(id) { calls.push(["texture", id]); } };
  return { calls, canvas, ctx, mirror, draw: hudPainter(ctx, mirror) };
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
  draw(new Float32Array(), 100, 50, image.length, 0);
  draw(glyph(), 100, 50);
  assert.deepEqual(calls.filter(([kind]) => kind !== "clear"), [
    ["text", "A"], ["texture", 2], ["texture", 2], ["text", "A"],
  ]);
});

test("HUD retains both sides of an edit through insertions, removals and a resize", () => {
  const { calls, canvas, draw } = fixture();
  const letter = (tag) => Float32Array.of(-tag, ...glyph().subarray(1));
  const empty = new Float32Array();
  const paint = (patch, prefix, suffix, width = 100) => {
    calls.length = 0;
    draw(patch, width, 50, prefix, suffix);
    return calls.filter(([kind]) => kind === "text").map(([, text]) => text).join("");
  };
  const initial = Float32Array.of(...letter(65), ...letter(67));
  assert.equal(paint(initial, 0, 0), "AC");
  initial.fill(0); // WASM is free to reuse the whole slice.
  assert.equal(paint(letter(66), 10, 10), "ABC");
  assert.equal(paint(Float32Array.of(-68), 10, 19), "ADC");
  assert.equal(paint(empty, 10, 10), "AC");
  assert.equal(paint(empty, 20, 0), "");
  assert.equal(calls.length, 0);
  assert.equal(paint(empty, 20, 0, 200), "AC");
  canvas.dispatchEvent(new Event("contextrestored"));
  assert.equal(paint(empty, 20, 0, 200), "AC");
  assert.equal(paint(empty, 0, 0, 200), "");
  assert.deepEqual(calls, [["clear", 0, 0, 200, 50]]);
});

test("unchanged HUD patches still follow preview loading, edits, replacement and removal", (t) => {
  const { calls, mirror, draw } = fixture();
  const original = { OffscreenCanvas: globalThis.OffscreenCanvas, ImageData: globalThis.ImageData };
  t.after(() => Object.assign(globalThis, original));
  const uploads = [];
  globalThis.ImageData = class {
    constructor(data) {
      assert.ok(data instanceof Uint8ClampedArray);
      assert.equal(data.length, 4);
      this.data = data;
    }
  };
  globalThis.OffscreenCanvas = class {
    getContext() { return this; }
    putImageData({ data }) { uploads.push(data.buffer); this.pixel = data[0]; }
  };
  const make = pixel => ({ version: 1, image: { width: 1, height: 1,
    data: new Uint8Array([0, pixel, 0, 0, 255, 0]).subarray(1, 5) } });
  const first = make(10);
  const second = make(20);
  const textures = new Map([[0, first]]);
  mirror.texture = id => textures.get(id);
  const commands = Float32Array.of(...glyph(), ...glyph());
  commands[0] = 1;
  commands[10] = 2;
  const unchanged = () => draw(new Float32Array(), 100, 50, commands.length);
  draw(commands, 100, 50);
  unchanged();
  textures.set(1, second);
  unchanged();
  draw(commands, 100, 50);
  first.image.data[0] = 30;
  first.version++;
  unchanged();
  const replacement = make(40);
  textures.set(1, replacement);
  unchanged();
  textures.delete(0);
  unchanged();
  unchanged();
  assert.deepEqual(calls.filter(([kind]) => kind === "image").map(([, pixel]) => pixel),
    [10, 10, 20, 30, 20, 30, 40, 40]);
  assert.equal(uploads.length, 4);
  assert.equal(uploads[0], first.image.data.buffer);
  assert.equal(uploads[3], replacement.image.data.buffer);
});

test("HUD glyph runs share paint state until the colour or opacity changes", () => {
  const { ctx, draw } = fixture();
  const colours = [];
  const alphas = [];
  Object.defineProperty(ctx, "fillStyle", { set(value) { colours.push(value); } });
  Object.defineProperty(ctx, "globalAlpha", { set(value) { alphas.push(value); } });
  const items = Float32Array.of(...glyph(), ...glyph(), ...glyph(), ...glyph());
  items[26] = items[36] = 0;
  items[39] = 0.5;
  draw(items, 100, 50);
  assert.deepEqual(colours, ["rgb(255,255,255)", "rgb(0,255,255)"]);
  assert.deepEqual(alphas, [1, 0.5]);
});
