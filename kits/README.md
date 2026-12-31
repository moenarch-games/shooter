# The game's own models

What only Shooter uses and is built with [asset-tooling](https://github.com/moritzbrantner/asset-tooling) is made here ([kits in games](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/kits-in-games.md)).

| Kit | What it is | Built by |
| --- | --- | --- |
| [`ordnance`](ordnance.md) | rockets, packs of ammunition, the grapple's rope and jaws, the swung blade, module pads, the control point | `ordnance.ts` |

The recipes are in `recipes/`, the finished models in `../assets/kits/<name>`. The client embeds them, so nobody needs Blender to build or play the game.

The older models have their own scripts: robots and guns `../scripts/bake-models.sh`, stations `../scripts/station-models.sh`, halls `../scripts/pack-halls.py`. The robot, weapon, locomotion, arena and sound kits are releases of asset-tooling (`../assets/*.pin.json`).

## Changing a model

You need a checkout of asset-tooling beside this repository with `bun install` done, its Blender (`mise run setup:blender` there) and KTX-Software's `ktx`.

```sh
ASSET_TOOLING_BLENDER=<blender> bun kits/ordnance.ts
```

That builds in `target/kits/ordnance`, checks what the kit may cost and writes `assets/kits/ordnance`. Look at the result in the game (`ordnance_views`, [COMMANDS.md](../docs/COMMANDS.md)) and commit the recipe and the models together. Do not commit pictures of the models.
