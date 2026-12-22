//! Rigid animation clips. A cycle contains indexed meshes, a list of mesh
//! instances and uniform samples of arm angles and gun-local affine transforms.
//! Geometry is shared by every mounted copy. Only simulation time drives playback.
use super::{
    draw::HIDDEN,
    model::ModelPart,
    pose::{PartStates, RobotState},
};
use crate::gfx::{Instance, InstanceId, MaterialId, StandardMaterial, World};
use render_engine::{
    glam::{Mat4, Quat, Vec3, Vec4},
    mesh::MeshData,
};
use shooter_sim::{Weapon, robot::Kind, weapons::Load};
use std::sync::LazyLock;

struct Reader(&'static [u8]);
impl Reader {
    fn word(&mut self) -> [u8; 4] {
        let (head, tail) = self.0.split_at(4);
        self.0 = tail;
        head.try_into().unwrap()
    }
    fn count(&mut self) -> usize {
        u32::from_le_bytes(self.word()) as usize
    }
    fn vector(&mut self) -> Vec3 {
        Vec3::from_array(std::array::from_fn(|_| f32::from_le_bytes(self.word())))
    }
    fn mesh(&mut self) -> (MeshData, Vec3) {
        let emissive = self.vector();
        let mut mesh = MeshData::default();
        for _ in 0..self.count() {
            mesh.positions.push(self.vector());
            mesh.normals.push(self.vector());
            mesh.colors.push(self.vector().extend(1.));
        }
        mesh.indices = (0..self.count())
            .map(|_| u32::from_le_bytes(self.word()))
            .collect();
        (mesh, emissive)
    }
}
fn upload(world: &mut World, (mesh, emissive): &(MeshData, Vec3)) -> Instance {
    Instance {
        mesh: world.add_mesh(mesh),
        material: world.add_material(&StandardMaterial {
            emissive: *emissive,
            metallic: 0.49,
            perceptual_roughness: 0.33,
            ..Default::default()
        }),
        world_from_local: HIDDEN,
        skin: None,
    }
}
pub(crate) fn spill(world: &mut World) -> Vec<Instance> {
    let mut data = Reader(include_bytes!("../../assets/spill.mesh"));
    let mut layers = Vec::new();
    while !data.0.is_empty() {
        layers.push(upload(world, &data.mesh()));
    }
    layers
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
    weapon: Weapon,
    meshes: Vec<(MeshData, Vec3)>,
    pieces: Vec<(usize, Attachment)>,
    clips: Vec<Vec<Frame>>,
}
impl Cycle {
    fn read(weapon: Weapon, bytes: &'static [u8]) -> Self {
        let mut r = Reader(bytes);
        let meshes = (0..r.count()).map(|_| r.mesh()).collect();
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
            meshes,
            pieces,
            clips,
        }
    }
}
static CYCLES: LazyLock<[Cycle; 6]> = LazyLock::new(|| {
    [
        Cycle::read(Weapon::Shotgun, include_bytes!("../../assets/double.cycle")),
        Cycle::read(Weapon::PumpGun, include_bytes!("../../assets/pump.cycle")),
        Cycle::read(
            Weapon::AcidSprayer,
            include_bytes!("../../assets/acid.cycle"),
        ),
        Cycle::read(
            Weapon::RocketLauncher,
            include_bytes!("../../assets/bazooka.cycle"),
        ),
        Cycle::read(Weapon::RailGun, include_bytes!("../../assets/rail.cycle")),
        Cycle::read(
            Weapon::Grapple,
            include_bytes!("../../assets/grapple.cycle"),
        ),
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
    let cycle = CYCLES.iter().find(|c| c.weapon == weapon)?;
    let since = state.since_shot(shooter_sim::Instance {
        part: part.id,
        weapon,
    });
    let (clip, phase) = match (weapon, parts.loads.get(part.id)) {
        (Weapon::PumpGun, Load::Refilling { missing, left }) => (
            usize::from(missing) * 2 - 1,
            1. - f32::from(left) / f32::from(missing * 30),
        ),
        (Weapon::PumpGun, Load::Drum(n)) => (usize::from(n - 1) * 2, since / part.refire),
        (Weapon::PumpGun, _) => (1, 1.),
        (Weapon::AcidSprayer, Load::Flushing(left)) => (1, 1. - f32::from(left.min(300)) / 300.),
        (Weapon::AcidSprayer, Load::Acid(spent)) => (0, f32::from(spent) / 300.),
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

pub(super) struct Library(Vec<Vec<Instance>>);
impl Library {
    pub fn new(world: &mut World) -> Self {
        Self(
            CYCLES
                .iter()
                .map(|c| c.meshes.iter().map(|m| upload(world, m)).collect())
                .collect(),
        )
    }
    pub fn spawn(&self, world: &mut World, kind: Kind) -> Option<Mounted> {
        let index = index(kind)?;
        let ids = CYCLES[index]
            .pieces
            .iter()
            .map(|&(mesh, _)| world.add_instance(self.0[index][mesh]))
            .collect();
        Some(Mounted { index, ids })
    }
}
pub(super) struct Mounted {
    index: usize,
    pub ids: Vec<InstanceId>,
}
pub(super) struct Placement {
    pub frame: Mat4,
    pub deck: Option<Mat4>,
    pub hook: Option<Vec3>,
    pub highlight: Option<MaterialId>,
}
impl Mounted {
    pub fn pieces(&self) -> impl Iterator<Item = (InstanceId, &'static MeshData)> + '_ {
        let cycle = &CYCLES[self.index];
        self.ids
            .iter()
            .copied()
            .zip(cycle.pieces.iter().map(|&(mesh, _)| &cycle.meshes[mesh].0))
    }

    pub fn idle(&self, world: &mut World, library: &Library, frame: Mat4) {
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
                angles: Vec3::ZERO,
                tracking: 1.,
                first: rest,
                next: rest,
                blend: 0.,
            },
            Placement {
                frame,
                deck: None,
                hook: None,
                highlight: None,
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
            let mut instance = library.0[self.index][mesh];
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
            world.set_instance(id, instance);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
                for frame in clip {
                    assert!(frame.angles.is_finite());
                    assert!(frame.objects.iter().all(|m| m.is_finite()));
                    assert_eq!(frame.objects.len(), cycle.pieces.len());
                }
            }
        }
    }
}
