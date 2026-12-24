// Exercise the shipped JS/WASM loader and its error path with real release kits.
import assert from "node:assert/strict";
import { stat } from "node:fs/promises";
import path from "node:path";
import { chromium } from "playwright";
import { graphicsArgs } from "./browser.mjs";
import { serve } from "./serve.mjs";

const root = path.resolve("web/dist");
const kits = ["robot", "weapon", "locomotion", "arena"];
const size = async (kit) => (await stat(path.join(root, kit + "-kit/kit.tar"))).size;
const archives = await Promise.all(kits.map(size));
// Fetched once the game draws, so its digest may come after the checks.
const sounds = await size("sound");
const browser = await chromium.launch({ args: graphicsArgs("webgpu", false) });
const server = await serve(root);
try {
  for (const mode of ["normal", "short-mip", "unavailable", "reject", "wrong-archive", "wrong-file", "corrupt"]) {
    const page = await browser.newPage();
    try {
      if (mode === "corrupt") {
        await page.route("**/arena-kit/kit.tar", async (route) => {
          const response = await route.fetch();
          const body = await response.body();
          body[body.length - 1] ^= 1;
          await route.fulfill({ response, body });
        });
      }
      await page.addInitScript(({ mode, archives, sounds }) => {
        if (mode === "short-mip") {
          window.Worker = class extends Worker {
            constructor(url, options) {
              super(url, options);
              if (!String(url).endsWith("/texture-worker.js")) return;
              this.addEventListener("message", ({ data }) => {
                if (!Array.isArray(data)) return;
                // Truncate the last level of one fighter map, leaving the
                // other worker results and the pinned inputs intact.
                if (data.length === 12) data[0][data[0].length - 1] = new Uint8Array(3);
              });
            }
          };
          window.imports = 0;
          window.shooterTrace = { webglFrame: (frame) => { window.imports += frame.importedTextures; } };
          window.shooterTraceFrame = (json) => {
            const frame = JSON.parse(json);
            if (frame.ok && frame.rendered && frame.assetsReady) window.ready = true;
          };
        }
        if (mode === "unavailable") {
          Object.defineProperty(crypto, "subtle", { value: undefined });
          return;
        }
        const digest = crypto.subtle.digest.bind(crypto.subtle);
        window.sizes = [];
        crypto.subtle.digest = async (algorithm, bytes) => {
          if (algorithm !== "SHA-256") return digest(algorithm, bytes);
          window.sizes.push(bytes.byteLength);
          if (mode === "reject") throw new Error("test blocked Web Crypto");
          const archive = bytes.byteLength === sounds || archives.includes(bytes.byteLength);
          if ((mode === "wrong-archive" && archive) || (mode === "wrong-file" && !archive)) {
            return new ArrayBuffer(32);
          }
          return digest(algorithm, bytes);
        };
      }, { mode, archives, sounds });
      const logs = [];
      page.on("console", (message) => logs.push(message.text()));
      const result = page.waitForEvent("console", (message) => mode.startsWith("wrong-") || mode === "corrupt"
        ? message.text().includes("has SHA-256")
        : logs.filter((line) => line.startsWith("robot kits:")).length === 2);
      const query = mode === "short-mip" ? "?renderer=webgl2" : "";
      await page.goto(`http://127.0.0.1:${server.address().port}/${query}`);
      const message = (await result).text();
      if (mode === "corrupt") {
        assert.match(message, /arena-kit\/kit\.tar has SHA-256 [a-f0-9]{64}, pinned/);
      } else if (mode.startsWith("wrong-")) {
        assert.match(message, /has SHA-256 0{64}, pinned/);
        assert.equal(message.includes("/kit.tar"), mode === "wrong-archive");
      } else if (mode !== "unavailable") {
        const sizes = await page.evaluate(() => window.sizes);
        for (const size of archives) assert.ok(sizes.includes(size), `missing archive digest for ${size} bytes`);
        assert.ok(sizes.some((size) => size !== sounds && !archives.includes(size)), "expected individual file digests");
        assert.ok(!logs.some((line) => line.includes("has SHA-256")));
      }
      if (mode === "short-mip") {
        await page.waitForFunction(() => window.ready);
        // 16 decoded maps minus two weathered in Rust and one local retry.
        assert.equal(await page.evaluate(() => window.imports), 13);
      }
      console.log("Kit validation passed", mode);
    } finally {
      await page.close();
    }
  }
} finally {
  server.close();
  await browser.close();
}
