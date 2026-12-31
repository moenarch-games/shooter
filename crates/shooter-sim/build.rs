//! The robot catalog and blueprints as content (shooter#181): `content/catalog.json` (part
//! types, weapon mods, the build points) and `content/blueprints.json` (the named builds) are
//! parsed, checked and turned into Rust constants here, once, at build time. The simulation, the
//! workshop, the bots and both clients use the generated tables (`OUT_DIR/catalog.rs`, included
//! by `robot.rs`); nothing parses JSON at run time.
//!
//! What this checks is the content's own shape: known fields and kinds, unique codes, keys and
//! names, values within their types, and references (asset keys, mod fits, blueprint parts, mods
//! and parents). Whether a blueprint is a valid build is the simulation's one rule,
//! `Catalog::validate`: a blueprint naming a socket its parent lacks fails the constant's
//! evaluation with the blueprint, part and socket in the message, and the tests validate every
//! blueprint.
//!
//! So are the pickup catalogues, one file per map (`content/pickups/<map ID>.json`): each pad,
//! where it is and everything that can spawn on it.

use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

/// The technical part ceiling (`robot::MAX_PARTS`).
const MAX_PARTS: usize = 32;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogFile {
    build_points: u16,
    parts: Vec<PartEntry>,
    mods: Vec<ModEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PartEntry {
    code: u8,
    key: String,
    name: String,
    label: String,
    kind: String,
    cells: [u8; 3],
    /// The first and last of its cells along its y that stand on the socket's face (shooter#247);
    /// its first cell alone when absent.
    seat: Option<[u8; 2]>,
    sockets: String,
    mass: u16,
    #[serde(default)]
    capacity: u16,
    #[serde(default)]
    fuel: u16,
    #[serde(default)]
    burn: u16,
    #[serde(default)]
    blast: u16,
    magazine: Option<MagazineEntry>,
    feeds: Option<String>,
    health: u16,
    points: u16,
    drive: Option<DriveEntry>,
    asset: Option<AssetEntry>,
    note: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MagazineEntry {
    ammo: String,
    capacity: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DriveEntry {
    torque: u16,
    rate: u16,
    draw: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AssetEntry {
    key: Option<String>,
    fit: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModEntry {
    code: u8,
    key: String,
    name: String,
    fits: Vec<String>,
    heavy: bool,
    mass: u16,
    points: u16,
    tuning: TuningEntry,
    note: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TuningEntry {
    damage: u16,
    refire: u16,
    range: u16,
    energy: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BlueprintFile {
    blueprints: Vec<BlueprintEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BlueprintEntry {
    name: String,
    #[serde(default)]
    preset: bool,
    #[serde(default)]
    over_budget: bool,
    note: Option<String>,
    parts: Vec<BlueprintPart>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BlueprintPart {
    id: u8,
    part: String,
    parent: Option<u8>,
    face: Option<String>,
    cell: Option<[u8; 2]>,
    #[serde(default)]
    yaw: u16,
    #[serde(default)]
    pitch: u16,
    #[serde(default)]
    roll: u16,
    #[serde(rename = "mod")]
    modification: Option<String>,
}

/// The Rust for a kind name, and whether the kind has motors.
fn kind(name: &str) -> Option<(String, bool)> {
    if let Some(weapon) = name.strip_prefix("weapon.") {
        return Some((format!("Kind::Weapon({})", weapon_variant(weapon)?), false));
    }
    let (rust, driven) = match name {
        "chassis.electric" => ("Kind::Chassis(Power::Electric)", false),
        "chassis.combustion" => ("Kind::Chassis(Power::Combustion)", false),
        "beam" => ("Kind::Beam", false),
        "rail" => ("Kind::Rail", false),
        "adapter" => ("Kind::Adapter", false),
        "joint.hinge" => ("Kind::Joint(Joint::Hinge)", true),
        "joint.rotor" => ("Kind::Joint(Joint::Rotor)", true),
        "battery" => ("Kind::Battery", false),
        "fuel-tank" => ("Kind::FuelTank", false),
        "generator" => ("Kind::Generator", false),
        "engine" => ("Kind::Engine", false),
        "sensor" => ("Kind::Sensor", false),
        "repair" => ("Kind::Repair", false),
        "demolition" => ("Kind::Demolition", false),
        "ammo" => ("Kind::Ammo", false),
        "locomotion.leg" => ("Kind::Locomotion(Locomotion::Leg)", true),
        "locomotion.wheel" => ("Kind::Locomotion(Locomotion::Wheel)", true),
        "locomotion.track" => ("Kind::Locomotion(Locomotion::Track)", true),
        "armor" => ("Kind::Armor", false),
        _ => return None,
    };
    Some((rust.to_owned(), driven))
}

fn weapon_variant(name: &str) -> Option<&'static str> {
    Some(match name {
        "energy-rifle" => "Weapon::EnergyRifle",
        "rail-gun" => "Weapon::RailGun",
        "rocket-launcher" => "Weapon::RocketLauncher",
        "grapple" => "Weapon::Grapple",
        "energy-blade" => "Weapon::EnergyBlade",
        "pump-gun" => "Weapon::PumpGun",
        "acid-sprayer" => "Weapon::AcidSprayer",
        "oil-sprayer" => "Weapon::OilSprayer",
        "shotgun" => "Weapon::Shotgun",
        "laser" => "Weapon::Laser",
        "flamethrower" => "Weapon::Flamethrower",
        _ => return None,
    })
}

fn sockets(name: &str) -> Option<&'static str> {
    Some(match name {
        "none" => "Faces::NONE",
        "all" => "Faces::ALL",
        "top" => "Faces::TOP",
        "exposed" => "Faces::EXPOSED",
        _ => return None,
    })
}

fn ammo(name: &str) -> Option<&'static str> {
    Some(match name {
        "shells" => "Ammo::Shells",
        "rockets" => "Ammo::Rockets",
        "bullets" => "Ammo::Bullets",
        _ => return None,
    })
}

fn fit(name: &str) -> Option<&'static str> {
    Some(match name {
        "own" => "Fit::Own",
        "half-length" => "Fit::HalfLength",
        "lying-forward" => "Fit::LyingForward",
        "double-length" => "Fit::DoubleLength",
        _ => return None,
    })
}

fn face(name: &str) -> Option<&'static str> {
    Some(match name {
        "+x" => "Face::PosX",
        "-x" => "Face::NegX",
        "+y" => "Face::PosY",
        "-y" => "Face::NegY",
        "+z" => "Face::PosZ",
        "-z" => "Face::NegZ",
        _ => return None,
    })
}

/// A Rust constant name: upper-case ASCII letters, digits and underscores, from a letter.
fn constant(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase())
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// A blueprint's constant: its name upper-cased, `-` as `_` (`robo-dog`: `ROBO_DOG`).
fn blueprint_constant(name: &str) -> String {
    name.to_ascii_uppercase().replace('-', "_")
}

fn doc(out: &mut String, indent: &str, note: Option<&str>) {
    if let Some(note) = note {
        writeln!(out, "{indent}#[doc = {note:?}]").unwrap();
    }
}

fn read<T: for<'de> Deserialize<'de>>(path: &Path) -> T {
    println!("cargo::rerun-if-changed={}", path.display());
    let text =
        std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn main() {
    compile_arenas();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
    let catalog: CatalogFile = read(&root.join("catalog.json"));
    let blueprints: BlueprintFile = read(&root.join("blueprints.json"));
    let mut errors = Vec::new();
    let out = generate(&catalog, &blueprints, &mut errors);
    if !errors.is_empty() {
        let mut message = String::from("the robot content is invalid:\n");
        for error in &errors {
            writeln!(message, "  {error}").unwrap();
        }
        panic!("{message}");
    }
    let path = Path::new(&std::env::var("OUT_DIR").unwrap()).join("catalog.rs");
    std::fs::write(path, out).unwrap();
    compile_pickups(&root, &catalog);
}

/// What can lie on one map's pads (`content/pickups/<map ID>.json`).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PickupFile {
    pads: Vec<PadEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PadEntry {
    /// For whoever reads the file, and the errors here.
    name: String,
    at: [i32; 3],
    items: Vec<PickupEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PickupEntry {
    /// A module (`pickup.…`), a catalog part's key, or `ammo` with its `rounds`.
    item: String,
    rounds: Option<BTreeMap<String, u16>>,
    weight: u32,
    return_seconds: u32,
}

/// The maps with a pickup catalogue: every catalogued one (`MapId::as_str`).
const PICKUP_MAPS: [&str; 10] = [
    "greybox",
    "greybox-yard",
    "assembly-works",
    "proving-cell",
    "drydock",
    "split",
    "cargo",
    "helix",
    "terminal",
    "foundry",
];

/// Turns the maps' pickup catalogues into constants (`OUT_DIR/pickups.rs`, included by
/// `pickups.rs`): a pad lists a module first, each item once, with a weight and the time the pad
/// stays empty after it was taken.
fn compile_pickups(root: &Path, catalog: &CatalogFile) {
    let mut out = String::new();
    for map in PICKUP_MAPS {
        let file: PickupFile = read(&root.join("pickups").join(format!("{map}.json")));
        let name = map.replace('-', "_").to_uppercase();
        writeln!(out, "const {name}: &[ModulePad] = &[").unwrap();
        for pad in &file.pads {
            let place = format!("{map}, pad {:?}", pad.name);
            assert!(
                pad.items
                    .first()
                    .is_some_and(|entry| entry.item.starts_with("pickup.")),
                "{place}: lists no module first"
            );
            let [x, y, z] = pad.at;
            writeln!(
                out,
                "    // {}\n    ModulePad {{ center: Vec3i::new({x}, {y}, {z}), items: &[",
                pad.name
            )
            .unwrap();
            let mut seen = BTreeSet::new();
            for entry in &pad.items {
                assert!(seen.insert(&entry.item), "{place}: {} twice", entry.item);
                assert!(entry.weight > 0, "{place}: {} weighs nothing", entry.item);
                assert!(
                    (1..=600).contains(&entry.return_seconds),
                    "{place}: {} returns after {} s",
                    entry.item,
                    entry.return_seconds
                );
                writeln!(
                    out,
                    "        Entry {{ item: {}, weight: {}, returns: {} }},",
                    pickup_item(&place, entry, catalog),
                    entry.weight,
                    entry.return_seconds * 60
                )
                .unwrap();
            }
            out.push_str("    ] },\n");
        }
        out.push_str("];\n");
    }
    let path = Path::new(&std::env::var("OUT_DIR").unwrap()).join("pickups.rs");
    std::fs::write(path, out).unwrap();
}

fn pickup_item(place: &str, entry: &PickupEntry, catalog: &CatalogFile) -> String {
    let key = entry.item.as_str();
    if key == "ammo" {
        let rounds = entry.rounds.as_ref();
        let rounds = rounds.unwrap_or_else(|| panic!("{place}: ammo without rounds"));
        let types = ["shells", "rockets", "bullets"];
        for name in rounds.keys() {
            assert!(
                types.contains(&name.as_str()),
                "{place}: unknown ammo {name}"
            );
        }
        let rounds = types.map(|name| rounds.get(name).copied().unwrap_or(0));
        assert!(rounds != [0; 3], "{place}: ammo without rounds");
        return format!("Item::Ammo({rounds:?})");
    }
    assert!(entry.rounds.is_none(), "{place}: rounds on {key}");
    match key {
        "pickup.rail-capacitor" => "Item::Module(ArenaModule::RailCapacitor)".into(),
        "pickup.thrusters" => "Item::Module(ArenaModule::Thrusters)".into(),
        _ => {
            let part = catalog.parts.iter().find(|part| part.key == key);
            let part = part.unwrap_or_else(|| panic!("{place}: unknown item {key}"));
            format!("Item::Part(PartTypeId({}))", part.code)
        }
    }
}

#[allow(clippy::too_many_lines)]
fn generate(catalog: &CatalogFile, blueprints: &BlueprintFile, errors: &mut Vec<String>) -> String {
    let mut out = String::from(
        "// Generated by build.rs from content/catalog.json and content/blueprints.json.\n\n",
    );

    // Parts.
    let mut codes = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut by_key: BTreeMap<&str, &PartEntry> = BTreeMap::new();
    for part in &catalog.parts {
        let at = format!("catalog.json: part `{}`", part.key);
        if part.code == 0 || !codes.insert(part.code) {
            errors.push(format!("{at}: code {} is 0 or used twice", part.code));
        }
        if !constant(&part.name) || !names.insert(part.name.as_str()) {
            errors.push(format!(
                "{at}: name `{}` is no upper-case constant or used twice",
                part.name
            ));
        }
        if by_key.insert(&part.key, part).is_some() {
            errors.push(format!("{at}: key used twice"));
        }
        let Some((_, driven)) = kind(&part.kind) else {
            errors.push(format!("{at}: unknown kind `{}`", part.kind));
            continue;
        };
        if driven != part.drive.is_some() {
            errors.push(format!(
                "{at}: only joints and locomotion have a drive, and they need one"
            ));
        }
        if part
            .seat
            .is_some_and(|[first, last]| first > last || last >= part.cells[1])
        {
            errors.push(format!("{at}: a seat is a run of its cells along y"));
        }
        if part.cells.contains(&0) {
            errors.push(format!("{at}: a cuboid has at least one cell each way"));
        }
        if sockets(&part.sockets).is_none() {
            errors.push(format!("{at}: unknown socket faces `{}`", part.sockets));
        }
        if let Some(magazine) = &part.magazine
            && (ammo(&magazine.ammo).is_none() || magazine.capacity == 0)
        {
            errors.push(format!(
                "{at}: a magazine holds a known ammunition (shells, rockets, bullets) and some of it"
            ));
        }
        if part.kind == "ammo" && part.magazine.is_none() {
            errors.push(format!("{at}: an ammunition rack needs a magazine"));
        }
        if let Some(feeds) = &part.feeds
            && (ammo(feeds).is_none() || !part.kind.starts_with("weapon."))
        {
            errors.push(format!(
                "{at}: only a weapon is fed, with a known ammunition (shells, rockets, bullets)"
            ));
        }
        if part.kind == "demolition" && part.blast == 0 {
            errors.push(format!("{at}: a demolition charge needs a blast"));
        }
        if part.health == 0 {
            errors.push(format!("{at}: a part needs health"));
        }
        for (value, field, owner) in [
            (part.capacity, "capacity", "battery"),
            (part.fuel, "fuel", "fuel-tank"),
            (part.burn, "burn", "generator"),
            (part.blast, "blast", "demolition"),
        ] {
            if value != 0 && part.kind != owner {
                errors.push(format!("{at}: only a {owner} has {field}"));
            }
        }
        if let Some(asset) = &part.asset
            && let Some(fit_name) = &asset.fit
            && fit(fit_name).is_none()
        {
            errors.push(format!("{at}: unknown asset fit `{fit_name}`"));
        }
    }
    // A part drawn with another's model names a part drawn with its own.
    for part in &catalog.parts {
        if let Some(key) = part.asset.as_ref().and_then(|asset| asset.key.as_deref()) {
            match by_key.get(key) {
                None => errors.push(format!(
                    "catalog.json: part `{}`: asset `{key}` is no catalog part",
                    part.key
                )),
                Some(other) if other.asset.as_ref().is_some_and(|a| a.key.is_some()) => {
                    errors.push(format!(
                        "catalog.json: part `{}`: asset `{key}` is itself drawn with another part's model",
                        part.key
                    ));
                }
                Some(_) => {}
            }
        }
    }

    out.push_str("/// The catalog's part types, as constants so builds can name sockets on them\n/// ([`PartType::socket`]). Provisional values (Q2.i70.1, Q2.i70.2).\npub mod parts {\n    use super::{
        Ammo, Asset, Drive, Faces, Fit, Joint, Kind, Locomotion, Magazine, PartType, PartTypeId,
        Power,
    };\n    use crate::weapons::Weapon;\n\n");
    for part in &catalog.parts {
        let Some((kind, _)) = kind(&part.kind) else {
            continue;
        };
        let drive = part.drive.as_ref().map_or_else(
            || "Drive::NONE".to_owned(),
            |d| {
                format!(
                    "Drive {{ torque: {}, rate: {}, draw: {} }}",
                    d.torque, d.rate, d.draw
                )
            },
        );
        let asset_key = part
            .asset
            .as_ref()
            .and_then(|asset| asset.key.as_deref())
            .unwrap_or(&part.key);
        let asset_fit = part
            .asset
            .as_ref()
            .and_then(|asset| asset.fit.as_deref())
            .and_then(fit)
            .unwrap_or("Fit::Own");
        doc(&mut out, "    ", part.note.as_deref());
        writeln!(
            out,
            "    pub const {name}: PartType = PartType {{ id: PartTypeId({code}), key: {key:?}, label: {label:?}, kind: {kind}, cells: {cells:?}, seat: {seat:?}, sockets: {sockets}, mass: {mass}, capacity: {capacity}, fuel: {fuel}, burn: {burn}, blast: {blast}, magazine: {magazine}, feeds: {feeds}, health: {health}, points: {points}, drive: {drive}, asset: Asset {{ key: {asset_key:?}, fit: {asset_fit} }} }};",
            name = part.name,
            code = part.code,
            key = part.key,
            label = part.label,
            cells = part.cells,
            seat = part.seat.unwrap_or([0, 0]),
            sockets = sockets(&part.sockets).unwrap_or("Faces::NONE"),
            mass = part.mass,
            capacity = part.capacity,
            fuel = part.fuel,
            burn = part.burn,
            blast = part.blast,
            magazine = part.magazine.as_ref().and_then(|magazine| Some(format!(
                "Some(Magazine {{ ammo: {}, capacity: {} }})",
                ammo(&magazine.ammo)?,
                magazine.capacity
            ))).unwrap_or_else(|| "None".to_owned()),
            feeds = part.feeds.as_deref().and_then(ammo).map_or_else(|| "None".to_owned(), |ammo| format!("Some({ammo})")),
            health = part.health,
            points = part.points,
        )
        .unwrap();
    }
    out.push_str("}\n\n");

    // Mods.
    let mut mod_codes = BTreeSet::new();
    let mut mod_keys = BTreeSet::new();
    for modification in &catalog.mods {
        let at = format!("catalog.json: mod `{}`", modification.key);
        if modification.code == 0 || !mod_codes.insert(modification.code) {
            errors.push(format!(
                "{at}: code {} is 0 or used twice",
                modification.code
            ));
        }
        if !mod_keys.insert(modification.key.as_str()) {
            errors.push(format!("{at}: key used twice"));
        }
        if !constant(&modification.name) || !names.insert(modification.name.as_str()) {
            errors.push(format!(
                "{at}: name `{}` is no upper-case constant or used twice",
                modification.name
            ));
        }
        if modification.fits.is_empty() {
            errors.push(format!("{at}: fits no weapon"));
        }
        for weapon in &modification.fits {
            if weapon_variant(weapon).is_none() {
                errors.push(format!("{at}: unknown weapon `{weapon}`"));
            }
        }
        doc(&mut out, "", modification.note.as_deref());
        writeln!(
            out,
            "pub const {}: ModId = ModId({});",
            modification.name, modification.code
        )
        .unwrap();
    }
    out.push('\n');

    writeln!(out, "/// The beta's catalog (`content/catalog.json`): every part type and weapon mod, and the\n/// build points. Provisional values (Q2.i70.1, Q2.i70.2).\npub const BETA: Catalog = Catalog {{\n    parts: &[").unwrap();
    for part in &catalog.parts {
        writeln!(out, "        parts::{},", part.name).unwrap();
    }
    out.push_str("    ],\n    mods: &[\n");
    for modification in &catalog.mods {
        let fits: Vec<&str> = modification
            .fits
            .iter()
            .filter_map(|weapon| weapon_variant(weapon))
            .collect();
        let t = &modification.tuning;
        writeln!(
            out,
            "        Mod {{ id: {name}, key: {key:?}, fits: &[{fits}], heavy: {heavy}, mass: {mass}, points: {points}, tuning: Tuning {{ damage_percent: {damage}, refire_percent: {refire}, range_percent: {range}, energy_percent: {energy} }} }},",
            name = modification.name,
            key = modification.key,
            fits = fits.join(", "),
            heavy = modification.heavy,
            mass = modification.mass,
            points = modification.points,
            damage = t.damage,
            refire = t.refire,
            range = t.range,
            energy = t.energy,
        )
        .unwrap();
    }
    writeln!(
        out,
        "    ],\n    build_points: {},\n}};\n",
        catalog.build_points
    )
    .unwrap();

    // Blueprints.
    let mod_names: BTreeMap<&str, &str> = catalog
        .mods
        .iter()
        .map(|m| (m.key.as_str(), m.name.as_str()))
        .collect();
    let mut blueprint_names = BTreeSet::new();
    for blueprint in &blueprints.blueprints {
        let at = format!("blueprints.json: `{}`", blueprint.name);
        let name = blueprint_constant(&blueprint.name);
        if !constant(&name)
            || !blueprint_names.insert(name.clone())
            || names.contains(name.as_str())
        {
            errors.push(format!(
                "{at}: the name is empty, used twice or clashes with a catalog constant"
            ));
        }
        if blueprint.parts.len() > MAX_PARTS {
            errors.push(format!("{at}: more than {MAX_PARTS} parts"));
        }
        let mut types: BTreeMap<u8, &str> = BTreeMap::new();
        let mut last = None;
        let mut roots = 0;
        let mut root_turn = (0, 0, 0);
        let mut rows = Vec::new();
        for part in &blueprint.parts {
            let at = format!("{at} part {}", part.id);
            if last.is_some_and(|last| part.id <= last) {
                errors.push(format!("{at}: parts are listed by rising ID"));
            }
            last = Some(part.id);
            let Some(entry) = by_key.get(part.part.as_str()) else {
                errors.push(format!("{at}: unknown part `{}`", part.part));
                continue;
            };
            types.insert(part.id, &entry.name);
            let modification = match &part.modification {
                None => String::new(),
                Some(key) => match mod_names.get(key.as_str()) {
                    Some(name) => format!(".with({name})"),
                    None => {
                        errors.push(format!("{at}: unknown mod `{key}`"));
                        String::new()
                    }
                },
            };
            match (part.parent, &part.face, part.cell) {
                (None, None, None) => {
                    roots += 1;
                    // The root's turn is the build's (`Assembly::root_turn`, shooter#73).
                    root_turn = (part.yaw, part.pitch, part.roll);
                    rows.push(format!(
                        "Part::root({}, &parts::{}){modification}",
                        part.id, entry.name
                    ));
                }
                (Some(parent), Some(face_name), Some([u, v])) => {
                    let Some(face) = face(face_name) else {
                        errors.push(format!("{at}: unknown face `{face_name}`"));
                        continue;
                    };
                    let Some(parent_type) = types.get(&parent) else {
                        errors.push(format!("{at}: parent {parent} is not listed before it"));
                        continue;
                    };
                    let message = format!(
                        "blueprints.json: `{}` part {}: parent {parent} has no socket at {face_name} ({u}, {v})",
                        blueprint.name, part.id
                    );
                    rows.push(format!(
                        "Part::at({id}, &parts::{kind}, {parent}, &parts::{parent_type}, {face}, {u}, {v}, {message:?}).turned({yaw}, {pitch}, {roll}){modification}",
                        id = part.id,
                        kind = entry.name,
                        yaw = part.yaw,
                        pitch = part.pitch,
                        roll = part.roll,
                    ));
                }
                _ => errors.push(format!(
                    "{at}: a mounted part names its parent, face and cell; the root none of them"
                )),
            }
        }
        if roots != 1 {
            errors.push(format!("{at}: one root part, not {roots}"));
        }
        doc(&mut out, "", blueprint.note.as_deref());
        writeln!(out, "pub const {name}: Assembly = authored(&[").unwrap();
        for row in rows {
            writeln!(out, "    {row},").unwrap();
        }
        let (yaw, pitch, roll) = root_turn;
        writeln!(out, "]).root_turned({yaw}, {pitch}, {roll});\n").unwrap();
    }

    let presets: Vec<&BlueprintEntry> = blueprints.blueprints.iter().filter(|b| b.preset).collect();
    writeln!(
        out,
        "/// The named loadouts a person picks from (`content/blueprints.json`'s presets), in its order.\npub const LOADOUTS: [(&str, Assembly); {}] = [",
        presets.len()
    )
    .unwrap();
    for blueprint in &presets {
        writeln!(
            out,
            "    ({:?}, {}),",
            blueprint.name,
            blueprint_constant(&blueprint.name)
        )
        .unwrap();
    }
    out.push_str("];\n\n");
    writeln!(
        out,
        "/// Every blueprint of `content/blueprints.json`, presets and fixtures, in its order.\npub const BLUEPRINTS: [Blueprint; {}] = [",
        blueprints.blueprints.len()
    )
    .unwrap();
    for blueprint in &blueprints.blueprints {
        writeln!(
            out,
            "    Blueprint {{ name: {:?}, build: {}, preset: {}, over_budget: {} }},",
            blueprint.name,
            blueprint_constant(&blueprint.name),
            blueprint.preset,
            blueprint.over_budget
        )
        .unwrap();
    }
    out.push_str("];\n");
    out
}

// Consume the producer's centimetre manifests at build time on native and wasm.
#[derive(Deserialize)]
struct Plan {
    schema: u8,
    kit: String,
    units: String,
    up: String,
    layout: String,
    width: i32,
    depth: i32,
    objective: [i32; 3],
    placements: Vec<PartPlacement>,
    spawns: [[[i32; 3]; 2]; 2],
    routes: Vec<Vec<[i32; 3]>>,
    stations: Vec<Anchor>,
}
#[derive(Deserialize)]
struct PartPlacement {
    module: String,
    at: [i32; 3],
    yaw: u16,
}
#[derive(Deserialize)]
struct Anchor {
    key: String,
    at: [i32; 3],
}

fn compile_arenas() {
    let mut out = String::new();
    for (name, file) in [("SPLIT", "Split28"), ("CARGO", "Cargo32")] {
        let p: Plan = read(&Path::new("content/arenas").join(format!("{file}.json")));
        assert_eq!(p.schema, 3);
        assert_eq!(p.kit, "shooter-arena-v2");
        assert_eq!((p.units.as_str(), p.up.as_str()), ("cm", "Y"));
        assert_eq!(p.layout, name.to_lowercase());
        assert_eq!(p.objective, [0; 3]);
        assert!(p.width >= 28 && p.depth >= 64 && p.width + 12 <= p.depth);
        let points: BTreeSet<_> = p.routes.into_iter().flatten().collect();
        let parts: Vec<_> = p
            .placements
            .into_iter()
            .map(|m| (m.module, m.at, m.yaw))
            .collect();
        let anchors =
            |items: Vec<Anchor>| items.into_iter().map(|a| (a.key, a.at)).collect::<Vec<_>>();
        writeln!(out,"const {name}:Plan=Plan{{width:{},depth:{},starts:{:?},parts:&{parts:?},points:&{:?},stations:&{:?}}};",p.width+12,p.depth,p.spawns,points.into_iter().collect::<Vec<_>>(),anchors(p.stations)).unwrap();
    }
    std::fs::write(
        Path::new(&std::env::var("OUT_DIR").unwrap()).join("arenas.rs"),
        out,
    )
    .unwrap();
}
