//! EclipseUI 1.0.5 (coredex-source, MIT; github.com/coredex-source/EclipseUI), the parts Detail Armor
//! Bar's options screen uses: the MODERN theme, toggles, enum dropdowns, sliders, colour pickers with
//! presets, the colour picker screen and the unsaved-changes screen.
//!
//! Not translated: the FAITHFUL theme (vanilla-widget branches), text inputs, labels, separators,
//! category icons and narration.

mod color_picker;
mod confirmation;
pub mod gfx;
mod screen;
pub mod widgets;

pub use screen::{Category, ConfigScreen};
pub use widgets::{ColorPicker, Dropdown, OptionRow, Slider, Toggle};

/// `ThemeData` of `Theme.MODERN` (`ThemeRegistry`), the fields the translated widgets read.
pub mod theme {
    pub const BACKGROUND: u32 = 0xFF1A_1A1A;
    pub const BACKGROUND_SECONDARY: u32 = 0xFF2D_2D2D;
    pub const TEXT_PRIMARY: u32 = 0xFFFF_FFFF;
    pub const TEXT_SECONDARY: u32 = 0xFFAA_AAAA;
    pub const BUTTON_BACKGROUND: u32 = 0xFF3A_3A3A;
    pub const BUTTON_BACKGROUND_HOVER: u32 = 0xFF4A_4A4A;
    pub const BUTTON_BORDER: u32 = 0xFF5A_5A5A;
    pub const ACCENT_PRIMARY: u32 = 0xFF00_BCD4;
    pub const TOGGLE_ON: u32 = 0xFF00_BCD4;
    pub const TOGGLE_OFF: u32 = 0xFF5A_5A5A;
    pub const TOGGLE_HANDLE: u32 = 0xFFFF_FFFF;
    pub const SLIDER_TRACK: u32 = 0xFF3A_3A3A;
    pub const SLIDER_FILLED: u32 = 0xFF00_BCD4;
    pub const SLIDER_HANDLE: u32 = 0xFFFF_FFFF;
    pub const INPUT_BACKGROUND: u32 = 0xFF2A_2A2A;
    pub const INPUT_BORDER: u32 = 0xFF4A_4A4A;
    pub const INPUT_BORDER_FOCUSED: u32 = 0xFF00_BCD4;
    pub const SCROLLBAR_TRACK: u32 = 0xFF2A_2A2A;
    pub const SCROLLBAR_THUMB: u32 = 0xFF5A_5A5A;
    pub const SCROLLBAR_THUMB_HOVER: u32 = 0xFF7A_7A7A;
    pub const CATEGORY_BACKGROUND: u32 = 0xFF25_2525;
    pub const CATEGORY_SELECTED: u32 = 0xFF00_BCD4;
    pub const CATEGORY_HOVER: u32 = 0xFF35_3535;
    pub const DIVIDER: u32 = 0xFF3A_3A3A;
}
