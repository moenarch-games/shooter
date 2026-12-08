//! The public match list (shooter#156): which matches the host runs, on which map, and how many
//! people hold a slot in each, as game-server counts them ([`LiveMatchHost::statuses`]). Play
//! Online reads it to pick a match ([`Listing::json`]); nothing in it is invented.
//!
//! Served over HTTPS on the host's TCP port of the same number as its WebTransport (UDP) port,
//! with the same certificate, at `GET <prefix>/status` (`https://moenarch.com:4433/shooter/status`
//! on the public host), readable from any page (`Access-Control-Allow-Origin: *`: it is public
//! and read-only). One request per connection; anything else is a 404 or 405.

use crate::{DeathmatchHost, MatchSpec};
use game_server::{LiveMatchHost, MatchStatus};
use shooter_sim::{MapId, Mode};
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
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
    /// People holding a slot (connected, or lost and within the reconnect grace); bots fill
    /// the rest.
    pub people: usize,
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
                        open: !status.draining
                            && !status.frozen
                            && people < usize::from(spec.slots),
                    })
                })
                .collect(),
        )
    }

    /// As JSON: `{"version":1,"matches":[{"id","map","mode","slots","people","open"}]}` (match
    /// IDs are letters, digits, `-` and `_` only, so nothing needs escaping).
    #[must_use]
    pub fn json(&self) -> String {
        let matches: Vec<String> = self
            .0
            .iter()
            .map(|listed| {
                format!(
                    "{{\"id\":\"{}\",\"map\":\"{}\",\"mode\":\"{}\",\"slots\":{},\"people\":{},\"open\":{}}}",
                    listed.id,
                    listed.map.as_str(),
                    listed.mode.as_str(),
                    listed.slots,
                    listed.people,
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

/// Serves the listing of `specs` in `host` at `<prefix>/status` to every connection on
/// `listener`, over TLS by `tls`, until the task is dropped.
///
/// # Errors
///
/// If the listener fails.
pub async fn serve(
    listener: TcpListener,
    tls: TlsAcceptor,
    host: LiveMatchHost<DeathmatchHost>,
    specs: Vec<MatchSpec>,
    prefix: String,
) -> io::Result<()> {
    let specs = Arc::new(specs);
    let prefix = Arc::new(prefix);
    let connections = Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
    loop {
        let permit = Arc::clone(&connections)
            .acquire_owned()
            .await
            .map_err(io::Error::other)?;
        let (stream, _) = listener.accept().await?;
        let (tls, host, specs, prefix) = (
            tls.clone(),
            host.clone(),
            Arc::clone(&specs),
            Arc::clone(&prefix),
        );
        tokio::spawn(async move {
            let _permit = permit;
            let served = tokio::time::timeout(REQUEST_TIMEOUT, tls.accept(stream)).await;
            if let Ok(Ok(stream)) = served {
                let listing = async {
                    let statuses = host.statuses().await;
                    Listing::of(&specs, &statuses)
                };
                let _ = respond(stream, &prefix, listing).await;
            }
        });
    }
}

/// Reads one request from `stream` and answers it: the listing (made only when asked for) at
/// `<prefix>/status`, else an error.
///
/// # Errors
///
/// If the stream fails or the request does not arrive in time.
pub async fn respond<S>(
    mut stream: S,
    prefix: &str,
    listing: impl Future<Output = Listing>,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let head = tokio::time::timeout(REQUEST_TIMEOUT, read_head(&mut stream))
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
    let line = head.lines().next().unwrap_or_default();
    let mut parts = line.split(' ');
    let (method, target) = (
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or("/"),
    );
    let path = target.split('?').next().unwrap_or_default();
    let status_path = format!("{}/status", prefix.trim_end_matches('/'));
    let (status, body) = match (method, path == status_path) {
        ("GET", true) => ("200 OK", listing.await.json()),
        (_, true) => (
            "405 Method Not Allowed",
            "{\"error\":\"GET only\"}".to_owned(),
        ),
        _ => ("404 Not Found", "{\"error\":\"not found\"}".to_owned()),
    };
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nAllow: GET\r\nConnection: close\r\n\r\n{body}",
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
    use game_server::MatchId;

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
        ["cell=proving-cell:6", "works=assembly-works:12"]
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
             {\"id\":\"cell\",\"map\":\"proving-cell\",\"mode\":\"deathmatch\",\"slots\":6,\"people\":6,\"open\":false},\
             {\"id\":\"works\",\"map\":\"assembly-works\",\"mode\":\"deathmatch\",\"slots\":12,\"people\":2,\"open\":true}]}"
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

    async fn ask(request: &str) -> String {
        let (mut client, server) = tokio::io::duplex(64 * 1024);
        let served = tokio::spawn(async move {
            respond(server, "/shooter", async {
                Listing::of(&specs(), &[status("cell", 1, 6), status("works", 0, 12)])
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
            response.ends_with("\"people\":0,\"open\":true}]}"),
            "{response}"
        );
        let response = ask("GET /shooter/matches/dm HTTP/1.1\r\n\r\n").await;
        assert!(response.starts_with("HTTP/1.1 404"), "{response}");
        let response = ask("POST /shooter/status HTTP/1.1\r\n\r\n").await;
        assert!(response.starts_with("HTTP/1.1 405"), "{response}");
    }
}
