//! The recorded sounds (release `shooter-sounds`, `scripts/fetch-robot-kit.sh` puts it in
//! `target/sound-kit`): every cue Shooter plays has recorded clips, each a playable file with a
//! generated tone behind it, and the Credits page names every pack they come from.

use game_audio::{ClipId, ClipSource};
use serde_json::Value as Json;
use shooter_client::audio::tones;
use shooter_client::sound_kit::{Catalog, directory, read};

#[test]
fn every_cue_plays_the_pinned_clips_with_its_tone_behind_them() {
    let tones = tones();
    let catalog = Catalog::with_clips(tones.clone(), read().unwrap());
    catalog.manifest.validate().unwrap();
    assert_eq!(catalog.manifest.attenuation, tones.attenuation);
    let clips = &catalog.manifest.clips[catalog.tones..];
    for cue in &catalog.manifest.cues {
        for id in &cue.clips {
            let index = clips.iter().position(|clip| clip.id == *id);
            let index = index.unwrap_or_else(|| panic!("{}: {id} is no recorded clip", cue.kind));
            let clip = ClipId(u32::try_from(catalog.tones + index).unwrap());
            let tone = catalog.stand_in(&tones, clip);
            assert!(matches!(tone, Some(ClipSource::Tone(_))), "{id}");
        }
    }
    for clip in clips {
        let ClipSource::Url(path) = &clip.source else {
            panic!("{} is no file", clip.id);
        };
        // Mono PCM 16, the fixed layout of asset-tooling's sound bundles.
        let wav = std::fs::read(directory().join(path)).unwrap();
        assert_eq!((&wav[..4], &wav[8..12]), (&b"RIFF"[..], &b"WAVE"[..]));
        let loudest = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|sample| i16::from_le_bytes(*sample).unsigned_abs())
            .max()
            .unwrap();
        assert!(loudest > 10_000, "{} peaks at {loudest}", clip.id);
    }
    // The guns that repeat fastest do not repeat one recording.
    for kind in ["weapon.energyRifle", "weapon.shotgun", "player.step"] {
        let cue = catalog.manifest.cues.iter().find(|cue| cue.kind == kind);
        assert!(cue.unwrap().clips.len() >= 3, "{kind}");
    }
}

#[test]
fn the_credits_page_names_every_pack() {
    let file = |path: &str| -> Json {
        serde_json::from_slice(&std::fs::read(directory().join(path)).unwrap()).unwrap()
    };
    let bundle = file("manifest.json");
    let entry = bundle["assets"].as_array().unwrap().iter();
    let mut entry = entry.filter(|asset| asset["key"] == "shooter-sounds.descriptor");
    let descriptor = file(entry.next().unwrap()["path"].as_str().unwrap());
    let packs = descriptor["archives"].as_array().unwrap();
    let named: Vec<_> = packs
        .iter()
        .map(|pack| {
            assert_eq!(pack["license"], "CC0-1.0");
            (
                pack["title"].as_str().unwrap(),
                pack["author"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(named, shooter_client::menu::SOUND_CREDITS);
}
