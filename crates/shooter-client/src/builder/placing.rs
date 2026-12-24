//! Where a part belongs: which way it should face on a socket, which free socket is the best
//! place for it, and where its twin goes on the robot's other side. The Workshop and the live
//! rebuild only suggest with these. The person can take any socket and turn, and the
//! simulation's validation alone decides what is allowed.
//!
//! **Facing.** A part has poses it works in, taken from the shipped builds: guns point forward
//! and stand upright, legs reach down, wheels and tracks stand on their sides and roll forward.
//! [`turns`] lists the quarter turns that come closest to one of them on a socket's face, so a
//! gun hung on a robot's flank still points at what the robot looks at. Other parts keep their
//! own pose and only turn about the socket when they would not fit.

use render_engine::glam::{Quat, Vec3};
use shooter_sim::aim::AimArm;
use shooter_sim::mechanics::{Placement, SocketSpot, placement_of, placements, sockets};
use shooter_sim::robot::parts::{CHASSIS_L, ROCKET_LAUNCHER};
use shooter_sim::robot::{
    Assembly, BETA, Candidate, Face, Kind, Locomotion, Mount, Orientation, Part, PartId,
    PartTypeId, RawPart, SocketId,
};
use std::sync::LazyLock;

const QUARTER: u16 = Orientation::QUARTER;
/// How close to a working pose a turn must come to count as facing right.
const ALIGNED: f32 = 0.99;
/// Off the robot's middle by more than this (units), a part has a side.
const MIDDLE: f32 = 2.0;

/// The robot's middle plane keeps X (forward) and Y (up) and swaps the sides.
fn mirror(v: Vec3) -> Vec3 {
    Vec3::new(v.x, v.y, -v.z)
}

fn turn(yaw: u16, pitch: u16, roll: u16) -> Orientation {
    Orientation::canonical(yaw * QUARTER, pitch * QUARTER, roll * QUARTER)
}

fn placed(
    build: &Assembly,
    parent: PartId,
    socket: SocketId,
    kind: PartTypeId,
    orientation: Orientation,
) -> Option<Placement> {
    placement_of(
        build,
        &Part {
            id: PartId(u8::MAX),
            kind,
            mount: Some(Mount {
                parent,
                socket,
                orientation,
            }),
            modification: None,
        },
    )
}

/// The groups of parts that share their working poses.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Role {
    Gun,
    Launcher,
    Leg,
    Wheel,
    Track,
    Other,
}

fn role(kind: PartTypeId) -> Role {
    if kind == ROCKET_LAUNCHER.id {
        return Role::Launcher;
    }
    match BETA.part_type(kind).map(|kind| kind.kind) {
        Some(Kind::Weapon(_)) => Role::Gun,
        Some(Kind::Locomotion(Locomotion::Leg)) => Role::Leg,
        Some(Kind::Locomotion(Locomotion::Wheel)) => Role::Wheel,
        Some(Kind::Locomotion(Locomotion::Track)) => Role::Track,
        _ => Role::Other,
    }
}

/// The poses each role works in, in the robot's frame, the preferred first: read off a bare
/// chassis with the turns the shipped builds use.
static POSES: LazyLock<[Vec<Quat>; 5]> = LazyLock::new(|| {
    let bare = BETA
        .validate(&Candidate {
            parts: vec![RawPart {
                id: 0,
                kind: CHASSIS_L.id.0,
                mount: None,
                modification: None,
            }],
            root_turn: (0, 0, 0),
        })
        .expect("a bare chassis is a build");
    let pose = |kind: PartTypeId, face: Face, yaw: u16| {
        let socket = CHASSIS_L.socket(face, 0, 0)?;
        let placement = placed(&bare, PartId(0), socket, kind, turn(yaw, 0, 0))?;
        Some(Quat::from_array(placement.orientation))
    };
    let of = |kind: Role, mounts: &[(Face, u16)]| {
        BETA.parts
            .iter()
            .find(|part| role(part.id) == kind)
            .map(|part| {
                mounts
                    .iter()
                    .filter_map(|&(face, yaw)| pose(part.id, face, yaw))
                    .collect()
            })
            .unwrap_or_default()
    };
    [
        of(Role::Gun, &[(Face::PosX, 0)]),
        of(
            Role::Launcher,
            &[(Face::PosZ, 3), (Face::PosY, 0), (Face::NegY, 3)],
        ),
        of(Role::Leg, &[0, 1, 2, 3].map(|yaw| (Face::NegZ, yaw))),
        of(
            Role::Wheel,
            &[2, 1, 0, 3]
                .map(|yaw| [(Face::PosY, yaw), (Face::NegY, yaw)])
                .concat(),
        ),
        of(Role::Track, &[(Face::PosY, 0), (Face::NegY, 3)]),
    ]
});

fn poses(kind: PartTypeId) -> &'static [Quat] {
    match role(kind) {
        Role::Gun => &POSES[0],
        Role::Launcher => &POSES[1],
        Role::Leg => &POSES[2],
        Role::Wheel => &POSES[3],
        Role::Track => &POSES[4],
        Role::Other => &[],
    }
}

/// How well a part of `kind` posed as `placement` works, 0 to 1. A wheel or track on the wrong
/// side of the robot would roll on its inner face.
fn works(kind: PartTypeId, placement: &Placement) -> f32 {
    let now = Quat::from_array(placement.orientation);
    let side = placement.centre[2];
    let mut best = 0.0_f32;
    for (index, pose) in poses(kind).iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let mut score = now.dot(*pose).abs() - 0.001 * index as f32;
        let outward = (*pose * Vec3::Z).z;
        if matches!(role(kind), Role::Wheel | Role::Track)
            && side.abs() > MIDDLE
            && outward * side < 0.0
        {
            score -= 0.2;
        }
        best = best.max(score);
    }
    best
}

/// The turns worth trying for `kind` on `socket` of `parent`, the best first, and how well the
/// first works (1 for a part that works any way round).
#[must_use]
pub fn turns(
    build: &Assembly,
    parent: PartId,
    socket: SocketId,
    kind: PartTypeId,
) -> (Vec<Orientation>, f32) {
    if poses(kind).is_empty() {
        return ((0..4).map(|yaw| turn(yaw, 0, 0)).collect(), 1.0);
    }
    let mut found: Vec<(f32, Orientation)> = Vec::new();
    for pitch in [0, 1, 3] {
        for yaw in 0..4 {
            for roll in 0..4 {
                let orientation = turn(yaw, pitch, roll);
                // A pitch of nought makes the roll a second yaw: one of them is enough.
                if found.iter().any(|(_, seen)| *seen == orientation) {
                    continue;
                }
                if let Some(placement) = placed(build, parent, socket, kind, orientation) {
                    let turned = [yaw, pitch, roll].iter().filter(|turn| **turn != 0).count();
                    #[allow(clippy::cast_precision_loss)]
                    let score = works(kind, &placement) - 0.0001 * turned as f32;
                    found.push((score, orientation));
                }
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let best = found.first().map_or(0.0, |(score, _)| *score);
    let turns = found
        .into_iter()
        .take(4)
        .map(|(_, orientation)| orientation)
        .collect();
    (turns, best)
}

/// The turns for `kind` per face of the robot, worked out once a face (and side of it): a part
/// faces the same way on every cell of a face.
pub struct Facing<'a> {
    build: &'a Assembly,
    kind: PartTypeId,
    /// By part, normal and side: the turns there and how well the first works.
    faces: Vec<(FaceKey, (Vec<Orientation>, f32))>,
}

type FaceKey = (PartId, [i32; 3], bool);

impl<'a> Facing<'a> {
    #[must_use]
    pub const fn new(build: &'a Assembly, kind: PartTypeId) -> Self {
        Self {
            build,
            kind,
            faces: Vec::new(),
        }
    }

    pub fn on(&mut self, spot: &SocketSpot) -> &(Vec<Orientation>, f32) {
        #[allow(clippy::cast_possible_truncation)]
        let normal = spot.normal.map(|axis| (axis * 100.0).round() as i32);
        let key = (spot.part, normal, spot.centre[2] > MIDDLE);
        let index = self
            .faces
            .iter()
            .position(|(face, _)| *face == key)
            .unwrap_or_else(|| {
                let turns = turns(self.build, spot.part, spot.socket, self.kind);
                self.faces.push((key, turns));
                self.faces.len() - 1
            });
        &self.faces[index].1
    }
}

/// How good a place `placement` on a face with `normal` is for a new part of `kind` on `build`,
/// on `parent`, `facing` how well it works there. Only for ranking free sockets.
#[must_use]
pub fn rating(
    build: &Assembly,
    kind: PartTypeId,
    parent: PartId,
    placement: &Placement,
    normal: [f32; 3],
    facing: f32,
) -> f32 {
    let all = placements(build);
    let height = placement.centre[1] / 100.0;
    let side = placement.centre[2].abs() / 100.0;
    let normal = Vec3::from(normal);
    let mut score = match role(kind) {
        // Guns up front and high, where they see over cover.
        Role::Gun | Role::Launcher => {
            4.0 * f32::from(facing > ALIGNED) + 1.5 * normal.x.max(0.0) + height - 0.2 * side
        }
        // Whatever carries the robot: low, outside, facing right.
        Role::Leg | Role::Wheel | Role::Track => {
            // Standing straight on its mount rather than bent round to face right.
            let out = Quat::from_array(placement.orientation) * Vec3::Z;
            4.0 * f32::from(facing > ALIGNED) + f32::from(out.dot(normal) > ALIGNED) - 1.5 * height
                + side
        }
        Role::Other => match BETA.part_type(kind).map(|kind| kind.kind) {
            Some(Kind::Armor) => {
                2.0 * normal.x.max(0.0) + (-normal.x).max(0.0) + 0.5 * normal.z.abs()
                    - (height - 0.1).abs()
            }
            Some(Kind::Sensor) => 2.0 * normal.y.max(0.0) + height,
            Some(Kind::Chassis(_) | Kind::Beam | Kind::Rail | Kind::Adapter | Kind::Joint(_)) => {
                2.0 * normal.y.max(0.0) + normal.z.abs() + 0.5 * height
            }
            // Supplies behind the robot, out of the line of fire.
            _ => 2.0 * (-normal.x).max(0.0) + normal.y.max(0.0) + 0.5 * normal.z.abs(),
        },
    };
    // Beside its like on the other side, for a robot that stands straight.
    let twin = mirror(Vec3::from(placement.centre));
    let paired = side > MIDDLE / 100.0
        && all.iter().any(|other| {
            Vec3::from(other.centre).distance(twin) < 3.0
                && build.part(other.part).is_some_and(|part| part.kind == kind)
        });
    if paired {
        score += 1.2;
    }
    // On the robot itself rather than on something small that may be shot off.
    if build.part(parent).is_some_and(|part| part.mount.is_none()) {
        score += 0.4;
    }
    score
}

/// Every socket of `build` for a new part of `kind`: the turn it would take there and whether it
/// fits, and the best place among those it fits. `fits` says how the part would really stand if
/// the rules take it on that socket with that turn.
pub fn survey(
    build: &Assembly,
    spots: &[SocketSpot],
    kind: PartTypeId,
    mut fits: impl FnMut(PartId, SocketId, Orientation) -> Option<Orientation>,
) -> (Vec<(Orientation, bool)>, Option<usize>) {
    let mut facing = Facing::new(build, kind);
    let taken: Vec<(PartId, SocketId)> = build
        .parts()
        .iter()
        .flat_map(|part| {
            crate::builder::BENCH
                .claims(build, part.id)
                .into_iter()
                .map(|(socket, _)| (part.id, socket))
        })
        .collect();
    let mut best: Option<(f32, usize)> = None;
    let places = spots
        .iter()
        .enumerate()
        .map(|(index, spot)| {
            let on_arm = AimArm::at(build, spot.part).is_some();
            let (turns, works) = if on_arm {
                (vec![Orientation::IDENTITY], 1.0)
            } else {
                facing.on(spot).clone()
            };
            if taken.contains(&(spot.part, spot.socket)) {
                return (turns[0], false);
            }
            for &turn in &turns {
                let Some(stands) = fits(spot.part, spot.socket, turn) else {
                    continue;
                };
                if let Some(placement) = placed(build, spot.part, spot.socket, kind, stands) {
                    let mut score = rating(build, kind, spot.part, &placement, spot.normal, works);
                    // An arm without its gun is waiting for one.
                    if on_arm && matches!(role(kind), Role::Gun | Role::Launcher) {
                        score += 4.0;
                    }
                    if best.is_none_or(|(so_far, _)| score > so_far) {
                        best = Some((score, index));
                    }
                }
                return (turn, true);
            }
            (turns[0], false)
        })
        .collect();
    (places, best.map(|(_, index)| index))
}

/// Where the twin of `part` (mounted in `build`) goes on the robot's other side: its parent,
/// socket and turn. None for a part on the middle, or without a matching place over there.
/// Whether the place is free is the validation's to say.
#[must_use]
pub fn twin(build: &Assembly, part: PartId) -> Option<(PartId, SocketId, Orientation)> {
    let here = build.part(part)?;
    let mount = here.mount?;
    let all = placements(build);
    let at = |id: PartId| all.iter().find(|placement| placement.part == id);
    let placement = at(part)?;
    if placement.centre[2].abs() <= MIDDLE {
        return None;
    }
    let holder = at(mount.parent)?;
    let parent = if holder.centre[2].abs() <= MIDDLE {
        mount.parent
    } else {
        let across = mirror(Vec3::from(holder.centre));
        let kind = build.part(mount.parent)?.kind;
        all.iter()
            .find(|other| {
                Vec3::from(other.centre).distance(across) < 1.0
                    && build.part(other.part).is_some_and(|part| part.kind == kind)
            })?
            .part
    };
    let spots = sockets(build);
    let socket = spots
        .iter()
        .find(|spot| spot.part == mount.parent && spot.socket == mount.socket)?;
    let normal = mirror(Vec3::from(socket.normal));

    // Mirroring turns a pose left-handed; flipping one of the part's own axes across makes it
    // a turn again. Which one depends on how the part lies, so both are tried.
    let pose = Quat::from_array(placement.orientation);
    let wanted = [Vec3::X, Vec3::Y].map(|flipped| {
        let axis = |axis: Vec3| {
            let across = mirror(pose * axis);
            if axis == flipped { -across } else { across }
        };
        Quat::from_mat3(&render_engine::glam::Mat3::from_cols(
            axis(Vec3::X),
            axis(Vec3::Y),
            axis(Vec3::Z),
        ))
    });
    let centre = mirror(Vec3::from(placement.centre));
    let (yaw, pitch, roll) = mount.orientation.raw();
    let half = 2 * QUARTER;
    let signs = |angle: u16| [angle, angle.wrapping_neg()];
    let mut turns = Vec::new();
    for yaw in signs(yaw) {
        for offset in 0..4 {
            for pitch in signs(pitch) {
                for roll in signs(roll) {
                    for flip in [0, half] {
                        let turn = Orientation::canonical(
                            yaw.wrapping_add(offset * QUARTER),
                            pitch,
                            roll.wrapping_add(flip),
                        );
                        if !turns.contains(&turn) {
                            turns.push(turn);
                        }
                    }
                }
            }
        }
    }
    let across: Vec<_> = spots
        .iter()
        .filter(|spot| spot.part == parent && Vec3::from(spot.normal).dot(normal) > 0.99)
        .collect();
    let first = across.first()?;
    let mut best: Option<(f32, SocketId, Orientation)> = None;
    for turn in turns {
        let Some(posed) = placed(build, parent, first.socket, here.kind, turn) else {
            continue;
        };
        let now = Quat::from_array(posed.orientation);
        let match_ = wanted
            .iter()
            .map(|wanted| wanted.dot(now).abs())
            .fold(0.0, f32::max);
        // A gun or leg must stand exactly mirrored. A wheel or plate looks the same turned about
        // its mount, and sometimes only such a turn reaches the place.
        let same = match role(here.kind) {
            Role::Wheel | Role::Other => {
                let size = |turn: Quat| {
                    let half = Vec3::from(placement.half_extents);
                    let axis = |axis: Vec3| (turn * axis).abs();
                    axis(Vec3::X) * half.x + axis(Vec3::Y) * half.y + axis(Vec3::Z) * half.z
                };
                (now * Vec3::Z).dot(wanted[0] * Vec3::Z) > 0.99
                    && size(now).distance(size(wanted[0])) < 0.5
            }
            _ => match_ > 0.999,
        };
        if !same {
            continue;
        }
        for spot in &across {
            let Some(there) = placed(build, parent, spot.socket, here.kind, turn) else {
                continue;
            };
            if Vec3::from(there.centre).distance(centre) < 1.0 {
                let score = works(here.kind, &there) + 0.5 * match_;
                if best.is_none_or(|(so_far, ..)| score > so_far) {
                    best = Some((score, spot.socket, turn));
                }
            }
        }
    }
    best.map(|(_, socket, turn)| (parent, socket, turn))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::Workbench;
    use shooter_sim::robot::parts::{ARMOR_PLATE, LASER, LEG, TRACK, WHEEL};
    use shooter_sim::robot::{BULWARK, INTERCEPTOR, STALKER, STANDARD};

    fn forward(placement: &Placement) -> Vec3 {
        Quat::from_array(placement.orientation) * Vec3::Z
    }

    #[test]
    fn guns_point_forward_from_every_side_of_the_robot() {
        for spot in sockets(&INTERCEPTOR)
            .iter()
            .filter(|spot| spot.part == PartId(0))
        {
            let (turns, facing) = turns(&INTERCEPTOR, spot.part, spot.socket, LASER.id);
            let gun = placed(&INTERCEPTOR, spot.part, spot.socket, LASER.id, turns[0]).unwrap();
            assert!(facing > ALIGNED, "{spot:?}: {facing}");
            assert!(forward(&gun).x > 0.99, "{spot:?}");
        }
    }

    #[test]
    fn a_front_gun_and_the_legs_below_need_no_turn() {
        let socket = |face| {
            shooter_sim::robot::parts::CHASSIS_S
                .socket(face, 0, 0)
                .unwrap()
        };
        for (kind, face) in [(LASER.id, Face::PosX), (LEG.id, Face::NegZ)] {
            let (turns, _) = turns(&STANDARD, PartId(0), socket(face), kind);
            assert_eq!(turns[0], Orientation::IDENTITY);
        }
    }

    /// The shipped builds are symmetrical: each paired part's twin is the pair's other part.
    #[test]
    fn the_twin_of_a_shipped_pair_is_where_its_other_half_stands() {
        for (build, kind) in [
            (STANDARD, LEG.id),
            (INTERCEPTOR, WHEEL.id),
            (BULWARK, TRACK.id),
            (STALKER, LEG.id),
            (STALKER, ARMOR_PLATE.id),
        ] {
            let mut pairs = 0;
            for part in build.parts().iter().filter(|part| part.kind == kind) {
                let Some((parent, socket, turn)) = twin(&build, part.id) else {
                    continue;
                };
                pairs += 1;
                let there = placed(&build, parent, socket, kind, turn).unwrap();
                assert!(
                    placements(&build).iter().any(|other| {
                        build.part(other.part).unwrap().kind == kind
                            && Vec3::from(other.centre).distance(Vec3::from(there.centre)) < 1.0
                    }),
                    "{:?} of {kind:?}",
                    part.id
                );
            }
            assert!(pairs >= 2, "{kind:?}: {pairs}");
        }
    }

    #[test]
    fn a_missing_wheel_is_suggested_where_it_was() {
        let mut bench = Workbench::new(INTERCEPTOR);
        bench.selected = Some(PartId(3));
        let was = placements(&INTERCEPTOR)
            .into_iter()
            .find(|placement| placement.part == PartId(3))
            .unwrap();
        bench.remove().unwrap();
        let build = *bench.draft();
        let spots = sockets(&build);
        let (places, best) = survey(&build, &spots, WHEEL.id, |parent, socket, turn| {
            bench
                .placed(WHEEL.id, parent, socket, turn)
                .is_ok()
                .then_some(turn)
        });
        let best = best.unwrap();
        let there = placed(
            &build,
            spots[best].part,
            spots[best].socket,
            WHEEL.id,
            places[best].0,
        )
        .unwrap();
        assert!(Vec3::from(there.centre).distance(Vec3::from(was.centre)) < 1.0);
    }
}
