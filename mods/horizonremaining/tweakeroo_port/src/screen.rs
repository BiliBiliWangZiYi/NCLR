//! `gui/GuiConfigs.java`: the tabs and their rows.
use crate::malilib::gfx::MouseEvent;
use crate::malilib::gui::{ConfigScreen, Tab};
use crate::malilib::options::Opt;
use crate::options::*;

pub fn mouse(at: [f32; 2], button: i32, modifiers: u32) -> MouseEvent {
    MouseEvent { x: f64::from(at[0]), y: f64::from(at[1]), button: button.max(0) as u32, modifiers }
}

/// `GuiConfigs.tab` starts on Tweaks.
pub const TWEAKS_TAB: usize = 4;

pub fn open(tab: usize) -> ConfigScreen {
    let generic: Vec<&Opt> = GENERIC.iter().collect();
    let fixes: Vec<&Opt> = FIXES.iter().collect();
    let lists: Vec<&Opt> = LISTS.iter().collect();
    let tweaks: Vec<&Opt> = TWEAKS.iter().collect();
    let hotkeys: Vec<&Opt> = HOTKEYS.iter().collect();
    let disables: Vec<&Opt> = DISABLE.iter().collect();
    let all: Vec<&Opt> =
        generic.iter().chain(&fixes).chain(&lists).chain(&disables).chain(&tweaks).chain(&hotkeys).copied().collect();
    let tab_of = |name, config_width, keybind_search, rows| Tab { name, config_width, keybind_search, rows };
    let tabs = vec![
        tab_of("All", 260, true, all),
        tab_of("Generic", 170, false, generic),
        tab_of("Fixes", 60, false, fixes),
        tab_of("Lists", 200, false, lists),
        tab_of("Tweaks", 260, true, tweaks),
        tab_of("Hotkeys", 260, true, hotkeys),
        tab_of("Yeets", 260, true, disables),
    ];
    ConfigScreen::new(format!("Tweakeroo Configs - {}", "0.30.2"), tabs, tab)
}
