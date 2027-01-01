//! Chest Tracker 2.8.4 and Where Is It 2.7.5 for Horizon.
pub mod api;
mod colour;
mod config;
mod cx;
mod gps;
mod hypixel;
mod integrity;
mod item;
#[cfg(feature = "jade")]
mod jade_preview;
mod json;
mod labels;
mod logger;
mod memory;
mod metadata;
mod native;
mod nbt;
mod providers;
pub mod toast;
mod storage;
mod text;
mod settings;
mod time;
mod util;
mod wii;

pub mod gui;
mod filter;

pub use logger::connect as connect_log;
pub use native::{Bridge, connect};

use mod_api::*;
use std::cell::Cell;

/// What needs the host for itself, done at the end of the frame.
pub enum Later {
    Chat(Text),
    CloseScreen,
    /// `Minecraft.stop`.
    Quit,
    /// `ChestTracker.openInGame`, over the screen that is open.
    OpenMain,
    Rename(providers::Location),
    Toast(ModToast),
}
thread_local! {
    static LATER: std::cell::RefCell<Vec<Later>> = const { std::cell::RefCell::new(Vec::new()) };
}
pub fn later(l: Later) {
    LATER.with_borrow_mut(|all| all.push(l));
}

mod hooks;

fn take_later() -> Vec<Later> {
    LATER.take()
}

// ---- what the game's own code reads (`src/game`, `src/mixin`) ------------------

pub use gps::set_sidebar;
pub use gui::MOD;
pub use gui::main_screen::take_tooltip;
pub use hooks::{hooks, set_game_view, title_override, world_label};

/// The screen below the mod's first one, which closing it goes back to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    /// The world, or a server's container: Horizon goes there itself.
    Game,
    /// Options > Mods.
    Mods,
    Inventory,
    Creative,
}
thread_local! {
    static PARENT: Cell<Over> = const { Cell::new(Over::Game) };
    static OPEN_OVER: Cell<Option<Over>> = const { Cell::new(None) };
}
pub fn parent() -> Over {
    PARENT.get()
}
/// A screen to open over the player's own inventory, once.
pub fn take_open_over() -> Option<Over> {
    OPEN_OVER.take()
}
/// The Config button in Options > Mods.
pub fn opening_from_mods() {
    PARENT.set(Over::Mods);
    settings::open();
}
pub fn not_opened() {
    settings::removed();
}
/// `isPauseScreen` of the screen that shows: only `ChestTrackerScreen` lets the game run.
pub fn pauses() -> bool {
    settings::is_open() || gui::pauses()
}

/// The key that opens the main screen, with its modifiers.
pub fn open_key(h: &dyn ClientHost) -> Option<(String, u32)> {
    let all = h.all_keybinds();
    let k = all.into_iter().find(|k| k.id == "open_gui" && k.owner == gui::MOD)?;
    Some((k.key, 0))
}
