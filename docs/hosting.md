# Hosting the deathmatch

`shooter-server` is the whole host: game-server's WebTransport listener with one deathmatch per
match ID, each on the map the host chose for it (clients follow the map its snapshots name). It needs no database and keeps no state across restarts (a restart starts fresh
rounds full of bots).

## Locally

`scripts/dev.sh [clients]` makes a 14-day ECDSA development certificate in `target/dev-host/`,
starts the host on UDP 4433 and opens native clients that trust that certificate by its hash.
`scripts/dev.sh web` starts the same host, builds the browser client and serves it on
`http://localhost:8080`, printing the page URL with `?connect=…&certHash=…` (the browser trusts
the development certificate by that SHA-256, through WebTransport's `serverCertificateHashes`).

## Configuration

| Variable | Default | |
| --- | --- | --- |
| `SHOOTER_PORT` | 4433 | UDP port of the WebTransport listener |
| `SHOOTER_CERT_PEM`, `SHOOTER_KEY_PEM` | `cert.pem`, `key.pem` | TLS identity (a publicly trusted certificate in production) |
| `SHOOTER_MATCH_IDS` | `dm` | comma-separated matches; each is one deathmatch seeded from its ID: `<id>` plays the default map (`greybox-yard`), `<id>=<map>` a catalogued map (`shooter_sim::maps`: `greybox-yard`, `assembly-works`, `proving-cell`, `drydock`, `greybox`); either may end in `:<slots>` (default 12, e.g. `duel=proving-cell:2`), at most one per spawn point of the map (`MapId::max_slots`: the greybox yard 14, the assembly works 14, the proving cell 12, the drydock 14, the greybox 13). An unknown map or a slot count out of range stops the host at startup |
| `SHOOTER_ROUTE_PREFIX` | `/shooter` | a match is at `https://<host>:<port><prefix>/matches/<id>` |
| `SHOOTER_ALLOWED_ORIGINS` | unset | browser origins allowed to connect (e.g. `https://moenarch-games.github.io`); unset admits any client. It only gates sessions that send an Origin (browsers always do), so native clients, which send none, are always admitted |

| `SHOOTER_STATUS_PORT` | `SHOOTER_PORT` | TCP port of the match list: HTTPS with the same certificate at `https://<host>:<port><prefix>/status` (`shooter_server::status`, below); `0` serves none |
| `SHOOTER_HANDLING`, `SHOOTER_MODE` | `simulation`, `deathmatch` | every match's handling preset and mode (`shooter-server`'s doc) |

## The match list

Beside its WebTransport listener on UDP, the host answers `GET <prefix>/status` over HTTPS on
the TCP port of the same number (shooter#156), readable from any page
(`Access-Control-Allow-Origin: *`; it is public and read-only):

```json
{"version":1,"matches":[{"id":"assembly-works","map":"assembly-works","mode":"deathmatch","slots":12,"people":1,"open":true}]}
```

`people` is game-server's count of slots people hold in the match (connected, or lost and
within the reconnect grace; bots hold the rest), and `open` says it admits people and has a slot
left. Nothing else is counted or invented.

## Play Online

The menu's Play Online (`shooter_client::public`, Atlas D2.i156.1) reads the match list of the
public host `https://moenarch.com:4433/shooter` and joins `…/matches/<id>` of the open match
with the most people, else the assembly works, else by ID (natively over tokio-rustls trusting
the system's roots, in the browser with `fetch`; the WebTransport session needs no certificate
hash, the certificate is publicly trusted). If the list cannot be read, no match is open, or the
session ends or is never admitted, the menu says why and offers **Play Offline**, the in-process
bot match labelled as not online. A lost session resumes its slot as any hosted one does.
`SHOOTER_PUBLIC_HOST` (natively) or `?publicHost=` (in the browser) points Play Online at another
publicly trusted host for checks. The developer connection (Settings → Advanced, `--connect`,
`?connect=`) still joins any match by its URL.

## The public host (deployed)

Since 2026-12-08 (shooter#156, owner decision on the issue) the public matches run on the shared
Hetzner host behind moenarch.com, deployed by moenarch.com's `deploy/` like its other native
services (its `README.md` has the details):

- **Matches:** `proving-cell` (the proving cell, 6 slots), `assembly-works` (12) and `drydock`
  (12), at `https://moenarch.com:4433/shooter/matches/<id>`; bots fill every slot nobody holds.
  The list is at `https://moenarch.com:4433/shooter/status`.
- **Unit:** `shooter-server.service` (a systemd `DynamicUser`, no state) runs
  `/opt/moenarch/shooter/current/shooter-server` with `/etc/moenarch/shooter-server.env`
  (`SHOOTER_MATCH_IDS` as above, `SHOOTER_ALLOWED_ORIGINS=https://moenarch-games.github.io`). The
  host's 4 GB and two vCPUs are shared with the production websites, Dokploy and PostgreSQL, so
  the unit is capped: `MemoryMax=512M`, `MemorySwapMax=0`, `CPUQuota=80%`, `CPUWeight=50`. The
  three matches take about 12 MB and 28% of one core there.
- **TLS:** the moenarch.com Certbot certificate, read by `LoadCredential=` at start; Certbot's
  `shooter-tls` deploy hook restarts the unit after a renewal.
- **Firewall:** ufw allows `4433/udp` (WebTransport) and `4433/tcp` (the match list); Scrabble
  keeps UDP 443.
- **Never build or test on that host.** The binary is built on a workstation in the
  `rust:1-bookworm` image (older glibc than the host's) and copied.

To redeploy a new revision: set `SHOOTER_REV` in moenarch.com's `deploy/versions.env` to the
shooter commit, merge, and run `deploy/deploy.sh` from a clean checkout of moenarch.com's `main`
(it builds what the host lacks, installs it under `/opt/moenarch/shooter/<rev>`, applies the
match list's `SHOOTER_MATCH_IDS`, restarts the unit and then checks from the workstation that the
list names every match and each admits a WebTransport session). Rolling back is pointing
`/opt/moenarch/shooter/current` at an installed revision and restarting `shooter-server`.

Native players need nothing but Play Online; `shooter-client --connect
https://moenarch.com:4433/shooter/matches/assembly-works` (no `--cert`) still joins a match
directly. They are admitted although `SHOOTER_ALLOWED_ORIGINS` is set: the allowlist applies only
to sessions carrying an Origin header, which native clients don't send, so native and browser
players share the same match. Browser players open the Pages build and choose Play Online (or
`?connect=https://moenarch.com:4433/shooter/matches/<id>`, no `certHash`).
