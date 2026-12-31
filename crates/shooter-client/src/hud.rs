//! The heads-up display's text: what the drawn HUD ([`crate::overlay`]: the held weapon, the
//! carried weapons, the root chassis' health and the energy) does not draw yet. It is built here
//! once, then shown by the page's DOM in the browser and in the window title natively: the parts
//! damaged and lost, frags and place, the equipped weapon mods, the module pickup carried (with
//! its uses left), the round clock, a feed of kills, module pickups and drops, a respawn
//! or connection banner, and the scoreboard (held Tab, or between rounds).

use crate::overlay::{copy_name, mod_name, weapon_name};
use shooter_sim::control::{ControlPoint, Holder, team_name, team_of};
use shooter_sim::damage::PartDamage;
use shooter_sim::robot::BETA;
use shooter_sim::{
    ArenaModule, Assembly, Carried, Controller, Event, FighterState, Phase, Snapshot, TICK_HZ,
};

/// Kill feed lines stay this long (seconds).
const FEED_SECONDS: f32 = 4.0;
const FEED_LINES: usize = 4;

/// What the HUD shows this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HudText {
    pub status: String,
    pub banner: String,
    pub feed: Vec<String>,
    /// The scoreboard's lines, while it shows.
    pub board: Option<Vec<String>>,
    /// The local robot's animation state, or why the fighters are boxes
    /// (set by the app from `crate::robots`).
    pub robot: String,
}

#[derive(Default)]
pub struct Hud {
    feed: Vec<(String, f32)>,
}

/// The root chassis' share of its health (0..=1): a fighter's colour.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn chassis_share(me: &FighterState) -> f32 {
    let whole = PartDamage::fresh(&me.build).chassis_health(&me.build);
    f32::from(me.chassis_health()) / f32::from(whole.max(1))
}

/// The robot's other parts: how many are damaged, and the ones it has lost this life, "   parts
/// 9/11, 2 damaged, lost: beam.20x20x80, energy-blade", or nothing while it is whole.
fn parts(me: &FighterState) -> String {
    let fresh = PartDamage::fresh(&me.build);
    let all = me.build.parts();
    let lost: Vec<&str> = all
        .iter()
        .enumerate()
        .filter(|(index, _)| !me.parts.attached(*index))
        .filter_map(|(_, part)| BETA.part_type(part.kind))
        .map(|part| {
            part.key
                .strip_prefix("robot.")
                .or_else(|| part.key.strip_prefix("weapon."))
                .unwrap_or(part.key)
        })
        .collect();
    let damaged = (0..all.len())
        .filter(|&index| {
            me.parts.attached(index) && me.parts.health()[index] < fresh.health()[index]
        })
        .count();
    if lost.is_empty() && damaged == 0 {
        return String::new();
    }
    let mut line = format!("   parts {}/{}", all.len() - lost.len(), all.len());
    if damaged > 0 {
        line.push_str(&format!(", {damaged} damaged"));
    }
    if !lost.is_empty() {
        line.push_str(&format!(", lost: {}", lost.join(", ")));
    }
    line
}

/// The equipped mods, "mods: SMG + rapid cycler, Shotgun + efficiency coil", or nothing.
fn equipped(build: &Assembly) -> String {
    let mods: Vec<String> = BETA
        .mods(build)
        .map(|(part, weapon, id)| {
            let name = copy_name(build, shooter_sim::Instance { part, weapon });
            format!("{name} + {}", mod_name(id))
        })
        .collect();
    if mods.is_empty() {
        String::new()
    } else {
        format!("   mods: {}", mods.join(", "))
    }
}

const fn module_name(module: ArenaModule) -> &'static str {
    match module {
        ArenaModule::RailCapacitor => "Rail capacitor",
        ArenaModule::Thrusters => "Thrusters",
    }
}

/// A module's uses left, "4 jumps".
fn uses(carried: Carried) -> String {
    let uses = match carried.module {
        ArenaModule::RailCapacitor => "rail shots",
        ArenaModule::Thrusters => "jumps",
    };
    format!("{} {uses}", carried.uses_left)
}

/// The carried module and its uses left, "   module: Thrusters (4 jumps)", or nothing.
fn carrying(carried: Option<Carried>) -> String {
    carried.map_or_else(String::new, |carried| {
        format!(
            "   module: {} ({})",
            module_name(carried.module),
            uses(carried)
        )
    })
}

fn name(snapshot: &Snapshot, slot: u8, local: Option<u8>) -> String {
    if Some(slot) == local {
        return "You".to_owned();
    }
    match snapshot.slot(slot).map(|fighter| fighter.controller) {
        Some(Controller::Bot) => format!("Bot {}", slot + 1),
        // Somebody (or, in the feed, somebody who has left a slot open).
        Some(Controller::Human(_)) | None => snapshot
            .name(slot)
            .map_or_else(|| format!("Player {}", slot + 1), str::to_owned),
    }
}

/// The control point's score and zone (shooter#59): "Blue 12 · Red 8 (to 120) · zone: Blue holds   ".
fn objective(control: &ControlPoint, me: Option<&FighterState>) -> String {
    let zone = match control.holder {
        Holder::Empty => "zone empty".to_owned(),
        Holder::Team(team) => format!("zone: {} holds", team_name(team)),
        Holder::Contested => "zone contested".to_owned(),
    };
    let side = me.map_or_else(String::new, |me| {
        format!("you: {}   ", team_name(team_of(me.slot)))
    });
    format!(
        "Blue {} · Red {} (to {}) · {zone}   {side}",
        control.points(0),
        control.points(1),
        control.target
    )
}

/// Who won a round: the fighter (a deathmatch) or the team (the control point, shooter#59).
fn round_winner(snapshot: &Snapshot, winner: Option<u8>, local: Option<u8>) -> Option<String> {
    match snapshot.control {
        Some(control) => control.won.map(|team| format!("{} team", team_name(team))),
        None => winner.map(|winner| name(snapshot, winner, local)),
    }
}
fn clock(ticks: u32) -> String {
    let seconds = ticks / u32::from(TICK_HZ);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Fighters by frags (then fewer deaths, then slot).
fn ranking(snapshot: &Snapshot) -> Vec<&FighterState> {
    let mut fighters: Vec<&FighterState> = snapshot.fighters.iter().collect();
    fighters.sort_by_key(|f| (-f.frags, f.deaths, f.slot));
    fighters
}

impl Hud {
    /// Takes in a tick's events (kill feed).
    pub fn events(&mut self, snapshot: &Snapshot, events: &[Event], local: Option<u8>) {
        for event in events {
            let line = match *event {
                Event::Killed {
                    victim,
                    killer,
                    weapon,
                } => match killer.filter(|killer| *killer != victim) {
                    Some(killer) => format!(
                        "{} ⟶ {} ({})",
                        name(snapshot, killer, local),
                        name(snapshot, victim, local),
                        weapon.map_or("self-destruct", weapon_name)
                    ),
                    None => format!("{} self-destructed", name(snapshot, victim, local)),
                },
                Event::RoundOver { winner } => format!(
                    "Round over: {} wins",
                    round_winner(snapshot, winner, local).unwrap_or_else(|| "nobody".to_owned())
                ),
                Event::ModuleTaken { slot, module, .. } => format!(
                    "{} took the {}",
                    name(snapshot, slot, local),
                    module_name(module).to_lowercase()
                ),
                Event::ModuleSpent { slot, module } if Some(slot) == local => {
                    format!("{} spent", module_name(module))
                }
                Event::ModuleDropped { slot, carried } => format!(
                    "{} dropped the {} ({})",
                    name(snapshot, slot, local),
                    module_name(carried.module).to_lowercase(),
                    uses(carried)
                ),
                Event::DropTaken {
                    slot,
                    from,
                    carried,
                } => format!(
                    "{} took {} {} ({})",
                    name(snapshot, slot, local),
                    if Some(from) == local {
                        "your".to_owned()
                    } else if from == slot {
                        "back the".to_owned()
                    } else {
                        format!("{}'s", name(snapshot, from, local))
                    },
                    module_name(carried.module).to_lowercase(),
                    uses(carried)
                ),
                _ => continue,
            };
            self.feed.push((line, 0.0));
        }
    }

    /// The text for this frame, `seconds` after the last.
    pub fn text(
        &mut self,
        snapshot: Option<&Snapshot>,
        local: Option<u8>,
        status: Option<&str>,
        show_board: bool,
        seconds: f32,
    ) -> HudText {
        for (_, age) in &mut self.feed {
            *age += seconds;
        }
        self.feed.retain(|(_, age)| *age < FEED_SECONDS);
        let start = self.feed.len().saturating_sub(FEED_LINES);
        let feed = self.feed[start..]
            .iter()
            .map(|(line, _)| line.clone())
            .collect();
        let Some(snapshot) = snapshot else {
            return HudText {
                banner: status.unwrap_or("waiting for the match").to_owned(),
                feed,
                ..HudText::default()
            };
        };
        let me = local.and_then(|slot| snapshot.slot(slot));
        let ranked = ranking(snapshot);
        let place = me.and_then(|me| ranked.iter().position(|f| f.slot == me.slot));
        let round = match snapshot.phase {
            Phase::Playing { ends_at } => {
                ends_at.map_or_else(String::new, |at| clock(at.saturating_sub(snapshot.tick)))
            }
            Phase::Intermission { .. } => "round over".to_owned(),
        };
        let status_line = me.map_or_else(String::new, |me| {
            format!(
                "{}{} frags{}   #{} of {}   {}{}{}{}",
                snapshot
                    .control
                    .as_ref()
                    .map_or_else(String::new, |control| objective(control, Some(me))),
                me.frags,
                if snapshot.control.is_some() {
                    String::new()
                } else {
                    format!(" (to {})", snapshot.frag_limit)
                },
                place.map_or(0, |place| place + 1),
                ranked.len(),
                round,
                carrying(me.carried),
                equipped(&me.build),
                parts(me)
            )
        });
        let banner = if let Some(status) = status {
            status.to_owned()
        } else if let Phase::Intermission {
            winner,
            restarts_at,
        } = snapshot.phase
        {
            format!(
                "{} won · next round in {}",
                round_winner(snapshot, winner, local).unwrap_or_else(|| "Nobody".to_owned()),
                clock(restarts_at.saturating_sub(snapshot.tick) + u32::from(TICK_HZ) - 1)
            )
        } else if let Some(me) = me.filter(|me| !me.alive) {
            format!(
                "Respawning in {:.1} s",
                f64::from(me.respawn_in) / f64::from(TICK_HZ)
            )
        } else {
            String::new()
        };
        let intermission = matches!(snapshot.phase, Phase::Intermission { .. });
        let board = (show_board || intermission).then(|| {
            ranked
                .iter()
                .enumerate()
                .map(|(index, fighter)| {
                    format!(
                        "{}. {}{:<16} {:>3} frags {:>3} deaths",
                        index + 1,
                        snapshot
                            .control
                            .map_or("", |_| match team_of(fighter.slot) {
                                0 => "[Blue] ",
                                _ => "[Red] ",
                            }),
                        name(snapshot, fighter.slot, local),
                        fighter.frags,
                        fighter.deaths
                    )
                })
                .collect()
        });
        HudText {
            status: status_line,
            banner,
            feed,
            board,
            robot: String::new(),
        }
    }
}

/// Shows the HUD in the page (`web/index.html` holds the elements).
#[cfg(target_arch = "wasm32")]
pub fn show(text: &HudText, last: &mut HudText) {
    if text == last {
        return;
    }
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    let set = |id: &str, value: &str| {
        if let Some(element) = document.get_element_by_id(id) {
            element.set_text_content(Some(value));
        }
    };
    set("hud-status", &text.status);
    set("hud-banner", &text.banner);
    set("hud-feed", &text.feed.join("\n"));
    set("hud-robot", &text.robot);
    set(
        "hud-board",
        &text.board.as_deref().unwrap_or_default().join("\n"),
    );
    *last = text.clone();
}

/// Shows the HUD text natively: the window title.
#[cfg(not(target_arch = "wasm32"))]
pub fn show(text: &HudText, last: &mut HudText, window: &winit::window::Window) {
    if text == last {
        return;
    }
    let mut parts = vec![text.status.clone()];
    if !text.banner.is_empty() {
        parts.push(text.banner.clone());
    }
    if let Some(line) = text.feed.last() {
        parts.push(line.clone());
    }
    if let Some(board) = &text.board {
        parts.push(board.join(" | "));
    }
    if !text.robot.is_empty() {
        parts.push(text.robot.clone());
    }
    window.set_title(&format!("shooter — {}", parts.join("   ·   ")));
    *last = text.clone();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_feed_announces_a_dropped_module_and_who_took_it() {
        let snapshot = Snapshot {
            tick: 0,
            map: None,
            phase: Phase::Playing { ends_at: None },
            frag_limit: 0,
            handling: shooter_sim::handling::Handling::SIMULATION,
            balance: shooter_sim::balance::Balance::STANDARD,
            control: None,
            fighters: Vec::new(),
            rockets: Vec::new(),
            pellets: Vec::new(),
            pools: Vec::new(),
            pickups: Vec::new(),
            drops: Vec::new(),
            salvage: Vec::new(),
            next_salvage: 0,
            ammo_drops: Vec::new(),
            scenery: Vec::new(),
            events: Vec::new(),
            names: Vec::new(),
            debris: Vec::new(),
        };
        let carried = Carried {
            module: ArenaModule::Thrusters,
            uses_left: 4,
        };
        let mut hud = Hud::default();
        hud.events(
            &snapshot,
            &[
                Event::ModuleDropped { slot: 2, carried },
                Event::DropTaken {
                    slot: 0,
                    from: 2,
                    carried,
                },
                Event::DropTaken {
                    slot: 3,
                    from: 0,
                    carried,
                },
            ],
            Some(0),
        );
        let text = hud.text(Some(&snapshot), Some(0), None, false, 0.0);
        assert_eq!(
            text.feed,
            [
                "Player 3 dropped the thrusters (4 jumps)",
                "You took Player 3's thrusters (4 jumps)",
                "Player 4 took your thrusters (4 jumps)",
            ]
        );
    }
}
