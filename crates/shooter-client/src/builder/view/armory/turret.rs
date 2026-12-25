//! Exercise the Armory timeline with the long arm from Twin SMG. Use the
//! simulation's hinge anchors and the same wrist and feeder poses as play.
use super::*;
use crate::robots::Frames;
use shooter_sim::mechanics::{HingePlan, Mechanics};

pub struct TurretDemo {
    player: Armory,
    frames: Frames,
    joints: Vec<HingePlan>,
}

impl TurretDemo {
    /// # Errors
    /// Returns a catalog, mounting or rig error if the arm cannot carry the weapon.
    pub fn new(weapon: Weapon) -> Result<Self, String> {
        // The recording rig can also show the arena-only sprayer.
        let kind = BETA
            .parts
            .iter()
            .find(|k| weapon_of(k) == Some(weapon))
            .ok_or("unknown weapon")?;
        let mut player = Armory::new(&Workbench::new(STANDARD));
        player.select(kind, None);
        let mut draft = shooter_sim::robot::TWIN_SMG.candidate();
        draft.parts.retain(|p| matches!(p.id, 0 | 4..=7));
        let gun = draft
            .parts
            .iter_mut()
            .find(|p| p.id == 7)
            .ok_or("missing arm weapon")?;
        gun.id = 1; // Armory's isolated copy.
        gun.kind = kind.id.0;
        if weapon == Weapon::RocketLauncher {
            let mount = gun.mount.as_mut().ok_or("missing launcher grip")?;
            (mount.yaw, mount.pitch, mount.roll) = mount_turn(
                &shooter_sim::robot::TWIN_SMG,
                PartId(6),
                kind.id,
                Orientation::IDENTITY,
            )
            .raw();
        }
        let build = BETA
            .validate(&draft)
            .map_err(|e| format!("{weapon:?}: {e:?}"))?;
        let mut mech = Mechanics::new(&[]).map_err(|e| e.to_string())?;
        mech.spawn_at(0, build, [0.; 3], Quat::IDENTITY.to_array())
            .map_err(|e| e.to_string())?;
        let mut frames = Frames::of_robot(&mech, 0, Vec3::ZERO).ok_or("missing turret frames")?;
        frames.bodies.fill((Vec3::ZERO, Quat::IDENTITY));
        let joints = mech.robot(0).ok_or("missing turret")?.layout.hinges.clone();
        Ok(Self {
            player,
            frames,
            joints,
        })
    }

    pub fn play(&mut self, action: Demo) {
        self.player.mode = action;
        self.player.restart();
    }

    #[must_use]
    pub fn label(&self) -> &'static str {
        self.player.mode.label(self.player.weapon())
    }

    #[must_use]
    pub fn name(&self) -> &'static str {
        self.player.kind.label
    }

    /// Drive the three axes in radians. The action clip takes over at contact.
    pub fn advance(&mut self, seconds: f32, yaw: f32, pitch: f32) -> RobotView<'_> {
        for (hinge, angle) in self.joints.iter().zip([yaw, pitch * 0.5, pitch * 0.5]) {
            let origin = Vec3::from(hinge.anchor) * crate::scene::METRES_PER_UNIT;
            let turn = Quat::from_axis_angle(Vec3::from(hinge.axis).normalize(), angle);
            let (at, rotation) = self.frames.bodies[hinge.a];
            self.frames.bodies[hinge.b] =
                (at + rotation * (origin - turn * origin), rotation * turn);
        }
        let mut view = self.player.demo(self.frames.build, seconds, Mat4::IDENTITY);
        view.state.center = Vec3::ZERO;
        if view.state.hook.is_some() {
            view.state.hook = Some(Vec3::new(1.05, 0.92, 0.18));
        }
        if let Some(exhibit) = &mut view.parts.exhibit {
            exhibit.frame = None;
        }
        RobotView {
            parts: crate::robots::PartStates {
                frames: Some(&self.frames),
                ..view.parts
            },
            ..view
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_catalog_weapon_runs_on_a_complete_arm() {
        for weapon in Weapon::ALL {
            let mut arm = TurretDemo::new(weapon).unwrap();
            assert_eq!(arm.joints.len(), 3);
            for mode in Demo::ALL {
                arm.play(mode);
                let view = arm.advance(0.5, 0.22, 0.1);
                assert_eq!(view.state.fired.weapon, weapon);
                assert_eq!(
                    view.build
                        .part(view.state.fired.part)
                        .unwrap()
                        .mount
                        .unwrap()
                        .parent,
                    PartId(6)
                );
                assert!(view.parts.frames.unwrap().body(3).is_finite());
            }
        }
    }
}
