# Shooter sounds

This is the CC0 sound set of [asset-tooling#1291](https://github.com/moritzbrantner/asset-tooling/issues/1291) for Shooter: weapons, impacts and the player robot's own movement. It replaces the generated tones in Shooter's `crates/shooter-client/src/audio.rs`. It is [`kits/sounds.ts`](sounds.ts), built as a [sound bundle](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/sound-bundles.md), which describes the recipe, the processing and the output.

- **Build:** `bun kits/sounds.ts` writes `assets/kits/sounds`, which the client reads. It needs FFmpeg but no Blender, and the recordings, which asset-tooling keeps in Git LFS under `assets/canonical/`: run `git lfs pull` in the checkout beside this repository first. The bundle is about 1.5 MB. Its manifest names it `shooter-sounds`.
- **Character:** a heavy robot with energy weapons. Falling laser zaps, sheet-metal steps and clanks, a mechanical reload, and low crunching explosions.
- **Manifest:** the cue kinds, voice limits, cooldowns, pitch jitter, priorities, spatial flags and attenuation (2 to 60 m) are the ones of the tones it replaced. Only the clips and gains differ. The client loads the `shooter-sounds.sound-manifest` entry with game-audio's `SoundManifest::from_json`; clip URLs are relative to the folder.

## Clips

The 23 cue kinds hold 45 clips. RMS is in dBFS before the cue's gain, which is in dB. Every clip peaks at about −3 dBFS.

| Cue kind | Clip | ms | RMS | Gain | Source (pack — file) |
| --- | --- | --- | --- | --- | --- |
| `weapon.energyRifle` | `weapon.energy-rifle.1` | 180 | −21.4 | −4 | Sci-Fi Sounds — laserSmall_001 |
| `weapon.energyRifle` | `weapon.energy-rifle.2` | 180 | −17.9 | −4 | Sci-Fi Sounds — laserSmall_002 |
| `weapon.energyRifle` | `weapon.energy-rifle.3` | 180 | −16.6 | −4 | Sci-Fi Sounds — laserSmall_000 |
| `weapon.railGun` | `weapon.rail-gun.1` | 476.3 | −21.0 | −2 | Sci-Fi Sounds — laserLarge_003 + Impact Sounds — impactMetal_heavy_001 |
| `weapon.railGun` | `weapon.rail-gun.2` | 463.1 | −20.2 | −2 | Sci-Fi Sounds — laserLarge_004 + Impact Sounds — impactMetal_heavy_003 |
| `weapon.railGun` | `weapon.rail-gun.3` | 480 | −20.6 | −2 | Sci-Fi Sounds — laserLarge_000 + Impact Sounds — impactMetal_heavy_001 |
| `weapon.rocketLauncher` | `weapon.rocket-launcher.1` | 550 | −19.0 | −5 | Impact Sounds — impactPunch_heavy_000 + Sci-Fi Sounds — thrusterFire_002, 300–900 ms |
| `weapon.rocketLauncher` | `weapon.rocket-launcher.2` | 550 | −18.8 | −5 | Impact Sounds — impactPunch_heavy_001 + Sci-Fi Sounds — thrusterFire_002, 2100–2700 ms |
| `weapon.grapple` | `weapon.grapple.1` | 270 | −19.0 | −7 | RPG Audio — metalLatch, 40–250 ms + RPG Audio — knifeSlice, 180–450 ms |
| `weapon.grapple` | `weapon.grapple.2` | 266.7 | −18.2 | −7 | RPG Audio — metalLatch, 40–250 ms + RPG Audio — knifeSlice2, 200–470 ms |
| `weapon.energyBlade` | `weapon.energy-blade.1` | 320 | −20.6 | −5 | RPG Sound Pack — swing + Sci-Fi Sounds — forceField_002 |
| `weapon.energyBlade` | `weapon.energy-blade.2` | 320 | −19.6 | −5 | RPG Sound Pack — swing2 (+25 ms) + Sci-Fi Sounds — forceField_000 |
| `weapon.energyBlade` | `weapon.energy-blade.3` | 320 | −18.9 | −5 | RPG Sound Pack — swing3 + Sci-Fi Sounds — forceField_004 |
| `weapon.shotgun` | `weapon.shotgun.1` | 380 | −14.4 | −2 | Sci-Fi Sounds — explosionCrunch_000 + Sci-Fi Sounds — explosionCrunch_002 + Impact Sounds — impactPunch_heavy_000 |
| `weapon.shotgun` | `weapon.shotgun.2` | 380 | −15.1 | −2 | Sci-Fi Sounds — explosionCrunch_001 + Sci-Fi Sounds — explosionCrunch_002, 250–700 ms + Impact Sounds — impactPunch_heavy_001 |
| `weapon.shotgun` | `weapon.shotgun.3` | 380 | −16.2 | −2 | Sci-Fi Sounds — explosionCrunch_003 + Sci-Fi Sounds — explosionCrunch_002, 500–950 ms + Impact Sounds — impactPunch_heavy_002 |
| `weapon.laser` | `weapon.laser.1` | 220 | −12.7 | −14 | Sci-Fi Sounds — laserRetro_002, 25–250 ms |
| `flame.ignite` | `flame.ignite.1` | 420 | −15.6 | −13 | RPG Audio — metalLatch, 40–250 ms + Catching fire (+10 ms) |
| `weapon.flamethrower` | `weapon.flamethrower.1` | 250 | −16.8 | −8 | Sci-Fi Sounds — thrusterFire_000, 300–600 ms |
| `weapon.flamethrower` | `weapon.flamethrower.2` | 250 | −18.4 | −8 | Sci-Fi Sounds — thrusterFire_000, 1700–2000 ms |
| `weapon.flamethrower` | `weapon.flamethrower.3` | 250 | −16.2 | −8 | Sci-Fi Sounds — thrusterFire_000, 3100–3400 ms |
| `blade.strike` | `blade.strike.1` | 248.2 | −21.6 | −1 | Impact Sounds — impactMetal_light_000 |
| `blade.strike` | `blade.strike.2` | 178.4 | −21.4 | −1 | Impact Sounds — impactMetal_light_002 |
| `blade.strike` | `blade.strike.3` | 260 | −18.8 | −1 | Impact Sounds — impactMetal_light_003 |
| `grapple.latch` | `grapple.latch.1` | 114.4 | −20.7 | 0 | Impact Sounds — impactMetal_heavy_002 |
| `grapple.latch` | `grapple.latch.2` | 130.9 | −21.4 | 0 | Impact Sounds — impactMetal_heavy_004 |
| `rocket.explode` | `rocket.explode.1` | 1200 | −15.8 | 0 | Sci-Fi Sounds — explosionCrunch_003 + Sci-Fi Sounds — lowFrequency_explosion_001 |
| `rocket.explode` | `rocket.explode.2` | 1200 | −14.2 | 0 | Sci-Fi Sounds — explosionCrunch_001 + Sci-Fi Sounds — lowFrequency_explosion_000 |
| `rocket.explode` | `rocket.explode.3` | 1200 | −17.8 | 0 | Sci-Fi Sounds — explosionCrunch_000 + Sci-Fi Sounds — explosionCrunch_002 + Sci-Fi Sounds — lowFrequency_explosion_001 |
| `target.hit` | `target.hit.1` | 78.4 | −20.2 | −3 | Interface Sounds — glass_005 |
| `player.hurt` | `player.hurt.1` | 280 | −18.8 | −3 | Impact Sounds — impactPlate_heavy_001 + Impact Sounds — impactMetal_medium_000 |
| `player.hurt` | `player.hurt.2` | 280 | −19.4 | −3 | Impact Sounds — impactPlate_heavy_003 + Impact Sounds — impactMetal_medium_001 |
| `player.step` | `player.step.1` | 180 | −25.7 | −3 | Impact Sounds — footstep_concrete_000 + Impact Sounds — impactPlate_light_000 |
| `player.step` | `player.step.2` | 180 | −27.7 | −3 | Impact Sounds — footstep_concrete_001 + Impact Sounds — impactPlate_light_001 |
| `player.step` | `player.step.3` | 180 | −27.6 | −3 | Impact Sounds — footstep_concrete_002 + Impact Sounds — impactPlate_light_002 |
| `player.step` | `player.step.4` | 180 | −27.3 | −3 | Impact Sounds — footstep_concrete_003 + Impact Sounds — impactPlate_light_003 |
| `player.land` | `player.land.1` | 380 | −21.7 | −2 | Sci-Fi Sounds — impactMetal_000 + Impact Sounds — impactSoft_heavy_000 |
| `player.land` | `player.land.2` | 380 | −20.7 | −2 | Sci-Fi Sounds — impactMetal_003 + Impact Sounds — impactSoft_heavy_001 |
| `shotgun.slide` | `shotgun.slide.1` | 148.2 | −14.0 | −8 | Gun reload sounds — shotguncock, 40–200 ms |
| `arm.dock` | `arm.dock.1` | 220 | −22.3 | 0 | Impact Sounds — impactPlate_medium_000 + Impact Sounds — impactMetal_heavy_002 |
| `arm.catch` | `arm.catch.1` | 120 | −21.1 | 0 | RPG Audio — metalLatch, 40–250 ms |
| `destruct.armed` | `destruct.armed.1` | 437.4 | −12.6 | −4 | Interface Sounds — maximize_009 + Interface Sounds — maximize_009 (+220 ms) |
| `destruct.cancelled` | `destruct.cancelled.1` | 170.4 | −11.5 | −12 | Interface Sounds — minimize_009 |
| `bag.store` | `bag.store.1` | 176.1 | −19.8 | −12 | Interface Sounds — drop_003 |
| `station.refill` | `station.refill.1` | 218.5 | −14.7 | −15 | Interface Sounds — maximize_008 |

The gains keep each cue near the level its generated tone has in Shooter, measured over the loudest 50 ms, but about 2 dB lower overall. That leaves the explosions loudest without a gain above 0 dB.

`weapon.laser` and `weapon.flamethrower` are one-shots that Shooter retriggers every 110 to 120 ms while the weapon is on. Their fades overlap with the next clip, so the beam shouldn't stutter. The laser has a single clip because alternating clips would make its pitch wobble. Real loops wait for [game-audio#23](https://github.com/moritzbrantner/game-audio/issues/23).

## Listening note

**Nobody has listened to these clips yet.** They were chosen and checked by waveform, spectrogram, loudness and length. The build writes them to `target/kits/sounds/review/<clip id>.wav`. Start with the ones most likely to need a swap in `kits/sounds.ts`:

- **`weapon.shotgun`** is layered from explosions and a punch, not a recorded shotgun. Does it read as a shotgun rather than a small explosion?
- **`weapon.laser` and `weapon.flamethrower`:** play each one every 120 ms. Do they pulse, and does the laser's buzz tire the ear?
- **`weapon.energyRifle`:** the three zaps differ in brightness. Do they sound like one gun?
- **`player.step`:** it plays all the time. Is it heavy enough for the robot without getting in the way?
- **`arm.dock` and `rocket.explode`** are mostly bass and may be faint on small speakers.

## Sources

Every source is CC0, free and needs no account. The members are stored in Git LFS under asset-tooling's `assets/canonical/<catalog id>/`.

| Source file | Author | Licence evidence | Catalog id |
| --- | --- | --- | --- |
| Impact Sounds — footstep_concrete_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.footstep-concrete-000-ogg` |
| Impact Sounds — footstep_concrete_001 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.footstep-concrete-001-ogg` |
| Impact Sounds — footstep_concrete_002 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.footstep-concrete-002-ogg` |
| Impact Sounds — footstep_concrete_003 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.footstep-concrete-003-ogg` |
| Impact Sounds — impactMetal_heavy_001 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-metal-heavy-001-ogg` |
| Impact Sounds — impactMetal_heavy_002 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-metal-heavy-002-ogg` |
| Impact Sounds — impactMetal_heavy_003 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-metal-heavy-003-ogg` |
| Impact Sounds — impactMetal_heavy_004 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-metal-heavy-004-ogg` |
| Impact Sounds — impactMetal_light_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-metal-light-000-ogg` |
| Impact Sounds — impactMetal_light_002 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-metal-light-002-ogg` |
| Impact Sounds — impactMetal_light_003 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-metal-light-003-ogg` |
| Impact Sounds — impactMetal_medium_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-metal-medium-000-ogg` |
| Impact Sounds — impactMetal_medium_001 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-metal-medium-001-ogg` |
| Impact Sounds — impactPlate_heavy_001 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-plate-heavy-001-ogg` |
| Impact Sounds — impactPlate_heavy_003 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-plate-heavy-003-ogg` |
| Impact Sounds — impactPlate_light_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-plate-light-000-ogg` |
| Impact Sounds — impactPlate_light_001 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-plate-light-001-ogg` |
| Impact Sounds — impactPlate_light_002 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-plate-light-002-ogg` |
| Impact Sounds — impactPlate_light_003 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-plate-light-003-ogg` |
| Impact Sounds — impactPlate_medium_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-plate-medium-000-ogg` |
| Impact Sounds — impactPunch_heavy_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-punch-heavy-000-ogg` |
| Impact Sounds — impactPunch_heavy_001 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-punch-heavy-001-ogg` |
| Impact Sounds — impactPunch_heavy_002 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-punch-heavy-002-ogg` |
| Impact Sounds — impactSoft_heavy_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-soft-heavy-000-ogg` |
| Impact Sounds — impactSoft_heavy_001 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-soft-heavy-001-ogg` |
| Interface Sounds — drop_003 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/interface-sounds) | `kenney.interface-sounds.drop-003-ogg` |
| Interface Sounds — glass_005 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/interface-sounds) | `kenney.interface-sounds.glass-005-ogg` |
| Interface Sounds — maximize_008 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/interface-sounds) | `kenney.interface-sounds.maximize-008-ogg` |
| Interface Sounds — maximize_009 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/interface-sounds) | `kenney.interface-sounds.maximize-009-ogg` |
| Interface Sounds — minimize_009 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/interface-sounds) | `kenney.interface-sounds.minimize-009-ogg` |
| RPG Audio — knifeSlice | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/rpg-audio) | `kenney.rpg-audio.knife-slice-ogg` |
| RPG Audio — knifeSlice2 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/rpg-audio) | `kenney.rpg-audio.knife-slice2-ogg` |
| RPG Audio — metalLatch | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/rpg-audio) | `kenney.rpg-audio.metal-latch-ogg` |
| Sci-Fi Sounds — explosionCrunch_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.explosion-crunch-000-ogg` |
| Sci-Fi Sounds — explosionCrunch_001 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.explosion-crunch-001-ogg` |
| Sci-Fi Sounds — explosionCrunch_002 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.explosion-crunch-002-ogg` |
| Sci-Fi Sounds — explosionCrunch_003 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.explosion-crunch-003-ogg` |
| Sci-Fi Sounds — forceField_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.force-field-000-ogg` |
| Sci-Fi Sounds — forceField_002 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.force-field-002-ogg` |
| Sci-Fi Sounds — forceField_004 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.force-field-004-ogg` |
| Sci-Fi Sounds — impactMetal_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.impact-metal-000-ogg` |
| Sci-Fi Sounds — impactMetal_003 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.impact-metal-003-ogg` |
| Sci-Fi Sounds — laserLarge_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.laser-large-000-ogg` |
| Sci-Fi Sounds — laserLarge_003 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.laser-large-003-ogg` |
| Sci-Fi Sounds — laserLarge_004 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.laser-large-004-ogg` |
| Sci-Fi Sounds — laserRetro_002 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.laser-retro-002-ogg` |
| Sci-Fi Sounds — laserSmall_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.laser-small-000-ogg` |
| Sci-Fi Sounds — laserSmall_001 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.laser-small-001-ogg` |
| Sci-Fi Sounds — laserSmall_002 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.laser-small-002-ogg` |
| Sci-Fi Sounds — lowFrequency_explosion_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.low-frequency-explosion-000-ogg` |
| Sci-Fi Sounds — lowFrequency_explosion_001 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.low-frequency-explosion-001-ogg` |
| Sci-Fi Sounds — thrusterFire_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.thruster-fire-000-ogg` |
| Sci-Fi Sounds — thrusterFire_002 | Kenney (www.kenney.nl) | [CC0-1.0](https://opengameart.org/content/sci-fi-sounds) | `kenney.sci-fi-sounds.thruster-fire-002-ogg` |
| Catching fire | themightyglider | [CC0-1.0](https://opengameart.org/content/catching-fire) | `opengameart.catching-fire-ogg` |
| RPG Sound Pack — swing | artisticdude | [CC0-1.0](https://opengameart.org/content/rpg-sound-pack) | `opengameart.rpg-sound-pack.swing-wav` |
| RPG Sound Pack — swing2 | artisticdude | [CC0-1.0](https://opengameart.org/content/rpg-sound-pack) | `opengameart.rpg-sound-pack.swing2-wav` |
| RPG Sound Pack — swing3 | artisticdude | [CC0-1.0](https://opengameart.org/content/rpg-sound-pack) | `opengameart.rpg-sound-pack.swing3-wav` |
| Gun reload sounds (shotguncock) | SpringySpringo | [CC0-1.0](https://opengameart.org/content/gun-reload-sounds) | `opengameart.shotgun-cock-wav` |

| Archive or file | SHA-256 |
| --- | --- |
| [Sci-Fi Sounds](https://opengameart.org/sites/default/files/sci-fi_sounds.zip) | `119340f351a5098ad814f78719438c0da355a9ce8a4c8a3af6a8d48aa3d49e04` |
| [Impact Sounds](https://kenney.nl/media/pages/assets/impact-sounds/87b4ddecda-1677589768/kenney_impact-sounds.zip) | `029d734af1582474edf3a694d1b0cebc97c1c152f2f39fa34d4c2bafc5de77f8` |
| [Interface Sounds](https://kenney.nl/media/pages/assets/interface-sounds/fa43c1dd4d-1677589452/kenney_interface-sounds.zip) | `f2193d072726d6758a5f7871b2dcc54dcce0d5c35c6f0a62f92549b327c81232` |
| [RPG Audio](https://kenney.nl/media/pages/assets/rpg-audio/8e99002d76-1677590336/kenney_rpg-audio.zip) | `6dbeaf8544da958d8f2adcb4a4a4b76c1ade34a05f8ab9edccd327da7375f38b` |
| [RPG Sound Pack](https://opengameart.org/sites/default/files/rpg_sound_pack.zip) | `f80754a9c04854e30c9da89d0186540ad097309d98b41387b6e83029e2601421` |
| [Gun reload sounds (shotguncock)](https://opengameart.org/sites/default/files/shotguncock_0.wav) | `33e007321ba83301c861aef573f2c40b70bc62f8f24c0164877e6dd123e24371` |
| [Catching fire](https://opengameart.org/sites/default/files/flame_0.ogg) | `c1eaafba3746374c68c30dc8b7ec895dac0e1e66064522f03340dc9b2da4a2cd` |

- **Sci-Fi Sounds** comes from Kenney's own upload to OpenGameArt, because kenney.nl refused the automated download. The archive's `License.txt` states CC0.
- **Catching fire** is themightyglider's edit of a [Freesound recording](https://freesound.org/people/qubodup/sounds/159725/) by qubodup, which is also CC0.
- **Not used:** Kenney's Digital Audio, which OpenGameArt only has as MP3; OpenGameArt's *Gunshot sounds*, whose archive holds a CC-BY 3.0 notice that contradicts the page's CC0; and *Gunshots*, whose uploader only says he found them.
