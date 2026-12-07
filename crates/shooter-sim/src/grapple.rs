//! The grapple hook (Atlas D2.i104.1, D2.i104.2): an optional socket-mounted robot module
//! (`weapon.grapple-hook` in [`crate::robot::BETA`], build points and mass like any part) on its
//! own key ([`crate::player::Intent::grapple`]), never a gun in the rotation. Fired from the
//! module's muzzle toward the camera's target ([`crate::aim`]) at arena geometry, it reels the
//! robot toward the hit point while the rope keeps it within its length, so momentum across the
//! rope swings it round the anchor: pull and swing at once. Each hook costs the module's
//! activation energy from the shared pool ([`crate::energy`]) and waits its refire
//! ([`crate::weapons::Weapon::refire_ticks`]); a robot whose module is lost or cut off cannot
//! hook, and a set hook lets go the tick it loses the module, its key is released or it dies.
//! Fighters are never hooked. Reach and interval are provisional tuning, not approved values.
//!
//! The rope is tied at the module: its muzzle where the robot carries it, on the body the
//! simulation has the module on ([`crate::Fighter::rope_tie`]), measures the rope's length and
//! span, so a module mounted high, low or to one side hangs and swings from there.
//!
//! A deterministic stand-in for a rope joint: each tick before the world steps, [`Hook::pull`]
//! adds the reel's acceleration toward the anchor to the robot's velocity and removes any that
//! would stretch the rope between the module and the anchor; the movement drive sets the result
//! on the mechanical robot ([`crate::mechanics::Mechanics::drive`]) and the articulated world
//! resolves every collision. [`Hook::pull`] is the whole seam: a rope joint on the robot's root
//! body could replace it.
//!
//! Everything is integer: positions and velocities in subunits, lengths integer square roots.

use crate::arena::FIRST_PLAYER_BODY;
use crate::fixed::subunits_per_tick;
use crate::physics::{BodyId, SUBUNITS_PER_UNIT, Vec3i, World};
use crate::trig;
use crate::weapons::{self, subunits};

/// The hook reaches 30 m.
pub const RANGE_UNITS: i32 = 3_000;
/// The reel pulls at two and a half times [`crate::player::GRAVITY`]: 24.6 m/s² (scaled with
/// gravity, shooter#58, so a reel and a swing follow the paths they did under 18 m/s²).
pub const PULL_SUBUNITS_PER_TICK: i32 = -crate::player::GRAVITY.y * 5 / 2;
/// The pull never takes the player past 17.7 m/s (swings may carry more from a fall): 24 m/s
/// under 18 m/s² scaled with gravity's square root.
pub const MAX_PULL_SPEED_SUBUNITS_PER_TICK: i32 = subunits_per_tick(1_770);
/// The reel stops 1 m from the anchor; the player hangs there until they let go.
pub const MIN_LENGTH_UNITS: i32 = 100;

/// A hook set in the arena: part of the simulation state a server owns and a client predicts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Hook {
    /// Where it holds, in subunits.
    pub anchor: [i32; 3],
    /// The rope's length, in subunits: it only ever shortens.
    pub length: i32,
}

/// Whether a hook can hold on `body`: arena geometry only, never fighters or dummies.
#[must_use]
pub const fn holds_on(body: BodyId) -> bool {
    body.0 < FIRST_PLAYER_BODY
}

fn distance(offset: [i64; 3]) -> i64 {
    #[allow(clippy::cast_sign_loss)]
    let squared = offset.iter().map(|axis| axis * axis).sum::<i64>() as u64;
    #[allow(clippy::cast_possible_wrap)]
    let length = trig::isqrt(squared) as i64;
    length
}

fn narrow(value: i64) -> i32 {
    i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX })
}

impl Hook {
    /// Fires a hook from the module's muzzle `from` (units) along the Q16 `direction`, ignoring
    /// `owner`: set where it first meets arena geometry within [`RANGE_UNITS`], or `None` with
    /// where the shot ended (a miss, or a fighter or dummy in the way). The rope is tied at the
    /// module ([`Hook::pull`]): its length is the muzzle's distance to the anchor.
    #[must_use]
    pub fn fire(
        world: &World,
        from: [f32; 3],
        direction: [i32; 3],
        owner: BodyId,
    ) -> (Option<Self>, weapons::Trace) {
        let trace = weapons::trace(world, from, direction, RANGE_UNITS, owner, |_| true);
        let hook = trace.hit.filter(|hit| holds_on(hit.body)).map(|_| {
            let anchor = subunits(trace.end);
            let from = subunits(from);
            let offset = [0, 1, 2].map(|axis| i64::from(anchor[axis] - from[axis]));
            Self {
                anchor,
                length: narrow(distance(offset)),
            }
        });
        (hook, trace)
    }

    /// The anchor in units.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn anchor_units(&self) -> [f32; 3] {
        self.anchor
            .map(|axis| axis as f32 / SUBUNITS_PER_UNIT as f32)
    }

    /// One tick of rope on a body moving at `velocity` (subunits per tick) whose grapple module
    /// ties the rope at `tie` (units: the module's muzzle where the robot carries it now,
    /// [`crate::Fighter::rope_tie`]): reels the rope in, and returns the velocity pulled toward
    /// the anchor without any part that would stretch the rope past its length. Call after the
    /// body's own movement and before the world steps.
    #[must_use]
    pub fn pull(&mut self, velocity: Vec3i, tie: [f32; 3]) -> Vec3i {
        let from = subunits(tie);
        let offset = [0, 1, 2].map(|axis| i64::from(self.anchor[axis] - from[axis]));
        let span = distance(offset);
        if span == 0 {
            return velocity;
        }
        let min_length = i64::from(MIN_LENGTH_UNITS * SUBUNITS_PER_UNIT);
        let mut v = [velocity.x, velocity.y, velocity.z].map(i64::from);
        // The reel: pull toward the anchor until the pull's own speed limit.
        let toward = |v: &[i64; 3]| v.iter().zip(&offset).map(|(v, o)| v * o).sum::<i64>() / span;
        if span > min_length && toward(&v) < i64::from(MAX_PULL_SPEED_SUBUNITS_PER_TICK) {
            for axis in 0..3 {
                v[axis] += offset[axis] * i64::from(PULL_SUBUNITS_PER_TICK) / span;
            }
        }
        // The rope: never further than its length. Outward speed goes (the swing keeps the
        // rest), and a rope stretched by last tick's gravity draws the body back in.
        let length = i64::from(self.length);
        if span >= length {
            let inward = toward(&v);
            let wanted = (span - length).min(i64::from(MAX_PULL_SPEED_SUBUNITS_PER_TICK));
            if inward < wanted {
                for axis in 0..3 {
                    v[axis] += offset[axis] * (wanted - inward) / span;
                }
            }
        }
        // Reel in: the rope shortens to the distance reached, down to its minimum.
        self.length = narrow(span.max(min_length).min(length));
        Vec3i::new(narrow(v[0]), narrow(v[1]), narrow(v[2]))
    }
}
