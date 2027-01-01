# Shooter combat robot parts

Modular robot parts for the [Shooter](https://github.com/moenarch-games/shooter) beta's socket-grid robots ([asset-tooling#595](https://github.com/moritzbrantner/asset-tooling/issues/595), Shooter Atlas D2.i70.\*, shooter#71). A robot is a free-form tree of parts on a 20 cm surface-cell grid; this kit draws the parts and defines the socket, frame and origin convention that the weapon kit ([asset-tooling#594](https://github.com/moritzbrantner/asset-tooling/issues/594)) and the wheels and tracks kit ([asset-tooling#634](https://github.com/moritzbrantner/asset-tooling/issues/634)) share.

It is a reproducible Blender recipe, [`kits/recipes/combat_robot.py`](recipes/combat_robot.py), built to the [kit standard](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/kit-standard.md) and committed in `assets/kits/robot`, where the client reads it. Its descriptor names the kit `shooter-combat-robot`. It is original procedural work with no third-party assets (see [Sources](#sources)).

**What is in it.** The kit has the eighteen static parts (the repair module since asset-tooling#742, the mount rails and the adapter since asset-tooling#743, the fuel tank, generator, engine and combustion chassis since asset-tooling#837), the hinge and rotor joints with their axis frames, and the leg with its joint chain and reference walk clips. Every part is a closed surface, so it renders attached or detached on its own. Wheels and tracks are in the [locomotion kit](locomotion.md) and weapons in the [weapon kit](weapons.md).

**Retired: `robot.core`.** Shooter removed the control core from its catalog (shooter#89): a robot's root chassis is now its vital part. The kit no longer builds `robot.core` (models, LODs and descriptor entry are gone, asset-tooling#649), and no review build uses it. The atlas keeps its glow cell, so the layout does not move; the generator (asset-tooling#837) now uses it. Shooter owns the vital-part rule; the kit draws no cue for it.

## Build

```sh
ASSET_TOOLING_BLENDER=<blender> bun kits/robot.ts [--textures half]
```

[`kits/robot.ts`](robot.ts) runs the recipe once per part, variant and level, adds tangents and `COLOR_0`, writes the descriptor and encodes the shared atlas to KTX2. It needs KTX-Software's `ktx` CLI, but no network, GPU or LFS payloads, and takes a few minutes.

## Parts

Each part's key, cells and socket faces are Shooter's catalog row (`crates/shooter-sim/src/robot.rs`, `parts`; `robot.battery` from shooter#79). Cells are the part's x × y × z (width × depth × height) in 20 cm units.

| Key | Cells | Sockets | Triangles (LOD0 / lod1 / lod2) | Look |
| --- | --- | --- | --- | --- |
| `robot.chassis.20x40x80` | 1 × 2 × 4 | 28 | 568 / 120 / 12 | pale grey painted section, a recessed coupling on every cell |
| `robot.chassis.40x40x80` | 2 × 2 × 4 | 40 | 792 / 152 / 12 | |
| `robot.chassis.40x60x80` | 2 × 3 × 4 | 52 | 1,016 / 184 / 12 | |
| `robot.beam.20x20x40` | 1 × 1 × 2 | 10 | 220 / 60 / 12 | dark navy structural beam, couplings on every cell |
| `robot.beam.20x20x80` | 1 × 1 × 4 | 18 | 380 / 92 / 12 | |
| `robot.sensor` | 1 × 1 × 1 | – | 220 / 84 / 36 | a housing with a large lens looking along the part's +x, side vents |
| `robot.battery` | 1 × 2 × 1 | – | 524 / 132 / 24 | one large cell along y in a cradle, a lit green charge window on top |
| `robot.armor.plate` | 2 × 2 × 1 | – | 262 / 44 / 12 | an teal faceted plate on two brackets; `damaged`: holed, dented, scorched, a corner shot away |
| `robot.joint.hinge` | 1 × 1 × 1 | 1 (top) | 752 / 264 / 24 | a hinge servo: white cheeks on a gunmetal base, each with an orange drive cap round a cyan lit ring, hold a gunmetal knuckle on the part's x; the knuckle carries the moving plate (a teal underplate, a white top with the coupling) with a cyan pointer on its front, so its pitch reads |
| `robot.joint.rotor` | 1 × 1 × 1 | 1 (top) | 448 / 196 / 24 | a turret ring: a gunmetal flange under a white octagonal drum with an orange front mark, a cyan lit seam, and the moving turntable: an octagonal band, teal with orange corners (so a turn reads), a white shoulder, a cyan pointer on its front and the coupling on top |
| `robot.leg` | 1 × 1 × 4 | – | 1,984 / 972 / 48 | a self-contained 80 cm leg from a hip bracket on the mount face to the sole: white cheeks with orange drive caps; a lofted white thigh shell, wide at the hip with a front keel, teal flank and back plates, cyan lights and a piston behind; an orange knee cap over a tapered white shin with an angular teal shin guard, a teal calf plate, cyan lights and a calf piston; a two-toed foot with orange toe caps, a teal heel and a steel spur, its toes along the part's +y |
| `robot.repair-module` | 1 × 1 × 1 | – | 508 / 152 / 36 | a field repair module (shooter#61): a round drum with a hazard band on a square flange, an elbow knuckle between cheeks and a nozzle tilted up towards the part's +x that flares to a lit emitter lens; its `emitter` anchor is the lens |
| `robot.mount-rail.20x40` | 1 × 2 × 1 | 2 (top) | 264 / 48 / 12 | a mounting rail (shooter#126) lying along the part's y: a gunmetal footing, a navy web with grilles and hazard end caps, and one hardpoint plate per cell on top, each with its coupling |
| `robot.mount-rail.20x80` | 1 × 4 × 1 | 4 (top) | 448 / 72 / 12 | the same rail, four hardpoints long |
| `robot.adapter` | 1 × 1 × 1 | 5 (all but the mount face) | 184 / 24 / 12 | an adapter block (shooter#126): a hazard-striped flange on the mount face and a white hardpoint plate with its coupling on each free face; the plates leave its vertical edges notched, unlike the beams' navy cuboids |
| `robot.fuel-tank` | 1 × 1 × 1 | 1 (top) | 504 / 100 / 12 | a fuel tank (shooter#128): an teal drum with steel bands and a hazard band in a four-post gunmetal frame, a filler neck with a hazard cap on the part's +x and a hardpoint plate on top |
| `robot.generator` | 1 × 1 × 1 | – | 348 / 72 / 24 | a generator (shooter#128): a gunmetal housing with side grilles, an exhaust stack and a hazard fuel inlet on top, and an alternator drum on the part's +x whose end glows orange (the spare glow cell) |
| `robot.engine` | 1 × 2 × 1 | – | 892 / 128 / 12 | a combustion engine (shooter#130): a crankcase on a base plate, three inline finned cylinders under a pale valve cover, an exhaust manifold on the part's +x, an air filter on its −x and a crank pulley on its −y end |
| `robot.chassis.combustion.20x40x80`, `.40x40x80`, `.40x60x80` | as the electric chassis | 28, 40, 52 | as the electric chassis | the combustion chassis (shooter#130): the electric chassis' cuboid and couplings with an teal rim; lod1 and lod2 draw teal plates without couplings |

The triangle counts are from the build of 2026-11-14 (the parts added since asset-tooling#742 from 2026-12-06, the leg, hinge and rotor from 2026-12-13, asset-tooling#1131); the descriptor carries each build's own. The sensor, battery, plate, leg, repair module, generator and engine have no sockets (Shooter's `Faces::NONE`), so nothing mounts on them; the hinge and rotor have one, on their moving top (Shooter's `Faces::TOP`, socket 0). A mount rail has one hardpoint per cell on its top and the fuel tank one on its top (`Faces::TOP`), and the adapter one on each of its five free faces (`Faces::EXPOSED`, every face but the mount face; `SOCKET_FACES.EXPOSED` in `src/socket-grid.ts`).

**Bundle entries.** Every part has `default`, `lod1` and `lod2`; the plate also has `damaged`, `damaged-lod1` and `damaged-lod2`, with the same outline and hit proxy. The hinge, rotor and leg have the same skin and joint nodes at every level (lod2 is one box per moving piece), and every leg level carries the walk clips. Levels end at 60 m and 180 m for a piece up to 1 m across, scaled with its widest side (`scaledLodDistances`), in the descriptor's `lodSelection` and per-part `lods` (variant `lods` under `variants`). On chassis and beams, lod1 draws each coupling flat in the texture and lod2 is the bare cuboid with one flat coupling drawn over each face, which keeps lod1's average tone.

**Materials and textures:** one opaque material, `robot-metal`, on a 2048 px KTX2 atlas of colour, normal, ORM (occlusion, roughness, metallic) and emissive. Its 512 px cells, and 256 px quarter cells for the flat paints, hold the couplings (white, teal and orange on the chassis, navy on the beams, plus their flat lod1 versions), paint, gunmetal, steel, hazard stripes, vents, the teal, orange and white accent plates, rubber, the cyan light strips of the legs and turret joints (`glow-cyan`, since asset-tooling#1131), a glow cell (the retired core's, since asset-tooling#837 the generator's alternator), the lens, the charge window, the armor and its damage, and the housings' panels. The glow of the lens, the charge window and the cyan strips is in the emissive map, at glTF emissive strength 1. Every part draws in one call.

**Palette:** after the owner's art direction of 2026-12-13 (a bright, saturated industrial look; the [arena kit](arena.md) follows it), the chassis paint is a warm white, the beams navy, the armor teal, the hazard stripes orange on gunmetal and the housings' panels dark slate; gunmetal, steel and the cyan lens stay. The weapon and locomotion kits take the palette from this recipe. Each electric chassis draws a hashed share of its socket cells with teal (22 %) and orange (10 %) couplings (`ACCENT_TEAL`, `ACCENT_ORANGE`) and the rest with light white plates round dark bores, so a robot reads as white blocks with dark sockets and colour accents, after the reference.

## Socket-grid convention

This is the contract every socket-grid kit shares. asset-tooling's `src/socket-grid.ts` implements it, and `test/socket-grid.test.ts` there checks it against Shooter's numbering.

- **Units and axes:** metres, +Y up, right-handed glTF. A part's own x, y and z (Shooter's part frame, z its height) are glTF **+X, −Z and +Y**. The mount face is the part's −z face (glTF −Y).
- **Origin, the mount anchor:** the centre of the base's first cell (0, 0) on the mount face. The part's cuboid runs from (−0.1, 0, 0.1) to (0.2·x − 0.1, 0.2·z, 0.1 − 0.2·y), and no geometry leaves it (the test checks every level and variant), so parts on neighbouring sockets never clip.
- **Sockets:** one per surface cell on each face the part type declares, at the cell's centre on the face. Each face's grid has the axes of Shooter's `Face::grid` (u × v is the outward normal; cells count from the cuboid's minimum corner):

| Face | Normal | u | v |
| --- | --- | --- | --- |
| PosX | +X | −Z (part y) | +Y (part z) |
| NegX | −X | +Y (part z) | −Z (part y) |
| PosY (part +y) | −Z | +Y (part z) | +X (part x) |
| NegY (part −y) | +Z | +X (part x) | +Y (part z) |
| PosZ (part +z) | +Y | +X (part x) | −Z (part y) |
| NegZ (part −z) | −Y | −Z (part y) | +X (part x) |

- **Numbering:** faces in the order PosX, NegX, PosY, NegY, PosZ, NegZ (only the declared ones), then row by row: `id = (sockets of earlier faces) + v · columns + u`. This is Shooter's `PartType::socket`, so a 20 × 40 × 80 cm chassis has 28.
- **Mounting:** a child sits on one parent socket with its mount anchor on the socket, its +X along the socket's u, its −Z along v and its +Y along the normal. Its base then covers cells (u + i, v + j) of the face, as Shooter's footprint does. Shooter's orientation (binary angles, 65 536 a turn: yaw about the normal, then pitch, then roll, intrinsic Z-Y-X in the socket's (u, v, normal) frame) turns it about the mount anchor, so a quarter-turn yaw turns the footprint exactly as Shooter's does. In matrices: `child = parent · T(socket.position) · [uAxis vAxis normal] · R(yaw, pitch, roll) · C`, where `C` takes glTF +X, +Y and +Z to (1, 0, 0), (0, 0, 1) and (0, −1, 0).
- **Joints and anchors** (`joints[]`, `anchors[]`): a joint is a named motor axis (`kind` such as `hinge`, `rotor`, `wheel` or a leg sub-joint, its `origin`, unit `axis`, optional `node`, `parent`, `movingSockets` and `range` in radians). An anchor is a named point and direction that is not a socket, such as a muzzle, a mod mount or a foot's contact point. Both are in the part's glTF frame; see [Joints](#joints) for their meaning.

## Joints

The hinge, the rotor and the leg turn about axes that Shooter drives physically (shooter#73, physics-engine revolute joints). The kit only describes where the axes are and draws the parts so they turn cleanly; Shooter owns limits, torque, motion and gait.

| Part | Joint (`kind`) | `node` | `origin` | `axis` | Moving side | `range` (visual clearance) |
| --- | --- | --- | --- | --- | --- | --- |
| `robot.joint.hinge` | `hinge` (`hinge`) | `hinge` | (0, 0.1, 0) | (1, 0, 0), the part's x | socket 0 (top) | −π/2 … π/2 |
| `robot.joint.rotor` | `rotor` (`rotor`) | `rotor` | (0, 0.1, 0) | (0, 1, 0), the part's z: the socket normal | socket 0 (top) | continuous |
| `robot.leg` | `hip` (`leg-hip`) | `hip` | (0, 0.08, 0) | (1, 0, 0) | thigh, knee, shin, foot | −1.2 … 1.2 |
| | `knee` (`leg-knee`, parent `hip`) | `knee` | (0, 0.43, 0) | (1, 0, 0) | shin and foot | 0 … 2 |
| | `ankle` (`leg-ankle`, parent `knee`) | `ankle` | (0, 0.73, 0) | (1, 0, 0) | foot | −1 … 1 |

- **Zero and sign.** Zero is the pose as modelled (the leg straight, the hinge plate level). A positive angle turns right-handed about `axis`. On the leg, the part's +y (glTF −Z) is the toe's direction; a positive hip angle swings the leg back, a positive knee angle folds the shin back with the knee forward, and the ankle levels the foot.
- **`range`** is the angle the visual turns through without one piece entering another. It is not a gameplay limit.
- **The leg's anchor** `sole` (`foot-contact`, on node `ankle`) is the sole's centre at (0, 0.8, −0.01): `normal` (0, 1, 0) points out of the sole, along the leg away from the hip, and `up` (0, 0, −1) is the toe.
- **The repair module's anchor** `emitter` (`repair-emitter`, no node: the part does not articulate) is the centre of its lens at (0.012, 0.181, 0), `normal` (0.6, 0.8, 0) along the nozzle. The lens glows in the shared emissive map at all times; a client that wants a repair cue draws its beam or glow from this anchor while a repair runs (Shooter owns repair and its effects).
- **Revolute joints.** For an engine whose revolute joint takes a local anchor and a local axis per body (physics-engine's `RevoluteJoint { anchor_a, anchor_b, axis_a, axis_b }`, Rapier's): body A is the joint part, with `anchor_a = origin` and `axis_a = axis` as they are; body B is the child on the moving socket, with the same point and axis carried into its own frame through its mount. `revoluteFrames(joint, socket, orientation)` in `src/socket-grid.ts` computes both; for a child mounted unturned on a hinge it gives `anchor_b = (0, −0.1, 0)`, `axis_b = (1, 0, 0)`. At rest both bodies agree, so the engine's zero-angle reference can be any vector perpendicular to the axis (`RevoluteJoint::perpendicular(axis)`). The leg's sub-joints are inside one Shooter module (a beta leg is one part), so they matter only for drawing it.

**In the glTF.** An articulated part is one mesh, skinned rigidly to a bone chain (`base`, then the joints); every vertex has weight 1 on one bone, and no vertex is shared between bones. Each joint node rests unrotated at its `origin`, so its local axes are the part's: turning a joint is setting that node's rotation to the angle about `axis`. Children mounted on the moving socket follow the joint node. The skinned mesh is a root node beside its skeleton, as glTF expects.

**Walk clips (reference only).** Every level of `robot.leg` carries two looping glTF animations that turn `hip`, `knee` and `ankle` only (rotation channels, sampled at 30 frames a second), in place (the hip mount does not move). Shooter moves legs physically; these clips are for previews and for comparing gaits.

| Clip | Cycle | Stride | Planted | Body speed | Phase per leg |
| --- | --- | --- | --- | --- | --- |
| `walk-biped` | 1.0 s | 0.36 m | 60 % | 0.6 m/s | left 0, right 0.5 |
| `walk-quadruped` | 0.8 s | 0.28 m | 70 % | 0.5 m/s | rear-left 0, front-left 0.25, rear-right 0.5, front-right 0.75 |

While a foot is planted, its ankle slides back in a straight line 0.6 m from the hip (the sole 0.75 m below the mount face), so a body carried forward at the stated speed with its mount face 0.75 m up keeps planted feet still on the ground. Phase is the fraction of a cycle each leg runs ahead. The same cycle is `leg_pose(clip, phase)` in the recipe.

## Attach and detach

Shooter detaches and destroys parts one by one, so each part draws on its own:

- every level of every part is a closed surface (no open edge, tested), with a finished mount face: a part falling away shows no hole, and the parent's socket it leaves shows the coupling every free socket shows;
- a part is its own glTF scene (one mesh, and a skeleton if it articulates) and nothing leaves its cuboid at rest, so hiding, moving or dropping one part changes nothing else;
- on the hinge, rotor and leg each moving piece turns about a knuckle centred on its axis, held between cheeks on the fixed side, so a turned joint opens no gap and every piece stays whole.

No decals or sparks ship: scorch marks and sparks on a lost part are optional in asset-tooling#595 and belong to Shooter's effects.

## Descriptor `socket-grid-kit-descriptor-v1`

The descriptor is canonical JSON, the `socket-grid-descriptor` attachment of `robot.chassis.20x40x80` (`default`): the one file in `assets/kits/robot/attachments`. Its schema is [`schemas/socket-grid-kit-descriptor-v1.schema.json`](https://github.com/moritzbrantner/asset-tooling/blob/main/schemas/socket-grid-kit-descriptor-v1.schema.json).

| Field | Meaning |
| --- | --- |
| `schema`, `kit`, `units`, `up`, `handedness`, `cell` | `"socket-grid-kit-descriptor-v1"`, `"shooter-combat-robot"`, `"metre"`, `"+Y"`, `"right"`, `0.2` |
| `frame`, `faces`, `socketNumbering`, `mounting` | The convention above, as data and as rules. |
| `lodSelection` | The kit standard's projected-bounding-sphere rule. |
| `authority` | What Shooter owns (below). |
| `parts[]` | Per part: `key`, `kind`, `cells`, `socketFaces`, `cuboid` (from the cells), measured `bounds`, `triangles`, `mount` (the mount anchor's frame), `socketCount` and `sockets[]` (`id`, `face`, `u`, `v`, `position`, `normal`, `uAxis`, `vAxis`), `joints[]`, `anchors[]`, `hitProxies[]`, `lods` and `variants`. |
| `parts[].hitProxies` | One box (`center`, `size`, tag `hit-proxy`) round the part's full-detail bounds: a non-authoritative visual hit proxy. |
| `parts[].joints`, `parts[].anchors` | The joint axes and anchors of [Joints](#joints); empty for parts that do not articulate. |
| `compositions[]` | The review builds (below), each item with its `key`, `variant` or `placeholder: true` and `cells`, its `parent`, `socket` (id, `face`, `u`, `v`), `orientation`, and the resulting `translation` and `rotation` (quaternion x, y, z, w) in the build's frame, at rest. A root item's `orientation` turns it as if it stood on a socket on the ground (u = +X, v = −Z, normal +Y). |

**Authority.** Shooter owns the part IDs and footprints, hit state, damage, collision, motion, attachment legality and assembly. The kit's sockets, hit proxies and compositions are presentation data derived from Shooter's catalog; when Shooter changes a part's cells or socket faces, update `ROBOT_PARTS` in the build script and rebuild.

## Compositions

- **`humanoid`:** Shooter's `HEAVY` build exactly (the medium chassis as the torso, a battery on its back, the sensor on top, a long beam per arm, two legs below, the rail gun along the left arm, the blade on the right arm's tip, the rocket launcher on top, the grapple on the chest), plus one armor plate on the chest. It faces +X and stands with its legs' feet at y = 0.
- **`robo-dog`:** the medium chassis turned a quarter (pitch) to lie along +X as the body, four legs on its underside at the corners, a sensor head on a hinge at the front that nods, a battery on its back and an armor plate on each flank (one damaged).
- **`mini-tank`:** the large chassis lying along +X on two tracks underneath, a rotor on its deck with a short riser, a hinge on the riser's front and the rail gun on the hinge, so the gun turns and pitches; the sensor and a battery on the deck and an armor plate on the nose.
- **`turret`:** a stationary build: the large chassis as a pedestal with armor plates (one damaged) on its front and side, a battery on its back, a rotor on top, a short riser beam, a hinge on the riser's front and the medium chassis on the hinge as a horizontal gun housing, with the sensor on top, an armor plate on its side and the rail gun on its muzzle end.

Every build faces +X. Parts other kits make (`robot.wheel`, `robot.track` and the `weapon.*` modules) are listed as placeholders with their catalog cells. `kits/test/robot.test.ts` checks that every build assembles flush, with no two cuboids overlapping and every child touching its parent, that the legs' toes face +X and their joints turn about a sideways axis, that rotors turn about up and that the gun hinges pitch.

## Edit

The tables at the top of the recipe set the recess (`RIM`, `WALL`, `RECESS`), the colours and the atlas layout (`CELLS`). Each part is a short function in its `parts` section. To see a change, run the recipe in a live Blender (for example through the Blender MCP), in its own scene:

```python
import bpy, runpy
kit = runpy.run_path("kits/recipes/combat_robot.py")
kit["use_common"](runpy.run_path("../asset-tooling/adapters/blender/kit_common.py"))
kit["build"]("robot.sensor", bpy.context.scene.collection, level=0)
```

An articulated part comes back parented to its armature (`obj.parent`, `<key>.rig`): pose it through `rig.pose.bones[...]`, and the leg's walk clips are NLA tracks on the armature. Delete the `robot-metal` material and its `robot-metal-*` images first when you change the atlas: it is painted once per session. Blender's X, Y and Z are the part's own x, y and z, so a part built there is in Shooter's frame (the glTF exporter turns it to +Y up).

## Sources

The catalogued Quaternius *Sci-Fi Essentials Kit* (`quaternius.sci-fi-essentials-standard-models`, CC0) was checked first: it has creatures, guns and props but no modular robot parts, and its stylised low-poly look does not fit the brief. Kenney's and Poly Haven's CC0 libraries have no part on a 20 cm socket grid either. Every part is therefore original geometry and every texture is painted procedurally by the recipe; the kit uses no third-party files.

## Review

`kits/recipes/combat_robot_review.py` renders chosen parts in EEVEE: from four sides, by level, and mounted on a chassis at gameplay scale and closer. The sheets go into the pull request, not into Git.

```sh
<blender> -b --factory-startup -P kits/recipes/combat_robot_review.py -- --out target/review/robot --parts robot.repair-module --name repair-module
```

| Parts | `--parts` and `--name` | How they are mounted |
| --- | --- | --- |
| mount rails and adapter (asset-tooling#743) | `robot.mount-rail.20x40,robot.mount-rail.20x80,robot.adapter`, `mount-rails` | `--mounts robot.adapter:1:0:0 --extras robot.mount-rail.20x80:0.6:-0.1:0:0,robot.sensor:0:0.2:1.0:0,robot.repair-module:0.2:0:1.0:0` |
| fuel parts (asset-tooling#837) | `robot.fuel-tank,robot.generator,robot.engine,robot.chassis.combustion.20x40x80,robot.chassis.combustion.40x40x80,robot.chassis.combustion.40x60x80`, `fuel-parts` | `--mounts robot.fuel-tank:0:0:0,robot.generator:0:1:0,robot.engine:1:0:0 --extras robot.chassis.combustion.40x40x80:-0.7:0:0:0,robot.chassis.combustion.20x40x80:-1.1:0:0:0,robot.chassis.combustion.40x60x80:-0.7:-0.9:0:0` |

The turret, the mini-tank and the loadouts are drawn whole by the review recipes of the [weapon](weapons.md#review) and [locomotion](locomotion.md#review) kits. Placeholder parts are drawn as translucent purple boxes. Shooter has no approved style capture yet; a passing test is not visual approval.

## Tests

`kits/test/robot.test.ts` (no Blender) checks the catalog rows and socket counts, the joint frames (unit part axes on the centre line, pivots inside the part, the moving socket on the top beyond the pivot), the revolute frames a child gets, and that the compositions assemble flush without overlaps and articulate as intended.

`kits/test/robot-build.test.ts` builds the kit (with `ASSET_TOOLING_BLENDER`) and checks that the tar and bundle verify with every part, variant and level; that it has one material and four KTX2 textures within its budget; tangents and `COLOR_0`; that every level stays inside its cuboid, rests on its mount face and is closed; that exactly the articulated parts are skinned, rigidly, with each joint node unrotated on its descriptor pivot; that the leg's walk clips turn only its joints, loop in one cycle and stay within the joints' ranges; the descriptor against its schema, the socket counts, joints, anchors and hit proxies; LODs that at least halve, with their switch distances; and that the compositions name bundle entries or placeholders.
