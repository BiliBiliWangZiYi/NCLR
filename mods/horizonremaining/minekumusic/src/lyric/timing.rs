//! 歌词字符时间轴（用于 3D 歌词逐字点亮 / 文闪 word-pop 动画）与分词。
//!
//! 对应上游 `LyricsModule.kt` 中的 `splitWords` 与 `charTimes`：
//! - 有逐字歌词时用每个词真实 `startMs - line.timeMs`（负值钳到 0）；
//! - 普通 LRC 按英文空格分词、中日韩每两个字一组，`dur * 0.75` 或 `词数 * 330ms` 取小值均匀铺开。

use super::LyricLine;

pub fn split_words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut cjk = 0usize;
    let flush = |out: &mut Vec<String>, buf: &mut String, cjk: &mut usize| {
        if !buf.is_empty() {
            out.push(std::mem::take(buf));
        }
        *cjk = 0;
    };

    for c in text.chars() {
        if c.is_whitespace() {
            flush(&mut out, &mut buf, &mut cjk);
        } else if (c as u32) >= 0x2E80 {
            if !buf.is_empty() && cjk == 0 {
                flush(&mut out, &mut buf, &mut cjk);
            }
            buf.push(c);
            cjk += 1;
            if cjk >= 2 {
                flush(&mut out, &mut buf, &mut cjk);
            }
        } else {
            if cjk > 0 {
                flush(&mut out, &mut buf, &mut cjk);
            }
            buf.push(c);
        }
    }
    flush(&mut out, &mut buf, &mut cjk);
    out
}

fn non_ws_utf16_count(s: &str) -> usize {
    s.chars().filter(|c| !c.is_whitespace()).map(|c| c.len_utf16()).sum()
}

/// 每个非空白字符的出现时间（相对行开始时间的毫秒偏移，长度按 UTF-16 单位展开与上游 Char 迭代一致）。
pub fn char_times(line: &LyricLine, next_ms: i64) -> Vec<i64> {
    let mut times = Vec::new();
    if let Some(words) = &line.words {
        for w in words {
            let at = (w.start_ms - line.time_ms).max(0);
            let count = non_ws_utf16_count(&w.text);
            for _ in 0..count {
                times.push(at);
            }
        }
    } else {
        let toks = split_words(&line.text);
        let dur = (next_ms - line.time_ms).max(300);
        let span = ((dur as f64) * 0.75).min(toks.len() as f64 * 330.0);
        let denom = toks.len().max(1) as f64;
        for (i, t) in toks.iter().enumerate() {
            let at = ((span * (i as f64)) / denom) as i64;
            let count = t.encode_utf16().count();
            for _ in 0..count {
                times.push(at);
            }
        }
    }
    times
}

/// 计算给定播放位置（歌曲绝对毫秒）在某行内的逐字高亮进度：返回 `(激活字下标, 当前字 0..1 进度)`。
/// 无逐字时间返回 `None`，由渲染层按行进度处理。
pub fn word_progress_at(words: &[super::LyricWord], pos_ms: i64) -> Option<(usize, f32)> {
    let mut current: Option<usize> = None;
    for (i, w) in words.iter().enumerate() {
        if w.start_ms <= pos_ms {
            current = Some(i);
        } else {
            break;
        }
    }
    current.map(|idx| {
        let w = &words[idx];
        let frac = if w.dur_ms <= 0 { 1.0 } else { ((pos_ms - w.start_ms) as f64 / w.dur_ms as f64).clamp(0.0, 1.0) as f32 };
        (idx, frac)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyric::LyricWord;

    #[test]
    fn split_words_cjk_pairs_and_latin_spaces() {
        assert_eq!(split_words("hello world 今はまだabc世界です"), vec!["hello", "world", "今は", "まだ", "abc", "世界", "です"]);
        assert_eq!(split_words("  "), Vec::<String>::new());
    }

    #[test]
    fn char_times_yrc_uses_real_word_starts_and_lrc_estimates() {
        let line = LyricLine::new(1000, "hello 世界", Some(vec![
            LyricWord::new(1100, 300, "hello"),
            LyricWord::new(1500, 300, "世界"),
        ]), None);
        let t = char_times(&line, 3000);
        assert_eq!(t, vec![100, 100, 100, 100, 100, 500, 500]);

        let lrc = LyricLine::new(0, "one two", None, None);
        let lt = char_times(&lrc, 2000); // span = min(1500, 2*330=660) -> 0..; 6 non-ws chars
        assert_eq!(lt.len(), 6);
        assert!(lt.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn word_progress_clamps_and_selects_latest_started_word() {
        let ws = vec![LyricWord::new(0, 200, "a"), LyricWord::new(500, 500, "b")];
        assert_eq!(word_progress_at(&ws, 100), Some((0, 0.5)));
        assert_eq!(word_progress_at(&ws, 750).map(|(i, _)| i), Some(1));
        assert_eq!(word_progress_at(&ws, 2000), Some((1, 1.0)));
        assert_eq!(word_progress_at(&[], 10), None);
    }
}
