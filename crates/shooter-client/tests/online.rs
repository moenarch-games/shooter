//! The online path end to end on loopback: a game-server host with the deathmatch, and client
//! sessions (`game::online`) that connect over WebTransport, take slots from bots, move with
//! predicted movement, see each other in the snapshots and resume their slot after a lost
//! connection, and a hosted control-point match's state reaching them.
#![cfg(not(target_arch = "wasm32"))]

use game_server::{BrowserRoutePrefix, MatchHostServer, MatchHostWebTransportConfig};
use shooter_client::controls::Selection;
use shooter_client::game::Game;
use shooter_client::game::online::Online;
use shooter_sim::balance::Balance;
use shooter_sim::robot::{SKIRMISHER, STANDARD};
use shooter_sim::{Controller, Instance, Intent, MapId, Select, Weapon};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use wtransport::Identity;

/// A host on loopback serving its matches (`dm` unless [`Host::serving_all`]) until dropped.
struct Host {
    url: String,
    /// Where its matches are: `<matches>/<id>`.
    matches: String,
    cert: PathBuf,
    dir: PathBuf,
    stop: tokio::sync::mpsc::Sender<()>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// Its private rooms and the runtime serving them, when it has rooms.
    rooms: Option<(shooter_server::private::Rooms, tokio::runtime::Handle)>,
}

impl Host {
    /// `lane` keeps parallel tests on their own ports and files.
    fn start(lane: u16) -> Self {
        Self::serving(lane, "dm=greybox+bots".parse().unwrap())
    }

    /// A host on lane `lane` serving `spec` (its route ID must be `dm`).
    fn serving(lane: u16, spec: shooter_server::MatchSpec) -> Self {
        Self::serving_all(lane, vec![spec])
    }

    /// A host on lane `lane` serving every match in `specs` at once (`url` names the `dm` one).
    fn serving_all(lane: u16, specs: Vec<shooter_server::MatchSpec>) -> Self {
        Self::hosting(lane, specs, None, None)
    }

    /// A host on lane `lane` serving `specs`, and with `rooms` (how many, and after how long
    /// without people they close) its match list and private matches on the TCP port of the same
    /// number (shooter#157), as `shooter-server` serves them; swept every `sweep_every`, or only
    /// when the test sweeps ([`Host::rooms`]) without one.
    fn hosting(
        lane: u16,
        specs: Vec<shooter_server::MatchSpec>,
        rooms: Option<(usize, Duration)>,
        sweep_every: Option<Duration>,
    ) -> Self {
        let dir =
            std::env::temp_dir().join(format!("shooter-online-{}-{lane}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let identity = Identity::self_signed(["localhost", "127.0.0.1"]).unwrap();
        let (cert, key) = (dir.join("cert.pem"), dir.join("key.pem"));
        std::fs::write(&cert, identity.certificate_chain().as_slice()[0].to_pem()).unwrap();
        std::fs::write(&key, identity.private_key().to_secret_pem()).unwrap();
        let port = 4_600 + 2 * u16::try_from(std::process::id() % 400).unwrap() + lane;
        let config = MatchHostWebTransportConfig {
            port,
            bind_ip: None,
            certificate_pem: cert.clone(),
            private_key_pem: key,
            route_prefix: BrowserRoutePrefix::new("/shooter").unwrap(),
            allowed_origins: None,
            drain_grace: Duration::from_millis(100),
        };
        let (stop, requests) = tokio::sync::mpsc::channel(1);
        let identity = (cert.clone(), dir.join("key.pem"));
        let (rooms_tx, rooms_rx) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            let runtime = tokio::runtime::Runtime::new().unwrap();
            runtime.block_on(async {
                // A 5 s reconnect grace, on the greybox fixture: this checks networking, not a map.
                let extra = rooms.map_or(0, |(count, _)| count);
                let host = game_server::LiveMatchHost::new(
                    shooter_server::build_host_with_room(&specs, extra, 300).unwrap(),
                );
                let _tasks = rooms.map(|(count, idle)| {
                    use shooter_server::{private::Rooms, status};
                    let rooms = Rooms::new(
                        host.clone(),
                        count,
                        idle,
                        shooter_sim::handling::Handling::SIMULATION,
                        300,
                    );
                    let expiry = sweep_every.map(|every| tokio::spawn(rooms.clone().expire(every)));
                    rooms_tx
                        .send((rooms.clone(), tokio::runtime::Handle::current()))
                        .unwrap();
                    let tls = status::acceptor(&identity.0, &identity.1).unwrap();
                    let listener = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
                    listener.set_nonblocking(true).unwrap();
                    let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                    let service = status::Service {
                        host: host.clone(),
                        specs: specs.clone(),
                        prefix: "/shooter".into(),
                        rooms: Some(rooms),
                        origins: Vec::new(),
                    };
                    let listing = tokio::spawn(status::serve(listener, tls, service));
                    (expiry, listing)
                });
                MatchHostServer::new(host, config)
                    .shutdown(requests)
                    .serve()
                    .await
                    .unwrap();
            });
        });
        std::thread::sleep(Duration::from_millis(500));
        let matches = format!("https://localhost:{port}/shooter/matches");
        Self {
            url: format!("{matches}/dm"),
            matches,
            cert,
            dir,
            stop,
            thread: Some(thread),
            rooms: rooms.map(|_| rooms_rx.recv().unwrap()),
        }
    }

    /// Runs `with` on its private rooms on the host's runtime, as its sweeps do.
    fn rooms<F, R>(&self, with: impl FnOnce(shooter_server::private::Rooms) -> F) -> R
    where
        F: std::future::Future<Output = R>,
    {
        let (rooms, runtime) = self.rooms.as_ref().expect("a host with private rooms");
        runtime.block_on(with(rooms.clone()))
    }

    fn connect(&self, name: Option<&str>) -> Game {
        Self::joining(self.url.clone(), &self.cert, name)
    }

    /// A client joining the match `id` instead.
    fn connect_to(&self, id: &str) -> Game {
        Self::joining(format!("{}/{id}", self.matches), &self.cert, None)
    }

    fn joining(url: String, cert: &std::path::Path, name: Option<&str>) -> Game {
        Game::Online(Box::new(Online::connect(
            url,
            Some(cert.to_path_buf()),
            name,
        )))
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.stop.blocking_send(());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

const FORWARD: Intent = Intent {
    forward: 1,
    ..Intent::IDLE
};

const WALK_DISTANCE: f32 = 300.0;

fn walk_from_spawn(yaw: u16) -> Intent {
    // The north and east spawns face low walls less than three metres away.
    // Angle the walk 45 degrees so the same input clears cover from every spawn.
    Intent {
        yaw: yaw.wrapping_add(shooter_sim::trig::YAW_EIGHTH_TURN),
        ..FORWARD
    }
}

#[test]
fn all_greybox_spawns_allow_the_hosted_walk() {
    for point in MapId::Greybox.arena().spawn_points() {
        let mut arena = MapId::Greybox.arena();
        arena.spawn = point.feet;
        arena.spawn_yaw = point.yaw;
        let mut session = shooter_sim::Session::new(arena).unwrap();
        let start = session.local().center();
        let walked = (0..120).any(|_| {
            session.tick(walk_from_spawn(point.yaw)).unwrap();
            let at = session.local().center();
            (at[0] - start[0]).hypot(at[2] - start[2]) > WALK_DISTANCE
        });
        assert!(walked, "hosted walk blocked from {:?}", point.feet);
    }
}

#[test]
fn two_clients_play_a_hosted_deathmatch() {
    let host = Host::start(0);
    let (mut first, mut second) = (
        host.connect(Some("Ripley")).with_loadout(SKIRMISHER),
        host.connect(None),
    );
    // Generous for slower hosted runners: a timeout, not an assertion.
    let deadline = Instant::now() + Duration::from_secs(45);
    let mut start = None;
    let mut moved = 0.0f32;
    let mut spawn_yaw = None;
    while Instant::now() < deadline {
        if spawn_yaw.is_none()
            && let Some(slot) = first.local_slot()
        {
            spawn_yaw = first
                .snapshot()
                .and_then(|snapshot| snapshot.fighters.iter().find(|f| f.slot == slot))
                .map(|fighter| fighter.yaw);
        }
        first
            .tick(spawn_yaw.map_or(Intent::IDLE, walk_from_spawn))
            .unwrap();
        second.tick(Intent::IDLE).unwrap();
        if let Some(center) = first.local_center() {
            let origin = *start.get_or_insert(center);
            moved = moved.max((center[0] - origin[0]).hypot(center[2] - origin[2]));
        }
        let both = first.local_slot().is_some() && second.local_slot().is_some();
        // Eleven bots may have just killed the walker: wait until the second client draws it.
        let drawn = first
            .local_slot()
            .is_some_and(|walker| second.other_center(walker, 0.5).is_some());
        if both && drawn && moved > WALK_DISTANCE {
            break;
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    assert!(first.status().is_none(), "{:?}", first.status());
    // Both follow the host's map, which the snapshots name.
    assert_eq!(first.map(), Some(MapId::Greybox));
    assert_eq!(second.map(), Some(MapId::Greybox));
    let (a, b) = (first.local_slot().unwrap(), second.local_slot().unwrap());
    assert_ne!(a, b);
    assert!(
        moved > WALK_DISTANCE,
        "the first client walked {moved} units"
    );
    let snapshot = second.snapshot().unwrap();
    let humans = snapshot
        .fighters
        .iter()
        .filter(|fighter| matches!(fighter.controller, Controller::Human(_)))
        .count();
    assert_eq!(humans, 2);
    let walker = snapshot.slot(a).unwrap();
    assert!(walker.ack > 0);
    // The first client's name reached the host and everyone's snapshots.
    assert_eq!(snapshot.name(a), Some("Ripley"));
    assert_eq!(snapshot.name(b), None);
    // So did its loadout, validated, for its next life; the second asked for none.
    assert_eq!(walker.configured, SKIRMISHER);
    assert_eq!(snapshot.slot(b).unwrap().configured, STANDARD);
    // The second client draws the walker from its interpolation buffer.
    assert!(second.other_center(a, 0.5).is_some());
}

/// A connection lost mid-match (not closed) resumes at game-server's reconnect route: the HUD
/// shows "reconnecting", then the client is back in its own slot, predicting and moving again.
#[test]
fn a_lost_connection_rejoins_its_slot() {
    let host = Host::start(1);
    let mut game = host.connect(None);
    let play = |game: &mut Game, until: &dyn Fn(&Game) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline && !until(game) {
            game.tick(FORWARD).unwrap();
            std::thread::sleep(Duration::from_millis(16));
        }
    };
    play(&mut game, &|game| game.local_center().is_some());
    let slot = game.local_slot().expect("admitted");
    let Game::Online(online) = &game else {
        unreachable!()
    };
    let player = online.player_id().unwrap();
    assert_eq!(online.resumed(), 0);
    online.sever();

    let resumed = |game: &Game| match game {
        Game::Online(online) => online.resumed(),
        Game::Practice { .. } => 0,
    };
    play(&mut game, &|game| {
        resumed(game) == 1 && game.status().is_none() && game.local_center().is_some()
    });
    assert_eq!(resumed(&game), 1, "{:?}", game.status());
    assert!(game.status().is_none(), "{:?}", game.status());
    let Game::Online(online) = &game else {
        unreachable!()
    };
    assert_eq!(online.player_id(), Some(player));
    assert_eq!(game.local_slot(), Some(slot));
    let snapshot = game.snapshot().unwrap();
    assert_eq!(
        snapshot.slot(slot).unwrap().controller,
        Controller::Human(player)
    );
}

/// The weapon cycle goes through the host (shooter#92): two steps from the standard build's
/// rifle reach its shotgun (past the grapple) in the prediction at once and on the host, and a
/// switch to a weapon the robot does not carry, asked for as long as a step is, changes nothing
/// on either.
#[test]
fn the_weapon_cycle_goes_through_the_host() {
    let host = Host::start(2);
    let mut game = host.connect(None);
    let deadline = Instant::now() + Duration::from_secs(30);
    // Ticks `game` with `select` until the host shows `want` held (or `ticks` pass): whether it
    // did, and whether the fighter died meanwhile (a bot can end the life mid-check).
    let hold = |game: &mut Game, select: Option<Select>, want: Weapon, ticks: u32| {
        let deaths = |game: &Game| {
            let slot = game.local_slot()?;
            Some(game.snapshot()?.slot(slot)?.deaths)
        };
        let before = deaths(game);
        let mut shown = false;
        for _ in 0..ticks {
            game.tick(Intent {
                select,
                ..Intent::IDLE
            })
            .unwrap();
            let held = game
                .local_slot()
                .and_then(|slot| game.snapshot()?.slot(slot).map(|me| me.held.weapon));
            shown = held == Some(want);
            std::thread::sleep(Duration::from_millis(16));
        }
        (shown, deaths(game) == before)
    };
    let mut checked = false;
    while Instant::now() < deadline && !checked {
        game.tick(Intent::IDLE).unwrap();
        std::thread::sleep(Duration::from_millis(16));
        let Some((me, _)) = game.local_fighter() else {
            continue;
        };
        if me.arsenal.held.weapon != Weapon::EnergyRifle {
            continue;
        }
        // One notch down: rifle, shotgun (the grapple module is never in the cycle).
        let mut selection = Selection::default();

        let (held, armed) = (me.arsenal.held, me.instances());
        let select = selection.intent(None, 1, held, &armed);
        assert_eq!(select, Some(Instance::new(10, Weapon::Shotgun).into()));
        game.tick(Intent {
            select,
            ..Intent::IDLE
        })
        .unwrap();
        assert_eq!(
            game.local_fighter().map(|(me, _)| me.arsenal.held.weapon),
            Some(Weapon::Shotgun),
            "predicted at once"
        );
        let (shown, alive) = hold(&mut game, select, Weapon::Shotgun, Selection::ASK_TICKS);
        if !alive {
            continue;
        }
        assert!(shown, "the host took the switch");
        // The rail gun is not on the standard build: refused by the host, and the prediction
        // follows the host.
        let (shotgun, alive) = hold(
            &mut game,
            Some(Weapon::RailGun.into()),
            Weapon::Shotgun,
            Selection::ASK_TICKS,
        );
        if !alive {
            continue;
        }
        assert!(shotgun, "the host kept the shotgun");
        assert_eq!(
            game.local_fighter().map(|(me, _)| me.arsenal.held.weapon),
            Some(Weapon::Shotgun)
        );
        checked = true;
    }
    assert!(checked, "no life lasted the check");
}

/// The builder through a real host (shooter#57): a build readied before the match (before the
/// first tick connects) is the robot's first life; after a death, Edit Robot holds the respawn
/// however long it takes, a new build readied meanwhile is accepted by the host, and letting go
/// brings the robot back as it.
#[test]
fn the_builder_s_builds_reach_the_host_before_the_match_and_between_lives() {
    use shooter_sim::robot::{HEAVY, PYRO};
    let host = Host::start(3);
    let mut game = host.connect(None);
    game.configure(PYRO);
    let me = |game: &Game| {
        let slot = game.local_slot()?;
        game.snapshot()?.slot(slot).cloned()
    };
    let play = |game: &mut Game, intent: Intent, seconds: u64, until: &dyn Fn(&Game) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(seconds);
        while Instant::now() < deadline && !until(game) {
            game.tick(intent).unwrap();
            std::thread::sleep(Duration::from_millis(16));
        }
    };
    play(&mut game, Intent::IDLE, 20, &|game| {
        me(game).is_some_and(|me| me.configured == PYRO)
    });
    let first = me(&game).expect("admitted");
    // Configured before it played: the robot is that build at once, not after a death.
    assert_eq!(
        (first.build, first.configured),
        (PYRO, PYRO),
        "the first life"
    );
    assert_eq!(first.deaths, 0);

    // Eleven bots end an idle robot's life soon enough.
    play(&mut game, Intent::IDLE, 120, &|game| {
        me(game).is_some_and(|me| !me.alive)
    });
    assert!(!me(&game).unwrap().alive, "never killed");
    let editing = Intent {
        edit: true,
        ..Intent::IDLE
    };
    game.configure(HEAVY);
    play(&mut game, editing, 20, &|game| {
        me(game).is_some_and(|me| me.configured == HEAVY)
    });
    // Past the 10 s countdown, still in the builder.
    play(&mut game, editing, 12, &|_| false);
    let waiting = me(&game).unwrap();
    assert!(!waiting.alive, "the respawn waits for Ready");
    assert_eq!(waiting.configured, HEAVY);
    play(&mut game, Intent::IDLE, 20, &|game| {
        me(game).is_some_and(|me| me.alive)
    });
    assert_eq!(me(&game).unwrap().build, HEAVY);
}

/// A hosted control-point match on the assembly works (shooter#59): two clients take slots on
/// the teams their slots give, and both see the host's control point (zone, scores, holder) from
/// its snapshots, the same as the host's for the same tick.
#[test]
fn two_clients_see_a_hosted_control_point() {
    let spec = shooter_server::MatchSpec {
        mode: shooter_sim::Mode::ControlPoint,
        .."dm=assembly-works+bots".parse().unwrap()
    };
    let host = Host::serving(4, spec);
    let (mut first, mut second) = (host.connect(None), host.connect(None));
    let deadline = Instant::now() + Duration::from_secs(45);
    // Until the bots have scored for a while: the scores travel, not only the zone.
    let scored = |game: &Game| {
        game.snapshot()
            .and_then(|snapshot| snapshot.control)
            .is_some_and(|control| control.held[0] + control.held[1] > 0)
    };
    while Instant::now() < deadline {
        first.tick(Intent::IDLE).unwrap();
        second.tick(Intent::IDLE).unwrap();
        if first.local_slot().is_some() && second.local_slot().is_some() && scored(&first) {
            break;
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    assert!(first.status().is_none(), "{:?}", first.status());
    let (a, b) = (first.local_slot().unwrap(), second.local_slot().unwrap());
    let (one, two) = (first.snapshot().unwrap(), second.snapshot().unwrap());
    let (x, y) = (one.control.unwrap(), two.control.unwrap());
    let zone = shooter_sim::control::zone_of(Some(MapId::AssemblyWorks));
    assert_eq!((x.zone, y.zone), (zone, zone));
    assert!(scored(&first), "{x:?}");
    if one.tick == two.tick {
        assert_eq!(x, y);
    }
    // Teams alternate by slot: the first two people take slots 0 and 1 (in whichever order they
    // connect), one Blue and one Red.
    let mut teams = [a, b].map(shooter_sim::control::team_of);
    teams.sort_unstable();
    assert_eq!(teams, [0, 1], "slots {a} and {b}");
}

/// One host serving the three kit-built arenas at once, each at its capacity (shooter#63's
/// journey): a client joins each match, takes a slot from a bot, follows that match's map from
/// its snapshots and sees every slot it was given, the rest played by the host's bots.
#[test]
fn one_host_serves_the_three_kit_built_arenas() {
    let arenas = [
        ("cell", MapId::ProvingCell),
        ("works", MapId::AssemblyWorks),
        ("dock", MapId::Drydock),
    ];
    let specs = arenas
        .map(|(id, map)| {
            format!("{id}={}:{}+bots", map.as_str(), map.capacity().max)
                .parse()
                .unwrap()
        })
        .to_vec();
    let host = Host::serving_all(5, specs);
    let mut games = arenas.map(|(id, _)| host.connect_to(id));
    let deadline = Instant::now() + Duration::from_secs(45);
    while Instant::now() < deadline
        && !games
            .iter()
            .all(|game| game.local_center().is_some() && game.map().is_some())
    {
        for game in &mut games {
            game.tick(FORWARD).unwrap();
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    for (game, (id, map)) in games.iter().zip(arenas) {
        assert!(game.status().is_none(), "{id}: {:?}", game.status());
        assert_eq!(game.map(), Some(map), "{id}");
        let slot = game.local_slot().expect(id);
        let snapshot = game.snapshot().unwrap();
        assert_eq!(snapshot.map, Some(map), "{id}");
        assert_eq!(
            snapshot.fighters.len(),
            usize::from(map.capacity().max),
            "{id}"
        );
        assert!(matches!(
            snapshot.slot(slot).unwrap().controller,
            Controller::Human(_)
        ));
        let bots = snapshot
            .fighters
            .iter()
            .filter(|fighter| fighter.controller == Controller::Bot)
            .count();
        assert_eq!(bots, usize::from(map.capacity().max) - 1, "{id}");
    }
}

/// What the private-match host at `host` answers `ask` (shooter#157), as the menu's Private Match
/// asks it, trusting the test host's certificate.
fn ask_host(
    host: &str,
    cert: &std::path::Path,
    ask: &shooter_client::private::Ask,
) -> Result<shooter_client::private::Joining, String> {
    let (method, path) = ask.request()?;
    let (status, body) =
        shooter_client::public::native::request(method, &format!("{host}{path}"), Some(cert))?;
    ask.outcome(host, status, &body)
}

/// Private matches (shooter#157) through a real host: one is made on the arena and with the
/// slots asked for, a second is refused while the host's one room is taken, friends join with the
/// code, the room is full once people hold every slot, it never shows in the match list, a typo
/// or unknown code is refused, and once nobody has held a slot for the idle time it closes.
#[test]
fn a_private_match_is_made_joined_by_code_filled_and_closed() {
    use shooter_client::private::{ALPHABET, Ask, Hosting, display, normalise};
    use shooter_sim::balance::{General, Knob};
    assert_eq!(ALPHABET.as_bytes(), shooter_server::private::ALPHABET);
    let host = Host::hosting(
        6,
        vec!["dm=greybox:2".parse().unwrap()],
        Some((1, Duration::from_secs(1))),
        Some(Duration::from_millis(200)),
    );
    let base = host.matches.trim_end_matches("/matches").to_owned();
    let create = Ask::Create {
        map: MapId::ProvingCell,
        fighters: 2,
        bots: false,
        balance: Balance::STANDARD,
    };
    let made = ask_host(&base, &host.cert, &create).unwrap();
    assert!(made.created);
    assert_eq!((made.room.map, made.room.slots), (MapId::ProvingCell, 2));
    assert!(!made.room.bots, "none were asked for");
    let code = made.room.code.clone();
    assert_eq!(normalise(&code).as_deref(), Some(code.as_str()));
    assert_eq!(made.url, format!("{}/room-{code}", host.matches));
    assert!(
        ask_host(&base, &host.cert, &create)
            .unwrap_err()
            .contains("try again in a few minutes"),
        "one room at a time on this host"
    );
    let (status, listing) =
        shooter_client::public::native::request("GET", &format!("{base}/status"), Some(&host.cert))
            .unwrap();
    assert_eq!(status, 200);
    assert!(
        listing.contains("\"dm\"") && !listing.contains("room-"),
        "{listing}"
    );

    // A friend's code, typed as shown, leads to the same match; both play it.
    let join = Ask::Join {
        code: display(&code).to_lowercase(),
    };
    let found = ask_host(&base, &host.cert, &join).unwrap();
    assert!(!found.created);
    assert_eq!(found.url, made.url);
    let mut games = [&made.url, &found.url].map(|url| Host::joining(url.clone(), &host.cert, None));
    let deadline = Instant::now() + Duration::from_secs(45);
    // No bots hold the slots, so both people in it are all of it.
    while Instant::now() < deadline && !games.iter().all(|game| game.slots() == Some(2)) {
        for game in &mut games {
            game.tick(Intent::IDLE).unwrap();
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    for game in &games {
        assert!(game.status().is_none(), "{:?}", game.status());
        assert_eq!(game.map(), Some(MapId::ProvingCell));
        assert_eq!(game.snapshot().unwrap().fighters.len(), 2);
    }

    // Who made it changes its balance while it is played, for both; nobody else can.
    let knob = Knob::General(General::Respawn);
    assert_eq!(games[0].balance(), Some(Balance::STANDARD));
    assert!(Hosting::of(&found).is_none(), "a friend has no key");
    let hosting = Hosting::of(&made).expect("its maker has the key");
    let post =
        |url: &str| shooter_client::public::native::request("POST", url, Some(&host.cert)).unwrap();
    let tuned = Balance::STANDARD.with(knob, 50);
    assert_eq!(post(&hosting.url(tuned)).0, 200);
    let guess = hosting
        .url(Balance::STANDARD)
        .replace(made.key.as_deref().unwrap(), "guess");
    assert_eq!(post(&guess).0, 403);
    while Instant::now() < deadline && !games.iter().all(|game| game.balance() == Some(tuned)) {
        for game in &mut games {
            game.tick(Intent::IDLE).unwrap();
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    assert_eq!(games.each_ref().map(Game::balance), [Some(tuned); 2]);
    assert_eq!(
        ask_host(&base, &host.cert, &join).unwrap_err(),
        format!(
            "the private match {} is full (2 of 2 slots held by people)",
            display(&code)
        )
    );
    assert!(
        ask_host(
            &base,
            &host.cert,
            &Ask::Join {
                code: "nope".into()
            }
        )
        .unwrap_err()
        .contains("is not a room code")
    );
    let unknown = if code == "22222222" {
        "33333333"
    } else {
        "22222222"
    };
    assert!(
        ask_host(
            &base,
            &host.cert,
            &Ask::Join {
                code: unknown.into()
            }
        )
        .unwrap_err()
        .starts_with(&format!(
            "no private match has the code {}",
            display(unknown)
        ))
    );

    // Everyone leaves (closing their sessions): once the reconnect grace (5 s here) and the idle
    // time pass, it closes.
    drop(games);
    let deadline = Instant::now() + Duration::from_secs(45);
    let closed = loop {
        let outcome = ask_host(&base, &host.cert, &join);
        let closed = outcome
            .as_ref()
            .is_err_and(|reason| reason.contains("has closed"));
        if closed || Instant::now() > deadline {
            break outcome;
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    assert!(
        closed.as_ref().unwrap_err().contains("has closed"),
        "{closed:?}"
    );
    // Its room is free again.
    assert!(ask_host(&base, &host.cert, &create).is_ok());
}

/// Idle expiry racing a friend's join (shooter#239), through a real host whose sweeps the test
/// drives: a sweep finds the room empty past its idle time, a friend is admitted, then the sweep
/// retires what it found: the room stays and the friend keeps playing. Once everyone has left, a
/// sweep closes it, a join by code is refused, its route admits nobody, and its place is free.
#[test]
fn idle_expiry_never_retires_a_room_someone_joined_since_the_sweep_looked() {
    use shooter_client::private::Ask;
    let host = Host::hosting(
        8,
        vec!["dm=greybox:2".parse().unwrap()],
        Some((1, Duration::ZERO)),
        None,
    );
    let base = host.matches.trim_end_matches("/matches").to_owned();
    let create = Ask::Create {
        map: MapId::ProvingCell,
        fighters: 2,
        bots: false,
        balance: Balance::STANDARD,
    };
    let made = ask_host(&base, &host.cert, &create).unwrap();
    let code = made.room.code.clone();
    let join = Ask::Join { code: code.clone() };

    // The sweep looks: nobody, past the idle time (none here).
    let due = host.rooms(|rooms| async move { rooms.due(Instant::now()).await });
    assert_eq!(
        due.iter().map(|due| due.code.as_str()).collect::<Vec<_>>(),
        [code.as_str()]
    );
    // A friend is admitted before it retires the room.
    let mut game = Host::joining(made.url.clone(), &host.cert, None);
    let deadline = Instant::now() + Duration::from_secs(45);
    while Instant::now() < deadline && game.local_slot().is_none() {
        game.tick(Intent::IDLE).unwrap();
        std::thread::sleep(Duration::from_millis(16));
    }
    assert!(game.local_slot().is_some(), "{:?}", game.status());
    let closed = host.rooms(|rooms| async move { rooms.close_due(due).await });
    assert!(closed.is_empty(), "the admitted friend keeps the room");

    // The friend keeps playing: the match runs on, and the room is open with them in it.
    let from = game.snapshot().unwrap().tick;
    let deadline = Instant::now() + Duration::from_secs(45);
    while Instant::now() < deadline && game.snapshot().unwrap().tick < from + 60 {
        game.tick(FORWARD).unwrap();
        std::thread::sleep(Duration::from_millis(16));
    }
    assert!(game.snapshot().unwrap().tick >= from + 60);
    assert!(game.ended().is_none() && game.status().is_none());
    let found = ask_host(&base, &host.cert, &join).unwrap();
    assert_eq!((found.room.people, found.room.open), (1, true));
    assert!(
        host.rooms(|rooms| async move { rooms.due(Instant::now()).await })
            .is_empty(),
        "a held slot is never due"
    );

    // Everyone leaves: once the reconnect grace (5 s here) passes, a sweep closes it.
    drop(game);
    let deadline = Instant::now() + Duration::from_secs(45);
    let closed = loop {
        let closed = host.rooms(|rooms| async move { rooms.sweep(Instant::now()).await });
        if !closed.is_empty() || Instant::now() > deadline {
            break closed;
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    assert_eq!(closed, std::slice::from_ref(&code));
    assert!(
        ask_host(&base, &host.cert, &join)
            .unwrap_err()
            .contains("has closed")
    );
    let mut late = Host::joining(made.url.clone(), &host.cert, None);
    let deadline = Instant::now() + Duration::from_secs(45);
    while Instant::now() < deadline && late.ended().is_none() {
        let _ = late.tick(Intent::IDLE);
        std::thread::sleep(Duration::from_millis(16));
    }
    assert_eq!(late.ended().map(|(_, admitted)| admitted), Some(false));
    assert!(
        ask_host(&base, &host.cert, &create).is_ok(),
        "its place is free"
    );
}

/// Play Online against the deployed public host (shooter#156), over the network: its match list
/// reads, the match without bots it leads to admits this client into a slot of its own, on the map the list named, and a lost connection rejoins that slot. Needs the network
/// and the deployed host, so it runs only when asked:
/// `cargo test -p shooter-client --test online -- --ignored public_host`
/// (`SHOOTER_PUBLIC_HOST=https://host:port/<prefix>` points it at another publicly trusted host).
#[test]
#[ignore = "needs the network and the deployed public host"]
fn the_public_host_admits_play_online_and_resumes_a_lost_connection() {
    use shooter_client::public::{Lookup, host};
    let read = || {
        let mut lookup = Lookup::start(host(), false);
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if let Some(outcome) = lookup.poll() {
                break outcome.expect("the public host's match list");
            }
            assert!(Instant::now() < deadline, "no match list in time");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let found = read();
    println!("joining {} ({:?})", found.url, found.listed);
    let mut game = Game::Online(Box::new(Online::connect(
        found.url.clone(),
        None,
        Some("Probe"),
    )));
    let play = |game: &mut Game, until: &dyn Fn(&Game) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(30);
        while Instant::now() < deadline && !until(game) {
            game.tick(Intent::IDLE).unwrap();
            std::thread::sleep(Duration::from_millis(16));
        }
    };
    play(&mut game, &|game| game.local_center().is_some());
    let slot = game
        .local_slot()
        .unwrap_or_else(|| panic!("{:?}", game.status()));
    let snapshot = game.snapshot().unwrap();
    assert_eq!(
        snapshot.map,
        Some(found.listed.map),
        "the host's map is the listed one"
    );
    let people = snapshot
        .fighters
        .iter()
        .filter(|fighter| matches!(fighter.controller, Controller::Human(_)))
        .count();
    let bots = snapshot
        .fighters
        .iter()
        .filter(|fighter| matches!(fighter.controller, Controller::Bot))
        .count();
    println!(
        "{people} people, {bots} bots in {} slots",
        found.listed.slots
    );
    assert!(people >= 1 && people <= usize::from(found.listed.slots) && bots == 0);
    // The list counts this client now.
    let listed = read();
    if listed.listed.id == found.listed.id {
        assert!(listed.listed.people > found.listed.people);
    }

    let Game::Online(online) = &game else {
        unreachable!()
    };
    let player = online.player_id().unwrap();
    online.sever();
    let resumed = |game: &Game| match game {
        Game::Online(online) => online.resumed(),
        Game::Practice { .. } => 0,
    };
    play(&mut game, &|game| {
        resumed(game) == 1 && game.status().is_none() && game.local_center().is_some()
    });
    assert_eq!(resumed(&game), 1, "{:?}", game.status());
    let Game::Online(online) = &game else {
        unreachable!()
    };
    assert_eq!(online.player_id(), Some(player));
    assert_eq!(game.local_slot(), Some(slot));
}

#[test]
fn live_refit_moves_a_part_through_the_host_without_respawning() {
    use shooter_sim::{robot::PartId, salvage::Rebuild};
    let host = Host::start(7);
    let mut game = host.connect(None);
    let sensor = PartId(2);
    let at = STANDARD
        .candidate()
        .parts
        .into_iter()
        .find(|p| p.id == sensor.0)
        .unwrap()
        .mount
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(25);
    let mut dropped = None;
    let mut fitting = false;
    let mut order = None;
    while Instant::now() < deadline {
        game.tick(Intent {
            rebuild: order.take(),
            ..Intent::IDLE
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(16));
        let Some(slot) = game.local_slot() else {
            continue;
        };
        let Some(snapshot) = game.snapshot() else {
            continue;
        };
        let Some(me) = snapshot.slot(slot).filter(|f| f.alive) else {
            continue;
        };
        if let Some(item) = snapshot.salvage.iter().find(|s| {
            s.from == slot
                && s.kind == STANDARD.part(sensor).unwrap().kind
                && me.build.part(sensor).is_none()
        }) {
            dropped = Some(me.deaths);
            if let Some(i) = item.install {
                assert_eq!(i.slot, slot);
                assert_eq!(i.at, at);
                fitting = true;
            } else {
                assert_eq!(item.carrier, Some(slot));
                order = Some(Rebuild::Mount { item: item.id, at });
            }
        } else if dropped == Some(me.deaths)
            && me.build.parts().iter().any(|p| {
                p.kind == STANDARD.part(sensor).unwrap().kind
                    && p.mount == STANDARD.part(sensor).unwrap().mount
            })
        {
            assert!(fitting, "host skipped the installation");
            assert_eq!(me.configured, STANDARD);
            return;
        } else if me.build == STANDARD {
            order = Some(Rebuild::Store(sensor));
        }
    }
    panic!("host did not show both edits in the same life");
}

/// A client joining a match under way keeps its lifts on the host's clock, ahead of the last
/// snapshot only by the inputs the host has yet to answer. Its own clock would start at zero.
#[test]
fn a_late_client_keeps_the_hosts_lift_timetable() {
    let host = Host::serving(38, "dm=foundry".parse().unwrap());
    std::thread::sleep(Duration::from_secs(1));
    let mut game = host.connect(None);
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut kept = 0;
    while kept < 180 && Instant::now() < deadline {
        game.tick(Intent::IDLE).unwrap();
        if let (Some(snapshot), Some(machinery), Some(_)) =
            (game.snapshot(), game.machinery(), game.local_center())
        {
            let ahead = i64::from(machinery.clock) - i64::from(snapshot.tick);
            // At most the inputs a client keeps for the host to answer.
            assert!((0..=121).contains(&ahead), "{ahead} ticks off the host");
            assert!(kept > 0 || machinery.clock > 10, "started its own clock");
            kept += 1;
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    assert_eq!(game.map(), Some(MapId::Foundry));
    assert_eq!(kept, 180, "predicted {kept} ticks");
}
