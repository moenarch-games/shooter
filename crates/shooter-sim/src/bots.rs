//! Bots: simple, beatable and deterministic. A bot walks between its arena's spawn points and
//! waypoints ([`Arena::bot_points`]), looks for the nearest fighter it can see, eases its view
//! toward it, waits a reaction delay, then fires with a hand that trails its target and wanders
//! off it, most right after it spotted it, strafing as it does. A bot on wheels or tracks alone (shooter#58) cannot
//! strafe or jump: it steers its chassis toward where it goes and at its target with its own
//! locomotion ([`steer`]) and fires its chassis' guns once they face it; stuck against
//! something, it backs out where a walking bot hops (shooter#151).
//! It burns anyone within a few metres with the flamethrower, picks the rifle (even slots) or the
//! shotgun (odd slots) up close, rockets (even) or the laser (odd) at mid range and the rail gun
//! far off, the next best of the guns it has where it lacks that one, and rushes in to swing the energy blade when someone comes within a few metres. It
//! aims at its target's root chassis (the one part whose loss kills, [`crate::damage`]). It fires every copy
//! of the gun it picks together, through the per-copy triggers a person's weapon group sends
//! (shooter#127). With nobody to fight it provides for itself: it holds a resupply station when a
//! store runs low, however far the station is, walks onto ammunition and modules it can use, and
//! fetches loose weapons of kinds it lacks ([`Loot`]), pulling them in with its grapple module
//! when it has one and mounting them on a free socket. It breaks a fight off to recharge once
//! what it runs on is nearly gone. Every random choice comes from its own seeded stream (SplitMix64,
//! `crate::rng`), so a match replays exactly.

use crate::aim;
use crate::arena::Arena;
use crate::control::Zone;
use crate::physics::{Vec3i, World};
use crate::player::Intent;
use crate::rng::Rng;
use crate::robot::RawMount;
use crate::salvage::Rebuild;
use crate::session::slot_of;
use crate::trig;
use crate::weapons::{Instance, MAX_PITCH, Select, Triggers, Weapon};

/// A bot looks for targets every 6 ticks (0.1 s).
pub const SCAN_TICKS: u32 = 6;
/// It sees 30 m.
pub const SIGHT_UNITS: i64 = 3_000;
/// It waits 0.35 s after spotting someone before it fires.
pub const REACTION_TICKS: u32 = 21;
/// It turns its view as a hand on a mouse does: at most 270° a second round and 135° up or down
/// (binary yaw a tick)...
pub const TURN_PER_TICK: i32 = 819;
const PITCH_PER_TICK: i32 = 410;
/// ...gathering speed over a tenth of a second and easing out over the last of the way, so it
/// trails what crosses its view by this many ticks.
const VIEW_EASE: i32 = 6;
/// Its view's place and speed are kept this much finer than the binary angles it plays.
const VIEW_FINE: i32 = 16;
/// Its hand wanders up to ±5.5° in yaw and ±3.3° in pitch...
pub const AIM_ERROR_YAW: u32 = 1_000;
pub const AIM_ERROR_PITCH: u32 = 600;
/// ...toward another spot every 0.4 s, drifting there...
pub const AIM_ERROR_TICKS: u32 = 24;
const AIM_DRIFT: i32 = 10;
/// ...and twice as far when it has just spotted someone, settling over 1.5 s.
pub const AIM_SETTLE_TICKS: u32 = 90;
/// It picks up how fast its target crosses its view over a fifth of a second, up to 120° a second.
const PURSUIT_TICKS: i32 = 12;
const PURSUIT_PER_TICK: i32 = 364;
/// It fires once its view is within 4° of where its hand means to point it.
pub const FIRE_CONE: i32 = 730;
/// The flamethrower inside 5 m, the rifle or shotgun inside 7 m, rockets or the laser to 18 m,
/// the rail gun beyond.
pub const FLAME_RANGE_UNITS: i64 = 500;
pub const RIFLE_RANGE_UNITS: i64 = 700;
pub const ROCKET_RANGE_UNITS: i64 = 1_800;
/// It closes in beyond 12 m and backs off inside 5 m.
pub const CLOSE_IN_UNITS: i64 = 1_200;
pub const BACK_OFF_UNITS: i64 = 500;
/// Inside 3 m it rushes in and swings the blade once its target is within 2.2 m across the
/// ground (a little inside the blade's reach).
pub const RUSH_UNITS: i64 = 300;
pub const MELEE_UNITS: i32 = crate::melee::BLADE.reach - 30;
/// It counts as at a waypoint within 1.5 m.
pub const WAYPOINT_REACH_UNITS: i64 = 150;
/// After 0.5 s barely moving while it wants to walk, it jumps and picks another waypoint.
pub const STUCK_TICKS: u32 = 30;
/// Barely moving: within 20 cm (on both axes together) of where it was when it last moved on.
pub const STUCK_UNITS: i32 = 20;
/// Stuck, it backs straight off for 0.75 s before it heads elsewhere (shooter#151: a chassis
/// pinned on a corner gets clear of it; since shooter#133 a robot on legs too, after its hop).
pub const BACK_OUT_TICKS: u32 = 45;
/// A chassis on wheels or tracks alone that means to turn (on the spot, or rolling on steering
/// servos, shooter#170) and has turned less than this (binary yaw, about 1°) in [`STUCK_TICKS`] is
/// stuck as well: wedged, it backs out too (shooter#58: under 9.84 m/s² a car pinned on a corner
/// neither turns free nor, as under 18 m/s², tips over).
pub const STUCK_TURN: i32 = 182;

/// Heading for the control point's zone (shooter#59), it walks on until it is this far inside
/// its edge (units)...
pub const ZONE_MARGIN_UNITS: i32 = 100;
/// ...then stands in it, looking round by this much a tick (binary yaw, about 0.7°).
pub const HOLD_LOOK_PER_TICK: u16 = 128;

/// It gives a loose weapon up after chasing it for 8 s, and leaves it alone for 20 s.
pub const LOOT_PATIENCE_TICKS: u32 = 480;
pub const LOOT_SHUN_TICKS: u32 = 1_200;
/// It casts its grapple at a loose weapon twice, then walks.
pub const LOOT_CASTS: u8 = 2;
/// It casts within this much of its aim (binary yaw and pitch, about 0.2°).
const CAST_CONE: i32 = 40;
/// Without a gun it still turns on a foe this near with its blade rather than fetch one.
const CORNERED_UNITS: i64 = 600;
/// It heads for the same far-off point for at most 15 s before it looks again.
const SEEK_TICKS: u32 = 900;

const REROUTE_TICKS: u32 = 60;

/// How a bot gets to a loose weapon.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Way {
    /// In reach of its feet.
    Here,
    /// In sight of its grapple; `ready` once the module can cast.
    Hook { ready: bool },
    /// A clear walk.
    Walk,
    /// Somewhere else on the map: from waypoint to waypoint.
    Far,
}

/// A loose weapon a bot fetches ([`crate::salvage`]): a kind it does not carry that fits a free
/// socket.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Loot {
    pub id: u16,
    pub at: Vec3i,
    /// Where it goes on the robot.
    pub mount: RawMount,
    pub way: Way,
}

/// The ways into `zone` a bot walks for: eight points round its middle, three fifths of the way
/// to its edge, on its floor.
fn entries(zone: Zone) -> [Vec3i; 8] {
    let reach = zone.radius * 3 / 5;
    std::array::from_fn(|index| {
        let yaw = u16::try_from(index).unwrap_or(0) * 8_192;
        let (x, z) = trig::direction(yaw);
        Vec3i::new(
            zone.base.x + trig::checked_scale(reach, x).unwrap_or(0),
            zone.base.y,
            zone.base.z + trig::checked_scale(reach, z).unwrap_or(0),
        )
    })
}

/// The guns for a target at `distance` (units), best first; bots in `odd` slots differ in taste.
const fn guns_for(distance: i64, odd: bool) -> [Weapon; Weapon::ROTATION.len()] {
    use Weapon::{
        AcidSprayer, EnergyRifle, Flamethrower, Laser, OilSprayer, PumpGun, RailGun,
        RocketLauncher, Shotgun,
    };
    if distance < FLAME_RANGE_UNITS {
        [
            Flamethrower,
            AcidSprayer,
            PumpGun,
            Shotgun,
            EnergyRifle,
            Laser,
            RailGun,
            RocketLauncher,
            OilSprayer,
        ]
    } else if distance < RIFLE_RANGE_UNITS {
        if odd {
            [
                Shotgun,
                PumpGun,
                EnergyRifle,
                Laser,
                AcidSprayer,
                RailGun,
                RocketLauncher,
                Flamethrower,
                OilSprayer,
            ]
        } else {
            [
                EnergyRifle,
                PumpGun,
                Shotgun,
                Laser,
                AcidSprayer,
                RailGun,
                RocketLauncher,
                Flamethrower,
                OilSprayer,
            ]
        }
    } else if distance < ROCKET_RANGE_UNITS {
        if odd {
            [
                Laser,
                RocketLauncher,
                EnergyRifle,
                PumpGun,
                RailGun,
                Shotgun,
                AcidSprayer,
                Flamethrower,
                OilSprayer,
            ]
        } else {
            [
                RocketLauncher,
                Laser,
                EnergyRifle,
                PumpGun,
                RailGun,
                Shotgun,
                AcidSprayer,
                Flamethrower,
                OilSprayer,
            ]
        }
    } else {
        [
            RailGun,
            EnergyRifle,
            Laser,
            RocketLauncher,
            PumpGun,
            Shotgun,
            AcidSprayer,
            Flamethrower,
            OilSprayer,
        ]
    }
}

/// What a bot knows of one slot: where its fighter stands (units), if it is alive, where its
/// root chassis is (what a bot aims at: destroying it is the kill, [`crate::damage`]) and which
/// of the weapons it can still fire (by [`Weapon::index`]: not a weapon part it has lost).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Sight {
    pub center: Option<Vec3i>,
    pub movement_radius: i32,
    pub critical: bool,
    pub supplies: Option<(crate::resupply::Station, Vec3i)>,
    /// The nearest station for a store that runs low, wherever it is.
    pub depot: Option<Vec3i>,
    /// What it runs on is nearly gone, and is still low.
    pub drained: bool,
    pub low: bool,
    /// Ammunition or a module it can use, a short clear walk away.
    pub item: Option<Vec3i>,
    /// Its grapple holds a loose weapon.
    pub pulling: bool,
    pub eye: Option<Vec3i>,
    pub chassis: Option<Vec3i>,
    /// Which way its chassis faces (binary yaw) when it steers it itself, on wheels or tracks
    /// alone ([`crate::session::Fighter::heading`], shooter#58); `None` when the interim movement
    /// drive faces it toward its aim (a robot with a connected leg) or it is dead.
    pub heading: Option<u16>,
    pub armed: [bool; Weapon::ALL.len()],
    /// Which weapons it carries on aim arms alone (by [`Weapon::index`]): on wheels or tracks
    /// those turn to the target by themselves, wherever its chassis faces.
    pub turrets: [bool; Weapon::ALL.len()],
    /// Its team in a control-point match (shooter#59): a bot fights only the other team.
    pub team: Option<u8>,
}

/// One bot's mind.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Bot {
    rng: Rng,
    yaw: u16,
    pitch: i16,
    /// How fast its view turns (yaw, pitch), and what of a binary angle it is past `yaw` and
    /// `pitch`, both in [`VIEW_FINE`]ths.
    turning: (i32, i32),
    past: (i32, i32),
    target: Option<usize>,
    spotted_at: u32,
    /// How far off its hand is, and where it drifts to.
    error: (i32, i32),
    error_goal: (i32, i32),
    /// Which way its target was, and how fast it crosses its view, in [`VIEW_FINE`]ths a tick.
    sought: u16,
    pursuit: i32,
    error_until: u32,
    strafe: i8,
    strafe_until: u32,
    waypoint: Option<usize>,
    stuck: u32,
    last: Option<Vec3i>,
    /// Its chassis' heading when it last moved on (wheels or tracks alone).
    last_heading: Option<u16>,
    /// Ticks it still backs out ([`BACK_OUT_TICKS`]).
    backing: u32,
    escape: (i8, i8),
    /// The waypoint it last gave up on, stuck: it picks another (shooter#133).
    avoid: Option<usize>,
    /// Its clear way into the control point's zone, while it heads there (shooter#59).
    entry: Option<Vec3i>,
    /// The way into the zone it last gave up on, stuck: it tries another.
    blocked: Option<Vec3i>,
    /// The loose weapon it fetches, since when, and its casts at it.
    loot: Option<Loot>,
    loot_since: u32,
    casts: u8,
    /// The loose weapon it gave up on, until when.
    shunned: Option<(u16, u32)>,
    /// It breaks off to recharge until its stores are no longer low.
    recharging: bool,
    /// Where it heads from waypoint to waypoint, until when, and the way there, its next step
    /// last ([`route`]), found at `routed`.
    seek: Option<(Vec3i, u32)>,
    route: Vec<Vec3i>,
    routed: Option<u32>,
    /// It got stuck on its way to an item: it looks for none until then.
    no_items_until: u32,
}

const fn mix(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

/// One tick of a view `off` from where it should point: how far it turns, at a `speed` that
/// changes by at most [`VIEW_EASE`] ticks' share of `top` (`past`: what is left over).
fn ease(off: i32, speed: &mut i32, past: &mut i32, top: i32) -> i32 {
    let top = top * VIEW_FINE;
    let wanted = ((off * VIEW_FINE - *past) / VIEW_EASE).clamp(-top, top);
    let step = top / VIEW_EASE;
    *speed += (wanted - *speed).clamp(-step, step);
    let along = *past + *speed;
    *past = along.rem_euclid(VIEW_FINE);
    along.div_euclid(VIEW_FINE)
}

/// The movement keys (forward, strafe) nearest to walking along `toward` while looking along
/// `view` (binary yaws), as a person presses them: one of eight ways.
const fn walk(view: u16, toward: u16) -> (i8, i8) {
    match toward.wrapping_sub(view).wrapping_add(4_096) >> 13 {
        0 => (1, 0),
        1 => (1, -1),
        2 => (0, -1),
        3 => (-1, -1),
        4 => (-1, 0),
        5 => (-1, 1),
        6 => (0, 1),
        _ => (1, 1),
    }
}

/// The signed turn from `from` to `to`, shortest way round.
const fn turn(from: u16, to: u16) -> i32 {
    to.wrapping_sub(from) as i16 as i32
}

const fn turned(from: u16, by: i32) -> u16 {
    from.wrapping_add(by as i16 as u16)
}

impl Bot {
    /// The bot for `slot` in a match seeded `seed`, created at `tick`.
    #[must_use]
    pub const fn new(seed: u64, slot: u8, tick: u32) -> Self {
        Self {
            rng: Rng::from_state(mix(seed ^ mix(slot as u64) ^ mix((tick as u64) << 8))),
            yaw: 0,
            pitch: 0,
            turning: (0, 0),
            past: (0, 0),
            target: None,
            spotted_at: 0,
            error: (0, 0),
            error_goal: (0, 0),
            sought: 0,
            pursuit: 0,
            error_until: 0,
            strafe: 1,
            strafe_until: 0,
            waypoint: None,
            stuck: 0,
            last: None,
            last_heading: None,
            backing: 0,
            escape: (0, 0),
            avoid: None,
            entry: None,
            blocked: None,
            loot: None,
            loot_since: 0,
            casts: 0,
            shunned: None,
            recharging: false,
            seek: None,
            route: Vec::new(),
            routed: None,
            no_items_until: 0,
        }
    }

    /// It appeared at a spawn point facing `yaw`.
    pub fn spawned(&mut self, yaw: u16) {
        self.yaw = yaw;
        self.pitch = 0;
        self.turning = (0, 0);
        self.past = (0, 0);
        self.target = None;
        self.waypoint = None;
        self.stuck = 0;
        self.last = None;
        self.backing = 0;
        self.entry = None;
        self.loot = None;
        self.recharging = false;
        self.seek = None;
        self.route.clear();
        self.routed = None;
    }

    pub(crate) const fn loot(&self) -> Option<Loot> {
        self.loot
    }

    /// Whether it may still cast its grapple at loose weapon `id`.
    pub(crate) fn casting(&self, id: u16) -> bool {
        self.loot.is_none_or(|loot| loot.id != id) || self.casts < LOOT_CASTS
    }

    pub(crate) fn shuns(&self, id: u16, tick: u32) -> bool {
        self.shunned
            .is_some_and(|(item, until)| item == id && tick < until)
    }

    /// It leaves the loose weapon it fetches alone for a while.
    pub(crate) fn shun(&mut self, tick: u32) {
        if let Some(loot) = self.loot.take() {
            self.shunned = Some((loot.id, tick + LOOT_SHUN_TICKS));
        }
    }

    /// The loose weapon it fetches this tick, as the session found it.
    pub(crate) fn fetches(&mut self, loot: Option<Loot>, tick: u32) {
        if loot.map(|loot| loot.id) != self.loot.map(|loot| loot.id) {
            self.loot_since = tick;
            self.casts = 0;
        }
        self.loot = loot;
        if loot.is_some() && tick - self.loot_since >= LOOT_PATIENCE_TICKS {
            self.shun(tick);
        }
    }

    fn signed(&mut self, bound: u32) -> i32 {
        let span = self.rng.below(2 * bound + 1);
        i32::try_from(span).unwrap_or(0) - i32::try_from(bound).unwrap_or(0)
    }

    /// The nearest living fighter in sight of `eye`, if any (not a teammate). It stays with
    /// `current` until another is half again as near.
    fn spot(
        me: usize,
        eye: Vec3i,
        sights: &[Sight],
        world: &World,
        current: Option<usize>,
    ) -> Option<usize> {
        let mut best: Option<(usize, i64)> = None;
        let team = sights[me].team;
        for (other, sight) in sights.iter().enumerate() {
            let enemy = other != me && (team.is_none() || sight.team != team);
            let Some(center) = sight.center.filter(|_| enemy) else {
                continue;
            };
            let d = [center.x - eye.x, center.y - eye.y, center.z - eye.z].map(i64::from);
            let squared = d.iter().map(|axis| axis * axis).sum::<i64>();
            if squared > SIGHT_UNITS * SIGHT_UNITS {
                continue;
            }
            let squared = if current == Some(other) {
                squared * 4 / 9
            } else {
                squared
            };
            if best.is_some_and(|(_, b)| b <= squared) {
                continue;
            }
            #[allow(clippy::cast_precision_loss)]
            let (from, along) = (
                [eye.x, eye.y, eye.z].map(|axis| axis as f32),
                d.map(|axis| axis as f32),
            );
            // Only the arena blocks sight; fighters do not.
            if world
                .cast_ray(from, along, |body| slot_of(body).is_none())
                .is_none()
            {
                best = Some((other, squared));
            }
        }
        best.map(|(other, _)| other)
    }

    /// This tick's intent for the bot in slot `me` (heading for `goal`, the control point's zone,
    /// with nobody to fight).
    #[allow(clippy::too_many_arguments)] // each is one of its inputs
    pub fn think(
        &mut self,
        me: usize,
        sights: &[Sight],
        world: &World,
        arena: &Arena,
        copies: &[Instance],
        goal: Option<Zone>,
        tick: u32,
    ) -> Intent {
        let (Some(center), Some(eye)) = (sights[me].center, sights[me].eye) else {
            return Intent::IDLE;
        };
        if (tick + me as u32).is_multiple_of(SCAN_TICKS) {
            let spotted = Self::spot(me, eye, sights, world, self.target);
            if spotted != self.target {
                self.target = spotted;
                self.spotted_at = tick;
            }
        }
        if self
            .target
            .is_some_and(|target| sights[target].center.is_none())
        {
            self.target = None;
        }
        // A bot with no loaded gun keeps navigating rather than holding
        // firing distance. It can still close on a level foe with its blade.
        let armed = |weapon: Weapon| sights[me].armed[usize::from(weapon.index())];
        let gun = Weapon::ROTATION.into_iter().any(armed);
        let depot = sights[me].depot;
        // Nearly out of what it runs on, it breaks off for a station and stays until it is no
        // longer low.
        self.recharging =
            depot.is_some() && (sights[me].drained || (self.recharging && sights[me].low));
        // The far-off point it heads for: a station, else a weapon when it has none left.
        let far = depot.or(self
            .loot
            .filter(|loot| loot.way == Way::Far)
            .map(|loot| loot.at));
        if far.is_none() || self.seek.is_none_or(|(_, until)| tick >= until) {
            let seek = far.map(|at| (at, tick + SEEK_TICKS));
            if seek.is_some() || self.seek.is_some() {
                self.waypoint = None;
                self.entry = None;
            }
            self.seek = seek;
            self.route.clear();
            self.routed = None;
        }
        let recharging = self.recharging;
        // Short of what it runs on, it makes no detours.
        let short = depot.is_some() && sights[me].low;
        let fetching = self
            .loot
            .is_some_and(|loot| loot.way == Way::Here || (!short && loot.way != Way::Far));
        let mut intent = match self
            .target
            .and_then(|target| sights[target].chassis.or(sights[target].center))
            .filter(|target| {
                !recharging
                    && (gun
                        || (armed(Weapon::EnergyBlade)
                            && (target.y - eye.y).abs() < crate::player::EYE_HEIGHT_UNITS
                            && (!fetching
                                || i64::try_from(trig::xz_length(
                                    target.x - eye.x,
                                    target.z - eye.z,
                                ))
                                .is_ok_and(|run| run < CORNERED_UNITS))))
            }) {
            Some(target) => self.fight(me, (eye, target), (world, arena), copies, sights[me], tick),
            // The weapon on its rope is a second away.
            None if sights[me].pulling => {
                self.rest();
                Intent {
                    yaw: self.yaw,
                    pitch: self.pitch,
                    ..Intent::IDLE
                }
            }
            None if let Some((station, approach)) = sights[me].supplies => {
                let feet = Vec3i::new(
                    center.x,
                    center.y - crate::player::PLAYER_HALF_EXTENTS.y,
                    center.z,
                );
                if station.reach(feet).is_some() {
                    self.face(self.yaw, 0);
                    Intent {
                        yaw: self.yaw,
                        pitch: self.pitch,
                        ..Intent::IDLE
                    }
                } else {
                    self.go(feet, approach, sights[me].heading)
                }
            }
            None if fetching && let Some(loot) = self.loot => {
                self.fetch(loot, (center, eye), sights[me].heading, world)
            }
            None if !short
                && tick >= self.no_items_until
                && let Some(item) = sights[me].item =>
            {
                self.go(feet_of(center), item, sights[me].heading)
            }
            None => self.wander(
                center,
                sights[me].heading,
                sights[me].movement_radius,
                arena,
                goal,
                tick,
            ),
        };
        // The rope holds only while the key stays down, in a fight too.
        intent.grapple |= sights[me].pulling;
        // Backing out, the way it last strafed as it backs: on wheels or tracks turning (shooter#133:
        // straight back, a chassis wedged in a corner drove back into it), on legs back and aside
        // (shooter#58: a robot hopping on one leg wedged in a corner hopped straight back into it).
        if self.backing > 0 {
            self.backing -= 1;
            (intent.forward, intent.strafe) = self.escape;
        }
        // Stuck against something while walking or strafing (within a few centimetres of where it
        // last got stuck: a robot jostles against a wall): hop (on legs), back out and head
        // elsewhere (shooter#133: a robot caught on a lip or wedged walks back off it).
        let heading = sights[me].heading;
        // An empty walker can bounce back and forth on a lip without ever
        // making progress toward its next pickup or waypoint. Measure a longer
        // stride over a longer interval when it cannot stop to shoot.
        let empty = heading.is_none() && !gun;
        let (stride, patience) = if empty {
            (100, 3 * STUCK_TICKS)
        } else {
            (STUCK_UNITS, STUCK_TICKS)
        };
        let rolled = self
            .last
            .is_none_or(|last| (last.x - center.x).abs() + (last.z - center.z).abs() > stride);
        let turned = match (heading, self.last_heading) {
            (Some(now), Some(last)) => turn(last, now).abs() > STUCK_TURN,
            _ => false,
        };
        let moved = rolled || turned;
        // Strafing (or a chassis turning) means to move as much as walking.
        let going = intent.forward != 0 || intent.strafe != 0;
        if moved || !going {
            self.last = Some(center);
            self.last_heading = heading;
        }
        if going && !moved {
            self.stuck += 1;
            if self.stuck >= patience {
                self.stuck = 0;
                // On a way somewhere, the step it could not get to.
                let step = self
                    .route
                    .last()
                    .and_then(|next| arena.bot_points().iter().position(|point| point == next));
                self.avoid = step.or(self.waypoint).or(self.avoid);
                self.blocked = self.entry.take().or(self.blocked);
                self.waypoint = None;
                self.routed = None;
                self.shun(tick);
                if sights[me].item.is_some() {
                    self.no_items_until = tick + LOOT_SHUN_TICKS;
                }
                intent.jump = true;
                // A capsule can slide along either wall of a corner. If reversing
                // also failed, try the next diagonal instead of hopping in place.
                self.escape = if heading.is_none() && self.backing > 0 {
                    (-self.escape.1, self.escape.0)
                } else {
                    (-1, self.strafe)
                };
                self.backing = BACK_OUT_TICKS;
            }
        } else {
            self.stuck = 0;
        }
        intent
    }

    /// Its view eases toward `yaw` and `pitch`.
    fn face(&mut self, yaw: u16, pitch: i16) {
        let around = ease(
            turn(self.yaw, yaw),
            &mut self.turning.0,
            &mut self.past.0,
            TURN_PER_TICK,
        );
        self.yaw = turned(self.yaw, around);
        let up = ease(
            i32::from(pitch) - i32::from(self.pitch),
            &mut self.turning.1,
            &mut self.past.1,
            PITCH_PER_TICK,
        );
        self.pitch = i16::try_from(i32::from(self.pitch) + up)
            .unwrap_or(0)
            .clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// Its view comes to rest where it looks.
    fn rest(&mut self) {
        self.face(self.yaw, self.pitch);
    }

    /// Where its hand is off by this tick, a while after it spotted its target.
    fn wander_aim(&mut self, tick: u32) {
        if tick >= self.error_until {
            let since = (tick - self.spotted_at).min(AIM_SETTLE_TICKS);
            let far = |bound: u32| bound * (2 * AIM_SETTLE_TICKS - since) / AIM_SETTLE_TICKS;
            self.error_goal = (
                self.signed(far(AIM_ERROR_YAW)),
                self.signed(far(AIM_ERROR_PITCH)),
            );
            self.error_until = tick + AIM_ERROR_TICKS;
        }
        self.error.0 += (self.error_goal.0 - self.error.0) / AIM_DRIFT;
        self.error.1 += (self.error_goal.1 - self.error.1) / AIM_DRIFT;
    }

    pub(crate) const fn between_fights(&self) -> bool {
        self.target.is_none()
    }

    /// Check both lateral routes at each change of strafe. Prefer a firing lane
    /// while healthy and a break in line of sight when the chassis is critical.
    #[allow(clippy::cast_precision_loss)]
    fn flank(
        arena: &Arena,
        world: &World,
        own: Sight,
        target: Vec3i,
        yaw: u16,
        preferred: i8,
    ) -> i8 {
        let Some(center) = own.center else { return 0 };
        let feet = Vec3i::new(
            center.x,
            center.y - crate::player::PLAYER_HALF_EXTENTS.y,
            center.z,
        );
        let mut fallback = 0;
        for side in [preferred, -preferred] {
            let (x, z) = trig::direction(turned(yaw, -i32::from(side) * 16384));
            let to = Vec3i::new(
                feet.x + trig::checked_scale(180, x).unwrap_or(0),
                feet.y,
                feet.z + trig::checked_scale(180, z).unwrap_or(0),
            );
            if !arena.clear_walk_for(feet, to, own.movement_radius) {
                continue;
            }
            if fallback == 0 {
                fallback = side;
            }
            let from = [to.x, center.y, to.z].map(|v| v as f32);
            let along = [target.x - to.x, target.y - center.y, target.z - to.z].map(|v| v as f32);
            let covered = world
                .cast_ray(from, along, |body| slot_of(body).is_none())
                .is_some();
            if covered == own.critical {
                return side;
            }
        }
        fallback
    }

    fn fight(
        &mut self,
        me: usize,
        (eye, target): (Vec3i, Vec3i),
        (world, arena): (&World, &Arena),
        copies: &[Instance],
        own: Sight,
        tick: u32,
    ) -> Intent {
        let armed = |weapon: Weapon| own.armed[usize::from(weapon.index())];
        let (dx, dy, dz) = (target.x - eye.x, target.y - eye.y, target.z - eye.z);
        let run = i32::try_from(trig::xz_length(dx, dz)).unwrap_or(i32::MAX);
        let distance = i64::from(run).max(i64::from(dy.abs()));
        self.wander_aim(tick);
        // It puts its reticle (the camera's centre ray, [`aim::at`]) on the target.
        #[allow(clippy::cast_precision_loss)]
        let units = |at: Vec3i| [at.x as f32, at.y as f32, at.z as f32];
        let (aim_yaw, aim_pitch) = aim::at(Some(world), units(eye), units(target));
        let yaw = turned(aim_yaw, self.error.0);
        let pitch = i16::try_from(i32::from(aim_pitch) + self.error.1)
            .unwrap_or(0)
            .clamp(-MAX_PITCH, MAX_PITCH);
        // Its view keeps up with a target that crosses it, once it has seen it move a while.
        let crossed = turn(self.sought, aim_yaw).clamp(-PURSUIT_PER_TICK, PURSUIT_PER_TICK);
        self.sought = aim_yaw;
        self.pursuit += (crossed * VIEW_FINE - self.pursuit) / PURSUIT_TICKS;
        self.face(turned(yaw, self.pursuit * VIEW_EASE / VIEW_FINE), pitch);
        // The gun for the range, or the next best it can still fire (a part lost, a magazine
        // empty). It asks for the weapon, and the host picks the copy (shooter#125,
        // [`crate::weapons::resolve`]): the one it holds while that one is still on, else the
        // first copy it still has.
        let weapon = guns_for(distance, me % 2 == 1)
            .into_iter()
            .find(|gun| armed(*gun))
            .unwrap_or(Weapon::EnergyBlade);
        if tick >= self.strafe_until {
            self.strafe = if self.rng.below(2) == 0 { -1 } else { 1 };
            if own.heading.is_none() {
                self.strafe = Self::flank(arena, world, own, target, aim_yaw, self.strafe);
            }
            self.strafe_until = tick + 40 + self.rng.below(60);
        }
        // It rushes in only on a target about level with it (shooter#58: one on a 2 m stage above
        // it walked it into the stage's face); close to one above or below it backs off.
        let level = dy.abs() < crate::player::EYE_HEIGHT_UNITS;
        let withdraw = own.critical && weapon.gun() && distance < BACK_OFF_UNITS;
        let range = if withdraw {
            -1
        } else if weapon == Weapon::EnergyBlade
            || distance > CLOSE_IN_UNITS
            || (distance < RUSH_UNITS && level)
        {
            1
        } else if distance < BACK_OFF_UNITS {
            -1
        } else {
            0
        };
        // On wheels or tracks alone it turns its chassis to the target with its own locomotion
        // (its chassis' guns fire along it) and cannot strafe or jump (shooter#58); the interim
        // movement drive faces a legged robot toward its aim, and it strafes and hops.
        let turret = own.turrets[usize::from(weapon.index())];
        let (forward, strafe, jump, facing) = match own.heading {
            // Its turret stays on the target whichever way the chassis goes, so in range it
            // drives across the target's front, closing in at an angle, and never parks.
            Some(heading) if turret && range >= 0 && distance < ROCKET_RANGE_UNITS => {
                let across = if range > 0 { 8_192 } else { 16_384 };
                let course = turned(yaw, -i32::from(self.strafe) * across);
                let (forward, side) = steer(heading, course, 1);
                (forward, side, false, true)
            }
            Some(heading) => {
                let (forward, side) = steer(heading, yaw, range);
                let facing = turn(heading, yaw).abs() < GUN_CONE;
                // Facing its target within rocket range it stops to fire: a moving robot's shots
                // stray (shooter#133, [`crate::accuracy`]).
                let forward =
                    if !withdraw && weapon.gun() && facing && distance < ROCKET_RANGE_UNITS {
                        0
                    } else {
                        forward
                    };
                (forward, side, false, facing || turret)
            }
            None => (range, self.strafe, self.rng.below(90) == 0, true),
        };
        let on_target = turn(self.yaw, yaw).abs() < FIRE_CONE
            && (i32::from(self.pitch) - i32::from(pitch)).abs() < FIRE_CONE
            && facing;
        let ready = on_target && tick >= self.spotted_at + REACTION_TICKS;
        Intent {
            forward,
            strafe,
            yaw: self.yaw,
            pitch: self.pitch,
            jump,
            sprint: false,
            crouch: false,
            // Every copy of the gun it picks, as one request through the same per-copy triggers a
            // person's weapon group sends (shooter#127): the host grants each copy its own refire
            // and energy and staggers the rocket launchers ([`Weapon::salvo`]).
            fire: false,
            triggers: if ready && weapon.gun() {
                copies
                    .iter()
                    .filter(|copy| copy.weapon == weapon)
                    .map(|copy| copy.part)
                    .collect()
            } else {
                Triggers::NONE
            },
            melee: ready
                && armed(Weapon::EnergyBlade)
                && run < MELEE_UNITS
                && dy.abs() < crate::player::EYE_HEIGHT_UNITS,
            // Only for a loose weapon already on its rope ([`Bot::think`]).
            grapple: false,
            select: weapon.gun().then_some(Select::Weapon(weapon)),
            edit: false,
            repair: None,
            // Bots never self-destruct (shooter#131, [`crate::destruct`]).
            destruct: false,
            salvage: false,
            rebuild: None,
            first_person: false,
            // The session resolves its build's preset from its movement ([`crate::bindings`]).
            motors: crate::bindings::Motors::REST,
        }
    }

    /// It gets the loose weapon `loot`: mounts it where it stands, casts its grapple at it once
    /// its aim has settled there, or walks to it.
    fn fetch(
        &mut self,
        loot: Loot,
        (center, eye): (Vec3i, Vec3i),
        heading: Option<u16>,
        world: &World,
    ) -> Intent {
        let still = |bot: &Self| Intent {
            yaw: bot.yaw,
            pitch: bot.pitch,
            ..Intent::IDLE
        };
        match loot.way {
            Way::Here => {
                self.rest();
                Intent {
                    rebuild: Some(Rebuild::Mount {
                        item: loot.id,
                        at: loot.mount,
                    }),
                    ..still(self)
                }
            }
            Way::Hook { ready } => {
                #[allow(clippy::cast_precision_loss)]
                let units = |at: Vec3i| [at.x as f32, at.y as f32, at.z as f32];
                let point = Vec3i::new(loot.at.x, loot.at.y + LOOT_HEIGHT_UNITS, loot.at.z);
                let (yaw, pitch) = aim::at(Some(world), units(eye), units(point));
                self.face(yaw, pitch);
                let settled = turn(self.yaw, yaw).abs() <= CAST_CONE
                    && (i32::from(self.pitch) - i32::from(pitch)).abs() <= CAST_CONE;
                if ready && settled {
                    self.casts += 1;
                }
                Intent {
                    grapple: ready && settled,
                    ..still(self)
                }
            }
            Way::Walk | Way::Far => self.go(feet_of(center), loot.at, heading),
        }
    }

    /// With nobody to fight: in a control-point match (`goal`, shooter#59) it holds the zone,
    /// standing in it, or heads there (straight to a clear way in, else from waypoint to
    /// waypoint toward it); otherwise it roams from waypoint to waypoint. A far-off point it
    /// needs ([`Bot::seek`]) comes before the zone, reached the same way.
    fn wander(
        &mut self,
        center: Vec3i,
        heading: Option<u16>,
        radius: i32,
        arena: &Arena,
        goal: Option<Zone>,
        tick: u32,
    ) -> Intent {
        let points = arena.bot_points();
        let feet = feet_of(center);
        let seek = self.seek.map(|(at, _)| at);
        let goal = goal.filter(|_| seek.is_none());
        if let Some(zone) = goal {
            let inner = Zone {
                radius: zone.radius - ZONE_MARGIN_UNITS,
                ..zone
            };
            if inner.holds(feet) {
                // In the zone: it stands its ground, looking round for whoever comes.
                self.entry = None;
                self.waypoint = None;
                self.face(self.yaw.wrapping_add(HOLD_LOOK_PER_TICK), 0);
                return Intent {
                    yaw: self.yaw,
                    pitch: self.pitch,
                    ..Intent::IDLE
                };
            }
            if let Some(entry) = self.entry {
                return self.go(feet, entry, heading);
            }
        }
        let reached = |point: &Vec3i| {
            i64::try_from(trig::xz_length(point.x - feet.x, point.z - feet.z)).unwrap_or(0)
                < WAYPOINT_REACH_UNITS
        };
        if let Some(lift) = arena.machinery.under(feet) {
            use crate::machinery::Stop;
            // It stands still on a moving lift, and waits for one it came to ride up.
            let boarded = self
                .waypoint
                .and_then(|index| points.get(index))
                .is_some_and(reached);
            let stop = lift.stop(arena.machinery.clock);
            if stop == Stop::Moving || (stop == Stop::Lower && boarded) {
                self.face(self.yaw.wrapping_add(HOLD_LOOK_PER_TICK), 0);
                return Intent {
                    yaw: self.yaw,
                    pitch: self.pitch,
                    ..Intent::IDLE
                };
            }
        }
        if let Some(at) = seek {
            while self.route.last().is_some_and(reached) {
                self.route.pop();
            }
            // Pushed off its way, it looks for another at most once a second.
            let lost = self.routed.is_none_or(|routed| {
                tick - routed >= REROUTE_TICKS
                    && self
                        .route
                        .last()
                        .is_none_or(|next| !arena.clear_walk_for(feet, *next, radius))
            });
            if lost {
                self.route = route(arena, &points, feet, at, radius, self.avoid);
                self.routed = Some(tick);
            }
            if let Some(next) = self.route.last() {
                return self.go(feet, *next, heading);
            }
        }
        if self
            .waypoint
            .and_then(|index| points.get(index))
            .is_none_or(reached)
        {
            if let Some(zone) = goal {
                // A clear walk into the zone, the nearest way in first.
                self.entry = entries(zone)
                    .into_iter()
                    .filter(|entry| Some(*entry) != self.blocked)
                    .filter(|entry| arena.clear_walk_for(feet, *entry, radius))
                    .min_by_key(|entry| trig::xz_length(entry.x - feet.x, entry.z - feet.z));
                if let Some(entry) = self.entry {
                    return self.go(feet, entry, heading);
                }
            }
            let open: Vec<usize> = (0..points.len())
                .filter(|index| Some(*index) != self.waypoint && Some(*index) != self.avoid)
                // Don't alternate between two nearby waypoints already reached.
                .filter(|index| !reached(&points[*index]))
                .filter(|index| arena.clear_walk_for(feet, points[*index], radius))
                .collect();
            // Heading somewhere, it picks among the waypoints nearer it than it is.
            let open = match seek.or(goal.map(|zone| zone.base)) {
                Some(end) => {
                    let off = |at: Vec3i| {
                        trig::xz_length(at.x - end.x, at.z - end.z)
                            + u64::from((at.y - end.y).unsigned_abs())
                    };
                    let nearer: Vec<usize> = open
                        .iter()
                        .copied()
                        .filter(|index| off(points[*index]) < off(feet))
                        .collect();
                    if nearer.is_empty() { open } else { nearer }
                }
                None => open,
            };
            // Pressed against a wall, no walk is clear: it heads for the nearest point.
            let choices = if open.is_empty() {
                (0..points.len())
                    .filter(|index| Some(*index) != self.waypoint && Some(*index) != self.avoid)
                    .min_by_key(|index| {
                        let point = points[*index];
                        trig::xz_length(point.x - feet.x, point.z - feet.z)
                    })
                    .into_iter()
                    .collect()
            } else {
                open
            };
            // A lift waiting at its level is worth a ride: as likely as everywhere else together.
            let decks: Vec<usize> = (choices.iter().copied())
                .filter(|&index| arena.machinery.under(points[index]).is_some())
                .collect();
            let choices = if !decks.is_empty() && self.rng.below(2) == 0 {
                decks
            } else {
                choices
            };
            let pick = self.rng.below(u32::try_from(choices.len()).unwrap_or(1)) as usize;
            self.waypoint = choices.get(pick).copied();
        }
        let point = points[self.waypoint.unwrap_or(0)];
        self.go(feet, point, heading)
    }

    /// It walks (or rolls) from `feet` toward `point`.
    fn go(&mut self, feet: Vec3i, point: Vec3i, heading: Option<u16>) -> Intent {
        let yaw = trig::yaw_from_vector(point.x - feet.x, point.z - feet.z).unwrap_or(self.yaw);
        self.face(yaw, 0);
        // On wheels or tracks alone it steers its chassis there itself (shooter#58).
        // On legs it walks straight there while its view still comes round.
        let (forward, strafe) =
            heading.map_or_else(|| walk(self.yaw, yaw), |heading| steer(heading, yaw, 1));
        Intent {
            forward,
            strafe,
            yaw: self.yaw,
            pitch: self.pitch,
            sprint: heading.is_none() && forward > 0,
            ..Intent::IDLE
        }
    }
}

/// The shortest way from `from` to `to` in clear walks over `points`: its last step first, its
/// next one last; empty when there is none. A* that checks a walk only from the points it
/// reaches: on the largest map's 118 points at most a few milliseconds, once a trip.
fn route(
    arena: &Arena,
    points: &[Vec3i],
    from: Vec3i,
    to: Vec3i,
    radius: i32,
    avoid: Option<usize>,
) -> Vec<Vec3i> {
    let length = |a: Vec3i, b: Vec3i| {
        trig::xz_length(a.x - b.x, a.z - b.z) + u64::from((a.y - b.y).unsigned_abs())
    };
    // `to` is the point after the last.
    let end = points.len();
    let at = |index: usize| points.get(index).copied().unwrap_or(to);
    let mut run = vec![u64::MAX; end + 1];
    let mut via = vec![None; end + 1];
    let mut done = vec![false; end + 1];
    if let Some(avoid) = avoid.filter(|index| *index < end) {
        done[avoid] = true;
    }
    let (mut here, mut feet, mut walked) = (None, from, 0);
    loop {
        for next in 0..=end {
            let through = walked + length(feet, at(next));
            if !done[next] && through < run[next] && arena.clear_walk_for(feet, at(next), radius) {
                run[next] = through;
                via[next] = here;
            }
        }
        let Some(nearest) = (0..=end)
            .filter(|index| !done[*index] && run[*index] < u64::MAX)
            .min_by_key(|index| (run[*index] + length(at(*index), to), *index))
        else {
            return Vec::new();
        };
        if nearest == end {
            let mut steps = vec![to];
            let mut step = via[end];
            while let Some(index) = step {
                steps.push(at(index));
                step = via[index];
            }
            return steps;
        }
        done[nearest] = true;
        (here, feet, walked) = (Some(nearest), at(nearest), run[nearest]);
    }
}

/// How far above the floor a loose weapon is aimed at (units).
pub(crate) const LOOT_HEIGHT_UNITS: i32 = 8;

const fn feet_of(center: Vec3i) -> Vec3i {
    Vec3i::new(
        center.x,
        center.y - crate::player::PLAYER_HALF_EXTENTS.y,
        center.z,
    )
}

/// Stop steering within roughly one tick of turn (5.7°). A wider dead zone
/// than the gun cone can leave a bot neither turning nor firing.
pub const STEER_CONE: i32 = 1_024;
/// ...and rolls only while within this (45°) of it.
pub const ROLL_CONE: i32 = 8_192;
/// A chassis' guns fire only while it faces within this (10°) of its aim
/// ([`crate::aim::CONVERGENCE_COS`]).
pub const GUN_CONE: i32 = 1_820;

/// The movement keys (forward, then turn: −1 the left key, 1 the right one) that steer a
/// chassis facing `heading` toward `toward` (binary yaws), rolling `forward` (1 ahead, −1 back,
/// 0 turning on the spot) through the build's preset (shooter#58: W and S roll the wheels and
/// tracks, A and D turn it differentially; nothing turns such a chassis toward the camera). Bots
/// and scripts steer with it; a person steers with the keys.
#[must_use]
pub const fn steer(heading: u16, toward: u16, forward: i8) -> (i8, i8) {
    let off = turn(heading, toward);
    let side = if off > STEER_CONE {
        -1
    } else if off < -STEER_CONE {
        1
    } else {
        0
    };
    let roll = if off.abs() < ROLL_CONE { forward } else { 0 };
    (roll, side)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Piece;

    /// Turned right round, its view gathers speed, never outruns its limit, eases onto its mark
    /// without passing it and stays there.
    #[test]
    fn a_view_eases_onto_its_mark() {
        let mut bot = Bot::new(1, 0, 0);
        let (mark, pitch) = (30_000u16, -6_000i16);
        let (mut last, mut speed) = ((0u16, 0i16), (0, 0));
        for tick in 0..120 {
            bot.face(mark, pitch);
            let now = (
                turn(last.0, bot.yaw),
                i32::from(bot.pitch) - i32::from(last.1),
            );
            assert!(
                (now.0 - speed.0).abs() <= TURN_PER_TICK / VIEW_EASE + 1,
                "{tick}: {now:?}"
            );
            assert!(
                (now.1 - speed.1).abs() <= PITCH_PER_TICK / VIEW_EASE + 1,
                "{tick}: {now:?}"
            );
            assert!((0..=TURN_PER_TICK).contains(&now.0), "{tick}: {now:?}");
            assert!((-PITCH_PER_TICK..=0).contains(&now.1), "{tick}: {now:?}");
            (last, speed) = ((bot.yaw, bot.pitch), now);
        }
        assert!(turn(bot.yaw, mark).abs() <= 1 && (bot.pitch - pitch).abs() <= 1);
    }

    #[test]
    fn a_walk_goes_where_it_means_to_whichever_way_the_view_points() {
        for off in 0..=u16::MAX {
            let (forward, strafe) = walk(0, off);
            let keys = Intent {
                forward,
                strafe,
                ..Intent::IDLE
            };
            let (x, z) = crate::player::wish_direction(keys).unwrap();
            let along = trig::yaw_from_vector(x, z).unwrap();
            assert!(turn(along, off).abs() <= 4_100, "{off}: {forward} {strafe}");
        }
    }

    #[test]
    fn a_flank_needs_a_clear_route_and_can_break_sight_when_hurt() {
        let mut arena = Arena::greybox();
        arena.pieces = vec![Piece::Block {
            center: Vec3i::new(-120, 120, 300),
            half: Vec3i::new(45, 120, 30),
        }];
        arena.posts.clear();
        let mut bot = Sight {
            center: Some(Vec3i::new(0, 90, 0)),
            movement_radius: 30,
            critical: false,
            ..Sight::default()
        };
        let target = Vec3i::new(0, 90, 900);
        let world = arena.build_world(Vec3i::new(0, 0, 0)).unwrap();
        assert_eq!(Bot::flank(&arena, &world, bot, target, 0, 1), -1);
        bot.critical = true;
        assert_eq!(Bot::flank(&arena, &world, bot, target, 0, -1), 1);
        arena.pieces.push(Piece::Block {
            center: Vec3i::new(-90, 120, 0),
            half: Vec3i::new(20, 120, 80),
        });
        let world = arena.build_world(Vec3i::new(0, 0, 0)).unwrap();
        assert_eq!(Bot::flank(&arena, &world, bot, target, 0, 1), -1);
    }
}
