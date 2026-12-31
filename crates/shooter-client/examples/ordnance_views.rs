//! What is shot, dropped, thrown and stood on, drawn offscreen in the assembly works through the
//! client's own path (`shooter_client::scene::Actors` and `shooter_client::effects`), for review:
//!
//! ```text
//! cargo run -p shooter-client --release --example ordnance_views -- [DIR [NAME]]
//! ```
//!
//! writes a PPM a view into DIR (default `target/ordnance-views`): rockets in flight, blasts on the
//! floor and a wall as they burn out, hits, the packs of ammunition, the grapple's rope, a swing,
//! a pad waiting and ready, and the control point as each side holds it. NAME draws only the views
//! whose name starts with it.

use render_engine::glam::Vec3;
use shooter_client::arena_art::ArenaArt;
use shooter_client::effects::Effects;
use shooter_client::gpu::Gpu;
use shooter_client::ordnance::Rope;
use shooter_client::robots::load;
use shooter_client::scene::{self, Actors, FighterView, Lighting};
use shooter_sim::control::{Holder, Zone};
use shooter_sim::wire::{PickupState, RocketState};
use shooter_sim::{ArenaModule, ControlPoint, Event, MapId, Weapon};
use std::path::PathBuf;

const MAP: MapId = MapId::AssemblyWorks;
const TICK: f32 = 1.0 / 60.0;
/// An open stretch of the works' floor (metres).
const SPOT: Vec3 = Vec3::new(-12.0, 0.0, 14.0);

struct Stage {
    gpu: Gpu,
    actors: Actors,
    effects: Effects,
    out: PathBuf,
    only: String,
}

impl Stage {
    fn wants(&self, name: &str) -> bool {
        name.starts_with(&self.only)
    }

    fn shoot(&mut self, name: &str, eye: Vec3, target: Vec3, ticks: u32) -> Result<(), String> {
        let lights = self.effects.lights(0.0, &self.effects.flying(1.0), &[]);
        let lighting = Lighting::of(MAP);
        let mut view = scene::frame(eye, (target - eye).normalize(), lights, &lighting);
        self.gpu.set_lighting(lighting);
        self.gpu.render(&mut view, &[], ticks)?;
        if self.wants(name) {
            let (width, height, pixels) = self.gpu.read_frame()?;
            let path = self.out.join(format!("{name}.ppm"));
            shooter_client::write_ppm(&path, width, height, &pixels)?;
            println!("{}", path.display());
        }
        Ok(())
    }

    /// A tick of the match: what happened, and the rockets in the air.
    fn tick(&mut self, events: &[Event], rockets: &[RocketState]) {
        let world = &mut self.gpu.world;
        self.effects.mark(world, TICK, &[], events.iter());
        self.effects.play(world, events, |_, _| None);
        self.effects.rockets(world, rockets);
        self.effects.run(world, TICK);
    }

    fn actors(&mut self, fighters: &[FighterView], seconds: f32) {
        let flying = self.effects.flying(1.0);
        self.actors.update(
            &mut self.gpu.world,
            fighters,
            &flying,
            &[],
            &[],
            None,
            seconds,
        );
    }
}

fn units(at: Vec3) -> [f32; 3] {
    (at * 100.0).to_array()
}

fn fighter(at: Vec3, forward: Vec3) -> FighterView {
    FighterView {
        center: Some(at),
        eye_above_center: 0.7,
        forward,
        health: 1.0,
        glow: 0.0,
        held: Weapon::Grapple,
        hook: None,
        swing: None,
        slot: 0,
        robot: true,
        rope: None,
        blade: None,
    }
}

fn main() -> Result<(), String> {
    let mut arguments = std::env::args().skip(1);
    let out = arguments
        .next()
        .map_or_else(|| PathBuf::from("target/ordnance-views"), PathBuf::from);
    std::fs::create_dir_all(&out).map_err(|error| error.to_string())?;
    let mut gpu = Gpu::offscreen(1600, 900)?;
    let arena = MAP.arena();
    let art = ArenaArt::new(&mut gpu.world, load::read_arena()?)?;
    scene::build_map(&mut gpu.world, MAP, &arena, Some(&art));
    let mut actors = Actors::new(&mut gpu.world);
    let mut effects = Effects::new(&mut gpu.world);
    actors.lay(&mut gpu.world, MAP, &arena);
    effects.enter(&mut gpu.world, arena.clone());
    let mut stage = Stage {
        gpu,
        actors,
        effects,
        out,
        only: arguments.next().unwrap_or_default(),
    };

    // Rockets: three on their way past the camera.
    let way = Vec3::new(1.0, 0.03, -0.12).normalize();
    let launch = |k: u8| SPOT + Vec3::new(-5.0, 1.4 + 0.5 * f32::from(k), -1.6 * f32::from(k));
    let shots: Vec<Event> = (0..3_u8)
        .map(|k| Event::Fired {
            slot: k,
            weapon: Weapon::RocketLauncher,
            part: shooter_sim::robot::PartId(1),
            tube: 0,
            from: units(launch(k)),
            direction: way.to_array(),
        })
        .collect();
    for tick in 0..16_u32 {
        #[allow(clippy::cast_precision_loss)]
        let states: Vec<_> = (0..3_u8)
            .map(|k| RocketState {
                position: units(launch(k) + way * 0.4 * tick as f32),
                age: tick,
            })
            .collect();
        stage.tick(if tick == 0 { &shots } else { &[] }, &states);
        stage.actors(&[], TICK);
        let nose = launch(0) + way * 6.0;
        if tick == 15 {
            stage.shoot(
                "rocket",
                nose + Vec3::new(1.4, 0.5, 2.6),
                nose - way * 0.7,
                1,
            )?;
            stage.shoot("rocket-close", nose + Vec3::new(0.35, 0.3, 0.95), nose, 0)?;
            stage.shoot(
                "rocket-behind",
                launch(0) + Vec3::new(-3.0, 0.8, 0.9),
                nose,
                0,
            )?;
        } else {
            stage.shoot("-", nose + Vec3::Z * 3.0, nose, 1)?;
        }
    }
    stage.tick(&[], &[]);
    stage.actors(&[], TICK);

    // Blasts: on the floor, and as they burn out.
    let eye = SPOT + Vec3::new(1.0, 1.9, 7.5);
    stage.tick(
        &[Event::Exploded {
            at: units(SPOT + Vec3::Y * 0.15),
        }],
        &[],
    );
    for tick in 0..130_u32 {
        if tick > 0 {
            stage.tick(&[], &[]);
        }
        let name = match tick {
            2 | 5 | 10 | 20 | 45 | 129 => format!("blast-{tick:03}"),
            _ => "-".into(),
        };
        stage.shoot(&name, eye, SPOT + Vec3::Y * 0.7, 1)?;
        stage.effects.lights(TICK, &[], &[]);
    }

    // Hits: a rail shot, a burst of rifle fire and pellets, on the floor.
    let hit = |weapon, x: f32, z: f32| Event::Beam {
        weapon,
        from: units(SPOT + Vec3::new(x, 2.0, z + 6.0)),
        end: units(SPOT + Vec3::new(x, 0.0, z)),
        normal: [0.0, 1.0, 0.0],
        struck: true,
    };
    let mut events = vec![
        hit(Weapon::RailGun, -1.0, 4.0),
        hit(Weapon::Laser, 0.9, 4.2),
    ];
    events.extend((0..7_u8).map(|k| {
        hit(
            Weapon::EnergyRifle,
            0.1 + 0.13 * f32::from(k % 4),
            4.0 + 0.16 * f32::from(k / 2),
        )
    }));
    stage.tick(&events, &[]);
    for tick in 0..14_u32 {
        let name = if tick == 5 || tick == 13 {
            format!("hits-{tick:02}")
        } else {
            "-".into()
        };
        stage.shoot(
            &name,
            SPOT + Vec3::new(0.0, 1.3, 6.6),
            SPOT + Vec3::Z * 4.0,
            1,
        )?;
        stage.tick(&[], &[]);
    }
    for _ in 0..90 {
        stage.tick(&[], &[]);
        stage.shoot("-", eye, SPOT, 1)?;
    }

    // Packs: each kind, and a heap of all three.
    let away = SPOT + Vec3::X * 6.0;
    let heaps = [
        (away + Vec3::X * -1.1, [8, 0, 0]),
        (away, [0, 4, 0]),
        (away + Vec3::X * 1.1, [0, 0, 60]),
        (away + Vec3::new(0.4, 0.0, -2.6), [6, 2, 30]),
    ];
    stage
        .actors
        .update(&mut stage.gpu.world, &[], &[], &[], &heaps, None, TICK);
    stage.shoot(
        "packs",
        away + Vec3::new(0.0, 1.5, 2.6),
        away - Vec3::Z * 0.4,
        0,
    )?;
    stage.shoot("packs-far", away + Vec3::new(-4.0, 2.2, 6.0), away, 0)?;

    // The rope: out, and holding on to the crane.
    let (from, to) = (
        away + Vec3::new(0.3, 1.5, 0.0),
        away + Vec3::new(9.0, 3.4, -8.0),
    );
    for (name, bite, slack, reach) in [("rope-out", 0.0, 0.02, 0.35), ("rope", 1.0, 0.01, 1.0)] {
        let end = from.lerp(to, reach);
        let mut view = fighter(away, Vec3::X);
        view.rope = Some(Rope {
            from,
            to: end,
            toward: to - from,
            slack,
            bite,
        });
        stage.actors(&[view], TICK);
        stage.shoot(name, from + Vec3::new(-0.6, 0.5, 1.4), end, 0)?;
        stage.shoot(
            &format!("{name}-head"),
            end + Vec3::new(-0.9, 0.2, 0.7),
            end,
            0,
        )?;
    }

    // A swing in five steps, as its fighter and as another sees it.
    for step in 1..=5_u8 {
        let mut view = fighter(away + Vec3::Y * 1.0, Vec3::NEG_Z);
        view.swing = Some(f32::from(step) / 6.0);
        view.blade = Some((away + Vec3::new(0.35, 1.25, -0.3), 0.95));
        stage.actors(&[view], TICK);
        let eye = away + Vec3::new(0.0, 1.75, 0.9);
        stage.shoot(
            &format!("swing-{step}"),
            eye,
            eye - Vec3::new(0.0, 0.3, 1.4),
            0,
        )?;
        let foe = away + Vec3::new(1.6, 1.7, -3.2);
        stage.shoot(&format!("swing-foe-{step}"), foe, away + Vec3::Y * 1.2, 0)?;
    }
    stage.actors(&[], TICK);

    // A pad: with its module, half way to the next one, and nearly there.
    let pad = arena.module_pads[0];
    #[allow(clippy::cast_precision_loss)]
    let at = Vec3::new(
        pad.center.x as f32,
        pad.center.y as f32,
        pad.center.z as f32,
    ) * 0.01;
    for (name, ready_in) in [("pad-new", 1_800), ("pad-half", 850), ("pad-ready", 0)] {
        let state = PickupState {
            center: pad.center,
            item: pad.items[0].item,
            ready_in,
        };
        let world = &mut stage.gpu.world;
        stage.actors.pads(world, &arena, &[state]);
        let modules = [(at, ArenaModule::RailCapacitor)];
        let lying = if ready_in == 0 { &modules[..] } else { &[] };
        stage.actors.update(world, &[], &[], lying, &[], None, TICK);
        stage.shoot(name, at + Vec3::new(1.1, 1.5, 2.3), at + Vec3::Y * 0.25, 0)?;
        stage.shoot(
            &format!("{name}-far"),
            at + Vec3::new(5.0, 3.0, 14.0),
            at,
            0,
        )?;
    }

    // The control point, from its edge and from across the works.
    for (name, holder) in [
        ("zone-empty", Holder::Empty),
        ("zone-blue", Holder::Team(0)),
        ("zone-red", Holder::Team(1)),
        ("zone-contested", Holder::Contested),
    ] {
        let zone: Zone = shooter_sim::control::zone_of(Some(MAP));
        let control = ControlPoint {
            holder,
            ..ControlPoint::new(zone)
        };
        stage.actors(&[], 0.18);
        for (name, eye, height) in [
            (name.to_owned(), Vec3::new(4.0, 2.0, 11.0), 2.6),
            (format!("{name}-far"), Vec3::new(9.0, 2.6, 30.0), 4.0),
        ] {
            let world = &mut stage.gpu.world;
            stage.actors.zone(world, Some(&control), eye);
            stage.shoot(&name, eye, Vec3::Y * height, 0)?;
        }
    }
    Ok(())
}
