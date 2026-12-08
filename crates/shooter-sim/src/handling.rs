//! How realistic a match's handling is (shooter#223, Atlas D2.i223.1): one [`Handling`] per
//! match, in its [`crate::session::Rules`], shared by everyone in it (people and bots), carried
//! in snapshots for the clients' prediction and kept in replays. It is a set of named knobs, plain
//! data the movement rules read, not code branches; the presets ([`Preset`]) are named sets of
//! them, from the forgiving [`Preset::Arcade`] through [`Preset::Assisted`] to
//! [`Preset::Simulation`], which is the handling the game had before the setting and stays the
//! default.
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
}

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
    /// The handling the game had before the setting.
    pub const SIMULATION: Self = Self {
        speed: 1_000,
        turn: 6_000,
        load: 1_000,
        damage: 1_000,
        jump: 1_000,
        spread: 1_000,
    };
    /// Provisional: walks 5.2 m/s, turns 10 rad/s, half the load and damage slowdown.
    pub const ASSISTED: Self = Self {
        speed: 1_150,
        turn: 10_000,
        load: 500,
        damage: 500,
        jump: 1_100,
        spread: 600,
    };
    /// Provisional: walks 6 m/s, turns 20 rad/s, no load or damage slowdown.
    pub const ARCADE: Self = Self {
        speed: 1_330,
        turn: 20_000,
        load: 0,
        damage: 0,
        jump: 1_200,
        spread: 250,
    };
    /// The most a knob in thousandths may be (four times), and the fastest turn (milliradians a
    /// second): beyond them a match would not be playable.
    pub const MAX_PERMILLE: u16 = 4_000;
    pub const MAX_TURN: u16 = 40_000;

    /// The knobs' names, in [`Self::values`]' order (a saved handling's text, a panel's rows).
    pub const NAMES: [&'static str; 6] = ["speed", "turn", "load", "damage", "jump", "spread"];

    /// Its knobs in [`Self::NAMES`]' order.
    #[must_use]
    pub const fn values(self) -> [u16; 6] {
        [
            self.speed,
            self.turn,
            self.load,
            self.damage,
            self.jump,
            self.spread,
        ]
    }

    /// The handling of `values` (in [`Self::NAMES`]' order), within bounds.
    #[must_use]
    pub fn from_values([speed, turn, load, damage, jump, spread]: [u16; 6]) -> Self {
        Self {
            speed,
            turn,
            load,
            damage,
            jump,
            spread,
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
        }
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
