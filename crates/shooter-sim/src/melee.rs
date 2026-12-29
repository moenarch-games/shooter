//! The energy blade (Atlas D2.6; the Q3 defaults): a quick melee swing on its own key, whatever
//! gun is held. A swing leaves the blade where it is mounted: it covers every fighter and dummy
//! whose body is within the blade's reach, arc and height band (2.5 m centre distance across the
//! ground, 4 m for the energy sword, 50° either side of the facing, bodies overlapping 2.65 m below
//! to 35 cm above the blade), strikes each on its part nearest the blade, and needs a clear line
//! from the blade to it past the arena's geometry. A robot with several swings its longest ([`blade`]). Online the fighters are
//! where the swinger saw them, like hitscan ([`crate::session`]).

use crate::damage::PartDamage;
use crate::fixed::{SUBUNITS_PER_UNIT, subunits_per_tick};
use crate::physics::Vec3i;
use crate::player::PLAYER_HALF_EXTENTS;
use crate::robot::parts::ENERGY_SWORD;
use crate::robot::{Assembly, PartId};
use crate::trig;
use crate::weapons::{Instance, Weapon, subunits};

/// What a blade does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Edge {
    /// Damage of one swing.
    pub damage: i32,
    /// How far a swing reaches across the ground (centre to centre), in units.
    pub reach: i32,
    /// What a swing takes (thousandths of an energy point).
    pub energy: u32,
}

/// The energy blade: four swings take a full health pool.
pub const BLADE: Edge = Edge {
    damage: 50,
    reach: 250,
    energy: 5_000,
};
/// The energy sword (owner, 2026-12-29; provisional numbers): longer and stronger, for twice the
/// weight and nearly twice the energy.
pub const SWORD: Edge = Edge {
    damage: 90,
    reach: 400,
    energy: 9_000,
};

/// What the blade part `part` of `build` does.
#[must_use]
pub fn edge(build: &Assembly, part: PartId) -> Edge {
    if build
        .part(part)
        .is_some_and(|part| part.kind == ENERGY_SWORD.id)
    {
        SWORD
    } else {
        BLADE
    }
}

/// The blade a swing uses: the longest one still on, then the lowest part ID.
#[must_use]
pub fn blade(build: &Assembly, parts: &PartDamage) -> Option<Instance> {
    parts
        .instances(build)
        .filter(|instance| instance.weapon == Weapon::EnergyBlade)
        .min_by_key(|instance| (-edge(build, instance.part).reach, instance.part))
}
/// Ticks between two swings: 0.5 s.
pub const SWING_TICKS: u32 = 30;
/// Ticks after a swing before the gun fires again: 0.3 s.
pub const GUN_LOCKOUT_TICKS: u32 = 18;
/// A struck body is shoved 3.75 m/s along the swing's facing (6 before shooter#133's slower walk:
/// a shove stays slower than a walk, so a loaded robot can follow it up)...
pub const KNOCKBACK_SUBUNITS_PER_TICK: i32 = subunits_per_tick(375);
/// ...and lifted 1.8 m/s (2.4 under the old 18 m/s², scaled with gravity's square root as the
/// jumps were, shooter#58: about 16 cm up).
pub const LIFT_SUBUNITS_PER_TICK: i32 = subunits_per_tick(180);
/// Half the horizontal arc a swing covers: 50° either side of the facing (yaw units: a quarter
/// turn is 16 384).
pub const ARC_HALF_WIDTH: u16 = 9_102;
/// The inclusive height band about the blade, in units, that a swing covers: a body is covered when
/// its vertical extent overlaps it.
pub const BAND_UNITS: [i32; 2] = [-265, 35];

/// Whether a swing of a blade at the height of `hilt` by a fighter whose axis runs through it
/// (units), facing `yaw` and reaching `reach`, covers a
/// player-sized body centred at `center` (units), in subunits so positions keep their
/// sub-centimetre precision.
#[must_use]
pub fn covers(hilt: [f32; 3], yaw: u16, reach: i32, center: [f32; 3]) -> bool {
    let point = |units| {
        let [x, y, z] = subunits(units);
        Vec3i::new(x, y, z)
    };
    let half = Vec3i::new(
        PLAYER_HALF_EXTENTS.x * SUBUNITS_PER_UNIT,
        PLAYER_HALF_EXTENTS.y * SUBUNITS_PER_UNIT,
        PLAYER_HALF_EXTENTS.z * SUBUNITS_PER_UNIT,
    );
    swing_covers(
        point(hilt),
        yaw,
        point(center),
        half,
        reach * SUBUNITS_PER_UNIT,
        ARC_HALF_WIDTH,
        BAND_UNITS.map(|band| band * SUBUNITS_PER_UNIT),
    )
}

/// Whether a target centred at `target` with half extents `target_half` lies within `reach`
/// (XZ centre distance) of `feet`, inside `half_width` either side of `facing`, and overlaps the
/// inclusive `band` above `feet`. A target centred on the swinger is always inside the arc.
fn swing_covers(
    feet: Vec3i,
    facing: u16,
    target: Vec3i,
    target_half: Vec3i,
    reach: i32,
    half_width: u16,
    band: [i32; 2],
) -> bool {
    let bottom = i64::from(target.y) - i64::from(target_half.y) - i64::from(feet.y);
    let top = i64::from(target.y) + i64::from(target_half.y) - i64::from(feet.y);
    if top < i64::from(band[0]) || bottom > i64::from(band[1]) {
        return false;
    }
    let [dx, dz] = [
        i64::from(target.x) - i64::from(feet.x),
        i64::from(target.z) - i64::from(feet.z),
    ];
    // Saturates only for positions near opposite ends of the `i32` range, out of every reach.
    let distance_squared = dx.saturating_mul(dx).saturating_add(dz.saturating_mul(dz));
    if distance_squared > i64::from(reach).pow(2) {
        return false;
    }
    // Within reach, so the offset fits `i32` again.
    #[allow(clippy::cast_possible_truncation)]
    let (dx, dz) = (dx as i32, dz as i32);
    let (dir_x, dir_z) = trig::direction(facing);
    // |v| cos(angle to the facing) >= |v| cos(half width), both Q16.
    let along = i64::from(dx) * i64::from(dir_x) + i64::from(dz) * i64::from(dir_z);
    #[allow(clippy::cast_possible_wrap)]
    let length = trig::xz_length(dx, dz) as i64;
    along >= length * i64::from(trig::cos(half_width))
}

/// The knockback (subunits per tick) of a swing facing `yaw`.
#[must_use]
pub fn knockback(yaw: u16) -> [i32; 3] {
    let (x, z) = trig::direction(yaw);
    let scale = |unit| trig::checked_scale(KNOCKBACK_SUBUNITS_PER_TICK, unit).unwrap_or(0);
    [scale(x), LIFT_SUBUNITS_PER_TICK, scale(z)]
}

/// The point of a player-sized box centred at `center` nearest to `eye` (units, the blade): where the
/// blade meets it.
#[must_use]
pub fn contact(eye: [f32; 3], center: [f32; 3]) -> [f32; 3] {
    #[allow(clippy::cast_precision_loss)]
    let half = [
        PLAYER_HALF_EXTENTS.x as f32,
        PLAYER_HALF_EXTENTS.y as f32,
        PLAYER_HALF_EXTENTS.z as f32,
    ];
    [0, 1, 2].map(|axis| eye[axis].clamp(center[axis] - half[axis], center[axis] + half[axis]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swing_covers_reach_arc_and_band() {
        // A blade at eye height.
        let feet = [0.0, 165.0, 0.0];
        // Yaw 0 faces +Z; a body 2 m ahead standing on the same floor.
        assert!(covers(feet, 0, BLADE.reach, [0.0, 90.0, 200.0]));
        // Beyond 2.5 m, behind, or 70° off to the side: not covered.
        assert!(!covers(feet, 0, BLADE.reach, [0.0, 90.0, 260.0]));
        assert!(covers(feet, 0, SWORD.reach, [0.0, 90.0, 260.0]));
        assert!(!covers(feet, 0, BLADE.reach, [0.0, 90.0, -100.0]));
        assert!(!covers(feet, 0, BLADE.reach, [190.0, 90.0, 70.0]));
        // 40° off to the side is inside the 50° half arc.
        assert!(covers(feet, 0, BLADE.reach, [130.0, 90.0, 155.0]));
        // Far above the 2 m band (its feet 2.5 m up) or below it.
        assert!(!covers(feet, 0, BLADE.reach, [0.0, 340.0, 100.0]));
        assert!(!covers(feet, 0, BLADE.reach, [0.0, -200.0, 100.0]));
        // A blade carried 2 m higher reaches a body up there, and one at the knee does not.
        assert!(covers(
            [0.0, 365.0, 0.0],
            0,
            BLADE.reach,
            [0.0, 340.0, 100.0]
        ));
        assert!(!covers(
            [0.0, 50.0, 0.0],
            0,
            BLADE.reach,
            [0.0, 190.0, 100.0]
        ));
        // Standing on the swinger: covered.
        assert!(covers(feet, 0, BLADE.reach, [0.0, 90.0, 0.0]));
    }

    #[test]
    fn knockback_follows_the_facing() {
        let [x, y, z] = knockback(0);
        assert_eq!((x, y), (0, LIFT_SUBUNITS_PER_TICK));
        assert_eq!(z, KNOCKBACK_SUBUNITS_PER_TICK);
    }
}
