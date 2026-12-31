//! What acid does to a robot as it is drawn: it clings to the parts it hits and runs down them,
//! they fizz and darken with what it has eaten, and a part it destroys sags into the puddle.
//! Presentation only, from the host's events ([`Event::Hit`]) and part healths.

use super::draw::HIDDEN;
use super::model::Model;
use super::pose::{Posed, PosedPart, ramp};
use super::track::above_ground;
use crate::scene::METRES_PER_UNIT;
use render_engine::fluid::Blob;
use render_engine::glam::{Mat4, Vec3};
use render_engine::mesh::MeshData;
use shooter_sim::damage::PartDamage;
use shooter_sim::physics::World;
use shooter_sim::robot::{BETA, PartId};
use shooter_sim::{Assembly, Event, Weapon};

/// Seconds a destroyed part takes to melt away, and a killed robot to slump.
const MELTS: f32 = 2.6;
const SLUMPS: f32 = 3.2;
/// How far a killed robot melts: a heap stays.
const SLUMP: f32 = 0.6;
/// What bare metal eaten through is tinted.
const EATEN: Vec3 = Vec3::new(0.13, 0.15, 0.045);

/// Hits kept for a robot that is not being drawn.
const HITS: usize = 64;
/// The points acid clings to on a part's surface, chosen from this many.
const SPOTS: usize = 48;
const CANDIDATES: u32 = 384;
/// Gobs of acid on one robot at most, how long each lasts (seconds) and how big it starts and
/// grows (metres).
const GOBS: usize = 40;
const LIFE: f32 = 2.4;
const SMALL: f32 = 0.034;
const LARGE: f32 = 0.075;
/// Metres a second a gob runs down a part.
const RUNS: f32 = 0.32;
/// Puffs of vapour a second from each gob, and from one robot at most.
const FIZZ: f32 = 2.6;
const MOST_FIZZ: f32 = 26.0;

/// What acid has done to every fighter, by slot.
#[derive(Clone, Debug, Default)]
pub struct Corrosion {
    slots: Vec<Corroded>,
}

/// What acid has done to one fighter's parts this life.
#[derive(Clone, Debug, Default)]
pub struct Corroded {
    parts: Vec<Eaten>,
    /// Hits not drawn yet: the part and where (metres).
    hits: Vec<(PartId, Vec3)>,
    /// Killed by acid: how long ago, and the ground below it.
    killed: Option<(f32, f32)>,
}

#[derive(Clone, Copy, Debug)]
struct Eaten {
    part: PartId,
    damage: f32,
    /// Of its whole health, what acid took and nothing repaired: 0 to 1.
    share: f32,
    /// Destroyed by acid: how long ago, and the ground below it.
    melting: Option<(f32, f32)>,
}

impl Corrosion {
    /// One tick of `seconds` and its `events`, over the ground of `world`.
    pub fn tick(&mut self, events: &[Event], world: Option<&World>, seconds: f32) {
        for slot in &mut self.slots {
            let melting = slot.parts.iter_mut().filter_map(|p| p.melting.as_mut());
            for (age, _) in melting.chain(&mut slot.killed) {
                *age += seconds;
            }
        }
        let ground = |at: Vec3| {
            let below = world.and_then(|world| above_ground(world, at + Vec3::Y * 0.05));
            at.y + 0.05 - below.unwrap_or(0.05)
        };
        for event in events {
            match *event {
                Event::Hit {
                    victim,
                    weapon: Some(Weapon::AcidSprayer),
                    part,
                    damage,
                    at,
                    ..
                } => {
                    let slot = self.slot_mut(victim);
                    let at = Vec3::from(at) * METRES_PER_UNIT;
                    #[allow(clippy::cast_precision_loss)]
                    let damage = damage.max(0) as f32;
                    slot.part_mut(part).damage += damage;
                    if slot.hits.len() < HITS {
                        slot.hits.push((part, at));
                    }
                }
                Event::Detached {
                    slot,
                    part,
                    destroyed: true,
                } => {
                    if let Some(at) = struck(events, slot, Some(part)) {
                        let eaten = self.slot_mut(slot).part_mut(part);
                        eaten.share = 1.0;
                        eaten.melting = Some((0.0, ground(at)));
                    }
                }
                Event::Killed {
                    victim,
                    weapon: Some(Weapon::AcidSprayer),
                    ..
                } => {
                    if let Some(at) = struck(events, victim, None) {
                        self.slot_mut(victim).killed = Some((0.0, ground(at)));
                    }
                }
                Event::Spawned { slot, .. } => *self.slot_mut(slot) = Corroded::default(),
                _ => {}
            }
        }
    }

    /// `slot`, alive as `build`, has the healths `parts`: what is repaired or replaced is clean.
    pub fn parts(&mut self, slot: u8, build: &Assembly, parts: &PartDamage) {
        self.slot_mut(slot).parts.retain_mut(|eaten| {
            let Some(index) = build.parts().iter().position(|p| p.id == eaten.part) else {
                return false;
            };
            if !parts.attached(index) {
                return true;
            }
            eaten.melting = None;
            let whole = BETA
                .part_type(build.parts()[index].kind)
                .map_or(1.0, |spec| f32::from(spec.health.max(1)));
            eaten.damage = eaten.damage.min(whole - f32::from(parts.health()[index]));
            eaten.share = (eaten.damage / whole).clamp(0.0, 1.0);
            eaten.damage > 0.0
        });
    }

    #[must_use]
    pub fn slot(&self, slot: u8) -> Option<&Corroded> {
        self.slots.get(usize::from(slot))
    }

    /// The hits so far have been drawn.
    pub fn drawn(&mut self) {
        for slot in &mut self.slots {
            slot.hits.clear();
        }
    }

    fn slot_mut(&mut self, slot: u8) -> &mut Corroded {
        let slot = usize::from(slot);
        if self.slots.len() <= slot {
            self.slots.resize_with(slot + 1, Corroded::default);
        }
        &mut self.slots[slot]
    }
}

/// Where (metres) acid last struck `victim` this tick, on `part` if one is asked for.
fn struck(events: &[Event], victim: u8, part: Option<PartId>) -> Option<Vec3> {
    events.iter().rev().find_map(|event| match *event {
        Event::Hit {
            victim: hit,
            weapon: Some(Weapon::AcidSprayer),
            part: struck,
            at,
            ..
        } if hit == victim && part.is_none_or(|part| part == struck) => {
            Some(Vec3::from(at) * METRES_PER_UNIT)
        }
        _ => None,
    })
}

impl Corroded {
    fn part_mut(&mut self, part: PartId) -> &mut Eaten {
        let index = self.parts.iter().position(|eaten| eaten.part == part);
        let index = index.unwrap_or_else(|| {
            self.parts.push(Eaten {
                part,
                damage: 0.0,
                share: 0.0,
                melting: None,
            });
            self.parts.len() - 1
        });
        &mut self.parts[index]
    }

    fn part(&self, part: PartId) -> Option<&Eaten> {
        self.parts.iter().find(|eaten| eaten.part == part)
    }

    /// What `part`'s own colour is multiplied by.
    #[must_use]
    pub fn tint(&self, part: PartId) -> Vec3 {
        let eaten = self.part(part).map_or(0.0, |eaten| eaten.share);
        let slump = self.killed.map_or(0.0, |(age, _)| 0.8 * age / SLUMPS);
        // The first bites show, too.
        Vec3::ONE.lerp(EATEN, eaten.max(slump.min(0.8)).powf(0.6))
    }

    /// How far `part` has melted (1: away), and the ground it melts into.
    fn melted(&self, part: PartId) -> Option<(f32, f32)> {
        let own = (self.part(part).and_then(|eaten| eaten.melting))
            .map(|(age, ground)| ((age / MELTS).min(1.0), ground));
        let slump = self
            .killed
            .map(|(age, ground)| (SLUMP * (age / SLUMPS).min(1.0), ground));
        own.or(slump)
    }

    /// Sags what melts of `posed`.
    pub(super) fn sag(&self, model: &Model, posed: &mut Posed) {
        let heap = posed.world_from_robot.w_axis.truncate();
        for (part, pose) in model.parts.iter().zip(&mut posed.parts) {
            let own = self.part(part.id).is_some_and(|e| e.melting.is_some());
            if let Some((share, ground)) = self.melted(part.id) {
                // A killed robot sinks as one.
                let about = if own {
                    pose.world_from_local.w_axis.truncate()
                } else {
                    heap
                };
                pose.world_from_local =
                    sagged(pose.world_from_local, about, share, ground, part.id.0);
            }
        }
        for (modification, frame) in model.mods.iter().zip(&mut posed.mods) {
            let part = model.parts[modification.part].id;
            if let Some((share, ground)) = self.melted(part) {
                *frame = sagged(*frame, heap, share, ground, part.0);
            }
        }
    }
}

/// `frame` melted by `share` down onto `ground`: flatter, wider and leaning, then gone.
fn sagged(frame: Mat4, about: Vec3, share: f32, ground: f32, seed: u8) -> Mat4 {
    if share >= 1.0 {
        return HIDDEN;
    }
    let soft = ramp(share, 0.0, 1.0);
    let turn = f32::from(seed) * 2.4;
    let lean = Vec3::new(turn.cos(), 0.0, turn.sin()) * (0.45 * soft);
    let foot = Vec3::new(about.x, ground, about.z);
    let mut melt = Mat4::from_scale(Vec3::new(
        1.0 + 0.35 * soft,
        1.0 - 0.93 * soft,
        1.0 + 0.35 * soft,
    ));
    melt.y_axis += (lean * (1.0 - soft)).extend(0.0);
    let sinks = Vec3::Y * (0.08 * ramp(share, 0.7, 1.0));
    Mat4::from_translation(foot - sinks) * melt * Mat4::from_translation(-foot) * frame
}

/// Points spread over a part's surface, in its bind space, kept once its mesh is uploaded.
#[derive(Clone, Debug, Default)]
pub(super) struct Surface(Vec<Spot>);

#[derive(Clone, Copy, Debug)]
struct Spot {
    point: Vec3,
    normal: Vec3,
    joint: Option<usize>,
}

impl Surface {
    pub fn of(mesh: &MeshData) -> Self {
        let corners = |triangle: &[u32; 3]| triangle.map(|i| mesh.positions[i as usize]);
        let areas = mesh.indices.as_chunks::<3>().0.iter().map(|triangle| {
            let [a, b, c] = corners(triangle);
            (b - a).cross(c - a).length()
        });
        let areas: Vec<f32> = areas
            .scan(0.0, |sum, area| {
                *sum += area;
                Some(*sum)
            })
            .collect();
        let Some(&whole) = areas.last().filter(|whole| **whole > 0.0) else {
            return Self::default();
        };
        #[allow(clippy::cast_precision_loss)]
        let mut candidates: Vec<(Spot, f32)> = (0..CANDIDATES)
            .map(|k| {
                let share = (k as f32 + 0.5) / CANDIDATES as f32 * whole;
                let index = areas.partition_point(|sum| *sum < share);
                let triangle = mesh.indices.as_chunks::<3>().0[index.min(areas.len() - 1)];
                let [a, b, c] = corners(&triangle);
                // Golden-ratio steps over the triangle.
                let (u, v) = (
                    (k as f32 * 0.754_878).fract(),
                    (k as f32 * 0.569_84).fract(),
                );
                let (u, v) = if u + v > 1.0 {
                    (1.0 - u, 1.0 - v)
                } else {
                    (u, v)
                };
                let first = triangle[0] as usize;
                let normals = triangle.map(|i| mesh.normals.get(i as usize).copied());
                let normal = normals.into_iter().flatten().sum::<Vec3>();
                let spot = Spot {
                    point: a + (b - a) * u + (c - a) * v,
                    normal: normal.normalize_or((b - a).cross(c - a).normalize_or(Vec3::Y)),
                    joint: mesh.joints.get(first).map(|joints| usize::from(joints[0])),
                };
                (spot, f32::INFINITY)
            })
            .collect();
        // Each the furthest from those before it.
        let spots = (0..SPOTS).filter_map(|_| {
            let (next, far) = candidates
                .iter()
                .copied()
                .max_by(|a, b| a.1.total_cmp(&b.1))?;
            for (spot, nearest) in &mut candidates {
                *nearest = nearest.min(spot.point.distance_squared(next.point));
            }
            (far > 0.0).then_some(next)
        });
        Self(spots.collect())
    }

    /// Where `spot` is on the part as `posed`, and out of it.
    fn at(&self, spot: usize, posed: &PosedPart) -> (Vec3, Vec3) {
        let Spot {
            point,
            normal,
            joint,
        } = self.0[spot];
        let bone = joint
            .zip(posed.palette.as_ref())
            .and_then(|(joint, palette)| palette.get(joint))
            .copied()
            .unwrap_or(Mat4::IDENTITY);
        let frame = posed.world_from_local * bone;
        (
            frame.transform_point3(point),
            frame.transform_vector3(normal).normalize_or(Vec3::Y),
        )
    }

    fn nearest(&self, at: Vec3, posed: &PosedPart) -> Option<usize> {
        let far = |spot: &usize| self.at(*spot, posed).0.distance_squared(at);
        (0..self.0.len()).min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    /// The spot acid runs to from `spot`: a near one, below it.
    fn below(&self, spot: usize, posed: &PosedPart) -> Option<usize> {
        let from = self.at(spot, posed).0;
        (0..self.0.len())
            .filter_map(|next| {
                let way = self.at(next, posed).0 - from;
                let far = way.length();
                (way.y < -0.02 && -way.y > 0.5 * far && far < 0.35).then_some((next, far))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(next, _)| next)
    }
}

/// The acid on one robot as drawn.
#[derive(Debug, Default)]
pub(super) struct Coat {
    gobs: Vec<Gob>,
    /// Puffs due.
    fizz: f32,
    puffs: usize,
}

#[derive(Clone, Copy, Debug)]
struct Gob {
    /// The part's index in the model.
    part: usize,
    spot: usize,
    /// Where it runs, and how far of the way it is.
    to: Option<(usize, f32)>,
    /// It has run off the part: where it falls, and how fast.
    falls: Option<(Vec3, f32)>,
    age: f32,
    radius: f32,
}

/// The acid on a robot to draw this frame, and where it fizzes (metres).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clinging {
    pub acid: Vec<Blob>,
    pub fizz: Vec<Vec3>,
}

impl Coat {
    /// `seconds` on, with `corroded`'s new hits, over the parts as `posed`; `surface` is each
    /// model part's.
    pub fn advance<'a>(
        &mut self,
        corroded: Option<&Corroded>,
        model: &Model,
        posed: &[PosedPart],
        surface: impl Fn(usize) -> &'a Surface,
        seconds: f32,
    ) -> Clinging {
        for &(part, at) in corroded.iter().flat_map(|corroded| &corroded.hits) {
            if let Some(index) = model.parts.iter().position(|p| p.id == part)
                && let Some(spot) = surface(index).nearest(at, &posed[index])
            {
                self.wet(index, spot);
            }
        }
        if let Some(corroded) = corroded {
            // What melts is acid all over.
            for (index, part) in model.parts.iter().enumerate() {
                let melted = corroded.melted(part.id).map(|(share, _)| share);
                let spots = surface(index).0.len();
                if melted.is_some_and(|share| share < 0.8 * SLUMP) && spots > 0 {
                    let on = self.gobs.iter().filter(|gob| gob.part == index).count();
                    if on < 6 {
                        self.wet(index, (self.puffs + on * 11 + index * 7) % spots);
                    }
                }
            }
        }
        let mut drawn = Clinging::default();
        self.gobs.retain_mut(|gob| {
            gob.age += seconds;
            let pose = &posed[gob.part];
            if gob.age >= LIFE || pose.world_from_local == HIDDEN {
                return false;
            }
            let radius = gob.radius * ramp(LIFE - gob.age, 0.0, 0.8).max(0.25);
            if let Some((at, speed)) = &mut gob.falls {
                *speed += 9.81 * seconds;
                at.y -= *speed * seconds;
                drawn.acid.push(blob(*at, 0.6 * radius, -Vec3::Y * *speed));
                return gob.age < LIFE - 0.4;
            }
            let surface = surface(gob.part);
            let (mut at, mut out) = surface.at(gob.spot, pose);
            if let Some((next, share)) = &mut gob.to {
                let (to, turned) = surface.at(*next, pose);
                *share += RUNS * seconds / at.distance(to).max(0.01);
                if *share >= 1.0 {
                    gob.spot = *next;
                    (at, out) = (to, turned);
                    gob.to = surface.below(gob.spot, pose).map(|next| (next, 0.0));
                    if gob.to.is_none() {
                        gob.falls = Some((to - Vec3::Y * radius, 0.0));
                    }
                } else {
                    at = at.lerp(to, *share);
                    out = out.lerp(turned, *share);
                }
            } else if gob.age > 0.15 {
                // It holds on first, then runs.
                gob.to = surface.below(gob.spot, pose).map(|next| (next, 0.0));
            }
            // Half sunk in, and drawn out along its way.
            let runs = if gob.to.is_some() { 1.6 } else { 0.0 };
            drawn
                .acid
                .push(blob(at + out * (0.25 * radius), radius, -Vec3::Y * runs));
            true
        });
        #[allow(clippy::cast_precision_loss)]
        let rate = (self.gobs.len() as f32 * FIZZ).min(MOST_FIZZ);
        self.fizz += rate * seconds;
        while self.fizz >= 1.0 && !drawn.acid.is_empty() {
            self.fizz -= 1.0;
            self.puffs += 1;
            let blob = drawn.acid[self.puffs * 7 % drawn.acid.len()];
            drawn.fizz.push(blob.position + Vec3::Y * blob.radius);
        }
        self.fizz = self.fizz.min(1.0);
        drawn
    }

    /// More acid on a part's `spot`.
    fn wet(&mut self, part: usize, spot: usize) {
        let here = |gob: &&mut Gob| gob.part == part && gob.spot == spot && gob.falls.is_none();
        if let Some(gob) = self.gobs.iter_mut().find(here) {
            gob.radius = (gob.radius + 0.004).min(LARGE);
            gob.age = gob.age.min(0.5 * LIFE);
        } else if self.gobs.len() < GOBS {
            self.gobs.push(Gob {
                part,
                spot,
                to: None,
                falls: None,
                age: 0.0,
                radius: SMALL,
            });
        }
    }
}

fn blob(position: Vec3, radius: f32, velocity: Vec3) -> Blob {
    Blob {
        position,
        radius,
        velocity,
        lying: None,
        foam: 0.25,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use render_engine::mesh::Shape;
    use shooter_sim::robot::STANDARD;

    const PART: PartId = PartId(2);

    fn hit(damage: i32) -> Event {
        Event::Hit {
            victim: 1,
            attacker: Some(0),
            weapon: Some(Weapon::AcidSprayer),
            part: PART,
            damage,
            at: [0.0, 40.0, 0.0],
        }
    }

    #[test]
    fn a_part_darkens_with_what_acid_took_and_is_clean_again_once_repaired() {
        let mut corrosion = Corrosion::default();
        let index = (STANDARD.parts().iter())
            .position(|p| p.id == PART)
            .unwrap();
        let mut parts = PartDamage::fresh(&STANDARD);
        corrosion.tick(&[hit(10)], None, 1.0 / 60.0);
        parts.hurt(&STANDARD, index, 10);
        corrosion.parts(1, &STANDARD, &parts);
        let first = corrosion.slot(1).unwrap().tint(PART);
        assert!(first.max_element() < 0.95, "{first}");
        corrosion.tick(&[hit(10)], None, 1.0 / 60.0);
        parts.hurt(&STANDARD, index, 10);
        corrosion.parts(1, &STANDARD, &parts);
        assert!(corrosion.slot(1).unwrap().tint(PART).x < first.x);
        corrosion.parts(1, &STANDARD, &PartDamage::fresh(&STANDARD));
        assert_eq!(corrosion.slot(1).unwrap().tint(PART), Vec3::ONE);
    }

    #[test]
    fn only_a_part_acid_destroyed_melts_and_a_new_life_is_clean() {
        let gone = Event::Detached {
            slot: 1,
            part: PART,
            destroyed: true,
        };
        let mut corrosion = Corrosion::default();
        corrosion.tick(&[gone], None, 1.0 / 60.0);
        assert!(corrosion.slot(1).is_none_or(|s| s.melted(PART).is_none()));
        corrosion.tick(&[hit(8), gone], None, 1.0 / 60.0);
        let share = |corrosion: &Corrosion| corrosion.slot(1).unwrap().melted(PART).unwrap().0;
        assert!(share(&corrosion) < 0.1);
        corrosion.tick(&[], None, MELTS);
        assert!(share(&corrosion) >= 1.0);
        assert_eq!(
            sagged(Mat4::IDENTITY, Vec3::ZERO, 1.0, 0.0, 1),
            HIDDEN,
            "melted away"
        );
        corrosion.tick(&[Event::Spawned { slot: 1, yaw: 0 }], None, 0.0);
        assert!(corrosion.slot(1).unwrap().melted(PART).is_none());
    }

    #[test]
    fn acid_runs_down_a_surface_and_stays_on_it() {
        let half = Vec3::new(0.1, 0.4, 0.1);
        let surface = Surface::of(&MeshData::shape(Shape::Cuboid(half * 2.0)));
        assert_eq!(surface.0.len(), SPOTS);
        let posed = PosedPart {
            world_from_local: Mat4::from_translation(Vec3::Y),
            palette: None,
            damaged: false,
            detached: false,
        };
        let mut spot = surface.nearest(Vec3::new(0.1, 1.4, 0.0), &posed).unwrap();
        let mut steps = 0;
        while let Some(next) = surface.below(spot, &posed) {
            assert!(surface.at(next, &posed).0.y < surface.at(spot, &posed).0.y);
            spot = next;
            steps += 1;
        }
        assert!(steps > 1, "{steps}");
        assert!(surface.at(spot, &posed).0.y < 0.8, "it reaches the bottom");
    }
}
