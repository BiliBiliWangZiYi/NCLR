//! The two pieces of Java's number formatting this mod's text depends on:
//! `Double.toString` (toml4j writes doubles with it) and `String.format("%.2f")`.

/// The shortest decimal digits that round-trip `v` (Java 19+ `Double.toString` and Rust
/// both pick them), as `(negative, digits, exponent)` with `v = 0.digits × 10^exponent`.
fn shortest(v: f64) -> (bool, Vec<u8>, i32) {
    let s = format!("{:e}", v.abs());
    let (mantissa, exp) = s.split_once('e').unwrap_or((&s, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect();
    (v.is_sign_negative(), digits, exp + 1)
}

/// `Double.toString(v)`.
pub fn double_to_string(v: f64) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    let sign = if v.is_sign_negative() { "-" } else { "" };
    if v == 0.0 {
        return format!("{sign}0.0");
    }
    let (_, digits, exp) = shortest(v);
    let a = v.abs();
    let digit_str: String = digits.iter().map(|d| char::from(b'0' + d)).collect();
    if (1e-3..1e7).contains(&a) {
        // Plain notation, at least one digit after the point.
        if exp <= 0 {
            format!("{sign}0.{}{}", "0".repeat((-exp) as usize), digit_str)
        } else {
            let e = exp as usize;
            let (int, frac) = if digit_str.len() > e {
                (digit_str[..e].to_string(), digit_str[e..].to_string())
            } else {
                (format!("{digit_str}{}", "0".repeat(e - digit_str.len())), "0".to_string())
            };
            format!("{sign}{int}.{frac}")
        }
    } else {
        // Computerized scientific notation: d.dddE±n.
        let frac = if digit_str.len() > 1 { &digit_str[1..] } else { "0" };
        format!("{sign}{}.{}E{}", &digit_str[..1], frac, exp - 1)
    }
}

/// `String.format("%.2f", v)` (`Locale.ROOT`-style digits): Java rounds the shortest
/// decimal form half-up, so 0.125 gives "0.13".
pub fn format_2f(v: f64) -> String {
    if !v.is_finite() {
        return if v.is_nan() { "NaN".into() } else if v > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    let (negative, digits, exp) = shortest(v);
    // Units of 0.01 as a digit list: the integer part of v × 100, plus the next digit.
    let scaled_exp = exp + 2;
    let mut kept: Vec<u8> = Vec::new();
    for i in 0..scaled_exp.max(0) {
        kept.push(*digits.get(i as usize).unwrap_or(&0));
    }
    let next = if scaled_exp < 0 { 0 } else { *digits.get(scaled_exp as usize).unwrap_or(&0) };
    if v == 0.0 {
        kept.clear();
    }
    let mut n: u128 = kept.iter().fold(0u128, |acc, d| acc * 10 + u128::from(*d));
    if next >= 5 && v != 0.0 {
        n += 1;
    }
    let int = n / 100;
    let frac = n % 100;
    let sign = if negative { "-" } else { "" };
    format!("{sign}{int}.{frac:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_to_string_matches_java() {
        assert_eq!(double_to_string(0.15), "0.15");
        assert_eq!(double_to_string(0.3), "0.3");
        assert_eq!(double_to_string(1.0), "1.0");
        assert_eq!(double_to_string(0.15 + 0.1 + 0.1), "0.35");
        assert_eq!(double_to_string(0.3 + 0.1), "0.4");
        assert_eq!(double_to_string(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(double_to_string(-0.05), "-0.05");
        assert_eq!(double_to_string(1e-4), "1.0E-4");
        assert_eq!(double_to_string(12345678.0), "1.2345678E7");
        assert_eq!(double_to_string(0.0), "0.0");
        assert_eq!(double_to_string(100.0), "100.0");
    }

    #[test]
    fn format_2f_rounds_half_up_like_java() {
        assert_eq!(format_2f(0.15), "0.15");
        assert_eq!(format_2f(0.125), "0.13");
        assert_eq!(format_2f(0.30000000000000004), "0.30");
        assert_eq!(format_2f(2.0), "2.00");
        assert_eq!(format_2f(-0.05), "-0.05");
        assert_eq!(format_2f(-0.0), "-0.00");
        assert_eq!(format_2f(0.0), "0.00");
        assert_eq!(format_2f(0.004), "0.00");
        assert_eq!(format_2f(0.005), "0.01");
        assert_eq!(format_2f(12.999), "13.00");
    }
}

/// `Double.parseDouble` for decimal input: surrounding whitespace, a `d`/`f` suffix, and only the
/// exact spellings `NaN` and `Infinity`.
pub fn parse_double(s: &str) -> Option<f64> {
    let s = s.trim_matches(|c: char| c <= ' ');
    let body = s.strip_prefix(['+', '-']).unwrap_or(s);
    if body == "NaN" || body == "Infinity" {
        return s.replace("Infinity", "inf").parse().ok();
    }
    if !body.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
        return None;
    }
    s.strip_suffix(['d', 'D', 'f', 'F']).unwrap_or(s).parse().ok()
}
