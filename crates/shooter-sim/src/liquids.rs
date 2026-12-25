//! Liquids as matter: the fuel gun's fuel and the acid sprayer's acid (and fuel a soaked robot
//! drips) fly as droplets and pool on the arena as a shallow fluid.
//!
//! - **Droplets.** A liquid gun pours [`STREAM_DROPLETS`] droplets a tick out of its muzzle at
//!   [`STREAM_SPEED`], each a share of what it pumped. A droplet is a ballistic body under the
//!   match's gravity ([`crate::player::GRAVITY`]): integer subunits and subunits per tick, so
//!   every platform agrees. Its launch is solved so the stream comes down on the camera's
//!   target ([`launch`]); the reticle traces the same arc ([`arc`]). A droplet that meets a
//!   robot wets it (the session decides what that does), one that meets a floor joins the pool
//!   there carrying its momentum ([`Pools::deposit`]), one that meets a wall or a ceiling runs
//!   down it (a drip from where it struck).
//! - **Pools.** Liquid on the floor is a set of [`Blob`]s, particles of a shallow fluid at any
//!   position on any surface: no grid. A blob wets a disc of the floor round it as big as its
//!   volume spread as a film ([`radius`]). Every [`FLOW_TICKS`] the pools flow as smoothed
//!   particles do: the depth at a blob is its neighbours' volume within [`SUPPORT_UNITS`] summed
//!   by nearness; where it stands above a film ([`FILM_DEPTH`]) the liquid pushes its
//!   neighbours apart, gravity pulls it down the slope of the floor under it, friction damps
//!   it, and once it thins to a film at rest it clings. So liquid has momentum and no shape but
//!   its own: a stream pushes its puddle along, a puddle spreads into an irregular pool, runs
//!   down a ramp, stops at a wall and pours off a ledge as droplets that fall to the floor
//!   below; blobs that run onto one spot become one. Fuel evaporates slowly and acid is spent
//!   faster ([`Pools::flow`]).
//! - **Fire.** Fuel burns: a flame, a blast or a burning robot lights the fuel it reaches
//!   ([`Pools::ignite`]); a burning blob burns its fuel away and lights the fuel it touches, so
//!   fire runs across a slick and goes out where the fuel ends.
//!
//! Everything is the host's, one fixed tick at a time, in the order [`crate::Session`] runs it;
//! snapshots carry the droplets and blobs exactly, so a predicting client slides on the same
//! slicks. Values are provisional (Atlas Q2.i123.2).

use crate::aim::Sight;
use crate::damage::Hitboxes;
use crate::fixed::subunits_per_tick;
use crate::physics::{BodyId, SUBUNITS_PER_UNIT, Vec3i, World};
use crate::player::{GRAVITY, KILL_HEIGHT_UNITS};
use crate::weapons::{Trace, subunits, units};

/// What a droplet or a blob is made of.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Liquid {
    /// The robots' fuel: refuels a teammate, soaks anyone else, slick on the floor, burns.
    Fuel,
    /// The acid sprayer's: eats through what it touches.
    Acid,
}

impl Liquid {
    pub const ALL: [Self; 2] = [Self::Fuel, Self::Acid];

    /// Its stable wire tag.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Fuel => 0,
            Self::Acid => 1,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            0 => Some(Self::Fuel),
            1 => Some(Self::Acid),
            _ => None,
        }
    }

    /// What a liquid gun pours a tick (milli-units: for fuel the robot's own fuel,
    /// [`crate::energy`]).
    #[must_use]
    pub const fn per_tick(self) -> u32 {
        match self {
            Self::Fuel => FUEL_PER_TICK,
            Self::Acid => ACID_PER_TICK,
        }
    }
}

/// The fuel gun pours 2.5 fuel a tick (150 a second): a fuel tank's 1000 in under seven seconds.
pub const FUEL_PER_TICK: u32 = 2_500;
/// The acid sprayer pours 2 units of acid a tick out of its sealed tank.
pub const ACID_PER_TICK: u32 = 2_000;
/// How many ticks of acid a sprayer's sealed tank holds: six seconds, never refilled.
pub const ACID_TANK_TICKS: u16 = 360;
/// The droplets a liquid gun pours a tick.
pub const STREAM_DROPLETS: usize = 1;
/// How fast a stream leaves its muzzle: 18 m/s, about 33 m at 45° under the match's gravity.
pub const STREAM_SPEED: i32 = subunits_per_tick(1_800);
/// The fastest a droplet falls (subunits a tick, about 56 m/s).
pub const TERMINAL: i32 = 24_000;
/// How long a droplet flies at most (it falls out of the arena long before).
pub const DROPLET_LIFETIME: u16 = 300;
/// The most droplets in flight; past it the oldest is gone.
pub const MAX_DROPLETS: usize = 320;

/// A film's worth of liquid (milli-units): what wets a floor 40 cm across.
pub const FILM: u32 = 10_000;
/// How much liquid a square unit of film holds, near enough (milli-units, with pi folded in):
/// a blob wets a disc whose radius squared is its volume over this ([`radius`]).
pub const FILM_PER_AREA: u64 = 16;
/// The smallest and largest a blob wets round its centre (units).
pub const MIN_RADIUS: i32 = 8;
pub const MAX_RADIUS: i32 = 48;
/// The most liquid one blob holds (milli-units): a pour past it lies as more blobs.
pub const BLOB_MAX: u32 = 24_000;
/// The most blobs; past it what lands joins the nearest.
pub const MAX_BLOBS: usize = 256;
/// How far (units) blobs feel each other: the fluid's smoothing length.
pub const SUPPORT_UNITS: i32 = 44;
/// The depth (milli-units, the blobs within the support summed by nearness) at which liquid
/// stops spreading and clings as a film.
pub const FILM_DEPTH: u32 = 14_000;
/// How hard the depth above a film pushes neighbours apart (subunits a tick a flow step per
/// milli-unit of excess).
const PRESSURE_NUM: i64 = 1;
const PRESSURE_DEN: i64 = 1_000;
/// How much harder than a sliding body liquid runs down a slope: it rolls on itself, the floor
/// holds back only its bottom.
const SLOPE_GAIN: i64 = 3;
/// The share of its velocity a blob keeps a flow step (sixteenths): the floor's friction.
const KEEP_SIXTEENTHS: i64 = 13;
/// The fastest a blob runs (subunits a tick, about 2.8 m/s).
const MAX_FLOW: i64 = 1_200;
/// Below this (subunits a tick) a film comes to rest.
const REST_SPEED: i32 = 24;
/// The share of a droplet's horizontal velocity it keeps as it lands (sixteenths).
const SPLASH_SIXTEENTHS: i32 = 3;
/// Blobs nearer than this (units) on one surface become one.
pub const MERGE_UNITS: i32 = 6;
/// The gap (units) fire jumps from a burning blob to the fuel beside it.
pub const SPREAD_UNITS: i32 = 12;
/// A step (units) liquid runs over as one surface: higher is a wall, lower a ledge it pours
/// off.
pub const STEP_UNITS: i32 = 12;
/// The pools flow every this many ticks.
pub const FLOW_TICKS: u32 = 2;

/// Fuel enough under a robot to make it slick.
pub const SLICK: u32 = 1_200;
/// How much of its grip (thousandths) a robot keeps on a slick: it slides.
pub const SLICK_GRIP: u16 = 45;
/// Acid enough under a robot to eat it.
pub const CORROSIVE: u32 = 800;
/// A robot in a deep pool of acid loses this much from its lowest part every [`ACID_POOL_TICKS`] (60
/// a second); a film eats slower ([`pool_damage`]).
pub const ACID_POOL_DAMAGE: i32 = 6;
pub const ACID_POOL_TICKS: u32 = 6;
/// What an acid droplet does to the part it strikes: three a droplet, six a tick from a
/// sprayer, through half of a plate.
pub const ACID_HIT_DAMAGE: i32 = 3;
pub const ACID_PENETRATION: u8 = 50;
/// The most fuel a robot can be soaked with (milli-units); more runs off.
pub const SOAK_MAX: u32 = 60_000;
/// Soaked with this much, its feet or tyres are oily: it keeps [`SOAKED_GRIP`] of its grip.
pub const SOAKED: u32 = 10_000;
pub const SOAKED_GRIP: u16 = 350;
/// A soaked robot drips every this many ticks.
pub const DRIP_TICKS: u32 = 12;
/// How long a lit robot burns without fuel on it to feed the fire.
pub const BURN_TICKS: u16 = 90;
/// A burning robot loses this much from its chassis every [`BURN_DAMAGE_TICKS`], more the more
/// fuel it is soaked with ([`burn_damage`]).
pub const BURN_DAMAGE_TICKS: u32 = 10;
/// Fuel a burning blob burns a flow step, besides a share of what it holds.
const BURN_PER_STEP: u32 = 80;

/// A droplet in flight, in subunits.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Droplet {
    pub liquid: Liquid,
    /// The slot it is credited to (its gun's, or whoever the pool it spilled from was), or
    /// [`NOBODY`].
    pub by: u8,
    /// The body it left (its gun's robot, the robot it drips off), which it passes through.
    pub from: BodyId,
    pub position: [i32; 3],
    /// Subunits per tick.
    pub velocity: [i32; 3],
    /// Milli-units.
    pub volume: u32,
    pub age: u16,
}

/// Credit for no slot.
pub const NOBODY: u8 = u8::MAX;
/// What a spilled droplet passes through: nothing.
pub const NO_BODY: BodyId = BodyId(u64::MAX);

impl Droplet {
    /// Where it is (units).
    #[must_use]
    pub fn position_units(&self) -> [f32; 3] {
        units(self.position)
    }

    /// This tick's flight (units): its velocity.
    #[must_use]
    pub fn translation_units(&self) -> [f32; 3] {
        units(self.velocity)
    }

    /// One tick of flight with nothing met: it moves, gravity pulls, it ages. Whether it still
    /// flies (not out of the arena or too old).
    pub fn advance(&mut self) -> bool {
        for (axis, velocity) in self.position.iter_mut().zip(self.velocity) {
            *axis += velocity;
        }
        self.velocity[1] = (self.velocity[1] + GRAVITY.y).max(-TERMINAL);
        self.age += 1;
        self.age < DROPLET_LIFETIME && self.position[1] > KILL_HEIGHT_UNITS * SUBUNITS_PER_UNIT
    }
}

/// The velocity (subunits per tick) a stream at `speed` leaves `from` (units) with to come down
/// on `target`: the low arc under the match's gravity, or the farthest-reaching one when the
/// target is out of reach. Solved continuously, then corrected for the discrete step
/// ([`Droplet::advance`] moves before gravity pulls), so a droplet is on the arc at every tick.
/// Arithmetic and a square root only, so every platform agrees.
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
pub fn launch(from: [f32; 3], target: [f32; 3], speed: i32) -> [i32; 3] {
    let scale = SUBUNITS_PER_UNIT as f32;
    let d = [0, 1, 2].map(|axis| (target[axis] - from[axis]) * scale);
    let run = (d[0] * d[0] + d[2] * d[2]).sqrt();
    let s = speed as f32;
    let g = -(GRAVITY.y as f32);
    let velocity = if run < 1.0 {
        let up = if d[1] < 0.0 { -s } else { s };
        [0.0, up, 0.0]
    } else {
        let squared = s * s;
        let disc = squared * squared - g * (g * run * run + 2.0 * d[1] * squared);
        // Out of reach it pours at 45°, as far as a stream goes.
        let tan = if disc >= 0.0 {
            (squared - disc.sqrt()) / (g * run)
        } else {
            1.0
        };
        let cos = 1.0 / (1.0 + tan * tan).sqrt();
        let sin = tan * cos;
        [d[0] / run * s * cos, s * sin, d[2] / run * s * cos]
    };
    let mut velocity = velocity.map(|axis| axis.round() as i32);
    velocity[1] -= GRAVITY.y / 2;
    velocity
}

/// The velocity (subunits per tick) a liquid gun's `shot` ([`crate::aim::aimed`]) pours at: down
/// on the camera's target ([`launch`]), or along the gun's mount when it cannot point at it
/// ([`along`]). The one rule the host's streams, the bots and the reticle's arc ([`arc`]) share.
#[must_use]
pub fn stream(shot: &crate::aim::Shot) -> [i32; 3] {
    match shot.reach {
        crate::aim::Reach::Target => launch(shot.from, shot.target.end, STREAM_SPEED),
        crate::aim::Reach::Mount => along(shot.direction(), STREAM_SPEED),
    }
}

/// The velocity (subunits per tick) of a stream at `speed` along the Q16 `direction`: a gun
/// that cannot point at its target pours along its mount.
#[must_use]
pub fn along(direction: [i32; 3], speed: i32) -> [i32; 3] {
    direction.map(|unit| crate::trig::checked_scale(speed, unit).unwrap_or(0))
}

/// Where a droplet leaving `from` (units) at `velocity` comes down (what the reticle marks for
/// a liquid gun): the first of the scenery (the bodies of `world` other than `owner` that
/// `scenery` accepts) and the `fighters` (an index and its parts' hitboxes) on its arc, tick by
/// tick as [`Droplet::advance`] flies it.
#[must_use]
pub fn arc<'a>(
    world: &World,
    from: [f32; 3],
    velocity: [i32; 3],
    owner: BodyId,
    scenery: impl Fn(BodyId) -> bool,
    fighters: impl IntoIterator<Item = (usize, &'a Hitboxes)>,
) -> Sight {
    let fighters: Vec<(usize, &Hitboxes)> = fighters.into_iter().collect();
    let mut droplet = Droplet {
        liquid: Liquid::Fuel,
        by: NOBODY,
        from: owner,
        position: subunits(from),
        velocity,
        volume: 0,
        age: 0,
    };
    loop {
        let origin = droplet.position_units();
        let translation = droplet.translation_units();
        let hit = world.cast_ray(origin, translation, |body| body != owner && scenery(body));
        let reach = hit.map_or(1.0, |hit| hit.fraction);
        let mut met: Option<(usize, f32)> = None;
        for &(index, parts) in &fighters {
            if let Some(fraction) = parts.first(origin, translation)
                && fraction < reach
                && met.is_none_or(|(_, best)| fraction < best)
            {
                met = Some((index, fraction));
            }
        }
        let at = |fraction: f32| [0, 1, 2].map(|axis| origin[axis] + translation[axis] * fraction);
        if met.is_some() || hit.is_some() {
            let end = at(met.map_or(reach, |(_, fraction)| fraction));
            return Sight {
                end,
                fighter: met,
                scenery: Trace {
                    end: at(reach),
                    hit,
                },
            };
        }
        if !droplet.advance() {
            let end = droplet.position_units();
            return Sight {
                end,
                fighter: None,
                scenery: Trace { end, hit: None },
            };
        }
    }
}

/// A parcel of liquid lying on the floor: a particle of the pools, anywhere on any surface (no
/// grid), in subunits.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct Blob {
    /// Its centre on the surface it lies on.
    pub position: [i32; 3],
    /// Its horizontal velocity (subunits a tick): its momentum.
    pub velocity: [i32; 2],
    /// The horizontal part of the surface's normal under it (thousandths): which way and how
    /// steeply its floor slopes, what gravity pulls it along.
    pub slope: [i16; 2],
    /// Milli-units of each liquid in it.
    pub fuel: u32,
    pub acid: u32,
    /// Flow steps it has burned (saturating), 0 while it is not burning.
    pub fire: u8,
    /// The slot that last poured liquid into it ([`NOBODY`]): credited for what its acid and
    /// fire do.
    pub by: u8,
}

impl Blob {
    /// Everything in it.
    #[must_use]
    pub const fn volume(&self) -> u32 {
        self.fuel + self.acid
    }

    /// Its centre (units).
    #[must_use]
    pub fn position_units(&self) -> [f32; 3] {
        units(self.position)
    }

    /// How far (units) it wets the floor round its centre: a film's spread of its volume
    /// ([`FILM_PER_AREA`]), within [`MIN_RADIUS`] and [`MAX_RADIUS`].
    #[must_use]
    pub fn radius(&self) -> i32 {
        radius(self.volume())
    }

    /// Fuel enough in it to slide on.
    #[must_use]
    pub const fn slick(&self) -> bool {
        self.fuel >= SLICK
    }

    #[must_use]
    pub const fn burning(&self) -> bool {
        self.fire > 0
    }

    /// Whether `other` lies on the same surface (within a step).
    fn level(&self, other: &Self) -> bool {
        (self.position[1] - other.position[1]).abs() <= STEP_UNITS * SUBUNITS_PER_UNIT
    }
}

/// The radius (units) `volume` (milli-units) wets as a film.
#[must_use]
pub fn radius(volume: u32) -> i32 {
    let squared = u64::from(volume) / FILM_PER_AREA;
    i32::try_from(squared.isqrt())
        .unwrap_or(MAX_RADIUS)
        .clamp(MIN_RADIUS, MAX_RADIUS)
}

/// The horizontal distance (subunits) between `a` and `b`, as an integer square root.
fn apart(a: [i32; 3], b: [i32; 3]) -> i64 {
    let dx = i64::from(a[0]) - i64::from(b[0]);
    let dz = i64::from(a[2]) - i64::from(b[2]);
    i64::try_from((dx * dx + dz * dz).unsigned_abs().isqrt()).unwrap_or(i64::MAX)
}

/// What a robot whose feet are somewhere stands in: the liquid of every blob that wets that
/// spot, summed ([`Pools::under`]).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Contact {
    pub fuel: u32,
    pub acid: u32,
    /// Some of it burns.
    pub burning: bool,
    /// Who poured the most acid there, else whoever lit or poured it ([`NOBODY`]).
    pub by: u8,
}

impl Contact {
    /// Fuel enough to slide on.
    #[must_use]
    pub const fn slick(&self) -> bool {
        self.fuel >= SLICK
    }

    /// Acid enough to eat what stands in it.
    #[must_use]
    pub const fn corrosive(&self) -> bool {
        self.acid >= CORROSIVE
    }

    #[must_use]
    pub const fn burning(&self) -> bool {
        self.burning
    }
}

/// The floor under `at` (units) within a step of it: its height and the horizontal part of its
/// normal (thousandths), or nothing (a ledge, a hole).
#[allow(clippy::cast_possible_truncation)]
fn floor_under(
    world: &World,
    scenery: impl Fn(BodyId) -> bool + Copy,
    at: [f32; 3],
) -> Option<(f32, [i16; 2])> {
    let step = STEP_UNITS as f32;
    let top = [at[0], at[1] + step, at[2]];
    let hit = world
        .cast_ray(top, [0.0, -2.0 * step, 0.0], scenery)
        .filter(|hit| hit.fraction > 0.0 && hit.normal[1] > 0.5)?;
    let slope = [hit.normal[0], hit.normal[2]].map(|axis| (axis * 1_000.0).round() as i16);
    Some((top[1] - 2.0 * step * hit.fraction, slope))
}

/// The arena's liquids: the droplets in flight and the blobs lying on its floors, both oldest
/// first.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Pools {
    pub droplets: Vec<Droplet>,
    pub blobs: Vec<Blob>,
}

impl Pools {
    /// Nothing anywhere.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.droplets.is_empty() && self.blobs.is_empty()
    }

    pub fn clear(&mut self) {
        self.droplets.clear();
        self.blobs.clear();
    }

    /// A droplet joins the flight; past [`MAX_DROPLETS`] the oldest goes.
    pub fn pour(&mut self, droplet: Droplet) {
        if droplet.volume == 0 {
            return;
        }
        if self.droplets.len() >= MAX_DROPLETS {
            self.droplets.remove(0);
        }
        self.droplets.push(droplet);
    }

    /// The blobs that wet the floor at `feet` (units): within their radius of it, on its level.
    fn wetting(&self, feet: [f32; 3]) -> impl Iterator<Item = (usize, &Blob)> {
        let at = subunits(feet);
        let reach = (STEP_UNITS + 4) * SUBUNITS_PER_UNIT;
        self.blobs.iter().enumerate().filter(move |(_, blob)| {
            (blob.position[1] - at[1]).abs() <= reach
                && apart(blob.position, at) <= i64::from((blob.radius() + 6) * SUBUNITS_PER_UNIT)
        })
    }

    /// What a robot whose feet are at `feet` (units) stands in, if anything.
    #[must_use]
    pub fn under(&self, feet: [f32; 3]) -> Option<Contact> {
        let mut contact: Option<Contact> = None;
        let mut most = 0;
        for (_, blob) in self.wetting(feet) {
            let wet = contact.get_or_insert(Contact {
                by: blob.by,
                ..Contact::default()
            });
            wet.fuel = wet.fuel.saturating_add(blob.fuel);
            wet.acid = wet.acid.saturating_add(blob.acid);
            wet.burning |= blob.burning();
            if blob.acid > most {
                most = blob.acid;
                wet.by = blob.by;
            }
        }
        contact
    }

    /// How much of its grip (thousandths) a robot standing at `feet` keeps, soaked with `soak`:
    /// next to none on a slick, less with oily feet, all of it otherwise.
    #[must_use]
    pub fn grip(&self, feet: [f32; 3], soak: u32) -> u16 {
        let ground = if self.under(feet).is_some_and(|wet| wet.slick()) {
            SLICK_GRIP
        } else {
            1_000
        };
        let feet = if soak >= SOAKED { SOAKED_GRIP } else { 1_000 };
        ground.min(feet)
    }

    /// `volume` of `liquid` lands at `at` (units, on a floor) moving at `velocity` (subunits a
    /// tick), poured by `by`: it joins the blob it lands in, with its momentum, or lies as a new
    /// one on the floor there.
    #[allow(clippy::too_many_arguments)]
    pub fn deposit(
        &mut self,
        world: &World,
        scenery: impl Fn(BodyId) -> bool + Copy,
        at: [f32; 3],
        liquid: Liquid,
        volume: u32,
        velocity: [i32; 3],
        by: u8,
    ) {
        if volume == 0 {
            return;
        }
        // More than a blob holds lands as several, close together on a golden-angle spiral:
        // the pressure spreads them.
        if volume > BLOB_MAX {
            let parts = volume.div_ceil(BLOB_MAX);
            for part in 0..parts {
                let share = volume / parts + u32::from(part < volume % parts);
                #[allow(clippy::cast_precision_loss)]
                let (sin, cos) = libm::sincosf(part as f32 * 2.399_963);
                #[allow(clippy::cast_precision_loss)]
                let reach = 5.0 * libm::sqrtf(part as f32);
                let spot = [at[0] + reach * cos, at[1], at[2] + reach * sin];
                self.deposit(world, scenery, spot, liquid, share, velocity, by);
            }
            return;
        }
        let (y, slope) = floor_under(world, scenery, at).unwrap_or((at[1], [0, 0]));
        let mut landed = Blob {
            position: subunits([at[0], y, at[2]]),
            // What of its way it keeps as it splashes down.
            velocity: [velocity[0], velocity[2]].map(|axis| axis * SPLASH_SIXTEENTHS / 16),
            slope,
            by,
            ..Blob::default()
        };
        match liquid {
            Liquid::Fuel => landed.fuel = volume,
            Liquid::Acid => landed.acid = volume,
        }
        // Into the blob it lands in, unless that one is full.
        let into = self
            .blobs
            .iter()
            .enumerate()
            .filter(|(_, blob)| blob.level(&landed) && blob.volume() + volume <= BLOB_MAX)
            .map(|(index, blob)| (apart(blob.position, landed.position), index, blob))
            .filter(|(distance, _, blob)| *distance <= i64::from(blob.radius() * SUBUNITS_PER_UNIT))
            .min_by_key(|(distance, index, _)| (*distance, *index))
            .map(|(_, index, _)| index);
        let into = into.or_else(|| {
            // Past the most blobs, into the nearest on its level.
            (self.blobs.len() >= MAX_BLOBS)
                .then(|| {
                    self.blobs
                        .iter()
                        .enumerate()
                        .filter(|(_, blob)| blob.level(&landed))
                        .min_by_key(|(index, blob)| (apart(blob.position, landed.position), *index))
                        .map(|(index, _)| index)
                })
                .flatten()
        });
        match into {
            Some(index) => merge(&mut self.blobs[index], &landed),
            None if self.blobs.len() < MAX_BLOBS => self.blobs.push(landed),
            None => {}
        }
    }

    /// Something moving at `velocity` (units a second, horizontal) through the blobs under
    /// `feet` pushes them along.
    #[allow(clippy::cast_possible_truncation)]
    pub fn stir(&mut self, feet: [f32; 3], velocity: [f32; 2]) {
        let speed = (velocity[0] * velocity[0] + velocity[1] * velocity[1]).sqrt();
        if speed < 30.0 {
            return;
        }
        let touched: Vec<usize> = self.wetting(feet).map(|(index, _)| index).collect();
        // A twentieth of its velocity a tick, in subunits a tick.
        let push = velocity.map(|axis| (axis * SUBUNITS_PER_UNIT as f32 / 60.0 / 20.0) as i32);
        for index in touched {
            let blob = &mut self.blobs[index];
            blob.velocity[0] += push[0];
            blob.velocity[1] += push[1];
        }
    }

    /// Lights the fuel of every blob that wets the floor within `radius` (units) of `at`.
    /// Whether any caught.
    pub fn ignite(&mut self, at: [f32; 3], radius: f32) -> bool {
        let at = subunits(at);
        #[allow(clippy::cast_possible_truncation)]
        let reach = (radius * SUBUNITS_PER_UNIT as f32) as i64;
        let mut caught = false;
        for blob in &mut self.blobs {
            let wets = i64::from(blob.radius() * SUBUNITS_PER_UNIT);
            if blob.slick()
                && !blob.burning()
                && i64::from((blob.position[1] - at[1]).abs()) <= reach
                && apart(blob.position, at) <= reach + wets
            {
                blob.fire = 1;
                caught = true;
            }
        }
        caught
    }

    /// One tick of the pools: every [`FLOW_TICKS`] (by `tick`) they flow as particles of a
    /// shallow fluid ([`crate::liquids`]), pour off ledges, merge, burn, spread fire, evaporate
    /// and dry up.
    #[allow(clippy::too_many_lines)]
    pub fn flow(&mut self, world: &World, scenery: impl Fn(BodyId) -> bool + Copy, tick: u32) {
        if self.blobs.is_empty() || !tick.is_multiple_of(FLOW_TICKS) {
            return;
        }
        let support = i64::from(SUPPORT_UNITS * SUBUNITS_PER_UNIT);
        let count = self.blobs.len();
        // How deep the liquid is at each blob: its own and its neighbours' within the support,
        // by how near they are.
        let mut depth = vec![0i64; count];
        for i in 0..count {
            let mut sum = 0i64;
            for j in 0..count {
                let (a, b) = (&self.blobs[i], &self.blobs[j]);
                if !a.level(b) {
                    continue;
                }
                let d = apart(a.position, b.position);
                if d < support {
                    let near = support - d;
                    sum += i64::from(b.volume()) * near * near / (support * support);
                }
            }
            depth[i] = sum;
        }
        // Each blob's push: away from its neighbours, as hard as the liquid round them stands
        // above a film.
        let film = i64::from(FILM_DEPTH);
        let mut push = vec![[0i64; 2]; count];
        for i in 0..count {
            if depth[i] <= film {
                continue;
            }
            for j in 0..count {
                let (a, b) = (&self.blobs[i], &self.blobs[j]);
                if i == j || !a.level(b) {
                    continue;
                }
                let d = apart(a.position, b.position);
                if d >= support {
                    continue;
                }
                let excess = (depth[i] + depth[j] - 2 * film).max(0);
                let strength = excess * (support - d) / support * PRESSURE_NUM / PRESSURE_DEN;
                let (dx, dz) = (
                    i64::from(a.position[0]) - i64::from(b.position[0]),
                    i64::from(a.position[2]) - i64::from(b.position[2]),
                );
                // Two blobs on one spot part along a direction their order picks.
                let (dx, dz, d) = if d == 0 {
                    let sign = if i < j { 1 } else { -1 };
                    (sign, 0, 1)
                } else {
                    (dx, dz, d)
                };
                push[i][0] += strength * dx / d;
                push[i][1] += strength * dz / d;
            }
        }
        let gravity = i64::from(-GRAVITY.y) * i64::from(FLOW_TICKS);
        let mut fallen = Vec::new();
        for i in 0..count {
            let blob = &mut self.blobs[i];
            // Down the slope it lies on, unless it is a film that clings.
            let downhill = if depth[i] * 3 > film {
                blob.slope
                    .map(|axis| gravity * i64::from(axis) * SLOPE_GAIN / 1_000)
            } else {
                [0, 0]
            };
            for axis in 0..2 {
                let v = i64::from(blob.velocity[axis]) + push[i][axis] + downhill[axis];
                let v = v * KEEP_SIXTEENTHS / 16;
                blob.velocity[axis] = i32::try_from(v.clamp(-MAX_FLOW, MAX_FLOW)).unwrap_or(0);
            }
            // A film at rest clings where it lies.
            let slow = blob.velocity.iter().all(|axis| axis.abs() < REST_SPEED);
            if slow && depth[i] <= film && downhill == [0, 0] {
                blob.velocity = [0, 0];
            }
            if blob.velocity == [0, 0] {
                continue;
            }
            let from = blob.position_units();
            let travel = [
                blob.velocity[0] * i32::try_from(FLOW_TICKS).unwrap_or(1),
                0,
                blob.velocity[1] * i32::try_from(FLOW_TICKS).unwrap_or(1),
            ];
            let step = units(travel);
            // Something in its way stops it there.
            let low = [from[0], from[1] + 3.0, from[2]];
            if world.cast_ray(low, step, scenery).is_some() {
                blob.velocity = [0, 0];
                continue;
            }
            let to = [from[0] + step[0], from[1], from[2] + step[2]];
            match floor_under(world, scenery, to) {
                Some((y, slope)) => {
                    blob.position = subunits([to[0], y, to[2]]);
                    blob.slope = slope;
                }
                // Over an edge it pours off: a droplet falling the way it ran.
                None => fallen.push(i),
            }
        }
        for &i in fallen.iter().rev() {
            let blob = self.blobs.remove(i);
            for (liquid, volume) in [(Liquid::Fuel, blob.fuel), (Liquid::Acid, blob.acid)] {
                if volume > 0 {
                    self.pour(Droplet {
                        liquid,
                        by: blob.by,
                        from: NO_BODY,
                        position: [
                            blob.position[0] + blob.velocity[0] * 2,
                            blob.position[1] + SUBUNITS_PER_UNIT,
                            blob.position[2] + blob.velocity[1] * 2,
                        ],
                        velocity: [blob.velocity[0], 0, blob.velocity[1]],
                        volume,
                        age: 0,
                    });
                }
            }
        }
        self.coalesce();
        self.burn_and_dry();
    }

    /// Blobs that have run onto one spot become one.
    fn coalesce(&mut self) {
        let close = i64::from(MERGE_UNITS * SUBUNITS_PER_UNIT);
        let mut i = 0;
        while i < self.blobs.len() {
            let mut j = i + 1;
            while j < self.blobs.len() {
                let (a, b) = (&self.blobs[i], &self.blobs[j]);
                if a.level(b)
                    && a.volume() + b.volume() <= BLOB_MAX
                    && apart(a.position, b.position) <= close
                {
                    let b = self.blobs.remove(j);
                    merge(&mut self.blobs[i], &b);
                } else {
                    j += 1;
                }
            }
            i += 1;
        }
    }

    /// Fire burns fuel and spreads to the fuel of the blobs it touches; fuel evaporates, acid
    /// is spent; a blob with next to nothing in it is gone.
    fn burn_and_dry(&mut self) {
        let lit: Vec<Blob> = self
            .blobs
            .iter()
            .filter(|blob| blob.fire >= 2)
            .copied()
            .collect();
        for blob in &mut self.blobs {
            if blob.burning() || !blob.slick() {
                continue;
            }
            let reach = i64::from((blob.radius() + SPREAD_UNITS) * SUBUNITS_PER_UNIT);
            if lit.iter().any(|fire| {
                fire.level(blob)
                    && apart(fire.position, blob.position)
                        <= reach + i64::from(fire.radius() * SUBUNITS_PER_UNIT)
            }) {
                blob.fire = 1;
            }
        }
        for blob in &mut self.blobs {
            if blob.burning() {
                let burned = BURN_PER_STEP + blob.fuel / 160;
                blob.fuel = blob.fuel.saturating_sub(burned);
                blob.fire = if blob.fuel < SLICK / 4 {
                    0
                } else {
                    blob.fire.saturating_add(1)
                };
            }
            blob.fuel = blob.fuel.saturating_sub(blob.fuel / 2_400 + 5);
            blob.acid = blob.acid.saturating_sub(blob.acid / 900 + 12);
        }
        self.blobs.retain(|blob| blob.volume() >= 150);
    }
}

/// `other` poured into `blob`: their liquid together, their momentum shared.
fn merge(blob: &mut Blob, other: &Blob) {
    let (a, b) = (i64::from(blob.volume()), i64::from(other.volume()));
    let total = (a + b).max(1);
    for axis in 0..2 {
        let v = (i64::from(blob.velocity[axis]) * a + i64::from(other.velocity[axis]) * b) / total;
        blob.velocity[axis] = i32::try_from(v).unwrap_or(0);
    }
    blob.fuel = blob.fuel.saturating_add(other.fuel);
    blob.acid = blob.acid.saturating_add(other.acid);
    blob.fire = blob.fire.max(other.fire);
    if other.by != NOBODY {
        blob.by = other.by;
    }
}

/// What `acid` (milli-units) under a robot eats from the lowest part of a robot in it every
/// [`ACID_POOL_TICKS`]: 1 from a thin film, up to [`ACID_POOL_DAMAGE`] from a pool four films
/// deep, so what is left of a pool where it once lay does not strip a robot that comes there
/// later in an instant.
#[must_use]
pub fn pool_damage(acid: u32) -> i32 {
    let deep = u64::from(acid.min(FILM * 4));
    let more = (ACID_POOL_DAMAGE - 1).unsigned_abs();
    1 + i32::try_from(deep * u64::from(more) / u64::from(FILM * 4)).unwrap_or(0)
}

/// How much of its turn (a share) a robot keeping `grip` thousandths of its grip makes.
#[must_use]
pub fn turning(grip: u16) -> f32 {
    0.3 + 0.7 * f32::from(grip.min(1_000)) / 1_000.0
}

/// The legs' velocity (subunits a tick) for a robot keeping `grip` thousandths of its grip:
/// from `current` toward what its legs want by that share a tick, so on a slick it keeps
/// sliding the way it was going; the vertical is the legs' own.
#[must_use]
pub fn skid(current: Vec3i, wanted: Vec3i, grip: u16) -> Vec3i {
    if grip >= 1_000 {
        return wanted;
    }
    let blend = |current: i32, wanted: i32| {
        let step = (i64::from(wanted) - i64::from(current)) * i64::from(grip) / 1_000;
        current + i32::try_from(step).unwrap_or(0)
    };
    Vec3i::new(
        blend(current.x, wanted.x),
        wanted.y,
        blend(current.z, wanted.z),
    )
}

/// The tank drive's velocity (units a second) and turn for a robot keeping `grip` thousandths
/// of its grip, as [`skid`] and [`turning`] have it.
#[must_use]
pub fn slide(current: [f32; 3], wanted: [f32; 3], yaw: f32, grip: u16) -> ([f32; 3], f32) {
    if grip >= 1_000 {
        return (wanted, yaw);
    }
    let share = f32::from(grip) / 1_000.0;
    let blend = |axis: usize| current[axis] + (wanted[axis] - current[axis]) * share;
    ([blend(0), wanted[1], blend(2)], yaw * turning(grip))
}

/// What a burning robot soaked with `soak` takes every [`BURN_DAMAGE_TICKS`]: more the more
/// fuel feeds the fire.
#[must_use]
pub fn burn_damage(soak: u32) -> i32 {
    i32::try_from(3 + soak / 12_000).unwrap_or(8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_launch_comes_down_on_its_target_tick_by_tick() {
        let from = [0.0, 150.0, 0.0];
        for target in [
            [800.0, 0.0, 0.0],
            [0.0, 40.0, -1_200.0],
            [700.0, 300.0, 700.0],
            [-300.0, 150.0, 100.0],
        ] {
            let velocity = launch(from, target, STREAM_SPEED);
            let mut droplet = Droplet {
                liquid: Liquid::Fuel,
                by: 0,
                from: NO_BODY,
                position: subunits(from),
                velocity,
                volume: 1,
                age: 0,
            };
            let run = |at: [f32; 3]| ((at[0] - from[0]).powi(2) + (at[2] - from[2]).powi(2)).sqrt();
            let wanted = run(target);
            let mut closest = f32::MAX;
            while droplet.advance() && run(droplet.position_units()) <= wanted + 30.0 {
                let at = droplet.position_units();
                let miss = [0, 1, 2]
                    .map(|axis| at[axis] - target[axis])
                    .iter()
                    .map(|axis| axis * axis)
                    .sum::<f32>()
                    .sqrt();
                closest = closest.min(miss);
            }
            assert!(closest < 20.0, "{target:?}: {closest}");
        }
    }

    #[test]
    fn out_of_reach_it_pours_as_far_as_it_can() {
        let velocity = launch([0.0; 3], [9_000.0, 0.0, 0.0], STREAM_SPEED);
        assert!(velocity[0] > 0 && velocity[1] > 0);
        let ratio = f64::from(velocity[1]) / f64::from(velocity[0]);
        assert!((0.9..1.1).contains(&ratio), "{velocity:?}");
    }
}
