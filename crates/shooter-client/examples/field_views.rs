//! Live rebuild through the offscreen app: two parts picked up, one mounted where it is
//! suggested, one of the robot's taken off and put back with one press, one dropped, and the
//! match running on. `phone` draws it as on a phone held sideways and taps instead, `dock` films
//! a part locking in and `orbit` a turn round the robot. Pass `workshop <map>`
//! to exercise live rebuilding in a sheltered room instead of at spawn.
use shooter_client::{
    app::App, builder::saved::MemoryBuilds, game::Game, gpu::Gpu, prefs::MemoryPrefs,
};
use shooter_sim::{MapId, scenarios::SalvageScene};
use std::path::PathBuf;
use std::rc::Rc;
use winit::keyboard::KeyCode;

fn frame(app: &mut App) -> Result<(), String> {
    for _ in 0..4 {
        app.offscreen_frame(1. / 60.)?;
    }
    Ok(())
}

fn read(app: &App) -> serde_json::Value {
    serde_json::from_str(&app.workbench_readout().unwrap()).unwrap()
}

fn main() -> Result<(), String> {
    let out = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("target/field-views"), PathBuf::from);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let mode = std::env::args().nth(2).unwrap_or_default();
    let (detail, phone) = (mode == "dock", mode == "phone");
    let (map, scene) = if mode == "workshop" {
        let map = std::env::args()
            .nth(3)
            .ok_or("workshop needs a map")?
            .parse::<MapId>()
            .map_err(|error| error.to_string())?;
        let at = map
            .arena_template()
            .repair_anchors
            .iter()
            .min_by_key(|p| p.z)
            .ok_or("no workshop")?;
        #[allow(clippy::cast_precision_loss)]
        let scene = SalvageScene {
            feet: [at.x as f32, 1., at.z as f32],
            yaw: 32_768,
        };
        (map, scene)
    } else {
        (MapId::AssemblyWorks, SalvageScene::of(MapId::AssemblyWorks))
    };
    let mut game = Game::staged(map);
    let mut items = scene.items();
    items[1].at = items[0].at;
    game.stage(scene.feet, scene.yaw, &items, false)?;
    let mut app = App::offscreen_with(
        Some(game),
        if detail {
            Gpu::offscreen(1920, 1080)?
        } else if phone {
            Gpu::offscreen(1830, 824)?
        } else {
            Gpu::offscreen(1280, 720)?
        },
        Rc::new(MemoryPrefs::default()),
        Rc::new(MemoryBuilds::default()),
    );
    let save = |app: &App, name: &str| -> Result<(), String> {
        let (w, h, p) = app.gpu().unwrap().read_frame()?;
        shooter_client::write_ppm(&out.join(format!("{name}.ppm")), w, h, &p)
    };
    if phone {
        app.as_phone(2.0);
    }
    frame(&mut app)?;
    app.press(KeyCode::KeyG);
    frame(&mut app)?;
    save(&app, "pickup")?;
    app.press(KeyCode::KeyG);
    frame(&mut app)?;
    save(&app, "second-pickup")?;
    if phone {
        return on_a_phone(&mut app, &save);
    }
    // A rebuild press and number before the next simulation tick.
    app.press(KeyCode::KeyB);
    app.press(KeyCode::Digit2);
    assert_eq!(read(&app)["hand"], "weapon.rail-gun");
    app.press(KeyCode::Digit1);
    for _ in 0..8 {
        frame(&mut app)?;
    }
    let initial = read(&app);
    assert_eq!(initial["hand"], "weapon.laser");
    save(&app, "nearby")?;
    app.builder_hover(430., 300.);
    frame(&mut app)?;
    save(&app, "cursor-laser")?;
    app.press(KeyCode::KeyQ);
    assert_eq!(read(&app)["hand"], "weapon.rail-gun");
    app.press(KeyCode::KeyE);
    assert_eq!(read(&app)["hand"], "weapon.laser");
    app.press(KeyCode::Digit2);
    frame(&mut app)?;
    save(&app, "cursor-rail")?;
    let selected = read(&app);
    assert_eq!(selected["hand"], "weapon.rail-gun");
    let socket = selected["sockets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["fits"] == true && s["part"] == 0)
        .ok_or("no mounting point")?;
    let at = &socket["at"];
    let coord = |i: usize| serde_json::from_value::<f32>(at[i].clone()).unwrap();
    app.builder_hover(coord(0), coord(1));
    frame(&mut app)?;
    assert_eq!(read(&app)["build"], initial["build"]);
    assert_eq!(read(&app)["proposal"]["socket"], socket["socket"]);
    assert_eq!(read(&app)["proposal"]["parent"], socket["part"]);
    save(&app, "ghost")?;
    app.click(coord(0), coord(1));
    if detail {
        app.orbit_drag([300., 300.], [210., 245.]);
        app.orbit_zoom(8.);
    }
    for tick in 0..=shooter_sim::salvage::INSTALL_TICKS {
        app.offscreen_frame(1. / 60.)?;
        save(&app, &format!("install{tick:02}"))?;
    }
    frame(&mut app)?;
    let mounted = read(&app);
    assert_eq!(
        mounted["parts"].as_u64(),
        initial["parts"].as_u64().map(|n| n + 1)
    );
    save(&app, "mounted")?;
    app.builder_hover(100., 300.);
    frame(&mut app)?;
    save(&app, "clear")?;
    if detail {
        return Ok(());
    }
    app.click(coord(0), coord(1));
    frame(&mut app)?;
    assert!(!read(&app)["selected"].is_null());
    save(&app, "selected")?;
    app.press(KeyCode::KeyC);
    frame(&mut app)?;
    let removed = read(&app);
    assert_eq!(removed["build"], initial["build"]);
    assert_eq!(removed["hand"], "weapon.rail-gun");
    save(&app, "removed")?;
    app.press(KeyCode::KeyT);
    frame(&mut app)?;
    assert!(read(&app)["hand"].is_null());
    for index in 0..if mode == "orbit" { 120 } else { 0 } {
        let a = f32::from(u16::try_from(index).unwrap()) * std::f32::consts::TAU / 120.;
        let dx = std::f32::consts::TAU / (120. * 0.008);
        let dy = 5. * a.cos();
        app.orbit_drag([230., 220.], [230. + dx, 220. + dy]);
        for _ in 0..2 {
            app.offscreen_frame(1. / 60.)?;
        }
        save(&app, &format!("orbit{index:03}"))?;
    }
    app.press(KeyCode::KeyB);
    frame(&mut app)?;
    assert!(app.workbench_readout().is_none());
    app.press(KeyCode::KeyB);
    frame(&mut app)?;
    assert_eq!(read(&app)["build"], initial["build"]);
    app.press(KeyCode::Escape);
    frame(&mut app)?;
    assert!(app.workbench_readout().is_none());
    // The self-destruct works at the bench too, and its blast ends the rebuild.
    app.press(KeyCode::KeyB);
    frame(&mut app)?;
    app.press(KeyCode::Backspace);
    for _ in 0..60 {
        app.offscreen_frame(1. / 60.)?;
    }
    assert!(app.workbench_readout().is_some());
    save(&app, "destruct")?;
    for _ in 0..180 {
        app.offscreen_frame(1. / 60.)?;
    }
    assert!(app.workbench_readout().is_none());
    save(&app, "destroyed")?;
    Ok(())
}

/// The whole of it with taps: the bag, a part previewed and mounted, the shotgun taken off, and
/// everything lost put back.
fn on_a_phone(
    app: &mut App,
    save: &impl Fn(&App, &str) -> Result<(), String>,
) -> Result<(), String> {
    let tap = |app: &mut App, name: &str| -> Result<(), String> {
        let view = read(app);
        let at = view["targets"]
            .as_array()
            .and_then(|targets| targets.iter().find(|target| target["name"] == name))
            .ok_or_else(|| format!("no {name} in {}", view["targets"]))?["at"]
            .clone();
        let coord = |i: usize| serde_json::from_value::<f32>(at[i].clone()).unwrap();
        app.tap(coord(0), coord(1));
        for _ in 0..8 {
            frame(app)?;
        }
        Ok(())
    };
    let settle = |app: &mut App| -> Result<(), String> {
        for _ in 0..=shooter_sim::salvage::INSTALL_TICKS {
            app.offscreen_frame(1. / 60.)?;
        }
        frame(app)
    };
    app.press(KeyCode::KeyB);
    for _ in 0..8 {
        frame(app)?;
    }
    save(app, "phone-open")?;
    tap(app, "Bag(1)")?;
    save(app, "phone-preview")?;
    let before = read(app);
    tap(app, "Place")?;
    settle(app)?;
    let mounted = read(app);
    assert_eq!(
        mounted["parts"].as_u64(),
        before["parts"].as_u64().map(|n| n + 1)
    );
    save(app, "phone-mounted")?;
    // The new gun is part 1: tapped on the robot, then taken off again; then one of the robot's.
    for _ in 0..2 {
        let at = read(app)["guns"]
            .as_array()
            .and_then(|guns| guns.first().cloned())
            .ok_or("no gun in sight")?;
        let coord = |i: usize| serde_json::from_value::<f32>(at[i].clone()).unwrap();
        app.tap(coord(0), coord(1));
        frame(app)?;
        save(app, "phone-selected")?;
        tap(app, "TakeOff")?;
        tap(app, "Cancel")?;
    }
    save(app, "phone-lost")?;
    tap(app, "PutBack")?;
    settle(app)?;
    settle(app)?;
    save(app, "phone-back")
}
