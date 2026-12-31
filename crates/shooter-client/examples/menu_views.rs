//! The main menu (shooter#154) driven through the client's own app offscreen, with the kits, as a
//! person clicks it: the main page, Practice on each of its three arenas, Settings with the
//! developer connection, the Robot Workshop and back, Play Online failing to reach a public host,
//! saying so and offering Play Offline, its bot match and Leave back to the menu (with
//! `SHOOTER_MENU_PUBLIC=1` Play Online joins the deployed public host instead, shooter#156), a practice match with a chosen count, and the Workshop's active build (shooter#155):
//! a loadout put on the bench, saved under a name and made active with Done, an edit dropped with
//! Back, the client restarted on the same stores still playing it, a practice match with it and
//! nothing connecting, then every player preset made active from the
//! Workshop and played in a practice match (shooter#169), and Private Match (shooter#157: with no
//! host it says why; with `SHOOTER_MENU_PRIVATE_HOST` a room created, joined by invitation and
//! full, [`private_matches`]). Every step checks what the app then plays (map, fighters and build) and
//! writes the frame:
//!
//! ```text
//! scripts/fetch-robot-kit.sh
//! cargo run -p shooter-client --release --example menu_views -- [<directory>]
//! ```
//!
//! writes `01-menu.ppm`, `02-practice-proving-cell.ppm`, … into the directory (default
//! `target/menu-views`). It exits non-zero on the first step that does not do what it should.

use shooter_client::app::App;
use shooter_client::builder::saved::{self, MemoryBuilds, SavedBuilds};
use shooter_client::gpu::Gpu;
use shooter_client::prefs::{MemoryPrefs, PrefStore};
use shooter_sim::MapId;
use shooter_sim::robot::{INTERCEPTOR, LOADOUTS, RANGER, STALKER};
use std::rc::Rc;
use winit::keyboard::KeyCode;

/// The frame's size.
const SIZE: (u32, u32) = (1280, 720);

struct Run {
    app: App,
    out: std::path::PathBuf,
    shots: u32,
}

impl Run {
    /// `frames` frames of a 60th of a second.
    fn frames(&mut self, frames: u32) -> Result<(), String> {
        for _ in 0..frames {
            self.app.offscreen_frame(1.0 / 60.0)?;
        }
        Ok(())
    }

    fn shoot(&mut self, name: &str) -> Result<(), String> {
        self.shots += 1;
        let gpu = self.app.gpu().ok_or("no GPU")?;
        let (width, height, pixels) = gpu.read_frame()?;
        let path = self.out.join(format!("{:02}-{name}.ppm", self.shots));
        shooter_client::write_ppm(&path, width, height, &pixels)?;
        println!("{}", path.display());
        Ok(())
    }

    /// The menu's readout.
    fn menu(&self) -> Result<serde_json::Value, String> {
        let readout = self.app.menu_readout().ok_or("the menu is not open")?;
        serde_json::from_str(&readout).map_err(|error| error.to_string())
    }

    /// Clicks the menu item called `name`.
    fn click(&mut self, name: &str) -> Result<(), String> {
        let menu = self.menu()?;
        let at = menu["targets"]
            .as_array()
            .and_then(|targets| targets.iter().find(|target| target["name"] == name))
            .map(|target| &target["at"])
            .ok_or_else(|| format!("no {name} on the {} page", menu["screen"]))?;
        #[allow(clippy::cast_possible_truncation)]
        let (x, y) = (
            at[0].as_f64().unwrap_or_default() as f32,
            at[1].as_f64().unwrap_or_default() as f32,
        );
        self.app.click(x, y);
        self.frames(2)
    }

    /// Keep drawing until the requested pipelines are ready before capturing the view.
    fn graphics(&mut self, name: &str) -> Result<(), String> {
        self.click(name)?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while self.menu()?["graphicsPending"] == true {
            if std::time::Instant::now() >= deadline {
                return Err(format!("timed out preparing {name}"));
            }
            self.frames(1)?;
        }
        self.check(
            self.menu()?["graphics"] == name,
            &format!("{name} graphics applied"),
        )
    }

    /// The open builder's readout.
    fn bench(&self) -> Result<serde_json::Value, String> {
        let readout = self
            .app
            .workbench_readout()
            .ok_or("the builder is not open")?;
        serde_json::from_str(&readout).map_err(|error| error.to_string())
    }

    /// Clicks the builder's item called `name`.
    fn click_bench(&mut self, name: &str) -> Result<(), String> {
        let bench = self.bench()?;
        let at = bench["targets"]
            .as_array()
            .and_then(|targets| targets.iter().find(|target| target["name"] == name))
            .map(|target| &target["at"])
            .ok_or_else(|| format!("no {name} on the builder"))?;
        #[allow(clippy::cast_possible_truncation)]
        let (x, y) = (
            at[0].as_f64().unwrap_or_default() as f32,
            at[1].as_f64().unwrap_or_default() as f32,
        );
        self.app.click(x, y);
        self.frames(2)
    }

    /// Presses each key in turn.
    fn keys(&mut self, codes: &[KeyCode]) -> Result<(), String> {
        for code in codes {
            self.app.press(*code);
        }
        self.frames(2)
    }

    fn check(&self, condition: bool, what: &str) -> Result<(), String> {
        if condition {
            println!("ok: {what}");
            Ok(())
        } else {
            Err(format!("failed: {what}"))
        }
    }
}

/// Play Online's public host: the deployed one with `SHOOTER_MENU_PUBLIC`, else one nothing
/// answers at.
fn public(app: App) -> App {
    if std::env::var_os("SHOOTER_MENU_PUBLIC").is_some() {
        app
    } else {
        app.with_public_host("https://127.0.0.1:9/shooter".into())
    }
}

fn main() -> Result<(), String> {
    let out = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "target/menu-views".into()),
    );
    std::fs::create_dir_all(&out).map_err(|error| error.to_string())?;
    // The person's stores, in memory: the active build and saved builds outlive the app made
    // again on them (a restart), and nothing touches the machine's own.
    let prefs: Rc<dyn PrefStore> = Rc::new(MemoryPrefs::default());
    let builds: Rc<dyn SavedBuilds> = Rc::new(MemoryBuilds::default());
    let gpu = Gpu::offscreen(SIZE.0, SIZE.1)?;
    let mut run = Run {
        app: public(App::offscreen_with(
            None,
            gpu,
            prefs.clone(),
            builds.clone(),
        )),
        out,
        shots: 0,
    };
    run.frames(90)?;
    run.check(
        run.app.playing().is_none(),
        "the app opens on the menu, nothing playing",
    )?;
    run.check(run.menu()?["screen"] == "Main", "the main page shows")?;
    run.check(
        run.app.active() == (RANGER, ""),
        "a fresh profile starts on Ranger",
    )?;
    run.shoot("menu")?;

    // Optional map IDs after the output directory run just those practice matches.
    if std::env::args().nth(2).is_some() {
        for key in std::env::args().skip(2) {
            let map = key.parse::<MapId>().map_err(|e| e.to_string())?;
            run.click("Practice")?;
            run.click(&format!("Map:{map}"))?;
            run.frames(20)?;
            run.shoot(&format!("select-{map}"))?;
            run.click("Start")?;
            run.frames(150)?;
            run.check(
                run.app.playing() == Some((Some(map), Some(usize::from(map.capacity().max)))),
                "selected map starts at capacity",
            )?;
            run.shoot(&format!("playing-{map}"))?;
            let leave = run.app.leave_at().ok_or("no Leave button")?;
            run.app.click(leave.x, leave.y);
            run.frames(20)?;
            run.check(run.app.playing().is_none(), "Leave exits match")?;
        }
        return Ok(());
    }

    // Practice: each arena previewed, the live view following the choice.
    run.click("Practice")?;
    for map in [
        "proving-cell",
        "assembly-works",
        "split",
        "cargo",
        "helix",
        "terminal",
        "foundry",
        "drydock",
    ] {
        run.click(&format!("Map:{map}"))?;
        run.frames(60)?;
        let menu = run.menu()?;
        run.check(menu["map"] == map, &format!("Practice has {map} chosen"))?;
        run.shoot(&format!("practice-{map}"))?;
    }
    run.click("Back")?;

    // Settings changes the live view without moving the menu's hit regions.
    run.click("Settings")?;
    run.graphics("Potato")?;
    run.shoot("potato")?;
    run.graphics("Standard")?;
    run.click("Advanced")?;
    run.frames(10)?;
    run.check(
        run.menu()?["targets"]
            .as_array()
            .is_some_and(|targets| targets.iter().any(|target| target["name"] == "Url")),
        "the developer connection is under Advanced",
    )?;
    run.shoot("settings")?;
    run.click("Credits")?;
    run.frames(2)?;
    run.shoot("credits")?;
    run.click("Back")?;
    // Controls (shooter#74): the salvage rebound to H, kept, then the defaults back.
    run.click("Controls")?;
    run.click("Rebind:robot.salvage")?;
    run.frames(2)?;
    run.shoot("controls-waiting")?;
    run.keys(&[KeyCode::KeyH])?;
    run.frames(2)?;
    run.check(
        run.menu()?["keys"]["robot.salvage"] == "H",
        "the salvage is on H",
    )?;
    run.shoot("controls")?;
    run.click("ResetKeys")?;
    run.check(
        run.menu()?["keys"]["robot.salvage"] == "B",
        "Reset puts the salvage back on G",
    )?;
    run.click("Back")?;
    run.click("Back")?;

    // The Workshop opens the builder with no match, and Escape goes back to the menu.
    run.click("Workshop")?;
    run.frames(30)?;
    run.check(
        run.app.playing().is_none() && run.app.menu_readout().is_none(),
        "the Workshop is open without a match",
    )?;
    run.shoot("workshop")?;
    run.app.press(KeyCode::Escape);
    run.frames(2)?;
    run.check(
        run.app.menu_readout().is_some(),
        "Back from the Workshop is the menu",
    )?;

    // Play Online (shooter#156): its page wants a player name, then looks for a public match. Against the deployed host
    // (`SHOOTER_MENU_PUBLIC=1`) it joins one; otherwise its host is unreachable, and the menu says
    // so and offers Play Offline: a 12-fighter bot match on the assembly works, not online.
    run.click("PlayOnline")?;
    run.click("FindMatch")?;
    let menu = run.menu()?;
    run.check(
        menu["online"] == "idle" && menu["notice"].as_str().is_some_and(|n| n.contains("name")),
        "no match is looked for without a player name",
    )?;
    run.shoot("play-online-unnamed")?;
    run.app.type_text("Ada");
    run.app.press(KeyCode::Enter);
    run.frames(2)?;
    run.check(
        run.menu()?["name"] == "Ada" && run.menu()?["bots"] == false,
        "named, and players only unless bots are chosen",
    )?;
    run.shoot("play-online")?;
    run.click("FindMatch")?;
    if std::env::var_os("SHOOTER_MENU_PUBLIC").is_some() {
        let mut admitted = false;
        for _ in 0..900 {
            run.frames(1)?;
            if run.app.hosted().is_some_and(|(admitted, _)| admitted) {
                admitted = true;
                break;
            }
        }
        let status = run.app.hosted().and_then(|(_, status)| status);
        run.check(
            admitted,
            &format!("Play Online joins a public match ({status:?})"),
        )?;
        run.frames(120)?;
        let playing = run.app.playing();
        println!(
            "public match: {playing:?}, {:?} people",
            run.app.hosted_people()
        );
        run.check(
            playing.is_some_and(|(map, slots)| map.is_some() && slots.is_some()),
            "the public match names its map and slots",
        )?;
        run.shoot("play-online-public")?;
    } else {
        for _ in 0..600 {
            run.frames(1)?;
            if run.menu()?["online"] == "failed" {
                break;
            }
        }
        let menu = run.menu()?;
        run.check(
            menu["online"] == "failed"
                && menu["notice"]
                    .as_str()
                    .is_some_and(|notice| notice.starts_with("Could not join a public match")),
            &format!("Play Online says it could not join ({})", menu["notice"]),
        )?;
        run.check(
            run.app.playing().is_none(),
            "and plays nothing in its place",
        )?;
        run.shoot("play-online-failed")?;
        run.click("PlayOffline")?;
        run.frames(240)?;
        run.check(
            run.app.playing() == Some((Some(MapId::AssemblyWorks), Some(12))),
            "Play Offline is a 12-fighter match on the assembly works",
        )?;
        run.shoot("play-offline")?;
    }
    let leave = run.app.leave_at().ok_or("no Leave button")?;
    run.app.click(leave.x, leave.y);
    run.frames(30)?;
    run.check(
        run.app.playing().is_none() && run.menu()?["screen"] == "Main",
        "Leave goes back to the menu",
    )?;
    run.shoot("menu-again")?;

    // A practice match with a chosen count: the proving cell with four.
    run.click("Practice")?;
    run.click("Map:proving-cell")?;
    run.click("Fewer")?;
    run.click("Fewer")?;
    run.check(run.menu()?["fighters"] == 4, "four fighters chosen")?;
    run.click("Start")?;
    run.frames(240)?;
    run.check(
        run.app.playing() == Some((Some(MapId::ProvingCell), Some(4))),
        "Practice plays the proving cell with four fighters",
    )?;
    run.shoot("practice-match")?;

    // The handling panel (shooter#223): F7 opens it over the practice match; its buttons play
    // a new handling at once; Save keeps it as the Custom handling Practice then offers.
    {
        use shooter_client::tuning::Target;
        use shooter_sim::handling::{Handling, Preset};
        run.app.press(KeyCode::F7);
        run.frames(2)?;
        let click_panel = |run: &mut Run, target: Target| -> Result<(), String> {
            let at = run.app.panel_at(target).ok_or("no handling panel")?;
            run.app.click(at.x, at.y);
            run.frames(2)
        };
        click_panel(&mut run, Target::Preset(Preset::Arcade))?;
        run.check(
            run.app.match_handling() == Some(Handling::ARCADE),
            "the panel's Arcade plays at once",
        )?;
        click_panel(&mut run, Target::Down(1))?;
        run.check(
            run.app.match_handling().map(|handling| handling.turn)
                == Some(Handling::ARCADE.turn - 1_000),
            "a knob's - turns the match's turn rate down a step",
        )?;
        click_panel(&mut run, Target::Save)?;
        run.frames(30)?;
        run.shoot("handling-panel")?;
        let leave = run.app.leave_at().ok_or("no Leave button")?;
        run.app.click(leave.x, leave.y);
        run.frames(2)?;
        run.click("Practice")?;
        run.check(
            run.menu()?["handling"] == "custom",
            "Practice offers and chose the saved Custom handling",
        )?;
        run.click("Handling:simulation")?;
        run.click("Back")?;
        run.click("Practice")?;
        run.click("Start")?;
        run.frames(2)?;
        run.check(
            run.app.match_handling() == Some(Handling::SIMULATION),
            "Simulation chosen again plays the simulation handling",
        )?;
    }

    // The balance (`shooter_client::balance`): F8 changes the match's numbers at once, and the
    // menu's Balance page has them for the next match.
    {
        use shooter_client::balance::{Tab, Target};
        use shooter_sim::Weapon;
        use shooter_sim::balance::{General, Knob, Stat};
        let rail = Knob::Weapon(Weapon::RailGun, Stat::Damage);
        let respawn = Knob::General(General::Respawn);
        run.app.press(KeyCode::F8);
        run.frames(2)?;
        for target in [
            Target::Up(rail),
            Target::Up(rail),
            Target::Down(Knob::Weapon(Weapon::Laser, Stat::Damage)),
        ] {
            let clicked = run.app.click_balance(target);
            run.check(clicked, "the balance panel takes a click")?;
            run.frames(2)?;
        }
        run.check(
            run.app.match_balance().map(|balance| balance.get(rail)) == Some(120),
            "the match plays the rail gun's new damage at once",
        )?;
        run.shoot("balance-panel")?;
        let leave = run.app.leave_at().ok_or("no Leave button")?;
        run.app.click(leave.x, leave.y);
        run.frames(2)?;
        run.click("Practice")?;
        run.shoot("practice-balance")?;
        run.click("Balance")?;
        run.click(&format!("Balance:{}", Target::Tab(Tab::Match).name()))?;
        run.click(&format!("Balance:{}", Target::Down(respawn).name()))?;
        run.check(
            run.menu()?["balance"] == "rail_gun.damage:120,laser.damage:95,respawn:95",
            "the Balance page keeps the match's numbers and changes them",
        )?;
        run.shoot("balance-page")?;
        run.click("Back")?;
        run.click("Start")?;
        run.frames(2)?;
        run.check(
            run.app.match_balance().map(|balance| balance.get(respawn)) == Some(95),
            "and the next match starts with them",
        )?;
    }

    // The Workshop's active build (shooter#155): the stalker loadout on the bench, saved as
    // SCOUT and made active with Done, all without a match or a connection.
    let leave = run.app.leave_at().ok_or("no Leave button")?;
    run.app.click(leave.x, leave.y);
    run.frames(2)?;
    run.click("Workshop")?;
    run.frames(30)?;
    run.check(
        run.app.played().is_none() && run.app.hosted().is_none(),
        "the Workshop opens with no match and nothing connecting",
    )?;
    run.click_bench("Tab(Builds)")?;
    run.click_bench("Loadout(3)")?;
    run.keys(&[KeyCode::KeyB])?;
    run.keys(&[
        KeyCode::KeyS,
        KeyCode::KeyC,
        KeyCode::KeyO,
        KeyCode::KeyU,
        KeyCode::KeyT,
        KeyCode::Enter,
    ])?;
    let bench = run.bench()?;
    run.check(
        bench["notice"] == "saved SCOUT" && bench["valid"] == true,
        "the stalker build is saved as SCOUT",
    )?;
    run.frames(20)?;
    run.shoot("workshop-saved")?;
    run.keys(&[KeyCode::Escape])?;
    run.click_bench("Ready")?;
    run.check(
        run.app.menu_readout().is_some() && run.app.active() == (STALKER, "SCOUT"),
        "Done makes SCOUT the active build and returns to the menu",
    )?;
    run.check(
        run.menu()?["robot"]
            .as_str()
            .is_some_and(|line| line.starts_with("Your robot: SCOUT")),
        "the menu names the active build",
    )?;
    run.check(
        saved::read_active(prefs.as_ref()).is_some_and(|active| {
            active.is_ok_and(|active| active.name == "SCOUT" && active.build == STALKER)
        }),
        "the active build is kept in the preferences",
    )?;

    // An edit left with Back is dropped: the active build stays SCOUT.
    run.click("Workshop")?;
    run.click_bench("Tab(Builds)")?;
    run.click_bench("Loadout(1)")?;
    run.check(
        run.bench()?["build"] == hex(&INTERCEPTOR),
        "the interceptor loadout is on the bench",
    )?;
    run.click_bench("Back")?;
    run.check(
        run.app.active() == (STALKER, "SCOUT"),
        "Back drops the edit and keeps the active build",
    )?;

    // The client restarted on the same stores: the menu still plays SCOUT, and a practice
    // match plays it, in this process.
    drop(run.app);
    let gpu = Gpu::offscreen(SIZE.0, SIZE.1)?;
    run.app = public(App::offscreen_with(
        None,
        gpu,
        prefs.clone(),
        builds.clone(),
    ));
    run.frames(90)?;
    run.check(
        run.app.active() == (STALKER, "SCOUT")
            && run.menu()?["robot"]
                .as_str()
                .is_some_and(|line| line.starts_with("Your robot: SCOUT")),
        "after a restart the active build is still SCOUT",
    )?;
    run.shoot("menu-active-build")?;
    run.click("Practice")?;
    run.click("Map:proving-cell")?;
    run.click("Start")?;
    run.frames(240)?;
    run.check(
        run.app.played() == Some((Some(STALKER), true)) && run.app.hosted().is_none(),
        "Practice plays SCOUT in this process, nothing connecting",
    )?;
    run.shoot("practice-active-build")?;

    // Exercise every player preset through the Workshop, Done and a practice match.
    for (index, (name, build)) in LOADOUTS.into_iter().enumerate() {
        let leave = run.app.leave_at().ok_or("no Leave button")?;
        run.app.click(leave.x, leave.y);
        run.frames(2)?;
        run.click("Workshop")?;
        run.frames(30)?;
        run.click_bench("Tab(Builds)")?;
        run.click_bench(&format!("Loadout({index})"))?;
        let bench = run.bench()?;
        run.check(
            bench["build"] == hex(&build) && bench["valid"] == true,
            &format!("the {name} preset is on the bench and valid"),
        )?;
        run.frames(20)?;
        run.shoot(&format!("workshop-{name}"))?;
        run.click_bench("Ready")?;
        // The shelf recognises the Stalker saved earlier, even when picked by preset.
        let (saved, label) = if build == STALKER {
            ("SCOUT", String::from("SCOUT"))
        } else {
            ("", format!("{name} loadout"))
        };
        run.check(
            run.app.active() == (build, saved)
                && run.menu()?["robot"]
                    .as_str()
                    .is_some_and(|line| line.contains(&label)),
            &format!("Done makes the {name} the active build"),
        )?;
        run.click("Practice")?;
        run.click("Map:proving-cell")?;
        run.click("Start")?;
        run.frames(240)?;
        run.check(
            run.app.played() == Some((Some(build), true)),
            &format!("Practice plays the {name}"),
        )?;
        run.shoot(&format!("practice-{name}"))?;
    }

    // With `SHOOTER_MENU_CONNECT=<match url>` and `SHOOTER_MENU_CERT=<pem>` (a host running as
    // `scripts/dev.sh` starts it): Settings' developer connection joins it.
    if let Ok(url) = std::env::var("SHOOTER_MENU_CONNECT") {
        let leave = run.app.leave_at().ok_or("no Leave button")?;
        run.app.click(leave.x, leave.y);
        run.frames(2)?;
        run.click("Settings")?;
        // Still open from before, or opened now.
        let open = run.menu()?["advanced"] == true;
        if !open {
            run.click("Advanced")?;
        }
        run.click("Url")?;
        run.app.type_text(&url);
        run.click("Certificate")?;
        run.app
            .type_text(&std::env::var("SHOOTER_MENU_CERT").unwrap_or_default());
        run.app.press(KeyCode::Enter);
        run.click("Connect")?;
        let mut admitted = false;
        for _ in 0..600 {
            run.frames(1)?;
            if run.app.hosted().is_some_and(|(admitted, _)| admitted) {
                admitted = true;
                break;
            }
        }
        let status = run.app.hosted().and_then(|(_, status)| status);
        run.check(
            admitted,
            &format!("the developer connection joins the host ({status:?})"),
        )?;
        // With `SHOOTER_MENU_PEOPLE=<n>`: until the match holds n people, the other clients
        // joining the same host (the browser's `menu-web.mjs`, shooter#63) among them.
        if let Some(people) = std::env::var("SHOOTER_MENU_PEOPLE")
            .ok()
            .and_then(|people| people.parse::<usize>().ok())
        {
            let mut seen = run.app.hosted_people();
            // The browser clicks through its whole menu journey first.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(600);
            while std::time::Instant::now() < deadline {
                if seen.is_some_and(|seen| seen >= people) {
                    break;
                }
                run.frames(1)?;
                // At the match's pace, not as fast as the GPU draws: the browser joining on
                // the same machine needs its share of it.
                std::thread::sleep(std::time::Duration::from_millis(16));
                seen = run.app.hosted_people();
            }
            run.check(
                seen.is_some_and(|seen| seen >= people),
                &format!("{people} people share the hosted match ({seen:?})"),
            )?;
        }
        // Two seconds of the match, the camera kept on the nearest other robot (shooter#63: a
        // view of the fight, not of wherever the spawn faced).
        for _ in 0..12 {
            run.app.face_nearest_fighter();
            for _ in 0..10 {
                run.frames(1)?;
                std::thread::sleep(std::time::Duration::from_millis(16));
            }
        }
        run.shoot("hosted-match")?;
    }
    private_matches(&mut run, &prefs, &builds)?;
    Ok(())
}

/// Private Match (shooter#157). With no host that makes rooms (the unreachable public host of
/// this run) creating one says why, and a typo is refused before any request. With
/// `SHOOTER_MENU_PRIVATE_HOST=https://localhost:4433/shooter` (a `shooter-server` running, its
/// development certificate trusted by `SHOOTER_PUBLIC_CERT=<pem>`): a 2-fighter room created on the
/// proving cell and joined, a second client joining it by its invitation (`--room <code>`, as
/// `App::with_room`), and a third told it is full.
fn private_matches(
    run: &mut Run,
    prefs: &Rc<dyn PrefStore>,
    builds: &Rc<dyn SavedBuilds>,
) -> Result<(), String> {
    if let Some(leave) = run.app.leave_at() {
        run.app.click(leave.x, leave.y);
        run.frames(2)?;
    }
    let waiting = |run: &mut Run, what: &str| -> Result<serde_json::Value, String> {
        for _ in 0..600 {
            run.frames(1)?;
            if run.app.menu_readout().is_some() && run.menu()?["private"] == "failed" {
                break;
            }
        }
        let menu = run.menu()?;
        run.check(
            menu["private"] == "failed" && menu["screen"] == "Private",
            &format!("{what} ({})", menu["notice"]),
        )?;
        Ok(menu)
    };
    let Ok(host) = std::env::var("SHOOTER_MENU_PRIVATE_HOST") else {
        run.click("PrivateMatch")?;
        run.frames(30)?;
        run.shoot("private")?;
        run.click("CreatePrivate")?;
        waiting(run, "creating a room with no host that makes them says why")?;
        run.click("Code")?;
        run.app.type_text("hello");
        run.app.press(KeyCode::Enter);
        run.click("JoinPrivate")?;
        let menu = run.menu()?;
        run.check(
            menu["notice"]
                .as_str()
                .is_some_and(|notice| notice.contains("\"hello\" is not a room code")),
            "a typo is refused before any request",
        )?;
        run.shoot("private-refused")?;
        return run.click("Back");
    };
    // The private host's app: the same person's stores.
    let open = |room: Option<&str>| -> Result<App, String> {
        let app = App::offscreen_with(
            None,
            Gpu::offscreen(SIZE.0, SIZE.1)?,
            prefs.clone(),
            builds.clone(),
        )
        .with_public_host(host.clone());
        Ok(match room {
            Some(code) => app.with_room(code),
            None => app,
        })
    };
    run.app = open(None)?;
    run.frames(60)?;
    run.click("PrivateMatch")?;
    run.click("Map:proving-cell")?;
    for _ in 0..4 {
        run.click("Fewer")?;
    }
    run.check(run.menu()?["fighters"] == 2, "two fighters chosen")?;
    run.shoot("private")?;
    run.click("CreatePrivate")?;
    let admitted = |run: &mut Run| -> Result<bool, String> {
        for _ in 0..900 {
            run.frames(1)?;
            if run.app.hosted().is_some_and(|(admitted, _)| admitted) {
                return Ok(true);
            }
        }
        Ok(false)
    };
    let joined = admitted(run)?;
    let status = run.app.hosted().and_then(|(_, status)| status);
    run.check(
        joined,
        &format!("Create makes a room and joins it ({status:?})"),
    )?;
    let label = run.app.match_label().unwrap_or_default().to_owned();
    println!("{label}");
    let code = label
        .strip_prefix("Private match ")
        .and_then(|rest| rest.split(' ').next())
        .ok_or("the label names no room code")?
        .to_owned();
    run.check(
        label.contains(&format!("?room={code}")),
        "its label names the code and the invitation link",
    )?;
    run.frames(120)?;
    run.check(
        run.app.playing() == Some((Some(MapId::ProvingCell), Some(1))),
        "the room plays the proving cell, no bot in its other slot",
    )?;
    run.shoot("private-created")?;

    // A friend's client opens the invitation.
    let mut friend = Run {
        app: open(Some(&code))?,
        out: run.out.clone(),
        shots: run.shots,
    };
    let joined = admitted(&mut friend)?;
    friend.check(joined, "the invitation (`--room`) joins the same room")?;
    for _ in 0..120 {
        run.frames(1)?;
        friend.frames(1)?;
    }
    friend.check(
        friend.app.hosted_people() == Some(2) && run.app.hosted_people() == Some(2),
        "both clients see two people in the room",
    )?;
    friend.shoot("private-joined")?;
    run.shots = friend.shots;

    // Both slots are people's: a third is told it is full.
    let mut third = Run {
        app: open(Some(&code))?,
        out: run.out.clone(),
        shots: run.shots,
    };
    let menu = waiting(&mut third, "a third client cannot join")?;
    third.check(
        menu["notice"]
            .as_str()
            .is_some_and(|notice| notice.contains("is full (2 of 2 slots held by people)")),
        "it says the room is full",
    )?;
    third.shoot("private-full")?;
    run.shots = third.shots;
    Ok(())
}

/// `build`'s wire bytes in hex, as the builder's readout shows its build.
fn hex(build: &shooter_sim::Assembly) -> String {
    shooter_sim::wire::encode_build(build)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
