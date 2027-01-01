//! Pipes: what they join, and what travels in them.

pub mod facade;
pub mod gate;
pub mod power_wood;
pub mod pulser;
pub mod shape;
pub mod suck;
pub mod wire;

// The transport other mods' pipes share lives in `rekkit_core::pipe`.
pub use rekkit_core::pipe::{connect, extract, filter, item_kinds, items, liquid, liquid_kinds, power, routing};
