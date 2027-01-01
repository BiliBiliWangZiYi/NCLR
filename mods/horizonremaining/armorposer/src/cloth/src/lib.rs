//! Cloth Config 26.3.161 (shedaniel, LGPL-3.0) for Horizon: the builder and the config screen
//! other mods draw their settings with, translated from its Minecraft 26.3 source.
//!
//! A mod builds a [`builder::ConfigBuilder`], keeps the [`screen::ClothScreen`] it gives while its
//! mod screen is open, and hands it the screen hooks.

pub mod autoconfig;
pub mod builder;
pub mod containers;
pub mod dropdown;
pub mod entries;
pub mod gfx;
pub mod host;
pub mod number;
pub mod requirement;
pub mod screen;
pub mod widgets;

pub use builder::{ConfigBuilder, ConfigCategory};
pub use containers::{StringList, SubCategory, TextDescription};
pub use dropdown::Dropdown;
pub use entries::{BooleanToggle, ConfigEntry, IntSlider, KeyCode, LongSlider, Selector, TextField};
pub use gfx::MouseEvent;
pub use screen::ClothScreen;
