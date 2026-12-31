//! What the sprayers' liquids ([`crate::liquid`]) do in a match: acid eats the parts it is on, oil
//! makes robots slide and burns once a flame, a laser or a blast reaches it.

use super::{Event, Session, slot_of};
use crate::aim;
use crate::damage::{BATTERY_BLAST_RADIUS_UNITS, Blow, Hitboxes};
use crate::liquid::{
    DEPTH_UNITS, FLAMES_UNITS, Fluid, Pool, REACH_UNITS, Spill, launch, reaches, slick,
};
use crate::physics::{BodyId, PhysicsError, World};
use crate::weapons::{self, Weapon};

/// What a droplet of acid takes from the part it hits (provisional).
const ACID_SPLASH_DAMAGE: i32 = 1;
/// What acid on the ground, and burning oil, take from every part in it, each half second
/// (provisional).
pub const ACID_POOL_DAMAGE: i32 = 8;
pub const OIL_FIRE_DAMAGE: i32 = 6;
/// How near its end a laser lights oil (units).
const LASER_LIGHTS_UNITS: f32 = 10.0;

/// The way a sprayer's jet leaves `from` to land where its own line along the Q16 `direction`
/// first meets something ([`launch`]).
pub(super) fn lob<'a>(
    world: &World,
    from: [f32; 3],
    direction: [i32; 3],
    owner: BodyId,
    fighters: impl IntoIterator<Item = (usize, &'a Hitboxes)>,
) -> [f32; 3] {
    let scenery = |body| slot_of(body).is_none();
    let sight = aim::sight(
        world,
        from,
        direction,
        REACH_UNITS,
        owner,
        scenery,
        fighters,
    );
    launch(from, sight.end).unwrap_or_else(|| aim::unit(direction))
}

/// The jet the sprayer `weapon` at `from` throws along the unit `direction`: its first metre. The
/// rest is the liquid's.
pub(super) fn jet(weapon: Weapon, from: [f32; 3], direction: [f32; 3]) -> Event {
    Event::Beam {
        weapon,
        from,
        end: [0, 1, 2].map(|i| from[i] + 100.0 * direction[i]),
        normal: [0.0; 3],
        struck: false,
    }
}

/// The way along which `event` lights oil, and how near it (units).
#[allow(clippy::cast_precision_loss)]
fn fire(event: &Event) -> Option<([f32; 3], [f32; 3], f32)> {
    match *event {
        Event::Beam {
            weapon: Weapon::Flamethrower,
            from,
            end,
            ..
        } => Some((from, end, weapons::FLAME_RADIUS_UNITS as f32)),
        Event::Beam {
            weapon: Weapon::Laser,
            end,
            struck: true,
            ..
        } => Some((end, end, LASER_LIGHTS_UNITS)),
        // Within a battery's reach, the least of the blasts.
        Event::Exploded { at } | Event::Detonated { at, .. } => {
            Some((at, at, BATTERY_BLAST_RADIUS_UNITS as f32))
        }
        _ => None,
    }
}

impl Session {
    /// The same session without liquids of its own: a prediction, which runs ticks again and
    /// takes the host's pools ([`Self::pools`]).
    #[must_use]
    pub fn without_liquids(mut self) -> Self {
        self.liquids = None;
        self
    }

    /// One tick of `slot`'s sprayer `weapon`: a droplet more. What it meets, it meets when it
    /// gets there ([`Self::flow`]).
    pub(super) fn spray(
        &mut self,
        slot: usize,
        weapon: Weapon,
        fluid: Fluid,
        from: [f32; 3],
        direction: [f32; 3],
    ) -> Result<(), PhysicsError> {
        self.events.push(jet(weapon, from, direction));
        self.liquids.as_mut().map_or(Ok(()), |liquids| {
            liquids[fluid as usize].spray(slot, from, direction)
        })
    }

    /// The liquids flow on for a tick. Each droplet of acid hurts the first part it hits; every
    /// half second what acid and burning oil lie on hurts every part standing in it, where the
    /// part is ([`Hitboxes::in_pool`]); a part in several puddles takes the newest one's. The
    /// tick's fire lights the oil it reaches.
    pub(super) fn flow(&mut self) -> Result<(), PhysicsError> {
        let Some(mut liquids) = self.liquids.take() else {
            return Ok(());
        };
        let mut stepped = Ok(());
        if liquids.iter().any(|spill| !spill.is_empty()) {
            let robots = self.hitboxes_now();
            for (from, to, radius) in self.events.iter().filter_map(fire) {
                liquids[Fluid::Oil as usize].ignite(from, to, radius);
            }
            for spill in liquids.iter_mut().filter(|spill| !spill.is_empty()) {
                stepped = stepped.and(spill.step(&self.world, &robots));
            }
            self.splash(&liquids[Fluid::Acid as usize]);
            if self.tick.is_multiple_of(30) {
                for spill in &liquids {
                    self.bite(spill);
                }
            }
        }
        self.pools = liquids.iter().flat_map(Spill::pools).collect();
        self.liquids = Some(liquids);
        stepped
    }

    /// The droplets of `acid` that met robots this tick hurt them.
    fn splash(&mut self, acid: &Spill) {
        for splash in acid.splashes() {
            if self.spared(splash.victim, Some(splash.owner))
                || !self.fighters[splash.victim].alive()
            {
                continue;
            }
            let parts = self.fighters[splash.victim].hitboxes();
            let blows = parts.pierce(splash.origin, splash.translation, ACID_SPLASH_DAMAGE, 0);
            self.strike(splash.victim, splash.owner, &blows, Weapon::AcidSprayer);
        }
    }

    /// What lies on the arena hurts the parts in it: acid, and oil on fire.
    fn bite(&mut self, spill: &Spill) {
        for victim in 0..self.fighters.len() {
            let fighter = &self.fighters[victim];
            if !fighter.alive() {
                continue;
            }
            let parts = fighter.hitboxes();
            let Some((centre, radius)) = parts.ball() else {
                continue;
            };
            let mut bites: Vec<(usize, Weapon, Blow)> = Vec::new();
            for (pool, owner) in spill.wet() {
                let (weapon, damage, depth) = match pool.fluid {
                    Fluid::Acid => (Weapon::AcidSprayer, ACID_POOL_DAMAGE, DEPTH_UNITS),
                    Fluid::Oil if pool.burning => {
                        (Weapon::OilSprayer, OIL_FIRE_DAMAGE, FLAMES_UNITS)
                    }
                    Fluid::Oil => continue,
                };
                let gap: f32 = (0..3).map(|i| (centre[i] - pool.at[i]).powi(2)).sum();
                if owner == victim
                    || gap > (radius + pool.radius + depth).powi(2)
                    || self.spared(victim, Some(owner))
                {
                    continue;
                }
                for (index, at) in parts.in_pool(pool.at, pool.normal, pool.radius, depth) {
                    if bites.iter().all(|(_, _, blow)| blow.index != index)
                        && reaches(&self.world, pool.at, pool.normal, at)
                    {
                        bites.push((owner, weapon, Blow { index, damage, at }));
                    }
                }
            }
            for (owner, weapon, blow) in bites {
                self.strike(victim, owner, &[blow], weapon);
            }
        }
    }
}

/// `wanted` as a robot at `feet` on the ground among `pools` gets it, moving at `now` (units a
/// second): on oil it slides.
pub(super) fn grip(pools: &[Pool], feet: [f32; 3], now: [f32; 3], wanted: [f32; 3]) -> [f32; 3] {
    if slick(pools, feet) {
        crate::liquid::slide(now, wanted)
    } else {
        wanted
    }
}
