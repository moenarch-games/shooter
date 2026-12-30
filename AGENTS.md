# Agent Instructions

A sci-fi arena shooter for native (wgpu) and the browser (WebGPU or WebGL 2 on Pages), built on the owner's foundation crates. Players build a robot from parts and fight as it, online or against bots, in deathmatch or for a control point.

This file holds what applies to every task. Read the documents it links when your task touches them.

## Find your way

| You need | Look at |
| --- | --- |
| which module owns something | [docs/CRATES.md](docs/CRATES.md); search it with `rg` for the feature's word |
| what a player can do today | `README.md`, "What a player does". It is long: search it for the feature, do not read it whole |
| what the owner wants | [docs/decisions/atlas.md](docs/decisions/atlas.md) |
| a command, or what a test file covers | [docs/COMMANDS.md](docs/COMMANDS.md) |
| hosting, performance and models, replay fixtures | [docs/hosting.md](docs/hosting.md), [docs/performance.md](docs/performance.md), [docs/foundation-data.md](docs/foundation-data.md) |
| general engineering rules | `coding-tooling conventions resolve` lists them; read those that cover the change |

| Crate | Role |
| --- | --- |
| `shooter-sim` | The deterministic simulation that clients and host share: maps, movement, robots and their mechanics, weapons, damage, bots, match rules, wire format |
| `shooter-server` | The match as a game-server `GameSimulation`, the WebTransport host `shooter-server`, and `shooter-replay` |
| `shooter-client` | One client for native and `wasm32`: window, picture, sound, controls, HUD, menu, robot builder, prediction |
| `web/` | The page around the `wasm32` build |

- Follow the Atlas's Decisions. Ask the owner an open Question only when it materially changes the task.
- Describe shipped behaviour as it is until a feature lands. The robot beta (Atlas D1.i46.1, D2.i46.\*, #45) is in the game; its acceptance (#63) waits for the owner's look at it (#54).
- When a module's job changes, update its row in `docs/CRATES.md`. When a test file or script is new, add its line to `docs/COMMANDS.md`.

## Foundations

- Physics is physics-engine, used directly through `shooter_sim::physics` (Atlas D4.3): the shooter builds every character move itself. The shooter does not depend on mmorpg.
- Rendering is render-engine, input semantics are `input-bindings-core`, audio is game-audio.
- Hosting is game-server (WebTransport, sessions, snapshots). The shooter owns its rules, input queue and lag compensation in `shooter-sim`.
- Foundations are pinned by git revision in the root `Cargo.toml`. Raise a pin on purpose, not in passing.
- When a foundation lacks something, file an issue on its repository and use the off-the-shelf equivalent for that piece only (Atlas D4.1). Never fork a foundation here.

## Simulation

It is deterministic, and native and `wasm32` agree bit for bit: integer yaw and fixed-point velocities, fixed ticks at 60 Hz, no wall clock, no ambient randomness, and no platform float functions (`sin`, `atan2`, `hypot`…). Use the `libm` crate's; Clippy enforces that in `crates/shooter-sim/clippy.toml`.

## Checks

1. `scripts/fetch-robot-kit.sh` once, and after a kit's pin changes: the client and its tests read the kits.
2. Before a push: `cargo fmt --all`, and `cargo check -p <crate>` for the crates you touched.
3. See the requested thing work once. For a picture, one of the examples in `docs/COMMANDS.md` draws it offscreen.
4. A failing test, or the one you are working on, runs by name: `cargo test -p shooter-sim --test <file> --locked <name>`.
5. CI runs the rest on every pull request, and all four jobs must pass: `lint` (fmt, Clippy), `test` (the full suite), `build` (the native build, and native against `wasm32` tick by tick on every map) and `wasm`. Do not run the suite or the hash comparison here first. A new push cancels the run before it.

One issue, one branch, one pull request. Take the simplest option where a choice is open, and list it in the pull request.
