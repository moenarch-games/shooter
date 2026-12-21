// Run after scripts/build-web.sh so the tests use the same Three.js as Pages.
import assert from "node:assert/strict";
import test from "node:test";
import * as three from "./dist/three/build/three.module.js";
import { pointLightSlots } from "./dist/webgl.js";

const light = (position, range = 1) => ({
  position, range, color: [1, 0, 0], intensity: 30, radius: 0.05, shadows: null,
});

test("a flash outside the view still illuminates the edge, including after a turn", () => {
  const slots = pointLightSlots(three);
  const camera = new three.PerspectiveCamera(90, 1, 0.1, 100);
  const flashes = [light([0, 0, -5]), light([6, 0, -5]), light([8, 0, -5]), light([0, 0, 4])];
  const visible = () => slots(camera, flashes).filter((l) => l.intensity);
  assert.deepEqual(visible(), flashes.slice(0, 2));
  camera.rotation.y = Math.PI;
  camera.updateMatrixWorld();
  assert.deepEqual(visible(), [flashes[3]]);
});

test("light slots grow in steps and preserve every live light in order", () => {
  const slots = pointLightSlots(three);
  const camera = new three.PerspectiveCamera();
  for (const [count, size] of [[0, 4], [3, 4], [4, 4], [5, 8], [13, 16], [1, 4], [129, 129]]) {
    const lights = Array.from({ length: count }, (_, i) => light([0, 0, -i - 1]));
    const drawn = slots(camera, lights);
    assert.equal(drawn.length, size);
    assert.deepEqual(drawn.slice(0, count), lights);
    for (const extra of drawn.slice(count)) {
      assert.equal(extra.intensity, 0);
      assert.equal(extra.shadows, null);
      assert.ok(extra.range > 0);
    }
  }
});
