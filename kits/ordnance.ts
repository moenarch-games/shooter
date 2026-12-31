// Build Shooter's ordnance (kits/ordnance.md): the rocket, the packs of ammunition, the grapple's rope and jaws, the swung blade, the
// module pads and the machines of the control point.
//   ASSET_TOOLING_BLENDER=<blender> bun kits/ordnance.ts [--textures half]
// One external.blender.script@1 run (kits/recipes/ordnance.py) models every piece and bakes its paint. The client embeds four
// files: the pieces without a material, and the three pictures of their one material.
import path from "node:path";
import { mkdir, writeFile } from "node:fs/promises";
import { KHRTextureBasisu, NodeIO, prune } from "asset-tooling/gltf.ts";
import { GLTF_RESOURCES_BUNDLE_PROFILE } from "asset-tooling/asset-bundle.ts";
import { resolveAssetObject, storeAssetObject } from "asset-tooling/asset-store.ts";
import { blenderScriptSpec } from "asset-tooling/blender-script-spec.ts";
import { readKitRecipe, runGameKit } from "asset-tooling/game-kit.ts";
import { buildKitPart, exportKitBundle, ktx2Assets } from "asset-tooling/kit-bundle.ts";

const NAME = "ordnance";
/** What the kit may cost: materials (the paint and the light), megabytes of textures on the graphics card and of download. */
const BUDGET = { materials: 2, textureMemoryMB: 9, downloadMB: 3 };
const FILES = ["ordnance.glb", "color.ktx2", "normal.ktx2", "orm.ktx2"] as const;

async function build({ outDir, log }: { outDir: string; log: (line: string) => void }) {
  const root = path.resolve(outDir);
  await mkdir(root, { recursive: true });
  const recipe = await readKitRecipe(path.join(import.meta.dirname, "recipes"), "ordnance.py");
  log("model and paint every piece (about five minutes)");
  const part = await buildKitPart(root, {
    workspace: path.join(root, "pieces"), files: { "ordnance.py": recipe.bytes }, use: "source",
    spec: blenderScriptSpec({
      assetId: `shooter.${NAME}`, blenderVersion: recipe.blenderVersion, output: "ordnance.glb", reproducibility: "approximate",
      arguments: { schemaVersion: 1, texture: 2048, samples: 16 }, inputs: { script: { path: "ordnance.py", sha256: recipe.sha256 } },
    }),
  });
  const { asset: whole } = await storeAssetObject(root, { bytes: await resolveAssetObject(root, part.asset), kind: "scene", mediaType: "model/gltf-binary" });
  const [asset] = await ktx2Assets(root, NAME, [whole]);
  const packed = await exportKitBundle(root, {
    tarName: `${NAME}.kit.tar`, log,
    invocation: { parameters: { profile: GLTF_RESOURCES_BUNDLE_PROFILE, assets: [{ key: `shooter.${NAME}`, variant: "default" }] }, inputs: { assets: [asset!] } },
  });

  const io = new NodeIO().registerExtensions([KHRTextureBasisu]), document = await io.readBinary(new Uint8Array(await resolveAssetObject(root, asset!)));
  const paint = document.getRoot().listMaterials().find((material) => material.getName() === "ordnance")!;
  const pictures = { "color.ktx2": paint.getBaseColorTexture(), "normal.ktx2": paint.getNormalTexture(), "orm.ktx2": paint.getMetallicRoughnessTexture() };
  for (const [name, texture] of Object.entries(pictures)) await writeFile(path.join(root, name), texture!.getImage()!);
  // The client has its own materials and looks a mesh up by its name.
  for (const each of [...document.getRoot().listTextures(), ...document.getRoot().listMaterials(), ...document.getRoot().listExtensionsUsed()]) each.dispose();
  for (const mesh of document.getRoot().listMeshes()) for (const primitive of mesh.listPrimitives()) if (mesh.getName().endsWith(".glow")) for (const unread of ["TANGENT", "TEXCOORD_0"]) primitive.getAttribute(unread)?.dispose();
  await document.transform(prune({ keepAttributes: true }));
  await writeFile(path.join(root, "ordnance.glb"), await io.writeBinary(document));
  return { ...packed, lineage: { blenderVersion: recipe.blenderVersion, recipes: { "kits/recipes/ordnance.py": recipe.sha256 }, triangles: part.observations.pieces, provenance: "original scripted geometry and paint" } };
}

await runGameKit({ repository: path.resolve(import.meta.dirname, ".."), name: NAME, budget: BUDGET, files: FILES, build });
