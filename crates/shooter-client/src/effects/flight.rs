//! Rockets between ticks. A snapshot says where each one is and how old, not which is which or
//! where it is headed: that follows from the shots and from where they were before.

use super::units;
use crate::ordnance::Flying;
use render_engine::glam::Vec3;
use shooter_sim::TICK_HZ;
use shooter_sim::weapons::ROCKET_SPEED_UNITS_PER_SECOND;
use shooter_sim::wire::RocketState;

/// How far off its straight way (metres) a rocket may turn up and still be the same one.
const STRAY: f32 = 0.35;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rocket {
    from: Vec3,
    at: Vec3,
    forward: Option<Vec3>,
    age: u32,
}

#[derive(Default)]
pub(super) struct Flight(Vec<Rocket>);

impl Flight {
    /// Takes over a tick's rockets, `launched` this tick from a muzzle (metres) one way.
    pub fn tick(&mut self, launched: &[(Vec3, Vec3)], rockets: &[RocketState]) {
        #[allow(clippy::cast_precision_loss)]
        let step = ROCKET_SPEED_UNITS_PER_SECOND as f32 * 0.01 / f32::from(TICK_HZ);
        let before = std::mem::take(&mut self.0);
        // Two in one spot are still two.
        let mut taken = vec![false; before.len()];
        self.0 = rockets
            .iter()
            .map(|rocket| {
                let at = units(rocket.position);
                #[allow(clippy::cast_precision_loss)]
                let stray = |from: Vec3, forward: Option<Vec3>, ticks: u32| {
                    let run = step * ticks as f32;
                    let off = forward.map_or_else(
                        || (from.distance(at) - run).abs(),
                        |forward| (from + forward * run).distance(at),
                    );
                    (off < STRAY).then_some(off)
                };
                let same = before
                    .iter()
                    .enumerate()
                    .filter(|(index, was)| !taken[*index] && was.age < rocket.age)
                    .filter_map(|(index, was)| {
                        let off = stray(was.at, was.forward, rocket.age - was.age)?;
                        Some((off, was.at, was.forward, Some(index)))
                    });
                let new = launched.iter().filter_map(|&(from, forward)| {
                    // It has flown for a tick, or not at all.
                    let off = stray(from, Some(forward), rocket.age)
                        .or_else(|| stray(from, Some(forward), rocket.age + 1))?;
                    Some((off, from, Some(forward), None))
                });
                let known = same.chain(new).min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((.., Some(index))) = known {
                    taken[index] = true;
                }
                let (from, forward) = known.map_or((at, None), |(_, from, forward, _)| {
                    (from, forward.or_else(|| (at - from).try_normalize()))
                });
                Rocket {
                    from,
                    at,
                    forward,
                    age: rocket.age,
                }
            })
            .collect();
    }

    /// The way each covered in the last tick, and its age (ticks).
    pub fn stretches(&self) -> impl Iterator<Item = (Vec3, Vec3, u32)> + '_ {
        self.0
            .iter()
            .map(|rocket| (rocket.from, rocket.at, rocket.age))
    }

    /// The rockets `blend` (0 to 1) of the way through the last tick.
    pub fn at(&self, blend: f32) -> Vec<Flying> {
        #[allow(clippy::cast_precision_loss)]
        let age = |rocket: &Rocket| (rocket.age as f32 + blend) / f32::from(TICK_HZ);
        self.0
            .iter()
            .map(|rocket| Flying {
                at: rocket.from.lerp(rocket.at, blend),
                forward: rocket.forward,
                age: age(rocket),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossing_rockets_keep_their_way_and_a_stranger_finds_his() {
        let state = |at: Vec3, age| RocketState {
            position: (at * 100.0).to_array(),
            age,
        };
        let step = 0.4;
        let (a, b) = (Vec3::X, Vec3::Z);
        let mut flight = Flight::default();
        // Two that meet in the middle, launched in the same tick.
        let starts = [(a * -0.8, a), (b * -0.8, b)];
        flight.tick(&starts, &starts.map(|(from, _)| state(from, 0)));
        for age in 1..5_u32 {
            #[allow(clippy::cast_precision_loss)]
            let run = step * age as f32;
            flight.tick(&[], &starts.map(|(from, way)| state(from + way * run, age)));
            let ways: Vec<_> = flight.at(1.0).iter().map(|r| r.forward.unwrap()).collect();
            assert!(ways[0].dot(a) > 0.99 && ways[1].dot(b) > 0.99, "{age}");
        }
        // One seen for the first time in flight has no way yet, and has one a tick later.
        let mut flight = Flight::default();
        flight.tick(&[], &[state(Vec3::Y, 30)]);
        assert_eq!(flight.at(0.5)[0].forward, None);
        flight.tick(&[], &[state(Vec3::Y + a * step, 31)]);
        let seen = flight.at(0.5)[0];
        assert!(seen.forward.unwrap().dot(a) > 0.99);
        assert!(seen.at.distance(Vec3::Y + a * step / 2.0) < 1e-4);
        flight.tick(&[], &[]);
        assert!(flight.at(0.0).is_empty());
    }
}
