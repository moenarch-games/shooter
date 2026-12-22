import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { confirmSwiftShader, graphicsArgs } from "./browser.mjs";

test("the Linux profiler and live runner use the same SwiftShader presentation path", () => {
  const scenario = readFileSync(new URL("../../profiles/web-client.yaml", import.meta.url), "utf8");
  const flags = Array.from(scenario.matchAll(/^    - (--\S+)$/gm), (match) => match[1]);
  const args = graphicsArgs("webgpu", true, "linux");
  assert.ok(args.includes("--use-webgpu-adapter=swiftshader"));
  assert.ok(args.includes("--use-vulkan=swiftshader"));
  assert.ok(args.includes("--disable-vulkan-surface"));
  assert.ok(!args.includes("--disable-gpu-compositing"));
  assert.ok(args.includes("--use-angle=vulkan"));
  assert.deepEqual(flags, args);
});

test("hardware, WebGL software and non-Linux WebGPU keep their own backends", () => {
  for (const renderer of ["webgpu", "webgl2"]) {
    const hardware = graphicsArgs(renderer, false, "linux");
    assert.ok(hardware.includes("--use-angle=vulkan"));
    assert.ok(!hardware.some((arg) => arg.includes("swiftshader")));
  }
  const webgl = graphicsArgs("webgl2", true, "linux");
  assert.ok(webgl.includes("--use-angle=swiftshader"));
  assert.ok(!webgl.some((arg) => arg.includes("vulkan")));
  const webgpu = graphicsArgs("webgpu", true, "darwin");
  assert.ok(webgpu.includes("--use-webgpu-adapter=swiftshader"));
  assert.ok(!webgpu.some((arg) => arg.includes("vulkan")));
});

test("the software profiler rejects missing or hardware devices before waiting for a submission", async () => {
  for (const adapter of [undefined, { vendor: "nvidia", architecture: "ampere" }]) {
    await assert.rejects(confirmSwiftShader({ evaluate: async () => adapter }), /Expected SwiftShader/);
  }
  const stalled = {
    evaluate: async () => ({ vendor: "google", architecture: "swiftshader" }),
    waitForFunction: async () => { throw new Error("queue stalled"); },
  };
  await assert.rejects(confirmSwiftShader(stalled), /queue stalled/);
});
