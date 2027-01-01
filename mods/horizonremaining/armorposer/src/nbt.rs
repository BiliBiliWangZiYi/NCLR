//! Compound helpers, and `CompoundTag.toString()` (`StringTagVisitor`).

use mod_api::{Compound, Tag};

pub fn get<'a>(c: &'a Compound, k: &str) -> Option<&'a Tag> {
    c.get(&k.into())
}

pub fn put(c: &mut Compound, k: &str, v: Tag) {
    c.insert(k.into(), v);
}

pub fn number(tag: &Tag) -> Option<f64> {
    Some(match tag {
        Tag::Byte(v) => f64::from(*v),
        Tag::Short(v) => f64::from(*v),
        Tag::Int(v) => f64::from(*v),
        Tag::Long(v) => *v as f64,
        Tag::Float(v) => f64::from(f32::from_bits(*v)),
        Tag::Double(v) => f64::from_bits(*v),
        _ => return None,
    })
}

/// `getBooleanOr(key, false)`.
pub fn boolean(c: &Compound, k: &str) -> bool {
    get(c, k).and_then(number).is_some_and(|v| v != 0.0)
}

/// `getDoubleOr(key, other)`.
pub fn double_or(c: &Compound, k: &str, other: f64) -> f64 {
    get(c, k).and_then(number).unwrap_or(other)
}

pub fn compound<'a>(c: &'a Compound, k: &str) -> Option<&'a Compound> {
    match get(c, k) {
        Some(Tag::Compound(v)) => Some(v),
        _ => None,
    }
}

pub fn list<'a>(c: &'a Compound, k: &str) -> &'a [Tag] {
    match get(c, k) {
        Some(Tag::List(v)) => v,
        _ => &[],
    }
}

pub fn strings(c: &Compound, k: &str) -> Vec<String> {
    list(c, k)
        .iter()
        .filter_map(|t| match t {
            Tag::String(s) => Some(s.to_string_lossy()),
            _ => None,
        })
        .collect()
}

pub fn boolean_tag(v: bool) -> Tag {
    Tag::Byte(i8::from(v))
}

pub fn float_tag(v: f32) -> Tag {
    Tag::Float(v.to_bits())
}

pub fn double_tag(v: f64) -> Tag {
    Tag::Double(v.to_bits())
}

pub fn vector(v: [f64; 3]) -> Tag {
    Tag::List(v.iter().map(|v| double_tag(*v)).collect())
}

/// `CompoundTag.merge`: compounds merge key by key, anything else replaces.
pub fn merge(into: &mut Compound, other: &Compound) {
    for (k, v) in other {
        match (into.get_mut(k), v) {
            (Some(Tag::Compound(a)), Tag::Compound(b)) => merge(a, b),
            _ => {
                into.insert(k.clone(), v.clone());
            }
        }
    }
}

pub use crate::snbt::parse;

/// `Float.toString` / `Double.toString`: `digits` is the shortest form in Rust's `{:e}`.
fn java_number(v: f64, shortest_exp: String) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    let (mantissa, exp) = shortest_exp.split_once('e').expect("an exponent");
    let exp: i32 = exp.parse().expect("an exponent");
    let negative = mantissa.starts_with('-');
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let sign = if negative { "-" } else { "" };
    if v != 0.0 && !(1e-3..1e7).contains(&v.abs()) {
        let rest = if digits.len() > 1 { &digits[1..] } else { "0" };
        return format!("{sign}{}.{rest}E{exp}", &digits[..1]);
    }
    if exp < 0 {
        return format!("{sign}0.{}{digits}", "0".repeat((-exp - 1) as usize));
    }
    let whole = exp as usize + 1;
    if digits.len() > whole {
        format!("{sign}{}.{}", &digits[..whole], &digits[whole..])
    } else {
        format!("{sign}{digits}{}.0", "0".repeat(whole - digits.len()))
    }
}

pub fn java_float(v: f32) -> String {
    java_number(f64::from(v), format!("{v:e}"))
}

pub fn java_double(v: f64) -> String {
    java_number(v, format!("{v:e}"))
}

/// `StringTag.quoteAndEscape`.
fn quote(out: &mut String, s: &str) {
    let mut q = None;
    let mut body = String::new();
    for c in s.chars() {
        match c {
            '\\' => body.push_str("\\\\"),
            '"' | '\'' => {
                let quote = *q.get_or_insert(if c == '"' { '\'' } else { '"' });
                if quote == c {
                    body.push('\\');
                }
                body.push(c);
            }
            '\n' => body.push_str("\\n"),
            '\t' => body.push_str("\\t"),
            '\r' => body.push_str("\\r"),
            '\u{8}' => body.push_str("\\b"),
            '\u{c}' => body.push_str("\\f"),
            c if c < ' ' => body.push_str(&format!("\\x{:02X}", c as u32)),
            c => body.push(c),
        }
    }
    let q = q.unwrap_or('"');
    out.push(q);
    out.push_str(&body);
    out.push(q);
}

/// An unquoted key: `[A-Za-z_][A-Za-z0-9._+-]*`, not `true`/`false`.
fn plain_key(k: &str) -> bool {
    let mut chars = k.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c))
        && !k.eq_ignore_ascii_case("true")
        && !k.eq_ignore_ascii_case("false")
}

fn write(out: &mut String, tag: &Tag) {
    match tag {
        Tag::End => out.push_str("END"),
        Tag::Byte(v) => out.push_str(&format!("{v}b")),
        Tag::Short(v) => out.push_str(&format!("{v}s")),
        Tag::Int(v) => out.push_str(&v.to_string()),
        Tag::Long(v) => out.push_str(&format!("{v}L")),
        Tag::Float(v) => out.push_str(&format!("{}f", java_float(f32::from_bits(*v)))),
        Tag::Double(v) => out.push_str(&format!("{}d", java_double(f64::from_bits(*v)))),
        Tag::String(s) => quote(out, &s.to_string_lossy()),
        Tag::ByteArray(v) => array(out, "[B;", v.iter().map(|b| format!("{}B", *b as i8))),
        Tag::IntArray(v) => array(out, "[I;", v.iter().map(i32::to_string)),
        Tag::LongArray(v) => array(out, "[L;", v.iter().map(|v| format!("{v}L"))),
        Tag::List(v) => {
            out.push('[');
            for (i, t) in v.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write(out, t);
            }
            out.push(']');
        }
        Tag::Compound(c) => write_compound(out, c),
    }
}

fn array(out: &mut String, open: &str, items: impl Iterator<Item = String>) {
    out.push_str(open);
    out.push_str(&items.collect::<Vec<_>>().join(","));
    out.push(']');
}

fn write_compound(out: &mut String, c: &Compound) {
    out.push('{');
    for (i, (k, v)) in c.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let k = k.to_string_lossy();
        if plain_key(&k) {
            out.push_str(&k);
        } else {
            quote(out, &k);
        }
        out.push(':');
        write(out, v);
    }
    out.push('}');
}

pub fn to_snbt(c: &Compound) -> String {
    let mut out = String::new();
    write_compound(&mut out, c);
    out
}
