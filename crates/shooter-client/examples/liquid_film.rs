//! Films the acid: poured over a floor, a wall and a ramp, and eating a robot in a running match.
//!
//! `liquid_film builds` lists the presets' parts; `liquid_film plan <scene>` runs a duel without
//! drawing; `liquid_film <directory> [<scene>…]` writes `<scene>.mp4` and `<scene>.ass`.

use render_engine::glam::Vec3;
use shooter_client::arena_art::ArenaArt;
use shooter_client::effects::Effects;
use shooter_client::gpu::Gpu;
use shooter_client::robots::{self, Frames, PartStates, RobotState, RobotView, Robots, track};
use shooter_client::scene::{self, Lighting, METRES_PER_UNIT};
use shooter_sim::damage::Hitboxes;
use shooter_sim::physics::Vec3i;
use shooter_sim::robot::{Assembly, BETA, Kind, LOADOUTS, PartId};
use shooter_sim::scenarios::AcidScene;
use shooter_sim::weapons::Triggers;
use shooter_sim::{Event, Input, Intent, MapId, Rules, Session, Weapon, aim};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::process::{Child, Command, Stdio};

const SIZE: (u32, u32) = (1600, 900);
const PEOPLE: [u32; 2] = [11, 12];
const DT: f32 = 1.0 / 60.0;

type Res<T> = Result<T, String>;

fn text(error: impl ToString) -> String {
    error.to_string()
}

/// Ticks a frame: 1, or what `EVERY` says, for a quick look on a slow renderer.
fn every() -> u32 {
    let every = std::env::var("EVERY").ok();
    every.and_then(|every| every.parse().ok()).unwrap_or(1)
}

struct Film {
    child: Child,
}

impl Film {
    fn new(path: &Path) -> Res<Self> {
        let child = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba"])
            .args([
                "-s",
                &format!("{}x{}", SIZE.0, SIZE.1),
                "-r",
                &(60 / every()).to_string(),
            ])
            .args(["-i", "-", "-c:v", "libx264", "-preset", "veryfast"])
            .args(["-crf", "14", "-pix_fmt", "yuv420p"])
            .arg(path)
            .stdin(Stdio::piped())
            .spawn()
            .map_err(text)?;
        Ok(Self { child })
    }

    fn add(&mut self, gpu: &mut Gpu) -> Res<()> {
        let (_, _, pixels) = gpu.read_frame()?;
        let input = self.child.stdin.as_mut().ok_or("no encoder")?;
        input.write_all(&pixels).map_err(text)
    }

    fn end(mut self) -> Res<()> {
        drop(self.child.stdin.take());
        let status = self.child.wait().map_err(text)?;
        status.success().then_some(()).ok_or("ffmpeg failed".into())
    }
}

/// The acid alone, as `liquid_views` stages it, but filmed.
fn pour(name: &str, dir: &Path) -> Res<()> {
    let yard = MapId::GreyboxYard;
    let staged = AcidScene::of(yard).ok_or("no ramp")?;
    let turn = f32::from(staged.yaw) / 65_536.0 * std::f32::consts::TAU;
    let feet = Vec3::from(staged.feet) * 0.01;
    let ahead = Vec3::new(turn.sin(), 0.0, turn.cos());
    let nozzle = feet + Vec3::Y * 1.5;
    let cell = MapId::ProvingCell;
    let (map, nozzle, aim, eye, look) = match name {
        "floor" => (
            cell,
            Vec3::new(10.0, 1.5, 1.0),
            Vec3::new(5.0, 1.0, 0.0),
            Vec3::new(9.5, 1.9, 2.6),
            Vec3::new(6.0, 0.0, 0.0),
        ),
        "wall" => (
            cell,
            Vec3::new(6.5, 1.5, 0.0),
            Vec3::new(1.5, 2.8, -1.0),
            Vec3::new(6.0, 1.7, 2.4),
            Vec3::new(2.5, 1.0, -0.6),
        ),
        _ => (
            yard,
            nozzle,
            nozzle + ahead * 5.0 + Vec3::Y * 1.5,
            feet + ahead.cross(Vec3::Y) * 1.8 + Vec3::Y * 1.9,
            feet + ahead * 4.5 + Vec3::Y * 0.4,
        ),
    };
    let mut gpu = Gpu::offscreen(SIZE.0, SIZE.1)?;
    let arena = map.arena();
    let world = arena.build_world(Vec3i::new(0, 0, 0)).map_err(text)?;
    let art = ArenaArt::new(&mut gpu.world, robots::load::read_arena()?)?;
    scene::build_map(&mut gpu.world, map, &arena, Some(&art));
    let lighting = Lighting::of(map);
    gpu.set_lighting(lighting);
    let mut effects = Effects::new(&mut gpu.world);
    effects.enter(&mut gpu.world, arena);
    let mut film = Film::new(&dir.join(format!("{name}.mp4")))?;
    let units = |at: Vec3| (at / METRES_PER_UNIT).to_array();
    // On the floor until it has dried up and left its mark.
    let ticks = if name == "floor" { 1_080 } else { 420 };
    for tick in 0u16..ticks {
        let mut events = Vec::new();
        if (15..200).contains(&tick) {
            let swing = 0.22 * (f32::from(tick) / 24.0).sin();
            let way = aim - nozzle;
            let side = way.cross(Vec3::Y).normalize() * (swing * way.length());
            events.push(Event::Beam {
                weapon: Weapon::AcidSprayer,
                from: units(nozzle),
                end: units(aim + side),
                normal: [0.0, 1.0, 0.0],
                struck: false,
            });
        }
        effects.mark(&mut gpu.world, DT, &[], events.iter());
        effects.play(&mut gpu.world, &events, |_, _| None);
        effects.flow(&world, Some(map), &[]);
        effects.draw_liquids(&mut gpu.world, &world, &[], &[]);
        effects.run(&mut gpu.world, DT);
        let lights = effects.lights(DT, &[], &[]);
        let forward = (look - eye).normalize();
        let mut frame = scene::frame(eye, forward, lights, &lighting);
        if u32::from(tick) % every() == 0 {
            gpu.render(&mut frame, &[], every())?;
            film.add(&mut gpu)?;
        }
    }
    film.end()
}

/// Two robots in the proving cell: slot 0 sprays, slot 1 takes it.
struct Duel {
    session: Session,
    scene: String,
}

impl Duel {
    fn new(scene: &str) -> Res<Self> {
        let rules = Rules {
            slots: 2,
            local: false,
            respawn_ticks: 3_600,
            ..Rules::solo()
        };
        let mut session = Session::on_map(MapId::ProvingCell, rules).map_err(text)?;
        let target = match scene {
            "oil" => 0,
            "wheels" => 2,
            "puddle" => 3,
            _ => 1,
        };
        let target = std::env::var("TARGET").map_or(Ok(target), |t| t.parse().map_err(text))?;
        let mut sprayer = AcidScene::build().ok_or("no sprayer")?;
        if scene == "oil" {
            sprayer = oiler()?;
        }
        let builds = [sprayer, LOADOUTS[target].1];
        for (slot, build) in builds.into_iter().enumerate() {
            session.join(PEOPLE[slot]).map_err(text)?;
            session.fighters[slot].configured = build;
            let slot = u8::try_from(slot).map_err(text)?;
            session.rebuild(slot, build).map_err(text)?;
        }
        session.stand(0, [1_000.0, 0.0, 0.0]).map_err(text)?;
        let x = match scene {
            "puddle" => 420.0,
            "oil" => 250.0,
            _ => 600.0,
        };
        session.stand(1, [x, 0.0, 0.0]).map_err(text)?;
        Ok(Self {
            session,
            scene: scene.into(),
        })
    }

    fn ticks(&self) -> u32 {
        match self.scene.as_str() {
            "puddle" => 840,
            "oil" => 900,
            _ => 1_140,
        }
    }

    fn intents(&self, tick: u32) -> [Intent; 2] {
        #[allow(clippy::cast_precision_loss)]
        let t = tick as f32 / 60.0;
        let [me, other] = [&self.session.fighters[0], &self.session.fighters[1]];
        let at = other.center();
        let point = if self.scene == "puddle" {
            // On the floor between them.
            [600.0, 0.0, 45.0 * (t * 2.2).sin()]
        } else if self.scene == "oil" {
            if tick < 400 {
                // A strip for the other to run onto.
                let along = (t / 4.0).clamp(0.0, 1.0);
                [420.0 + 260.0 * along, 0.0, 30.0 * (t * 4.0).sin()]
            } else {
                [640.0, 0.0, 45.0]
            }
        } else {
            [
                at[0],
                at[1] - 15.0 + 40.0 * (t * 1.3).sin(),
                at[2] + 25.0 * (t * 2.1).sin(),
            ]
        };
        let (yaw, pitch) = aim::at(Some(&self.session.world), me.eye(), point);
        let spray = if self.scene == "puddle" {
            (40..280).contains(&tick)
        } else if self.scene == "oil" {
            (20..250).contains(&tick)
        } else {
            tick >= 40
        };
        let mut second = Intent {
            // Facing the sprayer.
            yaw: 16_384,
            ..Intent::IDLE
        };
        if self.scene == "puddle" && tick > 250 && other.feet()[0] < 585.0 {
            second.forward = 1;
        }
        if self.scene == "oil" && tick > 300 && other.feet()[0] < 470.0 {
            second.forward = 1;
        }
        let mut triggers: Triggers = spray.then_some(PartId(10)).into_iter().collect();
        if self.scene == "oil" && (430..480).contains(&tick) {
            triggers = std::iter::once(PartId(7)).collect();
        }
        [
            Intent {
                yaw,
                pitch,
                triggers,
                ..Intent::IDLE
            },
            second,
        ]
    }

    fn step(&mut self, tick: u32) -> Res<()> {
        for (slot, intent) in self.intents(tick).into_iter().enumerate() {
            let sequence = self.session.fighters[slot].ack + 1;
            let view_tick = self.session.ticks();
            let input = Input {
                sequence,
                intent,
                view_tick,
            };
            self.session.queue(PEOPLE[slot], input);
        }
        self.session.step().map(|_| ()).map_err(text)
    }

    /// The target's parts that lost something: label, health now and whole, still on it.
    fn worn(&self) -> Vec<(&'static str, u16, u16, bool)> {
        let fighter = &self.session.fighters[1];
        let parts = fighter.build.parts().iter().enumerate();
        parts
            .filter_map(|(index, part)| {
                let spec = BETA.part_type(part.kind)?;
                let health = fighter.parts.health()[index];
                let on = fighter.parts.attached(index);
                (health < spec.health || !on).then_some((spec.label, health, spec.health, on))
            })
            .collect()
    }
}

/// The standard build with the oil sprayer (10) and a flamethrower (7).
fn oiler() -> Res<Assembly> {
    use shooter_sim::robot::parts::{FLAMETHROWER, OIL_SPRAYER};
    let mut build = shooter_sim::robot::STANDARD.candidate();
    for part in &mut build.parts {
        match part.id {
            10 => part.kind = OIL_SPRAYER.id.0,
            7 => part.kind = FLAMETHROWER.id.0,
            _ => {}
        }
    }
    BETA.validate(&build).map_err(|error| format!("{error:?}"))
}

fn damaged(build: &Assembly, parts: &shooter_sim::damage::PartDamage) -> Vec<PartId> {
    // As `app::damaged_parts`.
    let list = build.parts().iter().enumerate();
    list.filter_map(|(index, part)| {
        let spec = BETA.part_type(part.kind)?;
        let health = parts.health()[index];
        let worn = match spec.kind {
            Kind::Chassis(_) => health <= spec.health / 2,
            _ => health < spec.health,
        };
        (parts.attached(index) && worn).then_some(part.id)
    })
    .collect()
}

fn plan(scene: &str) -> Res<()> {
    let mut duel = Duel::new(scene)?;
    for tick in 0..duel.ticks() {
        duel.step(tick)?;
        for event in &duel.session.events {
            match event {
                Event::Detached {
                    slot,
                    part,
                    destroyed,
                } => {
                    let build = &duel.session.fighters[usize::from(*slot)].build;
                    let label = build
                        .part(*part)
                        .and_then(|part| BETA.part_type(part.kind))
                        .map(|spec| spec.label);
                    println!("{tick}: {slot} loses {part:?} {label:?} destroyed {destroyed}");
                }
                Event::Killed { victim, .. } => println!("{tick}: {victim} dies"),
                _ => {}
            }
        }
        if tick % 60 == 0 {
            let other = &duel.session.fighters[1];
            println!(
                "{tick}: at {:?}, {} pools, {:?}",
                other.feet(),
                duel.session.pools.len(),
                duel.worn()
            );
        }
    }
    Ok(())
}

fn stamp(tick: u32) -> String {
    let centis = tick * 100 / 60;
    format!(
        "0:{:02}:{:02}.{:02}",
        centis / 6_000,
        centis / 100 % 60,
        centis % 100
    )
}

#[allow(clippy::too_many_lines)]
fn fight(name: &str, dir: &Path) -> Res<()> {
    let mut duel = Duel::new(name)?;
    let map = MapId::ProvingCell;
    let mut gpu = Gpu::offscreen(SIZE.0, SIZE.1)?;
    let art = ArenaArt::new(&mut gpu.world, robots::load::read_arena()?)?;
    scene::build_map(&mut gpu.world, map, &map.arena(), Some(&art));
    let lighting = Lighting::of(map);
    gpu.set_lighting(lighting);
    let mut robots = Robots::new(&mut gpu.world, robots::load::read()?)?;
    let mut effects = Effects::new(&mut gpu.world);
    effects.enter(&mut gpu.world, map.arena());
    let mut tracker = track::Tracker::default();
    let mut corrosion = robots::corrosion::Corrosion::default();
    let mut film = Film::new(&dir.join(format!("{name}.mp4")))?;
    let mut lines = String::new();
    let mut shown = (String::new(), 0);
    let mut ended = None;
    let mut follow = None;
    let ticks = duel.ticks();
    for tick in 0..ticks {
        duel.step(tick)?;
        let session = &duel.session;
        let snapshot = session.snapshot();
        tracker.tick(&session.events, None, &[], DT);
        corrosion.tick(&session.events, Some(&session.world), DT);
        tracker.debris(&snapshot.debris);
        let mut states = Vec::new();
        for fighter in snapshot.fighters.iter().filter(|fighter| fighter.alive) {
            let center = Vec3::from(fighter.position) * METRES_PER_UNIT;
            let angle = f32::from(fighter.yaw) / 65_536.0 * std::f32::consts::TAU;
            let forward = Vec3::new(angle.sin(), 0.0, angle.cos());
            tracker.seen(fighter.slot, center, forward, fighter.build, fighter.held);
            let frame = track::rest_frame(&fighter.build, center, forward);
            let world = Some(&session.world);
            tracker.parts(fighter.slot, &fighter.build, &fighter.parts, frame, world);
            corrosion.parts(fighter.slot, &fighter.build, &fighter.parts);
            let (fired, tube) = tracker.fired(fighter.slot);
            states.push((
                fighter.slot,
                fighter.build,
                RobotState {
                    center,
                    forward,
                    velocity: Vec3::from(fighter.velocity) * 60.0 * METRES_PER_UNIT,
                    hook: None,
                    since_fired: tracker.since_fired(fighter.slot),
                    fired,
                    tube,
                    recent: tracker.recent(fighter.slot),
                    held: fighter.held,
                    energy: 1.0,
                    swing: None,
                    dead_for: None,
                },
                Frames::of_robot(&session.mechanics, fighter.slot, center),
                damaged(&fighter.build, &fighter.parts),
                fighter.cooldowns.loads,
            ));
        }
        for (slot, remains) in tracker.dead() {
            let below = track::above_ground(&session.world, remains.center);
            let fallen = below.map_or(0.0, |below| {
                track::fallen(remains.dead_for, below - robots::pose::HALF_HEIGHT)
            });
            states.push((
                slot,
                remains.build,
                RobotState {
                    center: remains.center - Vec3::Y * fallen,
                    forward: remains.forward,
                    velocity: Vec3::ZERO,
                    hook: None,
                    since_fired: f32::INFINITY,
                    fired: remains.held,
                    tube: 0,
                    recent: robots::pose::Recent::NONE,
                    held: remains.held,
                    energy: 0.0,
                    swing: None,
                    dead_for: Some(remains.dead_for),
                },
                None,
                Vec::new(),
                Default::default(),
            ));
        }
        let detached: Vec<_> = states.iter().map(|s| tracker.detached(s.0)).collect();
        let views: Vec<RobotView> = states
            .iter()
            .zip(&detached)
            .map(
                |((slot, build, state, frames, worn, loads), off)| RobotView {
                    slot: *slot,
                    build: *build,
                    glow: 0.0,
                    highlight: None,
                    state: *state,
                    parts: PartStates {
                        terrain: state.dead_for.is_none().then_some(&session.world),
                        loads: *loads,
                        frames: frames.as_ref(),
                        detached: off,
                        damaged: worn,
                        corroded: corrosion.slot(*slot),
                        ..PartStates::default()
                    },
                },
            )
            .collect();
        let drawn = robots.update(&mut gpu.world, &views, DT)?;
        let muzzle = |slot: u8, weapon: Weapon| {
            let robot = drawn.iter().find(|robot| robot.slot == slot)?;
            robot.muzzles.iter().find(|m| m.weapon == weapon).copied()
        };
        effects.mark(&mut gpu.world, DT, &snapshot.scenery, session.events.iter());
        let boxes: Vec<Option<Hitboxes>> = (snapshot.fighters.iter())
            .map(|f| {
                f.alive
                    .then(|| Hitboxes::place(&f.build, &f.parts, f.position, f.yaw))
            })
            .collect();
        effects.play(&mut gpu.world, &session.events, muzzle);
        effects.flow(&session.world, Some(map), &boxes);
        effects.draw_liquids(&mut gpu.world, &session.world, &snapshot.pools, &drawn);
        effects.fizz(&mut gpu.world, drawn.iter().flat_map(|r| &r.clinging.fizz));
        corrosion.drawn();
        effects.run(&mut gpu.world, DT);
        // Close on the target from the side, slowly round to its front.
        #[allow(clippy::cast_precision_loss)]
        let share = tick as f32 / ticks as f32;
        let ease = share * share * (3.0 - 2.0 * share);
        let target = tracker.dead().find(|(slot, _)| *slot == 1);
        let x = target.map_or_else(
            || session.fighters[1].center()[0] * METRES_PER_UNIT,
            |(_, remains)| remains.center.x,
        );
        let (want, far, angle) = if name == "puddle" {
            // The puddle first, then the robot in it.
            let near = ((x - 4.2) / 1.6).clamp(0.0, 1.0);
            (5.2 + 0.7 * near, 4.0 - 1.1 * near, 0.25 + 0.55 * ease)
        } else if name == "oil" {
            // The strip, then who runs onto it.
            (x.clamp(5.6, 6.2), 4.0 - 0.8 * ease, 0.45 + 0.3 * ease)
        } else {
            (x + 0.3 - 0.25 * ease, 3.1 - 0.4 * ease, 0.3 + 0.5 * ease)
        };
        let from: &mut (f32, f32) = follow.get_or_insert((want, far));
        from.0 += (want - from.0) * 0.05;
        from.1 += (far - from.1) * 0.03;
        let look = Vec3::new(from.0, 0.6, 0.0);
        let eye = look + Vec3::new(angle.sin(), 0.0, angle.cos()) * from.1;
        let eye = eye.with_y(1.3);
        let lights = effects.lights(DT, &[], &[]);
        let mut frame = scene::frame(eye, (look - eye).normalize(), lights, &lighting);
        frame.camera.fov_y = 0.72;
        if tick % every() == 0 {
            gpu.render(&mut frame, &[], every())?;
            film.add(&mut gpu)?;
        }

        let mut now = String::new();
        let alive = session.fighters[1].alive();
        for (label, health, whole, on) in duel.worn() {
            let label = label.split(" 4").next().unwrap_or(label);
            let label = label.split(" 8").next().unwrap_or(label);
            if !alive {
                break;
            }
            if on {
                let _ = write!(now, "{label}  {health} / {whole}\\N");
            } else {
                let _ = write!(now, "{{\\c&H5050FF&}}{label}  gone{{\\r}}\\N");
            }
        }
        if !alive {
            now.push_str("{\\c&H5050FF&}Destroyed{\\r}");
            ended.get_or_insert(tick);
        }
        if now != shown.0 {
            if !shown.0.is_empty() {
                let (from, to) = (stamp(shown.1), stamp(tick));
                let _ = writeln!(lines, "Dialogue: 0,{from},{to},Parts,,0,0,0,,{}", shown.0);
            }
            shown = (now, tick);
        }
        if ended.is_some_and(|at| tick > at + 150) {
            break;
        }
    }
    if !shown.0.is_empty() {
        let (from, to) = (stamp(shown.1), stamp(ticks));
        let _ = writeln!(lines, "Dialogue: 0,{from},{to},Parts,,0,0,0,,{}", shown.0);
    }
    std::fs::write(dir.join(format!("{name}.ass")), lines).map_err(text)?;
    film.end()
}

fn main() -> Res<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("builds") => {
            for (index, (name, build)) in LOADOUTS.iter().enumerate() {
                let parts = build.parts().iter();
                let labels: Vec<_> = parts
                    .filter_map(|part| BETA.part_type(part.kind))
                    .map(|spec| format!("{} {}", spec.label, spec.health))
                    .collect();
                println!("{index} {name}: {labels:?}");
            }
            Ok(())
        }
        Some("plan") => plan(args.get(1).ok_or("which scene?")?),
        Some(dir) => {
            let dir = Path::new(dir);
            std::fs::create_dir_all(dir).map_err(text)?;
            for name in &args[1..] {
                match name.as_str() {
                    "floor" | "wall" | "ramp" => pour(name, dir)?,
                    _ => fight(name, dir)?,
                }
                println!("{name} done");
            }
            Ok(())
        }
        None => Err("liquid_film <directory> <scene>…".into()),
    }
}
