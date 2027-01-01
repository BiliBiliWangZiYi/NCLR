//! `core/gui/style/Theme.java`, the light theme: the library's default. Its Appearance page (dark mode, accent,
//! glass) is not ported.

use crate::gfx::alpha;

/// `Theme.tintAlpha`.
pub fn tint_alpha(sketch: f32) -> f32 {
    (sketch / 0.8).min(1.25)
}

pub const LABEL: u32 = 0xE610_1018;
pub const SECONDARY_LABEL: u32 = 0x8C10_1018;
pub const TERTIARY_LABEL: u32 = 0x4710_1018;
pub const SEPARATOR: u32 = 0x2B2A_3048;
pub const ACCENT: u32 = 0xFF00_88FF;
pub const DESTRUCTIVE: u32 = 0xFFFF_3B30;
/// Panel glass: material 0xF6F7FB at 0.48, tones lifted into 0.70..0.97.
pub const PANEL_TINT: u32 = 0xF6F7FB;
pub const PANEL_TINT_ALPHA: f32 = 0.48 / 0.8;
pub const MENU_TINT: u32 = 0xF2F4FA;
pub const FIELD_TINT: u32 = 0x1C2033;
pub const FIELD_TINT_ALPHA: f32 = 0.10 / 0.8;
pub const SIDEBAR_TINT: u32 = 0x1C2033;
pub const SIDEBAR_TINT_ALPHA: f32 = 0.04 / 0.8;
pub const SELECTED_ROW_TINT: u32 = 0x1C2033;
pub const SELECTED_ROW_TINT_ALPHA: f32 = 0.11 / 0.8;
pub const CARD_FILL_ALPHA: f32 = 0.30;
pub const CARD_EDGE_ALPHA: f32 = 0.80;
pub const TRACK_FILL_ALPHA: f32 = 0.10 / 0.8;
pub const TRACK_FILL_SOLID: u32 = 0xB4B9C8;
pub const GRID_CHECKER_LIGHT: u32 = 0xFF8C_8C90;
pub const GRID_CHECKER_DARK: u32 = 0xFF7A_7A7E;
pub const SCRIM_ALPHA: f32 = 0.28;
pub const SYSTEM_PALETTE: [u32; 12] = [
    0xFFFF383C, 0xFFFF8D28, 0xFFFFCC00, 0xFF34C759, 0xFF00C8B3, 0xFF00C3D0, 0xFF00C0E8, 0xFF0088FF, 0xFF6155F5,
    0xFFCB30E0, 0xFFFF2D55, 0xFFAC7F5E,
];

/// `cardFillArgb`.
pub fn card_fill() -> u32 {
    alpha(0xFFFFFF, CARD_FILL_ALPHA)
}

/// `selectedRowArgb` at full strength, as the sidebar highlights use it.
pub fn selected_row(amount: f32) -> u32 {
    alpha(SELECTED_ROW_TINT, SELECTED_ROW_TINT_ALPHA * amount)
}
