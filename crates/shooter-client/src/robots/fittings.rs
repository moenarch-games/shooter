//! Turned metal fittings in the kit's bind space. Profile dimensions are mm.
//! Each batch rides one existing joint, including the moving nozzle and guard.
use super::kit::{KitData, MODELS_WHITE};
use render_engine::{
    glam::{Vec3, Vec4},
    mesh::MeshData,
};
use std::collections::HashMap;

const CARBON: Vec3 = Vec3::new(0.026, 0.036, 0.051);
const TITANIUM: Vec3 = Vec3::new(0.28, 0.32, 0.36);
const BRASS: Vec3 = Vec3::new(0.73, 0.30, 0.055);
const VERMILION: Vec3 = Vec3::new(0.72, 0.068, 0.018);
const CERAMIC: Vec3 = Vec3::new(0.81, 0.76, 0.65);

struct Lathe<'a> {
    mesh: &'a mut MeshData,
    joint: Option<u16>,
    /// For a robot far away.
    far: bool,
}
impl Lathe<'_> {
    // Chamfer the outside and leave the bore open. A low side count gives a
    // keyed nut, a high count a machined sleeve. Flat normals retain the facets.
    fn sleeve(
        &mut self,
        origin: Vec3,
        length: f32,
        bore: f32,
        radius: f32,
        sides: u16,
        paint: Vec3,
    ) {
        // The thinnest rods are smaller than a pixel there.
        if self.far && radius < 7. {
            return;
        }
        let sides = if self.far { sides.min(6) } else { sides };
        let bevel = (length * 0.24).min((radius - bore) * 0.45).min(2.);
        let profile = [
            (0., bore),
            (0., radius - bevel),
            (bevel, radius),
            (length - bevel, radius),
            (length, radius - bevel),
            (length, bore),
            (0., bore),
        ];
        let plain = [(0., bore), (0., radius), (length, radius), (length, bore)];
        let profile = if self.far { &plain[..] } else { &profile[..] };
        let radial = |i| {
            let (s, c) = (std::f32::consts::TAU * f32::from(i) / f32::from(sides)).sin_cos();
            Vec3::new(c, 0., s)
        };
        for i in 0..sides {
            let a = radial(i);
            let b = radial((i + 1) % sides);
            for (j, pair) in profile.windows(2).enumerate() {
                let vertex = |(y, r), axis: Vec3| (origin + Vec3::Y * y + axis * r) * 0.001;
                let quad: [Vec3; 4] = [
                    vertex(pair[0], a),
                    vertex(pair[1], a),
                    vertex(pair[1], b),
                    vertex(pair[0], b),
                ];
                let normal = (quad[1] - quad[0]).cross(quad[3] - quad[0]).normalize();
                let color = match j {
                    _ if self.far => paint,
                    1 | 3 => paint.lerp(TITANIUM, 0.32),
                    5 => CARBON,
                    _ => paint,
                };
                let base = u32::try_from(self.mesh.positions.len()).expect("bounded fitting mesh");
                self.mesh.positions.extend(quad);
                self.mesh.normals.extend([normal; 4]);
                self.mesh.colors.extend([color.extend(1.); 4]);
                // Its colours are its own, not the models' atlas'.
                self.mesh.uvs_1.extend([MODELS_WHITE; 4]);
                self.mesh.tangents.extend([Vec4::X; 4]);
                if let Some(id) = self.joint {
                    self.mesh.joints.extend([[id, 0, 0, 0]; 4]);
                    self.mesh.weights.extend([Vec4::X; 4]);
                }
                self.mesh
                    .indices
                    .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
    }
}

fn torch_body(l: &mut Lathe) {
    let axis = |y| Vec3::new(-12., y, 0.);
    l.sleeve(axis(48.), 126., 35., 79., 8, CARBON);
    l.sleeve(axis(56.), 88., 72., 82., 8, VERMILION);
    for y in [51., 132., 161.] {
        l.sleeve(axis(y), 10., 73., 85., 8, TITANIUM);
    }
    for i in 0..5u16 {
        l.sleeve(
            axis(180. + f32::from(i) * 14.),
            9.,
            21.,
            46. - f32::from(i) * 2.,
            16,
            CARBON,
        );
    }
    for z in [-38., 38.] {
        let tube = |y| Vec3::new(-48., y, z);
        l.sleeve(tube(124.), 144., 2., 8., 12, BRASS);
        for y in [151., 177., 249.] {
            l.sleeve(tube(y), 14., 7., 13., 6, TITANIUM);
        }
    }
}

fn torch_nozzle(l: &mut Lathe) {
    let axis = |y| Vec3::new(-12., y, 0.);
    l.sleeve(axis(241.), 59., 18., 48., 12, CARBON);
    for y in [242., 262., 279.] {
        l.sleeve(axis(y), 8., 42., 53., 12, BRASS);
    }
    l.sleeve(axis(297.), 39., 26., 44., 16, TITANIUM);
    for i in 0..12u16 {
        let (s, c) = (f32::from(i) * std::f32::consts::TAU / 12.).sin_cos();
        l.sleeve(
            axis(286.) + Vec3::new(c, 0., s) * 46.,
            67.,
            1.,
            5.,
            8,
            CARBON,
        );
    }
    l.sleeve(axis(344.), 11., 38., 55., 16, VERMILION);
}

fn blade_grip(l: &mut Lathe) {
    let axis = |y| Vec3::Y * y;
    l.sleeve(axis(49.), 91., 14., 33., 12, CARBON);
    for i in 0..6u16 {
        l.sleeve(axis(55. + f32::from(i) * 13.), 7., 28., 37., 12, TITANIUM);
    }
    l.sleeve(axis(134.), 17., 18., 46., 8, BRASS);
    l.sleeve(axis(150.), 27., 17., 54., 8, CARBON);
    l.sleeve(axis(173.), 17., 17., 39., 12, CERAMIC);
    for z in [-46., 46.] {
        l.sleeve(Vec3::new(0., 148., z), 58., 3., 15., 6, TITANIUM);
        l.sleeve(Vec3::new(0., 177., z), 9., 12., 18., 6, BRASS);
    }
}

fn long_barrel(l: &mut Lathe) {
    l.sleeve(Vec3::ZERO, 24., 13., 32., 12, TITANIUM);
    l.sleeve(Vec3::Y * 17., 68., 14., 28., 16, CARBON);
    for y in [18., 31., 44., 57.] {
        l.sleeve(Vec3::Y * y, 6., 25., 32., 16, BRASS);
    }
    l.sleeve(Vec3::Y * 72., 19., 15., 31., 8, TITANIUM);
    l.sleeve(Vec3::Y * 87., 5., 13., 24., 16, CARBON);
}

fn side_bolts(l: &mut Lathe) {
    for x in [-25., 25.] {
        for z in [-44., 44.] {
            let at = Vec3::new(x, 0., z);
            l.sleeve(at, 45., 1., 7., 8, CARBON);
            l.sleeve(at + Vec3::Y * 41., 8., 2., 8., 6, TITANIUM);
        }
    }
}

type Batch = (Option<&'static str>, fn(&mut Lathe));

/// The parts with fittings, and what is on each of their joints.
const FITTED: [(&str, &[Batch]); 6] = [
    (
        "weapon.flamethrower",
        &[(Some("base"), torch_body), (Some("nozzle"), torch_nozzle)],
    ),
    ("weapon.energy-blade", &[(Some("wrist"), blade_grip)]),
    ("mod.long-barrel", &[(None, long_barrel)]),
    // Side modules share a mounting flange and captive hex bolts.
    ("mod.rapid-cycler", &[(None, side_bolts)]),
    ("mod.overcharger", &[(None, side_bolts)]),
    ("mod.efficiency-coil", &[(None, side_bolts)]),
];

pub(super) fn add(kit: &KitData, shells: &mut HashMap<String, MeshData>) -> Result<(), String> {
    for (key, batches) in FITTED {
        for &(node, make) in batches {
            let joint = node
                .map(|name| {
                    kit.entry(key, "default")
                        .and_then(|i| kit.entries[i].rig.as_ref())
                        .and_then(|r| r.joint(name))
                        .and_then(|j| u16::try_from(j).ok())
                        .ok_or_else(|| format!("missing fitting joint {key}/{name}"))
                })
                .transpose()?;
            make(&mut Lathe {
                mesh: shells.entry(key.into()).or_default(),
                joint,
                far: false,
            });
        }
    }
    Ok(())
}

/// The fittings of `key`, made as `near`, for a robot far away: without the thinnest rods, with
/// fewer sides and no chamfers.
pub(super) fn distant(key: &str, near: &MeshData) -> Option<MeshData> {
    let (_, batches) = FITTED.iter().find(|(fitted, _)| *fitted == key)?;
    // Each batch rides one joint, in the order they were made.
    let mut joints: Vec<u16> = near.joints.iter().map(|joint| joint[0]).collect();
    joints.dedup();
    let mut mesh = MeshData::default();
    for (index, (_, make)) in batches.iter().enumerate() {
        make(&mut Lathe {
            mesh: &mut mesh,
            joint: joints.get(index).copied(),
            far: true,
        });
    }
    Some(mesh)
}
