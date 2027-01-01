//! Colours, sizes and the small pieces every part of the desktop is drawn with.

use super::*;

pub(super) const CELL_W: f32 = 6.0;
pub(super) const CELL_H: f32 = 9.0;
pub(super) const EDGE: f32 = 3.0;
pub(super) const TITLE: f32 = 14.0;
pub(super) const DOCK: f32 = 24.0;
pub(super) const SLOT: f32 = 20.0;
pub(super) const BUTTON: f32 = 9.0;
pub(super) const ICON_LEAST: f32 = 26.0;
/// As wide as the longest name of an app.
pub(super) const APP: f32 = 64.0;
pub(super) const MENU_W: f32 = 96.0;
pub(super) const MENU_ROW: f32 = 17.0;
pub(super) const POP_ROW: f32 = 13.0;

pub(super) const INK: u32 = 0xFF12_1618;
pub(super) const TEXT: u32 = 0xFFF4_E9DC;
pub(super) const FADED: u32 = 0xFFB9_C9C2;
/// A material: its face, its lit edge and its dark edge.
pub(super) type Tone = [u32; 3];
pub(super) const SLATE: Tone = [0xFF2D_3338, 0xFF4C_555B, 0xFF1C_2024];
pub(super) const SLATE_LIT: Tone = [0xFF3D_454B, 0xFF66_7178, 0xFF26_2B30];
/// The window in use is copper; the others have weathered.
pub(super) const COPPER: Tone = [0xFFB9_6547, 0xFFE7_9A72, 0xFF83_402A];
pub(super) const COPPER_LIT: Tone = [0xFFD9_8260, 0xFFFF_BE97, 0xFF9C_5036];
pub(super) const OXIDE: Tone = [0xFF3E_6F63, 0xFF5E_9A8A, 0xFF29_4C44];
pub(super) const OXIDE_LIT: Tone = [0xFF50_8B7D, 0xFF7C_BBAA, 0xFF35_6055];

/// Characters 1 to 7, and then from 14, are pictures, a little wider than a cell: `types.ICONS` in lua/mainframe/types.lua.
pub(super) const GLYPHS: [&str; 7] = ["folder", "lua", "text", "wasm", "drive", "file", "image"];
pub(super) const MORE_GLYPHS: [&str; 8] = ["computer", "turtle", "monitor", "modem", "fuel", "play", "stop", "gps"];

pub(super) fn blink_on() -> bool {
    static START: Mutex<Option<Instant>> = Mutex::new(None);
    let mut start = START.lock().unwrap_or_else(|e| e.into_inner());
    (start.get_or_insert_with(Instant::now).elapsed().as_millis() / 400).is_multiple_of(2)
}

/// A raised plate with a dark outline, lit from the top left.
pub fn panel(draw: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], [face, light, dark]: Tone) {
    draw.fill([x, y, w, h], INK);
    draw.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], light);
    draw.fill([x + 2.0, y + 2.0, w - 3.0, h - 3.0], dark);
    draw.fill([x + 2.0, y + 2.0, w - 4.0, h - 4.0], face);
}

pub(super) fn outline(draw: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], colour: u32) {
    draw.fill([x, y, w, 1.0], colour);
    draw.fill([x, y + h - 1.0, w, 1.0], colour);
    draw.fill([x, y, 1.0, h], colour);
    draw.fill([x + w - 1.0, y, 1.0, h], colour);
}

/// A small tag with text, kept on the screen.
pub(super) fn label(draw: &mut dyn DrawContext, text: &str, at: [f32; 2], size: [f32; 2]) {
    let w = draw.text_width(text) + 6.0;
    let x = (at[0] - 3.0).min(size[0] - w).max(0.0).floor();
    let y = at[1].max(0.0).floor();
    panel(draw, [x, y, w, 13.0], SLATE);
    draw.text(text, [x + 3.0, y + 3.0], TEXT, false);
}

pub(super) fn icon(draw: &mut dyn DrawContext, name: &str, [x, y]: [f32; 2]) {
    let src = [0.0, 0.0, 16.0, 16.0];
    if !draw.sprite(&format!("mainframe:{name}"), src, [x.floor(), y, 16.0, 16.0], None) {
        draw.sprite("mainframe:program", src, [x.floor(), y, 16.0, 16.0], None);
    }
}

/// The sign on a window's button: 0 close, 1 full, 2 hide.
pub(super) fn glyph(draw: &mut dyn DrawContext, n: usize, [x, y, ..]: [f32; 4], full: bool) {
    match n {
        0 => {
            for i in 0..3 {
                let i = i as f32;
                draw.fill([x + 3.0 + i, y + 3.0 + i, 1.0, 1.0], TEXT);
                draw.fill([x + 5.0 - i, y + 3.0 + i, 1.0, 1.0], TEXT);
            }
        }
        1 if full => outline(draw, [x + 3.0, y + 3.0, 3.0, 3.0], TEXT),
        1 => outline(draw, [x + 2.0, y + 2.0, 5.0, 5.0], TEXT),
        _ => draw.fill([x + 2.0, y + 5.0, 5.0, 1.0], TEXT),
    }
}

/// As much of `text` as fits.
pub(super) fn cut(draw: &dyn DrawContext, text: &str, room: f32) -> String {
    if draw.text_width(text) <= room {
        return text.to_string();
    }
    let mut out = String::new();
    for c in text.chars() {
        out.push(c);
        if draw.text_width(&out) + draw.text_width("..") > room {
            out.pop();
            break;
        }
    }
    out + ".."
}
