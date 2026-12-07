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
- A browser GPU split would need timestamp queries in the page, which the Shooter does not have (no new profiler, per #180).

## Reproduce

```sh
scripts/fetch-robot-kit.sh
curl -sL https://raw.githubusercontent.com/moritzbrantner/render-engine/main/docs/consumer-evidence/shooter-render-stats.patch | git apply
cargo build --release --locked -p shooter-client --bin shooter-client
SHOOTER_RENDER_STATS=drydock.csv target/release/shooter-client --frames 600 --map drydock
scripts/build-web.sh
node scripts/capture-web.mjs OUT assembly-works:600:works proving-cell:600:cell drydock:600:dock greybox-yard:600:yard
SHOOTER_CAPTURE_RENDERER=lite node scripts/capture-web.mjs OUT-lite assembly-works:600:works ...
```

**Not done:**
- Robot Workshop cold and warm entry, and rapid camera turns: the profile run has no scripted Workshop or turn scene.
- GPU timing in the browser.
- The real-frame renderer inputs are `docs/foundation-data/render-frames/` (#205); loading them in render-engine belongs to render-engine#231.
