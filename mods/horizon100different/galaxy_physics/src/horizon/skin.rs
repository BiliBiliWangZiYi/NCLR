//! 玩家皮肤判定：细手臂（Alex）还是粗手臂（Steve）。
//!
//! 服务端不持有皮肤对象，只有登录时发来的游戏档案属性。细手臂的标记就在
//! `textures` 属性里：base64 编码的 JSON，其中 `"metadata":{"model":"slim"}`。
//!
//! 对应 Java `dev.noendbymurder.physics.ServerRagdolls.isSlimSkin`：
//! 解不出来时回退到粗手臂——粗手臂是原版默认，视觉误差比"细手臂的人变粗"更不刺眼。
//!
//! 这里手写 base64 解码：物理内核不许引入外部 crate。

use mod_api::GameProfile;

/// 档案里标记皮肤的那条属性名。
const TEXTURES: &str = "textures";

/// 细手臂在 textures JSON 里的标记。
const SLIM_MARKER: &str = "\"slim\"";

/// 这个玩家的皮肤是不是细手臂（Alex）。
pub fn is_slim(profile: &GameProfile) -> bool {
    let Some(value) = profile
        .properties
        .iter()
        .find(|property| property.name == TEXTURES)
    else {
        return false;
    };
    let Some(decoded) = decode_base64(&value.value) else {
        return false;
    };
    let Ok(text) = String::from_utf8(decoded) else {
        return false;
    };
    text.contains(SLIM_MARKER)
}

/// 解 base64。失败（非法字符或长度不对）返回 `None`。
///
/// 只用标准字母表（`A-Z` `a-z` `0-9` `+` `/`）与 `=` 补位；`textures` 属性
/// 用的是标准 base64，不是 URL 安全的变体。
pub fn decode_base64(input: &str) -> Option<Vec<u8>> {
    fn value_of(byte: u8) -> Option<u8> {
        match byte {
            b'A'..=b'Z' => Some(byte - b'A'),
            b'a'..=b'z' => Some(byte - b'a' + 26),
            b'0'..=b'9' => Some(byte - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }

    let bytes = input.as_bytes();
    // 补位只在末尾，且最多两个。
    let padding = bytes.iter().rev().take_while(|b| **b == b'=').count();
    if padding > 2 {
        return None;
    }
    let body = &bytes[..bytes.len() - padding];
    if body.len() % 4 == 1 {
        return None;
    }

    let mut out = Vec::with_capacity(body.len() * 3 / 4);
    let mut accumulator: u32 = 0;
    let mut bits = 0u32;
    for byte in body {
        let value = value_of(*byte)?;
        accumulator = (accumulator << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((accumulator >> bits) & 0xFF) as u8);
        }
    }
    // 剩下的位必须是零（合法 base64 的补位位）。
    if bits > 0 && (accumulator & ((1 << bits) - 1)) != 0 {
        return None;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// base64("slim") = "c2xpbQ=="
    #[test]
    fn decodes_base64() {
        assert_eq!(decode_base64("c2xpbQ==").as_deref(), Some(&b"slim"[..]));
        assert_eq!(decode_base64("aGk=").as_deref(), Some(&b"hi"[..]));
        assert_eq!(decode_base64("aGkh").as_deref(), Some(&b"hi!"[..]));
        assert_eq!(decode_base64("").as_deref(), Some(&b""[..]));
    }

    #[test]
    fn refuses_malformed_base64() {
        assert!(decode_base64("a").is_none());
        assert!(decode_base64("a===").is_none());
        assert!(decode_base64("a!==").is_none());
        assert!(decode_base64("aGkh=bGk=").is_none());
    }
}
