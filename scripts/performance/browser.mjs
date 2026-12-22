// Linux Chromium needs a Vulkan-backed display path to present the WebGPU
// swap chain. A SwiftShader adapter alone can lose the device on the first draw.
export function graphicsArgs(renderer, software, platform = process.platform) {
  const args = ["--enable-unsafe-webgpu", "--disable-gpu-watchdog"];
  if (!software) return [...args, "--enable-features=Vulkan", "--use-angle=vulkan"];
  if (renderer === "webgl2") return [...args, "--use-angle=swiftshader"];
  args.push("--use-webgpu-adapter=swiftshader");
  if (platform === "linux") {
    // Headless Chromium has no native display surface. Keep compositing on
    // so the WebGPU canvas is readable after the queue finishes.
    args.push("--enable-features=Vulkan", "--use-angle=vulkan", "--use-vulkan=swiftshader", "--disable-vulkan-surface");
  }
  return args;
}

// A software queue can accept many submissions before the first frame finishes.
// Check the adapter used by the game and catch fallback before waiting on WebGPU.
export async function confirmSwiftShader(page) {
  const adapter = await page.evaluate(() => window.shooterTrace.adapter);
  if (!adapter || !/swiftshader/i.test([adapter.vendor, adapter.architecture, adapter.description].join(" "))) {
    throw new Error(`Expected SwiftShader WebGPU, got ${JSON.stringify(adapter)}`);
  }
  const ready = await page.waitForFunction(() => window.shooterTrace.gpuReady, null,
    { polling: 100, timeout: 120000 });
  await ready.dispose();
}
