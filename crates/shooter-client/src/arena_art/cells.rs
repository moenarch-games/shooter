//! The arena's modules by where they stand, so that those outside the view are not drawn. WebGL 2
//! draws every copy of a mesh while one of them is in view: a wall ahead would bring along all the
//! walls behind. Whole squares come and go, so that a turn costs one test a square and seldom
//! rewrites a copy.
//!
//! Only where a frame has one view and no sun shadows ([`View::with_culling`]); any other view
//! shows every square.

use crate::gfx::{InstanceId, World};
use crate::robots::detail::View;
use render_engine::glam::{IVec2, Vec3};
use std::collections::BTreeMap;

/// A square's side (metres).
const SIDE: f32 = 8.0;

struct Cell {
    /// The corners around everything in it.
    low: Vec3,
    high: Vec3,
    members: Vec<InstanceId>,
    drawn: bool,
}

pub(super) struct Cells(Vec<Cell>);

impl Cells {
    /// `modules`, each with the corners around it. They must be drawn, and stay as they are.
    pub fn new(modules: impl Iterator<Item = (InstanceId, (Vec3, Vec3))>) -> Self {
        let mut cells = BTreeMap::new();
        for (id, (low, high)) in modules {
            #[allow(clippy::cast_possible_truncation)]
            let square = ((low + high) * 0.5 / SIDE).floor().as_ivec3();
            let cell = cells
                .entry(IVec2::new(square.x, square.z).to_array())
                .or_insert(Cell {
                    low,
                    high,
                    members: Vec::new(),
                    drawn: true,
                });
            cell.low = cell.low.min(low);
            cell.high = cell.high.max(high);
            cell.members.push(id);
        }
        Self(cells.into_values().collect())
    }

    /// Draws the squares `view` can see, or all of them without one.
    pub fn follow(&mut self, world: &mut World, view: Option<View>) {
        for cell in &mut self.0 {
            let drawn = view.is_none_or(|view| view.sees(cell.low, cell.high));
            if drawn == cell.drawn {
                continue;
            }
            cell.drawn = drawn;
            for &id in &cell.members {
                world.set_instance_visible(id, world.instance(id), drawn, Vec3::ONE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera;
    use crate::gfx::{Instance, StandardMaterial};
    use render_engine::glam::Mat4;
    use render_engine::mesh::{MeshData, Shape};

    #[test]
    fn only_squares_in_view_are_drawn() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        let mesh = world.add_mesh(&MeshData::shape(Shape::Cuboid(Vec3::splat(2.))));
        let material = world.add_material(&StandardMaterial::default());
        let mut stand = |x: f32, z: f32| {
            let at = Vec3::new(x, 0., z);
            let id = world.add_instance(Instance {
                mesh,
                material,
                world_from_local: Mat4::from_translation(at),
                skin: None,
            });
            (id, (at - Vec3::ONE, at + Vec3::ONE))
        };
        let modules = [stand(0., 20.), stand(0., -20.), stand(60., 20.)];
        // Shares a square with the first, and is itself beside the view.
        let neighbour = stand(7., 18.);
        let mut cells = Cells::new(modules.into_iter().chain([neighbour]));
        let ids = [modules[0].0, modules[1].0, modules[2].0, neighbour.0];
        let drawn = |world: &World| ids.map(|id| world.is_drawn(id));

        let ahead = View::new(
            Vec3::ZERO,
            camera::View {
                offset: Vec3::ZERO,
                forward: Vec3::Z,
                fov: 0.6,
            },
            400.,
            None,
        );
        cells.follow(&mut world, Some(ahead.with_culling(1.)));
        assert_eq!(drawn(&world), [true, false, false, true]);
        // A view that also needs what is behind it (sun shadows), then none (the menu).
        cells.follow(&mut world, Some(ahead));
        assert_eq!(drawn(&world), [true; 4]);
        cells.follow(&mut world, Some(ahead.with_culling(1.)));
        cells.follow(&mut world, None);
        assert_eq!(drawn(&world), [true; 4]);
        for (id, (low, high)) in modules {
            let at = world.instance(id).world_from_local.w_axis.truncate();
            assert_eq!(at, (low + high) * 0.5);
        }
    }
}
