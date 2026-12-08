# shooter#74: Settings → Controls

The rebindable controls (Atlas D2.i74.2), drawn offscreen by `cargo run -p shooter-client --release --example menu_views -- DIR` (native, Vulkan) on 2026-12-08:

- `settings.jpg`: Settings with the new Controls row.
- `controls-waiting.jpg`: the salvage clicked, waiting for its new key.
- `controls.jpg`: the salvage on H after pressing it.

## In a real browser (2026-12-08)

`node scripts/menu-web.mjs OUT` after `scripts/build-web.sh`, headless Chromium on WebGPU (NVIDIA
Ampere, Vulkan), with a local host (`shooter-server` on 127.0.0.1:4433, a development
certificate) given by `SHOOTER_MENU_CONNECT` / `SHOOTER_MENU_CERTHASH`: all 148 checks passed
(`browser-checks.txt`). `SHOOTER_MENU_ONLY=controls` runs only the controls checks.

- `browser-hosted-match.jpg`, `browser-hosted-rejoined.jpg`: the hosted match joined, left and
  joined again; in the rejoined match a click locks the pointer, precision aim zooms and the
  all-guns group fires.
- `browser-controls-rebound.jpg`: Settings → Controls with jump on J and precision aim on Z.
- `browser-match-rebound-aim.jpg`: a practice match on the warden, Z held: zoomed, the roof
  turret tracking (the input sent carries the track word); J jumped and Space did not.
- `browser-match-resized.jpg`: after a resize to 960 × 600 the drawn size follows, the pointer
  stays locked and Z still tracks; Escape frees it, Leave, and a second match plays J and Z again.
- `browser-touch-aim.jpg`, `browser-touch-all.jpg`: an emulated phone (844 × 390, touch): AIM
  toggles precision aim and tracking on and off; ALL held fires every gun.
