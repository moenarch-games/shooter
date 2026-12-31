// The Robot Workshop's cold and warm entry in a real browser (shooter#180): serves web/dist on
// loopback, opens the main menu in headless Chromium at 1280x720 and enters the Workshop from it
// ENTRIES times (the first is cold: its builder, part previews and bench drawn for the first
// time; the rest warm), going Back to the menu between them. For each entry it reports the time
// from the click to the first animation frame on which the builder's readout
// (`window.shooterBuilder`) has its sockets, and the animation-frame intervals of the next
// second (p50 / p95 / max), and screenshots the opened Workshop into OUT. Page time only: no
// GPU timing (the page has no timestamp queries). Checks that startup preloads the wasm and
// kit archives once each and records their transfer timings alongside the Workshop results.
//
// Usage (after scripts/build-web.sh): node scripts/workshop-web.mjs OUT [ENTRIES]
// e.g. node scripts/workshop-web.mjs docs/captures/180 3
// SHOOTER_MENU_RENDERER=webgl2 runs the WebGL 2 renderer (`?renderer=webgl2`). It exits non-zero
// when a step does not do what it should.
import { createServer } from "node:http";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { chromium } from "playwright";

const root = path.resolve("web/dist");
const types = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".wasm": "application/wasm",
};

function serve() {
  const server = createServer(async (request, response) => {
    const name = new URL(request.url ?? "/", "http://localhost").pathname;
    const file = path.join(root, name === "/" ? "index.html" : name);
    if (!file.startsWith(root + path.sep)) {
      response.writeHead(403).end();
      return;
    }
    try {
      const body = await readFile(file);
      response.writeHead(200, {
        "content-type": types[path.extname(file)] ?? "application/octet-stream",
      });
      response.end(body);
    } catch {
      response.writeHead(404).end();
    }
  });
  return new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => resolve(server));
  });
}

const [out, count = "3"] = process.argv.slice(2);
const entries = Number.parseInt(count, 10);
if (!out || !(entries > 0)) {
  console.error("usage: node scripts/workshop-web.mjs OUT [ENTRIES]");
  process.exit(2);
}
await readFile(path.join(root, "shooter_client_bg.wasm")).catch(() => {
  console.error("web/dist has no wasm build: run scripts/build-web.sh first");
  process.exit(2);
});
await mkdir(out, { recursive: true });

const browser = await chromium.launch({
  args: [
    "--enable-unsafe-webgpu",
    "--disable-gpu-watchdog",
    "--enable-features=Vulkan",
    "--use-angle=vulkan",
  ],
});
const server = await serve();
const { port } = server.address();
const page = await browser.newPage({ viewport: { width: 1280, height: 720 } });

function fail(what, state) {
  throw new Error(`${what}\n${state ? JSON.stringify({ ...state, targets: undefined }) : ""}`);
}

const read = () => page.evaluate(() => Reflect.get(window, "shooterMenu") ?? null);

async function until(ready, what) {
  const deadline = Date.now() + 30_000;
  let state = await read();
  while (!(state && ready(state))) {
    if (Date.now() > deadline) fail(`timed out: ${what}`, state);
    await page.waitForTimeout(50);
    state = await read();
  }
  return state;
}

/** Clicks the item called `name` of `targets` (positions in the window's device pixels). */
async function click(targets, name) {
  const target = targets.find((item) => item.name === name);
  if (!target) fail(`no ${name} to click`);
  const ratio = await page.evaluate(() => devicePixelRatio);
  const [x, y] = target.at.map((value) => value / ratio);
  await page.mouse.move(x, y, { steps: 3 });
  await page.mouse.down();
  await page.mouse.up();
}

const percentile = (sorted, p) => sorted[Math.min(sorted.length - 1, Math.floor(p * sorted.length))];
const round = (value) => Math.round(value * 10) / 10;

const results = [];
try {
  const renderer = process.env.SHOOTER_MENU_RENDERER;
  await page.goto(`http://127.0.0.1:${port}/${renderer ? `?renderer=${renderer}` : ""}`, {
    waitUntil: "load",
  });
  let state = await until((s) => s.screen === "Main", "the main menu");
  // The arena and robot kits in, the live view drawn (as scripts/menu-web.mjs).
  await page.waitForTimeout(2_500);
  // Check real transfers, including preload reuse. A credentials mismatch downloads twice.
  const startup = await page.evaluate(() =>
    performance.getEntriesByType("resource")
      .filter(({ name }) => /(?:\.wasm|\/kit\.tar)$/.test(name))
      .map(({ name, initiatorType, startTime, responseEnd }) => ({
        file: new URL(name).pathname, initiatorType, startTime, responseEnd,
      })),
  );
  console.log("Startup transfers (ms from navigation)", startup);
  const expected = [
    "/shooter_client_bg.wasm",
    ...["arena", "robot", "weapons", "locomotion"].map((kit) => `/kits/${kit}.kit.tar`),
  ];
  for (const file of expected) {
    const requests = startup.filter((entry) => entry.file === file);
    if (requests.length !== 1 || requests[0].initiatorType !== "link") {
      fail(`Expected one preloaded transfer of ${file}`, requests);
    }
  }
  for (let entry = 0; entry < entries; entry += 1) {
    // Watch from before the click: the first frame with the builder's sockets, then a second of
    // frame intervals.
    const watch = page.evaluate(
      () =>
        new Promise((done) => {
          const start = performance.now();
          let opened = null;
          const frames = [];
          const step = (now) => {
            if (opened === null) {
              const bench = Reflect.get(window, "shooterBuilder");
              if (bench?.sockets?.length > 0) opened = now;
            } else {
              frames.push(now);
            }
            if (opened !== null && now - opened >= 1_000) {
              done({ entry: opened - start, frames });
            } else if (now - start > 30_000) {
              done({ entry: null, frames });
            } else {
              requestAnimationFrame(step);
            }
          };
          requestAnimationFrame(step);
        }),
    );
    state = await until((s) => s.screen === "Main", "the main menu");
    await click(state.targets, "Workshop");
    const { entry: entryMs, frames } = await watch;
    if (entryMs === null) {
      await page.screenshot({ path: path.join(out, "browser-workshop-failed.png") });
      fail(`entry ${entry + 1}: the Workshop did not open`, await read());
    }
    const gaps = frames
      .slice(1)
      .map((now, at) => now - frames[at])
      .sort((a, b) => a - b);
    const result = {
      entry: entry + 1,
      kind: entry === 0 ? "cold" : "warm",
      entryMs: round(entryMs),
      frames: gaps.length,
      frameMs: {
        p50: round(percentile(gaps, 0.5)),
        p95: round(percentile(gaps, 0.95)),
        max: round(gaps[gaps.length - 1] ?? 0),
      },
    };
    results.push(result);
    console.log(
      `${result.kind} entry ${result.entry}: ${result.entryMs} ms to the builder; next second ${result.frames} frames, p50 ${result.frameMs.p50} p95 ${result.frameMs.p95} max ${result.frameMs.max} ms`,
    );
    await page.screenshot({ path: path.join(out, `browser-workshop-${result.kind}-${result.entry}.png`) });
    const bench = await page.evaluate(() => Reflect.get(window, "shooterBuilder"));
    await click(bench.targets, "Back");
    state = await until((s) => s.screen === "Main", "Back to the main menu");
    await page.waitForTimeout(500);
  }
  const adapter = await page.evaluate(async () => {
    const info = (await navigator.gpu?.requestAdapter())?.info;
    return info ? `${info.vendor} ${info.architecture} ${info.description}`.trim() : "no WebGPU";
  });
  await writeFile(
    path.join(out, `workshop-${renderer ?? "webgpu"}.json`),
    `${JSON.stringify({ renderer: renderer ?? "webgpu", adapter, startup, results }, null, 2)}\n`,
  );
} finally {
  await browser.close();
  server.close();
  server.closeAllConnections();
}
