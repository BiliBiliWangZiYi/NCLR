//! QQ 音乐逐字歌词（QRC）解密与解析。
//!
//! 完整移植上游 `QqLyrics.kt`：QQ 专用非标准 DES 位序（PC2 右半错位）、非标准 S 盒（`S2[23]` 与 `S4[53]`，
//! 故标准库 `des` / `DESede` 无法解码）、`[3,2,1,0,7,6,5,4]` 特殊块读写顺序与三段密钥调度。
//! 加密后先尝试对解密结果做 zlib 解压，失败再对原始字节做 zlib 解压（兼容纯 zlib 纯音乐空歌词）；
//! 内容支持 `LyricContent="..."` XML 实体反转义，若解析结果为空回退普通 LRC。

use std::sync::OnceLock;

use super::lrc::{is_credit, parse_lrc, parse_ms_duration_header, split_lines_kotlin};
use super::qrc_tables::{BOXES, EXPAND, IP, INVERSE, P, PC1, PC2, SHIFTS};
use super::{LyricLine, LyricWord};
use crate::error::{Error, Result};
use crate::music::deflate::inflate_zlib_bounded;

const MAX_INPUT_LEN: usize = 2 * 1024 * 1024;
const MAX_PLAIN_TEXT: usize = 2 * 1024 * 1024;

fn permute(value: u64, width: u32, table: &[u32]) -> u64 {
    let mut result = 0u64;
    for &bit in table {
        result = (result << 1) | ((value >> (width - bit)) & 1);
    }
    result
}

fn read_block(data: &[u8], offset: usize) -> u64 {
    let mut result = 0u64;
    for &index in &[3usize, 2, 1, 0, 7, 6, 5, 4] {
        result = (result << 8) | (data[offset + index] as u64);
    }
    result
}

fn write_block(value: u64, target: &mut [u8], offset: usize) {
    for (index, at) in [3usize, 2, 1, 0, 7, 6, 5, 4].into_iter().enumerate() {
        target[offset + at] = (value >> (56 - index * 8)) as u8;
    }
}

fn key_schedule(key: &[u8], offset: usize, reverse: bool) -> [u64; 16] {
    let bits = permute(read_block(key, offset), 64, &PC1);
    let mut left = bits >> 28;
    let mut right = bits & 0x0fff_ffff;
    let mut keys = [0u64; 16];
    for round in 0..16 {
        let shift = SHIFTS[round];
        left = ((left << shift) | (left >> (28 - shift))) & 0x0fff_ffff;
        right = ((right << shift) | (right >> (28 - shift))) & 0x0fff_ffff;
        let combined = (left << 28) | ((right << 1) & 0x0fff_ffff);
        let idx = if reverse { 15 - round } else { round };
        keys[idx] = permute(combined, 56, &PC2);
    }
    keys
}

fn schedules() -> &'static [[u64; 16]; 3] {
    static SCHEDULES: OnceLock<[[u64; 16]; 3]> = OnceLock::new();
    SCHEDULES.get_or_init(|| {
        let key = b"!@#)(*$%123ZXC!@!@#)(NHL";
        [key_schedule(key, 16, true), key_schedule(key, 8, false), key_schedule(key, 0, true)]
    })
}

fn des(value: u64, keys: &[u64; 16]) -> u64 {
    let initial = permute(value, 64, &IP);
    let mut left = initial >> 32;
    let mut right = initial & 0xffff_ffff;
    for &key in keys {
        let input = permute(right, 32, &EXPAND) ^ key;
        let mut substituted = 0u64;
        for b in 0..8 {
            let six = ((input >> (42 - b * 6)) & 63) as usize;
            let row = ((six & 32) >> 4) | (six & 1);
            let col = (six >> 1) & 15;
            substituted = (substituted << 4) | (BOXES[b][row * 16 + col] as u64);
        }
        let next = left ^ permute(substituted, 32, &P);
        left = right;
        right = next;
    }
    permute((right << 32) | left, 64, &INVERSE)
}

/// 解密 QQ QRC 字符串，返回 XML 或纯文本歌词内容（与上游 `QqLyrics.plaintext` 一致）。
pub fn qrc_plaintext(value: &str) -> Result<String> {
    if value.is_empty() || value.len() > MAX_INPUT_LEN {
        return Ok(String::new());
    }
    let trimmed_start = value.trim_start();
    if trimmed_start.starts_with('<') || trimmed_start.starts_with('[') {
        return Ok(value.to_owned());
    }
    if value.len() % 2 != 0 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::decode("QRC hex string has odd length or non-hex characters"));
    }
    let data: Vec<u8> = (0..value.len() / 2)
        .map(|i| u8::from_str_radix(&value[i * 2..i * 2 + 2], 16))
        .collect::<std::result::Result<Vec<u8>, _>>()
        .map_err(|e| Error::decode(format!("QRC hex parse error: {e}")))?;

    let decoded: Vec<u8> = if data.len() % 8 == 0 {
        let mut out = vec![0u8; data.len()];
        for offset in (0..data.len()).step_by(8) {
            let mut block = read_block(&data, offset);
            for schedule in schedules() {
                block = des(block, schedule);
            }
            write_block(block, &mut out, offset);
        }
        out
    } else {
        data.clone()
    };

    if let Ok(text) = inflate_text(&decoded) {
        return Ok(text);
    }
    inflate_text(&data).map_err(Error::decode)
}

fn inflate_text(data: &[u8]) -> std::result::Result<String, String> {
    let bytes = inflate_zlib_bounded(data, MAX_PLAIN_TEXT)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn decode_qrc(value: &str) -> Result<Vec<LyricLine>> {
    let plain = qrc_plaintext(value)?;
    Ok(parse_qrc(&plain))
}

pub fn parse_qrc(xml: &str) -> Vec<LyricLine> {
    let attr = extract_lyric_content(xml).unwrap_or_else(|| xml.to_owned());
    let content = unescape_entities(&attr);
    let mut out: Vec<LyricLine> = Vec::new();

    for raw in split_lines_kotlin(&content) {
        let trimmed = raw.trim();
        let Some((body_start, start, _line_dur)) = parse_ms_duration_header(trimmed) else { continue };
        let body = &trimmed[body_start..];
        let words = scan_qrc_words(body);
        let text = if words.is_empty() {
            body.to_owned()
        } else {
            words.iter().map(|w| w.text.as_str()).collect()
        };
        if text.trim().is_empty() || is_credit(&text) {
            continue;
        }
        out.push(LyricLine::new(start, text, if words.is_empty() { None } else { Some(words) }, None));
    }
    out.sort_by_key(|l| l.time_ms);

    if out.is_empty() { parse_lrc(&content) } else { out }
}

fn extract_lyric_content(xml: &str) -> Option<String> {
    let needle = "LyricContent";
    let pos = xml.find(needle)?;
    let b = xml.as_bytes();
    let mut i = pos + needle.len();
    while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r') { i += 1; }
    if b.get(i) != Some(&b'=') { return None; }
    i += 1;
    while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r') { i += 1; }
    if b.get(i) != Some(&b'"') { return None; }
    i += 1;
    let close = xml[i..].find('"').map(|r| i + r)?;
    Some(xml[i..close].to_owned())
}

/// 严格按上游替换顺序执行（`&amp;` 最后替换，避免二次转义还原）。
fn unescape_entities(s: &str) -> String {
    s.replace("&#10;", "\n")
        .replace("&#13;", "\r")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// 扫描正则 `(.*?)\((\d+),(\d+)\)`（非重叠 findAll）。
fn scan_qrc_words(body: &str) -> Vec<LyricWord> {
    let bytes = body.as_bytes();
    let mut out = Vec::new();
    let mut pos = 0usize;
    let mut search = 0usize;
    while search < bytes.len() {
        let Some(rel_open) = body[search..].find('(') else { break };
        let open = search + rel_open;
        let mut i = open + 1;
        let t1 = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
        if i == t1 || bytes.get(i) != Some(&b',') { search = open + 1; continue; }
        i += 1;
        let t2 = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
        if i == t2 || bytes.get(i) != Some(&b')') { search = open + 1; continue; }

        let start = std::str::from_utf8(&bytes[t1..t2 - 1]).ok().and_then(|s| s.parse::<i64>().ok());
        let dur = std::str::from_utf8(&bytes[t2..i]).ok().and_then(|s| s.parse::<i64>().ok());
        if let (Some(st), Some(d)) = (start, dur) {
            out.push(LyricWord::new(st, d, &body[pos..open]));
            pos = i + 1;
            search = pos;
        } else {
            search = i + 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::deflate::build_zlib_stored;

    /// 测试用 QRC 加密器：逆 Feistel 轮序对明文 zlib 块做逆向三次 DES，再按 write_block 特殊序写出并转 hex。
    fn encrypt_qrc_for_test(plain_xml: &str) -> String {
        let z = build_zlib_stored(plain_xml.as_bytes());
        let mut padded = z.clone();
        while padded.len() % 8 != 0 {
            padded.push(0);
        }
        let s = schedules();
        let rev: Vec<[u64; 16]> = s.iter().map(|sch| {
            let mut r = *sch;
            r.reverse();
            r
        }).collect();
        let mut out_bytes = vec![0u8; padded.len()];
        for off in (0..padded.len()).step_by(8) {
            let mut b = read_block(&padded, off);
            // E = F(rev_s0) ∘ F(rev_s1) ∘ F(rev_s2)
            b = des(b, &rev[2]);
            b = des(b, &rev[1]);
            b = des(b, &rev[0]);
            write_block(b, &mut out_bytes, off);
        }
        out_bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn qrc_encrypt_decrypt_roundtrip_with_custom_des_and_xml() {
        let xml = r#"<QrcInfos><LyricInfo><Lyric_1 LyricContent="[0,1000]&#10;[1000,2000]你(1000,300)好(1300,200)(1500,300)x(1800,200)世界(2000,500)呀(2500,500)"/><Translate/></LyricInfo></QrcInfos>"#;
        let hex = encrypt_qrc_for_test(xml);
        let recovered = qrc_plaintext(&hex).expect("decrypt ok");
        assert_eq!(recovered, xml);
        let lines = decode_qrc(&hex).expect("qrc decode ok");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].time_ms, 1000);
        assert_eq!(lines[0].text, "你好x世界呀");
        assert_eq!(lines[0].words.as_ref().unwrap().len(), 6); // 上游 QRC 不过滤空文本词
        assert_eq!(lines[0].words.as_ref().unwrap()[2].text, ""); // 上游 QRC 保留空文本词
        assert_eq!(lines[0].words.as_ref().unwrap()[4].text, "世界");
    }

    #[test]
    fn qrc_plain_xml_passthrough_and_lrc_fallback() {
        let plain_lrc = "[00:01.00]普通歌词\n[00:02.50]第二句";
        let lines = decode_qrc(plain_lrc).unwrap();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1].time_ms, 2_500);
        assert!(qrc_plaintext("zz").is_err());
        assert!(qrc_plaintext("abc").is_err());
    }
}
