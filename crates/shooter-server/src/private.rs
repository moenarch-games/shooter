//! Private matches (shooter#157, Atlas D2.i157.1): a person asks the host for a deathmatch on one
//! of the beta arenas with a slot count of their choosing, and friends join it with its room code.
//!
//! game-server has no room or invite capability for a WebTransport host (game-server#119), so this
//! is the simplest equivalent for that piece only: [`Rooms`] places each room on the host's
//! [`LiveMatchHost`] (`place`) as the match `room-<code>` and retires it (`retire`) once nobody has
//! held a slot in it for [`IDLE`]; game-server's sessions, reconnect and the match's authoritative
//! map and slots ([`MatchSpec`]) do the rest. The host's HTTPS listener ([`crate::status`]) serves
//! `POST <prefix>/private?map=<map>&slots=<n>` (create) and `GET <prefix>/private/<code>` (look up).
//!
//! A room is unlisted, not access-controlled: its code is the only admission. Codes are
//! [`CODE_LENGTH`] symbols of [`ALPHABET`] (about 40 bits) from the operating system's random
//! source; a room never appears in the match list, and an unknown code is answered like any route
//! the host does not serve. At most a configured number of rooms run at once.

use crate::{DeathmatchHost, MatchSpec, seed_of};
use game_server::{LiveHostError, LiveMatchHost, MatchId, MatchRuntime};
use shooter_sim::handling::Handling;
use shooter_sim::{MapId, Mode};
use std::collections::{BTreeMap, VecDeque};
use std::ops::RangeInclusive;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The symbols of a room code: digits and lower-case letters without look-alikes (0, 1, i, l, o).
pub const ALPHABET: &[u8; 31] = b"23456789abcdefghjkmnpqrstuvwxyz";
/// Symbols in a room code: 31⁸, about 2⁴⁰ codes.
pub const CODE_LENGTH: usize = 8;
/// A room's match route ID is this followed by its code.
pub const ROUTE_PREFIX: &str = "room-";
/// Private rooms at once, unless the host says otherwise (`SHOOTER_PRIVATE_ROOMS`).
pub const DEFAULT_ROOMS: usize = 4;
/// A room closes once no person has held a slot in it for this long (from its creation too).
pub const IDLE: Duration = Duration::from_secs(5 * 60);
/// How often idle rooms are looked for.
pub const SWEEP_EVERY: Duration = Duration::from_secs(10);
/// Closed codes remembered, to answer "closed" rather than "no such room".
pub const REMEMBERED: usize = 64;
/// The arenas a private match is played on (the beta's small, medium and large).
pub const MAPS: [MapId; 7] = [
    MapId::ProvingCell,
    MapId::AssemblyWorks,
    MapId::Drydock,
    MapId::Split,
    MapId::Cargo,
    MapId::Helix,
    MapId::Terminal,
];

/// The slot counts a private match on `map` may have: the map's capacity bounded by its spawn
/// points (as Practice offers them), or none for a map private matches are not played on.
#[must_use]
pub fn slots(map: MapId) -> Option<RangeInclusive<u8>> {
    MAPS.contains(&map).then(|| {
        let capacity = map.capacity();
        let most = capacity.max.min(map.max_slots());
        capacity.min.min(most)..=most
    })
}

/// `typed` as a room code, if it is one: any case, dashes and spaces ignored.
#[must_use]
pub fn normalise(typed: &str) -> Option<String> {
    let code: String = typed
        .chars()
        .filter(|character| !matches!(character, '-' | ' '))
        .map(|character| character.to_ascii_lowercase())
        .collect();
    (code.len() == CODE_LENGTH && code.bytes().all(|byte| ALPHABET.contains(&byte))).then_some(code)
}

/// A code as people read it: `ABCD-EFGH`.
#[must_use]
pub fn display(code: &str) -> String {
    let upper = code.to_ascii_uppercase();
    let (first, second) = upper.split_at(upper.len() / 2);
    format!("{first}-{second}")
}

/// The match route ID of the room `code`.
#[must_use]
pub fn route_id(code: &str) -> String {
    format!("{ROUTE_PREFIX}{code}")
}

/// A fresh code from the operating system's random source (bytes past the last whole multiple of
/// the alphabet are drawn again, so every symbol is equally likely).
///
/// # Errors
///
/// If the operating system gives no randomness.
pub fn fresh_code() -> Result<String, String> {
    const LIMIT: u8 = (256 / ALPHABET.len() * ALPHABET.len()) as u8;
    let mut code = String::with_capacity(CODE_LENGTH);
    while code.len() < CODE_LENGTH {
        let mut bytes = [0_u8; 16];
        getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
        for byte in bytes {
            if byte < LIMIT && code.len() < CODE_LENGTH {
                code.push(char::from(ALPHABET[usize::from(byte) % ALPHABET.len()]));
            }
        }
    }
    Ok(code)
}

/// A room as the host reports it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Room {
    pub code: String,
    pub map: MapId,
    pub slots: u8,
    /// People holding a slot (connected, or lost and within the reconnect grace).
    pub people: usize,
    /// It admits people and has a slot left.
    pub open: bool,
}

impl Room {
    /// As JSON: `{"code","map","slots","people","open"}` (codes and map IDs need no escaping).
    #[must_use]
    pub fn json(&self) -> String {
        format!(
            "{{\"code\":\"{}\",\"map\":\"{}\",\"slots\":{},\"people\":{},\"open\":{}}}",
            self.code,
            self.map.as_str(),
            self.slots,
            self.people,
            self.open
        )
    }
}

/// Why a room was not made or found.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RoomError {
    /// The request is malformed: an unknown map, a slot count out of range, not a code.
    Invalid(String),
    /// Every private room the host allows is taken.
    AtCapacity,
    /// No room has this code (never made, or made before the host restarted).
    Unknown,
    /// The room has closed.
    Closed,
    /// The host could not place the match.
    Host(String),
}

impl std::fmt::Display for RoomError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(why) => formatter.write_str(why),
            Self::AtCapacity => formatter.write_str("every private room is taken, try again later"),
            Self::Unknown => formatter.write_str("no private match has this code"),
            Self::Closed => formatter.write_str("this private match has closed"),
            Self::Host(why) => write!(formatter, "the host could not make the match: {why}"),
        }
    }
}

struct Open {
    spec: MatchSpec,
    /// Since when no person has held a slot; none while someone does.
    idle_since: Option<Instant>,
}

#[derive(Default)]
struct State {
    rooms: BTreeMap<String, Open>,
    closed: VecDeque<String>,
}

impl State {
    fn close(&mut self, code: &str) {
        self.rooms.remove(code);
        self.closed.push_back(code.to_owned());
        while self.closed.len() > REMEMBERED {
            self.closed.pop_front();
        }
    }
}

/// The host's private rooms.
#[derive(Clone)]
pub struct Rooms {
    host: LiveMatchHost<DeathmatchHost>,
    state: Arc<Mutex<State>>,
    capacity: usize,
    idle: Duration,
    handling: Handling,
    reconnect_grace_ticks: u64,
}

impl Rooms {
    /// At most `capacity` rooms on `host` (whose `max_matches` must leave room for them), each
    /// played with `handling`, closing after `idle` without people.
    #[must_use]
    pub fn new(
        host: LiveMatchHost<DeathmatchHost>,
        capacity: usize,
        idle: Duration,
        handling: Handling,
        reconnect_grace_ticks: u64,
    ) -> Self {
        Self {
            host,
            state: Arc::default(),
            capacity,
            idle,
            handling,
            reconnect_grace_ticks,
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Makes a room on `map` with `slots` slots (as a request's query gives them) at `now`.
    ///
    /// # Errors
    ///
    /// If the map or count is not one a private match is played with, every room is taken or the
    /// host does not place it.
    pub async fn create(&self, map: &str, slots: &str, now: Instant) -> Result<Room, RoomError> {
        let map: MapId = map.parse().map_err(|_| {
            RoomError::Invalid(format!(
                "{map:?} is not an arena for private matches (proving-cell, assembly-works, drydock, split, cargo, helix, terminal)"
            ))
        })?;
        let range = self::slots(map).ok_or_else(|| {
            RoomError::Invalid(format!("{map} is not an arena for private matches"))
        })?;
        let slots: u8 = slots
            .parse()
            .ok()
            .filter(|slots| range.contains(slots))
            .ok_or_else(|| {
                RoomError::Invalid(format!(
                    "{map} takes {} to {} fighters",
                    range.start(),
                    range.end()
                ))
            })?;
        // The room is counted before it is placed, so concurrent requests cannot pass the cap.
        let code = {
            let mut state = self.state();
            if state.rooms.len() >= self.capacity {
                return Err(RoomError::AtCapacity);
            }
            let code = loop {
                let code = fresh_code().map_err(RoomError::Host)?;
                if !state.rooms.contains_key(&code) && !state.closed.contains(&code) {
                    break code;
                }
            };
            let spec = MatchSpec {
                id: route_id(&code),
                map,
                slots,
                handling: self.handling,
                mode: Mode::Deathmatch,
            };
            state.rooms.insert(
                code.clone(),
                Open {
                    spec,
                    idle_since: Some(now),
                },
            );
            code
        };
        let placed = self.place(&code, map, slots).await;
        if let Err(error) = placed {
            self.state().rooms.remove(&code);
            return Err(error);
        }
        Ok(Room {
            code,
            map,
            slots,
            people: 0,
            open: true,
        })
    }

    async fn place(&self, code: &str, map: MapId, slots: u8) -> Result<(), RoomError> {
        let id = route_id(code);
        let simulation = DeathmatchHost::new(map, slots, seed_of(&id))
            .map_err(|error| RoomError::Host(error.to_string()))?
            .with_handling(self.handling);
        let route = MatchId::new(id).map_err(|error| RoomError::Host(error.to_string()))?;
        self.host
            .place(
                route,
                MatchRuntime::new(simulation, self.reconnect_grace_ticks),
            )
            .await
            .map_err(|failure| match failure.error() {
                LiveHostError::AtCapacity => RoomError::AtCapacity,
                other => RoomError::Host(other.to_string()),
            })
    }

    /// The room `typed` names, with the people in it now.
    ///
    /// # Errors
    ///
    /// If `typed` is not a code, or no room has it (or had it and closed).
    pub async fn find(&self, typed: &str) -> Result<Room, RoomError> {
        let code = normalise(typed).ok_or_else(|| {
            RoomError::Invalid(format!(
                "{typed:?} is not a room code ({CODE_LENGTH} letters and digits)"
            ))
        })?;
        let spec = {
            let state = self.state();
            match state.rooms.get(&code) {
                Some(open) => open.spec.clone(),
                None if state.closed.contains(&code) => return Err(RoomError::Closed),
                None => return Err(RoomError::Unknown),
            }
        };
        let status = self
            .host
            .statuses()
            .await
            .into_iter()
            .find(|status| status.id.as_str() == spec.id)
            .ok_or(RoomError::Closed)?;
        let people = status.occupied_player_slots;
        Ok(Room {
            code,
            map: spec.map,
            slots: spec.slots,
            people,
            open: !status.draining && !status.frozen && people < usize::from(spec.slots),
        })
    }

    /// How many rooms may run at once.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// The codes of the rooms open now.
    #[must_use]
    pub fn codes(&self) -> Vec<String> {
        self.state().rooms.keys().cloned().collect()
    }

    /// Closes the rooms nobody has held a slot in for the idle time as of `now`, and those the
    /// host no longer runs; returns the codes closed.
    pub async fn sweep(&self, now: Instant) -> Vec<String> {
        let statuses = self.host.statuses().await;
        let mut idle = Vec::new();
        {
            let mut state = self.state();
            let codes: Vec<String> = state.rooms.keys().cloned().collect();
            for code in codes {
                let Some(open) = state.rooms.get_mut(&code) else {
                    continue;
                };
                let Some(status) = statuses
                    .iter()
                    .find(|status| status.id.as_str() == open.spec.id)
                else {
                    // Placed after the statuses were read: next time.
                    continue;
                };
                if status.occupied_player_slots > 0 {
                    open.idle_since = None;
                    continue;
                }
                let since = *open.idle_since.get_or_insert(now);
                if now.saturating_duration_since(since) >= self.idle {
                    idle.push((code, open.spec.id.clone()));
                }
            }
        }
        let mut closed = Vec::new();
        for (code, id) in idle {
            if let Ok(route) = MatchId::new(id) {
                let _ = self.host.retire(&route).await;
            }
            self.state().close(&code);
            closed.push(code);
        }
        closed
    }

    /// Sweeps every `every` ([`SWEEP_EVERY`] on a host) until the task is dropped.
    pub async fn expire(self, every: Duration) {
        let mut every = tokio::time::interval(every);
        loop {
            every.tick().await;
            for code in self.sweep(Instant::now()).await {
                println!("private match {} closed (idle)", display(&code));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_unambiguous_and_typed_in_any_case() {
        let code = fresh_code().unwrap();
        assert_eq!(code.len(), CODE_LENGTH);
        assert_eq!(normalise(&code).as_deref(), Some(code.as_str()));
        assert_eq!(normalise(&display(&code)).as_deref(), Some(code.as_str()));
        assert_eq!(normalise(" ab2c-d3ef ").as_deref(), Some("ab2cd3ef"));
        assert_eq!(display("ab2cd3ef"), "AB2C-D3EF");
        assert_eq!(normalise("AB2C-D3E"), None, "too short");
        assert_eq!(normalise("ab2cd3e0"), None, "0 is no symbol");
        assert_eq!(normalise("ab2cd3el"), None, "l is no symbol");
        assert_ne!(fresh_code().unwrap(), fresh_code().unwrap());
        assert_eq!(route_id("ab2cd3ef"), "room-ab2cd3ef");
    }

    #[test]
    fn private_matches_take_practices_ranges_on_the_beta_arenas() {
        assert_eq!(slots(MapId::ProvingCell), Some(2..=6));
        assert_eq!(slots(MapId::AssemblyWorks), Some(4..=12));
        assert_eq!(slots(MapId::Drydock), Some(8..=12));
        assert_eq!(slots(MapId::Terminal), Some(4..=8));
        assert_eq!(slots(MapId::Helix), Some(2..=6));
        assert_eq!(slots(MapId::Greybox), None);
        assert_eq!(slots(MapId::GreyboxYard), None);
    }
}
