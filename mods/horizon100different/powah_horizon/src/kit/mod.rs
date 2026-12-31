//! port_kit: helpers shared by the Horizon ports (Mekanism, Powah, ...).
//!
//! COPIED from port_kit/src/kit by `sync_kit.py`: edit the
//! kit there and re-sync, never this copy. Nothing here names a mod: what is a
//! mod's own (its GUI sprite folder) comes from its `src/kit_config.rs`.
#![allow(dead_code)]

pub(crate) mod energy;
pub(crate) mod gui_draw;
pub(crate) mod lang;
pub(crate) mod nbt;
pub(crate) mod recipes;
pub(crate) mod side_config;
