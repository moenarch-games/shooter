//! Fire, smoke and fumes: gas simulated ahead of time (`scripts/bake-flipbooks.sh`), which a
//! particle plays once over its life. Tongues of flame on what burns, the flamethrower's stream,
//! fireballs, and smoke of any colour.

use super::{burst_emitter, facing};
use crate::gfx::{EmitterId, Sheet, World};
use crate::menu::decode;
use render_engine::glam::{Mat4, UVec2, Vec2, Vec3, Vec4};
use render_engine::particles::{
    ColorBlend, ColorOverLife, Emitter, Gradient, InitModifier, Orient, ParticleBlend,
    ShapeDimension, Value,
};

/// The frames of each picture, across and down.
const GRID: UVec2 = UVec2::splat(6);
/// How far a stream of fire reaches unless something is in its way (metres): the flamethrower's.
const REACH: f32 = 6.0;

/// The pictures played.
#[derive(Clone, Copy)]
pub(super) struct Sheets {
    flame: Sheet,
    burst: Sheet,
    pub smoke: Sheet,
}

impl Sheets {
    /// # Panics
    ///
    /// On a picture of its own that is no PNG.
    pub fn new(world: &mut World) -> Self {
        let mut sheet = |bytes: &[u8]| {
            let mut picture = decode(bytes).expect("an effect's picture");
            shrink(&mut picture.levels, picture.width);
            world.add_sheet(&picture, GRID)
        };
        Self {
            flame: sheet(include_bytes!("../../assets/effects/flame.png")),
            burst: sheet(include_bytes!("../../assets/effects/burst.png")),
            smoke: sheet(include_bytes!("../../assets/effects/smoke.png")),
        }
    }
}

/// Adds two smaller copies, each half as wide, so that a far fire does not shimmer. Not more: the
/// frames would run into each other.
fn shrink(levels: &mut Vec<Vec<u8>>, width: u32) {
    let mut width = width as usize;
    for _ in 0..2 {
        let from = &levels[levels.len() - 1];
        let row = 4 * width;
        let half = from
            .chunks_exact(2 * row)
            .flat_map(|rows| {
                (0..width / 2).flat_map(move |x| {
                    (0..4).map(move |c| {
                        let at = 8 * x + c;
                        let sum = [at, at + 4, at + row, at + row + 4]
                            .iter()
                            .map(|&i| u16::from(rows[i]))
                            .sum::<u16>();
                        (sum / 4).to_le_bytes()[0]
                    })
                })
            })
            .collect();
        levels.push(half);
        width /= 2;
    }
}

pub(super) fn over_life(keys: &[(f32, Vec4)]) -> Option<ColorOverLife> {
    Some(ColorOverLife {
        gradient: Gradient::new(keys.to_vec()),
        blend: ColorBlend::Overwrite,
    })
}

fn sized(keys: &[(f32, Vec2)]) -> Option<Gradient<Vec2>> {
    Some(Gradient::new(keys.to_vec()))
}

pub(super) fn between(min: f32, max: f32) -> Value<f32> {
    Value::Uniform { min, max }
}

fn about(center: Vec3, radius: f32) -> InitModifier {
    InitModifier::PositionSphere {
        center,
        radius,
        dimension: ShapeDimension::Volume,
    }
}

fn played(capacity: u32, seed: u32, init: Vec<InitModifier>) -> Emitter {
    Emitter {
        roundness: 0.0,
        depth_fade: 0.2,
        ..burst_emitter(capacity, seed, init)
    }
}

/// A look and its mirror image, taken in turn, so that no two neighbours are alike.
#[derive(Clone, Copy)]
pub(super) struct Pair([EmitterId; 2]);

impl Pair {
    /// `emitter` playing `sheet`; `size` gives the emitter's size over life for a width of `side`
    /// (1 or -1).
    pub fn new(
        world: &mut World,
        sheet: Sheet,
        emitter: &Emitter,
        size: impl Fn(f32) -> Vec<(f32, Vec2)>,
    ) -> Self {
        Self([1.0, -1.0].map(|side: f32| {
            let emitter = Emitter {
                size_over_life: sized(&size(side)),
                seed: if side > 0.0 {
                    emitter.seed
                } else {
                    emitter.seed + 500
                },
                ..emitter.clone()
            };
            world.add_played_emitter(&emitter, sheet)
        }))
    }

    pub fn burst(self, world: &mut World, count: u32, at: Mat4) {
        world.burst(self.0[0], count.div_ceil(2), at);
        if count > 1 {
            world.burst(self.0[1], count / 2, at);
        }
    }

    /// One, of the kind `turn` says.
    pub fn one(self, world: &mut World, turn: usize, at: Mat4) {
        world.burst(self.0[turn % 2], 1, at);
    }
}

/// Smoke rising with `rise` (m/s²), `sizes` metres wide at first and at last, `colour` in the light
/// and as thick as its alpha, for `life` seconds.
pub(super) fn smoke(
    world: &mut World,
    sheet: Sheet,
    [capacity, seed]: [u32; 2],
    colour: Vec4,
    sizes: [f32; 2],
    life: [f32; 2],
    rise: f32,
) -> Pair {
    let emitter = Emitter {
        accel: Vec3::Y * rise,
        color_over_life: over_life(&[
            (0.0, colour.truncate().extend(0.0)),
            (0.12, colour),
            (0.55, colour.truncate().extend(0.6 * colour.w)),
            (1.0, colour.truncate().extend(0.0)),
        ]),
        blend: ParticleBlend::Alpha,
        // Each lies as it drifts: no two puffs stand upright side by side.
        orient: Orient::AlongVelocity,
        ..played(
            capacity,
            seed,
            vec![
                about(Vec3::ZERO, 0.4 * sizes[0]),
                InitModifier::Velocity(Value::Uniform {
                    min: Vec3::new(-0.35, 0.1, -0.35),
                    max: Vec3::new(0.35, 0.55, 0.35),
                }),
                InitModifier::Lifetime(between(life[0], life[1])),
            ],
        )
    };
    let [from, to] = sizes;
    Pair::new(world, sheet, &emitter, |side| {
        vec![
            (0.0, Vec2::new(side * from, from)),
            (
                0.4,
                Vec2::new(side * (0.45 * from + 0.55 * to), 0.45 * from + 0.55 * to),
            ),
            (1.0, Vec2::new(side * to, to)),
        ]
    })
}

pub(super) struct Fire {
    /// Low, middling and tall tongues.
    tongues: [Pair; 3],
    stream: Pair,
    lick: Pair,
    ball: Pair,
    soot: Pair,
    column: Pair,
    embers: EmitterId,
    /// Which looks come next.
    turn: usize,
}

impl Fire {
    pub fn new(world: &mut World, sheets: Sheets) -> Self {
        let tongue = |world: &mut World, seed, tall: f32, life: [f32; 2]| {
            let wide = 0.65 * tall;
            let emitter = Emitter {
                accel: Vec3::Y * 0.5,
                color_over_life: over_life(&[
                    (0.0, Vec4::new(1.9, 1.5, 1.1, 0.7)),
                    (0.5, Vec4::new(1.7, 1.15, 0.8, 1.0)),
                    (1.0, Vec4::new(1.1, 0.6, 0.35, 0.6)),
                ]),
                ..played(
                    384,
                    seed,
                    vec![
                        // Its foot, a tenth up the picture, stands where it burns.
                        about(Vec3::Y * 0.44 * tall, 0.08),
                        InitModifier::Velocity(Value::Uniform {
                            min: Vec3::new(-0.12, 0.0, -0.12),
                            max: Vec3::new(0.12, 0.25, 0.12),
                        }),
                        InitModifier::Lifetime(between(life[0], life[1])),
                    ],
                )
            };
            Pair::new(world, sheets.flame, &emitter, |side| {
                vec![
                    (0.0, Vec2::new(0.8 * side * wide, 0.8 * tall)),
                    (0.4, Vec2::new(side * wide, tall)),
                    (1.0, Vec2::new(0.9 * side * wide, 1.1 * tall)),
                ]
            })
        };
        let hot = |heat: f32| {
            over_life(&[
                (0.0, Vec4::new(1.3, 1.25, 1.2, 1.0) * heat),
                (0.35, Vec4::new(1.0, 0.8, 0.65, 1.0) * heat),
                (1.0, Vec4::new(0.55, 0.3, 0.2, 0.0) * heat),
            ])
        };
        let square = |from: f32, half: f32, to: f32| {
            move |side: f32| {
                [(0.0, from), (0.35, half), (1.0, to)]
                    .map(|(t, size)| (t, Vec2::new(side * size, size)))
                    .to_vec()
            }
        };
        let stream = Emitter {
            accel: Vec3::Y * 2.2,
            color_over_life: hot(2.4),
            orient: Orient::AlongVelocity,
            ..played(
                512,
                61,
                vec![
                    about(Vec3::ZERO, 0.03),
                    InitModifier::VelocityCone {
                        direction: Vec3::Z,
                        spread: 0.07,
                        speed: between(0.8 * REACH / 0.42, 1.05 * REACH / 0.42),
                    },
                    InitModifier::Lifetime(between(0.34, 0.5)),
                ],
            )
        };
        let thrown = |seed, radius, speed: [f32; 2], life: [f32; 2], heat| Emitter {
            accel: Vec3::Y * 1.6,
            color_over_life: hot(heat),
            orient: Orient::AlongVelocity,
            ..played(
                192,
                seed,
                vec![
                    about(Vec3::ZERO, radius),
                    InitModifier::VelocitySphere {
                        center: Vec3::ZERO,
                        speed: between(speed[0], speed[1]),
                    },
                    InitModifier::Lifetime(between(life[0], life[1])),
                ],
            )
        };
        let embers = Emitter {
            accel: Vec3::Y * 1.2,
            size_over_life: sized(&[(0.0, Vec2::new(0.05, 0.02)), (1.0, Vec2::new(0.02, 0.01))]),
            color_over_life: over_life(&[
                (0.0, Vec4::new(9.0, 4.5, 1.2, 1.0)),
                (0.6, Vec4::new(6.0, 1.6, 0.2, 1.0)),
                (1.0, Vec4::new(1.0, 0.1, 0.0, 0.0)),
            ]),
            orient: Orient::AlongVelocity,
            ..burst_emitter(
                512,
                87,
                vec![
                    about(Vec3::Y * 0.2, 0.25),
                    InitModifier::Velocity(Value::Uniform {
                        min: Vec3::new(-0.7, 0.8, -0.7),
                        max: Vec3::new(0.7, 2.6, 0.7),
                    }),
                    InitModifier::Lifetime(between(0.6, 1.5)),
                ],
            )
        };
        Self {
            tongues: [
                tongue(world, 83, 0.55, [0.4, 0.65]),
                tongue(world, 84, 0.95, [0.5, 0.8]),
                tongue(world, 85, 1.5, [0.65, 0.95]),
            ],
            stream: Pair::new(world, sheets.burst, &stream, square(0.16, 0.75, 1.5)),
            lick: Pair::new(
                world,
                sheets.burst,
                &thrown(62, 0.12, [0.6, 2.2], [0.25, 0.45], 2.0),
                square(0.35, 0.9, 1.3),
            ),
            ball: Pair::new(
                world,
                sheets.burst,
                &thrown(41, 0.35, [0.6, 3.2], [0.4, 0.75], 3.6),
                square(1.3, 2.7, 3.4),
            ),
            soot: smoke(
                world,
                sheets.smoke,
                [192, 42],
                Vec4::new(0.13, 0.12, 0.115, 1.0),
                [1.9, 4.6],
                [1.6, 3.2],
                0.8,
            ),
            column: smoke(
                world,
                sheets.smoke,
                [256, 88],
                Vec4::new(0.1, 0.09, 0.09, 0.8),
                [0.8, 2.8],
                [1.4, 2.6],
                1.3,
            ),
            embers: world.add_emitter(&embers),
            turn: 0,
        }
    }

    /// A tongue of flame on something that burns at `at`, `tall` 0 to 1.
    pub fn tongue(&mut self, world: &mut World, at: Vec3, tall: f32) {
        self.turn += 1;
        let kind = if tall < 0.4 {
            0
        } else if tall < 0.85 {
            1
        } else {
            2
        };
        self.tongues[kind].one(world, self.turn, Mat4::from_translation(at));
    }

    /// The dark smoke and the sparks that rise off a fire at `at`.
    pub fn smoulder(&mut self, world: &mut World, at: Vec3) {
        self.turn += 1;
        let over = Mat4::from_translation(at + Vec3::Y * 0.9);
        self.column.one(world, self.turn, over);
        world.burst(self.embers, 2, Mat4::from_translation(at));
    }

    /// A tick of a stream of fire from `muzzle` to `end`, against a surface facing `against`.
    pub fn stream(&mut self, world: &mut World, muzzle: Vec3, end: Vec3, against: Option<Vec3>) {
        self.turn += 1;
        let span = end - muzzle;
        let reach = (span.length() / REACH).max(0.05);
        let along = facing(muzzle, span) * Mat4::from_scale(Vec3::splat(reach));
        self.stream.burst(world, 3, along);
        if let Some(normal) = against {
            let spot = Mat4::from_translation(end + normal * 0.12);
            self.lick.one(world, self.turn, spot);
        }
        if self.turn.is_multiple_of(4) {
            self.column
                .one(world, self.turn / 4, Mat4::from_translation(end + Vec3::Y));
            world.burst(self.embers, 1, Mat4::from_translation(end));
        }
    }

    /// Fire that licks at something burnt at `at`, `left` of it (1 to 0).
    pub fn lick(&mut self, world: &mut World, at: Vec3, left: f32) {
        self.turn += 1;
        if self.turn.is_multiple_of(4) {
            self.tongue(world, at - Vec3::Y * 0.08, 0.6 * left);
        }
        if self.turn.is_multiple_of(37) {
            self.smoulder(world, at);
        }
    }

    /// The ball of fire and the soot of a blast `size` times as large as a rocket's.
    pub fn blast(&mut self, world: &mut World, middle: Vec3, size: f32) {
        let place = Mat4::from_translation(middle) * Mat4::from_scale(Vec3::splat(size));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let count = |n: f32| (n * size * size).ceil() as u32;
        self.ball.burst(world, count(8.0), place);
        self.soot.burst(world, count(13.0), place);
    }
}
