//! A loose part on the pointer needs no valid mount or simulated body. Keep
//! its kit instances at rest and move them together until the selection changes.
use super::{HIDDEN, Instance, InstanceId, Mat4, Model, Robots, SkinId, Vec3, World};
use crate::robots::{kit, model::PART_FROM_GLTF};
use shooter_sim::robot::{BETA, ModId, PartId, PartTypeId};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Ghost {
    Mounted(PartId),
    Cursor {
        kind: PartTypeId,
        modification: Option<ModId>,
        frame: Mat4,
    },
}

pub(super) struct CursorModel {
    key: (PartTypeId, Option<ModId>),
    parts: Vec<(InstanceId, Mat4)>,
    skin: Option<SkinId>,
}

impl Robots {
    pub(super) fn show_cursor(&mut self, world: &mut World, ghost: Option<Ghost>) {
        let held = match ghost {
            Some(Ghost::Cursor {
                kind,
                modification,
                frame,
            }) => Some(((kind, modification), frame)),
            _ => None,
        };
        if self
            .cursor
            .as_ref()
            .is_some_and(|model| Some(model.key) != held.map(|(key, _)| key))
            && let Some(previous) = self.cursor.take()
        {
            for (id, _) in previous.parts {
                world.remove_instance(id);
            }
            if let Some(skin) = previous.skin {
                world.remove_skin(skin);
            }
        }
        let Some((key, frame)) = held else { return };
        if self.cursor.is_none() {
            self.cursor = self.cursor_model(world, key);
        }
        if let Some(model) = &self.cursor {
            for &(id, local) in &model.parts {
                let mut instance = world.instance(id);
                instance.material = self.ghost_material;
                instance.world_from_local = frame * local;
                world.set_instance(id, instance);
            }
        }
    }

    fn cursor_model(
        &self,
        world: &mut World,
        key: (PartTypeId, Option<ModId>),
    ) -> Option<CursorModel> {
        let part = BETA.part_type(key.0)?;
        let entry = self.kit.entry(kit::drawn_key(part.key), "default")?;
        let source = &self.kit.entries[entry];
        let mut pieces = Vec::new();
        let mut skin = None;
        let add = |world: &mut World, mesh, skin, local| {
            world.add_instance(Instance {
                mesh,
                skin,
                material: self.ghost_material,
                world_from_local: local,
            })
        };
        if let Some(model) = self.cycles.spawn(world, part.kind) {
            model.idle(world, &self.cycles, Mat4::IDENTITY, false);
            pieces.extend(model.bounds(&self.cycles));
        } else {
            let fit = PART_FROM_GLTF.inverse() * kit::stand_in(part.key) * PART_FROM_GLTF;
            skin = source
                .rig
                .as_ref()
                .map(|rig| world.add_skin(&rig.palette(&rig.rest())));
            let mesh = self.meshes[entry];
            pieces.push((add(world, mesh.full, skin, fit), mesh.bounds));
            if let Some(shell) = self.shells.get(&source.key) {
                pieces.push((add(world, shell.full, skin, fit), shell.bounds));
            }
        }
        if let Some(id) = key.1.filter(|id| !id.optic())
            && let Ok(gear) = Model::modification(&self.kit, id, entry, 0, part.key)
        {
            let instance = add(
                world,
                self.meshes[gear.entry].full,
                None,
                gear.anchor.frame(),
            );
            pieces.push((instance, self.meshes[gear.entry].bounds));
        }
        let mut low = Vec3::splat(f32::INFINITY);
        let mut high = Vec3::splat(f32::NEG_INFINITY);
        let mut parts = Vec::with_capacity(pieces.len());
        for (id, bounds) in pieces {
            let local = world.instance(id).world_from_local;
            if local == HIDDEN {
                world.remove_instance(id);
                continue;
            }
            let (min, max) = bounds.limits(local);
            low = low.min(min);
            high = high.max(max);
            parts.push((id, local));
        }
        let fit = Mat4::from_scale(Vec3::splat((high - low).max_element().max(0.01).recip()))
            * Mat4::from_translation(-(low + high) * 0.5);
        for (_, local) in &mut parts {
            *local = fit * *local;
        }
        Some(CursorModel { key, parts, skin })
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use shooter_sim::robot::{LONG_BARREL, parts};

    #[test]
    fn every_part_can_be_previewed_without_a_mount() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        let mut robots = Robots::new(&mut world, crate::robots::load::read().unwrap()).unwrap();
        for part in BETA.parts {
            robots.show_cursor(
                &mut world,
                Some(Ghost::Cursor {
                    kind: part.id,
                    modification: None,
                    frame: Mat4::IDENTITY,
                }),
            );
            let model = robots.cursor.as_ref().unwrap();
            assert!(!model.parts.is_empty(), "{}", part.key);
            for (id, _) in &model.parts {
                assert!(
                    world.instance(*id).world_from_local.is_finite(),
                    "{}",
                    part.key
                );
            }
        }
    }

    #[test]
    fn free_models_reuse_instances_follow_the_pointer_and_carry_mods() {
        let mut world = World::engine(render_engine::world::World::mirrored());
        let mut robots = Robots::new(&mut world, crate::robots::load::read().unwrap()).unwrap();
        let mut count = 0;
        for (kind, modification) in [
            (parts::BATTERY.id, None),
            (parts::LASER.id, None),
            (parts::RAIL_GUN.id, None),
            (parts::RAIL_GUN.id, Some(LONG_BARREL)),
        ] {
            let at = |x| {
                Some(Ghost::Cursor {
                    kind,
                    modification,
                    frame: Mat4::from_translation(Vec3::X * x),
                })
            };
            robots.show_cursor(&mut world, at(1.));
            let model = robots.cursor.as_ref().unwrap();
            let ids: Vec<_> = model.parts.iter().map(|&(id, _)| id).collect();
            assert!(!ids.is_empty());
            if modification.is_some() {
                assert_eq!(ids.len(), count + 1);
            }
            count = ids.len();
            let here = world.instance(ids[0]).world_from_local;
            robots.show_cursor(&mut world, at(2.));
            let moved = world.instance(ids[0]).world_from_local;
            assert!(moved.is_finite());
            assert!((moved.w_axis.x - here.w_axis.x - 1.).abs() < 0.0001);
            for id in ids {
                assert_eq!(world.instance(id).material, robots.ghost_material);
            }
        }
        robots.show_cursor(&mut world, None);
        assert!(robots.cursor.is_none());
    }
}
