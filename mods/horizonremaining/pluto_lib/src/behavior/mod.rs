//! Behaviour: the bridge's dispatch layer behind the skeleton's
//! receivers (lib.rs / parts.rs / slots.rs).
//!
//! Each receiver in the skeleton now calls into this module: the
//! receiver converts its mod_api event into the pure surface's facts,
//! runs the pure registry/event dispatch, and writes the outcome back
//! in mod_api terms. The semantics ported are the production PlutoLib's
//! (the old mixins edition at pin 441f49d5): its `hooks.rs` forwarders
//! and adapters are the reference for every conversion and dispatch
//! below, re-shaped only where the new API's event/host shapes force
//! it (each reshape is recorded at its site).
//!
//! - [`convert`] — mod_api ↔ pure value conversions (stacks, NBT,
//!   JSON), ported from the master line's `hooks.rs` helpers.
//! - [`scope`] — the scoped current host: the pure surface's
//!   host-dependent lookups take no host argument, so receivers park
//!   their host here for the duration of a dispatch, as the master
//!   line's `scoped()` did.
//! - one module per surface family (recipes, …), called from the
//!   receivers.

pub mod convert;
pub mod damage;
pub mod entities;
pub mod entity_actions;
pub mod highlight;
pub mod interaction;
pub mod keys;
pub mod lifecycle;
pub mod loot;
pub mod menus;
pub mod networking;
pub mod player;
pub mod player_ops;
pub mod recipes;
pub mod scope;
pub mod settings;
pub mod world;
