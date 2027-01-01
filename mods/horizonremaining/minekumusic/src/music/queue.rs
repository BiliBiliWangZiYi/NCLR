//! 播放队列与队列编辑语义（纯内存状态机，不含声卡 I/O）。
//!
//! 对应上游 `common/core/src/main/kotlin/me/sorihiko/dango/music/MusicPlayer.kt` 中的：
//! `State`、`QueueAdd`、`queue`/`index`/`upNext`、`canEditQueue`、`insertNext`、`enqueue`、
//! `playIndex`（取模循环）、`playNext`、`growQueue`（前缀增长拼接）。
//!
//! 数据流：UI 或网络指令 → 主线程 `QueueModel` 方法返回 `QueueAdd` / 切歌后的新 `index`
//! → M3 播放控制器据此发起后台 URL 解析与音频流加载；队列本身不直接触碰声卡或网络。

use super::model::Track;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    Stopped,
    Loading,
    Playing,
    Paused,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueAdd {
    Added,
    Already,
    Started,
    Refused,
}

/// 影响「能否编辑本地队列」的外部环境（对应 `external` / `ServerMusic.joined` / `followMode`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QueueEnvironment {
    pub external: bool,
    pub server_joined: bool,
    pub follow_mode: bool,
}

#[derive(Debug, Clone)]
pub struct QueueModel {
    queue: Vec<Track>,
    index: i64,
    up_next: Vec<String>,
    pub state: PlaybackState,
    pub environment: QueueEnvironment,
}

impl Default for QueueModel {
    fn default() -> Self {
        Self::new()
    }
}

impl QueueModel {
    pub fn new() -> Self {
        Self {
            queue: Vec::new(),
            index: -1,
            up_next: Vec::new(),
            state: PlaybackState::Stopped,
            environment: QueueEnvironment::default(),
        }
    }

    pub fn queue(&self) -> &[Track] {
        &self.queue
    }

    pub fn index(&self) -> i64 {
        self.index
    }

    pub fn up_next(&self) -> &[String] {
        &self.up_next
    }

    pub fn active(&self) -> bool {
        matches!(self.state, PlaybackState::Playing | PlaybackState::Paused | PlaybackState::Loading)
    }

    pub fn current(&self) -> Option<&Track> {
        let i = usize::try_from(self.index).ok()?;
        self.queue.get(i)
    }

    pub fn can_edit_queue(&self) -> bool {
        !(self.environment.external || self.environment.server_joined || self.environment.follow_mode)
    }

    fn start_with(&mut self, track: &Track) -> QueueAdd {
        self.queue = vec![track.clone()];
        self.up_next.clear();
        self.index = 0;
        QueueAdd::Started
    }

    /// 下一首播放：插在当前这首后面且不打断正在放的歌；已在队列里的同 key 曲目先移过来，不重复出现。
    pub fn insert_next<F>(&mut self, track: &Track, can_play: F) -> QueueAdd
    where
        F: FnOnce(&Track) -> bool,
    {
        if !self.can_edit_queue() || !can_play(track) {
            return QueueAdd::Refused;
        }
        if !self.active() || self.index < 0 || self.index as usize >= self.queue.len() {
            return self.start_with(track);
        }
        let idx = self.index as usize;
        if self.queue[idx].key() == track.key() {
            return QueueAdd::Already;
        }
        let cur = (0..idx).filter(|&i| self.queue[i].key() != track.key()).count();
        let rest: Vec<Track> = self
            .queue
            .iter()
            .enumerate()
            .filter(|(i, t)| *i == idx || t.key() != track.key())
            .map(|(_, t)| t.clone())
            .collect();
        let mut merged = Vec::with_capacity(rest.len() + 1);
        merged.extend_from_slice(&rest[..cur + 1]);
        merged.push(track.clone());
        merged.extend_from_slice(&rest[cur + 1..]);
        self.queue = merged;
        self.index = cur as i64;
        let key = track.key();
        self.up_next.retain(|k| k != &key);
        self.up_next.insert(0, key);
        QueueAdd::Added
    }

    /// 加到播放列表末尾；不打断当前播放，已在队列里则返回 `Already`。
    pub fn enqueue<F>(&mut self, track: &Track, can_play: F) -> QueueAdd
    where
        F: FnOnce(&Track) -> bool,
    {
        if !self.can_edit_queue() || !can_play(track) {
            return QueueAdd::Refused;
        }
        if !self.active() || self.index < 0 || self.index as usize >= self.queue.len() {
            return self.start_with(track);
        }
        let key = track.key();
        if self.queue.iter().any(|t| t.key() == key) {
            return QueueAdd::Already;
        }
        self.queue.push(track.clone());
        QueueAdd::Added
    }

    /// 选择队列中第 `i` 首（按队列长度取模循环），返回选中的曲目克隆供加载线程使用。
    pub fn select_index(&mut self, i: i64) -> Option<Track> {
        let len = self.queue.len() as i64;
        if len == 0 {
            return None;
        }
        let idx = ((i % len) + len) % len;
        self.index = idx;
        let track = self.queue[idx as usize].clone();
        let key = track.key();
        self.up_next.retain(|k| k != &key);
        self.state = PlaybackState::Loading;
        Some(track)
    }

    /// 房主代播成员点的歌：插在当前这首后面并立即切到这首。
    pub fn play_next_immediate(&mut self, track: &Track) -> Option<Track> {
        if self.queue.is_empty() || self.index < 0 || self.index as usize >= self.queue.len() {
            self.queue = vec![track.clone()];
            self.index = 0;
        } else {
            let pos = (self.index as usize) + 1;
            self.queue.insert(pos, track.clone());
            self.index += 1;
        }
        self.up_next.retain(|k| k != &track.key());
        self.state = PlaybackState::Loading;
        Some(track.clone())
    }

    /// 歌单还在分页加载时把队列扩展为更长的版本：仅当当前队列与 `from` 前缀完全一致、
    /// 且 `to` 以 `from` 为前缀时替换，保持当前播放曲目与 `index` 不变（对应上游引用相等 + 前缀校验语义）。
    pub fn grow_queue(&mut self, from: &[Track], to: Vec<Track>) -> bool {
        if self.queue.len() != from.len() || to.len() <= from.len() {
            return false;
        }
        for (a, b) in self.queue.iter().zip(from.iter()) {
            if a.key() != b.key() {
                return false;
            }
        }
        for (a, b) in from.iter().zip(to.iter()) {
            if a.key() != b.key() {
                return false;
            }
        }
        self.queue = to;
        true
    }

    pub fn stop(&mut self) {
        self.state = PlaybackState::Stopped;
        self.index = -1;
    }

    /// 一起听恢复队列：校验 `saved_index`，返回恢复后待加载的曲目（若仅记录暂停位置由调用方处理）。
    pub fn restore(&mut self, tracks: Vec<Track>, saved_index: i64) -> Option<Track> {
        self.queue = tracks;
        let len = self.queue.len();
        if len == 0 || saved_index < 0 || saved_index as usize >= len {
            self.stop();
            return None;
        }
        self.index = saved_index;
        self.up_next.clear();
        let track = self.queue[saved_index as usize].clone();
        Some(track)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::model::MusicSource;

    fn track(id: i64) -> Track {
        Track::new(id, format!("s{id}"), vec![], 120_000, String::new(), MusicSource::Netease, id.to_string(), id.to_string(), String::new())
    }

    #[test]
    fn queue_insert_next_dedups_and_keeps_current_position() {
        let mut q = QueueModel::new();
        let t1 = track(1);
        let t2 = track(2);
        let t3 = track(3);
        // 未在播放时入队直接开始
        assert_eq!(q.enqueue(&t1, |_| true), QueueAdd::Started);
        q.select_index(0);
        q.queue.push(t2.clone());
        q.queue.push(t3.clone());
        q.index = 0;

        // 把第 2 首 t3 插到当前 t1 后面 -> 顺序变为 t1, t3, t2，当前仍是 t1
        assert_eq!(q.insert_next(&t3, |_| true), QueueAdd::Added);
        let keys: Vec<String> = q.queue().iter().map(|t| t.key()).collect();
        assert_eq!(keys, vec![t1.key(), t3.key(), t2.key()]);
        assert_eq!(q.index(), 0);
        assert_eq!(q.up_next(), &[t3.key()][..]);

        // 把已存在的 t2 再插到下一首 -> 去重移动，不重复出现
        assert_eq!(q.insert_next(&t2, |_| true), QueueAdd::Added);
        assert_eq!(q.queue().len(), 3);
        assert_eq!(q.queue()[1].id, 2);
        // 正在放这首自己 -> Already
        assert_eq!(q.insert_next(&t1, |_| true), QueueAdd::Already);
    }

    #[test]
    fn queue_play_index_wraps_and_env_locks_editing() {
        let mut q = QueueModel::new();
        q.restore(vec![track(10), track(20), track(30)], 1).expect("restore");
        let prev = q.select_index(-1).expect("wrap");
        assert_eq!(prev.id, 30);
        let next = q.select_index(3).expect("wrap pos");
        assert_eq!(next.id, 10);
        assert_eq!(q.state, PlaybackState::Loading);

        q.environment.follow_mode = true;
        assert!(!q.can_edit_queue());
        assert_eq!(q.enqueue(&track(99), |_| true), QueueAdd::Refused);
        assert_eq!(q.insert_next(&track(99), |_| true), QueueAdd::Refused);
        // can_play = false（例如一起听不允许共享酷狗云盘私人曲目）-> Refused
        q.environment.follow_mode = false;
        assert_eq!(q.enqueue(&track(99), |_| false), QueueAdd::Refused);
    }

    #[test]
    fn grow_queue_only_extends_matching_prefix() {
        let mut q = QueueModel::new();
        let first = vec![track(1), track(2)];
        q.restore(first.clone(), 1).unwrap();
        // wrong current snapshot -> false
        assert!(!q.grow_queue(&[track(9)], vec![track(9), track(8)]));
        // non-matching extension -> false
        assert!(!q.grow_queue(&first, vec![track(1), track(99), track(3)]));
        // valid extension keeps index and grows queue
        assert!(q.grow_queue(&first, vec![track(1), track(2), track(3)]));
        assert_eq!(q.index(), 1);
        assert_eq!(q.queue().len(), 3);
    }

    #[test]
    fn restore_rejects_out_of_range_index() {
        let mut q = QueueModel::new();
        assert!(q.restore(vec![track(1)], 5).is_none());
        assert_eq!(q.state, PlaybackState::Stopped);
        assert_eq!(q.index(), -1);
    }
}
