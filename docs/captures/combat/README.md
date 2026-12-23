# Split and Cargo

Open Practice and choose Split (40 × 64 m) or Cargo (44 × 64 m). Both offer four to eight fighters. Each team has access to fuel, energy and ammunition. The bridge capacitor upgrades a rail gun you already carry. The outer pads grant thrusters.

## Refresh the arenas

Use [Asset Tooling’s gallery](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/shooter-arena.md) to generate and validate Split28 and Cargo32. Copy the reviewed JSON files unchanged into `crates/shooter-sim/content/arenas` and export both named pickup meshes to `crates/shooter-client/assets/pickups.glb`. The simulation compiles the plan at build time. Its common spawn layout requires at least a 28 m crossing and 64 m depth. It adds shields, alternates opposing spawn pairs and marks modules with a health value as destruction candidates. Scenery protects load-bearing pieces. Check the final collision and spawn layout again in Shooter.

For another gallery, register the plan in the simulation build script and map table. Keep the protocol tags stable. Set capacity, preview and lighting in the client and exercise both match types. The client places the backdrop beyond the tiled footprint and the lane stencils on the approaches. Check those align when moving cover. The WebGL fallback omits height fog.

```sh
cargo test --release --locked -p shooter-sim --test destruction --test maps --test pickups --test resupply --test combat
cargo test --release --locked -p shooter-sim --test combat -- --include-ignored --nocapture
SHOOTER_HANDLING=arcade cargo test --release --locked -p shooter-sim --test combat -- --include-ignored --nocapture
bash scripts/fetch-robot-kit.sh
cargo build --locked -p shooter-client --example arena_views
for map in split cargo; do
  heavy --gpu target/debug/examples/arena_views "$map" crates/shooter-client/assets/maps thumbnail
  heavy --gpu target/debug/examples/arena_views "$map" "/tmp/$map"
done
cargo build --locked -p shooter-client --example menu_views
heavy --gpu target/debug/examples/menu_views /tmp/menu split cargo
```

## Routes and HUD

The end galleries are three metres above the floor. Four 12 m ramps meet two rear walks. The outer catwalks connect them to the central bridge. In the simulation, `connect_end_courts` opens the rail at each junction, places the kit pieces and adjusts waypoints before building collision. Another layout needs the same bridge height, landing and rail positions or its own connections. Check the underpass at view 8 and the ramp entry at view 9. The base Blender manifest does not include these gameplay additions.

The HUD had a minimap until 23 December 2026. It was north-up. The white marker follows your robot and view. Amber ramps have a white mark at the high end. Cyan decks brighten above ground. Stations and active modules use their world colours. Timed-out pads dim and the control point follows its holder. Broken cover follows the shared snapshot. Enemy locations are hidden. The altitude label is a two-band estimate, so jumping can also change it.

## Surface finish

Run from Shooter with Blender 5.3 and a sibling Asset Tooling checkout. The bake reads the arena cell layout and uses the robot kit’s painted-metal and noise helpers.

```sh
heavy --gpu "$BLENDER" -b --factory-startup --python-exit-code 1 -P scripts/arena-finish.py -- ../asset-tooling
cargo test --locked -p shooter-client --lib -- finish::
```

The two-channel masks include filtered levels down to 4 pixels per cell. They affect base colour, roughness and metallic response once before upload. The material is shared across all five Practice maps. Repeat the bake and inspect those maps when changing the pinned atlas. The surface pass adds no texture bindings.

## Reading the results

Each handling preset runs four one-minute deathmatches and three one-minute control matches per map. Drive tests also steer a tank from each new ramp to the central crossing. Across 16 deathmatches, bots spent 1–20% of their time above two metres, including upper starts and jumps. No fighter was stranded or died within three seconds of respawning. Some took early hits. Control time remains uneven. Cargo recorded 5,127 blue and 1,472 red ticks under simulation handling and 4,879 blue and 2,313 red under arcade handling. Check more seeds and human play before concluding that either side has an advantage.

![Upper connection](split-view-7.jpg)
![Lower passage](cargo-view-8.jpg)
![Split bridge](split-view-1.jpg)
![Cargo approach](cargo-view-6.jpg)
![Eight-player Practice](menu-05-playing-cargo.jpg)
