//! Roofed workshops off a through lane. The two entrances turn behind permanent
//! walls, so even after losing every crate a robot can work out of sight. The
//! cross passage stays open for a second way out. Keep spawns, pickups and
//! routine bot patrol points on the fighting floor so the rooms stay quiet.
use crate::{
    arena_kit::{Module, Placement, Turn},
    physics::Vec3i,
};

pub(crate) const DEPTH: i32 = 1_000;

#[derive(Default)]
pub(crate) struct Workshops {
    pub parts: Vec<Placement>,
    pub anchors: Vec<Vec3i>,
}

impl Workshops {
    /// Turn a long approach into a pair of shorter lanes. The corner post
    /// fills the joint between the two panels. Repeat across the centre.
    pub fn screens(mut self, corners: &[(i32, i32, Turn)]) -> Self {
        for &(x, z, turn) in corners {
            for (module, dx, dz, yaw) in [
                (Module::WallCorner, 0, 0, Turn::None),
                (Module::Wall, 130, 0, Turn::None),
                (Module::Wall, 0, 130, Turn::Quarter),
            ] {
                let [dx, dz] = turn.apply([dx, dz]);
                let p = Placement::new(module, [x + dx, 0, z + dz], turn.then(yaw));
                self.parts.extend([p, p.turned_half()]);
            }
        }
        self
    }

    /// The square maps keep their service circuit between the fight and the
    /// workshops. Stagger blast walls across the exposed turns at the corners.
    pub fn square(half: i32, offsets: &[i32]) -> Self {
        let mut rooms = Self::default();
        for turn in Turn::ALL {
            for &offset in offsets {
                rooms.room(turn, offset, half);
            }
            let edge = half - DEPTH;
            for along in [100, 300, 500] {
                for (x, z, yaw) in [
                    (edge + along, -edge - 30, Turn::None),
                    (edge + 30, -edge - 60 - along, Turn::Quarter),
                ] {
                    let [x, z] = turn.apply([x, z]);
                    rooms
                        .parts
                        .push(Placement::new(Module::Wall, [x, 0, z], turn.then(yaw)));
                }
            }
        }
        rooms
    }

    /// The rectangular maps open both end courts onto a pair of rooms.
    pub fn ends(width_metres: i32, half: i32) -> Self {
        let mut rooms = Self::default();
        let offset = width_metres * 50 - 800;
        for turn in [Turn::None, Turn::Half] {
            for x in [-offset, offset] {
                rooms.room(turn, x, half);
            }
        }
        // Where the rooms stand apart, split the long centre lane before
        // it reaches the back wall. Leave a path round either side.
        if offset >= 1_200 {
            rooms = rooms.screens(&[(-100, -half + 520, Turn::None)]);
        }
        rooms
    }

    // Local X runs along the wall, depth goes away from the fight. At each
    // side a 3.4 m aisle turns onto the 4.4 m wide cross passage at the back.
    fn room(&mut self, turn: Turn, offset: i32, half: i32) {
        let at = |x, depth| {
            let [x, z] = turn.apply([offset + x, DEPTH - half - depth]);
            Vec3i::new(x, 0, z)
        };
        let mut add = |module, x, y, depth, yaw| {
            let p = at(x, depth);
            let part = Placement::new(module, [p.x, y, p.z], turn.then(yaw));
            self.parts.push(if module == Module::Crate {
                part.destructible()
            } else {
                part
            });
        };
        for x in [-300, -100, 100, 300] {
            add(Module::Wall, x, 0, 30, Turn::None);
        }
        for side in [-1, 1] {
            for depth in [160, 360] {
                add(Module::Wall, side * 370, 0, depth, Turn::Quarter);
            }
            add(Module::WallHalf, side * 370, 0, 510, Turn::Quarter);
            for depth in [500, 700, 900] {
                add(Module::Wall, side * 770, 0, depth, Turn::Quarter);
            }
            add(Module::Banner, side * 300, 160, -4, Turn::None);
            add(Module::Crate, side * 290, 0, 110, Turn::None);
        }
        // Opposite sectors have different stencils to orient a player
        // returning to the fight. Keep the floor between the crates clear.
        let sector = match turn {
            Turn::None | Turn::Quarter => Module::SignSectorA,
            Turn::Half | Turn::ThreeQuarter => Module::SignSectorD,
        };
        add(sector, 0, 225, 63, Turn::Half);
        // Lit ceiling panels deny a plunging shot from the upper routes.
        for x in (-700..800).step_by(200) {
            for depth in (100..DEPTH).step_by(200) {
                add(Module::Ceiling, x, 400, depth, Turn::None);
            }
        }
        self.anchors.push(at(0, 340));
    }
}
