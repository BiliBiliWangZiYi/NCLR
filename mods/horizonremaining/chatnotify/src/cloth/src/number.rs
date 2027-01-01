//! The number and colour parsing of `IntegerListEntry`, `FloatListEntry` and `ColorEntry`, with
//! Java's `Integer.parseInt`, `Float.parseFloat`, `Long.parseLong` and `Float.toString`.

/// `AbstractNumberListEntry.stripCharacters`: what typing or pasting keeps.
pub fn strip_number_characters(s: &str) -> String {
    s.chars().filter(|c| c.is_numeric() || *c == '-' || *c == '.').collect()
}

/// `Integer.parseInt`: an optional sign and digits.
pub fn parse_int(s: &str) -> Option<i32> {
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// `Float.parseFloat` (decimal forms; the hexadecimal ones can't be typed here).
pub fn parse_float(s: &str) -> Option<f32> {
    parse_decimal(s)
}

/// `Double.parseDouble`, the same forms.
pub fn parse_double(s: &str) -> Option<f64> {
    parse_decimal(s)
}

fn parse_decimal<T: std::str::FromStr + From<f32> + std::ops::Neg<Output = T>>(s: &str) -> Option<T> {
    let s = s.trim_matches(|c: char| c <= ' ');
    let (negative, body) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let sign = |v: T| if negative { -v } else { v };
    match body {
        "NaN" => return Some(T::from(f32::NAN)),
        "Infinity" => return Some(sign(T::from(f32::INFINITY))),
        _ => {}
    }
    let body = body.strip_suffix(['f', 'F', 'd', 'D']).unwrap_or(body);
    // Rust also takes "inf", "nan" and a second sign, which Java refuses.
    if !body.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
        return None;
    }
    body.parse::<T>().ok().map(sign)
}

/// `Float.toString`: at least one digit after the point, and `1.0E7` outside 10^-3..10^7.
pub fn float_to_string(v: f32) -> String {
    decimal_to_string(v)
}

/// `Double.toString`, the same shape.
pub fn double_to_string(v: f64) -> String {
    decimal_to_string(v)
}

fn decimal_to_string<T: Copy + Into<f64> + std::fmt::Display + std::fmt::LowerExp>(v: T) -> String {
    let wide: f64 = v.into();
    if wide.is_nan() {
        return "NaN".into();
    }
    if wide.is_infinite() {
        return if wide > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    let a = wide.abs();
    if a == 0.0 || (1.0e-3..1.0e7).contains(&a) {
        let s = v.to_string();
        return if s.contains('.') { s } else { format!("{s}.0") };
    }
    let s = format!("{v:e}");
    let (mantissa, exponent) = s.split_once('e').unwrap_or((&s, "0"));
    let dot = if mantissa.contains('.') { "" } else { ".0" };
    format!("{mantissa}{dot}E{exponent}")
}

/// `ColorEntry.ColorError`, as the end of `text.cloth-config.error.color.<name>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorError {
    NoAlphaAllowed,
    InvalidColor,
}

impl ColorError {
    pub fn key(self) -> &'static str {
        match self {
            ColorError::NoAlphaAllowed => "text.cloth-config.error.color.no_alpha_allowed",
            ColorError::InvalidColor => "text.cloth-config.error.color.invalid_color",
        }
    }
}

/// `Long.parseLong(s, radix)`.
fn parse_long(s: &str, radix: u32) -> Option<i64> {
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    i64::from_str_radix(s, radix).ok()
}

/// `ColorEntry.getColorValue`: `#hex` or a decimal number. (Java's channel range checks can't
/// fail, each channel being one byte.)
pub fn parse_color(s: &str, alpha: bool) -> Result<i32, ColorError> {
    let color = if let Some(hex) = s.strip_prefix('#') {
        if hex.chars().count() > 8 {
            return Err(ColorError::InvalidColor);
        }
        if !alpha && hex.chars().count() > 6 {
            return Err(ColorError::NoAlphaAllowed);
        }
        parse_long(hex, 16)
    } else {
        parse_long(s, 10)
    };
    let color = color.ok_or(ColorError::InvalidColor)? as i32;
    if !alpha && (color >> 24) & 0xFF > 0 {
        return Err(ColorError::NoAlphaAllowed);
    }
    Ok(color)
}

/// `ColorEntry.getHexColorString`.
pub fn color_to_string(color: i32, alpha: bool) -> String {
    let width = if alpha { 8 } else { 6 };
    format!("#{:0width$x}", color as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_keeps_digits_sign_and_point() {
        assert_eq!(strip_number_characters("-1a.5e 3x"), "-1.53");
        assert_eq!(strip_number_characters("Infinity"), "");
    }

    #[test]
    fn ints_as_java() {
        assert_eq!(parse_int("5"), Some(5));
        assert_eq!(parse_int("-2147483648"), Some(i32::MIN));
        assert_eq!(parse_int("+7"), Some(7));
        assert_eq!(parse_int("2147483648"), None);
        for bad in ["", "-", "1.0", " 1", "1-", "--1"] {
            assert_eq!(parse_int(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn floats_as_java() {
        assert_eq!(parse_float("4"), Some(4.0));
        assert_eq!(parse_float("4."), Some(4.0));
        assert_eq!(parse_float("-.5"), Some(-0.5));
        assert_eq!(parse_float(" 1.5f "), Some(1.5));
        assert_eq!(parse_float("1e3"), Some(1000.0));
        assert_eq!(parse_float("-Infinity"), Some(f32::NEG_INFINITY));
        assert!(parse_float("NaN").is_some_and(f32::is_nan));
        for bad in ["", "-", ".", "1.2.3", "inf", "nan", "--1", "1-"] {
            assert_eq!(parse_float(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn float_text_as_java() {
        assert_eq!(float_to_string(4.0), "4.0");
        assert_eq!(float_to_string(0.0), "0.0");
        assert_eq!(float_to_string(-12.5), "-12.5");
        assert_eq!(float_to_string(0.001), "0.001");
        assert_eq!(float_to_string(1.0e-4), "1.0E-4");
        assert_eq!(float_to_string(1.5e7), "1.5E7");
        assert_eq!(float_to_string(1.0e7), "1.0E7");
    }

    #[test]
    fn colors_with_alpha() {
        assert_eq!(parse_color("#aa000000", true), Ok(0xaa00_0000_u32 as i32));
        assert_eq!(parse_color("#FFffffff", true), Ok(-1));
        assert_eq!(parse_color("#fff", true), Ok(0xfff));
        assert_eq!(parse_color("-1", true), Ok(-1));
        assert_eq!(parse_color("255", true), Ok(255));
        for bad in ["", "#", "#123456789", "#gg", "0x10", " #fff", "1.5"] {
            assert_eq!(parse_color(bad, true), Err(ColorError::InvalidColor), "{bad:?}");
        }
    }

    #[test]
    fn colors_without_alpha() {
        assert_eq!(parse_color("#ff5555", false), Ok(0xff5555));
        assert_eq!(parse_color("#00ff5555", false), Err(ColorError::NoAlphaAllowed));
        assert_eq!(parse_color("-1", false), Err(ColorError::NoAlphaAllowed));
    }

    #[test]
    fn color_text_round_trips() {
        for c in [0, -1, 0x44ff_5555, 0xaa00_0000_u32 as i32, 0xffff_5555_u32 as i32] {
            assert_eq!(parse_color(&color_to_string(c, true), true), Ok(c));
        }
        assert_eq!(color_to_string(0x44000000, true), "#44000000");
        assert_eq!(color_to_string(0x5555, false), "#005555");
    }
}
