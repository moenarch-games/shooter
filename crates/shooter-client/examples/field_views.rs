//! Live rebuild through the offscreen app. Stage two choices, pick a specific
//! socket, detach into storage, drop again and leave the match running.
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
    let detail = std::env::args().nth(2).as_deref() == Some("dock");
    let map = MapId::AssemblyWorks;
    let scene = SalvageScene::of(map);
    let mut game = Game::staged(map);
    let mut items = scene.items();
    items[1].at = items[0].at;
    game.stage(scene.feet, scene.yaw, &items, false, None)?;
    let mut app = App::offscreen_with(
        Some(game),
        if detail {
            Gpu::offscreen(1920, 1080)?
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
    frame(&mut app)?;
    app.press(KeyCode::KeyB);
    frame(&mut app)?;
    save(&app, "pickup")?;
    app.press(KeyCode::KeyB);
    frame(&mut app)?;
    save(&app, "second-pickup")?;
    // A rebuild press and number before the next simulation tick.
    app.press(KeyCode::KeyG);
    app.press(KeyCode::Digit2);
    assert_eq!(read(&app)["hand"], "weapon.rail-gun");
    app.press(KeyCode::Digit1);
    for _ in 0..8 {
        frame(&mut app)?;
    }
    let initial = read(&app);
    assert_eq!(initial["hand"], "weapon.laser");
    save(&app, "nearby")?;
    app.press(KeyCode::KeyQ);
    assert_eq!(read(&app)["hand"], "weapon.rail-gun");
    app.press(KeyCode::KeyE);
    assert_eq!(read(&app)["hand"], "weapon.laser");
    app.press(KeyCode::Digit2);
    frame(&mut app)?;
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
    app.press(KeyCode::KeyC);
    app.click(coord(0), coord(1));
    frame(&mut app)?;
    let dropped = read(&app);
    assert_eq!(dropped["build"], initial["build"]);
    assert_eq!(dropped["hand"], "weapon.rail-gun");
    save(&app, "removed")?;
    app.press(KeyCode::KeyT);
    frame(&mut app)?;
    assert!(read(&app)["hand"].is_null());
    for index in 0..120 {
        let a = f32::from(u16::try_from(index).unwrap()) * std::f32::consts::TAU / 120.;
        let dx = std::f32::consts::TAU / (120. * 0.008);
        let dy = 5. * a.cos();
        app.orbit_drag([230., 220.], [230. + dx, 220. + dy]);
        for _ in 0..2 {
            app.offscreen_frame(1. / 60.)?;
        }
        save(&app, &format!("orbit{index:03}"))?;
    }
    app.press(KeyCode::KeyG);
    frame(&mut app)?;
    assert!(app.workbench_readout().is_none());
    app.press(KeyCode::KeyG);
    frame(&mut app)?;
    assert_eq!(read(&app)["build"], initial["build"]);
    app.press(KeyCode::Escape);
    frame(&mut app)?;
    assert!(app.workbench_readout().is_none());
    Ok(())
}
