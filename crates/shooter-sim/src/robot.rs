//! Robot builds (Atlas D2.i70.1, D2.i89.1): a robot is one generic component tree assembled
//! free-form on a grid of universal sockets, the curated part catalog it is assembled from, and
//! the one validation path every build passes, whether it comes from a client, a snapshot, a
//! replay or code.
//!
//! A [`Candidate`] is untrusted raw data (part, socket, orientation and mod codes as they
//! arrived); [`Catalog::validate`] turns it into an [`Assembly`], the only form the simulation
//! stores and sends, or rejects it with an [`AssemblyError`].
//!
//! **The tree.** Every [`Part`] has a stable [`PartId`] (unique within its build, the handle for
//! hit attribution and detachment, [`crate::damage`]), a part type from the catalog and, except
//! for the one root, a [`Mount`]: the parent part, the [`SocketId`] on the parent it attaches to and its
//! [`Orientation`] there. One field per part names one parent, so a part never has two; the root
//! is a chassis section; every other part reaches the root through its parents (no cycles).
//! Validated parts are stored in [`PartId`] order, so equal builds are equal byte for byte.
//!
//! **Sockets.** Parts are cuboids of [`CELL_MM`] cells (`cells`, in the part's own frame). A part
//! type exposes sockets on some of its faces ([`Faces`]): one per surface cell, numbered face by
//! face in [`Face::ALL`] order and, on a face, row by row ([`PartType::socket`]); a 20 × 40 × 80 cm
//! chassis has 28. A child sits on one socket of its parent with its mount face (its own `NegZ`
//! face) against the parent's face, and reserves the cells of that face it lies over (the
//! *footprint*: unturned, its base `cells[0]` × `cells[1]` from the socket on); no two children
//! may reserve the same cell. Cells past the face's edge overhang and reserve nothing (a turret
//! wider than its rotor is fine).
//! A part's own mount face rests on its parent, so its sockets are interior and take nothing (the
//! root's are free). Larger parts therefore occupy several cells but stay attached to one parent
//! socket only. Footprints are checked per face; whether parts on different faces or parents
//! intersect in space is not (that needs the parts' real geometry, shooter#73).
//!
//! **Extensions** (D2.i123.11, shooter#126). Beams ([`Kind::Beam`]), mount rails ([`Kind::Rail`])
//! and adapters ([`Kind::Adapter`]) are ordinary parts that add sockets: a rail lies flat on its
//! parent's face (its footprint is its whole length) and offers a row of hardpoints on its top,
//! one a cell, so one support carries several weapons; an adapter is one cell with a socket on
//! each free face; a beam has sockets on every face. They have mass, health and build points,
//! are mounted, turned, footprinted, hit and lost like any part, and their children are placed,
//! weighed and struck where the extension carries them: losing the support loses everything on
//! it ([`crate::damage`]). There is no second placement authority: a part on a rail is a child of
//! the rail in the same single-parent tree, through the same validation.
//!
//! **Orientation** is exact and canonical: three binary angles (65 536 a turn, like the
//! fighters' yaw), applied in the socket's frame as yaw about the face's outward normal, then
//! pitch, then roll (intrinsic Z-Y-X). [`Orientation::canonical`] folds any triple into the one
//! representation of its rotation (pitch within a quarter turn either way, roll zero at a quarter
//! turn of pitch), so the same rotation always serialises the same way. Quarter, eighth and finer
//! binary turns are exact; a builder's snaps (shooter#57) choose among them. The socket frame of
//! each face is fixed ([`Face::grid`]): `u` × `v` is the outward normal.
//!
//! **The root's turn** (shooter#73). The root chassis has no socket, but it has an orientation
//! too ([`Assembly::root_turn`]): the same three angles, applied in the root's own upright frame
//! (its +Z up, its +X forward) about its centre, which stays on the robot's origin. A chassis
//! pitched a quarter turn lies along the robot's forward axis, the horizontal body of a
//! four-legged animal. Everything mounted on it turns with it, since a child's place is always
//! its parent's frame and the socket; the robot's own frame (+X forward, +Y up), which its
//! movement, aim and gaits refer to, does not turn. So a turned root changes where the parts are
//! and nothing else: footprints are per face and stay as they were.
//!
//! **Seating** (shooter#124). A part turns about the centre of its first cell (the cube standing
//! on the socket cell) and then rests on the face: [`crate::mechanics`] lifts it along the normal
//! until its lowest corner touches the face, so a pitched or rolled part lies or leans on the face
//! it attaches to instead of sinking into its parent, and at quarter turns its first cell still
//! covers the socket cell. Its footprint is its shadow on the face, every cell the turned cuboid
//! lies over by more than [`SHADOW_MARGIN_MM`] (a rifle pitched a quarter lies across two cells and
//! reserves both; turned a degree it reserves its own). Turned only about the normal by quarter
//! turns, a part stands and reserves as it always did. The simulation's hitboxes and bodies, the
//! builder's preview and the client's drawing all place a part by this one rule, and the
//! validation and the preview reserve by the one shadow.
//!
//! **Rules.** Only objective rules reject a build: known codes, one root chassis, existing parents
//! and sockets, no cycles, footprints on their faces without overlaps, mods on the weapons they
//! fit, the technical part-count ceiling [`MAX_PARTS`], and the build points. A weapon may be
//! mounted any number of times (shooter#125): two rail guns or four rocket launchers are valid
//! when the sockets and the build points allow them, and each copy is its own
//! [`crate::weapons::Instance`], addressed by its part. Nothing requires
//! locomotion: stationary, asymmetrical or grappling-only robots are valid. Every attachment is
//! rigid; only joint and locomotion parts move ([`crate::mechanics`] places every part in space
//! and builds the robot's bodies, joints and motors from the tree).
//!
//! **The vital part** (D2.i89.1, superseding D2.i70.2): the root chassis is the robot's vital
//! part; its destruction is the only kill. There is no separate control core: the part code it had
//! (30, `robot.core`) is retired, so an old build naming it is an unknown part.
//!
//! **Resources** (D2.i70.3 as D2.i89.1 and D2.i123.1–4 amend it, D2.i70.4): every chassis has a
//! native [`Power`] (shooter#130), and the root's is the robot's powertrain. An electric root
//! chassis holds the baseline electricity storage ([`ROOT_CAPACITY`]; other chassis sections and
//! a combustion root hold none) and recovers nothing by itself (shooter#128); each optional
//! battery ([`Kind::Battery`]) adds electricity storage, each fuel tank ([`Kind::FuelTank`]) fuel
//! storage, each generator ([`Kind::Generator`]) turns fuel into electricity at a bounded rate,
//! and an engine ([`Kind::Engine`]) lets a combustion chassis' locomotion burn fuel. Every part
//! draws from the robot's one set of pools ([`crate::energy`]): no wiring, no circuits, and no
//! heat or cooling. A build's storage and generation are in its [`Catalog::budget`]; what its
//! powertrain cannot supply, as advice and never a rule, in its [`Catalog::notices`].
//!
//! **Provisional data.** The cell size, chassis sizes, part values, build points and part ceiling
//! are tunable placeholders (Atlas Q2.i70.1, Q2.i70.2), not owner-approved balance. The part keys
//! are the shooter's proposal for the stable part and weapon IDs of the forthcoming robot and
//! weapon kits (moritzbrantner/asset-tooling#595, #594) and are reconciled with them when the kits
//! ship.
//!
//! **Weapon modifications** (Atlas D2.i46.8, shooter#51) are mounted on weapon parts: a weapon
//! part may carry one [`Mod`] from the catalog. A mod costs build points and adds mass like any
//! part, fits only the weapons it names, may make its weapon a heavy module (its footprint grows
//! to at least two cells long), and changes how that weapon fires ([`Tuning`]: damage, refire,
//! range and the energy a shot costs). Every mod that changes the fire trades something away.
//!
//! A build does not yet change how a fighter moves, but it is its arsenal (shooter#92): a fighter
//! holds, fires and swings only the weapons its build mounts and still has, a weapon without a
//! mod fires as shipped, and a mounted weapon's mod applies whenever that copy fires, on the host
//! and in a client's prediction alike. Every part has component health; [`crate::damage`] places the
//! parts on the fighter as hitboxes, resolves strikes onto them and detaches what is destroyed:
//! a lost weapon part no longer fires, a lost battery takes its energy with it, a robot without a connected
//! locomotion part cannot walk, and the root chassis is the only kill. [`crate::mechanics`]
//! builds any valid build as a mechanical robot, but the match's fighters do not use it yet (shooter#73's
//! second half); locomotion (shooter#58) and the builder (shooter#57) apply the rest.

use crate::energy::Resource;
use crate::weapons::{Delivery, Instance, Weapon};
use std::fmt;

/// The edge of one socket cell in millimetres (provisional, Atlas Q2.i70.2).
pub const CELL_MM: u32 = 200;
/// The technical part-count ceiling: the most parts one build may have (provisional, Atlas
/// Q2.i70.1), separate from the build points.
pub const MAX_PARTS: usize = 32;
/// The baseline electricity the root chassis stores (whole units, [`crate::energy`]): the
/// retired control core's (D2.i89.1; provisional, Atlas Q2.i70.1). It no longer regenerates
/// (D2.i123.1, shooter#128): installed generators refill it.
pub const ROOT_CAPACITY: u16 = 100;

/// A face of a part's cuboid, in the part's own frame. `NegZ` is its mount face.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, PartialOrd, Ord)]
pub enum Face {
    PosX,
    NegX,
    PosY,
    NegY,
    PosZ,
    NegZ,
}

impl Face {
    /// Every face, in socket-numbering order.
    pub const ALL: [Self; 6] = [
        Self::PosX,
        Self::NegX,
        Self::PosY,
        Self::NegY,
        Self::PosZ,
        Self::NegZ,
    ];

    /// The face's socket grid on a cuboid of `cells`: `(u, v)` cell counts. The grid's axes are
    /// part axes chosen so that `u` × `v` is the face's outward normal: +X (y, z), −X (z, y),
    /// +Y (z, x), −Y (x, z), +Z (x, y), −Z (y, x); cells count from the cuboid's minimum corner.
    #[must_use]
    pub const fn grid(self, [x, y, z]: [u8; 3]) -> (u8, u8) {
        match self {
            Self::PosX => (y, z),
            Self::NegX => (z, y),
            Self::PosY => (z, x),
            Self::NegY => (x, z),
            Self::PosZ => (x, y),
            Self::NegZ => (y, x),
        }
    }

    const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// The faces of a part type that carry sockets.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Faces(u8);

impl Faces {
    pub const NONE: Self = Self(0);
    pub const ALL: Self = Self(0b11_1111);
    /// Only the face opposite the mount (a joint's moving side, a mount rail's hardpoints).
    pub const TOP: Self = Self(Face::PosZ.bit());
    /// Every face but the mount face, which rests on the parent (an adapter's five).
    pub const EXPOSED: Self = Self(Self::ALL.0 & !Face::NegZ.bit());

    #[must_use]
    pub const fn contains(self, face: Face) -> bool {
        self.0 & face.bit() != 0
    }
}

/// A chassis' native power (D2.i123.3, shooter#130): what its locomotion runs on and what its
/// root stores by itself. The root chassis' is the robot's ([`crate::energy::Pool::power`]).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum Power {
    /// Batteries and electric motors: the root stores [`ROOT_CAPACITY`] electricity, the
    /// locomotion draws electricity, and its generators convert fuel at the electric rate.
    #[default]
    Electric,
    /// Fuel tanks and an engine: the root stores nothing by itself, the locomotion burns fuel
    /// through a connected engine ([`Kind::Engine`]), and its generators convert fuel at the
    /// slower combustion rate ([`crate::energy::COMBUSTION_ELECTRICITY_PER_FUEL`]).
    Combustion,
}

impl Power {
    /// Its name in feedback.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Electric => "electric",
            Self::Combustion => "combustion",
        }
    }
}

/// What a part type is.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Kind {
    /// A cuboid chassis section of a native power; a build's root is one, and the root is the
    /// robot's vital part, its baseline storage and its powertrain (D2.i89.1, D2.i123.3).
    Chassis(Power),
    /// A structural beam extending the tree: sockets on every face.
    Beam,
    /// A mounting rail (shooter#126, D2.i123.11): a flat strip lying on its parent's face whose
    /// top carries a row of hardpoints, one a cell, so several weapons or modules ride on one
    /// support. Not the rail gun ([`Weapon::RailGun`]).
    Rail,
    /// An adapter (shooter#126, D2.i123.11): one cell exposing a socket on each of its five free
    /// faces, so what is mounted on it faces up, forward, back or to either side of the face it
    /// sits on.
    Adapter,
    /// A movable joint: its base is rigid with its parent, its top face and what is mounted
    /// there turn about one axis ([`crate::mechanics`]).
    Joint(Joint),
    /// A battery: stored electricity only (D2.i70.3).
    Battery,
    /// A fuel tank: stored fuel only (D2.i123.3, shooter#128).
    FuelTank,
    /// A generator (D2.i123.1, shooter#128): burns fuel from the tanks and makes electricity,
    /// at most its [`PartType::burn`] a second and only while there is room to store it.
    Generator,
    /// A combustion engine (D2.i123.3, shooter#130): while one is connected, a combustion
    /// chassis' locomotion burns fuel from the tanks for its work. It drives nothing on an
    /// electric chassis.
    Engine,
    Sensor,
    /// A repair module (D2.i70.9): when the player activates it, it restores a damaged part
    /// still connected within its radius of where it is mounted ([`crate::repair`]).
    Repair,
    /// A demolition charge (shooter#182): while connected it adds its [`PartType::blast`] to the
    /// robot's self-destruct blast ([`crate::destruct`]). Optional: a robot self-destructs
    /// without one, and a lost one adds nothing.
    Demolition,
    /// An ammunition rack or box (shooter#185): stores its [`PartType::magazine`] and nothing else.
    Ammo,
    /// Legs, wheels or tracks: optional (D2.i70.1), driven as they are mounted
    /// ([`crate::mechanics`]).
    Locomotion(Locomotion),
    Armor,
    /// A weapon module: one of the shipped weapons as a mountable part (D2.i46.8).
    Weapon(Weapon),
}

/// A movable joint part.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Joint {
    /// A servo about the part's own X axis (across its top face), within a quarter turn either
    /// way.
    Hinge,
    /// A continuous rotary motor about the part's own Z axis (its mount normal): a turret ring.
    Rotor,
}

/// A locomotion part.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Locomotion {
    /// One self-contained leg module: a hip and a knee it drives itself.
    Leg,
    /// A wheel turning about its mount normal.
    Wheel,
    /// A track: road wheels along its length turning about its mount normal.
    Track,
}

/// What a motorised part can do (zero for the rest): the most torque each of its motors gives
/// (N·m), the fastest it turns (tenths of a radian a second) and the electricity it draws a
/// second at full work ([`crate::energy`]; less for lighter work and nothing at rest,
/// [`crate::mechanics::draw`], shooter#128). Provisional (Q2.i70.1).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct Drive {
    pub torque: u16,
    pub rate: u16,
    pub draw: u16,
}

impl Drive {
    pub const NONE: Self = Self {
        torque: 0,
        rate: 0,
        draw: 0,
    };
}

/// A part type's stable code in the catalog (on the wire).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, PartialOrd, Ord)]
pub struct PartTypeId(pub u8);

/// A part's stable ID within its build.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, PartialOrd, Ord)]
pub struct PartId(pub u8);

/// A socket's stable index on its part ([`PartType::socket`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, PartialOrd, Ord)]
pub struct SocketId(pub u8);

/// Where a socket is on its part: a face and a cell of that face's grid ([`Face::grid`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Site {
    pub face: Face,
    pub u: u8,
    pub v: u8,
}

/// A catalog part type. Masses are kilograms and energy whole energy units
/// ([`crate::energy`]); all values are provisional (Q2.i70.1, Q2.i70.2).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PartType {
    pub id: PartTypeId,
    /// Its stable data ID, shared with the robot or weapon kit's part ID.
    pub key: &'static str,
    /// Its name in the builder and the HUD.
    pub label: &'static str,
    pub kind: Kind,
    /// Its cuboid in cells (x, y, z of its own frame; its base is x × y).
    pub cells: [u8; 3],
    /// The first and last of its cells along its y that stand on the face it is mounted on, the
    /// socket under the first (shooter#247): `[0, 0]`, its first cell, for every part but the
    /// bazooka, which is held at its two middle cells and overhangs a cell either way.
    pub seat: [u8; 2],
    /// The faces with sockets.
    pub sockets: Faces,
    pub mass: u16,
    /// Electricity it stores (batteries; the root chassis' baseline is [`ROOT_CAPACITY`]).
    pub capacity: u16,
    /// Fuel it stores (fuel tanks).
    pub fuel: u16,
    /// Fuel it burns a second at most, making [`crate::energy::ELECTRICITY_PER_FUEL`] times as
    /// much electricity (generators).
    pub burn: u16,
    /// Blast damage it adds to its robot's self-destruct while connected (demolition charges,
    /// [`crate::destruct`]).
    pub blast: u16,
    /// The ammunition it stores while connected (shooter#185, [`crate::ammo`]).
    pub magazine: Option<Magazine>,
    /// The ammunition a shot of this weapon takes, one round a shot (shooter#185).
    pub feeds: Option<Ammo>,
    /// Its component health ([`crate::damage`]): it works fully until this reaches zero, then
    /// it is destroyed.
    pub health: u16,
    pub points: u16,
    /// Its motors (joints and locomotion, [`crate::mechanics`]).
    pub drive: Drive,
    /// How it is drawn.
    pub asset: Asset,
}

impl PartType {
    /// How many sockets it has.
    #[must_use]
    pub const fn socket_count(&self) -> u16 {
        let mut count = 0;
        let mut index = 0;
        while index < Face::ALL.len() {
            let face = Face::ALL[index];
            if self.sockets.contains(face) {
                let (u, v) = face.grid(self.cells);
                count += u as u16 * v as u16;
            }
            index += 1;
        }
        count
    }

    /// The socket at cell `(u, v)` of `face`, if the face has sockets and the cell exists.
    #[must_use]
    pub const fn socket(&self, face: Face, u: u8, v: u8) -> Option<SocketId> {
        if !self.sockets.contains(face) {
            return None;
        }
        let (width, height) = face.grid(self.cells);
        if u >= width || v >= height {
            return None;
        }
        let mut base: u16 = 0;
        let mut index = 0;
        while index < Face::ALL.len() {
            let earlier = Face::ALL[index];
            if earlier as u8 == face as u8 {
                break;
            }
            if self.sockets.contains(earlier) {
                let (eu, ev) = earlier.grid(self.cells);
                base += eu as u16 * ev as u16;
            }
            index += 1;
        }
        let socket = base + v as u16 * width as u16 + u as u16;
        if socket > u8::MAX as u16 {
            return None;
        }
        Some(SocketId(socket as u8))
    }

    /// Where `socket` is, if it has it.
    #[must_use]
    pub fn site(&self, socket: SocketId) -> Option<Site> {
        let mut rest = u16::from(socket.0);
        for face in Face::ALL {
            if !self.sockets.contains(face) {
                continue;
            }
            let (width, height) = face.grid(self.cells);
            let count = u16::from(width) * u16::from(height);
            if rest < count {
                let width = u16::from(width);
                return Some(Site {
                    face,
                    u: u8::try_from(rest % width).ok()?,
                    v: u8::try_from(rest / width).ok()?,
                });
            }
            rest -= count;
        }
        None
    }
}

/// A weapon modification's stable code in the catalog (on the wire).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, PartialOrd, Ord)]
pub struct ModId(pub u8);

impl ModId {
    /// Digital sights use the weapon's mod slot but have no external kit mesh.
    #[must_use]
    pub const fn optic(self) -> bool {
        matches!(self, REFLEX | SURVEY)
    }
}

/// How a mod changes its weapon's fire, in percent of the shipped weapon's values (100 changes
/// nothing). Damage and range round down (to at least 1), refire and energy round up; a
/// continuous weapon keeps firing every tick.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Tuning {
    pub damage_percent: u16,
    pub refire_percent: u16,
    pub range_percent: u16,
    /// What one activation (a shot, a swing, a hook, a continuous weapon's tick) costs from the
    /// shared energy pool.
    pub energy_percent: u16,
}

impl Tuning {
    /// The shipped weapon, unchanged.
    pub const BASE: Self = Self {
        damage_percent: 100,
        refire_percent: 100,
        range_percent: 100,
        energy_percent: 100,
    };

    /// The energy (milli-units, [`crate::energy`]) one activation of `weapon` costs.
    #[must_use]
    pub fn energy(self, weapon: Weapon) -> u32 {
        (weapon.energy() * u32::from(self.energy_percent)).div_ceil(100)
    }

    /// Ticks between two of `weapon`'s shots.
    #[must_use]
    pub fn refire_ticks(self, weapon: Weapon) -> u32 {
        let base = weapon.refire_ticks();
        if base <= 1 {
            return base;
        }
        (base * u32::from(self.refire_percent)).div_ceil(100).max(1)
    }

    /// How `weapon`'s shot reaches its target, tuned.
    #[must_use]
    pub fn delivery(self, weapon: Weapon) -> Delivery {
        let scale = |value: i32, percent: u16| (value * i32::from(percent) / 100).max(1);
        match weapon.delivery() {
            Delivery::Hitscan {
                damage,
                range_units,
            } => Delivery::Hitscan {
                damage: scale(damage, self.damage_percent),
                range_units: scale(range_units, self.range_percent),
            },
            Delivery::Bullet {
                damage,
                range_units,
            } => Delivery::Bullet {
                damage: scale(damage, self.damage_percent),
                range_units: scale(range_units, self.range_percent),
            },
            Delivery::Pellets { damage } => Delivery::Pellets {
                damage: scale(damage, self.damage_percent),
            },
            Delivery::Flame { damage } => Delivery::Flame {
                damage: scale(damage, self.damage_percent),
            },
            other => other,
        }
    }
}

/// A weapon modification (D2.i46.8): what it costs a build, which weapons it fits and how it
/// changes their fire. Masses are kilograms.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Mod {
    pub id: ModId,
    /// Its stable data ID.
    pub key: &'static str,
    /// The weapons it fits.
    pub fits: &'static [Weapon],
    /// It makes its weapon a heavy module: a footprint at least two cells long.
    pub heavy: bool,
    pub mass: u16,
    pub points: u16,
    pub tuning: Tuning,
}

/// The part types and weapon mods builds are made of, and the build-point budget.
#[derive(Clone, Copy, Debug)]
pub struct Catalog {
    pub parts: &'static [PartType],
    pub mods: &'static [Mod],
    pub build_points: u16,
}

/// A physical ammunition type (shooter#185): what the weapons that need ammunition fire and
/// what magazines hold. Provisional categories (Q2.i123.2).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, PartialOrd, Ord)]
pub enum Ammo {
    /// The shotgun's.
    Shells,
    /// The rocket launcher's.
    Rockets,
    /// The rifle's.
    Bullets,
}

impl Ammo {
    pub const ALL: [Self; 3] = [Self::Shells, Self::Rockets, Self::Bullets];

    /// Its index in [`Ammo::ALL`] (and in a robot's rounds).
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Its name in feedback.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Shells => "shells",
            Self::Rockets => "rockets",
            Self::Bullets => "bullets",
        }
    }
}

/// The ammunition a part stores while it is connected ([`crate::ammo`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Magazine {
    pub ammo: Ammo,
    pub capacity: u16,
}

/// How a part is drawn (shooter#181): the kit entry whose model draws it and how that model is
/// fitted to the part's cuboid. Most parts are drawn with their own model; a part the kits have
/// no model for yet names the nearest part that has one. The kits (asset-tooling) own the
/// geometry; the catalog only says which entry.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Asset {
    /// The kit entry key, a catalog part's key drawn with its own model.
    pub key: &'static str,
    pub fit: Fit,
}

/// How a stand-in model is fitted to a part's cuboid.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Fit {
    /// As it is: the model is the part's own, or one of the same cuboid.
    Own,
    /// At half its length (y): the battery as a one-cell part.
    HalfLength,
    /// Turned to lie along the part's x (its z laid forward): the small chassis as the flat one.
    LyingForward,
    /// Twice as far out of its socket (z): the energy blade as the sword.
    DoubleLength,
}

/// A part's orientation on its socket: binary angles (65 536 a turn), yaw about the socket's
/// outward normal, then pitch, then roll (intrinsic Z-Y-X), always in canonical form
/// ([`Orientation::canonical`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, PartialOrd, Ord)]
pub struct Orientation {
    pub yaw: u16,
    /// Within a quarter turn either way.
    pub pitch: i16,
    /// Zero when the pitch is a whole quarter turn.
    pub roll: u16,
}

impl Orientation {
    pub const IDENTITY: Self = Self {
        yaw: 0,
        pitch: 0,
        roll: 0,
    };
    pub const QUARTER: u16 = 16_384;
    const HALF: u16 = 2 * Self::QUARTER;

    /// The one canonical representation of the rotation `yaw`, `pitch`, `roll` (any binary
    /// angles): a pitch past a quarter turn becomes its supplement with yaw and roll turned half
    /// way (the same rotation), and at a pitch of exactly a quarter turn, where yaw and roll turn
    /// about the same axis, the roll folds into the yaw. Exact integer arithmetic.
    #[must_use]
    pub const fn canonical(yaw: u16, pitch: u16, roll: u16) -> Self {
        let (mut yaw, pitch, mut roll) = if pitch <= Self::QUARTER || pitch >= 3 * Self::QUARTER {
            (yaw, pitch, roll)
        } else {
            (
                yaw.wrapping_add(Self::HALF),
                Self::HALF.wrapping_sub(pitch),
                roll.wrapping_add(Self::HALF),
            )
        };
        #[allow(clippy::cast_possible_wrap)]
        let pitch = pitch as i16;
        if pitch == Self::QUARTER as i16 {
            yaw = yaw.wrapping_sub(roll);
            roll = 0;
        } else if pitch == -(Self::QUARTER as i16) {
            yaw = yaw.wrapping_add(roll);
            roll = 0;
        }
        Self { yaw, pitch, roll }
    }

    /// The yaw's nearest quarter turn (0 to 3; a tie turns further).
    #[must_use]
    pub const fn quarter_turns(self) -> u8 {
        (self.yaw.wrapping_add(Self::QUARTER / 2) / Self::QUARTER) as u8
    }

    /// Its raw `(yaw, pitch, roll)` codes.
    #[must_use]
    pub const fn raw(self) -> (u16, u16, u16) {
        #[allow(clippy::cast_sign_loss)]
        (self.yaw, self.pitch as u16, self.roll)
    }
}

/// Where a part attaches: a socket of its parent, and how it is turned there.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Mount {
    pub parent: PartId,
    pub socket: SocketId,
    pub orientation: Orientation,
}

/// One part of a validated build.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Part {
    pub id: PartId,
    pub kind: PartTypeId,
    /// `None` for the root.
    pub mount: Option<Mount>,
    /// The mod on it (weapon parts only).
    pub modification: Option<ModId>,
}

impl Part {
    const EMPTY: Self = Self {
        id: PartId(0),
        kind: PartTypeId(0),
        mount: None,
        modification: None,
    };

    const fn root(id: u8, kind: &PartType) -> Self {
        Self {
            id: PartId(id),
            kind: kind.id,
            mount: None,
            modification: None,
        }
    }

    /// `kind` on `parent` (of type `on`) at cell `(u, v)` of its `face`, unturned; a blueprint
    /// naming a socket `on` lacks fails to compile with `missing` (its blueprint, part and socket).
    #[allow(clippy::too_many_arguments)]
    const fn at(
        id: u8,
        kind: &PartType,
        parent: u8,
        on: &PartType,
        face: Face,
        u: u8,
        v: u8,
        missing: &'static str,
    ) -> Self {
        let Some(socket) = on.socket(face, u, v) else {
            panic!("{}", missing);
        };
        Self {
            id: PartId(id),
            kind: kind.id,
            mount: Some(Mount {
                parent: PartId(parent),
                socket,
                orientation: Orientation::IDENTITY,
            }),
            modification: None,
        }
    }

    /// Turned `yaw`, `pitch` and `roll` binary angles on its socket ([`Orientation::canonical`]).
    const fn turned(self, yaw: u16, pitch: u16, roll: u16) -> Self {
        let Some(mount) = self.mount else {
            panic!("the root is not turned");
        };
        Self {
            mount: Some(Mount {
                orientation: Orientation::canonical(yaw, pitch, roll),
                ..mount
            }),
            ..self
        }
    }

    const fn with(self, modification: ModId) -> Self {
        Self {
            modification: Some(modification),
            ..self
        }
    }
}

/// Untrusted raw data for one part, as it arrived.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct RawPart {
    pub id: u8,
    pub kind: u8,
    pub mount: Option<RawMount>,
    pub modification: Option<u8>,
}

/// Untrusted raw data for a mount: any parent and socket code, any angles.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct RawMount {
    pub parent: u8,
    pub socket: u8,
    pub yaw: u16,
    pub pitch: u16,
    pub roll: u16,
}

/// Untrusted build data as it arrived, parts in any order. Only [`Catalog::validate`] turns it
/// into an [`Assembly`].
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Candidate {
    pub parts: Vec<RawPart>,
    /// The root's turn as raw `(yaw, pitch, roll)` angles ([`Assembly::root_turn`]).
    pub root_turn: (u16, u16, u16),
}

impl Candidate {
    /// `parts` on an unturned root.
    #[must_use]
    pub const fn of(parts: Vec<RawPart>) -> Self {
        Self {
            parts,
            root_turn: (0, 0, 0),
        }
    }
}

/// A validated robot build: its parts in [`PartId`] order and its root's turn. At most
/// [`MAX_PARTS`] parts, held inline so a build copies like the rest of a fighter's state.
#[derive(Clone, Copy, Eq, PartialEq, Hash)]
pub struct Assembly {
    parts: [Part; MAX_PARTS],
    len: u8,
    root_turn: Orientation,
}

impl fmt::Debug for Assembly {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.root_turn == Orientation::IDENTITY {
            formatter.debug_list().entries(self.parts()).finish()
        } else {
            formatter
                .debug_struct("Assembly")
                .field("root_turn", &self.root_turn)
                .field("parts", &self.parts())
                .finish()
        }
    }
}

/// `parts` (in ID order, at most [`MAX_PARTS`]) as an assembly: the named loadouts (valid in
/// [`BETA`], tested) and candidates before their rules are checked.
const fn authored(parts: &[Part]) -> Assembly {
    assert!(parts.len() <= MAX_PARTS, "too many parts");
    let mut assembly = Assembly {
        parts: [Part::EMPTY; MAX_PARTS],
        len: parts.len() as u8,
        root_turn: Orientation::IDENTITY,
    };
    let mut index = 0;
    while index < parts.len() {
        assembly.parts[index] = parts[index];
        index += 1;
    }
    assembly
}

/// A blueprint of `content/blueprints.json`: a named build, either a preset a person picks
/// from ([`LOADOUTS`]) or a fixture for scenarios and tests. Every one is a valid build of
/// [`BETA`] (tested); one marked `over_budget` is valid but for its build points, so it is never
/// a player's.
#[derive(Clone, Copy, Debug)]
pub struct Blueprint {
    pub name: &'static str,
    pub build: Assembly,
    pub preset: bool,
    pub over_budget: bool,
}

// The catalog's part types and mods ([`parts`], [`BETA`]) and the blueprints ([`LOADOUTS`],
// [`BLUEPRINTS`] and a constant each), generated from `content/` by `build.rs` (shooter#181).
include!(concat!(env!("OUT_DIR"), "/catalog.rs"));

/// The blueprint called `name` in [`BLUEPRINTS`] (any case): a preset of [`LOADOUTS`] or a
/// fixture (`--loadout`, `?loadout=` and the tests name either; shooter#183 made the former
/// presets fixtures).
#[must_use]
pub fn loadout(name: &str) -> Option<Assembly> {
    if name.trim().eq_ignore_ascii_case("twin-rifle") {
        return Some(TWIN_SMG);
    }
    BLUEPRINTS
        .iter()
        .find(|blueprint| blueprint.name.eq_ignore_ascii_case(name.trim()))
        .map(|blueprint| blueprint.build)
}

/// The rules for a build during a match: [`BETA`]'s without its build points. The points bound
/// only the robot a person starts with, so a live robot mounts whatever its sockets and the part
/// ceiling take ([`crate::salvage`]).
pub const FIELD: Catalog = Catalog {
    build_points: u16::MAX,
    ..BETA
};

/// The first Workshop preset starts new players. Unconfigured simulation slots and
/// scripted matches retain the fixed-mount standard build.
pub const STARTER: Assembly = LOADOUTS[0].1;

impl Default for Assembly {
    fn default() -> Self {
        STANDARD
    }
}

impl Assembly {
    /// The root chassis' turn in the robot's frame (see the module's notes): identity for an
    /// upright root.
    #[must_use]
    pub const fn root_turn(&self) -> Orientation {
        self.root_turn
    }

    /// This build with its root turned `yaw`, `pitch` and `roll` binary angles
    /// ([`Orientation::canonical`]): the blueprints' form of a turned root.
    const fn root_turned(self, yaw: u16, pitch: u16, roll: u16) -> Self {
        Self {
            root_turn: Orientation::canonical(yaw, pitch, roll),
            ..self
        }
    }

    /// Its parts, in ID order.
    #[must_use]
    pub fn parts(&self) -> &[Part] {
        &self.parts[..usize::from(self.len)]
    }

    #[must_use]
    pub fn part(&self, id: PartId) -> Option<&Part> {
        self.parts().iter().find(|part| part.id == id)
    }

    /// The parts mounted on `id`, in ID order.
    pub fn children(&self, id: PartId) -> impl Iterator<Item = &Part> + '_ {
        self.parts()
            .iter()
            .filter(move |part| part.mount.is_some_and(|mount| mount.parent == id))
    }

    /// The folded arm's first hinge runs across its rotor. Its rear bearing
    /// needs clearance as soon as the hinge is installed, even with no gun.
    #[must_use]
    pub fn folded_hinge(&self, rotor: PartId) -> Option<PartId> {
        if self.part(rotor)?.kind != parts::ROTOR.id {
            return None;
        }
        let top = parts::ROTOR.socket(Face::PosZ, 0, 0)?;
        self.children(rotor).find_map(|hinge| {
            let mount = hinge.mount?;
            (hinge.kind == parts::HINGE.id
                && mount.socket == top
                && mount.orientation == Orientation::canonical(Orientation::QUARTER, 0, 0))
            .then_some(hinge.id)
        })
    }

    /// Its canonical raw form (what the wire carries).
    #[must_use]
    pub fn candidate(&self) -> Candidate {
        Candidate {
            parts: self
                .parts()
                .iter()
                .map(|part| RawPart {
                    id: part.id.0,
                    kind: part.kind.0,
                    mount: part.mount.map(|mount| {
                        let (yaw, pitch, roll) = mount.orientation.raw();
                        RawMount {
                            parent: mount.parent.0,
                            socket: mount.socket.0,
                            yaw,
                            pitch,
                            roll,
                        }
                    }),
                    modification: part.modification.map(|id| id.0),
                })
                .collect(),
            root_turn: self.root_turn.raw(),
        }
    }
}

/// A build's totals against its limits.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Budget {
    pub parts: u32,
    /// Total mass in kg. Load affects handling but does not disqualify a build.
    pub mass: u32,
    /// The electricity storage (whole units): the root chassis' and every battery's.
    pub capacity: u32,
    /// The fuel storage (whole units): every fuel tank's.
    pub fuel: u32,
    /// The fuel the generators burn a second at most (whole units).
    pub burn: u32,
    /// The root chassis' native power (electric when there is no chassis root).
    pub power: Power,
    /// Legs supporting the intact build at full speed.
    pub legs: u8,
    /// How many engines it mounts.
    pub engines: u32,
    pub points: u32,
    pub build_points: u32,
}

/// What a build's powertrain can supply, part by part (D2.i123.3, shooter#130): advisory
/// feedback for the builder, never a validation rule. A build that lacks a supply is still valid
/// (hybrids, stationary and odd builds are allowed); the consumers that need it simply cannot
/// work until it has one ([`crate::energy`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Notice {
    /// The locomotion needs electricity and nothing stores any.
    DriveNoElectricity,
    /// A combustion chassis' locomotion needs an engine.
    DriveNoEngine,
    /// A combustion chassis' locomotion needs a fuel tank.
    DriveNoFuel,
    /// An electrical consumer (a gun but the flamethrower, the blade, the grapple, a joint, a
    /// repair module) and no electricity storage: a combustion chassis needs a battery.
    NoElectricity(PartId),
    /// It has electrical consumers and nothing recharges the electricity: no generator, or no
    /// fuel for one.
    NoRecharge,
    /// A fuel consumer (the flamethrower) and no fuel tank.
    NoFuel(PartId),
}

impl fmt::Display for Notice {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DriveNoElectricity => formatter.write_str("drive: needs a battery"),
            Self::DriveNoEngine => formatter.write_str("drive: combustion needs an engine"),
            Self::DriveNoFuel => formatter.write_str("drive: engine needs a fuel tank"),
            Self::NoElectricity(id) => {
                write!(formatter, "part {} needs a battery", id.0)
            }
            Self::NoRecharge => {
                formatter.write_str("electricity: no recharge without a generator and fuel")
            }
            Self::NoFuel(id) => write!(formatter, "part {} needs a fuel tank", id.0),
        }
    }
}

/// Why a candidate is not a valid build.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AssemblyError {
    /// More parts than [`MAX_PARTS`].
    TooManyParts(usize),
    UnknownPart(u8),
    UnknownMod(u8),
    /// The same part ID twice (a part with two parents is one).
    DuplicateId(PartId),
    /// No part without a parent.
    NoRoot,
    /// Two parts without a parent.
    MultipleRoots(PartId, PartId),
    /// The root is not a chassis section.
    RootNotChassis(PartId),
    /// The part's parent is not in the build.
    UnknownParent(PartId),
    /// The part's parent has no such socket.
    NoSocket(PartId),
    /// The part sits on its parent's mount face, which rests on the parent's own parent.
    InteriorSocket(PartId),
    /// The part's parents never reach the root: they loop.
    Cycle(PartId),
    /// The second part's footprint covers a cell the first's holds.
    Overlap(PartId, PartId),
    /// A folded arm needs a supported socket behind its turntable.
    ArmSeat(PartId),
    /// A part obstructs a folded arm.
    ArmClearance(PartId),
    /// The part's seat is not all on its parent's face (shooter#247: the bazooka stands on its two
    /// middle cells; its ends may overhang).
    Unseated(PartId),
    /// A mod on a part that is not a weapon.
    NotAWeapon(PartId),
    /// The mod does not fit the weapon.
    DoesNotFit(ModId, Weapon),
    OverBudget {
        points: u32,
        build_points: u32,
    },
}

impl fmt::Display for AssemblyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyParts(parts) => {
                write!(formatter, "{parts} parts, at most {MAX_PARTS}")
            }
            Self::UnknownPart(code) => write!(formatter, "unknown part type {code}"),
            Self::UnknownMod(code) => write!(formatter, "unknown weapon mod {code}"),
            Self::DuplicateId(id) => write!(formatter, "part {} appears twice", id.0),
            Self::NoRoot => formatter.write_str("no root part"),
            Self::MultipleRoots(first, second) => {
                write!(
                    formatter,
                    "parts {} and {} are both roots",
                    first.0, second.0
                )
            }
            Self::RootNotChassis(id) => write!(formatter, "root part {} is no chassis", id.0),
            Self::UnknownParent(id) => write!(formatter, "part {}'s parent is missing", id.0),
            Self::NoSocket(id) => {
                write!(formatter, "part {}'s parent has no such socket", id.0)
            }
            Self::InteriorSocket(id) => {
                write!(formatter, "part {} sits on an interior socket", id.0)
            }
            Self::Cycle(id) => write!(formatter, "part {} is not connected to the root", id.0),
            Self::ArmSeat(_) => formatter
                .write_str("Turn the arm flat along two slots, with the reload port behind it"),
            Self::ArmClearance(id) => write!(formatter, "part {} blocks the arm bearing", id.0),
            Self::Overlap(first, second) => {
                write!(formatter, "parts {} and {} overlap", first.0, second.0)
            }
            Self::Unseated(id) => {
                write!(
                    formatter,
                    "part {} does not stand on its parent's face",
                    id.0
                )
            }
            Self::NotAWeapon(id) => write!(formatter, "a mod on part {}, no weapon", id.0),
            Self::DoesNotFit(id, weapon) => {
                write!(formatter, "mod {} does not fit {weapon:?}", id.0)
            }
            Self::OverBudget {
                points,
                build_points,
            } => write!(
                formatter,
                "costs {points} build points, the budget is {build_points}"
            ),
        }
    }
}

impl std::error::Error for AssemblyError {}

/// The electricity storage (whole units) `part`, of type `kind`, gives its robot's pool: its
/// type's, and the baseline too if it is an electric root chassis (D2.i89.1; a combustion root
/// stores nothing by itself, D2.i123.3).
#[must_use]
pub fn capacity(part: &Part, kind: &PartType) -> u16 {
    if part.mount.is_none() && kind.kind == Kind::Chassis(Power::Electric) {
        kind.capacity + ROOT_CAPACITY
    } else {
        kind.capacity
    }
}

/// A part's shadow must reach more than this far (mm) into a cell of its parent's face to
/// reserve it (shooter#124): a part turned a few degrees does not block its neighbours over a
/// sliver, and fixed-point rounding never claims a cell a quarter-turned part only touches.
pub const SHADOW_MARGIN_MM: u32 = 10;

/// A rotation in exact Q16 fixed point ([`crate::trig::TRIG_ONE`] is 1): the images of the
/// part's x, y and z in its socket's frame (`u`, `v`, the outward normal).
type Turn = [[i64; 3]; 3];

/// `angle` binary angles about `axis` (0 x, 1 y, 2 z), as [`crate::mechanics`] turns parts.
const fn about(axis: usize, angle: u16) -> Turn {
    let (s, c) = (
        crate::trig::sin(angle) as i64,
        crate::trig::cos(angle) as i64,
    );
    let one = crate::trig::TRIG_ONE as i64;
    match axis {
        0 => [[one, 0, 0], [0, c, s], [0, -s, c]],
        1 => [[c, 0, -s], [0, one, 0], [s, 0, c]],
        _ => [[c, s, 0], [-s, c, 0], [0, 0, one]],
    }
}

/// `inner` then `outer`, rounded back to Q16.
fn compose(outer: Turn, inner: Turn) -> Turn {
    inner.map(|column| {
        [0, 1, 2].map(|row| {
            let sum: i64 = (0..3).map(|k| outer[k][row] * column[k]).sum();
            (sum + (1 << 15)) >> 16
        })
    })
}

/// How `orientation` turns a part in its socket's frame: yaw, then pitch, then roll.
fn turn_of(orientation: Orientation) -> Turn {
    let (yaw, pitch, roll) = orientation.raw();
    compose(compose(about(2, yaw), about(1, pitch)), about(0, roll))
}

fn arm_cells(site: Site, base: &PartType, orientation: Orientation) -> Vec<(u8, u8)> {
    let turn = compose(turn_of(orientation), about(2, Orientation::QUARTER));
    shadow(
        [1, 2, 1],
        0,
        turn,
        (site.u, site.v),
        site.face.grid(base.cells),
    )
}

/// The cells of a face of `grid` a part of `cells` mounted on its cell `(u, v)` and turned `turn`
/// reserves: those its shadow on the face (the turned cuboid projected along the normal) reaches
/// more than [`SHADOW_MARGIN_MM`] into, in socket order. The part turns about the centre of its
/// first cell (along y its cell `seat`, shooter#247), which stands on the socket cell (as
/// [`crate::mechanics`] places it; lifting it
/// onto the face does not move its shadow), so a part turned only by quarter turns reserves
/// exactly the cells it covers, and a pitched or rolled part reserves what it lies over. Cells
/// past the face's edge overhang and reserve nothing. Exact integer arithmetic: a separating-axis
/// test of each cell, shrunk by the margin, against the shadow (the sum of the cuboid's three
/// projected edges).
fn shadow(
    cells: [u8; 3],
    seat: u8,
    turn: Turn,
    (u, v): (u8, u8),
    (columns, rows): (u8, u8),
) -> Vec<(u8, u8)> {
    let one = i64::from(crate::trig::TRIG_ONE);
    let cell = i64::from(CELL_MM);
    let size = cells.map(|count| i64::from(count) * cell);
    // The cell standing on the socket cell: its first, or along y its seat's first (shooter#247).
    let standing = [0, i64::from(seat) * cell, 0];
    // The projected edges and the shadow's centre from the socket cell's centre (Q16 mm).
    let edges: [[i64; 2]; 3] = [0, 1, 2].map(|k| [turn[k][0] * size[k], turn[k][1] * size[k]]);
    let centre: [i64; 2] = [0, 1].map(|row| {
        (0..3)
            .map(|k| turn[k][row] * (size[k] / 2 - cell / 2 - standing[k]))
            .sum()
    });
    let inner = (cell / 2 - i64::from(SHADOW_MARGIN_MM)) * one;
    let mut axes = vec![[one, 0], [0, one]];
    axes.extend(
        edges
            .iter()
            .filter(|edge| **edge != [0, 0])
            .map(|&[x, y]| [-y, x]),
    );
    let dot = |a: [i64; 2], b: [i64; 2]| a[0] * b[0] + a[1] * b[1];
    let mut reserved = Vec::new();
    for cell_v in 0..rows {
        for cell_u in 0..columns {
            let offset = [
                centre[0] - (i64::from(cell_u) - i64::from(u)) * cell * one,
                centre[1] - (i64::from(cell_v) - i64::from(v)) * cell * one,
            ];
            let apart = axes.iter().any(|&axis| {
                let reach: i64 = edges.iter().map(|&edge| dot(edge, axis).abs()).sum();
                2 * dot(offset, axis).abs() >= reach + 2 * inner * (axis[0].abs() + axis[1].abs())
            });
            if !apart {
                reserved.push((cell_u, cell_v));
            }
        }
    }
    reserved
}

impl Catalog {
    #[must_use]
    pub fn part_type(&self, id: PartTypeId) -> Option<&PartType> {
        self.parts.iter().find(|part| part.id == id)
    }

    #[must_use]
    pub fn modification(&self, id: ModId) -> Option<&Mod> {
        self.mods.iter().find(|modification| modification.id == id)
    }

    /// The weapon `part` is, if it is one.
    #[must_use]
    pub fn weapon(&self, part: &Part) -> Option<Weapon> {
        match self.part_type(part.kind)?.kind {
            Kind::Weapon(weapon) => Some(weapon),
            _ => None,
        }
    }

    /// The weapons mounted in `build`, every copy its own instance, in part ID order.
    pub fn weapons<'a>(&'a self, build: &'a Assembly) -> impl Iterator<Item = Instance> + 'a {
        build.parts().iter().filter_map(|part| {
            Some(Instance {
                part: part.id,
                weapon: self.weapon(part)?,
            })
        })
    }

    /// The first copy of `weapon` mounted in `build` (the lowest part ID), if any.
    #[must_use]
    pub fn first(&self, build: &Assembly, weapon: Weapon) -> Option<Instance> {
        self.weapons(build)
            .find(|instance| instance.weapon == weapon)
    }

    /// The weapon mounted as part `part` of `build`, if it is one.
    #[must_use]
    pub fn instance(&self, build: &Assembly, part: PartId) -> Option<Instance> {
        let weapon = self.weapon(build.part(part)?)?;
        Some(Instance { part, weapon })
    }

    /// Which copy `instance` is of its weapon in `build`, and how many copies `build` mounts
    /// (lost ones too, so the numbers stay put): `(1, 1)` for a weapon mounted once, `(2, 4)`
    /// for the second of four rocket launchers by part ID. `None` if it is no weapon of the
    /// build.
    #[must_use]
    pub fn copy(&self, build: &Assembly, instance: Instance) -> Option<(u8, u8)> {
        let copies = || {
            self.weapons(build)
                .filter(move |other| other.weapon == instance.weapon)
        };
        let index = copies().position(|other| other == instance)?;
        let count = copies().count();
        Some((
            u8::try_from(index + 1).unwrap_or(u8::MAX),
            u8::try_from(count).unwrap_or(u8::MAX),
        ))
    }

    /// The mod on part `part` of `build`, if any.
    #[must_use]
    pub fn mod_at(&self, build: &Assembly, part: PartId) -> Option<ModId> {
        build.part(part).and_then(|part| part.modification)
    }

    /// The mods in `build` with the weapon each is on, in part ID order.
    pub fn mods<'a>(
        &'a self,
        build: &'a Assembly,
    ) -> impl Iterator<Item = (PartId, Weapon, ModId)> + 'a {
        build
            .parts()
            .iter()
            .filter_map(|part| Some((part.id, self.weapon(part)?, part.modification?)))
    }

    /// How the copy `instance` fires in `build`: its mod's tuning, else the shipped weapon's.
    #[must_use]
    pub fn tuning(&self, build: &Assembly, instance: Instance) -> Tuning {
        build
            .part(instance.part)
            .filter(|part| self.weapon(part) == Some(instance.weapon))
            .and_then(|part| part.modification)
            .and_then(|id| self.modification(id))
            .map_or(Tuning::BASE, |modification| modification.tuning)
    }

    /// The cells of `site`'s face on a parent of type `parent` that a part of type `kind` with
    /// `modification`, turned `orientation` there, reserves: its shadow on the face ([`shadow`];
    /// a heavy mod makes it at least two cells long), cells past the face's edge left out. The
    /// footprint rule of [`Catalog::validate`].
    fn reserved(
        &self,
        kind: &PartType,
        modification: Option<ModId>,
        orientation: Orientation,
        site: Site,
        parent: &PartType,
    ) -> impl Iterator<Item = (u8, u8)> + use<> {
        let heavy = modification
            .and_then(|id| self.modification(id))
            .is_some_and(|modification| modification.heavy);
        let mut cells = kind.cells;
        if heavy {
            cells[1] = cells[1].max(2);
        }
        shadow(
            cells,
            kind.seat[0],
            turn_of(orientation),
            (site.u, site.v),
            site.face.grid(parent.cells),
        )
        .into_iter()
    }

    /// Whether a part of type `kind` mounted on `site` of a parent of type `parent`, turned
    /// `orientation`, has its whole seat on the face (shooter#247): every cell its seat's shadow
    /// reaches lies within the face's grid. A part seated on its first cell alone always has.
    fn seated(kind: &PartType, orientation: Orientation, site: Site, parent: &PartType) -> bool {
        let [first, last] = kind.seat;
        if first == last {
            return true;
        }
        let seat = [kind.cells[0], last - first + 1, kind.cells[2]];
        let turn = turn_of(orientation);
        let (columns, rows) = site.face.grid(parent.cells);
        // The seat's shadow on the face, and on a face wide enough to hold any of it.
        let margin = 8;
        let on = shadow(seat, 0, turn, (site.u, site.v), (columns, rows)).len();
        let whole = shadow(
            seat,
            0,
            turn,
            (site.u + margin, site.v + margin),
            (columns + 2 * margin, rows + 2 * margin),
        )
        .len();
        on == whole
    }

    /// The sockets of `parent` in `build` that a part of type `kind` with `modification`,
    /// mounted on `socket` turned `orientation`, would reserve: its footprint exactly as
    /// [`Catalog::validate`] checks it, whether or not the placement is valid (the builder's
    /// preview, shooter#124). Empty if `build` has no such parent or socket, or the part type is
    /// unknown.
    #[must_use]
    pub fn footprint(
        &self,
        build: &Assembly,
        parent: PartId,
        socket: SocketId,
        kind: PartTypeId,
        modification: Option<ModId>,
        orientation: Orientation,
    ) -> Vec<SocketId> {
        let (Some(parent), Some(kind)) = (
            build
                .part(parent)
                .and_then(|part| self.part_type(part.kind)),
            self.part_type(kind),
        ) else {
            return Vec::new();
        };
        let Some(site) = parent.site(socket) else {
            return Vec::new();
        };
        let (yaw, pitch, roll) = orientation.raw();
        self.reserved(
            kind,
            modification,
            Orientation::canonical(yaw, pitch, roll),
            site,
            parent,
        )
        .filter_map(|(u, v)| parent.socket(site.face, u, v))
        .collect()
    }

    /// Preview both the turntable and the reload port one cell along rotor-local -X.
    /// Validation requires both cells to sit flush on the face.
    #[must_use]
    pub fn arm_footprint(
        &self,
        build: &Assembly,
        parent: PartId,
        socket: SocketId,
        orientation: Orientation,
    ) -> Vec<SocketId> {
        let Some(base) = build.part(parent).and_then(|p| self.part_type(p.kind)) else {
            return Vec::new();
        };
        let Some(site) = base.site(socket) else {
            return Vec::new();
        };
        arm_cells(site, base, orientation)
            .into_iter()
            .filter_map(|(u, v)| base.socket(site.face, u, v))
            .collect()
    }

    /// The sockets of `parent` in `build` that its children's footprints reserve, each with the
    /// child holding it (children in ID order).
    #[must_use]
    pub fn claims(&self, build: &Assembly, parent: PartId) -> Vec<(SocketId, PartId)> {
        build
            .children(parent)
            .filter_map(|child| Some((child, child.mount?)))
            .flat_map(|(child, mount)| {
                let cells = if build.folded_hinge(child.id).is_some() {
                    self.arm_footprint(build, parent, mount.socket, mount.orientation)
                } else {
                    self.footprint(
                        build,
                        parent,
                        mount.socket,
                        child.kind,
                        child.modification,
                        mount.orientation,
                    )
                };
                cells.into_iter().map(move |socket| (socket, child.id))
            })
            .collect()
    }

    /// The one validation path for a build, in a fixed order so the same candidate always fails
    /// the same way: the part ceiling and known codes; unique IDs (canonical ID order); one root
    /// chassis; parents and their sockets; connection to the root; footprints; mods; then the
    /// build points.
    ///
    /// # Errors
    ///
    /// The first rule the candidate breaks.
    pub fn validate(&self, candidate: &Candidate) -> Result<Assembly, AssemblyError> {
        if candidate.parts.len() > MAX_PARTS {
            return Err(AssemblyError::TooManyParts(candidate.parts.len()));
        }
        let mut parts = Vec::with_capacity(candidate.parts.len());
        for raw in &candidate.parts {
            let kind = self
                .part_type(PartTypeId(raw.kind))
                .ok_or(AssemblyError::UnknownPart(raw.kind))?;
            let modification = match raw.modification {
                Some(code) => Some(
                    self.modification(ModId(code))
                        .ok_or(AssemblyError::UnknownMod(code))?
                        .id,
                ),
                None => None,
            };
            parts.push(Part {
                id: PartId(raw.id),
                kind: kind.id,
                mount: raw.mount.map(|mount| Mount {
                    parent: PartId(mount.parent),
                    socket: SocketId(mount.socket),
                    orientation: Orientation::canonical(mount.yaw, mount.pitch, mount.roll),
                }),
                modification,
            });
        }
        parts.sort_by_key(|part| part.id);
        if let Some(pair) = parts.windows(2).find(|pair| pair[0].id == pair[1].id) {
            return Err(AssemblyError::DuplicateId(pair[0].id));
        }
        let (yaw, pitch, roll) = candidate.root_turn;
        let assembly = authored(&parts).root_turned(yaw, pitch, roll);
        let type_of = |part: &Part| {
            self.part_type(part.kind)
                .expect("validated part types are in the catalog")
        };

        let mut roots = parts.iter().filter(|part| part.mount.is_none());
        let root = roots.next().ok_or(AssemblyError::NoRoot)?;
        if let Some(second) = roots.next() {
            return Err(AssemblyError::MultipleRoots(root.id, second.id));
        }
        if !matches!(type_of(root).kind, Kind::Chassis(_)) {
            return Err(AssemblyError::RootNotChassis(root.id));
        }

        // Each child's site on its parent.
        let mut sites = Vec::with_capacity(parts.len());
        for part in &parts {
            let Some(mount) = part.mount else {
                continue;
            };
            let parent = assembly
                .part(mount.parent)
                .ok_or(AssemblyError::UnknownParent(part.id))?;
            let site = type_of(parent)
                .site(mount.socket)
                .ok_or(AssemblyError::NoSocket(part.id))?;
            if site.face == Face::NegZ && parent.mount.is_some() {
                return Err(AssemblyError::InteriorSocket(part.id));
            }
            sites.push((part, parent, site));
        }

        // Every part reaches the root within as many steps as there are parts.
        for part in &parts {
            let mut at = part;
            let mut steps = 0;
            while let Some(mount) = at.mount {
                steps += 1;
                if steps > parts.len() || mount.parent == part.id {
                    return Err(AssemblyError::Cycle(part.id));
                }
                at = assembly.part(mount.parent).expect("parents were checked");
            }
        }

        // Footprints: every seat on its face, no cell of a face claimed twice.
        let mut claimed: Vec<(PartId, Face, (u8, u8), PartId)> = Vec::new();
        for &(part, parent, site) in &sites {
            let mount = part.mount.expect("children have mounts");
            // The articulated wrist clamps the launcher at its grip. A flat
            // chassis mount still needs support under both seat cells.
            let grip = part.kind == parts::ROCKET_LAUNCHER.id
                && crate::aim::AimArm::at(&assembly, parent.id).is_some();
            if !grip && !Self::seated(type_of(part), mount.orientation, site, type_of(parent)) {
                return Err(AssemblyError::Unseated(part.id));
            }
            let folded = part.kind == parts::ROTOR.id && assembly.folded_hinge(part.id).is_some();
            let cells = if folded {
                let cells = arm_cells(site, type_of(parent), mount.orientation);
                let (yaw, pitch, roll) = mount.orientation.raw();
                if cells.len() != 2
                    || !yaw.is_multiple_of(Orientation::QUARTER)
                    || pitch != 0
                    || roll != 0
                {
                    return Err(AssemblyError::ArmSeat(part.id));
                }
                cells
            } else {
                self.reserved(
                    type_of(part),
                    part.modification,
                    mount.orientation,
                    site,
                    type_of(parent),
                )
                .collect()
            };
            for cell in cells {
                if let Some(&(.., owner)) = claimed
                    .iter()
                    .find(|&&(on, face, at, _)| on == parent.id && face == site.face && at == cell)
                {
                    if folded || assembly.folded_hinge(owner).is_some() {
                        return Err(AssemblyError::ArmClearance(if folded {
                            owner
                        } else {
                            part.id
                        }));
                    }
                    return Err(AssemblyError::Overlap(owner, part.id));
                }
                claimed.push((parent.id, site.face, cell, part.id));
            }
        }

        // Mods on the weapons they fit. A weapon may be mounted any number of times
        // (shooter#125): the sockets and the build points bound its copies.
        for part in &parts {
            if let Some(id) = part.modification {
                let weapon = self
                    .weapon(part)
                    .ok_or(AssemblyError::NotAWeapon(part.id))?;
                let modification = self.modification(id).expect("mods were checked");
                if !modification.fits.contains(&weapon) {
                    return Err(AssemblyError::DoesNotFit(id, weapon));
                }
            }
        }

        let budget = self.budget(&assembly);
        if budget.points > budget.build_points {
            return Err(AssemblyError::OverBudget {
                points: budget.points,
                build_points: budget.build_points,
            });
        }
        Ok(assembly)
    }

    /// `assembly`'s totals against its limits (parts or mods this catalog lacks count nothing).
    #[must_use]
    pub fn budget(&self, assembly: &Assembly) -> Budget {
        let mut budget = Budget {
            parts: u32::from(assembly.len),
            build_points: u32::from(self.build_points),
            ..Budget::default()
        };
        for part in assembly.parts() {
            if let Some(kind) = self.part_type(part.kind) {
                budget.mass += u32::from(kind.mass);
                budget.capacity += u32::from(capacity(part, kind));
                budget.fuel += u32::from(kind.fuel);
                budget.burn += u32::from(kind.burn);
                budget.points += u32::from(kind.points);
                match kind.kind {
                    Kind::Chassis(power) if part.mount.is_none() => budget.power = power,
                    Kind::Engine => budget.engines += 1,
                    Kind::Locomotion(Locomotion::Leg) => budget.legs += 1,
                    _ => {}
                }
            }
            if let Some(modification) = part.modification.and_then(|id| self.modification(id)) {
                budget.mass += u32::from(modification.mass);
                budget.points += u32::from(modification.points);
            }
        }
        budget
    }

    /// What `assembly`'s powertrain cannot supply (D2.i123.3, shooter#130), in part-ID order,
    /// the drive first: advisory feedback, never a rule ([`Notice`]). Empty when every consumer
    /// has its resource and the electricity a recharge.
    #[must_use]
    pub fn notices(&self, assembly: &Assembly) -> Vec<Notice> {
        let budget = self.budget(assembly);
        let kinds = || {
            assembly
                .parts()
                .iter()
                .filter_map(|part| Some((part.id, self.part_type(part.kind)?.kind)))
        };
        let mut notices = Vec::new();
        if kinds().any(|(_, kind)| matches!(kind, Kind::Locomotion(_))) {
            match budget.power {
                Power::Electric if budget.capacity == 0 => {
                    notices.push(Notice::DriveNoElectricity);
                }
                Power::Combustion if budget.engines == 0 => notices.push(Notice::DriveNoEngine),
                Power::Combustion if budget.fuel == 0 => notices.push(Notice::DriveNoFuel),
                Power::Electric | Power::Combustion => {}
            }
        }
        let mut electrical = false;
        for (id, kind) in kinds() {
            match kind.consumes() {
                Some(Resource::Electricity) if budget.capacity == 0 => {
                    notices.push(Notice::NoElectricity(id));
                }
                Some(Resource::Electricity) => electrical = true,
                Some(Resource::Fuel) if budget.fuel == 0 => notices.push(Notice::NoFuel(id)),
                Some(Resource::Fuel) | None => {}
            }
        }
        if electrical && (budget.burn == 0 || budget.fuel == 0) {
            notices.push(Notice::NoRecharge);
        }
        notices
    }
}

impl Kind {
    /// The resource a part of this kind runs on, if it consumes one by itself (D2.i123.3): its
    /// weapon's ([`Weapon::resource`]), electricity for joints and repair modules. Locomotion
    /// runs on its root chassis' power ([`crate::energy::Pool::drive`]), so it is not here.
    #[must_use]
    pub const fn consumes(self) -> Option<Resource> {
        match self {
            Self::Weapon(weapon) => Some(weapon.resource()),
            Self::Joint(_) | Self::Repair => Some(Resource::Electricity),
            Self::Chassis(_)
            | Self::Beam
            | Self::Rail
            | Self::Adapter
            | Self::Battery
            | Self::FuelTank
            | Self::Generator
            | Self::Engine
            | Self::Sensor
            | Self::Demolition
            | Self::Ammo
            | Self::Locomotion(_)
            | Self::Armor => None,
        }
    }
}
