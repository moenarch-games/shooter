//! Footsteps, landings and positional gunfire through game-audio's director: kira natively, Web
//! Audio in the browser. Gunfire and explosions are spatial cues placed where they happen (the
//! listener is the camera). The clips are asset-tooling's recorded ones ([`crate::sound_kit`]); the
//! generated tones and noise bursts below play until they are in, and for any that does not load.

use crate::scene::METRES_PER_UNIT;
use crate::sound_kit::Catalog;
use game_audio::{Backend, ClipId, Command, CueEvent, Director, DirectorConfig, SoundManifest};
use shooter_sim::{Event, StepReport, Weapon};

/// Shooter's cues, each on a generated tone.
const MANIFEST: &str = r#"{
  "attenuation": { "min_distance": 2, "max_distance": 60 },
  "clips": [
    { "id": "slide", "source": { "tone": { "frequency_hz": 175, "duration_ms": 78, "waveform": "noise", "amplitude": 0.26 } } },
    { "id": "dock", "source": { "tone": { "frequency_hz": 82, "duration_ms": 116, "waveform": "sine", "amplitude": 0.78 } } },
    { "id": "catch", "source": { "tone": { "frequency_hz": 240, "duration_ms": 46, "waveform": "noise", "amplitude": 0.43 } } },
    { "id": "step", "source": { "tone": { "frequency_hz": 140, "duration_ms": 55, "waveform": "noise", "amplitude": 0.35 } } },
    { "id": "land", "source": { "tone": { "frequency_hz": 90, "duration_ms": 110, "waveform": "noise", "amplitude": 0.6 } } },
    { "id": "rifle", "source": { "tone": { "frequency_hz": 155, "duration_ms": 78, "waveform": "noise", "amplitude": 0.49 } } },
    { "id": "rail", "source": { "tone": { "frequency_hz": 220, "duration_ms": 280, "waveform": "saw", "amplitude": 0.45 } } },
    { "id": "rocket", "source": { "tone": { "frequency_hz": 160, "duration_ms": 140, "waveform": "noise", "amplitude": 0.45 } } },
    { "id": "grapple", "source": { "tone": { "frequency_hz": 520, "duration_ms": 90, "waveform": "saw", "amplitude": 0.3 } } },
    { "id": "slash", "source": { "tone": { "frequency_hz": 340, "duration_ms": 130, "waveform": "noise", "amplitude": 0.35 } } },
    { "id": "clang", "source": { "tone": { "frequency_hz": 2600, "duration_ms": 70, "waveform": "square", "amplitude": 0.4 } } },
    { "id": "latch", "source": { "tone": { "frequency_hz": 1900, "duration_ms": 40, "waveform": "square", "amplitude": 0.35 } } },
    { "id": "boom", "source": { "tone": { "frequency_hz": 60, "duration_ms": 450, "waveform": "noise", "amplitude": 0.9 } } },
    { "id": "hit", "source": { "tone": { "frequency_hz": 1400, "duration_ms": 35, "waveform": "sine", "amplitude": 0.3 } } },
    { "id": "blast", "source": { "tone": { "frequency_hz": 120, "duration_ms": 180, "waveform": "noise", "amplitude": 0.6 } } },
    { "id": "beam", "source": { "tone": { "frequency_hz": 1250, "duration_ms": 130, "waveform": "sine", "amplitude": 0.2 } } },
    { "id": "ignite", "source": { "tone": { "frequency_hz": 600, "duration_ms": 220, "waveform": "saw", "amplitude": 0.2 } } },
    { "id": "flame", "source": { "tone": { "frequency_hz": 70, "duration_ms": 140, "waveform": "noise", "amplitude": 0.3 } } },
    { "id": "hurt", "source": { "tone": { "frequency_hz": 110, "duration_ms": 120, "waveform": "square", "amplitude": 0.4 } } },
    { "id": "warn", "source": { "tone": { "frequency_hz": 1650, "duration_ms": 160, "waveform": "square", "amplitude": 0.35 } } },
    { "id": "refill", "source": { "tone": { "frequency_hz": 660, "duration_ms": 70, "waveform": "sine", "amplitude": 0.3 } } }
  ],
  "cues": [
    { "kind": "shotgun.slide", "clips": ["slide"], "max_voices": 1, "cooldown_ms": 50 },
    { "kind": "arm.dock", "clips": ["dock"], "max_voices": 1, "cooldown_ms": 45 },
    { "kind": "arm.catch", "clips": ["catch"], "max_voices": 1, "cooldown_ms": 45 },
    { "kind": "player.step", "clips": ["step"], "max_voices": 2, "gain_db": -8, "pitch_jitter": 0.12 },
    { "kind": "player.land", "clips": ["land"], "max_voices": 1, "gain_db": -4, "cooldown_ms": 150 },
    { "kind": "weapon.energyRifle", "clips": ["rifle"], "max_voices": 4, "gain_db": -6, "pitch_jitter": 0.05, "spatial": true },
    { "kind": "weapon.railGun", "clips": ["rail"], "max_voices": 2, "gain_db": -2, "spatial": true },
    { "kind": "weapon.rocketLauncher", "clips": ["rocket"], "max_voices": 2, "gain_db": -4, "spatial": true },
    { "kind": "weapon.grapple", "clips": ["grapple"], "max_voices": 2, "gain_db": -6, "spatial": true },
    { "kind": "weapon.energyBlade", "clips": ["slash"], "max_voices": 3, "gain_db": -4, "pitch_jitter": 0.1, "spatial": true },
    { "kind": "weapon.shotgun", "clips": ["blast"], "max_voices": 2, "gain_db": -3, "pitch_jitter": 0.05, "spatial": true },
    { "kind": "weapon.laser", "clips": ["beam"], "max_voices": 2, "gain_db": -8, "cooldown_ms": 110, "spatial": true },
    { "kind": "flame.ignite", "clips": ["ignite"], "max_voices": 2, "gain_db": -8, "cooldown_ms": 300, "spatial": true },
    { "kind": "weapon.flamethrower", "clips": ["flame"], "max_voices": 2, "gain_db": -6, "cooldown_ms": 120, "pitch_jitter": 0.1, "spatial": true },
    { "kind": "blade.strike", "clips": ["clang"], "max_voices": 3, "gain_db": -4, "pitch_jitter": 0.06, "spatial": true },
    { "kind": "grapple.latch", "clips": ["latch"], "max_voices": 2, "gain_db": -6, "spatial": true },
    { "kind": "rocket.explode", "clips": ["boom"], "priority": 70, "max_voices": 4, "pitch_jitter": 0.08, "spatial": true },
    { "kind": "target.hit", "clips": ["hit"], "max_voices": 2, "gain_db": -6, "cooldown_ms": 30 },
    { "kind": "player.hurt", "clips": ["hurt"], "max_voices": 1, "gain_db": -6, "cooldown_ms": 80 },
    { "kind": "destruct.armed", "clips": ["warn"], "priority": 80, "max_voices": 2, "gain_db": -2, "spatial": true },
    { "kind": "destruct.cancelled", "clips": ["warn"], "max_voices": 1, "gain_db": -10 },
    { "kind": "bag.store", "clips": ["refill"], "max_voices": 1, "gain_db": -12, "cooldown_ms": 90 },
    { "kind": "station.refill", "clips": ["refill"], "max_voices": 1, "gain_db": -10, "cooldown_ms": 300 }
  ]
}"#;

/// Distance walked on the ground between two footsteps.
const STRIDE_UNITS: f32 = 210.0;

#[cfg(not(target_arch = "wasm32"))]
type Output = Option<game_audio::KiraBackend>;
#[cfg(target_arch = "wasm32")]
type Output = game_audio::WebAudioBackend;

const fn fire_cue(weapon: Weapon) -> &'static str {
    match weapon {
        Weapon::EnergyRifle => "weapon.energyRifle",
        Weapon::RailGun => "weapon.railGun",
        Weapon::RocketLauncher => "weapon.rocketLauncher",
        Weapon::Grapple => "weapon.grapple",
        Weapon::EnergyBlade => "weapon.energyBlade",
        Weapon::PumpGun | Weapon::Shotgun => "weapon.shotgun",
        Weapon::Laser => "weapon.laser",
        Weapon::AcidSprayer | Weapon::OilSprayer | Weapon::Flamethrower => "weapon.flamethrower",
    }
}

fn metres(units: [f32; 3]) -> [f32; 3] {
    units.map(|axis| axis * METRES_PER_UNIT)
}

/// Remaining ticks at socket contact, magazine lock and return to aim.
fn reload_stops(before: u8, left: u8) -> (bool, bool) {
    let crosses = |mark| before > mark && left <= mark;
    (crosses(56), crosses(37) || crosses(8))
}

/// Only the commands queued at director creation. Never play a cue or resume
/// the browser's audio context while preparing clips in the menu.
#[cfg(any(target_arch = "wasm32", test))]
struct AudioSetup(std::collections::VecDeque<game_audio::Command>);

#[cfg(any(target_arch = "wasm32", test))]
impl AudioSetup {
    fn new(director: &mut Director) -> Self {
        Self(director.drain().collect())
    }

    fn prepare_next(&mut self, output: &mut impl game_audio::Backend) {
        if let Some(command) = self.0.pop_front() {
            output.apply(command);
        }
    }

    fn pump(&mut self, director: &mut Director, output: &mut impl game_audio::Backend) {
        // Direct entry and a quick Start still need every clip before the first cue.
        for command in self.0.drain(..) {
            output.apply(command);
        }
        director.pump(output);
    }
}

/// Shooter's cues on their generated tones.
///
/// # Panics
///
/// If the built-in manifest does not parse.
#[must_use]
pub fn tones() -> SoundManifest {
    SoundManifest::from_json(MANIFEST).expect("the sound manifest parses")
}

/// `clip` of `catalog` did not load: its cue's tone takes its place.
fn stand_in(catalog: &Catalog, clip: ClipId, error: &str, output: &mut impl Backend) {
    crate::log(&format!("a sound did not load: {error}"));
    if let Some(source) = catalog.stand_in(&tones(), clip) {
        output.apply(Command::Load { clip, source });
    }
}

/// The recorded clips, loading one a frame while the tones play on (the browser fetches them
/// once the game runs), then a director of their own.
#[cfg(any(target_arch = "wasm32", test))]
struct Upgrade {
    catalog: Catalog,
    director: Director,
    loads: std::collections::VecDeque<Command>,
}

#[cfg(any(target_arch = "wasm32", test))]
impl Upgrade {
    fn new(catalog: Catalog) -> Self {
        let mut director = Director::new(catalog.manifest.clone(), DirectorConfig::default());
        // The tones and the bus gains are in already.
        let loads = director
            .drain()
            .filter(|command| {
                matches!(command, Command::Load { clip, .. } if clip.0 as usize >= catalog.tones)
            })
            .collect();
        Self {
            catalog,
            director,
            loads,
        }
    }

    /// Every clip is requested: the tones still playing end, and no new cue starts. Both
    /// directors number their voices from one, so they never play at once.
    fn draining(&self) -> bool {
        self.loads.is_empty()
    }

    /// Requests the next clip. True once all are and `playing` has gone quiet.
    fn advance(&mut self, playing: &mut Director, output: &mut impl Backend) -> bool {
        if let Some(load) = self.loads.pop_front() {
            output.apply(load);
            return false;
        }
        playing.pump(output);
        playing.active_voices() == 0
    }
}

/// Where the browser's recorded clips are.
#[cfg(target_arch = "wasm32")]
enum Kit {
    Unasked,
    Fetching(std::rc::Rc<std::cell::RefCell<Option<Result<SoundManifest, String>>>>),
    Loading(Box<Upgrade>),
    /// In use, or not to be had: the tones stay.
    Settled,
}

pub struct Sounds {
    #[cfg(target_arch = "wasm32")]
    setup: AudioSetup,
    #[cfg(target_arch = "wasm32")]
    kit: Kit,
    catalog: Catalog,
    director: Director,
    output: Output,
    walked: f32,
    previous_loads: shooter_sim::weapons::Loads,
    previous_tick: Option<u32>,
    cues: u64,
}

impl Sounds {
    #[must_use]
    pub fn new() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let output = game_audio::KiraBackend::new()
            .inspect_err(|error| eprintln!("audio unavailable: {error}"))
            .ok()
            .map(|output| output.with_asset_root(crate::sound_kit::directory()));
        #[cfg(not(target_arch = "wasm32"))]
        let catalog = match output.as_ref().map(|_| crate::sound_kit::read()) {
            Some(Ok(kit)) => Catalog::with_clips(tones(), kit),
            Some(Err(error)) => {
                crate::log(&format!("{error}: generated tones stand in"));
                Catalog::of_tones(tones())
            }
            None => Catalog::of_tones(tones()),
        };
        #[cfg(target_arch = "wasm32")]
        let output = game_audio::WebAudioBackend::new("");
        #[cfg(target_arch = "wasm32")]
        let catalog = Catalog::of_tones(tones());
        let director = Director::new(catalog.manifest.clone(), DirectorConfig::default());
        #[cfg(target_arch = "wasm32")]
        let mut director = director;
        #[allow(unused_mut)]
        let mut sounds = Self {
            #[cfg(target_arch = "wasm32")]
            setup: AudioSetup::new(&mut director),
            #[cfg(target_arch = "wasm32")]
            kit: Kit::Unasked,
            catalog,
            director,
            output,
            walked: 0.0,
            previous_loads: Default::default(),
            previous_tick: None,
            cues: 0,
        };
        // Decode every clip before the first frame, not at the first shot.
        #[cfg(not(target_arch = "wasm32"))]
        sounds.pump();
        sounds
    }

    /// Web Audio generates each tone synchronously. Spread that work over menu frames, then
    /// the recorded clips.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn prepare_next(&mut self) {
        if self.setup.0.is_empty() {
            self.prepare_kit();
        } else {
            self.setup.prepare_next(&mut self.output);
        }
    }

    /// The next step of getting the recorded clips in, once a frame. The first asks for them:
    /// the page draws by then, so they do not hold up the kits it draws with.
    #[cfg(target_arch = "wasm32")]
    fn prepare_kit(&mut self) {
        match &mut self.kit {
            Kit::Unasked => {
                let inbox = std::rc::Rc::default();
                self.kit = Kit::Fetching(std::rc::Rc::clone(&inbox));
                wasm_bindgen_futures::spawn_local(async move {
                    let fetched = crate::sound_kit::fetch().await;
                    *inbox.borrow_mut() = Some(fetched);
                });
            }
            Kit::Fetching(inbox) => {
                let fetched = inbox.borrow_mut().take();
                match fetched {
                    Some(Ok(kit)) => {
                        let catalog = Catalog::with_clips(tones(), kit);
                        self.kit = Kit::Loading(Box::new(Upgrade::new(catalog)));
                    }
                    Some(Err(error)) => {
                        crate::log(&format!("{error}: generated tones stand in"));
                        self.kit = Kit::Settled;
                    }
                    None => {}
                }
            }
            Kit::Loading(upgrade) => {
                if upgrade.advance(&mut self.director, &mut self.output)
                    && let Kit::Loading(upgrade) = std::mem::replace(&mut self.kit, Kit::Settled)
                {
                    crate::sound_kit::revoke(&upgrade.catalog.manifest);
                    self.catalog = upgrade.catalog;
                    self.director = upgrade.director;
                }
            }
            Kit::Settled => {}
        }
        let catalog = match &self.kit {
            Kit::Loading(upgrade) => &upgrade.catalog,
            _ => &self.catalog,
        };
        for error in self.output.take_errors() {
            // The backend names a clip by its URL.
            let failed = catalog.manifest.clips.iter().position(|clip| {
                matches!(&clip.source, game_audio::ClipSource::Url(url) if error.starts_with(url.as_str()))
            });
            match failed.and_then(|index| u32::try_from(index).ok()) {
                Some(index) => stand_in(catalog, ClipId(index), &error, &mut self.output),
                None => crate::log(&error),
            }
        }
    }

    /// Call from a user gesture: the browser starts audio only after one.
    pub fn unlock(&mut self) {
        #[cfg(target_arch = "wasm32")]
        self.output.unlock();
    }

    fn cue(&mut self, kind: &str, at: Option<[f32; 3]>, now_ms: f64) {
        #[cfg(target_arch = "wasm32")]
        if matches!(&self.kit, Kit::Loading(upgrade) if upgrade.draining()) {
            return;
        }
        self.cues += 1;
        let mut event = CueEvent::new(format!("{kind}:{}", self.cues), kind);
        if let Some(at) = at {
            event = event.at(at);
        }
        self.director.trigger(&event, now_ms);
    }

    /// The camera, in metres: where the listener stands and its right ear's direction.
    pub fn listen(&mut self, eye: [f32; 3], right: [f32; 3]) {
        self.director.set_listener(eye, right);
    }

    /// After a tick: `moved` is the horizontal distance (units) the player covered; `local` is
    /// the player's slot (its hits on others tick, hits on it thud).
    pub fn tick(
        &mut self,
        report: StepReport,
        moved: f32,
        events: &[Event],
        local: Option<u8>,
        now_ms: f64,
    ) {
        if report.landed {
            self.walked = 0.0;
            self.cue("player.land", None, now_ms);
        } else if report.grounded && moved > 0.5 {
            self.walked += moved;
            if self.walked >= STRIDE_UNITS {
                self.walked -= STRIDE_UNITS;
                self.cue("player.step", None, now_ms);
            }
        }
        // The local swing sounds as it is predicted, not when the host confirms it.
        if report
            .volley
            .shots()
            .iter()
            .any(|fired| fired.weapon == Weapon::EnergyBlade)
        {
            self.cue(fire_cue(Weapon::EnergyBlade), None, now_ms);
        }
        for (index, event) in events.iter().enumerate() {
            match *event {
                Event::Fired {
                    slot,
                    weapon: Weapon::EnergyBlade,
                    ..
                } if Some(slot) == local => {}
                // The flamethrower's ignition clicks once, then the flame roars.
                Event::Fired { from, .. } if crate::effects::igniting(events, index) => {
                    self.cue("flame.ignite", Some(metres(from)), now_ms);
                }
                Event::Fired { weapon, from, .. } => {
                    self.cue(fire_cue(weapon), Some(metres(from)), now_ms);
                }
                Event::Exploded { at } => self.cue("rocket.explode", Some(metres(at)), now_ms),
                // A self-destruct (shooter#131): a sharp warning tone where it was armed, a quiet
                // one to its owner when cancelled, and the boom when it goes off with a blast.
                Event::Destruct {
                    armed: true, at, ..
                } => self.cue("destruct.armed", Some(metres(at)), now_ms),
                Event::Destruct {
                    armed: false, slot, ..
                } if Some(slot) == local => self.cue("destruct.cancelled", None, now_ms),
                Event::Detonated { at, damage, .. } if damage > 0 => {
                    self.cue("rocket.explode", Some(metres(at)), now_ms);
                }
                Event::Damaged { .. } => self.cue("target.hit", None, now_ms),
                Event::Hit {
                    victim, attacker, ..
                } => {
                    if Some(victim) == local {
                        self.cue("player.hurt", None, now_ms);
                    } else if attacker.is_some() && attacker == local {
                        self.cue("target.hit", None, now_ms);
                    }
                }
                Event::Beam {
                    weapon: Weapon::Grapple,
                    end,
                    struck: true,
                    ..
                } => self.cue("grapple.latch", Some(metres(end)), now_ms),
                Event::Beam {
                    weapon: Weapon::EnergyBlade,
                    end,
                    ..
                } => self.cue("blade.strike", Some(metres(end)), now_ms),
                Event::Beam { .. }
                | Event::Destruct { .. }
                | Event::Detonated { .. }
                | Event::Pellet { .. }
                | Event::Killed { .. }
                | Event::Spawned { .. }
                | Event::RoundOver { .. }
                | Event::ModuleTaken { .. }
                | Event::ModuleSpent { .. }
                | Event::ModuleDropped { .. }
                | Event::DropTaken { .. }
                | Event::SalvageDropped { .. }
                | Event::SalvageTaken { .. }
                | Event::SalvageRefused { .. }
                | Event::AmmoDropped { .. }
                | Event::AmmoTaken { .. }
                | Event::Detached { .. } => {}
            }
        }
    }

    /// Play each mechanical stop once, including when prediction skips a tick.
    pub fn reloads(
        &mut self,
        fighter: &shooter_sim::Fighter,
        balance: &shooter_sim::balance::Balance,
        tick: u32,
        now_ms: f64,
    ) {
        use shooter_sim::{
            aim::AimArm,
            robot::{Ammo, BETA},
            weapons::Load,
        };
        if let Some(before) = self.previous_tick.replace(tick)
            && fighter.alive()
            && before < tick
        {
            for gun in BETA
                .weapons(&fighter.build)
                .filter(|gun| gun.weapon == Weapon::Shotgun)
            {
                let ready = fighter.arsenal.refire_at(gun.part);
                if ready <= tick {
                    continue;
                }
                let period = fighter
                    .balanced_tuning(gun, balance)
                    .refire_ticks(gun.weapon);
                let crosses = |percent: u32| {
                    let stop = ready.saturating_sub(period * percent / 100);
                    before < stop && stop <= tick
                };
                // Break open on the flick. Catch the new pair on the return.
                let slide = crosses(80);
                if (slide || crosses(13)) && fighter.instances().contains(&gun) {
                    self.cue(
                        if slide { "shotgun.slide" } else { "arm.catch" },
                        None,
                        now_ms,
                    );
                }
            }
        }
        let loads = fighter.arsenal.loads_at(tick);
        if fighter.alive() {
            for gun in fighter.instances() {
                match (self.previous_loads.get(gun.part), loads.get(gun.part)) {
                    (Load::Refilling { left: a, .. }, Load::Refilling { left: b, .. })
                        if a.div_ceil(30) != b.div_ceil(30) =>
                    {
                        self.cue("shotgun.slide", None, now_ms)
                    }
                    (Load::Flushing(a), Load::Flushing(b)) if a > 240 && b <= 240 => {
                        self.cue("arm.dock", None, now_ms)
                    }
                    (Load::Flushing(_) | Load::Refilling { .. }, Load::Ready) => {
                        self.cue("arm.catch", None, now_ms)
                    }
                    _ => {}
                }
            }
        }
        if fighter.alive() && fighter.ammo[Ammo::Bullets.index()] > 0 {
            for gun in BETA.weapons(&fighter.build) {
                let (Load::Reloading(before), Load::Reloading(left)) =
                    (self.previous_loads.get(gun.part), loads.get(gun.part))
                else {
                    continue;
                };
                let (dock, catch) = reload_stops(before, left);
                if (dock || catch)
                    && AimArm::carrying(&fighter.build, gun.part).is_some()
                    && fighter.instances().contains(&gun)
                {
                    if dock {
                        self.cue("arm.dock", None, now_ms);
                    }
                    self.cue("arm.catch", None, now_ms);
                }
            }
        }
        self.previous_loads = loads;
    }

    pub(crate) fn stored(&mut self, now_ms: f64) {
        self.cue("bag.store", None, now_ms);
    }

    /// While a resupply station serves the local robot (shooter#129): a soft tone on a beat
    /// (the cue's cooldown paces it).
    pub fn resupplying(&mut self, now_ms: f64) {
        self.cue("station.refill", None, now_ms);
    }

    /// Sends the decided commands to the device.
    pub fn pump(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(output) = &mut self.output {
            self.director.pump(output);
            for error in output.take_errors() {
                match &error {
                    game_audio::KiraBackendError::Clip { clip, .. } => {
                        stand_in(&self.catalog, *clip, &error.to_string(), output);
                    }
                    _ => crate::log(&error.to_string()),
                }
            }
        } else {
            self.director.drain();
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.setup.pump(&mut self.director, &mut self.output);
            self.prepare_kit();
        }
    }
}

impl Default for Sounds {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reload_stops_skip_repeated_ticks() {
        assert_eq!(super::reload_stops(57, 55), (true, false));
        assert_eq!(super::reload_stops(56, 56), (false, false));
        assert_eq!(super::reload_stops(38, 37), (false, true));
        assert_eq!(super::reload_stops(9, 8), (false, true));
        assert_eq!(super::reload_stops(7, 9), (false, false));
    }

    #[test]
    fn menu_preparation_keeps_the_first_shot_and_all_backend_commands_in_order() {
        use super::{CueEvent, Director, DirectorConfig, MANIFEST, SoundManifest};
        use game_audio::RecordingBackend;

        let director = || {
            Director::new(
                SoundManifest::from_json(MANIFEST).unwrap(),
                DirectorConfig::default(),
            )
        };
        let shot = CueEvent::new("first", "weapon.energyRifle").at([1., 0., 0.]);
        let mut direct = director();
        let mut expected = RecordingBackend::new();
        direct.trigger(&shot, 0.);
        direct.pump(&mut expected);
        assert_eq!(expected.started().len(), 1);

        // A direct link, a quick Start, and a long stay in the menu.
        for frames in [0, 3, expected.commands.len() + 1] {
            let mut audio = director();
            let mut output = RecordingBackend::new();
            let mut setup = super::AudioSetup::new(&mut audio);
            for _ in 0..frames {
                let before = output.commands.len();
                setup.prepare_next(&mut output);
                assert!(output.commands.len() <= before + 1);
            }
            assert!(output.started().is_empty());
            if frames == 3 {
                assert_eq!(output.commands.len(), 3);
            }
            audio.trigger(&shot, 0.);
            setup.pump(&mut audio, &mut output);
            assert_eq!(output.commands, expected.commands);
            setup.prepare_next(&mut output);
            setup.pump(&mut audio, &mut output);
            assert_eq!(output.commands, expected.commands);
        }
    }

    #[test]
    fn recorded_clips_take_over_once_the_tones_are_quiet() {
        use super::{Catalog, ClipId, Command, CueEvent, Director, DirectorConfig};
        use game_audio::{ClipSource, RecordingBackend, SoundManifest};

        let kit = SoundManifest::from_json(
            r#"{ "clips": [
                { "id": "shot.1", "source": { "url": "a.wav" } },
                { "id": "shot.2", "source": { "url": "b.wav" } } ],
              "cues": [ { "kind": "weapon.energyRifle", "clips": ["shot.1", "shot.2"], "gain_db": -4 } ] }"#,
        )
        .unwrap();
        let tones = super::tones();
        let first = u32::try_from(tones.clips.len()).unwrap();
        let mut playing = Director::new(tones.clone(), DirectorConfig::default());
        let mut output = RecordingBackend::new();
        playing.trigger(&CueEvent::new("tone", "weapon.energyRifle").at([1.; 3]), 0.);
        playing.pump(&mut output);
        assert_eq!(output.started().len(), 1);

        let mut upgrade = super::Upgrade::new(Catalog::with_clips(tones.clone(), kit));
        upgrade.catalog.manifest.validate().unwrap();
        // One clip a frame, none of the tones again.
        let before = output.commands.len();
        assert!(!upgrade.advance(&mut playing, &mut output));
        assert!(!upgrade.draining());
        assert!(!upgrade.advance(&mut playing, &mut output));
        assert!(upgrade.draining());
        let loaded: Vec<_> = output.commands[before..]
            .iter()
            .map(|command| match command {
                Command::Load { clip, .. } => clip.0,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(loaded, [first, first + 1]);
        // The tone's voice is still in the backend: the same ID must not start again.
        assert!(!upgrade.advance(&mut playing, &mut output));
        playing.voices_finished(output.started());
        assert!(upgrade.advance(&mut playing, &mut output));

        // Repeated shots alternate; a cue the kit lacks keeps its tone.
        let mut director = upgrade.director;
        let mut output = RecordingBackend::new();
        for (key, kind) in [
            ("1", "weapon.energyRifle"),
            ("2", "weapon.energyRifle"),
            ("3", "player.land"),
        ] {
            director.trigger(&CueEvent::new(key, kind), 0.);
        }
        director.pump(&mut output);
        let clips: Vec<_> = output
            .commands
            .iter()
            .filter_map(|command| match command {
                Command::Start { clip, .. } => Some(clip.0),
                _ => None,
            })
            .collect();
        let land = tones.clips.iter().position(|clip| clip.id == "land");
        assert_eq!(
            clips,
            [first, first + 1, u32::try_from(land.unwrap()).unwrap()]
        );

        // A clip that does not load is its cue's tone from then on.
        output.commands.clear();
        super::stand_in(&upgrade.catalog, ClipId(first + 1), "test", &mut output);
        let rifle = tones.clips.iter().find(|clip| clip.id == "rifle").unwrap();
        assert!(matches!(rifle.source, ClipSource::Tone(_)));
        assert_eq!(
            output.commands,
            [Command::Load {
                clip: ClipId(first + 1),
                source: rifle.source.clone(),
            }]
        );
        // A tone that fails has nothing to fall back on.
        output.commands.clear();
        super::stand_in(&upgrade.catalog, ClipId(0), "test", &mut output);
        assert!(output.commands.is_empty());
    }
}
