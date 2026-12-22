// The distribution only advances when three-lighting's output changes. For a
// Rust-only update check the intervening sources in Cargo's own git checkout.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { dirname } from "node:path";

const source = process.argv[2];
const { packages } = JSON.parse(readFileSync(0, "utf8"));
const engine = packages.find((pkg) => pkg.name === "render-engine");
const revision = engine.source?.split("#")[1];
const full = /^[0-9a-f]{40}$/;
if (!full.test(source) || !full.test(revision)) throw new Error("Missing render-engine revision");

if (source !== revision) {
  const git = (...args) => execFileSync("git", args, { cwd: dirname(engine.manifest_path), encoding: "utf8" }).trim();
  if (git("rev-parse", "HEAD") !== revision) throw new Error("Expected Cargo's pinned render-engine checkout");
  git("merge-base", "--is-ancestor", source, revision);
  // Keep the published package, its build inputs and the Rust command stream in sync.
  const changed = git("diff", "--name-only", source, revision, "--",
    "packages/three-lighting", "package.json", "bun.lock", "scripts/publish-three-lighting.mjs",
    "src/luts", "src/mirror.rs", "src/mirror");
  if (changed) throw new Error(`Update the three-lighting distribution for ${revision}. Changed inputs\n${changed}`);
}
