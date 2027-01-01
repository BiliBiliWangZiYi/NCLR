//! The game's saved data, as programs' tables and back.

use mod_api::{Compound, Tag};
use mainframe::computers::addon::Value;
use serde_json::Value as Json;

/// How deep tables may nest.
const DEPTH: usize = 64;

pub fn to_value(tag: &Tag) -> Value {
    fn numbers<T: Copy>(all: &[T], number: impl Fn(T) -> f64) -> Value {
        Value::list(all.iter().map(|n| Value::Number(number(*n))))
    }
    match tag {
        Tag::End => Value::Nil,
        Tag::Byte(n) => Value::from(i32::from(*n)),
        Tag::Short(n) => Value::from(i32::from(*n)),
        Tag::Int(n) => Value::from(*n),
        Tag::Long(n) => Value::from(*n),
        Tag::Float(bits) => Value::from(f64::from(f32::from_bits(*bits))),
        Tag::Double(bits) => Value::from(f64::from_bits(*bits)),
        Tag::String(s) => Value::from(s.to_string_lossy()),
        Tag::List(all) => Value::list(all.iter().map(to_value)),
        Tag::Compound(fields) => compound(fields),
        Tag::ByteArray(all) => numbers(all, |n| f64::from(n as i8)),
        Tag::IntArray(all) => numbers(all, f64::from),
        Tag::LongArray(all) => numbers(all, |n| n as f64),
    }
}

pub fn compound(fields: &Compound) -> Value {
    Value::Table(fields.iter().map(|(k, v)| (Value::from(k.to_string_lossy()), to_value(v))).collect())
}

fn number(n: f64) -> Tag {
    if n.trunc() != n || n.abs() >= 9e15 {
        Tag::Double(n.to_bits())
    } else if let Ok(small) = i32::try_from(n as i64) {
        Tag::Int(small)
    } else {
        Tag::Long(n as i64)
    }
}

/// A table whose keys are 1 to n is a list, any other a compound.
fn from_value(value: &Value, depth: usize) -> Result<Tag, String> {
    let inside = |v: &Value| from_value(v, depth + 1);
    Ok(match value {
        Value::Nil => return Err("nil can't be stored".into()),
        Value::Bool(b) => Tag::Byte(i8::from(*b)),
        Value::Number(n) => number(*n),
        Value::String(bytes) => Tag::String(String::from_utf8_lossy(bytes).as_ref().into()),
        Value::Shared(v) => return from_value(v, depth),
        Value::Table(_) if depth >= DEPTH => return Err("Tables are too deep".into()),
        Value::Table(fields) => {
            let mut keys: Vec<f64> = fields.iter().filter_map(|(k, _)| k.as_number()).collect();
            keys.sort_by(f64::total_cmp);
            let list = !fields.is_empty() && keys.len() == fields.len() && keys.iter().enumerate().all(|(i, k)| *k == (i + 1) as f64);
            if list {
                let mut all: Vec<_> = fields.iter().collect();
                all.sort_by(|a, b| a.0.as_number().unwrap_or(0.0).total_cmp(&b.0.as_number().unwrap_or(0.0)));
                Tag::List(all.into_iter().map(|(_, v)| inside(v)).collect::<Result<_, _>>()?)
            } else {
                let field = |(k, v): &(Value, Value)| {
                    let name = match k {
                        Value::String(name) => String::from_utf8_lossy(name).into_owned(),
                        Value::Number(n) => n.to_string(),
                        _ => return Err("A key must be a string or a number".to_string()),
                    };
                    Ok((name.as_str().into(), inside(v)?))
                };
                Tag::Compound(fields.iter().map(field).collect::<Result<_, String>>()?)
            }
        }
    })
}

/// A program's table, to be saved.
pub fn from_table(value: &Value) -> Result<Compound, String> {
    match from_value(value, 0)? {
        Tag::Compound(fields) => Ok(fields),
        _ => Err("The table needs names for its values".into()),
    }
}

fn from_json_value(json: &Json) -> Result<Tag, String> {
    Ok(match json {
        Json::Null => return Err("null can't be stored".into()),
        Json::Bool(b) => Tag::Byte(i8::from(*b)),
        Json::Number(n) => n.as_i64().map_or_else(|| number(n.as_f64().unwrap_or(0.0)), |n| i32::try_from(n).map_or(Tag::Long(n), Tag::Int)),
        Json::String(s) => Tag::String(s.as_str().into()),
        Json::Array(all) => Tag::List(all.iter().map(from_json_value).collect::<Result<_, _>>()?),
        Json::Object(fields) => Tag::Compound(fields.iter().map(|(k, v)| Ok((k.as_str().into(), from_json_value(v)?))).collect::<Result<_, String>>()?),
    })
}

pub fn from_json(json: &str) -> Result<Compound, String> {
    // The reader itself refuses what nests more than 128 deep.
    match from_json_value(&serde_json::from_str(json).map_err(|e| format!("Incorrect json: {e}"))?)? {
        Tag::Compound(fields) => Ok(fields),
        _ => Err("The json must be an object".into()),
    }
}

/// About how many characters the data is as text.
pub fn size(fields: &Compound) -> usize {
    fn one(tag: &Tag) -> usize {
        match tag {
            Tag::String(s) => s.to_string_lossy().len() + 2,
            Tag::List(all) => all.iter().map(|t| one(t) + 1).sum::<usize>() + 2,
            Tag::Compound(fields) => size(fields),
            Tag::ByteArray(all) => all.len() * 4,
            Tag::IntArray(all) => all.len() * 8,
            Tag::LongArray(all) => all.len() * 12,
            _ => 8,
        }
    }
    fields.iter().map(|(k, v)| k.to_string_lossy().len() + one(v) + 2).sum::<usize>() + 2
}

/// Whether `have` has all that `want` asks for: a table may have more than what's asked.
pub fn has(have: &Value, want: &Value) -> bool {
    match (have, want) {
        (Value::Table(have), Value::Table(want)) => want.iter().all(|(k, v)| have.iter().any(|(k2, v2)| k == k2 && has(v2, v))),
        (Value::Number(n), Value::Bool(b)) => *n == f64::from(u8::from(*b)),
        _ => have == want,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::table;

    #[test]
    fn a_table_comes_back_as_it_was() {
        let given = table([("name", "x".into()), ("n", 5.into()), ("half", 0.5.into()), ("big", 5_000_000_000_i64.into()), ("list", Value::list([1.into(), "a".into()]))]);
        let back = compound(&from_table(&given).unwrap());
        assert!(has(&back, &given) && has(&given, &back), "{back:?}");
    }

    #[test]
    fn what_can_t_be_saved_says_so() {
        assert!(from_table(&Value::list([1.into()])).is_err(), "a list has no names");
        assert!(from_table(&5.into()).is_err());
        let deep = (0..100).fold(table([]), |inner, _| table([("a", inner)]));
        assert!(from_table(&deep).is_err());
    }

    #[test]
    fn json_is_read() {
        let read = compound(&from_json(r#"{"a":[1,2.5],"b":{"c":true}}"#).unwrap());
        assert_eq!(read.field("a"), Some(&Value::list([1.into(), 2.5.into()])));
        assert!(has(&read, &table([("b", table([("c", true.into())]))])));
        for bad in ["[1]", "{", "null", r#"{"a":null}"#] {
            assert!(from_json(bad).is_err(), "{bad}");
        }
        assert!(size(&from_json(r#"{"a":"0123456789"}"#).unwrap()) >= 10);
    }

    #[test]
    fn a_filter_asks_for_a_part() {
        let have = table([("a", 1.into()), ("b", table([("c", 2.into()), ("d", 3.into())]))]);
        assert!(has(&have, &table([("b", table([("d", 3.into())]))])));
        assert!(!has(&have, &table([("b", table([("d", 4.into())]))])));
    }
}
