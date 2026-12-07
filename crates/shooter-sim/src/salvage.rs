//! Battlefield weapon salvage (Atlas D2.i184.1, shooter#184): an intact weapon that comes off a
//! robot (its support destroyed, or the robot itself) lies on the floor as a host-owned item, and
//! a living robot that presses salvage within reach mounts it, through the one build validation,
//! for the rest of its life.
//!
//! - **Items.** While a round is played, every weapon part (the blade and the grapple module
//!   too) a robot loses with health left becomes a [`Salvage`] where the robot stands: its stable
//!   [`Salvage::id`], part type, remaining health and weapon mod. A destroyed weapon (no health
//!   left) leaves nothing. An item lies for at most [`LIFETIME_TICKS`]; past [`MAX_ITEMS`] the
//!   oldest goes; the round's end clears them all. Nothing else makes items: no free parts.
//! - **Claims** ([`crate::player::Intent::salvage`], a press sent once like a repair order).
//!   Each tick, every living robot that pressed claims the nearest item within its reach
//!   ([`REACH_UNITS`], [`REACH_HEIGHT_UNITS`]; nearest by squared whole-unit distance, then the
//!   lowest ID). An item claimed by several goes to the nearest claimant, then the lowest slot;
//!   the others get nothing this tick. Items resolve in their list order, so one item is taken
//!   exactly once.
//! - **Mounting** ([`plan`]). The winner mounts the weapon on the first free socket of its
//!   connected parts (in part-ID and socket order) where the weapon, unturned, faces within
//!   [`FORWARD_COS`] of the robot's forward and the build with it passes
//!   [`crate::robot::Catalog::validate`] (sockets, footprints, part ceiling, build points); it
//!   becomes a new part with the next free [`PartId`], so every other part keeps its ID and
//!   health. With no such socket, it replaces the robot's held weapon on that weapon's socket
//!   when that build is valid: the held weapon drops in its place as an item with its own health
//!   and mod, never discarded. Otherwise the claim is refused and the item stays. The mounted
//!   weapon keeps the item's health and mod; it is the robot's for this life only (it respawns as
//!   its configured build) and comes off again like any part.
//!
//! The host owns all of it; snapshots carry the items and the next ID, so a predicting client
//! and a replay resolve the same claims. Values are provisional (Atlas Q2.i123.2).

use crate::damage::PartDamage;
use crate::physics::Vec3i;
use crate::robot::{Assembly, BETA, Kind, MAX_PARTS, ModId, PartId, PartTypeId, RawMount, RawPart};
use crate::weapons::Weapon;

/// How long an item lies before it is gone: 30 s.
pub const LIFETIME_TICKS: u32 = 30 * 60;
/// The most items at once; past it the oldest goes.
pub const MAX_ITEMS: usize = 16;
/// How far (units, on X and on Z) a robot's feet may be from an item and claim it.
pub const REACH_UNITS: i32 = 150;
/// How far above or below an item the feet may be and claim it.
pub const REACH_HEIGHT_UNITS: i32 = 150;
/// A mounted weapon's muzzle axis must point at least this far forward (the cosine of its angle
/// to the robot's forward, 45°).
pub const FORWARD_COS: f32 = 0.707;

/// An intact weapon lying on the floor ([`crate::salvage`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Salvage {
    /// Its stable identity within the match (from [`crate::Session::next_salvage`]).
    pub id: u16,
    /// Its weapon part type.
    pub kind: PartTypeId,
    /// Its remaining component health (above zero).
    pub health: u16,
    pub modification: Option<ModId>,
    /// Where it lies (whole units).
    pub at: Vec3i,
    /// The slot it came off.
    pub from: u8,
    /// The ticks it still lies.
    pub expires_in: u32,
}

impl Salvage {
    /// The weapon it is.
    #[must_use]
    pub fn weapon(&self) -> Option<Weapon> {
        match BETA.part_type(self.kind)?.kind {
            Kind::Weapon(weapon) => Some(weapon),
            _ => None,
        }
    }

    /// The squared distance (whole units) from it to feet at `feet`, when they are within reach.
    #[must_use]
    pub fn reach(&self, feet: Vec3i) -> Option<i64> {
        let d = [feet.x - self.at.x, feet.y - self.at.y, feet.z - self.at.z];
        (d[0].abs() <= REACH_UNITS && d[2].abs() <= REACH_UNITS && d[1].abs() <= REACH_HEIGHT_UNITS)
            .then(|| {
                d.iter()
                    .map(|axis| i64::from(*axis) * i64::from(*axis))
                    .sum()
            })
    }
}

/// The nearest item of `items` within reach of feet at `feet` (then the lowest ID), by index.
#[must_use]
pub fn nearest(items: &[Salvage], feet: Vec3i) -> Option<usize> {
    items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| Some((item.reach(feet)?, item.id, index)))
        .min()
        .map(|(_, _, index)| index)
}

/// How a robot takes an item ([`plan`]): its new build and part healths, and the weapon it let
/// go of to make room, if any (part type, health, mod).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Mounted {
    pub build: Assembly,
    pub parts: PartDamage,
    /// The part the weapon became.
    pub part: PartId,
    pub replaced: Option<(PartTypeId, u16, Option<ModId>)>,
}

/// How a robot with `build` and `parts`, holding the weapon part `held`, mounts `item`: on a
/// free forward-facing socket of a connected part, else in place of `held`, whichever valid
/// build comes first ([`crate::salvage`]); `None` when neither is valid.
#[must_use]
pub fn plan(
    build: &Assembly,
    parts: &PartDamage,
    held: Option<PartId>,
    item: &Salvage,
) -> Option<Mounted> {
    item.weapon()?;
    let health: Vec<u16> = parts.health().to_vec();
    // On a free socket: a new part after every other, so their IDs and healths stay.
    let next = build
        .parts()
        .iter()
        .map(|part| part.id.0)
        .max()?
        .checked_add(1)?;
    if build.parts().len() < MAX_PARTS {
        for (index, parent) in build.parts().iter().enumerate() {
            if !parts.attached(index) {
                continue;
            }
            let kind = BETA.part_type(parent.kind)?;
            for socket in 0..kind.socket_count() {
                let mut candidate = build.candidate();
                candidate.parts.push(RawPart {
                    id: next,
                    kind: item.kind.0,
                    mount: Some(RawMount {
                        parent: parent.id.0,
                        socket: u8::try_from(socket).ok()?,
                        ..RawMount::default()
                    }),
                    modification: item.modification.map(|id| id.0),
                });
                let Ok(mounted) = BETA.validate(&candidate) else {
                    continue;
                };
                if !forward(&mounted, PartId(next)) {
                    continue;
                }
                let mut health = health.clone();
                health.push(item.health);
                let parts = PartDamage::from_health(&mounted, &health).ok()?;
                return Some(Mounted {
                    build: mounted,
                    parts,
                    part: PartId(next),
                    replaced: None,
                });
            }
        }
    }
    // In place of the held weapon: the same part ID and socket, so every index stays.
    let held = held?;
    let index = build.parts().iter().position(|part| part.id == held)?;
    let old = build.parts()[index];
    if !parts.attached(index) || !matches!(BETA.part_type(old.kind)?.kind, Kind::Weapon(_)) {
        return None;
    }
    let mut candidate = build.candidate();
    let raw = candidate.parts.iter_mut().find(|part| part.id == held.0)?;
    raw.kind = item.kind.0;
    raw.modification = item.modification.map(|id| id.0);
    let mounted = BETA.validate(&candidate).ok()?;
    let mut new_health = health.clone();
    new_health[index] = item.health;
    let new_parts = PartDamage::from_health(&mounted, &new_health).ok()?;
    Some(Mounted {
        build: mounted,
        parts: new_parts,
        part: held,
        replaced: Some((old.kind, health[index], old.modification)),
    })
}

/// Whether part `id` of `build` points its muzzle (its own +Z) within [`FORWARD_COS`] of the
/// robot's forward (+X).
fn forward(build: &Assembly, id: PartId) -> bool {
    crate::mechanics::placements(build)
        .iter()
        .find(|placement| placement.part == id)
        .is_some_and(|placement| {
            let [x, y, z, w] = placement.orientation;
            2.0 * (x * z + w * y) >= FORWARD_COS
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::robot::parts::{LASER, RAIL_GUN};
    use crate::robot::{BRAWLER, STANDARD};

    fn item(kind: PartTypeId, health: u16) -> Salvage {
        Salvage {
            id: 1,
            kind,
            health,
            modification: None,
            at: Vec3i::new(0, 0, 0),
            from: 1,
            expires_in: LIFETIME_TICKS,
        }
    }

    #[test]
    fn a_weapon_mounts_on_a_free_forward_socket_with_its_health() {
        let parts = PartDamage::fresh(&STANDARD);
        let mounted = plan(&STANDARD, &parts, None, &item(LASER.id, 17)).unwrap();
        assert_eq!(mounted.replaced, None);
        assert_eq!(mounted.part, PartId(22));
        assert_eq!(mounted.build.parts().len(), STANDARD.parts().len() + 1);
        assert_eq!(*mounted.parts.health().last().unwrap(), 17);
        // Every other part keeps its ID and health.
        assert_eq!(
            &mounted.parts.health()[..parts.health().len()],
            parts.health()
        );
        assert!(forward(&mounted.build, PartId(22)));
    }

    #[test]
    fn with_no_free_mount_it_replaces_the_held_weapon_or_is_refused() {
        // The brawler's front is full and its budget nearly spent: the laser takes the held
        // flamethrower's socket, which drops with its own health.
        let parts = PartDamage::fresh(&BRAWLER);
        let flame = PartId(6);
        let mounted = plan(&BRAWLER, &parts, Some(flame), &item(LASER.id, 33));
        let mounted = mounted.expect("the laser replaces the flamethrower");
        assert_eq!(mounted.part, flame);
        let (kind, health, _) = mounted.replaced.unwrap();
        assert_eq!((kind, health), (crate::robot::parts::FLAMETHROWER.id, 40));
        // A rail gun is two cells and 20 points: no room on the front, and in place of the
        // flamethrower it is over budget or blocked.
        assert_eq!(plan(&BRAWLER, &parts, None, &item(RAIL_GUN.id, 60)), None);
    }

    #[test]
    fn the_nearest_item_in_reach_is_claimed() {
        let mut far = item(LASER.id, 10);
        far.at = Vec3i::new(140, 0, 0);
        far.id = 1;
        let mut near = item(LASER.id, 10);
        near.at = Vec3i::new(-50, 0, 0);
        near.id = 2;
        let mut out = item(LASER.id, 10);
        out.at = Vec3i::new(400, 0, 0);
        let items = [far, near, out];
        assert_eq!(nearest(&items, Vec3i::new(0, 0, 0)), Some(1));
        assert_eq!(nearest(&items[2..], Vec3i::new(0, 0, 0)), None);
    }
}
