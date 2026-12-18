# Split and Cargo

Open Practice and choose Split (40 × 64 m) or Cargo (44 × 64 m). Both offer four to eight fighters. Each team has access to fuel, energy and ammunition. The bridge capacitor upgrades a rail gun you already carry. The outer pads grant thrusters.

## Refresh the arenas

Use [Asset Tooling’s gallery](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/shooter-arena.md) to generate and validate Split28 and Cargo32. Copy the reviewed JSON files unchanged into `crates/shooter-sim/content/arenas` and export both named pickup meshes to `crates/shooter-client/assets/pickups.glb`. The simulation compiles the plan at build time. Its common spawn layout requires at least a 28 m crossing and 64 m depth. It adds shields, alternates opposing spawn pairs and marks modules with a health value as destruction candidates. Scenery protects load-bearing pieces. Check the final collision and spawn layout again in Shooter.

For another gallery, register the plan in the simulation build script and map table. Keep the protocol tags stable. Set capacity, preview and lighting in the client and exercise both match types. The client places the backdrop beyond the tiled footprint and the lane stencils on the approaches. Check those align when moving cover. The WebGL fallback omits height fog.

```sh
cargo test --release --locked -p shooter-sim --test destruction --test maps --test pickups --test resupply --test combat
cargo test --release --locked -p shooter-sim --test combat -- --ignored --nocapture
SHOOTER_HANDLING=arcade cargo test --release --locked -p shooter-sim --test combat -- --ignored --nocapture
bash scripts/fetch-robot-kit.sh
cargo build --locked -p shooter-client --example arena_views
for map in split cargo; do
  heavy --gpu target/debug/examples/arena_views "$map" crates/shooter-client/assets/maps thumbnail
  heavy --gpu target/debug/examples/arena_views "$map" "/tmp/$map"
done
cargo build --locked -p shooter-client --example menu_views
heavy --gpu target/debug/examples/menu_views /tmp/menu split cargo
```

## Reading the results

Each handling preset runs four one-minute deathmatches and three one-minute control matches per map. The separate scripted tank test rounds the last bend with two intermediate steering targets and verifies arrival on the upper deck from both ramps. Adding these points to the autonomous navigation graph did not improve upper occupancy in the same trials. Compare the same camera and seed across revisions. With simulation handling, Cargo’s blue and red occupied ticks across the three seeds were 2,471 and 3,124. Arcade yielded 3,573 and 1,663. Investigate that difference over more seeds before rating balance. Bots rarely used the bridge. These matches cannot establish how the capacitor affects human play.

![Split bridge](split-view-1.jpg)
![Cargo approach](cargo-view-6.jpg)
![Eight-player Practice](menu-05-playing-cargo.jpg)
