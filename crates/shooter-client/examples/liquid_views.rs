//! The acid drawn offscreen, close up, as a stream sweeps over a floor, a wall and a ramp, for
//! review of how much comes out, how it runs and how it looks:
//!
//! ```text
//! cargo run -p shooter-client --release --example liquid_views -- [<directory>]
//! ```
//!
//! writes `<place>-<tick>.ppm` (default directory `target/liquid-views`).

use render_engine::glam::Vec3;
use shooter_client::arena_art::ArenaArt;
use shooter_client::gpu::Gpu;
use shooter_client::liquid::LiquidView;
use shooter_client::robots;
use shooter_client::scene::{self, Lighting};
use shooter_sim::MapId;
use shooter_sim::liquid::Fluid;
use shooter_sim::physics::Vec3i;
use shooter_sim::scenarios::AcidScene;

/// Sprayed this long, and seen at these ticks.
const SPRAY: u32 = 180;
const SEEN: [u32; 4] = [60, 170, 260, 480];

/// Where a stream leaves and is aimed, and where the camera stands and looks (metres).
struct Place {
    name: &'static str,
    map: MapId,
    nozzle: Vec3,
    aim: Vec3,
    eye: Vec3,
    look: Vec3,
}

fn places() -> Result<[Place; 3], String> {
    // The ramp of the profile run's `acid` scene.
    let yard = MapId::GreyboxYard;
    let scene = AcidScene::of(yard).ok_or("the yard has no ramp")?;
    let turn = f32::from(scene.yaw) / 65_536.0 * std::f32::consts::TAU;
    let feet = Vec3::from(scene.feet) * 0.01;
    let ahead = Vec3::new(turn.sin(), 0.0, turn.cos());
    let nozzle = feet + Vec3::Y * 1.5;
    Ok([
        Place {
            name: "floor",
            map: MapId::ProvingCell,
            nozzle: Vec3::new(10.0, 1.5, 1.0),
            aim: Vec3::new(5.0, 1.0, 0.0),
            eye: Vec3::new(9.5, 1.9, 2.6),
            look: Vec3::new(6.0, 0.0, 0.0),
        },
        Place {
            name: "wall",
            map: MapId::ProvingCell,
            nozzle: Vec3::new(6.5, 1.5, 0.0),
            aim: Vec3::new(1.5, 2.8, -1.0),
            eye: Vec3::new(6.0, 1.7, 2.4),
            look: Vec3::new(2.5, 1.0, -0.6),
        },
        Place {
            name: "ramp",
            map: yard,
            nozzle,
            aim: nozzle + ahead * 5.0 + Vec3::Y * 1.5,
            eye: feet + ahead.cross(Vec3::Y) * 1.8 + Vec3::Y * 1.9,
            look: feet + ahead * 4.5 + Vec3::Y * 0.4,
        },
    ])
}

fn main() -> Result<(), String> {
    let out = std::env::args().nth(1);
    let out = std::path::PathBuf::from(out.unwrap_or_else(|| "target/liquid-views".into()));
    std::fs::create_dir_all(&out).map_err(|error| error.to_string())?;
    for place in places()? {
        let mut gpu = Gpu::offscreen(1280, 720)?;
        let arena = place.map.arena();
        let world = (arena.build_world(Vec3i::new(0, 0, 0))).map_err(|error| error.to_string())?;
        let art = ArenaArt::new(&mut gpu.world, robots::load::read_arena()?)?;
        scene::build_map(&mut gpu.world, place.map, &arena, Some(&art));
        let lighting = Lighting::of(place.map);
        gpu.set_lighting(lighting);
        let mut acid = LiquidView::new(&mut gpu.world, Fluid::Acid);
        let mut took = [Vec::new(), Vec::new()];
        for tick in 1..=SEEN[SEEN.len() - 1] {
            if tick <= SPRAY {
                // From side to side.
                #[allow(clippy::cast_precision_loss)]
                let swing = 0.22 * (tick as f32 / 24.0).sin();
                let way = place.aim - place.nozzle;
                let side = way.cross(Vec3::Y).normalize() * (swing * way.length());
                acid.spray(0, place.nozzle, way + side);
            }
            let start = std::time::Instant::now();
            acid.flow(&world, Some(place.map), &[]);
            let run = start.elapsed();
            acid.draw(&mut gpu.world, &world, &[], []);
            took[0].push(run);
            took[1].push(start.elapsed() - run);
            if SEEN.contains(&tick) {
                let forward = (place.look - place.eye).normalize();
                let mut frame = scene::frame(place.eye, forward, Vec::new(), &lighting);
                gpu.render(&mut frame, &[], 0)?;
                let (width, height, pixels) = gpu.read_frame()?;
                let path = out.join(format!("{}-{tick:03}.ppm", place.name));
                shooter_client::write_ppm(&path, width, height, &pixels)?;
            }
        }
        let [mut run, mut mesh] = took;
        for times in [&mut run, &mut mesh] {
            times.sort_unstable();
        }
        println!(
            "{}: half the ticks ran in {:?} and meshed in {:?}, 95 % in {:?} and {:?}",
            place.name,
            run[run.len() / 2],
            mesh[mesh.len() / 2],
            run[run.len() * 95 / 100],
            mesh[mesh.len() * 95 / 100],
        );
    }
    Ok(())
}
