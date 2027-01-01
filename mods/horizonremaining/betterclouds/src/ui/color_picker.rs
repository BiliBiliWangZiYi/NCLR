// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! Real HSV + `#RRGGBB` hex color picker popup for `topColor` and `bottomColor`.

use mod_api::DrawContext;

use crate::ui::schema::OptionId;

/// Active floating color picker popup state.
#[derive(Clone, Debug)]
pub struct ColorPickerState {
    pub option: OptionId,
    /// Hue in `[0, 360)`.
    pub hue: f32,
    /// Saturation in `[0, 1]`.
    pub sat: f32,
    /// Value/brightness in `[0, 1]`.
    pub val: f32,
    /// Editable hex text (e.g. `"#FFFFFF"`).
    pub hex_text: String,
    pub hex_focused: bool,
    pub drag_mode: PickerDrag,
    /// Last computed popup rectangle `[x, y, w, h]`.
    pub rect: [f32; 4],
    /// Last computed SV square rectangle `[x, y, w, h]`.
    pub sv_rect: [f32; 4],
    /// Last computed Hue bar rectangle `[x, y, w, h]`.
    pub hue_rect: [f32; 4],
    /// Last computed Hex field rectangle `[x, y, w, h]`.
    pub hex_rect: [f32; 4],
    /// Anchor position `(x, y)` from the clicked option row.
    pub anchor: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerDrag {
    None,
    Sv,
    Hue,
}

pub const PICKER_W: f32 = 200.0;
pub const PICKER_H: f32 = 160.0;
const SV_W: f32 = 152.0;
const SV_H: f32 = 112.0;
const HUE_W: f32 = 18.0;
const SV_SLICES: usize = 38;

impl ColorPickerState {
    pub fn open(option: OptionId, rgb: [f32; 3], anchor: [f32; 2]) -> Self {
        let (hue, sat, val) = rgb_to_hsv(rgb);
        let hex_text = format_rgb_hex(rgb);
        Self {
            option,
            hue,
            sat,
            val,
            hex_text,
            hex_focused: false,
            drag_mode: PickerDrag::None,
            rect: [0.0; 4],
            sv_rect: [0.0; 4],
            hue_rect: [0.0; 4],
            hex_rect: [0.0; 4],
            anchor,
        }
    }

    pub fn current_rgb(&self) -> [f32; 3] {
        hsv_to_rgb(self.hue, self.sat, self.val)
    }

    pub fn update_from_sv(&mut self, mouse: [f32; 2]) -> [f32; 3] {
        self.sat = ((mouse[0] - self.sv_rect[0]) / self.sv_rect[2].max(1.0)).clamp(0.0, 1.0);
        self.val =
            (1.0 - (mouse[1] - self.sv_rect[1]) / self.sv_rect[3].max(1.0)).clamp(0.0, 1.0);
        let rgb = self.current_rgb();
        self.hex_text = format_rgb_hex(rgb);
        self.hex_focused = false;
        rgb
    }

    pub fn update_from_hue(&mut self, mouse: [f32; 2]) -> [f32; 3] {
        let t = ((mouse[1] - self.hue_rect[1]) / self.hue_rect[3].max(1.0)).clamp(0.0, 1.0);
        self.hue = (t * 360.0).min(359.99);
        let rgb = self.current_rgb();
        self.hex_text = format_rgb_hex(rgb);
        self.hex_focused = false;
        rgb
    }

    /// Applies typed character to the hex box; returns `Some(rgb)` when a complete 6-digit hex
    /// color is parsed.
    pub fn on_char_typed(&mut self, c: char) -> Option<[f32; 3]> {
        if !self.hex_focused {
            return None;
        }
        let is_hex = c.is_ascii_hexdigit();
        let is_hash = c == '#' && self.hex_text.is_empty();
        if !is_hex && !is_hash {
            return None;
        }
        let max_len = if self.hex_text.starts_with('#') { 7 } else { 6 };
        if self.hex_text.len() >= max_len {
            return None;
        }
        self.hex_text.push(c.to_ascii_uppercase());
        self.try_apply_hex()
    }

    /// Handles Backspace / Enter in the hex box.
    pub fn on_key(&mut self, key: &str) -> Option<[f32; 3]> {
        if !self.hex_focused {
            return None;
        }
        if key == "key.keyboard.backspace" {
            self.hex_text.pop();
            return self.try_apply_hex();
        }
        if key == "key.keyboard.enter" || key == "key.keyboard.keypad.enter" {
            let res = self.try_apply_hex();
            if res.is_none() {
                self.hex_text = format_rgb_hex(self.current_rgb());
            }
            self.hex_focused = false;
            return res;
        }
        None
    }

    fn try_apply_hex(&mut self) -> Option<[f32; 3]> {
        let rgb = parse_hex_rgb(&self.hex_text)?;
        let (h, s, v) = rgb_to_hsv(rgb);
        if s > 1e-4 {
            self.hue = h;
        }
        self.sat = s;
        self.val = v;
        Some(rgb)
    }

    /// Computes layout clamped to screen bounds and renders the popup.
    pub fn render(&mut self, draw: &mut dyn DrawContext, screen_size: [f32; 2], mouse: [f32; 2]) {
        let [sw, sh] = screen_size;
        let px = self.anchor[0].clamp(8.0, (sw - PICKER_W - 8.0).max(8.0)).floor();
        let py = if self.anchor[1] + PICKER_H + 8.0 <= sh {
            self.anchor[1]
        } else {
            (self.anchor[1] - PICKER_H - 24.0).max(28.0)
        }
        .clamp(28.0, (sh - PICKER_H - 8.0).max(28.0))
        .floor();

        self.rect = [px, py, PICKER_W, PICKER_H];
        self.sv_rect = [px + 10.0, py + 10.0, SV_W, SV_H];
        self.hue_rect = [px + 10.0 + SV_W + 10.0, py + 10.0, HUE_W, SV_H];
        self.hex_rect = [px + 10.0, py + 10.0 + SV_H + 10.0, 114.0, 18.0];
        let swatch_rect = [px + 10.0 + 114.0 + 8.0, self.hex_rect[1], 58.0, 18.0];

        // Drop shadow + dark floating panel.
        draw.fill([px + 3.0, py + 3.0, PICKER_W, PICKER_H], 0x8800_0000);
        draw.fill(self.rect, 0xEE18_1818);
        draw_box_border(draw, self.rect, 0xFF88_8888);

        // 1. 2D Saturation-Value square built from vertical `fill_gradient` slices.
        let slice_w = SV_W / SV_SLICES as f32;
        for i in 0..SV_SLICES {
            let s = (i as f32 + 0.5) / SV_SLICES as f32;
            let top_rgb = hsv_to_rgb(self.hue, s, 1.0);
            let top_argb = rgb_f32_to_argb(top_rgb);
            let sx = self.sv_rect[0] + i as f32 * slice_w;
            let sw_px = if i + 1 == SV_SLICES {
                (self.sv_rect[0] + SV_W) - sx
            } else {
                slice_w + 0.5
            };
            draw.fill_gradient(
                [sx, self.sv_rect[1], sw_px, SV_H],
                top_argb,
                0xFF00_0000,
            );
        }
        draw_box_border(draw, self.sv_rect, 0xFFAA_AAAA);

        // SV crosshair marker.
        let cx = (self.sv_rect[0] + self.sat * SV_W).floor();
        let cy = (self.sv_rect[1] + (1.0 - self.val) * SV_H).floor();
        draw.fill([cx - 4.0, cy - 4.0, 9.0, 9.0], 0xFF00_0000);
        draw.fill([cx - 3.0, cy - 3.0, 7.0, 7.0], 0xFFFF_FFFF);
        draw.fill([cx - 2.0, cy - 2.0, 5.0, 5.0], rgb_f32_to_argb(self.current_rgb()));

        // 2. Vertical Hue spectrum bar (6 gradient stops: R -> Y -> G -> C -> B -> M -> R).
        let stops: [u32; 7] = [
            0xFFFF_0000,
            0xFFFF_FF00,
            0xFF00_FF00,
            0xFF00_FFFF,
            0xFF00_00FF,
            0xFFFF_00FF,
            0xFFFF_0000,
        ];
        let seg_h = SV_H / 6.0;
        for seg in 0..6 {
            let y0 = self.hue_rect[1] + seg as f32 * seg_h;
            let sh_px = if seg == 5 {
                (self.hue_rect[1] + SV_H) - y0
            } else {
                seg_h + 0.5
            };
            draw.fill_gradient(
                [self.hue_rect[0], y0, HUE_W, sh_px],
                stops[seg],
                stops[seg + 1],
            );
        }
        draw_box_border(draw, self.hue_rect, 0xFFAA_AAAA);

        // Hue indicator bar.
        let hy = (self.hue_rect[1] + (self.hue / 360.0).clamp(0.0, 1.0) * SV_H).floor();
        draw.fill([self.hue_rect[0] - 2.0, hy - 2.0, HUE_W + 4.0, 5.0], 0xFF00_0000);
        draw.fill([self.hue_rect[0] - 1.0, hy - 1.0, HUE_W + 2.0, 3.0], 0xFFFF_FFFF);

        // 3. Hex `#RRGGBB` input field.
        let hex_valid = parse_hex_rgb(&self.hex_text).is_some();
        let hex_hov = mouse[0] >= self.hex_rect[0]
            && mouse[0] <= self.hex_rect[0] + self.hex_rect[2]
            && mouse[1] >= self.hex_rect[1]
            && mouse[1] <= self.hex_rect[1] + self.hex_rect[3];
        draw.fill(self.hex_rect, 0xFF0C_0C0C);
        let border = if !hex_valid {
            0xFFFF_5555
        } else if self.hex_focused {
            0xFFFF_FFFF
        } else if hex_hov {
            0xFFBB_BBBB
        } else {
            0xFF66_6666
        };
        draw_box_border(draw, self.hex_rect, border);
        let shown = if self.hex_focused {
            format!("{}_", self.hex_text)
        } else {
            self.hex_text.clone()
        };
        draw.text(
            &shown,
            [self.hex_rect[0] + 6.0, self.hex_rect[1] + 5.0],
            if hex_valid { 0xFFFF_FFFF } else { 0xFFFF_8888 },
            true,
        );

        // 4. Live RGB preview swatch.
        draw.fill(swatch_rect, rgb_f32_to_argb(self.current_rgb()));
        draw_box_border(draw, swatch_rect, 0xFFFF_FFFF);
    }
}

fn draw_box_border(draw: &mut dyn DrawContext, r: [f32; 4], argb: u32) {
    draw.fill([r[0], r[1], r[2], 1.0], argb);
    draw.fill([r[0], r[1] + r[3] - 1.0, r[2], 1.0], argb);
    draw.fill([r[0], r[1], 1.0, r[3]], argb);
    draw.fill([r[0] + r[2] - 1.0, r[1], 1.0, r[3]], argb);
}

/// Converts normalized RGB `[0..1; 3]` to opaque ARGB (`0xFFRRGGBB`).
pub fn rgb_f32_to_argb(rgb: [f32; 3]) -> u32 {
    let r = (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u32;
    0xFF00_0000 | (r << 16) | (g << 8) | b
}

/// Formats normalized RGB `[0..1; 3]` as `#RRGGBB` uppercase hex.
pub fn format_rgb_hex(rgb: [f32; 3]) -> String {
    let r = (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Parses `#RRGGBB` or `RRGGBB` into normalized `[f32; 3]`.
/// Preserves exact `[0.75, 0.75, 0.75]` for `#BFBFBF` (Better Clouds default `bottomColor`).
pub fn parse_hex_rgb(text: &str) -> Option<[f32; 3]> {
    let hex = text.trim().strip_prefix('#').unwrap_or(text.trim());
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let val = u32::from_str_radix(hex, 16).ok()?;
    if val == 0xBFBFBF {
        return Some([0.75, 0.75, 0.75]);
    }
    let r = ((val >> 16) & 0xFF) as f32 / 255.0;
    let g = ((val >> 8) & 0xFF) as f32 / 255.0;
    let b = (val & 0xFF) as f32 / 255.0;
    Some([r, g, b])
}

/// Converts normalized RGB `[0..1; 3]` to `(hue_deg, sat, val)`.
pub fn rgb_to_hsv(rgb: [f32; 3]) -> (f32, f32, f32) {
    let r = rgb[0].clamp(0.0, 1.0);
    let g = rgb[1].clamp(0.0, 1.0);
    let b = rgb[2].clamp(0.0, 1.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let v = max;
    let s = if max <= 1e-6 { 0.0 } else { d / max };
    let h = if d <= 1e-6 {
        0.0
    } else if (max - r).abs() <= 1e-6 {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if (max - g).abs() <= 1e-6 {
        60.0 * (((b - r) / d) + 2.0)
    } else {
        60.0 * (((r - g) / d) + 4.0)
    };
    (h.rem_euclid(360.0), s, v)
}

/// Converts `(hue_deg, sat, val)` to normalized RGB `[0..1; 3]`.
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    [
        (r1 + m).clamp(0.0, 1.0),
        (g1 + m).clamp(0.0, 1.0),
        (b1 + m).clamp(0.0, 1.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_formatting_and_parsing_preserve_defaults_and_arbitrary_colors() {
        assert_eq!(format_rgb_hex([1.0, 1.0, 1.0]), "#FFFFFF");
        assert_eq!(format_rgb_hex([0.75, 0.75, 0.75]), "#BFBFBF");
        assert_eq!(parse_hex_rgb("#FFFFFF"), Some([1.0, 1.0, 1.0]));
        assert_eq!(parse_hex_rgb("#bfbfbf"), Some([0.75, 0.75, 0.75]));
        assert_eq!(parse_hex_rgb("1A2B3C").map(format_rgb_hex), Some("#1A2B3C".into()));
        assert_eq!(parse_hex_rgb("#12345"), None);
        assert_eq!(parse_hex_rgb("#GGGGGG"), None);
    }

    #[test]
    fn rgb_hsv_roundtrip_is_accurate() {
        for rgb in [
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.2, 0.6, 0.9],
            [0.75, 0.75, 0.75],
            [0.0, 0.0, 0.0],
        ] {
            let (h, s, v) = rgb_to_hsv(rgb);
            let back = hsv_to_rgb(h, s, v);
            for i in 0..3 {
                assert!((rgb[i] - back[i]).abs() < 1e-4, "{rgb:?} -> {back:?}");
            }
        }
    }
}
