import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

test("the published mirror survives Rust-only changes but rejects incompatible revisions", (t) => {
  const cwd = mkdtempSync(join(tmpdir(), "shooter-engine-"));
  t.after(() => rmSync(cwd, { force: true, recursive: true }));
  const git = (...args) => execFileSync("git", args, { cwd, encoding: "utf8" }).trim();
  git("init", "--quiet");
  git("config", "user.name", "Test");
  git("config", "user.email", "test@example.invalid");
  mkdirSync(join(cwd, "src"));
  function change(file) {
    writeFileSync(join(cwd, file), "changed");
    git("add", file);
    git("commit", "--quiet", "--no-gpg-sign", "-m", file);
    return git("rev-parse", "HEAD");
  }
  function verify(source, revision) {
    const engine = { name: "render-engine", source: "git+example#" + revision, manifest_path: join(cwd, "Cargo.toml") };
    const script = fileURLToPath(new URL("./verify-webgl.mjs", import.meta.url));
    return spawnSync(process.execPath, [script, source], { input: JSON.stringify({ packages: [engine] }), encoding: "utf8" });
  }
  const published = change("Cargo.toml");
  assert.equal(verify(published, published).status, 0);
  const rust = change("src/particle_pass.rs");
  assert.equal(verify(published, rust).status, 0);
  assert.notEqual(verify("HEAD", rust).status, 0);
  const mirror = change("src/mirror.rs");
  assert.match(verify(published, mirror).stderr, /Changed inputs\nsrc\/mirror.rs/);
  const pkg = change("package.json");
  assert.match(verify(mirror, pkg).stderr, /Changed inputs\npackage.json/);
});
