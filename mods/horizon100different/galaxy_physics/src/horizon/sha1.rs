//! SHA-1（手写，零外部依赖）。
//!
//! ## 为什么需要它
//!
//! 玩家的皮肤在 Horizon 的共享图集里，sprite 名是
//! `skins/` + SHA-1(哈希串的 UTF-16LE 字节) 的 40 位小写 hex。
//! 模组要自己算出这个 sprite 名（typed API 不转发玩家的 `PlayerInfo.skin`），
//! 而物理内核那边是**零外部依赖**的移植，进不来 sha1  crate，
//! 所以这里手写一份。
//!
//! 对应 Horizon 侧 `horizon-client-render/src/skins.rs` 的
//! `skin_location` / `location`。
//!
//! SHA-1 在这里只用来**给纹理起名字**（和原版一样），不碰任何安全场景。

/// SHA-1 的摘要（20 字节）。
pub fn sha1(data: &[u8]) -> [u8; 20] {
    // SHA-1 的初始值（FIPS 180-1）。
    let mut h: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];

    // 填充：0x80，补 0 到 56 (mod 64)，再接 8 字节的大端比特长度。
    let bit_length = (data.len() as u64).wrapping_mul(8);
    let mut message = Vec::with_capacity(data.len() + 72);
    message.extend_from_slice(data);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_length.to_be_bytes());

    for chunk in message.chunks(64) {
        // 消息调度：前 16 个字直接取，后面按 SHA-1 的递推式展开到 80 个。
        let mut w = [0u32; 80];
        for (index, word) in w.iter_mut().take(16).enumerate() {
            let at = index * 4;
            *word = u32::from_be_bytes([
                chunk[at],
                chunk[at + 1],
                chunk[at + 2],
                chunk[at + 3],
            ]);
        }
        for index in 16..80 {
            w[index] =
                (w[index - 3] ^ w[index - 8] ^ w[index - 14] ^ w[index - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (index, &word) in w.iter().enumerate() {
            let (f, k) = match index {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999_u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }

    let mut out = [0u8; 20];
    for (index, value) in h.iter().enumerate() {
        out[index * 4..index * 4 + 4].copy_from_slice(&value.to_be_bytes());
    }
    out
}

/// 摘要的小写 hex（40 位）。
pub fn hex(digest: &[u8]) -> String {
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// 一个字符串的 UTF-16LE 字节（Java 的 `String` 在 NBT 与哈希里的字节形式）。
pub fn utf16le(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FIPS 180-2 的三个标准向量。
    #[test]
    fn matches_the_standard_vectors() {
        assert_eq!(
            hex(&sha1(b"")),
            "da39a3ee5e6b4b0d3255bfef95601890afd80709"
        );
        assert_eq!(
            hex(&sha1(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        assert_eq!(
            hex(&sha1(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
    }

    /// 跨过填充边界的长度（55、56、64 字节）都要对。
    #[test]
    fn handles_the_padding_boundaries() {
        assert_eq!(
            hex(&sha1(&[b'a'; 55])),
            "c1c8bbdc22796e28c0e15163d20899b65621d65a"
        );
        assert_eq!(
            hex(&sha1(&[b'a'; 56])),
            "c2db330f6083854c99d4b5bfb6e8f29f201be699"
        );
        assert_eq!(
            hex(&sha1(&[b'a'; 64])),
            "0098ba824b5c16427bd7a1122a5a442a25ec644d"
        );
    }

    /// UTF-16LE：Java 字符串的字节形式不是 UTF-8。
    #[test]
    fn utf16le_is_not_utf8() {
        assert_eq!(utf16le("ab"), vec![b'a', 0, b'b', 0]);
        // 非 ASCII 用代理对（两个 u16）。
        assert_eq!(utf16le("😀").len(), 4);
    }
}
