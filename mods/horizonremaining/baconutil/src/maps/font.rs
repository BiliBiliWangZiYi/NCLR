use super::*;

// Each row is 5 pixels wide so long coords still fit
fn glyph(character: char) -> [u8; 7] {
    match character {
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 31],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 30, 1, 1, 17, 14],
        '6' => [6, 8, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 2, 12],
        'N' => [17, 17, 25, 21, 19, 17, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'W' => [17, 17, 17, 21, 21, 27, 17],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'a' => [0, 0, 14, 1, 15, 17, 15],
        'v' => [0, 0, 17, 17, 17, 10, 4],
        'e' => [0, 0, 14, 17, 31, 16, 14],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        ',' => [0, 0, 0, 0, 0, 8, 16],
        _ => [0; 7],
    }
}
const FONT: &str = "baconutil:map_letters";
const GLYPHS: &str = "0123456789NSEWCave-,Y";

// Cache the letters and shadows so we don't draw every pixel separately
pub(super) fn upload_font(h: &mut dyn ClientHost) -> bool {
    let width = GLYPHS.len() * 8;
    let mut pixels = vec![0u8; width * 8 * 4];
    for (i, character) in GLYPHS.chars().enumerate() {
        for (offset, ink) in [(1, [17, 17, 22, 238]), (0, [255; 4])] {
            for (row, mask) in glyph(character).iter().enumerate() {
                for dx in 0..5 {
                    if mask & (16 >> dx) != 0 {
                        let start = 4 * ((row + offset) * width + 8 * i + dx + offset);
                        pixels[start..start + 4].copy_from_slice(&ink);
                    }
                }
            }
        }
    }
    let id = Identifier::parse(FONT).unwrap();
    h.update_dynamic_texture(&id, width as u32, 8, &pixels)
        .or_else(|_| h.create_dynamic_texture(&id, width as u32, 8, &pixels))
        .is_ok()
}

fn advance(character: char) -> f32 {
    if matches!(character, ',' | ' ') {
        3.
    } else {
        6.
    }
}

pub(super) fn label_width(text: &str) -> f32 {
    text.chars().map(advance).sum()
}

pub(super) fn label(
    draw: &mut dyn DrawContext,
    text: &str,
    x: f32,
    y: f32,
    scale: f32,
    color: u32,
) {
    let mut left = x - label_width(text) * scale / 2.;
    for character in text.chars() {
        if let Some(i) = GLYPHS.find(character) {
            if !draw.sprite(
                FONT,
                [(i * 8) as f32, 0., 6., 8.],
                [left, y - 4. * scale, 6. * scale, 8. * scale],
                Some(color),
            ) {
                draw.text(text, [x - draw.text_width(text) / 2., y - 4.], color, true);
                return;
            }
        }
        left += advance(character) * scale;
    }
}
