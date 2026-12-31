# Hosting the deathmatch

`shooter-server` is the whole host: game-server's WebTransport listener with one deathmatch per
match ID, each on the map the host chose for it (clients follow the map its snapshots name). It needs no database and keeps no state across restarts (a restart starts fresh
rounds).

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
| `SHOOTER_MATCH_IDS` | `dm` | comma-separated matches; each is one deathmatch seeded from its ID: `<id>` plays the default map (`greybox-yard`), `<id>=<map>` a catalogued map (`shooter_sim::maps`: `greybox-yard`, `assembly-works`, `proving-cell`, `drydock`, `greybox`), `<id>=rotation` another map every round (below); each may end in `:<slots>` (default 12, e.g. `duel=proving-cell:2`) and then in `+bots` for bots in the slots nobody holds (`crowd=assembly-works:12+bots`; without it only people play in the match). Slots: at most one per spawn point of the map (`MapId::max_slots`: the greybox yard 14, the assembly works 14, the proving cell 12, the drydock 14, the greybox 13). An unknown map or a slot count out of range stops the host at startup |
| `SHOOTER_ROUTE_PREFIX` | `/shooter` | a match is at `https://<host>:<port><prefix>/matches/<id>` |
| `SHOOTER_ALLOWED_ORIGINS` | unset | browser origins allowed to connect (e.g. `https://moenarch-games.github.io`); unset admits any client. It only gates sessions that send an Origin (browsers always do), so native clients, which send none, are always admitted |

| `SHOOTER_STATUS_PORT` | `SHOOTER_PORT` | TCP port of the match list: HTTPS with the same certificate at `https://<host>:<port><prefix>/status` (`shooter_server::status`, below); `0` serves none |
| `SHOOTER_PRIVATE_ROOMS` | 4 | private matches at once (below); `0`, or `SHOOTER_STATUS_PORT=0`, makes none |
| `SHOOTER_HANDLING`, `SHOOTER_MODE` | `simulation`, `deathmatch` | every match's handling preset and mode (`shooter-server`'s doc) |

## Map rotation

A match written `<id>=rotation` (`arena=rotation:12`) plays every round on another map, over and
over, in the order of `shooter_server::ROTATION`: the assembly works, the proving cell, the
terminal, the drydock, helix, split, the foundry, cargo. The next map comes with the next round,
after the scoreboard. Maps laid out for fewer people than are in the match at that moment
(`MapId::capacity`) are passed over; bots do not count. Everyone stays connected and keeps their slot, name and
robot; scores start again as in every round. The snapshots name the map, so the clients follow
without reconnecting, and the match list names the one being played.

## The match list

Beside its WebTransport listener on UDP, the host answers `GET <prefix>/status` over HTTPS on
the TCP port of the same number (shooter#156), readable from any page
(`Access-Control-Allow-Origin: *`; it is public and read-only):

```json
{"version":1,"matches":[{"id":"assembly-works","map":"assembly-works","mode":"deathmatch","slots":12,"people":1,"bots":false,"open":true}]}
```

`people` is game-server's count of slots people hold in the match (connected, or lost and
within the reconnect grace), `bots` whether bots fill the rest, and `open` says it admits people and has a slot
left. Nothing else is counted or invented.

## Private matches

The menu's Private Match (shooter#157, Atlas D2.i157.1) asks the same public host for a match of
its own, on the same HTTPS listener as the match list (`shooter_server::private`):

- `POST <prefix>/private?map=<map>&slots=<n>[&bots=1]` makes one on `proving-cell` (2 to 6 slots),
  `assembly-works` (4 to 12) or `drydock` (8 to 12): `201` with
  `{"code":"ab2cd3ef","map":"proving-cell","slots":4,"people":0,"bots":false,"open":true}`; `400` for another
  map or count, `403` for a page whose origin `SHOOTER_ALLOWED_ORIGINS` does not list, `503` when
  `SHOOTER_PRIVATE_ROOMS` rooms already run.
- `GET <prefix>/private/<code>` says how that room is (`open` is false once people hold every
  slot): `400` for text that is not a code, `404` for a code no room has (or had before a restart),
  `410` for one that has closed.
- The room's match is `<prefix>/matches/room-<code>`, a deathmatch with the host's handling, bots
  filling the slots nobody holds only when it was made with `bots=1`, on game-server's sessions and reconnect like every match. It is
  never in the match list.

A code is 8 symbols of `23456789abcdefghjkmnpqrstuvwxyz` (about 40 bits from the operating
system's random source), shown as `XXXX-XXXX` and typed in any case. It is the room's only
admission: anyone holding it (or the invitation link `https://moenarch-games.github.io/shooter/?room=XXXX-XXXX`,
natively `shooter-client --room XXXX-XXXX`) joins until the room is full. Whoever made it hosts it: the
answer to its creation also has a `"key"`, and
`POST <prefix>/private/<code>/balance?key=<key>&balance=<text>` changes the match's numbers from its next
tick (`403` for another key, `400` for a text that does not read). The text is
`shooter_sim::balance`'s, `rail_gun.damage:80,respawn:50` (percent of the shipped number; what it does
not name is as shipped), and creation takes one too (`&balance=`). Nobody else has a role. A room closes once no person has held a slot in it for 5 minutes (from its
creation too) or when the host restarts; codes are never reused.

Bounds on the shared host: at most `SHOOTER_PRIVATE_ROOMS` (4) rooms at once, each about as heavy
as a listed match (~1 ms a tick, ~12 MB), within the unit's `MemoryMax` and `CPUQuota`.

Locally: `scripts/dev.sh` serves private matches too; `SHOOTER_PUBLIC_HOST=https://localhost:4433/shooter
SHOOTER_PUBLIC_CERT=target/dev-host/cert.pem shooter-client` points the native client's Play Online
and Private Match at it (in the browser `?publicHost=`, with Chromium trusting the development
certificate by `--ignore-certificate-errors-spki-list`, as `scripts/menu-web.mjs` does with
`SHOOTER_MENU_SPKI`).

## Play Online

The menu's Play Online (`shooter_client::public`, Atlas D2.i156.1) reads the match list of the
public host `https://moenarch.com:4433/shooter` and joins `…/matches/<id>` of the open match
without bots (or, if the person chose them, with bots: a list from before `bots` counts as with)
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

- **Matches:** `arena` (12 slots, people only) and `arena-bots` (8 slots, bots in those nobody
  holds, for the menu's **With bots**), both on another map every round
  (`SHOOTER_MATCH_IDS=arena=rotation:12,arena-bots=rotation:8+bots`), at
  `https://moenarch.com:4433/shooter/matches/<id>`.
  The list is at `https://moenarch.com:4433/shooter/status`.
- **Private matches** (from the revision with shooter#157): up to 4 at once (the default
  `SHOOTER_PRIVATE_ROOMS`), made at `https://moenarch.com:4433/shooter/private`.
- **Unit:** `shooter-server.service` (a systemd `DynamicUser`, no state) runs
  `/opt/moenarch/shooter/current/shooter-server` with `/etc/moenarch/shooter-server.env`
  (`SHOOTER_MATCH_IDS` as above, `SHOOTER_ALLOWED_ORIGINS=https://moenarch-games.github.io`). The
  host's 4 GB and two vCPUs are shared with the production websites, Dokploy and PostgreSQL, so
  the unit is capped: `MemoryMax=512M`, `MemorySwapMax=0`, `CPUQuota=80%`, `CPUWeight=50`. The
  two matches take about 20 MB (measured on a workstation).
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
https://moenarch.com:4433/shooter/matches/arena` (no `--cert`) still joins a match
directly. They are admitted although `SHOOTER_ALLOWED_ORIGINS` is set: the allowlist applies only
to sessions carrying an Origin header, which native clients don't send, so native and browser
players share the same match. Browser players open the Pages build and choose Play Online (or
`?connect=https://moenarch.com:4433/shooter/matches/<id>`, no `certHash`).
