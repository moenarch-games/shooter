// The CC0 shooter sound set (asset-tooling#1291, kits/sounds.md): its cue list and catalog provenance, and (with hydrated LFS
// members and FFmpeg) the real build, its bundle and its game-audio manifest.
import test from "node:test";
import assert from "node:assert/strict";
import { SHOOTER_SOUNDS } from "../sounds.ts";
import { assertBundleBuild, assertRecipeCatalog, buildSkipReason } from "../../../asset-tooling/test/sound-bundle-checks.ts";

test("the recipe gives every cue kind Shooter plays CC0, pinned, LFS-stored clips", () => {
  assert.deepEqual(Object.fromEntries(SHOOTER_SOUNDS.cues.map((cue) => [cue.kind, cue.clips.length])), {
    "weapon.energyRifle": 3, "weapon.railGun": 3, "weapon.rocketLauncher": 2, "weapon.grapple": 2, "weapon.energyBlade": 3, "weapon.shotgun": 3,
    "weapon.laser": 1, "flame.ignite": 1, "weapon.flamethrower": 3, "blade.strike": 3, "grapple.latch": 2, "rocket.explode": 3, "target.hit": 1,
    "player.hurt": 2, "player.step": 4, "player.land": 2, "shotgun.slide": 1, "arm.dock": 1, "arm.catch": 1, "destruct.armed": 1,
    "destruct.cancelled": 1, "bag.store": 1, "station.refill": 1,
  });
  assertRecipeCatalog(SHOOTER_SOUNDS);
});

test("the build packs a verified, deterministic audio-wav-v1 bundle with a game-audio SoundManifest", {
  skip: await buildSkipReason(SHOOTER_SOUNDS), timeout: 120_000,
}, async () => {
  const { descriptor } = await assertBundleBuild(SHOOTER_SOUNDS);
  const cue = (kind: string) => descriptor.cues.find((entry) => entry.kind === kind)!;
  // The beams are retriggered: each clip outlasts the cooldown, and its fade-out is long enough to cross over.
  for (const beam of [cue("weapon.laser"), cue("weapon.flamethrower")]) for (const clip of beam.clips) {
    assert.ok(clip.durationMs > beam.cooldownMs);
    assert.ok((clip.processing.fade.fadeOutFrames / descriptor.format.sampleRate) * 1000 >= 100);
  }
});
