# The game's own models

What only Shooter uses and is built with [asset-tooling](https://github.com/moritzbrantner/asset-tooling) is made here ([kits in games](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/kits-in-games.md)).

| Kit | What it is | Built by |
| --- | --- | --- |
| [`ordnance`](ordnance.md) | rockets, packs of ammunition, the grapple's rope and jaws, the swung blade, module pads, the control point | `ordnance.ts` |
| [`skyline`](skyline.md) | towers, works, a reactor, a crane and the far city behind the walls of Split and Cargo | `skyline.ts` |

The recipes are in `recipes/`, the finished models in `../assets/kits/<name>`. The client embeds them, so nobody needs Blender to build or play the game.

The older models have their own scripts: robots and guns `../scripts/bake-models.sh`, stations `../scripts/station-models.sh`, halls `../scripts/pack-halls.py`.

The finished robot, weapons, locomotion, arena and sound kits are in `../assets/kits/{robot,weapons,locomotion,arena,sounds}` as well, where the client and `../scripts/pack-kits.sh` read them. Their recipes are still in asset-tooling (`scripts/build-combat-robot.ts`, `build-shooter-weapons.ts`, `build-robot-locomotion.ts`, `build-shooter-arena.ts`, `build-shooter-sounds.ts`) until #394 moves them here: until then, build one there with `--out <directory>` and replace its folder here with the contents of `<directory>/bundle`, `<directory>/export.ref.json` and `<directory>/lineage.json`, then run `../scripts/gen-arena-kit.py` if it was the arena.

## Changing a model

You need a checkout of asset-tooling beside this repository with `bun install` done, its Blender (`mise run setup:blender` there) and KTX-Software's `ktx`.

```sh
ASSET_TOOLING_BLENDER=<blender> bun kits/ordnance.ts   # or kits/skyline.ts
```

That builds in `target/kits/<name>`, checks what the kit may cost and writes `assets/kits/<name>`. Both kits are built by `embedded.ts`. Look at the result in the game (`ordnance_views`, or `arena_views -- split` for the skyline; [COMMANDS.md](../docs/COMMANDS.md)) and commit the recipe and the models together. Do not commit pictures of the models.
