//! The session's liquids ([`crate::liquids`]): the streams the liquid guns pour, what their
//! droplets do to what they meet, and what the pools and the fuel on a robot do to it. How a
//! slick slides a robot is the movement's ([`crate::liquids::Pools::grip`]).

use super::{
    ArenaModule, Blow, Event, FIRST_PLAYER_BODY, Instance, Liquid, PhysicsError, RayHit, Session,
    Weapon, aim, body_of, liquids, projectile_hit, salvage, slot_of,
};
use crate::liquids::{Droplet, NO_BODY, NOBODY};
use crate::physics::BodyId;

/// What the pools lie on: the arena, not the robots or the dummies.
fn ground(body: BodyId) -> bool {
    body.0 < FIRST_PLAYER_BODY
}

fn along(origin: [f32; 3], translation: [f32; 3], fraction: f32) -> [f32; 3] {
    [0, 1, 2].map(|axis| origin[axis] + translation[axis] * fraction)
}

impl Session {
    /// One tick of `slot`'s liquid gun `instance` (its shot `shot`, [`aim::aimed`]): its droplets
    /// leave the muzzle on the arc that comes down on the camera's target
    /// ([`liquids::launch`]), or along the gun's mount when the gun cannot point at it, a little
    /// apart from tick to tick so the stream breaks up as a stream does.
    pub(super) fn pour(
        &mut self,
        slot: usize,
        instance: Instance,
        liquid: Liquid,
        shot: &aim::Shot,
    ) {
        let velocity = liquids::stream(shot);
        let by = self.fighters[slot].slot;
        let per = liquid.per_tick() / u32::try_from(liquids::STREAM_DROPLETS).unwrap_or(1);
        for droplet in 0..liquids::STREAM_DROPLETS {
            let seed = self.tick.wrapping_mul(2_654_435_761).wrapping_add(
                u32::from(instance.part.0) * 97 + u32::try_from(droplet).unwrap_or(0) * 13,
            );
            let wobble = |shift: u32| i32::try_from((seed >> shift) % 9).unwrap_or(4) - 4;
            self.liquids.pour(Droplet {
                liquid,
                by,
                from: body_of(by),
                position: crate::weapons::subunits(shot.from),
                velocity: [
                    velocity[0] + wobble(3) * 12,
                    velocity[1] + wobble(9) * 10,
                    velocity[2] + wobble(15) * 12,
                ],
                volume: per,
                age: 0,
            });
        }
    }

    /// One tick of the droplets in flight, oldest first: each flies its tick's stretch of its
    /// arc, swept against the arena, the dummies and the robots' parts as they are now (the body
    /// it left excepted), and the ones that met something wet it ([`Session::wet`]).
    pub(super) fn fly_droplets(&mut self) {
        if self.liquids.droplets.is_empty() {
            return;
        }
        let boxes = self.hitboxes_now();
        let droplets = std::mem::take(&mut self.liquids.droplets);
        let mut met = Vec::new();
        for mut droplet in droplets {
            let origin = droplet.position_units();
            let translation = droplet.translation_units();
            match projectile_hit(&self.world, &boxes, droplet.from, origin, translation) {
                Some(hit) => met.push((droplet, origin, translation, hit)),
                None => {
                    if droplet.advance() {
                        self.liquids.droplets.push(droplet);
                    }
                }
            }
        }
        for (droplet, origin, translation, hit) in met {
            self.wet(droplet, origin, translation, hit);
        }
    }

    /// A droplet met `hit` on its stretch from `origin` along `translation`: a robot it wets
    /// ([`Session::splash`]); the floor it joins the pool on; a wall, a ceiling or a dummy it
    /// runs down. Acid eats into the dummy or the arena's placeable it meets on the way.
    fn wet(&mut self, droplet: Droplet, origin: [f32; 3], translation: [f32; 3], hit: RayHit) {
        let at = along(origin, translation, hit.fraction);
        if let Some(victim) = slot_of(hit.body).map(usize::from) {
            self.splash(victim, droplet, origin, translation);
            return;
        }
        let acid = droplet.liquid == Liquid::Acid && droplet.by != NOBODY;
        if let Some(dummy) = self.dummy_of(hit.body) {
            if acid {
                self.hurt_dummy(dummy, usize::from(droplet.by), liquids::ACID_HIT_DAMAGE, at);
            }
        } else if acid && let Some(index) = self.scenery.of_body(hit.body) {
            self.scenery.hurt(index, 1);
        }
        if hit.normal[1] > 0.55 && ground(hit.body) {
            self.liquids.deposit(
                &self.world,
                ground,
                at,
                droplet.liquid,
                droplet.volume,
                droplet.velocity,
                droplet.by,
            );
        } else {
            // It runs down from where it struck.
            let off = along(at, hit.normal, 1.5);
            self.drip(droplet, off, droplet.volume, NO_BODY);
        }
    }

    /// `volume` of `droplet`'s liquid falls from `at` (units), passing through `from`.
    fn drip(&mut self, droplet: Droplet, at: [f32; 3], volume: u32, from: BodyId) {
        self.liquids.pour(Droplet {
            from,
            position: crate::weapons::subunits(at),
            velocity: [0, 0, 0],
            volume,
            age: 0,
            ..droplet
        });
    }

    /// A droplet wets robot `victim` on its stretch from `origin` along `translation`. Fuel
    /// fills a teammate's tanks and soaks anyone else (what does not fit runs off it); acid eats
    /// into the parts it strikes (through half of a plate) and half of it runs off.
    fn splash(&mut self, victim: usize, droplet: Droplet, origin: [f32; 3], translation: [f32; 3]) {
        let body = body_of(self.fighters[victim].slot);
        let parts = self.fighters[victim].hitboxes();
        let at = parts.first(origin, translation).map_or_else(
            || self.fighters[victim].center(),
            |fraction| along(origin, translation, fraction),
        );
        let runs_off = match droplet.liquid {
            Liquid::Fuel => {
                let teammate = droplet.by != NOBODY
                    && usize::from(droplet.by) != victim
                    && self.spared(victim, Some(usize::from(droplet.by)));
                let fighter = &mut self.fighters[victim];
                let mut rest = droplet.volume;
                if teammate {
                    let room = fighter.pool().fuel.saturating_sub(fighter.fuel);
                    let taken = rest.min(room);
                    fighter.fuel += taken;
                    rest -= taken;
                    if taken > 0 {
                        self.events.push(Event::Refueled {
                            slot: fighter.slot,
                            by: droplet.by,
                            fuel: taken,
                        });
                    }
                }
                let fighter = &mut self.fighters[victim];
                let soaked = rest.min(liquids::SOAK_MAX.saturating_sub(fighter.soak));
                fighter.soak += soaked;
                rest - soaked
            }
            Liquid::Acid => {
                if droplet.by != NOBODY {
                    let blows = parts.pierce(
                        origin,
                        translation,
                        liquids::ACID_HIT_DAMAGE,
                        liquids::ACID_PENETRATION,
                    );
                    self.strike(victim, usize::from(droplet.by), &blows, Weapon::AcidSprayer);
                }
                droplet.volume / 2
            }
        };
        if runs_off > 0 {
            self.drip(droplet, at, runs_off, body);
        }
    }

    /// One tick of the liquids on the arena and on the robots, after the tick's shots and
    /// droplets: the pools flow; a drained acid sprayer falls off; and for every living robot,
    /// acid under it eats its lowest part, fire under it lights it, a burning one lights the fuel
    /// under it and burns, a soaked one drips, and it stirs the pool it moves through.
    pub(super) fn run_liquids(&mut self, playing: bool) -> Result<(), PhysicsError> {
        self.liquids.flow(&self.world, ground, self.tick);
        self.drop_drained()?;
        if !playing {
            return Ok(());
        }
        for victim in 0..self.fighters.len() {
            if !self.fighters[victim].alive() {
                continue;
            }
            let feet = self.fighters[victim].feet();
            let velocity = self.fighters[victim].velocity();
            let cell = self.liquids.under(feet);
            if let Some(cell) = cell {
                if cell.corrosive() && self.tick.is_multiple_of(liquids::ACID_POOL_TICKS) {
                    let by = if cell.by == NOBODY {
                        victim
                    } else {
                        usize::from(cell.by)
                    };
                    if let Some((index, at)) = self.fighters[victim].hitboxes().nearest(feet) {
                        let blow = Blow {
                            index,
                            damage: liquids::pool_damage(cell.acid),
                            at,
                        };
                        self.strike(victim, by, &[blow], Weapon::AcidSprayer);
                    }
                }
                if cell.burning() {
                    let fighter = &mut self.fighters[victim];
                    if fighter.burning == 0 {
                        fighter.burner = cell.by;
                    }
                    fighter.burning = fighter.burning.max(liquids::BURN_TICKS / 3);
                }
                self.liquids.stir(feet, [velocity[0], velocity[2]]);
            }
            if !self.fighters[victim].alive() {
                continue;
            }
            self.burn_robot(victim, feet);
            let fighter = &mut self.fighters[victim];
            if fighter.soak > 0 && self.tick.is_multiple_of(liquids::DRIP_TICKS) {
                let volume = fighter.soak.min(fighter.soak / 10 + 300);
                fighter.soak -= volume;
                let drop = Droplet {
                    liquid: Liquid::Fuel,
                    by: NOBODY,
                    from: body_of(fighter.slot),
                    position: [0; 3],
                    velocity: [0; 3],
                    volume,
                    age: 0,
                };
                self.drip(drop, [feet[0], feet[1] + 6.0, feet[2]], volume, drop.from);
            }
        }
        Ok(())
    }

    /// A tick of `victim`'s fire, if it burns: it lights the fuel under its `feet`, its soak
    /// feeds it, and every [`liquids::BURN_DAMAGE_TICKS`] it burns its chassis.
    fn burn_robot(&mut self, victim: usize, feet: [f32; 3]) {
        let fighter = &mut self.fighters[victim];
        if fighter.burning == 0 {
            return;
        }
        let fed = fighter.soak.min(400);
        fighter.soak -= fed;
        fighter.burning = if fed > 0 {
            fighter.burning.max(liquids::BURN_TICKS / 3)
        } else {
            fighter.burning - 1
        };
        let soak = fighter.soak;
        let burner = if fighter.burner == NOBODY {
            victim
        } else {
            usize::from(fighter.burner)
        };
        self.liquids.ignite(feet, 30.0);
        if self.tick.is_multiple_of(liquids::BURN_DAMAGE_TICKS) {
            let fighter = &self.fighters[victim];
            if let Some((index, at)) = fighter.hitboxes().nearest(fighter.center()) {
                let blow = Blow {
                    index,
                    damage: liquids::burn_damage(soak),
                    at,
                };
                self.strike(victim, burner, &[blow], Weapon::Flamethrower);
            }
        }
    }

    /// Fire reaches `at` (units) within `radius`, lit by `by`: the fuel there catches, and so
    /// does every soaked robot whose centre is in reach.
    pub(super) fn kindle(&mut self, at: [f32; 3], radius: f32, by: u8) {
        self.liquids.ignite(at, radius);
        for fighter in &mut self.fighters {
            if !fighter.alive() || fighter.soak == 0 {
                continue;
            }
            let center = fighter.center();
            let distance = [0, 1, 2]
                .map(|axis| center[axis] - at[axis])
                .iter()
                .map(|axis| axis * axis)
                .sum::<f32>();
            if distance <= radius * radius {
                if fighter.burning == 0 {
                    fighter.burner = by;
                }
                fighter.burning = fighter.burning.max(liquids::BURN_TICKS);
            }
        }
    }

    /// Every acid sprayer that has poured its sealed tank falls off its robot, spent: nothing is
    /// left of it to salvage ([`ArenaModule::AcidSprayer`]).
    fn drop_drained(&mut self) -> Result<(), PhysicsError> {
        for slot in 0..self.fighters.len() {
            let fighter = &self.fighters[slot];
            if !fighter.alive() {
                continue;
            }
            let loads = fighter.arsenal.loads_at(self.tick);
            let Some(part) = fighter
                .build
                .parts()
                .iter()
                .find(|part| {
                    part.kind == crate::robot::parts::ACID_SPRAYER.id
                        && loads.get(part.id).drained()
                })
                .map(|part| part.id)
            else {
                continue;
            };
            let (live, damage) = salvage::connected(&fighter.build, &fighter.parts);
            if let Some((build, parts, _)) = salvage::detach(&live, &damage, part) {
                let id = fighter.slot;
                self.refit(id, build, parts)?;
                self.events.push(Event::ModuleSpent {
                    slot: id,
                    module: ArenaModule::AcidSprayer,
                });
            }
        }
        Ok(())
    }
}
