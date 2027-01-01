//! uku's Armor HUD for Horizon: the 1:1 Rust port of the config model, the
//! widget geometry and the warning logic from uku3lig's armor-hud (MIT; a
//! fork of BerdinskiyBear's Armor HUD). Nothing draws yet: no hook draws the
//! HUD or plays the break sound on the Horizon client API yet; the widget
//! geometry and thresholds are carried and tested.

pub mod runtime;

use mod_api::Hooks;

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {}
