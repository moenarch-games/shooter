//! Drawing the other fighters smoothly from snapshots that arrive unevenly: a short buffer of
//! snapshots and a playback clock that runs one tick per local tick, a fixed delay behind the
//! newest snapshot, easing toward that target instead of jumping with every arrival. The other
//! fighters are drawn between the two buffered snapshots around the clock, and online shots name
//! the clock's tick as their view tick, so the host rewinds to what the player saw.

use crate::robots::Frames;
use crate::robots::frames::SnapshotPose;
use crate::scene::METRES_PER_UNIT;
use render_engine::glam::Vec3;
use shooter_sim::Snapshot;
use std::collections::VecDeque;

/// Online, other fighters are drawn this many ticks (50 ms) behind the newest snapshot: one lost
/// snapshot plus a tick of arrival jitter never leaves the clock without a snapshot ahead.
pub const ONLINE_DELAY_TICKS: f32 = 3.0;
/// Snapshots kept (the delay plus a lost one or two).
const FRAMES: usize = 8;
/// The clock closes this share of its distance to the target each tick (no visible speed-up)...
const EASE: f32 = 0.05;
/// ...but jumps when it is further off than this (joining, a stall, a long gap).
const SNAP_TICKS: f32 = 8.0;

struct FighterPose {
    /// Fighter centre in simulation units. The robot pose uses metres.
    center: [f32; 3],
    robot: Option<SnapshotPose>,
}

struct Frame {
    tick: u32,
    fighters: Vec<Option<FighterPose>>,
}

impl Frame {
    fn fighter(&self, slot: u8) -> Option<&FighterPose> {
        self.fighters.get(usize::from(slot))?.as_ref()
    }

    fn robot(&self, slot: u8) -> Option<&SnapshotPose> {
        self.fighter(slot)?.robot.as_ref()
    }
}

pub struct Interpolation {
    delay: f32,
    frames: VecDeque<Frame>,
    /// The tick the other fighters are drawn at (fractional), once there is a snapshot.
    clock: Option<f32>,
}

impl Interpolation {
    /// Draws `delay` ticks behind the newest snapshot (practice: 1, between the last two ticks).
    #[must_use]
    pub const fn new(delay: f32) -> Self {
        Self {
            delay,
            frames: VecDeque::new(),
            clock: None,
        }
    }

    /// Forgets every snapshot (a new connection).
    pub fn clear(&mut self) {
        self.frames.clear();
        self.clock = None;
    }

    /// Buffers a snapshot (older or repeated ticks are ignored).
    pub fn push(&mut self, snapshot: &Snapshot) {
        let previous = self.frames.back();
        if previous.is_some_and(|frame| frame.tick >= snapshot.tick) {
            return;
        }
        let living = snapshot.fighters.iter().filter(|fighter| fighter.alive);
        let slots = living
            .clone()
            .map(|fighter| usize::from(fighter.slot) + 1)
            .max()
            .unwrap_or_default();
        let mut fighters = Vec::with_capacity(slots);
        fighters.resize_with(slots, || None);
        for fighter in living {
            let slot = fighter.slot;
            let robot = fighter.robot.as_ref().and_then(|state| {
                SnapshotPose::new(
                    state,
                    Vec3::from(fighter.position) * METRES_PER_UNIT,
                    previous.and_then(|frame| frame.robot(slot)),
                )
            });
            fighters[usize::from(slot)] = Some(FighterPose {
                center: fighter.position,
                robot,
            });
        }
        self.frames.push_back(Frame {
            tick: snapshot.tick,
            fighters,
        });
        while self.frames.len() > FRAMES {
            self.frames.pop_front();
        }
    }

    /// One local tick: the clock moves a tick, eased toward the delay behind the newest snapshot
    /// and never past it.
    pub fn advance(&mut self) {
        let Some(newest) = self.frames.back() else {
            return;
        };
        #[allow(clippy::cast_precision_loss)]
        let newest = newest.tick as f32;
        let target = newest - self.delay;
        let clock = match self.clock {
            Some(clock) if (target - clock).abs() <= SNAP_TICKS => {
                clock + 1.0 + (target - (clock + 1.0)) * EASE
            }
            _ => target,
        };
        self.clock = Some(clock.min(newest));
    }

    /// The whole tick the other fighters show at (an online shot's view tick).
    #[must_use]
    pub fn view_tick(&self) -> Option<u32> {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        self.clock.map(|clock| clock.round().max(0.0) as u32)
    }

    /// Where `slot`'s fighter is drawn `blend` (0..1) of a tick after the clock, `None` while it
    /// is dead or absent there.
    #[must_use]
    pub fn center(&self, slot: u8, blend: f32) -> Option<[f32; 3]> {
        let (before, next, t) = self.around(blend)?;
        let Some(before) = before else {
            return Some(next.fighter(slot)?.center);
        };
        let from = before.fighter(slot)?.center;
        let Some(to) = next.fighter(slot) else {
            // Died between the two: drawn where it was until the snapshot that saw it gone.
            return Some(from);
        };
        Some([0, 1, 2].map(|axis| from[axis] + (to.center[axis] - from[axis]) * t))
    }

    /// Where `slot`'s mechanical robot's bodies are drawn `blend` (0..1) of a tick after the
    /// clock, between the same two snapshots as its centre ([`Self::center`]).
    #[must_use]
    pub fn frames(&self, slot: u8, blend: f32) -> Option<Frames> {
        let (before, next, t) = self.around(blend)?;
        let Some(before) = before else {
            return Some(next.robot(slot)?.frames.clone());
        };
        let from = &before.robot(slot)?.frames;
        let Some(to) = next.robot(slot) else {
            return Some(from.clone());
        };
        Some(from.blend(&to.frames, t))
    }

    /// The buffered snapshots around `blend` of a tick after the clock (the one before, unless
    /// the clock is at or before the oldest, and the one at or after) and how far between them.
    fn around(&self, blend: f32) -> Option<(Option<&Frame>, &Frame, f32)> {
        let newest = self.frames.back()?;
        #[allow(clippy::cast_precision_loss)]
        let at = (self.clock? + blend).min(newest.tick as f32);
        let after = self
            .frames
            .iter()
            .position(|frame| {
                #[allow(clippy::cast_precision_loss)]
                let tick = frame.tick as f32;
                tick >= at
            })
            .unwrap_or(self.frames.len() - 1);
        let next = &self.frames[after];
        let Some(before) = after.checked_sub(1).map(|index| &self.frames[index]) else {
            return Some((None, next, 1.0));
        };
        #[allow(clippy::cast_precision_loss)]
        let t = (at - before.tick as f32) / (next.tick - before.tick) as f32;
        Some((Some(before), next, t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shooter_sim::{Arena, Rules, Session};

    /// Plays a bot match whose snapshots arrive `pattern[local tick]` at a time; returns how far
    /// the drawing clock's per-tick step strays from one tick (0: perfectly even motion) and
    /// how far a drawn fighter strays from where the match had it at the clock's tick.
    fn unevenness(snapshots: &[Snapshot], pattern: &[usize]) -> (f32, f32) {
        let mut interpolation = Interpolation::new(ONLINE_DELAY_TICKS);
        let mut arrived = snapshots.iter();
        let (mut stray, mut off) = (0.0f32, 0.0f32);
        let mut last = None;
        for local in 0..snapshots.len() - 20 {
            for snapshot in arrived.by_ref().take(pattern[local % pattern.len()]) {
                interpolation.push(snapshot);
            }
            interpolation.advance();
            let clock = interpolation.clock.unwrap_or_default();
            if local >= 60 {
                stray = stray.max((clock - last.unwrap_or(clock - 1.0) - 1.0).abs());
                let whole = interpolation.view_tick().unwrap();
                let truth = snapshots
                    .iter()
                    .find(|snapshot| snapshot.tick == whole)
                    .unwrap();
                for fighter in truth.fighters.iter().filter(|fighter| fighter.alive) {
                    #[allow(clippy::cast_precision_loss)]
                    let blend = whole as f32 - clock;
                    if let Some(drawn) = interpolation.center(fighter.slot, blend) {
                        for (drawn, truth) in drawn.iter().zip(fighter.position) {
                            off = off.max((drawn - truth).abs());
                        }
                    }
                }
            }
            last = Some(clock);
        }
        (stray, off)
    }

    #[test]
    fn only_unchanged_robots_share_body_frames_and_motion_is_always_fresh() {
        use shooter_sim::mechanics::fixtures;
        use shooter_sim::robot::{STANDARD, parts::LEG};
        use std::sync::Arc;

        let mut session = Session::with_rules(Arena::greybox(), Rules::practice(1)).unwrap();
        let mut interpolation = Interpolation::new(1.0);
        let mut record = |session: &mut Session| {
            session.step().unwrap();
            let snapshot = session.snapshot();
            interpolation.push(&snapshot);
            let fighter = &snapshot.fighters[0];
            let pose = interpolation.frames.back().unwrap().robot(0).unwrap();
            let expected = Frames::of_state(
                fighter.robot.as_ref().unwrap(),
                Vec3::from(fighter.position) * METRES_PER_UNIT,
            )
            .unwrap();
            assert_eq!(pose.frames, expected);
            Arc::clone(&pose.origins)
        };

        session.rebuild(0, fixtures::car()).unwrap();
        let car = record(&mut session);
        assert!(Arc::ptr_eq(&car, &record(&mut session)));
        session.rebuild(0, STANDARD).unwrap();
        let walker = record(&mut session);
        assert!(!Arc::ptr_eq(&walker, &car));
        let leg = STANDARD
            .parts()
            .iter()
            .find(|part| part.kind == LEG.id)
            .unwrap();
        session.damage_part(0, leg.id, 10_000);
        let damaged = record(&mut session);
        assert!(damaged.len() < walker.len());
        assert!(Arc::ptr_eq(&damaged, &record(&mut session)));
    }

    #[test]
    fn inconsistent_motion_does_not_replay_a_cached_pose() {
        let session = Session::with_rules(Arena::greybox(), Rules::practice(1)).unwrap();
        let mut snapshot = session.snapshot();
        let mut interpolation = Interpolation::new(1.0);
        interpolation.push(&snapshot);
        snapshot.tick += 1;
        snapshot.fighters[0].robot.as_mut().unwrap().bodies.pop();
        interpolation.push(&snapshot);
        let frame = interpolation.frames.back().unwrap();
        assert!(frame.fighter(0).is_some());
        assert!(frame.robot(0).is_none());
    }

    #[test]
    fn a_sparse_slot_disappears_even_when_the_next_frame_is_empty() {
        let session = Session::with_rules(Arena::greybox(), Rules::practice(1)).unwrap();
        let mut snapshot = session.snapshot();
        snapshot.fighters.truncate(1);
        snapshot.fighters[0].slot = 42;
        let mut interpolation = Interpolation::new(1.0);
        interpolation.push(&snapshot);
        interpolation.advance();
        assert_eq!(interpolation.frames.back().unwrap().fighters.len(), 43);
        assert!(interpolation.center(0, 0.0).is_none());
        assert!(interpolation.frames(43, 0.0).is_none());

        snapshot.fighters[0].alive = false;
        snapshot.tick += 1;
        interpolation.push(&snapshot);
        interpolation.advance();
        assert!(interpolation.frames.back().unwrap().fighters.is_empty());
        assert!(interpolation.center(42, 0.5).is_some());
        assert!(interpolation.frames(42, 0.5).is_some());
        snapshot.tick += 1;
        interpolation.push(&snapshot);
        interpolation.advance();
        assert!(interpolation.center(42, 0.5).is_none());
        assert!(interpolation.frames(42, 0.5).is_none());
    }

    /// A bot match's snapshots delivered in jittery bunches (0-3 a tick, one a tick on average)
    /// draw as evenly as punctual ones: the clock steps a steady tick and the fighters are where
    /// the match had them.
    #[test]
    fn jittery_snapshots_draw_smoothly() {
        let mut session = Session::with_rules(Arena::greybox(), Rules::deathmatch(11)).unwrap();
        let snapshots: Vec<Snapshot> = (0..400)
            .map(|_| {
                session.step().unwrap();
                session.snapshot()
            })
            .collect();
        for pattern in [&[1][..], &[1, 0, 2, 1, 0, 0, 3, 1, 1, 0, 2]] {
            let (stray, off) = unevenness(&snapshots, pattern);
            assert!(stray < 0.1, "{pattern:?}: the clock strayed {stray} ticks");
            assert!(
                off < 0.01,
                "{pattern:?}: a fighter was drawn {off} units off"
            );
        }
    }

    /// Each living fighter's robot is drawn between the same two snapshots as its centre.
    #[test]
    fn robots_are_drawn_where_their_fighters_are() {
        let mut session = Session::with_rules(Arena::greybox(), Rules::deathmatch(4)).unwrap();
        let mut interpolation = Interpolation::new(1.0);
        for _ in 0..90 {
            session.step().unwrap();
            interpolation.push(&session.snapshot());
            interpolation.advance();
        }
        let snapshot = session.snapshot();
        let mut drawn = 0;
        for fighter in snapshot.fighters.iter().filter(|fighter| fighter.alive) {
            let Some(center) = interpolation.center(fighter.slot, 0.5) else {
                continue;
            };
            let frames = interpolation.frames(fighter.slot, 0.5).unwrap();
            let center = Vec3::from(center) * METRES_PER_UNIT;
            assert!(frames.center.distance(center) < 1e-4, "{center}");
            assert!(frames.root().w_axis.truncate().distance(center) < 2.0);
            drawn += 1;
        }
        assert!(drawn > 0);
    }

    #[test]
    fn the_clock_never_runs_past_the_newest_snapshot() {
        let mut session = Session::with_rules(Arena::greybox(), Rules::deathmatch(2)).unwrap();
        let mut interpolation = Interpolation::new(ONLINE_DELAY_TICKS);
        session.step().unwrap();
        interpolation.push(&session.snapshot());
        for _ in 0..20 {
            interpolation.advance();
        }
        assert_eq!(interpolation.view_tick(), Some(session.ticks()));
    }
}
