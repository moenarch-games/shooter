# shooter#63: beta acceptance evidence

This page maps each step of #63's acceptance journey and each of its evidence checkboxes to what
shows it on main: tests, captures, recorded runs and profiles. It also lists what is still open.
It is evidence for review, not a sign-off. **The owner's visual approval is a separate item and
is not claimed here.**

The runs on this page were made on 2026-12-08 from main `f43a5f6`, which has every beta
dependency but #54 merged: #229 (#73), #231 (#151) and #232 (#74). The machine had an RTX 3060 Ti
on Vulkan; the browser was headless Chromium on WebGPU with the same GPU. The machine was shared
with other agents' builds, at a load average of 12 to 43 during the runs. An earlier pass on
`0682bba`, before those three merged, is summarised under "Against the earlier pass" below.

## The recorded journey: one host, a native and a browser client, three arenas

A local `shooter-server` served three matches at once, each at its map's capacity:
`SHOOTER_MATCH_IDS=cell=proving-cell:6,works=assembly-works,dock=drydock` (6, 12 and 12 slots).
On each match, the native client (`menu_views`, offscreen) and the browser client
(`scripts/menu-web.mjs`, Chromium on WebGPU) clicked through the main menu. Each joined the
match through Settings' developer connection (game-server WebTransport; natively the
certificate's PEM, in the browser its SHA-256). Each then waited until the host's snapshots
held **two people** (`SHOOTER_MENU_PEOPLE=2`), so both clients were in the same match at the
same time. The bots filled the other slots.

| Arena | Slots | Native (offscreen, wgpu/Vulkan) | Browser (WebGPU) | Both in one match | `menu-web.mjs`, rejoin and controls included |
| --- | --- | --- | --- | --- | --- |
| Proving cell (small) | 6 | [native-hosted-cell.jpg](native-hosted-cell.jpg) | [browser-hosted-cell.jpg](browser-hosted-cell.jpg) | yes: 2 people seen by each | passed whole (151 checks) |
| Assembly works (medium) | 12 | [native-hosted-works.jpg](native-hosted-works.jpg) | [browser-practice-works.jpg](browser-practice-works.jpg) (practice, see below) | yes | **failed** in all 10 runs, at different steps (below) |
| Drydock (large) | 12 | [native-hosted-dock.jpg](native-hosted-dock.jpg) | [browser-hosted-dock.jpg](browser-hosted-dock.jpg) | yes | passed whole (149 checks) |

**The shots are gameplay views.** For two seconds before its shot, the native client turns its
camera toward the nearest other robot (`App::face_nearest_fighter`). With
`SHOOTER_MENU_PLAY_SHOT=1`, the browser clicks into the match, locking the pointer as a person
does, so its shot has no "click to play" prompt. Both run at the match's own pace. The cell's
browser shot looks up at its robot under the ceiling. The drydock's shows a robot that has lost
two legs, its shotgun and a sensor (the HUD lists them).

**The assembly works in the browser.** With the pointer locked, the hosted shot on this map
finished in 1 of the 5 runs that got the lock; in the other 4 the screenshot never returned, even
with a 120 s timeout. Two more runs never got the lock. On the drydock the shot finished once and
the page closed straight after; on the proving cell it finished in 1 of 2 runs. The lock itself
works in a hosted works match: the rejoin step (#232) locks it, aims and fires there. So the works
browser view here is `capture-web.mjs`'s scripted practice match on the same map (WebGPU, no
prompt). The pointer-locked shot is opt-in (`SHOOTER_MENU_PLAY_SHOT=1`); by default the hosted
shot is taken unlocked, as before.

**`menu-web.mjs` on the works host failed in all 10 runs**: 7 with the pointer-locked shot
(above, and once in the controls section after the shot passed) and 3 by default. The default
runs failed at different steps: a pointer lock timed out in the controls section's practice
match, a pointer lock timed out in the hosted rejoin, and Chromium closed the page in the middle
of the controls section. The hosted join and the two-people check passed every time. The
controls section always plays on the proving cell, so the failures follow the run rather than
the map. They point to the shared machine's load (12 to 43), but these runs do not prove it. The
same script passed whole on the cell and drydock hosts.

The CI seam checks the same: `one_host_serves_the_three_kit_built_arenas`
(`cargo test -p shooter-client --test online`) runs one host serving all three arenas at their
capacity, and a client joins each match and follows its map, slot count and bots.

**Replays.** `shooter-replay record --map M --slots N --people 2 --latency 6 --ticks 21600`, then
`verify`, was run on each arena. Each recording is 6 minutes of play, so it crosses the
5-minute round end and its intermission. All three verified bit for bit:

| Arena | Slots | Ticks | Records | Host cost (load 20–40) | Verify |
| --- | --- | --- | --- | --- | --- |
| proving-cell | 6 | 21 600 | 59 223 | 0.99 ms a tick | 21 600 ticks verified |
| assembly-works | 12 | 21 600 | 59 223 | 1.98 ms a tick | 21 600 ticks verified |
| drydock | 12 | 21 600 | 59 223 | 2.18 ms a tick | 21 600 ticks verified |

"Across systems" is CI's job: `scripts/cross-build-hashes.sh` compares the per-tick state
hashes of native and `wasm32` (under Node), 1800 ticks on every map, with every fighter on legs,
on wheels and as the steer-car. It runs on every PR.

## Acceptance journey

| Step | Evidence on main |
| --- | --- |
| 1. Practice with bots, and a hosted match that one native and one browser client join over the existing game-server/WebTransport paths; no account or invite service | The recorded journey above. `online`: `two_clients_play_a_hosted_deathmatch`, `one_host_serves_the_three_kit_built_arenas`. The menu's Practice and Play Online: `menu_views` and `menu-web.mjs` ([154](../154/)). No new service: the host is `shooter-server` on game-server. |
| 2. A valid modular robot from basic unlocked weapons; real animated geometry; third-person camera; clear feedback for invalid builds | The builder and Workshop: [57-builder](../57-builder/) (`invalid.jpg`), [124](../124/) (`browser-08-refused.png`), [155](../155/), [140](../140/). Robots from the kits, animated: [54](../54/), [54-locomotion](../54-locomotion/), [58](../58/), [91](../91/), [169](../169/), [170](../170/). Third-person camera: [49](../49/), [132](../132/). Tests: `shooter-sim --test robot` (validation, budgets, the loadouts), `shooter-client --test robots` (kits, placement, poses), `online`: `the_builder_s_builds_reach_the_host_before_the_match_and_between_lives`. |
| 3. Three distinct small/medium/large maps with capacity metadata; a representative ~12-fighter match; predictable spawns and bots; mod-equipped weapons; universal contested pickups | Maps: [53](../53/) and [151](../151/) (proving cell), [52](../52/) and [152](../152/) (assembly works), [55](../55/) and [153](../153/) (drydock), [lighting](../lighting/). Capacity and spawns: `shooter-sim --test maps` (`every_map_fits_its_capacity_without_changing_the_slots`, `*_spawns_are_out_of_sight_and_linked_by_walks`). The 12-bot playtests: `--test assembly_works`, `--test drydock`, `--test proving_cell`. Bots: `deathmatch`'s `bots_keep_moving_and_scoring_on_*`. Mods: [54](../54/) `native-mods.jpg`, `deathmatch`'s `modded_*`. Pickups: `shooter-sim --test pickups` (`every_map_places_a_weapon_and_a_movement_module_at_contested_points`, `fighters_of_different_builds_take_and_use_any_module`). |
| 4. Damage an arm or a locomotion part and repair it while it still works; destroy a part so it stays detached until respawn; the vital part as the only kill; reconfigure after death | Repair: [61](../61/), `--test repair` (`a_partially_damaged_leg_and_weapon_are_repaired_for_time_and_energy`, `whole_unknown_out_of_reach_and_destroyed_parts_are_refused`, `death_ends_the_repair_and_respawn_restores_the_build_without_one`, `a_client_predicts_the_repair_like_the_host`, `a_repair_match_replays_bit_for_bit`). Part loss: [92](../92/) `browser-lost-weapons.png`, [54-locomotion](../54-locomotion/) `locomotion-damage.jpg`, `--test damage` (`several_parts_come_off_at_once_and_lost_weapons_cannot_fire`, `losing_the_legs_leaves_the_robot_alive_and_immobile_and_the_root_chassis_is_the_kill`). The only kill is the **root chassis**: Atlas D2.i89.1 replaced the "external core" in the issue's text (`another_chassis_section_is_ordinary_structure_and_only_the_root_is_vital`). Reconfigure after death: [57-builder](../57-builder/) `between-lives.jpg`, `deathmatch`'s `edit_robot_holds_the_respawn_until_ready`, and the `online` builder test above. |
| 5. Destroy eligible cover while core geometry stays; scoring and round transition; reconnect; stable deterministic record/replay across systems | Cover: [60](../60/), `--test destruction` (`kit_maps_mark_damageable_cover_with_stable_ids`, `a_new_round_restores_every_placeable`, `the_wire_and_a_predictor_follow_the_hosts_scenery`, `bot_matches_break_cover_and_replay_exactly`), `physics_ab`'s `broken_cover_collides_alike_on_the_rapier_oracle`. Scoring and rounds: `deathmatch`'s `rail_kills_score_and_the_round_ends_and_restarts`, `maps`' `a_match_keeps_its_map_and_spawns_on_it_through_rounds`, and the 6-minute replays above. Reconnect: `online`'s `a_lost_connection_rejoins_its_slot`. Record/replay: the replays above, `deathmatch`'s `a_bot_match_on_the_*_replays_exactly`, CI's cross-build hashes. |
| 6. Objective modes are after the first deathmatch beta and do not gate it | Deathmatch is the beta's mode. The first team and objective mode, a single control point (Atlas D2.i59.1, #59), shipped afterwards from Practice. It does not gate this issue, and no other objective mode is claimed. |

## Evidence checkboxes

| Item | Status | Evidence |
| --- | --- | --- |
| Extend the existing seams (`online`, `deathmatch`, `physics-ab`) and focused browser tests; no parallel harness | Done (#233 and this pass) | `online`'s `one_host_serves_the_three_kit_built_arenas`; `SHOOTER_MENU_PEOPLE` in `menu_views` and `menu-web.mjs` (a `people` count in `window.shooterMenu`), and `SHOOTER_MENU_PLAY_SHOT` and the native camera on the nearest robot for gameplay shots. Existing: `deathmatch` (38 tests), `physics_ab` (20 tests against the Rapier oracle, including routes on all three kit maps), `menu-web.mjs`, `builder-web.mjs`, `workshop-web.mjs`, `capture-web.mjs`. |
| Native/WebGPU gameplay screenshots or videos at gameplay scale for the rig, maps, part loss, repair and UI; owner approval separate from green CI | Captures exist; **owner approval still open** | Rig: [54](../54/), [58](../58/) (videos), [133](../133/) (match videos). Maps: [151](../151/), [152](../152/), [153](../153/), [lighting](../lighting/). Part loss: [92](../92/), [54-locomotion](../54-locomotion/). Repair: [61](../61/). UI: [154](../154/), [155](../155/), [74](../74/), [223](../223/), and this page's hosted shots. |
| fmt, Clippy, builds and tests; native and WASM CI; seeded replay consistency; a representative profile with measured changes and caveats | Done | CI `validate.yml` on main (fmt, Clippy, the full suite with `physics-ab`, the native build, the cross-build hashes, the `wasm32` check). The replays above. The profile below, and [180](../180/) for the renderer's split. |
| README, Atlas and AGENTS say what shipped and what is deferred; no claim of 32 players, full physics-driven dismemberment or every future feature | Done (#233) | The README's opening and AGENTS' summary now say the beta is integrated and list what is still open and what is not in the beta. Slots are 12 at most, by spawn points (`maps`). Part loss is authored (the subtree comes off, and large parts are carried away as debris); emergent self-balancing is later (D2.i46.6). |
| No network-policy rabbit holes, source-asset duplicates or release/publishing redesign | Holds | The hosted runs use the existing dev certificate flow (`scripts/dev.sh`). The kits are fetched by pin, not copied. Pages deploys as before. |

### Robot-engineering acceptance

| Item | Status | Evidence |
| --- | --- | --- |
| #70 decisions and the #71 socket-grid tree replace the old anatomical hardpoints, with nothing planned presented as shipped | Done (#70, #71 closed) | Atlas D2.i70.\*, D2.i89.1. `--test robot` (`the_catalog_is_consistent_and_its_sockets_number_each_cell_once`, `every_form_is_valid_from_the_same_parts_and_rules`, `broken_structures_are_rejected`). `--test mount_rails`. |
| Shared energy and battery storage, deterministic allocation, local battery blasts and no beta heat, through host, native and browser (#72) | Done (#72 closed) | The "core regeneration" in the issue is now the root chassis's regeneration (D2.i89.1). `--test energy` (`simultaneous_requests_exhaust_the_pool_in_a_fixed_order`, `both_resources_travel_in_snapshots_and_are_checked_against_the_build`, `a_build_with_the_retired_heat_sink_is_rejected`), `--test powertrains`, `--test damage`'s `a_destroyed_battery_takes_its_energy_once_and_blasts_its_neighbours`. HUD: [96](../96/), [129](../129/). |
| Mount orientation, compound bodies, mass distribution, torque-limited motors and biped/quadruped/track presets give real physical movement, unconventional designs included (#73, #58) | Done, **re-checked** on `f43a5f6` (#58, #73 closed; #229 merged): `mechanics` 13, `match_robots` 14 and `locomotion` 17 tests pass | `--test mechanics` (`a_torque_limited_drive_stalls_against_a_wall`, `mass_placement_tips_a_lopsided_robot_and_not_a_balanced_one`, `the_gait_presets_walk_correctly_mounted_legs`, `badly_configured_legs_stay_physically_constrained`), `--test locomotion`, `--test match_robots` (`robots_on_turned_roots_walk_roll_and_are_predicted_exactly`). Captures [58](../58/), [169](../169/), [170](../170/). Legged robots still move on the legged assist (D2.i73.2), not on emergent balance. |
| One configurable input layout, direct actuator groups and both mouse steering modes, without programmable automation (#74, #57) | Done, **re-checked** on `f43a5f6` (#57, #74 closed; #232 merged): `bindings` 17 and `precision_aim` 11 tests pass; `menu-web.mjs`'s controls section (rebinding, turret tracking, the all-guns group, touch AIM and ALL) passed whole on the cell and drydock runs | `--test bindings` (`an_action_group_drives_every_motor_in_it_each_its_own_way`, `relative_mouse_steering_stops_with_the_mouse_and_an_offset_stays`, `two_joint_axes_aim_a_turret_from_the_mouse_offset_and_hold_it`, `the_host_keeps_only_commands_the_robot_takes`), `--test precision_aim`. Captures [74](../74/), [132](../132/), [183](../183/). |
| Armor and penetration, permanent 0-HP destruction, impact and fall damage and temporary debris, deterministic across clients and replays (#56, #75) | Done (#56, #75 closed) | `--test damage` (`armor_plates_stop_strikes_and_penetrating_beams_pass_a_share`, `part_damage_travels_in_snapshots_and_a_predictor_follows_it`, `bot_matches_lose_parts_and_replay_exactly`), `--test collisions` (`a_high_fall_breaks_the_lowest_part_and_a_low_one_nothing`, `debris_stays_within_its_budget_oldest_first_and_continues_exactly`, `collisions_and_debris_travel_in_snapshots_and_replay_exactly`), `physics_ab`'s `a_fall_and_its_debris_land_alike_on_the_rapier_oracle`. |
| Repair (#61) keeps the no-reconstruction rule; the testing chamber stays later | Done (#61 closed) | `--test repair`'s `whole_unknown_out_of_reach_and_destroyed_parts_are_refused`: a destroyed part is never rebuilt, only respawn restores it. The testing chamber is later (Atlas, README "post-beta"). |

## Profile

`scripts/profile.sh target/profile-63b all` produced runtime-profiler bundles (not committed;
CI's nightly `profile.yml` uploads the same as artifacts). Afterwards, the same offscreen and
browser runs were made on each kit-built arena. Nothing gates on these numbers.

| Lane | Run | Result |
| --- | --- | --- |
| bot match (`profiles/bot-match.yaml`) | headless 12-slot bot match, 5 samples | wall time median 3.28 s, p95 4.28 s; max RSS 7.0 MB |
| bot match replay | `shooter-replay record --ticks 20000`, greybox yard | 1.12 ms a tick |
| native client (`profiles/native-client.yaml`) | offscreen 1280×720, 600 frames, 3 samples | wall time median 6.00 s; max RSS 266 MB |
| web client (`profiles/web-client.yaml`) | headless Chromium, SwiftShader WebGPU, 120 frames | work mean 26.5 ms, p50 5.3, p95 13.8, max 2 031 (SwiftShader, CPU-rendered: not a GPU number) |

Frame times on the arenas (the scripted 12-slot practice match; for the proving cell too, since
practice fills 12), in ms:

| Arena | Native offscreen (`--frames 600`), mean / p50 / p95 | Browser WebGPU (`capture-web.mjs`, 600 frames), work mean / p95 |
| --- | --- | --- |
| greybox yard | 5.42 / 4.65 / 8.61 | — |
| proving cell | 6.49 / 6.18 / 9.25 | 5.80 / 7.8 |
| assembly works | 7.21 / 6.38 / 12.74 | 11.39 / 24.3 |
| drydock | 6.34 / 6.37 / 8.60 | 11.16 / 26.2 |

### Against the earlier pass

The earlier pass (main `0682bba`, load 12–13) measured native p50 2.41 to 3.55 ms, browser work
means 5.8 to 7.4 ms, and replays at 0.53 to 1.04 ms a tick. This pass's numbers are about twice
those, at a load of 16 to 43. To tell the code from the load, the client at `0682bba` and at
`f43a5f6` were built and run alternately, map by map, twice (native `--frames 600`, p50 in ms,
old → new):

| Arena | Round 1 | Round 2 |
| --- | --- | --- |
| greybox yard | 6.98 → 8.96 | 3.45 → 3.48 |
| assembly works | 8.21 → 7.96 | 4.28 → 4.82 |
| drydock | 8.10 → 6.72 | 5.62 → 7.08 |
| proving cell | 5.79 → 4.28 | 8.31 → 6.97 |

The two revisions trade places from run to run, and the swings between rounds (3.5 to 9 ms on the
same binary) are far larger than any difference between them. **No regression is measurable from
#229, #231 and #232 on this machine today.** The higher numbers are the machine's load. A clean
comparison needs a quiet machine. Every native run stays inside a 16.7 ms frame. The browser's
p95 on the works and drydock (24 to 26 ms) does not, under this load. The browser figures are the
page's CPU work, not GPU time; #180 has the GPU split. Not measured: the GTX 1660 and Radeon 680M
classes, phones, and a hosted match's network cost.

## Still open

- **The owner's visual approval** of the rig, maps, part loss, repair and UI (#54, and this
  issue's second evidence box). CI and these captures do not stand in for it.
- **`menu-web.mjs` against the assembly works host** never passed whole in this pass (above).
  It needs a run on a quiet machine to tell the load from a real problem. The same goes for the
  pointer-locked screenshot that stalls in headless Chromium.

## Reproduce

```sh
scripts/fetch-robot-kit.sh
cargo build --release --locked -p shooter-server --bins -p shooter-client --bin shooter-client --example menu_views
scripts/build-web.sh
# A host with the three arenas (certificate as scripts/dev.sh makes it):
SHOOTER_PORT=4471 SHOOTER_CERT_PEM=target/dev-host/cert.pem SHOOTER_KEY_PEM=target/dev-host/key.pem \
  SHOOTER_MATCH_IDS=cell=proving-cell:6,works=assembly-works,dock=drydock target/release/shooter-server &
hash=$(openssl x509 -in target/dev-host/cert.pem -outform der | openssl dgst -sha256 -r | cut -d' ' -f1)
# For each of cell, works and dock: the native client first, then the browser once the native
# log says it joined the host (SHOOTER_MENU_PLAY_SHOT=1: the browser's shot pointer-locked).
SHOOTER_MENU_CONNECT=https://localhost:4471/shooter/matches/dock SHOOTER_MENU_CERT=$PWD/target/dev-host/cert.pem \
  SHOOTER_MENU_PEOPLE=2 target/release/examples/menu_views OUT/native > OUT/native.log &
SHOOTER_MENU_CONNECT=https://localhost:4471/shooter/matches/dock SHOOTER_MENU_CERTHASH=$hash \
  SHOOTER_MENU_PEOPLE=2 SHOOTER_MENU_PLAY_SHOT=1 node scripts/menu-web.mjs OUT/browser
# The works' browser view: a scripted practice match.
node scripts/capture-web.mjs OUT assembly-works:600:browser-practice-works
# Replays:
target/release/shooter-replay record --map drydock --slots 12 --people 2 --latency 6 --ticks 21600 -o dock.shrp
target/release/shooter-replay verify dock.shrp
scripts/profile.sh target/profile-63b all
```
