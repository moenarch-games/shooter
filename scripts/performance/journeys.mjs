import { waitForProfile, waitForSoftwareFrames, waitForSoftwarePreset } from "./browser.mjs";

// The live journeys use real input and the real accumulator. Scripted runs
// use exactly one tick per frame so a suspect tick can be played again.
export const warmupFrames = 60;
export const journeys = {
  startup: { live: true },
  menu: { live: true },
  previews: { live: true },
  match: { live: true, map: "drydock", cycles: 2 },
  "switch-match": { live: true, map: "drydock", cycles: 1 },
  input: { live: true, map: "drydock", cycles: 1 },
  soak: { live: true, map: "drydock", cycles: 1, seconds: 900 },
  hosted: { live: true, cycles: 1 },
  idle: { map: "assembly-works", scene: "stand", frames: 180 },
  // Up to twenty visible lights: a light beyond the reserved slots links every lit program again.
  burst: { map: "drydock", frames: 90 },
  battle: { map: "drydock", frames: 600 },
  // Seed 1, scripted player 0 breaks assembly works cover by tick 556.
  destruction: { map: "assembly-works", frames: 660, breaksCover: true },
  cover: { map: "assembly-works", scene: "cover", frames: 180 },
  swing: { map: "assembly-works", scene: "swing", frames: 240 },
};

// Every desktop match cycle locks the mouse. Even a stationary cursor can
// produce thousands of recenter samples per frame in the Linux headless shell.
export function journeyBrowser(scenarios, { browser, phone, android, swiftshader }, platform = process.platform) {
  if (browser != null) return browser;
  const capture = scenarios.some(name => journeys[name]?.cycles);
  return platform === "linux" && capture && !phone && !android && !swiftshader ? "chromium" : "headless-shell";
}

export async function play(page, origin, options, drain, host, sampling) {
  const { scenario, renderer, graphics, phone, swiftshader } = options;
  const journey = journeys[scenario];
  const query = new URLSearchParams({ renderer });
  if (phone) query.set("touch", "1");
  if (options.renderWorker) query.set("renderWorker", "1");
  if (journey.live) query.set("loadout", "warden");
  if (!journey.live) {
    query.set("frames", journey.frames);
    query.set("map", journey.map);
    if (journey.scene) query.set("scene", journey.scene);
  }
  const until = async (test, argument, polling = "raf") => {
    const handle = await page.waitForFunction(test, argument, { polling, timeout: swiftshader ? 120000 : 30000 });
    await handle.dispose();
  };
  const phase = async (name) => {
    if (sampling) await sampling.enter(name);
    await page.evaluate((name) => window.shooterTrace.phase(name), name);
  };
  const frames = async (count) => {
    if (swiftshader && renderer === "webgpu") return waitForSoftwareFrames(page, count);
    const target = await page.evaluate((n) => window.shooterTrace.count + n, count);
    await until((target) => window.shooterTrace.count >= target, target);
  };
  const touch = phone ? await page.context().newCDPSession(page) : null;
  const tap = async (x, y) => {
    await touch.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y }] });
    await touch.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  };
  const button = async (selector) => {
    const control = page.locator(selector);
    await control.waitFor({ state: "visible" });
    const { x, y, width, height } = await control.boundingBox();
    await tap(x + width / 2, y + height / 2);
  };
  const press = async (target, bench = false) => {
    const [x, y] = await page.evaluate(({ target, bench }) => {
      const current = bench ? window.shooterBuilder : window.shooterMenu;
      const item = current.targets.find((item) => item.name === target);
      if (!item) throw new Error(`Missing ${target} on ${current.screen}`);
      return item.at.map((value) => value / devicePixelRatio);
    }, { target, bench });
    if (phone) await tap(x, y);
    else await page.mouse.click(x, y);
  };
  const screen = (name) => until((name) => window.shooterMenu?.screen === name, name);
  await page.goto(`${origin}/?${query}`, { waitUntil: "load", timeout: 90000 });
  if (options.physical) {
    await page.evaluate(async () => {
      if (document.hidden) throw new Error("Android game tab is hidden");
      // The browser releases this when the test tab closes or loses visibility.
      window.shooterWakeLock = await navigator.wakeLock?.request("screen").catch(() => null);
    });
  }
  if (!journey.live) {
    if (sampling) {
      // The frame callback holds RAF at the same boundary used to split the
      // report. A round trip to start sampling must not lose the first shots.
      await until(count => window.shooterTrace.count === count, warmupFrames, 25);
      await sampling.enter("scripted");
      await page.evaluate(() => window.holdForCapture(false));
    }
    const result = await waitForProfile(page, journey.frames, { swiftshader });
    if (result.error || result.frames !== journey.frames || result.map !== journey.map) {
      throw new Error(JSON.stringify(result));
    }
    if (journey.breaksCover && !result.broken?.length) throw new Error("No cover was destroyed");
    return result;
  }

  await screen("Main");
  await until(() => window.shooterTrace.count >= 3 && window.shooterTrace.ready);
  if (scenario === "startup") return;
  await phase("menu-idle");
  await frames(swiftshader ? 3 : 30);
  if (scenario === "previews") {
    for (const [target, name, map] of [
      ["Practice", "Practice", "drydock"],
      ["PrivateMatch", "Private", "proving-cell"],
    ]) {
      const prefix = name.toLowerCase();
      await phase(`${prefix}-open`);
      await press(target);
      await screen(name);
      await frames(3);
      await phase(`${prefix}-idle`);
      await frames(swiftshader ? 3 : 60);
      await phase(`${prefix}-select`);
      await press(`Map:${map}`);
      await until(map => window.shooterMenu.map === map, map);
      await frames(3);
      await phase("back");
      await press("Back");
      await screen("Main");
    }
    return;
  }
  if (scenario === "menu" || scenario === "switch-match") {
    await phase("open-settings");
    await press("Settings");
    await screen("Settings");
    const initial = await page.evaluate(() => window.shooterMenu.graphics.toLowerCase());
    if (initial !== (options.initialGraphics ?? graphics)) throw new Error("Unexpected starting graphics preset");
    const destination = graphics[0].toUpperCase() + graphics.slice(1);
    const choices = scenario === "switch-match" ? [destination] :
      [graphics === "standard" ? "Potato" : "Standard", destination];
    for (const name of choices) {
      await phase(`switch-${name}`);
      await press(name);
      if (swiftshader && renderer === "webgpu") await waitForSoftwarePreset(page, name);
      else await until((name) => window.shooterMenu.graphics === name && !window.shooterMenu.graphicsPending, name);
      await frames(5);
    }
    await phase(scenario === "menu" ? "workshop-open" : "back");
    await press("Back");
    await screen("Main");
  }
  if (scenario === "menu") {
    await press("Workshop");
    await until(() => window.shooterBuilder?.sockets?.length > 0);
    const build = await page.evaluate(() => window.shooterBuilder.build);
    await phase("workshop-edit");
    // The ready-made robots are listed on the Builds tab (as scripts/menu-web.mjs opens them).
    await press("Tab(Builds)", true);
    await until(() => window.shooterBuilder.targets.some((item) => item.name === "Loadout(3)"));
    await press("Loadout(3)", true);
    await until((build) => window.shooterBuilder.valid && window.shooterBuilder.build !== build, build);
    await frames(6);
    await press("Back", true);
    await screen("Main");
    await frames(3);
    return;
  }
  for (let cycle = 0; cycle < journey.cycles; cycle++) {
    await phase("join");
    if (scenario === "hosted") {
      await press("Settings");
      await screen("Settings");
      await press("Advanced");
      await until(() => window.shooterMenu.targets.some((t) => t.name === "Url"));
      for (const [field, text] of [["Name", "Tester"], ["Url", host], ["Certificate", process.env.SHOOTER_MENU_CERTHASH ?? ""]]) {
        await press(field);
        await until((field) => window.shooterMenu.editing === field, field);
        await page.keyboard.press("ControlOrMeta+A");
        await page.keyboard.type(text);
        await page.keyboard.press("Enter");
        await until(() => window.shooterMenu.editing === null);
      }
      await press("Connect");
      await until(() => window.shooterMenu?.screen === "Match" && !window.shooterMenu.inProcess &&
        window.shooterMenu.people > 0);
    } else {
      await press("Practice");
      await screen("Practice");
      await press(`Map:${journey.map}`);
      await until((map) => window.shooterMenu.map === map && window.shooterMenu.fighters === 12, journey.map);
      await page.evaluate(() => window.shooterTrace.expectInput("inputToMatchMs", frame => frame.tick != null));
      await press("Start");
      await until((map) => window.shooterMenu.screen === "Match" && window.shooterMenu.map === map &&
        window.shooterMenu.inProcess && window.shooterMenu.fighters === 12, journey.map);
    }
    if (phone) await button("#touch-play");
    else {
      const { width, height } = page.viewportSize();
      await page.mouse.click(width / 2, height / 2);
    }
    await until(() => window.shooterMenu.captured);
    if (touch) await frames(4);
    if (scenario === "input") {
      if (phone) throw new Error("input exercises a locked desktop mouse");
      await frames(2); // Let the browser settle the initial lock and recenter.
      await phase("pointer-burst");
      // A packet with many coalesced samples. Reading them in winit turns one
      // mouse move into thousands of calls across the WASM boundary.
      const visits = await page.evaluate(() => {
        let visits = 0;
        for (const dx of [30, -10]) {
          const event = new PointerEvent("pointermove", {
            pointerType: "mouse", button: -1, movementX: dx, bubbles: true,
          });
          Object.defineProperty(event, "getCoalescedEvents", { value() {
            visits++;
            return Array(1024).fill(event);
          } });
          document.pointerLockElement.dispatchEvent(event);
        }
        return visits;
      });
      if (visits) throw new Error(`Locked mouse expanded ${visits} input batches`);
      await frames(3);
      return;
    }
    await phase("first-fire");
    if (phone) {
      await button("#touch .aim");
      await until(() => window.shooterMenu.aim);
    }
    await page.evaluate(() => window.shooterTrace.expectInput("inputToShotMs", frame => frame.shots > 0));
    if (phone) {
      const box = await page.locator("#touch .fire").boundingBox();
      await touch.send("Input.dispatchTouchEvent", { type: "touchStart",
        touchPoints: [{ x: box.x + box.width / 2, y: box.y + box.height / 2 }] });
      await until(() => window.shooterMenu.sent.fire && window.shooterTrace.fired);
      await frames(5);
      await touch.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    } else {
      await page.mouse.down();
      await until(() => window.shooterMenu.sent.fire && window.shooterTrace.fired);
      await frames(5);
      await page.mouse.up();
    }
    await phase("combat");
    if (journey.seconds) {
      const target = options.seconds * 1000;
      let observed = 0;
      let nextLog = 60000;
      while (observed < target) {
        await page.waitForTimeout(Math.min(5000, Math.max(100, target - observed)));
        const elapsed = await drain(false);
        if (!Number.isFinite(elapsed) || elapsed <= observed) {
          throw new Error("Combat stopped advancing or the game tab was hidden during the endurance run");
        }
        observed = elapsed;
        if (observed >= nextLog) {
          console.log("Continuous combat sampled for", Math.floor(observed / 1000), "seconds");
          nextLog += 60000;
        }
      }
    } else await frames(swiftshader ? 8 : 120);
    await phase("leave");
    if (phone) await button("#touch .pause");
    else await page.keyboard.press("Escape");
    await until(() => !window.shooterMenu.captured && window.shooterMenu.targets.some((t) => t.name === "Leave"));
    await press("Leave");
    await screen("Main");
    await frames(5);
  }
}
