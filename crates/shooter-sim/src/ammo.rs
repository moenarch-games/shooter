//! Typed ammunition (Atlas D2.i185.1, shooter#185): the weapons the catalog says are fed
//! ([`crate::robot::PartType::feeds`]: the rocket launcher rockets, the shotgun shells, the rifle bullets) take one
//! round of their ammunition a shot, beside the energy every shot costs; unfed weapons and the
//! blade take none.
//!
//! - **Storage.** A robot's rounds of each type live in the magazines of its connected parts
//!   ([`crate::robot::PartType::magazine`]: each fed weapon carries one, and racks add more);
//!   [`capacity`] sums them. A robot spawns full. A part lost takes its share of the rounds with
//!   it ([`shrink`], as a lost tank takes its fuel), so nothing is counted twice; a weapon mounted
//!   during a life (salvage) brings an empty magazine.
//! - **Shots.** A fed shot is granted only with a round of its type left, and takes exactly one
//!   when it is granted (its energy paid too); a refused shot takes nothing. Every copy of a
//!   weapon draws on the one pool of its type.
//! - **Drops.** A robot that dies with rounds left drops them where its feet were, while a round
//!   is played and unless it fell out of the arena, as an [`AmmoDrop`]. Any living robot within
//!   reach ([`crate::pickups::reach`]) with room for some takes what fits (capped at its
//!   capacity), the nearest first, then the lowest slot; what does not fit stays. A drop lies
//!   [`DROP_LIFETIME_TICKS`]; past [`MAX_DROPS`] the oldest goes; the round's end clears them.
//!
//! An arena's ammunition stations refill the magazines too ([`crate::resupply`], shooter#129).
//! Values are provisional (Atlas Q2.i123.2).

use crate::damage::PartDamage;
use crate::physics::Vec3i;
use crate::robot::{Ammo, Assembly, BETA, PartId};

/// Rounds of each [`Ammo`] type, by [`Ammo::index`].
pub type Rounds = [u16; Ammo::ALL.len()];

/// How long dropped ammunition lies: 30 s.
pub const DROP_LIFETIME_TICKS: u32 = 30 * 60;
/// The most drops at once; past it the oldest goes.
pub const MAX_DROPS: usize = 16;

/// What the connected parts of `build` (with `parts`) hold of each type.
#[must_use]
pub fn capacity(build: &Assembly, parts: &PartDamage) -> Rounds {
    let mut capacity: Rounds = [0; Ammo::ALL.len()];
    for (index, part) in build.parts().iter().enumerate() {
        if !parts.attached(index) {
            continue;
        }
        if let Some(magazine) = BETA.part_type(part.kind).and_then(|kind| kind.magazine) {
            let slot = &mut capacity[magazine.ammo.index()];
            *slot = slot.saturating_add(magazine.capacity);
        }
    }
    capacity
}

/// The ammunition part `part` of `build` fires, if it is fed.
#[must_use]
pub fn feeds(build: &Assembly, part: PartId) -> Option<Ammo> {
    BETA.part_type(build.part(part)?.kind)?.feeds
}

/// The rounds left when the capacity shrinks from `before` to `after` (a part lost): each type
/// loses the lost magazines' share (rounded up), and never holds more than fits.
#[must_use]
pub fn shrink(before: Rounds, after: Rounds, rounds: Rounds) -> Rounds {
    std::array::from_fn(|index| {
        let (whole, left, held) = (before[index], after[index], rounds[index]);
        if left >= whole || whole == 0 {
            return held.min(left);
        }
        let share = (u32::from(held) * u32::from(whole - left)).div_ceil(u32::from(whole));
        u16::try_from(u32::from(held).saturating_sub(share))
            .unwrap_or(u16::MAX)
            .min(left)
    })
}

/// Takes a round of `ammo` from `rounds` if one is left: whether it did.
pub fn take(rounds: &mut Rounds, ammo: Ammo) -> bool {
    let left = &mut rounds[ammo.index()];
    if *left == 0 {
        return false;
    }
    *left -= 1;
    true
}

/// Whether `weapon`'s shots have rounds in `rounds`: an unfed weapon always, a fed one while
/// its ammunition is left (the bots switch away from an empty one, shooter#185).
#[must_use]
pub fn loaded(rounds: &Rounds, weapon: crate::weapons::Weapon) -> bool {
    BETA.parts
        .iter()
        .filter(|kind| kind.kind == crate::robot::Kind::Weapon(weapon))
        .all(|kind| kind.feeds.is_none_or(|ammo| rounds[ammo.index()] > 0))
}

/// Ammunition a dead robot dropped ([`crate::ammo`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct AmmoDrop {
    /// Where it lies (whole units): the dead robot's feet.
    pub at: Vec3i,
    pub rounds: Rounds,
    /// The slot that dropped it.
    pub from: u8,
    /// The ticks it still lies.
    pub expires_in: u32,
}

impl AmmoDrop {
    /// The squared distance (whole units) from it to feet at `feet`, when they are in reach.
    #[must_use]
    pub fn reach(&self, feet: Vec3i) -> Option<i64> {
        crate::pickups::reach(self.at, feet)
    }
}

/// Moves what fits of `drop` into `rounds` (up to `capacity`): what moved.
pub fn refill(rounds: &mut Rounds, capacity: Rounds, drop: &mut AmmoDrop) -> Rounds {
    std::array::from_fn(|index| {
        let room = capacity[index].saturating_sub(rounds[index]);
        let moved = room.min(drop.rounds[index]);
        rounds[index] += moved;
        drop.rounds[index] -= moved;
        moved
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::robot::{HEAVY, ROCKET_POD, STANDARD};

    #[test]
    fn magazines_add_up_from_the_connected_parts() {
        // Four launchers of six; the standard build's shotgun sixteen shells.
        assert_eq!(
            capacity(&ROCKET_POD, &PartDamage::fresh(&ROCKET_POD)),
            [0, 24, 0]
        );
        assert_eq!(
            capacity(&STANDARD, &PartDamage::fresh(&STANDARD)),
            [16, 0, 72]
        );
        assert_eq!(capacity(&HEAVY, &PartDamage::fresh(&HEAVY)), [0, 6, 0]);
    }

    #[test]
    fn a_lost_magazine_takes_its_share_and_a_take_needs_a_round() {
        assert_eq!(shrink([16, 24, 0], [16, 18, 0], [16, 20, 0]), [16, 15, 0]);
        assert_eq!(shrink([16, 6, 0], [0, 6, 0], [3, 6, 0]), [0, 6, 0]);
        let mut rounds = [0, 1, 0];
        assert!(!take(&mut rounds, Ammo::Shells));
        assert!(take(&mut rounds, Ammo::Rockets));
        assert_eq!(rounds, [0, 0, 0]);
    }

    #[test]
    fn a_refill_takes_only_what_fits() {
        let mut drop = AmmoDrop {
            at: Vec3i::new(0, 0, 0),
            rounds: [10, 5, 0],
            from: 1,
            expires_in: DROP_LIFETIME_TICKS,
        };
        let mut rounds = [12, 0, 0];
        assert_eq!(refill(&mut rounds, [16, 6, 0], &mut drop), [4, 5, 0]);
        assert_eq!((rounds, drop.rounds), ([16, 5, 0], [6, 0, 0]));
    }
}
