//! Play Online's public host (shooter#156, Atlas D2.i156.1): the matches the deployed
//! `shooter-server` runs at [`PUBLIC_HOST`], read from its match list (`GET <host>/status`,
//! `shooter_server::status`: each match's map, slots, the people game-server counts in it and whether bots fill the rest),
//! and the one Play Online joins ([`choose`]): one with people only, or with bots, as the person
//! chose. Nothing here is invented: a list that cannot be
//! read is a failure the menu reports, offering an offline bot match instead.
//!
//! The list is fetched over HTTPS from the host's TCP port (natively with tokio-rustls on a thread
//! of its own, trusting the system's roots like the WebTransport connection; in the browser with
//! the page's `fetch`). `SHOOTER_PUBLIC_HOST` (natively) or `?publicHost=` (in the browser) points
//! Play Online at another host, for checks.

use shooter_sim::MapId;

/// The public host's match prefix: matches at `<host>/matches/<id>`, the list at `<host>/status`.
pub const PUBLIC_HOST: &str = "https://moenarch.com:4433/shooter";

/// How long the match list may take to arrive.
pub const LOOKUP_TIMEOUT_MS: u32 = 8_000;

/// The public host Play Online asks: [`PUBLIC_HOST`] unless overridden for a check.
#[must_use]
pub fn host() -> String {
    #[cfg(target_arch = "wasm32")]
    let configured = crate::web::query("publicHost");
    #[cfg(not(target_arch = "wasm32"))]
    let configured = std::env::var("SHOOTER_PUBLIC_HOST")
        .ok()
        .filter(|host| !host.is_empty());
    configured
        .map(|host| host.trim_end_matches('/').to_owned())
        .unwrap_or_else(|| PUBLIC_HOST.to_owned())
}

/// One match on the public host's list.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Listed {
    pub id: String,
    pub map: MapId,
    pub slots: u8,
    /// People holding a slot.
    pub people: usize,
    /// Bots fill the slots nobody holds; else those are open.
    pub bots: bool,
    /// It admits people and has a slot left.
    pub open: bool,
}

/// The match Play Online joins: where, and what the list said of it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Found {
    pub url: String,
    pub listed: Listed,
}

impl Found {
    /// What the match is, for its label.
    #[must_use]
    pub fn label(&self) -> String {
        let listed = &self.listed;
        format!(
            "Play Online · public match · {} · {} · {} of {} slots held by people when joined",
            crate::menu::map_name(listed.map),
            crate::menu::opponents(listed.bots),
            listed.people,
            listed.slots
        )
    }
}

/// The match list's JSON (`{"version":1,"matches":[{"id","map","slots","people","bots","open"}]}`).
/// A host from before the `bots` field fills every match with them.
/// Matches on maps this client does not know, or in another mode than deathmatch, are left out.
///
/// # Errors
///
/// If it is not such a list.
pub fn parse(json: &str) -> Result<Vec<Listed>, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|error| format!("unreadable match list: {error}"))?;
    let matches = value
        .get("matches")
        .and_then(serde_json::Value::as_array)
        .ok_or("the match list has no matches")?;
    Ok(matches
        .iter()
        .filter_map(|entry| {
            if entry
                .get("mode")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|mode| mode != shooter_sim::Mode::Deathmatch.as_str())
            {
                return None;
            }
            Some(Listed {
                id: entry.get("id")?.as_str()?.to_owned(),
                map: entry.get("map")?.as_str()?.parse().ok()?,
                slots: u8::try_from(entry.get("slots")?.as_u64()?).ok()?,
                people: usize::try_from(entry.get("people")?.as_u64()?).ok()?,
                bots: entry
                    .get("bots")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(true),
                open: entry.get("open")?.as_bool()?,
            })
        })
        .filter(|listed| {
            !listed.id.is_empty()
                && listed
                    .id
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric() || "-_".contains(character))
        })
        .collect())
}

/// The match Play Online joins among `listed`: an open one with `bots` or without them, the one with the most people first
/// (people play people), then the assembly works (the flagship arena), then by ID; none when no
/// match is open.
#[must_use]
pub fn choose(listed: &[Listed], bots: bool) -> Option<&Listed> {
    listed
        .iter()
        .filter(|listed| {
            listed.bots == bots && listed.open && listed.people < usize::from(listed.slots)
        })
        .min_by(|a, b| {
            b.people
                .cmp(&a.people)
                .then((a.map != MapId::AssemblyWorks).cmp(&(b.map != MapId::AssemblyWorks)))
                .then(a.id.cmp(&b.id))
        })
}

/// What the list at `host` leads Play Online to: the chosen match, with `bots` or without, else why there is none.
///
/// # Errors
///
/// If the list does not read or no match is open.
pub fn found(host: &str, json: &str, bots: bool) -> Result<Found, String> {
    let listed = parse(json)?;
    let chosen = choose(&listed, bots).ok_or_else(|| {
        if listed.is_empty() {
            "the public host lists no matches".to_owned()
        } else if listed.iter().all(|listed| listed.bots != bots) {
            format!(
                "the public host has no match {} bots",
                if bots { "with" } else { "without" }
            )
        } else {
            "every public match is full".to_owned()
        }
    })?;
    Ok(Found {
        url: format!("{host}/matches/{}", chosen.id),
        listed: chosen.clone(),
    })
}

/// A request to the public host under way (on a thread of its own natively, a task of the page's
/// in the browser): its outcome, once in.
pub struct Pending<T> {
    #[cfg(not(target_arch = "wasm32"))]
    result: std::sync::mpsc::Receiver<Result<T, String>>,
    #[cfg(target_arch = "wasm32")]
    result: std::rc::Rc<std::cell::RefCell<Option<Result<T, String>>>>,
}

impl<T: 'static> Pending<T> {
    /// Runs `work` on a thread of its own.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn spawn(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Self
    where
        T: Send,
    {
        let (sender, result) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(work());
        });
        Self { result }
    }

    /// Runs `work` as a task of the page's.
    #[cfg(target_arch = "wasm32")]
    pub fn spawn(work: impl Future<Output = Result<T, String>> + 'static) -> Self {
        let result = std::rc::Rc::new(std::cell::RefCell::new(None));
        let slot = std::rc::Rc::clone(&result);
        wasm_bindgen_futures::spawn_local(async move {
            let outcome = work.await;
            *slot.borrow_mut() = Some(outcome);
        });
        Self { result }
    }

    /// The outcome, once it is in.
    pub fn poll(&mut self) -> Option<Result<T, String>> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            match self.result.try_recv() {
                Ok(outcome) => Some(outcome),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    Some(Err("the request stopped".into()))
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.result.borrow_mut().take()
        }
    }
}

/// A lookup of the public host's match list under way.
pub type Lookup = Pending<Found>;

impl Pending<Found> {
    /// Starts reading the list at `host` ([`host`]) for a match with `bots` or without them.
    #[must_use]
    pub fn start(host: String, bots: bool) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let trust = trust();
            Self::spawn(move || {
                let json = ok(native::request(
                    "GET",
                    &format!("{host}/status"),
                    trust.as_deref(),
                )?)?;
                found(&host, &json, bots)
            })
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self::spawn(async move {
                let json = ok(browser::request("GET", &format!("{host}/status")).await?)?;
                found(&host, &json, bots)
            })
        }
    }
}

/// A development host's certificate (a PEM file) the native client trusts besides the system's
/// roots when it talks to the public host: `SHOOTER_PUBLIC_CERT`, for local checks against a host
/// of one's own (`SHOOTER_PUBLIC_HOST`).
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn trust() -> Option<std::path::PathBuf> {
    std::env::var_os("SHOOTER_PUBLIC_CERT")
        .filter(|path| !path.is_empty())
        .map(std::path::PathBuf::from)
}

/// An answer's body if its status is 200, else the failure.
///
/// # Errors
///
/// If the status is another.
pub fn ok((status, body): (u16, String)) -> Result<String, String> {
    if status == 200 {
        Ok(body)
    } else {
        Err(format!("the public host answered HTTP {status}"))
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub mod native {
    use super::LOOKUP_TIMEOUT_MS;
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;
    use tokio_rustls::TlsConnector;
    use tokio_rustls::rustls::client::danger::{
        HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier,
    };
    use tokio_rustls::rustls::pki_types::pem::PemObject;
    use tokio_rustls::rustls::pki_types::{CertificateDer, ServerName, UnixTime};
    use tokio_rustls::rustls::{
        self, ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme,
    };

    /// An answer is far smaller than this.
    const MAX_RESPONSE_BYTES: u64 = 256 * 1024;

    /// The status and body of `method` (`GET` or `POST`, with no body) at `url`
    /// (`https://host[:port]/path[?query]`), on a runtime of its own; `trust` a development
    /// certificate (PEM) trusted besides the system's roots.
    ///
    /// # Errors
    ///
    /// If the host cannot be reached or answers nothing in time.
    pub fn request(method: &str, url: &str, trust: Option<&Path>) -> Result<(u16, String), String> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())?;
        runtime.block_on(async {
            tokio::time::timeout(
                Duration::from_millis(u64::from(LOOKUP_TIMEOUT_MS)),
                fetch(method, url, trust),
            )
            .await
            .map_err(|_| "the host did not answer in time".to_owned())?
        })
    }

    async fn fetch(method: &str, url: &str, trust: Option<&Path>) -> Result<(u16, String), String> {
        let rest = url
            .strip_prefix("https://")
            .ok_or_else(|| format!("{url} is not an https URL"))?;
        let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) => (
                host,
                port.parse::<u16>().map_err(|_| format!("{url}: no port"))?,
            ),
            None => (authority, 443),
        };
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let builder = ClientConfig::builder_with_provider(Arc::clone(&provider))
            .with_safe_default_protocol_versions()
            .map_err(|error| error.to_string())?;
        let config = match trust {
            // A development host: exactly its certificate, as the WebTransport session trusts it.
            Some(trust) => {
                let pinned = CertificateDer::pem_file_iter(trust)
                    .and_then(Iterator::collect::<Result<Vec<_>, _>>)
                    .map_err(|error| format!("{}: {error}", trust.display()))?;
                builder
                    .dangerous()
                    .with_custom_certificate_verifier(Arc::new(Pinned { pinned, provider }))
                    .with_no_client_auth()
            }
            None => {
                let mut roots = RootCertStore::empty();
                for certificate in rustls_native_certs::load_native_certs().certs {
                    let _ = roots.add(certificate);
                }
                builder.with_root_certificates(roots).with_no_client_auth()
            }
        };
        let name = ServerName::try_from(host.to_owned()).map_err(|error| error.to_string())?;
        let tcp = TcpStream::connect((host, port))
            .await
            .map_err(|error| format!("cannot reach {host}:{port}: {error}"))?;
        let mut tls = TlsConnector::from(Arc::new(config))
            .connect(name, tcp)
            .await
            .map_err(|error| format!("{host}:{port}: {error}"))?;
        let path = if path.is_empty() { "/" } else { path };
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: {authority}\r\nAccept: application/json\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        tls.write_all(request.as_bytes())
            .await
            .map_err(|error| error.to_string())?;
        let mut response = Vec::new();
        // A host that closes without TLS's close_notify still sent the whole response.
        let read = (&mut tls)
            .take(MAX_RESPONSE_BYTES)
            .read_to_end(&mut response)
            .await;
        if let Err(error) = read
            && response.is_empty()
        {
            return Err(error.to_string());
        }
        let response = String::from_utf8_lossy(&response);
        let (head, body) = response
            .split_once("\r\n\r\n")
            .ok_or("the host sent no response")?;
        let line = head.lines().next().unwrap_or_default();
        let status = line
            .split(' ')
            .nth(1)
            .and_then(|status| status.parse().ok())
            .ok_or_else(|| format!("the host answered {line:?}"))?;
        Ok((status, body.to_owned()))
    }

    /// Trusts exactly the `pinned` certificates (a development host's self-signed one, which
    /// webpki would refuse as a CA used as its own end entity), their signatures checked.
    #[derive(Debug)]
    struct Pinned {
        pinned: Vec<CertificateDer<'static>>,
        provider: Arc<rustls::crypto::CryptoProvider>,
    }

    impl ServerCertVerifier for Pinned {
        fn verify_server_cert(
            &self,
            end_entity: &CertificateDer<'_>,
            _intermediates: &[CertificateDer<'_>],
            _name: &ServerName<'_>,
            _ocsp: &[u8],
            _now: UnixTime,
        ) -> Result<ServerCertVerified, rustls::Error> {
            if self.pinned.iter().any(|pinned| pinned == end_entity) {
                Ok(ServerCertVerified::assertion())
            } else {
                Err(rustls::Error::InvalidCertificate(
                    rustls::CertificateError::UnknownIssuer,
                ))
            }
        }

        fn verify_tls12_signature(
            &self,
            message: &[u8],
            certificate: &CertificateDer<'_>,
            signature: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls12_signature(
                message,
                certificate,
                signature,
                &self.provider.signature_verification_algorithms,
            )
        }

        fn verify_tls13_signature(
            &self,
            message: &[u8],
            certificate: &CertificateDer<'_>,
            signature: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls13_signature(
                message,
                certificate,
                signature,
                &self.provider.signature_verification_algorithms,
            )
        }

        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            self.provider
                .signature_verification_algorithms
                .supported_schemes()
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub mod browser {
    use super::LOOKUP_TIMEOUT_MS;
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    fn js(error: wasm_bindgen::JsValue) -> String {
        error.as_string().unwrap_or_else(|| format!("{error:?}"))
    }

    /// The status and body of `method` (`GET` or `POST`, with no body) at `url`, by the page's
    /// `fetch` (a simple request: no preflight).
    ///
    /// # Errors
    ///
    /// If the host cannot be reached or answers nothing in time.
    pub async fn request(method: &str, url: &str) -> Result<(u16, String), String> {
        let window = web_sys::window().ok_or("no window")?;
        let init = web_sys::RequestInit::new();
        init.set_method(method);
        init.set_signal(Some(&web_sys::AbortSignal::timeout_with_u32(
            LOOKUP_TIMEOUT_MS,
        )));
        let response: web_sys::Response =
            JsFuture::from(window.fetch_with_str_and_init(url, &init))
                .await
                .map_err(|error| format!("cannot reach the host ({})", js(error)))?
                .dyn_into()
                .map_err(|_| "not a response".to_owned())?;
        let text = JsFuture::from(response.text().map_err(js)?)
            .await
            .map_err(js)?;
        let body = text
            .as_string()
            .ok_or_else(|| "the answer is not text".to_owned())?;
        Ok((response.status(), body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(id: &str, map: MapId, slots: u8, people: usize) -> Listed {
        Listed {
            id: id.into(),
            map,
            slots,
            people,
            bots: false,
            open: people < usize::from(slots),
        }
    }

    #[test]
    fn prefers_populated_matches_then_the_assembly_works() {
        let empty = [
            listed("cell", MapId::ProvingCell, 6, 0),
            listed("works", MapId::AssemblyWorks, 12, 0),
            listed("dock", MapId::Drydock, 12, 0),
        ];
        assert_eq!(
            choose(&empty, false).unwrap().id,
            "works",
            "nobody anywhere"
        );
        let mut populated = empty.clone();
        populated[2].people = 1;
        assert_eq!(
            choose(&populated, false).unwrap().id,
            "dock",
            "people play people"
        );
        populated[0].people = 3;
        assert_eq!(
            choose(&populated, false).unwrap().id,
            "cell",
            "the most people"
        );
        populated[0] = listed("cell", MapId::ProvingCell, 6, 6);
        assert_eq!(
            choose(&populated, false).unwrap().id,
            "dock",
            "a full match is passed over"
        );
        let mut closed = empty.clone();
        closed[1].open = false;
        assert_eq!(choose(&closed, false).unwrap().id, "cell", "then by ID");
        // Bots only for who asked for them, however many people play among them.
        let mut mixed = empty.clone();
        mixed[2].bots = true;
        mixed[2].people = 5;
        assert_eq!(choose(&mixed, false).unwrap().id, "works");
        assert_eq!(choose(&mixed, true).unwrap().id, "dock");
        assert_eq!(choose(&empty, true), None);
        let all_full = [listed("cell", MapId::ProvingCell, 6, 6)];
        assert_eq!(choose(&all_full, false), None);
    }

    #[test]
    fn reads_the_hosts_list_and_joins_the_chosen_match() {
        // As `shooter_server::status::Listing::json` writes it.
        let json = r#"{"version":1,"matches":[
            {"id":"cell","map":"proving-cell","mode":"deathmatch","slots":6,"people":0,"bots":true,"open":true},
            {"id":"works","map":"assembly-works","mode":"deathmatch","slots":12,"people":0,"bots":false,"open":true},
            {"id":"zone","map":"drydock","mode":"control-point","slots":12,"people":4,"open":true},
            {"id":"next","map":"some-future-map","mode":"deathmatch","slots":12,"people":9,"open":true}]}"#;
        let chosen = found("https://example.test:4433/shooter", json, false).unwrap();
        assert_eq!(
            chosen.url,
            "https://example.test:4433/shooter/matches/works"
        );
        assert_eq!(chosen.listed.map, MapId::AssemblyWorks);
        assert_eq!(
            found("https://example.test:4433/shooter", json, true)
                .unwrap()
                .listed
                .id,
            "cell"
        );
        assert_eq!(
            found("h", r#"{"version":1,"matches":[]}"#, false).unwrap_err(),
            "the public host lists no matches"
        );
        // A host from before matches without bots: all of its have them.
        let old = r#"{"version":1,"matches":[
            {"id":"cell","map":"proving-cell","mode":"deathmatch","slots":6,"people":0,"open":true}]}"#;
        assert_eq!(
            found("h", old, false).unwrap_err(),
            "the public host has no match without bots"
        );
        assert_eq!(found("h", old, true).unwrap().listed.id, "cell");
        assert!(found("h", "<html>", false).is_err());
    }
}
