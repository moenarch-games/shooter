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
    glam::{Mat4, Quat, Vec3, Vec4},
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

    /// The acid sprayer with oil in its tank: what is green on it is amber.
    fn with_oil(mut self) -> Self {
        let amber = |c: Vec3| {
            if c.y > 1.25 * c.x.max(c.z) {
                Vec3::new(c.y, 0.36 * c.y, 0.03 * c.y)
            } else {
                c
            }
        };
        for (mesh, emissive) in &mut self.meshes {
            *emissive = amber(*emissive);
            for color in &mut mesh.colors {
                *color = amber(color.truncate()).extend(color.w);
            }
        }
        self
    }
}
static CYCLES: LazyLock<[Cycle; 7]> = LazyLock::new(|| {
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
        clip!(OilSprayer, "acid.cycle").with_oil(),
        clip!(RocketLauncher, "bazooka.cycle"),
        clip!(RailGun, "rail.cycle"),
        clip!(Grapple, "grapple.cycle"),
    ]
});
pub(super) struct Sample {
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
    let since = state.since_shot(shooter_sim::Instance {
        part: part.id,
        weapon,
    });
    let cycle = CYCLES.iter().find(|c| c.weapon == weapon)?;
    // The oil sprayer moves as the acid sprayer does.
    let weapon = match weapon {
        Weapon::OilSprayer => Weapon::AcidSprayer,
        weapon => weapon,
    };
    let (clip, phase) = match (weapon, parts.loads.get(part.id)) {
        (Weapon::PumpGun, Load::Refilling { missing, left }) => (
            usize::from(missing) * 2 - 1,
            1. - f32::from(left) / f32::from(missing * 30),
        ),
        (Weapon::PumpGun, Load::Drum(n)) => (usize::from(n - 1) * 2, since / part.refire),
        (Weapon::PumpGun, _) => (1, 1.),
        (Weapon::AcidSprayer, Load::Flushing(left)) => (1, 1. - f32::from(left.min(300)) / 300.),
        (Weapon::AcidSprayer, Load::Tank(spent)) => (0, f32::from(spent) / 300.),
        (Weapon::AcidSprayer, _) => (0, 0.),
        (Weapon::Shotgun, _) if parts.shells == Some(0) => (0, 1.),
        (Weapon::Grapple, _) if state.hook.is_some() => (0, (memory.hook_for / 0.75).min(0.26)),
        (Weapon::Grapple, _) if memory.last_hook.is_some() && memory.hook_for < 0.56 => {
            (0, 0.26 + memory.hook_for / 0.75)
        }
        _ => (0, since / part.refire),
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
    Some(Sample {
        tracking,
        angles: if weapon == Weapon::AcidSprayer && !dock {
            Vec3::ZERO
        } else {
            first.angles.lerp(next.angles, blend)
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
                            let levels = Levels::upload(world, &format!("{}:{i}", c.asset), mesh);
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
        Some(Mounted { index, ids })
    }
}
pub(super) struct Mounted {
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
    pub tint: Vec3,
}
impl Mounted {
    pub fn pieces(&self) -> impl Iterator<Item = (InstanceId, &'static MeshData)> + '_ {
        let cycle = &CYCLES[self.index];
        self.ids
            .iter()
            .copied()
            .zip(cycle.pieces.iter().map(|&(mesh, _)| &cycle.meshes[mesh].0))
    }

    pub fn bounds(
        &self,
        library: &Library,
    ) -> impl Iterator<Item = (InstanceId, super::detail::Bounds)> {
        let meshes = &library.0[self.index];
        self.ids.iter().copied().zip(
            CYCLES[self.index]
                .pieces
                .iter()
                .map(|&(i, _)| meshes[i].1.bounds),
        )
    }

    pub fn idle(&self, world: &mut World, library: &Library, frame: Mat4, distant: bool) {
        let cycle = &CYCLES[self.index];
        let rest = match cycle.weapon {
            Weapon::PumpGun => cycle.clips[1].last().unwrap(),
            Weapon::AcidSprayer | Weapon::OilSprayer => &cycle.clips[0][0],
            _ => cycle.clips[0].last().unwrap(),
        };
        self.draw(
            world,
            library,
            &Sample {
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
                tint: Vec3::ONE,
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
            instance.mesh = levels.select(placement.distant && !flying);
            let mut frame = if role == Attachment::Deck {
                placement.deck.unwrap_or(HIDDEN)
            } else {
                placement.frame
            };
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
            let a = sample.first.objects[i];
            let b = sample.next.objects[i];
            // A hidden piece must never interpolate through the arena on its way in.
            let local = if a.w_axis.length() > 50. || b.w_axis.length() > 50. {
                if sample.blend < 0.5 { a } else { b }
            } else {
                let mix = |a: Vec4, b: Vec4| a.lerp(b, sample.blend);
                Mat4::from_cols(
                    mix(a.x_axis, b.x_axis),
                    mix(a.y_axis, b.y_axis),
                    mix(a.z_axis, b.z_axis),
                    mix(a.w_axis, b.w_axis),
                )
            };
            if local.w_axis.length() < 50. && (role != Attachment::Deck || placement.deck.is_some())
            {
                instance.world_from_local = frame * local;
            }
            if let Some(material) = placement.highlight {
                instance.material = material;
            }
            levels
                .bounds
                .place_tinted(world, id, instance, placement.view, placement.tint);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
                Weapon::AcidSprayer | Weapon::OilSprayer => 2,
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
                for frame in clip {
                    assert!(frame.angles.is_finite());
                    assert!(frame.objects.iter().all(|m| m.is_finite()));
                    assert_eq!(frame.objects.len(), cycle.pieces.len());
                }
            }
        }
    }
}
