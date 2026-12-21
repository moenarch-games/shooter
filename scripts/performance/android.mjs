// Use the connected phone's Chrome and GPU. Only the new test tab and the two
// dynamically assigned loopback routes belong to the run.
import { execFileSync } from "node:child_process";

function runAdb(...args) {
  return execFileSync("adb", args, { encoding: "utf8", timeout: 10000 }).trim();
}

function port(value) {
  if (!/^\d+$/.test(value) || Number(value) < 1 || Number(value) > 65535) {
    throw new Error("ADB did not allocate a loopback port");
  }
  return value;
}

export async function android(serverPort, chromium, adb = runAdb) {
  if (adb("get-state") !== "device") throw new Error("Authorize one Android device for USB debugging");
  const property = (key) => adb("shell", "getprop", key);
  const environment = { os: "Android", model: property("ro.product.model"),
    release: property("ro.build.version.release"), arch: property("ro.product.cpu.abi"),
    cpu: property("ro.soc.model") || property("ro.board.platform") };
  let local, remote, browser;
  async function close() {
    try {
      // Closing a connectOverCDP client disconnects it from the existing browser.
      await browser?.close();
    } finally {
      try {
        if (remote) adb("reverse", "--remove", "tcp:" + remote);
      } finally {
        if (local) adb("forward", "--remove", "tcp:" + local);
      }
    }
  }
  try {
    local = port(adb("forward", "tcp:0", "localabstract:chrome_devtools_remote"));
    remote = port(adb("reverse", "tcp:0", "tcp:" + serverPort));
    browser = await chromium.connectOverCDP("http://127.0.0.1:" + local, { noDefaults: true, timeout: 10000 });
    const origin = "http://127.0.0.1:" + remote;
    const newPage = async () => {
      const page = await browser.contexts()[0].newPage();
      try {
        await page.bringToFront();
        if (await page.evaluate(() => document.hidden)) throw new Error("Unlock the phone and bring Chrome to the foreground");
        return page;
      } catch (error) {
        await page.close();
        throw error;
      }
    };
    return { browser, environment, newPage, origin, close };
  } catch (error) {
    await close();
    throw error;
  }
}
