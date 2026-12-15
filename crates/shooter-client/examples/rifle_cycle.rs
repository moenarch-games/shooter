//! Record the standard robot holding fire through a reload or thermal shutdown.
//! Pass an output directory and optionally `laser` for the same view with a laser.
//! Encode frame-%04d.ppm at 60 fps.
use render_engine::glam::Vec3;
use shooter_client::{
    effects::Effects,
    gpu::Gpu,
    overlay::{Overlay, Vitals},
    robots::{self, Frames, PartStates, RobotState, RobotView, Robots},
    scene::{self, Lighting, METRES_PER_UNIT},
};
use shooter_sim::{Arena, Event, Intent, Session, Weapon, robot::STANDARD};

fn main() -> Result<(), String> {
    let dir = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "target/rifle-cycle".into()),
    );
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut gpu = Gpu::offscreen(1280, 720)?;
    let mut arena = Arena::greybox();
    arena.posts.clear();
    arena.spawn_yaw = 0;
    arena.spawns.truncate(1);
    arena.spawns[0].yaw = 0;
    scene::build(&mut gpu.world, &arena, None);
    let mut session = Session::new(arena).map_err(|e| e.to_string())?;
    let laser = std::env::args().nth(2).as_deref() == Some("laser");
    let mut build = STANDARD;
    if laser {
        use shooter_sim::robot::{
            BETA,
            parts::{ENERGY_RIFLE, LASER},
        };
        let mut candidate = STANDARD.candidate();
        let gun = candidate
            .parts
            .iter_mut()
            .find(|p| p.kind == ENERGY_RIFLE.id.0)
            .ok_or("no energy rifle on standard")?;
        gun.kind = LASER.id.0;
        build = BETA.validate(&candidate).map_err(|e| format!("{e:?}"))?;
    }
    let weapon = if laser {
        Weapon::Laser
    } else {
        Weapon::EnergyRifle
    };
    session.rebuild(0, build).map_err(|e| e.to_string())?;
    let mut robots = Robots::new(&mut gpu.world, robots::load::read()?)?;
    let mut effects = Effects::new(&mut gpu.world);
    let mut overlay = Overlay::default();
    let mut since = f32::INFINITY;
    let mut shots = 0;
    let mut locked = false;
    let lighting = Lighting::ASSEMBLY_WORKS;
    gpu.set_grade(lighting.grade);
    let dt = 1. / 60.;
    let mut origin = None;
    for frame in 0u16..420 {
        session
            .tick(Intent {
                select: Some(weapon.into()),
                fire: (50..348).contains(&frame),
                ..Intent::IDLE
            })
            .map_err(|e| e.to_string())?;
        let me = session.local();
        let held = me.arsenal.held;
        assert_eq!(held.weapon, weapon);
        since += dt;
        for event in &session.events {
            if let Event::Fired {
                slot: 0,
                weapon: fired,
                ..
            } = event
                && *fired == weapon
            {
                since = 0.;
                shots += 1;
            }
        }
        let center = Vec3::from(me.center()) * METRES_PER_UNIT;
        let frames = Frames::of_robot(&session.mechanics, 0, center);
        let loads = me.arsenal.loads_at(session.ticks());
        let load = loads.get(held.part);
        let busy = matches!(load, shooter_sim::weapons::Load::Reloading(_)) || load.heat().1;
        if locked != busy {
            locked = busy;
            println!("frame {frame}, shots {shots}, load {load:?}");
        }
        let view = RobotView {
            slot: 0,
            build: me.build,
            glow: 0.,
            highlight: None,
            state: RobotState {
                center,
                forward: Vec3::Z,
                velocity: Vec3::ZERO,
                hook: None,
                since_fired: since,
                fired: held,
                tube: 0,
                recent: Default::default(),
                held,
                energy: me.energy as f32 / me.pool().capacity.max(1) as f32,
                swing: None,
                dead_for: None,
            },
            parts: PartStates {
                loads,
                bullets: Some(me.ammo[shooter_sim::robot::Ammo::Bullets.index()]),
                frames: frames.as_ref(),
                ..Default::default()
            },
        };
        let drawn = robots.update(&mut gpu.world, &[view], dt)?;
        let muzzle = drawn[0]
            .muzzles
            .iter()
            .find(|m| m.weapon == weapon)
            .ok_or("missing weapon")?;
        if frame == 0 {
            println!("center {center:?} muzzle {muzzle:?} held {held:?}");
        }
        effects.play(&mut gpu.world, &session.events, |_, _| Some(*muzzle));
        let base = *origin.get_or_insert(muzzle.position);
        let side = (base.x - center.x).signum();
        let time = f32::from(frame);
        let t = (time / 100.).clamp(0., 1.);
        let t = t * t * (3. - 2. * t);
        let focus = base - Vec3::Z * 0.115;
        let orbit = ((time - 100.) / 230.).clamp(0., 1.);
        let orbit = orbit * orbit * (3. - 2. * orbit);
        let pull = ((time - 308.) / 112.).clamp(0., 1.);
        let pull = pull * pull * (3. - 2. * pull);
        let eye = focus
            + Vec3::new(
                side * (1.9 - 1.33 * t + 0.8 * pull),
                0.66 - 0.45 * t + 0.15 * pull,
                -1.15 + 1.22 * t + 0.18 * orbit - 1.4 * pull,
            );
        let mut scene = scene::frame(
            eye,
            (focus - eye).normalize(),
            effects.lights(dt, &[], &[]),
            &lighting,
        );
        scene.camera.fov_y = 0.56;
        let hud = overlay.draw(Some(&Vitals::of(me, session.ticks())), 1280, 720, dt);
        gpu.render(&mut scene, &hud, 1)?;
        let (w, h, pixels) = gpu.read_frame()?;
        shooter_client::write_ppm(&dir.join(format!("frame-{frame:04}.ppm")), w, h, &pixels)?;
    }
    println!("{shots} shots");
    Ok(())
}
