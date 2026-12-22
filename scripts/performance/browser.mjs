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

// Only count successful frames drawn after the caller observed the new state.
// A long sequence can exceed the timeout while each frame still makes progress.
export async function waitForSoftwareFrames(page, count) {
  let previous = await page.evaluate(() => window.shooterTrace.readyFrames);
  const target = previous + count;
  while (previous < target) {
    const handle = await page.waitForFunction((previous) => {
      const current = window.shooterTrace.readyFrames;
      return current > previous && current;
    }, previous, { polling: 100, timeout: 120_000 });
    try {
      previous = await handle.jsonValue();
    } finally {
      await handle.dispose();
    }
  }
}

// SwiftShader can spend tens of seconds processing one Standard frame. Only
// progress at the WASM frame boundary renews the stall timeout. The published
// game result remains mandatory, with a separate cap for the entire run.
export async function waitForSoftwareProfile(page, frames, now = () => performance.now()) {
  const deadline = now() + 90 * 60_000;
  let previous = 0;
  try {
    for (;;) {
      const remaining = deadline - now();
      if (remaining <= 0) throw new Error("overall deadline exceeded");
      const handle = await page.waitForFunction((previous) => {
        const count = window.shooterTrace?.count;
        return window.shooterProfile ?? (count > previous && count);
      }, previous, { polling: 500, timeout: Math.min(240_000, remaining) });
      try {
        const value = await handle.jsonValue();
        if (typeof value !== "number") return value;
        previous = value;
      } finally {
        await handle.dispose();
      }
    }
  } catch (error) {
    throw new Error(`Software profile at frame ${previous} of ${frames}: ${error.message}`, { cause: error });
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
