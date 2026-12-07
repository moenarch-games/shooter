# shooter#180: renderer cost on the real kit-built arenas

This is consumer evidence for [render-engine#231](https://github.com/moritzbrantner/render-engine/issues/231), repeated on the current Shooter. It is evidence, not a gate.

The setup:
- **Shooter:** main `af661ed`. Gravity is 9.84 m/s², with the pacing of #201, #203 and #204.
- **render-engine:** pinned at `ef0e9ba` (#197).
- **Kits:** as `assets/*.pin.json` name them, with the arena kit after asset-tooling#941 (#202).
- **Machine:** RTX 3060 Ti on Vulkan (NVIDIA 595.99.02), Ryzen 7 5700X. It was shared with other agents' builds (load average 8–12, the GPU 30 % busy from others), so p95 and above are noisy.
- **Not measured:** the GTX 1660 and Radeon 680M classes; nothing here is extrapolated to them.

## Native: renderer split

The run is the offscreen profile run `shooter-client --frames 600 --map <id>`: the scripted 12-slot practice match at 1280×720, with 4 sun cascades, clustered lights and GPU particles.

The split comes from render-engine's local shim [`consumer-evidence/shooter-render-stats.patch`](https://github.com/moritzbrantner/render-engine/blob/main/docs/consumer-evidence/shooter-render-stats.patch), applied without changes and not committed. Each map was run twice; the first 30 frames of each run are left out, which gives 1 140 warm frames per map. Cells are p50 / p95 / p99 in ms.

| Arena | `prepare` CPU | `encode` CPU | `submit` CPU | GPU, all passes | Whole frame p50 / p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| greybox yard | 0.13 / 0.16 / 0.18 | 0.05 / 0.08 / 0.10 | 0.35 / 0.38 / 0.58 | 0.34 / 0.36 / 0.38 | 2.06 / 2.49 |
| Assembly Works | 0.19 / 0.23 / 0.27 | 0.05 / 0.07 / 0.09 | 0.36 / 0.41 / 0.64 | 0.77 / 0.91 / 0.99 | 2.66 / 3.00 |
| Proving Cell | 0.17 / 0.22 / 0.27 | 0.04 / 0.06 / 0.08 | 0.31 / 0.38 / 0.61 | 0.70 / 0.89 / 0.94 | 2.66 / 3.09 |
| Drydock | 0.22 / 0.26 / 0.30 | 0.05 / 0.07 / 0.09 | 0.35 / 0.41 / 0.66 | 0.87 / 1.01 / 1.07 | 2.82 / 3.20 |

The renderer's CPU share (prepare, encode and submit) is 0.5–0.6 ms a frame, and its GPU time 0.3–0.9 ms. The rest of the 2.1–2.8 ms frame (about 1.4–1.9 ms) is the simulation tick with 12 articulated robots, scene building, the UI and the wait for the GPU. **The renderer is not the Shooter's bottleneck; the simulation and presentation are.** This is unchanged from render-engine#231's measurement at `569528b` (pin `dba969f`). On `ef0e9ba`, `encode` stays at render-engine main's lower cost.

GPU passes, p50 in ms:

| Arena | shadow | lit | particles | tone map | blit |
| --- | ---: | ---: | ---: | ---: | ---: |
| yard | 0.10 | 0.18 | 0.03 | 0.02 | 0.01 |
| Works | 0.27 | 0.42 | 0.03 | 0.02 | 0.01 |
| Cell | 0.16 | 0.46 | 0.03 | 0.02 | 0.01 |
| Drydock | 0.31 | 0.50 | 0.03 | 0.02 | 0.01 |

Work per warm frame (p50):

| Arena | instances (visible) | main draws | shadow draws | main triangles | shadow triangles | views | uploads |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| yard | 233 (112) | 103 | 501 | 46 k | 228 k | 5 | 148 KB |
| Works | 1 418 (920) | 110 | 510 | 142 k | 664 k | 5 | 166 KB |
| Cell | 687 (52) | 20 | 450 | 16 k | 427 k | 5 | 156 KB |
| Drydock | 2 518 (1 707) | 112 | 459 | 174 k | 743 k | 5 | 178 KB |

The per-frame uploads are the instance rows of about 123 retained-instance edits (the robots' moving parts), plus the lights and the frame uniform. Buffers grew in 6–8 of the 1 140 warm frames.

**Cold start** is the first frame. It uploads about 59 MB into the world (94–144 meshes, 20 textures and 78–85 materials: the kits and the arena) and costs `prepare` 1.0–1.6 ms, `encode` 9.9–10.4 ms (pipelines created on first use) and `submit` 0.7–1.0 ms. The pipeline warm-up behind the loading screen (#197) is not part of the offscreen run.

## Browser: WebGPU and the lite WebGL 2 renderer

The browser numbers come from the same scripted match in Chromium 1280×720 on the same GPU (`scripts/capture-web.mjs`, 600 frames). "Work" is the page's frame work (tick, scene and GPU submission); it does not include GPU time. Cells are mean / p95 in ms.

| Arena | WebGPU (render-engine) | lite (WebGL 2) |
| --- | ---: | ---: |
| greybox yard | 7.06 / 14.1 | 3.42 / 3.8 |
| Assembly Works | 3.30 / 3.7 | 6.99 / 12.0 |
| Proving Cell | 3.48 / 3.6 | 8.24 / 25.0 |
| Drydock | 5.27 / 8.3 | 5.25 / 6.9 |

**Not comparable:**
- The lite renderer draws no shadows, normal maps or MSAA and has at most 8 point lights, so it draws less than the WebGPU path (`lite-works.jpg` against `web-works.jpg`, the same frame).
- The two columns ran one after the other on a shared machine. The swings between maps (the yard's WebGPU p95, the cell's lite p95) are within that noise, not a property of either renderer.
- The browser runs carry the wasm simulation, so their work is not the native renderer split.
- The browser's GPU split is below (Browser: GPU time from timestamps), from a local shim; the client itself still has no timestamp queries (no new profiler, per #180).

## Robot Workshop: cold and warm entry

These were measured on 2026-12-07 on main `eea174f`. The Workshop is entered from the main menu three times, with Back to the menu between entries. The first entry is cold: its builder, part previews and bench are drawn for the first time. The other two are warm.

- **Native:** `--example workshop_entry` drives the app offscreen as `menu_views` does. The time is the CPU wall time of the click's frame, which includes the GPU submission but not the GPU's work.
- **Browser:** `scripts/workshop-web.mjs` times the click to the first animation frame on which the builder's readout has its sockets. Frame times there are animation-frame intervals, held at 60 Hz, so only a frame over 16.7 ms would show as a hitch.

| | Cold entry | Warm entries | Next second of frames (p50 / p95 / max) |
| --- | ---: | ---: | --- |
| Native (Vulkan) | 1.9 ms | 1.1–2.0 ms | 0.9–1.5 / 1.9–2.1 / 2.0–2.2 ms |
| Browser, WebGPU | 55 ms | 8–10 ms | 16.7 / 16.8 / 16.8 ms (no hitch) |
| Browser, lite WebGL 2 | 65 ms | 6–8 ms | 16.7 / 16.7 / 16.8 ms (no hitch) |

Entering the Workshop costs no visible stall in either client. The browser's cold entry is about 50 ms more than a warm one: a few frames' worth spent while the builder is first set up, and no frame over 16.8 ms. The opened Workshop's frame (`workshop-cold.jpg`) is pixel-identical natively and in the browser on WebGPU.

## Rapid camera turns

The profile run's staged `turn` scene (`shooter_sim::scenarios::TurnScene`) stands the standard build at the map's first spawn. The camera flicks 360° a second one way and then back, so the culled set and the shadow cascades change every frame. The `stand` scene is the same spot, still, as the comparison. Each run is 600 frames at 1280×720; each pair ran back to back on the shared machine.

| | Assembly Works, still → turning | Drydock, still → turning |
| --- | --- | --- |
| Native, frame ms p50 / p95 (two pairs) | 1.23 / 2.53 → 1.16 / 2.34; 1.19 / 2.34 → 1.21 / 2.32 | 1.19 / 2.38 → 1.41 / 2.17; 1.51 / 2.50 → 1.44 / 2.58 |
| Browser WebGPU, work ms mean / p95 | 2.72 / 6.0 → 4.96 / 9.5; 1.56 / 1.6 → 1.89 / 1.9 | 2.66 / 2.4 → 2.56 / 2.4 |
| Browser lite, work ms mean / p95 | 1.85 / 2.0 → 2.11 / 3.7 | |

Rapid turns cost nothing measurable natively. In the browser they add at most about 0.3 ms a frame in the quiet pairs; the first Works pair ran while the machine was busy.

## Browser: GPU time from timestamps

`browser-gpu-timing.patch` is a local measurement shim for the page and is not part of the client: apply it, build, measure, and revert it. It mirrors render-engine's native `shooter-render-stats.patch`. On WebGPU with `timestamp-query`, it writes render-engine's pass timestamps for every frame that has a free readback buffer. It reads them back asynchronously, since the page cannot wait on the GPU, and publishes the results on `window.shooterGpu`. `scripts/capture-web.mjs` prints them, and `SHOOTER_CAPTURE_GPU_TIMING=1` adds Chromium's `--enable-webgpu-developer-features` so the timestamps are not quantized.

The run is the same scripted 12-slot match, 600 frames at 1280×720 in Chromium on WebGPU (Dawn on Vulkan, the RTX 3060 Ti). Values are GPU ms for the whole frame (p50 / p95 / p99) and each pass's p50, for two runs in opposite map order:

| Arena | Run 1 frame | Run 2 frame | shadow | lit | particles | tone map | blit |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| greybox yard | 3.07 / 4.25 / 4.39 | 3.64 / 5.16 / 5.84 | 0.88–1.06 | 1.34–1.67 | 0.41–0.45 | 0.24–0.26 | 0.15–0.16 |
| Assembly Works | 3.18 / 4.43 / 6.22 | 3.98 / 8.76 / 9.67 | 1.00–1.39 | 1.53–2.22 | 0.23–0.26 | 0.17–0.19 | 0.11–0.12 |
| Proving Cell | 1.02 / 2.15 / 2.41 | 1.55 / 7.58 / 8.61 | 0.26–0.33 | 0.64–1.04 | 0.05 | 0.04 | 0.02 |
| Drydock | 1.12 / 2.77 / 4.33 | 3.70 / 9.81 / 13.40 | 0.41–1.15 | 0.62–1.89 | 0.04–0.22 | 0.03–0.16 | 0.02–0.11 |

**Not comparable to the native column:**
- The GPU was idling at P8 (300 MHz) and was about 35 % busy with other agents' work. The browser's light load does not raise its clocks the way the native offscreen run's back-to-back frames do. A full-screen pass like tone mapping takes 0.02–0.04 ms in some runs and 0.16–0.26 ms in others, an eightfold swing at the same work, so these are clock-bound upper values and not the renderer's cost.
- What holds across runs: the lit pass is the largest (about 60 % of the frame), then shadows (about 30 %), as natively.
- Locking the GPU clocks for a matched comparison needs root, which this machine's agents don't have.

## Reproduce

```sh
scripts/fetch-robot-kit.sh
curl -sL https://raw.githubusercontent.com/moritzbrantner/render-engine/main/docs/consumer-evidence/shooter-render-stats.patch | git apply
cargo build --release --locked -p shooter-client --bin shooter-client
SHOOTER_RENDER_STATS=drydock.csv target/release/shooter-client --frames 600 --map drydock
scripts/build-web.sh
node scripts/capture-web.mjs OUT assembly-works:600:works proving-cell:600:cell drydock:600:dock greybox-yard:600:yard
SHOOTER_CAPTURE_RENDERER=lite node scripts/capture-web.mjs OUT-lite assembly-works:600:works ...
# The Workshop's entry, native and in the browser (WebGPU, then lite).
cargo run --release --locked -p shooter-client --example workshop_entry -- OUT 3
node scripts/workshop-web.mjs OUT 3
SHOOTER_MENU_RENDERER=lite node scripts/workshop-web.mjs OUT 3
# The browser's GPU time: the local shim in, measured, out again.
git apply docs/captures/180/browser-gpu-timing.patch && scripts/build-web.sh
SHOOTER_CAPTURE_GPU_TIMING=1 node scripts/capture-web.mjs OUT greybox-yard:600:yard assembly-works:600:works proving-cell:600:cell drydock:600:dock
git apply -R docs/captures/180/browser-gpu-timing.patch
# Rapid camera turns against standing still.
target/release/shooter-client --frames 600 --map assembly-works --scene turn
target/release/shooter-client --frames 600 --map assembly-works --scene stand
node scripts/capture-web.mjs OUT assembly-works:600:works-stand:stand assembly-works:600:works-turn:turn
```

**Not done:**
- The real-frame renderer inputs are `docs/foundation-data/render-frames/` (#205); loading them in render-engine belongs to render-engine#231.
