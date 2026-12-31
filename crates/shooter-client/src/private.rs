//! Private matches (shooter#157, Atlas D2.i157.1) on the public host ([`crate::public::host`]):
//! the menu's Private Match creates one (`POST <host>/private?map=<map>&slots=<n>&bots=<0|1>`,
//! `shooter_server::private`) on one of the beta arenas with the fighters chosen, bots filling the
//! slots nobody holds only if they ask for that, and joins it; friends join with its room code, typed under Private Match,
//! from the invitation link ([`invite_link`]: the Pages client's `?room=<code>`) or natively with
//! `--room <code>`. Every join looks the room up first (`GET <host>/private/<code>`), so the menu
//! says why it cannot: not a code, no such room, closed, full, or the host unreachable.
//!
//! A room is unlisted, not access-controlled: its code (8 symbols, about 40 bits, from the host's
//! random source) is the only admission, and anyone holding it joins until people hold every slot.

use crate::public::Pending;
use shooter_sim::MapId;
use shooter_sim::balance::Balance;

/// The symbols of a room code (`shooter_server::private::ALPHABET`): digits and lower-case letters
/// without look-alikes.
pub const ALPHABET: &str = "23456789abcdefghjkmnpqrstuvwxyz";
/// Symbols in a room code.
pub const CODE_LENGTH: usize = 8;
/// The page an invitation link opens: the Pages client.
pub const INVITE_PAGE: &str = "https://moenarch-games.github.io/shooter/";

/// `typed` as a room code, if it is one: any case, dashes and spaces ignored.
#[must_use]
pub fn normalise(typed: &str) -> Option<String> {
    let code: String = typed
        .chars()
        .filter(|character| !matches!(character, '-' | ' '))
        .map(|character| character.to_ascii_lowercase())
        .collect();
    (code.len() == CODE_LENGTH && code.chars().all(|character| ALPHABET.contains(character)))
        .then_some(code)
}

/// A code as people read it: `ABCD-EFGH`.
#[must_use]
pub fn display(code: &str) -> String {
    let upper = code.to_ascii_uppercase();
    let (first, second) = upper.split_at(upper.len() / 2);
    format!("{first}-{second}")
}

/// The link that opens the room `code` in the browser client.
#[must_use]
pub fn invite_link(code: &str) -> String {
    format!("{INVITE_PAGE}?room={}", display(code))
}

/// The room code the command line (`--room <code>`) or the page's query (`?room=<code>`) asks to
/// join, as typed.
#[must_use]
pub fn requested(#[cfg(not(target_arch = "wasm32"))] argument: Option<String>) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    let argument = crate::web::query("room");
    argument.filter(|typed| !typed.trim().is_empty())
}

/// A room as the host reports it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Room {
    pub code: String,
    pub map: MapId,
    pub slots: u8,
    /// People holding a slot.
    pub people: usize,
    /// Bots fill the slots nobody holds; else those are open.
    pub bots: bool,
    /// It admits people and has a slot left.
    pub open: bool,
}

/// A room's JSON (`{"code","map","slots","people","bots","open"}`). A host from before the `bots`
/// field fills every room with them.
///
/// # Errors
///
/// If it is not one.
pub fn parse(json: &str) -> Result<Room, String> {
    let unreadable = || "the host's answer is not a room".to_owned();
    let value: serde_json::Value = serde_json::from_str(json).map_err(|_| unreadable())?;
    let room = (|| {
        Some(Room {
            code: normalise(value.get("code")?.as_str()?)?,
            map: value.get("map")?.as_str()?.parse().ok()?,
            slots: u8::try_from(value.get("slots")?.as_u64()?).ok()?,
            people: usize::try_from(value.get("people")?.as_u64()?).ok()?,
            bots: value
                .get("bots")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(true),
            open: value.get("open")?.as_bool()?,
        })
    })();
    room.ok_or_else(unreadable)
}

/// The match a private room leads to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Joining {
    /// The WebTransport match URL.
    pub url: String,
    pub room: Room,
    /// The person just made it.
    pub created: bool,
    /// What they then change its balance with ([`Hosting`]).
    pub key: Option<String>,
}

impl Joining {
    /// What the match is, for its label: the code and the link to share.
    #[must_use]
    pub fn label(&self) -> String {
        let room = &self.room;
        format!(
            "Private match {} · {} · {} fighters · {} · invite: {}",
            display(&room.code),
            crate::menu::map_name(room.map),
            room.slots,
            crate::menu::opponents(room.bots),
            invite_link(&room.code)
        )
    }
}

/// The private match the person made, whose balance they may change while it is played
/// ([`crate::balance`]): one request to the host at a time, the last change always sent.
pub struct Hosting {
    /// The room below the host ([`crate::public::host`]) and its key.
    room: String,
    key: String,
    /// What they last asked for, until the match plays it.
    wanted: Option<Balance>,
    sending: Option<(Balance, Pending<()>)>,
    /// What the host last took.
    taken: Option<Balance>,
}

impl Hosting {
    /// The room `joining` leads to, if the person made it.
    #[must_use]
    pub fn of(joining: &Joining) -> Option<Self> {
        let (host, _) = joining.url.rsplit_once("/matches/")?;
        Some(Self {
            room: format!("{host}/private/{}", joining.room.code),
            key: joining.key.clone()?,
            wanted: None,
            sending: None,
            taken: None,
        })
    }

    /// The match shall play `balance`.
    pub fn set(&mut self, balance: Balance) {
        self.wanted = Some(balance);
        self.taken = None;
    }

    /// What the person last asked for, while the match does not play it yet.
    #[must_use]
    pub const fn wanted(&self) -> Option<Balance> {
        self.wanted
    }

    /// Sends what is still to send, the match playing `played` now.
    ///
    /// # Errors
    ///
    /// Why the host did not take the last change; the match goes on as it was.
    pub fn follow(&mut self, played: Option<Balance>) -> Result<(), String> {
        if let Some((sent, request)) = &mut self.sending {
            let sent = *sent;
            match request.poll() {
                None => return Ok(()),
                Some(outcome) => {
                    self.sending = None;
                    if let Err(error) = outcome {
                        self.wanted = None;
                        return Err(error);
                    }
                    self.taken = Some(sent);
                }
            }
        }
        if self.wanted.is_some() && self.wanted == self.taken {
            if self.wanted == played {
                self.wanted = None;
            }
        } else if let Some(balance) = self.wanted {
            self.sending = Some((balance, self.send(balance)));
        }
        Ok(())
    }

    /// Where the request (a POST) that sets `balance` goes.
    #[must_use]
    pub fn url(&self, balance: Balance) -> String {
        format!(
            "{}/balance?key={}&balance={}",
            self.room,
            self.key,
            balance.text()
        )
    }

    fn send(&self, balance: Balance) -> Pending<()> {
        let url = self.url(balance);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let trust = crate::public::trust();
            Pending::spawn(move || {
                let (status, body) =
                    crate::public::native::request("POST", &url, trust.as_deref())?;
                taken(status, &body)
            })
        }
        #[cfg(target_arch = "wasm32")]
        {
            Pending::spawn(async move {
                let (status, body) = crate::public::browser::request("POST", &url).await?;
                taken(status, &body)
            })
        }
    }
}

/// Whether the host took a new balance, by its answer.
fn taken(status: u16, body: &str) -> Result<(), String> {
    if status == 200 {
        Ok(())
    } else {
        Err(refusal(status, body))
    }
}

/// Why the host refused, as its answer says.
fn refusal(status: u16, body: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| value.get("error")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| format!("the host answered HTTP {status}"))
}

/// What the person asked of the host.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Ask {
    /// A new room on `map` with `fighters` slots, `bots` filling those nobody holds, played with
    /// `balance`.
    Create {
        map: MapId,
        fighters: u8,
        bots: bool,
        balance: Balance,
    },
    /// The room `code` (as typed).
    Join { code: String },
}

impl Ask {
    /// The request's method and path below the host.
    ///
    /// # Errors
    ///
    /// If a typed code is no code.
    pub fn request(&self) -> Result<(&'static str, String), String> {
        match self {
            Self::Create {
                map,
                fighters,
                bots,
                balance,
            } => {
                let mut path = format!(
                    "/private?map={}&slots={fighters}&bots={}",
                    map.as_str(),
                    u8::from(*bots)
                );
                let balance = balance.text();
                if !balance.is_empty() {
                    path.push_str(&format!("&balance={balance}"));
                }
                Ok(("POST", path))
            }
            Self::Join { code } => {
                let code = normalise(code).ok_or_else(|| {
                    format!(
                        "{:?} is not a room code (8 letters and digits, like ABCD-2345)",
                        code.trim()
                    )
                })?;
                Ok(("GET", format!("/private/{code}")))
            }
        }
    }

    /// Where the host's answer (`status`, `body`) to this at `host` leads.
    ///
    /// # Errors
    ///
    /// Why the person cannot join: the host's refusal, or a full room.
    pub fn outcome(&self, host: &str, status: u16, body: &str) -> Result<Joining, String> {
        let shown = match self {
            Self::Join { code } => {
                normalise(code).map_or_else(|| code.clone(), |code| display(&code))
            }
            Self::Create { .. } => String::new(),
        };
        match (self, status) {
            (Self::Create { .. }, 201) | (Self::Join { .. }, 200) => {
                let room = parse(body)?;
                if !room.open {
                    return Err(format!(
                        "the private match {shown} is full ({} of {} slots held by people)",
                        room.people, room.slots
                    ));
                }
                Ok(Joining {
                    url: format!("{host}/matches/room-{}", room.code),
                    created: matches!(self, Self::Create { .. }),
                    key: serde_json::from_str::<serde_json::Value>(body)
                        .ok()
                        .and_then(|value| value.get("key")?.as_str().map(str::to_owned)),
                    room,
                })
            }
            (Self::Create { .. }, 503) => Err(
                "every private match the host allows is in use; try again in a few minutes".into(),
            ),
            (Self::Create { .. }, 403) => Err("this page may not create private matches".into()),
            (Self::Create { .. }, 404) => Err("the host makes no private matches".into()),
            (Self::Join { .. }, 404) => Err(format!(
                "no private match has the code {shown} (check it; codes end when the host restarts)"
            )),
            (Self::Join { .. }, 410) => Err(format!(
                "the private match {shown} has closed (nobody played in it for 5 minutes)"
            )),
            _ => Err(refusal(status, body)),
        }
    }

    /// Asks the host at `host`.
    #[must_use]
    pub fn start(self, host: String) -> Pending<Joining> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let trust = crate::public::trust();
            Pending::spawn(move || {
                let (method, path) = self.request()?;
                let (status, body) = crate::public::native::request(
                    method,
                    &format!("{host}{path}"),
                    trust.as_deref(),
                )?;
                self.outcome(&host, status, &body)
            })
        }
        #[cfg(target_arch = "wasm32")]
        {
            Pending::spawn(async move {
                let (method, path) = self.request()?;
                let (status, body) =
                    crate::public::browser::request(method, &format!("{host}{path}")).await?;
                self.outcome(&host, status, &body)
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_read_in_any_case_and_links_carry_them() {
        assert_eq!(normalise(" ab2c-D3EF ").as_deref(), Some("ab2cd3ef"));
        assert_eq!(normalise("ab2cd3e"), None);
        assert_eq!(normalise("ab2cd3e1"), None, "1 is no symbol");
        assert_eq!(display("ab2cd3ef"), "AB2C-D3EF");
        assert_eq!(
            invite_link("ab2cd3ef"),
            "https://moenarch-games.github.io/shooter/?room=AB2C-D3EF"
        );
    }

    #[test]
    fn the_hosts_answers_become_a_match_or_a_reason() {
        let host = "https://example.test:4433/shooter";
        let create = Ask::Create {
            map: MapId::ProvingCell,
            fighters: 4,
            bots: false,
            balance: Balance::STANDARD,
        };
        assert_eq!(
            create.request().unwrap(),
            (
                "POST",
                "/private?map=proving-cell&slots=4&bots=0".to_owned()
            )
        );
        let room = r#"{"code":"ab2cd3ef","map":"proving-cell","slots":4,"people":0,"bots":false,"open":true}"#;
        let joining = create.outcome(host, 201, room).unwrap();
        assert_eq!(
            joining.url,
            "https://example.test:4433/shooter/matches/room-ab2cd3ef"
        );
        assert!(joining.created);
        assert!(
            joining
                .label()
                .starts_with("Private match AB2C-D3EF · Proving Cell · 4 fighters · players only")
        );
        assert!(
            create
                .outcome(host, 503, "{}")
                .unwrap_err()
                .contains("try again")
        );
        assert_eq!(
            create
                .outcome(
                    host,
                    400,
                    r#"{"error":"proving-cell takes 2 to 6 fighters"}"#
                )
                .unwrap_err(),
            "proving-cell takes 2 to 6 fighters"
        );

        let join = Ask::Join {
            code: "ab2c-d3ef".into(),
        };
        assert_eq!(
            join.request().unwrap(),
            ("GET", "/private/ab2cd3ef".to_owned())
        );
        assert!(!join.outcome(host, 200, room).unwrap().created);
        let full = r#"{"code":"ab2cd3ef","map":"proving-cell","slots":4,"people":4,"open":false}"#;
        assert_eq!(
            join.outcome(host, 200, full).unwrap_err(),
            "the private match AB2C-D3EF is full (4 of 4 slots held by people)"
        );
        assert!(
            join.outcome(host, 404, "{}")
                .unwrap_err()
                .starts_with("no private match has the code AB2C-D3EF")
        );
        assert!(
            join.outcome(host, 410, "{}")
                .unwrap_err()
                .contains("has closed")
        );
        let typo = Ask::Join {
            code: "hello".into(),
        };
        assert!(typo.request().unwrap_err().contains("is not a room code"));
    }
}
