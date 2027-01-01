//! No Double Sneak for Horizon: Blackilykat's No Double Sneak 1.1 (MIT), translated.
//!
//! The Java mod is one client mixin, `mixin/ClientPlayNetworkHandlerMixin.java`. Its Rust
//! translation is `src/mixin/client_play_network_handler_mixin.rs`, applied to the game by the
//! `[[native.mixin]]` row in `horizon-mod.toml` (mixin helpers are not modules of this crate).
//! The mod has no other code, so the crate only declares the mod.

use mod_api::{self, Hooks};

#[derive(Default)]
struct NoDoubleSneak;

#[mod_api::horizon_mod]
impl Hooks for NoDoubleSneak {}
