// Build the skyline behind Shooter's open yards (kits/skyline.md): towers, works, a reactor, a crane, the far city and the ground.
//   ASSET_TOOLING_BLENDER=<blender> bun kits/skyline.ts [--textures half]
import { buildEmbeddedKit } from "./embedded.ts";

// The paints and the baking are the ordnance's.
await buildEmbeddedKit({ name: "skyline", base: "ordnance", texture: 1024, budget: { materials: 2, textureMemoryMB: 2.5, downloadMB: 1.1 } });
