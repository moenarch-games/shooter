//! The Workshop's pictures: a cell of `assets/parts.png` for every catalogue part, aim arm and
//! build to start from, named in sheet order by `assets/parts.txt`
//! (`--example part_pictures` renders both from the kits). A name without a cell has no picture
//! and its card shows its name alone.

use crate::gfx::{TextureId, World};
use crate::menu::decode;
use shooter_sim::aim::ArmSize;
use std::collections::HashMap;

/// A cell's size in pixels, and the cells in a row of the sheet.
pub const CELL: (usize, usize) = (160, 120);
pub const COLUMNS: usize = 8;

const SHEET: &[u8] = include_bytes!("../../assets/parts.png");
const NAMES: &str = include_str!("../../assets/parts.txt");

/// An aim arm's name in the sheet.
#[must_use]
pub const fn arm_name(size: ArmSize) -> &'static str {
    match size {
        ArmSize::Small => "arm.small",
        ArmSize::Large => "arm.large",
    }
}

/// The name in the sheet of a build to start from.
#[must_use]
pub fn build_name(name: &str) -> String {
    format!("build.{}", name.to_lowercase().replace(' ', "-"))
}

/// The pictures as textures of the frame's world, by name.
#[derive(Debug, Default)]
pub struct Pictures(HashMap<&'static str, TextureId>);

impl Pictures {
    /// Decodes the sheet into `world`.
    ///
    /// # Errors
    ///
    /// If the sheet does not decode.
    pub fn new(world: &mut World) -> Result<Self, String> {
        let sheet = decode(SHEET)?;
        let stride = sheet.width as usize * 4;
        let mut pictures = HashMap::new();
        for (index, name) in NAMES.lines().enumerate() {
            let (left, top) = (index % COLUMNS * CELL.0 * 4, index / COLUMNS * CELL.1);
            let mut pixels = Vec::with_capacity(CELL.0 * CELL.1 * 4);
            for y in top..top + CELL.1 {
                let from = y * stride + left;
                pixels.extend_from_slice(
                    sheet.levels[0]
                        .get(from..from + CELL.0 * 4)
                        .ok_or("the parts sheet is smaller than its names")?,
                );
            }
            #[allow(clippy::cast_possible_truncation)]
            let picture = render_engine::material::TextureData {
                width: CELL.0 as u32,
                height: CELL.1 as u32,
                format: sheet.format,
                levels: vec![pixels],
                sampler: sheet.sampler,
            };
            pictures.insert(name, world.add_texture(&picture));
        }
        Ok(Self(pictures))
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<TextureId> {
        self.0.get(name).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shooter_sim::robot::{BETA, Kind, Power};

    #[test]
    fn every_part_and_every_build_to_start_from_has_its_picture() {
        let has = |name: &str| NAMES.lines().any(|line| line == name);
        for part in BETA.parts {
            assert!(
                part.kind == Kind::Chassis(Power::Combustion) || has(part.key),
                "{}: run the part_pictures example",
                part.key
            );
        }
        for (name, _) in crate::builder::view::workshop_builds() {
            assert!(has(&build_name(name)), "{name}");
        }
        for size in [ArmSize::Small, ArmSize::Large] {
            assert!(has(arm_name(size)));
        }
        let sheet = decode(SHEET).unwrap();
        let rows = NAMES.lines().count().div_ceil(COLUMNS);
        assert_eq!(
            (sheet.width as usize, sheet.height as usize),
            (COLUMNS * CELL.0, rows * CELL.1)
        );
    }
}
