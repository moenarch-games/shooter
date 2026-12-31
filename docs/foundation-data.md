# Data back to the foundations

The shooter sends its foundation crates data from real matches: replays as fixtures, and
runtime profiles (Atlas D4.2). Every match is scripted and deterministic. Nothing is collected from
real players.

## The loop

1. **Record** a scripted match. `shooter-replay record` hosts a deathmatch through game-server's
   `MatchRuntime` with replay capture on. It has 12 slots (`--slots` sets another count) of seeded
   bots and scripted people (`--people`, default 2). The people join one second apart and send
   one command per tick at a fixed input latency (`--latency`, default 6 ticks = 100 ms), so
   their shots are lag-compensated. The first person's first command asks for the heavy robot
   build (`shooter_sim::robot::HEAVY`, with a battery), which it comes back as after its first
   death; the second person's asks for the modded skirmisher loadout
   (`shooter_sim::robot::SKIRMISHER`).
   Every second person leaves three quarters of the way in. It plays the default map (`--map` picks
   another catalogued one). The replay file is the bot seed, the slot count and the map ID
   followed by game-server's own replay log: admissions, commands, removals and a digest of
   every tick's snapshot (with the module pickups: who takes the map's pads and when they
   are spent, and every robot's electricity and fuel). Files of an earlier format (format 2, before the
   slot count, format 3, before weapon mods, format 4, before module pickups, format 5, before
   socket-grid robot builds, format 6, before shared energy and the removal of heat, or any later
   one up to format 17, before fuel and generators) are
   refused.
2. **Verify** it: `shooter-replay verify` replays the log into a fresh match on the recorded map
   (a file naming a map this build does not know is rejected) through
   game-server's `verify_replay`, and every tick must match its digest. Recording the same
   script twice gives identical bytes (`crates/shooter-server/src/replay.rs` tests).
3. **Promote** a window into a foundation's fixture format (`shooter-replay promote`):

   | `--target` | Output | For |
   | --- | --- | --- |
   | `game-server` | The log in game-server's replay format, cut after `--to`, plus a `key=value` `.txt` manifest. It always starts at tick 0: the shooter's snapshot is not a restorable baseline | game-server's replay codec and runtime tests (`tests/fixtures/shooter/`) |
   | `physics` | JSON (`shooter/physics-window/v2`): arena boxes and ramps, gravity, and for each tick `--from..=--to` every fighter's intent, its mechanical robot's root body after the tick (`root`: centre of mass, principal frame, velocity and angular velocity, exact; `null` without a robot, shooter#73), and the position, velocity and ground contact after it | a physics-engine A/B scenario of the robots' root bodies |
   | `render` | JSON (`shooter/render-frame/v3`, shooter#180): one frame at `--to`. It has the map, the kits' names and manifest SHA-256s, the camera at a person's eye, the arena's collision pieces and pads, its kit module placements (kit key, origin, quarter turns, broken or not), every living fighter with each connected part's catalog key, kit model, fit, mod and world cuboid (centre, orientation, half extents; legs and tracks by their first body), rockets in flight, and the last 6 ticks of shots, beams, explosions and hits | a render-engine scene |

4. **Hand it over:** open a PR on the foundation with the fixture and a test, or file an issue
   with the command when the foundation has no format for it yet.
5. **Profile:** `scripts/profile.sh [OUT] [native|web|all]` captures runtime-profiler scenarios
   (default all). The native lane has two.
   `profiles/bot-match.yaml` is the first 4000 ticks (about 67 s) of the match without a window; the script
   also records the same match whole (20000 ticks) as a replay. It collects `process` and
   `native-perf`: the bundle's `hotspots.json` holds the sampled CPU hotspots with call paths, and
   the script writes the top ones to `bot-match/hotspots.md`. The report is longer than the
   profiler keeps, so the hotspots are marked as truncated. `native-perf` needs `perf` and
   `kernel.perf_event_paranoid` at 2 or lower. `profiles/native-client.yaml` runs
   `shooter-client --frames 600`: the native client draws 600 frames (10 s) of a practice match
   (on the default map; `--map <id>` picks another, and the summary line names it)
   offscreen at 1280x720, one tick per frame, with the local fighter played by the replays'
   scripted person 0. The script runs it once more to record its frame times (mean, p50, p95,
   max). `WGPU_FORCE_FALLBACK_ADAPTER=1` picks lavapipe, as CI does. The nightly or
   manually dispatched `profile.yml` uploads `OUT` as the `validate-repo-artifacts-profile`
   artifact. The native lane needs Node for the trace and the command sample checks.
   Each of the three client measurements gets up to 45 minutes on the CPU rasterizer.
   The 195-minute job also covers the build, replay and separate trace. The bot and
   client captures both check every measured iteration in the bundle before printing
   statistics. Missing iterations, timeouts and failed exits invalidate the capture.
   Use `node scripts/performance/process.mjs BUNDLE` to check a downloaded command
   bundle. Frame times and memory remain advisory. To investigate an individual job,
   dispatch `profile.yml` with `lane` set to `native`, `web` or `menu-web`.
   The default and the nightly schedule run all three.

   The web lane builds `web/dist` and captures `profiles/web-client.yaml`, a `browser-journey`
   (collector `browser-chromium`). `scripts/profile-web-journey.mjs` serves `web/dist` on
   loopback and opens `?frames=120` (`&map=<id>` picks the map, which `window.shooterProfile` names): the page's profile run plays the same scripted practice
   match, one tick per animation frame, in the profiler's 1280x720 headless Chromium. Each frame
   is a `runtime-profiler:js-to-wasm:frame` User Timing measure, so the bundle's trace summary
   lists the frames as JS-to-WASM boundary evidence. When done the page sets
   `window.shooterProfile` to its frame times: `workMs` is the frame's work (tick, scene, GPU
   submission) and `intervalMs` is the time between frames, which includes waiting on the GPU.
   The journey writes it (or the page's error, adapter and last console lines) to
   `web-client/frames.json`. The Linux profile uses SwiftShader through Vulkan for
   WebGPU and ANGLE. It checks the game's adapter and waits for the first rendered
   frame's queue work to complete. See [the browser checks](performance.md).
   The browser run stops at 120 frames because on SwiftShader
   render-engine's particle staging belt fails after about 200 frames
   ([render-engine#108](https://github.com/moritzbrantner/render-engine/issues/108)). A hardware
   adapter runs 600 cleanly. It needs Node, `bun install` (Playwright)
   and `bunx playwright install chromium`. `profile.yml` runs it as a second job and uploads the
   `validate-repo-artifacts-web-profile` artifact.

   Browser captures reuse the same run: `node scripts/capture-web.mjs OUT MAP:FRAMES[:NAME] ...`
   (after `scripts/build-web.sh`) opens `?frames=<n>&map=<id>` for each shot in headless
   Chromium at 1280x720 and screenshots the run's last frame as `OUT/NAME.png`; the run is
   deterministic, so a map and frame count always draw the same frame, and
   `window.shooterProfile.broken` lists the placements broken by then (shooter#60). Use a
   hardware GPU (Vulkan) for captures. SwiftShader screenshots can have a blank canvas. The browser captures in
   `docs/captures/{49,53,55,60}/browser-*.png` came from it. The browser run is not the native
   `--frames` run frame for frame: the two clients draw the same frames for about 120 ticks,
   then the matches part.

```sh
cargo run --release -p shooter-server --bin shooter-replay -- record --ticks 1200 -o dm.shrp
cargo run --release -p shooter-server --bin shooter-replay -- verify dm.shrp
cargo run --release -p shooter-server --bin shooter-replay -- promote dm.shrp --target game-server --to 1200 -o deathmatch-v1.replay
cargo run --release -p shooter-server --bin shooter-replay -- promote dm.shrp --target physics --from 300 --to 420 -o window.json
cargo run --release -p shooter-server --bin shooter-replay -- promote dm.shrp --target render --to 900 -o frame.json
for m in assembly-works proving-cell drydock; do  # the committed kit-built frames (shooter#180; those in the repository are v2, which named each kit's release and tar)
  cargo run --release -p shooter-server --bin shooter-replay -- record --map $m --ticks 1200 -o $m.shrp
  cargo run --release -p shooter-server --bin shooter-replay -- promote $m.shrp --target render --to 1200 -o docs/foundation-data/render-frames/$m.json
done
cargo run --release -p shooter-client -- --frames 600
scripts/profile.sh                       # all lanes; `scripts/profile.sh target/profile web` for the browser only
node scripts/capture-web.mjs docs/captures/53 proving-cell:120:browser-match-test-bay  # browser captures (needs a GPU)
```

## Where the data went

| Foundation | State |
| --- | --- |
| game-server | 20 s deathmatch replay fixture with a codec and runtime-shape test: [game-server#84](https://github.com/moritzbrantner/game-server/pull/84) |
| physics-engine | Accepted as the `shooter_window` A/B scenario ([physics-engine#558](https://github.com/moritzbrantner/physics-engine/issues/558)). Its window: `record --seed 33 --ticks 720`, then `promote --target physics --from 580 --to 699` (a rocket blast lifts slot 0 at tick 610, slot 3 launches off a jump pad at tick 634). Recorded from the six-slot match on the 9-spawn greybox; since the 12-slot default (#50) the same command records a different match, and since the greybox yard became the default map (#82) it records on the yard unless given `--map greybox` |
| render-engine | Proposed as a scene fixture: [render-engine#105](https://github.com/moritzbrantner/render-engine/issues/105). Since shooter#180 the real kit-built frames for [render-engine#231](https://github.com/moritzbrantner/render-engine/issues/231)'s consumer evidence are in `docs/foundation-data/render-frames/`: the Assembly Works, Proving Cell and Drydock at 12 slots, tick 1200 of `record --map <id> --ticks 1200` (default seed), 240–727 module placements and 82–96 robot parts each, on the kits the pins name |
| runtime-profiler | Pinned at `4b22291`, which keeps the start of a perf report over 8 MiB instead of failing ([runtime-profiler#151](https://github.com/moritzbrantner/runtime-profiler/issues/151)). The bot match collects `native-perf` hotspots. The native client stays on `process`: it draws for minutes on all cores with lavapipe, and `perf` stores the stack of every sample |

Profiling the browser client is [#28](https://github.com/moenarch-games/shooter/issues/28).
