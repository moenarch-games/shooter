//! The Robot Workshop's cold and warm entry in the native client (shooter#180): the app driven
//! offscreen through its menu as `menu_views` drives it, the Workshop entered from the main
//! menu `<entries>` times (the first cold: the builder, its part previews and the bench drawn for
//! the first time; the rest warm), Escape back to the menu between them. For each entry it
//! prints the wall time of the click's frame (the builder opening and drawn), and of the next
//! second of frames (p50 / p95 / max), and writes the opened Workshop's frame:
//!
//! ```text
//! scripts/fetch-robot-kit.sh
//! cargo run -p shooter-client --release --example workshop_entry -- [<directory>] [<entries>]
//! ```
//!
//! writes `workshop-cold-1.ppm`, `workshop-warm-2.ppm`, … into the directory (default
//! `target/workshop-entry`). Wall time on the CPU: a frame's time includes its GPU submission,
//! not the GPU's work.

use shooter_client::app::App;
use shooter_client::builder::saved::{MemoryBuilds, SavedBuilds};
use shooter_client::gpu::Gpu;
use shooter_client::prefs::{MemoryPrefs, PrefStore};
use std::rc::Rc;
use std::time::Instant;
use winit::keyboard::KeyCode;

/// The frame's size.
const SIZE: (u32, u32) = (1280, 720);
/// A 60th of a second.
const DT: f32 = 1.0 / 60.0;

fn millis(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1_000.0
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let out = std::path::PathBuf::from(
        args.next()
            .unwrap_or_else(|| "target/workshop-entry".into()),
    );
    let entries: u32 = args
        .next()
        .map_or(Ok(3), |count| count.parse())
        .map_err(|error| format!("entries: {error}"))?;
    std::fs::create_dir_all(&out).map_err(|error| error.to_string())?;
    let prefs: Rc<dyn PrefStore> = Rc::new(MemoryPrefs::default());
    let builds: Rc<dyn SavedBuilds> = Rc::new(MemoryBuilds::default());
    let gpu = Gpu::offscreen(SIZE.0, SIZE.1)?;
    let mut app = App::offscreen_with(None, gpu, prefs, builds);
    // The menu's live view and the kits in, as `menu_views` waits.
    for _ in 0..90 {
        app.offscreen_frame(DT)?;
    }
    for entry in 1..=entries {
        let readout = app.menu_readout().ok_or("the menu is not open")?;
        let menu: serde_json::Value =
            serde_json::from_str(&readout).map_err(|error| error.to_string())?;
        let at = menu["targets"]
            .as_array()
            .and_then(|targets| targets.iter().find(|target| target["name"] == "Workshop"))
            .map(|target| &target["at"])
            .ok_or("no Workshop on the menu")?;
        #[allow(clippy::cast_possible_truncation)]
        let (x, y) = (
            at[0].as_f64().unwrap_or_default() as f32,
            at[1].as_f64().unwrap_or_default() as f32,
        );
        let start = Instant::now();
        app.click(x, y);
        app.offscreen_frame(DT)?;
        let opened = millis(start);
        if app.workbench_readout().is_none() {
            return Err(format!("entry {entry}: the Workshop did not open"));
        }
        let mut frames: Vec<f64> = (0..60)
            .map(|_| {
                let start = Instant::now();
                app.offscreen_frame(DT).map(|()| millis(start))
            })
            .collect::<Result<_, _>>()?;
        frames.sort_by(f64::total_cmp);
        let kind = if entry == 1 { "cold" } else { "warm" };
        println!(
            "{kind} entry {entry}: {opened:.1} ms for the click's frame; next 60 frames p50 {:.2} p95 {:.2} max {:.2} ms",
            frames[30], frames[57], frames[59]
        );
        let gpu = app.gpu().ok_or("no GPU")?;
        let (width, height, pixels) = gpu.read_frame()?;
        shooter_client::write_ppm(
            &out.join(format!("workshop-{kind}-{entry}.ppm")),
            width,
            height,
            &pixels,
        )?;
        app.press(KeyCode::Escape);
        for _ in 0..30 {
            app.offscreen_frame(DT)?;
        }
        if app.menu_readout().is_none() {
            return Err(format!("entry {entry}: Escape did not return to the menu"));
        }
    }
    Ok(())
}
