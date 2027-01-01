//! 跨音源曲目、歌单、歌手与音质数据模型。
//!
//! 对应上游 Kotlin 源文件：
//! - `common/sources/.../music/SourceModels.kt`（`MusicSource`、`SourceIdentity.stableId`、`CookieValues.hash33`）
//! - `common/sources/.../music/AudioQuality.kt`（三档音质及各音源自动降档顺序）
//! - `common/sources/.../music/NeteaseTrack.kt`（跨音源 `NeteaseTrack` 及网易云 `simpleSong` JSON 兼容解析）
//! - `common/core/.../music/SourceArtists.kt`（`SourceArtist`）与 `NeteaseApi.kt`（`NeteasePlaylist`）
//!
//! 数据流：音源 API（M2，后台线程）拿到 JSON → `Track::from_netease_json` / 各源转换器构造 `Track`
//! → 纯内存不可变值对象在队列（`queue`）、歌词（`lyric`）、派对房间（`party_codec`）与主线程 UI 间传递。

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MusicSource {
    Netease,
    Qq,
    Kugou,
}

impl MusicSource {
    /// 与上游 `MusicSource.ordinal` 完全一致：0=NETEASE, 1=QQ, 2=KUGOU。
    pub const ALL: [MusicSource; 3] = [MusicSource::Netease, MusicSource::Qq, MusicSource::Kugou];

    pub fn ordinal(self) -> i32 {
        match self {
            MusicSource::Netease => 0,
            MusicSource::Qq => 1,
            MusicSource::Kugou => 2,
        }
    }

    pub fn from_ordinal(value: i32) -> Self {
        match value {
            1 => MusicSource::Qq,
            2 => MusicSource::Kugou,
            _ => MusicSource::Netease,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            MusicSource::Netease => "netease",
            MusicSource::Qq => "qq",
            MusicSource::Kugou => "kugou",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MusicSource::Netease => "NetEase",
            MusicSource::Qq => "QQ Music",
            MusicSource::Kugou => "Kugou",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "netease" => Some(MusicSource::Netease),
            "qq" => Some(MusicSource::Qq),
            "kugou" => Some(MusicSource::Kugou),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AudioQuality {
    Standard,
    High,
    Lossless,
}

impl AudioQuality {
    pub fn label(self) -> &'static str {
        match self {
            AudioQuality::Standard => "Standard quality",
            AudioQuality::High => "High quality",
            AudioQuality::Lossless => "Lossless quality",
        }
    }

    pub fn from_ordinal(value: i32) -> Self {
        match value {
            0 => AudioQuality::Standard,
            2 => AudioQuality::Lossless,
            _ => AudioQuality::High,
        }
    }

    pub fn ordinal(self) -> i32 {
        match self {
            AudioQuality::Standard => 0,
            AudioQuality::High => 1,
            AudioQuality::Lossless => 2,
        }
    }

    /// 网易云 v1 接口 level 参数，按从高到低依次尝试。
    pub fn netease_levels(self) -> &'static [&'static str] {
        match self {
            AudioQuality::Lossless => &["lossless", "exhigh", "standard"],
            AudioQuality::High => &["exhigh", "standard"],
            AudioQuality::Standard => &["standard"],
        }
    }

    /// QQ 音乐文件前缀与扩展名：(前缀, 扩展名)，按从高到低。
    pub fn qq_files(self) -> &'static [(&'static str, &'static str)] {
        match self {
            AudioQuality::Lossless => &[("F000", "flac"), ("M800", "mp3"), ("M500", "mp3")],
            AudioQuality::High => &[("M800", "mp3"), ("M500", "mp3")],
            AudioQuality::Standard => &[("M500", "mp3")],
        }
    }

    /// 酷狗 quality 参数，按从高到低。
    pub fn kugou_qualities(self) -> &'static [&'static str] {
        match self {
            AudioQuality::Lossless => &["flac", "320", "128"],
            AudioQuality::High => &["320", "128"],
            AudioQuality::Standard => &["128"],
        }
    }
}

/// 与上游 `SourceIdentity.stableId` 一致：SHA-256("{source.key}:{nativeId}") 前 8 字节大端有符号整数 OR `Long.MIN_VALUE`。
pub fn stable_id(source: MusicSource, native_id: &str) -> i64 {
    let digest = Sha256::digest(format!("{}:{}", source.key(), native_id).as_bytes());
    let mut arr = [0u8; 8];
    arr.copy_from_slice(&digest[..8]);
    i64::from_be_bytes(arr) | i64::MIN
}

/// 与上游 `CookieValues.hash33` 一致：按 UTF-16 code unit 迭代 `hash = hash * 33 + code`（32 位环绕），最后 `and Int.MAX_VALUE`。
pub fn hash33(value: &str, seed: i32) -> i32 {
    let mut hash = seed;
    for unit in value.encode_utf16() {
        hash = hash.wrapping_mul(33).wrapping_add(unit as i32);
    }
    hash & i32::MAX
}

/// 跨音源统一曲目结构（上游历史类名 `NeteaseTrack`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: i64,
    pub name: String,
    pub artists: Vec<String>,
    pub duration_ms: i64,
    pub cover_url: String,
    pub source: MusicSource,
    pub native_id: String,
    pub media_id: String,
    pub album_id: String,
    /// 酷狗目录的歌曲版本标识（不是专辑 ID）。
    pub album_audio_id: String,
    /// 云盘上传曲目不能与普通曲库混用替代版本。
    pub cloud: bool,
    pub cloud_id: i64,
    pub source_song_id: i64,
    pub artist_ids: Vec<String>,
    pub album_name: String,
}

impl Track {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: i64,
        name: String,
        artists: Vec<String>,
        duration_ms: i64,
        cover_url: String,
        source: MusicSource,
        native_id: String,
        media_id: String,
        album_id: String,
    ) -> Self {
        Self {
            id,
            name,
            artists,
            duration_ms,
            cover_url,
            source,
            native_id,
            media_id,
            album_id,
            album_audio_id: String::new(),
            cloud: false,
            cloud_id: 0,
            source_song_id: 0,
            artist_ids: Vec::new(),
            album_name: String::new(),
        }
    }

    /// 上游 `NeteaseTrack.key`：酷狗云盘曲目额外带 `:cloud` 后缀，避免与普通曲库同 hash 冲突。
    pub fn key(&self) -> String {
        if self.source == MusicSource::Kugou && self.cloud {
            format!("{}:{}:cloud", self.source.key(), self.native_id)
        } else {
            format!("{}:{}", self.source.key(), self.native_id)
        }
    }

    /// 解析网易云接口歌曲 JSON（兼容 `artists`/`ar`、`duration`/`dt`、`album`/`al`、`simpleSong` 云盘包装）。
    pub fn from_netease_json(raw: &serde_json::Value) -> Option<Self> {
        if !raw.is_object() {
            return None;
        }
        let track = match raw.get("simpleSong").filter(|v| v.is_object()) {
            Some(inner) => inner,
            None => raw,
        };

        let id = [json_primitive_str(track, "id"), json_primitive_str(raw, "songId"), json_primitive_str(raw, "id")]
            .into_iter()
            .find_map(|s| s.parse::<i64>().ok().filter(|&v| v > 0))?;

        let mut name = json_primitive_str(track, "name");
        if name.is_empty() {
            name = json_primitive_str(raw, "songName");
        }
        if name.is_empty() {
            name = json_primitive_str(raw, "fileName");
        }

        let mut artist_names = Vec::new();
        let mut artist_ids = Vec::new();
        let artists_el = track.get("artists").or_else(|| track.get("ar"));
        if let Some(arr) = artists_el.and_then(|v| v.as_array()) {
            for item in arr {
                if !item.is_object() {
                    continue;
                }
                let aname = json_primitive_str(item, "name");
                if aname.is_empty() {
                    continue;
                }
                let raw_id = json_primitive_str(item, "id");
                let aid = if raw_id.parse::<i64>().unwrap_or(0) > 0 { raw_id } else { String::new() };
                artist_names.push(aname);
                artist_ids.push(aid);
            }
        }

        let dur = track
            .get("duration")
            .or_else(|| track.get("dt"))
            .and_then(json_as_long)
            .unwrap_or_else(|| json_primitive_str(raw, "songLength").parse::<i64>().unwrap_or(0));

        let album = track.get("album").or_else(|| track.get("al")).filter(|v| v.is_object());
        let cover = match album {
            Some(al) => {
                let p = json_primitive_str(al, "picUrl");
                if p.is_empty() { json_primitive_str(al, "cover") } else { p }
            }
            None => String::new(),
        };
        let cover_url = if cover.is_empty() { json_primitive_str(raw, "cover") } else { cover };

        // 云盘自己上传的歌专辑 ID 常为 0，视为无专辑。
        let album_id = album
            .map(|al| json_primitive_str(al, "id"))
            .and_then(|s| s.parse::<i64>().ok())
            .filter(|&v| v > 0)
            .map(|v| v.to_string())
            .unwrap_or_default();
        let album_name = if album_id.is_empty() {
            String::new()
        } else {
            album.map(|al| json_primitive_str(al, "name")).unwrap_or_default()
        };

        let t_type = {
            let t = json_primitive_str(track, "t");
            if t.is_empty() { json_primitive_str(raw, "t") } else { t }
        };
        let cloud = t_type == "1"
            || t_type == "2"
            || json_primitive_str(raw, "sourceType") == "cloud"
            || raw.get("simpleSong").is_some();
        let cloud_id = if cloud {
            json_primitive_str(raw, "songId").parse::<i64>().ok().filter(|&v| v > 0).unwrap_or(id)
        } else {
            0
        };

        Some(Self {
            id,
            name,
            artists: artist_names,
            duration_ms: dur,
            cover_url,
            source: MusicSource::Netease,
            native_id: id.to_string(),
            media_id: id.to_string(),
            album_id,
            album_audio_id: String::new(),
            cloud,
            cloud_id,
            source_song_id: 0,
            artist_ids,
            album_name,
        })
    }
}

/// Gson `JsonPrimitive.asString` 语义：字符串取原文，数字/布尔转十进制或 true/false 文本，非原始类型或 null 返回空串。
pub(crate) fn json_primitive_str(obj: &serde_json::Value, key: &str) -> String {
    match obj.get(key) {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        Some(serde_json::Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn json_as_long(v: &serde_json::Value) -> Option<i64> {
    match v {
        serde_json::Value::Number(n) => n.as_i64(),
        serde_json::Value::String(s) => s.parse::<i64>().ok(),
        _ => None,
    }
}

/// 歌单条目（对应上游 `NeteasePlaylist`；QQ/酷狗专辑也复用此结构打开）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub track_count: i32,
    pub cover_url: String,
    pub owned: bool,
    pub album: bool,
}

/// 歌手详情（对应上游 `SourceArtist`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artist {
    pub source: MusicSource,
    pub id: String,
    pub name: String,
    pub pic_url: String,
    pub alias: Vec<String>,
    pub brief: String,
    pub song_count: i32,
    pub album_count: i32,
    pub hot_songs: Vec<Track>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn source_and_quality_tables_match_upstream() {
        assert_eq!(MusicSource::ALL[MusicSource::Qq.ordinal() as usize], MusicSource::Qq);
        assert_eq!(MusicSource::from_key("kugou"), Some(MusicSource::Kugou));
        assert_eq!(MusicSource::from_key("spotify"), None);
        assert_eq!(AudioQuality::from_ordinal(0), AudioQuality::Standard);
        assert_eq!(AudioQuality::from_ordinal(1), AudioQuality::High);
        assert_eq!(AudioQuality::from_ordinal(2), AudioQuality::Lossless);
        assert_eq!(AudioQuality::Lossless.qq_files()[0], ("F000", "flac"));
        assert_eq!(AudioQuality::High.qq_files()[0], ("M800", "mp3"));
        assert_eq!(AudioQuality::Standard.netease_levels(), &["standard"]);
        assert_eq!(AudioQuality::Lossless.kugou_qualities(), &["flac", "320", "128"]);
    }

    #[test]
    fn stable_id_sets_sign_bit_and_matches_sha256() {
        let a = stable_id(MusicSource::Qq, "001234");
        let b = stable_id(MusicSource::Qq, "001234");
        let c = stable_id(MusicSource::Netease, "001234");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a < 0);

        let d1 = Sha256::digest(b"qq:001234");
        let mut arr = [0u8; 8];
        arr.copy_from_slice(&d1[..8]);
        assert_eq!(a, i64::from_be_bytes(arr) | i64::MIN);
    }

    #[test]
    fn hash33_handles_ascii_and_astral_utf16_units() {
        assert_eq!(hash33("", 5381), 5381);
        // "a": 5381*33 + 97
        assert_eq!(hash33("a", 5381), 5381 * 33 + 97);
        // emoji '🎵' is U+1F3B5 -> UTF-16 units 0xD83C, 0xDFB5 (two iterations like Java)
        let units: Vec<u16> = "🎵".encode_utf16().collect();
        assert_eq!(units.len(), 2);
        let expected = ((5381i32.wrapping_mul(33).wrapping_add(units[0] as i32))
            .wrapping_mul(33)
            .wrapping_add(units[1] as i32))
            & i32::MAX;
        assert_eq!(hash33("🎵", 5381), expected);
    }

    #[test]
    fn netease_json_standard_and_simple_song_cloud_parsing() {
        let raw = json!({
            "id": 190321,
            "name": "Song Name",
            "ar": [{"id": "42", "name": "Artist A"}, {"id": "0", "name": "Artist B"}],
            "dt": 210500,
            "al": {"id": "777", "name": "Album X", "picUrl": "http://cover.example/x.jpg"}
        });
        let t = Track::from_netease_json(&raw).expect("valid track");
        assert_eq!(t.id, 190321);
        assert_eq!(t.native_id, "190321");
        assert_eq!(t.artists, vec!["Artist A", "Artist B"]);
        assert_eq!(t.artist_ids, vec!["42", ""]);
        assert_eq!(t.duration_ms, 210500);
        assert_eq!(t.album_id, "777");
        assert_eq!(t.album_name, "Album X");
        assert!(!t.cloud);
        assert_eq!(t.key(), "netease:190321");

        let cloud = json!({
            "songId": 555001,
            "songName": "My Upload",
            "fileName": "fallback",
            "t": "1",
            "simpleSong": {
                "id": 999,
                "name": "Library Name",
                "duration": "180000",
                "al": {"id": 0, "name": "Ignore Me"}
            }
        });
        let ct = Track::from_netease_json(&cloud).expect("cloud track");
        assert_eq!(ct.id, 999);
        assert_eq!(ct.name, "Library Name");
        assert_eq!(ct.duration_ms, 180000);
        assert!(ct.cloud);
        assert_eq!(ct.cloud_id, 555001);
        assert_eq!(ct.album_id, "");
        assert_eq!(ct.album_name, "");
        assert_eq!(ct.key(), "netease:999");

        assert!(Track::from_netease_json(&json!({"name": "no id"})).is_none());
        assert!(Track::from_netease_json(&json!({"id": 0})).is_none());
        assert!(Track::from_netease_json(&json!({"id": "-4"})).is_none());
    }

    #[test]
    fn kugou_cloud_key_suffix_prevents_collision() {
        let mut t = Track::new(1, "k".into(), vec![], 1000, "".into(), MusicSource::Kugou, "ABCDEF".into(), "ABCDEF".into(), "".into());
        let normal = t.key();
        t.cloud = true;
        assert_ne!(t.key(), normal);
        assert_eq!(t.key(), "kugou:ABCDEF:cloud");
    }
}
