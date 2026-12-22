//! Footsteps, landings and positional gunfire through game-audio's director: kira natively, Web
//! Audio in the browser. Gunfire and explosions are spatial cues placed where they happen (the
//! listener is the camera). The clips are generated tones and noise bursts until asset-tooling
//! provides real ones.

use crate::scene::METRES_PER_UNIT;
use game_audio::{CueEvent, Director, DirectorConfig, SoundManifest};
use shooter_sim::{Event, StepReport, Weapon};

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
        Weapon::AcidSprayer | Weapon::Flamethrower => "weapon.flamethrower",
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

pub struct Sounds {
    #[cfg(target_arch = "wasm32")]
    setup: AudioSetup,
    director: Director,
    output: Output,
    walked: f32,
    previous_loads: shooter_sim::weapons::Loads,
    previous_tick: Option<u32>,
    cues: u64,
}

impl Sounds {
    /// # Panics
    ///
    /// If the built-in manifest does not parse.
    #[must_use]
    pub fn new() -> Self {
        let manifest = SoundManifest::from_json(MANIFEST).expect("the sound manifest parses");
        #[cfg(not(target_arch = "wasm32"))]
        let output = game_audio::KiraBackend::new()
            .inspect_err(|error| eprintln!("audio unavailable: {error}"))
            .ok();
        #[cfg(target_arch = "wasm32")]
        let output = game_audio::WebAudioBackend::new("");
        let director = Director::new(manifest, DirectorConfig::default());
        #[cfg(target_arch = "wasm32")]
        let mut director = director;
        Self {
            #[cfg(target_arch = "wasm32")]
            setup: AudioSetup::new(&mut director),
            director,
            output,
            walked: 0.0,
            previous_loads: Default::default(),
            previous_tick: None,
            cues: 0,
        }
    }

    /// Web Audio generates each tone synchronously. Spread that work over menu frames.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn prepare_next(&mut self) {
        self.setup.prepare_next(&mut self.output);
    }

    /// Call from a user gesture: the browser starts audio only after one.
    pub fn unlock(&mut self) {
        #[cfg(target_arch = "wasm32")]
        self.output.unlock();
    }

    fn cue(&mut self, kind: &str, at: Option<[f32; 3]>, now_ms: f64) {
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
    pub fn reloads(&mut self, fighter: &shooter_sim::Fighter, tick: u32, now_ms: f64) {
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
                let period = fighter.tuning(gun).refire_ticks(gun.weapon);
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
        } else {
            self.director.drain();
        }
        #[cfg(target_arch = "wasm32")]
        self.setup.pump(&mut self.director, &mut self.output);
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
    fn the_manifest_parses() {
        game_audio::SoundManifest::from_json(super::MANIFEST).unwrap();
    }
}
