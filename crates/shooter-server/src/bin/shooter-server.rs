//! Hosts deathmatches over WebTransport (game-server). Configured by environment:
//!
//! | Variable | Default | |
//! | --- | --- | --- |
//! | `SHOOTER_PORT` | 4433 | UDP port |
//! | `SHOOTER_CERT_PEM`, `SHOOTER_KEY_PEM` | `cert.pem`, `key.pem` | TLS identity |
//! | `SHOOTER_MATCH_IDS` | `dm` | comma-separated matches, one deathmatch each: `<id>` (on the greybox) or `<id>=<map>`, either with `:<slots>` (default 12, at most one per map spawn point) |
//! | `SHOOTER_ROUTE_PREFIX` | `/shooter` | matches are at `<prefix>/matches/<id>` |
//! | `SHOOTER_ALLOWED_ORIGINS` | none | comma-separated browser origins (unset: any client) |
//! | `SHOOTER_STATUS_PORT` | `SHOOTER_PORT` | TCP port of the public match list, HTTPS at `<prefix>/status` with the same certificate (`shooter_server::status`, shooter#156); `0`: none |
//! | `SHOOTER_HANDLING` | `simulation` | every match's handling preset: `arcade`, `assisted` or `simulation` (shooter#223) |
//! | `SHOOTER_MODE` | `deathmatch` | every match's mode: `deathmatch` or `control-point` (two teams of up to 6 contesting one zone, shooter#59) |
//!
//! `scripts/dev.sh` makes a development certificate and runs this with a native client.

use game_server::{
    BrowserOriginAllowlist, BrowserRoutePrefix, DEFAULT_RECONNECT_GRACE_TICKS, LiveMatchHost,
    MatchHostServer, MatchHostWebTransportConfig,
};
use shooter_server::{MatchSpec, build_host, status};
use shooter_sim::Mode;
use shooter_sim::handling::Preset;
use std::env;
use std::error::Error;
use std::path::PathBuf;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// Stops the match list with the host.
struct AbortOnDrop(JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn setting(name: &str, default: &str) -> String {
    env::var(name).unwrap_or_else(|_| default.to_owned())
}

fn list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let port: u16 = setting("SHOOTER_PORT", "4433").parse()?;
    let handling = setting("SHOOTER_HANDLING", "simulation");
    let handling = Preset::parse(&handling)
        .ok_or_else(|| format!("SHOOTER_HANDLING: {handling:?} is no handling preset"))?
        .handling();
    let mode = setting("SHOOTER_MODE", "deathmatch");
    let mode = Mode::parse(&mode).ok_or_else(|| format!("SHOOTER_MODE: {mode:?} is no mode"))?;
    let matches = list(&setting("SHOOTER_MATCH_IDS", "dm"))
        .iter()
        .map(|spec| {
            spec.parse::<MatchSpec>().map(|spec| MatchSpec {
                handling,
                mode,
                ..spec
            })
        })
        .collect::<Result<Vec<MatchSpec>, _>>()?;
    let prefix = setting("SHOOTER_ROUTE_PREFIX", "/shooter");
    let origins = list(&setting("SHOOTER_ALLOWED_ORIGINS", ""));
    let host = LiveMatchHost::new(build_host(&matches, DEFAULT_RECONNECT_GRACE_TICKS)?);
    let certificate = PathBuf::from(setting("SHOOTER_CERT_PEM", "cert.pem"));
    let key = PathBuf::from(setting("SHOOTER_KEY_PEM", "key.pem"));
    // The public match list (shooter#156) on the TCP port of the same number.
    let status_port: u16 = setting("SHOOTER_STATUS_PORT", &port.to_string()).parse()?;
    let _status = if status_port == 0 {
        None
    } else {
        let tls = status::acceptor(&certificate, &key)?;
        // Both IPv6 and IPv4 where the host has IPv6, else IPv4.
        let listener = match TcpListener::bind(("::", status_port)).await {
            Ok(listener) => listener,
            Err(_) => TcpListener::bind(("0.0.0.0", status_port)).await?,
        };
        println!("match list at https://localhost:{status_port}{prefix}/status");
        let serving = status::serve(listener, tls, host.clone(), matches.clone(), prefix.clone());
        Some(AbortOnDrop(tokio::spawn(async move {
            if let Err(error) = serving.await {
                eprintln!("the match list stopped: {error}");
            }
        })))
    };
    let config = MatchHostWebTransportConfig {
        port,
        bind_ip: None,
        certificate_pem: certificate,
        private_key_pem: key,
        route_prefix: BrowserRoutePrefix::new(prefix.clone())?,
        allowed_origins: if origins.is_empty() {
            None
        } else {
            Some(BrowserOriginAllowlist::new(origins)?)
        },
        drain_grace: Duration::from_millis(500),
    };
    for spec in &matches {
        println!(
            "deathmatch on {} with {} slots ({} players recommended) at https://localhost:{port}{prefix}/matches/{}",
            spec.map,
            spec.slots,
            spec.map.capacity(),
            spec.id
        );
    }
    let (shutdown, requests) = mpsc::channel(1);
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            let _ = shutdown.send(()).await;
        }
    });
    MatchHostServer::new(host, config)
        .shutdown(requests)
        .serve()
        .await?;
    Ok(())
}
