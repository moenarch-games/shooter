# Shooter arena kit

The modular arena environment of the [Shooter](https://github.com/moenarch-games/shooter) beta ([asset-tooling#593](https://github.com/moritzbrantner/asset-tooling/issues/593)): reusable clean-futuristic floor, wall, doorway, cover, platform, ramp, walkway, jump-pad, prop and exterior ship-hull modules that Shooter composes its small, medium and large arenas from (shooter#48, #52, #53, #55), with destructible cover for shooter#60. The style is the owner's choice of 2026-11-14: clean futuristic sci-fi with restrained industrial grit, hard surfaces, credible scale and a clear material hierarchy, light used sparingly.

It is a reproducible Blender recipe, [`kits/recipes/shooter_arena.py`](recipes/shooter_arena.py), built to the [kit standard](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/kit-standard.md) and committed in `assets/kits/arena`, where the client reads it. Its descriptor names the kit `shooter-arena`. It follows the environment kits (crypt, [outpost](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/outpost-kit.md)) for modules, origins and collision proxies, and the Shooter kits ([robot parts](robot.md), [weapons](weapons.md)) for palette and painters: it takes `combat_robot.py` as a declared input and uses its gunmetal, steel, hazard and vent paints.

**Not here.** Shooter authors the arena layouts, map selection, placement, the shipyard's landmark ship and routes, gameplay collision, jump-pad launches, door opening, grapple targets and when and how anything breaks. The kit has no ship interiors and no separate ship kit: the hull modules are part of this kit (owner decision on Shooter #55, 2026-11-14).

## Build

```sh
ASSET_TOOLING_BLENDER=<blender> bun kits/arena.ts [--textures half]
```

[`kits/arena.ts`](arena.ts) runs the recipe once per module, variant (`default`, `broken`) and level (full detail, `lod1`), keeps `lod1` only where it at least halves the triangles, adds tangents and `COLOR_0`, writes the descriptor and encodes the shared atlas to KTX2. It needs KTX-Software's `ktx` CLI, but no network, GPU or LFS payloads, and takes about ten minutes (64 Blender runs). Snap Blender can only read and write under `$HOME`, so set `TMPDIR` there.

## Grid and frames

- **Units and axes:** metres, glTF +Y up, a module's front +Z, right-handed. Shooter's arena pieces (`crates/shooter-sim/src/arena.rs`) are the same axes in integer centimetres.
- **Placement box:** each module has a box (`box` in the descriptor), the box Shooter's `Block` or `Ramp` describes. No vertex leaves it, and the tiling modules (surfaces, walls, cover, platforms, ramps, hull, the door and the jump pad) fill it on every side at full detail, so modules placed on the grid meet face to face with no gap and no overlap.
- **Origin:** the centre of the box's base; the floor plate and the jump pad, laid on Shooter's floor plane, have theirs at the centre of their top (their top is y = 0).
- **Grid:** a 1 m cell and 2 m modules (1 m fillers), heights in 1 m steps, walls 60 cm thick (Shooter's inner walls), wall heights 4 and 5 m, cover at 0.8, 1.2 and 2 m, ramps at Shooter's 1:4 (14.04°), and 4 m hull modules with a 45° shoulder.
- **Placement:** a translation and a yaw of 0, 90, 180 or 270° about +Y, counter-clockwise seen from above (+90° turns +Z to +X). Every proxy edge is a whole centimetre, so a module placed on whole centimetres gives integer Shooter pieces.

## Modules

| Key | Box W × H × D (m) | Triangles (full / lod1) | Proxies | Use |
| --- | --- | --- | --- | --- |
| `arena.floor` | 2 × 0.1 × 2 | 44 / 10 | `floor` (walkable) | A 2 x 2 m floor plate laid on the arena floor: its top is y = 0. |
| `arena.ceiling` | 2 × 0.2 × 2 | 210 / 18 | `ceiling` (blocked) | A 2 x 2 m ceiling panel, 20 cm thick, with light strips underneath; its origin is the centre of its underside. |
| `arena.wall` | 2 × 4 × 0.6 | 630 / – | `wall` (blocked) | A 2 m wall module, 4 m high, 60 cm thick, finished the same on both faces. |
| `arena.wall-half` | 1 × 4 × 0.6 | 534 / – | `wall-half` (blocked) | A 1 m wall filler, 4 m high. |
| `arena.wall-tall` | 2 × 5 × 0.6 | 670 / – | `wall-tall` (blocked) | A 2 m wall module, 5 m high (perimeters and wall lines). |
| `arena.wall-corner` | 0.6 × 4 × 0.6 | 620 / 184 | `wall-corner` (blocked) | A 60 cm corner, end or junction post for 4 m walls: fills the square where walls meet. |
| `arena.wall-corner-tall` | 0.6 × 5 × 0.6 | 736 / 224 | `wall-corner-tall` (blocked) | The corner post for 5 m walls. |
| `arena.wall-tall-upper` | 2 × 5 × 0.6 | 410 / – | `wall-tall-upper` (blocked) | The 5 m wall module for an upper course on top of `arena.wall-tall`: white panels from its foot to its cap, no plinth or teal band. |
| `arena.wall-corner-tall-upper` | 0.6 × 5 × 0.6 | 636 / 210 | `wall-corner-tall-upper` (blocked) | The corner post for an upper course of 5 m walls: no hazard foot or plinth. |
| `arena.doorway` | 4 × 4 × 0.6 | 1,202 / – | `left-jamb` (blocked), `right-jamb` (blocked), `lintel` (blocked) | A 4 m wall module, 4 m high, with a 2 x 3 m opening: nothing reaches into the opening. |
| `arena.door` | 2.1 × 3.05 × 0.14 | 738 / 336 | `leaf-left` (blocked), `leaf-right` (blocked) | Two sliding leaves (nodes leaf-left and leaf-right) for the doorway's opening, mounted at the doorway's origin. Each laps 5 cm into its jamb and the lintel; the proxies cover the opening only. Broken: a blast hole across the meeting seam. |
| `arena.cover-low` | 2 × 1.2 × 0.6 | 216 / 92 | `cover-low` (blocked) | Low cover, 1.2 m: a 2 m barrier with a chamfered top. Broken: a 60 cm stub stands at its -x end; the rest is torn down to 56 cm. |
| `arena.barrier` | 2 × 2 × 0.6 | 222 / 96 | `barrier` (blocked) | High cover, 2 m: a robot cannot see over it. Broken: a 50 cm stub stands at its +x end; the rest is torn down to 1 m. |
| `arena.crate` | 0.8 × 0.8 × 0.8 | 212 / – | `crate` (walkable) | An 80 cm crate; crates stack. Broken: lid gone, sides torn to 46 cm. |
| `arena.platform` | 2 × 2 × 2 | 302 / 98 | `platform` (walkable) | A 2 x 2 x 2 m platform block: blocks side by side make a platform, stacked a tower. |
| `arena.platform-half` | 2 × 1 × 2 | 302 / 98 | `platform-half` (walkable) | A 1 m platform block, for odd heights (3, 5, 7 m). |
| `arena.ramp` | 2 × 2 × 8 | 384 / – | `ramp` (walkable, ramp -Z) | A 2 m wide ramp, 8 m long, rising 2 m toward -Z (1:4, 14 degrees): onto a 2 m platform. |
| `arena.ramp-tall` | 2 × 3 × 12 | 628 / – | `ramp` (walkable, ramp -Z) | A 2 m wide ramp, 12 m long, rising 3 m toward -Z (1:4): onto the 3 m walkway. |
| `arena.walkway` | 2 × 0.4 × 4 | 240 / 72 | `walkway` (walkable) | A 2 m section of a 4 m wide, 40 cm walkway deck (along x), with lit fascias. |
| `arena.support` | 1 × 2.6 × 1 | 184 / 46 | `support` (blocked) | A 1 m walkway support, 2.6 m: the deck sits on it at 2.6 m (top 3 m). |
| `arena.pillar` | 1.2 × 4 × 1.2 | 698 / 200 | `pillar` (blocked) | A 1.2 m pillar, 4 m high. |
| `arena.jump-pad` | 1.6 × 0.07 × 1.6 | 74 / – | `pad` (trigger) | A 1.6 m jump pad flush with the floor (its top 2 cm up): no collider, only its footprint. Its origin is Shooter's JumpPad center; Shooter owns the launch. |
| `arena.container` | 8 × 2 × 3 | 1,104 / 408 | `container` (walkable) | An 8 x 3 m cargo container, 2 m high. |
| `arena.generator` | 2 × 1.6 × 1.2 | 481 / 170 | `generator` (blocked) | A power unit on a skid, 1.6 m. |
| `arena.pipes` | 2 × 1.2 × 0.5 | 506 / 224 | `pipes` (blocked) | A 2 m run of two pipes on brackets; its back (-z) goes against a wall face. |
| `arena.hull-deck` | 4 × 0.5 × 4 | 36 / 10 | `hull` (walkable) | A 4 x 4 m hull deck plate, 50 cm thick: the walking surface on top of a hull section. |
| `arena.hull-shoulder` | 4 × 2 × 2 | 10 / – | `hull` (walkable, ramp -Z) | The 45 degree chamfer, 4 m long, from a hull deck's edge (its high side, -z, 2 m up) down to the side plating. |
| `arena.hull-side` | 4 × 2 × 0.5 | 208 / 52 | `hull` (blocked) | A 4 x 2 m hull side plate, 50 cm thick; plates stack in 2 m courses and close a section's ends. |
| `arena.hull-rib` | 4 × 0.8 × 0.6 | 176 / 56 | `hull` (blocked) | A 4 m structural frame band across a deck, 80 cm: low cover. |
| `arena.hull-mast` | 1 × 3 × 1 | 258 / – | `foot` (blocked), `mast` (blocked) | A 3 m sensor mast with a grapple ring near its top. |
| `arena.assembly-cradle` | 2 × 2 × 2 | 1,128 / 332 | `assembly-cradle` (walkable) | A robot assembly jig (asset-tooling#838): a plinth, four corner posts under a steel frame and a half-built robot torso held by clamp arms. One walkable box on the platform block's 2 × 2 × 2 m, so it can stand in for one. |
| `arena.assembly-arm` | 2 × 2.3 × 2 | 726 / – | `base` (blocked), `arm` (blocked) | An industrial robot arm (asset-tooling#838) in one working pose, reaching toward +Z: base, turntable, shoulder housing, upper arm, forearm and gripper. 2.3 m high, under a 3 m walkway deck. |
| `arena.conveyor` | 2 × 1 × 1.2 | 624 / 146 | `conveyor` (walkable) | A 2 m straight conveyor section along x (asset-tooling#838), 1 m high: a belt over end rollers between side frames on two leg frames. Sections chain end to end along x. |
| `arena.crane-head` | 5.1 × 2.3 × 0.9 | 1,596 / 660 | `slew`, `cab`, `counterweight`, `jib`, `apex`, `hook` (blocked) | A gantry crane head (asset-tooling#838) for the top of `arena.hull-mast` (its origin on the mast's top, 3 m up): a slewing collar, a cab, a 3.6 m box-truss jib toward +X with a counterweight behind, and a trolley with its hook block (anchor `hook`). Beyond the mast's 1 m foot nothing hangs lower than 50 cm above the mast top, so on a 5 m tower everything reaching over it stays above 8.5 m. |
| `arena.railing` | 2 × 1.1 × 0.1 | 152 / – | `railing` (blocked, optional) | A 2 m walkway railing along x (asset-tooling#838), 1.1 m high: posts every metre, top and mid rails, a hazard kick plate. Sections chain along x; Shooter decides whether to place its proxy. |
| `arena.engine-nozzles` | 4 × 4 × 2 | 2,090 / – | `engine-nozzles` (blocked) | An engine nozzle cluster for a hull's stern (asset-tooling#839): four steel thruster bells pointing +Z with sooty exits in a dark thrust frame on a skid. Its back (−z) goes against a hull's end plates or a stern deck's end. |
| `arena.bridge-canopy` | 4 × 0.9 × 0.5 | 220 / – | `sill` (blocked, 30 cm) | A bridge window band (asset-tooling#839) for the top of a 2 m hull side plate or a deck's edge: dark glass sloping back from the front (+Z) under a gunmetal brow, mullions and a lit strip. Low collision: only its sill. |
| `arena.docking-clamp` | 2 × 4 × 2 | 414 / 198 | `docking-clamp` (blocked) | A dock-side clamp (asset-tooling#839): a hazard-banded base, a dark tower, an arm over the top with a padded jaw reaching toward a hull's side (+Z), a hydraulic ram and a beacon. |
| `arena.hull-side-marked` | 4 × 2 × 0.5 | 392 / 88 | `hull` (blocked) | The hull side plate with a livery (asset-tooling#839): a steel-blue band along its upper course and a registration block. Built from the same plates, a ship in plain plates and one in marked plates read apart. |
| `arena.station-energy` | 2 × 2.6 × 2 | 1,406 / 494 | `skid` (walkable, 16 cm), `charger`, `arm` (blocked) | An energy charger (asset-tooling#941, shooter#129): a panelled housing with a capacitor tower of steel collars under a hazard crown and a cyan beacon, and a charge arm reaching forward (+Z) to a plug head (anchor `service`, kind `resupply-energy`). |
| `arena.station-fuel` | 2 × 2.4 × 2 | 1,084 / 444 | `skid` (walkable, 16 cm), `tank`, `pump`, `hose` (blocked) | A fuel pump (asset-tooling#941): an upright hull-white tank with hoops and a hazard band, piped to a pump cabinet whose gooseneck boom carries the hose down to a nozzle at its front (anchor `service`, kind `resupply-fuel`), and an amber beacon. |
| `arena.station-ammo` | 2 × 2.5 × 2 | 1,542 / 534 | `skid` (walkable, 16 cm), `cabinet`, `racks` (blocked) | An ammunition dispenser (asset-tooling#941): an armoured cabinet under a hopper with a hazard-striped slope, a feed chute over a tray (anchor `service`, kind `resupply-ammo`), racks of ammunition cases and shells either side, and an amber beacon on a mast. |
| `arena.sign-sector-a` | 2 × 2 × 0.04 | 26 / – | – | A sector sign, its back (-z) against a wall face: "A-03" in navy stencil type over orange chevrons on a white plate. Set dressing: no collision. |
| `arena.sign-sector-d` | 2 × 2 × 0.04 | 26 / – | – | The same sector sign reading "D-17". |
| `arena.sign-logo` | 2 × 1 × 0.04 | 18 / – | – | A name board: the works' teal cube mark and "ASSEMBLY WORKS / DRYDOCK SECTOR" in navy type. No collision. |
| `arena.banner` | 1 × 3 × 0.06 | 28 / – | – | A teal banner on a navy rod, printed on both faces with the works' white cube mark and yellow bars. No collision. |

The numbers are from the build of 2026-12-13 (the owner's art direction: bevelled edges, the new palette, the upper-course walls and the set dressing); the descriptor carries the measured values of each build. The cost is one material, four 2048 px KTX2 textures (22.4 MB of texture memory) and a 4.9 MB download, against the budget of 1 material, 24 MB and 5.5 MB (`ARENA_BUDGET`; 3.0 MB before the bevels and the set dressing).

Broken variants (`broken`) keep their module's key, box, origin and placement:

| Key | Broken | Proxies |
| --- | --- | --- |
| `arena.door` | a blast hole across the meeting seam: each leaf keeps a 44 cm outer strip, a lower piece to 0.8 m and an upper piece from 2.4 m, torn edges scorched | `leaf-left.outer`, `.lower`, `.upper` and the same for `leaf-right` |
| `arena.cover-low` | a 60 cm stub stands at −x; the rest is torn down to 56 cm | `stub`, `base` |
| `arena.barrier` | a 50 cm stub stands at +x; the rest is torn down to 1 m | `stub`, `base` |
| `arena.crate` | lid gone, sides torn to 46 cm | `base` |

## Collision proxies and Shooter's pieces

`collisionProxies` (and `variants.broken.collisionProxies`) are axis-aligned in the module's frame, `{ name, tag, shape, center, size, rises? }`:

| Proxy | Shooter piece | In centimetres |
| --- | --- | --- |
| `shape: box`, `tag: walkable` (a top to stand on) or `blocked` (solid) | `Block { center, half }` | center = (translation + turned centre) × 100, half = size × 50, x and z swapped at 90° and 270° |
| `shape: ramp` (`tag: walkable`), `rises` | `Ramp { center, half, rises }`, the wedge filling the lower half of its box | `rises` turns with the yaw: `-Z` is `NegZ` at 0°, `NegX` at 90°, `PosZ` at 180°, `PosX` at 270° |
| `tag: trigger` (the jump pad) | `JumpPad { center, half }`, no collider | center = the pad's origin, half = (80, 80) |

The solid modules' proxies fill their box exactly; the doorway's jambs and lintel keep its 2 × 3 m opening free, and the door's two leaves cover the opening (the leaves lap 5 cm into the jambs and lintel visually, not in their proxies). `shooterPieces` in the build script turns a composition into Shooter's pieces; `kits/test/arena.test.ts` checks, for example, that eight `arena.wall-tall` modules are the greybox yard's 16 m wall line `block([-1600, 250, -1200], [800, 250, 30])`, two `arena.walkway`, `arena.support` and `arena.ramp-tall` modules its walkway deck, pillar and 12 m ramp, and `arena.jump-pad` its pads. Shooter may use, replace or ignore the proxies; they are metadata.

- **Doorway and door:** `arena.doorway` carries `doorway` (the opening's box) and `mount` (`arena.door` at the doorway's origin). The door's leaves are the nodes `leaf-left` and `leaf-right`; `open` gives each leaf's slide (±0.95 m along x, into its jamb). Shooter owns opening and closing.
- **Mast:** `arena.hull-mast` carries an anchor `grapple` (kind `grapple-point`) at the ring; Shooter decides what a grapple can hit.
- **Jump pad:** a 1.6 m plate whose top is 2 cm above the floor, its body sunk 5 cm; skip the floor plate under it. Shooter owns its launch.
- **Resupply stations (asset-tooling#941):** `arena.station-energy`, `-fuel` and `-ammo` stand on a 2 × 2 m skid, front +Z toward the robot they serve, each with an anchor `service` (kind `resupply-energy`, `-fuel`, `-ammo`) where it reaches the robot. Their active-state lights are the node `indicator` (charge bars and coil rings, the tank's gauge and the pump's display, the round counter and the chute's frame, plus a lit bay line along the skid's front edge); the rest, beacon included, is `body`. A consumer that merges nodes sees them always lit; one that keeps the nodes can dim or tint `indicator` while the station is idle. The atlas has a cyan and an amber glow and no red one, so the ammunition dispenser's lights are amber like the fuel pump's (a red cell would move the shared atlas and every module's bytes). Shooter decides whether to place the proxies and owns reach, refilling and contention.

## Shipyard hull

The smallest set that composes a walkable exterior hull section, on 4 m modules: `hull-side` plates (4 × 2 m, stacked in 2 m courses, also closing a section's ends), the 45° `hull-shoulder` from a deck's edge down to the side plating, `hull-deck` plates on top, `hull-rib` frame bands across the deck as low cover, and the `hull-mast` with its grapple ring. The `hull` review composition is a 12 m section, 8 m wide and 6 m high: side plates in two courses at z = ±3.75, shoulders from y = 4 to 6, a deck at y = 5.5 (top 6), end plates at x = ±6.25. Shooter places the sections in its drydock and owns the ship landmark and routes.

## Look and materials

The look follows the owner's art direction of 2026-12-13, a reference concept of a bright, saturated industrial drydock: warm white wall panels over a teal band, deep navy frames and posts, chunky orange caps and trims, yellow and navy hazard stripes, cyan light tucked under the caps, glossy blue-grey decks, yellow railings and cranes, an orange assembly arm, and sector signs, name boards and banners as set dressing. It replaces the muted grey look of 2026-11-14.

One opaque material, `arena-metal`, on one 2048 px atlas (colour, normal, ORM and emissive maps), shared by every module, level and variant: thirteen 512 px cells and, for the flat paints, three cells split into four 256 px quarter cells each (`CELLS` in the recipe gives each cell's corner and size). Tiling surfaces repeat per cell size (`TILE` in the recipe) and are cut at the tile lines, which start at the module box's corner, so neighbours continue each other; small parts and the signs are fitted.

| Cell | Look | Tile |
| --- | --- | --- |
| `panel` | warm white satin wall panel, recessed joints at the 2 m edges and at 1 m, steel corner fasteners | 2 m |
| `teal` | the same panel in teal: the walls' lower band, door leaves, low cover, generator housings | 2 m |
| `panel-dark` | dark navy: plinths, sides, undersides | 2 m |
| `deck` | blue-grey floor plate, a fine raised tread in alternating diagonal pairs, joints every metre, smoother wet patches that pick up the sky | 2 m |
| `grate` | ribbed steel grip, eight ribs a metre: ramps and the walkway | 1 m |
| `hull`, `hull-dark` | white and navy hull plating, 2 × 1 m plates breaking joint with rivet lines and faint streaks | 4 m |
| `gunmetal`, `orange`, `yellow`, `white` | satin paints (quarter cells): navy frames, posts and rails; orange caps and trims; yellow railings, cranes and crate corners; white trims | 1 m |
| `steel`, `vent`, `hazard`, `glass` | brushed steel and vents (the robot kit's); yellow and navy hazard stripes; dark blue window glass (quarter cells) | 1 m, 0.5 m (vent) |
| `glow`, `glow-warn`, `pad` | cyan light strips, amber status lights, the jump pad's green-cyan rings (emissive) | 0.5 m, fitted |
| `container`, `crate`, `scorch` | corrugated teal, a navy crate face with the works' white cube mark, blast-blackened torn metal on broken edges | 2 m, fitted, 0.5 m |
| `sign-a03`, `sign-d17`, `sign-logo`, `banner` | the sector signs ("A-03", "D-17" in navy stencil type over orange chevrons), the name board (the teal cube mark, "ASSEMBLY WORKS / DRYDOCK SECTOR") and the teal banner with the white cube mark and yellow bars | fitted |

The signs' type is drawn in the recipe from stroked polylines (`GLYPHS`), no font file. The surfaces are flat-shaded; hard edges come from geometry: at full detail the edges of every box at least 8 cm thick are chamfered by 1.8 cm (`BEVEL`, `BEVEL_MIN`) where both faces are drawn, so they catch a highlight; thin trims and `lod1` keep sharp edges. Recessed panel fields stand between proud posts, rails and caps, cover tops are chamfered, and ramps have hazard-striped kerb tops. Light: one short cyan strip under each wall cap, cyan lights up the corner posts, door and frame lights, guide lights along ramps and walkway fascias, amber status lights on props and hull. Every texture is KTX2 (colour ETC1S sRGB, ORM ETC1S linear, normal UASTC); see [outpost-kit.md](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/outpost-kit.md#textures-on-the-gpu).

**LODs:** `lod1` drops the details (light strips, bands, small trims); it ships only for modules where that at least halves the triangles. Full detail is kept to 60 m, scaled with the module's widest side (`scaledLodDistances`), and `lod1` beyond.

**Determinism:** no randomness: torn edges come from SHA-256 of fixed keys and the textures from numpy's legacy `RandomState`; the mesh is rebuilt canonically (sorted triangles, rounded to 1 µm). Two builds give identical tars.

## Descriptor `arena-kit-descriptor-v1`

Canonical JSON, the `arena-descriptor` attachment of `arena.floor` (`default`), also written as `descriptor.json` next to the tar. Its schema is [`schemas/arena-kit-descriptor-v1.schema.json`](https://github.com/moritzbrantner/asset-tooling/blob/main/schemas/arena-kit-descriptor-v1.schema.json).

| Field | Meaning |
| --- | --- |
| `units`, `up`, `facing`, `handedness`, `origin`, `grid`, `placement` | The frames and grid above. |
| `collision`, `destruction`, `authority` | The proxy rules and what Shooter owns, as text. |
| `assets[]` | In module order: `key`, `category`, `kind` (`module` or `prop`), `origin`, `note`, `box`, `size`, measured `bounds`, `triangles`, mesh `nodes`, `collisionProxies`, `lods`, and `variants` (`default` and, for destructible pieces, `broken`, each with its proxies, triangles, bounds and LODs); the doorway's `doorway` and `mount`, the door's `open`, the mast's `anchors`. |
| `compositions[]` | The review configurations: `{ name, note, items: [{ key, variant?, translation, yawDegrees? }] }`. |
| `lodSelection`, `material`, `sources` | As in the other Shooter kits. |

A consumer reads a module with `readAssetBundleGltf(dir, manifest, "arena.<name>", "default" | "lod1" | "broken" | "broken-lod1")` and the descriptor with `readAssetBundleAttachment(dir, manifest, "arena.floor", "default", "arena-descriptor")`.

## Compositions

| Composition | Arrangement |
| --- | --- |
| `yard` | Ground level: a 20 × 16 m yard closed by 5 m and 4 m walls with corner posts, a doorway with its door, a long lane broken by low cover, a barrier, a crate stack, a container, a generator, wall pipes, a pillar and a jump pad. |
| `heights` | Height: a 6 × 4 m platform with two ramps, a 3 m walkway on supports with its two 12 m ramps, a 7 m tower of platform blocks with a jump pad at its foot, and a 4 × 4 m shed of walls and a doorway under ceiling panels. |
| `cover` | Destruction: low cover, a barrier, crates and a doorway's door, each intact beside its broken variant at the same placement. |
| `hull` | Shipyard: the 12 m hull section above on a drydock floor. |
| `works` | Assembly works (asset-tooling#838, shooter#152): an assembly cradle with the arm reaching into it, a conveyor line leading away, a 3 m walkway with railings over both, and a 5 m crane tower of platform blocks with the hull mast and the crane head on top, its jib reaching back over the line. |
| `drydock` | Drydock (asset-tooling#839, shooter#153): a two-course hull wall whose lower course is the marked livery plate, the bridge canopy on top, the engine nozzle cluster against its stern end and a docking clamp reaching toward its side. |
| `dressing` | Set dressing: a 10 m wall in two courses (the upper one of upper-course modules) with a sector sign and the name board on its front, the other sector sign and a banner on its back. |
| `depot` | Resupply depot (asset-tooling#941, shooter#129): the energy charger, fuel pump and ammunition dispenser side by side in front of a 4 m wall, facing the lane they serve, with low cover at its ends. |

`kits/test/arena.test.ts` checks that they use every module and variant, that their proxies never overlap, that every item rests on the ground or meets another face to face, and that they turn into integer Shooter pieces.

## Edit

The tables at the top of the recipe set the atlas (`CELLS`, `TILE`), the palette and the glows; each module is a short function drawing boxes, prisms and cylinders in its glTF frame. `BOXES` in the recipe and `ARENA_MODULES` in the build script must agree (tested). To see a change in a live Blender, in its own scene:

```python
import bpy, runpy
kit = runpy.run_path("kits/recipes/shooter_arena.py")
kit["use_sources"](runpy.run_path("kits/recipes/combat_robot.py"), runpy.run_path("../asset-tooling/adapters/blender/kit_common.py"))
kit["build"]("arena.doorway", bpy.context.scene.collection, "default", 0)
```

Delete the `arena-metal` material and its `arena-metal-*` images first when you change the atlas.

## Sources

Original geometry and procedurally painted textures from the recipe; the kit uses no third-party files and no paid sources or generators. The catalogued CC0 sci-fi kits (Quaternius's *Sci-Fi Essentials*, Kenney's space kits) are stylised low-poly sets on their own grids and palettes: none has walls, ramps or cover on Shooter's centimetre pieces with matching collision, and adapting them would mean rebuilding them, so the kit is authored on the robot kit's palette and painters instead.

## Review

[`kits/recipes/shooter_arena_review.py`](recipes/shooter_arena_review.py) renders the review sheets in EEVEE from the recipe and the finished kit's descriptor. They go into the pull request, not into Git:

```sh
<blender> -b --factory-startup -P kits/recipes/shooter_arena_review.py -- --descriptor assets/kits/arena/attachments/*.json --out target/review/arena
```

Every panel except the overviews is at Shooter's third-person camera (`camera.rs`: 3.5 m behind the fighter, 0.6 m right of its shoulder, 0.3 m above its 1.65 m eye, a 1.2 rad vertical field of view), behind a 1.8 m capsule stand-in for scale.

- `yard.jpg`: down the lane over low cover; at the doorway; past the container; a three-quarter view of the yard;
- `heights.jpg`: under the walkway toward the tower; from the platform across to the walkway; from the walkway down at the platform and the shed; up the tower from its jump pad;
- `cover.jpg`: the intact and broken lanes, each piece beside its broken twin, and the intact and broken doors;
- `hull.jpg`: on the hull deck between the ribs and the mast; from the drydock floor up at the shoulder; along the deck; an overview;
- `works.jpg` (asset-tooling#838): at the cradle with the arm reaching in; down the conveyor line; from the walkway over the cradle; up at the crane head from the tower's foot; an overview;
- `drydock.jpg` (asset-tooling#839): along the marked hull wall toward the nozzles; at the stern into the bells; under the clamp up at the bridge canopy; an overview;
- `depot.jpg` (asset-tooling#941): at the energy charger, the fuel pump and the ammunition dispenser from 2 m out (their reach); down the line of stations; close, three-quarter, at the charger and the pump; an overview;
- `overview.jpg`: every composition from above; `modules.jpg`: every module, variant and `lod1`.

Shooter has no approved style capture yet; a passing test is not visual approval.

## Tests

`kits/test/arena.test.ts` (no Blender) checks the module table against the recipe's boxes, that every proxy lies in its box on whole centimetres, that the solid modules' proxies fill their box, that the doorway's proxies keep its opening free and the door's leaves cover it, that broken proxies lie inside the intact ones, the yaw and `rises` turns, the compositions (above) and the greybox-yard pieces.

`kits/test/arena-build.test.ts` builds the kit (with `ASSET_TOOLING_BLENDER`) and checks that the tar and bundle verify with every module and variant, one material and four KTX2 textures within its budget, tangents and `COLOR_0`, every level inside its box and the tiling modules filling it, no doorway vertex in the opening, the door's leaf nodes, triangle budgets, LODs that halve, the descriptor against its schema and composition items naming bundle entries.

## Build and check an elevated gallery section

The [Blender workflow](recipes/arena_gallery.py) builds sections for route design. It calls the existing arena module builders and shares mesh data across copies. A [common floor planner](https://github.com/moritzbrantner/asset-tooling/blob/main/adapters/blender/floorplan.py), read from the asset-tooling checkout beside this repository, reserves two opposing 12 m ramps with 4 m landings, a ground lane and a crossing 3 m above it. The kit supplies the decks, rails, supports, generators and cover.

```bash
out=target/gallery
heavy --gpu "$ASSET_TOOLING_BLENDER" -b --factory-startup --python-exit-code 1 -P kits/recipes/arena_gallery.py -- "$out" --width 12 16 --render
heavy kits/test/check-gallery.sh "$out/Gallery12.json" "$out/Gallery16.json"
```

Open **Galleries.blend** and switch scenes. Hide **Upper** to inspect ground cover. Choose even widths from 12 to 32 m. The renders include a plan and two 1.65 m eye-height views. The JSON is the source placement list for that build. Moving a mesh by hand will not update the list. Regenerate after changing the plan.

Each placement uses a kit key, an integer XYZ position in centimetres (+Y up), and yaw in degrees. The [check](test/gallery.rs) reads the simulation's module table, builds the physical world and checks each route both ways with `Arena::clear_walk`. It also casts downward every 10 cm to catch unsupported spans. Remove the centre walkway at [0, 260, 0] from a disposable copy to see a support failure. It is compiled in a temporary folder against `crates/shooter-sim`.

These studies use the arena recipe and its collision proxies. They do not register an arena. The simulation decides deployment, map layout, spawns and match balance. Route checks use the reference fighter dimensions. Check articulated robots and camera sightlines in play before adopting a layout.

## Compare combat layouts

Use the gallery recipe with `--arena split cargo`. The defaults are 40 × 64 m and 44 × 64 m. Each adds 6 m per side to the gallery width. Choose an even gallery width from 12 to 32 m and a depth of 56 to 80 m in steps of 4. Use a separate output directory per depth because the scene names use the layout and gallery width. Split sends players around both sides of a tall divider. Cargo occupies the inner route with a freight container, forcing the detour toward the perimeter. Both keep a lower path to the central objective, opposing ramps and a crossing 3 m overhead. Compare the same width before varying the span.

```bash
out=target/combat
heavy --gpu "$ASSET_TOOLING_BLENDER" -b --factory-startup --python-exit-code 1 \
  -P kits/recipes/arena_gallery.py -- "$out" --arena split cargo --width 28 32 --depth 64 --render
heavy kits/test/check-gallery.sh "$out"/{Split,Cargo}{28,32}.json
```

Open **Combat.blend**. In the Outliner enable the monitor column under restriction toggles and turn on the scene's **Routes** collection. Cyan traces the ground, orange marks elevated routes and ramps, green marks the four proposed starts and pink marks the objective. Guides show through walls for plan inspection. Hide them again for sightline review. They stay out of camera renders and kit placements. The court and flank captures use the same eye height as the gallery. To sweep all widths, omit `--render`, use `--width {12..32..2}` in Bash and pass the resulting manifests to the same checker.

Schema 3 keeps the gallery coordinate frame. Width and depth are in metres. The checker still accepts the original schema 2 studies at 40 m depth. The two spawn arrays contain feet positions in centimetres. Route points at identical XYZ locations connect. Each sightline records two feet positions and whether the view between them should be open at 165 cm above each endpoint. Keep a junction at each route connection when extending a layout.

The checker verifies the tile grid independently of the simulation floor, checks connected routes, tests each start with its neighbour excluded and casts against the actual collision proxies. It checks views to opposing starts, the objective and both bridge ends, plus the intended open centre and blocked flank views. It drives the default robot from each start to the centre, up both ramps across the deck and around each flank in separate sessions. Remove the tall walls at Z ±2700 cm at default depth from a disposable copy to expose a spawn, or delete one floor placement to test the grid check.

To add a flank, keep the common courts and gallery in `combat`, connect both ends at Z ±800 cm, add the layout to the CLI choices and declare the expected path count in the checker. Exercise the new path in the Blender test at equal width. The scripted drive expects axis-aligned legs. These are authoring candidates. Test weapon angles, destructible cover, heavy builds and actual matches in Shooter before choosing spawns or registering a map.


### Pickups and refills

- In **Pickups**, the purple plate above the objective marks the rail capacitor. It boosts an equipped rail gun. Green plates on both outside flanks grant thrusters. The floating models use the same Blender meshes as the game export. Only `modulePads` enters the simulation, with the game's pickup keys and centre coordinates. A standalone weapon drop would need a new Shooter rule.
- Both halves have an ammo dispenser on the centre approach and energy and fuel stations on opposite flanks. Swapping ends turns the layout 180°. Each station has a kit placement with separate body and indicator meshes plus a `stations` entry with its resource key, base and service point. Approach the front from the crossing, 1.75 m from the base. The kit supplies physical proxies. Shooter controls stock, reach, activation and the carried module.
- The same checker installs these records on a temporary Shooter arena, checks the carried module after the bridge and outside routes, and drives to each service point. It drains the matching store and holds refill for one ammunition interval, checking both the serving station and the gain. Reverse an ammo dispenser in the placement manifest or lower the capacitor to ground level to see the checker reject it.
- Adding a resource requires a supported Shooter key and a matching placement or pad preview. Keep the service or pickup point on the connected path graph and test it with the real simulation. The gallery only writes preview files. Shooter imports reviewed manifests and hides the generic station markers wherever the matching kit models are present.

### Export the pickup models

Both named objects share the origin. Shooter chooses one by its pad key and places it above the plate.

```sh
heavy "$ASSET_TOOLING_BLENDER" -b --factory-startup --python-exit-code 1 \
  -P kits/recipes/arena_pickups.py -- crates/shooter-client/assets/pickups.glb
heavy bun test kits/test/halls.test.ts
```

For another collectible, define the silhouette in `arena_pickups.mesh`, add its key to the export loop and the simulation, and check its clearance and active material in the gallery and client. Keep the Blender origin, metre scale and Y-up export. The client tints the illuminated surfaces to match the pad. The GLB contains no gameplay state.

## Build the industrial module library

Use the gallery for architectural studies before committing to a map. The modules reuse
the arena kit's atlas, bevels, conveyor frame and crate. They leave the finished kit
and the simulation untouched.

```sh
out=target/industrial
heavy --gpu "$ASSET_TOOLING_BLENDER" -b --factory-startup --python-exit-code 1 \
  -P kits/recipes/arena_bays.py -- "$out" --export --render
heavy bun test kits/test/halls.test.ts
```

Open `Industrial.blend`, play **Transfer hall** at 24 fps and scrub frames 1 and 73
for the two landings. Inspect the wire boxes in **Clearances**. The car's deck and
rails follow its motion. The other boxes stay fixed. In the Asset Browser choose
Current File or add the output directory as a library. Drag a collection from the
browser, then place another by matching its socket empties. Use one LOD per placement.
The two Parts scenes show both sets separately. Omit `--render` to skip the stills.

| Collection | Footprint in metres | Connection |
| --- | --- | --- |
| passage | 4 × 4 | Through route along Z, roof route 3 m above it |
| canopy | 8 × 4 | Repeat along Z for a covered court with 6 m between supports |
| freight | 4 × 4 | Match both passage routes. Allow a 25 cm recess under the car |
| belt | 2 × 1.2 | Repeat along X at 2 m intervals. The tread top is 0.958 m high |
| scanner | 2 × 2 | Replaces one belt section. Keep room for the posts on both sides |

`Industrial-0.glb` and `Industrial-1.glb` contain the spaced inspection rows with
one material per file. Use the named root inside each instance to discard the row
offset. `Industrial.json` records that offset as `at` and gives local sockets, mounting
bounds, triangle counts, moving parts and coarse collision boxes in glTF metres
(+Y up). Resolve a box's `node` through the module's `nodes` table before applying
motion. The cargo and review floor are staging only. The lift and tread clips show
motion for inspection. Rider transport, collision response, timing and balance belong
to the game.

To extend the library, declare the mounting envelope in `SIZES` and register a builder
in `BUILDERS` in [arena_bays.py](recipes/arena_bays.py). Set `m.node`
before its shapes and proxies, use `detail=True` for removable trim, and register
matching sockets in both levels. Add a connection example to Transfer hall and check
the new opening and exported nodes in [the Blender test](test/bays.py).

## Assemble industrial halls

Use the [hall generator](recipes/arena_hall.py) to build themed layouts from the
same collections you can place manually. The maps Helix, Terminal and Foundry are built
from it by `scripts/hall-layouts.py` ([README](../README.md), "Rebuild the hall maps"). For
a study of its own, with Blender's path in `ASSET_TOOLING_BLENDER`, run

```sh
out=target/halls
heavy --gpu "$ASSET_TOOLING_BLENDER" -b --factory-startup --python-exit-code 1 \
  -P kits/recipes/arena_hall.py -- "$out" --theme all --width 24 --depth 36 --seed 73 --render --export
heavy bun test kits/test/halls.test.ts
```

Omit `--render` for fast authoring without stills. Omit `--export` to skip the assembled
GLBs. Use a separate output directory for each comparison so an earlier export cannot
be mistaken for a new build.

### Explore and edit

Open `Hall.blend`. Pick a scene and play the six-second camera sequence. Frames 1,
37, 73 and 109 start at the production floor, bridge, service passage and crossing.
For free movement, leave camera view with Numpad 0 and use View → Navigation → Walk
Navigation. Use the viewport shading menu for Material Preview or Rendered. The
inspection lights and Foundry haze are authored in Blender. In Clearances turn on
overlays (use the viewport overlay toggle) to inspect box parents.

- **Bottom up.** In Asset Browser → Current File, drag a collection from Library 0
  or its matching lower-detail collection from Library 1. Use the in/out empties and
  the ramp foot/top sockets. Bridge roots sit 40 cm below the walking surface.
  Linked copies share geometry. Make a collection local before modifying one instance.
- **Top down.** Choose a theme, width from 24 to 64 m and depth from 36 to 80 m,
  in steps of four metres. At 36 m depth the generator shortens the approach ramps
  to leave two metres at their feet. Wider halls get longer bridges. Foundries add sheltered work areas, laboratories
  add bench rows and turbine halls add supply equipment where space permits. The seed
  controls surface weathering and selected cargo and equipment placements. Regeneration rebuilds the scene. Save manual edits separately.

| Theme | Distinguishing geometry |
| --- | --- |
| foundry | Twin flues, pouring ladles, robotic production line and travelling hoist |
| laboratory | Vaulted spine, observation windows and instrument benches on resin |
| terminal | Open asphalt yard, two straddle cranes, reefer stacks and a dispatch cabin |
| reactor | Annular containment, segmented shield banks and metal service floors |
| dam | Tall buttresses, clerestory bays, floodgate, turbine rows and penstocks |

The five layouts share the end ramps, lift and bridge sockets. Each builder in
[hall_plan.py](recipes/hall_plan.py) controls the rest of the floor plan.
Only the foundry has the continuous industrial side passages. Compare the same
entry and gallery camera markers across scenes to review the different silhouettes.

These are industrial interiors and yard studies. The dam scene represents the
machine room. It contains no water simulation. The game owns movement, collision
response and balance.

### Reuse and verify

The [planner](recipes/hall_plan.py) emits metre placements, with `turn`
in quarter turns about glTF +Y. Extend [the part registry](recipes/hall_parts.py)
for new envelopes, mesh builders, material choices, connectors and proxies.
The [architectural modules](recipes/hall_architecture.py) register through
that same path. Choose a shell finish in the hall generator and set its grain,
roughness, relief, metallic response and optional joint pitch in the surface bake.
Keep the joints independent of the stochastic texture. Update the character checks
with a geometric condition for each new layout, such as a ring centred on every core.
The footprint sweep also reserves the swept lift box and the bridge headroom. Use the
existing arena primitives for details. Both detail levels use the same plan.
`Hall.json` records local proxies and socket positions. For a ramp, interpolate between
the two named sockets in its slope record. The shell mesh and its `shells` boxes share the same floor, recess, walls and roof cuts.
The saved GLBs are static assemblies at frame one. Use the Blender library for
lift, crane, tread and camera animation. A production consumer still needs to drive moving parts and attach their proxies.

The [surface bake](recipes/hall_surface.py) follows the triangle lattice
in render-engine's `hex_cell` with periodic indexing, quarter-turns and seeded offsets.
The input relief covers 4 m. Three neighbouring samples blend into a 32 m repeat
before deriving normals and roughness. The packed maps work with standard glTF
sampling. Keep directional markings and trim on the arena atlas. See the
[material policy](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/material-sampling.md). The bake has a finite repeat and does
not reproduce the runtime shader pixel for pixel.

[The integration test](test/halls.py) checks all allowed footprint
pairs in the planner, reopens the default five Blender scenes and inspects all ten
GLBs. It rejects a missing centre span and an unblended repeated height field.
These checks cover placement and sampling. They do not prove gameplay accessibility.
