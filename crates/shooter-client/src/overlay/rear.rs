//! The local chassis' instrument panel. Its texture changes only when a readout changes.
//! The panel and bezel are ordinary depth-tested meshes in the match.
use super::{Mounted, Vitals, mouse_pair};
use crate::gfx::{Instance, InstanceId, StandardMaterial, TextureId, World};
use crate::ui::{self, FONT};
use render_engine::{
    glam::{Mat4, Vec2, Vec3, Vec4},
    material::TextureData,
    mesh::MeshData,
    wgpu::TextureFormat,
};
use shooter_sim::{
    Weapon,
    weapons::{LASER_LIMIT, Load},
};

const WIDTH: usize = 320;
const HEIGHT: usize = 96;
type Ink = [u8; 3];
const WHITE: Ink = [220, 247, 255];
const CYAN: Ink = [4, 223, 201];
const AMBER: Ink = [255, 103, 5];
const RED: Ink = [255, 12, 3];

#[derive(PartialEq, Eq, Debug)]
struct Channel {
    label: &'static str,
    reading: String,
}

impl Channel {
    fn of(m: &Mounted, v: &Vitals) -> Self {
        let rounds = m.rounds.unwrap_or(0);
        let percent = |now: u32, max: u32| format!("{}%", now.saturating_mul(100) / max.max(1));
        let (label, reading) = match m.instance.weapon {
            Weapon::EnergyRifle => (
                "SMG",
                if matches!(m.load, Load::Reloading(_)) && rounds > 0 {
                    "RLD".into()
                } else {
                    m.load.loaded(rounds).to_string()
                },
            ),
            Weapon::Shotgun => ("DBL", rounds.to_string()),
            Weapon::PumpGun => ("PMP", m.load.drum_rounds(rounds).to_string()),
            Weapon::RocketLauncher => ("RKT", rounds.to_string()),
            Weapon::Laser => (
                "LSR",
                percent(u32::from(m.load.heat().0), u32::from(LASER_LIMIT)),
            ),
            Weapon::Flamethrower => ("FLM", percent(v.fuel, v.fuel_capacity)),
            Weapon::AcidSprayer => ("ACD", format!("{:.0}%", 100. * m.load.tank_fill())),
            Weapon::OilSprayer => ("OIL", format!("{:.0}%", 100. * m.load.tank_fill())),
            Weapon::RailGun => ("RAIL", percent(v.energy, v.capacity)),
            Weapon::Grapple | Weapon::EnergyBlade => unreachable!("only guns are selected"),
        };
        Self { label, reading }
    }
}

#[derive(PartialEq, Eq, Debug)]
struct Readout {
    hp: u16,
    max: u16,
    guns: [Option<Channel>; 2],
}

impl Readout {
    fn of(v: &Vitals, paired: bool) -> Self {
        let guns = if paired {
            let pair = mouse_pair(v);
            std::array::from_fn(|i| {
                let gun = pair.get(i)?;
                v.carried
                    .iter()
                    .find(|m| m.instance == *gun)
                    .map(|m| Channel::of(m, v))
            })
        } else {
            [
                v.held()
                    .filter(|m| m.armed && m.instance.weapon.gun())
                    .map(|m| Channel::of(m, v)),
                None,
            ]
        };
        Self {
            hp: v.chassis,
            max: v.chassis_whole,
            guns,
        }
    }

    fn channel_x(&self, index: usize) -> usize {
        if self.guns[1].is_some() {
            8 + index * 156
        } else {
            84
        }
    }

    fn reading_origin(&self, index: usize) -> (usize, usize) {
        (self.channel_x(index) + 86, 48)
    }

    fn paint_changes(
        &self,
        last: Option<&Self>,
        mut write: impl FnMut((u32, u32), (u32, u32), &[u8]),
    ) {
        let labels = |r: &Self| r.guns.each_ref().map(|g| g.as_ref().map(|g| g.label));
        let Some(old) = last.filter(|old| {
            self.hp == old.hp
                && self.max == old.max
                && self.guns[0].is_some()
                && labels(self) == labels(old)
        }) else {
            write((0, 0), (WIDTH as u32, HEIGHT as u32), &self.pixels());
            return;
        };

        // Include the background around each reading to erase wider values on reload.
        for (i, gun) in self.guns.iter().enumerate() {
            if let Some(gun) = gun
                && Some(gun) != old.guns[i].as_ref()
            {
                let mut patch = Screen::new(64, 48);
                patch.reading(gun, (0, 0));
                let (x, y) = self.reading_origin(i);
                write(
                    (x as u32, y as u32),
                    (patch.width as u32, patch.height as u32),
                    &patch.pixels,
                );
            }
        }
    }

    fn pixels(&self) -> Vec<u8> {
        let mut screen = Screen::new(WIDTH, HEIGHT);
        let health = if self.hp <= self.max / 4 {
            RED
        } else if self.hp <= self.max / 2 {
            AMBER
        } else {
            CYAN
        };
        screen.bar(9, 18, 26, 8, health);
        screen.bar(18, 9, 8, 26, health);
        screen.text(&self.hp.to_string(), 44, 36, 70, WHITE);
        let fill = usize::from(self.hp) * 196 / usize::from(self.max.max(1));
        screen.bar(116, 12, 196, 21, [6, 13, 16]);
        screen.bar(116, 12, fill.min(196), 21, health);
        for i in 1..10 {
            screen.bar(116 + 196 * i / 10, 12, 3, 21, [1, 2, 3]);
        }
        screen.bar(9, 45, 302, 2, [12, 25, 30]);
        if self.guns[0].is_none() {
            screen.text("OFFLINE", 10, 84, 290, RED);
        }
        for (i, gun) in self.guns.iter().enumerate() {
            let Some(gun) = gun else { continue };
            let x = self.channel_x(i);
            screen.bar(x, 56, 5, 28, if i == 0 { AMBER } else { CYAN });
            screen.text(gun.label, x + 12, 84, 72, WHITE);
            screen.reading(gun, self.reading_origin(i));
        }
        screen.pixels
    }
}

struct Screen {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}
impl Screen {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: [1, 2, 3, 255].repeat(width * height),
        }
    }

    fn reading(&mut self, gun: &Channel, (x, y): (usize, usize)) {
        let tint = match gun.reading.as_str() {
            "0" => RED,
            "RLD" => AMBER,
            _ => CYAN,
        };
        self.text(&gun.reading, x + 2, y + 36, 59, tint);
    }

    fn bar(&mut self, x: usize, y: usize, w: usize, h: usize, ink: Ink) {
        for row in y..y + h {
            for col in x..x + w {
                let k = 4 * (row * self.width + col);
                self.pixels[k..k + 3].copy_from_slice(&ink);
            }
        }
    }

    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    fn text(&mut self, text: &str, x: usize, baseline: usize, width: usize, ink: Ink) {
        let size = 40_f32.min(width as f32 / ui::advance(text, 1.));
        for glyph in ui::glyphs(text, Vec2::ZERO, size, Vec4::ONE) {
            let ui::Item::Glyph { character, pen, .. } = glyph else {
                continue;
            };
            let (m, coverage) = FONT.rasterize(character, size);
            let left = x as i32 + pen.x.round() as i32 + m.xmin;
            let top = baseline as i32 - m.height as i32 - m.ymin;
            for (i, a) in coverage.into_iter().enumerate() {
                let Ok(col) = usize::try_from(left + (i % m.width) as i32) else {
                    continue;
                };
                let Ok(row) = usize::try_from(top + (i / m.width) as i32) else {
                    continue;
                };
                if col < self.width && row < self.height && a > 0 {
                    self.bar(
                        col,
                        row,
                        1,
                        1,
                        ink.map(|c| (u16::from(c) * u16::from(a) / 255) as u8),
                    );
                }
            }
        }
    }
}

/// Chamfered metal surround, with a raised glass lip and recessed screen.
fn bezel() -> MeshData {
    let mut mesh = MeshData::default();
    let edge = |x: f32, y: f32, z: f32, c: f32| {
        [
            (-x + c, -y),
            (x - c, -y),
            (x, -y + c),
            (x, y - c),
            (x - c, y),
            (-x + c, y),
            (-x, y - c),
            (-x, -y + c),
        ]
        .map(|(x, y)| Vec3::new(x, y, z))
    };
    let black = Vec4::new(0.021, 0.03, 0.043, 1.);
    let metal = Vec4::new(0.16, 0.19, 0.22, 1.);
    let mut outer = edge(0.555, 0.209, -0.085, 0.049);
    for (inner, ink) in [
        (edge(0.555, 0.209, 0.013, 0.049), black),
        (edge(0.537, 0.191, 0.043, 0.035), metal),
        (edge(0.5, 0.15, 0.043, 0.014), black),
    ] {
        for i in 0..8 {
            let j = (i + 1) % 8;
            let n = (outer[j] - outer[i]).cross(inner[i] - outer[i]).normalize();
            crate::scene::quad(&mut mesh, [outer[i], outer[j], inner[j], inner[i]], n, ink);
        }
        outer = inner;
    }
    mesh
}

pub(crate) struct Panel {
    last: Option<Readout>,
    texture: TextureId,
    housing: InstanceId,
    display: InstanceId,
}
impl Panel {
    pub fn new(world: &mut World) -> Self {
        let texture = world.add_texture(&TextureData {
            width: WIDTH as u32,
            height: HEIGHT as u32,
            format: TextureFormat::Rgba8Unorm,
            levels: vec![vec![0; WIDTH * HEIGHT * 4]],
            sampler: Default::default(),
        });
        let mut spawn = |mesh: MeshData, paint: StandardMaterial| {
            let mesh = world.add_mesh(&mesh);
            let material = world.add_material(&paint);
            world.add_instance(Instance {
                mesh,
                material,
                world_from_local: crate::robots::draw::HIDDEN,
                skin: None,
            })
        };
        let housing = spawn(
            bezel(),
            StandardMaterial {
                metallic: 0.4,
                ..Default::default()
            },
        );
        let display = spawn(
            MeshData {
                positions: vec![
                    Vec3::new(-0.5, 0.15, 0.044),
                    Vec3::new(-0.5, -0.15, 0.044),
                    Vec3::new(0.5, -0.15, 0.044),
                    Vec3::new(0.5, 0.15, 0.044),
                ],
                normals: vec![Vec3::Z; 4],
                uvs: vec![Vec2::ZERO, Vec2::Y, Vec2::ONE, Vec2::X],
                indices: vec![0, 1, 2, 0, 2, 3],
                ..Default::default()
            },
            StandardMaterial {
                base_color: Vec3::ZERO.extend(1.),
                emissive: Vec3::splat(5900.),
                emissive_texture: Some(texture),
                reflectance: 0.,
                ..Default::default()
            },
        );
        Self {
            last: None,
            texture,
            housing,
            display,
        }
    }
    pub fn update(&mut self, world: &mut World, live: Option<(Mat4, Vec3, &Vitals, bool)>) {
        let transform = if let Some((root, half, v, paired)) = live {
            let readout = Readout::of(v, paired);
            if Some(&readout) != self.last.as_ref() {
                readout.paint_changes(self.last.as_ref(), |origin, size, pixels| {
                    world.write_texture(self.texture, origin, size, pixels);
                });
                self.last = Some(readout);
            }
            let width = (1.74 * half.z).min(0.54);
            root * Mat4::from_translation(Vec3::new(-half.x - 0.017, half.y - width * 0.105, 0.))
                * Mat4::from_rotation_y(-std::f32::consts::FRAC_PI_2)
                * Mat4::from_rotation_x(-0.18)
                * Mat4::from_scale(Vec3::splat(width))
        } else {
            crate::robots::draw::HIDDEN
        };
        for id in [self.housing, self.display] {
            let mut item = world.instance(id);
            item.world_from_local = transform;
            world.set_instance(id, item);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shooter_sim::{Arena, Session, robot::TWIN_SMG};

    #[test]
    fn instrument_updates_match_a_fresh_screen_and_only_send_changed_readings() {
        let channel = |reading: &str| {
            Some(Channel {
                label: "SMG",
                reading: reading.into(),
            })
        };
        let mut screen = vec![0; WIDTH * HEIGHT * 4];
        let mut last = None;
        let mut update = |hp, guns| {
            let next = Readout { hp, max: 100, guns };
            let mut bytes = 0;
            next.paint_changes(last.as_ref(), |(x, y), (w, h), pixels| {
                assert_eq!(pixels.len(), (w * h * 4) as usize);
                bytes += pixels.len();
                for (row, data) in pixels.chunks_exact(w as usize * 4).enumerate() {
                    let start = ((y as usize + row) * WIDTH + x as usize) * 4;
                    screen[start..start + data.len()].copy_from_slice(data);
                }
            });
            assert!(
                screen == next.pixels(),
                "stale pixels after {last:?} to {next:?}"
            );
            last = Some(next);
            bytes
        };
        update(100, [channel("18"), None]);
        for value in ["7", "0", "RLD", "100%", "8%", "18"] {
            assert!(update(100, [channel(value), None]) <= 64 * 48 * 4);
        }
        update(100, [channel("18"), channel("11")]);
        assert!(update(100, [channel("18"), channel("RLD")]) <= 64 * 48 * 4);
        assert!(update(100, [channel("0"), channel("12")]) <= 2 * 64 * 48 * 4);
        update(25, [channel("0"), channel("12")]);
        update(
            25,
            [
                Some(Channel {
                    label: "RAIL",
                    reading: "100%".into(),
                }),
                channel("12"),
            ],
        );
        update(25, [None, None]);
        update(25, [channel("1"), None]);
    }

    #[test]
    fn panel_tracks_the_selected_copy_health_and_independent_reload() {
        let mut session = Session::new(Arena::greybox()).unwrap();
        session.rebuild(0, TWIN_SMG).unwrap();
        let mut v = Vitals::of(session.local(), 0);
        let full = Readout::of(&v, true);
        assert!(full.guns.iter().flatten().all(|c| c.reading == "18"));
        v.chassis -= 65;
        let hurt = Readout::of(&v, true);
        assert_ne!(hurt.pixels(), full.pixels());
        v.carried[0].load = Load::Reloading(41);
        v.carried[1].load = Load::Magazine(7);
        let pair = Readout::of(&v, true);
        assert_eq!(pair.guns[0].as_ref().unwrap().reading, "RLD");
        assert_eq!(pair.guns[1].as_ref().unwrap().reading, "7");
        v.held = v.carried[1].instance;
        let single = Readout::of(&v, false);
        assert_eq!(single.guns, [pair.guns.into_iter().nth(1).unwrap(), None]);
        v.carried[1].armed = false;
        assert_eq!(Readout::of(&v, false).guns, [None, None]);
    }
}
