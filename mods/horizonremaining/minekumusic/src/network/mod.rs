//! 网络通道声明与原始入站帧缓冲（阶段二骨架层）。
//!
//! - `dangomusic:channel` 通过 Horizon `PayloadRegistrar::play_raw` 声明为原始插件通道：
//!   不参与 Horizon 模组协商，兼容 Paper / Folia / Velocity 上安装的 AllMusic / MineKUmusic 服务端插件；
//! - `dangomusic:party` 同样声明为原始通道（若后续 LAN 直连启用）。
//! - 入站帧只在此按通道有界缓存（有容量与单帧字节上限，溢出丢弃并计数，绝不无限占内存），
//!   具体的 `MusicProtocol` 21 字节分片重组与 JSON 编解码在阶段三协议模块接入消费队列。

pub mod protocol;
pub mod server_download;
pub mod server_music;
pub mod party;

use std::collections::{BTreeMap, VecDeque};

use mod_api::{PayloadId, Registrar};

pub const MUSIC_CHANNEL: &str = "dangomusic:channel";
pub const PARTY_CHANNEL: &str = "dangomusic:party";
pub const REGISTER_VERSION: &str = "1";

/// 上游 `MusicProtocol.MAX_MESSAGE`（1 MiB）作为单帧硬上限预检。
pub const MAX_FRAME_BYTES: usize = 1_048_576;
pub const MAX_QUEUED_PER_CHANNEL: usize = 128;

pub fn register_payload_channels(r: &mut dyn Registrar) {
    let mut handlers = r.payload_handlers();
    let mut registrar = handlers.registrar(REGISTER_VERSION);
    registrar.play_raw(PayloadId(MUSIC_CHANNEL.to_owned()), None);
    registrar.play_raw(PayloadId(PARTY_CHANNEL.to_owned()), None);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InboundStats {
    pub queued_music: usize,
    pub queued_party: usize,
    pub dropped_unknown_channel: u64,
    pub dropped_too_large: u64,
    pub dropped_queue_full: u64,
}

pub struct InboundBuffer {
    queues: BTreeMap<String, VecDeque<Vec<u8>>>,
    dropped_unknown_channel: u64,
    dropped_too_large: u64,
    dropped_queue_full: u64,
}

impl Default for InboundBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl InboundBuffer {
    pub fn new() -> Self {
        let mut queues = BTreeMap::new();
        queues.insert(MUSIC_CHANNEL.to_owned(), VecDeque::new());
        queues.insert(PARTY_CHANNEL.to_owned(), VecDeque::new());
        Self {
            queues,
            dropped_unknown_channel: 0,
            dropped_too_large: 0,
            dropped_queue_full: 0,
        }
    }

    pub fn is_tracked_channel(channel: &str) -> bool {
        channel == MUSIC_CHANNEL || channel == PARTY_CHANNEL
    }

    /// 纯内存、O(1) 的入队操作；超容量立即丢弃并计数，绝不阻塞网络接收线程。
    pub fn push(&mut self, channel: &str, data: Vec<u8>) -> bool {
        if !Self::is_tracked_channel(channel) {
            self.dropped_unknown_channel = self.dropped_unknown_channel.saturating_add(1);
            return false;
        }
        if data.len() > MAX_FRAME_BYTES {
            self.dropped_too_large = self.dropped_too_large.saturating_add(1);
            return false;
        }
        if let Some(queue) = self.queues.get_mut(channel) {
            if queue.len() >= MAX_QUEUED_PER_CHANNEL {
                self.dropped_queue_full = self.dropped_queue_full.saturating_add(1);
                return false;
            }
            queue.push_back(data);
            return true;
        }
        false
    }

    pub fn pop(&mut self, channel: &str) -> Option<Vec<u8>> {
        self.queues.get_mut(channel).and_then(VecDeque::pop_front)
    }

    pub fn stats(&self) -> InboundStats {
        InboundStats {
            queued_music: self
                .queues
                .get(MUSIC_CHANNEL)
                .map(VecDeque::len)
                .unwrap_or(0),
            queued_party: self
                .queues
                .get(PARTY_CHANNEL)
                .map(VecDeque::len)
                .unwrap_or(0),
            dropped_unknown_channel: self.dropped_unknown_channel,
            dropped_too_large: self.dropped_too_large,
            dropped_queue_full: self.dropped_queue_full,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_known_channels_and_rejects_unknown() {
        let mut buf = InboundBuffer::new();
        assert!(buf.push(MUSIC_CHANNEL, vec![1, 2, 3]));
        assert!(!buf.push("other:channel", vec![1]));
        assert_eq!(buf.pop(MUSIC_CHANNEL), Some(vec![1, 2, 3]));
        assert_eq!(buf.pop(MUSIC_CHANNEL), None);
        let s = buf.stats();
        assert_eq!(s.dropped_unknown_channel, 1);
        assert_eq!(s.queued_music, 0);
    }

    #[test]
    fn enforces_size_and_capacity_bounds() {
        let mut buf = InboundBuffer::new();
        assert!(!buf.push(MUSIC_CHANNEL, vec![0u8; MAX_FRAME_BYTES + 1]));
        for i in 0..(MAX_QUEUED_PER_CHANNEL + 10) {
            let accepted = buf.push(PARTY_CHANNEL, vec![(i & 0xFF) as u8]);
            if i < MAX_QUEUED_PER_CHANNEL {
                assert!(accepted);
            } else {
                assert!(!accepted);
            }
        }
        let s = buf.stats();
        assert_eq!(s.queued_party, MAX_QUEUED_PER_CHANNEL);
        assert_eq!(s.dropped_too_large, 1);
        assert_eq!(s.dropped_queue_full, 10);
    }
}
