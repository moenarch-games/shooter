//! The fighters drawn as their robot builds from asset-tooling's kits (Atlas D5.i46.1,
//! shooter#54): the pinned robot part, weapons and locomotion kits read and decoded ([`kit`],
//! [`load`]), each validated build laid out where the simulation places its parts, with each
//! weapon's mod on its anchor and each wheel's and track's axle where the simulation turns it
//! ([`model`]), posed every frame where the simulation has its mechanical robot's bodies
//! ([`frames`], [`pose`]; its weapons' states and glow channels in [`weapon`]) and drawn in
//! render-engine's world ([`draw`]). Every catalog part is a kit model; a legged robot moving
//! sideways steps in place, as its simulated legs do (shooter#54).

mod breakup;
pub(crate) mod cycle;
mod cycle_data;
pub(crate) mod detail;
mod dock;
pub mod draw;
mod fittings;
pub mod frames;
pub mod kit;
pub mod load;
pub mod model;
mod packed;
pub mod pose;
mod reaction;
pub use reaction::{Cause, Reaction};
mod rifle;
pub mod track;
#[cfg(target_arch = "wasm32")]
pub(crate) mod transcode;
pub mod weapon;
mod wear;

pub use draw::{Drawn, RobotView, Robots};
pub use frames::Frames;
pub use pose::{Muzzle, PartStates, RobotState};
