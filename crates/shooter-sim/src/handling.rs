//! How realistic a match's handling is (shooter#223, Atlas D2.i223.1): one [`Handling`] per
//! match, in its [`crate::session::Rules`], shared by everyone in it (people and bots), carried
//! in snapshots for the clients' prediction and kept in replays. It is a set of named knobs, plain
//! data the movement rules read, not code branches; the presets ([`Preset`]) are named sets of
//! them, from the forgiving [`Preset::Arcade`] through [`Preset::Assisted`] to
//! [`Preset::Simulation`], which is the handling the game had before the setting (but for its
//! faster wheels and tracks, shooter#238) and stays the default. The presets cover every
//! locomotion (shooter#238, Atlas D2.i238.1): wheels roll faster than legs sprint under each,
//! tracks at least as fast as legs walk, and under every preset the upright assist keeps a robot
//! on its own wheels and tracks from tumbling (shooter#249: no living robot tips over).
//!
//! Every knob is an integer (thousandths, or milliradians a second), so native and `wasm32`
//! builds agree bit for bit. The Arcade and Assisted values are provisional starting points
//! for tuning by feel, not balance.

/// The knobs of a match's handling.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Handling {
    /// A legged robot's ground speed, in thousandths of the walk and sprint speeds
    /// ([`crate::player::WALK_SPEED_UNITS_PER_SECOND`], ...).
    pub speed: u16,
    /// How fast the legged assist turns a robot toward its aim at most, milliradians a second.
    pub turn: u16,
    /// How much of the slowdown for load beyond what its legs carry applies, in thousandths
    /// ([`crate::player::Traction::load_permille`]; 0: load never slows it).
    pub load: u16,
    /// How much of the slowdown for lost legs, wheels and tracks applies, in thousandths (1 000:
    /// three of four legs walk at three quarters; 0: a robot walks at full speed while it has
    /// any). A robot on its last leg hops whatever this is.
    pub damage: u16,
    /// A jump's strength from the legs, in thousandths of
    /// [`crate::player::JUMP_VELOCITY_UNITS_PER_SECOND`] (thrusters and pads are their own).
    pub jump: u16,
    /// How far moving shots stray, in thousandths of [`crate::accuracy::MAX_SPREAD`].
    pub spread: u16,
    /// A wheel's top rate, in thousandths of its part's (shooter#238): its motor turns this much
    /// faster at full command (28 rad/s, about 5 m/s on its 18 cm sphere, at 1 000).
    pub wheel_speed: u16,
    /// A track's top rate, in thousandths of its part's (25 rad/s, about 3.5 m/s, at 1 000).
    pub track_speed: u16,
    /// A wheel motor's torque, in thousandths of its part's (33 N·m at 1 000): how hard it pulls
    /// away and climbs. Tracks keep theirs (more makes them veer off a ramp).
    pub wheel_torque: u16,
    /// The steering servos' angle, in thousandths of what the control layout commands
    /// ([`crate::bindings::STEER`] in the presets): a steered chassis' lock.
    pub steer: u16,
    /// The upright assist (shooter#238): how fast, at most, a robot on its own wheels and tracks
    /// is turned back toward upright once it leans past [`UPRIGHT_LEAN`], milliradians a second
    /// (at least [`Handling::MIN_UPRIGHT`]: a living robot never tips over, shooter#249).
    pub upright: u16,
}

/// How far a robot on its own locomotion leans before the upright assist acts: the height of its
/// up axis, `cos 25°` (a 1:4 ramp leans it 14°, so it climbs and turns on one untouched).
pub const UPRIGHT_LEAN: f32 = 0.906;

// The wheel and track knobs of Arcade, Assisted and Simulation (provisional, shooter#238).
const WHEEL: [u16; 3] = [1_900, 1_600, 1_230];
const TRACK: [u16; 3] = [1_800, 1_550, 1_320];
const TORQUE: [u16; 3] = [2_000, 1_750, 1_000];
const STEER: [u16; 3] = [1_500, 1_500, 1_000];
// The upright assist under every preset (shooter#249: a living robot never tips over).
const UPRIGHT: [u16; 3] = [20_000, 20_000, 20_000];

/// The named handling presets.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Preset {
    /// Fast and forgiving: legged robots walk a third faster and turn on the spot, load and
    /// lost limbs do not slow them, jumps go higher and moving shots barely stray.
    Arcade,
    /// Between the two: faster, quicker to turn, half the load and damage slowdown.
    Assisted,
    /// The full physical handling (the game before the setting): the default.
    Simulation,
}

impl Preset {
    /// Every preset, from the most forgiving.
    pub const ALL: [Self; 3] = [Self::Arcade, Self::Assisted, Self::Simulation];

    /// Its stable name (command lines, the menu's readout).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Arcade => "arcade",
            Self::Assisted => "assisted",
            Self::Simulation => "simulation",
        }
    }

    /// The preset called `name` (any case).
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|preset| preset.as_str().eq_ignore_ascii_case(name.trim()))
    }

    /// Its knobs.
    #[must_use]
    pub const fn handling(self) -> Handling {
        match self {
            Self::Arcade => Handling::ARCADE,
            Self::Assisted => Handling::ASSISTED,
            Self::Simulation => Handling::SIMULATION,
        }
    }
}

impl Default for Handling {
    fn default() -> Self {
        Self::SIMULATION
    }
}

impl Handling {
    /// The handling the game had before the setting, but for its wheels and tracks
    /// (shooter#238): wheels roll faster than the legs sprint, tracks about as fast as they walk.
    pub const SIMULATION: Self = Self {
        speed: 1_000,
        turn: 6_000,
        load: 1_000,
        damage: 1_000,
        jump: 1_000,
        spread: 1_000,
        wheel_speed: WHEEL[2],
        track_speed: TRACK[2],
        wheel_torque: TORQUE[2],
        steer: STEER[2],
        upright: UPRIGHT[2],
    };
    /// Provisional: walks 6.2 m/s, turns 10 rad/s, half the load and damage slowdown; wheels
    /// and tracks faster, and kept upright.
    pub const ASSISTED: Self = Self {
        speed: 1_150,
        turn: 10_000,
        load: 500,
        damage: 500,
        jump: 1_100,
        spread: 600,
        wheel_speed: WHEEL[1],
        track_speed: TRACK[1],
        wheel_torque: TORQUE[1],
        steer: STEER[1],
        upright: UPRIGHT[1],
    };
    /// Provisional: walks 7.2 m/s, turns 20 rad/s, no load or damage slowdown; wheels and tracks
    /// fastest, and kept upright.
    pub const ARCADE: Self = Self {
        speed: 1_330,
        turn: 20_000,
        load: 0,
        damage: 0,
        jump: 1_200,
        spread: 250,
        wheel_speed: WHEEL[0],
        track_speed: TRACK[0],
        wheel_torque: TORQUE[0],
        steer: STEER[0],
        upright: UPRIGHT[0],
    };
    /// The parts as authored: their motors' own top rates and torque, the steering angle the
    /// layout commands, and no upright assist. Not a preset: what a mechanics world outside a match drives
    /// ([`crate::mechanics::Mechanics`]), so its fixtures measure the parts themselves.
    pub const AUTHORED: Self = Self {
        wheel_speed: 1_000,
        track_speed: 1_000,
        wheel_torque: 1_000,
        steer: 1_000,
        upright: 0,
        ..Self::SIMULATION
    };
    /// The most a knob in thousandths may be (four times), and the fastest turn (milliradians a
    /// second): beyond them a match would not be playable.
    pub const MAX_PERMILLE: u16 = 4_000;
    pub const MAX_TURN: u16 = 40_000;
    /// The least upright assist a match may have (milliradians a second): no handling lets a
    /// living robot tip over (shooter#249).
    pub const MIN_UPRIGHT: u16 = 10_000;

    /// How many knobs there are.
    pub const KNOBS: usize = 11;

    /// The knobs' names, in [`Self::values`]' order (a saved handling's text, a panel's rows,
    /// the wire's and a replay's order).
    pub const NAMES: [&'static str; Self::KNOBS] = [
        "speed",
        "turn",
        "load",
        "damage",
        "jump",
        "spread",
        "wheel_speed",
        "track_speed",
        "wheel_torque",
        "steer",
        "upright",
    ];

    /// Its knobs in [`Self::NAMES`]' order.
    #[must_use]
    pub const fn values(self) -> [u16; Self::KNOBS] {
        [
            self.speed,
            self.turn,
            self.load,
            self.damage,
            self.jump,
            self.spread,
            self.wheel_speed,
            self.track_speed,
            self.wheel_torque,
            self.steer,
            self.upright,
        ]
    }

    /// The handling of `values` (in [`Self::NAMES`]' order), within bounds.
    #[must_use]
    pub fn from_values(
        [
            speed,
            turn,
            load,
            damage,
            jump,
            spread,
            wheel_speed,
            track_speed,
            wheel_torque,
            steer,
            upright,
        ]: [u16; Self::KNOBS],
    ) -> Self {
        Self {
            speed,
            turn,
            load,
            damage,
            jump,
            spread,
            wheel_speed,
            track_speed,
            wheel_torque,
            steer,
            upright,
        }
        .clamped()
    }

    /// Its text: a `name=value` line a knob (a saved custom handling, shooter#223).
    #[must_use]
    pub fn text(self) -> String {
        Self::NAMES
            .iter()
            .zip(self.values())
            .map(|(name, value)| format!("{name}={value}\n"))
            .collect()
    }

    /// Inverse of [`Self::text`]: knobs it does not name keep the simulation's value, lines it
    /// cannot read are skipped, values are bounded; none if it names no knob at all.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut values = Self::SIMULATION.values();
        let mut named = false;
        for line in text.lines() {
            let Some((name, value)) = line.trim().split_once('=') else {
                continue;
            };
            let (Some(at), Ok(value)) = (
                Self::NAMES.iter().position(|known| *known == name.trim()),
                value.trim().parse::<u16>(),
            ) else {
                continue;
            };
            values[at] = value;
            named = true;
        }
        named.then(|| Self::from_values(values))
    }

    /// The preset these knobs are, if they are one.
    #[must_use]
    pub fn preset(self) -> Option<Preset> {
        Preset::ALL
            .into_iter()
            .find(|preset| preset.handling() == self)
    }

    /// These knobs within their bounds.
    #[must_use]
    pub fn clamped(self) -> Self {
        let permille = |value: u16| value.min(Self::MAX_PERMILLE);
        Self {
            speed: permille(self.speed),
            turn: self.turn.min(Self::MAX_TURN),
            load: self.load.min(1_000),
            damage: self.damage.min(1_000),
            jump: permille(self.jump),
            spread: permille(self.spread),
            wheel_speed: permille(self.wheel_speed),
            track_speed: permille(self.track_speed),
            wheel_torque: permille(self.wheel_torque),
            steer: permille(self.steer),
            upright: self.upright.clamp(Self::MIN_UPRIGHT, Self::MAX_TURN),
        }
    }

    /// `value` scaled by `permille` thousandths, in floats (the motors' rates and torques).
    #[must_use]
    pub fn scaled(value: f32, permille: u16) -> f32 {
        value * f32::from(permille) / 1_000.0
    }

    /// `value` scaled by `permille` thousandths, rounding toward zero.
    #[must_use]
    pub const fn scale(value: i32, permille: u16) -> i32 {
        (value as i64 * permille as i64 / 1_000) as i32
    }

    /// The share (thousandths) left of a `penalty` (thousandths of the full speed lost) once
    /// `weight` thousandths of it apply.
    #[must_use]
    pub const fn soften(penalty: u32, weight: u16) -> u32 {
        penalty * weight as u32 / 1_000
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulation_is_the_default_and_every_preset_is_named_and_found_again() {
        assert_eq!(Handling::default(), Handling::SIMULATION);
        for preset in Preset::ALL {
            assert_eq!(Preset::parse(preset.as_str()), Some(preset));
            assert_eq!(preset.handling().preset(), Some(preset));
            assert_eq!(preset.handling().clamped(), preset.handling());
        }
        assert_eq!(Preset::parse(" ARCADE "), Some(Preset::Arcade));
        assert_eq!(Preset::parse("hardcore"), None);
        let custom = Handling {
            turn: 7_000,
            ..Handling::SIMULATION
        };
        assert_eq!(custom.preset(), None);
        let wild = Handling {
            speed: u16::MAX,
            turn: u16::MAX,
            load: 5_000,
            ..Handling::SIMULATION
        };
        let bounded = wild.clamped();
        assert_eq!(
            (bounded.speed, bounded.turn, bounded.load),
            (4_000, 40_000, 1_000)
        );
        // Saved as text and read back; a partial or garbled text keeps what it can.
        let tuned = Handling {
            turn: 13_000,
            load: 300,
            ..Handling::ARCADE
        };
        assert_eq!(Handling::parse(&tuned.text()), Some(tuned));
        assert_eq!(
            Handling::parse("turn = 9000\nnonsense\nspeed=fast\nload=99999\n"),
            Some(Handling {
                turn: 9_000,
                load: 1_000,
                ..Handling::SIMULATION
            })
        );
        assert_eq!(Handling::parse("nothing here"), None);
        assert_eq!(Handling::from_values(tuned.values()), tuned);
        assert_eq!(Handling::scale(450, 1_330), 598);
        assert_eq!(Handling::scale(-450, 500), -225);
        assert_eq!(Handling::soften(250, 500), 125);
    }
}
