# shooter#170: steering motors and faster wheels, measured and captured

Evidence for #170: steering motors (the steer-car, #170's earlier slices), the 0.8 tyre (#204), the wheel report (#211) and traction control at 28 rad/s (#214, Atlas D2.i170.1). All numbers are provisional.

These were measured on 2026-12-07 on main `b85239a`. The native client ran on an RTX 3060 Ti under Vulkan; the browser was Chromium on WebGPU on the same GPU.

## Wheeled and tracked loadouts, before → after traction control

The source is the wheel report, `cargo test -p shooter-sim --release --test wheel_gate -- --ignored --nocapture`, at the match's 9.84 m/s² on flat ground and from 16 m back up a 1:4 ramp. "Before" is #211's report on main before #214 (20 rad/s wheels, no traction control), which gave the wheeled presets as ranges; one value is the measurement after #214.

| Loadout | Top speed | 80 % of top | 90° from rest | Radius at speed | 1:4 ramp, 2 m up |
| --- | --- | --- | --- | --- | --- |
| interceptor | 3.6 → 5.0 m/s | 1.5 → 2.0 s | 1.8–2.0 → 2.0 s | 1.6–1.8 → 1.4 m | 7.4–8.2 → 6.2 s |
| rover | 3.6 → 5.0 m/s | 1.5 → 1.75 s | 1.8–2.0 → 1.8 s | 1.6–1.8 → 1.8 m | 7.4–8.2 → 6.0 s |
| steer-car (steering servos) | 5.0 m/s (after) | 2.0 s (after) | 4.4 → 3.2 s | 9.1 → 11.5 m | 7.4–8.2 → 6.1 s |
| bulwark (tracks) | 3.5 m/s | 1.25 s | 0.8 s | 2.2 m | 7.6 s (after) |
| mini-tank (tracks) | 3.5 m/s | 1.0 s | 0.7 s | 1.9 m | 7.4 s (after) |

Tracks are unchanged. From rest on a 1:4 ramp, the bare and armed cars now climb straight and upright (`tests/bindings.rs`, `a_car_starts_from_rest_up_a_one_in_four_ramp_without_veering_or_tipping`). Before traction control they slid 17 % and 38 % sideways; without it at 28 rad/s they slid 16 % and 48 %.

## Determinism

`scripts/cross-build-hashes.sh all 600`: native and wasm32 agree on all 9 000 map ticks (every catalogued map, 600 ticks each). Prediction and replay of wheeled and steered robots are covered by `tests/locomotion.rs` (`a_client_predicts_a_wheeled_robot_exactly`, `a_client_predicts_a_steered_car_exactly`, `wheeled_bots_play_and_replay_on_*`) and by shooter-server's replays.

## #170's acceptance, as tested

- **Steering:** forward and reverse, left and right, centred, combined throttle, and no steering from the camera or aim: `tests/locomotion.rs` (`a_steered_car_turns_on_its_steering_servos`, `a_steered_car_backs_up_and_stands_as_a_car`) and `tests/bindings.rs` (`wheel_steering_uses_the_motors_not_the_turret_or_differential_drive`).
- **Fixed, differential and tank controls unchanged:** `tests/bindings.rs`, `tests/locomotion.rs` (`wheels_roll_a_car_along_its_heading_and_turn_it_only_differentially`, `tracks_hold_their_hull_off_the_ground_and_drive_it`).
- **Joint limits and losses:** joint limits and a custom direct binding (`a_custom_binding_steers_one_servo_within_its_limits`); energy depletion (`without_electricity_a_steered_car_neither_steers_nor_rolls`); a severed steering motor or wheel (`severed_steering_leaves_the_other_servo_or_differential_drive`).
- **Bots:** `bots_play_the_steer_car_on_the_yard`, and the playtests' Steered runs on every map.

## Captures

- `native-steer-car.mp4` and `native-rover.mp4`: the native client's scripted 12-slot match on the greybox yard (`--frames 600 --loadout …`), 10 s at 30 fps.
- `native-workshop-steer-car.jpg`: the steer-car in the Robot Workshop (`--example builder_views`), its front wheels on steering servos.
- `browser-steer-car.jpg`, `browser-rover.jpg` and `browser-workshop-steer-car.jpg`: the same in Chromium on WebGPU. The match is `scripts/capture-web.mjs`; the builder is the page opened as `?map=greybox-yard&loadout=steer-car`.

```sh
scripts/fetch-robot-kit.sh
cargo test -p shooter-sim --release --test wheel_gate -- --ignored --nocapture
scripts/cross-build-hashes.sh all 600
# For the videos, set CAPTURE_EVERY to 2 in crates/shooter-client/src/lib.rs.
cargo build --release --locked -p shooter-client --bin shooter-client --example builder_views
target/release/shooter-client --frames 600 --map greybox-yard --loadout steer-car --capture OUT/steer-car
target/release/examples/builder_views OUT/builder
scripts/build-web.sh && node scripts/capture-web.mjs OUT greybox-yard:300:browser-steer-car::steer-car greybox-yard:300:browser-rover::rover
```

**Not shown:** the lite (WebGL 2) renderer, and hardware other than the RTX 3060 Ti.
