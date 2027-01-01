//! An item's components as text and back, for the domain's stacks, which carry them unread.
//! Every tag is a JSON pair of its NBT type id and its value, so nothing changes type.

use mod_api::{Compound, Tag};
use serde_json::{Value, json};

/// None when there are none.
pub fn write(components: &Compound) -> Option<String> {
    (!components.is_empty()).then(|| entries(components).to_string())
}

pub fn read(text: &str) -> Option<Compound> {
    compound(&serde_json::from_str(text).ok()?)
}

fn entries(compound: &Compound) -> Value {
    compound
        .iter()
        .map(|(k, v)| json!([string(&k.0), tag(v)]))
        .collect()
}

fn string(units: &[u16]) -> Value {
    json!(String::from_utf16_lossy(units))
}

fn tag(t: &Tag) -> Value {
    match t {
        Tag::End => json!([0]),
        Tag::Byte(v) => json!([1, v]),
        Tag::Short(v) => json!([2, v]),
        Tag::Int(v) => json!([3, v]),
        Tag::Long(v) => json!([4, v]),
        Tag::Float(v) => json!([5, v]),
        Tag::Double(v) => json!([6, v]),
        Tag::ByteArray(v) => json!([7, v]),
        Tag::String(v) => json!([8, string(&v.0)]),
        Tag::List(v) => json!([9, v.iter().map(tag).collect::<Value>()]),
        Tag::Compound(v) => json!([10, entries(v)]),
        Tag::IntArray(v) => json!([11, v]),
        Tag::LongArray(v) => json!([12, v]),
    }
}

fn compound(v: &Value) -> Option<Compound> {
    let mut out = Compound::default();
    for entry in v.as_array()? {
        out.insert(entry.get(0)?.as_str()?.into(), untag(entry.get(1)?)?);
    }
    Some(out)
}

fn untag(v: &Value) -> Option<Tag> {
    fn of<T: serde::de::DeserializeOwned>(v: &Value) -> Option<T> {
        serde_json::from_value(v.get(1)?.clone()).ok()
    }
    Some(match v.get(0)?.as_u64()? {
        0 => Tag::End,
        1 => Tag::Byte(of(v)?),
        2 => Tag::Short(of(v)?),
        3 => Tag::Int(of(v)?),
        4 => Tag::Long(of(v)?),
        5 => Tag::Float(of(v)?),
        6 => Tag::Double(of(v)?),
        7 => Tag::ByteArray(of(v)?),
        8 => Tag::String(v.get(1)?.as_str()?.into()),
        9 => Tag::List(
            v.get(1)?
                .as_array()?
                .iter()
                .map(untag)
                .collect::<Option<_>>()?,
        ),
        10 => Tag::Compound(compound(v.get(1)?)?),
        11 => Tag::IntArray(of(v)?),
        12 => Tag::LongArray(of(v)?),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tag_comes_back_as_it_was() {
        let mut inner = Compound::default();
        inner.insert("name".into(), Tag::String("Büro \u{1F4BE} \"x\"".into()));
        inner.insert("empty".into(), Tag::List(Vec::new()));
        let mut all = Compound::default();
        for (name, tag) in [
            ("end", Tag::End),
            ("byte", Tag::Byte(-3)),
            ("short", Tag::Short(i16::MIN)),
            ("int", Tag::Int(i32::MAX)),
            ("long", Tag::Long(i64::MIN)),
            ("float", Tag::Float(f32::NAN.to_bits())),
            ("double", Tag::Double(f64::MAX.to_bits())),
            ("bytes", Tag::ByteArray(vec![0, 255])),
            ("ints", Tag::IntArray(vec![-1, 7])),
            ("longs", Tag::LongArray(vec![i64::MAX])),
            ("list", Tag::List(vec![Tag::Int(1), Tag::Int(2)])),
            ("compound", Tag::Compound(inner)),
        ] {
            all.insert(name.into(), tag);
        }
        let text = write(&all).expect("not empty");
        assert_eq!(read(&text), Some(all));
        assert_eq!(write(&Compound::default()), None);
        assert_eq!(read("not json"), None);
    }
}
