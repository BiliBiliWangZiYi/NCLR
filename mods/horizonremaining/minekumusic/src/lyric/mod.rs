//! 歌词核心类型与统一入口。
//!
//! 对应上游 `LyricsProvider.kt` 中的 `LyricWord`、`LyricLine`、`Lyrics` 类。
//! 线程安全设计：上游用全局 `@Volatile var LyricSplit.enabled` 切换分行视图；
//! 本移植避免全局可变静态，把 `split_lines` 由配置快照显式传给 `lyrics.lines(split_enabled)`，
//! 初始化时一次性预算 `raw` 与 `split` 两份不可变列表，渲染线程只读引用、零锁零分配。

pub mod krc;
mod lrc;
pub mod netease_json;
pub mod qrc;
mod qrc_tables;
pub mod split;
pub mod timing;
pub mod yrc;

pub use lrc::{is_credit, is_placeholder, parse_lrc, with_translation};
pub use netease_json::parse_netease_lyric_json;
pub use split::split_lyric_lines;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricWord {
    pub start_ms: i64,
    pub dur_ms: i64,
    pub text: String,
}

impl LyricWord {
    pub fn new(start_ms: i64, dur_ms: i64, text: impl Into<String>) -> Self {
        Self { start_ms, dur_ms, text: text.into() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricLine {
    pub time_ms: i64,
    pub text: String,
    pub words: Option<Vec<LyricWord>>,
    pub translation: Option<String>,
}

impl LyricLine {
    pub fn new(time_ms: i64, text: impl Into<String>, words: Option<Vec<LyricWord>>, translation: Option<String>) -> Self {
        Self { time_ms, text: text.into(), words, translation }
    }
}

/// 一组歌词（构造时过滤占位提示并预计算拆行版本）。
#[derive(Debug, Clone)]
pub struct Lyrics {
    pub source_name: String,
    raw: Vec<LyricLine>,
    split: Vec<LyricLine>,
}

impl Lyrics {
    pub fn new(raw_lines: Vec<LyricLine>, source_name: impl Into<String>) -> Self {
        let raw: Vec<LyricLine> = raw_lines.into_iter().filter(|l| !is_placeholder(&l.text)).collect();
        let split = split::split_lyric_lines(&raw);
        Self { source_name: source_name.into(), raw, split }
    }

    pub fn lines(&self, split_enabled: bool) -> &[LyricLine] {
        if split_enabled { &self.split } else { &self.raw }
    }

    pub fn is_empty(&self, split_enabled: bool) -> bool {
        self.lines(split_enabled).is_empty()
    }

    /// 二分查找最后一句开始时间 `<= pos` 的行下标，找不到返回 `None`（上游 `indexAt` 返回 -1）。
    pub fn index_at(&self, pos: i64, split_enabled: bool) -> Option<usize> {
        index_at_in(self.lines(split_enabled), pos)
    }
}

pub fn index_at_in(lines: &[LyricLine], pos: i64) -> Option<usize> {
    if lines.is_empty() || lines[0].time_ms > pos {
        return None;
    }
    let mut lo = 0usize;
    let mut hi = lines.len(); // exclusive
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if lines[mid].time_ms <= pos {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo.checked_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lyrics_filters_placeholder_and_index_at_binary_search() {
        let raw = vec![
            LyricLine::new(500, "纯音乐，请欣赏", None, None),
            LyricLine::new(0, "第一句", None, None),
            LyricLine::new(1_000, "第二句", None, None),
        ];
        let l = Lyrics::new(raw, "test");
        assert_eq!(l.lines(false).len(), 2);
        assert_eq!(l.index_at(100, false), Some(0));
        assert_eq!(l.index_at(1_500, false), Some(1));
        assert_eq!(l.index_at(100, true).map(|i| l.lines(true)[i].text.as_str()), Some("第一句"));
        assert_eq!(l.index_at(-5, false), None);
    }
}
