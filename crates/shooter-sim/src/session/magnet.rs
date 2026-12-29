//! Resolve magnetic contacts against the same sight line as the camera.
//! Loose weapons are floor items, so give each a small pickup radius.
use super::{
    Event, Fighter, Hitboxes, Hook, MagneticTarget, PhysicsError, Session, Weapon, aim, body_of,
    mechanics, per_tick, salvage, slot_of, weapons, whole,
};
use crate::grapple::{RANGE_UNITS, holds_on};
use crate::physics::Vec3i;

fn mass(f: &Fighter) -> u32 {
    mechanics::load(&f.build, |i| f.parts.attached(i))
}

impl Session {
    /// A weapon on a live cable cannot be grabbed from the floor too.
    #[must_use]
    pub fn retrieving(&self, id: u16) -> bool {
        self.fighters.iter().any(|f| {
            f.hook.is_some_and(
                |h| matches!(h.target, MagneticTarget::Weapon {id: item,..} if item==id),
            )
        })
    }

    fn loose(&self, id: u16) -> bool {
        self.salvage
            .iter()
            .any(|item| item.id == id && item.loose() && item.weapon().is_some())
    }

    pub(super) fn cast_magnet(
        &mut self,
        slot: usize,
        from: [f32; 3],
        direction: [i32; 3],
        seen: &[(usize, [f32; 3], Hitboxes)],
    ) {
        let owner = body_of(self.fighters[slot].slot);
        let sight = aim::sight(
            &self.world,
            from,
            direction,
            RANGE_UNITS,
            owner,
            |id| slot_of(id).is_none(),
            seen.iter().map(|(slot, _, parts)| (*slot, parts)),
        );
        let unit = aim::unit(direction);
        let distance = |p: [f32; 3]| (0..3).map(|i| (p[i] - from[i]) * unit[i]).sum::<f32>();
        let stop = distance(sight.end);
        let item = self
            .salvage
            .iter()
            .filter_map(|s| {
                if !s.loose() || s.weapon().is_none() || self.retrieving(s.id) {
                    return None;
                }
                #[allow(clippy::cast_precision_loss)]
                let at = [
                    s.at.x as f32,
                    (s.at.y + crate::bots::LOOT_HEIGHT_UNITS) as f32,
                    s.at.z as f32,
                ];
                let t = distance(at);
                let line = [0, 1, 2].map(|i| at[i] - from[i]);
                let miss = (0..3)
                    .map(|i| {
                        let d = line[i] - t * unit[i];
                        d * d
                    })
                    .sum::<f32>();
                if t < 0.
                    || t > stop
                    || miss > 32. * 32.
                    || self
                        .world
                        .cast_ray(from, line, |id| slot_of(id).is_none())
                        .is_some()
                {
                    return None;
                }
                Some((t, s.id, at))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut end = sight.end;
        let target = if let Some((_, id, at)) = item {
            end = at;
            Some(MagneticTarget::Weapon {
                id,
                launch_left: crate::grapple::LAUNCH_TICKS,
            })
        } else if let Some((victim, _)) = sight.fighter {
            let f = &self.fighters[victim];
            let center = seen
                .iter()
                .find(|(other, _, _)| *other == victim)
                .unwrap()
                .1;
            let offset = weapons::subunits(std::array::from_fn(|i| end[i] - center[i]));
            Some(MagneticTarget::Robot {
                slot: f.slot,
                offset,
                mass: mass(f),
            })
        } else {
            sight
                .scenery
                .hit
                .filter(|hit| holds_on(hit.body))
                .map(|_| MagneticTarget::Arena)
        };
        self.fighters[slot].hook = target.map(|t| Hook::new(from, end, t));
        self.events.push(Event::Beam {
            weapon: Weapon::Grapple,
            from,
            end,
            normal: sight.scenery.hit.map_or([0.; 3], |h| h.normal),
            struck: target.is_some(),
        });
    }

    /// A retrieved weapon is picked up: mounted on a free socket it fits, under the normal install
    /// lock, else carried. Never swap out a weapon just because its owner used the magnet. With
    /// the inventory full it stays at the feet.
    fn deliver(&mut self, slot: usize, id: u16) {
        let f = &self.fighters[slot];
        let busy = self
            .salvage
            .iter()
            .any(|s| s.install.is_some_and(|i| i.slot == f.slot));
        let bag_slot = salvage::vacant(&self.salvage, f.slot);
        let at = self.landing(f.center());
        let Some(item) = self.salvage.iter_mut().find(|s| s.id == id && s.loose()) else {
            return;
        };
        item.claim_stock(f.slot);
        item.at = at;
        let (build, parts) = salvage::connected(&f.build, &f.parts);
        if !busy
            && f.intent.rebuild.is_none()
            && let Some(plan) = salvage::plan(&build, &parts, None, item)
            && let Some(at) = plan
                .build
                .candidate()
                .parts
                .into_iter()
                .find(|p| p.id == plan.part.0)
                .and_then(|p| p.mount)
        {
            item.install = Some(salvage::Install {
                slot: f.slot,
                at,
                remaining: salvage::INSTALL_TICKS,
            });
        } else if let Some(bag_slot) = bag_slot {
            item.carrier = Some(f.slot);
            item.bag_slot = bag_slot;
        }
    }

    pub(super) fn reel(&mut self, slot: usize) -> Result<(), PhysicsError> {
        let f = &self.fighters[slot];
        let Some(mut hook) = f.hook else {
            return Ok(());
        };
        let Some(tie) = f.rope_tie() else {
            return Ok(());
        };
        let id = f.slot;
        let Some(moving) = self.mechanics.velocity(id) else {
            return Ok(());
        };
        match hook.target {
            MagneticTarget::Arena => {
                if let Some(root) = self.mechanics.root_motion(slot) {
                    let pulled = hook.pull(per_tick(moving), tie);
                    self.mechanics
                        .drive(id, super::per_second(pulled), root.angular_velocity)?;
                }
            }
            MagneticTarget::Weapon {
                id: item,
                launch_left,
            } => {
                if !self.loose(item) {
                    self.fighters[slot].hook = None;
                    return Ok(());
                }
                if launch_left > 0 {
                    hook.target = MagneticTarget::Weapon {
                        id: item,
                        launch_left: launch_left - 1,
                    };
                } else if hook.retrieve(tie) {
                    self.fighters[slot].hook = None;
                    self.deliver(slot, item);
                    return Ok(());
                }
            }
            MagneticTarget::Robot {
                slot: other,
                mass: remote,
                ..
            } => {
                // Online prediction contains only the local robot. A remote
                // slot number can even equal the predictor's own slot zero.
                let local_only = self.fighters.len() == 1;
                let b = if local_only {
                    Vec3i::new(0, 0, 0)
                } else {
                    let Some(v) = self.mechanics.velocity(other) else {
                        self.fighters[slot].hook = None;
                        return Ok(());
                    };
                    per_tick(v)
                };
                let (a, b) = hook.pair(tie, per_tick(moving), b, mass(f), remote);
                self.push(slot, a)?;
                if !local_only {
                    self.push(usize::from(other), b)?;
                }
            }
        }
        self.fighters[slot].hook = Some(hook);
        Ok(())
    }

    pub(super) fn refresh_magnets(&mut self) {
        for slot in 0..self.fighters.len() {
            let Some(mut hook) = self.fighters[slot].hook else {
                continue;
            };
            match hook.target {
                MagneticTarget::Weapon { id, .. } if !self.loose(id) => {
                    self.fighters[slot].hook = None
                }
                MagneticTarget::Robot {
                    slot: other,
                    offset,
                    ..
                } if self.fighters.len() > 1 => {
                    let Some(f) = self.fighters.get(usize::from(other)).filter(|f| f.alive())
                    else {
                        self.fighters[slot].hook = None;
                        continue;
                    };
                    let center = weapons::subunits(f.center());
                    hook.anchor = std::array::from_fn(|i| center[i] + offset[i]);
                    hook.target = MagneticTarget::Robot {
                        slot: other,
                        offset,
                        mass: mass(f),
                    };
                    self.fighters[slot].hook = Some(hook);
                }
                _ => {}
            }
        }
    }
}
