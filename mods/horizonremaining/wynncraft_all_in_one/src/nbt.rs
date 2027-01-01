//! Items as bytes for the bank's files. A native mod can't reach the game's own NBT writer.
use mod_api::{Compound, Tag};

const DEEPEST: usize = 512;

fn size(out: &mut Vec<u8>, len: usize) {
    out.extend(u32::try_from(len).unwrap_or(u32::MAX).to_le_bytes());
}

fn word(out: &mut Vec<u8>, units: &[u16]) {
    size(out, units.len());
    out.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
}

/// Every tag starts with its own kind, list items too.
pub fn write(out: &mut Vec<u8>, tag: &Tag) {
    out.push(tag.id());
    match tag {
        Tag::End => {}
        Tag::Byte(v) => out.extend(v.to_le_bytes()),
        Tag::Short(v) => out.extend(v.to_le_bytes()),
        Tag::Int(v) => out.extend(v.to_le_bytes()),
        Tag::Long(v) => out.extend(v.to_le_bytes()),
        Tag::Float(v) => out.extend(v.to_le_bytes()),
        Tag::Double(v) => out.extend(v.to_le_bytes()),
        Tag::ByteArray(v) => {
            size(out, v.len());
            out.extend(v);
        }
        Tag::String(v) => word(out, &v.0),
        Tag::List(v) => {
            size(out, v.len());
            v.iter().for_each(|item| write(out, item));
        }
        Tag::Compound(v) => {
            size(out, v.len());
            for (name, inner) in v {
                word(out, &name.0);
                write(out, inner);
            }
        }
        Tag::IntArray(v) => {
            size(out, v.len());
            out.extend(v.iter().flat_map(|n| n.to_le_bytes()));
        }
        Tag::LongArray(v) => {
            size(out, v.len());
            out.extend(v.iter().flat_map(|n| n.to_le_bytes()));
        }
    }
}

/// None when the bytes are cut short or damaged.
pub fn read(bytes: &[u8]) -> Option<Tag> {
    let mut rest = bytes;
    let tag = tag(&mut rest, 0)?;
    rest.is_empty().then_some(tag)
}

fn take<const N: usize>(rest: &mut &[u8]) -> Option<[u8; N]> {
    let (head, tail) = rest.split_first_chunk::<N>()?;
    *rest = tail;
    Some(*head)
}

/// How many follow. More than there are bytes for is damage, and must not reserve memory.
fn many(rest: &mut &[u8], each: usize) -> Option<usize> {
    let count = u32::from_le_bytes(take(rest)?) as usize;
    (count.checked_mul(each)? <= rest.len()).then_some(count)
}

fn text(rest: &mut &[u8]) -> Option<String> {
    let count = many(rest, 2)?;
    let units: Option<Vec<u16>> = (0..count).map(|_| take(rest).map(u16::from_le_bytes)).collect();
    Some(String::from_utf16_lossy(&units?))
}

fn tag(rest: &mut &[u8], depth: usize) -> Option<Tag> {
    if depth > DEEPEST {
        return None;
    }
    Some(match take::<1>(rest)?[0] {
        0 => Tag::End,
        1 => Tag::Byte(i8::from_le_bytes(take(rest)?)),
        2 => Tag::Short(i16::from_le_bytes(take(rest)?)),
        3 => Tag::Int(i32::from_le_bytes(take(rest)?)),
        4 => Tag::Long(i64::from_le_bytes(take(rest)?)),
        5 => Tag::Float(u32::from_le_bytes(take(rest)?)),
        6 => Tag::Double(u64::from_le_bytes(take(rest)?)),
        7 => {
            let count = many(rest, 1)?;
            let (head, tail) = rest.split_at(count);
            *rest = tail;
            Tag::ByteArray(head.to_vec())
        }
        8 => Tag::String(text(rest)?.as_str().into()),
        9 => Tag::List((0..many(rest, 1)?).map(|_| tag(rest, depth + 1)).collect::<Option<_>>()?),
        10 => {
            let mut all = Compound::default();
            for _ in 0..many(rest, 5)? {
                let name = text(rest)?;
                all.insert(name.as_str().into(), tag(rest, depth + 1)?);
            }
            Tag::Compound(all)
        }
        11 => Tag::IntArray((0..many(rest, 4)?).map(|_| take(rest).map(i32::from_le_bytes)).collect::<Option<_>>()?),
        12 => Tag::LongArray((0..many(rest, 8)?).map(|_| take(rest).map(i64::from_le_bytes)).collect::<Option<_>>()?),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_survive_and_damage_is_seen() {
        let mut inner = Compound::default();
        inner.insert("name".into(), Tag::String("Ⓑ \u{CFF68}".into()));
        inner.insert("mixed".into(), Tag::List(vec![Tag::Byte(-1), Tag::Double(7), Tag::List(vec![])]));
        inner.insert("arrays".into(), Tag::List(vec![Tag::ByteArray(vec![1, 2]), Tag::IntArray(vec![-3]), Tag::LongArray(vec![4])]));
        let whole = Tag::Compound(inner);
        let mut bytes = Vec::new();
        write(&mut bytes, &whole);
        assert_eq!(read(&bytes), Some(whole));
        for end in 0..bytes.len() {
            assert_eq!(read(&bytes[..end]), None);
        }
        assert_eq!(read(&[9, 255, 255, 255, 255]), None);
    }
}
