//! 音频容器字节头探测与实际音质档位描述。
//!
//! 对应上游 `Mp3Probe.kt`（`Mp3Probe.kind`）与 `PlaybackQuality.kt`（`PlaybackQuality`）。
//! 仅看文件头真实字节，绝不凭 URL 后缀或 HTTP 200 判断格式；`describe` 按码率估算 MP3 档位显示。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioContainerKind {
    Flac,
    OggVorbis,
    OggOpus,
    Ogg,
    Mp4,
    Riff,
    Id3,
    MpegLike,
    Unknown,
}

impl AudioContainerKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AudioContainerKind::Flac => "flac",
            AudioContainerKind::OggVorbis => "ogg-vorbis",
            AudioContainerKind::OggOpus => "ogg-opus",
            AudioContainerKind::Ogg => "ogg",
            AudioContainerKind::Mp4 => "mp4",
            AudioContainerKind::Riff => "riff",
            AudioContainerKind::Id3 => "id3",
            AudioContainerKind::MpegLike => "mpeg-like",
            AudioContainerKind::Unknown => "unknown",
        }
    }
}

fn tag_at(bytes: &[u8], offset: usize, tag: &[u8]) -> bool {
    bytes.len() >= offset + tag.len() && &bytes[offset..offset + tag.len()] == tag
}

pub fn probe_container_kind(bytes: &[u8]) -> AudioContainerKind {
    if tag_at(bytes, 0, b"fLaC") {
        AudioContainerKind::Flac
    } else if tag_at(bytes, 0, b"OggS") {
        // Ogg 第 26 字节是 segment count，段表之后才是第一个 packet 的 codec 标识。
        let packet_offset = if bytes.len() > 26 { 27 + (bytes[26] as usize) } else { bytes.len() };
        if tag_at(bytes, packet_offset, b"\x01vorbis") {
            AudioContainerKind::OggVorbis
        } else if tag_at(bytes, packet_offset, b"OpusHead") {
            AudioContainerKind::OggOpus
        } else {
            AudioContainerKind::Ogg
        }
    } else if tag_at(bytes, 4, b"ftyp") {
        AudioContainerKind::Mp4
    } else if tag_at(bytes, 0, b"RIFF") {
        AudioContainerKind::Riff
    } else if tag_at(bytes, 0, b"ID3") {
        AudioContainerKind::Id3
    } else if bytes.first() == Some(&0xFF) {
        AudioContainerKind::MpegLike
    } else {
        AudioContainerKind::Unknown
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaybackQualityPrefs {
    pub default_quality: crate::music::model::AudioQuality,
    /// 播放栏给当前单曲临时指定的音质；切歌时清空回到默认。
    pub override_quality: Option<crate::music::model::AudioQuality>,
}

impl Default for PlaybackQualityPrefs {
    fn default() -> Self {
        Self {
            default_quality: crate::music::model::AudioQuality::High,
            override_quality: None,
        }
    }
}

impl PlaybackQualityPrefs {
    pub fn wanted(&self) -> crate::music::model::AudioQuality {
        self.override_quality.unwrap_or(self.default_quality)
    }
}

/// 实际拿到的音质显示文本（与上游 `PlaybackQuality.describe` 完全一致的档位阈值）。
pub fn describe_quality(bytes: &[u8], duration_ms: i64) -> String {
    if probe_container_kind(bytes) == AudioContainerKind::Flac {
        return "FLAC".to_owned();
    }
    if duration_ms <= 0 {
        return String::new();
    }
    let kbps = (bytes.len() as f64) * 8.0 / (duration_ms as f64);
    if kbps >= 280.0 {
        "320K".to_owned()
    } else if kbps >= 170.0 {
        "192K".to_owned()
    } else if kbps >= 100.0 {
        "128K".to_owned()
    } else {
        // Java Math.round(double) = floor(x + 0.5)
        format!("{}K", (kbps + 0.5).floor() as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::model::AudioQuality;

    #[test]
    fn container_magic_detection_matches_mp3_probe() {
        assert_eq!(probe_container_kind(b"fLaCxxxx"), AudioContainerKind::Flac);
        let mut vorbis = vec![b'O', b'g', b'g', b'S'];
        vorbis.resize(26, 0);
        vorbis.push(1); // 1 segment, size byte = 30
        vorbis.push(30);
        vorbis.extend_from_slice(b"\x01vorbis....");
        assert_eq!(probe_container_kind(&vorbis), AudioContainerKind::OggVorbis);

        let mut opus = vec![b'O', b'g', b'g', b'S'];
        opus.resize(26, 0);
        opus.push(1);
        opus.push(19);
        opus.extend_from_slice(b"OpusHead");
        assert_eq!(probe_container_kind(&opus), AudioContainerKind::OggOpus);

        assert_eq!(probe_container_kind(b"....ftypM4A "), AudioContainerKind::Mp4);
        assert_eq!(probe_container_kind(b"RIFFxxxxWAVE"), AudioContainerKind::Riff);
        assert_eq!(probe_container_kind(b"ID3\x03"), AudioContainerKind::Id3);
        assert_eq!(probe_container_kind(&[0xFF, 0xFB, 0x90]), AudioContainerKind::MpegLike);
        assert_eq!(probe_container_kind(b""), AudioContainerKind::Unknown);
    }

    #[test]
    fn playback_quality_describe_and_override_rules() {
        let prefs = PlaybackQualityPrefs::default();
        assert_eq!(prefs.wanted(), AudioQuality::High);
        assert_eq!(prefs.default_quality.label(), "High quality");
        // 200s, 8,000,000 bytes -> 320 kbps
        assert_eq!(describe_quality(&vec![0u8; 8_000_000], 200_000), "320K");
        assert_eq!(describe_quality(&vec![0u8; 5_000_000], 200_000), "192K");
        assert_eq!(describe_quality(&vec![0u8; 3_200_000], 200_000), "128K");
        assert_eq!(describe_quality(&b"fLaCxxxx".to_vec(), 200_000), "FLAC");
        assert_eq!(describe_quality(&b"fLaC".to_vec(), 0), "FLAC");
        assert_eq!(describe_quality(&[1, 2, 3], 0), "");
    }
}
