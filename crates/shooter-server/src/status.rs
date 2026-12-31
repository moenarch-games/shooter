//! The public match list (shooter#156): which matches the host runs, on which map, and how many
//! people hold a slot in each, as game-server counts them ([`LiveMatchHost::statuses`]). Play
//! Online reads it to pick a match ([`Listing::json`]); nothing in it is invented.
//!
//! Served over HTTPS on the host's TCP port of the same number as its WebTransport (UDP) port,
//! with the same certificate, at `GET <prefix>/status` (`https://moenarch.com:4433/shooter/status`
//! on the public host), readable from any page (`Access-Control-Allow-Origin: *`: it is public
//! and read-only). The same listener makes and looks up private rooms (shooter#157,
//! [`crate::private`]): `POST <prefix>/private?map=<map>&slots=<n>[&bots=1][&balance=<text>]`,
//! `POST <prefix>/private/<code>/balance?key=<key>&balance=<text>` and
//! `GET <prefix>/private/<code>`. One request per connection; anything else is a 404 or 405.

use crate::private::{RoomError, Rooms};
use crate::{DeathmatchHost, MatchSpec};
use game_server::{LiveMatchHost, MatchId, MatchStatus};
use shooter_sim::{MapId, Mode};
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::pki_types::pem::PemObject;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tokio_rustls::rustls::{self, ServerConfig};

/// The listing's format version.
pub const VERSION: u16 = 1;
/// A request's head may be at most this long.
const MAX_REQUEST_BYTES: usize = 4 * 1024;
/// A connection must send its request (and the TLS handshake finish) within this.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
/// At most this many connections are served at once; more wait for the listener.
const MAX_CONNECTIONS: usize = 64;

/// One match as listed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Listed {
    pub id: String,
    pub map: MapId,
    pub mode: Mode,
    pub slots: u8,
    /// People holding a slot (connected, or lost and within the reconnect grace).
    pub people: usize,
    /// Bots fill the slots nobody holds; else those are open.
    pub bots: bool,
    /// It admits people (not draining or frozen) and has a slot left.
    pub open: bool,
}

/// The host's matches as listed.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Listing(pub Vec<Listed>);

impl Listing {
    /// The listing of `specs` as game-server reports them (`statuses`); a spec game-server does
    /// not report is not listed.
    #[must_use]
    pub fn of(specs: &[MatchSpec], statuses: &[MatchStatus]) -> Self {
        Self(
            specs
                .iter()
                .filter_map(|spec| {
                    let status = statuses
                        .iter()
                        .find(|status| status.id.as_str() == spec.id)?;
                    let people = status.occupied_player_slots;
                    Some(Listed {
                        id: spec.id.clone(),
                        map: spec.map,
                        mode: spec.mode,
                        slots: spec.slots,
                        people,
                        bots: spec.bots,
                        open: !status.draining
                            && !status.frozen
                            && people < usize::from(spec.slots),
                    })
                })
                .collect(),
        )
    }

    /// As JSON: `{"version":1,"matches":[{"id","map","mode","slots","people","bots","open"}]}` (match
    /// IDs are letters, digits, `-` and `_` only, so nothing needs escaping).
    #[must_use]
    pub fn json(&self) -> String {
        let matches: Vec<String> = self
            .0
            .iter()
            .map(|listed| {
                format!(
                    "{{\"id\":\"{}\",\"map\":\"{}\",\"mode\":\"{}\",\"slots\":{},\"people\":{},\"bots\":{},\"open\":{}}}",
                    listed.id,
                    listed.map.as_str(),
                    listed.mode.as_str(),
                    listed.slots,
                    listed.people,
                    listed.bots,
                    listed.open
                )
            })
            .collect();
        format!(
            "{{\"version\":{VERSION},\"matches\":[{}]}}",
            matches.join(",")
        )
    }
}

/// The TLS identity in the PEM files at `certificate` (the chain) and `key`.
///
/// # Errors
///
/// If either does not read or parse.
pub fn acceptor(certificate: &Path, key: &Path) -> Result<TlsAcceptor, String> {
    let chain = CertificateDer::pem_file_iter(certificate)
        .and_then(Iterator::collect::<Result<Vec<_>, _>>)
        .map_err(|error| format!("{}: {error}", certificate.display()))?;
    let key =
        PrivateKeyDer::from_pem_file(key).map_err(|error| format!("{}: {error}", key.display()))?;
    let mut config =
        ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .map_err(|error| error.to_string())?
            .with_no_client_auth()
            .with_single_cert(chain, key)
            .map_err(|error| error.to_string())?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(TlsAcceptor::from(Arc::new(config)))
}

/// What the host's HTTPS listener serves: the match list of `specs` in `host`, and the private
/// rooms (shooter#157) when it makes them.
#[derive(Clone)]
pub struct Service {
    pub host: LiveMatchHost<DeathmatchHost>,
    pub specs: Vec<MatchSpec>,
    pub prefix: String,
    /// The private rooms, if the host makes them.
    pub rooms: Option<Rooms>,
    /// Browser origins allowed to create a private room (empty: any), like the host's sessions.
    pub origins: Vec<String>,
}

impl Service {
    /// The specs, those of rotating matches on the map they play now.
    async fn playing(&self) -> Vec<MatchSpec> {
        let mut specs = self.specs.clone();
        for spec in specs.iter_mut().filter(|spec| spec.rotates) {
            if let Ok(id) = MatchId::new(spec.id.clone())
                && let Ok(map) = self
                    .host
                    .inspect(&id, |runtime| runtime.simulation().map())
                    .await
            {
                spec.map = map;
            }
        }
        specs
    }
}

/// Serves `service` to every connection on `listener`, over TLS by `tls`, until the task is
/// dropped.
///
/// # Errors
///
/// If the listener fails.
pub async fn serve(listener: TcpListener, tls: TlsAcceptor, service: Service) -> io::Result<()> {
    let service = Arc::new(service);
    let connections = Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
    loop {
        let permit = Arc::clone(&connections)
            .acquire_owned()
            .await
            .map_err(io::Error::other)?;
        let (stream, _) = listener.accept().await?;
        let (tls, service) = (tls.clone(), Arc::clone(&service));
        tokio::spawn(async move {
            let _permit = permit;
            let served = tokio::time::timeout(REQUEST_TIMEOUT, tls.accept(stream)).await;
            if let Ok(Ok(stream)) = served {
                let _ = respond(stream, |request| async move {
                    let listing = async {
                        let statuses = service.host.statuses().await;
                        Listing::of(&service.playing().await, &statuses)
                    };
                    answer(
                        &service.prefix,
                        &request,
                        listing,
                        service.rooms.as_ref(),
                        &service.origins,
                    )
                    .await
                })
                .await;
            }
        });
    }
}

/// One request as read.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Request {
    pub method: String,
    /// The target's path, without its query.
    pub path: String,
    /// The query's `name=value` pairs (not percent-decoded: nothing asked for needs it).
    pub query: Vec<(String, String)>,
    /// The `Origin` header, if sent (browsers send one on a POST).
    pub origin: Option<String>,
}

impl Request {
    /// The request in `head` (its request line and headers).
    #[must_use]
    pub fn parse(head: &str) -> Self {
        let mut lines = head.lines();
        let mut parts = lines.next().unwrap_or_default().split(' ');
        let method = parts.next().unwrap_or_default().to_owned();
        let target = parts.next().unwrap_or("/");
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let query = query
            .split('&')
            .filter(|pair| !pair.is_empty())
            .map(|pair| {
                let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
                (name.to_owned(), value.to_owned())
            })
            .collect();
        let origin = lines
            .filter_map(|line| line.split_once(':'))
            .find(|(name, _)| name.trim().eq_ignore_ascii_case("origin"))
            .map(|(_, value)| value.trim().to_owned());
        Self {
            method,
            path: path.to_owned(),
            query,
            origin,
        }
    }

    fn query(&self, name: &str) -> &str {
        self.query
            .iter()
            .find(|(key, _)| key == name)
            .map_or("", |(_, value)| value.as_str())
    }
}

/// An answer: its status line's code and reason, and its JSON body.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Response {
    pub status: &'static str,
    pub body: String,
}

impl Response {
    fn error(status: &'static str, message: &str) -> Self {
        Self {
            status,
            body: format!("{{\"error\":{}}}", json_string(message)),
        }
    }
}

/// `text` as a JSON string.
fn json_string(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for character in text.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            character if character.is_control() => {
                quoted.push_str(&format!("\\u{:04x}", u32::from(character)));
            }
            character => quoted.push(character),
        }
    }
    quoted.push('"');
    quoted
}

/// The answer to `request`: the listing (made only when asked for) at `<prefix>/status`; with
/// `rooms`, a new private room at `POST <prefix>/private?map=<map>&slots=<n>[&bots=1]` (refused to a page
/// whose origin is not in `origins`, unless that is empty), a new balance for the holder of its key
/// at `POST <prefix>/private/<code>/balance?key=<key>&balance=<text>` and a room's state at
/// `GET <prefix>/private/<code>`; else an error.
pub async fn answer(
    prefix: &str,
    request: &Request,
    listing: impl Future<Output = Listing>,
    rooms: Option<&Rooms>,
    origins: &[String],
) -> Response {
    let prefix = prefix.trim_end_matches('/');
    let path = request.path.strip_prefix(prefix).unwrap_or_default();
    let method = request.method.as_str();
    let refused = |error: RoomError| {
        Response::error(
            match error {
                RoomError::Invalid(_) => "400 Bad Request",
                RoomError::AtCapacity => "503 Service Unavailable",
                RoomError::Unknown => "404 Not Found",
                RoomError::Closed => "410 Gone",
                RoomError::Forbidden => "403 Forbidden",
                RoomError::Host(_) => "500 Internal Server Error",
            },
            &error.to_string(),
        )
    };
    let room = |result: Result<crate::private::Room, RoomError>, created: bool| match result {
        Ok(room) => Response {
            status: if created { "201 Created" } else { "200 OK" },
            body: room.json(),
        },
        Err(error) => refused(error),
    };
    if let ("POST", Some(code), Some(rooms)) = (
        method,
        path.strip_prefix("/private/")
            .and_then(|rest| rest.strip_suffix("/balance")),
        rooms,
    ) {
        return match rooms.adjust(code, request.query("key"), request.query("balance")) {
            Ok(balance) => Response {
                status: "200 OK",
                body: format!("{{\"balance\":\"{}\"}}", balance.text()),
            },
            Err(error) => refused(error),
        };
    }
    match (method, path, rooms) {
        ("GET", "/status", _) => Response {
            status: "200 OK",
            body: listing.await.json(),
        },
        (_, "/status", _) => Response::error("405 Method Not Allowed", "GET only"),
        ("POST", "/private", Some(rooms)) => {
            let allowed = origins.is_empty()
                || request
                    .origin
                    .as_ref()
                    .is_none_or(|origin| origins.iter().any(|allowed| allowed == origin));
            if !allowed {
                return Response::error(
                    "403 Forbidden",
                    "this page may not create private matches",
                );
            }
            room(
                rooms
                    .create(
                        request.query("map"),
                        request.query("slots"),
                        request.query("bots") == "1",
                        request.query("balance"),
                        Instant::now(),
                    )
                    .await,
                true,
            )
        }
        (_, "/private", Some(_)) => Response::error("405 Method Not Allowed", "POST only"),
        ("GET", path, Some(rooms)) if path.starts_with("/private/") => {
            room(rooms.find(&path["/private/".len()..]).await, false)
        }
        _ => Response::error("404 Not Found", "not found"),
    }
}

/// Reads one request from `stream` and answers it with `answer`.
///
/// # Errors
///
/// If the stream fails or the request does not arrive in time.
pub async fn respond<S, F, A>(mut stream: S, answer: F) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
    F: FnOnce(Request) -> A,
    A: Future<Output = Response>,
{
    let head = tokio::time::timeout(REQUEST_TIMEOUT, read_head(&mut stream))
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
    let Response { status, body } = answer(Request::parse(&head)).await;
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nAllow: GET, POST\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await?;
    stream.shutdown().await
}

/// The request's head (up to its blank line), at most [`MAX_REQUEST_BYTES`].
async fn read_head<S: AsyncRead + Unpin>(stream: &mut S) -> io::Result<String> {
    let mut head = Vec::new();
    let mut buffer = [0_u8; 1024];
    while !head.windows(4).any(|window| window == b"\r\n\r\n") {
        let read = stream.read(&mut buffer).await?;
        if read == 0 {
            break;
        }
        head.extend_from_slice(&buffer[..read]);
        if head.len() > MAX_REQUEST_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "request head too long",
            ));
        }
    }
    Ok(String::from_utf8_lossy(&head).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(id: &str, occupied: usize, max: usize) -> MatchStatus {
        MatchStatus {
            id: MatchId::new(id).unwrap(),
            draining: false,
            frozen: false,
            current_tick: 0,
            active_players: occupied,
            occupied_player_slots: occupied,
            max_players: max,
        }
    }

    fn specs() -> Vec<MatchSpec> {
        ["cell=proving-cell:6", "works=assembly-works:12+bots"]
            .iter()
            .map(|spec| spec.parse().unwrap())
            .collect()
    }

    #[test]
    fn lists_each_match_with_the_people_game_server_counts() {
        let listing = Listing::of(&specs(), &[status("cell", 6, 6), status("works", 2, 12)]);
        assert_eq!(
            listing.json(),
            "{\"version\":1,\"matches\":[\
             {\"id\":\"cell\",\"map\":\"proving-cell\",\"mode\":\"deathmatch\",\"slots\":6,\"people\":6,\"bots\":false,\"open\":false},\
             {\"id\":\"works\",\"map\":\"assembly-works\",\"mode\":\"deathmatch\",\"slots\":12,\"people\":2,\"bots\":true,\"open\":true}]}"
        );
        let mut draining = status("works", 0, 12);
        draining.draining = true;
        let listing = Listing::of(&specs(), &[draining]);
        assert_eq!(
            listing.0.len(),
            1,
            "a match game-server does not report is left out"
        );
        assert!(!listing.0[0].open, "a draining match admits nobody");
    }

    /// A rotating match is listed on the map it plays now, whatever its spec says.
    #[tokio::test]
    async fn a_rotating_match_is_listed_on_its_map() {
        let mut specs: Vec<MatchSpec> = vec!["arena=rotation:4".parse().unwrap()];
        let host = LiveMatchHost::new(crate::build_host(&specs, 60).unwrap());
        specs[0].map = MapId::Cargo;
        let service = Service {
            host,
            specs,
            prefix: "/shooter".into(),
            rooms: None,
            origins: Vec::new(),
        };
        assert_eq!(service.playing().await[0].map, crate::ROTATION[0]);
    }

    async fn ask(request: &str) -> String {
        let (mut client, server) = tokio::io::duplex(64 * 1024);
        let served = tokio::spawn(async move {
            respond(server, |request| async move {
                answer(
                    "/shooter",
                    &request,
                    async {
                        Listing::of(&specs(), &[status("cell", 1, 6), status("works", 0, 12)])
                    },
                    None,
                    &[],
                )
                .await
            })
            .await
        });
        client.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).await.unwrap();
        served.await.unwrap().unwrap();
        response
    }

    #[tokio::test]
    async fn answers_the_status_route_only() {
        let response = ask("GET /shooter/status HTTP/1.1\r\nHost: x\r\n\r\n").await;
        assert!(response.starts_with("HTTP/1.1 200 OK\r\n"), "{response}");
        assert!(response.contains("Access-Control-Allow-Origin: *\r\n"));
        assert!(
            response.ends_with("\"people\":0,\"bots\":true,\"open\":true}]}"),
            "{response}"
        );
        let response = ask("GET /shooter/matches/dm HTTP/1.1\r\n\r\n").await;
        assert!(response.starts_with("HTTP/1.1 404"), "{response}");
        let response = ask("POST /shooter/status HTTP/1.1\r\n\r\n").await;
        assert!(response.starts_with("HTTP/1.1 405"), "{response}");
    }

    /// Private rooms (shooter#157) on a host that is not serving: requests are checked before
    /// anything is placed.
    fn rooms(capacity: usize) -> Rooms {
        let specs = vec!["dm=greybox:2".parse().unwrap()];
        let host = LiveMatchHost::new(crate::build_host_with_room(&specs, capacity, 60).unwrap());
        Rooms::new(
            host,
            capacity,
            crate::private::IDLE,
            shooter_sim::handling::Handling::SIMULATION,
            60,
        )
    }

    async fn ask_rooms(head: &str, rooms: Option<&Rooms>, origins: &[String]) -> Response {
        answer(
            "/shooter",
            &Request::parse(head),
            async { Listing::default() },
            rooms,
            origins,
        )
        .await
    }

    #[tokio::test]
    async fn private_rooms_refuse_what_they_cannot_make_or_find() {
        let four = rooms(4);
        let some = Some(&four);
        let refused = |response: Response, status: &str, says: &str| {
            assert_eq!(response.status, status, "{response:?}");
            assert!(response.body.contains(says), "{response:?}");
        };
        let create = "POST /shooter/private?map=proving-cell&slots=4 HTTP/1.1\r\nHost: x\r\n";
        refused(
            ask_rooms(
                "POST /shooter/private?map=greybox&slots=4 HTTP/1.1\r\n",
                some,
                &[],
            )
            .await,
            "400 Bad Request",
            "not an arena for private matches",
        );
        refused(
            ask_rooms(
                "POST /shooter/private?map=proving-cell&slots=9 HTTP/1.1\r\n",
                some,
                &[],
            )
            .await,
            "400 Bad Request",
            "proving-cell takes 2 to 6 fighters",
        );
        refused(
            ask_rooms(
                "POST /shooter/private?map=nowhere%22&slots=2 HTTP/1.1\r\n",
                some,
                &[],
            )
            .await,
            "400 Bad Request",
            "\\\"nowhere%22\\\" is not an arena",
        );
        let pages = vec!["https://moenarch-games.github.io".to_owned()];
        refused(
            ask_rooms(
                &format!("{create}Origin: https://elsewhere.example\r\n"),
                some,
                &pages,
            )
            .await,
            "403 Forbidden",
            "may not create",
        );
        // A page from the allowed origin, or a native client (no Origin), passes the gate: here
        // the host is not serving, so it cannot place the match.
        for head in [
            format!("{create}origin: https://moenarch-games.github.io\r\n"),
            create.to_owned(),
        ] {
            refused(
                ask_rooms(&head, some, &pages).await,
                "500 Internal Server Error",
                "could not make the match",
            );
        }
        assert!(four.codes().is_empty(), "a room not placed is not kept");
        refused(
            ask_rooms(create, Some(&rooms(0)), &[]).await,
            "503 Service Unavailable",
            "try again later",
        );
        refused(
            ask_rooms("GET /shooter/private/hello HTTP/1.1\r\n", some, &[]).await,
            "400 Bad Request",
            "is not a room code",
        );
        refused(
            ask_rooms("GET /shooter/private/AB2C-D3EF HTTP/1.1\r\n", some, &[]).await,
            "404 Not Found",
            "no private match has this code",
        );
        refused(
            ask_rooms(
                "POST /shooter/private?map=proving-cell&slots=4&balance=luck:200 HTTP/1.1\r\n",
                some,
                &[],
            )
            .await,
            "400 Bad Request",
            "is not a balance number",
        );
        refused(
            ask_rooms(
                "POST /shooter/private/AB2C-D3EF/balance?key=x&balance= HTTP/1.1\r\n",
                some,
                &[],
            )
            .await,
            "404 Not Found",
            "no private match has this code",
        );
        refused(
            ask_rooms("GET /shooter/private HTTP/1.1\r\n", some, &[]).await,
            "405 Method Not Allowed",
            "POST only",
        );
        refused(
            ask_rooms(create, None, &[]).await,
            "404 Not Found",
            "not found",
        );
    }
}
