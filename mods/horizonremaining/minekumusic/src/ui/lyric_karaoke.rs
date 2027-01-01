//! Karaoke per-character progress shared by Now Playing, in-game HUD and 3D world lyrics.

use crate::lyric::LyricLine;

/// Fractional number of non-whitespace characters sung by `pos_ms` within the current line.
pub fn sung_char_units(line: &LyricLine, next_ms: i64, pos_ms: i64) -> f32 {
    if pos_ms <= line.time_ms {
        return 0.0;
    }
    if let Some(words) = &line.words {
        if !words.is_empty() {
            // Count non-whitespace UTF-16 units per word, matching `char_times` granularity.
            let counts: Vec<usize> = words.iter().map(|w| w.text.chars().filter(|c| !c.is_whitespace()).map(char::len_utf16).sum()).collect();
            let total: usize = counts.iter().sum();
            if total == 0 {
                return 0.0;
            }
            let mut sung = 0.0f32;
            for (i, w) in words.iter().enumerate() {
                let dur = (w.dur_ms as f32).max(1.0);
                let frac = ((pos_ms - w.start_ms) as f32 / dur).clamp(0.0, 1.0);
                sung += counts[i] as f32 * frac;
            }
            return sung.clamp(0.0, total as f32);
        }
    }
    // Non-word-synced line: distribute characters across ~75% of line span (mirrors `char_times` fallback).
    let total: usize = line.text.chars().filter(|c| !c.is_whitespace()).map(char::len_utf16).sum();
    if total == 0 {
        return 0.0;
    }
    let span = (next_ms - line.time_ms).max(300) as f32 * 0.75;
    ((pos_ms - line.time_ms) as f32 / span.max(1.0)).clamp(0.0, 1.0) * total as f32
}

/// Width in logical pixels of the sung portion of `line` at `size` (using `measure` closure over text).
pub fn karaoke_clip_width(line: &LyricLine, next_ms: i64, pos_ms: i64, size: f32, measure: &dyn Fn(&str, f32) -> f32) -> f32 {
    let sung = sung_char_units(line, next_ms, pos_ms);
    if sung <= 0.01 {
        return 0.0;
    }
    let mut prefix = String::new();
    let mut used = 0.0f32;
    let mut partial: Option<(char, f32)> = None;
    for ch in line.text.chars() {
        if ch.is_whitespace() {
            if used <= sung {
                prefix.push(ch);
            }
            continue;
        }
        let u = ch.len_utf16() as f32;
        if used >= sung {
            break;
        }
        if used + u <= sung {
            prefix.push(ch);
            used += u;
        } else {
            let frac = ((sung - used) / u).clamp(0.0, 1.0);
            partial = Some((ch, frac));
            break;
        }
    }
    let base = measure(&prefix, size);
    match partial {
        Some((ch, frac)) => {
            let mut one = String::new();
            one.push(ch);
            base + measure(&one, size) * frac
        }
        None => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyric::LyricWord;

    #[test]
    fn word_synced_progress_accumulates_across_words() {
        let words = vec![LyricWord::new(1000, 500, "你"), LyricWord::new(1500, 500, "好")];
        let line = LyricLine::new(1000, "你好", Some(words), None);
        assert_eq!(sung_char_units(&line, 2500, 900), 0.0);
        assert!((sung_char_units(&line, 2500, 1250) - 0.5).abs() < 0.01);
        assert!((sung_char_units(&line, 2500, 1750) - 1.5).abs() < 0.01);
        assert_eq!(sung_char_units(&line, 2500, 3000), 2.0);
    }

    #[test]
    fn unsynced_line_uses_line_span() {
        let line = LyricLine::new(1000, "abcd", None, None);
        let s = sung_char_units(&line, 5000, 2500);
        assert!(s > 1.0 && s < 3.0);
    }

    #[test]
    fn clip_width_monotonic_in_time() {
        let words = vec![LyricWord::new(1000, 500, "ab"), LyricWord::new(1500, 500, "cd")];
        let line = LyricLine::new(1000, "ab cd", Some(words), None);
        let m = |s: &str, size: f32| s.chars().count() as f32 * size;
        let w1 = karaoke_clip_width(&line, 2500, 1200, 10.0, &m);
        let w2 = karaoke_clip_width(&line, 2500, 1700, 10.0, &m);
        assert!(w1 > 0.0 && w2 > w1);
    }
}
