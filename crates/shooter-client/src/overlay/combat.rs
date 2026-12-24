//! Transient combat information. The snapshot owns inventory and damage, while
//! timers only govern presentation and never choose the item a number mounts.
use super::*;
use crate::camera::View;
use crate::scene::METRES_PER_UNIT;
use render_engine::glam::{Quat, Vec3Swizzles};
use shooter_sim::{
    Event, Intent, mechanics,
    pickups::ArenaModule,
    resupply::Station,
    robot::Ammo,
    salvage::{CAPACITY, Salvage},
    weapons::Load,
    wire::{FighterState, Snapshot},
};

const MINT: u32 = 0x82ede0;
const STORE_TIME: f32 = 2.5;
const CRITICAL: u32 = 0xff544b;

#[derive(Default)]
struct Notice {
    line: String,
    left: f32,
}
impl Notice {
    fn show(&mut self, line: String, seconds: f32) {
        self.line = line;
        self.left = seconds;
    }
}

#[derive(Default)]
pub(crate) struct Combat {
    bag: [Option<Salvage>; CAPACITY],
    fits: [bool; CAPACITY],
    recent: Option<usize>,
    bag_time: f32,
    layout: Option<(Assembly, u32)>,
    diagram: Vec<Piece>,
    damage_time: f32,
    incoming: Vec<(u8, Vec3, f32)>,
    strike: Notice,
    warning: Notice,
    supplies: Notice,
    station: Option<u8>,
    last_ammo: Option<shooter_sim::ammo::Rounds>,
}

struct Piece {
    index: usize,
    offset: Vec2,
    size: Vec2,
}

pub(crate) struct Frame<'a> {
    pub me: &'a FighterState,
    pub snapshot: &'a Snapshot,
    pub vitals: &'a Vitals,
    pub view: View,
    pub pivot: Vec3,
    pub world: Option<&'a shooter_sim::physics::World>,
    pub aim: Option<Vec2>,
    pub intent: Intent,
    pub rebuild: Option<&'a str>,
    /// How far the robot's diagram stands from its corner (layout units).
    pub diagram: Vec2,
    pub size: (u32, u32),
}

fn name(item: &Salvage) -> &'static str {
    BETA.part_type(item.kind).map_or("Part", |p| p.label)
}

// Project the actual authored cuboids from just above and behind. Draw damaged
// parts last so an overlapping plate cannot hide a critical component.
fn schematic(build: &Assembly) -> Vec<Piece> {
    let mut lo = Vec2::MAX;
    let mut hi = Vec2::MIN;
    let mut pieces = Vec::new();
    for (index, part) in mechanics::placements(build).into_iter().enumerate() {
        let project = |p: Vec3| Vec2::new(p.z + 0.32 * p.x, -p.y - 0.42 * p.x);
        let centre = project(Vec3::from(part.centre));
        let rotation = Quat::from_array(part.orientation);
        let half = [Vec3::X, Vec3::Y, Vec3::Z]
            .into_iter()
            .zip(part.half_extents)
            .map(|(axis, r)| project(rotation * axis).abs() * r)
            .sum::<Vec2>();
        lo = lo.min(centre - half);
        hi = hi.max(centre + half);
        pieces.push(Piece {
            index,
            offset: centre,
            size: half * 2.,
        });
    }
    let factor = 88. / (hi - lo).max_element().max(1.);
    for piece in &mut pieces {
        piece.offset = (piece.offset - (lo + hi) * 0.5) * factor;
        piece.size = (piece.size * factor - Vec2::splat(1.5)).max(Vec2::splat(4.));
    }
    pieces
}

fn ammunition(rounds: shooter_sim::ammo::Rounds) -> String {
    Ammo::ALL
        .into_iter()
        .filter_map(|kind| {
            let n = rounds[kind.index()];
            (n > 0).then(|| format!("+{n} {}", kind.name()))
        })
        .collect::<Vec<_>>()
        .join("   ")
}

impl Combat {
    /// Returns true only on an actual addition. Repeated snapshots are silent.
    pub fn tick(
        &mut self,
        me: &FighterState,
        snapshot: &Snapshot,
        events: &[Event],
        stations: &[Station],
    ) -> bool {
        let layout = (me.build, me.parts.lost());
        let changed = self.layout != Some(layout);
        if changed {
            self.diagram = schematic(&me.build);
            self.layout = Some(layout);
        }
        let mut next = [None; CAPACITY];
        for &item in snapshot
            .salvage
            .iter()
            .filter(|item| item.carrier == Some(me.slot))
        {
            next[usize::from(item.bag_slot)] = Some(item);
        }
        let mut stored = false;
        for (index, item) in next.iter().enumerate() {
            if let Some(item) = item {
                let added = self.bag[index].is_none_or(|old| old.id != item.id);
                if changed || added {
                    self.fits[index] = crate::builder::view::fits_now(&me.build, &me.parts, item);
                }
                if added {
                    stored = true;
                    self.recent = Some(index);
                    self.bag_time = STORE_TIME;
                }
            } else if self.recent == Some(index) {
                self.recent = None;
                self.bag_time = 0.;
            }
        }
        self.bag = next;
        if let Some(service) = me.resupply
            && let Some(station) = stations.get(usize::from(service.station))
        {
            if station.resource == shooter_sim::resupply::Resource::Ammo {
                if let Some(last) = self.last_ammo {
                    let gained =
                        ammunition(std::array::from_fn(|i| me.ammo[i].saturating_sub(last[i])));
                    if !gained.is_empty() {
                        self.supplies.show(gained, 1.3);
                    }
                }
            } else if self.station != Some(service.station) {
                self.supplies
                    .show(format!("{} replenishing", station.resource.label()), 1.5);
            }
        }
        self.last_ammo = Some(me.ammo);
        self.station = me.resupply.map(|s| s.station);
        // Fuel on it: what it means while it lasts.
        if me.burning > 0 {
            self.supplies.show("Burning".to_owned(), 0.25);
        } else if me.soak >= shooter_sim::liquids::SOAKED {
            self.supplies
                .show("Soaked in fuel   slippery, flammable".to_owned(), 0.25);
        }
        let mut kill = None;
        let mut best = None;
        for &event in events {
            match event {
                Event::Hit {
                    victim,
                    attacker,
                    damage,
                    ..
                } if victim == me.slot && damage > 0 => {
                    self.damage_time = 4.;
                    if let Some(id) = attacker.filter(|&id| id != me.slot)
                        && let Some(enemy) =
                            snapshot.fighters.iter().find(|f| f.slot == id && f.alive)
                    {
                        let delta = Vec3::from(enemy.position) - Vec3::from(me.position);
                        self.incoming.retain(|(slot, _, _)| *slot != id);
                        self.incoming.push((id, delta, 0.85));
                    }
                }
                Event::Hit {
                    victim,
                    attacker: Some(id),
                    part,
                    weapon,
                    damage,
                    ..
                } if id == me.slot && victim != id && damage > 0 => {
                    let destroyed = events.iter().any(|event| {
                        matches!(
                            event,
                            Event::Detached { slot, part: p, destroyed: true }
                                if *slot == victim && *p == part
                        )
                    });
                    let score = (destroyed, damage);
                    if best.is_none_or(|(old, _, _, _)| score > old) {
                        best = Some((score, victim, part, weapon));
                    }
                }
                Event::Killed {
                    victim,
                    killer: Some(id),
                    weapon,
                } if id == me.slot && victim != id => {
                    kill = Some(weapon.map_or("Impact", short_name));
                }
                Event::ModuleTaken {
                    slot,
                    module: ArenaModule::AcidSprayer,
                    ..
                } if slot == me.slot => {
                    self.supplies
                        .show("Acid sprayer mounted   one sealed tank".to_owned(), 2.5);
                }
                Event::ModuleSpent {
                    slot,
                    module: ArenaModule::AcidSprayer,
                } if slot == me.slot => {
                    self.supplies
                        .show("Acid tank empty   sprayer dropped".to_owned(), 2.);
                }
                Event::Refueled { slot, fuel, .. } if slot == me.slot => {
                    self.supplies
                        .show(format!("Refuelled   +{}", fuel / 1_000), 1.);
                }
                Event::ModuleTaken { slot, .. } | Event::DropTaken { slot, .. }
                    if slot == me.slot =>
                {
                    if let Some(active) = me.carried {
                        let label = match active.module {
                            ArenaModule::Thrusters => "Thrusters",
                            ArenaModule::RailCapacitor => "Rail capacitor",
                            ArenaModule::AcidSprayer => "Acid sprayer",
                        };
                        self.supplies
                            .show(format!("{label} active   {} uses", active.uses_left), 2.);
                    }
                }
                Event::AmmoTaken { slot, rounds, .. } if slot == me.slot => {
                    self.supplies.show(ammunition(rounds), 1.6)
                }
                _ => (),
            }
        }
        if let Some(gun) = kill {
            self.strike.show(format!("{gun}   Robot destroyed"), 1.05);
        } else if let Some(((broken, damage), victim, part, weapon)) = best {
            let gun = weapon.map_or("Impact", short_name);
            let target = snapshot
                .fighters
                .iter()
                .find(|f| f.slot == victim)
                .and_then(|f| f.build.part(part))
                .and_then(|p| BETA.part_type(p.kind))
                .map_or("Part", |p| p.label);
            if broken {
                self.strike
                    .show(format!("{gun}   {target} destroyed"), 1.05);
            } else if self.strike.left <= 0.4 {
                self.strike
                    .show(format!("{gun}   {damage}   {target}"), 0.38);
            }
        }
        stored
    }
}

fn message(p: &mut Painter, centre: Vec2, line: &str, tint: u32, alpha: f32) {
    let width = text_width(line, p.snap_cell(SMALL));
    let x = centre.x - width * 0.5;
    p.round_rect(
        x - 10.,
        centre.y - 14.,
        width + 20.,
        28.,
        6.,
        srgb(SHADOW, 0.84 * alpha),
    );
    p.text(x, centre.y - 6.5, SMALL, line, srgb(tint, alpha));
}

fn denial(m: &Mounted, v: &Vitals) -> Option<&'static str> {
    if !m.armed {
        return Some("Lost");
    }
    if m.rounds == Some(0) {
        return Some("No ammo");
    }
    let resource = m.instance.weapon.resource();
    if v.stock(resource) < m.cost {
        return Some(match resource {
            Resource::Fuel => "No fuel",
            Resource::Electricity => "Low energy",
        });
    }
    match m.load {
        Load::Reloading(_) | Load::Refilling { .. } => Some("Reloading"),
        Load::Laser { locked: true, .. } => Some("Overheated"),
        Load::Acid(_) if m.load.drained() => Some("Empty"),
        _ => None,
    }
}

impl Combat {
    #[allow(clippy::cast_precision_loss)]
    fn belt(&self, p: &mut Painter, screen: f32, key: Option<&str>) {
        let Some(index) = self.recent.filter(|_| self.bag_time > 0.) else {
            return;
        };
        let Some(item) = self.bag[index] else { return };
        let alpha = (self.bag_time * 4.).min(1.);
        let mid = screen * 0.5;
        let n = index + 1;
        let hp = BETA
            .part_type(item.kind)
            .map_or(item.health, |kind| kind.health);
        let suffix = item
            .modification
            .map_or_else(String::new, |id| format!(" + {}", mod_name(id)));
        let action = key.map_or_else(|| "Reassemble".to_owned(), |key| format!("[{key}] + [{n}]"));
        let verb = if self.fits[index] {
            "Fit"
        } else {
            "Check mounts"
        };
        let line = format!(
            "{}{}   {}/{hp} HP     Slot {n}     {action} {verb}",
            name(&item),
            suffix,
            item.health
        );
        message(p, Vec2::new(mid, 112.), &line, MINT, alpha);
        let step = ((screen - 32.) / CAPACITY as f32).min(118.);
        for (i, stored) in self.bag.iter().enumerate() {
            let x = mid + step * (i as f32 - CAPACITY as f32 * 0.5) + 2.;
            let w = step - 4.;
            let pulse = if index == i {
                0.5 + 0.5 * (self.bag_time * 10.).sin()
            } else {
                0.
            };
            p.round_rect(x, 132., w, 38., 5., srgb(SHADOW, 0.83 * alpha));
            if index == i {
                p.round_rect(
                    x,
                    132.,
                    w,
                    38.,
                    5.,
                    srgb(TEAL, (0.14 + 0.24 * pulse) * alpha),
                );
                p.rect(x + 4., 132., w - 8., 2., srgb(MINT, alpha));
            }
            p.text(x + 7., 142., SMALL, &(i + 1).to_string(), srgb(MINT, alpha));
            let Some(stored) = stored else { continue };
            let mut label = stored
                .weapon()
                .map_or_else(|| name(stored), short_name)
                .to_owned();
            while !label.is_empty() && text_width(&label, p.snap_cell(KEY)) > w - 27. {
                label.pop();
            }
            p.text(
                x + 22.,
                143.,
                KEY,
                &label,
                srgb(if self.fits[i] { PALE } else { MUTED }, alpha),
            );
            let whole = BETA
                .part_type(stored.kind)
                .map_or(stored.health, |k| k.health);
            let fraction = f32::from(stored.health) / f32::from(whole.max(1));
            p.rect(x + 6., 162., w - 12., 3., srgb(palette::STEEL, alpha));
            p.rect(
                x + 6.,
                162.,
                (w - 12.) * fraction,
                3.,
                srgb(
                    if fraction < 0.3 {
                        CRITICAL
                    } else if fraction < 1. {
                        ORANGE
                    } else {
                        TEAL
                    },
                    alpha,
                ),
            );
        }
    }

    fn condition(&self, p: &mut Painter, me: &FighterState) {
        if self.damage_time <= 0. && me.repair.is_none() {
            return;
        }
        let alpha = if me.repair.is_some() {
            1.
        } else {
            (self.damage_time * 3.).min(1.)
        };
        let origin = Vec2::new(78., 535.);
        p.round_rect(26., 483., 104., 104., 10., srgb(SHADOW, alpha * 0.67));
        // Healthy first, then damaged parts, critical components and active repairs.
        for layer in 0..4 {
            for piece in &self.diagram {
                let i = piece.index;
                if !me.parts.attached(i) {
                    continue;
                }
                let part = me.build.parts()[i];
                let Some(kind) = BETA.part_type(part.kind) else {
                    continue;
                };
                let health = me.parts.health()[i];
                let (order, tint) = if me.repair.is_some_and(|r| r.target == part.id) {
                    (3, 0x33e7ff)
                } else if u32::from(health) * 4 <= u32::from(kind.health) {
                    (2, CRITICAL)
                } else if health < kind.health {
                    (1, ORANGE)
                } else {
                    (0, PALE)
                };
                if layer != order {
                    continue;
                }
                let at = origin + piece.offset - piece.size * 0.5;
                p.round_rect(
                    at.x - 1.,
                    at.y - 1.,
                    piece.size.x + 2.,
                    piece.size.y + 2.,
                    2.,
                    srgb(SHADOW, alpha),
                );
                p.round_rect(
                    at.x,
                    at.y,
                    piece.size.x,
                    piece.size.y,
                    1.5,
                    srgb(tint, alpha),
                );
            }
        }
    }

    fn nearby(&self, p: &mut Painter, frame: &Frame<'_>, screen: f32) {
        if self.bag.iter().all(Option::is_some) {
            return;
        }
        let Some(world) = frame.world else { return };
        let eye = frame.pivot + frame.view.offset;
        let mut nearest = None;
        for item in &frame.snapshot.salvage {
            if !item.loose() || frame.snapshot.retrieving(item.id).is_some() {
                continue;
            }
            #[allow(clippy::cast_precision_loss)]
            let at = Vec3::new(item.at.x as f32, item.at.y as f32, item.at.z as f32)
                * METRES_PER_UNIT
                + Vec3::Y * 0.22;
            let d = (at - frame.pivot).xz().length();
            if !(1.5..=8.).contains(&d)
                || (at - frame.pivot).y.abs() > 2.5
                || nearest.is_some_and(|(best, _, _)| best <= d)
            {
                continue;
            }
            let Some(pixel) = frame
                .view
                .project(frame.pivot, at, frame.size.0, frame.size.1)
            else {
                continue;
            };
            let pos = pixel / p.scale;
            if !(90.0..screen - 90.).contains(&pos.x)
                || !(180.0..560.).contains(&pos.y)
                || pos.distance(Vec2::new(screen / 2., 360.)) < 75.
            {
                continue;
            }
            if world
                .cast_ray(
                    (eye / METRES_PER_UNIT).to_array(),
                    ((at - eye) / METRES_PER_UNIT).to_array(),
                    |id| id.0 < shooter_sim::arena::FIRST_PLAYER_BODY,
                )
                .is_none()
            {
                nearest = Some((d, item, pos));
            }
        }
        if let Some((distance, item, pos)) = nearest {
            message(
                p,
                pos - Vec2::Y * 19.,
                &format!("{}  {distance:.0} m", name(item)),
                MINT,
                0.85,
            );
        }
    }

    #[allow(clippy::cast_precision_loss)]
    pub fn draw(&mut self, frame: Frame<'_>, seconds: f32) -> Vec<Item> {
        let scale = frame.size.1 as f32 / 720.;
        let screen = frame.size.0 as f32 / scale;
        let mid = screen * 0.5;
        let mut p = Painter {
            quads: Vec::new(),
            scale,
        };
        let aim = frame.aim.map_or(Vec2::new(mid, 360.), |at| at / scale);
        self.nearby(&mut p, &frame, screen);
        self.belt(&mut p, screen, frame.rebuild);
        let first = p.quads.len();
        self.condition(&mut p, frame.me);
        for item in &mut p.quads[first..] {
            item.shift(frame.diagram * scale);
        }
        if self.supplies.left > 0. {
            message(
                &mut p,
                Vec2::new(mid, 78.),
                &self.supplies.line,
                MINT,
                (self.supplies.left * 4.).min(1.),
            );
        }
        if self.strike.left > 0. {
            message(
                &mut p,
                aim + Vec2::Y * 38.,
                &self.strike.line,
                0xffce88,
                (self.strike.left * 6.).min(1.),
            );
        }
        let v = frame.vitals;
        if let Some((m, why)) = v.carried.iter().find_map(|m| {
            let asked = frame.intent.triggers.contains(m.instance.part)
                || (frame.intent.fire && m.instance == v.held)
                || (frame.intent.melee && m.instance.weapon == Weapon::EnergyBlade)
                || (frame.intent.grapple && m.instance.weapon == Weapon::Grapple);
            asked.then(|| denial(m, v)).flatten().map(|why| (m, why))
        }) {
            self.warning.show(
                format!("{}   {why}", copy_name(&frame.me.build, m.instance)),
                0.65,
            );
        }
        if self.warning.left > 0. {
            message(
                &mut p,
                Vec2::new(mid, 434.),
                &self.warning.line,
                ORANGE,
                (self.warning.left * 6.).min(1.),
            );
        }
        let (_, right, _) = crate::camera::basis(frame.view.forward);
        let ahead = Vec3::Y.cross(right);
        for (_, delta, left) in &mut self.incoming {
            let dir = Vec2::new(delta.dot(right), -delta.dot(ahead)).normalize_or_zero();
            if dir != Vec2::ZERO {
                for step in -12i16..=12 {
                    let k = f32::from(step);
                    let pos = aim + dir * (89. - k.abs() * 0.55) + dir.perp() * k * 1.6;
                    p.round_rect(
                        pos.x - 2.,
                        pos.y - 2.,
                        5.,
                        5.,
                        2.,
                        srgb(CRITICAL, (*left * 2.).min(1.)),
                    );
                }
            }
            *left -= seconds;
        }
        self.incoming.retain(|(_, _, left)| *left > 0.);
        for t in [
            &mut self.bag_time,
            &mut self.strike.left,
            &mut self.warning.left,
            &mut self.supplies.left,
            &mut self.damage_time,
        ] {
            *t = (*t - seconds).max(0.);
        }
        p.quads
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shooter_sim::{Arena, MapId, Session, robot::PartId, scenarios::SalvageScene};

    fn match_state() -> Snapshot {
        Session::new(Arena::greybox()).unwrap().snapshot()
    }

    #[test]
    fn only_a_new_local_acquisition_starts_the_notification() {
        let mut state = match_state();
        let mut hud = Combat::default();
        let me = &state.fighters[0];
        let mut items = SalvageScene::of(MapId::DEFAULT).items();
        items[0].carrier = Some(1);
        state.salvage = items;
        assert!(!hud.tick(me, &state, &[], &[]));
        state.salvage[1].carrier = Some(me.slot);
        state.salvage[1].bag_slot = 2;
        assert!(hud.tick(me, &state, &[], &[]));
        assert_eq!(hud.recent, Some(2));
        assert_eq!(hud.bag[2], Some(state.salvage[1]));
        hud.bag_time = 0.4;
        state.salvage.reverse();
        assert!(!hud.tick(me, &state, &[], &[]));
        assert_eq!(hud.bag_time, 0.4);
        state.salvage.clear();
        assert!(!hud.tick(me, &state, &[], &[]));
        assert_eq!(hud.recent, None);
    }

    #[test]
    fn delayed_hit_uses_the_firing_weapon_and_breaks_take_priority() {
        let mut state = match_state();
        let mut other = state.fighters[0].clone();
        other.slot = 1;
        other.position[0] += 300.;
        state.fighters.push(other);
        let mut hud = Combat::default();
        let hit = |victim, part, weapon, damage| Event::Hit {
            victim,
            part: PartId(part),
            attacker: Some(1 - victim),
            weapon: Some(weapon),
            damage,
            at: [0.; 3],
        };
        let events = [
            hit(1, 7, Weapon::RocketLauncher, 18),
            Event::Detached {
                slot: 1,
                part: PartId(7),
                destroyed: true,
            },
            hit(1, 0, Weapon::RailGun, 85),
            hit(0, 0, Weapon::Laser, 2),
        ];
        state.events = events.to_vec();
        let bytes = shooter_sim::wire::encode_snapshot(&state);
        let decoded = shooter_sim::wire::decode_snapshot(&bytes).unwrap();
        hud.tick(&decoded.fighters[0], &decoded, &decoded.events, &[]);
        assert!(hud.strike.line.contains("Bazooka") && hud.strike.line.contains("destroyed"));
        state.events.push(Event::Killed {
            victim: 1,
            killer: Some(0),
            weapon: Some(Weapon::RailGun),
        });
        hud.tick(&state.fighters[0], &state, &state.events, &[]);
        assert_eq!(
            hud.strike.line,
            format!("{}   Robot destroyed", short_name(Weapon::RailGun))
        );
        assert_eq!(hud.incoming.len(), 1);
        assert!(hud.damage_time > 0.);
        assert_eq!(hud.diagram.len(), state.fighters[0].build.parts().len());
    }

    #[test]
    fn ammo_energy_heat_and_missing_weapons_have_distinct_feedback() {
        let game = Session::new(Arena::greybox()).unwrap();
        let mut v = Vitals::of(game.local(), 0);
        let mut m = *v.held().unwrap();
        m.rounds = Some(0);
        assert_eq!(denial(&m, &v), Some("No ammo"));
        m.rounds = None;
        m.cost = 1;
        v.energy = 0;
        assert_eq!(denial(&m, &v), Some("Low energy"));
        v.energy = 10;
        m.load = Load::Laser {
            locked: true,
            ticks: 20,
        };
        assert_eq!(denial(&m, &v), Some("Overheated"));
        m.armed = false;
        assert_eq!(denial(&m, &v), Some("Lost"));
        assert_eq!(ammunition([2, 0, 8]), "+2 shells   +8 bullets");
    }
}
