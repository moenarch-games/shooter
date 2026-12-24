//! The match's mode (shooter#59, Atlas D2.i59.1): free-for-all deathmatch, or the first team and
//! objective mode, a single contested control point.
//!
//! In a control-point match the slots form two teams, alternating by slot ([`team_of`]: even
//! slots Blue, odd slots Red), of up to six each. One zone lies at a central spot of the map
//! ([`zone_of`]): a vertical column a living robot stands in by its feet. Each tick of a round a
//! team with a living robot in the zone and the other team with none holds it, and its time held
//! grows by the tick; with both teams in it the zone is contested and neither scores. A team
//! scores a point a second held ([`POINT_TICKS`]); the first to [`TARGET_POINTS`] wins the round.
//! At the round's time limit the team with more points wins, and equal points are a draw.
//! Kills still count for each fighter's frags, but the frag limit ends no round. Friendly fire is
//! off: a teammate's shots, swings and blasts do not hurt (a robot's own still do). Respawns are
//! as in deathmatch. Bots head for the zone when no enemy is in sight and fight only the other
//! team ([`crate::bots`]).
//!
//! The numbers are provisional tuning defaults (Atlas Q2.i46.1 answered by D2.i59.1). Everything
//! here is integer arithmetic on the session's fixed ticks, so the host, replays and every
//! platform agree.

use crate::TICK_HZ;
use crate::maps::MapId;
use crate::physics::Vec3i;

/// How a match is played.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum Mode {
    /// Everyone against everyone; the frag limit or the time limit ends a round.
    #[default]
    Deathmatch,
    /// Two teams contest one zone ([`crate::control`]).
    ControlPoint,
}

impl Mode {
    /// Every mode.
    pub const ALL: [Self; 2] = [Self::Deathmatch, Self::ControlPoint];

    /// Its stable name: command lines, the host's configuration, the preferences.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Deathmatch => "deathmatch",
            Self::ControlPoint => "control-point",
        }
    }

    /// The mode named `name`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.as_str() == name)
    }

    /// Its wire tag.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Deathmatch => 0,
            Self::ControlPoint => 1,
        }
    }

    /// The mode with wire tag `tag`.
    #[must_use]
    pub fn from_tag(tag: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.tag() == tag)
    }
}

/// The teams of a control-point match.
pub const TEAMS: usize = 2;
/// At most this many slots in a control-point match: two teams of six.
pub const MAX_SLOTS: u8 = 12;
/// A team scores a point for every second it holds the zone. Provisional.
pub const POINT_TICKS: u32 = TICK_HZ as u32;
/// The first team to this many points wins the round. Provisional.
pub const TARGET_POINTS: u16 = 120;
/// The zone's radius across the ground (units): 5 m. Provisional.
pub const ZONE_RADIUS_UNITS: i32 = 500;
/// The same on the reactor, whose core and walkway fill the first 5 m. Provisional.
pub const REACTOR_ZONE_RADIUS_UNITS: i32 = 800;
/// How far above the zone's base it reaches (units): 6 m, the floor and the high ground over
/// it. Provisional.
pub const ZONE_HEIGHT_UNITS: i32 = 600;
/// How far below its base a robot's feet still count (units): a robot settling on the floor.
const ZONE_BELOW_UNITS: i32 = 50;

/// The team of `slot` in a control-point match: alternating by slot, even slots team 0 (Blue).
#[must_use]
pub const fn team_of(slot: u8) -> u8 {
    slot % 2
}

/// A team's name.
#[must_use]
pub const fn team_name(team: u8) -> &'static str {
    if team == 0 { "Blue" } else { "Red" }
}

/// The control point's zone: a vertical column standing on `base`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Zone {
    /// The middle of its floor (units).
    pub base: Vec3i,
    /// Its radius across the ground (units).
    pub radius: i32,
    /// How far up it reaches from its base (units).
    pub height: i32,
}

impl Zone {
    /// Whether feet at `feet` (units) stand in it.
    #[must_use]
    pub fn holds(self, feet: Vec3i) -> bool {
        let dx = i64::from(feet.x - self.base.x);
        let dz = i64::from(feet.z - self.base.z);
        let radius = i64::from(self.radius);
        let up = feet.y - self.base.y;
        dx * dx + dz * dz <= radius * radius && up >= -ZONE_BELOW_UNITS && up <= self.height
    }
}

/// The zone of `map` (and of an arena outside the catalog: the middle of its floor). On the
/// assembly works it takes in the floor round the assembly cradle and the gantry bridge's middle
/// over it, the contested high ground. The reactor's core fills the middle, so its zone is the
/// court round it, moving walkway included.
#[must_use]
pub const fn zone_of(map: Option<MapId>) -> Zone {
    Zone {
        base: Vec3i::new(0, 0, 0),
        radius: match map {
            Some(MapId::Reactor) => REACTOR_ZONE_RADIUS_UNITS,
            _ => ZONE_RADIUS_UNITS,
        },
        height: ZONE_HEIGHT_UNITS,
    }
}

/// Who has the zone this tick.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum Holder {
    /// Nobody stands in it.
    #[default]
    Empty,
    /// Only this team stands in it: it scores.
    Team(u8),
    /// Both teams stand in it: nobody scores.
    Contested,
}

/// The control point's state in a round.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ControlPoint {
    pub zone: Zone,
    /// The points a team needs to win the round.
    pub target: u16,
    /// The ticks each team has held the zone this round.
    pub held: [u32; TEAMS],
    /// Who had the zone in the last tick.
    pub holder: Holder,
    /// The round's winner once it is over (`None` before, or for a draw).
    pub won: Option<u8>,
}

impl ControlPoint {
    /// A fresh round's control point on `zone`.
    #[must_use]
    pub const fn new(zone: Zone) -> Self {
        Self {
            zone,
            target: TARGET_POINTS,
            held: [0; TEAMS],
            holder: Holder::Empty,
            won: None,
        }
    }

    /// `team`'s points this round.
    #[must_use]
    pub fn points(&self, team: u8) -> u16 {
        let held = self.held.get(usize::from(team)).copied().unwrap_or(0);
        u16::try_from(held / POINT_TICKS).unwrap_or(u16::MAX)
    }

    /// The team that reached the target, if any.
    #[must_use]
    pub fn reached(&self) -> Option<u8> {
        (0..TEAMS as u8).find(|team| self.points(*team) >= self.target)
    }

    /// The team ahead on points, `None` on a tie.
    #[must_use]
    pub fn ahead(&self) -> Option<u8> {
        match self.points(0).cmp(&self.points(1)) {
            std::cmp::Ordering::Greater => Some(0),
            std::cmp::Ordering::Less => Some(1),
            std::cmp::Ordering::Equal => None,
        }
    }

    /// One tick of the zone: `present` says, per team, whether a living robot of it stands in the
    /// zone. The holder scores the tick.
    pub fn tick(&mut self, present: [bool; TEAMS]) {
        self.holder = match present {
            [false, false] => Holder::Empty,
            [true, true] => Holder::Contested,
            [true, false] => Holder::Team(0),
            [false, true] => Holder::Team(1),
        };
        if let Holder::Team(team) = self.holder {
            self.held[usize::from(team)] += 1;
        }
    }
}
