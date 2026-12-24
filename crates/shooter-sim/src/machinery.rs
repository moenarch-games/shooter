//! Arena machinery that carries fighters: freight lifts and conveyor belts.
//!
//! - **A timetable, no state.** A lift's height is a function of [`Machinery::clock`] alone,
//!   which counts the match's ticks. The host, a replay and every client agree on it without a
//!   word on the wire: a predicting client takes the clock from the snapshot's tick
//!   ([`Session::adopt_clock`](crate::session::Session::adopt_clock)).
//! - **One solid column.** A lift's deck is modelled down to the pit, so it stands on itself at
//!   every height and nobody is ever under it.
//! - **Riders.** A capsule whose feet are at a deck or a belt moves with it before its own move
//!   is swept ([`Carrier::ride`]). A rising lift also draws a rider overhanging its open ends
//!   inward, clear of the storey above, and pushes away whoever stands against it outside.
//!   What a belt adds never shows in the fighter's own velocity.

use crate::TICK_HZ;
use crate::arena::Piece;
use crate::physics::{BodyId, RigidBody, Vec3i};

/// The lifts' bodies take the IDs from here, a run per lift in order. An arena with lifts keeps
/// its pieces below.
pub const FIRST_LIFT_BODY: u64 = 900;
/// How far (units) feet may be from a deck and still ride it: the reach the capsule settles onto
/// the ground by.
const RIDE_REACH: f32 = 5.0;
/// How fast (units a tick) a rising lift draws an overhanging rider in: 72 units before the deck
/// has risen the 76 a robot has to spare under the storey above.
const CENTRING: f32 = 1.5;

/// A lift between two storeys: waits below, rises, waits above, comes down.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Lift {
    /// What moves, at the lower stop: centre and half extents. The deck's column comes first.
    pub boxes: Vec<(Vec3i, Vec3i)>,
    /// How far up the upper stop is (units).
    pub rise: i32,
    /// The ticks a ride takes.
    pub travel: u32,
    /// The ticks it waits at each stop.
    pub dwell: u32,
    /// How far into its round it is at clock 0 (ticks).
    pub phase: u32,
}

/// Where a lift stands in its round.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stop {
    Lower,
    Upper,
    Moving,
}

impl Lift {
    /// The ticks of one round.
    #[must_use]
    pub const fn round(&self) -> u32 {
        2 * (self.travel + self.dwell)
    }

    fn at(&self, clock: u32) -> u32 {
        clock.wrapping_add(self.phase) % self.round()
    }

    /// The stop it waits at, at `clock`.
    #[must_use]
    pub fn stop(&self, clock: u32) -> Stop {
        let at = self.at(clock);
        let upper = self.dwell + self.travel;
        if at <= self.dwell {
            Stop::Lower
        } else if (upper..=upper + self.dwell).contains(&at) {
            Stop::Upper
        } else {
            Stop::Moving
        }
    }

    /// How far (units) above its lower stop it is at `clock`, easing in and out of its stops.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn height(&self, clock: u32) -> f32 {
        let at = self.at(clock);
        let upper = self.dwell + self.travel;
        let ridden = if at <= upper {
            at.saturating_sub(self.dwell)
        } else {
            self.travel - at.saturating_sub(upper + self.dwell).min(self.travel)
        };
        let part = ridden as f32 / self.travel as f32;
        self.rise as f32 * (part * part * (3.0 - 2.0 * part))
    }

    /// The deck's top at the lower stop.
    #[must_use]
    pub fn deck(&self) -> i32 {
        let (center, half) = self.boxes[0];
        center.y + half.y
    }
}

/// A belt's running surface.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Belt {
    /// The middle of its top.
    pub center: Vec3i,
    /// Half its footprint on X and Z.
    pub half: [i32; 2],
    /// How fast it runs on X and Z (units a second).
    pub speed: [i32; 2],
}

/// The arena's lifts and belts as they stand at [`Machinery::clock`].
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Machinery {
    pub lifts: Vec<Lift>,
    pub belts: Vec<Belt>,
    /// The match tick they stand at.
    pub clock: u32,
}

impl Machinery {
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.lifts.is_empty() && self.belts.is_empty()
    }

    /// The lifts' boxes where they stand, as static bodies in body-ID order.
    #[allow(clippy::cast_precision_loss)]
    pub fn bodies(&self) -> impl Iterator<Item = RigidBody> + '_ {
        self.lifts
            .iter()
            .flat_map(|lift| {
                let height = lift.height(self.clock);
                lift.boxes.iter().map(move |&(center, half)| {
                    (
                        [center.x as f32, center.y as f32 + height, center.z as f32],
                        half,
                    )
                })
            })
            .zip(FIRST_LIFT_BODY..)
            .map(|((position, half), id)| RigidBody::fixed_at(BodyId(id), position, half))
    }

    /// The lifts' boxes where they stand, to the whole unit: what a bot's walk meets.
    #[allow(clippy::cast_possible_truncation)]
    pub fn pieces(&self) -> impl Iterator<Item = Piece> + '_ {
        self.lifts.iter().flat_map(|lift| {
            let height = lift.height(self.clock).round() as i32;
            lift.boxes.iter().map(move |&(center, half)| Piece::Block {
                center: Vec3i::new(center.x, center.y + height, center.z),
                half,
            })
        })
    }

    /// What carries riders over the tick from the clock to the next.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn carriers(&self) -> Vec<Carrier> {
        let area = |center: Vec3i, half: [i32; 2]| Carrier {
            center: [center.x as f32, center.z as f32],
            half: half.map(|v| v as f32),
            top: 0.0,
            rise: 0.0,
            drift: [0.0; 2],
        };
        self.lifts
            .iter()
            .map(|lift| {
                let (center, half) = lift.boxes[0];
                let height = lift.height(self.clock);
                Carrier {
                    top: lift.deck() as f32 + height,
                    rise: lift.height(self.clock.wrapping_add(1)) - height,
                    ..area(center, [half.x, half.z])
                }
            })
            .chain(self.belts.iter().map(|belt| Carrier {
                top: belt.center.y as f32,
                drift: belt.speed.map(|v| v as f32 / f32::from(TICK_HZ)),
                ..area(belt.center, belt.half)
            }))
            .collect()
    }

    /// The lift whose deck feet at `feet` stand on.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn under(&self, feet: Vec3i) -> Option<&Lift> {
        self.lifts.iter().find(|lift| {
            let (center, half) = lift.boxes[0];
            (feet.x - center.x).abs() <= half.x
                && (feet.z - center.z).abs() <= half.z
                && (feet.y as f32 - lift.deck() as f32 - lift.height(self.clock)).abs()
                    <= RIDE_REACH
        })
    }

    /// Whether `point` (units) lies on or in a lift about to move: a hook set there lets go.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn sheds(&self, point: [f32; 3]) -> bool {
        self.lifts.iter().any(|lift| {
            let height = lift.height(self.clock);
            lift.height(self.clock.wrapping_add(1)).to_bits() != height.to_bits()
                && lift.boxes.iter().any(|&(center, half)| {
                    let at = [center.x as f32, center.y as f32 + height, center.z as f32];
                    let half = [half.x, half.y, half.z].map(|v| v as f32 + 1.0);
                    (0..3).all(|axis| (point[axis] - at[axis]).abs() <= half[axis])
                })
        })
    }

    /// Where something lying at `at` lies a tick on: on a deck it goes along.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    pub fn carried(&self, at: Vec3i) -> Vec3i {
        self.under(at).map_or(at, |lift| {
            let top = lift.deck() as f32 + lift.height(self.clock.wrapping_add(1));
            Vec3i::new(at.x, top.round() as i32, at.z)
        })
    }
}

/// A surface that carries what stands on it for one tick (units and units a tick).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carrier {
    /// Its footprint on X and Z.
    pub center: [f32; 2],
    pub half: [f32; 2],
    /// Its top before the tick.
    pub top: f32,
    /// How far the top moves up.
    pub rise: f32,
    /// How far it takes a rider on X and Z.
    pub drift: [f32; 2],
}

impl Carrier {
    /// How far it moves a capsule of `radius` with its feet at `feet`, itself climbing `climb`
    /// this tick: straight up, and along X and Z.
    #[must_use]
    pub fn ride(&self, feet: [f32; 3], radius: f32, climb: f32) -> (f32, [f32; 2]) {
        const STILL: (f32, [f32; 2]) = (0.0, [0.0; 2]);
        if (feet[1] - self.top).abs() > RIDE_REACH + radius || climb > self.rise.max(0.0) {
            return STILL;
        }
        let off = [feet[0] - self.center[0], feet[2] - self.center[1]];
        let over = [off[0].abs() - self.half[0], off[1].abs() - self.half[1]];
        // Past the edge a capsule rests on its round end, with its feet that much lower.
        let past = over[0].max(over[1]).clamp(0.0, radius);
        let sunk = radius - (radius * radius - past * past).sqrt();
        if feet[1] > self.top + RIDE_REACH || feet[1] < self.top - sunk - RIDE_REACH {
            return STILL;
        }
        if over[0] <= 0.0 && over[1] <= 0.0 {
            let mut drift = self.drift;
            if self.rise > 0.0 {
                for axis in 0..2 {
                    let room = (self.half[axis] - radius).max(0.0);
                    let out = off[axis].abs() - room;
                    if out > 0.0 {
                        drift[axis] -= out.min(CENTRING).copysign(off[axis]);
                    }
                }
            }
            return (self.rise, drift);
        }
        if over[0] >= radius || over[1] >= radius {
            return STILL;
        }
        // A belt lets go only of what no longer rests on its end.
        if self.rise > 0.0 {
            let axis = usize::from(over[1] > over[0]);
            let mut drift = [0.0; 2];
            drift[axis] = (radius - over[axis]).min(CENTRING).copysign(off[axis]);
            return (0.0, drift);
        }
        (0.0, self.drift)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lift() -> Lift {
        Lift {
            boxes: vec![(Vec3i::new(0, -150, 0), Vec3i::new(159, 150, 200))],
            rise: 300,
            travel: 240,
            dwell: 180,
            phase: 0,
        }
    }

    #[test]
    fn a_round_visits_both_stops_without_a_jump() {
        let lift = lift();
        assert_eq!(lift.round(), 840);
        let mut fastest = 0.0_f32;
        for clock in 0..2 * lift.round() {
            let height = lift.height(clock);
            assert!((0.0..=300.0).contains(&height));
            fastest = fastest.max((lift.height(clock + 1) - height).abs());
            match lift.stop(clock) {
                Stop::Lower => assert!(height == 0.0, "{clock}"),
                Stop::Upper => assert!((height - 300.0).abs() < f32::EPSILON, "{clock}"),
                Stop::Moving => assert!(height > 0.0 && height < 300.0, "{clock}"),
            }
        }
        // A capsule follows the ground down by at most the ride's reach.
        assert!(fastest > 1.0 && fastest < 2.0, "{fastest}");
        let late = Lift {
            phase: 420,
            ..lift.clone()
        };
        assert_eq!(late.stop(0), Stop::Upper);
        assert_eq!(lift.stop(0), Stop::Lower);
    }

    #[test]
    fn a_carrier_takes_only_what_stands_on_it() {
        let deck = Carrier {
            center: [0.0; 2],
            half: [159.0, 200.0],
            top: 100.0,
            rise: 1.0,
            drift: [0.0; 2],
        };
        assert_eq!(deck.ride([0., 100., 0.], 40., 0.), (1.0, [0.0; 2]));
        // Overhanging an open end it is drawn in, at most a step.
        assert_eq!(deck.ride([0., 100., 190.], 40., 0.), (1.0, [0.0, -1.5]));
        assert_eq!(deck.ride([0., 100., -160.5], 40., 0.), (1.0, [0.0, 0.5]));
        // Against it outside, it is pushed away. Clear of it, above it or jumping, nothing.
        assert_eq!(deck.ride([0., 100., 220.], 40., 0.), (0.0, [0.0, 1.5]));
        for (feet, climb) in [
            ([0., 100., 241.], 0.),
            ([0., 106., 0.], 0.),
            ([0., 90., 0.], 0.),
            ([0., 100., 0.], 7.),
        ] {
            assert_eq!(deck.ride(feet, 40., climb), (0.0, [0.0; 2]), "{feet:?}");
        }
        let belt = Carrier {
            rise: 0.0,
            drift: [0.0, 5.0],
            ..deck
        };
        assert_eq!(belt.ride([0., 100., 190.], 40., 0.), (0.0, [0.0, 5.0]));
        assert_eq!(belt.ride([0., 100., 239.], 40., 0.), (0.0, [0.0, 5.0]));
        assert_eq!(belt.ride([0., 100., 241.], 40., 0.), (0.0, [0.0; 2]));
    }
}
