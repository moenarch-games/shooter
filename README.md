# shooter

A fast third-person sci-fi arena shooter for native and browser, built on the moenarch
foundation crates. It is experimental. Its second purpose is to give those crates a new,
demanding consumer: every gap or regression it finds is filed on the crate that owns it.

Product intent lives in the [Decision Atlas](docs/decisions/atlas.md). The owner has set a beta
direction (Atlas D1.i46.1, D2.i46.\*, tracker #45): a third-person arena shooter with modular
robots, about 12 slots and three arenas. The third-person camera, the robot build schema and
the 12 slots are in, both clients open on a main menu (#154), the robot builder opens from it
(the Robot Workshop), before a directly started match and between lives, the fighters
are drawn as their robot builds from the game's robot,
weapons and locomotion kits, and the small, medium and large arenas are built from its arena
kit. The beta's acceptance (#63) collects the evidence for each of its steps in
[docs/captures/63](docs/captures/63/README.md); still open there: the owner's visual review of
the robots and arenas (#54).

Not in the beta: accounts, more than 12 slots, a testing chamber, emergent self-balancing,
physics-driven dismemberment beyond the authored part loss below, or team and objective modes
beyond the one control point (#59).

The main menu offers eight arenas, each with sheltered rooms for rebuilding.
The 76 m greybox yard (still the default for a host and profile runs) and the 40 m greybox
hall serve as test fixtures. Every fighter is a
mechanical robot (its compound bodies on motorised joints) carried by the fast-movement rules.

## What a player does

In the native client or the browser build on Pages, **Play Online** looks for a public
deathmatch on the host. If it can't join, the menu explains why and offers **Play Offline**
for a local bot match. Choose **Practice** to pick the arena, fighter count and mode
(deathmatch or two teams contesting a control point, #59). Build your robot in the
**Robot Workshop**. Bots fill the empty slots.

Move: walk (5.4 m/s on legs), sprint, step up low ledges, jump (no slide or air jump since #133), jump pads,
rocket jumps, the grapple hook (a module your robot mounts) and air control, under the match's
9.84 m/s² (Earth's, near enough; #58: a jump rises about 1 m). Fight with energy guns and melee
weapons.

## Foundations

| Need | Crate |
| --- | --- |
| Collision, the robots' compound bodies and motorised joints, rays, projectiles | physics-engine, used directly through `shooter_sim::physics` |
| Grapple rope on a robot | shooter-sim stand-in (a velocity rule, `grapple::Hook::pull`) |
| Lighting, particles (muzzle flashes, trims, impacts) | render-engine |
| Positional gunfire and impacts, native and Web Audio | game-audio |
| Mouse, keyboard, gamepad, pointer lock | input-bindings |
| Authoritative matches, lag-compensated hits, WebTransport | game-server |
| Arena kit, weapons, character | the game's own kits (`kits/`, `assets/kits/`), built with asset-tooling |
| Frame and tick traces | runtime-profiler |

## Play

The current slice is a deathmatch in an arena (by default the greybox yard, below) with ramps,
a raised level and jump pads onto it,
nine guns (SMG, rail gun, bazooka, double barrel, laser, flamethrower, pump gun, acid sprayer and oil sprayer), an energy blade, a longer energy sword and the grapple hook, a mounted module on its own key. Twelve slots by default; offline bots fill every slot no
person holds, online only where the players choose them. A kill scores a frag; dying by your own rocket, your own battery's blast or a fall costs one. The dead respawn after 10 s (unless they press B, Edit Robot, below) at the spawn point
farthest from everyone else. A round ends at 15 frags or after 5 minutes, the scores show for 8 s
and a fresh round starts. A fighter is its robot build with per-part health (below, **Part
damage**): destroying its root chassis is the kill. Each fighter is drawn as its robot build (below, **Robot
models**), its weapons and mods from the weapons kit; the sounds are recordings from the sound
kit (below, **Sounds**).

**Main menu** (`shooter_client::menu`, Atlas D2.i154.1, #154). The native client without
arguments and the browser build (Pages) without a query open on a menu drawn with the client's
own UI over a live view of the assembly works with your robot standing in it. A tap acts as a
click on a touch screen. Nothing connects anywhere from it unless you ask:

- **Play Online** (#156, Atlas D2.i156.1) joins a public match on the deployed host
  (`https://moenarch.com:4433/shooter`, `docs/hosting.md`): the proving cell (6 slots), the
  assembly works (12) or the drydock (12). Its page asks for your **player name** (nothing online
  starts without one) and who to play against: **Players only**, the default at every start (no
  bots; alone, the match says "Waiting for other players"), or **With bots**, a match whose empty
  slots bots fill. **Find a match** reads the host's
  match list and joins the open match of that kind with the most people, else the assembly works. If it
  cannot join it says why and offers **Play Offline**: an in-process deathmatch on the assembly
  works with 12 fighters (you and eleven bots), labelled "Offline bot match, not online".
- **Practice** shows the eight arenas, previewed by renders of the real arenas
  (`crates/shooter-client/assets/maps`, `--example arena_views -- <map> <dir> thumbnail`) with
  their size and capacity from `shooter_sim::maps`. Proving Cell and Helix take 2 to 6 fighters,
  Assembly Works 4 to 12, Drydock 8 to 12 and the remaining maps 4 to 8.
  Pick one and the count (you included; never beyond the map's spawn points) and Start. The
  greybox maps are test fixtures, not on the menu: `--map` / `?map=` still plays them. They are
  drawn in the arena kit's walls, decks and ramps.
  **Handling** (#223) picks how realistic the match moves, for everyone in it (bots too), and
  Play Offline's bot match uses the same choice (a public match plays its host's): **Simulation** (the default, the full physical
  handling), **Assisted** or **Arcade**. Arcade's legged robots walk a third faster
  (7.2 m/s), turn up to 40 rad/s instead of 12, are not slowed by load or lost legs (a last leg still
  hops), jump a fifth higher and their moving shots barely stray; Assisted is between the two.
  Every preset covers wheels and tracks too (#238): wheels roll faster than the legs sprint
  (about 6.2, 8 and 9.6 m/s in Simulation, Assisted and Arcade), tracks at least as fast as the
  legs walk. Every preset uses the build's upright collision capsule. The values are provisional starting points
  for tuning (`shooter_sim::handling`, Atlas D2.i223.1, D2.i238.1). The choice is kept with the preferences. In a practice or offline bot match **F7**
  opens the handling panel ([capture](docs/captures/223/handling-panel.jpg)): the three presets
  and each knob a step down or up, played by everyone in the match from the next tick (orange:
  not the simulation's value), and **Save as Custom**, which keeps it with the preferences and
  adds a fourth choice, Custom, here. A hosted match's handling is the host's.
  **Balance** (here and under Private Match) opens the numbers of the matches you host, each in
  percent of the shipped one with what that makes of it beside it: every weapon's damage, time
  between shots and energy, and the match's part health, move speed, jump, generators, resupply,
  field repair, self-destruct, respawn wait and pickup pads (`shooter_sim::balance`). They are kept with the
  preferences and the next match you start or create has them. In such a match **F8**, or the Balance
  button beside Leave while the mouse is free, opens the same numbers over it
  ([capture](docs/captures/balance/panel.jpg)): a change plays for everyone in it, friends and bots
  too, from the next tick. In a friend's or a public match F8 only shows them. Closing
  the client or the page gives up the say over a private match.
  **Mode** (#59) picks what Start plays: **Deathmatch** (the default, everyone against
  everyone) or **Control Point**, the first team and objective mode (Atlas D2.i59.1): the slots
  form two teams alternating by slot (even slots Blue, odd Red; you are Blue), at most six each;
  one zone, a 5 m column round the middle of the map (on the assembly works the floor round the
  assembly cradle and the gantry bridge's middle over it), and each second a team has a living
  robot in it and the other none scores it a point (both in it: contested, nobody scores); the
  first to 120 wins the round, and at the 5-minute limit more points win and equal points are a
  draw. Kills still count as frags, but the frag limit ends no round; friendly fire is off (a
  teammate's shots, swings and blasts do no damage; knockback still pushes); respawns are as in
  deathmatch. Bots head for the zone, hold it and fight only the other team. The HUD shows both
  teams' points with bars toward the target and who has the zone (Blue holds, Red holds,
  contested), your team outlined, and the world draws the zone's ring, posts and a sign over it (an open ring, a hexagon for Blue, a triangle for Red, crossed blades) in the holder's
  colour ([capture](docs/captures/59/control-point-hud.jpg), native); all of it from the match's
  snapshots (`shooter_sim::control`). The numbers are
  provisional. The choice is kept with the preferences; Play Online stays a deathmatch.
  `--mode control-point` natively and `?mode=control-point` in the browser start a directly
  started practice match in it.
- **Robot Workshop** opens the robot builder (below) with no match and no connection: build and
  edit, and save, load and delete named builds in its builds panel (B). Done (Enter) makes the
  valid build on the bench, with its control layout, your active build: the menu's matches play
  it, the menu names it ("Your robot: SCOUT", after the save holding exactly it), and it is kept
  across restarts (#155). Back (or Escape) returns to the menu leaving the active build as it
  was; an invalid build cannot be Done, so it never replaces it (save it under a name to keep
  working on it).
- **Private Match** (#157) makes a match of your own on the public host: one of Practice's
  eight arenas and how many slots (the same ranges), with bots in the slots nobody holds only if
  you choose **Bots**, and joins it at once under your player name; its label names the room code (`ABCD-2345`) and the invitation link
  (`https://moenarch-games.github.io/shooter/?room=ABCD-2345`). Friends open the link, start the
  native client with `--room ABCD-2345`, or type the code under Private Match and Join: no server
  address or certificate. The room is unlisted, not protected: anyone with the code joins until
  people hold every slot. It closes 5 minutes after nobody plays in it (or when the host
  restarts), and the menu says when a code is mistyped, unknown, closed or full. At most four
  run at once on the host (`docs/hosting.md`).
- **Settings → Graphics** starts on **Standard**. Choose **Balanced** to keep full resolution,
  the atmospheric sky and nearby sun shadows while drawing fewer, less detailed shadows.
  Distant shadows can lag by one frame on Balanced and on WebGL 2 Standard.
  WebGL 2 Standard keeps all four shadow maps and refreshes the nearest two every frame.
  **Potato** is for phones and slower computers.
  It draws the 3D scene at two-thirds width and height, keeps the HUD
  and touch controls at their usual size and skips sun shadows. All renderers use the map's
  sky colour and haze in place of atmospheric scattering on Potato. Native and WebGPU also
  skip bloom, ambient occlusion and multisampling. The selection is saved immediately. While
  **Preparing graphics** is visible, the game keeps drawing at the previous quality as native
  workers or WebGPU compile the new pipelines. You can change your mind during the switch.
  Until you pick a preset, a WebGL 2 match that averages under 27 FPS for four seconds steps down
  from Standard to Balanced and then to Potato, and says so on screen. This lasts until you
  reload the page. Picking any preset, Standard included, turns it off for good.
  Physics still runs at 60 ticks per second. **Avg FPS** in Settings and during play
  counts frames over the last completed sampling window of at least one second.
- **Settings** also keeps your online name and look sensitivity (mouse and touch). Preferences
  live in the config directory's `shooter/` natively and in the browser's `localStorage`.
  Under Advanced, the developer connection takes a hosted match's URL and a
  development host's certificate (natively its PEM file, in the browser its SHA-256), typed in
  place, then Connect. **Controls**
  (#74) rebinds every action but moving and firing (jump, sprint, crouch, the blade, the
  grapple, precision aim, the weapon cycle and select keys, repair, reassemble, pick up and the
  self-destruct): click one and press its new key or mouse button (Escape keeps the old one); a
  key another action already holds is refused with its name, and Reset brings the defaults
  back. The rebinding replaces the action's main key; its pad button and second key stay. It is
  kept with the preferences, the HUD's prompts name the new key, the touch buttons press
  whatever their action is on, and a robot's turrets track wherever precision aim is bound
  (the control layout's tracking button follows it). Moving and firing are the robot's control
  layout (K in the Workshop).

A match started from the menu plays your active build: the robot you last readied (the
Workshop's Done or a match's Ready), kept across restarts with your settings (natively the config
directory's `shooter/active`, in the browser `localStorage`'s `shooter.active`, as a saved-build
envelope). `--loadout` / `?loadout=` plays that loadout instead for the run without replacing it;
with neither, you start with Ranger. If an active build no longer passes validation, the menu
explains why and plays Ranger. Your saved build stays intact until the next Done or Ready.
While the pointer is free (Escape, or ❚❚ on a touch screen) a Leave match button
at the top returns to the menu, which keeps your build, saved builds and settings. The commands
and queries that start something directly skip the menu as before: `--connect` / `?connect=`
(a hosted match) and `--map` / `?map=` (practice on that map) open the builder before the match,
and the profile runs (`--frames`, `?frames=`) stay scripted and menu-free.
`cargo run -p shooter-client --release --example menu_views -- DIR` clicks through the menu
offscreen with the kits (and, given `SHOOTER_MENU_CONNECT` and `SHOOTER_MENU_CERT`, its
developer connection into a running host), checking what plays at each step;
`node scripts/menu-web.mjs OUT` does the same in a browser (after `scripts/build-web.sh`;
`SHOOTER_MENU_CONNECT` and `SHOOTER_MENU_CERTHASH` for the connection). With
`SHOOTER_MENU_PEOPLE=2` each waits in the hosted match until both share it: a native and a
browser client in one match (#63); the native one keeps its camera on the nearest robot for its
shot, and `SHOOTER_MENU_PLAY_SHOT=1` has the browser click into the match first. Captures are in `docs/captures/154/` and `docs/captures/63/`.

**On a phone or tablet.** The Pages build plays on a touch screen with a WebGPU browser (current
Chrome on Android, Safari on iOS 26), best in landscape: the page shows touch controls instead of
the keyboard help (`?touch=1` forces them, `?touch=0` keeps them off). The left thumb drags a move
stick wherever it lands and sprints when it pushes forward past the ring. Dragging the rest of the
screen (or Fire, All and Hook while held) looks. Around Fire are jump, precision aim (Aim, a
toggle: the view zooms and turrets track the reticle), the grapple, the energy blade, crouch and
every gun at once (All, the layout's middle-button group). A card for each gun switches to it.
Pick up, Reassemble, Repair and Edit Robot show only while they do something, as the client
tells the page (`window.shooterTouchHud`); ⋯ has Reassemble at any time and the scores, the
red burst beside it is the self-destruct, and ❚❚ pauses. The
drawn health moves to the top left, clear of the thumbs and a notch. The page keeps what they hold
in `window.shooterTouch` and the client presses the same keys and mouse buttons a keyboard and
mouse would (`shooter-client`'s `touch`), so layouts, the host's checks and prediction see nothing
new. The Workshop and Reassemble have their own phone layout (below, **Robot builder** and **Live
rebuilding**): while reassembling, the left thumb keeps the move stick. Held upright, a phone is asked
to turn; a tap there turns it where the browser allows it.

**Pages build and startup.** `scripts/build-web.sh --pages` omits WebAssembly debug names.
Leave off `--pages` to keep function names for profiling. The Pages workflow caches Cargo
dependencies and compiled crates, then deploys the tested `web/dist` artifact.
Changes confined to the server crate skip the browser build.

The page preloads the WebAssembly module and the four kit archives together. The client
still verifies each kit before use. When adding a kit, stage it in `scripts/build-web.sh`,
add a matching relative fetch preload in `web/index.html` and extend the expected transfers
in `scripts/workshop-web.mjs`. After building, `heavy --gpu node scripts/workshop-web.mjs OUT 1`
checks that Chromium downloads each startup file once and records the transfer timings.

**Browser rendering.** The client tries WebGPU first. If the browser lacks WebGPU or cannot
create a device, the page loads render-engine's WebGL 2 package, `three-lighting`, and its
Three.js dependency. This requires WebGL 2 with floating-point render targets. Both paths use
the same Rust scene. On WebGL 2, `WorldMirror` draws its meshes, `ParticleEmitter` runs the
effects and a transparent canvas paints the game's UI items over the scene.
The canvas keeps its pixels when the text and shapes are identical. A resize,
context restoration or changed command redraws the HUD. Screens with map
previews repaint every frame because textures can change independently.

WebGL 2 compiles shaders for each point light count. To limit compilation during firefights,
the client keeps lights whose range intersects the camera view and fills unused slots with
zero-intensity lights. Groups of 8, 16, 32, 64 and 128 cover common counts. Starting at eight
lets the first firefight on the Drydock reuse the initial shaders. Larger counts pass through unchanged.

The WebGL 2 mirror batches matching rigid parts across the entire arena to reduce draw calls.
The camera can draw extra instances in a visible batch, while shadow passes still cull its
instances individually. Posed parts batch in the same way. The engine bounds each batch around the
poses it holds, so a camera or shadow view can skip it. After building, `node --test
web/webgl.test.mjs` checks the shipped adapter against the bundled Three.js, including the
opening shaders and lights near the screen edge.

To try rendering off the browser's main thread, open
`?renderer=webgl2&renderWorker=1`. This experimental option runs the 3D scene
and HUD on a dedicated worker. It can reduce main-thread work during combat
but add latency when joining. Browsers that cannot start it draw on the page.
See [how to measure worker submissions](docs/performance.md#webgl-render-worker).

Use `?renderer=webgl2` to test the fallback, or set `SHOOTER_CAPTURE_RENDERER=webgl2` for
`scripts/capture-web.mjs`. The build stages the packages locally using `scripts/fetch-webgl.sh`.
When updating render-engine, pin the corresponding `dist/three-lighting` commit and archive
checksum there. The build checks its `SOURCE_SHA` against Cargo's locked Rust dependency.
When the upstream package stays unchanged through a Rust-only update, the build accepts
an ancestor only if the package, build inputs, LUTs and Rust mirror sources still match.
This check uses the Git history in Cargo's checkout.

**Measuring frame rate.** After `scripts/build-web.sh --pages`, run the same scripted match
in each preset. Omit `SHOOTER_CAPTURE_RENDERER` for the default browser renderer. Set
`SHOOTER_CAPTURE_CPU_RATE=3` for Chromium's simulated threefold CPU slowdown.

```sh
for graphics in standard balanced potato; do
  heavy --gpu env SHOOTER_CAPTURE_GRAPHICS="$graphics" SHOOTER_CAPTURE_RENDERER=webgl2 \
    node scripts/capture-web.mjs "target/$graphics" drydock:240 assembly-works:240
done
heavy --gpu env SHOOTER_MENU_ONLY=graphics node scripts/menu-web.mjs target/graphics
heavy --gpu env SHOOTER_MENU_ONLY=graphics SHOOTER_MENU_RENDERER=webgl2 node scripts/menu-web.mjs target/graphics-gl
```

The capture reports average FPS over all start-to-start intervals and separately after the
first 60 frames. `window.shooterProfile` exposes `averageFps`, `intervalMs`, `workMs`, `tickMs`
and `renderMs`. The tick covers game logic including physics. Render measures CPU work through
submission, including calls back into JavaScript. The WebGL JS draw time is part of render.
The script checks that each WASM frame contains a WebGPU submission or WebGL draw. The menu
checks switch modes, reload, resize and start a match on desktop and an emulated touch phone.
They report the longest animation frame interval from opening Settings through each first
switch. The checks hold compilation open to verify that drawing continues and a touch can
cancel the switch. WebGPU prepares lighting and the active particle variants in both
directions. A saved Potato start still prepares the atmosphere pipelines during loading
so switching back to Standard can use them immediately. Bloom and ambient occlusion
are prepared in a tiny viewport, one step at a time as the GPU queue makes progress.
The check holds queue completion across cancellation and catches synchronous pipeline creation
when the full-size targets take over. WebGL prepares
sun shadows and the atmospheric sky on the first request for Standard or Balanced from a saved Potato start. The next frame
still draws at Potato resolution while the browser links the programs.

[Performance testing](docs/performance.md) covers live matches, scripted scenes, native GPU
timing, browser workers, the JavaScript/WASM boundary, Android Chrome over USB and
sustained frame and memory measurements.
The browser decodes Basis textures in a worker using the same compiled module. When its
texture queue first drains, the worker runs one isolated practice tick to prepare bot and
physics code. Direct connections and invitations skip this step. If workers are unavailable,
the client decodes locally and skips preparation. The live simulation still runs at 60 Hz.

**Maps.** Every match is played on a map from one catalog in the simulation
(`shooter_sim::maps`), which both clients and the host share: a stable ID, its arena
(geometry, collision, spawn points, jump pads, module pickup pads, bot waypoints) and the player
count it is laid out for.

**Finding cover to rebuild.** Look for two teal banners under a strip-lit roof. Take either
side passage, turn behind the wall and come back towards the banners. Press **B** there to
reassemble. The walls and roof stop fire from the approaches and high ground even after the
crates break. Keep an eye on the back passage. An opponent can follow you in, and you can
leave through the other door. The room grants no immunity or automatic repairs.

On Assembly Works and Proving Cell there are two workshops per side beyond the resupply
lane. Drydock has three per side. On the five long maps there are two at each end. Spawns,
supplies and routine bot waypoints stay outside the rooms. See the [Drydock entrances](docs/captures/workshops/doors.jpg),
[Helix interior](docs/captures/workshops/inside.jpg) and [live installation in Assembly Works](docs/captures/workshops/mounted.jpg).

**Square arenas and test maps.**

- `assembly-works`, the medium arena (shooter#52; 4 to 12 players, 14 spawn points): a multilevel
  robotic assembly factory repurposed for combat (the owner's choice of setting), an 88 m hall
  inside 10 m walls, point-symmetric. Its ground is the central assembly floor, broken up by 2 m
  barriers, 1.2 m low cover, a parts container, 4 m pillars and generators, with the assembly line
  under the bridge (a 2 m assembly cradle in the middle, an arm reaching into it and a 1 m
  conveyor leading away) and an assembly arm under each mezzanine's open end; behind a 4 m bay wall at either end lies a work bay, entered through a
  doorway, a second doorway at its far end or round the wall's open end, with containers, blast
  screens and crates. At 3 m a
  mezzanine runs along each bay wall (the wall stands 1 m over its deck as a parapet), joined
  across the middle by a gantry bridge with staggered low cover and the rail capacitor at its
  centre, the contested high ground: a 4 m wide, 12 m ramp climbs each mezzanine, a 12 m loading
  ramp climbs from the floor onto each side of the bridge, a jump pad
  beside the bridge throws a fighter onto it, and the grapple reaches it from under it. At 5 m a
  crane tower stands in the corner of each bay with thrusters on top, reached by four 1 m work
  platforms (a jump onto each, and from the 4 m one onto the tower),
  by a jump pad at its foot that throws 11.1 m/s up, or by the grapple on its 3 m mast, under a
  gantry crane head whose jib reaches back over the work platforms above 8.5 m. 4 m deep
  charging bays in the side walls, the bay walls, the tower and the floor's 4 m pillars break
  the long lines; no spawn point is in sight of another, none is a dead end, each faces its way
  out and none holds a wheeled or tracked robot (shooter#152's playtests,
  `crates/shooter-sim/tests/assembly_works.rs`). Tracks reach the bridge by either ramp, and
  wheels (since shooter#174) by the loading ramp; by the mezzanine a car climbs onto the deck
  but does not yet make its turn onto the bridge (a skid steer turns slowly; the steer-car on
  its steering servos, shooter#170, does not make it either). Its
  low cover, barriers and crates are destruction candidates that break (shooter#60,
  below) and four repair anchors (under the mezzanines and in the bays) are data for shooter#61.
  The machinery and crane heads are asset-tooling#838's props; its walkway railing is not placed
  (a 1.1 m solid rail would cover the decks' holders and stop the pad's throw). Plan, views and
  frames: [docs/captures/52](docs/captures/52), polished layout
  [docs/captures/152](docs/captures/152).
- `proving-cell`, the small close-quarters arena (shooter#53; 2 to 6 players, 12 spawn points so
  the default 12 slots still fit): a purpose-built combat test cell (the owner's choice of
  setting), a 64 m square inside 10 m walls, point-symmetric, from the same kit as the works. In
  the middle stands the 2 m test stage, a 6 m dais with the rail capacitor at its centre and
  staggered low cover under the test rig (a pillar at each corner carrying a lit canopy at 6 m,
  the cell's landmark, a gantry crane head on its canopy over two pillars as its hoist), climbed
  by an 8 m ramp from the north and from the south (or a double jump; an assembly line by its
  north-west and south-east corners, the kit's 2 m assembly cradle meeting the corner, an
  assembly arm reaching over the cradle and a 1 m conveyor feeding the arm, shooter#151). Along
  the north and the south wall runs a 3 m observation gallery, 4 m deep, with low cover and a
  railing at its edge and thrusters on it, reached by a 12 m ramp along the side wall, a jump pad
  in front of it (8.85 m/s up, 4.5 m/s toward it) or the
  grapple from the stage, hooked onto the span between the workshop roofs. Under the gallery a
  2.6 m high passage runs from
  behind its ramp to a control booth, a 7 m room in the corner with a doorway onto the floor and
  one into the passage, each screened by a 2 m blast screen with a way out at least 2.4 m wide.
  A 4 m deep test bay in each side wall (behind a screen of its own, open north and south), a
  barrier and crates break up the floor. The booths have two
  doorways and the passages open along their length, so no fight is forced down a one-way
  corridor; no spawn point is in sight of another, and none holds a wheeled or tracked robot
  (shooter#151's playtests, `crates/shooter-sim/tests/proving_cell.rs`). Tracks and (since
  shooter#174) wheels climb both ramps. Its low cover, open-floor
  barriers and crates are destruction candidates for shooter#60 (the blast screens stay, the
  spawn points behind them rely on them) and a repair anchor in each booth is data for
  shooter#61. Views and frames: [docs/captures/53](docs/captures/53), polished layout
  [docs/captures/151](docs/captures/151).
- `drydock`, the large long-sightline arena (shooter#55, #153; 8 to 12 players, 14 spawn
  points): a repurposed spaceship shipyard (the owner's choice, Atlas D2.i55.1), a 112 m square
  inside 10 m walls, from the same kit, with hybrid symmetry (D2.i55.2): the dock floor, its
  lanes, spawn points, pickups and repair anchors are point-symmetric, while the two docked
  spacecraft, head to tail either side of a 32 m central industrial corridor on the same 12 m by
  56 m footprint, differ in silhouette, details, gantry cover and the routes onto them. There
  are no ship interiors. Both hulls are built from the kit's hull modules (2 m sides, a 45°
  shoulder up to a walkable 4 m foredeck, 8 m wide). The west ship, the freighter, is long and
  low with staggered 80 cm hull ribs as low cover, a sensor mast at the bow and a high blunt
  stern castle: a 6 m stern deck, 16 m long, with a rib, a mast and the thrusters, climbed from
  the foredeck by an 8 m ramp or thrown onto from its outer lane by a jump pad (13.35 m/s up). The
  east ship, the cutter, is stepped: a 2 m prow step, 16 m long, across its bow with an 8 m ramp
  up onto the foredeck, which meets its gantry's bow ramp at 2 m (a way onto the hull from the
  corridor besides the gantry's top); a narrow 6 m bridge midships, 8 m long, with an 8 m ramp
  up from the foredeck at either end, the thrusters and a mast, and a 2 m bulkhead along its
  outer side (it looks over the corridor, not into the outer lane); a rib, a generator and a
  mast on its after deck. asset-tooling#839's props tell the two apart and make them read as
  spacecraft: the cutter's lower hull course is the livery plate (a steel-blue band and a
  registration block) and its bridge has a window band along its corridor edge (only a 30 cm
  sill collides); an engine nozzle cluster stands against each ship's stern end, and a pair of
  docking clamps midships against each hull in its outer lane, clear of the pads' throws and the
  grapple's lines to the masts. Along each hull's corridor side runs a 4 m dock gantry with a 16 m
  ramp down from either end and two gangways over the shoulder onto the foredeck (the
  freighter's by its ribs with low cover along its edge, the cutter's before and beside the
  bridge with stacked crates and two barriers); behind each hull a 12 m outer lane along the
  perimeter, screened from the corridor by the hull (the covered flank past the corridor's long
  lines), has containers, a barrier and a jump pad onto the foredeck (11.1 m/s up), and a lane
  round each bow and stern joins it to the corridor. The corridor's floor has containers,
  barriers, low cover, crates and an 8 m crane pylon in the middle, with the rail capacitor at
  its foot. Every hull top has several routes up besides the grapple on its masts (the gantry's
  two ramps and gangways for wheels and tracks, the pads, and the cutter's prow); each 6 m deck
  is in sight of the other ship's hull and of the gantries, the two answer each other across
  the corridor, and each sees about as much of the central floor as the other, so no
  hull top is an unanswered perch. All spawn points are on the ground, none is in sight of
  another, and those in the corridor face their ways out (shooter#153's playtests,
  `crates/shooter-sim/tests/drydock.rs`). Tracks climb onto both ships and the cutter's bridge;
  wheels (since shooter#174) climb the gantries' ramps and the bridge's, but the rover does not
  steer across onto the cutter's prow step (a skid steer turns slowly); the steer-car (shooter#170)
  gets 2 m up at the step's height but not up the prow's ramp onto the foredeck. Its low cover, floor
  barriers, the gantries' cover and crates are destruction candidates for shooter#60 and four
  repair anchors (under the gantries and in the outer lanes) are data for shooter#61. Views and
  frames: [docs/captures/55](docs/captures/55), polished layout
  [docs/captures/153](docs/captures/153).
- `greybox-yard`, the default for hosted matches and practice (6 to 12 players, 14 spawn points):
  a 76 m square with 5 m walls, point-symmetric (the north half turned half a turn is the south
  half). A raised walkway crosses the middle, a 3 m deck on two pillars that you can walk under,
  reached by a 12 m ramp at either end and by a jump pad on either side. A 5 m wall line with
  gaps at its middle and ends shuts off each outer yard from the central band; each outer yard
  has a 4 m cross wall, a 2 m platform with its own ramp, a 7 m tower only the grapple (or a
  rocket jump) reaches, a 2 m container, 4 m wing and bunker walls, 2 m and 1.2 m cover walls
  and crates. No spawn point is in sight of another, and none is a dead end. The rail capacitor
  lies on the walkway's middle and thrusters on each platform. Plan and a view:
  [docs/captures/82](docs/captures/82).
- `greybox`, the first 40 m hall (2 to 12 players, 13 spawn points), kept unchanged as the test fixture.

**Long arenas.**

- `split` (40 × 88 m) and `cargo` (44 × 88 m) have staggered walls between the end galleries
  and the workshops. Both recommend 4–8 players.

**Industrial halls.**

- `helix` (32 × 72 m, 2–6 recommended) is a vaulted laboratory. Cut across the specimen
  banks to break sightlines, or follow the illuminated aisle to the airlock.
- `terminal` (40 × 80 m, 4–8 recommended) is an open freight yard. The north stacks leave
  long crane lanes and a transverse cut. Staggered loading islands split the south approach.
- `foundry` (40 × 80 m, 4–8 recommended) runs. Two freight lifts, half a round apart, open the
  passage roofs north of the ramps. A second crossing joins the roofs in front of the furnace
  and drops onto the casting line, which carries its riders back to the control point.

All three appear in Practice and private rooms. Each has 12 starts including two upstairs, a
rail capacitor on the crossing, thrusters on the floor (the Foundry's lie on its furnace
crossing) and five resupply stations with the game's usual salvage. The recommendations are
provisional. Two ramps provide permanent access. Helix and Terminal keep their freight lift
parked at ground level.

**Lifts and belts** (`shooter_sim::machinery`). A lift's height is a function of the match tick
alone, so the host, replays and predicting clients agree on it with nothing on the wire: a
client takes the clock from the snapshot's tick. Its car is one solid column down to the pit,
so nobody is ever under it. Whoever stands on a deck or a belt is carried before its own move
is swept. A rising deck draws in a rider who overhangs its open ends. Bots wait for a ride.

**Rebuild the hall maps.** The halls' recipes are in `kits/recipes/` ([kits/arena.md](kits/arena.md),
"Assemble industrial halls"). Use Blender 5.3, a checkout of asset-tooling beside this one (the
recipes read `kit_common.py` from it) and KTX-Software 4.4.2 (`toktx`). In this checkout run

```sh
"$ASSET_TOOLING_BLENDER" -b --factory-startup --python-exit-code 1 \
  -P scripts/hall-layouts.py -- target/hall-source
python3 scripts/pack-halls.py target/hall-source
cargo test --locked --release -p shooter-sim --test maps --test combat -- hall_ --include-ignored
cargo test --locked --release -p shooter-sim --test machinery -- --include-ignored
cargo test --locked -p shooter-client --lib halls
cargo build --locked -p shooter-client --example arena_views
for map in helix terminal foundry; do
  heavy --gpu target/debug/examples/arena_views "$map" "target/$map"
  heavy --gpu target/debug/examples/arena_views "$map" crates/shooter-client/assets/maps thumbnail
done
cargo build --locked -p shooter-client --example menu_views
heavy --gpu target/debug/examples/menu_views target/hall-matches helix terminal foundry
```

Edit the route cuts and cover in `scripts/hall-layouts.py`. Inspect the three scenes in
`target/hall-source/Hall.blend`. The packer checks the scene transforms against Hall.json,
keeps the near meshes and instances, and replaces embedded textures with the existing arena
atlas and per-surface KTX2 tiles. Commit the packed scenes and tiles together with the generated
`hall_data.rs` and previews. The game uses centimetres, a continuous ground plane and two
northbound slopes. A different slope direction requires extending the importer and traversal
checks. A part placed with `travel`, `dwell` and `phase`, or with a belt's `speed`, runs in the
game: the packer reads what moves from the module's `motion`, and `moving_parts_follow` checks
the drawn cars and treads against the simulation. `machinery_ride` films a ride. The part's
module must be `lift`, whose car has a skirt, since a `freight` car shows the open shaft below
it. Put gameplay anchors in `shooter-sim/src/halls.rs`. When
adding a hall, register a fresh map tag, lighting, menu preview, private match entry and
client scene cache. Check the real starts with `menu_views` and inspect the ground and deck
separately. Upper occupancy includes spawns. The scripted drives check climbing.

**Arena kit.** A kit-built map lists the arena kit's module placements (a module, where its
origin sits on whole centimetres, a quarter-turn yaw, intact or broken; `shooter_sim::arena_kit`),
and the simulation derives the map's collision pieces from the modules' collision proxies:
blocks for walkable and blocked boxes, ramps turned with their yaw, nothing for the floor plates
and the jump pad's footprint, neighbouring boxes that meet over a whole face fused into one piece
(a wall of fifteen modules is one box, with no seams to snag on), destruction candidates kept as
pieces of their own. The proxies come from the kit's descriptor through a checked-in table
(`scripts/gen-arena-kit.py` writes it, a client test checks it against the kit), so the
simulation reads no files. Both clients draw each placement's kit mesh where the simulation puts
it and lay the floor with the kit's 2 m plates; until the kit is read a kit-built map waits, and
if it cannot be read the map is drawn as boxes with a note in the HUD. The greybox maps have no
placements; the clients fill each of their pieces with the kit's module nearest to its shape, and
the pieces stay what counts. The small and the large arena use the same path.
`cargo test -p shooter-client --test arena` checks the table against the kit, the kit's
decoding and that every placed module is drawn inside the box its collision comes from;
`scripts/gen-arena-kit.py` rewrites the table after the arena kit is rebuilt; `cargo run -p shooter-client
--release --example arena_views -- assembly-works DIR` (or `proving-cell`, `drydock`) renders a map's overview and route views
offscreen.

The recommended capacity never changes the slot count (12 unless the host sets another per
match, at most one per spawn point). The host picks each match's map
(`SHOOTER_MATCH_IDS=dm=greybox-yard`, or `dm=rotation` for another map every round, as the public
matches play; [docs/hosting.md](docs/hosting.md)) and its snapshots name it,
so a joining client builds and predicts on that map; practice takes `--map <id>` natively or
`?map=<id>` in the browser. A hosted match's handling is `SHOOTER_HANDLING=arcade|assisted|simulation`
(default simulation, #223); its snapshots carry it, so a joining client predicts with it, and
`shooter-replay record --handling PRESET` records a match under it. A hosted match's mode is
`SHOOTER_MODE=deathmatch|control-point` (default deathmatch, #59; every match the host serves)
and `shooter-replay record --mode MODE` records one in it. Replays record their map and
handling (and mode) and restore them; an unknown map ID is
refused everywhere. The bot playtests, the deathmatch's bot checks and the physics timing runs run
under `SHOOTER_HANDLING=arcade|assisted|simulation` too (default simulation), and `tests/handling.rs`
times a ground-floor route per kit map for three walkers under each handling preset (#223).
Run `cargo test -p shooter-sim --release --test handling -- traversal --nocapture` for current
times and any corners the scripted driver fails to clear within 90 seconds.

**Arena destruction** (shooter#60). On a kit-built map the placements its map marks as
destruction candidates (low cover, barriers, crates; doors once a map places one) are damageable
placeables (`shooter_sim::scenery`), each with a stable ID, its placement's index in the map.
The host alone damages them, through the hit queries that already hurt robots: a hitscan ray or
a pellet that stops on one, the flame burning on one, a blade swing that meets one instead of a
robot, a rocket's blast by the point of its pieces nearest the blast (the same falloff as on
robot parts). At zero health it breaks: its placement turns to the kit's broken variant and its
collision to that variant's proxies, at the end of the tick that broke it, so from the next
tick on the physics world, the robots' world, every ray, projectile and flame, hooks (one set on
it lets go) and the bots' sight and walks all meet the broken pieces. Only the candidates break:
floors, decks, platforms, ramps, walls and the blast screens never do, and a candidate something
else rests on (the lower crate of a stack) carries it and never breaks either. Each candidate
keeps a run of body IDs of its own, so breaking one moves no other body. A broken placeable stays
broken through deaths and respawns until the round restarts, which brings every one back whole.
Health is provisional (Atlas Q2.i60.1): low cover 150, a barrier 250, a crate 60, a door 200.
The snapshot carries the damaged placeables' health by ID (wire 17), so replays verify it tick
for tick; a predicting client stands its arena as the host's last snapshot has it before every
predicted tick, so what its own predicted shots do to the arena lasts one tick at most, and both clients draw each placeable as
the kit's intact or broken mesh from the snapshot alone (no damage rule of their own, no rubble
or placeholder art; the box fallback for a kit that cannot be read stays whole).
`cargo test -p shooter-sim --test destruction` covers hitscan and blast destruction, overlapping
cover, a shot and a jump blocked before and open after, restoration, the wire, a predictor and
replays; `physics` checks rays and robot support on broken cover.
`cargo run -p shooter-client --release --example arena_views -- MAP DIR broken` draws a map with
every placeable broken ([docs/captures/60](docs/captures/60)).

```sh
cargo run -p shooter-client --release      # native window, practice
scripts/build-web.sh                       # browser build (and the kits) into web/dist (WebGPU and WebGL 2)
python3 -m http.server -d web/dist
```

**Play online locally.** One command makes a development certificate, starts the deathmatch host
(`shooter-server`, game-server over WebTransport on UDP 4433) and opens clients joining it. Only
people play in it; `SHOOTER_MATCH_IDS=dm+bots scripts/dev.sh` has bots in the slots nobody holds,
each client taking one from a bot and giving it back when it leaves.

```sh
scripts/dev.sh        # host + one native client
scripts/dev.sh 2      # host + two native clients in the same match
scripts/dev.sh web    # host + the browser build on http://localhost:8080 (prints the join URL)
cargo run -p shooter-client --release -- --connect https://localhost:4433/shooter/matches/dm --cert target/dev-host/cert.pem
```

**Join from the browser.** The page opens on the main menu. `?connect=<match URL>` joins a
hosted deathmatch over the browser's WebTransport (game-server's `BrowserSession`), with
`&certHash=<SHA-256 hex>` for a development host's self-signed certificate (colons allowed);
the menu's Settings, under Advanced, join one the same way. A host with a publicly trusted
certificate needs no hash.

**Player names.** Playing online needs one. No accounts: the menu's Play Online, Private Match or
Settings, `&name=<name>` in the browser (remembered in
the browser's `localStorage`) or `--name <name>` natively (remembered in
`~/.config/shooter/name`, `$XDG_CONFIG_HOME`/`%APPDATA%` respected) names you on the
scoreboard and kill feed. Names are up to 16 ASCII letters, digits, spaces, `-`, `_` and `.`;
the host sanitizes whatever arrives (`shooter_sim::names`). A `--connect` or
`?connect=` without one opens the menu's developer connection, which asks for it. A person whose
name has not arrived yet shows as "Player N"; bots stay "Bot N".

The host is authoritative: clients (native and browser alike) send one input per tick, predict
their own movement and correct it from the snapshots, and see and hear their own shots at once.
Other fighters are drawn 50 ms (3 ticks) behind the newest snapshot, so uneven arrivals still
move smoothly; hitscan hits and blade swings are checked where the attacker saw them (up to
250 ms back). The host keeps at most 2 ticks of standing input backlog per person. A dropped
connection (not a closed one) shows "reconnecting" and rejoins the same slot, score kept, within
the host's reconnect grace. A public host is described in [docs/hosting.md](docs/hosting.md).

Click to capture the mouse. WASD moves, the mouse aims, Space jumps if the robot has a working leg
(no air jump or slide since #133, Atlas D2.i133.2), Shift sprints, C crouches, Tab shows the scores, Esc releases the
mouse. Steer in the air with WASD. R opens the quick repair menu (below, **Field repair**);
Backspace (or a pad's Back button) arms the self-destruct and, pressed again, cancels it (below,
**Self-destruct**); B opens live rebuilding with what is in your bag or in reach (below, **Live rebuilding**); standing still at an arena's station refills its energy, fuel or ammunition (below,
**Resupply stations**). The
same keys and the mouse drive the robot's actuators through its control layout (below,
**Control layouts**), edited in the builder's controls panel (K).

**HUD.** The drawn HUD (`shooter-client`'s `overlay`) is the same natively and in the browser, in
the bottom corners clear of the reticle, laid out for 720 lines and scaled with the window. It
has no panels: text floats over the scene on a soft shadow, bars are pills on a dark track and
the weapons are rounded chips. Bottom right, a chip for every weapon copy the build carries (its
key on a badge, its short name and copy number; lost ones red and struck out), each with its own
readiness bar whether held or not (olive ready, filling orange while it recharges or waits out
its family's salvo spacing, red when the pool cannot pay it, #127), the held one opaque with an
orange badge and glowing for a moment after a switch; under them the held weapon's name, its
refire filling while it recharges, and a line with its mod and, when it cannot fire, why (lost,
low energy). Bottom left, the root chassis' health as a large reading over its bar (red under a
third) and under it the robot's resources (#128): its electricity ("power", a thin blue bar, with
the share one shot of the held weapon takes marked in orange) with what it used and made a
second, and its fuel (amber) with what the generator, an engine and a flamethrower burn a second;
in red instead, what cannot work ("drive: no power" when an electric walk was refused, "drive: no
fuel" or "drive: no engine" for a combustion one, #130, "generator: no fuel"), or, muted, "no
generator" when nothing recharges it. A chip's readiness reads the flamethrower's fuel and the
other weapons' electricity. Above them, in teal, the field repair panel (the quick repair
menu while it is open, else the repair under way, else how many parts may be repaired).
The client's UI (the HUD, the builder and the death prompt) is drawn as the renderer's screen
overlay (`ui`): rounded rectangles, and text as quads showing glyphs of an atlas texture in the
frame's world (render-engine's `OverlayQuad` corner radius and images, render-engine#163),
the text in Barlow Semi Condensed SemiBold (SIL Open Font License,
`crates/shooter-client/assets/fonts/OFL.txt`) rasterized into the atlas at the size it is
drawn. The rest (the parts damaged and lost, frags and place, the round clock, the equipped mods,
the carried module and its uses left, the kill and pickup feed, banners and the scoreboard) is
still text: the page's overlay in the browser and the window title natively.

Screenshots: [docs/captures/92](docs/captures/92).

**Boundaries.** Invisible walls stand above every map's perimeter, and a lid over the roofed halls
(`MapId::bounds`), so no grapple, jump pad or rocket carries a robot out. Only robots and their
debris meet them: shots, hooks and cameras pass.

**First person.** Settings → View shows the match from the robot's eye (1.65 m up on its axis)
instead of over its shoulder; your own robot is not drawn then. The input says so and the host aims
from the eye as well, so the centre of the screen is where your shots go. Reassembling and being
dead stay in third person.

**Camera and aim.** In open space the combat camera sits 1.8 m behind the eye, 0.6 m to the
right and 0.3 m above it, with a 62° vertical field of view. Near walls or pillars it tries a
centred view, the other shoulder and raised or side views. It checks the space from the eye
to the camera as it slides back into place. Other fighters don't push it. If even the closest
safe view would put the camera inside the robot, the client hides the local model.

The host and client keep the same aiming ray (#102, Atlas D2.i102.1). It starts level with
the eye along the simulation's right-shoulder view, shortened by scenery. The client projects
that target into the current view. With little space behind the robot the view can widen and
the reticle can move off centre to keep the chassis in sight. Precision aim centres the target. A
ranged shot (SMG, rail gun, rockets, shotgun, laser, flamethrower) leaves the held weapon's
muzzle where your robot carries it (the weapons kit's muzzle anchor on the weapon part, the long
barrel's when it has one) and flies toward that point, so cover beside your robot that the
camera sees past stops it: a red marker then shows where the shot will really land. The host
resolves every shot with the same functions (`shooter_sim::aim`), lag-compensated as before, and
draws its flash, beam, pellets and rockets from that muzzle; the bazooka has one tube (#243;
the twin rocket pod it replaced alternated between two, wire 28). Online, your client shows your
own shots at once, every ranged one (beams, rockets, shotgun blasts and flame) aimed again as the
host aims it among the others as you see them (`Session::predicted_shots`). The grapple module's
hook leaves its own muzzle toward the same point (#104; its rope is tied there too), the blade
the feet. Native and browser captures of a shot stopping on arena cover short of the reticle (the
profile run's `--scene cover` / `?scene=cover`): [docs/captures/102](docs/captures/102).

**Guns keep their mounts** (#132, Atlas D2.i123.8). A gun's shot flies toward the camera's
target only when the target lies within 10° of the gun's barrel as mounted (its part's own
outward axis, turned with every joint that carries it); otherwise it flies straight along the
barrel. A gun fixed on the chassis front therefore hits what the robot faces (the robot turns
to face your aim, and a robot on legs leans its chassis back or forward with your aim's pitch,
at most 20° either way, its hips turning against it so its legs stay under it: #244, so its
fixed guns reach 30° up or down with the cone) but not a target well above, below or to the
side of where it points, nor, up
close, a point the camera's right-shoulder view sees but the gun's offset mount cannot: a rocket
jump needs a launcher a joint can turn to the floor (the `ROCKET_JUMPER` fixture: the launcher
on a hinge). Every gun the robot still has draws its own small mark where its shot would land
now: green on the target, red where cover stops it short, amber where its mount cannot point at
the target and the shot goes elsewhere, so a weapon group's guns each show whether they reach.
The 10° cone is provisional (Atlas Q2.i123.2).

**Aim arms.** In Robot Workshop, put a Small Aim Arm or Large Aim Arm on a free
roof socket, then mount a gun on the top hinge. The gun starts level. The arm is
one undoable edit. Its joints are ordinary parts for damage, power and saved builds.

| Selected gun mount | Camera speed (yaw / pitch) | Travel |
| --- | --- | --- |
| Chassis | 180 / 90°/s | Chassis leans up to 20° up or down |
| Small arm (rotor and wrist) | 340 / 170°/s | 45° yaw each way |
| Large arm (rotor, elbow and wrist) | 680 / 340°/s | 75° yaw each way |

Mouse, touch and right stick share these camera speed limits. Excess motion
is discarded each frame, so stopping or reversing takes effect immediately.
With a fixed gun, a walker turns and walks with the view. With a gun on a joint, the default
controls keep it on the reticle even in hip-fire, on legs, wheels and tracks alike. A target
beyond the arm’s travel holds it at the nearer stop. On wheels and tracks an arm is a turret: it
turns all the way round and leads the chassis' steering. The travel in the table is for an upright
arm whose gun rests ahead; one mounted on another face or turned aside has no yaw stops, so it can
reach the view from there. On wheels and tracks a side arm still trails hard steering: use the
roof. Arms point at an enemy where it is, but
at least 5 m out along the view when the reticle rests on scenery, so a wall sliding past never
swings them. Without electricity an arm brakes and sinks slowly instead of flailing. A walker’s chassis follows at
about 180°/s, turns faster near the arm’s travel limit and eases into alignment
when the view settles. Walking and strafing follow the chassis through the turn.
The large arm shares pitch equally between its elbow and wrist. Both shoulder arms
track together in dual mode. Wheel and track steering stays on A and D.
Custom layouts can put tracking on a separate switch or toggle.

Choose **Twin SMG** in the Workshop (or start with `--loadout twin-smg`).
Both long arms sit directly on the chassis roof. In Settings → Controls, select
**Mouse / Guns 1 + 2** for independent hip fire. The LMB and RMB displays
follow the two connected guns in firing order and show each magazine or
heat level. SMGs share the reserve. During a reload the wrist flips the
SMG upside down and docks its top magazine with the center of the arm base.
The spent magazine retracts into the base and a fresh one slides up the same
guide before the wrist turns back.
The other arm can keep firing.

**Mouse modes.** Press **Z** in a match to switch between single and dual fire when
two guns are connected. Settings → Controls → Mouse sets the starting mode. **Auto**
pairs two SMGs and starts other builds in single mode. **Held gun** and **Guns 1 + 2**
override Auto. Losing the second gun restores single fire. Z keeps its existing function
if you bound it to another action, and remains Undo in the Workshop.

- In single mode, left-click fires the selected gun. Hold right-click for precision aim.
- In dual mode, left and right click fire the first two connected guns in weapon order.
  Hold both to fire together. Both shoot from the hip. The HUD shows each magazine
  separately and excludes loaded rounds from the shared reserve.

**Precision aim.** The standard sight zooms to 2×. In the Robot Workshop select a gun
and press **M** to cycle its mod slot. The **Reflex 1.5×** sight leaves the edges open.
The **Survey 4×** scope adds graduated crosshairs. These are digital sights, saved with
the weapon. Mouse sensitivity scales with magnification. Switch guns to use each
one’s sight. Scopes are disabled during dual fire.

Each SMG shot lifts the aim briefly and kicks the firing weapon back. Amber streaks
show the bullet path. A short flash follows the reticle even when the camera shifts around cover.
A spark burst marks a destroyed part. A brief HUD message names a part you lost
and counts any others that came off with it.

The mouse wheel steps through the weapons your robot carries and
still has (down or E for the next, up or Q for the previous), in the order below, wrapping round
and skipping the ones it does not carry or has lost; the blade stays on V, unless it is the last
weapon left, when it is held and the trigger swings it. One wheel notch is one step, whether the
wheel reports lines or pixels: a burst of events within 60 ms is one notch. 1 to 9 pick a weapon
directly (the copy held if it is one, else that weapon's first copy). A fighter holds and fires
only the weapons its build mounts (#92): the host refuses a switch to any other, and the
prediction follows the host. A build may mount one weapon several times (#125): every copy is
its own weapon, addressed by its part, with its own mount, mod, health, refire and muzzle, its own
step on the wheel and its own numbered slot on the HUD ("Rail gun 1/2"); losing one copy leaves
the others.

**Firing several weapons at once** (#127, Atlas D2.i123.5). Holding a weapon is a convenience,
not a gate: the left button fires the held copy, and any gun may also be bound to its own key or
mouse button, alone (a direct weapon button) or in a weapon group of several, in the builder's
controls panel (below, **Control layouts**). Groups may overlap and be held together; every
preset fires all the robot's guns together on the middle mouse button. Each tick the input names
the copies asked to fire (wire 24; replay format 17), and the host fires each one that is ready
by its own refire and its family's salvo limit and that the energy pool can pay, first come,
first served by part: the grapple's hook, the swing, then the guns in part order. A refusal
refuses only that copy, and a copy asked twice fires once. So two rail guns fire in the same
tick, an SMG beside a rocket launcher, the shotgun with the laser, with no switch. Every gun is
always out: a switch delays nothing (the 0.2 s draw is gone). Rocket launchers share one salvo
limit per robot: at most one rocket a tick and 0.1 s (6 ticks) between launches, so four
launchers stagger over 0.3 s rather than launching four rockets at once (provisional numbers,
Atlas Q2.i123.2); no other family has one. Bots fire every copy of the gun they pick through the
same per-copy requests. Snapshots carry what is left of each robot's intervals (every gun copy's
refire, the salvo spacing, a swing's lockout of the guns, the blade's and the grapple module's
refire and the flame's ignition; wire 32, replay format 25, #163), and a predicting client resumes
them when it corrects, so rapid fire and swings are refused and granted as the host does at
latency; `tests/hosted_cooldowns.rs` plays them through delayed inputs and snapshots.

| Key | Weapon | Shot |
| --- | --- | --- |
| 1 | SMG | Bullets travel 12 m per tick, 12 damage, 10 shots a second |
| 2 | Rail gun | A piercing beam every 1.2 s, 85 damage per robot up to 100 m or solid cover |
| 3 | Rocket launcher (the bazooka, 80 cm long: it lies along the face it is mounted on, held at its two middle cells, which need the face under them, its ends overhanging; so it faces forward along a roof or side two cells deep, #247) | A 24 m/s rocket, every 0.8 s: up to 65 splash damage within 3 m, and a push |
| 4 | Double barrel | Both barrels fire together every 0.9 s. Each shell sends 10 pellets in a fixed 4.5° spread at 240 m/s. Pellets deal 8 damage each up close and lose speed and damage over 25 m |
| 5 | Laser | A continuous beam while the trigger is down: 2 damage a tick (120 a second) to the first target within 30 m. It burns 9 s from cold, then overheats and cools for 3 s. Let go early and it cools three times as fast as it heated |
| 6 | Flamethrower | A 6 m flame, 1.2 m across, cut short by walls: after a 0.25 s ignition, 3 damage a tick (180 a second) to everyone in it |
| 7 | Pump gun | Eight shells in the drum. Hold to fire every 0.4 s. Release to refill after the pump stroke, 0.5 s per missing shell. An empty drum refills automatically. |
| 8 | Acid sprayer | Five seconds of spray per tank, then five seconds to refill. The jet does 1 damage a droplet (60 a second) to the part it hits; what lands spreads into corrosive puddles that run down walls and slopes. |
| 9 | Oil sprayer | The same tank and jet of oil. Robots slide on it, and it burns once a flame, a laser or an explosion reaches it. |

Each SMG starts with 18 bullets loaded and 54 in reserve. Its five amber indicators
dim as the magazine empties and turn red for the last few rounds. After shot 18
the SMG reloads automatically over 1.5 seconds. The HUD shows loaded
rounds and reserve. Each SMG reloads independently and draws on the robot’s
shared bullet supply. Shots still cost electricity. The first stretch of each round’s path uses the
shooter’s view at launch. Later ticks check the current positions of targets and cover.

The laser has an open frame, a rotating copper collar and a core that brightens while
firing. A continuous red beam runs from the simulated muzzle to the hit point. The
rear strip shows remaining charge and the HUD gauge shows heat. The core turns
amber near the limit. About two seconds of continuous fire from cold trigger a
two-second shutdown, with the collar pulsing red until the beam can resume.
Short pauses shed heat even while another weapon is selected.

SMG, rail gun, laser and pellet hits leave scorch marks on arena surfaces. The client
keeps up to 128 marks for 18 seconds each and removes them when their cover breaks.
The SMG has a graphite body, yellow SMG side plates and a sliding magazine.
Each shot has a short golden tracer and a brief muzzle flash. The robot gallery includes a close-up in `rifle.ppm`.

The double barrel flicks sideways and two small arms seat a fresh pair from the
rear housing. One trigger pull spends two shells from the shared reserve or fires
a single barrel if only one remains. Both shotguns kick the view upward and leave
short amber streaks along the pellets’ paths. The pump gun
indexes its drum in reverse during a refill. On a long arm, the feeder rises from
the chassis, the acid tank docks nozzle down and the bazooka extends vertically
over a hatch one cell behind the rotor. The wrist supports the bazooka at its grip.

Acid is a liquid ([physics-engine's fluids](https://github.com/moritzbrantner/physics-engine/blob/main/docs/fluids.md)) ([capture](docs/captures/acid/views.jpg)),
and a simple one: a droplet of a litre a tick, thrown at 16 m/s in the arc that comes down exactly
under the reticle, up to twelve metres off (half a second over eight metres), however its gun is mounted.
It does not scatter; past twelve metres it falls short. Where a droplet lands it joins a puddle 12 mm deep
and up to 1.4 m wide; what a full one cannot hold lies down at its rim, so a pool grows outwards from
there in one piece.
Puddles run down walls and ramps, leave them wet for two seconds, and empty at the foot or over an
edge. How fast is one number, `Fluid::viscosity` in `shooter_sim::liquid` (m²/s; higher is thicker): at 5e-4,
five times olive oil's, 0.9 m/s down a wall. A robot a droplet hits takes the damage where it
arrives, on the part it meets, and the droplet drips to the ground there. Every half second
every part standing in acid takes 8 damage: the feet and wheels in it, a tracked robot's low hull,
not a hull above it, nothing in a jump and nothing behind a wall from the puddle. Several puddles do
not multiply damage. The shooter and teammates are immune. Acid is there for eleven seconds and dries
up over the last two; a match holds up to 128 puddles. The host decides what is hurt. Each client runs
the same liquid from the jets it is shown, to draw it, and adds puddles it missed from the host's list
(the newest 80 of each liquid in a snapshot; wire 61, replay format 52).

It seethes: bubbles swell and burst on it between bright veins and a darker deep, fumes rise off it, it
spits where it lies and sprays where it strikes, and it lights what is around it. Where it dried up the floor
stays etched for half a minute. All of that is drawn (`shooter_client::effects`) and hurts nobody.

Acid shows on the robot it eats: it clings to the part it hits, runs down it and drips off, the part
gives off vapour and darkens with the health acid took (repair cleans it), and a part acid destroys goes
in a cloud and melts into the ground in 2.6 seconds. A robot killed by acid slumps to a heap. This is drawn from the
host's hits and decides nothing (`shooter_client::robots::corrosion`).

Oil is the second liquid, from its own sprayer with the same tank and jet. It hurts nobody by itself and lies
for 25 seconds, nearly black with a rainbow sheen. Any robot on it, the shooter's own too, changes its speed by at most 4 m/s each second: it
can neither start, turn nor stop at once, and slides on from a run. A flame, the end of a laser beam or an
explosion lights it. Fire runs from puddle to puddle through a pool, burns each for five seconds and leaves
a scorch. Every half second it takes 6 damage from every part in it up to 45 cm above the ground; the shooter
and teammates are immune to that. Prediction slides on the pools of the host's last snapshot.

Both aim arms sit flush across two adjacent slots. Rotate the base in quarter turns
to put the reload port behind the rotor, with both slots on the same mounting face.
A bare rotor still occupies one slot. During an SMG reload the arm turns around and
seats the magazine in the rear port. The exchange happens inside the chassis.

The local robot’s rear display shows chassis health and a segmented health bar.
Below it are the selected weapon and its current ammo, or both mouse channels in
dual mode. SMGs show magazine rounds and RLD during the exchange. The pump gun
shows its drum, the double barrel and launcher show remaining rounds, and the
laser shows heat. The other weapons show their corresponding resource level.

Moving costs accuracy (#133, Atlas D2.i133.1, provisional): beams, rockets and shotgun blasts
stray up to ±2.5° with your speed against a sprint (about ±1.9° walking) and fully while airborne;
standing or crouching, your aim settles within 0.3 s. Damage and refire are unchanged.

Rocket jump by firing at your feet as you jump, with a launcher a hinge has turned down (#132;
a fixed launcher keeps pointing ahead): the blast throws you 5 m or more up (the bazooka turned
down holds its muzzle at the floor, so the blast is right under you). Your own
rocket hurts you at half damage (a rocket jump costs every part near your feet up to 32, the legs most).

**The magnetic grapple** (#104, Atlas D2.i104.1, D2.i104.2) mounts on a free socket
for 10 kg and 10 build points. Hold F with any weapon selected to fire the magnet
up to 30 m and reel in. Losing the module or releasing F breaks the connection.

- A loose weapon travels back to the module. It locks into a free forward-facing socket
  through the usual installation delay, keeping its health and mod. If it cannot fit, it
  goes into the bag, or stays at your feet when that is full. Releasing F early cancels the pickup.
- A robot pulls both of you together. Equal masses split the pull evenly. A robot
  twice as heavy gains half as much velocity. The calculation uses the connected
  parts and mods each robot still carries.
- On a wall or other arena geometry, it reels you toward the hook at up to 17.7 m/s
and the rope never lets you further away than you have come, so running or falling across it
swings you round the hook while it reels. The rope is tied at the module: its muzzle, where the
robot carries it on the body the simulation has it on (`Fighter::rope_tie`), measures the rope's
length and pull, so a module mounted high, low or to one side hangs and swings from there, and
the cable is drawn from the same muzzle. Let go to drop off; the next hook is ready 0.75 s after
the last one set. Each hook costs 10 energy from the shared pool (none spent, no hook, when the
pool has less). Losing the module, or its connection to the root chassis, lets go of the rope at
once and refuses the key until a respawn restores the build; dying lets go too. Every named
loadout mounts one; bots use it to pull loose weapons in, never to move about. The 30 m reach, 0.75 s interval and 10 energy are
provisional tuning. Snapshots carry the time left before the module may hook again (wire 29,
replay format 22), so a predicting client refuses and grants hooks as the host does; the hosted
latency tests in `tests/grapple.rs` play a person through delayed inputs and snapshots (hook,
reel, release, swing, late inputs, rapid taps, the module shot off mid-swing) with the online
client's prediction and replay the host's ticks exactly. Native and browser captures of a hooked
pull up the assembly works' crane tower (the profile run's `--scene swing` / `?scene=swing`):
[docs/captures/104](docs/captures/104). It is a deterministic stand-in in
`shooter-sim` until physics-engine can pull a character on a rope
(moritzbrantner/physics-engine#557).

V (or the mouse's back button) swings the energy blade, a quick melee attack whatever gun you
hold: 50 damage (four swings kill), every 0.5 s, and the gun is ready again 0.3 s after a swing.
A swing leaves the blade where it is mounted: it strikes everyone within 2.5 m across the ground,
50° either side of where you face and from 2.65 m below the blade to 35 cm above it, each on the
part nearest the blade, unless the arena is in the way, and shoves them 3.75 m/s away. The **energy
sword** is an 80 cm blade on the same key: 90 damage within 4 m for 9 energy a swing (the blade
5), at 18 kg and 15 build points. A robot with both swings the sword. Your swing
is drawn and heard as soon as you press; the host decides what it strikes.

**Robot builds.** The simulation already knows the beta's free-form robot build
(`shooter_sim::robot`, Atlas D2.i70.1, D2.i89.1): one component tree assembled on universal
sockets, one per 20 cm surface cell (a 20 × 40 × 80 cm chassis has 28). Each part has a stable ID,
one parent socket and an exact orientation (binary angles, stored in one canonical form); a larger
part reserves its footprint of neighbouring cells on its parent's face, and no two parts may
claim one cell. The catalog has three chassis sizes, each electric or combustion (#130, below), beams, mount rails, an adapter, hinge and rotor joints, a battery and a one-cell battery cell, a fuel tank, a generator, an engine, a demolition charge (#182), a sensor, a repair module, legs, wheels, tracks, an armor plate and the eight
shipped weapons. Beams, mount rails and the adapter extend the attachment space (Atlas D2.i123.11,
#126): they are ordinary parts on the same tree, with mass, health and build points, whose
sockets are further hardpoints. A mount rail (20 × 40 or 20 × 80 cm, 1 or 2 points) lies flat
on its parent's face, its whole length its footprint, and has a row of hardpoints on its top, so
one rail carries two or four light weapons, or one or two heavy ones; the adapter (a 20 cm cube,
1 point) has a socket on each of its five free faces. They turn on their sockets like any part
(a rail turned a quarter lies across a face, overhanging its edge), the same validator checks
their children's footprints, cycles, parents and the budget, the mechanics and the hitboxes put
what they carry where they hold it, and losing a support loses everything on it. The fixtures
`RAIL_RACK` (six weapons on two rails), `CROSS_RAIL` (two rail guns on a turned rail) and
`ADAPTER_MAST` (a turned rail on an adapter) show them
(`cargo test -p shooter-sim --test mount_rails`); the fifth scripted replay person plays the rail
rack. A build is valid with one chassis root, no cycles, at most 32 parts and at most
150 build points, including weapons, mods and arm joints. The points bound only the robot you start
with: during a match you mount whatever its sockets and the 32 parts take, and none of it slows
you (load counts at most the weight you started that life with). There is no power, heat or cooling budget. The root
chassis is the robot's vital part (Atlas D2.i89.1, #89): there is no separate control core, and a
build naming the retired core (part code 30) is rejected as an unknown part. Nothing requires locomotion: tanks, four-legged dogs,
humanoids, stationary turrets and grappling-only machines are all valid. In the matches
people play, on a host or in practice, the bots play the six role presets, one after another by
slot (`Rules::bot_presets`). Unconfigured simulation slots, scripts and replays keep
the fixed-gun `standard` build. The client sends the player's chosen build, which the host validates (an invalid
one rejects the command) and applies at that fighter's next spawn, never while it is alive, unless
the robot has not played yet (no input applied since its person joined: the builder before the
match), when it is that build at once.
Snapshots carry each fighter's build and the one it comes back as. The cell size, chassis sizes,
part values and budgets are provisional (Atlas Q2.i70.1, Q2.i70.2), the part keys await the
asset kits, and a build changes movement only through its body (its shape collides, its locomotion
sets its share of the speed), but it is the arsenal: a fighter spawns
holding its build's first gun in the rotation (the blade only when it carries no gun; #96, the
grapple module never, #104) and fires only what the build mounts (#92). The
`pyro` loadout
carries the laser and the flamethrower (#96); the tests' over-budget `ARMORY` build carries every
weapon. You build your robot in the builder (below, **Robot builder**).

**Catalog data** (#181). The part types (code, key, label, kind, cuboid, socket faces, mass,
storage, generation, health, build points, motor drive and the kit entry that draws each part with
its fit), the weapon mods (what they fit and their tuning), the build points and the named
blueprints (every preset loadout and fixture) are JSON: `crates/shooter-sim/content/catalog.json`
and `content/blueprints.json`. `shooter-sim`'s build script parses and checks them once (unknown
fields, kinds, faces, weapons, mods or fits; codes, keys or names used twice; a drive on a part
without motors; storage on the wrong kind; an asset key that is no part or is itself a stand-in;
unknown or later-listed parents; more than 32 parts; anything but one root) and writes them as
the Rust constants the simulation, the Workshop, the bots and both clients use; nothing parses
JSON at run time, and a blueprint naming a socket its parent lacks fails the build with the
blueprint, part and socket named. Every blueprint passes the one validation
(`Catalog::validate`, tested). A new variant of an existing kind is a new entry: the battery
cell (30 storage in one cell, drawn as the battery at half its length) is one, with no Rust
change. A new behaviour is still a new `Kind` in Rust. Codes are the wire's and replays' part
IDs, so an entry keeps its code.

**Robot builder** (`shooter_client::builder`, Atlas D2.i70.11, #57). A blueprint workbench: the
main menu's Robot Workshop opens it with no match (Done makes the build active and Back drops the
edit, both returning to the menu; #154, #155; its help says Enter: Done there), and a
directly started match (`--connect` / `--map`, `?connect=` / `?map=`) opens on it: nothing plays
(and online nothing connects) until you press Ready. The robot stands in the middle, drawn from the kits as in the match, with its sockets
marked. On the left a tab for each group of parts (Robots, Body, Moving, Weapons, Power, Gear; keys 1
to 6) opens a drawer with their pictures and build points, each chassis size once under a switch
that makes the robot electric or fuelled, its root swapped in place (#130). Robots holds your saves
and six armored presets. Every gun on them rides an aim arm, two or three to a robot; only blades and
the grapple sit on the chassis. The battery, fuel tank and generator are worn on the back.

| Preset | Drive | Turret weapons | Mass | Points |
| --- | --- | --- | ---: | ---: |
| `ranger` (starter) | Two legs | SMG and double barrel, each on a long arm | 309 kg | 127 |
| `interceptor` | Four wheels | Rapid-cycler SMG and laser, each on a long arm | 374 kg | 147 |
| `bulwark` | Tracks | Rail gun on a long arm between two SMGs on short arms; no battery | 383 kg | 148 |
| `stalker` | Four legs | Overcharged double barrel and laser, each on a long arm | 317 kg | 141 |
| `warden` | Two legs with field repair | Rail gun and long-barrel SMG, each on a long arm | 333 kg | 140 |
| `brawler` | Two legs | Overcharged double barrel and flamethrower, each on a long arm | 311 kg | 132 |

The Workshop also offers Twin SMG. Use `--loadout` or `?loadout=` to play any named
blueprint, including `standard`. To add a preset, mark its entry in
`crates/shooter-sim/content/blueprints.json` with `"preset": true`, keep the starter first,
update the expected role and weapon counts in `tests/robot.rs` and regenerate the Workshop
pictures with `scripts/part-pictures.sh`. The precision aim test checks every preset against
an elevated target. The five specialist roles also play seeded matches on the Proving Cell
and Assembly Works (`the_role_presets_play_without_stranding`).

The dog uses the interim leg drive; the rover and mini-tank steer differentially on their own
actuators (#169, [captures](docs/captures/169/): each in the Workshop, made active and in a
practice match, from `menu_views`); the steer-car steers its rear wheels on its servos (#170,
below). On the right is the part in hand or selected: what it is for, its figures (a gun's damage, range,
rate and cost with its mod), its mods as buttons and what can be done with it. With neither it shows
the whole robot: health, weight, leg capacity where applicable, electricity, recharge, fuel and weapons. The points used, and what
the part being placed would add, are along the top with Undo, Redo, Mirror, Controls and Done. What
a build breaks, or what its powertrain cannot supply ("drive: combustion needs an engine"), is said
over the robot's feet: the latter is advice only, the build stays valid.

Click a part and it shows where it fits best (`builder::placing`): guns up front and high, legs and
wheels low and outside, plates in front, supplies behind, beside its like on the other side. It
faces the way it works on every mount, read off the shipped builds, so a gun on a flank still points
forward. The view turns to it. Enter or Place puts it there; or click any lit mount to place a copy, or
drag the part from its card. Teal rings show compatible mounts. An orange plus marks the
anchor and orange squares mark the other visible sockets the part will occupy. The camera
leaves room for the suggested part, including a complete aim arm. Hovering over a different
mount keeps the camera still. Sockets hidden behind other parts are not shown. The
socket under the pointer is the cell of the face the pointer is over, found by a ray from the
camera through the pointer into the parts' boxes (#124), so crowded faces, cells beside a taken
footprint, large parts and turned parents resolve to the cell actually under it; over a part
without sockets, or just off the robot, the pointer snaps to the nearest lit socket. That socket
previews the part with its real geometry, its box and the cells
its footprint reserves (the simulation's own footprint), or, if the rules refuse it, the box
and footprint in red, the cell another part holds and that part marked and the reason. What a click
commits is the build the preview showed. Mirror (N) puts a new part on both sides at once, one edit.

Click a part to select it, then V or drag it to move it, with all it carries, to another mount; C takes
another like it in hand; M cycles a weapon's mods; X or Delete removes it and what hangs from it (never
the root chassis: with a chassis in hand "Start with it" starts over). R, T and F turn the part in
hand (or, with nothing in hand, the selected part) about its socket's normal, pitch and roll
axes by the step, a quarter turn (G steps to an eighth, then about a degree, and back; Shift
turns back, Ctrl a degree whatever the step; exact either way). The root chassis turns too, in
the robot's frame and everything on it with it (#73, Atlas D2.i73.1): pitched a quarter turn a
chassis lies along the robot as an animal's body (the `hound` fixture: the 40 × 40 × 80 chassis on
four legs), while forward, the aim and the controls stay the robot's. Z undoes an edit and Y or
Shift+Z redoes it (back to the exact build), Escape cancels a drag, drops what is in hand or
deselects. Drag beside the robot, right drag or the arrow keys turn the
view, the wheel zooms, and up close the view follows the selected part. A pitched or rolled part
stays seated on the face it attaches to (#124):
it turns about its first cell and rests its lowest corner on the face, and it reserves the cells
of the face it lies over (an SMG pitched a quarter lies across two cells and takes both; turned
a degree it keeps to its own), the simulation's one rule for the preview, the hitboxes, the
bodies and the drawing alike (wire 30, replay format 23). A drop the rules refuse keeps the part in
hand. A further chassis mounts
on a socket like any part, so frames of several cuboids build up. Every edit goes through the
simulation's one validation path: an edit that breaks a structural rule (a taken cell, a mod
that does not fit, the part ceiling) is refused with the reason, and only the build points may
run over while you work; Ready takes only a valid build, which the host validates again.
Nothing warns about odd builds. A weapon may go on again on another socket; the inspector names
each copy by its number (#125). In the browser the pointer and the frame are
both device pixels, and the page keeps Ctrl+R, Ctrl+F, Ctrl+Z and Ctrl+Y for the builder (the
browser keeps Ctrl+T, so the fine pitch step there is G's).
When your robot is destroyed, the respawn counts down as before, with "[B] Edit Robot" on
screen: B opens the builder on the build you come back as and holds the respawn, at no time
limit, even across a round's start, until you press Ready and the host shows the build
configured (an input flag, `Intent::edit`; a lost connection lets go of it). While alive, Reassemble
changes the robot with what it finds (below, **Live rebuilding**). In the browser the page hides its own overlays while the builder is open. Not
in the builder yet: typed exact angles
and a testing chamber (post-beta).

**On a phone** a screen lower than 560 CSS pixels gets the same panels with finger-sized buttons, laid
out 400 units high (`builder::view::panels`), clear of a notch; the controls panel stays on the
desktop. A tap is a click, except that a tap on a lit mount moves the preview there and a second tap,
or Place, places it (`builder::view::touch`). A finger scrolls the drawer up and down, carries a part
out of it sideways and turns the view anywhere else; two zoom. A second tap on the open tab folds the
drawer away. The parts' pictures (`assets/parts.png`) are rendered from the kits by
`scripts/part-pictures.sh`: run it after adding a part or preset or changing a model.

**Saved builds** (`shooter_client::builder::saved`, #140). In the builder, before the match,
between lives and in the Workshop, the Robots tab (B) keeps them: type a name
(letters, digits, `-`, Space for `_`, up to 16; Backspace erases; a phone asks for it) and press Enter
or Save to save
the build on the bench with its control layout (the build's preset if you kept it). A name
already saved asks first: Save again (Overwrite?) to write over it. Click a listed save to put it
on the bench (one edit: Z takes it back); Delete removes it on a second press. A save is a versioned envelope (magic `SHBD`, format version, name, the
build in the simulation's wire encoding, `shooter_sim::wire::encode_build`, and the layout in
`encode_bindings`), kept as hex text. Loading puts the save through the bench's validation (every
rule but the build-point ceiling, so a build over budget saved while you were working on it comes
back to be finished; Ready still takes only a valid build) and the layout through the bindings
check against that build; a save of another format version, a damaged one or one the rules
refuse is refused with the reason and the bench keeps its build. The native client keeps one
file per build, `<NAME>.build`, in `shooter/builds` under the user's data directory
(`$XDG_DATA_HOME` or `~/.local/share` on Linux, `~/Library/Application Support` on macOS,
`%APPDATA%` on Windows); the browser keeps them in the page's `localStorage` as
`shooter.build.<NAME>`, and a blocked or full storage shows its error instead of saving.
[Capture](docs/captures/140/builds.png). The active build (#155, above under the main menu) is
the same envelope, its name the save that held exactly the readied build and layout (empty if
none), kept with the preferences rather than among the saves, so deleting or overwriting a save
never changes what plays; reading it back also applies the beta catalog's full verdict (the
build points too). [Captures](docs/captures/155/).
`cargo run -p shooter-client --release --example builder_views -- <dir>` (`<dir> phone`: the phone
layout, `field_views -- <dir> phone` Reassemble's; [captures](docs/captures/workshop/)) renders the bench
(before the match, a part being placed, snapping on a crowded face, a part turned about each
axis, a refused placement, a turned parent, a part selected again, a selected weapon, the
controls panel, the saved builds panel, an over-budget build, a build between lives) offscreen;
[captures](docs/captures/57-builder/), [snapping and turning](docs/captures/124/).
`node scripts/builder-web.mjs <dir>` (after `scripts/build-web.sh`, with a GPU) clicks the
builder through in headless Chromium as a person would, with the mouse and keys: a part from
the catalogue, a socket under the pointer, the part turned about each axis in hand (R, T, F; G
to an eighth and a degree), placed, turned on its socket, undone and redone to the exact builds,
a refused placement, a cancelled drag and Ready into the match. Each step checks the page's
builder readout (`window.shooterBuilder`: the build's bytes, the part in hand, the placement
under the pointer and its verdict, where the sockets and buttons are) and is screenshotted
([browser captures](docs/captures/124/), `browser-*.png`).

**Energy and fuel** (#128, Atlas D2.i123.1–4). Every robot has two pools (`shooter_sim::energy`,
Atlas D2.i70.3, D2.i70.4, D2.i89.1): electricity and fuel. The root chassis stores 100
electricity (other chassis sections nothing) and recovers nothing by itself; each battery (a
20 × 40 × 20 cm part, 5 build points, 20 kg) adds 60 stored electricity, each fuel tank (20 cm,
3 points, 1 kg) 1000 fuel, and each generator (20 cm, 5 points, 1 kg) burns at most 12 fuel a
second from the tanks into twice as much electricity (24 a second, what the chassis used to
regenerate), only while there is room to store it: a full robot burns nothing, and no
electricity comes from nothing. Every named loadout carries a tank on its chassis' roof beside
the sensor with a generator on it (the fixtures too). Robots spawn fully charged with half a tank on maps with fuel stations.
On maps without a fuel supply they start with full tanks. Generators and stations
(#129, below) are the only ways to replenish these stores. Every consumer pays electricity: an SMG bolt 2, a rail shot 30, a rocket 20, a grapple
hook 10, a blade swing 5, a shotgun blast 12, the laser 0.35 every tick it burns (21 a second,
a little less than a generator makes, so it can finish a burn on the move), a repair 15 a second, and the motors
by their work (below): walking costs by speed and load, standing nothing. The flamethrower burns fuel instead: 0.5 every
tick (30 a second, a tank's 1000 in about half a minute). A request is granted whole or
not at all: with too little electricity the shot, swing or hook simply does not happen (no
cooldown is spent), a walk does not start (the robot stands, its legs at rest), and each works
again once the generator has paid for it; nothing goes below zero and nothing is paid twice.
Within a tick a robot's requests go first come, first served in a fixed order: its motors (the
walk, then its joints), a thruster jump, the grapple module's hook, the blade swing, the guns,
then a repair; the generators run after them (provisional, Atlas Q2.i70.4). Depletion stops only
what needs the empty resource: out of fuel, the stored electricity still walks and fires; out of
electricity, the generator still burns fuel and restarts them; with neither the robot stands and
lives (no limp mode, no death; it may self-destruct, below). There is no heat or cooling. The host owns
the pools; snapshots carry each robot's electricity and fuel, the client predicts its own,
replays reproduce them, and the HUD shows them. Values are provisional (Atlas Q2.i70.1). A lost
battery or tank (destroyed, or carried off with a part it hung from) takes its storage and its
share of what it held with it, once, and a lost generator stops the recharge; a destroyed
battery also blasts its neighbours (below, **Part damage**). A robot whose tank or generator is
shot off keeps fighting on what it holds, then stands until it dies.

**Powertrains** (#130, Atlas D2.i123.3). The root chassis sets the robot's power: each chassis size
comes electric (codes 1 to 3) or combustion (4 to 6, the same cuboids, mass, points and health).
An electric robot is the above: its root stores the 100 electricity and its locomotion draws
electricity. A combustion robot's root stores nothing; its locomotion burns fuel through an
engine (`robot.engine`, 20 × 40 × 20 cm, 5 points, 1 kg, 60 health), as much fuel as an electric
drive would draw electricity, and cannot walk without a connected engine or with empty tanks. The
two mix through the same parts and budgets, with no free conversion: an electric robot's
flamethrower needs a fuel tank, and a combustion robot's electrical weapons, blade, grapple,
joints and repairs need a battery to store electricity and a generator to refill it, which on a
combustion chassis makes 1 electricity a fuel instead of 2 (an electric robot recharges twice as
fast; a combustion robot drives on its tanks' large store, 1000 fuel for 3 points against a
battery's 60 for 5). Losing an engine, tank, generator or battery stops only what runs on it; the
root chassis stays the only vital part. The `stoker` loadout is a combustion hybrid (below); the
others are electric. Values are provisional (Atlas Q2.i123.2). The engine is drawn as the
battery and the combustion chassis as the electric ones until the robot kit models them
(moritzbrantner/asset-tooling#837).

**Part damage** (`shooter_sim::damage`, Atlas D2.i89.1, D2.i70.8, #56, #89). Every part of a
build has its own health (provisional, Atlas Q2.i70.1: chassis 270, 290 and 310 by size, so a front
rail kill still takes four hits, or three overcharged; beams 50 and 60, mount rails 45 and 55,
adapter 40, hinge and rotor 40,
battery 60, sensor 30, leg 70, wheel 50, track 90, armor plate
120, light weapons 60, heavy ones 90). The host places each fighter's parts as boxes where its
mechanical robot's bodies carry them (below, **Robot movement in a match**), and resolves every strike
onto them, deterministically, each part at most once a strike: a hitscan beam, a pellet or a
rocket meets the parts along its path (a shot through a gap flies on); the first one takes the
damage, unless it is an armor plate and the weapon penetrates, when the plate takes the rest and
a share goes on to the part behind it (rail gun 50 %, SMG and laser 20 %, nothing else;
provisional). A blast (a rocket's splash, a battery's) hurts every part within reach by its
falloff to that part; the blade and the flame strike the part nearest the attacker's eye.
Lag-compensated shots and swings meet the parts where the shooter saw them. A part
works fully until zero; then it is destroyed for the rest of that life and everything no longer
connected to the root chassis through the part tree falls away with it (breaking a beam drops it
and whatever hangs from it; another chassis section is ordinary structure). Destroying the root chassis
is the only kill; respawn restores the configured build whole. A lost
weapon part no longer fires or swings and cannot be selected (nor can a gun the build never
carried, #92); a destroyed battery sets off a small blast (40 at its
centre, 0.8 m; provisional, Atlas Q2.i70.5) through the same damage, and a battery it destroys
blasts in turn, once each; a robot with no connected leg, wheel or track cannot walk or jump
but stays alive while its root chassis does. A lost leg, wheel or track comes off the
robot's bodies: it no longer holds it up (a robot whose legs are shot off drops onto its chassis
and lies there), and the robot walks at the share of its locomotion it still has (three quarters
on three of four legs); on its last leg it hops ahead at about 0.9 m/s (#58, Atlas D2.i58.2). A
walker in Simulation carries 150 kg per connected leg at full speed. Beyond that rating,
speed scales with capacity divided by weight, down to half speed. The more legs, wheels and tracks stand
on the ground, the faster: two carry a robot at its full speed, each one more adds 5 %, up to eight
(`Traction::standing_permille`). Ranger walks at full speed
and Warden at about 93%. Assisted halves the load penalty and Arcade ignores it. On wheels
or tracks, 350 kg gives the reference half-second acceleration. Heavier builds take longer to
accelerate and turn wider at speed, with the same top speed and pivot rate.
Snapshots carry every part's health (the lost parts follow from it), with a hit's part and each
detachment as events; the client's prediction takes the host's part state, replays reproduce it
and bots aim at their target's root chassis and switch off a lost gun.

**Self-destruct** (`shooter_sim::destruct`, #131, Atlas D2.i123.10). Any robot can blow itself
up: Backspace (a pad's Back button, the touch bar's Destruct button; rebindable as
`robot.selfDestruct`) arms a 3 s countdown on the host and, pressed again during it, cancels it.
It needs nothing (#182): a bare chassis, a robot stranded without electricity, fuel, legs or
wheels that can turn, one that lost its weapons or modules, or one in the air arms it all the
same, and comes back after the respawn delay like any dead robot. The HUD always names the key
(the touch bar always has the button), and Reassemble lets it through. While a living robot is
stranded (no connected locomotion, or nothing left or makeable to drive it) its HUD says so and
names the bound key (the Destruct button on touch). Dying during the
countdown, or the round ending, cancels it; a dead robot cannot arm. When it ends the robot dies
(a suicide: a frag lost) and blows up at its centre with what it still carries: 1 damage for
every 10 fuel in its connected tanks and 1 for every unit of charge in its connected batteries
(a full tank 100, a full battery 60; at most 300), falling off to nothing at 1.5 m plus 1 cm a
point (a full standard build 100 within 2.5 m, a full heavy 160 within 3.1 m). A tank or battery
lost before took its contents, a battery destroyed before has already blasted, and an empty
robot only dies. An optional **demolition charge** (#182; a one-cell part, 6 points, 8 kg, 30
health, drawn as the battery at half its length until the kit models it) adds 120 to the blast
while it is still connected, through the same blast; destroyed or cut off before, it adds
nothing, and it never blows by itself. The blast strikes every other robot's parts in reach through the part damage
above, except where arena geometry stands between (cover shelters), and damages placeables and
dummies; each robot it kills is a frag for the self-destructing one (one opponent taken along
nets nothing). Everyone sees a red light pulsing on the counting robot and hears its warning
tone; its owner's HUD shows the seconds left, the blast it would make and the bound key to cancel. Bots
never self-destruct. Values are provisional (Atlas Q2.i123.2).

**Ammunition** (`shooter_sim::ammo`, #185, Atlas D2.i185.1). The rocket launcher fires rockets,
the shotguns fire shells and the SMG fires bullets. Each barrel spends one round.
A double blast draws electricity once. Other weapons take no ammunition. The rounds live in the magazines of connected parts, from the catalog (each
launcher carries 6 rockets, each shotgun 16 shells and each SMG 72 bullets; a rocket rack adds 8 rockets and a shell box
24 shells, both drawn as the battery until the kit models them), every copy of a weapon drawing
on its type's one pool. A robot spawns full; a part lost takes its magazine's share; a fed shot
needs a round left and takes it only when its energy is granted too, so a refused shot takes
nothing; the wrong ammunition feeds nothing. A robot that dies drops the rounds it held where its
feet were (a rack of shells, two rockets in a frame, a can of bullets, one for each kind it held, each in its
own light, 30 s, at most 16, cleared at the round's end); any living robot in reach
takes what fits in its magazines, the nearest first, and what does not fit stays (its HUD says
so). The weapon chips show the rounds left ("SHOTGUN (14)", red at none:
[capture](docs/captures/185/)); bots switch away from an empty weapon. An arena's ammunition
stations refill the magazines (below, **Resupply stations**); ammunition adds nothing to a
self-destruct blast. Values are provisional (Atlas Q2.i123.2).

**Resupply stations** (`shooter_sim::resupply`, #129, Atlas D2.i123.6). The proving cell, assembly works
and drydock each have twelve stations. Six sit along the original routes and six
in a new outer lane with staggered cover. Split and Cargo each have six. The
stations come in opposing pairs, at least 5 m from spawn points. Cyan stations
recharge batteries, amber stations refill fuel and red stations supply ammunition.
A charger, a fuel pump or an ammunition rack stands at the edge of each station's pad, with
its back to a wall or cover where there is one ([captures](docs/captures/stations/)). The pad's lit corners show the reach and the
icon on the sign and floor shows the resource. The machines are solid and stop robots and shots. On Split and
Cargo the arena kit's own housings stand there instead.

Each station also offers a full-health weapon. Find lasers at charging stations,
flamethrowers at fuel stops and shotguns at ammunition stations. On the outer
lane the charging stations offer rail guns and ammunition stations offer rocket
launchers. These weapons use the same pickup, magnet and rebuild controls as
salvage. Empty locations restock together every 30 seconds.

Standing still on the ground within its reach (no move key; looking, aiming and firing are free)
refills by itself, a tick at a time: 30 electricity or 120 fuel a second, or one round of every type the
robot has a magazine for five times a second, never past the connected batteries, tanks and
magazines. Moving, leaving the reach, dying and the round's end stop it. A station serves one robot at a time, the nearest (then the
lowest slot), so a contested station is fought over; a robot that is full, or has no storage for
the resource (no tank, no magazine), takes nothing and keeps nobody out. In reach the HUD says
"STAND STILL TO REFILL …", "REFILLING …" or "NO ROOM FOR …" in the station's colour; a station in use
lights up for everyone and the robot it serves hears a soft tone. Snapshots carry the station
serving each fighter and for how long, so prediction and replays agree.
Bots short on supplies can make an open detour of up to 18 m on their level.
Values are provisional (Atlas Q2.i123.2). The staged
`--scene resupply` (`?scene=resupply`) empties some shells and refills them at the map's
ammunition station ([captures](docs/captures/129/), native and WebGPU).

**Live rebuilding** (`shooter_sim::salvage`, #184). Press B (Reassemble on touch,
rebindable as `robot.salvage`) while alive. The camera swings around to face your robot
in the arena. Keep driving with WASD or the move stick while you build. Drag beside the robot
to orbit independently of steering, and scroll or pinch to zoom. Press B, Escape or Done to ease back
to your previous aim. The match continues and you can take damage.

- What the robot had when it set out and has lost is named at the top and outlined where it was. With
  any of it in your bag or in reach, **V** (Put everything back) mounts all of it where it was, one
  part after the other.
- Walk within 1.5 m of a dropped weapon. The nearest available one gets a green
  outline and a hint with its remaining health and the current pickup binding.
  Press **G** or tap **Pick up** to collect it. With a full bag, use **B** or
  **Reassemble** to fit it directly. Destroyed weapons still leave no pickup.
  The bag holds six parts. Carried parts keep their health and modifications,
  never expire and contribute nothing to the robot until installed. Death or
  leaving the slot releases them. B opens Edit Robot while dead.
- A short chime and a 2.5-second notice confirm the part, mod, health and slot.
  The new slot pulses green. Press **B** then its **number** immediately and
  choose a lit socket. Removing a part leaves the other numbers alone. New
  pickups take the first free slot. Dim cards fit nowhere as they face by
  themselves. Try rotating the part or freeing a mount.
- **B** opens the bar with carried parts first, followed by nearby floor parts
  you can still fit directly, with their pictures and health. **Q / E** cycle across pages, **1–6**
  select a visible card, and Tab advances a page.
- Pick a part and move the mouse towards the robot. A [translucent model](docs/captures/workshop/cursor.jpg)
  follows the pointer. **Teal rings** mark visible mounts where that part fits. Move near a ring
  to snap the model into place and see its orientation. The [active ring](docs/captures/workshop/desktop-reassemble.jpg)
  turns orange with a plus. Orange squares show additional visible sockets the part needs,
  including any extra space for its mod. Click once or drop the card there to install. On touch, drag the card
  or tap a mount to preview it and tap again to install.
- **V** or Enter uses the previewed mount. Away from the robot the shortcut uses the suggested
  mount, preferring the previous location of a lost part and then the best free socket.
  R, Y and F rotate yaw, pitch and roll. Shift reverses rotation and Ctrl
  makes a fine adjustment. Right-click clears the selection.
- There are no modes: click a part of the robot to see its health and **C** (Take off) puts it in the
  bag, outermost parts first. The chassis stays attached. A full bag prevents it. **T** drops the
  selected carried part at your feet for anyone to take. Up to 16 dropped items last 30 seconds each.
  Station stock has its own allowance.
- Removal is immediate. A new part slides in and locks over 0.6 seconds (36 ticks).
  On chassis, beams, rails and adapters the collar turns 45° over the incoming
  tabs before it pulls the part flush. Only the collar turns, preserving the chosen orientation.
  During that time the part is reserved and inactive. You can return to play while it
  fits. Losing the support or dying interrupts the fit and releases the part at your feet.
  Parts retain damage and modifications.
  Respawning restores the configured build. The host checks range, ownership of the socket,
  available space, the part ceiling and connected parts. Contested pickups go to the nearest
  claimant, then the lowest slot. Losing a support or dying still drops intact weapons.
  The scripted `--scene salvage` uses the automatic claim for replay coverage.

**Combat feedback.** Red indicators point toward attackers. A brief diagram
above the vitals shows the current build with healthy parts in white, damaged
parts in amber, critical parts in red and the repair target in cyan. Detached
parts disappear. Hit notices identify the weapon and part hit. Short messages
explain blocked shots, show supplies gained and identify active arena modules.
Arena modules activate on collection and use no bag slot.

Build validation and load handling must match on hosts and clients. Use wire version 56
and replay format 47. The offscreen
`field_views` example exercises the live camera, placement and removal on the assembly works.
Pass `dock` after the output directory for a zoomed side view of the installation.

To add workshops, use `Workshops::square` with offsets along each wall in centimetres or
`Workshops::ends` for two rooms per end. Both build the same walls, ceiling and sheltered
repair anchors from kit placements. Reserve 10 m of depth plus a clear approach. For Blender
halls, extend the shell in `scripts/hall-layouts.py` and regenerate the scene and collision
export together. Add the dimensions and room count to the workshop test. To check a map
from the approach and then mount and remove a part inside, run

```sh
cargo test --locked -p shooter-sim --test workshops
cargo build --locked -p shooter-client --example arena_views --example field_views
heavy --gpu target/debug/examples/arena_views helix target/rooms/helix workshop
heavy --gpu target/debug/examples/field_views target/rooms/helix/live workshop helix
```

**Collisions and debris** (`shooter_sim::mechanics`, Atlas D2.i70.10, #75; D2.i251.1, #251).
Nothing a robot runs into and no fall damages it: rams, walls at speed and long falls only push
it (collision damage was dropped with the ragdoll direction, #251). A part carried away whole
when its parent breaks, at least 12 kg,
stays a physical body for a while (debris: it falls, collides with the arena, robots and other
debris), retiring after 5 s, after lying still 1 s, at its robot's respawn, or as the oldest past
16 at once (provisional, Q2.i70.6); destroyed and lighter parts shatter (clients let them fall
on their own). Snapshots carry the debris exactly (wire 20), the prediction resumes among it, and
clients draw those parts where the debris is.
`cargo test -p shooter-sim --test collisions` checks that a ram, a wall at speed and 60 m falls
hurt nothing, a broken parent's branch as debris, the budget, exact continuation and the wire;
with `--release -- --ignored --nocapture` it measures twelve robots shedding debris.

**Field repair** (`shooter_sim::repair`, Atlas D2.i70.9, #61). A build may mount repair modules
(`robot.repair-module`: 20 × 20 × 20 cm, 12 kg, 8 points, 40 health; the `mechanic` loadout has
one on its chassis' back). R opens a quick menu over the running match listing only the parts the
robot may repair now: damaged, still connected, and within 0.6 m of a working module's centre
where the robot's bodies carry them (a module does not repair itself). The wheel or Q/E moves
through it, R again repairs the chosen part (or stops the repair under way) and closes it; the
part is lit teal on the robot, and the robot keeps walking, aiming and firing. The order goes to
the host, which refuses a part that is not eligible (stale, out of reach, whole, destroyed). A
repair restores one health every 0.1 s for 15 electricity a second, after the tick's motors,
jump, swing and shots, so an empty pool holds it until the generator pays; it ends when the part is whole and stops when the part or its module is lost or out of
reach. A hit on the part under repair or on its module pauses it for 0.75 s (a further hit starts
the pause over): no health and no energy meanwhile, the work done is kept and it resumes by
itself; hits elsewhere do not pause it. Destroyed parts stay gone; death ends a repair and
respawn restores the build. Snapshots carry each fighter's repair (part, module, progress,
pause) and the parts it may repair; the client predicts its own, replays reproduce it, and bots
do not repair. The radius, rate, energy and pause are provisional (Atlas Q2.i70.3). The robot kit
has no repair module model yet (moritzbrantner/asset-tooling#742): it is drawn as the sensor.
Views (the menu with the leg lit, repairing, paused; `--example repair_views`):
[docs/captures/61](docs/captures/61).

**Control layouts** (`shooter_sim::bindings`, Atlas D2.i70.7, #74). A robot's actuators (its
legs, wheels, tracks, hinges and rotors) follow one control layout: up to 24 bindings, each from
a key, a mouse button or a mouse axis to one actuator or an action group of up to 8, with its own
inversion (and per part, so one side of a differential drive runs backward), strength (or mouse
sensitivity), hold or toggle for a key or button, and relative steering (stops when the mouse
stops) or cursor-offset steering (stays where the mouse left it) for a mouse axis; the legs' gait
(suggested, biped, quadruped, all at once) is part of it. Each binding gives a stride (legs
only), a rate or an angle; a part takes the kind of the first binding naming it and the sum of
that kind. Nothing is timed, sequenced or conditional. Every build starts on its preset, an
ordinary layout suggested from what is mounted where and correcting nothing: W strides every leg
forward and S back, D and A turn the legs differentially; W rolls each wheel and track the way its
axle rolls it ahead (a wheel on the front or back rolls the robot sideways: its mounting says
so), A and D differentially; the mouse's horizontal offset turns every rotor and its vertical
offset every hinge that carries no gun (one that does follows the aim, below). **Steering
motors** (#170): a hinge or rotor turning about the robot's vertical that carries a wheel with a level axle steers it, and the
preset finds it from what it carries, not from a vehicle class: A and D hold such servos at
15 % of a quarter turn (about 13.5°, provisional) the way that turns the rolling robot left or
right (wheels ahead of its other axles into the turn, wheels behind them out of it), back to
straight on release, and no longer turn its wheels differentially (tracks still do); standing,
D turns the servos and not the robot, and in reverse the nose swings the other way, as a car's.
The mouse offset and the precision aim leave steering servos alone; a person's own layout may
still bind them, at any strength, within the hinge's quarter turn. A steering servo shot off
takes its wheel with it and the other servos still steer; with none left A and D turn the
wheels differentially again. A binding may instead fire guns (#127): one
gun is a direct weapon button, several a weapon group (keys and mouse buttons only, held or
toggled; the blade and the grapple stay on their own keys); the preset's is every gun on the
middle mouse button. A binding may also make joints **track the aim** (#132, keys and mouse
buttons only, held or toggled): while it is on, each joint in its group is told to track
instead of whatever else binds it, and the host, from its own state, turns that word into the
servo angle that points the first gun the joint carries at the camera's target, as far as the
joint's own axis can and clamped to its limits (a hinge a quarter turn either way, a rotor
without end); the joint gets there at its servo's speed and torque, paying its draw from the
pool, and a joint that has lost its gun holds where it is, a lost or unpowered one aims nothing.
The default Aim binding tracks continuously with every joint that carries a gun. On other joints,
holding Aim tracks the reticle and releasing it restores mouse offset control. In the builder K (or Controls) opens the
controls panel in the inspector's place: pick a binding, press Key... and a key (or Mouse to cycle
the mouse inputs), change its mode, command, inversion and strength, click a part on the robot
and Part +/- or Flip Part, New for a new binding on the selected part (on a gun: a fire binding),
Preset to go back; every edit is checked against the build's actuators and guns by the
simulation and refused with its reason.
Ready takes the layout with the build; while you have not edited it, it follows your build's
preset. The client resolves the layout every tick and its input carries the resulting
per-actuator commands and the guns asked to fire (wire 22 and on; wire 23 and replay format 16
address weapons by copy, #125; wire 24 and replay format 17 carry the fire requests, #127; wire
25 and replay format 18 a joint's track word, which carries no angle, #132); the
host takes only commands the robot's connected actuators can take and rests every other
actuator, and fires only guns the robot still has, so a tampered input moves or fires nothing
a layout could not. Bots press their build's preset from their movement. The layout lives for
the session (not saved yet).
**The tank drive carries a robot on wheels or tracks alone** (#250, Atlas D2.i250.1): W and S
drive it forward and back the way its wheels and tracks roll (along its chassis on an ordinary
build), reaching its top speed in about half a second. Braking takes half that time,
including when reversing. A and D pivot at 6 rad/s and ease off at speed. In Simulation,
lighter builds accelerate and brake faster and turn more tightly at speed. Assisted halves
the mass effect and Arcade removes it. Steering stays the same in reverse. Its wheels and tracks roll free under it as the ground passes; steering
servos still show A and D. Space does nothing unless it carries the thruster module, and the
jump pads still throw it; in the air it flies as it was thrown. Driving pays its locomotion's
draw from the chassis' drive resource, so with its electricity (or, on a combustion chassis,
its fuel) gone it stops; with its wheels and tracks all lost it lies where it is, and lost ones
slow it as lost legs do. A car tops out at about 6.2 m/s and a tank at about 5.5 m/s under
Simulation, faster under Assisted and Arcade (the handling's wheel and track knobs,
`shooter_sim::tank`, provisional). A track's road wheels reach 4 cm past its cuboid, so a
track level with its hull's bottom holds the hull off the ground (the kit's drawn road wheels
are 4 cm smaller). Bots on wheels or tracks turn their chassis toward where they go and fire
their chassis' guns once they face their target. (Before #250 the wheels and tracks drove on
their own motors, #58, with a wheel's traction control, #170.) What it does not do yet: **legs.** A robot with a connected leg is still
moved by the interim movement drive below (WASD, Shift, C, Space with its legs, the camera
turning it), the bounded fallback until legs balance on their own servos (Atlas D2.i74.1
records the experiments: four-legged loadouts walk straight at about 1 m/s on a leg balance
assist but still topple turning, backing, leaping and on kerbs; bipeds fall); its legs stride
through the preset, which with the drive is mostly seen, not felt. The joints (turrets) are
moved by the layout alone. `cargo test -p shooter-sim --test bindings` covers the layouts, the presets driving
wheels, legs and turrets in the mechanics world (no drive), the codecs and the host's check.

**Mechanics** (`shooter_sim::mechanics`, Atlas D2.i70.5, #73). The simulation
builds any valid robot as a mechanical one in a dynamic world of its own
(`shooter_sim::physics::articulated`, on physics-engine's compound bodies and revolute joints
with motors): every part placed in space from its socket and exact orientation, rigidly joined
parts one compound body with each part's mass where it is mounted, and a separate body on a
motorised joint for what sits on a hinge (a servo within a quarter turn either way) or a rotor
(a continuous motor), for each wheel (a sphere: physics-engine has no cylinders), each of a
track's two road wheels and each leg (one self-contained module: a thigh on a hip servo and a
shin with a flat foot on a knee servo). A joint that carries only locomotion (a wheel on a
steering hinge, #170) turns as a whole: its mass rides on its output, the body the wheel hangs
from, and its collider is its output flange (the outer eighth of its cuboid), so turning it
never swings its housing into a neighbouring wheel. Half of an 8 kg hinge there, between a
150 kg chassis and a 20 kg wheel, let the wheel fold under the chassis at the match's gravity
(the solver's mass ratio); the hinge's servo gives 150 N·m (provisional; at 40 N·m a steered
wheel's tyre turned it off its angle). Each tick a robot's actuators take one command each (a
rate, an angle, a leg's stride or idle) and ask the robot's electricity for their work, first
come, first served in part-ID order: the part's rated draw scaled by how hard the command drives
it (a stride's length, a rate against the top rate, a servo's angle off centre) and, for
locomotion, by the robot's mass against 200 kg (#128); a motor at rest costs nothing, and a
refused motor is off that tick. Mounting orientation is authoritative: a wheel turns about its own mount normal, so
the same command spins a car in place, wheels on its front and back strafe it, and lopsided mass
tips it over. Legs walk through a gait preset suggested from the attached legs (two: a biped
that steps quickly, four: a crawl, one leg at a time) and can be overridden; the presets only
command the hip and knee servos, so legs mounted wrong go nowhere and nothing teleports. Each
actuator reports its angle, rate, torque and whether it stalled (at its torque, far from its
command). Part poses and per-part ray hits follow the bodies, and the state encodes exactly
(`wire::encode_mechanics`, `encode_controls`): a world restored from it continues bit for bit.
Masses, torques, rates, draws and gait timings are provisional; a 12-robot scene
(66 joints) steps in about 0.18 ms a tick natively on physics-engine.

**Movement and robot art.** Under Simulation an unloaded robot walks at 5.4 m/s,
sprints at 6 m/s and jumps about 0.9 m. The match biped alternates feet every 14 ticks
with a 13-tick return swing. The client uses [baked](docs/performance.md#models) Blender meshes from
`art/models/shells.glb` in place of the kit chassis, legs, hinges and rotors
and as panels over the other parts. Electric and combustion chassis share shells by size.
At half health or below, the chassis switches to its `.damaged` mesh with the frame exposed.
Field repair above half health restores the covers. Each mesh uses its part key and, for a rigged part,
a colon and the joint name. The Workshop's rotor and first hinge use matched
`.fold` variants with a shared rear bearing. Coordinates are local to the kit part. A two-link solve
bends the longer legs between the simulated hip and ankle while preserving the foot pose.
In matches the client selects [simpler meshes for distant robots](docs/performance.md#robot-detail)
on every graphics preset. Small locked connectors use one mesh even on the local robot.
Close inspection, installation and the Workshop use the closer mesh.
These visual changes leave collision, mounting and aim unchanged.

**Robot movement in a match**. Every living robot moves through the arena as one upright
capsule, 1.8 m tall and 60–80 cm across. Spreading heavy parts away from the chassis centre
makes the robot wider. Standard fits through a 70 cm gap, while the mini-tank needs more room.
Bots use their own width to choose routes. The capsule stays round as the robot turns or aims,
so a long arm can visually overlap cover without catching on it. Robots slide along walls,
step up ledges up to 35 cm high and collide with scenery, target dummies and each other.
Detached debris can tumble without blocking a player.

Wheels and tracks steer like a tank and stay level through turns, jumps and impacts. Walkers
can strafe, sprint, jump and lean to aim. The animated joints follow the moving chassis.
Shots still hit individual parts where they appear. Losing locomotion reduces speed, and losing
all of it leaves the chassis on the ground without powered movement. Snapshots carry the root
motion, joint poses, lost parts and gait clock so clients can resume prediction.

**Sounds** (`shooter_client::sound_kit`, #357). Weapons, impacts, steps and reloads play the CC0
recordings of the sound kit (`assets/kits/sounds`, built by `kits/sounds.ts`; `$SHOOTER_SOUND_KIT`
names another folder). A cue with several recordings plays them in turn. The cues,
their priorities, cooldowns and voice limits are `audio.rs`'s, each with a generated tone: the
tones play while the browser fetches the recordings, when the kit cannot be loaded, and in place of
any recording that does not decode. Settings → Credits names who recorded them.

**Robot models** (`shooter_client::robots`, #54). Both clients draw every fighter as its validated
build from three of the game's kits (`kits/`): `robot` (the chassis, beams, hinge, rotor,
sensor, battery, the armor plate and its damaged look, and the rigged leg with its walk clips),
`weapons` (the eight weapons, rigged with their states and glow channels, and the four
mods) and `locomotion` (the wheel and the track, each with its `roll` clip and a
damaged look). The finished kits are committed in `assets/kits/robot`, `assets/kits/weapons` and
`assets/kits/locomotion`, where the native client reads them (`$SHOOTER_ROBOT_KIT`,
`$SHOOTER_WEAPON_KIT` and `$SHOOTER_LOCOMOTION_KIT` name other folders); `scripts/build-web.sh`
packs each into `web/dist/kits/<name>.kit.tar` (`scripts/pack-kits.sh`), which the browser
fetches in one request a kit and reads in memory. The client is built with the SHA-256 of each
kit's manifest (its `export.ref.json`); the manifest is checked against it and every file against
the manifest and bounds (4 MiB a file, 8 MiB a load, 16 MiB and 30 s a tar in the browser), every kit key must
be a catalog part or mod of that kit and every catalog part and mod must be in a kit; otherwise
the load fails, the HUD says why and the fighters stay boxes. The repair module, the mount rails, the
adapter, the fuel tank, the generator, the engine and the combustion chassis have their own models
(asset-tooling#932, #933, #934); a part the kit does not model yet is drawn with the catalog's
stand-in (its `asset`: the battery cell and the demolition charge as the battery at half its length). Each part sits where the simulation
places it (`mechanics::placements`), so loadouts look different, and each mod sits on its
weapon's anchor from the weapons kit's descriptor. Wheels and tracks turn about the axles the
locomotion kit's descriptor (`socket-grid-kit-descriptor-v3`) puts exactly where the simulation's
mechanics turn them (the mount normal; the wheel's 0.18 m tyre, the track's two 0.1 m road
wheels), by their `roll` clip at the joint's angle (the belt moves with the wheels).

Every living robot is drawn where the simulation has its mechanical robot's bodies
(`robots::frames`): the local one from the prediction, the others between the two snapshots
around the drawing clock (each body's frame blended), moved with the fighter's drawn centre. Each
part sits on the body that carries it, so the robot stands, leans, and with its legs shot off lies
on its chassis as the simulation has it; a leg's hip and knee take the angles its thigh and shin
have turned (its ankle stays at rest: the simulation's foot is fixed to its shin), so the legs
stride with the simulation's gait; a wheel or a track rolls by the angle its body (a track's first
road wheel) has turned about its axle; a hinge's or rotor's moving piece, and everything on it,
turns as the body it carries has turned. The kit's leg clips are not played. Without a mechanical
robot (the builder's bench) a robot stands at rest on its feet. The weapons play the kit's
states from the match (`robots::weapon`): a shot's recoil and muzzle flash, the laser's and
flamethrower's loops while firing, the rail gun's recharge and the bazooka's rocket leaving its
tube and the next one sliding up it (#243) over their (mod-tuned) refire time,
the grapple's launch (its hook flies to where the host set it, the cable runs from the launcher)
and retract, and the blade extending when held or
swung, retracting otherwise, and the kit's quick-melee swing about its wrist (the part it is
mounted on stays rigid); between shots each weapon's charge light shows the robot's energy pool. Shots, beams,
flames and pellets are drawn from the weapon's muzzle frame (the long barrel's when it has one)
rather than a guessed offset. The named loadouts mount every weapon on the root chassis' front with
its muzzle along the aim (#91), so shots leave muzzles that face it; the simulation decides where
shots start and what they hit. A dead robot topples over until it
respawns (procedural: a dead fighter has no mechanical robot). A legged robot the legged assist
carries straight sideways steps in place (#54, Atlas D2.i54.1): its legs swing only fore and aft,
so the simulation lifts each foot on the gait's timing without sweeping the hip, and both clients
draw the legs where those bodies are. The assist carries a robot the way its legs stride (#73,
Atlas D2.i73.2): legs mounted a quarter turn round walk it sideways, as a strafer's wheels roll
it, legs turned half walk it backward, and legs whose strides cancel out carry it nowhere. Parts a robot has
lost (from the host's per-part state in each snapshot) fall from where they came off to the floor
with their weapons and mods and lie there until it respawns (the ones the host keeps as physical
debris are drawn where the snapshot has them and vanish when it retires them), while the rest of it stays on its
bodies; damaged parts draw their damaged look where the kit has one (the armor plate, the wheel
and the track). `cargo run -p shooter-client --release --example robot_gallery -- <dir>`
renders the loadouts and mechanics fixtures as the simulation spawns them (the turret's rotor and
hinge driven), the standard build standing, walking, walking on one leg and lying on its chassis
without legs (each alone in the mechanics world, without the match's drive that holds a fighter
upright), the weapons' states, the mods, and the wheeled fixtures and the gallery's own mini-tank
as the simulation drove them (in the simulation its hull rests on the floor and its tracks spin
without moving it, #58) with damaged and lost wheels and tracks offscreen
([captures](docs/captures/54-locomotion/), [mechanics poses](docs/captures/54/)).

**Weapon mods.** A weapon can carry one mod. Digital optics cost 2 points and 1 kg
for Reflex or 4 points and 2 kg for Survey. They leave the weapon’s firing stats unchanged.
The four firing mods are the *rapid cycler* (SMG,
rail gun, shotgun: 65% refire time, 75% damage, so each second of fire costs half again the
energy), the *overcharger* (same guns: 125% damage, 130% refire time, 150% energy a shot), the
*long barrel* (SMG, rail gun, laser: 150% range, 110% refire time, and its weapon becomes a
two-cell module) and the *efficiency coil* (SMG, rail gun, rockets, shotgun: 60% energy a shot,
125% refire time). The heat sink is gone with heat; a build naming it is rejected as an unknown
mod. A mod that does not fit its weapon rejects the build. Start the builder from a named loadout
with `--loadout <name>` natively or `&loadout=<name>` in the browser (the join overlay's loadout
field): `standard`, `heavy` (with a battery: 160 electricity), `skirmisher` (rapid-cycler SMG,
efficiency-coiled shotgun), `marksman` (long-barrel SMG, overcharged rail gun: three hits a
front kill instead of four, on the root chassis) or `pyro` (long-barrel laser reaching 45 m,
flamethrower, blade and grapple on the small chassis: 182 kg, 87 of 150 points, the root
chassis' 100 electricity; it spawns holding the laser) or `mechanic` (the standard build with a
repair module on the chassis' back, **Field repair**) or `stoker` (a combustion hybrid on the
medium combustion chassis: an engine on its roof drives its legs on fuel, the flamethrower burns
the same tank, and a battery on its back stores the electricity its SMG, blade and grapple
use, **Powertrains**),
each of these seven a two-legged component tree with a sensor, a fuel tank and a generator
on top and its four weapons on the chassis' front, facing the aim (no arms since #91), so a front
shot at the upper half of the chassis meets a weapon first. Three more stand on other locomotion
(#169), each on the large chassis with a sensor, a fuel tank and a generator on its roof and one
gun on its front: `robo-dog` (the mechanics fixture's four legs, two of them under beams reaching
forward, and a shotgun: 297 kg, 92 points; its legs, like every leg, still ride the interim
movement drive), `rover` (four wheels and the SMG: the armed car every map's wheeled
playtests run, 254 kg, 77 points) and `mini-tank` (two tracks flat along its sides and the rail
gun: 277 kg, 87 points); the rover's wheels and the tank's tracks drive it on their own actuators
and turn it differentially. A fourth, `steer-car` (#170: 270 kg, 87 points), is the rover with
its rear wheels on two hinge servos turning about the vertical: W and S roll all four wheels,
A and D turn the servos. Its rear wheels steer because on this chassis they trail their
kingpins by 10 cm, as a caster's do; front wheels on the same servos lead theirs and fold
sideways in a turn (or, moved back, rub the rear wheels). Rolling, it turns about five times
as fast as the rover (in 2 s at full speed about 135° to the rover's 24°); backing up at full
speed its rear wheels lead their kingpins and it hardly turns, so it steers in reverse from low
speed. Its bots roll ahead to turn (steered wheels turn a chassis only while they roll). The
builder's "start from" list loads them too. The HUD shows the held
weapon's mod and the status line every equipped one.

**Pickup pads.** Pads at contested points of a map hold a module, a whole weapon or a box of
ammunition. Each map has a catalogue, [`crates/shooter-sim/content/pickups/<map>.json`](crates/shooter-sim/content/pickups/):
every pad's name, position and possible items, each with a `weight` (how often it comes) and
`return_seconds` (how long the pad stays empty after it was taken). An item is a module
(`pickup.…`), any part key from `catalog.json`, or `ammo` with its `rounds`; the build checks the
files. The host draws from the catalogue at a round's start and each time a pad is emptied, from
the match's seed, so everyone sees the same thing. A weapon is picked up like any loose part (**Live
rebuilding**) and makes way for the next item after 30 s if nobody takes it; ammunition goes to the nearest
robot in reach with room for it. Bots take modules and ammunition by walking over them, never
weapons. Weights and times are provisional.

**Modules.** Any robot that walks (or jumps
low) onto a pad takes its module, whatever its build; the module works on top of the build and
its mods and never changes the build. Two provisional modules: the *rail capacitor* (rail gun:
150% damage, 75% refire time and 150% energy a shot, stacking on a rail mod; 5 boosted shots)
and *thrusters* (every jump leaves at 6.75 m/s instead of 4.2: a 2.3 m jump onto
the platform; 6 boosted jumps, each costing 15 energy; without the energy a jump is a plain one
and keeps its use). The first item in a pad's catalogue is the module it is known for, and gives its pad its
colour. While something lies there the pad beams; after that its twelve lamps come on one by one until the next. On the greybox the capacitor lies on the platform's south-east corner, the perch
that sees the whole hall, and the thrusters in the open south-west quarter under its sightline;
on the greybox yard the capacitor lies on the walkway's middle and thrusters on each platform;
on the assembly works the capacitor lies on the gantry bridge's middle and thrusters on each crane
tower; on the proving cell the capacitor lies on the test stage's middle and thrusters on each
gallery.
A module lasts until its uses are spent, its holder dies or the round ends (owner decision on
#62). A robot that dies carrying one drops it where it fell, with the uses it had left (a robot
falling out of the arena takes it along); any living robot, whatever its build, takes the drop
by walking onto it, the dead holder's effect is gone, and an untaken drop is gone after 30 s or
at the round's end. A robot carries one module, and taking another replaces it. A pad is back
30 s after its module was taken, whatever happens to it; every pad is ready at the start of a
round. When several robots reach a ready pad or a drop in the same tick the nearest (feet to its
centre) takes it, then the lowest slot (pads first, then drops, oldest first). The host owns all
of it; snapshots carry the pads, the drops and each fighter's module (wire version 18), clients
predict taking a drop, the HUD's status line shows the carried module and its uses left, the
feed announces pickups, drops and who took a drop with how many uses, and the pads are drawn as
tinted plates with what they hold over them while it is there, a drop as the same module
floating where it lies. Values are provisional (Atlas Q2.i46.3); the boosts are paid from the
robot's shared energy pool (owner option B on #62).

Bots are deliberately beatable and fully deterministic (seeded): they walk between spawn points
and the map's waypoints (wall gaps, doorways, ramp ends, the decks, the platforms), taking only straight
walks no wall or ramp side blocks (pressed against a wall, with no such walk, the nearest point),
spot the nearest fighter in sight, react after 0.35 s, ease their view round at up to 270° a second and aim with a few
degrees of wandering error, strafing as they fire; the flamethrower inside 5 m, the SMG (even
slots) or the shotgun (odd slots) up close, rockets or the laser at mid range, the rail gun far off (the next best of the guns they have),
and inside 3 m they rush in and swing the blade. With no loaded guns left, a bot with a
blade closes on an opponent at its level. Otherwise it keeps navigating the map.

The movement is scripted on physics-engine on a tour of the greybox, the greybox yard's walkway
(up its ramp, along the deck, off its edge, and its jump pad onto it), the assembly works' routes
(up its ramp, along the mezzanine and the bridge and off its edge; into its low cover, over it
and into a barrier; its pad, its work platforms and the grapple on the crane mast onto the crane
tower), the proving cell's (up its gallery ramp, along the gallery and off its edge; up the stage
and down its other ramp; its pad and a grapple from the stage onto the gallery) and on scripted
moves (sprint with crouch held, no air jump, a thruster-module jump, jump pad, ramp sprints, a thin wall, a
step, a rocket jump, a grapple onto a ledge), each replaying exactly on physics-engine
(`tests/tour.rs`, `tests/moves.rs`, `tests/maps.rs`). The robots'
world holds the standing target dummies as boxes, so a robot walking or rolling into one stops
against it (`tests/match_robots.rs`). A match's twelve robots step in about 0.45 ms a session
tick natively (`--release -- --ignored twelve`). `cargo test -p shooter-sim --test mechanics` checks those fixtures, the
biped and quadruped presets, badly mounted legs, motor energy draw, and that a restored world
and a replay continue bit for bit.
`cargo test -p shooter-sim --test robot` checks the sockets and canonical orientations, valid
builds of every form (the loadouts, a mini-tank, a robo-dog, a humanoid, stationary and
grappling-only machines), every rejection (the retired core code, cycles, double parents, overlaps, the part
ceiling, mods), the budgets at their limits, tampered builds on the wire, modded fire and builds
through a replayed match; `tests/physics.rs` also runs the shooting and close ranges as the modded loadouts.
`cargo test -p shooter-sim --test grapple` checks the grapple module: no module, no grapple; the
hook leaves the module's muzzle (turned with the robot) on its own key while a gun fires; the
pull and the rope that only shortens; a pendulum swing under a ceiling without stretching; letting
go with the momentum kept; the module lost mid-pull; its energy and interval; bots casting it at loose weapons alone;
the replays' scripted people grapple.
`cargo test -p shooter-sim --release --test foraging` checks that bots provide for themselves: a
loose weapon pulled in with the grapple or walked to, a station found from every spawn of every
kit map when a store runs low, and that what a robot mounts in a match costs no points or speed.
`cargo test -p shooter-sim --test pickups` checks contested pads and drops, pad respawn, modules lasting a
life until spent or death, the drop at death with its uses left and its pickup by another build,
the drops' lifetime, round ends and map starts, the rail capacitor's lag-compensated hits and
frags, thrusters, robots of different builds, a client predicting a drop's pickup and the wire.
`cargo test -p shooter-sim --test deathmatch` checks bot matches (and that they replay exactly),
lag compensation of shots and swings, that the reticle's aim ends where the hosted beam does, blade kills, scoring and rounds, input backlog trimming, and a hosted grapple carried in snapshots and predicted; `cargo test -p shooter-client --test online` plays two
clients through a real game-server host on loopback, resumes a severed connection in its slot and
takes the builder's builds to the host before the match and between lives, and serves the three
kit-built arenas from one host at their capacity; the Edit Robot hold
(after a death, at a round's start, after a lost connection) and the build readied before playing
are checked in `deathmatch` too. `cargo test -p shooter-sim --test control_point` checks the control
point (#59): teams by slot, a point a second alone in the zone, contested, the round won at the
target or on points at the time limit (a draw on equal points) and the next from nothing, friendly
fire off, respawns, snapshots, bots contesting the zone on the assembly works and a bot match
replaying exactly; `shooter-server`'s replay tests record and verify one.

When a foundation lacks a feature, file an issue with its owner and use a temporary substitute for that piece only until the crate catches up.
