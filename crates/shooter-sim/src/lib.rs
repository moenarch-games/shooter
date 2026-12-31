//! The shooter's deterministic simulation, shared by the native and browser clients and the
//! game-server host: the map catalog ([`maps`]) and its arenas (kit-built ones from [`arena_kit`] placements), how a fighter moves in it (walk, sprint,
//! jump, jump pads, air control, rocket jumps), the energy weapons and where their shots land ([`aim`]), the shared robot energy pool ([`energy`]), per-part damage ([`damage`]), field repair ([`repair`]), self-destruct ([`destruct`]), deaths, respawns and
//! the deathmatch score, the bots, the robot builds ([`robot`]) and their mechanics ([`mechanics`]), the control layouts that drive them ([`bindings`]), the contested module pickups ([`pickups`]) and the
//! match on the wire. Physics is physics-engine through
//! [`physics`].

pub mod accuracy;
pub mod aim;
pub mod ammo;
pub mod arena;
pub mod arena_kit;
pub mod assembly_works;
pub mod balance;
pub mod bindings;
pub mod bots;
mod combat;
pub mod control;
pub mod damage;
pub mod destruct;
pub mod drydock;
pub mod dummies;
pub mod energy;
pub mod fixed;
pub mod grapple;
mod halls;
pub mod handling;
pub mod liquid;
pub mod machinery;
pub mod maps;
pub mod mechanics;
pub mod melee;
pub mod names;
pub mod physics;
pub mod pickups;
pub mod player;
pub mod proving_cell;
pub mod repair;
pub mod resupply;
pub mod rng;
pub mod robot;
mod rooms;
pub mod salvage;
pub mod scenarios;
pub mod scenery;
pub mod session;
pub mod tank;
pub mod tour;
pub mod trig;
pub mod weapons;
pub mod wire;

pub use arena::{Arena, JumpPad, Piece, Post, Spawn};
pub use control::{ControlPoint, Mode};
pub use fixed::{SUBUNITS_PER_UNIT, TICK_HZ};
pub use maps::{Capacity, MapId, UnknownMap};
pub use pickups::{ArenaModule, Carried, ModulePad};
pub use player::Intent;
pub use robot::{Assembly, AssemblyError, Candidate};
pub use session::{Event, Fighter, Input, Phase, Pilot, Rules, Session, StepReport};
pub use weapons::{Instance, Select, Weapon};
pub use wire::{Controller, FighterState, Snapshot};
