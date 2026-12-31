//! What a bot picks up between fights: the loose weapons it fetches ([`crate::salvage`]) and the
//! ammunition and modules it walks onto. [`Bot`] decides what to do about them.
use super::{
    Fighter, Item, MagneticTarget, Pilot, Session, Weapon, energy, salvage, slot_of, whole,
};
use crate::balance::Balance;
use crate::bots::{Bot, LOOT_HEIGHT_UNITS, Loot, Way};
use crate::physics::Vec3i;
use crate::pickups::ArenaModule;
use crate::robot::RawMount;
use crate::salvage::Salvage;
use crate::trig;

/// It looks for a weapon to fetch twice a second.
const LOOK_TICKS: u32 = 30;
/// It walks up to 18 m for a weapon, 9 m when it has a control point to hold...
const WALK_UNITS: i64 = 1_800;
const WALK_FROM_POINT_UNITS: i64 = 900;
/// ...on its own level.
const LEVEL_UNITS: i32 = 100;
/// It casts its grapple from 4 m to 27 m (the hook reaches 30 m from the muzzle).
const CAST_UNITS: std::ops::Range<i64> = 400..2_700;
/// It walks up to 12 m for ammunition or a module, 5 m when it has a control point to hold.
const ITEM_UNITS: i64 = 1_200;
const ITEM_FROM_POINT_UNITS: i64 = 500;

impl Fighter {
    /// Whether its stores can pay for a shot of a copy of `weapon` it has.
    pub(super) fn powers(&self, weapon: Weapon, balance: &Balance) -> bool {
        let held = match weapon.resource() {
            energy::Resource::Electricity => self.energy,
            energy::Resource::Fuel => self.fuel,
        };
        self.parts
            .instances(&self.build)
            .filter(|copy| copy.weapon == weapon)
            .any(|copy| self.balanced_tuning(copy, balance).energy(weapon) <= held)
    }
}

fn run(from: Vec3i, to: Vec3i) -> i64 {
    i64::try_from(trig::xz_length(to.x - from.x, to.z - from.z)).unwrap_or(i64::MAX)
}

impl Session {
    /// Each living bot's loose weapon this tick.
    pub(super) fn forage(&mut self) {
        let tick = self.tick;
        for slot in 0..self.fighters.len() {
            let fighter = &self.fighters[slot];
            let Pilot::Bot(bot) = &fighter.pilot else {
                continue;
            };
            let gunless = !Weapon::ROTATION
                .into_iter()
                .any(|weapon| fighter.parts.armed(&fighter.build, weapon));
            let busy = !fighter.alive()
                || fighter.stance.is_none()
                || !(gunless || bot.between_fights())
                || self.salvage.iter().any(|item| {
                    item.install
                        .is_some_and(|install| install.slot == fighter.slot)
                });
            let mut lost = false;
            let loot = if busy {
                None
            } else if let Some(old) = bot.loot() {
                let kept = self
                    .salvage
                    .iter()
                    .find(|item| item.id == old.id)
                    .filter(|item| self.wants(fighter, bot, item))
                    .and_then(|item| self.way(fighter, bot, item, gunless).map(|way| (item, way)))
                    .and_then(|(item, way)| {
                        // Its robot may have changed on the way.
                        let mount = if way == Way::Here {
                            place(fighter, item)?
                        } else {
                            old.mount
                        };
                        Some(Loot {
                            way,
                            at: item.at,
                            mount,
                            ..old
                        })
                    });
                lost = kept.is_none();
                kept
            } else if (tick + u32::from(fighter.slot) * 5).is_multiple_of(LOOK_TICKS) {
                self.look(fighter, bot, gunless)
            } else {
                None
            };
            if let Pilot::Bot(bot) = &mut self.fighters[slot].pilot {
                if lost {
                    bot.shun(tick);
                }
                bot.fetches(loot, tick);
            }
        }
    }

    /// The nearest weapon a bot can get to and has a free socket for.
    fn look(&self, fighter: &Fighter, bot: &Bot, gunless: bool) -> Option<Loot> {
        let feet = whole(fighter.feet());
        let mut found: Vec<(bool, i64, u16, Way, &Salvage)> = self
            .salvage
            .iter()
            .filter(|item| self.wants(fighter, bot, item))
            .filter_map(|item| {
                let way = self.way(fighter, bot, item, gunless)?;
                Some((way == Way::Far, run(feet, item.at), item.id, way, item))
            })
            .collect();
        found.sort_unstable_by_key(|&(far, distance, id, ..)| (far, distance, id));
        // One try a kind: another of the same part fits no better.
        let mut tried = Vec::new();
        found.into_iter().find_map(|(_, _, id, way, item)| {
            if tried.contains(&item.kind) {
                return None;
            }
            tried.push(item.kind);
            Some(Loot {
                id,
                at: item.at,
                mount: place(fighter, item)?,
                way,
            })
        })
    }

    /// A gun of a kind the bot has no copy of left, that it has the store for and nobody else
    /// is pulling in.
    fn wants(&self, fighter: &Fighter, bot: &Bot, item: &Salvage) -> bool {
        let mine = fighter.hook.is_some_and(
            |hook| matches!(hook.target, MagneticTarget::Weapon { id, .. } if id == item.id),
        );
        let pool = fighter.pool();
        item.loose()
            && !bot.shuns(item.id, self.tick)
            && (mine || !self.retrieving(item.id))
            && item.weapon().is_some_and(|weapon| {
                weapon.gun()
                    && !fighter.parts.armed(&fighter.build, weapon)
                    && match weapon.resource() {
                        energy::Resource::Electricity => pool.capacity > 0,
                        energy::Resource::Fuel => pool.fuel > 0,
                    }
            })
    }

    fn way(&self, fighter: &Fighter, bot: &Bot, item: &Salvage, gunless: bool) -> Option<Way> {
        let feet = whole(fighter.feet());
        if item.reach(feet).is_some() {
            return Some(Way::Here);
        }
        let distance = run(feet, item.at);
        if CAST_UNITS.contains(&distance)
            && bot.casting(item.id)
            && let Some(module) = fighter.parts.first(&fighter.build, Weapon::Grapple)
            && fighter
                .balanced_tuning(module, &self.rules.balance)
                .energy(Weapon::Grapple)
                * 2
                <= fighter.energy
            && self.in_line(fighter, item.at)
        {
            return Some(Way::Hook {
                ready: fighter.arsenal.grapple_cooldown(self.tick) == 0,
            });
        }
        let walk = if self.control.is_some() && !gunless {
            WALK_FROM_POINT_UNITS
        } else {
            WALK_UNITS
        };
        if distance <= walk && self.walkable(fighter, item.at) {
            return Some(Way::Walk);
        }
        gunless.then_some(Way::Far)
    }

    /// Whether its grapple module sees a loose weapon lying at `at`.
    #[allow(clippy::cast_precision_loss)]
    fn in_line(&self, fighter: &Fighter, at: Vec3i) -> bool {
        let to = [at.x, at.y + LOOT_HEIGHT_UNITS, at.z].map(|axis| axis as f32);
        fighter.rope_tie().is_some_and(|tie| {
            [tie, fighter.eye()].into_iter().all(|from| {
                let line = [0, 1, 2].map(|axis| to[axis] - from[axis]);
                self.world
                    .cast_ray(from, line, |id| slot_of(id).is_none())
                    .is_none()
            })
        })
    }

    fn walkable(&self, fighter: &Fighter, at: Vec3i) -> bool {
        let feet = whole(fighter.feet());
        let radius = self
            .mechanics
            .robot(fighter.slot)
            .map_or(crate::player::PLAYER_HALF_EXTENTS.x, |robot| {
                robot.movement_radius
            });
        (at.y - feet.y).abs() <= LEVEL_UNITS && self.arena.clear_walk_for(feet, at, radius)
    }

    /// The nearest ammunition it is half out of, or module it lacks and can use.
    pub(super) fn walk_on(&self, fighter: &Fighter) -> Option<Vec3i> {
        let feet = whole(fighter.feet());
        let magazines = fighter.magazines();
        let rounds = |rounds: &crate::ammo::Rounds| {
            (0..rounds.len()).any(|i| rounds[i] > 0 && fighter.ammo[i] * 2 < magazines[i])
        };
        let module = |module: ArenaModule| {
            fighter.carried.is_none()
                && match module {
                    ArenaModule::RailCapacitor => {
                        fighter.parts.armed(&fighter.build, Weapon::RailGun)
                    }
                    ArenaModule::Thrusters => fighter.connected_leg(),
                }
        };
        let pads = self
            .pickups
            .iter()
            .filter(|pickup| pickup.ready())
            .filter(|pickup| match &pickup.holds.item {
                Item::Module(held) => module(*held),
                Item::Ammo(held) => rounds(held),
                // It lies there as a loose weapon.
                Item::Part(_) => false,
            })
            .map(|pickup| pickup.pad.center);
        let drops = self
            .drops
            .iter()
            .filter(|drop| module(drop.carried.module))
            .map(|drop| drop.center);
        let ammo = self
            .ammo_drops
            .iter()
            .filter(|drop| rounds(&drop.rounds))
            .map(|drop| drop.at);
        let walk = if self.control.is_some() {
            ITEM_FROM_POINT_UNITS
        } else {
            ITEM_UNITS
        };
        pads.chain(drops)
            .chain(ammo)
            .filter(|at| run(feet, *at) <= walk)
            .filter(|at| self.walkable(fighter, *at))
            .min_by_key(|at| run(feet, *at))
    }
}

/// Where `item` goes on the robot: the first free socket that faces it forward.
fn place(fighter: &Fighter, item: &Salvage) -> Option<RawMount> {
    let (build, parts) = salvage::connected(&fighter.build, &fighter.parts);
    let plan = salvage::plan(&build, &parts, None, item)?;
    plan.build
        .candidate()
        .parts
        .into_iter()
        .find(|part| part.id == plan.part.0)?
        .mount
}
