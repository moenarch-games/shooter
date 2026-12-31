//! A kit-built map drawn offscreen through the clients' own path (`shooter_client::scene` with
//! `shooter_client::arena_art`), with standard robots standing at its spawn points for scale:
//! an overview from high above, south of its middle, and views at the third-person camera's height
//! along its routes, for review:
//!
//! ```text
//! scripts/fetch-robot-kit.sh
//! cargo run -p shooter-client --release --example arena_views -- [<map> [<directory> [broken]]]
//! ```
//!
//! writes `overview.ppm` and `view-1.ppm`, `view-2.ppm`, … (the map's [`views`]) into the
//! directory (default `target/arena-views`); the map defaults to `assembly-works` (or
//! `proving-cell`, `drydock`). With `thumbnail` it writes only the main menu's preview of the
//! map, `<map>.png` (shooter#154), as checked in under `crates/shooter-client/assets/maps`.
//! With `stations` it shows every resupply station of the map from two sides.
//! With `workshop` it shows the approach and the view inside a northern rebuilding room.
//!
//! ```text
//! for map in proving-cell assembly-works drydock; do
//!   cargo run -p shooter-client --release --example arena_views -- $map crates/shooter-client/assets/maps thumbnail
//! done
//! ```

use render_engine::glam::Vec3;
use shooter_client::arena_art::ArenaArt;
use shooter_client::gpu::Gpu;
use shooter_client::robots::{self, PartStates, RobotState, RobotView, Robots};
use shooter_sim::robot::STANDARD;
use shooter_sim::scenery::{PlaceableState, Scenery};
use shooter_sim::{Instance, MapId, Weapon};

const SIZE: (u32, u32) = (1600, 900);

/// The main menu's map preview (`shooter_client::menu`): this size, drawn at twice it and
/// averaged down.
const THUMBNAIL: (u32, u32) = (400, 225);

/// The main menu's preview of `map` (`crates/shooter-client/assets/maps/<map>.png`, shooter#154):
/// the arena from high over its south-east corner, `half` metres from its middle to a wall.
fn write_thumbnail(
    gpu: &mut Gpu,
    map: MapId,
    half: f32,
    out: &std::path::Path,
) -> Result<(), String> {
    let eye = Vec3::new(0.62 * half, 0.78 * half, 0.92 * half);
    let target = Vec3::new(-0.08 * half, 0.0, -0.22 * half);
    let (eye, target) = if map.is_hall() {
        views(map)[usize::from(map == MapId::Terminal)]
    } else {
        (eye, target)
    };
    let lighting = shooter_client::scene::Lighting::of(map);
    let mut scene =
        shooter_client::scene::frame(eye, (target - eye).normalize(), Vec::new(), &lighting);
    gpu.set_lighting(lighting);
    gpu.render(&mut scene, &[], 0)?;
    let (width, height, pixels) = gpu.read_frame()?;
    let (out_width, out_height) = (width / 2, height / 2);
    let mut rgb = Vec::with_capacity((out_width * out_height * 3) as usize);
    for y in 0..out_height {
        for x in 0..out_width {
            for channel in 0..3 {
                let sum: u32 = [(0, 0), (1, 0), (0, 1), (1, 1)]
                    .iter()
                    .map(|(dx, dy)| {
                        let index = (((2 * y + dy) * width + 2 * x + dx) * 4 + channel) as usize;
                        u32::from(pixels[index])
                    })
                    .sum();
                rgb.push(u8::try_from(sum.div_ceil(4)).unwrap_or(u8::MAX));
            }
        }
    }
    let path = out.join(format!("{map}.png"));
    let file = std::fs::File::create(&path).map_err(|error| error.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), out_width, out_height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&rgb))
        .map_err(|error| error.to_string())?;
    println!("{}", path.display());
    Ok(())
}

/// Where each view looks from and at (metres), for `map`.
fn views(map: MapId) -> Vec<(Vec3, Vec3)> {
    match map {
        MapId::Helix | MapId::Terminal => vec![
            (Vec3::new(1.6, 2.1, 1.8), Vec3::new(-1., 2., -15.)),
            (Vec3::new(-6., 4.55, 4.), Vec3::new(0., 2., -12.)),
            (Vec3::new(-1., 2., 20.), Vec3::new(2., 2., 2.)),
            (Vec3::new(0., 1.7, -17.), Vec3::new(0., 2., 5.)),
        ],
        MapId::Foundry => vec![
            // From the crossing down the casting line to the furnace.
            (Vec3::new(-3.4, 4.75, 4.1), Vec3::new(0.6, 1.9, -18.)),
            // The west lift, raised, from the floor.
            (Vec3::new(-8.5, 1.8, 3.2), Vec3::new(-16., 2.3, -1.)),
            // Along the west passage roof to the lift's upper landing.
            (Vec3::new(-15.3, 4.75, -13.), Vec3::new(-16., 3.4, 2.)),
            // On the furnace crossing, over its open side and the line below.
            (Vec3::new(-4.5, 4.7, -16.), Vec3::new(1.5, 1.6, -9.)),
            // The loading court from the crossing.
            (Vec3::new(9., 4.75, 4.), Vec3::new(-3., 0.8, 18.)),
            // On the floor beside the line.
            (Vec3::new(4.6, 1.7, -2.), Vec3::new(-1., 1.9, -17.)),
        ],
        MapId::Split | MapId::Cargo => {
            let side = if map == MapId::Split { 17.0 } else { 19.0 };
            vec![
                (Vec3::new(0.0, 4.35, 2.4), Vec3::new(0.0, 3.55, 0.0)),
                (
                    Vec3::new(side + 2.0, 1.35, 2.35),
                    Vec3::new(side + 2.0, 0.55, 0.0),
                ),
                (
                    Vec3::new(-side + 1.6, 1.7, 12.0),
                    Vec3::new(-side, 1.3, 16.0),
                ),
                (Vec3::new(2.0, 1.7, 12.0), Vec3::new(0.0, 1.3, 16.0)),
                (Vec3::new(side - 1.6, 1.7, 12.0), Vec3::new(side, 1.3, 16.0)),
                (Vec3::new(-5.0, 2.0, 26.0), Vec3::new(0.0, 2.0, 0.0)),
                (Vec3::new(9., 4.65, 24.), Vec3::new(6., 3.2, 8.)),
                (Vec3::new(10.9, 1.65, 27.), Vec3::new(6., 1.4, 17.)),
                (Vec3::new(-6., 1.7, -9.), Vec3::new(-6., 3.8, -23.)),
            ]
        }
        MapId::AssemblyWorks => vec![
            // The assembly floor from the west, under the mezzanine ramp: the bridge, the
            // cradle under it and the south mezzanine beyond.
            (Vec3::new(-14.0, 2.0, 2.0), Vec3::new(0.0, 2.5, 0.0)),
            // On the bridge, north toward the mezzanine, its parapet and the low cover.
            (Vec3::new(1.0, 5.0, 9.0), Vec3::new(0.0, 4.0, -8.0)),
            // From the north mezzanine east toward the work platforms and the crane tower.
            (Vec3::new(-6.0, 5.0, -15.0), Vec3::new(21.0, 4.0, -22.0)),
            // From the floor north up the work platforms to the crane and its mast.
            (Vec3::new(9.0, 2.0, -15.0), Vec3::new(20.0, 4.0, -22.0)),
            // Through the doorway into the north bay.
            (Vec3::new(-8.0, 2.0, -12.0), Vec3::new(-8.5, 1.5, -24.0)),
            // A charging bay in the east wall, from the floor.
            (Vec3::new(18.0, 2.0, -6.0), Vec3::new(27.0, 1.5, -11.0)),
            // The loading ramp up onto the bridge's east edge, from the floor east of it.
            (Vec3::new(19.0, 2.0, -3.0), Vec3::new(0.0, 3.5, -7.0)),
            // The bay's west doorway, from the floor west of the mezzanine ramp.
            (Vec3::new(-20.0, 2.0, -9.0), Vec3::new(-26.0, 1.5, -20.0)),
            // The assembly line under the bridge from the south-west: the cradle, the arm
            // reaching into it and the conveyor leading north (asset-tooling#838).
            (Vec3::new(-6.0, 1.8, 5.0), Vec3::new(0.0, 1.0, -2.0)),
            // The assembly arm under the north mezzanine's open end, from the floor.
            (Vec3::new(2.0, 1.8, -10.0), Vec3::new(4.5, 1.2, -17.0)),
        ],
        MapId::ProvingCell => vec![
            // The test floor from the south-east: the stage, its north ramp and the north
            // gallery beyond.
            (Vec3::new(10.0, 2.0, 1.0), Vec3::new(0.0, 2.5, -5.0)),
            // On the stage, north toward the gallery and its low cover.
            (Vec3::new(-1.0, 4.0, 1.5), Vec3::new(-3.0, 3.5, -14.0)),
            // From the north gallery's deck east toward the control booth.
            (Vec3::new(-9.0, 5.0, -14.0), Vec3::new(12.0, 2.0, -9.0)),
            // Through the booth's south doorway to its blast screen.
            (Vec3::new(12.5, 1.8, -6.2), Vec3::new(13.0, 1.5, -12.0)),
            // The passage under the north gallery, west toward its screened end.
            (Vec3::new(5.0, 1.8, -13.5), Vec3::new(-14.0, 1.5, -15.0)),
            // The floor west of the stage: the assembly line, the jump pad and the gallery's ramp.
            (Vec3::new(-5.5, 2.2, 1.5), Vec3::new(-10.0, 2.0, -9.0)),
            // The test bay in the east wall, from the floor.
            (Vec3::new(7.0, 2.0, 1.0), Vec3::new(15.0, 1.5, -4.0)),
        ],
        MapId::Drydock => vec![
            // The corridor from its north end: the gantries along both hulls and the crane
            // pylon in the middle.
            (Vec3::new(2.0, 3.0, -36.0), Vec3::new(0.0, 2.5, 0.0)),
            // From the freighter's (west) gantry across the corridor to the cutter's bridge.
            (Vec3::new(-14.0, 6.0, 8.0), Vec3::new(20.0, 6.5, -8.0)),
            // A gangway from the west gantry over the shoulder onto the foredeck.
            (Vec3::new(-11.0, 6.0, -4.0), Vec3::new(-22.0, 4.0, -10.0)),
            // On the west foredeck, south up its ramp to the stern deck and its mast.
            (Vec3::new(-21.0, 6.5, -12.0), Vec3::new(-22.0, 6.0, 10.0)),
            // From the west stern deck over the corridor: the east foredeck and its gantry.
            (Vec3::new(-22.0, 8.0, 26.0), Vec3::new(14.0, 3.0, 4.0)),
            // The west outer lane from the north: its containers, the jump pad and the hull.
            (Vec3::new(-34.0, 2.2, -30.0), Vec3::new(-30.0, 2.0, 0.0)),
            // The bow lane, east past the bow's container toward the corridor.
            (Vec3::new(-37.0, 2.2, -36.0), Vec3::new(0.0, 2.0, -31.0)),
            // (shooter#153) The cutter's prow step from the foot of its gantry's bow ramp: the
            // step, its ramp up onto the foredeck and the bridge beyond.
            (Vec3::new(8.0, 2.5, 34.0), Vec3::new(22.0, 2.5, 14.0)),
            // On the cutter's bridge, west across the corridor to the freighter's stern deck.
            (Vec3::new(22.5, 8.0, -4.0), Vec3::new(-22.0, 6.0, 20.0)),
            // The cutter's profile from the east outer lane: prow step, foredeck, bridge and its
            // bulkhead, after deck.
            (Vec3::new(37.0, 3.0, 36.0), Vec3::new(22.0, 4.0, -10.0)),
            // The freighter's profile from the west outer lane: its foredeck and the high stern
            // castle, the pad onto it by the container.
            (Vec3::new(-37.0, 3.0, -36.0), Vec3::new(-22.0, 4.0, 10.0)),
            // The freighter's engine nozzles from its stern lane (asset-tooling#839).
            (Vec3::new(-14.0, 2.0, 35.0), Vec3::new(-22.0, 2.0, 29.0)),
            // The cutter's livery plates under its gantry, from the corridor floor.
            (Vec3::new(8.0, 2.0, 0.0), Vec3::new(20.0, 5.5, -8.0)),
            // The cutter's bridge and its window band, from the crane pylon's top.
            (Vec3::new(2.5, 9.8, -2.0), Vec3::new(20.5, 6.5, -8.0)),
            // The docking clamps midships against the cutter's hull in the east outer lane.
            (Vec3::new(33.0, 2.2, 8.0), Vec3::new(29.0, 2.0, 0.0)),
        ],
        _ => vec![(Vec3::new(0.0, 2.0, 10.0), Vec3::new(0.0, 2.0, 0.0))],
    }
}

/// Besides the overview and the map's [`views`] it writes close views of three of its damageable
/// placeables (`placeable-<id>.ppm`, shooter#60); with `broken` every damageable placeable is
/// drawn as the kit's broken variant, as a snapshot naming it broken has it drawn.
fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let map: MapId = args
        .next()
        .map_or(Ok(MapId::AssemblyWorks), |id| id.parse())
        .map_err(|error| error.to_string())?;
    let out = std::path::PathBuf::from(args.next().unwrap_or_else(|| "target/arena-views".into()));
    let mode = args.next();
    let broken = mode.as_deref() == Some("broken");
    let thumbnail = mode.as_deref() == Some("thumbnail");
    std::fs::create_dir_all(&out).map_err(|error| error.to_string())?;
    let mut gpu = if thumbnail {
        Gpu::offscreen(2 * THUMBNAIL.0, 2 * THUMBNAIL.1)?
    } else {
        Gpu::offscreen(SIZE.0, SIZE.1)?
    };
    let arena = map.arena();
    let art = ArenaArt::new(&mut gpu.world, robots::load::read_arena()?)?;
    let placed = shooter_client::scene::build_map(&mut gpu.world, map, &arena, Some(&art))
        .placed
        .ok_or("the map is not kit-built")?;
    // Lifts half a round on: the Foundry's west car waits above, its east car below.
    let mut machinery = arena.machinery.clone();
    machinery.clock = machinery.lifts.first().map_or(0, |lift| lift.round() / 2);
    ArenaArt::run(&mut gpu.world, &placed, &machinery, 1.0);
    let modules: Vec<_> = arena
        .module_pads
        .iter()
        .map(|pad| {
            let p = pad.center;
            #[allow(clippy::cast_precision_loss)]
            (
                Vec3::new(p.x as f32, p.y as f32, p.z as f32) * 0.01,
                pad.module(),
            )
        })
        .collect();
    let mut actors = shooter_client::scene::Actors::new(&mut gpu.world);
    actors.lay(&mut gpu.world, map, &arena);
    actors.update(&mut gpu.world, &[], &[], &modules, &[], None, 0.0);
    // `broken`: every damageable placeable drawn as the host draws it once it breaks.
    let scenery = Scenery::of(&arena);
    if broken {
        let state: Vec<PlaceableState> = scenery
            .placeables()
            .iter()
            .filter(|placeable| placeable.damageable())
            .map(|placeable| PlaceableState {
                id: placeable.id,
                health: 0,
            })
            .collect();
        art.show(&mut gpu.world, &placed, &state);
    }
    let mut robots = Robots::new(&mut gpu.world, robots::load::read()?)?;
    let views_of: Vec<RobotView> = arena
        .spawn_points()
        .iter()
        .enumerate()
        .map(|(slot, spawn)| {
            #[allow(clippy::cast_precision_loss)]
            let feet = Vec3::new(
                spawn.feet.x as f32,
                spawn.feet.y as f32,
                spawn.feet.z as f32,
            ) * 0.01;
            let yaw = f32::from(spawn.yaw) / 65_536.0 * std::f32::consts::TAU;
            RobotView {
                slot: u8::try_from(slot).unwrap_or(0),
                build: STANDARD,
                state: RobotState {
                    center: feet + Vec3::Y * robots::pose::HALF_HEIGHT,
                    forward: Vec3::new(yaw.sin(), 0.0, yaw.cos()),
                    velocity: Vec3::ZERO,
                    hook: None,
                    since_fired: f32::INFINITY,
                    fired: Instance::new(7, Weapon::EnergyRifle),
                    tube: 0,
                    recent: robots::pose::Recent::NONE,
                    held: Instance::new(7, Weapon::EnergyRifle),
                    energy: 1.0,
                    swing: None,
                    dead_for: None,
                },
                glow: 0.0,
                highlight: None,
                parts: PartStates::default(),
            }
        })
        .collect();
    robots.update(&mut gpu.world, &views_of, 0.0)?;
    robots.update(&mut gpu.world, &views_of, 0.0)?;
    #[allow(clippy::cast_precision_loss)]
    let half = arena.half_size as f32 * 0.01;
    if thumbnail {
        return write_thumbnail(&mut gpu, map, half, &out);
    }
    let overview = shooter_client::scene::interior_view(map, 0.).unwrap_or((
        Vec3::new(0.0, 1.9 * half, 0.75 * half),
        Vec3::new(0.0, 0.0, 0.0),
    ));
    let shots = std::iter::once(("overview".to_owned(), overview)).chain(
        views(map)
            .into_iter()
            .enumerate()
            .map(|(index, view)| (format!("view-{}", index + 1), view)),
    );
    // Close views of a few of its damageable placeables (shooter#60), spread through their ID
    // order: what breaks, whole or (with `broken`) as the kit's broken variant.
    let damageable: Vec<u16> = scenery
        .placeables()
        .iter()
        .filter(|placeable| placeable.damageable())
        .map(|placeable| placeable.id)
        .collect();
    let close = (0..3)
        .filter_map(|third| damageable.get(third * damageable.len() / 3))
        .map(|id| {
            let [min, max] = arena.placements[usize::from(*id)].bounds();
            #[allow(clippy::cast_precision_loss)]
            let center = Vec3::new(
                (min.x + max.x) as f32,
                (min.y + max.y) as f32,
                (min.z + max.z) as f32,
            ) * 0.005;
            (
                format!("placeable-{id}"),
                (center + Vec3::new(2.4, 1.8, 3.2), center),
            )
        });
    let mut shots: Vec<_> = shots.chain(close).collect();
    if mode.as_deref() == Some("workshop") {
        let anchor = arena
            .repair_anchors
            .iter()
            .min_by_key(|p| p.z)
            .ok_or("no workshop")?;
        #[allow(clippy::cast_precision_loss)]
        let at = Vec3::new(anchor.x as f32 * 0.01, 1.8, anchor.z as f32 * 0.01);
        shots = vec![
            ("doors".into(), (at + Vec3::new(1.0, 0.4, 10.0), at)),
            (
                "inside".into(),
                (at - Vec3::new(2.4, 0., 5.2), at + Vec3::X),
            ),
        ];
    }
    if mode.as_deref() == Some("stations") {
        shots = arena
            .stations
            .iter()
            .enumerate()
            .flat_map(|(index, station)| {
                let c = station.center;
                #[allow(clippy::cast_precision_loss)]
                let at = Vec3::new(c.x as f32, c.y as f32, c.z as f32) * 0.01;
                let inward = Vec3::new(-at.x.signum(), 0.0, -at.z.signum());
                let look = at + Vec3::Y * 0.9;
                let name = format!("{index:02}-{}", station.resource.key());
                [
                    (name.clone(), (at + inward * 3.4 + Vec3::Y * 2.2, look)),
                    (
                        name + "-side",
                        (at + Vec3::new(inward.x * 5.5, 1.7, inward.z * 1.5), look),
                    ),
                ]
            })
            .collect();
    }
    for (name, (eye, target)) in shots {
        let lighting = shooter_client::scene::Lighting::of(map);
        let mut scene =
            shooter_client::scene::frame(eye, (target - eye).normalize(), Vec::new(), &lighting);
        gpu.set_lighting(lighting);
        gpu.render(&mut scene, &[], 0)?;
        let (width, height, pixels) = gpu.read_frame()?;
        let path = out.join(format!("{name}.ppm"));
        shooter_client::write_ppm(&path, width, height, &pixels)?;
        println!("{}", path.display());
    }
    Ok(())
}
