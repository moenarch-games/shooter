//! Record the catalog weapons on a long arm. Arguments: output directory,
//! optional weapon number (1-based) or "reactions", optional "stills" for framing checks.
use render_engine::glam::{Vec2, Vec3, Vec4};
use shooter_client::{
    builder::view::{Demo, TurretDemo},
    gpu::Gpu,
    robots::{self, Robots},
    scene::{self, Lighting},
    ui::{self, Item},
};
use shooter_sim::Weapon;
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

const FPS: u16 = 30;
const DT: f32 = 1. / FPS as f32;
const ORANGE: Vec4 = Vec4::new(1., 0.31, 0.038, 1.);
const STEEL: Vec4 = Vec4::new(0.39, 0.55, 0.66, 1.);

fn chapters(weapon: Weapon) -> [(Demo, u16); Demo::ALL.len()] {
    let fire = match weapon {
        Weapon::EnergyRifle | Weapon::Laser | Weapon::Flamethrower => 70,
        Weapon::Grapple => 58,
        Weapon::EnergyBlade => 36,
        Weapon::PumpGun => 48,
        Weapon::AcidSprayer => 64,
        _ => 40,
    };
    let reload = match weapon {
        Weapon::AcidSprayer => 178,
        Weapon::PumpGun => 82,
        Weapon::Laser => 86,
        Weapon::EnergyRifle => 74,
        Weapon::RailGun => 60,
        Weapon::Grapple | Weapon::EnergyBlade => 44,
        _ => 47,
    };
    [
        (Demo::Attach, 42),
        (Demo::Fire, fire),
        (Demo::Reload, reload),
        (Demo::Damage, 60),
        (Demo::Corrode, 90),
        (Demo::Detach, 43),
        (Demo::Destroy, 50),
    ]
}

fn captions(
    arm: &TurretDemo,
    number: usize,
    stage: usize,
    stages: u16,
    progress: f32,
) -> Vec<Item> {
    let mut items = Vec::new();
    let mut text = |x, y, size, color, content: &str| {
        items.extend(ui::glyphs(content, Vec2::new(x, y), size, color));
    };
    text(46., 56., 19., ORANGE, &format!("ARMORY   /   {number:02}"));
    text(44., 109., 46., Vec4::ONE, &arm.name().to_uppercase());
    text(46., 144., 20., STEEL, "LONG ARM");
    let action = arm.label().to_uppercase();
    text(
        1234. - ui::advance(&action, 32.),
        63.,
        32.,
        Vec4::ONE,
        &action,
    );
    for i in 0..stages {
        let x = 1239. - 45. * f32::from(stages - i);
        let width = if usize::from(i) < stage {
            1.
        } else if usize::from(i) == stage {
            progress
        } else {
            0.
        };
        for (portion, color) in [(1., STEEL.with_w(0.3)), (width, ORANGE)] {
            if portion > 0. {
                items.push(Item::Rect {
                    position: Vec2::new(x, 82.),
                    size: Vec2::new(39. * portion, 5.),
                    radius: 2.,
                    color,
                });
            }
        }
    }
    items
}

fn record(
    gpu: &mut Gpu,
    robots: &mut Robots,
    out: &Path,
    number: usize,
    weapon: Weapon,
    stills: bool,
    reactions: bool,
) -> Result<(), String> {
    let mut arm = TurretDemo::new(weapon)?;
    let name = format!(
        "{number:02}-{}",
        arm.name().to_lowercase().replace(' ', "-")
    );
    eprintln!("{name}");
    let mut encoder = if stills {
        None
    } else {
        Some(
            Command::new("ffmpeg")
                .args([
                    "-loglevel",
                    "error",
                    "-y",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgba",
                    "-s",
                    "1280x720",
                    "-r",
                    &FPS.to_string(),
                    "-i",
                    "-",
                    "-c:v",
                    "libx264",
                    "-threads",
                    "4",
                    "-preset",
                    "fast",
                    "-crf",
                    "16",
                    "-pix_fmt",
                    "yuv420p",
                    "-movflags",
                    "+faststart",
                ])
                .arg(out.join(format!("{name}.mp4")))
                .stdin(Stdio::piped())
                .spawn()
                .map_err(|e| e.to_string())?,
        )
    };
    let mut time = 0.;
    let mut frames = 0;
    let clips: Vec<_> = chapters(weapon)
        .into_iter()
        .filter(|(action, _)| !reactions || matches!(action, Demo::Damage | Demo::Corrode))
        .collect();
    let stages = u16::try_from(clips.len()).map_err(|e| e.to_string())?;
    for (stage, (action, count)) in clips.into_iter().enumerate() {
        arm.play(action);
        for index in 0..count {
            let progress = f32::from(index + 1) / f32::from(count);
            let u = (progress * std::f32::consts::PI).sin();
            let tracking = if action == Demo::Fire { u } else { 0. };
            let v = arm.advance(DT, 0.33 * tracking, 0.13 * tracking);
            robots.update(&mut gpu.world, &[v], DT)?;
            time += DT;
            if stills && ![0, count / 2, count - 1].contains(&index) {
                continue;
            }
            let (height, distance) = if weapon == Weapon::RocketLauncher {
                (1.05, 3.0)
            } else {
                (0.83, 2.25)
            };
            let target = Vec3::new(0.12, height, 0.19);
            let angle = 0.23 + 0.39 * (time * 0.68_f32).sin();
            let elevation = if action == Demo::Reload
                && matches!(weapon, Weapon::AcidSprayer | Weapon::PumpGun)
            {
                0.24 + 0.63 * u * u
            } else {
                0.24
            };
            let eye =
                target + Vec3::new(angle.sin(), elevation, angle.cos()).normalize() * distance;
            let mut scene = scene::frame(
                eye,
                (target - eye).normalize(),
                vec![],
                &Lighting {
                    sun_direction: Vec3::new(-0.4, -0.8, -0.6),
                    ambient_brightness: 8100.,
                    clear_color: Vec3::new(0.032, 0.056, 0.088),
                    ..Lighting::GREYBOX
                },
            );
            scene.camera.fov_y = 0.58;
            gpu.render(
                &mut scene,
                &captions(&arm, number, stage, stages, progress),
                0,
            )?;
            let (w, h, pixels) = gpu.read_frame()?;
            if let Some(child) = &mut encoder {
                child
                    .stdin
                    .as_mut()
                    .ok_or("ffmpeg stdin")?
                    .write_all(&pixels)
                    .map_err(|e| e.to_string())?;
            } else {
                shooter_client::write_ppm(
                    &out.join(format!("{name}-{frames:02}.ppm")),
                    w,
                    h,
                    &pixels,
                )?;
            }
            frames += 1;
        }
    }
    if let Some(mut child) = encoder
        && !child.wait().map_err(|e| e.to_string())?.success()
    {
        return Err(format!("encoding {name} failed"));
    }
    Ok(())
}

fn main() -> Result<(), String> {
    let dir = std::env::args().nth(1).ok_or("expected output directory")?;
    let out = Path::new(&dir);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let selection = std::env::args().nth(2);
    let reactions = selection.as_deref() == Some("reactions");
    let only = selection
        .filter(|_| !reactions)
        .map(|s| s.parse::<usize>().map_err(|e| e.to_string()))
        .transpose()?;
    let stills = std::env::args().nth(3).as_deref() == Some("stills");
    let mut gpu = Gpu::offscreen(1280, 720)?;
    let mut robots = Robots::new(&mut gpu.world, robots::load::read()?)?;
    for (i, weapon) in Weapon::ALL.into_iter().enumerate() {
        if only.is_none_or(|n| n == i + 1) {
            record(&mut gpu, &mut robots, out, i + 1, weapon, stills, reactions)?;
        }
    }
    Ok(())
}
