// Module workers do not inherit the page's import map. Resolve the published
// ES modules' Three.js imports to the same pinned files for both contexts.
import { readFile, readdir, writeFile } from "node:fs/promises";
import { dirname, relative } from "node:path";

const engine = "packages/three-lighting/dist";
const files = (await readdir(engine)).filter(name => name.endsWith(".js")).map(name => engine + "/" + name);
files.push("three/examples/jsm/postprocessing/Pass.js");
for (const file of files) {
  const source = await readFile(file, "utf8");
  const prefix = relative(dirname(file), "three").replaceAll("\\", "/");
  const resolved = source.replace(/\bfrom (['"])three(?:\/addons\/([^'"]+))?\1/g,
    (_, quote, addon) => `from ${quote}${prefix}/${addon ? "examples/jsm/" + addon : "build/three.module.js"}${quote}`);
  if (resolved !== source) await writeFile(file, resolved);
}
