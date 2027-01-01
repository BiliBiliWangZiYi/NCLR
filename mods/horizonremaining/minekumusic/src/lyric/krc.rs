//! 酷狗逐字歌词（KRC）解码、翻译提取与解析。
//!
//! 对应上游 `KugouLyrics.kt`：`krc1` 4 字节头 + 16 字节循环 XOR + zlib 压缩 UTF-8；
//! 行格式 `[开始,时长]`、字格式 `<偏移,时长,0>`；`[language:Base64(JSON)]` 中 `type == 1` 为翻译。
//! 上游 `decode` 用 `require` 抛异常，这里按 Rust 习惯返回 `Result` 由调用方（后台任务）处理，绝不 panic。

use base64::engine::general_purpose::STANDARD;
use base64::Engine;

use crate::error::{Error, Result};
use crate::music::deflate::inflate_zlib_bounded;

use super::lrc::{is_credit, is_real_translation, parse_ms_duration_header, split_lines_kotlin};
use super::{LyricLine, LyricWord};

const XOR_MASK: [u8; 16] = [
    0x40, 0x47, 0x61, 0x77, 0x5e, 0x32, 0x74, 0x47, 0x51, 0x36, 0x31, 0x2d, 0xce, 0xd2, 0x6e, 0x69,
];
const MAX_B64_LEN: usize = 3 * 1024 * 1024;
const MAX_DECOMPRESSED: usize = 2 * 1024 * 1024;

pub fn decode_krc(content: &str) -> Result<Vec<LyricLine>> {
    if content.len() > MAX_B64_LEN {
        return Err(Error::decode("KRC base64 payload exceeds 3 MiB limit"));
    }
    let bytes = STANDARD
        .decode(content.as_bytes())
        .map_err(|e| Error::decode(format!("KRC base64 decode failed: {e}")))?;
    if bytes.len() < 4 || &bytes[..4] != b"krc1" {
        return Err(Error::decode("KRC missing 4-byte 'krc1' header"));
    }
    let compressed: Vec<u8> = bytes[4..]
        .iter()
        .enumerate()
        .map(|(i, &b)| b ^ XOR_MASK[i % XOR_MASK.len()])
        .collect();
    let decompressed = inflate_zlib_bounded(&compressed, MAX_DECOMPRESSED).map_err(Error::decode)?;
    let text = String::from_utf8_lossy(&decompressed);
    Ok(parse_krc(&text))
}

pub fn parse_krc(text: &str) -> Vec<LyricLine> {
    let trans = translations(text);
    let mut header_index: isize = -1;
    let mut out = Vec::new();

    for raw in split_lines_kotlin(text) {
        let trimmed = raw.trim();
        let Some((body_start, start, _line_dur)) = parse_ms_duration_header(trimmed) else {
            continue;
        };
        header_index += 1;
        let tr = usize::try_from(header_index).ok().and_then(|i| trans.get(i)).and_then(|t| t.as_ref());
        let body = &trimmed[body_start..];
        let words = scan_krc_words(body, start);

        let value: String = if words.is_empty() {
            body.to_owned()
        } else {
            words.iter().map(|w| w.text.as_str()).collect()
        };
        if value.trim().is_empty() || is_credit(&value) {
            continue;
        }
        let translation = tr
            .filter(|t| t.trim() != value.trim())
            .cloned();
        out.push(LyricLine::new(start, value, if words.is_empty() { None } else { Some(words) }, translation));
    }
    out.sort_by_key(|l| l.time_ms);
    out
}

fn translations(text: &str) -> Vec<Option<String>> {
    let tag = split_lines_kotlin(text)
        .into_iter()
        .map(str::trim)
        .find(|line| line.starts_with("[language:") && line.ends_with(']'));
    let Some(tag) = tag else { return Vec::new() };

    let Some(inner) = tag.strip_prefix("[language:").and_then(|s| s.strip_suffix(']')) else {
        return Vec::new();
    };
    let Ok(raw_json) = STANDARD.decode(inner.trim().as_bytes()) else { return Vec::new() };
    let Ok(root) = serde_json::from_slice::<serde_json::Value>(&raw_json) else { return Vec::new() };
    let Some(content) = root.get("content").and_then(|v| v.as_array()) else { return Vec::new() };

    for entry in content {
        let Some(obj) = entry.as_object() else { continue };
        if obj.get("type").and_then(|v| v.as_i64()) != Some(1) {
            continue;
        }
        let Some(rows) = obj.get("lyricContent").and_then(|v| v.as_array()) else { continue };
        return rows
            .iter()
            .map(|row| {
                let arr = row.as_array()?;
                let joined: String = arr.iter().map(json_primitive_text).collect();
                if is_real_translation(&joined) { Some(joined) } else { None }
            })
            .collect();
    }
    Vec::new()
}

fn json_primitive_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

/// 扫描正则 `<(\d+),(\d+),\d+>([^<]*)`（非重叠 findAll），把字偏移加行 `line_start` 得绝对毫秒。
fn scan_krc_words(body: &str, line_start: i64) -> Vec<LyricWord> {
    let bytes = body.as_bytes();
    let mut words = Vec::new();
    let mut search = 0usize;
    while search < bytes.len() {
        let Some(rel_open) = body[search..].find('<') else { break };
        let open = search + rel_open;
        let mut i = open + 1;
        let t1 = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
        if i == t1 || bytes.get(i) != Some(&b',') { search = open + 1; continue; }
        i += 1;
        let t2 = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
        if i == t2 || bytes.get(i) != Some(&b',') { search = open + 1; continue; }
        i += 1;
        let t3 = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
        if i == t3 || bytes.get(i) != Some(&b'>') { search = open + 1; continue; }

        let text_start = i + 1;
        let text_end = body[text_start..].find('<').map(|r| text_start + r).unwrap_or(bytes.len());
        let offset = std::str::from_utf8(&bytes[t1..t2 - 1]).ok().and_then(|s| s.parse::<i64>().ok());
        let dur = std::str::from_utf8(&bytes[t2..t3 - 1]).ok().and_then(|s| s.parse::<i64>().ok());
        if let (Some(off), Some(d)) = (offset, dur) {
            if let Some(abs_ms) = line_start.checked_add(off) {
                words.push(LyricWord::new(abs_ms, d, &body[text_start..text_end]));
            }
        }
        search = text_end;
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::STANDARD;

    fn encode_krc_doc(doc: &str) -> String {
        let compressed = crate::music::deflate::build_zlib_stored(doc.as_bytes());
        let mut out = b"krc1".to_vec();
        for (i, &b) in compressed.iter().enumerate() {
            out.push(b ^ XOR_MASK[i % XOR_MASK.len()]);
        }
        STANDARD.encode(out)
    }

    #[test]
    fn krc_decodes_words_and_type1_translation() {
        let lang_json = r#"{"content":[{"type":0,"lyricContent":[["romaji"]]} , {"type":1,"lyricContent":[["你","好"],["World"]]}]}"#;
        let lang_b64 = STANDARD.encode(lang_json.as_bytes());
        let doc = format!(
            "[language:{lang_b64}]\n[1000,800]<0,200,0>你<200,300,0>好\n[2000,900]<0,300,0>世<300,300,0>界\n[3000,500]<0,100,0>作词：某人\n"
        );
        let b64 = encode_krc_doc(&doc);
        let lines = decode_krc(&b64).expect("valid krc");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time_ms, 1000);
        assert_eq!(lines[0].text, "你好");
        assert_eq!(lines[0].words.as_ref().unwrap()[1].start_ms, 1200);
        assert_eq!(lines[0].translation, None); // 与原文完全相同时不挂翻译（上游行为）
        assert_eq!(lines[1].translation.as_deref(), Some("World"));
    }

    #[test]
    fn krc_translation_equal_to_source_is_dropped_and_bad_header_rejected() {
        let lang_json = r#"{"content":[{"type":1,"lyricContent":[["Hi there"],["不同译文"]]}]}"#;
        let doc = format!("[language:{}]\n[1000,800]<0,200,0>Hi <200,300,0>there\n[2000,900]<0,300,0>不一样\n", STANDARD.encode(lang_json.as_bytes()));
        let lines = decode_krc(&encode_krc_doc(&doc)).unwrap();
        assert_eq!(lines[0].translation, None); // equal to source -> None
        assert_eq!(lines[1].translation.as_deref(), Some("不同译文"));

        assert!(decode_krc("not-base64!!!").is_err());
        assert!(decode_krc(&STANDARD.encode(b"nope1234")).is_err());
    }
}
