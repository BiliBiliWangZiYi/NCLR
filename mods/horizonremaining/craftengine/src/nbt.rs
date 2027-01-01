//! Network NBT reader producing `mod_api::Tag` values with strict bounds.
//!
//! Network NBT (`NbtIo.readAnyTag`) writes a single root tag: 1-byte tag type id
//! followed directly by payload (no root name). Compound entries are
//! `type:u8, name_len:u16 BE, name bytes, payload`, terminated by type `0`.

use crate::proto::{DecodeError, Reader};
use mod_api::{Compound, Tag};

pub const MAX_NBT_DEPTH: usize = 128;

pub fn read_network_nbt(r: &mut Reader<'_>) -> Result<Tag, DecodeError> {
    let tag_type = r.u8()?;
    if tag_type == 0 {
        return Ok(Tag::End);
    }
    read_payload(r, tag_type, 0)
}

fn read_u16_len(r: &mut Reader<'_>) -> Result<usize, DecodeError> {
    let b = r.take(2)?;
    Ok(u16::from_be_bytes([b[0], b[1]]) as usize)
}

fn read_nbt_string(r: &mut Reader<'_>) -> Result<String, DecodeError> {
    let len = read_u16_len(r)?;
    let bytes = r.take(len)?;
    let cleaned = decode_mutf8_nul(bytes);
    match std::str::from_utf8(&cleaned) {
        Ok(s) => Ok(s.to_owned()),
        Err(_) => Ok(String::from_utf8_lossy(&cleaned).into_owned()),
    }
}

fn decode_mutf8_nul(bytes: &[u8]) -> Vec<u8> {
    if !bytes.windows(2).any(|w| w == [0xC0, 0x80]) {
        return bytes.to_vec();
    }
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == 0xC0 && bytes[i + 1] == 0x80 {
            out.push(0);
            i += 2;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}

fn read_payload(r: &mut Reader<'_>, tag_type: u8, depth: usize) -> Result<Tag, DecodeError> {
    if depth >= MAX_NBT_DEPTH {
        return Err(DecodeError::Nbt("nesting depth limit exceeded"));
    }
    Ok(match tag_type {
        1 => Tag::Byte(r.u8()? as i8),
        2 => {
            let b = r.take(2)?;
            Tag::Short(i16::from_be_bytes([b[0], b[1]]))
        }
        3 => Tag::Int(r.i32_be()?),
        4 => Tag::Long(r.i64_be()?),
        5 => Tag::Float(r.i32_be()? as u32),
        6 => Tag::Double(r.u64_be()?),
        7 => {
            let n = r.varint()?;
            if n < 0 || (n as usize) > r.remaining() {
                return Err(DecodeError::LengthOutOfBounds("byte array"));
            }
            Tag::ByteArray(r.take(n as usize)?.to_vec())
        }
        8 => Tag::String(read_nbt_string(r)?.as_str().into()),
        9 => {
            let elem_type = r.u8()?;
            let count = r.varint()?;
            if count < 0 || (count as usize) > r.remaining() {
                return Err(DecodeError::LengthOutOfBounds("nbt list length"));
            }
            if elem_type == 0 {
                return Ok(Tag::List(Vec::new()));
            }
            let count = count as usize;
            let mut list = Vec::with_capacity(count.min(1024));
            for _ in 0..count {
                list.push(read_payload(r, elem_type, depth + 1)?);
            }
            Tag::List(list)
        }
        10 => {
            let mut map = Compound::new();
            loop {
                let t = r.u8()?;
                if t == 0 {
                    break;
                }
                if !matches!(t, 1..=12) {
                    return Err(DecodeError::Nbt("invalid compound child tag type"));
                }
                let name = read_nbt_string(r)?;
                let val = read_payload(r, t, depth + 1)?;
                map.insert(name.as_str().into(), val);
            }
            Tag::Compound(map)
        }
        11 => {
            let n = r.varint()?;
            if n < 0 || (n as usize) > r.remaining() / 4 {
                return Err(DecodeError::LengthOutOfBounds("int array"));
            }
            let mut arr = Vec::with_capacity(n as usize);
            for _ in 0..n {
                arr.push(r.i32_be()?);
            }
            Tag::IntArray(arr)
        }
        12 => {
            let n = r.varint()?;
            if n < 0 || (n as usize) > r.remaining() / 8 {
                return Err(DecodeError::LengthOutOfBounds("long array"));
            }
            let mut arr = Vec::with_capacity(n as usize);
            for _ in 0..n {
                arr.push(r.i64_be()?);
            }
            Tag::LongArray(arr)
        }
        _ => return Err(DecodeError::Nbt("unknown tag type id")),
    })
}

/// Look up a field of a `Tag::Compound` without naming the key string type.
#[cfg(test)]
pub fn write_test_payload(tag: &Tag, out: &mut Vec<u8>) {
    use crate::proto::push_varint;
    match tag {
        Tag::End => {}
        Tag::Byte(v) => out.push(*v as u8),
        Tag::Short(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Int(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Long(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Float(bits) => out.extend_from_slice(&bits.to_be_bytes()),
        Tag::Double(bits) => out.extend_from_slice(&bits.to_be_bytes()),
        Tag::ByteArray(v) => {
            push_varint(out, v.len() as i32);
            out.extend_from_slice(v);
        }
        Tag::String(s) => {
            let b = s.to_string_lossy().as_bytes().to_vec();
            out.extend_from_slice(&(b.len() as u16).to_be_bytes());
            out.extend_from_slice(&b);
        }
        Tag::List(list) => {
            let first_type = list.first().map(tag_id).unwrap_or(0);
            out.push(first_type);
            push_varint(out, list.len() as i32);
            for item in list {
                write_test_payload(item, out);
            }
        }
        Tag::Compound(map) => {
            for (k, v) in map {
                let t = tag_id(v);
                out.push(t);
                let name = k.to_string_lossy().as_bytes().to_vec();
                out.extend_from_slice(&(name.len() as u16).to_be_bytes());
                out.extend_from_slice(&name);
                write_test_payload(v, out);
            }
            out.push(0);
        }
        Tag::IntArray(arr) => {
            push_varint(out, arr.len() as i32);
            for v in arr {
                out.extend_from_slice(&v.to_be_bytes());
            }
        }
        Tag::LongArray(arr) => {
            push_varint(out, arr.len() as i32);
            for v in arr {
                out.extend_from_slice(&v.to_be_bytes());
            }
        }
    }
}

#[cfg(test)]
pub fn tag_id(tag: &Tag) -> u8 {
    match tag {
        Tag::End => 0,
        Tag::Byte(_) => 1,
        Tag::Short(_) => 2,
        Tag::Int(_) => 3,
        Tag::Long(_) => 4,
        Tag::Float(_) => 5,
        Tag::Double(_) => 6,
        Tag::ByteArray(_) => 7,
        Tag::String(_) => 8,
        Tag::List(_) => 9,
        Tag::Compound(_) => 10,
        Tag::IntArray(_) => 11,
        Tag::LongArray(_) => 12,
    }
}

#[cfg(test)]
pub fn write_test_root(tag: &Tag, out: &mut Vec<u8>) {
    out.push(tag_id(tag));
    write_test_payload(tag, out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::push_varint;

    #[test]
    fn all_tag_types_roundtrip_through_network_nbt() {
        let mut inner = Compound::new();
        inner.insert("s".into(), Tag::String("hello".into()));
        inner.insert("b".into(), Tag::Byte(-7));
        let mut root = Compound::new();
        root.insert("byte".into(), Tag::Byte(42));
        root.insert("short".into(), Tag::Short(-1234));
        root.insert("int".into(), Tag::Int(123456));
        root.insert("long".into(), Tag::Long(1 << 40));
        root.insert("float".into(), Tag::Float(1.5f32.to_bits()));
        root.insert("double".into(), Tag::Double(2.25f64.to_bits()));
        root.insert("ba".into(), Tag::ByteArray(vec![0, 127, 200]));
        root.insert("str".into(), Tag::String("星露谷".into()));
        root.insert(
            "list".into(),
            Tag::List(vec![Tag::Int(1), Tag::Int(2), Tag::Int(3)]),
        );
        root.insert("comp".into(), Tag::Compound(inner));
        root.insert("ia".into(), Tag::IntArray(vec![-1, 0, 7]));
        root.insert("la".into(), Tag::LongArray(vec![-99, 99]));

        let tag = Tag::Compound(root);
        let mut bytes = Vec::new();
        write_test_root(&tag, &mut bytes);
        let mut r = Reader::new(&bytes);
        let parsed = read_network_nbt(&mut r).unwrap();
        assert_eq!(parsed, tag);
        assert!(r.is_empty());
    }

    #[test]
    fn end_root_decodes_to_end_tag() {
        let mut r = Reader::new(&[0]);
        assert_eq!(read_network_nbt(&mut r).unwrap(), Tag::End);
        assert!(r.is_empty());
    }

    #[test]
    fn every_truncated_prefix_errors_without_panic() {
        let tag = Tag::compound([
            ("a", Tag::List(vec![Tag::compound([("x", Tag::Int(1))])])),
            ("bytes", Tag::ByteArray(vec![1, 2, 3, 4, 5])),
        ]);
        let mut bytes = Vec::new();
        write_test_root(&tag, &mut bytes);
        for cut in 0..bytes.len() {
            let mut r = Reader::new(&bytes[..cut]);
            assert!(read_network_nbt(&mut r).is_err(), "prefix {cut} should fail");
        }
    }

    #[test]
    fn negative_lengths_and_bogus_tags_rejected() {
        let mut buf = vec![7]; // ByteArray
        push_varint(&mut buf, -1);
        let mut r = Reader::new(&buf);
        assert!(read_network_nbt(&mut r).is_err());

        let mut buf2 = vec![9, 1]; // List<Byte> with -1 length
        push_varint(&mut buf2, -1);
        let mut r2 = Reader::new(&buf2);
        assert!(read_network_nbt(&mut r2).is_err());

        let buf3 = [99u8];
        let mut r3 = Reader::new(&buf3);
        assert!(read_network_nbt(&mut r3).is_err());
    }

    #[test]
    fn nesting_depth_limit_rejects_extremely_deep_nbt() {
        let mut buf = Vec::new();
        for _ in 0..MAX_NBT_DEPTH + 5 {
            buf.push(9); // List type
            buf.push(9); // inner element type List
            push_varint(&mut buf, 1);
        }
        let mut r = Reader::new(&buf);
        assert!(read_network_nbt(&mut r).is_err());
    }

    #[test]
    fn mutf8_nul_sequence_decodes_to_nul_char() {
        let bytes = [8u8, 0, 2, 0xC0, 0x80]; // root String of len 2 (MUTF-8 NUL)
        let mut r = Reader::new(&bytes);
        match read_network_nbt(&mut r).unwrap() {
            Tag::String(s) => assert_eq!(s.to_string_lossy(), "\0"),
            other => panic!("unexpected {other:?}"),
        }
    }
}
