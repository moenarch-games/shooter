//! Play Online's public host (shooter#156, Atlas D2.i156.1): the matches the deployed
//! `shooter-server` runs at [`PUBLIC_HOST`], read from its match list (`GET <host>/status`,
//! `shooter_server::status`: each match's map, slots and the people game-server counts in it),
//! and the one Play Online joins ([`choose`]). Nothing here is invented: a list that cannot be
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
    /// People holding a slot; bots fill the rest.
    pub people: usize,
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
            "Play Online · public match · {} · {} of {} slots held by people when joined",
            crate::menu::map_name(listed.map),
            listed.people,
            listed.slots
        )
    }
}

/// The match list's JSON (`{"version":1,"matches":[{"id","map","slots","people","open"}]}`).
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

/// The match Play Online joins among `listed`: an open one, the one with the most people first
/// (people play people), then the assembly works (the flagship arena), then by ID; none when no
/// match is open.
#[must_use]
pub fn choose(listed: &[Listed]) -> Option<&Listed> {
    listed
        .iter()
        .filter(|listed| listed.open && listed.people < usize::from(listed.slots))
        .min_by(|a, b| {
            b.people
                .cmp(&a.people)
                .then((a.map != MapId::AssemblyWorks).cmp(&(b.map != MapId::AssemblyWorks)))
                .then(a.id.cmp(&b.id))
        })
}

/// What the list at `host` leads Play Online to: the chosen match, else why there is none.
///
/// # Errors
///
/// If the list does not read or no match is open.
pub fn found(host: &str, json: &str) -> Result<Found, String> {
    let listed = parse(json)?;
    let chosen = choose(&listed).ok_or_else(|| {
        if listed.is_empty() {
            "the public host lists no matches".to_owned()
        } else {
            "every public match is full".to_owned()
        }
    })?;
    Ok(Found {
        url: format!("{host}/matches/{}", chosen.id),
        listed: chosen.clone(),
    })
}

/// A lookup of the public host's match list under way.
pub struct Lookup {
    #[cfg(not(target_arch = "wasm32"))]
    result: std::sync::mpsc::Receiver<Result<Found, String>>,
    #[cfg(target_arch = "wasm32")]
    result: std::rc::Rc<std::cell::RefCell<Option<Result<Found, String>>>>,
}

impl Lookup {
    /// Starts reading the list at `host` ([`host`]).
    #[must_use]
    pub fn start(host: String) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (sender, result) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let outcome =
                    native::get(&format!("{host}/status")).and_then(|json| found(&host, &json));
                let _ = sender.send(outcome);
            });
            Self { result }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let result = std::rc::Rc::new(std::cell::RefCell::new(None));
            let slot = std::rc::Rc::clone(&result);
            wasm_bindgen_futures::spawn_local(async move {
                let outcome = browser::get(&format!("{host}/status"))
                    .await
                    .and_then(|json| found(&host, &json));
                *slot.borrow_mut() = Some(outcome);
            });
            Self { result }
        }
    }

    /// The outcome, once it is in.
    pub fn poll(&mut self) -> Option<Result<Found, String>> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            match self.result.try_recv() {
                Ok(outcome) => Some(outcome),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    Some(Err("the lookup stopped".into()))
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.result.borrow_mut().take()
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::LOOKUP_TIMEOUT_MS;
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;
    use tokio_rustls::TlsConnector;
    use tokio_rustls::rustls::pki_types::ServerName;
    use tokio_rustls::rustls::{self, ClientConfig, RootCertStore};

    /// A list is far smaller than this.
    const MAX_RESPONSE_BYTES: u64 = 256 * 1024;

    /// The body of `url` (`https://host[:port]/path`), fetched on a runtime of its own.
    pub fn get(url: &str) -> Result<String, String> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())?;
        runtime.block_on(async {
            tokio::time::timeout(
                Duration::from_millis(u64::from(LOOKUP_TIMEOUT_MS)),
                fetch(url),
            )
            .await
            .map_err(|_| "the public host did not answer in time".to_owned())?
        })
    }

    async fn fetch(url: &str) -> Result<String, String> {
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
        let mut roots = RootCertStore::empty();
        for certificate in rustls_native_certs::load_native_certs().certs {
            let _ = roots.add(certificate);
        }
        let config =
            ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_safe_default_protocol_versions()
                .map_err(|error| error.to_string())?
                .with_root_certificates(roots)
                .with_no_client_auth();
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
            "GET {path} HTTP/1.1\r\nHost: {authority}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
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
            .ok_or("the public host sent no response")?;
        let status = head.lines().next().unwrap_or_default();
        if status.split(' ').nth(1) != Some("200") {
            return Err(format!("the public host answered {status:?}"));
        }
        Ok(body.to_owned())
    }
}

#[cfg(target_arch = "wasm32")]
mod browser {
    use super::LOOKUP_TIMEOUT_MS;
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    fn js(error: wasm_bindgen::JsValue) -> String {
        error.as_string().unwrap_or_else(|| format!("{error:?}"))
    }

    /// The body of `url`, by the page's `fetch`.
    pub async fn get(url: &str) -> Result<String, String> {
        let window = web_sys::window().ok_or("no window")?;
        let init = web_sys::RequestInit::new();
        init.set_signal(Some(&web_sys::AbortSignal::timeout_with_u32(
            LOOKUP_TIMEOUT_MS,
        )));
        let response: web_sys::Response =
            JsFuture::from(window.fetch_with_str_and_init(url, &init))
                .await
                .map_err(|error| format!("cannot reach the public host ({})", js(error)))?
                .dyn_into()
                .map_err(|_| "not a response".to_owned())?;
        if !response.ok() {
            return Err(format!(
                "the public host answered HTTP {}",
                response.status()
            ));
        }
        let text = JsFuture::from(response.text().map_err(js)?)
            .await
            .map_err(js)?;
        text.as_string()
            .ok_or_else(|| "the match list is not text".to_owned())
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
        assert_eq!(choose(&empty).unwrap().id, "works", "nobody anywhere");
        let mut populated = empty.clone();
        populated[2].people = 1;
        assert_eq!(choose(&populated).unwrap().id, "dock", "people play people");
        populated[0].people = 3;
        assert_eq!(choose(&populated).unwrap().id, "cell", "the most people");
        populated[0] = listed("cell", MapId::ProvingCell, 6, 6);
        assert_eq!(
            choose(&populated).unwrap().id,
            "dock",
            "a full match is passed over"
        );
        let mut closed = empty.clone();
        closed[1].open = false;
        assert_eq!(choose(&closed).unwrap().id, "cell", "then by ID");
        let all_full = [listed("cell", MapId::ProvingCell, 6, 6)];
        assert_eq!(choose(&all_full), None);
    }

    #[test]
    fn reads_the_hosts_list_and_joins_the_chosen_match() {
        // As `shooter_server::status::Listing::json` writes it.
        let json = r#"{"version":1,"matches":[
            {"id":"cell","map":"proving-cell","mode":"deathmatch","slots":6,"people":0,"open":true},
            {"id":"works","map":"assembly-works","mode":"deathmatch","slots":12,"people":0,"open":true},
            {"id":"zone","map":"drydock","mode":"control-point","slots":12,"people":4,"open":true},
            {"id":"next","map":"some-future-map","mode":"deathmatch","slots":12,"people":9,"open":true}]}"#;
        let chosen = found("https://example.test:4433/shooter", json).unwrap();
        assert_eq!(
            chosen.url,
            "https://example.test:4433/shooter/matches/works"
        );
        assert_eq!(chosen.listed.map, MapId::AssemblyWorks);
        assert_eq!(
            found("h", r#"{"version":1,"matches":[]}"#).unwrap_err(),
            "the public host lists no matches"
        );
        assert!(found("h", "<html>").is_err());
    }
}
