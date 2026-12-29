//! What the robots' poses need beyond a snapshot, followed per fighter slot from the match's
//! events: seconds since each fighter's last shot, with which weapon and the tube it left (the
//! twin rocket pod's alternated; the bazooka has one), where each one died (a dead fighter
//! has no position in a snapshot), so it can topple there until it respawns, and where each part it has
//! lost this life came off, so the part falls from there to the floor and lies there until the
//! fighter respawns (presentation only: the host decides what is lost, [`shooter_sim::damage`]).
//! A large part the host keeps as physical debris (shooter#75, [`shooter_sim::mechanics::DebrisState`])
//! is drawn where the snapshot has it instead, and is gone once the host retires it; only the
//! small (cosmetic) ones and the destroyed ones fall on their own.

use super::pose::Recent;
use crate::scene::METRES_PER_UNIT;
use render_engine::glam::{Mat3, Mat4, Quat, Vec3};
use shooter_sim::damage::PartDamage;
use shooter_sim::mechanics::{DebrisState, placements};
use shooter_sim::physics::World;
use shooter_sim::robot::PartId;
use shooter_sim::{Assembly, Event, Instance};

const SLOTS: usize = u8::MAX as usize + 1;
/// How fast a lost part falls (metres a second squared).
pub const GRAVITY: f32 = 9.81;

/// A part lost this life: where its robot's frame was when it came off, how far (metres) its
/// lowest point was above the ground below it, and how long ago that was.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lost {
    part: PartId,
    frame: Mat4,
    height: f32,
    age: f32,
    /// The host has kept it as physical debris: drawn where that is, gone once it retires.
    physical: bool,
}

/// A piece of the host's debris drawn as its part: the frame (metres) of the robot it came off,
/// as the piece carries it.
fn debris_frame(piece: &DebrisState) -> Option<Mat4> {
    let pose = piece.frame().ok()?;
    Some(Mat4::from_rotation_translation(
        Quat::from_array(pose.orientation).normalize(),
        Vec3::from(pose.position) * METRES_PER_UNIT,
    ))
}

/// The robot's frame at rest standing on a capsule centred at `center` (metres) looking along
/// `forward`, for `build`: +X forward, +Y up, its lowest point on the capsule's feet (the drawn
/// pose without its gait's lift).
#[must_use]
pub fn rest_frame(build: &Assembly, center: Vec3, forward: Vec3) -> Mat4 {
    let (floor, _) = rest(build);
    let forward = Vec3::new(forward.x, 0.0, forward.z).normalize_or(Vec3::Z);
    let turn = Mat3::from_cols(forward, Vec3::Y, forward.cross(Vec3::Y));
    let feet = center - Vec3::Y * crate::robots::pose::HALF_HEIGHT;
    Mat4::from_mat3_translation(turn, feet - Vec3::Y * floor)
}

/// How far (metres) the arena's first surface is below `at`, if there is one.
#[must_use]
pub fn above_ground(world: &World, at: Vec3) -> Option<f32> {
    const REACH: f32 = 60.0;
    let hit = world.cast_ray(
        (at / METRES_PER_UNIT).to_array(),
        [0.0, -REACH / METRES_PER_UNIT, 0.0],
        |body| body.0 < shooter_sim::arena::FIRST_PLAYER_BODY,
    )?;
    Some(hit.fraction * REACH)
}

/// How far (metres) something has fallen `age` seconds after it was let go `height` above the
/// ground.
#[must_use]
pub fn fallen(age: f32, height: f32) -> f32 {
    (0.5 * GRAVITY * age * age).min(height.max(0.0))
}

/// `build`'s lowest point at rest, and each part's centre and lowest point (metres, robot frame).
fn rest(build: &Assembly) -> (f32, Vec<(Vec3, f32)>) {
    let parts: Vec<(Vec3, f32)> = placements(build)
        .into_iter()
        .map(|placement| {
            let axes = Mat3::from_quat(Quat::from_array(placement.orientation).normalize());
            let half = Vec3::from(placement.half_extents) * METRES_PER_UNIT;
            let reach = axes.x_axis.y.abs() * half.x
                + axes.y_axis.y.abs() * half.y
                + axes.z_axis.y.abs() * half.z;
            let centre = Vec3::from(placement.centre) * METRES_PER_UNIT;
            (centre, centre.y - reach)
        })
        .collect();
    let floor = parts.iter().map(|(_, low)| *low).fold(f32::MAX, f32::min);
    (floor, parts)
}

/// Where and as what a fighter was last drawn alive, and for how long it has been dead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Remains {
    pub center: Vec3,
    pub forward: Vec3,
    pub build: Assembly,
    pub held: Instance,
    pub dead_for: f32,
}

#[derive(Clone, Debug)]
pub struct Tracker {
    since_fired: Vec<f32>,
    /// Each slot's last shot: the copy and the tube it left (shooter#102).
    fired: Vec<(Instance, u8)>,
    /// Seconds since each copy fired lately, by slot (shooter#127).
    recent: Vec<Recent>,
    alive: Vec<Option<Remains>>,
    dead: Vec<Option<Remains>>,
    lost: Vec<Vec<Lost>>,
    /// The host's debris in the latest snapshot, by slot: each piece's part and frame.
    debris: Vec<Vec<(PartId, Mat4)>>,
}

impl Default for Tracker {
    fn default() -> Self {
        Self {
            since_fired: vec![f32::INFINITY; SLOTS],
            fired: vec![(Instance::default(), 0); SLOTS],
            recent: vec![Recent::NONE; SLOTS],
            alive: vec![None; SLOTS],
            dead: vec![None; SLOTS],
            lost: vec![Vec::new(); SLOTS],
            debris: vec![Vec::new(); SLOTS],
        }
    }
}

impl Tracker {
    /// One tick of `seconds`: `events` and the local fighter's own shots (`fired`, as predicted;
    /// its own `Fired` events are not counted again).
    pub fn tick(&mut self, events: &[Event], local: Option<u8>, fired: &[Instance], seconds: f32) {
        for recent in &mut self.recent {
            recent.advance(seconds);
        }
        for since in &mut self.since_fired {
            *since += seconds;
        }
        for remains in self.dead.iter_mut().flatten() {
            remains.dead_for += seconds;
        }
        for lost in self.lost.iter_mut().flatten() {
            lost.age += seconds;
        }
        if let Some(slot) = local {
            for &weapon in fired {
                // The tube it left, as its own `Fired` says (the host's, or the prediction's).
                let tube = events
                    .iter()
                    .find_map(|event| match *event {
                        Event::Fired {
                            slot: shooter,
                            part,
                            tube,
                            ..
                        } if shooter == slot && part == weapon.part => Some(tube),
                        _ => None,
                    })
                    .unwrap_or(0);
                self.shot(slot, weapon, tube);
            }
        }
        for event in events {
            match *event {
                // The local fighter's own shots count once, as predicted (`fired`).
                Event::Fired {
                    slot,
                    weapon,
                    part,
                    tube,
                    ..
                } if Some(slot) != local => {
                    self.shot(slot, Instance { part, weapon }, tube);
                }
                Event::Killed { victim, .. } => {
                    let slot = usize::from(victim);
                    self.dead[slot] = self.alive[slot].take();
                }
                Event::Spawned { slot, .. } => {
                    self.dead[usize::from(slot)] = None;
                    self.lost[usize::from(slot)].clear();
                }
                _ => {}
            }
        }
    }

    /// `slot` is drawn alive this frame.
    pub fn seen(&mut self, slot: u8, center: Vec3, forward: Vec3, build: Assembly, held: Instance) {
        let slot = usize::from(slot);
        self.alive[slot] = Some(Remains {
            center,
            forward,
            build,
            held,
            dead_for: 0.0,
        });
        self.dead[slot] = None;
    }

    /// `slot`, drawn alive as `build` at rest `frame` ([`rest_frame`]), has lost what `parts`
    /// says: each part newly lost comes off there now, over the ground `world` has below it.
    pub fn parts(
        &mut self,
        slot: u8,
        build: &Assembly,
        parts: &PartDamage,
        frame: Mat4,
        world: Option<&World>,
    ) {
        let lost = &mut self.lost[usize::from(slot)];
        let missing: Vec<usize> = (0..build.parts().len())
            .filter(|&index| !parts.attached(index))
            .filter(|&index| {
                lost.iter()
                    .all(|known| known.part != build.parts()[index].id)
            })
            .collect();
        if missing.is_empty() {
            return;
        }
        let (floor, rest) = rest(build);
        let debris = &self.debris[usize::from(slot)];
        for index in missing {
            let part = build.parts()[index].id;
            let (centre, low) = rest[index];
            // In the air the ground is further down than the robot's feet.
            let height = world
                .and_then(|world| above_ground(world, frame.transform_point3(centre)))
                .map_or(low - floor, |below| below - (centre.y - low));
            lost.push(Lost {
                part,
                frame,
                height: height.max(0.0),
                age: 0.0,
                physical: debris.iter().any(|(piece, _)| *piece == part),
            });
        }
    }

    /// The host's physical debris now (a snapshot's, [`shooter_sim::Snapshot::debris`]): each
    /// piece's part is drawn where the piece is from now on, and once a piece is gone from the
    /// snapshots (retired) its part is not drawn any more.
    pub fn debris(&mut self, debris: &[DebrisState]) {
        for pieces in &mut self.debris {
            pieces.clear();
        }
        for piece in debris {
            let Some(frame) = debris_frame(piece) else {
                continue;
            };
            let slot = usize::from(piece.slot);
            self.debris[slot].push((piece.part, frame));
            for lost in &mut self.lost[slot] {
                lost.physical |= lost.part == piece.part;
            }
        }
    }

    /// `slot`'s lost parts and where their robot frames are now: physical debris where the host
    /// has it (none once retired), every other part falling from where it came off until it lies
    /// on the floor ([`super::PartStates::detached`]).
    #[must_use]
    pub fn detached(&self, slot: u8) -> Vec<(PartId, Mat4)> {
        let debris = &self.debris[usize::from(slot)];
        self.lost[usize::from(slot)]
            .iter()
            .filter_map(|lost| {
                if let Some((_, frame)) = debris.iter().find(|(part, _)| *part == lost.part) {
                    return Some((lost.part, *frame));
                }
                if lost.physical {
                    return None;
                }
                let fallen = fallen(lost.age, lost.height);
                Some((
                    lost.part,
                    Mat4::from_translation(-Vec3::Y * fallen) * lost.frame,
                ))
            })
            .collect()
    }

    fn shot(&mut self, slot: u8, instance: Instance, tube: u8) {
        let slot = usize::from(slot);
        self.since_fired[slot] = 0.0;
        self.recent[slot].fired(instance.part);
        self.fired[slot] = (instance, tube);
    }

    #[must_use]
    pub fn since_fired(&self, slot: u8) -> f32 {
        self.since_fired[usize::from(slot)]
    }

    /// Seconds since each of `slot`'s copies that fired lately last did.
    #[must_use]
    pub fn recent(&self, slot: u8) -> Recent {
        self.recent[usize::from(slot)]
    }

    /// The weapon copy of `slot`'s last shot and the tube it left (0 the first: the rocket
    /// pod's alternate, as the simulation fired them).
    #[must_use]
    pub fn fired(&self, slot: u8) -> (Instance, u8) {
        self.fired[usize::from(slot)]
    }

    /// The fighters lying dead, by slot.
    pub fn dead(&self) -> impl Iterator<Item = (u8, Remains)> + '_ {
        self.dead
            .iter()
            .enumerate()
            .filter_map(|(slot, remains)| Some((u8::try_from(slot).ok()?, (*remains)?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shooter_sim::Weapon;

    #[test]
    fn a_fighter_lies_where_it_died_until_it_respawns() {
        let mut tracker = Tracker::default();
        tracker.seen(
            3,
            Vec3::ONE,
            Vec3::Z,
            Assembly::default(),
            Instance::new(10, Weapon::Shotgun),
        );
        tracker.tick(
            &[Event::Killed {
                victim: 3,
                killer: None,
                weapon: None,
            }],
            None,
            &[],
            0.5,
        );
        tracker.tick(&[], None, &[], 0.25);
        let dead: Vec<_> = tracker.dead().collect();
        assert_eq!(dead.len(), 1);
        assert_eq!(dead[0].0, 3);
        assert_eq!(dead[0].1.center, Vec3::ONE);
        assert!((dead[0].1.dead_for - 0.25).abs() < 1e-6);
        tracker.tick(&[Event::Spawned { slot: 3, yaw: 0 }], None, &[], 0.1);
        assert_eq!(tracker.dead().count(), 0);
    }

    #[test]
    fn a_lost_part_falls_to_the_floor_and_is_gone_at_respawn() {
        let build = Assembly::default();
        let mut parts = PartDamage::fresh(&build);
        // The blade (part 8) breaks and comes off.
        let blade = build
            .parts()
            .iter()
            .position(|p| p.id == PartId(8))
            .unwrap();
        parts.hurt(&build, blade, 1_000);
        let mut tracker = Tracker::default();
        let frame = rest_frame(&build, Vec3::new(0.0, 0.9, 0.0), Vec3::Z);
        tracker.parts(2, &build, &parts, frame, None);
        tracker.parts(2, &build, &parts, Mat4::IDENTITY, None);
        let lost: Vec<PartId> = tracker.detached(2).iter().map(|(id, _)| *id).collect();
        assert_eq!(lost, [PartId(8)]);
        assert_eq!(
            tracker.detached(2)[0].1,
            frame,
            "it starts where it came off"
        );
        tracker.tick(&[], None, &[], 5.0);
        let fallen = tracker.detached(2)[0].1;
        let drop = frame.w_axis.y - fallen.w_axis.y;
        assert!(drop > 0.5 && drop < 1.6, "{drop}");
        tracker.tick(&[Event::Spawned { slot: 2, yaw: 0 }], None, &[], 0.1);
        assert!(tracker.detached(2).is_empty());
    }

    #[test]
    fn a_part_lost_in_the_air_falls_to_the_ground_below() {
        let build = Assembly::default();
        let mut parts = PartDamage::fresh(&build);
        let blade = build
            .parts()
            .iter()
            .position(|p| p.id == PartId(8))
            .unwrap();
        parts.hurt(&build, blade, 1_000);
        let session = shooter_sim::Session::new(shooter_sim::Arena::greybox()).unwrap();
        let fall = |up: f32| {
            let mut tracker = Tracker::default();
            let frame = rest_frame(&build, Vec3::new(-15.0, 0.9 + up, -15.0), Vec3::Z);
            tracker.parts(2, &build, &parts, frame, Some(&session.world));
            tracker.tick(&[], None, &[], 10.0);
            tracker.detached(2)[0].1.w_axis.y
        };
        // It ends where it would have had its robot stood there.
        assert!((fall(6.0) - fall(0.0)).abs() < 0.02);
    }

    #[test]
    fn a_part_kept_as_debris_is_drawn_where_the_host_has_it_until_it_retires() {
        use render_engine::glam::Vec4;
        use shooter_sim::physics::articulated::{Child, Motion, Pose, Shape};
        let build = Assembly::default();
        let mut parts = PartDamage::fresh(&build);
        let rifle = build
            .parts()
            .iter()
            .position(|p| p.id == PartId(7))
            .unwrap();
        parts.hurt(&build, rifle, 1_000);
        let mut tracker = Tracker::default();
        let frame = rest_frame(&build, Vec3::new(0.0, 0.9, 0.0), Vec3::Z);
        tracker.parts(2, &build, &parts, frame, None);
        // The host keeps it as a piece: a box authored in its robot's frame, its body 3 m away.
        let piece = DebrisState {
            slot: 2,
            part: PartId(7),
            piece: Child {
                shape: Shape::Box([10.0, 10.0, 20.0]),
                position: [0.0; 3],
                orientation: [0.0, 0.0, 0.0, 1.0],
                mass: 12.0,
            },
            age: 30,
            rest: 0,
            motion: Motion {
                pose: Pose {
                    position: [300.0, 20.0, 0.0],
                    orientation: [0.0, 0.0, 0.0, 1.0],
                },
                velocity: [0.0; 3],
                angular_velocity: [0.0; 3],
            },
        };
        tracker.debris(&[piece]);
        tracker.tick(&[], None, &[], 5.0);
        let drawn = tracker.detached(2);
        assert_eq!(drawn.len(), 1);
        assert!((drawn[0].1.w_axis - Vec4::new(3.0, 0.2, 0.0, 1.0)).length() < 1e-4);
        // Retired by the host: no longer drawn, not falling on its own either.
        tracker.debris(&[]);
        assert!(tracker.detached(2).is_empty());
    }

    #[test]
    fn shots_reset_the_fire_clock() {
        let mut tracker = Tracker::default();
        let laser = Instance::new(7, Weapon::Laser);
        tracker.tick(&[], Some(1), &[laser], 0.1);
        assert!(tracker.since_fired(1) < 1e-6);
        tracker.tick(&[], Some(1), &[], 0.1);
        assert!((tracker.since_fired(1) - 0.1).abs() < 1e-6);
        assert!(tracker.since_fired(2).is_infinite());
        assert_eq!(tracker.fired(1), (laser, 0));
        tracker.tick(
            &[Event::Fired {
                slot: 2,
                weapon: Weapon::RocketLauncher,
                part: shooter_sim::robot::PartId(9),
                tube: 1,
                from: [0.0; 3],
                direction: [0.0, 0.0, 1.0],
            }],
            Some(1),
            &[],
            0.1,
        );
        assert_eq!(
            tracker.fired(2),
            (Instance::new(9, Weapon::RocketLauncher), 1)
        );
        assert!(tracker.since_fired(2) < 1e-6);
    }

    /// The local fighter's launcher shows the tube its own (predicted) `Fired` says it left,
    /// not one the client counts for itself (shooter#102).
    #[test]
    fn the_local_launcher_shows_the_simulations_tube() {
        let mut tracker = Tracker::default();
        let pod = Instance::new(7, Weapon::RocketLauncher);
        let fired = |tube| Event::Fired {
            slot: 1,
            weapon: Weapon::RocketLauncher,
            part: pod.part,
            tube,
            from: [0.0; 3],
            direction: [0.0, 0.0, 1.0],
        };
        for tube in [1, 1, 0] {
            tracker.tick(&[fired(tube)], Some(1), &[pod], 0.1);
            assert_eq!(tracker.fired(1), (pod, tube));
        }
    }
}
