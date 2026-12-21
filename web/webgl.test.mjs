// Run after scripts/build-web.sh so the tests use the same Three.js as Pages.
import assert from "node:assert/strict";
import test from "node:test";
import * as three from "./dist/three/build/three.module.js";
import { pointLightSlots, skinBounds } from "./dist/webgl.js";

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
  for (const [count, size] of [[0, 8], [3, 8], [4, 8], [5, 8], [8, 8], [9, 16], [13, 16], [1, 8], [129, 129]]) {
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

// WorldMirror supplies the final palette in detached bones with identity bind matrices.
function mirroredSkin() {
  const geometry = new three.BufferGeometry();
  geometry.setAttribute("position", new three.Float32BufferAttribute([
    -1, 0, 0, 1, 0, 0, 0, 1, 0,
  ], 3));
  geometry.setAttribute("skinIndex", new three.Uint16BufferAttribute([
    0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0,
  ], 4));
  geometry.setAttribute("skinWeight", new three.Float32BufferAttribute([
    1, 0, 0, 0, 1, 0, 0, 0, 0.25, 0.75, 0, 0,
  ], 4));
  geometry.computeBoundingSphere();
  const mesh = new three.SkinnedMesh(geometry);
  mesh.bindMode = three.DetachedBindMode;
  mesh.bind(new three.Skeleton([new three.Bone(), new three.Bone()]), new three.Matrix4());
  mesh.frustumCulled = false;
  return mesh;
}

test("posed bounds enclose each skinned vertex as joints move and scale", () => {
  const update = skinBounds(three);
  const mesh = mirroredSkin();
  const root = new three.Group().add(mesh, new three.Mesh());
  const [left, right] = mesh.skeleton.bones;
  for (const x of [0, 10, -20]) {
    left.matrixWorld.makeTranslation(x, -3, 0);
    right.matrixWorld.makeScale(2, 3, 1).setPosition(-x, 1, 0);
    update(root);
    for (let i = 0; i < mesh.geometry.attributes.position.count; i++) {
      assert.ok(mesh.boundingSphere.containsPoint(mesh.getVertexPosition(i, new three.Vector3())));
    }
  }
});

test("camera and shadow views independently cull the current pose", () => {
  const update = skinBounds(three);
  const mesh = mirroredSkin();
  const root = new three.Group().add(mesh);
  mesh.position.set(20, 0, -5);
  root.updateMatrixWorld();
  const camera = new three.PerspectiveCamera(90, 1, 0.1, 100);
  const shadow = new three.OrthographicCamera(15, 25, 5, -5, 0.1, 100);
  const sees = (view) => new three.Frustum().setFromProjectionMatrix(view.projectionMatrix)
    .intersectsObject(mesh);
  update(root);
  assert.ok(mesh.frustumCulled);
  assert.equal(sees(camera), false);
  assert.equal(sees(shadow), true);
  for (const bone of mesh.skeleton.bones) bone.matrixWorld.makeTranslation(-20, 0, 0);
  update(root);
  assert.equal(sees(camera), true);
  assert.equal(sees(shadow), false);
});
