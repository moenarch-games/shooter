//! The liquids as the simulation has them ([`shooter_sim::liquids`]): every droplet in flight
//! drawn as a streak along this tick's stretch of its arc, so a gun's droplets join into one
//! stream, and every blob on the floor as a flat lens a little wider than the floor it wets,
//! where it lies (no grid), drawn out along its way while it runs and uneven at rest, so
//! neighbouring blobs run together into one irregular pool. Fuel is a dark, glossy, oily film;
//! acid glows green. Presentation only.

use crate::gfx::{AlphaMode, Instance, InstanceId, MaterialId, MeshId, StandardMaterial, World};
use crate::scene::METRES_PER_UNIT;
use render_engine::glam::{Mat4, Quat, Vec3, Vec4};
use render_engine::mesh::{MeshData, Shape};
use shooter_sim::SUBUNITS_PER_UNIT;
use shooter_sim::liquids::{BLOB_MAX, Blob, Droplet, FILM, Liquid, Pools};

/// How a liquid looks at a depth: a thin film, a puddle, a pool.
const DEPTHS: usize = 3;

pub(super) struct Fluid {
    blob: MeshId,
    pools: [[MaterialId; DEPTHS]; 2],
    drops: [MaterialId; 2],
    ids: Vec<InstanceId>,
    used: usize,
}

fn index(liquid: Liquid) -> usize {
    usize::from(liquid.tag())
}

impl Fluid {
    pub fn new(world: &mut World) -> Self {
        let acid = crate::effects::tint(shooter_sim::Weapon::AcidSprayer);
        let pool = |liquid: Liquid, depth: usize| {
            #[allow(clippy::cast_precision_loss)]
            let deep = depth as f32 / (DEPTHS - 1) as f32;
            match liquid {
                Liquid::Fuel => StandardMaterial {
                    // Dark amber, glossy and oily, a shade darker where it is deep: overlapping
                    // blobs read as one surface.
                    base_color: Vec4::new(0.13 - 0.02 * deep, 0.078 - 0.012 * deep, 0.024, 1.0),
                    perceptual_roughness: 0.04,
                    reflectance: 1.0,
                    metallic: 0.3,
                    ..StandardMaterial::default()
                },
                Liquid::Acid => StandardMaterial {
                    base_color: (acid * (0.52 + 0.04 * deep)).extend(1.0),
                    emissive: acid * (1_500.0 + 300.0 * deep),
                    perceptual_roughness: 0.1,
                    reflectance: 0.7,
                    ..StandardMaterial::default()
                },
            }
        };
        let pools = Liquid::ALL
            .map(|liquid| std::array::from_fn(|depth| world.add_material(&pool(liquid, depth))));
        Self {
            blob: world.add_mesh(&MeshData::shape(Shape::Sphere {
                radius: 1.0,
                sectors: 12,
                stacks: 6,
            })),
            pools,
            drops: [
                world.add_material(&StandardMaterial {
                    base_color: Vec4::new(0.62, 0.38, 0.08, 0.82),
                    perceptual_roughness: 0.05,
                    reflectance: 0.9,
                    alpha_mode: AlphaMode::Blend,
                    ..StandardMaterial::default()
                }),
                world.add_material(&StandardMaterial {
                    base_color: (acid * 0.7).extend(0.9),
                    emissive: acid * 9_000.0,
                    ..StandardMaterial::default()
                }),
            ],
            ids: Vec::new(),
            used: 0,
        }
    }

    fn place(&mut self, world: &mut World, frame: Mat4, material: MaterialId) {
        let instance = Instance {
            mesh: self.blob,
            material,
            skin: None,
            world_from_local: frame,
        };
        if let Some(&id) = self.ids.get(self.used) {
            world.set_instance(id, instance);
        } else {
            self.ids.push(world.add_instance(instance));
        }
        self.used += 1;
    }

    /// Draws `pools` (and nothing else: what is not in them is gone).
    pub fn draw(&mut self, world: &mut World, pools: &Pools) {
        self.used = 0;
        for blob in &pools.blobs {
            self.blob(world, blob);
        }
        for droplet in &pools.droplets {
            self.droplet(world, droplet);
        }
        for id in self.ids.drain(self.used..) {
            world.remove_instance(id);
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn blob(&mut self, world: &mut World, blob: &Blob) {
        let volume = blob.volume();
        if volume == 0 {
            return;
        }
        let liquid = if blob.acid > blob.fuel {
            Liquid::Acid
        } else {
            Liquid::Fuel
        };
        let depth = if volume < FILM {
            0
        } else if volume < FILM * 2 {
            1
        } else {
            2
        };
        // A little wider than it wets, so neighbours run together into one surface.
        let radius = blob.radius() as f32 * METRES_PER_UNIT * 1.35;
        let thick = 0.003 + 0.006 * volume as f32 / BLOB_MAX as f32;
        let center = Vec3::from(blob.position_units()) * METRES_PER_UNIT;
        // Running, it draws out along its way; lying still, it keeps an uneven shape of its
        // own, from where it came to rest.
        let velocity = Vec3::new(blob.velocity[0] as f32, 0.0, blob.velocity[1] as f32);
        let speed = velocity.length();
        let seed = (blob.position[0] ^ blob.position[2].rotate_left(11)).unsigned_abs();
        let (turn, along, across) = if speed > 1.0 {
            let stretch = 1.0 + (speed / 600.0).min(0.7);
            (velocity.x.atan2(velocity.z), stretch, 1.0 / stretch.sqrt())
        } else {
            let turn = (seed % 628) as f32 / 100.0;
            let squash = 0.78 + (seed / 628 % 22) as f32 / 100.0;
            (turn, 1.0 / squash.sqrt(), squash.sqrt())
        };
        let frame = Mat4::from_scale_rotation_translation(
            Vec3::new(radius * across, thick, radius * along),
            Quat::from_rotation_y(turn),
            center + Vec3::Y * 0.001,
        );
        self.place(world, frame, self.pools[index(liquid)][depth]);
    }

    #[allow(clippy::cast_precision_loss)]
    fn droplet(&mut self, world: &mut World, droplet: &Droplet) {
        let at = Vec3::from(droplet.position_units()) * METRES_PER_UNIT;
        let step = Vec3::from(droplet.velocity.map(|axis| axis as f32)) / SUBUNITS_PER_UNIT as f32
            * METRES_PER_UNIT;
        let size = (droplet.volume as f32 / shooter_sim::liquids::FUEL_PER_TICK as f32).sqrt();
        let radius = (0.022 * size).clamp(0.01, 0.06);
        // From where it was a tick ago to where it is: neighbours overlap into a stream.
        let length = (step.length() * 0.75).max(radius);
        let frame = Mat4::from_scale_rotation_translation(
            Vec3::new(radius, radius, length),
            Quat::from_rotation_arc(Vec3::Z, step.normalize_or(Vec3::NEG_Y)),
            at - step * 0.5,
        );
        self.place(world, frame, self.drops[index(droplet.liquid)]);
    }
}
