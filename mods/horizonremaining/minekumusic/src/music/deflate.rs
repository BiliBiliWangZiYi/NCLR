//! 纯 Rust zlib 流解压（`miniz_oxide`），带严格输出字节上限，防止歌词压缩包造成内存耗尽。

/// 解压 zlib 数据并限制最大输出字节数；超出上限或数据损坏时返回 Err。
pub fn inflate_zlib_bounded(data: &[u8], max_output_bytes: usize) -> Result<Vec<u8>, String> {
    if data.is_empty() {
        return Err("zlib input is empty".to_owned());
    }
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(data, max_output_bytes)
        .map_err(|e| format!("zlib inflate failed: {e}"))
}

/// 测试用：构造合法 zlib 流（stored deflate 块 + Adler32），不需要额外压缩编码依赖。
#[cfg(test)]
pub(crate) fn build_zlib_stored(payload: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut pos = 0usize;
    loop {
        let end = (pos + 65_535).min(payload.len());
        let chunk = &payload[pos..end];
        let bfinal = if end == payload.len() { 1u8 } else { 0u8 };
        let len = chunk.len() as u16;
        out.push(bfinal);
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(chunk);
        pos = end;
        if pos >= payload.len() {
            break;
        }
    }
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in payload {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    out.extend_from_slice(&((b << 16) | a).to_be_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn bounded_inflate_roundtrips_and_rejects_bomb() {
        let mut enc = flate2_like_encoder(b"hello world hello world");
        assert_eq!(inflate_zlib_bounded(&enc, 1024).as_deref(), Ok(&b"hello world hello world"[..]));
        assert!(inflate_zlib_bounded(&enc, 8).is_err());
        enc.clear();
        assert!(inflate_zlib_bounded(&[], 1024).is_err());
        assert!(inflate_zlib_bounded(&[0x78, 0x9c, 0xff, 0xff], 1024).is_err());
    }

    // Build a minimal zlib stream (stored deflate block + Adler32) in pure test code.
    fn flate2_like_encoder(payload: &[u8]) -> Vec<u8> {
        let mut w = std::io::Cursor::new(Vec::new());
        w.write_all(&[0x78, 0x01]).ok();
        let len = payload.len() as u16;
        w.write_all(&[0x01, (len & 0xff) as u8, (len >> 8) as u8, !(len & 0xff) as u8, !(len >> 8) as u8]).ok();
        w.write_all(payload).ok();
        let mut a: u32 = 1;
        let mut b: u32 = 0;
        for &byte in payload {
            a = (a + byte as u32) % 65521;
            b = (b + a) % 65521;
        }
        w.write_all(&((b << 16) | a).to_be_bytes()).ok();
        w.into_inner()
    }
}
