// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! Value formatting and Minecraft legacy `§` formatted-text layout helpers for the
//! Better Clouds settings screen.

use mod_api::DrawContext;

/// Discrete values for `worldCurvatureSize`, matching `ShaderPresetGUI.java`.
pub const WORLD_CURVATURE_VALUES: &[i32] = &[
    -11, -13, -14, -15, -16, -18, -23, 0, 23, 18, 16, 15, 14, 13, 11,
];

/// Snaps `value` onto `min + k * step` within `[min, max]` with decimal cleanup.
pub fn snap_f32(value: f32, min: f32, max: f32, step: f32) -> f32 {
    if step <= 0.0 || !value.is_finite() {
        return value.clamp(min, max);
    }
    let k = ((value - min) / step).round();
    let snapped = (min + k * step).clamp(min, max);
    // Avoid binary float noise like 0.20000002 or -0.0.
    let rounded = (snapped as f64 * 10_000.0).round() / 10_000.0;
    let out = (rounded as f32).clamp(min, max);
    if out == 0.0 { 0.0 } else { out }
}

/// Snaps an integer onto `min + k * step` within `[min, max]`.
pub fn snap_i32(value: i32, min: i32, max: i32, step: i32) -> i32 {
    if step <= 1 {
        return value.clamp(min, max);
    }
    let k = ((value - min) as f32 / step as f32).round() as i32;
    (min + k * step).clamp(min, max)
}

/// Formats a `0..=1` (or `0..=4`) factor as whole percent (`value * 100`, e.g. `20%`).
pub fn format_percent(value: f32) -> String {
    format!("{}%", (value * 100.0).round() as i32)
}

/// Formats a multiplier with two decimal places (`1.00x`).
pub fn format_times(value: f32) -> String {
    format!("{value:.2}x")
}

/// Formats cloud travel speed (`value * 20` blocks/s with one decimal), substituting `%s` in
/// `unit_pattern` (`betterclouds.config.unit.blocks_per_second`).
pub fn format_blocks_per_second(value: f32, unit_pattern: &str) -> String {
    let num = format!("{:.1}", value * 20.0);
    if unit_pattern.contains("%s") {
        unit_pattern.replacen("%s", &num, 1)
    } else {
        format!("{num} bps")
    }
}

/// Formats an angle in whole degrees (`-40°`).
pub fn format_degrees(value: f32) -> String {
    format!("{:.0}°", value)
}

/// Formats a float with exactly two decimal places (`1.50`).
pub fn format_two_decimals(value: f32) -> String {
    format!("{value:.2}")
}

/// Formats a plain numeric slider value: integer when `step >= 1.0`, otherwise up to 2 decimals
/// without trailing zeroes (e.g. `5.25`, `5.5`, `6`).
pub fn format_number(value: f32, step: f32) -> String {
    if step >= 1.0 {
        format!("{}", value.round() as i32)
    } else {
        let s = format!("{value:.2}");
        let trimmed = s.trim_end_matches('0').trim_end_matches('.');
        if trimmed == "-0" {
            "0".into()
        } else {
            trimmed.into()
        }
    }
}

/// Maps a Minecraft legacy formatting code (`0-9`, `a-f`) to opaque ARGB color.
pub fn mc_color_code(code: char) -> Option<u32> {
    match code.to_ascii_lowercase() {
        '0' => Some(0xFF00_0000),
        '1' => Some(0xFF00_00AA),
        '2' => Some(0xFF00_AA00),
        '3' => Some(0xFF00_AAAA),
        '4' => Some(0xFFAA_0000),
        '5' => Some(0xFFAA_00AA),
        '6' => Some(0xFFFF_AA00),
        '7' => Some(0xFFAA_AAAA),
        '8' => Some(0xFF55_5555),
        '9' => Some(0xFF55_55FF),
        'a' => Some(0xFF55_FF55),
        'b' => Some(0xFF55_FFFF),
        'c' => Some(0xFFFF_5555),
        'd' => Some(0xFFFF_55FF),
        'e' => Some(0xFFFF_FF55),
        'f' => Some(0xFFFF_FFFF),
        _ => None,
    }
}

/// Splits text containing `§` formatting codes into `(text_run, argb)` spans.
pub fn parse_formatted_runs(text: &str, default_argb: u32) -> Vec<(String, u32)> {
    let alpha = default_argb & 0xFF00_0000;
    let mut runs = Vec::new();
    let mut cur = String::new();
    let mut color = default_argb;
    let mut chars = text.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '§' {
            if let Some(&next) = chars.peek() {
                chars.next();
                if next.eq_ignore_ascii_case(&'r') {
                    if !cur.is_empty() {
                        runs.push((std::mem::take(&mut cur), color));
                    }
                    color = default_argb;
                } else if let Some(rgb) = mc_color_code(next) {
                    if !cur.is_empty() {
                        runs.push((std::mem::take(&mut cur), color));
                    }
                    color = alpha | (rgb & 0x00FF_FFFF);
                }
                // Style codes (l, o, n, m, k) are consumed silently.
                continue;
            }
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        runs.push((cur, color));
    }
    runs
}

/// Strips `§<code>` sequences for plain width measurement or fallback labels.
pub fn strip_formatting(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '§' {
            if chars.peek().is_some() {
                chars.next();
                continue;
            }
        }
        out.push(ch);
    }
    out
}

/// Measures the width of `text` ignoring `§` formatting codes.
pub fn formatted_width(draw: &dyn DrawContext, text: &str) -> f32 {
    draw.text_width(&strip_formatting(text))
}

/// Draws text containing `§` color codes at `(x, y)`.
pub fn draw_formatted_text(
    draw: &mut dyn DrawContext,
    text: &str,
    at: [f32; 2],
    default_argb: u32,
    shadow: bool,
) {
    let mut x = at[0];
    let y = at[1];
    for (run, color) in parse_formatted_runs(text, default_argb) {
        let w = draw.text_width(&run);
        draw.text(&run, [x, y], color, shadow);
        x += w;
    }
}

/// Draws formatted text horizontally centered within `[x, x + w]`.
pub fn draw_formatted_centered(
    draw: &mut dyn DrawContext,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    default_argb: u32,
    shadow: bool,
) {
    let tw = formatted_width(draw, text);
    draw_formatted_text(
        draw,
        text,
        [(x + (w - tw) * 0.5).floor(), y.floor()],
        default_argb,
        shadow,
    );
}

/// Wraps `text` (preserving explicit `\n` and active `§` color across wrapped lines) to fit
/// within `max_width` GUI pixels.
pub fn wrap_formatted_text(
    draw: &dyn DrawContext,
    text: &str,
    max_width: f32,
) -> Vec<String> {
    let limit = max_width.max(24.0);
    let mut lines = Vec::new();
    let mut active_code: Option<char> = None;

    for raw_para in text.split('\n') {
        if raw_para.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut current = String::new();
        if let Some(code) = active_code {
            current.push('§');
            current.push(code);
        }
        let mut current_has_words = false;

        for word in raw_para.split(' ') {
            let candidate = if current_has_words {
                format!("{current} {word}")
            } else {
                format!("{current}{word}")
            };

            if current_has_words && formatted_width(draw, &candidate) > limit {
                lines.push(current);
                current = String::new();
                if let Some(code) = active_code {
                    current.push('§');
                    current.push(code);
                }
                current.push_str(word);
                current_has_words = !word.is_empty();
            } else {
                current = candidate;
                if !word.is_empty() {
                    current_has_words = true;
                }
            }

            // Track last active color/reset code inside `word`.
            let mut chars = word.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '§' {
                    if let Some(&n) = chars.peek() {
                        chars.next();
                        if n.eq_ignore_ascii_case(&'r') {
                            active_code = None;
                        } else if mc_color_code(n).is_some() {
                            active_code = Some(n);
                        }
                    }
                }
            }
        }
        lines.push(current);
    }

    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatters_match_better_clouds_reference() {
        assert_eq!(format_percent(0.2), "20%");
        assert_eq!(format_percent(1.0), "100%");
        assert_eq!(format_percent(0.0), "0%");
        assert_eq!(format_percent(0.29), "29%");

        assert_eq!(format_times(1.0), "1.00x");
        assert_eq!(format_times(0.25), "0.25x");
        assert_eq!(format_times(4.0), "4.00x");

        assert_eq!(format_blocks_per_second(0.03, "%s bps"), "0.6 bps");
        assert_eq!(format_blocks_per_second(0.03, "%s блок/сек"), "0.6 блок/сек");
        assert_eq!(format_blocks_per_second(0.4, "%s bps"), "8.0 bps");

        assert_eq!(format_degrees(-40.0), "-40°");
        assert_eq!(format_degrees(0.0), "0°");
        assert_eq!(format_two_decimals(1.5), "1.50");
        assert_eq!(format_number(16.0, 1.0), "16");
        assert_eq!(format_number(5.25, 0.25), "5.25");
        assert_eq!(format_number(5.5, 0.25), "5.5");
        assert_eq!(format_number(6.0, 0.25), "6");
    }

    #[test]
    fn snap_handles_step_and_bounds() {
        assert_eq!(snap_f32(0.204, 0.0, 1.0, 0.01), 0.2);
        assert_eq!(snap_f32(5.3, 2.0, 64.0, 0.25), 5.25);
        assert_eq!(snap_f32(-5.0, 2.0, 64.0, 1.0), 2.0);
        assert_eq!(snap_i32(1, 2, 128, 1), 2);
        assert_eq!(snap_i32(130, 2, 128, 1), 128);
    }

    #[test]
    fn legacy_color_parsing_splits_rainbow_label() {
        let runs = parse_formatted_runs("§cB§6e§rPlain", 0xFFFF_FFFF);
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[0], ("B".into(), 0xFFFF_5555));
        assert_eq!(runs[1], ("e".into(), 0xFFFF_AA00));
        assert_eq!(runs[2], ("Plain".into(), 0xFFFF_FFFF));
        assert_eq!(strip_formatting("§4Vanilla§r"), "Vanilla");
    }
}
