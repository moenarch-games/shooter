// Check the exact same Pages build on the page, in the render worker and
// after a worker startup failure. Run under heavy --gpu after build-web.sh.
import assert from "node:assert/strict";
import { mkdir } from "node:fs/promises";
import path from "node:path";
import { chromium } from "playwright";
import { graphicsArgs } from "./performance/browser.mjs";
import { serve } from "./performance/serve.mjs";

const out = process.argv[2] ?? "target/render-worker";
await mkdir(out, { recursive: true });

async function capture(browser, origin, { graphics, map, frames }, mode) {
  const page = await browser.newPage({ viewport: { width: 960, height: 540 } });
  try {
    const errors = [];
    let fallback = false;
    page.on("pageerror", error => errors.push(error.message));
    page.on("console", message => {
      if (message.text().includes("WebGL worker unavailable")) fallback = true;
      if (message.type() === "error") errors.push(message.text());
    });
    await page.addInitScript(({ graphics, mode }) => {
      localStorage.setItem("shooter.graphics", graphics);
      if (mode === "blocked") {
        window.Worker = class extends Worker {
          constructor(url, options) {
            if (String(url).endsWith("/render-worker.js")) throw new DOMException("Test blocked render worker");
            super(url, options);
          }
        };
      }
    }, { graphics, mode });
    const query = new URLSearchParams({ renderer: "webgl2", map, frames });
    if (mode !== "page") query.set("renderWorker", "1");
    await page.goto(origin + "/?" + query);
    await page.waitForFunction(() => window.shooterProfile, null, { timeout: 60000 });
    const result = await page.evaluate(() => ({
      frames: window.shooterProfile.frames,
      worker: document.querySelector("canvas[data-renderer=webgl2]")?.dataset.renderWorker === "true",
      error: document.getElementById("error").textContent,
    }));
    assert.deepEqual(result, { frames, worker: mode === "worker", error: "" });
    assert.equal(fallback, mode === "blocked");
    assert.deepEqual(errors, []);
    // Let the compositor present the last acknowledged draw.
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    return await page.screenshot({ path: path.join(out, `${map}-${mode}.png`) });
  } finally {
    await page.close();
  }
}

const browser = await chromium.launch({ args: graphicsArgs("webgl2", false) });
const server = await serve(path.resolve("web/dist"));
try {
  const origin = "http://127.0.0.1:" + server.address().port;
  for (const scene of [
    { graphics: "potato", map: "drydock", frames: 90 },
    { graphics: "standard", map: "assembly-works", frames: 120 },
  ]) {
    const reference = await capture(browser, origin, scene, "page");
    for (const mode of ["worker", "blocked"]) {
      const actual = await capture(browser, origin, scene, mode);
      assert.ok(reference.equals(actual), `${scene.map} differs on ${mode}. See ${out}`);
      console.log(scene.map, mode, "matches page");
    }
  }
} finally {
  await browser.close();
  server.close();
}
