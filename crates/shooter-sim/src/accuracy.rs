//! Movement accuracy (shooter#133, Atlas D2.i133.1): a robot's shots stray with how unsteady it
//! is. Moving makes it unsteady in proportion to its speed against a sprint, and being airborne
//! fully; standing, or crouch-walking, it settles again within about 0.3 s. Each hitscan beam,
//! rocket and shotgun blast leaves along its aim turned by a seeded offset within
//! [`MAX_SPREAD`] times the unsteadiness, the same on the host, a predicting client and a replay.
//! Damage, refire and time to kill on a standing target are unchanged. Provisional.

use crate::robot::PartId;

/// The widest stray (`crate::trig` angle units, yaw and pitch alike): about 2.5°, at a sprint or
/// in the air.
pub const MAX_SPREAD: i32 = 455;
/// The unsteadiness a still robot loses a tick, in thousandths: fully unsteady to settled in 18
/// ticks (0.3 s).
pub const SETTLE_PER_TICK: u16 = 56;
/// Slower than this over the ground (units a second) a robot stands: its legs' sway and a
/// landing's settle do not unsteady it.
pub const STANDING_SPEED: f32 = 50.0;

/// The unsteadiness (thousandths) after a tick that left a robot moving at `speed` (units a
/// second, over the ground), `airborne` or not, `crouched` or not: at least what that tick
/// makes it, else what it was settling by [`SETTLE_PER_TICK`].
#[must_use]
pub fn unsteadiness(previous: u16, speed: f32, airborne: bool, crouched: bool) -> u16 {
    let now = if airborne {
        1_000
    } else if crouched || speed < STANDING_SPEED {
        0
    } else {
        let sprint = crate::player::SPRINT_SPEED_UNITS_PER_SECOND as f32;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let permille = (speed.max(0.0) * 1_000.0 / sprint).min(1_000.0) as u16;
        permille
    };
    now.max(previous.saturating_sub(SETTLE_PER_TICK))
}

/// The seed of a shot's stray: the aim it was fired along, the weapon copy and tube it left and
/// where its robot stood (whole units): what a host and a client predicting the robot share
/// exactly, whatever their tick counts.
#[must_use]
pub fn seed(yaw: u16, pitch: i16, part: PartId, tube: u8, feet: [i32; 3]) -> u64 {
    #[allow(clippy::cast_sign_loss)]
    let at = |value: i32| u64::from(value as u32);
    (u64::from(yaw) << 48)
        ^ (u64::from(pitch as u16) << 32)
        ^ (u64::from(part.0) << 24)
        ^ (u64::from(tube) << 16)
        ^ at(feet[0]).rotate_left(5)
        ^ at(feet[1]).rotate_left(23)
        ^ at(feet[2]).rotate_left(41)
}

/// The aim (`yaw`, `pitch`) a shot leaves along when its robot is `unsteady` (thousandths):
/// turned by up to [`MAX_SPREAD`] times the unsteadiness each way, by `seed`, in the match's
/// `handling` thousandths of it ([`crate::handling::Handling::spread`], shooter#223).
#[must_use]
pub fn stray(yaw: u16, pitch: i16, unsteady: u16, seed: u64, handling: u16) -> (u16, i16) {
    let spread = crate::handling::Handling::scale(
        MAX_SPREAD * i32::from(unsteady.min(1_000)) / 1_000,
        handling,
    );
    if spread == 0 {
        return (yaw, pitch);
    }
    let mut rng = crate::rng::Rng::from_state(seed ^ 0x5eed_a11c_u64);
    let width = u32::try_from(2 * spread + 1).unwrap_or(1);
    let offset = |rng: &mut crate::rng::Rng| i32::try_from(rng.below(width)).unwrap_or(0) - spread;
    let (dyaw, dpitch) = (offset(&mut rng), offset(&mut rng));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let yaw = yaw.wrapping_add(dyaw as i16 as u16);
    let limit = i32::from(crate::weapons::MAX_PITCH);
    #[allow(clippy::cast_possible_truncation)]
    let pitch = (i32::from(pitch) + dpitch).clamp(-limit, limit) as i16;
    (yaw, pitch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_and_flying_make_it_unsteady_and_standing_settles_it() {
        let sprint = crate::player::SPRINT_SPEED_UNITS_PER_SECOND as f32;
        assert_eq!(unsteadiness(0, 0.0, false, false), 0);
        assert_eq!(unsteadiness(0, sprint, false, false), 1_000);
        assert_eq!(unsteadiness(0, sprint / 2.0, false, false), 500);
        assert_eq!(unsteadiness(0, 0.0, true, false), 1_000);
        assert_eq!(
            unsteadiness(1_000, sprint, false, true),
            1_000 - SETTLE_PER_TICK
        );
        let mut unsteady = 1_000;
        for _ in 0..18 {
            unsteady = unsteadiness(unsteady, 0.0, false, false);
        }
        assert_eq!(unsteady, 0);
    }

    #[test]
    fn a_steady_shot_goes_where_it_is_aimed_and_an_unsteady_one_strays_within_the_spread() {
        assert_eq!(stray(1_000, 50, 0, 7, 1_000), (1_000, 50));
        let mut strayed = 0;
        for shot in 0..200i32 {
            let (yaw, pitch) = stray(
                1_000,
                50,
                1_000,
                seed(1_000, 50, PartId(7), 0, [shot, 0, 7]),
                1_000,
            );
            let dyaw = i32::from(yaw.wrapping_sub(1_000) as i16);
            assert!(dyaw.abs() <= MAX_SPREAD && (i32::from(pitch) - 50).abs() <= MAX_SPREAD);
            strayed += i32::from(dyaw != 0);
        }
        assert!(strayed > 150);
        assert_eq!(
            stray(1_000, 50, 600, 99, 1_000),
            stray(1_000, 50, 600, 99, 1_000)
        );
        // A match without movement inaccuracy (shooter#223) shoots straight however it moves.
        assert_eq!(stray(1_000, 50, 1_000, 99, 0), (1_000, 50));
    }
}
