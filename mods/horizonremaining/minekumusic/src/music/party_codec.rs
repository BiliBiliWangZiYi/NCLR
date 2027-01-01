//! 一起听（Listen Party）房间内的曲目元数据编解码。
//!
//! 对应上游 `common/core/src/main/kotlin/me/sorihiko/dango/party/PartyTrackCodec.kt`。
//! 安全约束与上游一致：房间里**只传公开歌曲元数据**（不传任何账号直链或 Cookie），
//! 每位成员收到后用自己的登录态解析播放地址。对 mid / 酷狗 hash / 时长 / 文本长度严格校验与截断。

use serde_json::{json, Value};

use super::model::{json_primitive_str, stable_id, MusicSource, Track};

const MAX_DURATION_MS: i64 = 24 * 60 * 60 * 1000;

pub fn write_party_track(track: &Track) -> Value {
    json!({
        "trackId": if track.source == MusicSource::Netease { track.id } else { 0 },
        "source": track.source.key(),
        "nativeId": track.native_id,
        "mediaId": track.media_id,
        "albumId": track.album_id,
        "name": track.name,
        "artists": track.artists.join(" / "),
        "cover": track.cover_url,
        "duration": track.duration_ms,
    })
}

pub fn read_party_track(data: &Value) -> Option<Track> {
    if !data.is_object() {
        return None;
    }
    let mut source_key = json_primitive_str(data, "source");
    if source_key.is_empty() {
        source_key = "netease".to_owned();
    }
    let source = MusicSource::from_key(&source_key)?;

    let mut native_raw = json_primitive_str(data, "nativeId");
    if native_raw.is_empty() {
        native_raw = json_primitive_str(data, "trackId");
    }
    let native = if source == MusicSource::Kugou { native_raw.to_uppercase() } else { native_raw };

    let id = match source {
        MusicSource::Netease => native.parse::<i64>().ok().filter(|&v| v > 0)?,
        MusicSource::Qq => {
            if !valid_mid(&native) {
                return None;
            }
            stable_id(MusicSource::Qq, &native)
        }
        MusicSource::Kugou => {
            if !is_upper_hex_32(&native) {
                return None;
            }
            stable_id(MusicSource::Kugou, &native)
        }
    };

    let mut media = json_primitive_str(data, "mediaId");
    if media.is_empty() {
        media = native.clone();
    }
    let album = json_primitive_str(data, "albumId");

    match source {
        MusicSource::Qq => {
            if !valid_mid(&media) || (!album.is_empty() && !valid_mid(&album)) {
                return None;
            }
        }
        MusicSource::Kugou => {
            if !media.eq_ignore_ascii_case(&native) || !is_digits_max(&album, 20) {
                return None;
            }
        }
        MusicSource::Netease => {}
    }

    let name = take_utf16(&json_primitive_str(data, "name"), 1024);
    let artists_text = take_utf16(&json_primitive_str(data, "artists"), 2048);
    let artists: Vec<String> = artists_text.split(" / ").filter(|s| !s.is_empty()).map(str::to_owned).collect();
    let duration = json_number_i64(data, "duration").unwrap_or(0).clamp(0, MAX_DURATION_MS);
    let cover_url = take_utf16(&json_primitive_str(data, "cover"), 4096);

    Some(Track::new(id, name, artists, duration, cover_url, source, native.clone(), media, album))
}

fn valid_mid(value: &str) -> bool {
    (1..=64).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn is_upper_hex_32(value: &str) -> bool {
    value.len() == 32
        && value.bytes().all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
}

fn is_digits_max(value: &str, max_len: usize) -> bool {
    value.len() <= max_len && value.bytes().all(|b| b.is_ascii_digit())
}

fn json_number_i64(obj: &Value, key: &str) -> Option<i64> {
    match obj.get(key) {
        Some(Value::Number(n)) => n.as_i64(),
        Some(Value::String(s)) => s.parse::<i64>().ok(),
        _ => None,
    }
}

/// Kotlin `String.take(n)` 按 UTF-16 code unit 截断（不会切断代理对，遇半个代理对丢弃）。
pub(crate) fn take_utf16(s: &str, max_units: usize) -> String {
    let mut units: Vec<u16> = s.encode_utf16().take(max_units).collect();
    if units.last().is_some_and(|u| (0xD800..=0xDBFF).contains(u)) {
        units.pop();
    }
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn party_roundtrip_netease_qq_kugou() {
        let mut net = Track::new(1001, "夜曲".into(), vec!["周杰伦".into()], 230000, "https://cover".into(), MusicSource::Netease, "1001".into(), "1001".into(), "88".into());
        let j = write_party_track(&net);
        let back = read_party_track(&j).expect("netease roundtrip");
        assert_eq!(back.id, 1001);
        assert_eq!(back.name, "夜曲");
        assert_eq!(back.artists, vec!["周杰伦"]);
        assert_eq!(back.album_id, "88");

        net.source = MusicSource::Qq;
        net.native_id = "001kI9mT3x".into();
        net.media_id = "001kI9mT3x".into();
        net.album_id = "alb99".into();
        let qj = write_party_track(&net);
        assert_eq!(qj["trackId"], 0);
        let qb = read_party_track(&qj).expect("qq roundtrip");
        assert_eq!(qb.id, stable_id(MusicSource::Qq, "001kI9mT3x"));
        assert_eq!(qb.native_id, "001kI9mT3x");

        let mut kg = Track::new(0, "酷狗歌".into(), vec![], 999999999, "".into(), MusicSource::Kugou, "b4b88e4b0e4d5f9a2c8f1e3a5b6c7d8e".to_uppercase(), "".into(), "12".into());
        kg.media_id = kg.native_id.clone();
        let kj = write_party_track(&kg);
        let kb = read_party_track(&kj).expect("kugou roundtrip");
        assert_eq!(kb.duration_ms, 24 * 60 * 60 * 1000);
        assert_eq!(kb.album_id, "12");
    }

    #[test]
    fn party_rejects_malformed_identifiers_and_negative_duration() {
        // invalid mid with punctuation
        let bad_qq = json!({"source":"qq","nativeId":"bad;id","mediaId":"bad;id"});
        assert!(read_party_track(&bad_qq).is_none());
        // kugou lowercase native is uppercased and then accepted
        let kg = json!({"source":"kugou","nativeId":"b4b88e4b0e4d5f9a2c8f1e3a5b6c7d8e","duration":-500});
        let kgb = read_party_track(&kg).expect("lowercase kugou hash accepted after uppercasing");
        assert_eq!(kgb.duration_ms, 0);
        // album id containing non-digits for kugou rejected
        let bad_album = json!({"source":"kugou","nativeId":"b4b88e4b0e4d5f9a2c8f1e3a5b6c7d8e","albumId":"abc"});
        assert!(read_party_track(&bad_album).is_none());
        // unknown source / empty native rejected
        assert!(read_party_track(&json!({"source":"spotify","nativeId":"x"})).is_none());
        assert!(read_party_track(&json!({"source":"netease","nativeId":"0"})).is_none());
    }

    #[test]
    fn take_utf16_never_splits_surrogate_pair() {
        let s = format!("{}🎵", "a".repeat(1023));
        let out = take_utf16(&s, 1024);
        assert_eq!(out.chars().count(), 1023); // lone high surrogate dropped cleanly
        let out2 = take_utf16(&s, 1025);
        assert_eq!(out2, s);
    }
}
