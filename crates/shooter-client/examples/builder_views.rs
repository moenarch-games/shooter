//! The robot builder (shooter#57, shooter#124) drawn offscreen through the client's own path,
//! with the pinned kits (`scripts/fetch-robot-kit.sh`): the bench before the match, a part in
//! hand previewed on a socket it fits, snapping on a crowded face, a part in hand turned about
//! each axis, a placement the rules refuse for a taken cell, a placement on a turned parent, a
//! part selected again after placing, a selected weapon, the rail rack with its long rail
//! selected (shooter#126), the controls panel, the saved builds panel (shooter#140), an
//! over-budget build, a build between lives, the steer-car in the Workshop (shooter#170) and the
//! Workshop on a phone.
//! Writes PPM images to the directory given (default `target/builder-views`).

use shooter_client::builder::pictures::Pictures;
use shooter_client::builder::saved::MemoryBuilds;
use shooter_client::builder::view::{Builder, Demo, ShelfEdit, Stage, Tab, Target};
use shooter_client::gpu::Gpu;
use shooter_client::robots::{self, Robots};
use shooter_sim::robot::parts::{
    BATTERY, BEAM_LONG, CHASSIS_L, CHASSIS_M, CHASSIS_S, LEG, RAIL_GUN, ROCKET_LAUNCHER, SENSOR,
    TRACK,
};
use shooter_sim::robot::{ARMORY, Face, HEAVY, Orientation, PartId, STANDARD, STEER_CAR};
use winit::keyboard::KeyCode;

const SIZE: (u32, u32) = (1280, 720);
/// A phone held sideways: 915 × 412 CSS pixels, two pixels each.
const PHONE: (u32, u32) = (1830, 824);

/// Two frames of `builder` (the first lays the robot out, the second poses it), the second
/// written to `path`.
fn shoot(
    gpu: &mut Gpu,
    robots: &mut Robots,
    builder: &mut Builder,
    path: &std::path::Path,
) -> Result<(), String> {
    for _ in 0..2 {
        let (mut scene, ui) = builder.frame(Some((&mut gpu.world, robots)), SIZE.0, SIZE.1, 0.0);
        gpu.render(&mut scene, &ui, 0)?;
    }
    let (width, height, pixels) = gpu.read_frame()?;
    shooter_client::write_ppm(path, width, height, &pixels)?;
    println!("{}", path.display());
    Ok(())
}

/// A builder on `build` holding `kind`, seen from `azimuth` and `elevation`, with the pointer on
/// `socket` of `part` (the frame before lays the sockets out).
fn pointing(
    build: shooter_sim::Assembly,
    kind: &shooter_sim::robot::PartType,
    (azimuth, elevation): (f32, f32),
    part: PartId,
    socket: Option<shooter_sim::robot::SocketId>,
) -> Result<Builder, String> {
    let mut builder = Builder::new(build, Stage::Setup);
    builder.bench.hand = Some(kind.id);
    builder.look_from(azimuth, elevation);
    builder.frame(None, SIZE.0, SIZE.1, 0.0);
    let socket = socket.ok_or("no such socket")?;
    if !builder.point_at(part, socket) {
        return Err(format!("{part:?} {socket:?} is not seen"));
    }
    Ok(builder)
}

fn main() -> Result<(), String> {
    let out = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "target/builder-views".into()),
    );
    std::fs::create_dir_all(&out).map_err(|error| error.to_string())?;
    let on_phone = std::env::args().nth(2).as_deref() == Some("phone");
    let size = if on_phone { PHONE } else { SIZE };
    let mut gpu = Gpu::offscreen(size.0, size.1)?;
    let mut robots = Robots::new(&mut gpu.world, robots::load::read()?)?;
    if std::env::args().nth(2).as_deref() == Some("reactions") {
        // Resume at a complete part so no animation state depends on an
        // earlier render. Keep frame numbers stable across batches.
        let skip = std::env::args()
            .nth(3)
            .map(|s| s.parse::<usize>().map_err(|e| e.to_string()))
            .transpose()?
            .unwrap_or(0);
        let mut frame = 0;
        let mut clip = 0;
        let mut record = |builder: &mut Builder, armory: bool| -> Result<(), String> {
            let actions = if armory {
                [(KeyCode::Digit6, 60), (KeyCode::Digit7, 90)]
            } else {
                [(KeyCode::Digit7, 60), (KeyCode::Digit8, 90)]
            };
            clip += 1;
            if clip <= skip {
                frame += actions.iter().map(|(_, count)| count).sum::<usize>();
                return Ok(());
            }
            for (key, count) in actions {
                if armory {
                    builder.key(key);
                }
                for i in 0..count {
                    // The Armory already includes half a second of lead-in.
                    if !armory && i == 15 {
                        builder.key(key);
                    }
                    let (mut scene, ui) = builder.frame(
                        Some((&mut gpu.world, &mut robots)),
                        SIZE.0,
                        SIZE.1,
                        1. / 30.,
                    );
                    gpu.render(&mut scene, &ui, 0)?;
                    let (width, height, pixels) = gpu.read_frame()?;
                    shooter_client::write_ppm(
                        &out.join(format!("frame-{frame:04}.ppm")),
                        width,
                        height,
                        &pixels,
                    )?;
                    frame += 1;
                }
            }
            Ok(())
        };
        let mut builder = Builder::new(STANDARD, Stage::Workshop);
        builder.act(Target::Armory);
        for modification in shooter_sim::robot::BETA.mods {
            let kind = shooter_sim::robot::BETA
                .parts
                .iter()
                .find(|p| {
                    !p.special
                        && shooter_client::builder::weapon_of(p)
                            .is_some_and(|w| modification.fits.contains(&w))
                })
                .ok_or("no compatible weapon")?;
            builder.act(Target::Inspect(kind.id));
            builder.act(Target::Configure(Some(modification.id)));
            record(&mut builder, true)?;
        }
        let mut bench = Builder::new(STANDARD, Stage::Workshop);
        bench.wheel(1.);
        for (id, angle) in [(2, 0.95), (5, 0.91), (0, 2.4)] {
            bench.look_from(angle, 0.2);
            bench.bench.selected = Some(PartId(id));
            record(&mut bench, false)?;
        }
        return Ok(());
    }
    if let Some(mode @ ("transitions" | "actions")) = std::env::args().nth(2).as_deref() {
        use shooter_sim::Weapon;
        let mut builder = Builder::new(STANDARD, Stage::Workshop);
        builder.act(Target::Armory);
        let mut frame = 0;
        let clips = [
            (Weapon::EnergyRifle, Demo::Attach, 42),
            (Weapon::EnergyRifle, Demo::Fire, 52),
            (Weapon::EnergyRifle, Demo::Reload, 70),
            (Weapon::EnergyRifle, Demo::Detach, 42),
            (Weapon::Shotgun, Demo::Fire, 52),
            (Weapon::PumpGun, Demo::Reload, 82),
            (Weapon::RailGun, Demo::Reload, 60),
            (Weapon::Grapple, Demo::Fire, 58),
            (Weapon::EnergyBlade, Demo::Fire, 42),
            (Weapon::RocketLauncher, Demo::Fire, 56),
            (Weapon::Laser, Demo::Fire, 48),
            (Weapon::Laser, Demo::Reload, 60),
            (Weapon::AcidSprayer, Demo::Fire, 46),
            (Weapon::Flamethrower, Demo::Reload, 46),
            (Weapon::Flamethrower, Demo::Destroy, 48),
            (Weapon::RailGun, Demo::Destroy, 48),
        ];
        let all: Vec<_> = Weapon::ALL
            .into_iter()
            .flat_map(|w| Demo::ALL.map(|action| (w, action, 1)))
            .collect();
        for &(weapon, action, count) in if mode == "actions" {
            all.as_slice()
        } else {
            &clips
        } {
            let kind = shooter_sim::robot::BETA
                .parts
                .iter()
                .find(|p| p.kind == shooter_sim::robot::Kind::Weapon(weapon))
                .ok_or("missing weapon")?;
            builder.act(Target::Inspect(kind.id));
            if weapon == Weapon::EnergyRifle {
                builder.act(Target::Configure(Some(shooter_sim::robot::LONG_BARREL)));
            }
            builder.act(Target::Demo(action));
            if mode == "actions" {
                for _ in 0..2 {
                    builder.frame(Some((&mut gpu.world, &mut robots)), SIZE.0, SIZE.1, 0.25);
                }
            }
            for _ in 0..count {
                let dt = if mode == "actions" {
                    match action {
                        Demo::Corrode => 0.52,
                        Demo::Destroy => 0.17,
                        Demo::Reload => 0.25,
                        Demo::Fire => 0.016,
                        _ => 0.06,
                    }
                } else {
                    1. / 30.
                };
                let (mut scene, ui) =
                    builder.frame(Some((&mut gpu.world, &mut robots)), SIZE.0, SIZE.1, dt);
                gpu.render(&mut scene, &ui, 0)?;
                let (width, height, pixels) = gpu.read_frame()?;
                let name = if mode == "actions" {
                    format!("{}-{action:?}.ppm", kind.key)
                } else {
                    format!("frame-{frame:04}.ppm")
                };
                shooter_client::write_ppm(&out.join(name), width, height, &pixels)?;
                frame += 1;
            }
        }
        return Ok(());
    }
    if std::env::args().nth(2).as_deref() == Some("cycles") {
        let mut builder = Builder::new(STANDARD, Stage::Workshop);
        builder.act(Target::Armory);
        let mut frame = 0;
        for kind in shooter_sim::robot::BETA.parts {
            let shooter_sim::robot::Kind::Weapon(weapon) = kind.kind else {
                continue;
            };
            builder.act(Target::Inspect(kind.id));
            if weapon == shooter_sim::Weapon::EnergyRifle {
                builder.act(Target::Configure(Some(shooter_sim::robot::LONG_BARREL)));
            }
            builder.cursor_moved(590., 360.);
            builder.mouse(false, true);
            for tick in 0..60u16 {
                let orbit = (std::f32::consts::TAU * f32::from(tick) / 60.).sin();
                builder.cursor_moved(590. + orbit * 43., 360. + orbit * 11.);
                let (mut scene, ui) = builder.frame(
                    Some((&mut gpu.world, &mut robots)),
                    SIZE.0,
                    SIZE.1,
                    1. / 30.,
                );
                gpu.render(&mut scene, &ui, 0)?;
                let (width, height, pixels) = gpu.read_frame()?;
                shooter_client::write_ppm(
                    &out.join(format!("frame-{frame:04}.ppm")),
                    width,
                    height,
                    &pixels,
                )?;
                frame += 1;
            }
            builder.cursor_moved(590., 360.);
            builder.mouse(false, false);
        }
        return Ok(());
    }
    if on_phone {
        return phone(&mut gpu, &mut robots, &out);
    }
    let pictures = std::rc::Rc::new(Pictures::new(&mut gpu.world)?);
    let mut shoot = |builder: &mut Builder, name: &str| {
        *builder = builder.clone().with_look(Some(pictures.clone()), false);
        shoot(&mut gpu, &mut robots, builder, &out.join(name))
    };

    if std::env::args().nth(2).as_deref() == Some("armory") {
        let mut builder = Builder::new(STANDARD, Stage::Workshop);
        builder.act(Target::Armory);
        for kind in shooter_sim::robot::BETA.parts {
            if let shooter_sim::robot::Kind::Weapon(weapon) = kind.kind {
                builder.act(Target::Inspect(kind.id));
                shoot(&mut builder, &format!("{}.ppm", kind.key))?;
                for m in shooter_sim::robot::BETA.mods {
                    if m.fits.contains(&weapon) {
                        builder.act(Target::Configure(Some(m.id)));
                        shoot(&mut builder, &format!("{}-{}.ppm", kind.key, m.key))?;
                    }
                }
            }
        }
        return Ok(());
    }

    // The Workshop on the steer-car (shooter#170): its wheels on steering servos.
    let mut builder = Builder::new(STEER_CAR, Stage::Workshop);
    builder.look_from(0.9, 0.35);
    shoot(&mut builder, "workshop-steer-car.ppm")?;

    // Before the match, on the standard build.
    let mut builder = Builder::new(STANDARD, Stage::Setup);
    shoot(&mut builder, "setup.ppm")?;

    // A battery in hand from behind: the sockets it fits lit, one previewed with its footprint.
    builder.bench.hand = Some(BATTERY.id);
    builder.look_from(2.6, 0.35);
    builder.frame(None, SIZE.0, SIZE.1, 0.0);
    if !builder.point_at_a_fitting_socket() {
        return Err("no socket fits the battery".into());
    }
    shoot(&mut builder, "placing.ppm")?;

    // Snapping on the crowded front: the battery on the free cell low on the right, beside the
    // blade's, previewed with its two-cell footprint.
    let front = |u, v| CHASSIS_S.socket(Face::PosX, u, v);
    let mut builder = pointing(STANDARD, &BATTERY, (0.35, 0.15), PartId(0), front(0, 0))?;
    shoot(&mut builder, "snapping.ppm")?;

    // The rail gun in hand on the back, turned a quarter about each of the socket's axes in
    // turn (R yaw, T pitch, F roll): the preview is the part as it will be placed.
    let back = CHASSIS_S.socket(Face::NegX, 0, 1);
    for (key, name) in [
        (KeyCode::KeyR, "turn-yaw.ppm"),
        (KeyCode::KeyT, "turn-pitch.ppm"),
        (KeyCode::KeyF, "turn-roll.ppm"),
    ] {
        let mut builder = pointing(STANDARD, &RAIL_GUN, (2.5, 0.3), PartId(0), back)?;
        builder.key(key);
        shoot(&mut builder, name)?;
    }

    // Refused: the battery's two cells from the front's (1, 1) reach the rifle's: in red, the
    // taken cell and the rifle marked, and the reason.
    let mut builder = pointing(STANDARD, &BATTERY, (0.35, 0.15), PartId(0), front(1, 1))?;
    shoot(&mut builder, "blocked.ppm")?;

    // A turned parent: a long beam on a large chassis' side, turned an eighth and tipped; the
    // sensor in hand snaps to the beam's turned faces.
    let mut builder = Builder::new(STANDARD, Stage::Setup);
    builder
        .bench
        .new_frame(CHASSIS_L.id)
        .map_err(|e| e.to_string())?;
    builder.bench.hand = Some(BEAM_LONG.id);
    builder.bench.turn = Orientation::canonical(Orientation::QUARTER / 2, 3_000, 0);
    let side = CHASSIS_L.socket(Face::PosY, 1, 1).ok_or("no socket")?;
    let beam = builder
        .bench
        .place(PartId(0), side)
        .map_err(|e| e.to_string())?;
    let build = *builder.bench.draft();
    let end = BEAM_LONG.socket(Face::PosX, 0, 3);
    let mut builder = pointing(build, &SENSOR, (-1.2, 0.35), beam, end)?;
    shoot(&mut builder, "turned-parent.ppm")?;

    // Selected again: a battery placed on the back, the hand dropped, the sensor turned, then
    // the battery clicked again (its box and footprint marked) and turned on its socket.
    let mut builder = pointing(STANDARD, &BATTERY, (2.6, 0.35), PartId(0), back)?;
    builder.mouse(false, true);
    let battery = builder.bench.selected.ok_or("not placed")?;
    builder.key(KeyCode::Escape);
    builder.bench.selected = Some(PartId(2));
    builder.key(KeyCode::KeyF);
    builder.bench.selected = Some(battery);
    builder.key(KeyCode::KeyR);
    shoot(&mut builder, "reselected.ppm")?;

    // The heavy build, its rail gun selected.
    let mut builder = Builder::new(HEAVY, Stage::Setup);
    builder.bench.selected = Some(PartId(7));
    shoot(&mut builder, "selected.ppm")?;

    // The rail rack (shooter#126) from its front right, its long rail selected (with the four
    // weapons it carries).
    let mut builder = Builder::new(shooter_sim::robot::RAIL_RACK, Stage::Setup);
    builder.bench.selected = Some(PartId(3));
    builder.look_from(0.6, 0.25);
    shoot(&mut builder, "rails.ppm")?;

    // The controls panel (shooter#74) on the standard build's preset, its W binding selected.
    let mut builder = Builder::new(STANDARD, Stage::Setup);
    builder.controls_open = true;
    builder.controls.selected = Some(0);
    shoot(&mut builder, "controls.ppm")?;

    // The builds panel (shooter#140) on a store in memory: three saves, the heavy one loaded
    // onto the bench, then a new name typed.
    let store = std::rc::Rc::new(MemoryBuilds::default());
    let mut builder = Builder::new(STANDARD, Stage::Setup).with_store(store);
    builder.act(Target::Builds);
    for (name, build) in [("SCOUT", STANDARD), ("TANK-2", HEAVY), ("ARMORY", ARMORY)] {
        builder.bench.load(build);
        builder.shelf.name = name.to_owned();
        builder.act(Target::Shelf(ShelfEdit::Save));
    }
    builder.act(Target::Saved(2));
    builder.shelf.name.clear();
    for code in [
        KeyCode::KeyH,
        KeyCode::KeyE,
        KeyCode::KeyA,
        KeyCode::KeyV,
        KeyCode::KeyY,
    ] {
        builder.key(code);
    }
    shoot(&mut builder, "builds.ppm")?;

    // Over the build points: invalid, Ready off.
    let mut builder = Builder::new(ARMORY, Stage::Setup);
    shoot(&mut builder, "invalid.ppm")?;

    // Between lives: a tracked medium chassis with the rail gun and rockets, built on the bench.
    let mut builder = Builder::new(STANDARD, Stage::BetweenLives);
    builder
        .bench
        .new_frame(CHASSIS_M.id)
        .map_err(|e| e.to_string())?;
    let socket = |face, u, v| CHASSIS_M.socket(face, u, v).ok_or("no socket");
    // The bazooka lies along the roof, turned a quarter to face forward (shooter#247).
    let forward = 3 * Orientation::QUARTER;
    for (kind, face, u, v, yaw) in [
        (&TRACK, Face::PosY, 0, 0, 0),
        (&TRACK, Face::NegY, 0, 0, 0),
        (&RAIL_GUN, Face::PosX, 0, 2, 0),
        (&ROCKET_LAUNCHER, Face::PosZ, 0, 1, forward),
        (&LEG, Face::NegZ, 0, 0, 0),
    ] {
        builder.bench.hand = Some(kind.id);
        builder.bench.turn = Orientation::canonical(yaw, 0, 0);
        builder
            .bench
            .place(PartId(0), socket(face, u, v)?)
            .map_err(|refusal| format!("{}: {refusal}", kind.key))?;
    }
    builder.bench.turn = Orientation::canonical(0, 0, 0);
    builder.bench.hand = None;
    builder.look_from(0.9, 0.25);
    shoot(&mut builder, "between-lives.ppm")
}

/// The Workshop on a phone held sideways ([`PHONE`]): the parts, a
/// part tapped and previewed where it fits best, a weapon selected, and the saved robots.
fn phone(gpu: &mut Gpu, robots: &mut Robots, out: &std::path::Path) -> Result<(), String> {
    let pictures = std::rc::Rc::new(Pictures::new(&mut gpu.world)?);
    let mut shoot = |builder: &mut Builder, name: &str| -> Result<(), String> {
        for _ in 0..40 {
            builder.frame(None, PHONE.0, PHONE.1, 1.0 / 30.0);
        }
        for _ in 0..2 {
            let (mut scene, ui) =
                builder.frame(Some((&mut gpu.world, robots)), PHONE.0, PHONE.1, 1.0 / 30.0);
            gpu.render(&mut scene, &ui, 0)?;
        }
        let (width, height, pixels) = gpu.read_frame()?;
        shooter_client::write_ppm(&out.join(name), width, height, &pixels)?;
        println!("{name}");
        Ok(())
    };
    let store = std::rc::Rc::new(MemoryBuilds::default());
    let mut builder = Builder::new(STANDARD, Stage::Workshop)
        .with_store(store)
        .with_look(Some(pictures), true);
    builder.resize(PHONE.0, PHONE.1);
    builder.screen(2.0, [0.0; 2]);
    shoot(&mut builder, "phone-parts.ppm")?;
    builder.act(Target::Tab(Tab::Power));
    builder.act(Target::Catalogue(BATTERY.id));
    builder.mouse(false, false);
    shoot(&mut builder, "phone-placing.ppm")?;
    builder.act(Target::Place);
    shoot(&mut builder, "phone-placed.ppm")?;
    builder.act(Target::Tab(Tab::Guns));
    builder.bench.selected = Some(PartId(7));
    shoot(&mut builder, "phone-weapon.ppm")?;
    builder.act(Target::Cancel);
    builder.shelf.name = "SCOUT".to_owned();
    builder.act(Target::Shelf(ShelfEdit::Save));
    builder.act(Target::Builds);
    shoot(&mut builder, "phone-robots.ppm")
}
