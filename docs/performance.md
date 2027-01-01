# Measuring a slow frame

Start with the player action on the release build. Repeat it with the same hardware,
renderer and quality. Keep the raw report, change one thing, then check the action and
the surrounding frames again. A fast average can hide a single stall.

## Run a browser journey

From the repository root, install the locked dependencies and build once. On the shared
GPU machine, use `heavy --gpu` for one short measurement at a time. The runner serves the
built directory on loopback. Local Chromium uses a fresh browser context per sample.
The runner closes the test page and server. Repetitions share the Chromium process and can warm driver caches.

```sh
bun install --frozen-lockfile
bunx playwright install chromium
scripts/build-web.sh --pages
node --test web/webgl.test.mjs scripts/performance/*.test.mjs

heavy --gpu node scripts/performance/run.mjs --out target/live menu match
heavy --gpu node scripts/performance/run.mjs --out target/phone --phone --graphics potato --renderer webgl2 match
heavy --gpu node scripts/performance/run.mjs --out target/bridge --details --verify-textures input
heavy --gpu node scripts/performance/run.mjs --out target/gpu --gpu-timing destruction
```

| Journey | Work measured |
| --- | --- |
| `startup` | Load both kits, observe at least three rendered frames and check the first WebGPU queue completion |
| `menu` | Load, idle, open Settings, change quality both ways, enter the Workshop and edit a build |
| `previews` | Open Practice and Private Match, idle on each set of map cards, then change the selection and go back |
| `match` | Two 12-slot Drydock practice matches, capture input, fire, fight, leave and rejoin |
| `switch-match` | Start on Potato for Standard or Balanced, or on Standard for Potato, switch to `--graphics`, enter Drydock, fire and fight in the same tab |
| `input` | Two locked mouse packets representing 2,048 samples, consumed once as a net movement through WASM |
| `hosted` | Join a loopback WebTransport host through Settings, shoot and leave. Supply `SHOOTER_MENU_CONNECT` and `SHOOTER_MENU_CERTHASH` as in [menu-web-host.sh](../scripts/menu-web-host.sh). `--delay 35` adds 35 ms each way over UDP |
| `soak` | One live 15-minute match. Use a dedicated machine for the full run. `--seconds 12` exercises collection and draining in a short run |
| `idle`, `cover`, `swing` | One tick per frame on Assembly Works, standing still, firing into cover or grappling |
| `burst` | First 90 ticks of Drydock. Requires a shot after the 60 startup frames. WebGL 2 Potato must link programs at startup and none during the firefight at tick 79 |
| `battle`, `destruction` | Scripted practice on Drydock or Assembly Works. Destruction requires broken cover at the end |

Linux hardware runs use full headless Chromium when any requested journey
locks the mouse. Other local runs, including touch and SwiftShader, default
to the headless shell. Override with `--browser chromium` or
`--browser headless-shell`. Install both with `playwright install chromium`.
The shell can feed thousands of recenter samples to a stationary mouse.
Check `lockedMotion` alongside `pointerPackets` because a single packet can
contain all those samples. Unexpected locked camera motion disqualifies a
desktop match report from comparisons. Only the `input` journey deliberately
moves the locked mouse during `pointer-burst`.

On Linux the full browser uses software compositing for hardware WebGPU
to avoid losing the first adapter during headless display setup. Check the recorded
adapter for the GPU that actually drew the game. Comparisons require matching
browser binaries and compositing settings even when version numbers agree.

Hardware WebGL composites on the GPU. Until 23 December 2026 it also ran with
software compositing, where the page waits for each frame to be read back
(`GLES2::ReadPixels` in a browser trace, about 27 ms a frame on Standard with
`--cpu 4`). That time falls outside `workMs` but inside the frame interval, so
collect a new baseline before comparing WebGL frame rates with older reports.
Android uses the connected phone's Chrome.

Use `switch-match` to check whether a faster switch moved work to match entry or
the first shot. Compare pipeline creation and frame intervals in the switch, `join`,
`first-fire` and `combat` phases. The menu uses the starting preset's budget until
the switch begins. The switch and subsequent play use the destination budget.
Compare the longest frame with `inputToPresetMs`, the interval from the press to
submission of the first frame with the requested quality applied. `inputToSubmitMs`
can include a frame drawn with the previous setting during preparation.

For Practice, `inputToMatchMs` runs from Start to the first submitted frame
with a match snapshot, including tick zero. The first simulation step can still
stall later. Check the subsequent frame intervals in `join`. For both Practice
and hosted play, `inputToShotMs` runs from Fire to the first submitted frame
with a local shot. The earlier tap on Aim is separate. Neither timer includes
display scanout. The report retains individual samples and compares the slowest
response per run across repetitions. For a new interaction, arm
`shooterTrace.expectInput(metric, applied)` immediately before the press, use a
predicate on the drawn frame or published menu state, and register the metric
in the summary, validation and comparison in `metrics.mjs`.

To check audio preparation, run `switch-match` and `battle` with `--boundary`
and look for `copyToChannel` in each frame's bindings. Web Audio generates
each tone synchronously. A menu frame prepares at most one clip, so after
a long enough stay in the menu the first match frame has none to copy.
A quick Start finishes the remaining setup before the first sound. A direct
match such as `battle` still loads all clips together. Compare frame times
in separate runs without probes, including the menu and the first frame
that advances the simulation.

The recorded clips come after the tones (`kits/sounds.kit.tar`, 1.5 MB, asked for once the page
draws). The browser decodes them off the main thread, one request a frame, in the menu and in a
match alike.

On WebGPU, `switch-match` fails if the first firing sequence creates a synchronous
pipeline. Register new particle emitters before the menu warm-up so the renderer
can select their variants.

On WebGL 2 the same journey requires zero program links during `join` and
`first-fire` on both the page and the render worker. Check `glPrograms` on
each frame. Within `join`, frames with a null `tick` include opening Practice
and selecting Drydock. The wider camera can reveal skinned parts and glowing
instances that the initial menu camera culled.

After the first frame, `prepareMatch` in `web/webgl.js` prepares those colour
shaders along with the variants for flashes, beams and textured scorch marks.
To cover a new variant, add a representative mesh and material to `matchScene`.
Match skinning, instance tint and texture slots. Preparation never draws
these meshes or uploads their textures. Check `presetMs` in the WebGL stage
trace during startup and menu idle to see what the preparation costs.

The client uses `add_shadowless_mesh` for flashes, beams and scorch marks on
all renderers. They still receive lighting. Even an opaque tracer or scorch
texel no longer casts a shadow. Ordinary meshes keep their shadows.

Rifle and pellet tracers share an instanced draw per fully opaque core
material. Each translucent halo still sorts separately. The cores now write
depth, so overlapping streaks can look different. Only use this path for
solid layers. Compare the Drydock shotgun burst at ticks 241–243 in
`battle`, including `glDraws`, `glBufferBytes` and triangles. One visible
core can keep the entire group in view on WebGL.

Scorch marks share one blended mesh. The client updates its positions and
normals once per changed frame and keeps the texture, indices and UVs.
Unused quads collapse to a point. Where marks overlap, newer hits draw last.
The whole mesh sorts as one object against other transparent effects, so a
beam crossing a mark can blend differently. Use this approach for small
marks on opaque surfaces that share a material. Keep free-standing effects
that need independent depth sorting separate.

Check both `glDraws` and `mirrorBytes` in the scripted WebGL battle after
changing the mesh or engine pin. Updating one mesh used to resend instance
rows for the entire arena. The mirror now revisits only affected batches.

Use `--graphics balanced` to test the full-resolution shadow budget. Balanced
uses render-engine's Low shadow settings on the same scene as Standard. It
keeps the sun's range, uses two cascades, refreshes the far one every other
frame when possible, filters with hardware PCF and skips small shadow casters.
Native and WebGPU replace the four 2048² layers with two 1024² layers. WebGL
keeps the lighting system's original 2048² map size through switches. A fresh
WebGL session allocates zero full-size sun maps on Potato, two on Balanced
and four on Standard. Each map has 48 MiB of nominal colour and depth storage.
Preparing a higher setting can allocate more maps. Lowering it keeps those
maps for reuse until the lighting is disposed. The scene targets, HUD and
simulation stay the same. Check the first shot and
the moving camera for missing shadows or flicker as well as measuring FPS.

On WebGL 2 Standard the two nearest sun maps update every frame. The two
farther maps take turns, starting beyond roughly 20 m on the current maps.
The engine keeps the previous projection with each reused map. It refreshes
early if the camera moves beyond the cached area. This adds a small margin
to each distant projection and distant moving shadows can lag by one frame.
Native and WebGPU Standard still refresh all four maps every frame.

On the first WebGL switch from Potato to a sky, the game keeps drawing
Potato while the engine filters the sky lighting and prepares shadow casters
one cascade at a time. Drawing casters to a one-pixel target prepares buffers
and bindings for objects outside the main view. The first Standard draw reuses
the environment and draws fresh shadow maps. Check its `glBufferBytes`, the
longest frame and the time to apply the setting. The extra draws can delay
the switch and a single cascade can exceed the 6 ms budget. The graphics
menu test counts completed filters and the four offscreen Standard views.

Lighting preparation uses the material combinations registered through
`World::add_material` and `World::set_material`. The current kits use double-sided
surfaces and single-sided transparent effects. Both startup and preset changes
prepare them separately. If a material needs both features, the world keeps the
combined variant enabled for its lifetime. When introducing such a material,
update the graphics journey's expectations for the kit that uses it.

On a full-resolution WebGPU menu start, the first frame goes to the GPU
before the browser prepares Potato's single-sample lighting and particle
shaders. This gives the selected preset priority while still preparing for
the first switch. A saved Potato menu prepares the atmosphere early because
Standard and Balanced can both use it. A direct Potato match skips atmosphere
compilation in the builder and during play. Leaving the match prepares the sky
on the first menu draw. The graphics test opens a direct match on the Proving
Cell, checks that no sky pipeline is built, then leaves and switches to Standard
using the pipeline the menu prepared.

After submitting the first Settings frame, WebGPU requests the other sample
count's lighting and particle variants in the background. Standard and Balanced
share four samples. Potato uses one. The preview also warms the live camera's
tone mapper at both scales. Opening Settings therefore spends some compilation
work even if the player only changes controls. Bloom, ambient occlusion and
changes to the live targets still wait for a preset selection. Loading a new
kit refreshes the requests to cover its materials.

The graphics check observes a blended or double-sided lighting request for
the other sample count before the click. It also checks that neither direction
creates a synchronous tone mapper. Measure both `open-settings` and the switch
in `switch-match`, which clicks through immediately. A player who spends time
choosing a preset gives the browser longer to finish those requests.

On WebGPU, startup and kit loads request render pipelines in the background.
A draw uses the completed pipeline or builds it immediately if still pending.
The warm-up log measures time spent requesting pipelines. To check for delays
after submission, run `match --graphics potato --gpu-timing --details` and
compare the first `queueCompletionMs` with the longest intervals in startup,
join and first fire. A fast first submission can still leave the GPU queue
busy when a player enters a match. The graphics test holds the lighting
promises on a saved Potato load and checks that lit geometry draws while the
unused sun shadow variants compile asynchronously.

For a cancellation check, run `heavy --gpu node scripts/menu-web.mjs target/graphics` with
`SHOOTER_MENU_ONLY=graphics`. The touch run delays real pipeline and queue promises.
It checks that the current view keeps drawing and that bloom waits until the queue
is released. Use the unmodified `switch-match` journey to measure frame intervals.
For native coverage, build with `cargo test -p shooter-client --lib --locked --no-run`.
Run the printed test binary under `heavy --gpu` with
`--ignored graphics_preparation_survives_cancellation_and_new_kits` to exercise a
second request after the world changes.

Live play uses the normal accumulator. After a hitch, check the following frame for
catch-up ticks and the eight-tick cap. Scripted runs advance exactly one 60 Hz tick per
frame and separate the first 60 frames. Use these to reproduce a particular tick.
A scripted run cannot measure how input and catch-up interact during a live stall.

`--phone` uses landscape touch emulation with a 2× pixel ratio. `--cpu 4` requests
Chromium CPU throttling. Both leave the host GPU in place. `--swiftshader` selects
software rendering and shortens live runs for functional checks.

The live runner and scripted profiler record the adapter that created the game's
device. On Linux, Chromium needs Vulkan with SwiftShader for both WebGPU and
ANGLE. Install `libvulkan1` and `mesa-vulkan-drivers` on Ubuntu so ANGLE can
find the Vulkan surface extensions. Using the software adapter alone can lose the device on the first frame
while JavaScript keeps submitting work. The software WebGPU checks require a
SwiftShader device and a completed queue submission from a rendered frame.
They fail on device loss. The live runner saves the partial trace.

For scripted journeys on either renderer, `waitForProfile` waits up to 30
seconds for the next WASM frame or the game's final result, with a ten-minute
overall limit. This keeps slow battles in the sample. SwiftShader gets four
minutes per stall and 90 minutes overall, including the nightly 120-frame
run. A timeout reports the last observed frame count. A frame callback
records submission, so GPU completion is checked separately when requested.

For live SwiftShader WebGPU checks, `waitForSoftwareFrames` counts only new
draws after the requested action, once both kits are loaded. Each draw must
advance within two minutes. A graphics change can require many such draws
as the browser compiles pipelines. The check still requires the selected
preset to finish within 20 minutes. To rerun the interactive browser checks
without repeating a completed 120-frame profile, dispatch the Profile workflow
with the `live` lane. The nightly run includes both. Live SwiftShader checks
start on Potato. The menu switches to Standard and back before the Workshop,
so it can draw the cheaper preset while the software adapter compiles Standard.
The locked input test and both practice matches use Potato.

Menu screenshots use a fresh draw in place of
waiting for 30 animation callbacks. During each software screenshot the menu
driver holds animation callbacks until the compositor finishes. It releases
them on the next browser frame even if capture fails. This keeps the software
queue from filling up during readback. The hold is absent from timed journeys
and hardware runs. The functional SwiftShader menu and hosted checks use the
saved Potato preset. The explicit graphics journey still starts at the default
and checks all three presets, and the 120-frame browser profile still uses Standard.

Keep launch flags in `scripts/performance/browser.mjs` and the Linux profiler's
`profiles/web-client.yaml` in sync. Headless SwiftShader WebGPU keeps compositing enabled without a native Vulkan surface.
Queue completion verifies work on the device. It cannot confirm what appeared
on screen. Use hardware for visual evidence and frame timing comparisons.

### Test Android Chrome over USB

Connect one phone with USB debugging authorized. Unlock it and leave Chrome in the
foreground in the orientation under test. Select a device with `ANDROID_SERIAL` if
several are connected. Use a short run first.

```sh
heavy --gpu node scripts/performance/run.mjs --android --graphics potato --renderer webgl2 --out target/pixel match
heavy --gpu node scripts/performance/run.mjs --android --graphics potato --renderer webgl2 --seconds 12 --out target/pixel soak
```

The runner uses ADB to forward Chrome DevTools and reverse the loopback server on
temporary ports. It opens a tab in the phone's existing Chrome profile, requests a
screen wake lock for the test and closes the tab and both routes on exit. It leaves
the phone's lock settings unchanged. The report records the model, OS, CPU, browser,
GPU and viewport. `--android` supports offline touch and scripted journeys. Keep
the tab visible and use the same screen orientation for comparisons.

For sustained tests use a dedicated machine and omit `--seconds` for 15 minutes.
`summary.endurance.windows` groups observed combat frames by minute, including the
last partial minute. Check FPS alongside ticks per second, capped frames, p99 and
worst interval, ending WASM capacity and median JS heap. A frame crossing a minute
boundary belongs to the minute when it started. The runner checks elapsed time on
the game page and fails if frames stop advancing. Check device temperature separately.

## WebGL render worker

Use `?renderer=webgl2&renderWorker=1` on Pages. The default still draws on the
page. WebGPU, input, the fixed-step simulation and the WASM world stay where
they are. A module worker owns the WebGL context, mirror, particles and HUD
on two OffscreenCanvas layers over the input canvas. The build resolves the
engine's Three.js imports to the same pinned files in both contexts because
a worker has no page import map.

Run both paths on the same build. Use separate output directories and compare
the same phases. The workload records the worker option, so the baseline
checker keeps these runs separate.

```sh
heavy --gpu node scripts/render-worker.mjs target/worker-images
heavy --gpu node scripts/performance/run.mjs --renderer webgl2 --phone --repeats 3 --out target/page switch-match
heavy --gpu node scripts/performance/run.mjs --renderer webgl2 --phone --render-worker --repeats 3 --out target/thread switch-match
```

The image check compares scripted Drydock and Assembly Works frames on the
page, in the worker and after blocking worker creation. The performance runner
rejects startup fallback. Use `--details` for WASM import counts. With
`--boundary` the page measures the WASM bindings through dispatch and the
worker reports the [WebGL stages](#attribute-webgl-work) on submission. The
worker counts draws across Three.js passes and program links. GL buffer and
texture counters and `--gpu-timing` are available only with page rendering.

- `workMs` and `renderMs` cover main-thread work through draw dispatch.
  `workerUploadMs` covers earlier texture messages, which can overlap that work.
  `workerMs` covers the final draw message.
- `workerMaxTransferBytes` counts the largest single message of a frame.
  Compare it with the frame total to check that each kit texture travels
  separately. Neither counter measures peak process memory.
- `workerTransferBytes` counts transferred typed arrays, excluding strings and
  structured clone metadata. `dispatchToSubmitMs` includes delivery, time queued
  and drawing. `workerDeliveryMs` subtracts the worker's own elapsed time to
  estimate the combined message transfer, scheduling and queue delay. The
  input timers end at worker submission, even if the page has changed phases.
- `workerReplyMs` measures the time from submission until the page handles
  the reply and releases a queue slot. It includes worker bookkeeping, message
  delivery and any delay scheduling the page. A late reply can stall the next
  dispatch even when worker draws are fast. Compare it with `workerDeliveryMs`
  and `workMs` before attributing a frame gap to rendering. GPU completion
  and presentation are independent of this reply.
- `averageFps` measures game frame starts. `workerFps` measures the time between
  completed worker draws. Neither measures display scanout. Check both rates,
  join and first-fire latency. CPU throttling in Chromium can affect the page
  and worker differently. Use unthrottled runs for the comparison.

When adding a renderer operation, enqueue it before the frame that consumes it.
The queue copies just the borrowed WASM views and transfers their owned buffers.
Each kit texture flushes the preceding edits so the worker can apply them while
WASM prepares the next texture. Only a draw gets a frame acknowledgement.
The queue preserves call order and never drops a mirror delta. With two outstanding
frames, the game waits before consuming input and uses normal tick catch-up on
the next frame. Scripted captures drain the final draw. If the worker fails
during startup the original canvas is still available. A failure during play
requires restarting because only the worker has the accumulated scene.

## Read the report

Each JSON report includes the checkout revision and dirty flag, a digest of the actual
distribution, hardware and browser details, the workload, and individual runs. The
checkout identifies the runner. Rebuild before measuring a changed client. Use separate
output directories for different diagnostic flags to preserve the same scenario filename.

1. Find the affected phase under `runs[].summary.phases`. Check average FPS, interval
   p50/p95/p99/max, over-budget frames, stalls over 100 ms and catch-up. FPS uses counted
   start-to-start intervals divided by elapsed time. The last open frame has no interval.
2. Open `frames[worstFrame]` for that phase or follow the five overall `summary.worst`
   windows. Look one frame on either side. An interval includes browser scheduling,
   rendering and time outside the game loop. Compare it to `workMs` and the browser's
   `longTasks`. `firstFrameMs` and `assetsReadyMs` measure CPU submission from navigation
   in the browser or from trace creation on native. Neither measures display scanout.
3. `tickMs` includes the local decisions and physics step sections. Those sections
   measure input and bot decisions and the two physics world steps in practice. Hosted
   server CPU time is unavailable. Render CPU time includes preparation, submission and
   the WebGL JS call. These nested timings overlap. Avoid summing them.

   Snapshot interpolation is part of client tick work. Compare `tickMs` per
   simulated tick in `battle` and inspect catch-up frames in `switch-match`.
   Each live slot reuses its prepared body frames and part mapping from the
   previous snapshot while its build and lost parts match. Motion still comes
   from every snapshot. If another input starts affecting the mechanical layout,
   include it in the reuse check in `SnapshotPose::new` and compare against
   `Frames::of_state` in the interpolation tests.
4. Check draws, passes, instance writes, new pipelines and allocations of GPU resources.
   `mirrorBytes` counts bytes sent from Wasm to WebGL including staged kit
   uploads, serialized scene data, UI and world changes. `importedTextures` and
   `importedTextureBytes` count the worker's RGBA mip chains that bypass Wasm.
   WebGL takes ownership of them directly or transfers them to the render
   worker, where they also count toward `workerTransferBytes`. Only the arena
   colour and roughness maps need weathering in Rust. Call `TextureUpload::pixels`
   before editing another map and update the allowance in `metrics.mjs`.
   WebGPU reads the levels into Wasm at upload. When texture workers are
   unavailable, both renderers use local decoding.
   `mirrorBatches` counts calls to the world mirror.
   `meshBatches` counts the extra mesh uploads before the draw. The client flushes
   castings and kit entries separately so the mirror can reuse staging space.
   `mirrorBatchBytes` is the largest binary payload from Wasm in a frame. The runner checks
   that each worker-decoded texture gets its own upload before draw. Sending them
   together permanently grew WASM capacity on the first frame. WASM memory is
   linear memory capacity and the JS heap is a browser sample. Neither is a count of
   live Rust allocations. Compare their trends over repeated cycles.

   On WebGL, the HUD sends the changed span of its packed floats plus two
   counts for the unchanged prefix and suffix. Both counts are in floats,
   so an edit can start within a glyph or rectangle. A shorter list can
   remove commands with an empty span. The page and render worker retain
   their own copy for resize, context restoration and preview texture changes.
   The painter checks the visible image handles against the mirror and each
   texture's version. In-place writes must set Three.js `needsUpdate` so a
   retained image refreshes. Run `--renderer webgl2 --boundary previews` with
   and without `--render-worker`. Compare `webgl.hudMs` for opening, idling
   and selecting separately. The first open creates the preview canvases.
   Keep the encoder in `gpu/webgl.rs` and the painter in `web/webgl.js` in sync.
   Compare `mirrorBytes` and, with `--render-worker`, `workerTransferBytes`
   in `switch-match` during menu idle and combat. Also check a scripted
   `burst`, where edits near both ends can still send most of the list.

   On WebGPU, run `--details idle burst` or `--boundary idle battle`.
   `particleDraws` counts indirect commands using render-engine's
   `particle counters` buffer, including commands that find no live particles.
   This measures submissions, not visible effects. After the 60 startup frames,
   the idle scene must have none and the firefight must have some. If the
   buffer label or submission method changes, update the observer and rerun
   both scenes. Compare `writeBufferBytes` and `wasmImports` over the same ticks.

   The instrument panel on the local robot is a texture in the world. A gun
   reading changes a 64 × 48 region (12,288 bytes), including enough background
   to erase the old digits. The first draw and changes to health, labels or
   layout repaint the 320 × 96 panel. Keep new readings inside their region
   and check them against a complete repaint in `overlay::rear`. Compare
   `mirrorBytes` in the same WebGL `--details burst battle` runs. The savings
   measure traffic from Wasm into JavaScript. Three.js can still upload the
   entire texture to the GPU.

   For hit flashes, compare `mirrorBytes` over the same scripted battle ticks
   after the first 60 frames. Check shot and draw counts alongside the bytes.
   On WebGPU, compare `bufferTransfers.material.writes`, `setPipeline` and
   `setVertexBuffer` calls too. Changing the order of material
   creation can split batches even when the draw count stays the same.

   Each fighter owns only the finishes its build can use. Include damaged
   variants in `Robots::spawn` when they can appear without a rebuild. A weapon
   drawn entirely by the cycle library or a shared indicator palette needs no
   private finish. Salvage keeps a separate cache populated by the items on the
   floor. Exercise new paths in the mirrored world tests in `robots/draw.rs`.
5. `inputToSubmitMs` starts with a key, button or touch press and ends at the next
   observed frame submission. It is a responsiveness proxy. For firing, the runner
   also waits for a local shot. Worker records include input and decoded byte counts.
   The worker shares the compiled WASM module and owns its memory. It processes
   kit requests in order and transfers the decoded buffers. GPU setup allows up
   to 200 ms for already dispatched decoding before the first upload. Remote
   downloads continue independently. Worker failures use the original validated files.
6. On the first texture queue drain, the menu and direct practice reuse that worker
   for one tick with a bot on the greybox map and one aim calculation from the
   bot to the player. The bot scans for targets on a later tick, so the first tick
   alone misses the camera query. Browsers that share compiled code between WASM
   instances can prepare the first physics, bot and aiming calls this way. No state
   passes to the real match. The worker terminates when idle. The game never waits
   for that tick or repeats it on the main thread. Direct connections and invitations
   skip it. Compare the first frame with nonzero ticks in `join` with the second
   match. Check `ticks` as well as `physicsStepMs`, `decisionsMs` and `tickMs`.
   Under `runs[].practice`, `workMs` measures the worker call, `startMs` and
   `endMs` include message delivery, and `beforeBytes` and `afterBytes` measure
   the worker's WASM memory capacity. An early trace can end before the reply.

To locate main-thread simulation work, build with `scripts/build-web.sh` to keep
Rust function names and run `heavy --gpu node scripts/performance/run.mjs --phone
--graphics potato --renderer webgl2 --render-worker --cpu-profile battle destruction`.
Open each `.cpuprofile` in Chromium DevTools. For example, camera rays under
`Bot::think` contribute to `decisionsMs`, even though the physics engine casts
them. The aim solver checks the space around the camera once per target and falls
back to individual rays near cover. Compare both maps because cover density
affects how often this works. Rebuild with `--pages` and repeat without
`--cpu-profile` for timing. Compare total `decisionsMs` divided by total `ticks`
in the scripted phase, alongside `tickMs` and frame intervals.

Check the callers of `QueryTree::visit_segment` before changing collision
queries. For example, `Reticle::aimed` shares the five camera clearance rays
and the centre ray across the frame's guns through `aim::aim_for_muzzles`.
Each working gun still checks its own barrel and firing line. The held gun
reuses that result for its mark. With two guns and one held, expect ten ray
requests. Recheck both the held marker and the individual marks with
`assembly-works:106:rail::twin-rail` and `proving-cell:89:pod::rocket-pod`
in `scripts/capture-web.mjs`. Shots with different spread, views of the
other fighters or eye positions need separate targets.

For diagnosis add `--details` to count imported WASM calls on the main thread,
`--gpu-timing` for WebGPU or WebGL 2, or `--cpu-profile` for a Chromium
CPU profile. These options add overhead. WebGPU times sum render-engine's pass timestamp
pairs. WebGPU `startup` requests one completion callback by default. Adding
`--gpu-timing` samples the queue throughout any WebGPU journey. The runner
stops recording frames before waiting for a late first callback. It reports
`firstQueueCompletionMs` from navigation to that callback, including on devices
without timestamp queries. Compare it with `firstFrameMs` to see how far CPU
submission leads queue completion.

Each sampled frame records the callback time as `queueCompletedAtMs` and
the delay from the end of submission as `queueCompletionMs`.
It includes earlier queued work and callback scheduling. A long delay alongside
short pass times can point to a backlog or a busy main thread. It cannot tell when
the display presented a frame. On WebGL 2, `gpuMs` measures elapsed GPU time around
`Lighting.render` with `EXT_disjoint_timer_query_webgl2`. It includes gaps between GPU
commands during that call. Mirror preparation and HUD drawing are outside it.
Compare it with CPU frame time and `glPrograms` on the same tick. The runner
drops outstanding queries when the GPU clock becomes disjoint. Each probe allows
four outstanding samples and skips frames while full. Unsupported or late
measurements are absent.
`--verify-textures` retains staging data to compare every transferred mip to the
local decoder after sampling. It also checks the worker's practice reply after
sampling. `--no-workers` forces the recovery path. Keep these
correctness runs separate from timing baselines.

### Rank allocation and CPU costs in the same phase

Start with a player-visible delay. Record the slow phase without extra probes.
For a settings hitch, keep the same initial preset, destination and adapter.
For combat, keep the same scripted ticks and shots. Check the CPU sections,
GPU queue and worker backlog first. If the time is in GPU execution, reducing
temporary JavaScript objects may have little effect.

Use `--allocations PHASE` to sample the page's V8 heap during one occurrence
of a phase printed by the runner. For example, after a Pages build run

```sh
heavy --gpu node scripts/performance/run.mjs --renderer webgl2 --phone --graphics potato --allocations scripted --repeats 3 --out target/heap-combat battle
heavy --gpu node scripts/performance/run.mjs --renderer webgl2 --phone --graphics potato --cpu-phase scripted --repeats 3 --out target/cpu-combat battle
heavy --gpu node scripts/performance/run.mjs --renderer webgl2 --phone --graphics potato --allocations switch-Potato --out target/heap-switch switch-match
heavy --gpu node scripts/performance/run.mjs --renderer webgpu --phone --graphics potato --allocations startup --out target/heap-load startup
```

The runner holds scripted drawing after frame 60 while it switches sampling
on or off. Live phase boundaries include some automation and scheduling work.
Choose a phase that occurs once, such as `combat` in `switch-match`. Give each
configuration its own output directory.

Read `runs[].summary.allocations` for estimated bytes, bytes per recorded frame
and each function's share. The table charges V8's estimated self size once,
combines the same function across call stacks and shows its largest caller.
A location identifies the function, which can contain several allocations.
Open the corresponding `.heapprofile` in DevTools for the full stacks.
Sampling every 16 KiB on average includes short-lived objects collected
during the phase. Small sites can disappear between runs. When the frame
callback is sampled, the runner uses its script ID to label
observer functions under `shooter-harness/observe.js`. Worker heaps, GPU storage,
external backing stores and individual Rust allocations inside Wasm are
outside this measurement.

For the same phase in a separate run, `--cpu-phase PHASE` saves a
`.cpuprofile` and ranks functions under `runs[].summary.cpu`. A self sample
belongs to the executing function. Stack samples also include its callees.
They overlap, so never add them across functions. Idle samples are excluded.
Keep browser entries like `(program)` visible as unattributed work. Build
without `--pages` to investigate named Rust functions in a separate run.

Look for a site that stays large across repeats. Check its CPU samples and
garbage collection during the slow frames. Use `--boundary` to check for
repeated copies at the same time. A large allocation share alone cannot
establish a frame-time bottleneck. Change
one cause, verify identical gameplay and expected image quality, then
replay without the probes. Compare p99 frame intervals and the original
delay as well as the bytes. Sampled runs are excluded from timing verdicts.

### Attribute WebGL work

Add `--boundary` to any `--renderer webgl2` journey. Start with `battle`
for repeatable ticks or `switch-match` for preset changes. Compare the phase
means in the console, then inspect `runs[].frames[worstFrame].webgl` alongside
`glPrograms`, `glDraws` and `glBufferBytes`. The same fields have distributions
under `summary.phases[phase].webgl`.

To inspect first fire on the worker, find the slowest submitted draw in that
phase. The page can start the next frame before this draw finishes, so the
longest frame interval and longest worker call can occur at different indices.

```sh
heavy --gpu node scripts/performance/run.mjs --phone --graphics potato \
  --renderer webgl2 --render-worker --boundary --out target/thread switch-match
jq '.runs[] | [.frames[] | select(.phase == "first-fire")] | max_by(.workerMs)
  | {index, tick, workMs, workerMs, workerDeliveryMs, glPrograms, webgl}' \
  target/thread/switch-match-webgl2-potato-phone.json
```

- `mirrorMs` sums WorldMirror application time, including command parsing
  and separate texture and mesh batches before the draw. Check `commands`, instance
  `rows`, scene `batches` created and `drops` removed. `uploadBytes` counts
  geometry and texture data copied into three.js arrays. In worker mode
  the separate uploads contribute to both `workerUploadMs` and `mirrorMs`.
  Only the final message contributes to `workerMs`.
- `mainPasses` counts the renderer's main scene passes, excluding shadows
  and post-processing. Compare it with `lightingMs` and `glDraws`. A split
  into opaque and blended passes can cost CPU time even at the same draw
  count. On Potato, compare `idle` with `battle`. WebGL warms all particle
  shaders on the first frame, then hides empty emitters while continuing
  their simulation. Live depth-fading particles still need the split, as
  does the sky on Standard.
- `sunPasses` counts the sun cascades the renderer revisited this frame.
  `sunObjects` sums the objects in their render lists. An object in two
  views counts twice and a batch can contain many instances. Compare both
  with `glDraws` and triangles. Run `burst` with `--boundary` on the page
  and with `--render-worker`. Expect four passes at Standard startup,
  usually three in motion, one or two on Balanced and zero on Potato.
- The other stages cover canvas resize, scene parsing and
  setup, particle steps, the lighting render call, synchronous preset
  preparation and HUD painting. Asynchronous shader completion can land in
  a later frame. These elapsed times include driver waits and probe overhead.
  On the page they overlap the import and JSON timings below. On the worker
  they can overlap work on a later page frame. Avoid adding them to binding
  times or interpreting them as GPU duration.

### Investigate the WASM and JavaScript boundary

Use the same Pages build for both sides of each experiment. First reproduce the
stall without probes. Add `--details` to count imports, then `--boundary` to
break down both directions by binding. Keep separate output directories.
The following example covers steady work on the same ticks and a real graphics
change through the first shot. Repeat with `webgpu` and with the other presets.

```sh
renderer=webgl2
for probe in details boundary; do
  for journey in idle switch-match; do
    heavy --gpu node scripts/performance/run.mjs --phone --renderer "$renderer" \
      --graphics potato --"$probe" --out "target/$probe" "$journey"
  done
done
```

1. Compare the same scripted ticks for shots, draws, submissions and bytes.
   Live runs can process different numbers of ticks. Check `summary.phases`
   for startup, switch, join, first fire and combat separately. Use the
   `worstFrame` index to inspect `frames[index].bindings` and adjacent frames.
2. In each phase, `bindings` lists full import and export names in descending
   total synchronous `selfMs`. Compare `calls` and bytes as well. A frequent
   getter and a single WebGL draw call can have very different costs.
   Generated suffixes may change between builds. Keep overloads distinct.
3. `wasmImports` counts calls into JS and `wasmExports` counts calls back into
   WASM. `jsImportMs` and `wasmExportMs` assign elapsed time to the innermost
   binding. Nested callbacks pause the caller. A call crossing a frame boundary
   counts once on entry, with time split across the frames. A promise ends the
   synchronous call when returned. These timings include the callee's work,
   scheduling delays and instrumentation. They cannot isolate the cost of the
   language transition itself.
4. `decodedUtf8Bytes` and `utf8Ms` measure UTF-8 decoding from WASM memory.
   `u8SetIntoWasmBytes` and `u8SetIntoWasmMs` measure typed arrays copied
   into that memory with `Uint8Array.set`. The `u8SetFromWasm` fields measure
   the reverse direction. Both count destination bytes. Each frame's
   `mappedCopies` groups the subset involving WebGPU mapped ranges by buffer
   label and direction (`intoWasm`, `fromWasm`). Phase and run summaries total
   these bytes alongside the number of mapped ranges (`ranges`), their total size
   (`mappedBytes`) and how many received a full write (`fullWrites`). The probe records
   each mapping and write in the phase where it happens. `importJsonMs` measures
   `JSON.parse` inside JS imports, excluding the observer's frame parser.
   These operations can overlap the binding times. Bytes outside a binding
   appear only in the frame totals. Shared views, direct stores and other
   copy mechanisms can escape these probes. Keep renderer payloads
   (`mirrorBytes`, `writeBufferBytes`) and worker transfers separate.
5. The probe observes the main page's asynchronous WASM instantiation.
   Worker internals, GPU execution and time waiting for promises need their own
   measurements. Prefer short journeys because the per-frame binding tables
   increase memory use. Recheck a proposed fix without the probe before claiming
   a frame-time improvement. New journeys registered in `journeys.mjs` use the
   same observer and validation.

### Verify WebGPU staging uploads

After `scripts/build-web.sh --pages`, check the first uploads and the ones made
as robots move and fire. The nightly Profile workflow runs the startup check
with SwiftShader. The same option works for any WebGPU journey.

```sh
heavy --gpu node scripts/performance/run.mjs --phone --graphics potato --verify-staging startup battle
```

`--verify-staging` enables `--boundary` and checks render-engine's
`staged buffer writes` mappings across the entire run. At least one nonempty
mapping must appear. Each range must receive a full write from WASM, total
writes must match the mapped byte count and no bytes may be copied back into
WASM. GPU timestamp readbacks use other labels and remain valid. The check
relies on the label and `Uint8Array.set` path used by render-engine #622.
Use `--boundary` alone to inspect a failing build or a new upload path.

### Check kit validation at startup

Run `heavy --gpu node scripts/performance/kit-validation.mjs` after the Pages build.
The client uses Web Crypto for selected files of at least 32 KiB. Smaller files
and manifests use the local SHA-256 implementation. Each manifest is checked
against the hash the client was built with, each file against its manifest. The
browser check covers a missing API, rejected calls, a mismatched file digest, a
damaged arena manifest, and a truncated worker mip that makes WebGL decode just
that map locally. Add a new kit's name to the test's `kits` list when adding a
kit.

Use `--cpu 4 --phone --graphics potato startup` on each renderer for separate
timing runs. Compare navigation to `assetsReadyMs` and the duration of long tasks
up to that point. The integrity checks can run before frame collection starts.

### Find WebGPU uploads by destination

With `--boundary`, each frame and phase has a `bufferTransfers` table keyed by
the destination buffer label. Buffers with the same label share a row. Empty
labels appear under `(unlabelled)`. For example, inspect combat after startup
in the scripted battle with the Potato preset and phone viewport.

```sh
heavy --gpu node scripts/performance/run.mjs --phone --renderer webgpu \
  --graphics potato --boundary --out target/boundary battle
jq '.runs[].summary.phases.scripted.bufferTransfers' target/boundary/battle-webgpu-potato-phone.json
```

Compare `writes` and `writeBytes` for direct queue writes. The `fromWasm`
subset uses the current WASM memory as the source, including views after memory
growth. The runner checks the destination totals against each frame's
`writeBufferBytes`. For staged work, follow `mappedCopies` and then look at
`copies` and `copyBytes` for encoded GPU buffer copies. A single upload can feed
several copies. Adding those bytes to the upload would count data twice.
These counters exclude texture writes and do not read buffer contents.

### Identify WebGPU setup bursts

Use `--renderer webgpu --boundary` to collect `gpuCreations` by descriptor
label for each frame, phase and run. The counters record calls to create
buffers, textures and bind groups, including repeated uses of a label.
Unlabelled descriptors share `(unlabelled)`. The runner checks each category
against its frame total. These are creation requests, so they cannot measure
driver memory use, residency or GPU execution time.

For example, find frames that set up materials during a live join. Compare
with `tickMs` and `ticks` to separate simulation catch-up from setup.

```sh
heavy --gpu node scripts/performance/run.mjs --phone --renderer webgpu \
  --graphics potato --boundary --out target/boundary switch-match
jq '.runs[].frames[] | select(.phase == "join" and .gpuCreations.material) |
  {index, tick, ticks, tickMs, workMs, material: .gpuCreations.material}' \
  target/boundary/switch-match-webgpu-potato-phone.json
```

For a different subsystem, inspect the keys of `summary.all.gpuCreations`
and select its labels. Compare setup calls with `bufferTransfers` on later
frames to distinguish creating a buffer from writing to an existing one.

## Decide whether a change helped

| Starting target | Average FPS | p99 interval | Longest frame during a switch to this setting |
| --- | ---: | ---: | ---: |
| Standard or Balanced | 60 | 25 ms | 33 ms |
| Potato | 30 | 50 ms | 50 ms |

These targets are advisory. The average warning allows 1% jitter. The runner flags
intervals above 100 ms during gameplay and menu actions, including match entry and
first fire. Startup and preset changes have separate measurements.
Shared CI checks correctness,
including simulation snapshots with observation enabled, input handling, worker cleanup
and report calculations. The nightly [profile workflow](../.github/workflows/profile.yml)
saves native and browser traces, exercises real JS/WASM calls and verifies texture
transfers. Performance misses remain visible in artifacts without failing a shared runner.

### Comparing scripted work

Use the same runner, browser, machine and options for each build. Start with
a baseline Pages build, then repeat after building the candidate.

```sh
heavy --gpu node scripts/performance/run.mjs --renderer webgl2 --graphics potato --phone --details --out target/before burst battle
heavy --gpu node scripts/performance/run.mjs --renderer webgl2 --graphics potato --phone --details --out target/after --baseline target/before burst battle
```

For scripted journeys, `--baseline` prints a table and saves it in
`comparison.work`. It reports per-frame means and peaks after startup.
Multiple runs use the median of each run's mean and the median of its peak.
Check the frame and shot counts above the table. The runner requires the
same environment, workload, tick and shot count on each frame and loaded
kits throughout the measured phase. A mismatch rules out both comparisons.

WebGL reports draws, bytes from Wasm into the mirror and buffer uploads.
With `--render-worker`, the runner reports bytes transferred to the worker
instead of buffer uploads. WebGPU reports draws and buffer writes.
Add `--details` to both runs for triangles. Keep timing runs separate from
the extra probes. A shared host can show work counts from a single pair
while the timing status remains `incomparable`.

### Comparing timings

On a dedicated host set `SHOOTER_PERF_MACHINE` to a stable identifier. Build and collect
the baseline, then rebuild the candidate and run the second command on that same host.

```sh
heavy --gpu node scripts/performance/run.mjs --repeats 3 --out target/before menu
heavy --gpu node scripts/performance/run.mjs --repeats 3 --out target/after --baseline target/before menu
```

The comparison requires at least three repeats on each side and matching environments,
workloads and phases. It compares median per-run p99 intervals, using maxima for startup
and switches. For startup it also compares navigation to the first submitted
frame (`firstFrameMs`) and to the first submission with both kits ready
(`assetsReadyMs`). WebGPU `startup` and WebGPU runs with `--gpu-timing` also
compare `firstQueueCompletionMs`. A prompt submission can still leave the first
frame waiting behind shader compilation. Missing or out-of-order milestones make the comparison
`incomparable`. Switches also compare the median time to apply the preset. An
increase must exceed both 2 ms and 10% to flag a regression. Inspect the raw frames
around each stall. A missing or incompatible baseline is `incomparable`.
Repeat a suspected regression before attributing it to a change.

## Native and foundation follow-up

```sh
cargo build --release --locked -p shooter-client --bin shooter-client
heavy --gpu env SHOOTER_TRACE=1 SHOOTER_TRACE_GPU=1 target/release/shooter-client --frames 600 --map drydock 2>target/native.log
node scripts/performance/native.mjs --frames 600 target/native.log target/native.json
```

Omit both `--frames` arguments for live native play. Label live sessions on the parser with
`--graphics balanced` or `--graphics potato` when using those presets. Offscreen runs wait for the GPU. Compare each mode
to its own baseline. The browser and native profilers also save `trace.json` next
to their existing summaries.

To add a case, register a map, scene and frame count in [journeys.mjs](../scripts/performance/journeys.mjs)
or use the shared live input helpers. Assert the event that makes the case meaningful.
Preserve the report with the affected tick, map, build and phase. For an engine change,
reproduce the behavior in a recorded match and follow the [fixture promotion procedure](foundation-data.md).
A browser trace alone lacks the inputs needed to replay a live match. Check the promoted
fixture against the original symptom, then rerun the game journey after changing the pin.

## Models

The robot and gun models are authored in Blender at any detail and drawn from a
bake. Put an exported model in [art/models](../art/models) and run

```sh
ASSET_TOOLING_BLENDER=../asset-tooling/.artifacts/toolchain/blender/5.3.0/blender-5.3.0-linux-x64/blender scripts/bake-models.sh
```

It takes a few minutes on the CPU. For each rigid piece it

1. makes a simple body: small and flat parts go, edges collapse while the outline
   stays, and triangles nothing outside sees are dropped,
2. unwraps all bodies into one 2048 px atlas and bakes the authored colours and
   relief onto them (Cycles, through asset-tooling's `lod_bake.py`),
3. makes a coarser body for robots far away, which keeps its colours in its
   vertices and reads no texture,
4. draws `target/models/review.png`, each model as authored beside its bake.

Look at the sheet at full size, then commit `art/models` and
`crates/shooter-client/assets/models*` together.

Model the outline and paint the rest. Numbers, stripes, seams, rivets and small
bevels cost nothing once they are texture. The first chassis had 31,628
triangles, over half of them rivets and bolts, and is drawn with about 1,500.

The client's build enforces this. It stops when a model in `art/models` was never
baked or changed since its bake, and when a piece has more than 1,800 triangles for
a metre of its longest side, plus 400. Art read as exported (pickups, halls) is
held to the same budget. The limits apply to every asset, so don't raise them for
one. The kits in `kits/` have their own budgets in their build scripts.

- `crates/model-shapes` is step 1 and step 3, `scripts/bake-models.py` step 2.
- Lights on guns read a strip by their first texture coordinates and shine by
  triangle, so they stay geometry. The atlas is on the second set.
- Every model shares the atlas. A quick first bake finds the detail: lettering gets
  more texels, plain and mostly hidden faces fewer, slivers one flat colour.
- Adding many models thins the atlas for all. Look at the back of your own robot in
  a match, enlarged: it is what a player sees most, and blurs before anything else.

```sh
cargo test --locked -p shooter-client --lib baked_models -- --nocapture  # triangles as authored and as baked
```

What the arena is fought with and over (rockets, ammunition, pads, the control
point) is built by [`kits/ordnance.ts`](../kits/README.md), what
stands outside Split and Cargo by `kits/skyline.ts`; both are embedded from `assets/kits`.

The resupply stations are modelled in code, `scripts/station-models.py`, with an
atlas of their own. `Part.solid` shapes are outline and drawn; `detail=True` lays
bolts, stripes and lettering over them for the bake only. A map has up to twelve
stations, so a triangle there counts twelve times. After a change run
`scripts/station-models.sh` and the Drydock journeys below.

## Robot detail

Run the release Pages build with the emulated phone viewport to check the
first firefight and the full battle. The nightly WebGL 2 profile already
runs the shorter `burst` check with SwiftShader.

```sh
scripts/build-web.sh --pages
heavy --gpu node scripts/performance/run.mjs --phone --graphics potato --details --renderer webgpu burst battle
heavy --gpu node scripts/performance/run.mjs --phone --graphics potato --details --renderer webgl2 burst battle
heavy --gpu node scripts/performance/run.mjs --phone --graphics potato --details --renderer webgl2 --render-worker --out target/worker burst battle
```

Scripted journeys with `--details` or `--boundary` report submitted
`triangles` per frame and per phase. On WebGPU this counts direct triangle
lists in the `lit` pass including repeated instances. An indirect draw or
bundle there fails the check because the CPU cannot read the count from the
call. WebGL 2 counts triangle lists across passes. The worker reports the
Three.js triangle total at submission. Compare within the same renderer.
These counts include triangles the GPU clips or hides behind other surfaces.

After 60 startup frames every scripted frame needs loaded kits and a
positive count. For Potato on the emulated phone the Drydock `burst` and
`battle` means must stay within 500,000 on WebGPU and 780,000 on WebGL 2.
On 31 December 2026 the `burst` and `battle` means were 595,464 and 594,334 on
WebGL 2. On WebGPU, which the nightly run does not measure, they were 560,879
and 555,618, over the limit. Other viewport sizes, presets and physical phones
can select different levels of detail. Measure a new scripted journey on both backends
before adding it to the budget in `scripts/performance/metrics.mjs`.

Use the `battle` journey to compare the same 540 scripted frames after startup
on WebGPU and WebGL 2. Compare GPU time where available, draw calls, Wasm
capacity and the largest mirror batch. Splitting instances by detail can add
draws even as the GPU processes fewer triangles. Check foes while aiming and
moving, including a change of zoom. The Workshop and
the local fighter always use the closer mesh except for small locked connectors.

In a match, `robots/detail.rs` estimates pixels per metre at each fighter's
depth from vertical field of view and scaled render height. Below 60 pixels
per metre and beyond two metres it selects the smaller meshes. It keeps them
until the projection reaches 80 pixels per metre or the camera comes within
two metres. This gap avoids toggling at every step. Installation and highlighted
parts keep the original geometry. Thin trim and lighting on small bevels can
change at the transition.

Each dock has a seat, shoe and locking collar. When seated they move as
one, so the client combines the three reduced pieces into one mesh at load.
The largest piece is 20 cm across. Measure depth at each seated connector,
including on the local robot. This lets a small connector use one instance
even inside the two-metre cutoff for body panels. Below 250 pixels per metre
(about 50 pixels across) the connector switches to the compact mesh. At 300
pixels per metre (about 60 pixels across) it returns to three detailed pieces.
Installation, highlights and Workshop views always use the detailed pieces.
Check the collar during the salvage animation when changing this path.
Only combine pieces whose transforms coincide in the resting pose.

Fighters share their materials (`Finishes` in `robots/draw.rs`). Each copy
carries the fighter's paint and hit flash as its tint, on rigid and posed parts
alike. Parts with glowing detail take one finish per kit material and hit
brightness (nine levels including rest). A posed part gets a finish apart from
the rigid ones, which keeps WebGL 2 from switching one material between two
shaders on every frame. A new part uses this path automatically. Keep separate
materials for different textures or emissive effects, such as the rifle's
magazine display. Compare draw counts, buffer writes and the colours of two
fighters when only one takes a hit, and verify the repair highlight and
Workshop ghost replace the tint and restore it on deselection.

Every copy of a posed part (legs, joints, wheels, tracks and guns) is one draw
too. The engine keeps all joints in one texture and each copy names its own, so
a full match has as many batches as one fighter of the same build.
`a_full_match_draws_each_posed_part_once` checks this. Give fighters nothing of
their own that is part of a batch, such as a material. When measuring a new
batch, group draws by mesh and material first. Check both the number of draws
saved and any additional triangles submitted at the edge of the view.

WebGL 2 groups copies of a mesh for drawing. One visible gun can keep a
whole batch in view. In Potato matches, before sending updates to JavaScript,
the client tests each rigid part's transformed bounds against the sides of
the camera view. It keeps the latest pose in Rust and restores the instance
when it comes back into view. Test each moving piece independently, including
the grapple magnet. Balanced and Standard keep offscreen casters for shadows.
The arena's fixed modules are tested the same way, by the 8 m square they stand
in ([cells.rs](../crates/shooter-client/src/arena_art/cells.rs)): on Drydock they
are 720,000 triangles, most of them outside the view.

For skinned parts, transform the mesh bounds by each joint and enclose the
results in one box. This keeps blends between joints visible even when the
joints lie beyond opposite screen edges. While the box is outside the view,
skip both the instance and its joint update. On return, submit the current
pose. Keep poses shared with a second shell because its vertices can extend
farther. Check a walking robot during a camera turn when changing this path.

Compare `mirrorBytes` and triangles in the same `--details` run. Check a camera
turn and the `swing` scene for missing pieces. Removing and restoring instances
can change batch updates, so compare frame times separately without probes.

Station stock and dropped weapons use the same thresholds at their own
positions. Floor contact always comes from the full model. The weapon in
reach switches back to full detail for its pickup outline. During a grapple
only the flying magnet can be close independently of the shooter, so the
launcher and other guns still follow the shooter's detail level. Check the
`salvage` scene before and after tick 150 and the `swing` scene on Assembly
Works when changing how these meshes are selected.

The client build uses meshoptimizer on the host. It bakes alternate indices
for each rigid glTF primitive or animated weapon piece, keeping joints
separate. Both levels share the same packed vertex data in the download.
On load the client copies the referenced vertices into compact meshes and
uploads each level once. Switching detail reuses the instances, skin and
materials.

For the baked models and the clips' motion, `build/packed.rs` stores each distinct
vector once per piece using its exact float bits. Table references and triangle
indices use wrapping 16-bit deltas. Split a piece if a reference would exceed
65,535. The client reads the generated `OUT_DIR/*.packed` files in source order.
The clip attachments and sampled transforms stay byte-for-byte identical. The
downloaded kits still use their original formats.

For the Pages download, build with `scripts/build-web.sh --pages` and compare both
the size of `web/dist/shooter_client_bg.wasm` and
`gzip -6c web/dist/shooter_client_bg.wasm | wc -c` across builds. Measure first
frame separately with the `startup` journey.

## Sun shadow casters

On Standard each sun cascade redraws every batch it can see, so one batch can
cost five draws a frame. Before optimising a mesh, count its draws per cascade
with `--boundary` (`sunPasses`, `sunObjects`) next to `glDraws`.

- A part whose bounds are under two shadow texels casts nothing in that
  cascade (`min_caster_texels` in [scene.rs](../crates/shooter-client/src/scene.rs)).
  The limit scales with the cascade, so a robot's bolts still cast up close.
- Add flat floor markings, aim marks and light effects with
  `World::add_shadowless_mesh`.
- Arena modules shaped like boxes (walls, posts, doorways, decks, floor tiles) cast
  their shadow with their collision boxes: `BOXES` in
  [arena_art.rs](../crates/shooter-client/src/arena_art.rs). A wall's 670
  triangles were redrawn in every cascade. A test compares each box with the
  drawn surface, so run it after bumping the arena kit. Railings, pipes and
  cranes keep their own shadow.
- Share a material between copies that look alike. Two materials with the
  same values are two batches in every pass.
- An instance parked under the floor is still inside the far cascade. Use
  `Actors::place_or_drop` for what stays hidden for a whole life. Rockets and
  blades keep their batch, so the first shot does not have to create it.

Compare captures of the same scripted frame after changing any of these. A
missing shadow shows first where a small part meets a wall or the floor.
