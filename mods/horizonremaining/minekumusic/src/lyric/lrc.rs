//! LRC 解析、制作人员信息过滤、占位歌词过滤与翻译对齐（纯函数、无网络、无线程共享可变状态）。
//!
//! 对应上游 `SourceLyrics.kt` 与 `LyricsProvider.kt` 中的 LRC / translation 部分。
//! 为保证与 Kotlin 正则逐字节语义一致且零正则依赖，时间标签与人员前缀用精确 ASCII 扫描器实现。

use super::LyricLine;

/// Kotlin `String.lines()` / `lineSequence()`：按 `\n`、`\r\n`、`\r` 切分。
pub(crate) fn split_lines_kotlin(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            out.push(&text[start..i]);
            start = i + 1;
            i += 1;
        } else if bytes[i] == b'\r' {
            out.push(&text[start..i]);
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                i += 2;
            } else {
                i += 1;
            }
            start = i;
        } else {
            i += 1;
        }
    }
    out.push(&text[start..]);
    out
}

pub(crate) fn is_ascii_regex_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r')
}

/// 上游 credit 正则：`^\s*(作词|...|Arranged by)\s*[:：]`（大小写不敏感）。
pub fn is_credit(text: &str) -> bool {
    let trimmed = trim_ascii_ws_start(text);
    const KEYS: [&str; 29] = [
        "作词", "作曲", "编曲", "制作人", "制作", "混音", "母带", "和声", "吉他", "贝斯", "鼓", "弦乐", "录音", "监制", "出品", "发行", "统筹", "词", "曲",
        "op", "sp", "lyricist", "lyrics by", "composer", "composed by", "producer", "produced by", "arranger", "arranged by",
    ];
    for key in KEYS {
        if key.is_ascii() {
            let bytes = trimmed.as_bytes();
            let kb = key.as_bytes();
            if bytes.len() < kb.len() || !bytes[..kb.len()].eq_ignore_ascii_case(kb) {
                continue;
            }
            let mut p = kb.len();
            while p < bytes.len() && is_ascii_regex_space(bytes[p]) {
                p += 1;
            }
            if p < bytes.len() {
                if bytes[p] == b':' {
                    return true;
                }
                if trimmed[p..].starts_with('：') {
                    return true;
                }
            }
        } else if let Some(rest) = trimmed.strip_prefix(key) {
            let mut byte_p = 0usize;
            let rb = rest.as_bytes();
            while byte_p < rb.len() && is_ascii_regex_space(rb[byte_p]) {
                byte_p += 1;
            }
            let tail = &rest[byte_p..];
            if tail.starts_with(':') || tail.starts_with('：') {
                return true;
            }
        }
    }
    false
}

fn trim_ascii_ws_start(mut s: &str) -> &str {
    let mut start = 0;
    while start < s.len() && is_ascii_regex_space(s.as_bytes()[start]) {
        start += 1;
    }
    s = &s[start..];
    s
}

/// 上游 `staffLine` 正则：`^[^:：]{1,40}\s[:：]\s|^[^:：]{1,12}[:：]`（用于 YRC 漂移修复跳过制作名单行）。
pub(crate) fn is_staff_line(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let Some(colon_idx) = chars.iter().position(|&c| c == ':' || c == '：') else {
        return false;
    };
    if colon_idx < 1 || colon_idx > 40 {
        return false;
    }
    // 分支 2：[^:：]{1,12}[:：]
    if colon_idx <= 12 {
        return true;
    }
    // 分支 1：[^:：]{1,40}\s[:：]\s（冒号前最后一个字符为空白，冒号后紧跟空白）
    colon_idx >= 2
        && is_ascii_space_char(chars[colon_idx - 1])
        && chars.get(colon_idx + 1).is_some_and(|c| is_ascii_space_char(*c))
}

fn is_ascii_space_char(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\u{000B}' | '\u{000C}' | '\r')
}

/// 上游 `Lyrics.isPlaceholder`：滤掉网易云塞的"纯音乐，请欣赏"等提示行。
pub fn is_placeholder(text: &str) -> bool {
    let mut t = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() {
            for lc in c.to_lowercase() {
                t.push(lc);
            }
        }
    }
    if t.is_empty() {
        return false;
    }
    t == "纯音乐"
        || t.starts_with("纯音乐请欣赏")
        || t.contains("没有填词的纯音乐")
        || t == "instrumental"
        || t == "纯音乐请您欣赏"
        || t == "暂无歌词"
}

/// 解析标准 LRC（支持多时间标签前缀、`.`/`:` 百分秒/毫秒/厘秒分隔、过滤制作人员行、按时间稳定排序）。
pub fn parse_lrc(text: &str) -> Vec<LyricLine> {
    let mut out = Vec::new();
    for raw in split_lines_kotlin(text) {
        let mut rest = raw.trim();
        let mut tags = Vec::new();
        while rest.starts_with('[') {
            match parse_time_tag(rest.as_bytes()) {
                Some((consumed, ms)) => {
                    tags.push(ms);
                    rest = &rest[consumed..];
                }
                None => break,
            }
        }
        if tags.is_empty() {
            continue;
        }
        let lyric = rest.trim();
        if is_credit(lyric) {
            continue;
        }
        for t in tags {
            out.push(LyricLine::new(t, lyric, None, None));
        }
    }
    out.sort_by_key(|l| l.time_ms);
    out
}

fn parse_time_tag(b: &[u8]) -> Option<(usize, i64)> {
    if b.first().copied() != Some(b'[') {
        return None;
    }
    let mut i = 1usize;
    let m_start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let mn_len = i - m_start;
    if mn_len == 0 || mn_len > 3 || b.get(i) != Some(&b':') {
        return None;
    }
    i += 1;
    let s_start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let s_len = i - s_start;
    if s_len == 0 || s_len > 2 {
        return None;
    }
    let min: i64 = std::str::from_utf8(&b[m_start..m_start + mn_len]).ok()?.parse().ok()?;
    let sec: i64 = std::str::from_utf8(&b[s_start..s_start + s_len]).ok()?.parse().ok()?;
    let mut frac = 0i64;
    if i < b.len() && (b[i] == b'.' || b[i] == b':') {
        i += 1;
        let f_start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        let f_len = i - f_start;
        if f_len == 0 || f_len > 3 {
            return None;
        }
        let fv: i64 = std::str::from_utf8(&b[f_start..i]).ok()?.parse().ok()?;
        frac = match f_len {
            1 => fv * 100,
            2 => fv * 10,
            _ => fv,
        };
    }
    if b.get(i) != Some(&b']') {
        return None;
    }
    Some((i + 1, min * 60_000 + sec * 1_000 + frac))
}

/// 解析形如 `[start,dur]` 的无上限位数整数头（供 YRC / KRC / QRC 共用），返回 `(正文起始字节, start, dur)`。
pub(crate) fn parse_ms_duration_header(s: &str) -> Option<(usize, i64, i64)> {
    let b = s.as_bytes();
    if b.first() != Some(&b'[') {
        return None;
    }
    let mut i = 1usize;
    let s1 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == s1 || b.get(i) != Some(&b',') {
        return None;
    }
    i += 1;
    let s2 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == s2 || b.get(i) != Some(&b']') {
        return None;
    }
    let start = std::str::from_utf8(&b[s1..s2 - 1]).ok()?.parse::<i64>().ok()?;
    let dur = std::str::from_utf8(&b[s2..i]).ok()?.parse::<i64>().ok()?;
    Some((i + 1, start, dur))
}

pub fn is_real_translation(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty() && t != "//" && t.chars().any(|c| c.is_alphanumeric())
}

fn abs_diff(a: i64, b: i64) -> i64 {
    a.saturating_sub(b).saturating_abs()
}

/// 把翻译按时间对到每一句上：最近且在 1.5 秒以内、非 `//` 占位、与原文不同才挂上翻译。
pub fn with_translation(lines: &[LyricLine], trans: &[LyricLine]) -> Vec<LyricLine> {
    let mut usable: Vec<&LyricLine> = trans.iter().filter(|l| is_real_translation(&l.text)).collect();
    if usable.is_empty() {
        return lines.to_vec();
    }
    usable.sort_by_key(|l| l.time_ms);
    let times: Vec<i64> = usable.iter().map(|l| l.time_ms).collect();
    lines
        .iter()
        .map(|line| {
            let mut i = times.partition_point(|&t| t < line.time_ms);
            if i > 0 && times[i - 1] == line.time_ms {
                i -= 1;
            }
            let mut best: Option<usize> = None;
            let mut best_diff = i64::MAX;
            let candidates = [i.checked_sub(1), Some(i)];
            for j in candidates.into_iter().flatten() {
                if j >= usable.len() {
                    continue;
                }
                let d = abs_diff(usable[j].time_ms, line.time_ms);
                if best.is_none() || d < best_diff {
                    best_diff = d;
                    best = Some(j);
                }
            }
            let t = best
                .filter(|_| best_diff <= 1_500)
                .map(|j| usable[j].text.trim().to_owned());
            match t {
                Some(text) if text != line.text.trim() => LyricLine {
                    time_ms: line.time_ms,
                    text: line.text.clone(),
                    words: line.words.clone(),
                    translation: Some(text),
                },
                _ => line.clone(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lrc_multi_tags_fractions_credits_and_sorting() {
        let text = "\u{feff}[ti:Title]\n[00:05.5][00:02.50] 第二句 \n[00:01.25]第一句\n[00:10]作词: 张三\n[00:11]Lyrics by: John\n[00:12:3456] 四位小数不匹配\n";
        let lines = parse_lrc(text);
        // [00:01.25]=1250, [00:01:25]=1250? 注意 01:25 秒分是 1 分 25 秒? min=00 sec=01 frac=25 -> 1250ms; 第一标签后带空格 -> rest trim 后 lyric
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].time_ms, 1_250);
        assert_eq!(lines[0].text, "第一句");
        assert_eq!(lines[1].time_ms, 2_500);
        assert_eq!(lines[1].text, "第二句");
        assert_eq!(lines[2].time_ms, 5_500);
        assert_eq!(lines[2].text, "第二句");
    }

    #[test]
    fn placeholder_detection_and_credit_cases() {
        assert!(is_placeholder("纯音乐，请欣赏"));
        assert!(is_placeholder("没有填词的纯音乐"));
        assert!(is_placeholder("Instrumental"));
        assert!(is_placeholder("暂无歌词"));
        assert!(!is_placeholder(""), "纯空白不是占位符（上游 isPlaceholder 返回 false）");
        assert!(is_credit("  作曲 ： 王力宏"));
        assert!(is_credit("OP: Warner"));
        assert!(!is_credit("我们作词的歌"));
    }

    #[test]
    fn staff_line_patterns() {
        assert!(is_staff_line("Piano : John Smith"));
        assert!(is_staff_line("Mix:李四"));
        assert!(is_staff_line("吉他 : 小明"));
        assert!(!is_staff_line("普通的歌词没有冒号"));
        assert!(!is_staff_line("This is a very long lyric line without any role"));
    }

    #[test]
    fn translation_alignment_window_and_placeholder_rejection() {
        let lines = parse_lrc("[00:01.00]hello\n[00:05.00]world\n[00:09.00]clean");
        let trans = parse_lrc("[00:01.10]你好\n[00:06.00]//\n[00:08.00]clean\n[00:20.00]远翻译");
        let merged = with_translation(&lines, &trans);
        assert_eq!(merged[0].translation.as_deref(), Some("你好"));
        assert_eq!(merged[1].translation, None); // "//" filtered
        assert_eq!(merged[2].translation, None); // equals original text
    }

    #[test]
    fn ms_duration_header_parses_yrc_shape() {
        assert_eq!(parse_ms_duration_header("[16210,3460](a)"), Some((12, 16210, 3460)));
        assert_eq!(parse_ms_duration_header("[12,abc]"), None);
    }
}
