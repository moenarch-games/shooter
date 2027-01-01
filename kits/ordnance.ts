// Build Shooter's ordnance (kits/ordnance.md): the rocket, the packs of ammunition, the grapple's rope and jaws, the swung blade, the
// module pads and the machines of the control point.
//   ASSET_TOOLING_BLENDER=<blender> bun kits/ordnance.ts [--textures half]
import { buildEmbeddedKit } from "./embedded.ts";

await buildEmbeddedKit({ name: "ordnance", texture: 2048, budget: { materials: 2, textureMemoryMB: 9, downloadMB: 3 } });
