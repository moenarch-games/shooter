//! The tank drive (shooter#250, Atlas D2.i250.1): how a robot on its own wheels and tracks
//! moves. W and S drive it forward and back along its chassis, taking about half a second
//! to accelerate and half that to stop. A and D turn it sharply, on the spot too; it never slides
//! sideways. The drive sets its chassis' velocity and turn each tick on the ground, the way the
//! movement drive carries a robot on legs; its wheels and tracks roll free under it, so they
//! turn as the ground passes. In the air it flies as it was thrown.
//!
//! Arithmetic only (no transcendental functions), so native and `wasm32` builds agree bit for
//! bit.

use crate::handling::Handling;
use crate::player::Traction;

/// A robot on wheels' top speed (units a second) at a handling's 1 000 thousandths: about
/// 6.2 m/s under Simulation, 8 under Assisted and 9.5 under Arcade (their wheel knobs).
pub const WHEEL_SPEED_UNITS: f32 = 500.0;
/// A robot on tracks' (or on tracks and wheels'): about 5.5, 6.5 and 7.6 m/s.
pub const TRACK_SPEED_UNITS: f32 = 420.0;
/// Reference ticks to cruising speed. Braking takes half as long.
pub const WINDUP_TICKS: f32 = 30.0;
/// Mass in kg at which the drive takes exactly the reference windup time.
pub const REFERENCE_MASS_KG: f32 = 350.0;
/// How fast A and D turn it (radians a second): a half turn in about half a second.
pub const TURN_RATE: f32 = 6.0;

/// The top speed (units a second) of a robot `tracked` (it has a connected track) or on wheels
/// alone, under `handling`, `connected` of its `mounted` wheels and tracks still on it: lost ones
/// slow it as the handling's damage slowdown has lost legs slow a robot, and the more of them stand on
/// the ground, the faster it is ([`Traction::standing_permille`]).
#[must_use]
pub fn top_speed(
    handling: Handling,
    tracked: bool,
    connected: u8,
    mounted: u8,
    standing: u8,
) -> f32 {
    let (base, knob) = if tracked {
        (TRACK_SPEED_UNITS, handling.track_speed)
    } else {
        (WHEEL_SPEED_UNITS, handling.wheel_speed)
    };
    let lost = 1.0 - f32::from(connected) / f32::from(mounted.max(1));
    let slowed = 1.0 - lost * f32::from(handling.damage) / 1_000.0;
    let standing = f32::from(Traction::standing_permille(standing)) / 1_000.0;
    Handling::scaled(base, knob) * slowed.max(0.0) * standing
}

/// The way the robot drives on the ground (unit, x and z of the world): `rolls`, the way its
/// wheels and tracks roll in its own frame (x forward, z right,
/// [`crate::mechanics::roll_direction`]; its +X along the chassis when it has none), turned by
/// its root's `orientation` and laid flat. `None` while that points straight up or down.
#[must_use]
pub fn heading(orientation: [f32; 4], rolls: [f32; 2]) -> Option<[f32; 2]> {
    let [qx, qy, qz, w] = orientation;
    let v = [rolls[0], 0.0, rolls[1]];
    // v + 2w (q × v) + 2 q × (q × v), for the quaternion's vector q.
    let q = [qx, qy, qz];
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let t = cross(q, v);
    let u = cross(q, t);
    let turned = [0, 1, 2].map(|k| v[k] + 2.0 * w * t[k] + 2.0 * u[k]);
    let length = (turned[0] * turned[0] + turned[2] * turned[2]).sqrt();
    (length > 1e-3).then(|| [turned[0] / length, turned[2] / length])
}

/// Its velocity (units a second) after a tick of the drive: from `velocity` along `heading`
/// toward `forward` (1 ahead, -1 back, 0 stopping) times `top`, by at most a tick's windup, and
/// nothing sideways; its fall or climb as it was.
#[must_use]
pub fn velocity(heading: [f32; 2], velocity: [f32; 3], forward: i8, top: f32) -> [f32; 3] {
    accelerate(heading, velocity, forward, top, WINDUP_TICKS)
}

/// Preserve full pivot speed in confined spaces. At speed, a heavier build
/// takes a wider arc and a little longer to accelerate and brake.
pub(crate) fn drive(
    heading: [f32; 2],
    velocity: [f32; 3],
    input: (i8, i8),
    top: f32,
    kg: u32,
    handling: Handling,
) -> ([f32; 3], f32) {
    let mass = f32::from(u16::try_from(kg).unwrap_or(u16::MAX));
    let load =
        ((mass - REFERENCE_MASS_KG) / 180.).clamp(-1., 1.) * f32::from(handling.load) / 1000.;
    let ticks = WINDUP_TICKS + 5. * load;
    let v = accelerate(heading, velocity, input.0, top, ticks);
    let speed_squared = ((v[0] * v[0] + v[2] * v[2]) / (top * top).max(1.)).min(1.);
    let yaw = turn(input.1) * (1. - (0.12 + 0.06 * load) * speed_squared);
    (v, yaw)
}

fn accelerate(
    heading: [f32; 2],
    velocity: [f32; 3],
    forward: i8,
    top: f32,
    ticks: f32,
) -> [f32; 3] {
    let along = velocity[0] * heading[0] + velocity[2] * heading[1];
    // A wall projects the drive onto its tangent. Projecting that slide back
    // onto the heading every tick would bleed speed twice. For a powered
    // glancing slide, recover the drive speed from |slide|² = drive * along.
    // Limit the correction to twice the projection ratio of a 45° slide,
    // tapering to zero at a head-on stop. Braking and reversing stay direct.
    let target = top * f32::from(forward.signum());
    let along = if along * target > 0.0 && along.abs() < top {
        let squared = velocity[0] * velocity[0] + velocity[2] * velocity[2];
        (squared / along.abs())
            .min(4.0 * along.abs())
            .min(top)
            .copysign(along)
    } else {
        along
    };
    // Stop promptly when released or reversing. Spend the remaining
    // fraction of a reversal tick accelerating in the new direction.
    let step = top / ticks;
    let step = if along * target <= 0. {
        step + step.min(along.abs() * 0.5)
    } else {
        step
    };
    let speed = if along < target {
        (along + step).min(target)
    } else {
        (along - step).max(target)
    };
    [heading[0] * speed, velocity[1], heading[1] * speed]
}

/// Its turn about the world's up (radians a second) for `strafe` (A is -1, D is 1): A turns it
/// left, toward a growing yaw.
#[must_use]
pub fn turn(strafe: i8) -> f32 {
    -f32::from(strafe.signum()) * TURN_RATE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mass_affects_launch_and_running_turns_but_never_a_pivot() {
        let response = |kg, speed, forward, handling| {
            drive([1., 0.], [speed, 0., 0.], (forward, -1), 600., kg, handling)
        };
        let sim = Handling::SIMULATION;
        assert_eq!(response(350, 0., 1, sim).0[0], 600. / WINDUP_TICKS);
        assert!(response(160, 0., 1, sim).0[0] > response(470, 0., 1, sim).0[0]);
        assert!(response(160, 600., 1, sim).1 > response(470, 600., 1, sim).1);
        assert_eq!(response(470, 0., 0, sim).1, TURN_RATE);
        assert_eq!(
            response(160, 0., 1, Handling::ARCADE),
            response(470, 0., 1, Handling::ARCADE)
        );
    }

    #[test]
    fn it_winds_up_in_half_a_second_and_never_slides() {
        let ahead = [0.0, 1.0];
        let mut v = [40.0, -3.0, 0.0];
        v = velocity(ahead, v, 1, 600.0);
        // The sideways 40 is gone at once; the fall stays.
        assert_eq!([v[0], v[1]], [0.0, -3.0]);
        for _ in 0..29 {
            v = velocity(ahead, v, 1, 600.0);
        }
        assert!((v[2] - 600.0).abs() < 1e-3, "{v:?}");
        for _ in 0..30 {
            v = velocity(ahead, v, 0, 600.0);
        }
        assert!(v[2].abs() < 1e-3, "{v:?}");
    }

    #[test]
    fn braking_and_reversing_use_the_same_short_stop() {
        for sign in [-1, 1] {
            for next in [0, -sign] {
                let mut v = [600. * f32::from(sign), 0., 0.];
                for _ in 0..15 {
                    v = velocity([1., 0.], v, next, 600.);
                }
                assert_eq!(v[0], 0.);
                assert_eq!(velocity([1., 0.], v, next, 600.)[0], 20. * f32::from(next));
            }
        }
    }

    #[test]
    fn a_turns_left_and_its_heading_is_its_frame_laid_flat() {
        assert!(turn(-1) > 0.0 && turn(1) < 0.0 && turn(0) == 0.0);
        let level = heading([0.0, 0.0, 0.0, 1.0], [1.0, 0.0]).unwrap();
        assert!((level[0] - 1.0).abs() < 1e-6 && level[1].abs() < 1e-6);
        let lost = top_speed(Handling::SIMULATION, false, 3, 4, 3);
        let whole = top_speed(Handling::SIMULATION, false, 4, 4, 4);
        assert!(lost < whole && whole > 600.0);
    }
}
