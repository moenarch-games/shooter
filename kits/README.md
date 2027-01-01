# The game's own models

What only Shooter uses and is built with [asset-tooling](https://github.com/moritzbrantner/asset-tooling) is made here ([kits in games](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/kits-in-games.md)).

| Kit | What it is | Built by |
| --- | --- | --- |
| [`robot`](robot.md) | chassis, beams, joints, legs and modules of the robots, on the socket grid | `robot.ts` |
| [`weapons`](weapons.md) | the weapons and their mods | `weapons.ts` |
| [`locomotion`](locomotion.md) | the wheel and the track | `locomotion.ts` |
| [`arena`](arena.md) | floors, walls, cover, machines and ship hull of the arenas, with their collision | `arena.ts` |
| [`sounds`](sounds.md) | the recorded sounds | `sounds.ts` |
| [`ordnance`](ordnance.md) | rockets, packs of ammunition, the grapple's rope and jaws, the swung blade, module pads, the control point | `ordnance.ts` |
| [`skyline`](skyline.md) | towers, works, a reactor, a crane and the far city behind the walls of Split and Cargo | `skyline.ts` |

The recipes are in `recipes/`, the finished models in `../assets/kits/<name>`, where the client and `../scripts/pack-kits.sh` read them (the ordnance and the skyline are embedded; `embedded.ts` builds both). Nobody needs Blender to build or play the game.

`recipes/` also holds the halls of the large maps (`arena_hall.py`, `hall_*.py`, `arena_bays.py`) and the plans of Split and Cargo (`arena_gallery.py`, `arena_pickups.py`): [arena.md](arena.md). `../scripts/hall-layouts.py` and `../scripts/pack-halls.py` make the maps from them. What other kits use too (`kit_common.py`, `floorplan.py`, `village.py`) is read from asset-tooling.

The older models have their own scripts: detailed robots and guns `../scripts/bake-models.sh`, stations `../scripts/station-models.sh`.

## Changing a model

You need a checkout of asset-tooling beside this repository with `bun install` done, its Blender (`mise run setup:blender` there) and KTX-Software's `ktx`. The sounds need FFmpeg and `git lfs pull` there instead.

```sh
ASSET_TOOLING_BLENDER=<blender> bun kits/<name>.ts
```

That builds in `target/kits/<name>`, checks what the kit may cost and writes `assets/kits/<name>`. `robot`, `weapons`, `locomotion` and `arena` share `recipes/combat_robot.py`: after changing it, build all four. After the arena, run `../scripts/gen-arena-kit.py`, which writes the simulation's collision table.

Look at the result in the game ([COMMANDS.md](../docs/COMMANDS.md): `robot_gallery`, `arena_views` for the arena, the halls and the skyline, `ordnance_views`) and commit the recipe and the models together. Do not commit pictures of the models. Checks are in `test/`.
