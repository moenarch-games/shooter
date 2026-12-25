//! Rigid animation clips. A cycle contains indexed meshes, a list of mesh
//! instances and uniform samples of arm angles and gun-local affine transforms.
//! Geometry is shared by every mounted copy. Only simulation time drives playback.
use super::{
    cycle_data::Reader,
    detail::Levels,
    draw::HIDDEN,
    model::ModelPart,
    pose::{PartStates, RobotState},
};
use crate::gfx::{Instance, InstanceId, MaterialId, StandardMaterial, TextureId, World};
use render_engine::{
    glam::{Mat4, Quat, Vec3},
    mesh::MeshData,
};
use shooter_sim::{Weapon, robot::Kind, weapons::Load};
use std::sync::LazyLock;

impl Reader<'_> {
    fn vector(&mut self) -> Vec3 {
        Vec3::from_array(self.xyz())
    }

    #[cfg(test)]
    pub(super) fn mesh(&mut self) -> (MeshData, Vec3) {
        let mut mesh = MeshData::default();
        let (emissive, indices) = self.read_mesh(|position, normal, color| {
            mesh.positions.push(Vec3::from(position));
            mesh.normals.push(Vec3::from(normal));
            mesh.colors.push(Vec3::from(color).extend(1.));
        });
        mesh.indices = indices;
        (mesh, Vec3::from(emissive))
    }
}
fn instance(
    world: &mut World,
    mesh: crate::gfx::MeshId,
    emissive: Vec3,
    baked: Option<[TextureId; 2]>,
) -> Instance {
    Instance {
        mesh,
        material: world.add_material(&StandardMaterial {
            emissive,
            metallic: 0.49,
            perceptual_roughness: 0.33,
            baked,
            ..Default::default()
        }),
        world_from_local: HIDDEN,
        skin: None,
    }
}
struct Frame {
    angles: Vec3,
    objects: Vec<Mat4>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Attachment {
    Gun,
    Deck,
    Hook,
}

struct Cycle {
    asset: &'static str,
    weapon: Weapon,
    meshes: Vec<(MeshData, Vec3)>,
    pieces: Vec<(usize, Attachment)>,
    clips: Vec<Vec<Frame>>,
}
impl Cycle {
    fn read(weapon: Weapon, asset: &'static str, bytes: &'static [u8]) -> Self {
        let mut r = Reader(bytes);
        let meshes = (0..r.count()).map(|_| r.packed_piece()).collect();
        let pieces: Vec<_> = (0..r.count())
            .map(|_| {
                (
                    r.count(),
                    match r.count() {
                        0 => Attachment::Gun,
                        1 => Attachment::Deck,
                        2 => Attachment::Hook,
                        _ => unreachable!("unknown attachment in embedded clip"),
                    },
                )
            })
            .collect();
        let clips = (0..r.count())
            .map(|_| {
                (0..r.count())
                    .map(|_| Frame {
                        angles: r.vector(),
                        objects: pieces
                            .iter()
                            .map(|_| {
                                Mat4::from_cols(
                                    r.vector().extend(0.),
                                    r.vector().extend(0.),
                                    r.vector().extend(0.),
                                    r.vector().extend(1.),
                                )
                            })
                            .collect(),
                    })
                    .collect()
            })
            .collect();
        assert!(r.0.is_empty());
        Self {
            weapon,
            asset,
            meshes,
            pieces,
            clips,
        }
    }
}
static CYCLES: LazyLock<[Cycle; 6]> = LazyLock::new(|| {
    macro_rules! clip {
        ($weapon:ident, $file:literal) => {
            Cycle::read(
                Weapon::$weapon,
                $file,
                include_bytes!(concat!(env!("OUT_DIR"), "/", $file, ".packed")),
            )
        };
    }
    [
        clip!(Shotgun, "double.cycle"),
        clip!(PumpGun, "pump.cycle"),
        clip!(AcidSprayer, "acid.cycle"),
        clip!(RocketLauncher, "bazooka.cycle"),
        clip!(RailGun, "rail.cycle"),
        clip!(Grapple, "grapple.cycle"),
    ]
});
/// The two feed clips were authored over the front edge of the deck.
/// The actual reserved socket is one cell aft of the turntable.
#[derive(Clone, Copy)]
pub(super) struct Feed {
    pub travel: f32,
    stowed: f32,
}

impl Feed {
    const INSET: f32 = 0.092;
    const DROP: f32 = 0.085;

    fn of(weapon: Weapon, angles: Vec3, docking: bool) -> Option<Self> {
        let (fold, stowed) = match weapon {
            Weapon::AcidSprayer => (0.19, 0.255),
            Weapon::PumpGun => (0.46, 0.112),
            _ => return None,
        };
        let travel = if docking {
            (angles.x / fold).clamp(0., 1.)
        } else {
            0.
        };
        Some(Self { travel, stowed })
    }

    pub fn deck(self, base: Mat4) -> Mat4 {
        let lift = super::pose::ramp(self.travel, 0.2, 0.84);
        base * Mat4::from_rotation_y(std::f32::consts::PI)
            * Mat4::from_translation(Vec3::new(
                0.,
                -self.stowed + lift * (self.stowed - Self::DROP),
                -Self::INSET,
            ))
    }

    /// Retarget the rigid links to the recessed port, preserving the
    /// absolute barrel angle and the contact point of the original clip.
    pub fn fold(self, angles: Vec3) -> Vec3 {
        if self.travel <= 0. {
            return angles;
        }
        let upper = 0.2_f32.hypot(0.17);
        let offset = 0.17_f32.atan2(0.2);
        let fore = 0.2;
        let y =
            upper * (angles.x + offset).cos() + fore * angles.y.cos() - Self::DROP * self.travel;
        let z =
            upper * (angles.x + offset).sin() + fore * angles.y.sin() - Self::INSET * self.travel;
        let r = y.hypot(z);
        let angle = |a: f32, b: f32| {
            ((r * r + a * a - b * b) / (2. * r * a))
                .clamp(-1., 1.)
                .acos()
        };
        let direction = z.atan2(y);
        let contact = Vec3::new(
            direction - angle(upper, fore) - offset,
            direction + angle(fore, upper),
            angles.z,
        );
        angles.lerp(contact, super::pose::ramp(self.travel, 0.24, 1.))
    }
}

/// Keep the tube on target through ignition. Use the rest of the same
/// refire interval for the hatch cycle, including on a rapid-cycler mount.
#[derive(Clone, Copy)]
pub(super) struct Launch {
    pub age: f32,
    pub kick: f32,
    pub reload: f32,
    pub preview: bool,
    pub bore: Mat4,
}

impl Launch {
    fn new(age: f32, interval: f32, preview: bool) -> Self {
        use super::pose::ramp;
        let hold = (interval * 0.3).min(0.20);
        let t = age / hold;
        let kick = ramp(t, 0., 0.23)
            - ramp(t, 0.23, 0.78)
            - 0.09 * (ramp(t, 0.56, 0.78) - ramp(t, 0.78, 1.));
        Self {
            age,
            kick,
            reload: ((age - hold) / (interval - hold)).clamp(0., 1.),
            preview,
            bore: Mat4::IDENTITY,
        }
    }

    pub fn tube(self, frame: Mat4) -> Mat4 {
        frame * Mat4::from_translation(Vec3::NEG_Y * (0.054 * self.kick))
    }

    pub fn round(self) -> Vec3 {
        Vec3::new(-0.1, 0.167 + self.age * (4. + self.age * 44.), 0.)
    }
}

pub(super) struct Sample {
    pub launch: Option<Launch>,
    pub feed: Option<Feed>,
    pub angles: Vec3,
    pub tracking: f32,
    first: &'static Frame,
    next: &'static Frame,
    blend: f32,
}
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub(super) fn sample(
    part: &ModelPart,
    state: &RobotState,
    parts: &PartStates,
    memory: &super::weapon::Memory,
) -> Option<Sample> {
    let Kind::Weapon(weapon) = part.kind else {
        return None;
    };
    let cycle = CYCLES.iter().find(|c| c.weapon == weapon)?;
    let since = state.since_shot(shooter_sim::Instance {
        part: part.id,
        weapon,
    });
    let launch = (weapon == Weapon::RocketLauncher)
        .then(|| Launch::new(since, part.refire, parts.exhibit.is_some()));
    let (clip, phase) = match (weapon, parts.loads.get(part.id)) {
        (Weapon::PumpGun, Load::Refilling { missing, left }) => (
            usize::from(missing) * 2 - 1,
            1. - f32::from(left) / f32::from(missing * 30),
        ),
        (Weapon::PumpGun, Load::Drum(n)) => (usize::from(n - 1) * 2, since / part.refire),
        (Weapon::PumpGun, _) => (1, 1.),
        (Weapon::AcidSprayer, Load::Acid(spent)) => (
            0,
            f32::from(spent) / f32::from(shooter_sim::liquids::ACID_TANK_TICKS),
        ),
        (Weapon::AcidSprayer, _) => (0, 0.),
        (Weapon::Shotgun, _) if parts.shells == Some(0) => (0, 1.),
        (Weapon::Grapple, _) if state.hook.is_some() => (0, (memory.hook_for / 0.75).min(0.26)),
        (Weapon::Grapple, _) if memory.last_hook.is_some() && memory.hook_for < 0.56 => {
            (0, 0.26 + memory.hook_for / 0.75)
        }
        _ => (0, launch.map_or(since / part.refire, |l| l.reload)),
    };
    let frames = &cycle.clips[clip];
    let at = phase.clamp(0., 1.) * (frames.len() - 1) as f32;
    let first = &frames[at.floor() as usize];
    let next = &frames[at.ceil() as usize];
    let blend = at.fract();
    // Only the docking motions take over pitch. A spray or a recoil
    // stays relative to the live aim, even halfway up a ramp.
    let dock = match weapon {
        Weapon::AcidSprayer => clip == 1,
        Weapon::PumpGun => clip % 2 == 1,
        Weapon::RocketLauncher => true,
        _ => false,
    };
    let tracking = if dock {
        1. - super::pose::ramp(phase.min(1. - phase), 0., 0.15)
    } else {
        1.
    };
    let mut angles = first.angles.lerp(next.angles, blend);
    if let Some(l) = launch {
        angles -= Vec3::new(0.08, 0.17, 0.13) * l.kick;
    }
    Some(Sample {
        launch,
        feed: Feed::of(weapon, angles, dock),
        tracking,
        angles: if weapon == Weapon::AcidSprayer && !dock {
            Vec3::ZERO
        } else {
            angles
        },
        first,
        next,
        blend,
    })
}
pub(super) fn index(kind: Kind) -> Option<usize> {
    CYCLES.iter().position(|c| kind == Kind::Weapon(c.weapon))
}

pub(super) struct Library(Vec<Vec<(Instance, Levels)>>);
impl Library {
    pub fn new(world: &mut World, baked: [TextureId; 2]) -> Self {
        Self(
            CYCLES
                .iter()
                .map(|c| {
                    c.meshes
                        .iter()
                        .enumerate()
                        .map(|(i, (mesh, emissive))| {
                            let levels = Levels::upload(
                                world,
                                &format!("{}:{i}", c.asset),
                                mesh,
                                *emissive == Vec3::ZERO,
                            );
                            (instance(world, levels.full, *emissive, Some(baked)), levels)
                        })
                        .collect()
                })
                .collect(),
        )
    }
    pub fn spawn(&self, world: &mut World, kind: Kind) -> Option<Mounted> {
        let index = index(kind)?;
        let ids = CYCLES[index]
            .pieces
            .iter()
            .map(|&(mesh, _)| world.add_instance(self.0[index][mesh].0))
            .collect();
        Some(Mounted {
            index,
            ids,
            shot: Default::default(),
        })
    }
}
pub(super) struct Mounted {
    shot: std::cell::Cell<Option<(f32, Mat4)>>,
    index: usize,
    pub ids: Vec<InstanceId>,
}
pub(super) struct Placement {
    pub distant: bool,
    pub view: Option<super::detail::View>,
    pub frame: Mat4,
    pub deck: Option<Mat4>,
    pub hook: Option<Vec3>,
    pub highlight: Option<MaterialId>,
    pub damaged: bool,
}
impl Mounted {
    /// A preview round keeps the launch direction as the arm recoils.
    /// The live match supplies its own independently simulated projectile.
    pub fn launch_frame(&self, age: f32, frame: Mat4) -> Mat4 {
        if age >= 0.2 {
            self.shot.set(None);
            return frame;
        }
        let bore = self
            .shot
            .get()
            .filter(|(last, _)| *last <= age)
            .map_or(frame, |(_, start)| start);
        self.shot.set(Some((age, bore)));
        bore
    }

    pub fn carried(&self) -> impl Iterator<Item = (usize, InstanceId)> + '_ {
        let cycle = &CYCLES[self.index];
        self.ids
            .iter()
            .copied()
            .enumerate()
            .filter(|(i, _)| cycle.pieces[*i].1 != Attachment::Deck)
    }

    pub fn pieces(&self) -> impl Iterator<Item = (InstanceId, &'static MeshData)> + '_ {
        let cycle = &CYCLES[self.index];
        self.ids
            .iter()
            .copied()
            .zip(cycle.pieces.iter().map(|&(mesh, _)| &cycle.meshes[mesh].0))
    }

    pub fn idle(&self, world: &mut World, library: &Library, frame: Mat4, distant: bool) {
        let cycle = &CYCLES[self.index];
        let rest = match cycle.weapon {
            Weapon::PumpGun => cycle.clips[1].last().unwrap(),
            Weapon::AcidSprayer => &cycle.clips[0][0],
            _ => cycle.clips[0].last().unwrap(),
        };
        self.draw(
            world,
            library,
            &Sample {
                feed: None,
                launch: None,
                angles: Vec3::ZERO,
                tracking: 1.,
                first: rest,
                next: rest,
                blend: 0.,
            },
            Placement {
                distant,
                view: None,
                frame,
                deck: None,
                hook: None,
                highlight: None,
                damaged: false,
            },
        );
    }

    pub fn draw(
        &self,
        world: &mut World,
        library: &Library,
        sample: &Sample,
        placement: Placement,
    ) {
        let cycle = &CYCLES[self.index];
        for (i, &id) in self.ids.iter().enumerate() {
            let (mesh, role) = cycle.pieces[i];
            let (mut instance, levels) = library.0[self.index][mesh];
            // Only the flying magnet can be close to the camera independently
            // of its owner. The launcher and the other guns stay on the robot.
            let flying = role == Attachment::Hook && placement.hook.is_some();
            instance.mesh = levels.select(
                placement.distant && !flying,
                placement.damaged && role != Attachment::Deck,
            );
            let mut frame = if role == Attachment::Deck {
                placement.deck.unwrap_or(HIDDEN)
            } else {
                placement.frame
            };
            if let Some(launch) = sample.launch {
                // Tube and shroud slide along the fixed handgrip. The preview
                // borrows the round and its luminous band from the idle lift.
                // Live rockets are already drawn from the match snapshot.
                match i {
                    2 | 3 => frame = launch.tube(frame),
                    8 | 9 if launch.preview && launch.age < 0.19 => {
                        instance.world_from_local =
                            launch.bore * Mat4::from_translation(launch.round());
                        world.set_instance(id, instance);
                        continue;
                    }
                    _ => {}
                }
            }
            if role == Attachment::Hook
                && let Some(target) = placement.hook
            {
                // Point the magnetic face down the cable, with its contact
                // surface on the target even when the arm looks elsewhere.
                let origin = frame.transform_point3(Vec3::Y * 0.283);
                let forward = frame.y_axis.truncate().normalize_or(Vec3::Y);
                let axis = (target - origin).normalize_or(forward);
                frame = Mat4::from_quat(Quat::from_rotation_arc(forward, axis)) * frame;
                frame.w_axis = target.extend(1.) - frame.y_axis * 0.393;
            }
            let local = interpolate(
                sample.first.objects[i],
                sample.next.objects[i],
                sample.blend,
            );
            if local.w_axis.length() < 50. && (role != Attachment::Deck || placement.deck.is_some())
            {
                instance.world_from_local = frame * local;
            }
            if let Some(material) = placement.highlight {
                instance.material = material;
            }
            levels.bounds.place(world, id, instance, placement.view);
        }
    }
}

/// Keep the cross-section of a spinning drum or swinging latch rigid.
/// Hidden pieces and collapsed effects switch discretely at the sample boundary.
fn interpolate(a: Mat4, b: Mat4, t: f32) -> Mat4 {
    if t == 0. || a == b {
        return a;
    }
    if a.w_axis.length_squared() > 2500.
        || b.w_axis.length_squared() > 2500.
        || a.determinant().abs() < 1e-10
        || b.determinant().abs() < 1e-10
    {
        return if t < 0.5 { a } else { b };
    }
    let (sa, ra, ta) = a.to_scale_rotation_translation();
    let (sb, rb, tb) = b.to_scale_rotation_translation();
    Mat4::from_scale_rotation_translation(
        sa.lerp(sb, t),
        ra.normalize().slerp(rb.normalize(), t),
        ta.lerp(tb, t),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn feeders_fit_the_two_reserved_cells_and_the_wrist_follows_the_port() {
        let wrist = |a: Vec3| {
            let rotate = |angle| Mat4::from_rotation_x(angle);
            let pivot = Vec3::NEG_Z * 0.17;
            pivot
                + rotate(a.x).transform_vector3(Vec3::Y * 0.2 - pivot)
                + rotate(a.y).transform_vector3(Vec3::Y * 0.2)
        };
        for cycle in CYCLES
            .iter()
            .filter(|c| matches!(c.weapon, Weapon::PumpGun | Weapon::AcidSprayer))
        {
            for clip in cycle.clips.iter().skip(1).step_by(2) {
                let mut docked = false;
                for sample in clip {
                    let feed = Feed::of(cycle.weapon, sample.angles, true).unwrap();
                    let deck = feed.deck(Mat4::IDENTITY);
                    if feed.travel >= 0.9999 {
                        let socket = deck.transform_point3(wrist(sample.angles));
                        let tip = Mat4::from_rotation_y(std::f32::consts::PI)
                            .transform_point3(wrist(feed.fold(sample.angles)));
                        assert!(tip.distance(socket) < 0.0001);
                        docked = true;
                    }
                    for (&(mesh, role), local) in cycle.pieces.iter().zip(&sample.objects) {
                        if role != Attachment::Deck || local.w_axis.length() > 50. {
                            continue;
                        }
                        let transform = deck * *local;
                        for p in &cycle.meshes[mesh].0.positions {
                            let at = transform.transform_point3(*p);
                            assert!(at.x.abs() <= 0.1 && (-0.3..=0.1).contains(&at.z), "{at:?}");
                            if feed.travel == 0. {
                                assert!(at.y <= -0.195, "idle feeder above deck: {at:?}");
                            }
                        }
                    }
                }
                assert!(docked);
            }
        }
    }

    #[test]
    fn launcher_fires_before_the_hatch_opens_and_recovers_on_time() {
        for interval in [0.6, 0.8, 1.] {
            let at = |age| Launch::new(age, interval, true);
            assert_eq!(at(0.).kick, 0.);
            let kick = at(0.045);
            assert!(kick.tube(Mat4::IDENTITY).w_axis.y < -0.05);
            assert_eq!(kick.reload, 0.);
            assert!(at(0.08).round().y > 0.514);
            assert_eq!(at(0.21).kick, 0.);
            assert!(at(0.5).reload > 0.);
            assert_eq!(at(interval).reload, 1.);
            assert_eq!(at(f32::INFINITY).kick, 0.);
        }
    }

    #[test]
    fn rigid_turns_keep_their_radius_and_hidden_parts_never_fly_in() {
        let start = Mat4::IDENTITY;
        let end = Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let half = interpolate(start, end, 0.5);
        assert!(half.abs_diff_eq(Mat4::from_rotation_y(std::f32::consts::FRAC_PI_4), 1e-5));
        assert_eq!(interpolate(HIDDEN, end, 0.25), HIDDEN);
        assert_eq!(interpolate(HIDDEN, end, 0.75), end);
    }

    #[test]
    fn distant_weapons_budget_every_moving_piece_including_repeated_copies() {
        for cycle in CYCLES.iter() {
            let triangles: usize = cycle
                .pieces
                .iter()
                .map(|&(i, _)| {
                    let mesh = &cycle.meshes[i].0;
                    let key = format!("{}:{i}", cycle.asset);
                    let reduced = crate::robots::detail::compact(&key, mesh);
                    let drawn = reduced.as_ref().unwrap_or(mesh);
                    assert!(!drawn.indices.is_empty());
                    assert_eq!(drawn.positions.len(), drawn.colors.len());
                    drawn.indices.len() / 3
                })
                .sum();
            assert!(triangles <= 6500, "{}: {triangles}", cycle.asset);
        }
    }

    #[test]
    fn clips_cover_every_drum_load_and_all_transforms_are_finite() {
        for cycle in CYCLES.iter() {
            let expected = match cycle.weapon {
                Weapon::PumpGun => 16,
                Weapon::AcidSprayer => 2,
                _ => 1,
            };
            assert_eq!(cycle.clips.len(), expected);
            for (mesh, _) in &cycle.meshes {
                assert!(!mesh.positions.is_empty());
                assert!(
                    mesh.indices
                        .iter()
                        .all(|i| (*i as usize) < mesh.positions.len())
                );
                assert!(mesh.positions.iter().all(|p| p.is_finite()));
            }
            for clip in &cycle.clips {
                assert!(clip.len() > 1);
                for pair in clip.windows(2) {
                    for (&a, &b) in pair[0].objects.iter().zip(&pair[1].objects) {
                        assert!(interpolate(a, b, 0.5).is_finite());
                    }
                }
                for frame in clip {
                    assert!(frame.angles.is_finite());
                    assert!(frame.objects.iter().all(|m| m.is_finite()));
                    assert_eq!(frame.objects.len(), cycle.pieces.len());
                }
            }
        }
    }
}
