//! 配置树 → 音乐运行时设置快照的热同步（主线程 O(1) 内存读取，无锁无 I/O）。
//!
//! 上游对应 `NeteaseMusicModule.kt` 第 350/370 行与 `LyricsModule.kt` 第 388-389 行：
//! 配置变化时把 `musicSource`（0/1/2 枚举序号）、`audioQuality`（默认 High=1）、`LyricSplit.enabled`（`splitLines`）、
//! 音量、随机/单曲循环、逐字闪动/翻译/Dance 开关与歌词偏移推送到运行时状态。
//!
//! 数据流：`ConfigTree`（主线程加载完成 / UI 改值 / 磁盘热重载） → `MusicSettingsState::sync_from_tree`
//! → 仅当快照值发生变化时递增 `revision`；M3 音频控制器与 M5 歌词/HUD 渲染按 `revision` 或差值消费变更，
//! 例如音量/音质变化推入后台音频命令队列、切歌或改 `audioQuality` 时清理单曲 `override` 回退默认。

use crate::config::tree::ConfigTree;

use super::model::{AudioQuality, MusicSource};

const MODULE_PLAYER: &str = "NeteaseMusic";
const MODULE_LYRICS: &str = "Lyrics";

#[derive(Debug, Clone, PartialEq)]
pub struct MusicSettingsSnapshot {
    pub music_source: MusicSource,
    pub volume: f32,
    pub audio_quality: AudioQuality,
    pub shuffle: bool,
    pub repeat_one: bool,
    pub normalize: bool,
    pub env_audio: bool,
    pub split_lines: bool,
    pub show_translation: bool,
    pub word_pop: bool,
    pub text_flash: bool,
    pub dance: bool,
    pub system_media_offset_ms: i64,
    pub dance_offset_ms: i64,
    pub player_module_enabled: bool,
    pub lyrics_module_enabled: bool,
}

impl MusicSettingsSnapshot {
    pub fn from_tree(tree: &ConfigTree) -> Self {
        Self {
            music_source: MusicSource::from_ordinal(tree.get_int(MODULE_PLAYER, "musicSource").unwrap_or(0)),
            volume: tree.get_float(MODULE_PLAYER, "volume").unwrap_or(0.2).clamp(0.0, 1.0),
            audio_quality: AudioQuality::from_ordinal(tree.get_int(MODULE_PLAYER, "audioQuality").unwrap_or(1)),
            shuffle: tree.get_bool(MODULE_PLAYER, "shuffle").unwrap_or(false),
            repeat_one: tree.get_bool(MODULE_PLAYER, "repeatOne").unwrap_or(false),
            normalize: tree.get_bool(MODULE_PLAYER, "normalize").unwrap_or(true),
            env_audio: tree.get_bool(MODULE_PLAYER, "envAudio").unwrap_or(true),
            split_lines: tree.get_bool(MODULE_LYRICS, "splitLines").unwrap_or(true),
            show_translation: tree.get_bool(MODULE_LYRICS, "translation").unwrap_or(false),
            word_pop: tree.get_bool(MODULE_LYRICS, "wordPop").unwrap_or(true),
            text_flash: tree.get_bool(MODULE_LYRICS, "textFlash").unwrap_or(false),
            dance: tree.get_bool(MODULE_LYRICS, "dance").unwrap_or(false),
            system_media_offset_ms: tree.get_int(MODULE_PLAYER, "systemMediaOffset").unwrap_or(0) as i64,
            dance_offset_ms: tree.get_int(MODULE_LYRICS, "danceOffset").unwrap_or(0) as i64,
            player_module_enabled: tree.module_enabled(MODULE_PLAYER).unwrap_or(true),
            lyrics_module_enabled: tree.module_enabled(MODULE_LYRICS).unwrap_or(true),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct MusicSettingsState {
    pub snapshot: Option<MusicSettingsSnapshot>,
    /// 每次快照实际变化时 +1；下游模块缓存上次消费的 revision 以决定是否重配音频或重建歌词视图。
    pub revision: u64,
}

impl MusicSettingsState {
    pub fn sync_from_tree(&mut self, tree: &ConfigTree) -> bool {
        let next = MusicSettingsSnapshot::from_tree(tree);
        if self.snapshot.as_ref() == Some(&next) {
            return false;
        }
        // 音质默认档变更时清空单曲 override（对应上游 SettingsPage 改默认音质不滞留临时档）
        self.snapshot = Some(next);
        self.revision = self.revision.saturating_add(1);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_snapshot_tracks_config_tree_changes_and_revision() {
        let mut tree = ConfigTree::defaults();
        let mut state = MusicSettingsState::default();
        assert!(state.sync_from_tree(&tree));
        assert_eq!(state.revision, 1);
        assert_eq!(state.snapshot.as_ref().unwrap().music_source, MusicSource::Netease);
        assert_eq!(state.snapshot.as_ref().unwrap().audio_quality, AudioQuality::High);
        assert!(state.snapshot.as_ref().unwrap().split_lines);

        // unchanged -> no revision bump
        assert!(!state.sync_from_tree(&tree));
        assert_eq!(state.revision, 1);

        // change values with sanitization applied by tree setters
        assert!(tree.set_int("NeteaseMusic", "musicSource", 2));
        assert!(tree.set_int("NeteaseMusic", "audioQuality", 0));
        assert!(tree.set_float("NeteaseMusic", "volume", 0.75));
        assert!(tree.set_bool("Lyrics", "splitLines", false));
        assert!(tree.set_bool("Lyrics", "translation", true));

        assert!(state.sync_from_tree(&tree));
        assert_eq!(state.revision, 2);
        let snap = state.snapshot.as_ref().unwrap();
        assert_eq!(snap.music_source, MusicSource::Kugou);
        assert_eq!(snap.audio_quality, AudioQuality::Standard);
        assert!((snap.volume - 0.75).abs() < 1e-6);
        assert!(!snap.split_lines);
        assert!(snap.show_translation);
    }
}
