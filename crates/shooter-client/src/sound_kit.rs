//! The recorded CC0 clips: asset-tooling's `shooter-sounds` release (shooter#357), pinned like the
//! drawn kits (`assets/sound-kit.pin.json`) and fetched with them by `scripts/fetch-robot-kit.sh`.
//! The native client reads `target/sound-kit` (or `$SHOOTER_SOUND_KIT`); the browser fetches
//! `sound-kit/kit.tar` beside the page in one request.
//!
//! The release holds its own game-audio manifest. [`Catalog::with_clips`] puts its clips on
//! Shooter's cues, each keeping its generated tone for a clip that does not load.

use crate::robots::kit::sha256;
use game_audio::{ClipId, ClipSource, SoundManifest};
use serde_json::Value as Json;

const PIN: &str = include_str!("../../../assets/sound-kit.pin.json");

fn pinned(field: &str) -> String {
    let pin: Json = serde_json::from_str(PIN).expect("the sound kit's pin is JSON");
    pin[field].as_str().expect("a pin field").to_owned()
}

/// The release's sound manifest, from its bundle manifest `bundle` and the bundle files `read`
/// returns. Clip URLs are bundle paths.
fn sounds(
    bundle: &[u8],
    read: impl FnOnce(&str) -> Result<Vec<u8>, String>,
) -> Result<SoundManifest, String> {
    let checked = |name: &str, bytes: &[u8], pin: &str| {
        let hash = sha256(bytes);
        if hash == pin {
            Ok(())
        } else {
            Err(format!(
                "sound kit: {name} has SHA-256 {hash}, pinned {pin} (refetch with scripts/fetch-robot-kit.sh)"
            ))
        }
    };
    checked("manifest.json", bundle, &pinned("manifestSha256"))?;
    let bundle: Json =
        serde_json::from_slice(bundle).map_err(|error| format!("sound kit: manifest: {error}"))?;
    let entry = bundle["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|asset| asset["key"] == "shooter-sounds.sound-manifest")
        .ok_or("sound kit: the bundle has no sound manifest")?;
    let (Some(path), Some(hash)) = (entry["path"].as_str(), entry["source"]["sha256"].as_str())
    else {
        return Err("sound kit: the sound manifest's entry is malformed".into());
    };
    let bytes = read(path)?;
    checked(path, &bytes, hash)?;
    let json = std::str::from_utf8(&bytes).map_err(|error| format!("sound kit: {error}"))?;
    SoundManifest::from_json(json).map_err(|error| format!("sound kit: {error}"))
}

/// `$SHOOTER_SOUND_KIT`, else the workspace's `target/sound-kit`. Clip URLs are relative to it.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn directory() -> std::path::PathBuf {
    crate::robots::load::kit_directory("SHOOTER_SOUND_KIT", "sound-kit")
}

/// The release's sound manifest in [`directory`].
///
/// # Errors
///
/// If a file is missing or not its pinned content.
#[cfg(not(target_arch = "wasm32"))]
pub fn read() -> Result<SoundManifest, String> {
    let directory = directory();
    let file = |path: &str| {
        let path = directory.join(path);
        std::fs::read(&path).map_err(|error| {
            format!(
                "sound kit: {}: {error} (fetch it with scripts/fetch-robot-kit.sh)",
                path.display()
            )
        })
    };
    sounds(&file("manifest.json")?, file)
}

/// Fetches the release's tar and puts each clip behind a blob URL, named in the manifest in place
/// of its bundle path. The caller revokes them ([`revoke`]) once every clip is requested.
///
/// # Errors
///
/// If the tar does not arrive or is not the pinned one.
#[cfg(target_arch = "wasm32")]
pub async fn fetch() -> Result<SoundManifest, String> {
    let mut files = crate::robots::load::archive("sound-kit/kit.tar", &pinned("sha256")).await?;
    let mut take = |path: &str| {
        files
            .remove(path)
            .ok_or_else(|| format!("sound kit: {path} is not in its tar"))
    };
    let bundle = take("manifest.json")?;
    let mut manifest = sounds(&bundle, &mut take)?;
    for clip in &mut manifest.clips {
        if let ClipSource::Url(url) = &mut clip.source {
            let blob = take(url).and_then(|bytes| {
                let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes.as_slice()));
                web_sys::Blob::new_with_u8_array_sequence(&parts)
                    .and_then(|blob| web_sys::Url::create_object_url_with_blob(&blob))
                    .map_err(|error| format!("sound kit: {url}: {error:?}"))
            });
            // Left as its bundle path the clip fails to load, and its cue's tone stands in.
            match blob {
                Ok(blob) => *url = blob,
                Err(error) => crate::log(&error),
            }
        }
    }
    Ok(manifest)
}

/// Lets go of the blob URLs [`fetch`] made.
#[cfg(target_arch = "wasm32")]
pub fn revoke(manifest: &SoundManifest) {
    for clip in &manifest.clips {
        if let ClipSource::Url(url) = &clip.source
            && url.starts_with("blob:")
        {
            let _ = web_sys::Url::revoke_object_url(url);
        }
    }
}

/// What the client plays: Shooter's cues, on the release's clips where it has them.
pub struct Catalog {
    pub manifest: SoundManifest,
    /// The leading clips that are generated tones.
    pub tones: usize,
}

impl Catalog {
    /// `tones` alone.
    #[must_use]
    pub fn of_tones(tones: SoundManifest) -> Self {
        Self {
            tones: tones.clips.len(),
            manifest: tones,
        }
    }

    /// `tones` with every cue `kit` covers playing its clips in turn, at the gain and pitch
    /// variation tuned for them. Shooter keeps its priorities, cooldowns and voice limits, and the
    /// tone of a cue the kit lacks. The tones stay the first clips, so their [`ClipId`]s hold.
    #[must_use]
    pub fn with_clips(tones: SoundManifest, kit: SoundManifest) -> Self {
        let mut catalog = Self::of_tones(tones);
        for cue in &mut catalog.manifest.cues {
            match kit.cues.iter().find(|recorded| recorded.kind == cue.kind) {
                Some(recorded) => {
                    cue.clips.clone_from(&recorded.clips);
                    cue.variants = recorded.variants;
                    cue.gain_db = recorded.gain_db;
                    cue.pitch_jitter = recorded.pitch_jitter;
                }
                None => crate::log(&format!("sound kit: no clip for {}", cue.kind)),
            }
        }
        catalog.manifest.clips.extend(kit.clips);
        catalog
    }

    /// The generated tone that stands in for `clip`, which did not load: the one `tones` plays
    /// for the first cue using it. `None` for a tone.
    #[must_use]
    pub fn stand_in(&self, tones: &SoundManifest, clip: ClipId) -> Option<ClipSource> {
        let index = clip.0 as usize;
        if index < self.tones {
            return None;
        }
        let id = &self.manifest.clips.get(index)?.id;
        let cue = self
            .manifest
            .cues
            .iter()
            .find(|cue| cue.clips.contains(id))?;
        let tone = tones
            .cues
            .iter()
            .find(|tone| tone.kind == cue.kind)?
            .clips
            .first()?;
        let tone = tones.clips.iter().find(|clip| clip.id == *tone)?;
        Some(tone.source.clone())
    }
}
