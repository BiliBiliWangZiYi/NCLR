//! 歌词分行（Split lines）：把挤在同一行的两句歌词拆开，短段与过近段自动并回。
//!
//! 对应上游 `LyricsProvider.kt` 中的 `object LyricSplit`。
//! 位置索引按 UTF-16 code unit 计算，与 Kotlin `String` 下标完全一致。

use super::{LyricLine, LyricWord};

const MIN_CHARS: usize = 2;
const MIN_MS: i64 = 500;

fn is_cjk_unit(u: u16) -> bool {
    u >= 0x2E80 && u != 0x3000
}

fn is_ws_unit(u: u16) -> bool {
    u16_to_char(u).is_some_and(|c| c.is_whitespace())
}

fn u16_to_char(u: u16) -> Option<char> {
    char::from_u32(u as u32)
}

/// 返回每段起始下标（UTF-16 单位），第一段是 0。
fn cuts(text: &str) -> Vec<usize> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut starts = vec![0usize];
    let mut i = 0usize;
    while i < units.len() {
        if units[i] == 0x0020 || units[i] == 0x3000 {
            let mut j = i;
            let mut full_width = false;
            while j < units.len() && (units[j] == 0x0020 || units[j] == 0x3000) {
                if units[j] == 0x3000 {
                    full_width = true;
                }
                j += 1;
            }
            // Kotlin text.substring(0, i).trimEnd().lastOrNull()：向前跳过尾部空白
            let mut k = i;
            while k > 0 && is_ws_unit(units[k - 1]) {
                k -= 1;
            }
            let prev = if k > 0 { Some(units[k - 1]) } else { None };
            let next = units.get(j).copied();
            let should_cut = prev.is_some()
                && next.is_some()
                && (full_width || (prev.is_some_and(is_cjk_unit) && next.is_some_and(is_cjk_unit)));
            if should_cut {
                starts.push(j);
            }
            i = j;
        } else {
            i += 1;
        }
    }
    starts
}

struct Seg {
    text: String,
    start_ms: i64,
    words: Option<Vec<LyricWord>>,
}

impl Seg {
    fn chars(&self) -> usize {
        self.text.encode_utf16().filter(|&u| !is_ws_unit(u)).count()
    }

    fn merge_from(&mut self, other: &Seg) {
        self.text = format!("{} {}", self.text, other.text);
        if let (Some(dst), Some(src)) = (&mut self.words, &other.words) {
            dst.extend(src.iter().cloned());
        }
    }
}

fn units_slice_to_string(units: &[u16], a: usize, b: usize) -> String {
    String::from_utf16_lossy(&units[a..b])
}

fn segments(line: &LyricLine, next_ms: Option<i64>) -> Vec<Seg> {
    if let Some(words) = &line.words {
        let full: String = words.iter().map(|w| w.text.as_str()).collect();
        let starts = cuts(&full);
        if starts.len() <= 1 {
            return Vec::new();
        }
        let mut segs: Vec<Seg> = starts
            .iter()
            .map(|_| Seg { text: String::new(), start_ms: i64::MAX, words: Some(Vec::new()) })
            .collect();
        let mut pos: usize = 0;
        for w in words {
            let u: Vec<u16> = w.text.encode_utf16().collect();
            let first_char = u.iter().position(|&unit| !is_ws_unit(unit));
            let at = pos + first_char.unwrap_or(0);
            let k = starts.partition_point(|&s| s <= at).saturating_sub(1).min(segs.len() - 1);
            if let Some(ws) = &mut segs[k].words {
                ws.push(w.clone());
            }
            if first_char.is_some() && w.start_ms < segs[k].start_ms {
                segs[k].start_ms = w.start_ms;
            }
            pos += u.len();
        }
        let mut ok: Vec<Seg> = segs
            .into_iter()
            .filter(|s| {
                s.words
                    .as_ref()
                    .is_some_and(|ws| ws.iter().any(|w| w.text.chars().any(|c| !c.is_whitespace())))
            })
            .collect();
        for sg in &mut ok {
            sg.text = sg
                .words
                .as_ref()
                .map(|ws| ws.iter().map(|w| w.text.as_str()).collect::<String>())
                .unwrap_or_default()
                .trim()
                .to_owned();
        }
        return if ok.len() <= 1 { Vec::new() } else { ok };
    }

    let text = &line.text;
    let units: Vec<u16> = text.encode_utf16().collect();
    let starts = cuts(text);
    if starts.len() <= 1 {
        return Vec::new();
    }
    let mut parts = Vec::with_capacity(starts.len());
    let mut counts = Vec::with_capacity(starts.len());
    for (i, &st) in starts.iter().enumerate() {
        let end = starts.get(i + 1).copied().unwrap_or(units.len()).min(units.len());
        let p = units_slice_to_string(&units, st.min(units.len()), end).trim().to_owned();
        let count = p.encode_utf16().filter(|&u| !is_ws_unit(u)).count();
        parts.push(p);
        counts.push(count);
    }
    let total: usize = counts.iter().sum::<usize>().max(1);
    let dur = (next_ms.unwrap_or(line.time_ms.saturating_add((total as i64) * 300)) - line.time_ms).max(0);
    let singing = (dur as f64) * 0.85;
    let mut before: usize = 0;
    parts
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let sg = Seg {
                text: p,
                start_ms: line.time_ms + ((singing * (before as f64) / (total as f64)) as i64),
                words: None,
            };
            before += counts[i];
            sg
        })
        .collect()
}

pub fn split_lyric_lines(lines: &[LyricLine]) -> Vec<LyricLine> {
    let mut out = Vec::with_capacity(lines.len());
    for (li, line) in lines.iter().enumerate() {
        if line.translation.is_some() {
            out.push(line.clone());
            continue;
        }
        let next_ms = lines.get(li + 1).map(|l| l.time_ms);
        let segs = segments(line, next_ms);
        if segs.len() <= 1 {
            out.push(line.clone());
            continue;
        }
        let mut merged: Vec<Seg> = Vec::with_capacity(segs.len());
        for sg in segs {
            if let Some(prev) = merged.last_mut() {
                if sg.chars() < MIN_CHARS || prev.chars() < MIN_CHARS || sg.start_ms - prev.start_ms < MIN_MS {
                    prev.merge_from(&sg);
                    continue;
                }
            }
            merged.push(sg);
        }
        if merged.len() > 1 {
            if let Some(nms) = next_ms {
                if nms - merged.last().map(|s| s.start_ms).unwrap_or(i64::MIN) < MIN_MS {
                    if let Some(last) = merged.pop() {
                        if let Some(prev) = merged.last_mut() {
                            prev.merge_from(&last);
                        }
                    }
                }
            }
        }
        if merged.len() <= 1 {
            out.push(line.clone());
            continue;
        }
        for sg in merged {
            out.push(LyricLine::new(sg.start_ms, sg.text, sg.words, None));
        }
    }
    out.sort_by_key(|l| l.time_ms);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cjk_lrc_splits_only_between_cjk_or_fullwidth_space() {
        let lrc = vec![
            LyricLine::new(0, "今はまだ知らない 出会ってすらいない", None, None),
            LyricLine::new(4_000, "hello world", None, None),
            LyricLine::new(8_000, "中文  English", None, None),
        ];
        let out = split_lyric_lines(&lrc);
        // 第一句拆成 2 句 + 英文不拆 1 句 + 中文与英文之间半角空格不拆 1 句 = 4 句
        assert_eq!(out.len(), 4);
        assert_eq!(out[0].text, "今はまだ知らない");
        assert_eq!(out[1].text, "出会ってすらいない");
        assert_eq!(out[0].time_ms, 0);
        assert!(out[1].time_ms > 0 && out[1].time_ms < 4_000);
        assert_eq!(out[2].text, "hello world");
        assert_eq!(out[3].text, "中文  English");
    }

    #[test]
    fn fullwidth_space_splits_even_before_latin_and_short_segments_merge() {
        let lines = vec![
            LyricLine::new(0, "中文前半句　English part", None, None),
            LyricLine::new(10_000, "下一句", None, None),
        ];
        let out = split_lyric_lines(&lines);
        assert_eq!(out.len(), 3); // 2 个拆分段 + 作为下一行输入的 "下一句"
        assert_eq!(out[0].text, "中文前半句");
        assert_eq!(out[1].text, "English part");
        assert_eq!(out[2].text, "下一句");

        // 太短 (<0.5s) 的段并回
        let tight = vec![LyricLine::new(0, "长长的前半句 啊", None, None), LyricLine::new(600, "next", None, None)];
        let out2 = split_lyric_lines(&tight);
        assert_eq!(out2.len(), 2);
        assert_eq!(out2[0].text, "长长的前半句 啊");
        assert_eq!(out2[1].text, "next");
    }

    #[test]
    fn yrc_split_uses_word_timestamps_and_translation_prevents_split() {
        let words = vec![
            LyricWord::new(0, 200, "今はまだ"),
            LyricWord::new(500, 200, "知らない "),
            LyricWord::new(800, 200, "出会って"),
            LyricWord::new(1_200, 200, "すらいない"),
        ];
        let line = LyricLine::new(0, "今はまだ知らない 出会ってすらいない", Some(words.clone()), None);
        let out = split_lyric_lines(&[line.clone(), LyricLine::new(10_000, "end", None, None)]);
        assert_eq!(out.len(), 3);
        assert_eq!(out[1].text, "出会ってすらいない");
        assert_eq!(out[1].time_ms, 800);

        let with_tr = LyricLine { translation: Some("trans".into()), ..line };
        let out2 = split_lyric_lines(&[with_tr]);
        assert_eq!(out2.len(), 1);
    }
}
