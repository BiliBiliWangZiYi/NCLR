//! 网易云逐字歌词（YRC）解析与后半截时间漂移修复。
//!
//! 对应上游 `LyricsProvider.kt` 中的 `parseYrc` / `repairYrc`。

use super::lrc::{is_credit, is_staff_line, parse_ms_duration_header, split_lines_kotlin};
use super::{LyricLine, LyricWord};

const DRIFT_MS: i64 = 10_000;

/// 解析 YRC：`[开始,时长](开始,时长,0)字(开始,时长,0)字`。`{` 开头的元信息行与时间头不符会被自然跳过。
pub fn parse_yrc(text: &str) -> Vec<LyricLine> {
    let mut out = Vec::new();
    for raw in split_lines_kotlin(text) {
        let trimmed = raw.trim();
        let Some((body_start, line_start, _dur)) = parse_ms_duration_header(trimmed) else {
            continue;
        };
        let body = &trimmed[body_start..];
        let words = scan_yrc_words(body);
        if words.is_empty() {
            continue;
        }
        let line_text: String = words.iter().map(|w| w.text.as_str()).collect::<String>().trim().to_owned();
        if line_text.is_empty() || is_credit(&line_text) {
            continue;
        }
        out.push(LyricLine::new(line_start, line_text, Some(words), None));
    }
    out.sort_by_key(|l| l.time_ms);
    out
}

/// 按正则 `\((\d+),(\d+),\d+\)([^(]*)` 的非重叠 findAll 语义扫描逐字条目。
pub(crate) fn scan_yrc_words(body: &str) -> Vec<LyricWord> {
    let bytes = body.as_bytes();
    let mut words = Vec::new();
    let mut search = 0usize;
    while search < bytes.len() {
        let Some(rel_open) = body[search..].find('(') else { break };
        let open = search + rel_open;
        // try match digits , digits , digits ) starting after '('
        let mut i = open + 1;
        let t1 = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
        if i == t1 || bytes.get(i) != Some(&b',') {
            search = open + 1;
            continue;
        }
        i += 1;
        let t2 = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
        if i == t2 || bytes.get(i) != Some(&b',') {
            search = open + 1;
            continue;
        }
        i += 1;
        let t3 = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
        if i == t3 || bytes.get(i) != Some(&b')') {
            search = open + 1;
            continue;
        }
        let start_ms: i64 = match std::str::from_utf8(&bytes[t1..t2 - 1]).ok().and_then(|s| s.parse().ok()) {
            Some(v) => v,
            None => { search = i + 1; continue; }
        };
        let dur_ms: i64 = match std::str::from_utf8(&bytes[t2..t3 - 1]).ok().and_then(|s| s.parse().ok()) {
            Some(v) => v,
            None => { search = i + 1; continue; }
        };
        let text_start = i + 1;
        let text_end = body[text_start..].find('(').map(|r| text_start + r).unwrap_or(bytes.len());
        if text_end > text_start {
            words.push(LyricWord::new(start_ms, dur_ms, &body[text_start..text_end]));
        }
        search = text_end;
    }
    words
}

fn norm_alnum(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// 修复网易云 YRC 后半截时间漂移：连续 3 句匹配到的 LRC 与 YRC 时间差超过 10 秒，
/// 则从该句 LRC 时间起切回普通 LRC 行；之前没有漂移的逐字行保留，跨切点的行去掉逐字。
pub fn repair_yrc(yrc: &[LyricLine], lrc: &[LyricLine]) -> Vec<LyricLine> {
    if yrc.is_empty() || lrc.is_empty() {
        return yrc.to_vec();
    }
    let lrc_norm: Vec<String> = lrc.iter().map(|l| norm_alnum(&l.text)).collect();
    let mut p = 0usize;
    let mut run = 0usize;
    let mut cut: i64 = -1;

    for line in yrc {
        if is_staff_line(&line.text) {
            continue;
        }
        let n = norm_alnum(&line.text);
        if n.is_empty() {
            continue;
        }
        let mut best: Option<usize> = None;
        let upper = (p + 8).min(lrc.len());
        for j in p..upper {
            if lrc_norm[j] != n {
                continue;
            }
            if let Some(b) = best {
                let d_new = (lrc[j].time_ms - line.time_ms).saturating_abs();
                let d_old = (lrc[b].time_ms - line.time_ms).saturating_abs();
                if d_new < d_old {
                    best = Some(j);
                }
            } else {
                best = Some(j);
            }
        }
        let Some(best_idx) = best else { continue };
        p = best_idx + 1;
        if (line.time_ms - lrc[best_idx].time_ms).saturating_abs() > DRIFT_MS {
            if run == 0 {
                cut = lrc[best_idx].time_ms;
            }
            run += 1;
            if run >= 3 {
                break;
            }
        } else {
            run = 0;
        }
    }

    if run < 3 {
        return yrc.to_vec();
    }

    let mut out = Vec::with_capacity(yrc.len() + lrc.len());
    for line in yrc {
        if line.time_ms >= cut {
            continue;
        }
        let cross_cut = line.words.as_ref().is_some_and(|ws| ws.iter().any(|w| w.start_ms >= cut));
        if cross_cut {
            out.push(LyricLine::new(line.time_ms, line.text.clone(), None, line.translation.clone()));
        } else {
            out.push(line.clone());
        }
    }
    for line in lrc {
        if line.time_ms >= cut {
            out.push(line.clone());
        }
    }
    out.sort_by_key(|l| l.time_ms);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyric::lrc::parse_lrc;

    #[test]
    fn yrc_parses_words_and_skips_metadata_and_credit() {
        let text = "{by:kugou}\n[16210,3460](16210,670,0)还(16880,410,0)没(17290,600,0)有\n[17000,500](17000,500,0)作词：某某\n[5000,1000](5100,300,0)hi (5400,200,0)there";
        let lines = parse_yrc(text);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time_ms, 5_000);
        assert_eq!(lines[0].text, "hi there");
        assert_eq!(lines[1].words.as_ref().unwrap().len(), 3);
        assert_eq!(lines[1].words.as_ref().unwrap()[1].start_ms, 16_880);
    }

    #[test]
    fn repair_yrc_switches_to_lrc_after_three_drifted_lines() {
        let yrc_text = concat!(
            "[1000,500](1000,200,0)one(1200,200,0) two\n",
            "[2000,500](2000,200,0)thr(2200,200,0)ee\n",
            "[3000,500](3000,200,0)fo(3200,200,0)ur\n",
            // drift starts at 50000
            "[50000,500](50000,200,0)f(50200,200,0)ive\n",
            "[51500,500](51500,200,0)six\n",
            "[53000,500](53000,200,0)se(53200,200,0)ven\n",
            // extra yrc line after cut that should be dropped in favor of lrc
            "[90000,500](90000,200,0)eight\n"
        );
        let lrc_text = "[00:01.00]one two\n[00:02.00]three\n[00:03.00]four\n[00:04.50]five\n[00:06.00]six\n[00:07.50]seven\n[00:08.80]eight\n";
        let yrc = parse_yrc(yrc_text);
        let lrc = parse_lrc(lrc_text);
        let fixed = repair_yrc(&yrc, &lrc);
        assert!(fixed.iter().all(|l| l.time_ms < 10_000));
        assert!(fixed.last().unwrap().time_ms >= 8_800);
        // lines after 4500 come from LRC with words=None
        assert!(fixed.iter().filter(|l| l.time_ms >= 4_500).all(|l| l.words.is_none()));
        assert!(fixed.iter().take_while(|l| l.time_ms < 4_500).all(|l| l.words.is_some()));
    }

    #[test]
    fn repair_yrc_keeps_original_when_drift_below_three_lines() {
        let yrc = parse_yrc("[1000,500](1000,200,0)one\n[50000,500](50000,200,0)two\n");
        let lrc = parse_lrc("[00:01.00]one\n[00:02.00]two\n");
        let fixed = repair_yrc(&yrc, &lrc);
        assert_eq!(fixed, yrc);
    }
}
