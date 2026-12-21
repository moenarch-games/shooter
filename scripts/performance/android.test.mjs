import test from "node:test";
import assert from "node:assert/strict";
import { android } from "./android.mjs";

function connection({ hidden = false, remote = "4567", failure } = {}) {
  const calls = [];
  const adb = (...args) => {
    const command = args.join(" ");
    calls.push(command);
    if (command === "get-state") return "device";
    if (command === "forward tcp:0 localabstract:chrome_devtools_remote") return "2345";
    if (command === "reverse tcp:0 tcp:6789") return remote;
    if (command.startsWith("shell getprop ")) return "test";
    if (!command.includes(" --remove ")) assert.fail(command);
  };
  const page = {
    bringToFront() { calls.push("foreground"); },
    evaluate() { return hidden; },
    close() { calls.push("close test tab"); },
  };
  const chromium = {
    async connectOverCDP(url, options) {
      assert.equal(url, "http://127.0.0.1:2345");
      assert.equal(options.noDefaults, true);
      if (failure) throw failure;
      return {
        contexts: () => [{ newPage: async () => page }],
        close() { calls.push("disconnect"); },
      };
    },
  };
  return { calls, open: () => android(6789, chromium, adb) };
}

const cleanup = ["reverse --remove tcp:4567", "forward --remove tcp:2345"];

test("Android uses separate loopback ports and leaves existing tabs alone", async () => {
  const { calls, open } = connection();
  const device = await open();
  assert.equal(device.origin, "http://127.0.0.1:4567");
  const tab = await device.newPage();
  await tab.close();
  await device.close();
  assert.deepEqual(calls.slice(-5), ["foreground", "close test tab", "disconnect", ...cleanup]);
});

test("a hidden Chrome tab is closed before the device disconnects", async () => {
  const { calls, open } = connection({ hidden: true });
  const device = await open();
  await assert.rejects(device.newPage(), /Unlock/);
  await device.close();
  assert.deepEqual(calls.slice(-4), ["close test tab", "disconnect", ...cleanup]);
});

test("failed setup removes only routes allocated by this run", async () => {
  const invalid = connection({ remote: "0" });
  await assert.rejects(invalid.open(), /loopback port/);
  assert.deepEqual(invalid.calls.slice(-2), ["reverse tcp:0 tcp:6789", cleanup[1]]);
  const unavailable = connection({ failure: new Error("DevTools unavailable") });
  await assert.rejects(unavailable.open(), /DevTools/);
  assert.deepEqual(unavailable.calls.slice(-2), cleanup);
});
