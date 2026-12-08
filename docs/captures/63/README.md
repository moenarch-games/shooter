# shooter#63: beta acceptance evidence

This page maps each step of #63's acceptance journey and each of its evidence checkboxes to what
shows it on main: tests, captures, recorded runs and profiles. It also lists what is still open.
It is evidence for review, not a sign-off. **The owner's visual approval is a separate item and
is not claimed here.**

The runs on this page were made on 2026-12-08 from main `0682bba` with this PR's changes. The
machine had an RTX 3060 Ti on Vulkan; the browser was headless Chromium on WebGPU with the same
GPU. Since then main gained #229 (closes #73) and #231 (closes #151); their own PRs carry their
evidence.

## The recorded journey: one host, a native and a browser client, three arenas

A local `shooter-server` served three matches at once, each at its map's capacity:
`SHOOTER_MATCH_IDS=cell=proving-cell:6,works=assembly-works,dock=drydock` (6, 12 and 12 slots).
On each match, the native client (`menu_views`, offscreen) and the browser client
(`scripts/menu-web.mjs`, Chromium on WebGPU) clicked through the main menu. Each joined the
match through Settings' developer connection (game-server WebTransport; natively the
certificate's PEM, in the browser its SHA-256). Each then waited until the host's snapshots
held **two people** (`SHOOTER_MENU_PEOPLE=2`, new here), so both clients were in the same match
at the same time. The bots filled the other slots.

| Arena | Slots | Native (offscreen, wgpu/Vulkan) | Browser (WebGPU) | Both in one match |
| --- | --- | --- | --- | --- |
| Proving cell (small) | 6 | [native-hosted-cell.jpg](native-hosted-cell.jpg) | [browser-hosted-cell.jpg](browser-hosted-cell.jpg) | yes: 2 people seen by each |
| Assembly works (medium) | 12 | [native-hosted-works.jpg](native-hosted-works.jpg) | [browser-hosted-works.jpg](browser-hosted-works.jpg) | yes |
| Drydock (large) | 12 | [native-hosted-dock.jpg](native-hosted-dock.jpg) | [browser-hosted-dock.jpg](browser-hosted-dock.jpg) | yes |

Each shot is taken a moment after joining, wherever that spawn faces. The native works shot faces
a wall. The browser shots still show the page's "click to play" pointer-lock prompt. These
shots show that the clients joined, not how the game plays; for gameplay, see the captures in the
journey table below.

The same match on the same host was also checked in CI's seam. The new test
`one_host_serves_the_three_kit_built_arenas` (`cargo test -p shooter-client --test online`) runs
one host serving all three arenas at their capacity. A client joins each match and follows that
match's map, slot count and bots.

**Replays.** `shooter-replay record --map M --slots N --people 2 --latency 6 --ticks 36000`, then
`verify`, was run on each arena. Each recording is 10 minutes of play, so it crosses round ends
(5 minutes or 15 frags) and the intermissions. All three verified bit for bit:

| Arena | Slots | Ticks | Records | Host cost | Verify |
| --- | --- | --- | --- | --- | --- |
| proving-cell | 6 | 36 000 | 98 823 | 0.53 ms a tick | 36 000 ticks verified |
| assembly-works | 12 | 36 000 | 98 823 | 1.04 ms a tick | 36 000 ticks verified |
| drydock | 12 | 36 000 | 98 823 | 0.81 ms a tick | 36 000 ticks verified |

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
| 5. Destroy eligible cover while core geometry stays; scoring and round transition; reconnect; stable deterministic record/replay across systems | Cover: [60](../60/), `--test destruction` (`kit_maps_mark_damageable_cover_with_stable_ids`, `a_new_round_restores_every_placeable`, `the_wire_and_a_predictor_follow_the_hosts_scenery`, `bot_matches_break_cover_and_replay_exactly`), `physics_ab`'s `broken_cover_collides_alike_on_the_rapier_oracle`. Scoring and rounds: `deathmatch`'s `rail_kills_score_and_the_round_ends_and_restarts`, `maps`' `a_match_keeps_its_map_and_spawns_on_it_through_rounds`, and the 10-minute replays above. Reconnect: `online`'s `a_lost_connection_rejoins_its_slot`. Record/replay: the replays above, `deathmatch`'s `a_bot_match_on_the_*_replays_exactly`, CI's cross-build hashes. |
| 6. Objective modes are after the first deathmatch beta and do not gate it | Deathmatch is the beta's mode. The first team and objective mode, a single control point (Atlas D2.i59.1, #59), shipped afterwards from Practice. It does not gate this issue, and no other objective mode is claimed. |

## Evidence checkboxes

| Item | Status | Evidence |
| --- | --- | --- |
| Extend the existing seams (`online`, `deathmatch`, `physics-ab`) and focused browser tests; no parallel harness | Done in this PR for the multi-arena host; the rest is on main | New: `online`'s `one_host_serves_the_three_kit_built_arenas`, and `SHOOTER_MENU_PEOPLE` in `menu_views` and `menu-web.mjs` (a `people` count in `window.shooterMenu`). Existing: `deathmatch` (38 tests), `physics_ab` (20 tests against the Rapier oracle, including routes on all three kit maps), `menu-web.mjs`, `builder-web.mjs`, `workshop-web.mjs`, `capture-web.mjs`. |
| Native/WebGPU gameplay screenshots or videos at gameplay scale for the rig, maps, part loss, repair and UI; owner approval separate from green CI | Captures exist; **owner approval still open** | Rig: [54](../54/), [58](../58/) (videos), [133](../133/) (match videos). Maps: [151](../151/), [152](../152/), [153](../153/), [lighting](../lighting/). Part loss: [92](../92/), [54-locomotion](../54-locomotion/). Repair: [61](../61/). UI: [154](../154/), [155](../155/), [74](../74/), [223](../223/), and this page's hosted shots. |
| fmt, Clippy, builds and tests; native and WASM CI; seeded replay consistency; a representative profile with measured changes and caveats | Done | CI `validate.yml` on main (fmt, Clippy, the full suite with `physics-ab`, the native build, the cross-build hashes, the `wasm32` check). The replays above. The profile below, and [180](../180/) for the renderer's split. |
| README, Atlas and AGENTS say what shipped and what is deferred; no claim of 32 players, full physics-driven dismemberment or every future feature | Done in this PR | The README's opening and AGENTS' summary now say the beta is integrated and list what is still open and what is not in the beta. Slots are 12 at most, by spawn points (`maps`). Part loss is authored (the subtree comes off, and large parts are carried away as debris); emergent self-balancing is later (D2.i46.6). |
| No network-policy rabbit holes, source-asset duplicates or release/publishing redesign | Holds | The hosted runs use the existing dev certificate flow (`scripts/dev.sh`). The kits are fetched by pin, not copied. Pages deploys as before. |

### Robot-engineering acceptance

| Item | Status | Evidence |
| --- | --- | --- |
| #70 decisions and the #71 socket-grid tree replace the old anatomical hardpoints, with nothing planned presented as shipped | Done (#70, #71 closed) | Atlas D2.i70.\*, D2.i89.1. `--test robot` (`the_catalog_is_consistent_and_its_sockets_number_each_cell_once`, `every_form_is_valid_from_the_same_parts_and_rules`, `broken_structures_are_rejected`). `--test mount_rails`. |
| Shared energy and battery storage, deterministic allocation, local battery blasts and no beta heat, through host, native and browser (#72) | Done (#72 closed) | The "core regeneration" in the issue is now the root chassis's regeneration (D2.i89.1). `--test energy` (`simultaneous_requests_exhaust_the_pool_in_a_fixed_order`, `both_resources_travel_in_snapshots_and_are_checked_against_the_build`, `a_build_with_the_retired_heat_sink_is_rejected`), `--test powertrains`, `--test damage`'s `a_destroyed_battery_takes_its_energy_once_and_blasts_its_neighbours`. HUD: [96](../96/), [129](../129/). |
| Mount orientation, compound bodies, mass distribution, torque-limited motors and biped/quadruped/track presets give real physical movement, unconventional designs included (#73, #58) | #58 closed; **#73 closed after this page's runs (#229): re-check** | `--test mechanics` (`a_torque_limited_drive_stalls_against_a_wall`, `mass_placement_tips_a_lopsided_robot_and_not_a_balanced_one`, `the_gait_presets_walk_correctly_mounted_legs`, `badly_configured_legs_stay_physically_constrained`), `--test locomotion`, `--test match_robots` (`robots_on_turned_roots_walk_roll_and_are_predicted_exactly`). Captures [58](../58/), [169](../169/), [170](../170/). Legged robots still move on the legged assist (D2.i73.2), not on emergent balance. |
| One configurable input layout, direct actuator groups and both mouse steering modes, without programmable automation (#74, #57) | #57 closed; **#74 open (PR #232 pending)** | `--test bindings` (`an_action_group_drives_every_motor_in_it_each_its_own_way`, `relative_mouse_steering_stops_with_the_mouse_and_an_offset_stays`, `two_joint_axes_aim_a_turret_from_the_mouse_offset_and_hold_it`, `the_host_keeps_only_commands_the_robot_takes`), `--test precision_aim`. Captures [74](../74/), [132](../132/), [183](../183/). Re-check after #232 merges. |
| Armor and penetration, permanent 0-HP destruction, impact and fall damage and temporary debris, deterministic across clients and replays (#56, #75) | Done (#56, #75 closed) | `--test damage` (`armor_plates_stop_strikes_and_penetrating_beams_pass_a_share`, `part_damage_travels_in_snapshots_and_a_predictor_follows_it`, `bot_matches_lose_parts_and_replay_exactly`), `--test collisions` (`a_high_fall_breaks_the_lowest_part_and_a_low_one_nothing`, `debris_stays_within_its_budget_oldest_first_and_continues_exactly`, `collisions_and_debris_travel_in_snapshots_and_replay_exactly`), `physics_ab`'s `a_fall_and_its_debris_land_alike_on_the_rapier_oracle`. |
| Repair (#61) keeps the no-reconstruction rule; the testing chamber stays later | Done (#61 closed) | `--test repair`'s `whole_unknown_out_of_reach_and_destroyed_parts_are_refused`: a destroyed part is never rebuilt, only respawn restores it. The testing chamber is later (Atlas, README "post-beta"). |

## Profile

`scripts/profile.sh target/profile-63 all` produced runtime-profiler bundles (not committed;
CI's nightly `profile.yml` uploads the same as artifacts). Afterwards, the same offscreen and
browser runs were made on each kit-built arena. The machine was shared with other agents' builds
(load average 12–13), so p95 and max are noisy. Nothing gates on these numbers.

| Lane | Run | Result |
| --- | --- | --- |
| bot match (`profiles/bot-match.yaml`) | headless 12-slot bot match, 5 samples | wall time median 3.08 s, p95 4.46 s; max RSS 7.0 MB |
| bot match replay | `shooter-replay record --ticks 20000`, greybox yard | 0.82 ms a tick |
| native client (`profiles/native-client.yaml`) | offscreen 1280×720, 600 frames, 3 samples | wall time median 4.49 s; max RSS 258 MB |
| web client (`profiles/web-client.yaml`) | headless Chromium, SwiftShader WebGPU, 120 frames | work mean 11.5 ms, p50 4.2, p95 11.7 (SwiftShader, CPU-rendered: not a GPU number) |

Frame times on the kit-built arenas (the scripted 12-slot practice match; for the proving cell
too, since practice fills 12), mean / p50 / p95 in ms:

| Arena | Native offscreen (`--frames 600`) | Browser WebGPU (`capture-web.mjs`, 600 frames), work mean / p95 | #180's browser work, mean / p95 |
| --- | --- | --- | --- |
| greybox yard | 2.53 / 2.41 / 3.48 | — | 7.06 / 14.1 |
| proving cell | 3.39 / 3.41 / 4.42 | 5.82 / 8.7 | 3.48 / 3.6 |
| assembly works | 2.88 / 2.76 / 3.73 | 5.78 / 7.9 | 3.30 / 3.7 |
| drydock | 3.40 / 3.55 / 4.17 | 7.37 / 13.9 | 5.27 / 8.3 |

**Measured changes and caveats.**
- Against #180 (main `af661ed`, load 8–12), the native yard frame is 2.41 ms p50 now against
  2.06. The browser's work on the kit maps is about 2 ms higher.
- Since #180, main gained the handling presets, the legged assist's stride, destruction on all
  three maps, pickups and salvage. The load here was also higher. These runs do not separate
  those causes. Every run stays far inside a 16.7 ms frame.
- The browser figures are the page's CPU work (tick, scene and submission), not GPU time. #180
  has the GPU split.
- Not measured: the GTX 1660 and Radeon 680M classes, phones, and a hosted match's network cost.

## Still open

- **The owner's visual approval** of the rig, maps, part loss, repair and UI (#54, and this
  issue's second evidence box). CI and these captures do not stand in for it.
- **#74**: PR #232 (turret aim and weapon groups everywhere) is pending. Re-check the
  input-layout item and `--test bindings` after it merges.
- **#73 and #151** closed after these runs (#229, #231). Their PRs carry their own evidence;
  re-run the journey above on main to include them in one integrated run.

## Reproduce

```sh
scripts/fetch-robot-kit.sh
cargo build --release --locked -p shooter-server --bins -p shooter-client --example menu_views
scripts/build-web.sh
# A host with the three arenas (certificate as scripts/dev.sh makes it):
SHOOTER_PORT=4471 SHOOTER_CERT_PEM=target/dev-host/cert.pem SHOOTER_KEY_PEM=target/dev-host/key.pem \
  SHOOTER_MATCH_IDS=cell=proving-cell:6,works=assembly-works,dock=drydock target/release/shooter-server &
hash=$(openssl x509 -in target/dev-host/cert.pem -outform der | openssl dgst -sha256 -r | cut -d' ' -f1)
# For each of cell, works and dock: the native client first, then the browser once it has joined.
SHOOTER_MENU_CONNECT=https://localhost:4471/shooter/matches/works SHOOTER_MENU_CERT=$PWD/target/dev-host/cert.pem \
  SHOOTER_MENU_PEOPLE=2 target/release/examples/menu_views OUT/native &
SHOOTER_MENU_CONNECT=https://localhost:4471/shooter/matches/works SHOOTER_MENU_CERTHASH=$hash \
  SHOOTER_MENU_PEOPLE=2 node scripts/menu-web.mjs OUT/browser
# Replays:
target/release/shooter-replay record --map drydock --slots 12 --people 2 --latency 6 --ticks 36000 -o dock.shrp
target/release/shooter-replay verify dock.shrp
scripts/profile.sh target/profile-63 all
```
