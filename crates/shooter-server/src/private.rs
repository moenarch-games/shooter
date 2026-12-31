//! Private matches (shooter#157, Atlas D2.i157.1): a person asks the host for a deathmatch on one
//! of the beta arenas with a slot count of their choosing, with bots in the slots nobody holds only
//! if they ask for them, and friends join it with its room code.
//!
//! game-server has no room or invite capability for a WebTransport host (game-server#119), so this
//! is the simplest equivalent for that piece only: [`Rooms`] places each room on the host's
//! [`LiveMatchHost`] (`place`) as the match `room-<code>` and retires it once nobody has held a
//! slot in it for [`IDLE`] (`retire_if_unoccupied`: the host checks the slots and fences admission
//! in one step, so a friend admitted after a sweep looked keeps the match, shooter#239; a room's
//! code closes only once the host confirms it retired or no longer runs the match, and any other
//! answer is retried next sweep); game-server's sessions, reconnect and the match's authoritative
//! map and slots ([`MatchSpec`]) do the rest. The host's HTTPS listener ([`crate::status`]) serves
//! `POST <prefix>/private?map=<map>&slots=<n>[&bots=1][&balance=<text>]` (create),
//! `GET <prefix>/private/<code>` (look up) and
//! `POST <prefix>/private/<code>/balance?key=<key>&balance=<text>`: whoever made the room gets its key
//! with it, and may change the match's balance ([`shooter_sim::balance`]) while it is played.
//!
//! A room is unlisted, not access-controlled: its code is the only admission. Codes are
//! [`CODE_LENGTH`] symbols of [`ALPHABET`] (about 40 bits) from the operating system's random
//! source; a room never appears in the match list, and an unknown code is answered like any route
//! the host does not serve. At most a configured number of rooms run at once.

use crate::{DeathmatchHost, Dial, MatchSpec, seed_of};
use game_server::{LiveHostError, LiveMatchHost, MatchId, MatchRuntime};
use shooter_sim::balance::Balance;
use shooter_sim::handling::Handling;
use shooter_sim::{MapId, Mode};
use std::collections::{BTreeMap, VecDeque};
use std::ops::RangeInclusive;
use std::sync::{Arc, Mutex, PoisonError};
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
pub const MAPS: [MapId; 8] = [
    MapId::ProvingCell,
    MapId::AssemblyWorks,
    MapId::Drydock,
    MapId::Split,
    MapId::Cargo,
    MapId::Helix,
    MapId::Terminal,
    MapId::Foundry,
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

/// A fresh room key: three codes' symbols, about 120 bits.
fn fresh_key() -> Result<String, String> {
    Ok(fresh_code()? + &fresh_code()? + &fresh_code()?)
}

/// A room as the host reports it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Room {
    /// Only in the answer to who made it: what proves it when they change the match's balance
    /// ([`Rooms::adjust`]).
    pub key: Option<String>,
    pub code: String,
    pub map: MapId,
    pub slots: u8,
    /// People holding a slot (connected, or lost and within the reconnect grace).
    pub people: usize,
    /// Bots fill the slots nobody holds.
    pub bots: bool,
    /// It admits people and has a slot left.
    pub open: bool,
}

impl Room {
    /// As JSON: `{"code","map","slots","people","bots","open"}`, and `"key"` for its maker (codes,
    /// keys and map IDs need no escaping).
    #[must_use]
    pub fn json(&self) -> String {
        let key = self
            .key
            .as_ref()
            .map_or_else(String::new, |key| format!(",\"key\":\"{key}\""));
        format!(
            "{{\"code\":\"{}\",\"map\":\"{}\",\"slots\":{},\"people\":{},\"bots\":{},\"open\":{}{key}}}",
            self.code,
            self.map.as_str(),
            self.slots,
            self.people,
            self.bots,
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
    /// Only the person who made the room may do this ([`Room::key`]).
    Forbidden,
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
            Self::Forbidden => formatter.write_str("only the match's host may change its balance"),
            Self::Host(why) => write!(formatter, "the host could not make the match: {why}"),
        }
    }
}

struct Open {
    spec: MatchSpec,
    /// Since when no person has held a slot; none while someone does.
    idle_since: Option<Instant>,
    /// What its maker changes the balance with, and where the match takes it from.
    key: String,
    dial: Dial,
    /// The host has placed its match (it is counted from before then).
    placed: bool,
}

/// A room a sweep found idle long enough to close ([`Rooms::due`]), not yet retired.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Due {
    /// The room's code.
    pub code: String,
    route: String,
}

#[derive(Default)]
struct State {
    rooms: BTreeMap<String, Open>,
    closed: VecDeque<String>,
}

/// `typed` as a room code, or the refusal that says it is none.
fn room_code(typed: &str) -> Result<String, RoomError> {
    normalise(typed).ok_or_else(|| {
        RoomError::Invalid(format!(
            "{typed:?} is not a room code ({CODE_LENGTH} letters and digits)"
        ))
    })
}

impl State {
    /// The open room `code`.
    fn open(&self, code: &str) -> Result<&Open, RoomError> {
        match self.rooms.get(code) {
            Some(open) => Ok(open),
            None if self.closed.iter().any(|closed| closed == code) => Err(RoomError::Closed),
            None => Err(RoomError::Unknown),
        }
    }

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
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Makes a room on `map` with `slots` slots (as a request's query gives them) at `now`, `bots`
    /// filling those nobody holds if asked for.
    ///
    /// # Errors
    ///
    /// If the map or count is not one a private match is played with, every room is taken or the
    /// host does not place it.
    pub async fn create(
        &self,
        map: &str,
        slots: &str,
        bots: bool,
        balance: &str,
        now: Instant,
    ) -> Result<Room, RoomError> {
        let balance = Balance::parse(balance).map_err(RoomError::Invalid)?;
        let map: MapId = map.parse().map_err(|_| {
            RoomError::Invalid(format!(
                "{map:?} is not an arena for private matches (proving-cell, assembly-works, drydock, split, cargo, helix, terminal, foundry)"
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
        let key = fresh_key().map_err(RoomError::Host)?;
        let dial = Dial::default();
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
                rotates: false,
                slots,
                handling: self.handling,
                mode: Mode::Deathmatch,
                bots,
            };
            state.rooms.insert(
                code.clone(),
                Open {
                    spec,
                    idle_since: Some(now),
                    key: key.clone(),
                    dial: Arc::clone(&dial),
                    placed: false,
                },
            );
            code
        };
        let placed = self.place(&code, map, slots, bots, balance, dial).await;
        if let Err(error) = placed {
            self.state().rooms.remove(&code);
            return Err(error);
        }
        if let Some(open) = self.state().rooms.get_mut(&code) {
            open.placed = true;
        }
        Ok(Room {
            code,
            map,
            slots,
            people: 0,
            bots,
            open: true,
            key: Some(key),
        })
    }

    /// The match of the room `typed` names plays `balance` ([`Balance::text`]) from its next
    /// tick, for whoever holds the room's `key`.
    ///
    /// # Errors
    ///
    /// If `typed` is not a code, no room has it (or had it and closed), `key` is not its key or
    /// `balance` does not read.
    pub fn adjust(&self, typed: &str, key: &str, balance: &str) -> Result<Balance, RoomError> {
        let code = room_code(typed)?;
        let state = self.state();
        let open = state.open(&code)?;
        if open.key != key {
            return Err(RoomError::Forbidden);
        }
        let balance = Balance::parse(balance).map_err(RoomError::Invalid)?;
        *open.dial.lock().unwrap_or_else(PoisonError::into_inner) = Some(balance);
        Ok(balance)
    }

    async fn place(
        &self,
        code: &str,
        map: MapId,
        slots: u8,
        bots: bool,
        balance: Balance,
        dial: Dial,
    ) -> Result<(), RoomError> {
        let id = route_id(code);
        let simulation = DeathmatchHost::new(map, slots, seed_of(&id))
            .and_then(|simulation| simulation.with_bots(bots))
            .and_then(DeathmatchHost::with_bot_presets)
            .map_err(|error| RoomError::Host(error.to_string()))?
            .with_handling(self.handling)
            .with_dial(balance, dial);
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
        let code = room_code(typed)?;
        let spec = self.state().open(&code)?.spec.clone();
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
            bots: spec.bots,
            open: !status.draining && !status.frozen && people < usize::from(spec.slots),
            key: None,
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
    /// host no longer runs; returns the codes closed. [`Self::due`], then [`Self::close_due`].
    pub async fn sweep(&self, now: Instant) -> Vec<String> {
        let due = self.due(now).await;
        self.close_due(due).await
    }

    /// The rooms that look idle for the idle time as of `now`, or whose placed match the host no
    /// longer runs: what [`Self::sweep`] then retires. Only an observation; people may still join.
    pub async fn due(&self, now: Instant) -> Vec<Due> {
        // Rooms placed before the statuses are read and missing from them are gone; those placed
        // after are looked at next time.
        let placed: Vec<String> = self
            .state()
            .rooms
            .iter()
            .filter(|(_, open)| open.placed)
            .map(|(code, _)| code.clone())
            .collect();
        let statuses = self.host.statuses().await;
        let mut due = Vec::new();
        let mut state = self.state();
        for code in placed {
            let Some(open) = state.rooms.get_mut(&code) else {
                continue;
            };
            let route = open.spec.id.clone();
            match statuses.iter().find(|status| status.id.as_str() == route) {
                Some(status) if status.occupied_player_slots > 0 => open.idle_since = None,
                Some(_) => {
                    let since = *open.idle_since.get_or_insert(now);
                    if now.saturating_duration_since(since) >= self.idle {
                        due.push(Due { code, route });
                    }
                }
                None => due.push(Due { code, route }),
            }
        }
        due
    }

    /// Retires the rooms in `due` that are still empty, the host deciding in one step with
    /// admission; returns the codes closed. A room someone joined since stays open; one the host
    /// could not retire (draining, not serving, a lifecycle failure) stays open and counted, and
    /// is tried again next sweep.
    pub async fn close_due(&self, due: Vec<Due>) -> Vec<String> {
        let mut closed = Vec::new();
        for Due { code, route } in due {
            let retired = match MatchId::new(route) {
                Ok(route) => self.host.retire_if_unoccupied(&route).await,
                // No such route can have been placed.
                Err(_) => Err(LiveHostError::UnknownMatch),
            };
            match retired {
                // Retired now, or confirmed gone.
                Ok(()) | Err(LiveHostError::UnknownMatch) => {
                    self.state().close(&code);
                    closed.push(code);
                }
                Err(LiveHostError::MatchOccupied) => {
                    if let Some(open) = self.state().rooms.get_mut(&code) {
                        open.idle_since = None;
                    }
                }
                Err(error) => {
                    eprintln!(
                        "private match {} not closed yet ({error}); retrying",
                        display(&code)
                    );
                }
            }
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

    /// A sweep the host cannot carry out (here: not serving yet) neither reports the room closed
    /// nor frees its place; the room is tried again (shooter#239).
    #[tokio::test]
    async fn a_room_the_host_does_not_retire_stays_open_and_counted() {
        let code = "ab2cd3ef".to_owned();
        let spec = MatchSpec {
            id: route_id(&code),
            map: MapId::ProvingCell,
            rotates: false,
            slots: 2,
            handling: Handling::SIMULATION,
            mode: Mode::Deathmatch,
            bots: false,
        };
        let host = LiveMatchHost::new(crate::build_host(std::slice::from_ref(&spec), 300).unwrap());
        let rooms = Rooms::new(host, 1, IDLE, Handling::SIMULATION, 300);
        let created = Instant::now();
        rooms.state().rooms.insert(
            code.clone(),
            Open {
                spec,
                idle_since: Some(created),
                key: fresh_key().unwrap(),
                dial: Dial::default(),
                placed: true,
            },
        );
        let later = created + IDLE;
        let due = rooms.due(later).await;
        assert_eq!(due.iter().map(|due| &due.code).collect::<Vec<_>>(), [&code]);
        assert!(rooms.close_due(due).await.is_empty());
        assert!(rooms.sweep(later).await.is_empty(), "retried, still not");
        assert_eq!(rooms.codes(), std::slice::from_ref(&code));
        assert!(!rooms.state().closed.contains(&code));
        assert_eq!(rooms.find(&code).await.unwrap().people, 0);
        assert_eq!(
            rooms
                .create("proving-cell", "2", false, "", later)
                .await
                .unwrap_err(),
            RoomError::AtCapacity,
            "its place stays taken"
        );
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
