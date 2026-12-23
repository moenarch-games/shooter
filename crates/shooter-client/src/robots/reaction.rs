//! Short-lived effects on the struck component and the fittings it carries.
use super::{breakup::Flashes, pose::ramp};
use crate::gfx::World;
use render_engine::{
    glam::{Mat4, Vec3},
    mesh::MeshData,
};
use shooter_sim::robot::PartId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Impact,
    Acid,
}

#[derive(Clone, Copy, Debug)]
pub struct Reaction {
    pub part: PartId,
    pub cause: Cause,
    age: f32,
    since_hit: f32,
}

impl Reaction {
    pub fn new(part: PartId, cause: Cause, age: f32) -> Self {
        Self {
            part,
            cause,
            age,
            since_hit: age,
        }
    }

    pub(crate) fn advance(&mut self, seconds: f32) -> bool {
        self.age += seconds;
        self.since_hit += seconds;
        self.active()
    }

    fn active(&self) -> bool {
        self.since_hit
            < match self.cause {
                Cause::Impact => 0.75,
                Cause::Acid => 1.65,
            }
    }

    // Successive droplets keep the reaction alive without restarting the fizz.
    pub(super) fn refresh(&mut self) {
        if self.cause == Cause::Impact && self.age >= 0.12 {
            self.age = 0.;
        }
        self.since_hit = 0.;
    }
}

/// Keep a handful of surface points before the CPU mesh is released.
#[derive(Clone)]
pub(super) struct Surface([Contact; 16]);

#[derive(Clone)]
struct Contact {
    point: Vec3,
    normal: Vec3,
    joint: Option<usize>,
}

impl Surface {
    pub fn sample(mesh: &MeshData) -> Self {
        // Spread contacts over the whole part even when most of its
        // vertices describe a single detail such as a bolt or barrel.
        let mut candidates: Vec<_> = mesh
            .positions
            .iter()
            .enumerate()
            .step_by(mesh.positions.len().div_ceil(128).max(1))
            .map(|(index, point)| (index, *point, f32::INFINITY))
            .collect();
        Self(std::array::from_fn(|_| {
            let at = candidates
                .iter()
                .max_by(|a, b| a.2.total_cmp(&b.2))
                .map_or(0, |c| c.0);
            let point = mesh.positions.get(at).copied().unwrap_or(Vec3::ZERO);
            for (_, other, distance) in &mut candidates {
                *distance = distance.min(point.distance_squared(*other));
            }
            Contact {
                point,
                normal: mesh.normals.get(at).copied().unwrap_or(Vec3::Y),
                joint: mesh.joints.get(at).map(|indices| usize::from(indices[0])),
            }
        }))
    }
}

impl Flashes {
    pub(super) fn react(
        &mut self,
        world: &mut World,
        surface: &Surface,
        frame: Mat4,
        palette: Option<&[Mat4]>,
        hit: Reaction,
    ) {
        if !hit.active() {
            return;
        }
        let age = hit.age;
        let seed = usize::from(hit.part.0);
        for (i, contact) in surface.0.iter().enumerate() {
            let pose = contact
                .joint
                .and_then(|j| palette?.get(j))
                .map_or(frame, |bone| frame * *bone);
            let at = pose.transform_point3(contact.point);
            let normal = pose.transform_vector3(contact.normal).normalize_or(Vec3::Y);
            let n = ((i * 7 + seed) % 16) as u8;
            let phase = f32::from(n) / 16.;
            match hit.cause {
                Cause::Impact => {
                    let t = age - phase * 0.09;
                    if !(0.0..0.74).contains(&t) {
                        continue;
                    }
                    let heat = 1. - ramp(t, 0.02, 0.74);
                    let radius = (0.008 + 0.012 * phase) * heat;
                    self.place(
                        world,
                        at,
                        Vec3::Y,
                        radius,
                        radius,
                        if t < 0.08 { self.hot } else { self.ember },
                    );
                    let axis = super::breakup::direction(u16::from(n));
                    let velocity = axis * (0.52 + phase) + Vec3::Y * 0.45;
                    let gravity = Vec3::NEG_Y * 5.;
                    let size = 1. - ramp(t, 0.08, 0.42);
                    if size > 0. {
                        self.place(
                            world,
                            at + t * (velocity + gravity * t * 0.5),
                            velocity + gravity * t,
                            0.004 * size,
                            0.032 * size,
                            self.hot,
                        );
                    }
                    if n.is_multiple_of(4) {
                        let r = 0.045 * ramp(t, 0., 0.3) * heat;
                        self.place(world, at + Vec3::Y * t * 0.33, Vec3::Y, r, r, self.smoke);
                    }
                }
                Cause::Acid => {
                    let t = age - phase * 0.44;
                    if t <= 0. {
                        continue;
                    }
                    let wet = ramp(t, 0., 0.14) * (1. - ramp(hit.since_hit, 0.78, 1.65));
                    let cycle = (t * (1.3 + phase)).fract();
                    // A thin spreading film surrounds the pit until the last
                    // droplet dries. The etched centre fades more slowly.
                    let film = 0.031 * wet * (1. - ramp(hit.since_hit, 0.74, 1.28));
                    if film > 0. {
                        self.place(world, at, normal, film, film * 0.095, self.fizz);
                    }
                    let pit = 0.024 * wet;
                    self.place(world, at, normal, pit, pit * 0.19, self.pit);
                    // A luminous blister swells, bursts and leaves a dark pit.
                    let r = wet * (0.007 + 0.016 * cycle) * (1. - ramp(cycle, 0.73, 0.89));
                    if r > 0. {
                        self.place(
                            world,
                            at + normal * r * 0.56,
                            normal,
                            r,
                            r * 0.73,
                            self.fizz,
                        );
                    }
                    if n.is_multiple_of(3) {
                        let drop = wet * (1. - cycle);
                        self.place(
                            world,
                            at - Vec3::Y * (0.13 * cycle * cycle),
                            Vec3::Y,
                            0.007 * drop,
                            0.018 * drop,
                            self.fizz,
                        );
                    } else if n % 3 == 1 {
                        let r = wet * 0.021 * (1. - cycle);
                        self.place(
                            world,
                            at + Vec3::Y * cycle * 0.12,
                            Vec3::Y,
                            r,
                            r * 1.4,
                            self.vapour,
                        );
                    }
                }
            }
        }
    }
}
