# shooter#133: deliberate pacing, measured and captured

Evidence for #133's first slices: legged pacing (#203), the aim cap (#208), and #58's legged assist on the 9.84 m/s² baseline (#201, #209). All numbers are provisional (Atlas D2.i123.7, D2.i58.1, D2.i58.2).

The captures were taken on 2026-12-07 on main `af661ed` with #208 and #209 merged in locally. The host was an RTX 3060 Ti on Vulkan; the browser was Chromium on WebGPU with the same GPU.

## Movement and aim, before → after

| | before (main before #201) | after |
| --- | --- | --- |
| Gravity | 18 m/s² | 9.84 m/s² |
| Legged walk / sprint / slide | 7.2 / 10.5 / 15 m/s | 4.5 / 6 / 9 m/s |
| Legged walk when overloaded (100 kg a leg) | not slowed | warden ~71 %, brawler ~77 %, never under 50 % |
| One working leg | walks at half speed | hops, about 0.9 m/s |
| Jump / thruster jump | 6 / 9 m/s (1.0 / 2.25 m) | 4.5 / 6.75 m/s (1.03 / 2.3 m) |
| Legged chassis turn toward the aim | at most 16 rad/s (half turn 0.2 s) | at most 6 rad/s (half turn ~0.5 s) |
| Grapple reel | 45 m/s², up to 24 m/s | 2.5 g, up to 17.7 m/s |
| Wheeled (interceptor/rover), from rest | 3.6 m/s top; 90° turn on the spot in ~0.9 s* | 3.6 m/s top, 80 % in 1.25–1.5 s; 90° turn in ~2 s; 1.7 m radius at speed |
| Tracked (bulwark/mini-tank) | 3.5 m/s top | 3.5 m/s top, 80 % in 1.0–1.25 s; 90° in 0.7 s |

\*Measured at 9.84 m/s² with the old 60 N·m wheels. Under #201 alone (33 N·m on a 1.5 tyre) the wheeled presets could not turn on the spot at all; #204 fixed that.

## Legged playtests (five seeds, 120 s each)

| Map, fighters | Kills: #201 → #203 → #208 | Respawns hit within 2 s: #203 → #208 |
| --- | --- | --- |
| Assembly Works, 4 / 12 | 46 / 238 → 46 / 245 → 47 / 226 | 1 / 30 → 0 / 22 |
| Drydock, 8 / 12 | 129 / 246 → 118 / 253 → 131 / 242 | 7 / 21 → 8 / 23 |
| Proving Cell, 2 / 6 | 10 / 91 → 9 / 101 → 5 / 75 | 0 / 11 → 0 / 5 |

There were no spawn deaths and no strandings on legs in any run. First contact medians stay at 1.7–5.8 s.

## Captures

- `native-works-match.mp4` and `native-drydock-match.mp4`: the native client's scripted 12-slot practice match (`--frames 600`), 10 s at 30 fps.
- `native-works-grapple-swing.mp4`: the staged grapple up the Works' crane tower (`--scene swing`).
- `native-aim-normal.jpg`, `native-aim-precision.jpg` and `native-aim-turret-tracking.jpg`: precision aim (`precision_views`).
- `browser-works.jpg`, `browser-cell.jpg`, `browser-dock.jpg` and `browser-swing.jpg`: the same runs in Chromium on WebGPU (`scripts/capture-web.mjs`), each the run's last frame.

```sh
scripts/fetch-robot-kit.sh
cargo build --release --locked -p shooter-client --bin shooter-client --example precision_views
# For the videos, set CAPTURE_EVERY to 2 in crates/shooter-client/src/lib.rs (the default 30 gives stills).
target/release/shooter-client --frames 600 --map assembly-works --capture OUT/works
target/release/shooter-client --frames 360 --map assembly-works --scene swing --capture OUT/swing
target/release/shooter-client --frames 600 --map drydock --capture OUT/dock
ffmpeg -framerate 30 -pattern_type glob -i 'OUT/works/frame-*.ppm' -vf scale=960:-2 -c:v libx264 -pix_fmt yuv420p -crf 30 works.mp4
target/release/examples/precision_views OUT/precision
scripts/build-web.sh && node scripts/capture-web.mjs OUT assembly-works:300:browser-works proving-cell:300:browser-cell drydock:300:browser-dock assembly-works:240:browser-swing:swing
```

**Not shown:**
- The lite (WebGL 2) renderer was not captured.
- The one-leg hop and overloaded walks only appear when a bot loses a leg in the matches; no staged scene exists for them.
- Weapon handling waits on Q2.i133.1 (#133).
