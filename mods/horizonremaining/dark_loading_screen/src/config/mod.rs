// Dark Loading Screen for Horizon: a port of A5b84's Dark Loading Screen (LGPL-3.0-or-later).
// The `io.github.a5b84.darkloadingscreen.config` package.

#[allow(clippy::module_inception)]
pub mod config;
pub mod config_screen_factory_impl;
pub mod config_serialization;
pub mod preview_splash_overlay;

pub use config::Config;
