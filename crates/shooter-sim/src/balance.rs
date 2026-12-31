//! A match's balance: the numbers its host may change ([`Balance`]), in its
//! [`crate::session::Rules`] beside the handling, shared by everyone in it (people and bots) and
//! carried in snapshots for the clients' prediction.
//!
//! Every number ([`Knob`]) is a whole percentage of the shipped value (100 changes nothing), so
//! the shipped numbers stay where they are and native and `wasm32` builds agree bit for bit:
//! each weapon's damage, time between shots and energy ([`Stat`]), and the match's own
//! ([`General`]). Hits are small whole numbers, so what a percentage leaves over is carried to
//! the next hit ([`share`]): a laser at 125 % deals 125 % over time.

use crate::handling::Handling;
use crate::robot::Tuning;
use crate::weapons::{Delivery, Weapon};

/// What a weapon's number changes.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Stat {
    Damage,
    /// The time between two shots, swings or hooks.
    Interval,
    /// What a shot, swing or hook, or a tick of a continuous weapon, takes from the pool.
    Energy,
}

impl Stat {
    pub const ALL: [Self; 3] = [Self::Damage, Self::Interval, Self::Energy];

    const fn key(self) -> &'static str {
        match self {
            Self::Damage => "damage",
            Self::Interval => "interval",
            Self::Energy => "energy",
        }
    }
}

/// A number of the whole match.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum General {
    /// How much damage every part takes before it breaks.
    PartHealth,
    /// How fast legs, wheels and tracks move.
    MoveSpeed,
    /// The legs' jump.
    Jump,
    /// What the generators burn and make.
    Generators,
    /// How fast the resupply stations fill.
    Resupply,
    /// How fast field repairs work.
    Repair,
    /// A self-destruct's damage (its radius stays).
    SelfDestruct,
    /// The wait before a dead robot returns.
    Respawn,
    /// The wait before a pad holds something again.
    Pads,
}

impl General {
    pub const ALL: [Self; 9] = [
        Self::PartHealth,
        Self::MoveSpeed,
        Self::Jump,
        Self::Generators,
        Self::Resupply,
        Self::Repair,
        Self::SelfDestruct,
        Self::Respawn,
        Self::Pads,
    ];

    const fn key(self) -> &'static str {
        match self {
            Self::PartHealth => "part_health",
            Self::MoveSpeed => "move_speed",
            Self::Jump => "jump",
            Self::Generators => "generators",
            Self::Resupply => "resupply",
            Self::Repair => "repair",
            Self::SelfDestruct => "self_destruct",
            Self::Respawn => "respawn",
            Self::Pads => "pads",
        }
    }
}

/// One of the balance's numbers.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Knob {
    Weapon(Weapon, Stat),
    General(General),
}

/// How many numbers there are, those no weapon uses ([`Knob::used`]) included.
const KNOBS: usize = Weapon::ALL.len() * Stat::ALL.len() + General::ALL.len();

const fn weapon_key(weapon: Weapon) -> &'static str {
    match weapon {
        Weapon::EnergyRifle => "rifle",
        Weapon::RailGun => "rail_gun",
        Weapon::RocketLauncher => "rocket_launcher",
        Weapon::Grapple => "grapple",
        Weapon::EnergyBlade => "blade",
        Weapon::Shotgun => "shotgun",
        Weapon::PumpGun => "pump_gun",
        Weapon::AcidSprayer => "acid_sprayer",
        Weapon::OilSprayer => "oil_sprayer",
        Weapon::Laser => "laser",
        Weapon::Flamethrower => "flamethrower",
    }
}

impl Knob {
    /// Every number that changes something, the weapons' first.
    pub fn all() -> impl Iterator<Item = Self> {
        Weapon::ALL
            .into_iter()
            .flat_map(|weapon| Stat::ALL.map(|stat| Self::Weapon(weapon, stat)))
            .chain(General::ALL.map(Self::General))
            .filter(|knob| knob.used())
    }

    /// Whether it changes anything: the grapple hurts nobody, and a continuous weapon fires
    /// every tick whatever its interval.
    #[must_use]
    pub fn used(self) -> bool {
        match self {
            Self::Weapon(weapon, Stat::Damage) => !matches!(weapon.delivery(), Delivery::Grapple),
            Self::Weapon(weapon, Stat::Interval) => !weapon.continuous(),
            _ => true,
        }
    }

    /// Its place in the balance, on the wire too.
    const fn index(self) -> usize {
        match self {
            Self::Weapon(weapon, stat) => weapon.index() as usize * Stat::ALL.len() + stat as usize,
            Self::General(general) => Weapon::ALL.len() * Stat::ALL.len() + general as usize,
        }
    }

    /// Its name in a saved balance and in a request ([`Balance::text`]).
    #[must_use]
    pub fn key(self) -> String {
        match self {
            Self::Weapon(weapon, stat) => format!("{}.{}", weapon_key(weapon), stat.key()),
            Self::General(general) => general.key().to_owned(),
        }
    }

    /// The least and the most it may be, in percent: beyond them a match would not be playable.
    #[must_use]
    pub const fn range(self) -> (u16, u16) {
        match self {
            // Never no time between shots, nor parts that break at a touch.
            Self::Weapon(_, Stat::Interval) | Self::General(General::PartHealth) => (10, 500),
            Self::General(General::MoveSpeed) => (10, 300),
            Self::General(General::Jump) => (0, 300),
            _ => (0, 500),
        }
    }
}

/// A match's numbers, in percent of the shipped ones.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Balance([u16; KNOBS]);

impl Default for Balance {
    fn default() -> Self {
        Self::STANDARD
    }
}

impl Balance {
    /// The game as shipped.
    pub const STANDARD: Self = Self([100; KNOBS]);

    /// `knob`'s percentage.
    #[must_use]
    pub const fn get(&self, knob: Knob) -> u16 {
        self.0[knob.index()]
    }

    /// This balance with `knob` at `percent`, within its range.
    #[must_use]
    pub fn with(mut self, knob: Knob, percent: u16) -> Self {
        let (least, most) = knob.range();
        self.0[knob.index()] = percent.clamp(least, most);
        self
    }

    /// The numbers that are not the shipped ones.
    pub fn changed(&self) -> impl Iterator<Item = (Knob, u16)> + '_ {
        Knob::all()
            .map(|knob| (knob, self.get(knob)))
            .filter(|(_, percent)| *percent != 100)
    }

    /// Its text, for the preferences and a request: `name:percent` of every number that is not
    /// the shipped one, comma-separated (empty: the game as shipped).
    #[must_use]
    pub fn text(&self) -> String {
        self.changed()
            .map(|(knob, percent)| format!("{}:{percent}", knob.key()))
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Inverse of [`Self::text`]; percentages are kept within their range.
    ///
    /// # Errors
    ///
    /// If an entry names no number or gives none.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut balance = Self::STANDARD;
        for entry in text.trim().split(',').filter(|entry| !entry.is_empty()) {
            let (knob, percent) = entry
                .split_once(':')
                .and_then(|(name, percent)| {
                    let knob = Knob::all().find(|knob| knob.key() == name)?;
                    Some((knob, percent.parse().ok()?))
                })
                .ok_or_else(|| format!("{entry:?} is not a balance number"))?;
            balance = balance.with(knob, percent);
        }
        Ok(balance)
    }

    /// The numbers that are not the shipped ones as the wire has them: each one's place and
    /// percentage.
    pub(crate) fn encoded(&self) -> Vec<(u8, u16)> {
        self.changed()
            .filter_map(|(knob, percent)| Some((u8::try_from(knob.index()).ok()?, percent)))
            .collect()
    }

    /// This balance with the number at `index` ([`Self::encoded`]) at `percent`, if there is one.
    pub(crate) fn decoded(self, index: u8, percent: u16) -> Option<Self> {
        let knob = Knob::all().find(|knob| knob.index() == usize::from(index))?;
        Some(self.with(knob, percent))
    }

    /// How `weapon` fires with `tuning` (its mod and module) in this match. Its damage is scaled
    /// where it lands.
    #[must_use]
    pub fn tune(&self, weapon: Weapon, tuning: Tuning) -> Tuning {
        let scale = |percent: u16, stat: Stat| {
            let scaled = u32::from(percent) * u32::from(self.get(Knob::Weapon(weapon, stat)));
            u16::try_from(scaled.div_ceil(100)).unwrap_or(u16::MAX)
        };
        Tuning {
            refire_percent: scale(tuning.refire_percent, Stat::Interval),
            energy_percent: scale(tuning.energy_percent, Stat::Energy),
            ..tuning
        }
    }

    /// What an activation of `weapon` that costs `energy` as shipped costs in this match
    /// (milli-units).
    #[must_use]
    pub fn cost(&self, weapon: Weapon, energy: u32) -> u32 {
        let percent = self.get(Knob::Weapon(weapon, Stat::Energy));
        (energy * u32::from(percent)).div_ceil(100)
    }

    /// The damage a self-destruct with `charge` does in this match.
    #[must_use]
    pub fn destruct(&self, charge: crate::destruct::Charge) -> i32 {
        let damage = u32::try_from(charge.damage()).unwrap_or(0);
        i32::try_from(self.scaled(General::SelfDestruct, damage)).unwrap_or(i32::MAX)
    }

    /// The match's `handling` at this balance's speed and jump.
    #[must_use]
    pub fn handling(&self, handling: Handling) -> Handling {
        let scale = |value: u16, general: General| {
            let scaled = u32::from(value) * u32::from(self.get(Knob::General(general))) / 100;
            u16::try_from(scaled).unwrap_or(u16::MAX)
        };
        Handling {
            speed: scale(handling.speed, General::MoveSpeed),
            wheel_speed: scale(handling.wheel_speed, General::MoveSpeed),
            track_speed: scale(handling.track_speed, General::MoveSpeed),
            jump: scale(handling.jump, General::Jump),
            ..handling
        }
    }

    /// `amount` (ticks, damage, milli-units) at `general`'s percentage, rounding down.
    #[must_use]
    pub fn scaled(&self, general: General, amount: u32) -> u32 {
        let scaled = u64::from(amount) * u64::from(self.get(Knob::General(general))) / 100;
        u32::try_from(scaled).unwrap_or(u32::MAX)
    }

    /// How many ticks of `general`'s work the match's `tick` does: one as shipped, now and then
    /// none below 100 %, several above it.
    #[must_use]
    pub fn turns(&self, general: General, tick: u32) -> u32 {
        let percent = u64::from(self.get(Knob::General(general)));
        let by = |tick: u64| tick * percent / 100;
        u32::try_from(by(u64::from(tick) + 1) - by(u64::from(tick))).unwrap_or(0)
    }
}

/// `amount` × `part` / `whole`, what does not divide kept in `carry` for the next time: many
/// small amounts add up to the exact share.
#[must_use]
pub fn share(carry: &mut u32, amount: i32, part: u16, whole: u16) -> i32 {
    if part == whole || amount <= 0 {
        return amount;
    }
    let whole = u64::from(whole.max(1));
    let total = u64::from(amount.unsigned_abs()) * u64::from(part) + u64::from(*carry);
    *carry = u32::try_from(total % whole).unwrap_or(0);
    i32::try_from(total / whole).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIFLE: Knob = Knob::Weapon(Weapon::EnergyRifle, Stat::Damage);

    #[test]
    fn every_number_has_its_own_place_and_name() {
        let all: Vec<Knob> = Knob::all().collect();
        for (at, knob) in all.iter().enumerate() {
            assert!(
                all[..at]
                    .iter()
                    .all(|other| other.index() != knob.index() && other.key() != knob.key())
            );
            assert_eq!(Balance::STANDARD.get(*knob), 100);
        }
        assert!(!all.contains(&Knob::Weapon(Weapon::Grapple, Stat::Damage)));
        assert!(!all.contains(&Knob::Weapon(Weapon::Laser, Stat::Interval)));
    }

    #[test]
    fn a_balance_comes_back_from_its_text_and_from_the_wire() {
        assert_eq!(Balance::STANDARD.text(), "");
        assert_eq!(Balance::parse(""), Ok(Balance::STANDARD));
        let balance = Balance::STANDARD
            .with(RIFLE, 125)
            .with(Knob::General(General::Respawn), 50);
        assert_eq!(balance.text(), "rifle.damage:125,respawn:50");
        assert_eq!(Balance::parse(&balance.text()), Ok(balance));
        let decoded = balance
            .encoded()
            .into_iter()
            .try_fold(Balance::STANDARD, |to, (index, percent)| {
                to.decoded(index, percent)
            });
        assert_eq!(decoded, Some(balance));
        assert_eq!(Balance::STANDARD.decoded(u8::MAX, 50), None);
        // Bounded, and refused when it names nothing.
        assert_eq!(
            Balance::parse("part_health:0").map(|b| b.get(Knob::General(General::PartHealth))),
            Ok(10)
        );
        assert!(Balance::parse("grapple.damage:50").is_err());
        assert!(Balance::parse("rifle.damage:lots").is_err());
    }

    #[test]
    fn small_hits_add_up_to_their_share() {
        let mut carry = 0;
        let dealt: i32 = (0..100).map(|_| share(&mut carry, 2, 125, 100)).sum();
        assert_eq!(dealt, 250);
        assert_eq!(share(&mut 7, 12, 100, 100), 12, "as shipped, untouched");
        let half = Balance::STANDARD.with(Knob::General(General::Repair), 50);
        let turns = |balance: Balance| -> u32 {
            (0..100)
                .map(|tick| balance.turns(General::Repair, tick))
                .sum()
        };
        assert_eq!((turns(Balance::STANDARD), turns(half)), (100, 50));
    }
}
