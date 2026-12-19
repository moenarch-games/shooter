//! North (-Z) stays up. Cache the static collision footprints on arena changes.
//! Only the local view, objective and shared pickup timers supply live markers.
use crate::{
    overlay::srgb,
    scene::{metres, station_tint},
    ui::{Item, glyphs},
};
use render_engine::glam::{Vec2, Vec3, Vec3Swizzles, Vec4, vec2};
use shooter_sim::{
    Arena, Piece, Snapshot,
    arena_kit::Module,
    physics::RampRise,
    resupply::{Station, Stores},
    wire::FighterState,
};

struct Footprint {
    at: Vec2,
    size: Vec2,
    kind: Kind,
    variant: Option<(u16, bool)>,
}
enum Kind {
    Deck,
    Ramp(Vec2),
    Solid,
}
pub(crate) struct Map {
    half: Vec2,
    shapes: Vec<Footprint>,
    stations: Vec<Station>,
}

fn rect(at: Vec2, size: Vec2, radius: f32, color: Vec4) -> Item {
    Item::Rect {
        position: at - size * 0.5,
        size,
        radius,
        color,
    }
}
impl Map {
    pub(crate) fn new(arena: &Arena, hall: Option<shooter_sim::MapId>) -> Self {
        let floor = arena
            .placements
            .iter()
            .filter(|p| p.module == Module::Floor)
            .map(|p| metres(p.at).xz().abs() + Vec2::ONE)
            .fold(Vec2::ZERO, Vec2::max);
        #[allow(clippy::cast_precision_loss)]
        let half = if let Some(id) = hall {
            Vec2::new(
                id.dimensions().0 as f32 * 0.5,
                arena.half_size as f32 * 0.01,
            )
        } else if floor == Vec2::ZERO {
            Vec2::splat(arena.half_size as f32 * 0.01)
        } else {
            floor
        };
        let mut shapes = Vec::new();
        // arena_kit::pieces appends damageable placements after the fused static pieces.
        let mut variants = Vec::new();
        let mut count = arena.pieces.len();
        for (index, part) in arena
            .placements
            .iter()
            .enumerate()
            .filter(|(_, p)| p.destructible)
        {
            let id = u16::try_from(index).expect("placement id");
            count -= part.pieces().len();
            for (p, broken) in [(*part, false), (part.broken(), true)] {
                variants.extend(
                    p.pieces()
                        .into_iter()
                        .map(|piece| (piece, Some((id, broken)))),
                );
            }
        }
        for (p, variant) in arena.pieces[..count]
            .iter()
            .copied()
            .map(|p| (p, None))
            .chain(variants)
        {
            let at = metres(p.center());
            let h = metres(p.half());
            if hall.is_some() && at.y - h.y > 3.1 {
                continue;
            }
            let kind = match p {
                Piece::Ramp { rises, .. } => Kind::Ramp(match rises {
                    RampRise::PosX => Vec2::X,
                    RampRise::NegX => Vec2::NEG_X,
                    RampRise::PosZ => Vec2::Y,
                    RampRise::NegZ => Vec2::NEG_Y,
                }),
                Piece::Block { .. } if at.y - h.y > 1.4 && h.x.min(h.z) >= 0.5 => Kind::Deck,
                Piece::Block { .. } if at.y - h.y < 0.5 && at.y + h.y > 0.6 => Kind::Solid,
                _ => continue,
            };
            let lo = (at.xz() - h.xz()).max(-half);
            let hi = (at.xz() + h.xz()).min(half);
            if (hi - lo).min_element() > 0.0 {
                shapes.push(Footprint {
                    at: (lo + hi) * 0.5,
                    size: hi - lo,
                    kind,
                    variant,
                });
            }
        }
        let stations = arena.stations.clone();
        Self {
            half,
            shapes,
            stations,
        }
    }

    pub(crate) fn draw(
        &self,
        ui: &mut Vec<Item>,
        screen: Vec2,
        pivot: Vec3,
        forward: Vec3,
        state: &Snapshot,
        local: Option<&FighterState>,
    ) {
        let size = (screen.y * 0.25).min(screen.x * 0.24).min(260.);
        if size < 70. {
            return;
        }
        let scale = size / (2. * self.half.max_element());
        let span = self.half * scale;
        let origin = vec2(
            screen.x - 24. - span.x,
            span.y
                + if state.control.is_some() {
                    screen.y * 0.15 + 18.
                } else {
                    26.
                },
        );
        let pos = |p: Vec2| origin + p * scale;
        let high = pivot.y > 2.65;
        ui.push(rect(
            origin + vec2(0., 8.),
            span * 2. + vec2(16., 32.),
            9.,
            srgb(0x06121b, 0.88),
        ));
        ui.push(rect(origin, span * 2., 3., srgb(0x20323d, 0.95)));
        for f in &self.shapes {
            if let Some((id, broken)) = f.variant
                && state.scenery.iter().any(|s| s.id == id && s.health == 0) != broken
            {
                continue;
            }
            let fill = match f.kind {
                Kind::Solid => srgb(0x82919c, if high { 0.42 } else { 0.85 }),
                Kind::Deck => srgb(0x42c8d6, if high { 0.94 } else { 0.46 }),
                Kind::Ramp(_) => srgb(0xffb54a, 0.93),
            };
            ui.push(rect(
                pos(f.at),
                (f.size * scale).max(Vec2::splat(1.4)),
                0.5,
                fill,
            ));
            if let Kind::Ramp(up) = f.kind {
                ui.push(rect(
                    pos(f.at + up * f.size * 0.36),
                    Vec2::splat(3.),
                    1.,
                    Vec4::ONE,
                ));
            }
        }
        let needed = local.filter(|me| me.alive).and_then(|me| {
            let stores = Stores {
                energy: me.energy,
                fuel: me.fuel,
                ammo: me.ammo,
                pool: shooter_sim::energy::Pool::attached(&me.build, &me.parts),
                magazines: shooter_sim::ammo::capacity(&me.build, &me.parts),
            };
            self.stations
                .iter()
                .filter(|s| stores.low(s.resource))
                .map(|s| (s, metres(s.center).distance(pivot)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
        });
        for station in &self.stations {
            let at = pos(metres(station.center).xz());
            let color = station_tint(station.resource).extend(1.);
            if let Some((_, distance)) = needed.filter(|(s, _)| *s == station) {
                ui.push(rect(at, Vec2::splat(16.), 8., color));
                ui.push(rect(at, Vec2::splat(12.), 6., srgb(0x06121b, 1.)));
                let label = format!("{}  {distance:.0} m", station.resource.label());
                ui.extend(glyphs(
                    &label,
                    origin + vec2(-span.x, span.y + 17.),
                    13.,
                    color,
                ));
            }
            ui.push(rect(at, Vec2::splat(7.), 1., color));
            if state.salvage.iter().any(|item| {
                item.from == shooter_sim::salvage::STATION_STOCK
                    && item.loose()
                    && station.reach(item.at).is_some()
                    && state.retrieving(item.id).is_none()
            }) {
                ui.push(rect(at, Vec2::splat(4.), 2., srgb(0x06121b, 1.)));
                ui.push(rect(at, Vec2::splat(2.5), 1., Vec4::ONE));
            }
        }
        for pad in &state.pickups {
            let center = pos(metres(pad.center).xz());
            ui.push(rect(
                center,
                Vec2::splat(7.),
                4.,
                crate::scene::module_tint(pad.module).extend(if pad.ready_in == 0 {
                    1.
                } else {
                    0.28
                }),
            ));
        }
        if let Some(cp) = state.control {
            let at = pos(metres(cp.zone.base).xz());
            ui.push(rect(
                at,
                Vec2::splat(16.),
                8.,
                crate::scene::zone_tint(cp.holder).extend(0.54),
            ));
        }
        let here = pos(pivot.xz().clamp(-self.half, self.half));
        let dir = forward.xz().normalize_or_zero();
        ui.push(rect(here, Vec2::splat(12.), 6., srgb(0x051822, 1.)));
        ui.push(rect(here, Vec2::splat(8.), 4., Vec4::ONE));
        for n in 0..4_u8 {
            let d = f32::from(n);
            ui.push(rect(
                here + dir * (6. + d * 1.6),
                Vec2::splat(5. - d),
                2.,
                Vec4::ONE,
            ));
        }
        if needed.is_none() {
            let label = if high { "UPPER" } else { "GROUND" };
            ui.extend(glyphs(
                label,
                origin + vec2(-span.x, span.y + 17.),
                13.,
                srgb(0x91e8f4, 1.),
            ));
        }
        ui.extend(glyphs(
            "N",
            origin + vec2(span.x - 10., -span.y + 13.),
            13.,
            Vec4::ONE,
        ));
    }
}

#[test]
fn map_tracks_height_heading_and_pickups_without_revealing_fighters() {
    use shooter_sim::{MapId, Rules, Session};
    for id in [
        MapId::Split,
        MapId::Cargo,
        MapId::Helix,
        MapId::Terminal,
        MapId::AssemblyWorks,
        MapId::GreyboxYard,
    ] {
        let arena = id.arena();
        let map = Map::new(&arena, id.is_hall().then_some(id));
        let mut state = Session::on_map(id, Rules::deathmatch(42))
            .unwrap()
            .snapshot();
        let draw = |y, dir, state: &Snapshot| {
            let mut items = Vec::new();
            map.draw(&mut items, vec2(1280., 720.), Vec3::Y * y, dir, state, None);
            items
        };
        let ground = draw(0.8, Vec3::X, &state);
        assert!(ground.len() > 10);
        assert_ne!(ground, draw(3.8, Vec3::X, &state));
        assert_ne!(ground, draw(0.8, Vec3::Z, &state));
        if !state.salvage.is_empty() {
            let mut depleted = state.fighters[0].clone();
            depleted.energy = 0;
            let mut low = Vec::new();
            map.draw(
                &mut low,
                vec2(1280., 720.),
                Vec3::Y * 0.8,
                Vec3::X,
                &state,
                Some(&depleted),
            );
            assert_ne!(low, ground);
            let mut empty = state.clone();
            empty.salvage.clear();
            assert_ne!(ground, draw(0.8, Vec3::X, &empty));
        }
        state.fighters.clear();
        assert_eq!(ground, draw(0.8, Vec3::X, &state));
        if id.is_hall() {
            assert_eq!(
                map.shapes
                    .iter()
                    .filter(|f| matches!(f.kind, Kind::Ramp(_)))
                    .count(),
                2
            );
        }
        if matches!(id, MapId::Split | MapId::Cargo) {
            assert_eq!(
                map.shapes
                    .iter()
                    .filter(|f| matches!(f.kind, Kind::Ramp(_)))
                    .count(),
                6
            );
            let cover = arena
                .placements
                .iter()
                .position(|p| p.module == Module::CoverLow && p.at.y == 0)
                .unwrap();
            state.scenery.push(shooter_sim::scenery::PlaceableState {
                id: u16::try_from(cover).unwrap(),
                health: 0,
            });
            assert_ne!(ground, draw(0.8, Vec3::X, &state));
            state.scenery.clear();
            state.pickups[0].ready_in = 100;
            assert_ne!(ground, draw(0.8, Vec3::X, &state));
        }
    }
}
