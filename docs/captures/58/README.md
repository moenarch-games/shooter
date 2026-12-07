# shooter#58: the legged assist, walked and captured

Evidence for #58's hybrid assist (Atlas D2.i58.2, #209): legged speed scales with working legs and load, one working leg hops, and the quadrupeds walk on four. All numbers are provisional.

The captures were taken on 2026-12-07 on main `6bd4ad0` (with #208 and #209). The native client ran on an RTX 3060 Ti under Vulkan; the browser was Chromium on WebGPU on the same GPU.

## Staged walks

The profile run's new staged scenes (`--scene walk` and `--scene hop`, `?scene=…`; `shooter_sim::scenarios::WalkScene`) put the build at the map's first spawn and walk it in a circle about 13 m across, turning 40° a second. In `hop` the first leg is shot off at the start. `--loadout` / `&loadout=` pick the build; the browser's profile run now honours `&loadout=` as the native one does.

Ground speed on the greybox's staged circle, ticks 60–300 (turning keeps everyone under the 4.5 m/s straight-line walk):

| Build (legs, mass) | Speed | Against the standard |
| --- | --- | --- |
| standard (biped) | 3.5 m/s | — |
| standard, one leg shot off | 0.9 m/s (hopping) | 26 % |
| warden (biped, 283 kg) | 2.9 m/s | 81 % |
| brawler (biped, 259 kg) | 3.2 m/s | 89 % |
| stalker (quadruped preset) | 3.8 m/s | 107 % |
| robo-dog (quadruped fixture) | 3.9 m/s | 110 % |

In a straight line the loaded bipeds walk at about 71 % (warden) and 77 % (brawler) of 4.5 m/s (`player::LEG_CAPACITY_KG`, 100 kg a leg; D2.i58.2). The test `tests/moves.rs::the_staged_walk_circles_and_the_lame_one_hops` checks that the whole walk circles and the lame one hops at 2–8 m in 5 s.

## Captures

- `native-walk-standard.mp4`, `native-hop-standard.mp4`, `native-walk-warden.mp4`, `native-walk-stalker.mp4` and `native-walk-robo-dog.mp4`: the native client on the greybox, 10 s at 30 fps from behind. The hop shows the lost leg lying where it came off.
- `native-gallery-loadouts.jpg`: the side view of the presets and fixtures (`robot_gallery`). The stalker and the robo-dog stand on four legs under a horizontal body.
- `native-gallery-poses.jpg`: the standard build as the simulation poses it, including standing on one leg and lying on its chassis without legs.
- `browser-hop.jpg`, `browser-warden.jpg`, `browser-stalker.jpg` and `browser-robo-dog.jpg`: the same scenes in Chromium on WebGPU (`scripts/capture-web.mjs`), each the run's last frame.

```sh
scripts/fetch-robot-kit.sh
# For the videos, set CAPTURE_EVERY to 2 in crates/shooter-client/src/lib.rs (the default 30 gives stills).
cargo build --release --locked -p shooter-client --bin shooter-client --example robot_gallery
target/release/shooter-client --frames 600 --map greybox --scene hop --loadout standard --capture OUT/hop
target/release/shooter-client --frames 600 --map greybox --scene walk --loadout warden --capture OUT/warden
ffmpeg -framerate 30 -pattern_type glob -i 'OUT/hop/frame-*.ppm' -vf scale=960:-2 -c:v libx264 -pix_fmt yuv420p -crf 30 hop.mp4
target/release/examples/robot_gallery OUT/gallery
scripts/build-web.sh && node scripts/capture-web.mjs OUT greybox:300:browser-hop:hop greybox:300:browser-warden:walk:warden greybox:150:browser-stalker:walk:stalker greybox:150:browser-robo-dog:walk:robo-dog
```

**Not shown:**
- The lite (WebGL 2) renderer was not captured.
- The chase camera follows from behind, so the in-match runs show the quadrupeds end-on; the gallery shows them from the side.
- Wheeled and tracked driving: #170's measurements (`tests/wheel_gate.rs`) and its traction control (#214).
