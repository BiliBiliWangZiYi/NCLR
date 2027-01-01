//! 上游 `ColorValue.kt` 逐行等价移植：配置里存 `#RRGGBB` 大写字符串，内部为 24 位 RGB。

/// 解析 `"#RRGGBB"` / `"RRGGBB"` / `"#RGB"`，非法返回 `None`。
/// 注意与 Kotlin `removePrefix("#")` 一致：只去掉**一个**前导 `#`。
pub fn parse_color(text: &str) -> Option<u32> {
    let trimmed = text.trim();
    let body = trimmed.strip_prefix('#').unwrap_or(trimmed);
    let expanded;
    let hex = if body.len() == 3 && body.bytes().all(|b| b.is_ascii_hexdigit()) {
        let mut out = String::with_capacity(6);
        for ch in body.chars() {
            out.push(ch);
            out.push(ch);
        }
        expanded = out;
        expanded.as_str()
    } else {
        body
    };

    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16).ok().map(|v| v & 0xFF_FFFF)
}

/// 与上游 `ColorValue.hex()` 一致：`"#" + %06X` 大写。
pub fn format_color(rgb: u32) -> String {
    format!("#{:06X}", rgb & 0xFF_FFFF)
}

/// 把 24 位 RGB 转为 ARGB `u32`（用于 `DrawContext`），alpha 固定为不透明或指定透明度。
pub fn rgb_to_argb(rgb: u32, alpha: u8) -> u32 {
    ((alpha as u32) << 24) | (rgb & 0xFF_FFFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_upstream_supported_formats() {
        assert_eq!(parse_color("#8EC5FF"), Some(0x8EC5FF));
        assert_eq!(parse_color("8EC5FF"), Some(0x8EC5FF));
        assert_eq!(parse_color("#abc"), Some(0xAABBCC));
        assert_eq!(parse_color("  #AbC  "), Some(0xAABBCC));
        assert_eq!(parse_color("000"), Some(0x000000));
    }

    #[test]
    fn rejects_invalid_colors() {
        assert_eq!(parse_color(""), None);
        assert_eq!(parse_color("#"), None);
        assert_eq!(parse_color("##123456"), None);
        assert_eq!(parse_color("#12345"), None);
        assert_eq!(parse_color("#1234567"), None);
        assert_eq!(parse_color("#GG0000"), None);
        assert_eq!(parse_color("#12 456"), None);
    }

    #[test]
    fn formats_canonical_uppercase_hex() {
        assert_eq!(format_color(0x1a2b3c), "#1A2B3C");
        assert_eq!(format_color(0xFFFF_FFFF), "#FFFFFF");
        assert_eq!(rgb_to_argb(0x8EC5FF, 0xFF), 0xFF8EC5FF);
    }
}
