// A kit whose models the client embeds: one Blender run (external.blender.script@1) models every piece and bakes one painted
// material for all of them. Out of it come four files: the pieces without a material, and the three pictures of that material.
import path from "node:path";
import { mkdir, writeFile } from "node:fs/promises";
import { KHRTextureBasisu, NodeIO, prune } from "asset-tooling/gltf.ts";
import { GLTF_RESOURCES_BUNDLE_PROFILE } from "asset-tooling/asset-bundle.ts";
import { resolveAssetObject, storeAssetObject } from "asset-tooling/asset-store.ts";
import { blenderScriptSpec } from "asset-tooling/blender-script-spec.ts";
import { readKitRecipe, runGameKit } from "asset-tooling/game-kit.ts";
import { buildKitPart, exportKitBundle, ktx2Assets } from "asset-tooling/kit-bundle.ts";

type Embedded = {
  /** The kit, its recipe `recipes/<name>.py` and its files. */
  name: string;
  /** What it may cost: materials, megabytes of textures on the graphics card and of download. */
  budget: { materials: number; textureMemoryMB: number; downloadMB: number };
  /** The edge of its atlas in pixels. */
  texture: number;
  /** Another recipe that this one takes paints and functions from. */
  base?: string;
};

export async function buildEmbeddedKit({ name, budget, texture, base }: Embedded) {
  const files = [`${name}.glb`, "color.ktx2", "normal.ktx2", "orm.ktx2"] as const;
  const read = async (stem: string) => ({ file: `${stem}.py`, ...await readKitRecipe(path.join(import.meta.dirname, "recipes"), `${stem}.py`) });

  async function build({ outDir, log }: { outDir: string; log: (line: string) => void }) {
    const root = path.resolve(outDir);
    await mkdir(root, { recursive: true });
    const recipe = await read(name), borrowed = base ? [await read(base)] : [], recipes = [recipe, ...borrowed];
    log("model and paint every piece (about five minutes)");
    const part = await buildKitPart(root, {
      workspace: path.join(root, "pieces"), files: Object.fromEntries(recipes.map(({ file, bytes }) => [file, bytes])), use: "source",
      spec: blenderScriptSpec({
        assetId: `shooter.${name}`, blenderVersion: recipe.blenderVersion, output: `${name}.glb`, reproducibility: "approximate",
        arguments: { schemaVersion: 1, texture, samples: 16 },
        inputs: { script: { path: recipe.file, sha256: recipe.sha256 }, ...Object.fromEntries(borrowed.map(({ file, sha256 }) => ["base", { path: file, sha256 }])) },
      }),
    });
    const { asset: whole } = await storeAssetObject(root, { bytes: await resolveAssetObject(root, part.asset), kind: "scene", mediaType: "model/gltf-binary" });
    const [asset] = await ktx2Assets(root, name, [whole]);
    const packed = await exportKitBundle(root, {
      tarName: `${name}.kit.tar`, log,
      invocation: { parameters: { profile: GLTF_RESOURCES_BUNDLE_PROFILE, assets: [{ key: `shooter.${name}`, variant: "default" }] }, inputs: { assets: [asset!] } },
    });

    const io = new NodeIO().registerExtensions([KHRTextureBasisu]), document = await io.readBinary(new Uint8Array(await resolveAssetObject(root, asset!)));
    const paint = document.getRoot().listMaterials().find((material) => material.getBaseColorTexture())!;
    const pictures = { "color.ktx2": paint.getBaseColorTexture(), "normal.ktx2": paint.getNormalTexture(), "orm.ktx2": paint.getMetallicRoughnessTexture() };
    for (const [file, picture] of Object.entries(pictures)) await writeFile(path.join(root, file), picture!.getImage()!);
    // The client has its own materials and looks a mesh up by its name. `<piece>.<what>` is no painted piece: it needs no picture's place.
    for (const each of [...document.getRoot().listTextures(), ...document.getRoot().listMaterials(), ...document.getRoot().listExtensionsUsed()]) each.dispose();
    for (const mesh of document.getRoot().listMeshes()) for (const primitive of mesh.listPrimitives()) if (mesh.getName().includes(".")) for (const unread of ["TANGENT", "TEXCOORD_0"]) primitive.getAttribute(unread)?.dispose();
    await document.transform(prune({ keepAttributes: true }));
    await writeFile(path.join(root, `${name}.glb`), await io.writeBinary(document));
    return { ...packed, lineage: {
      blenderVersion: recipe.blenderVersion, recipes: Object.fromEntries(recipes.map(({ file, sha256 }) => [`kits/recipes/${file}`, sha256])),
      triangles: part.observations.pieces, provenance: "original scripted geometry and paint",
    } };
  }

  await runGameKit({ repository: path.resolve(import.meta.dirname, ".."), name, budget, files, build });
}
