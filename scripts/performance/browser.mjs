// Linux Chromium needs a Vulkan-backed display path to present the WebGPU
// swap chain. A SwiftShader adapter alone can lose the device on the first draw.
export function graphicsArgs(renderer, software, platform = process.platform) {
  const args = ["--enable-unsafe-webgpu", "--disable-gpu-watchdog"];
  // The Vulkan feature makes headless Chromium composite in software. It then
  // reads every WebGL frame back on the page's main thread. ANGLE reaches the
  // same Vulkan driver without the feature.
  if (!software && renderer === "webgl2") {
    return [...args, "--use-angle=vulkan", "--ignore-gpu-blocklist", "--enable-gpu-rasterization"];
  }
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
  await waitForFirstQueue(page);
}

export async function waitForFirstQueue(page) {
  const ready = await page.waitForFunction(() => window.shooterTrace.gpuReady, null,
    { polling: 100, timeout: 120000 });
  await ready.dispose();
}

// A new successful draw with both kits ready renews the stall timeout.
// A pending preset can span many software frames as the browser compiles
// several batches of pipelines. Keep a separate cap even if draws continue.
async function waitForDraw(page, previous, timeout, preset) {
  const handle = await page.waitForFunction(({ previous, preset }) => {
    const current = window.shooterTrace.readyFrames;
    const menu = window.shooterMenu;
    if (preset && menu?.graphics === preset && menu.graphicsPending === false) return true;
    return current > previous && current;
  }, { previous, preset }, { polling: 100, timeout });
  try {
    return await handle.jsonValue();
  } finally {
    await handle.dispose();
  }
}

export async function waitForSoftwareFrames(page, count) {
  let previous = await page.evaluate(() => window.shooterTrace.readyFrames);
  const target = previous + count;
  while (previous < target) previous = await waitForDraw(page, previous, 120_000);
}

export async function waitForSoftwarePreset(page, name, now = () => performance.now()) {
  const deadline = now() + 20 * 60_000;
  let previous = 0;
  try {
    for (;;) {
      const remaining = deadline - now();
      if (remaining <= 0) throw new Error("overall deadline exceeded");
      const result = await waitForDraw(page, previous, Math.min(120_000, remaining), name);
      if (result === true) return;
      previous = result;
    }
  } catch (error) {
    throw new Error(`Switch to ${name} at rendered frame ${previous}: ${error.message}`, { cause: error });
  }
}

// A throttled battle can take more than 30 seconds in total. Only a new
// WASM frame renews the stall timeout. Require the game's final result
// before the overall deadline, even after the last callback.
export async function waitForProfile(page, frames, { swiftshader = false, now = () => performance.now() } = {}) {
  const stall = swiftshader ? 240_000 : 30_000;
  const deadline = now() + (swiftshader ? 90 : 10) * 60_000;
  let previous = 0;
  try {
    for (;;) {
      const remaining = deadline - now();
      if (remaining <= 0) throw new Error("overall deadline exceeded");
      const handle = await page.waitForFunction((previous) => {
        const count = window.shooterTrace?.count;
        return window.shooterProfile ?? (count > previous && count);
      }, previous, { polling: 500, timeout: Math.min(stall, remaining) });
      try {
        const value = await handle.jsonValue();
        if (typeof value !== "number") return value;
        previous = value;
      } finally {
        await handle.dispose();
      }
    }
  } catch (error) {
    throw new Error(`Profile at frame ${previous} of ${frames}: ${error.message}`, { cause: error });
  }
}

// Let the compositor finish a screenshot without submitting more game frames
// behind it. Installed only in the functional software menu test. Preserve the
// original request IDs so cancellation still works while a callback is held.
export function installCaptureHold() {
  const request = window.requestAnimationFrame.bind(window);
  const cancel = window.cancelAnimationFrame.bind(window);
  const deferred = new Map();
  let holding = false;
  window.requestAnimationFrame = (draw) => {
    const id = request((time) => {
      if (holding) deferred.set(id, draw);
      else draw(time);
    });
    return id;
  };
  window.cancelAnimationFrame = (id) => {
    if (!deferred.delete(id)) cancel(id);
  };
  window.holdForCapture = (hold) => {
    holding = hold;
    if (!hold && deferred.size) {
      request((time) => {
        if (holding) return;
        for (const [id, draw] of deferred) {
          deferred.delete(id);
          draw(time);
        }
      });
    }
  };
}

export async function softwareScreenshot(page, path) {
  await page.evaluate((hold) => window.holdForCapture(hold), true);
  try {
    await page.screenshot({ path, timeout: 300_000 });
  } finally {
    await page.evaluate((hold) => window.holdForCapture(hold), false);
  }
}
