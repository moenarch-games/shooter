//! Presentation-only breakup of the existing rigid pieces and skinned links.
//! A common clock drives the impact flash, sparks and separation of the metal.
use super::{draw::HIDDEN, pose::ramp};
use crate::gfx::{Instance, InstanceId, MaterialId, MeshId, StandardMaterial, World};
use render_engine::{
    glam::{Mat4, Quat, Vec3},
    mesh::{MeshData, Shape},
};

pub(super) const LIFE: f32 = 0.82;
const SPARKS: u16 = 22;

pub(super) fn direction(seed: u16) -> Vec3 {
    let n = f32::from(seed);
    let (x, z) = (n * 2.399_963).sin_cos();
    Vec3::new(x, 0.27 + 0.94 * (n * 1.72).cos(), z).normalize()
}

/// A rigid link tumbles about the receiver. Its original shape and material
/// are preserved through the impulse, then the small fragments burn out.
pub(super) fn scatter(index: usize, age: f32) -> Mat4 {
    let seed = u16::try_from(index % 97).unwrap_or_default();
    let axis = direction(seed);
    let speed = 0.55 + 0.085 * f32::from(seed % 7);
    let pivot = Vec3::Y * 0.15;
    let offset = axis * speed * age + Vec3::Y * (0.39 * age - 1.7 * age * age);
    Mat4::from_scale_rotation_translation(
        Vec3::splat(1. - 0.999 * ramp(age, 0.41, LIFE)),
        Quat::from_axis_angle(direction(seed + 9), age * (4. + f32::from(seed % 6))),
        pivot + offset,
    ) * Mat4::from_translation(-pivot)
}

/// One shared pool, reused across slots and the Armory. No allocations for
/// weapons that are simply sitting on a mount.
pub(super) struct Flashes {
    mesh: MeshId,
    pub(super) hot: MaterialId,
    pub(super) ember: MaterialId,
    pub(super) smoke: MaterialId,
    laser: MaterialId,
    rail: MaterialId,
    acid: MaterialId,
    pub(super) pit: MaterialId,
    pub(super) fizz: MaterialId,
    pub(super) vapour: MaterialId,
    ids: Vec<InstanceId>,
    used: usize,
}

impl Flashes {
    pub fn new(world: &mut World) -> Self {
        let light = |color| StandardMaterial {
            emissive: color,
            ..Default::default()
        };
        Self {
            mesh: world.add_mesh(&MeshData::shape(Shape::Sphere {
                radius: 1.,
                sectors: 8,
                stacks: 5,
            })),
            hot: world.add_material(&light(Vec3::new(105_000., 55_000., 16_000.))),
            smoke: world.add_material(&StandardMaterial {
                base_color: render_engine::glam::Vec4::new(0.32, 0.36, 0.4, 0.24),
                alpha_mode: crate::gfx::AlphaMode::Blend,
                ..Default::default()
            }),
            ember: world.add_material(&light(Vec3::new(44_000., 6_000., 300.))),
            laser: world.add_material(&light(
                crate::effects::tint(shooter_sim::Weapon::Laser) * 70_000.,
            )),
            rail: world.add_material(&light(
                crate::effects::tint(shooter_sim::Weapon::RailGun) * 65_000.,
            )),
            acid: world.add_material(&light(
                crate::effects::tint(shooter_sim::Weapon::AcidSprayer) * 26_000.,
            )),
            pit: world.add_material(&StandardMaterial {
                base_color: Vec3::new(0.022, 0.037, 0.008).extend(1.),
                ..Default::default()
            }),
            fizz: world.add_material(&StandardMaterial {
                base_color: Vec3::new(0.06, 0.26, 0.005).extend(1.),
                emissive: Vec3::new(740., 6500., 24.),
                ..Default::default()
            }),
            vapour: world.add_material(&StandardMaterial {
                base_color: Vec3::new(0.53, 0.93, 0.17).extend(0.26),
                alpha_mode: crate::gfx::AlphaMode::Blend,
                ..Default::default()
            }),
            ids: Vec::new(),
            used: 0,
        }
    }

    pub(super) fn place(
        &mut self,
        world: &mut World,
        at: Vec3,
        axis: Vec3,
        radius: f32,
        length: f32,
        material: MaterialId,
    ) {
        let instance = Instance {
            mesh: self.mesh,
            material,
            skin: None,
            world_from_local: Mat4::from_scale_rotation_translation(
                Vec3::new(radius, radius, length),
                Quat::from_rotation_arc(Vec3::Z, axis.normalize_or(Vec3::Z)),
                at,
            ),
        };
        if let Some(&id) = self.ids.get(self.used) {
            world.set_instance(id, instance);
        } else {
            self.ids.push(world.add_instance(instance));
        }
        self.used += 1;
    }

    pub fn impact(&mut self, world: &mut World, at: Vec3, age: f32) {
        if age < 0.13 {
            let r = 0.115 * (1. - ramp(age, 0.015, 0.13));
            self.place(world, at, Vec3::Z, r, r, self.hot);
        }
        for i in 0..SPARKS {
            let life = 0.24 + 0.047 * f32::from(i % 8);
            if age >= life {
                continue;
            }
            let velocity = direction(i) * (0.8 + 0.22 * f32::from(i % 7));
            let gravity = Vec3::NEG_Y * 4.9;
            let position = at + age * (velocity + 0.5 * age * gravity);
            let size = 1. - age / life;
            self.place(
                world,
                position,
                velocity + age * gravity,
                0.004 * size,
                0.032 * size,
                if age < life * 0.45 {
                    self.hot
                } else {
                    self.ember
                },
            );
        }
    }

    /// A short sample of the outgoing shot for the isolated mount. The
    /// match draws its own full trajectories from the simulation's events.
    pub fn discharge(
        &mut self,
        world: &mut World,
        muzzle: &super::pose::Muzzle,
        age: f32,
        clock: f32,
        ignited: bool,
    ) {
        use shooter_sim::Weapon;
        let at = muzzle.position;
        let axis = muzzle.direction.normalize_or(Vec3::Y);
        match muzzle.weapon {
            Weapon::Laser | Weapon::RailGun => {
                let rail = muzzle.weapon == Weapon::RailGun;
                let width = if rail { 0.012 } else { 0.005 };
                let power = 1. - ramp(age, 0., if rail { 0.13 } else { 0.04 });
                if power > 0. {
                    let light = if rail { self.rail } else { self.laser };
                    self.place(world, at + axis * 0.13, axis, width * power, 0.14, light);
                    self.place(world, at, axis, 2.8 * width * power, 0.022, light);
                }
            }
            Weapon::Flamethrower | Weapon::AcidSprayer if age < 0.16 => {
                let acid = muzzle.weapon == Weapon::AcidSprayer;
                if !acid && !ignited {
                    if age < 0.025 {
                        self.place(world, at, axis, 0.008, 0.018, self.hot);
                    }
                    return;
                }
                for i in 0..18 {
                    let t = (clock * 5. + f32::from(i) / 18.).fract();
                    if t < age * 5. {
                        continue;
                    }
                    let side = direction(i);
                    let normal = side - side.dot(axis) * axis;
                    let gravity = if acid { -0.035 } else { 0.024 };
                    let pos =
                        at + axis * (t * 0.21) + normal * (0.023 * t) + Vec3::Y * (gravity * t * t);
                    let (radius, length, light) = if acid {
                        (0.0045, 0.012, self.acid)
                    } else {
                        (
                            0.012 + 0.022 * t,
                            0.038,
                            if t < 0.38 { self.hot } else { self.ember },
                        )
                    };
                    let scale = 1. - ramp(t, 0.5, 1.);
                    self.place(
                        world,
                        pos,
                        axis + normal * 0.15,
                        radius * scale,
                        length * scale,
                        light,
                    );
                }
            }
            Weapon::Shotgun | Weapon::PumpGun | Weapon::EnergyRifle => {
                self.muzzle(world, at, axis, age)
            }
            _ => {}
        }
    }

    /// Exhaust follows the visible breech, which can move during recoil.
    pub fn launch(&mut self, world: &mut World, frame: Mat4, launch: super::cycle::Launch) {
        let age = launch.age;
        if age >= 0.2 {
            return;
        }
        let tube = launch.tube(frame);
        let rear = tube.transform_point3(Vec3::new(-0.1, -0.455, 0.));
        let axis = frame.y_axis.truncate().normalize_or(Vec3::Y);
        if launch.preview && age < 0.19 {
            let tail = launch.bore.transform_point3(launch.round());
            let axis = launch.bore.y_axis.truncate().normalize_or(axis);
            let burn = 1. - ramp(age, 0.1, 0.19);
            self.place(
                world,
                tail - axis * 0.105,
                axis,
                0.033 * burn,
                0.135 * burn,
                self.hot,
            );
            self.place(
                world,
                tail - axis * 0.19,
                axis,
                0.023 * burn,
                0.16 * burn,
                self.ember,
            );
        }
        let flash = 1. - ramp(age, 0.025, 0.115);
        if flash > 0. {
            self.place(
                world,
                rear - axis * 0.095,
                axis,
                0.063 * flash,
                0.16 * flash,
                self.hot,
            );
            for i in 0..9 {
                let ray = (-axis + direction(i) * 0.38).normalize();
                self.place(
                    world,
                    rear + ray * (0.14 + age),
                    ray,
                    0.028 * flash,
                    0.14 * flash,
                    self.ember,
                );
            }
        }
        for i in 0..12 {
            let t = age / (0.14 + f32::from(i % 5) * 0.015);
            if t >= 1. {
                continue;
            }
            let drift = direction(i);
            let at = rear - axis * (0.07 + t * 0.37)
                + drift * (0.04 + t * 0.12)
                + Vec3::Y * (0.09 * t * t);
            let radius = (0.027 + 0.075 * t) * (1. - ramp(t, 0.55, 1.));
            self.place(world, at, axis, radius, radius * 1.25, self.smoke);
        }
    }

    fn muzzle(&mut self, world: &mut World, at: Vec3, axis: Vec3, age: f32) {
        if age < 0.065 {
            let size = 1. - ramp(age, 0., 0.065);
            self.place(
                world,
                at + axis * (0.048 * size),
                axis,
                0.024 * size,
                0.075 * size,
                self.hot,
            );
            for i in 0..6 {
                let ray = (axis + direction(i) * 0.46).normalize();
                self.place(
                    world,
                    at + ray * (0.05 * size),
                    ray,
                    0.006 * size,
                    0.048 * size,
                    self.ember,
                );
            }
        }
    }

    pub fn finish(&mut self, world: &mut World) {
        for &id in &self.ids[self.used..] {
            let mut item = world.instance(id);
            if item.world_from_local != HIDDEN {
                item.world_from_local = HIDDEN;
                world.set_instance(id, item);
            }
        }
        self.used = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pieces_begin_together_then_separate_and_tumble() {
        for i in 0..12 {
            assert!(scatter(i, 0.).abs_diff_eq(Mat4::IDENTITY, 1e-6));
            let moving = scatter(i, 0.17);
            assert!((moving.determinant() - 1.).abs() < 1e-5);
            assert!(!moving.abs_diff_eq(scatter(i + 1, 0.17), 0.01));
            assert!(scatter(i, LIFE).is_finite());
        }
    }
}
