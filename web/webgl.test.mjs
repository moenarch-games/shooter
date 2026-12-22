// Run after scripts/build-web.sh so the tests use the same Three.js as Pages.
import assert from "node:assert/strict";
import test from "node:test";
import * as three from "./dist/three/build/three.module.js";
import * as engine from "./dist/packages/three-lighting/dist/index.js";
import { ParticleEmitter, Spawner } from "./dist/packages/three-lighting/dist/particles.js";
import { pointLightSlots, prepareMatch, skinBounds, stepEmitters } from "./dist/webgl.js";

const light = (position, range = 1) => ({
  position, range, color: [1, 0, 0], intensity: 30, radius: 0.05, shadows: null,
});

test("a flash outside the view still illuminates the edge, including after a turn", () => {
  const slots = pointLightSlots(three);
  const camera = new three.PerspectiveCamera(90, 1, 0.1, 100);
  const flashes = [light([0, 0, -5]), light([6, 0, -5]), light([8, 0, -5]), light([0, 0, 4])];
  const visible = () => slots(camera, flashes, {});
  assert.deepEqual(visible(), flashes.slice(0, 2));
  camera.rotation.y = Math.PI;
  camera.updateMatrixWorld();
  assert.deepEqual(visible(), [flashes[3]]);
});

test("shader capacity covers the first firefight and never pads or drops active lights", () => {
  const slots = pointLightSlots(three);
  const camera = new three.PerspectiveCamera();
  const lighting = {};
  for (const [count, size] of [[0, 16], [1, 16], [8, 16], [9, 16], [16, 16], [17, 32], [64, 64], [65, 128], [129, 129], [0, 16]]) {
    const lights = Array.from({ length: count }, (_, i) => light([0, 0, -i - 1]));
    assert.deepEqual(slots(camera, lights, lighting), lights);
    assert.equal(lighting.pointLightCapacity, size);
  }
});

test("the match warm-up covers tinted and skinned draws without uploading or changing the live lights", () => {
  const gl = {
    TIMEOUT_EXPIRED: 1, SYNC_GPU_COMMANDS_COMPLETE: 2,
    fenceSync: () => ({ busy: true }),
    clientWaitSync(fence, flags, timeout) {
      assert.equal(timeout, 0);
      if (fence.busy) {
        fence.busy = false;
        return this.TIMEOUT_EXPIRED;
      }
      return 0;
    },
    deleteSync() { released++; },
  };
  let released = 0;
  const renderer = { getContext: () => gl, extensions: { has: () => false } };
  const camera = new three.PerspectiveCamera();
  const sun = { shadows: { numCascades: 4 } };
  const sky = {};
  let starts = 0;
  let steps = 0;
  const lighting = {
    sun, sky,
    prepareSteps(target, scene, view, output, width, height, options) {
      starts++;
      assert.equal(target, renderer);
      assert.equal(view, camera);
      assert.deepEqual([output, width, height], [null, undefined, undefined]);
      assert.equal(options.upload, false);
      assert.equal(scene.children.length, 4);
      const [flash, scorch, glow, kit] = scene.children;
      for (const mesh of [flash, scorch, glow]) {
        assert.ok(mesh.isInstancedMesh && mesh.instanceColor && mesh.geometry.attributes.normal);
      }
      assert.equal(flash.material.alphaMode, "blend");
      assert.equal(flash.material.uniforms.baseColorTexture.value, null);
      assert.equal(scorch.material.alphaMode, "blend");
      assert.ok(scorch.material.uniforms.baseColorTexture.value);
      assert.ok(glow.material.uniforms.emissiveTexture.value);
      assert.equal(glow.material.alphaMode, "opaque");
      assert.ok(kit.isSkinnedMesh && kit.material.doubleSided);
      for (const name of ["baseColorTexture", "emissiveTexture", "metallicRoughnessTexture", "normalMapTexture"]) {
        assert.ok(kit.material.uniforms[name].value);
      }
      return { phase: "programs", step() {
        assert.equal(lighting.sun, null);
        assert.equal(lighting.sky, null);
        this.phase = "links";
        return ++steps === 2;
      } };
    },
  };
  const state = { three, engine, renderer, camera, lighting, matchFence: gl.fenceSync() };
  for (const expected of [0, 1, 1, 2]) {
    prepareMatch(state);
    assert.equal(steps, expected);
    assert.equal(lighting.sun, sun);
    assert.equal(lighting.sky, sky);
  }
  assert.equal(starts, 1);
  assert.equal(released, 2);
  assert.equal(state.matchReady, true);
  assert.equal(state.matchJob, null);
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

test("only live emitters stay in the scene after the opening shader warm-up", () => {
  const effects = [0, 0.25].map(depthFade => new ParticleEmitter({
    capacity: 4, depthFade, spawner: Spawner.once(0), active: false, init: [{ kind: "lifetime", value: 0.04 }],
  }));
  const [sparks, smoke] = effects;
  const tick = (steps, warm = false) => stepEmitters(effects, steps, 1 / 60, warm);
  tick(0, true);
  assert.ok(effects.every(e => e.visible));
  tick(0);
  assert.ok(effects.every(e => !e.visible));
  const seed = smoke.seed;
  tick(1);
  assert.notEqual(smoke.seed, seed);
  sparks.burst(2);
  tick(1);
  assert.ok(sparks.visible && !smoke.visible);
  smoke.burst(1);
  tick(0);
  assert.ok(sparks.visible && !smoke.visible);
  tick(2);
  assert.ok(!sparks.visible && smoke.visible);
  assert.equal(smoke.geometry.instanceCount, 1);
  tick(1);
  assert.ok(effects.every(e => !e.visible));
  for (const effect of effects) effect.dispose();
});
