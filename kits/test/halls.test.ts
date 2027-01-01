// The Blender recipes of the large maps (kits/arena.md): the combat galleries, the industrial bays and the halls that
// scripts/hall-layouts.py builds from. Skips unless ASSET_TOOLING_BLENDER names a Blender.
import test from "node:test";
import path from "node:path";
import { execFileSync } from "node:child_process";

const blender = process.env.ASSET_TOOLING_BLENDER;
const checks: [string, string, number][] = [
  ["the combat galleries keep their routes, kit transforms and inspection guides", "gallery.py", 60_000],
  ["the industrial bays export both levels, clear paths, lift stops and belt connections", "bays.py", 60_000],
  ["the halls keep two detail levels, upper routes and hex-blended surfaces", "halls.py", 120_000],
];
for (const [name, script, timeout] of checks) {
  test(name, { skip: blender ? false : "set ASSET_TOOLING_BLENDER to a Blender", timeout: timeout + 5_000 }, () => {
    execFileSync(blender!, ["--background", "--factory-startup", "--python-exit-code", "1", "--python", path.join(import.meta.dirname, script)], { stdio: "inherit", timeout });
  });
}
