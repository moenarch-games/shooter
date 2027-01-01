// The CC0 sound set for Shooter (asset-tooling#1291, kits/sounds.md), as a sound bundle recipe
// (asset-tooling's docs/sound-bundles.md):
//   bun kits/sounds.ts
// The cue kinds, voice limits, cooldowns, pitch jitter and attenuation are those of the generated tones it replaces
// (crates/shooter-client/src/audio.rs). The set is a heavy robot with energy weapons: laser zaps, sheet-metal steps and clanks, and low
// crunching explosions.
import path from "node:path";
import { runGameKit } from "asset-tooling/game-kit.ts";
import { buildSoundBundle } from "asset-tooling/sound-bundle-build.ts";
import {
  archiveMember, kenneyImpact as impact, kenneyInterface as ui, kenneyRpg as rpg, kenneySciFi as sciFi, oneShot as one, SOUND_RULES,
  type SoundBundleRecipe, type SoundLayer, type SoundSource,
} from "asset-tooling/sound-bundle.ts";

const artisticdude = (name: string) => archiveMember("opengameart.rpg-sound-pack", `RPG Sound Pack/battle/${name}.wav`);

const S = {
  zap0: sciFi("laserSmall_000"), zap1: sciFi("laserSmall_001"), zap2: sciFi("laserSmall_002"),
  cannon0: sciFi("laserLarge_000"), cannon3: sciFi("laserLarge_003"), cannon4: sciFi("laserLarge_004"),
  beam: sciFi("laserRetro_002"), thruster: sciFi("thrusterFire_000"), thrusterBright: sciFi("thrusterFire_002"),
  crunch0: sciFi("explosionCrunch_000"), crunch1: sciFi("explosionCrunch_001"), crunch2: sciFi("explosionCrunch_002"), crunch3: sciFi("explosionCrunch_003"),
  lowBoom0: sciFi("lowFrequency_explosion_000"), lowBoom1: sciFi("lowFrequency_explosion_001"),
  hum0: sciFi("forceField_000"), hum2: sciFi("forceField_002"), hum4: sciFi("forceField_004"),
  hull0: sciFi("impactMetal_000"), hull3: sciFi("impactMetal_003"),
  metalHeavy1: impact("impactMetal_heavy_001"), metalHeavy2: impact("impactMetal_heavy_002"), metalHeavy3: impact("impactMetal_heavy_003"), metalHeavy4: impact("impactMetal_heavy_004"),
  metalMedium0: impact("impactMetal_medium_000"), metalMedium1: impact("impactMetal_medium_001"),
  metalLight0: impact("impactMetal_light_000"), metalLight2: impact("impactMetal_light_002"), metalLight3: impact("impactMetal_light_003"),
  plateHeavy1: impact("impactPlate_heavy_001"), plateHeavy3: impact("impactPlate_heavy_003"), plateMedium0: impact("impactPlate_medium_000"),
  plateLight0: impact("impactPlate_light_000"), plateLight1: impact("impactPlate_light_001"), plateLight2: impact("impactPlate_light_002"), plateLight3: impact("impactPlate_light_003"),
  punchHeavy0: impact("impactPunch_heavy_000"), punchHeavy1: impact("impactPunch_heavy_001"), punchHeavy2: impact("impactPunch_heavy_002"),
  softHeavy0: impact("impactSoft_heavy_000"), softHeavy1: impact("impactSoft_heavy_001"),
  step0: impact("footstep_concrete_000"), step1: impact("footstep_concrete_001"), step2: impact("footstep_concrete_002"), step3: impact("footstep_concrete_003"),
  latch: rpg("metalLatch"), slice1: rpg("knifeSlice"), slice2: rpg("knifeSlice2"),
  glass5: ui("glass_005"), drop3: ui("drop_003"), rise: ui("maximize_009"), fall: ui("minimize_009"), softRise: ui("maximize_008"),
  swing1: artisticdude("swing"), swing2: artisticdude("swing2"), swing3: artisticdude("swing3"),
  shotgunCock: { id: "opengameart.shotgun-cock-wav", path: "shotguncock_0.wav" },
  catchingFire: { id: "opengameart.catching-fire-ogg", path: "flame_0.ogg" },
} satisfies Record<string, SoundSource>;

/** The latch without the 40 ms of faint handling noise before its snap, which would make every use of it late. */
const LATCH_SNAP: SoundLayer = { source: S.latch, regionMs: [40, 250] };

const effects = { bus: "effects" as const, priority: 50, cooldownMs: 0, pitchJitter: 0 };
const world = { ...effects, spatial: true }, own = { ...effects, spatial: false };

export const SHOOTER_SOUNDS: SoundBundleRecipe = {
  release: "shooter-sounds",
  recipeSource: "kits/sounds.ts", recipeRoot: path.join(import.meta.dirname, ".."),
  descriptorSchema: "sound-bundle-descriptor-v1",
  rules: { ...SOUND_RULES, cutFadeOutMs: 80 },
  attenuation: { minDistance: 2, maxDistance: 60 },
  origins: [
    "kenney.sci-fi-sounds", "kenney.impact-sounds", "kenney.interface-sounds", "kenney.rpg-audio",
    "opengameart.rpg-sound-pack", "opengameart.shotgun-cock-wav", "opengameart.catching-fire-ogg",
  ],
  // Every clip peaks at −3 dBFS, so `gainDb` sets the mix. It keeps each cue near the level its generated tone has in
  // Shooter today, about 2 dB lower overall so that explosions stay the loudest without a gain above 0.
  cues: [
    {
      kind: "weapon.energyRifle", event: "the energy rifle fired", sound: "short falling laser zap", ...world,
      maxVoices: 4, pitchJitter: 0.05, gainDb: -4, durationMs: [80, 180],
      clips: [one("weapon.energy-rifle.1", S.zap1), one("weapon.energy-rifle.2", S.zap2), one("weapon.energy-rifle.3", S.zap0)],
    },
    {
      kind: "weapon.railGun", event: "the rail gun fired", sound: "metallic crack and a large falling laser", ...world,
      maxVoices: 2, gainDb: -2, durationMs: [250, 480],
      clips: [
        { id: "weapon.rail-gun.1", layers: [{ source: S.cannon3, gain: [3, 4] }, { source: S.metalHeavy1, gain: [1, 2] }] },
        { id: "weapon.rail-gun.2", layers: [{ source: S.cannon4, gain: [3, 4] }, { source: S.metalHeavy3, gain: [1, 2] }] },
        { id: "weapon.rail-gun.3", layers: [{ source: S.cannon0, gain: [3, 4] }, { source: S.metalHeavy1, gain: [1, 2] }] },
      ],
    },
    {
      kind: "weapon.rocketLauncher", event: "the rocket launcher fired", sound: "tube thump and a departing thruster", ...world,
      maxVoices: 2, gainDb: -5, durationMs: [250, 550], fades: { cutFadeOutMs: 400 },
      clips: [
        { id: "weapon.rocket-launcher.1", layers: [{ source: S.punchHeavy0, gain: [3, 4] }, { source: S.thrusterBright, regionMs: [300, 900] }] },
        { id: "weapon.rocket-launcher.2", layers: [{ source: S.punchHeavy1, gain: [3, 4] }, { source: S.thrusterBright, regionMs: [2100, 2700] }] },
      ],
    },
    {
      kind: "weapon.grapple", event: "the grapple fired", sound: "latch release and a hissing cable", ...world,
      maxVoices: 2, gainDb: -7, durationMs: [150, 280],
      clips: [
        { id: "weapon.grapple.1", layers: [{ ...LATCH_SNAP, gain: [1, 2] }, { source: S.slice1, regionMs: [180, 450], gain: [3, 4] }] },
        { id: "weapon.grapple.2", layers: [{ ...LATCH_SNAP, gain: [1, 2] }, { source: S.slice2, regionMs: [200, 470], gain: [3, 4] }] },
      ],
    },
    {
      kind: "weapon.energyBlade", event: "the energy blade swung", sound: "whoosh with an electric hum", ...world,
      maxVoices: 3, pitchJitter: 0.1, gainDb: -5, durationMs: [120, 320], fades: { cutFadeOutMs: 160 },
      clips: [
        { id: "weapon.energy-blade.1", layers: [{ source: S.swing1 }, { source: S.hum2, gain: [1, 4] }] },
        { id: "weapon.energy-blade.2", layers: [{ source: S.swing2, offsetMs: 25 }, { source: S.hum0, gain: [1, 4] }] },
        { id: "weapon.energy-blade.3", layers: [{ source: S.swing3 }, { source: S.hum4, gain: [1, 4] }] },
      ],
    },
    {
      kind: "weapon.shotgun", event: "the shotgun or pump gun fired", sound: "short crunching blast", ...world,
      maxVoices: 2, pitchJitter: 0.05, gainDb: -2, durationMs: [150, 380], fades: { cutFadeOutMs: 300 },
      clips: [
        { id: "weapon.shotgun.1", layers: [{ source: S.crunch0, gain: [1, 2] }, { source: S.crunch2, gain: [1, 2] }, { source: S.punchHeavy0, gain: [1, 2] }] },
        { id: "weapon.shotgun.2", layers: [{ source: S.crunch1, gain: [1, 2] }, { source: S.crunch2, regionMs: [250, 700], gain: [1, 2] }, { source: S.punchHeavy1, gain: [1, 2] }] },
        { id: "weapon.shotgun.3", layers: [{ source: S.crunch3, gain: [1, 2] }, { source: S.crunch2, regionMs: [500, 950], gain: [1, 2] }, { source: S.punchHeavy2, gain: [1, 2] }] },
      ],
    },
    {
      // Shooter retriggers this every 110 ms: the fades cross over, and one clip keeps the beam's pitch steady.
      kind: "weapon.laser", event: "the laser beam is on (retriggered)", sound: "steady electric buzz", ...world,
      maxVoices: 2, cooldownMs: 110, gainDb: -14, durationMs: [130, 220], fades: { fadeInMs: 20, fadeOutMs: 110, cutFadeOutMs: 110 },
      clips: [{ id: "weapon.laser.1", layers: [{ source: S.beam, regionMs: [25, 250] }] }],
    },
    {
      kind: "flame.ignite", event: "the flamethrower caught fire", sound: "igniter click and a catching flame", ...world,
      maxVoices: 2, cooldownMs: 300, gainDb: -13, durationMs: [150, 420],
      clips: [{ id: "flame.ignite.1", layers: [{ ...LATCH_SNAP, gain: [1, 2] }, { source: S.catchingFire, offsetMs: 10, gain: [3, 4] }] }],
    },
    {
      // Retriggered every 120 ms, like the laser.
      kind: "weapon.flamethrower", event: "the flamethrower or acid sprayer is on (retriggered)", sound: "roaring jet", ...world,
      maxVoices: 2, cooldownMs: 120, pitchJitter: 0.1, gainDb: -8, durationMs: [140, 250], fades: { fadeInMs: 20, cutFadeOutMs: 120 },
      clips: [
        { id: "weapon.flamethrower.1", layers: [{ source: S.thruster, regionMs: [300, 600] }] },
        { id: "weapon.flamethrower.2", layers: [{ source: S.thruster, regionMs: [1700, 2000] }] },
        { id: "weapon.flamethrower.3", layers: [{ source: S.thruster, regionMs: [3100, 3400] }] },
      ],
    },
    {
      kind: "blade.strike", event: "the energy blade struck something", sound: "bright ringing clang", ...world,
      maxVoices: 3, pitchJitter: 0.06, gainDb: -1, durationMs: [70, 260],
      clips: [one("blade.strike.1", S.metalLight0), one("blade.strike.2", S.metalLight2), one("blade.strike.3", S.metalLight3)],
    },
    {
      kind: "grapple.latch", event: "the grapple hook took hold", sound: "hard metal clunk", ...world,
      maxVoices: 2, gainDb: 0, durationMs: [40, 140],
      clips: [one("grapple.latch.1", S.metalHeavy2), one("grapple.latch.2", S.metalHeavy4)],
    },
    {
      kind: "rocket.explode", event: "a rocket or a self-destruct exploded", sound: "deep crunching explosion", ...world,
      priority: 70, maxVoices: 4, pitchJitter: 0.08, gainDb: 0, durationMs: [450, 1200], fades: { cutFadeOutMs: 900 },
      clips: [
        { id: "rocket.explode.1", layers: [{ source: S.crunch3, gain: [2, 3] }, { source: S.lowBoom1, gain: [1, 2] }] },
        { id: "rocket.explode.2", layers: [{ source: S.crunch1, gain: [2, 3] }, { source: S.lowBoom0, gain: [1, 2] }] },
        { id: "rocket.explode.3", layers: [{ source: S.crunch0, gain: [2, 3] }, { source: S.crunch2, gain: [1, 3] }, { source: S.lowBoom1, gain: [1, 2] }] },
      ],
    },
    {
      kind: "target.hit", event: "the player's shot hit", sound: "tiny glassy tick", ...own,
      maxVoices: 2, cooldownMs: 30, gainDb: -3, durationMs: [30, 80],
      clips: [one("target.hit.1", S.glass5)],
    },
    {
      kind: "player.hurt", event: "the player was hit", sound: "dull blow on armour plate", ...own,
      maxVoices: 1, cooldownMs: 80, gainDb: -3, durationMs: [100, 280],
      clips: [
        { id: "player.hurt.1", layers: [{ source: S.plateHeavy1, gain: [2, 3] }, { source: S.metalMedium0, gain: [1, 3] }] },
        { id: "player.hurt.2", layers: [{ source: S.plateHeavy3, gain: [2, 3] }, { source: S.metalMedium1, gain: [1, 3] }] },
      ],
    },
    {
      kind: "player.step", event: "the player's robot took a step", sound: "metal foot on a hard floor", ...own,
      maxVoices: 2, pitchJitter: 0.12, gainDb: -3, durationMs: [50, 180],
      clips: [
        { id: "player.step.1", layers: [{ source: S.step0, gain: [2, 3] }, { source: S.plateLight0, gain: [1, 3] }] },
        { id: "player.step.2", layers: [{ source: S.step1, gain: [2, 3] }, { source: S.plateLight1, gain: [1, 3] }] },
        { id: "player.step.3", layers: [{ source: S.step2, gain: [2, 3] }, { source: S.plateLight2, gain: [1, 3] }] },
        { id: "player.step.4", layers: [{ source: S.step3, gain: [2, 3] }, { source: S.plateLight3, gain: [1, 3] }] },
      ],
    },
    {
      kind: "player.land", event: "the player's robot landed", sound: "heavy hull thud", ...own,
      maxVoices: 1, cooldownMs: 150, gainDb: -2, durationMs: [100, 380],
      clips: [
        { id: "player.land.1", layers: [{ source: S.hull0, gain: [2, 3] }, { source: S.softHeavy0, gain: [1, 2] }] },
        { id: "player.land.2", layers: [{ source: S.hull3, gain: [2, 3] }, { source: S.softHeavy1, gain: [1, 2] }] },
      ],
    },
    {
      kind: "shotgun.slide", event: "the shotgun opened, or took a shell", sound: "first stroke of a shotgun rack", ...own,
      maxVoices: 1, cooldownMs: 50, gainDb: -8, durationMs: [60, 170],
      clips: [{ id: "shotgun.slide.1", layers: [{ source: S.shotgunCock, regionMs: [40, 200] }] }],
    },
    {
      kind: "arm.dock", event: "the arm reached the magazine socket", sound: "low plate-on-plate contact", ...own,
      maxVoices: 1, cooldownMs: 45, gainDb: 0, durationMs: [80, 220],
      clips: [{ id: "arm.dock.1", layers: [{ source: S.plateMedium0, gain: [2, 3] }, { source: S.metalHeavy2, gain: [1, 3] }] }],
    },
    {
      kind: "arm.catch", event: "the magazine or shells locked", sound: "sharp latch snap", ...own,
      maxVoices: 1, cooldownMs: 45, gainDb: 0, durationMs: [40, 120],
      clips: [{ id: "arm.catch.1", layers: [LATCH_SNAP] }],
    },
    {
      kind: "destruct.armed", event: "a self-destruct was armed", sound: "two rising beeps", ...world,
      priority: 80, maxVoices: 2, gainDb: -4, durationMs: [160, 460],
      clips: [{ id: "destruct.armed.1", layers: [{ source: S.rise }, { source: S.rise, offsetMs: 220 }] }],
    },
    {
      kind: "destruct.cancelled", event: "the player's self-destruct was cancelled", sound: "one falling beep", ...own,
      maxVoices: 1, gainDb: -12, durationMs: [100, 220],
      clips: [one("destruct.cancelled.1", S.fall)],
    },
    {
      kind: "bag.store", event: "salvage went into the bag", sound: "soft hollow pop", ...own,
      maxVoices: 1, cooldownMs: 90, gainDb: -12, durationMs: [50, 180],
      clips: [one("bag.store.1", S.drop3)],
    },
    {
      kind: "station.refill", event: "a resupply station serves the player (retriggered)", sound: "soft rising hum", ...own,
      maxVoices: 1, cooldownMs: 300, gainDb: -15, durationMs: [70, 220],
      clips: [one("station.refill.1", S.softRise)],
    },
  ],
};

if (import.meta.main) await runGameKit({ repository: path.join(import.meta.dirname, ".."), name: "sounds", build: (options) => buildSoundBundle(SHOOTER_SOUNDS, options) });
