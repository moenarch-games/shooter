//! Films a robot through a hall's machinery in a running match ([`Ride`]). In the Foundry: up on
//! the west lift, along the passage roof, over the furnace crossing, down onto the casting line
//! and back to the middle. In the Reactor: up on the west lift, onto the gallery, off a gangway
//! and once round the core on its walkway. The camera looks from inside the hall, so the deck,
//! the treads and the robot's feet stay in view.
//!
//! ```text
//! cargo run -p shooter-client --release --example machinery_ride -- [<map> [<directory> [<ticks a frame>]]]
//! ```
//!
//! writes `frame-0000.ppm`, … (default `foundry`, `target/machinery-ride`, every second tick:
//! 30 fps).
use render_engine::glam::Vec3;
use shooter_client::arena_art::ArenaArt;
use shooter_client::gpu::Gpu;
use shooter_client::robots::{self, Frames, PartStates, RobotState, RobotView, Robots};
use shooter_client::scene::{self, Lighting, METRES_PER_UNIT};
use shooter_sim::machinery::Stop;
use shooter_sim::robot::STANDARD;
use shooter_sim::{Intent, MapId, Rules, Session};

/// One map's ride: up on its west lift, then down onto its belts.
struct Ride {
    /// The west lift's place on X (units).
    lift: f32,
    /// Where it walks once the lift is up (units), the last down onto a belt.
    route: &'static [[f32; 2]],
    /// How long the film goes on after that (ticks), once it is `below` this height (units).
    after: u32,
    below: f32,
    /// Where the camera stands from a robot at the given place (metres) on this leg.
    camera: fn(usize, Vec3) -> Vec3,
}

impl Ride {
    fn of(map: MapId) -> Result<Self, String> {
        // From the hall's middle side of the robot, a little behind the way it will go.
        Ok(match map {
            MapId::Foundry => Self {
                lift: -1600.,
                route: &[
                    [-1600., -1450.],
                    [-1430., -1600.],
                    [-60., -1600.],
                    [-60., -1450.],
                    [-60., -1300.],
                ],
                after: 60,
                below: 10.,
                camera: |leg, at| {
                    if leg == 0 && at.z > -2. {
                        Vec3::new(6.4, 1.5, 0.9)
                    } else if leg < 2 {
                        Vec3::new(5.8, 2.2, 2.6)
                    } else {
                        Vec3::new(4.6, 2.3, if leg < 4 { 5.6 } else { -3.4 })
                    }
                },
            },
            MapId::Reactor => Self {
                lift: -2000.,
                route: &[
                    [-2000., -400.],
                    [-1230., -400.],
                    [-1200., 0.],
                    [-640., 0.],
                    [-440., 0.],
                ],
                after: 840,
                below: 100.,
                camera: |leg, at| {
                    if leg < 2 {
                        Vec3::new(3.6, 1.6, 6.2)
                    } else if leg < 5 {
                        Vec3::new(-3.2, 2.1, 5.4)
                    } else {
                        // Round the core with it, from the court.
                        (at * Vec3::new(1., 0., 1.)).normalize() * 4.6 + Vec3::Y * 1.1
                    }
                },
            },
            _ => return Err(format!("no ride through {map}")),
        })
    }
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let map = args.next().map_or(Ok(MapId::Foundry), |id| {
        id.parse()
            .map_err(|e: shooter_sim::UnknownMap| e.to_string())
    })?;
    let ride = Ride::of(map)?;
    let dir = std::path::PathBuf::from(
        args.next()
            .unwrap_or_else(|| "target/machinery-ride".into()),
    );
    let every: u32 = args.next().and_then(|n| n.parse().ok()).unwrap_or(2);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut gpu = Gpu::offscreen(960, 540)?;
    let art = ArenaArt::new(&mut gpu.world, robots::load::read_arena()?)?;
    let placed = scene::build_map(&mut gpu.world, map, &map.arena(), Some(&art))
        .placed
        .ok_or("the map is not kit-built")?;
    let mut robots = Robots::new(&mut gpu.world, robots::load::read()?)?;
    let lighting = Lighting::of(map);
    gpu.set_lighting(lighting);

    let mut session = Session::on_map(map, Rules::solo()).map_err(|e| e.to_string())?;
    session.rebuild(0, STANDARD).map_err(|e| e.to_string())?;
    session
        .stand(0, [ride.lift, 0., 0.])
        .map_err(|e| e.to_string())?;
    // Skip most of the wait below.
    for _ in 0..session.arena.machinery.lifts[0].dwell - 40 {
        session.tick(Intent::IDLE).map_err(|e| e.to_string())?;
    }
    let mut next = 0;
    let mut frame = 0;
    let mut looks = None;
    let mut delivered = 0;
    while delivered < ride.after && session.ticks() < 60 * 60 {
        let feet = session.local().feet();
        let machinery = &session.arena.machinery;
        let waits =
            next == 0 && feet[2] > -100. && machinery.lifts[0].stop(machinery.clock) != Stop::Upper;
        let mut intent = Intent::IDLE;
        if let Some(&[x, z]) = ride.route.get(next).filter(|_| !waits) {
            let (dx, dz) = (x - feet[0], z - feet[2]);
            // The last leg ends on the belt, not in the air above it.
            if dx.hypot(dz) < 45. && (next + 1 < ride.route.len() || feet[1] < 150.) {
                next += 1;
            }
            #[allow(clippy::cast_possible_truncation)]
            let yaw = shooter_sim::trig::yaw_from_vector(dx as i32, dz as i32).unwrap_or(0);
            intent = Intent {
                forward: 1,
                yaw,
                ..Intent::IDLE
            };
        }
        session.tick(intent).map_err(|e| e.to_string())?;
        delivered += u32::from(next == ride.route.len() && feet[1] < ride.below);
        if !session.ticks().is_multiple_of(every) {
            continue;
        }
        let me = session.local();
        let center = Vec3::from(me.center()) * METRES_PER_UNIT;
        let frames = Frames::of_robot(&session.mechanics, 0, center);
        let held = me.arsenal.held;
        let yaw = f32::from(me.heading()) / 65_536.0 * std::f32::consts::TAU;
        let view = RobotView {
            slot: 0,
            build: me.build,
            glow: 0.,
            highlight: None,
            state: RobotState {
                center,
                forward: Vec3::new(yaw.sin(), 0., yaw.cos()),
                velocity: Vec3::from(me.velocity()) * METRES_PER_UNIT,
                hook: None,
                since_fired: f32::INFINITY,
                fired: held,
                tube: 0,
                recent: robots::pose::Recent::NONE,
                held,
                energy: 1.,
                swing: None,
                dead_for: None,
            },
            parts: PartStates {
                frames: frames.as_ref(),
                ..PartStates::default()
            },
        };
        #[allow(clippy::cast_precision_loss)]
        robots.update(&mut gpu.world, &[view], every as f32 / 60.)?;
        ArenaArt::run(&mut gpu.world, &placed, &session.arena.machinery, 1.0);
        let aim = center + (ride.camera)(next, center);
        let from: &mut (Vec3, Vec3) = looks.get_or_insert((aim, center));
        #[allow(clippy::cast_precision_loss)]
        let ease = 0.02 * every as f32;
        from.0 += (aim - from.0) * ease;
        from.1 += (center - from.1) * (3. * ease).min(1.);
        let mut scene = scene::frame(from.0, (from.1 - from.0).normalize(), Vec::new(), &lighting);
        gpu.render(&mut scene, &[], 0)?;
        let (width, height, pixels) = gpu.read_frame()?;
        let path = dir.join(format!("frame-{frame:04}.ppm"));
        shooter_client::write_ppm(&path, width, height, &pixels)?;
        frame += 1;
    }
    println!(
        "{frame} frames, {} ticks, feet {:?}",
        session.ticks(),
        session.local().feet()
    );
    Ok(())
}
