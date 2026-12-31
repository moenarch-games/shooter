//! What is shot, dropped, thrown and stood on, as it is drawn: rockets, packs of ammunition, the
//! grapple's rope and jaws, the swung blade, the module pads and the machines of the control point.
//! The models are the game's own (`kits/ordnance.md`), all on one painted material; what shines on
//! them is one more, coloured per copy, and the soft light round them is made here.

mod soft;

use crate::gfx::{AlphaMode, Instance, InstanceId, MaterialId, MeshId, StandardMaterial, World};
use crate::scene::{METRES_PER_UNIT, metres, module_tint, zone_tint};
use render_engine::glam::{Mat3, Mat4, Quat, Vec3};
use shooter_sim::ammo::Rounds;
use shooter_sim::control::Holder;
use shooter_sim::pickups::{ModulePad, PAD_RESPAWN_TICKS};
use shooter_sim::robot::Ammo;
use shooter_sim::wire::PickupState;
use shooter_sim::{Arena, ControlPoint, Weapon};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

const SCENE: &[u8] = include_bytes!("../../../assets/kits/ordnance/ordnance.glb");
const SURFACE: [&[u8]; 3] = [
    include_bytes!("../../../assets/kits/ordnance/color.ktx2"),
    include_bytes!("../../../assets/kits/ordnance/normal.ktx2"),
    include_bytes!("../../../assets/kits/ordnance/orm.ktx2"),
];

/// How high over a pad's floor what lies on it stands (metres): the deck of its machine.
pub(crate) const DECK: f32 = 0.055;
/// How far a module hangs over its pad (metres).
const MODULE_HEIGHT: f32 = 0.6;
/// The lamps round a pad that count its wait.
const PAD_LAMPS: u8 = 12;
/// The kerbs and posts of a control point's ring.
const ZONE_SEGMENTS: u8 = 12;
const ZONE_POSTS: u8 = 6;
/// How high the sign over a control point is (metres).
const SIGN_SIZE: f32 = 2.4;
/// The zone's radius the ring is modelled for (metres).
const ZONE_RADIUS: f32 = 5.0;

/// A rocket as it flies: where it is and which way (metres; no way yet: only its flame shows).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flying {
    pub at: Vec3,
    pub forward: Option<Vec3>,
    /// Seconds since its launch.
    pub age: f32,
}

/// A grapple's rope this frame (metres).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rope {
    pub from: Vec3,
    /// Where the magnet's face is, and the way it points.
    pub to: Vec3,
    pub toward: Vec3,
    /// How much longer than the straight way it is, as a share of that.
    pub slack: f32,
    /// How far its jaws have closed: 0 in flight, 1 on what they hold.
    pub bite: f32,
}

/// A blade in the middle of its swing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swing {
    pub hilt: Vec3,
    pub forward: Vec3,
    pub length: f32,
    /// How far through the swing it is, 0 to 1.
    pub progress: f32,
}

/// Copies reused from frame to frame. A copy that stays as it was costs nothing.
#[derive(Default)]
struct Pool {
    placed: Vec<(InstanceId, Instance, Vec3, bool)>,
    used: usize,
}

impl Pool {
    fn put(
        &mut self,
        world: &mut World,
        (mesh, material): (MeshId, MaterialId),
        at: Mat4,
        tint: Vec3,
    ) {
        let instance = Instance {
            mesh,
            material,
            world_from_local: at,
            skin: None,
        };
        if let Some((id, was, dyed, shown)) = self.placed.get_mut(self.used) {
            let same = *shown
                && *dyed == tint
                && was.mesh == mesh
                && was.material == material
                && was.world_from_local == at;
            if !same {
                world.set_instance_visible(*id, instance, true, tint);
                (*was, *dyed, *shown) = (instance, tint, true);
            }
        } else {
            let id = world.add_instance(instance);
            world.set_instance_visible(id, instance, true, tint);
            self.placed.push((id, instance, tint, true));
        }
        self.used += 1;
    }

    /// Takes away what this frame did not ask for.
    fn finish(&mut self, world: &mut World) {
        for (id, instance, tint, shown) in &mut self.placed[self.used..] {
            if *shown {
                world.set_instance_visible(*id, *instance, false, *tint);
                *shown = false;
            }
        }
        self.used = 0;
    }
}

/// The models and lights in the GPU's world, and the copies of them that stand in it.
pub(crate) struct Ordnance {
    meshes: HashMap<String, MeshId>,
    paint: MaterialId,
    /// Lit as it is, whatever the sun does: a copy's tint is its colour.
    light: MaterialId,
    /// The same, seen through: each vertex says how much.
    haze: MaterialId,
    soft: soft::Shapes,
    clock: f32,
    rockets: Pool,
    packs: Pool,
    ropes: Pool,
    blades: Pool,
    pads: Pool,
    zone: Pool,
    /// The longest wait seen at each pad: what its lamps count down from.
    waits: Vec<u32>,
}

/// The colour a kind of ammunition shines in: its weapon's, apart enough to tell across a hall.
const fn ammo_tint(kind: Ammo) -> Vec3 {
    match kind {
        Ammo::Shells => Vec3::new(1.0, 0.16, 0.07),
        Ammo::Rockets => Vec3::new(1.0, 0.45, 0.04),
        Ammo::Bullets => Vec3::new(0.95, 0.82, 0.28),
    }
}

const fn pack(kind: Ammo) -> &'static str {
    match kind {
        Ammo::Shells => "shells",
        Ammo::Rockets => "rockets",
        Ammo::Bullets => "bullets",
    }
}

/// A turn that takes +Z along `forward` and keeps +Y as high as it can be.
fn along(forward: Vec3) -> Quat {
    let forward = forward.normalize_or(Vec3::Z);
    let side = Vec3::Y.cross(forward);
    let side = side.try_normalize().unwrap_or(Vec3::X);
    Quat::from_mat3(&Mat3::from_cols(side, forward.cross(side), forward))
}

/// A number from 0 to 1 that belongs to a place and stays with it.
fn grain(at: Vec3) -> f32 {
    ((at.x * 12.989 + at.z * 78.233 + at.y * 37.719).sin() * 43_758.547).rem_euclid(1.0)
}

impl Ordnance {
    pub fn new(world: &mut World) -> Self {
        let [color, normal, orm] = [0, 1, 2].map(|index| {
            let tile = crate::robots::kit::decode_texture(SURFACE[index], index == 0, 0)
                .expect("baked ordnance texture");
            world.add_texture(&tile)
        });
        let paint = world.add_material(&StandardMaterial {
            base_color_texture: Some(color),
            normal_map_texture: Some(normal),
            metallic_roughness_texture: Some(orm),
            metallic: 1.0,
            perceptual_roughness: 1.0,
            ..StandardMaterial::default()
        });
        let lit = StandardMaterial {
            unlit: true,
            ..StandardMaterial::color(Vec3::ONE)
        };
        let light = world.add_material(&lit);
        let haze = world.add_material(&StandardMaterial {
            alpha_mode: AlphaMode::Blend,
            ..lit
        });
        let file = gltf::Gltf::from_slice(SCENE).expect("embedded ordnance");
        let meshes = file
            .meshes()
            .map(|mesh| {
                let name = mesh.name().expect("a named piece").to_owned();
                let primitive = mesh.primitives().next().expect("a piece's surface");
                let data = crate::robots::kit::static_mesh(&primitive, Mat4::IDENTITY, |_| {
                    file.blob.as_deref()
                })
                .expect("a piece's vertices");
                // Lamps, and what lies flat on the floor, have no shadow to throw.
                let flat = name.ends_with(".glow") || name == "point-segment" || name == "cable";
                let id = if flat {
                    world.add_shadowless_mesh(&data)
                } else {
                    world.add_mesh(&data)
                };
                (name, id)
            })
            .collect();
        Self {
            meshes,
            paint,
            light,
            haze,
            soft: soft::Shapes::new(world),
            clock: 0.0,
            rockets: Pool::default(),
            packs: Pool::default(),
            ropes: Pool::default(),
            blades: Pool::default(),
            pads: Pool::default(),
            zone: Pool::default(),
            waits: Vec::new(),
        }
    }

    pub fn tick(&mut self, seconds: f32) {
        self.clock += seconds;
    }

    fn body(&self, name: &str) -> (MeshId, MaterialId) {
        (self.meshes[name], self.paint)
    }

    fn glow(&self, name: &str) -> (MeshId, MaterialId) {
        (self.meshes[&format!("{name}.glow")], self.light)
    }

    /// Between 0 and 1, `rate` times a second.
    fn pulse(&self, rate: f32) -> f32 {
        0.5 - 0.5 * (self.clock * rate * TAU).cos()
    }

    pub fn rockets(&mut self, world: &mut World, rockets: &[Flying]) {
        let hot = Vec3::new(5.0, 2.4, 0.8);
        for rocket in rockets {
            let Some(forward) = rocket.forward else {
                continue;
            };
            let roll = Quat::from_rotation_z(rocket.age * 7.0);
            let at = Mat4::from_rotation_translation(along(forward) * roll, rocket.at);
            let (body, glow) = (self.body("rocket"), self.glow("rocket"));
            self.rockets.put(world, body, at, Vec3::ONE);
            self.rockets.put(world, glow, at, hot);
            // The flame licks: longer and thinner, shorter and wider, never the same twice.
            let lick = 0.5 + 0.5 * (rocket.age * 91.0).sin() * (rocket.age * 37.0).cos();
            let grown = (rocket.age * 12.0).min(1.0);
            let size = Vec3::new(1.12 - 0.24 * lick, 1.12 - 0.24 * lick, 0.75 + 0.55 * lick);
            let tail = at * Mat4::from_translation(Vec3::NEG_Z * 0.262);
            let flame = tail * Mat4::from_scale(size * grown.max(0.05));
            self.rockets
                .put(world, (self.soft.flame, self.haze), flame, Vec3::ONE);
        }
        self.rockets.finish(world);
    }

    /// The packs lying about: where each heap lies (metres) and the rounds in it, a pack a kind.
    pub fn packs(&mut self, world: &mut World, heaps: &[(Vec3, Rounds)]) {
        for &(at, rounds) in heaps {
            let kinds = Ammo::ALL.into_iter().filter(|k| rounds[k.index()] > 0);
            let count = kinds.clone().count();
            let turn = grain(at) * TAU;
            for (index, kind) in kinds.enumerate() {
                #[allow(clippy::cast_precision_loss)]
                let angle = turn + TAU * index as f32 / count as f32;
                let out = if count > 1 { 0.29 } else { 0.0 };
                let spot = at + Quat::from_rotation_y(angle) * Vec3::X * out;
                let yaw = Quat::from_rotation_y(angle + 0.9 + 0.4 * grain(spot));
                let stands = Mat4::from_rotation_translation(yaw, spot);
                let tint = ammo_tint(kind);
                let (body, glow) = (self.body(pack(kind)), self.glow(pack(kind)));
                self.packs.put(world, body, stands, Vec3::ONE);
                let breath = 1.4 + 0.5 * self.pulse(0.8);
                self.packs.put(world, glow, stands, tint * breath);
                let beacon = (self.soft.beacon, self.haze);
                self.packs
                    .put(world, beacon, Mat4::from_translation(spot), tint * 1.3);
            }
        }
        self.packs.finish(world);
    }

    pub fn ropes(&mut self, world: &mut World, ropes: &[Rope]) {
        let tint = crate::effects::tint(Weapon::Grapple);
        for rope in ropes {
            let axis = rope.toward.normalize_or(Vec3::Z);
            let end = rope.to - axis * 0.11;
            let span = rope.from.distance(end);
            // It hangs through: a rope a little longer than its span sags by much more than that.
            let sag = span * (0.375 * (rope.slack + 0.0006)).sqrt();
            let whip = span * 0.05 * (1.0 - rope.bite);
            let side = axis.cross(Vec3::Y).normalize_or(Vec3::X);
            let place = |t: f32| {
                let wave = (t * 3.0 * PI - self.clock * 30.0).sin() * (t * PI).sin();
                rope.from.lerp(end, t) - Vec3::Y * (4.0 * sag * t * (1.0 - t)) + side * whip * wave
            };
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let pieces = (span / 0.9).ceil().clamp(3.0, 22.0) as u16;
            let (body, glow) = (self.body("cable"), self.glow("cable"));
            for piece in 0..pieces {
                let [a, b] =
                    [piece, piece + 1].map(|step| place(f32::from(step) / f32::from(pieces)));
                let run = b - a;
                let at = Mat4::from_scale_rotation_translation(
                    Vec3::new(1.0, 1.0, run.length().max(0.001)),
                    along(run),
                    a,
                );
                self.ropes.put(world, body, at, Vec3::ONE);
                self.ropes.put(world, glow, at, tint * 1.6);
            }
            // Three jaws round the magnet: spread while it flies, dug in where it holds.
            // They hinge on the rim of its housing, and reach a little past its face.
            let head = Mat4::from_rotation_translation(along(axis), rope.to - axis * 0.1);
            let open = 0.9 * (1.0 - rope.bite);
            let (body, glow) = (self.body("claw"), self.glow("claw"));
            for jaw in 0..3_u8 {
                let round = Quat::from_rotation_z(f32::from(jaw) * TAU / 3.0);
                let at = head
                    * Mat4::from_quat(round)
                    * Mat4::from_translation(Vec3::Y * 0.072)
                    * Mat4::from_rotation_x(-open)
                    * Mat4::from_scale(Vec3::splat(0.64));
                self.ropes.put(world, body, at, Vec3::ONE);
                let lamp = tint * (0.4 + 1.8 * rope.bite);
                self.ropes.put(world, glow, at, lamp);
            }
        }
        self.ropes.finish(world);
    }

    pub fn swings(&mut self, world: &mut World, swings: &[Swing]) {
        let tint = crate::effects::tint(Weapon::EnergyBlade);
        for swing in swings {
            let plane = plane(swing.forward);
            let angle = swing_angle(swing.progress);
            let at = Mat4::from_translation(swing.hilt)
                * Mat4::from_quat(plane * Quat::from_rotation_y(angle));
            // The edge leads: the blade's +X is its lit side, and it goes toward +X.
            let blade = at
                * Mat4::from_rotation_x(soft::DIP)
                * Mat4::from_scale(Vec3::new(1.15, 1.15, swing.length));
            let (body, glow) = (self.body("blade"), self.glow("blade"));
            self.blades.put(world, body, blade, Vec3::ONE);
            self.blades
                .put(world, glow, blade, tint * 4.5 + Vec3::splat(1.2));
            let swept = SWING_ARC + angle;
            if let Some(trail) = self.soft.trail(swept) {
                let at = at * Mat4::from_scale(Vec3::splat(swing.length));
                self.blades.put(
                    world,
                    (trail, self.haze),
                    at,
                    tint * 3.0 + Vec3::splat(0.35),
                );
            }
        }
        self.blades.finish(world);
    }

    /// The pads as the map has them, everything on them ready: before a match says more.
    pub fn lay(&mut self, world: &mut World, arena: &Arena) {
        self.waits.clear();
        let pads: Vec<_> = arena.module_pads.iter().map(|pad| (pad, 0)).collect();
        self.pads(world, &pads);
    }

    /// The pads as the match has them: lit and beaming while something lies there, else one lamp
    /// after another until it is back.
    pub fn refresh(&mut self, world: &mut World, arena: &Arena, states: &[PickupState]) {
        let pads: Vec<_> = arena
            .module_pads
            .iter()
            .filter_map(|pad| {
                let state = states.iter().find(|state| state.center == pad.center)?;
                Some((pad, state.ready_in))
            })
            .collect();
        self.pads(world, &pads);
    }

    fn pads(&mut self, world: &mut World, pads: &[(&ModulePad, u32)]) {
        self.waits.resize(pads.len(), 0);
        for (index, &(pad, ready_in)) in pads.iter().enumerate() {
            let wait = &mut self.waits[index];
            *wait = if ready_in == 0 {
                0
            } else {
                (*wait).max(ready_in)
            };
            // Joined in the middle of a wait: it is at least this long.
            let whole = (*wait).max(PAD_RESPAWN_TICKS / 2);
            #[allow(clippy::cast_precision_loss)]
            let through = 1.0 - ready_in as f32 / whole as f32;
            let ready = ready_in == 0;
            let tint = module_tint(pad.module());
            let at = Mat4::from_translation(metres(pad.center));
            let (body, glow) = (self.body("pad"), self.glow("pad"));
            self.pads.put(world, body, at, Vec3::ONE);
            // The last three seconds it flashes.
            let level = if ready {
                1.5
            } else if ready_in < 180 {
                0.12 + 1.2 * self.pulse(3.0).round()
            } else {
                0.12
            };
            self.pads.put(world, glow, at, tint * level);
            let lamp = self.glow("pad-tick");
            for k in 0..PAD_LAMPS {
                let lit = f32::from(k) + 0.5 < through * f32::from(PAD_LAMPS);
                let turn = -(f32::from(k) + 0.5) * TAU / f32::from(PAD_LAMPS);
                let level = if ready {
                    1.1
                } else if lit {
                    0.7
                } else {
                    0.03
                };
                self.pads
                    .put(world, lamp, at * Mat4::from_rotation_y(turn), tint * level);
            }
            if ready {
                let column = (self.soft.column, self.haze);
                self.pads.put(world, column, at, tint * 1.5);
            }
        }
        self.pads.finish(world);
    }

    /// How a module hangs over its pad: turning, and rising and falling a little.
    pub fn hanging(&self, pad: Vec3) -> Mat4 {
        let phase = grain(pad) * TAU;
        let height = MODULE_HEIGHT + 0.04 * (self.clock * 1.9 + phase).sin();
        Mat4::from_rotation_translation(
            Quat::from_rotation_y(self.clock * 0.9 + phase),
            pad + Vec3::Y * height,
        )
    }

    /// The control point's ring, its posts and the sign over it (`sign_height` metres up) in the
    /// colours of who has it, seen from `eye`; nothing without a control point.
    pub fn zone(
        &mut self,
        world: &mut World,
        control: Option<&ControlPoint>,
        sign_height: f32,
        eye: Vec3,
    ) {
        if let Some(control) = control {
            let tint = zone_tint(control.holder);
            let contested = control.holder == Holder::Contested;
            let empty = control.holder == Holder::Empty;
            let beat = if contested { self.pulse(2.2) } else { 1.0 };
            let level = if empty { 0.55 } else { 0.8 + 0.9 * beat };
            let middle = metres(control.zone.base);
            #[allow(clippy::cast_precision_loss)]
            let grown = control.zone.radius as f32 * METRES_PER_UNIT / ZONE_RADIUS;
            // While it is fought over, every other kerb and post shows the other side's colour.
            let shared = |index: u8| {
                if contested {
                    zone_tint(Holder::Team(index % 2)) * (0.5 + 1.2 * beat)
                } else {
                    tint * level
                }
            };
            let (kerb, channel) = (self.body("point-segment"), self.glow("point-segment"));
            for index in 0..ZONE_SEGMENTS {
                let turn = Quat::from_rotation_y(f32::from(index) * TAU / f32::from(ZONE_SEGMENTS));
                let size = Vec3::new(grown, 1.0, grown);
                let at = Mat4::from_scale_rotation_translation(size, turn, middle);
                self.zone.put(world, kerb, at, Vec3::ONE);
                self.zone.put(world, channel, at, shared(index));
            }
            let (post, lens) = (self.body("point-post"), self.glow("point-post"));
            for index in 0..ZONE_POSTS {
                // In the gaps of the ring, looking in.
                let turn = (f32::from(index) + 0.25) * TAU / f32::from(ZONE_POSTS);
                let turn = Quat::from_rotation_y(turn);
                let at = middle + turn * Vec3::NEG_Z * (ZONE_RADIUS * grown);
                let at = Mat4::from_rotation_translation(turn, at);
                self.zone.put(world, post, at, Vec3::ONE);
                self.zone.put(world, lens, at, shared(index));
            }
            let size = Vec3::new(ZONE_RADIUS * grown, 1.0, ZONE_RADIUS * grown);
            let at = Mat4::from_scale_rotation_translation(size, Quat::IDENTITY, middle);
            let curtain = (self.soft.curtain, self.haze);
            self.zone.put(world, curtain, at, tint * level);
            let sign = match control.holder {
                Holder::Empty => "sign-free",
                Holder::Team(0) => "sign-blue",
                Holder::Team(_) => "sign-red",
                Holder::Contested => "sign-contested",
            };
            let sign = self.glow(sign);
            // It turns to whoever looks.
            let over = middle + Vec3::Y * sign_height;
            let toward = (eye - over) * Vec3::new(1.0, 0.0, 1.0);
            let at =
                Mat4::from_scale_rotation_translation(Vec3::splat(SIGN_SIZE), along(toward), over);
            self.zone.put(world, sign, at, tint * (level + 0.4));
        }
        self.zone.finish(world);
    }
}

/// How high over the floor (metres) the sign of a control point hangs in `arena`: over the high
/// ground, or under a hall's roof.
pub(crate) fn sign_height(arena: &Arena, roofed: bool) -> f32 {
    if !roofed {
        return 7.6;
    }
    let over = arena.pieces.iter().filter(|piece| {
        let (center, half) = (piece.center(), piece.half());
        center.x.abs() <= half.x && center.z.abs() <= half.z && center.y - half.y > 300
    });
    let lowest = over.map(|piece| metres(piece.center()).y - metres(piece.half()).y);
    lowest.fold(7.6, f32::min) - 1.2
}

/// A swing sweeps from this far right of the view to as far left (radians).
const SWING_ARC: f32 = 1.3;

/// Where in its sweep a blade is, `progress` (0 to 1) through its swing: positive on the left.
fn swing_angle(progress: f32) -> f32 {
    let t = progress.clamp(0.0, 1.0);
    -SWING_ARC * (1.0 - 2.0 * t * t * (3.0 - 2.0 * t))
}

/// The turn from a frame with +Z ahead and +X to the left into the view along `forward`.
fn plane(forward: Vec3) -> Quat {
    let (forward, right, up) = crate::camera::basis(forward);
    Quat::from_mat3(&Mat3::from_cols(-right, up, forward))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> World {
        World::engine(render_engine::world::World::mirrored())
    }

    #[test]
    fn a_swing_crosses_the_view_from_right_to_left() {
        let ahead = Vec3::NEG_Z;
        let (_, right, up) = crate::camera::basis(ahead);
        let tip = |progress| plane(ahead) * Quat::from_rotation_y(swing_angle(progress)) * Vec3::Z;
        assert!(tip(0.0).dot(right) > 0.9);
        assert!(tip(0.5).dot(ahead) > 0.999);
        assert!(tip(1.0).dot(right) < -0.9);
        // The lit edge, the blade's +X, goes first.
        let edge = plane(ahead) * Vec3::X;
        assert!(edge.dot(right) < -0.99 && edge.dot(up).abs() < 0.01);
    }

    #[test]
    fn what_is_gone_is_taken_out_and_what_stands_still_is_not_sent_again() {
        let mut world = world();
        let mut ordnance = Ordnance::new(&mut world);
        let heap = [(Vec3::X, [4, 1, 0])];
        ordnance.packs(&mut world, &heap);
        world.world.mirror_changes(&[]);
        assert_eq!(
            ordnance.packs.placed.len(),
            6,
            "two packs, lit, each in its light"
        );
        ordnance.packs(&mut world, &heap);
        assert_eq!(world.world.mirror_changes(&[]).commands, "[]");
        ordnance.packs(&mut world, &[]);
        assert!(ordnance.packs.placed.iter().all(|p| !world.is_drawn(p.0)));
    }

    #[test]
    fn a_pad_counts_its_wait_and_beams_when_it_is_ready() {
        let mut world = world();
        let mut ordnance = Ordnance::new(&mut world);
        let mut arena = Arena::greybox();
        arena.module_pads.truncate(1);
        let state = |ready_in| PickupState {
            center: arena.module_pads[0].center,
            item: arena.module_pads[0].items[0].item,
            ready_in,
        };
        let lit = |ordnance: &Ordnance| {
            let lamp = ordnance.meshes["pad-tick.glow"];
            let on = |p: &&(InstanceId, Instance, Vec3, bool)| {
                p.3 && p.1.mesh == lamp && p.2.max_element() > 0.3
            };
            ordnance.pads.placed.iter().filter(on).count()
        };
        let beams = |ordnance: &Ordnance| {
            let column = ordnance.soft.column;
            (ordnance.pads.placed.iter()).any(|p| p.3 && p.1.mesh == column)
        };
        ordnance.refresh(&mut world, &arena, &[state(1_800)]);
        assert_eq!((lit(&ordnance), beams(&ordnance)), (0, false));
        ordnance.refresh(&mut world, &arena, &[state(900)]);
        assert_eq!((lit(&ordnance), beams(&ordnance)), (6, false));
        ordnance.refresh(&mut world, &arena, &[state(0)]);
        assert_eq!((lit(&ordnance), beams(&ordnance)), (12, true));
    }

    #[test]
    fn a_control_point_shows_its_holder_and_goes_with_its_match() {
        let mut world = world();
        let mut ordnance = Ordnance::new(&mut world);
        let mut point = ControlPoint::new(shooter_sim::control::zone_of(None));
        let shown = |ordnance: &Ordnance, piece: &str| {
            let mesh = ordnance.meshes[piece];
            let tints = ordnance.zone.placed.iter();
            tints
                .filter(|p| p.3 && p.1.mesh == mesh)
                .map(|p| p.2)
                .collect::<Vec<_>>()
        };
        for (holder, sign) in [
            (Holder::Empty, "sign-free.glow"),
            (Holder::Team(0), "sign-blue.glow"),
            (Holder::Team(1), "sign-red.glow"),
            (Holder::Contested, "sign-contested.glow"),
        ] {
            point.holder = holder;
            ordnance.zone(&mut world, Some(&point), 7.6, Vec3::Z * 20.0);
            assert_eq!(shown(&ordnance, sign).len(), 1, "{holder:?}");
            let kerbs = shown(&ordnance, "point-segment.glow");
            assert_eq!(kerbs.len(), usize::from(ZONE_SEGMENTS));
            // Both sides' colours while they fight over it, else one.
            let same = kerbs.iter().all(|tint| *tint == kerbs[0]);
            assert_eq!(same, holder != Holder::Contested);
        }
        ordnance.zone(&mut world, None, 7.6, Vec3::ZERO);
        assert!(ordnance.zone.placed.iter().all(|p| !world.is_drawn(p.0)));
        // Under a roof the sign hangs lower.
        let roofed = sign_height(shooter_sim::MapId::Helix.arena_template(), true);
        assert!((2.5..7.6).contains(&roofed), "{roofed}");
    }

    #[test]
    fn every_piece_is_there_and_fits_its_place() {
        let file = gltf::Gltf::from_slice(SCENE).unwrap();
        let mut found = HashMap::new();
        for mesh in file.meshes() {
            let primitive = mesh.primitives().next().unwrap();
            let data = crate::robots::kit::static_mesh(&primitive, Mat4::IDENTITY, |_| {
                file.blob.as_deref()
            })
            .unwrap();
            let name = mesh.name().unwrap().to_owned();
            if !name.ends_with(".glow") {
                assert_eq!(data.tangents.len(), data.positions.len(), "{name}");
            }
            let low = data.positions.iter().copied().fold(Vec3::MAX, Vec3::min);
            let high = data.positions.iter().copied().fold(Vec3::MIN, Vec3::max);
            found.insert(name, (low, high));
        }
        // A rocket points along +Z; a pack stands on the floor; a pad is low enough to walk over
        // within its reach.
        let (low, high) = found["rocket"];
        assert!(
            high.z > 0.25 && low.z < -0.2 && high.x < 0.2,
            "{low} {high}"
        );
        for kind in Ammo::ALL {
            let (low, high) = found[pack(kind)];
            assert!(low.y.abs() < 0.01 && high.y < 0.4, "{low} {high}");
        }
        assert!(found["pad-tick.glow"].1.y < DECK);
        let (low, high) = found["point-segment"];
        assert!(high.y < 0.08 && low.y.abs() < 0.001);
        assert!(
            (high.z - ZONE_RADIUS).abs() < 0.3,
            "the kerb lies ahead: {high}"
        );
        for sign in ["free", "blue", "red", "contested"] {
            assert!(found.contains_key(&format!("sign-{sign}.glow")));
        }
    }
}
