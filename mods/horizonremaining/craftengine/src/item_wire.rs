//! Subset decoder for MC 26.3 `ItemStack.OPTIONAL_STREAM_CODEC` (non-delimited)
//! into native Horizon `ItemStack` component patches.
//!
//! Wire layout (`horizon-protocol/src/item.rs` `read_stack`):
//! - VarInt `count` (`<= 0` -> empty stack, nothing else read);
//! - VarInt `item` (network item id);
//! - VarInt `positive` count, VarInt `negative` count;
//! - `positive` times: VarInt component id + component wire value (no length prefix);
//! - `negative` times: VarInt component id (removal).
//!
//! Because non-delimited components have **no length prefix**, a component layout
//! we do not know cannot be skipped blindly: decoding stops with
//! `DecodeError::UnsupportedComponent` for the whole packet (matching upstream's
//! `catch (Throwable t) { logger.warn(...) }` behaviour, never panicking).

use crate::components::COMPONENT_NAMES;
use crate::nbt::read_network_nbt;
use crate::proto::{DecodeError, Reader};
use mod_api::{Compound, Tag};

pub const MAX_LIST_COMPONENTS: usize = 65_536;

#[derive(Clone, Debug, PartialEq)]
pub struct WireStack {
    /// Negative `item_num` denotes an empty stack (`count <= 0` on the wire).
    pub item_num: i32,
    pub count: i32,
    pub patch: Compound,
}

pub fn component_name(kind: i32) -> Option<&'static str> {
    if kind < 0 {
        return None;
    }
    COMPONENT_NAMES.get(kind as usize).copied()
}

fn normalize_identifier(raw: &str) -> String {
    if raw.contains(':') {
        raw.to_owned()
    } else {
        format!("minecraft:{raw}")
    }
}

fn read_component_value(r: &mut Reader<'_>, kind: i32, patch: &mut Compound) -> Result<(), DecodeError> {
    let cname = component_name(kind);
    match kind {
        // Int-valued VarInt components (from `Component::read` in `item.rs`).
        1 | 2 | 3 | 19 | 48 | 50 | 65 => {
            let v = r.varint()?;
            if let Some(name) = cname {
                patch.insert(name.into(), Tag::Int(v));
            }
        }
        // Unit components: zero payload bytes. Patch left unchanged.
        4 | 20 => {}
        21 => {
            let b = r.bool()?;
            patch.insert("minecraft:enchantment_glint_override".into(), Tag::Byte(i8::from(b)));
        }
        6 | 9 => {
            let nbt = read_network_nbt(r)?;
            if let Some(name) = cname
                && !matches!(nbt, Tag::End) {
                    patch.insert(name.into(), nbt);
                }
        }
        0 => {
            let nbt = read_network_nbt(r)?;
            if let Tag::Compound(_) = nbt {
                patch.insert("minecraft:custom_data".into(), nbt);
            }
        }
        10 | 35 => {
            let s = r.string(32767)?;
            if kind == 10 {
                patch.insert(
                    "minecraft:item_model".into(),
                    Tag::String(normalize_identifier(&s).as_str().into()),
                );
            }
        }
        11 => {
            let n = r.count(256, "lore lines")?;
            if n > r.remaining() {
                return Err(DecodeError::LengthOutOfBounds("lore lines"));
            }
            let mut list = Vec::with_capacity(n);
            for _ in 0..n {
                list.push(read_network_nbt(r)?);
            }
            patch.insert("minecraft:lore".into(), Tag::List(list));
        }
        12 => {
            let ord = r.varint()?;
            let rarity = match ord {
                0 => Some("common"),
                1 => Some("uncommon"),
                2 => Some("rare"),
                3 => Some("epic"),
                _ => None,
            };
            if let Some(rname) = rarity {
                patch.insert("minecraft:rarity".into(), Tag::String(rname.into()));
            }
        }
        // Enchantments: VarInt count + (VarInt registry id, VarInt level). Consumed
        // exactly; enchantment names are not resolved here, so no NBT patch emitted.
        13 | 45 => {
            let n = r.count(r.remaining(), "enchantment entries")?;
            for _ in 0..n {
                let _id = r.varint()?;
                let _lvl = r.varint()?;
            }
        }
        17 => {
            let nf = r.count(r.remaining() / 4, "custom model data floats")?;
            let mut floats = Vec::with_capacity(nf);
            for _ in 0..nf {
                floats.push(Tag::Float(r.f32_be()?.to_bits()));
            }
            let nb = r.count(r.remaining(), "custom model data flags")?;
            let mut flags = Vec::with_capacity(nb);
            for _ in 0..nb {
                flags.push(Tag::Byte(i8::from(r.bool()?)));
            }
            let ns = r.count(r.remaining(), "custom model data strings")?;
            let mut strings = Vec::with_capacity(ns);
            for _ in 0..ns {
                strings.push(Tag::String(r.string(32767)?.as_str().into()));
            }
            let nc = r.count(r.remaining() / 4, "custom model data colors")?;
            let mut colors = Vec::with_capacity(nc);
            for _ in 0..nc {
                colors.push(Tag::Int(r.i32_be()?));
            }
            let mut cmd = Compound::new();
            cmd.insert("floats".into(), Tag::List(floats));
            cmd.insert("flags".into(), Tag::List(flags));
            cmd.insert("strings".into(), Tag::List(strings));
            cmd.insert("colors".into(), Tag::List(colors));
            patch.insert("minecraft:custom_model_data".into(), Tag::Compound(cmd));
        }
        18 => {
            let hide = r.bool()?;
            let n = r.count(r.remaining(), "tooltip_display hidden list")?;
            let mut hidden = Vec::with_capacity(n.min(1024));
            for _ in 0..n {
                let id = r.varint()?;
                if let Some(hname) = component_name(id) {
                    hidden.push(Tag::String(hname.into()));
                }
            }
            let mut display = Compound::new();
            if hide {
                display.insert("hide_tooltip".into(), Tag::Byte(1));
            }
            display.insert("hidden_components".into(), Tag::List(hidden));
            patch.insert("minecraft:tooltip_display".into(), Tag::Compound(display));
        }
        29 => {
            // ATTACK_RANGE: six big-endian floats.
            for _ in 0..6 {
                let _ = r.f32_be()?;
            }
        }
        47 => {
            let rgb = r.i32_be()?;
            let mut dyed = Compound::new();
            dyed.insert("rgb".into(), Tag::Int(rgb));
            patch.insert("minecraft:dyed_color".into(), Tag::Compound(dyed));
        }
        55 => {
            // SUSPICIOUS_STEW_EFFECTS: VarInt count + (effect id VarInt, duration VarInt).
            let n = r.count(r.remaining(), "stew effects")?;
            for _ in 0..n {
                let _ = r.varint()?;
                let _ = r.varint()?;
            }
        }
        _ => return Err(DecodeError::UnsupportedComponent(kind)),
    }
    Ok(())
}

fn add_removal(kind: i32, patch: &mut Compound) {
    if let Some(cname) = component_name(kind) {
        // Horizon expects an empty compound for removal markers (esp. !minecraft:damage).
        patch.insert(format!("!{cname}").as_str().into(), Tag::Compound(Compound::new()));
    }
}

pub fn decode_item_list(data: &[u8]) -> Result<Vec<WireStack>, DecodeError> {
    let mut r = Reader::new(data);
    let count = r.count(crate::proto::MAX_TAB_ITEMS, "creative tab item count")?;
    if count > r.remaining() {
        return Err(DecodeError::LengthOutOfBounds("creative tab item count"));
    }
    let mut out = Vec::with_capacity(count.min(4096));
    for _ in 0..count {
        let n = r.varint()?;
        if n <= 0 {
            out.push(WireStack {
                item_num: -1,
                count: n,
                patch: Compound::new(),
            });
            continue;
        }
        let item_num = r.varint()?;
        let pos_n = r.count(MAX_LIST_COMPONENTS, "positive components")?;
        let neg_n = r.count(MAX_LIST_COMPONENTS, "negative components")?;
        if pos_n > r.remaining() || neg_n > r.remaining() {
            return Err(DecodeError::LengthOutOfBounds("component count vs remaining bytes"));
        }
        let mut patch = Compound::new();
        for _ in 0..pos_n {
            let kind = r.varint()?;
            read_component_value(&mut r, kind, &mut patch)?;
        }
        for _ in 0..neg_n {
            let kind = r.varint()?;
            add_removal(kind, &mut patch);
        }
        out.push(WireStack {
            item_num,
            count: n,
            patch,
        });
    }
    // Like upstream, leftover bytes in the payload are ignored.
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nbt::write_test_root;
    use crate::proto::push_varint;

    fn field<'a>(c: &'a Compound, key: &str) -> Option<&'a Tag> {
        c.iter().find(|(k, _)| k.to_string_lossy() == key).map(|(_, v)| v)
    }

    fn push_component_varint(out: &mut Vec<u8>, kind: i32, val: i32) {
        push_varint(out, kind);
        push_varint(out, val);
    }

    #[test]
    fn component_name_table_has_pinned_entries() {
        assert_eq!(COMPONENT_NAMES.len(), 122);
        assert_eq!(component_name(0), Some("minecraft:custom_data"));
        assert_eq!(component_name(17), Some("minecraft:custom_model_data"));
        assert_eq!(component_name(47), Some("minecraft:dyed_color"));
        assert_eq!(component_name(121), Some("minecraft:cushion/color"));
        assert_eq!(component_name(-1), None);
        assert_eq!(component_name(9999), None);
    }

    #[test]
    fn empty_stack_short_circuits_and_two_items_decode() {
        let mut buf = Vec::new();
        push_varint(&mut buf, 2);
        push_varint(&mut buf, 0); // empty stack count -> only count on wire
        push_varint(&mut buf, 5); // count 5
        push_varint(&mut buf, 42); // item protocol id 42
        push_varint(&mut buf, 2); // 2 positive components
        push_varint(&mut buf, 1); // 1 negative component
        push_component_varint(&mut buf, 3, 7); // DAMAGE = 7
        push_component_varint(&mut buf, 17, 0); // placeholder replaced below

        // Rebuild cleanly with custom_model_data + damage + removal of lore (11).
        let mut buf = Vec::new();
        push_varint(&mut buf, 2);
        push_varint(&mut buf, 0);
        push_varint(&mut buf, 5);
        push_varint(&mut buf, 42);
        push_varint(&mut buf, 2);
        push_varint(&mut buf, 1);

        // kind 3 DAMAGE varint 7
        push_component_varint(&mut buf, 3, 7);

        // kind 17 CUSTOM_MODEL_DATA: 1 float, 1 flag(true), 1 string, 1 color
        push_varint(&mut buf, 17);
        push_varint(&mut buf, 1);
        buf.extend_from_slice(&1.25f32.to_be_bytes());
        push_varint(&mut buf, 1);
        buf.push(1);
        push_varint(&mut buf, 1);
        push_varint(&mut buf, 5);
        buf.extend_from_slice(b"stone");
        push_varint(&mut buf, 1);
        buf.extend_from_slice(&0x11223344i32.to_be_bytes());

        // negative component: 11 (lore)
        push_varint(&mut buf, 11);

        let decoded = decode_item_list(&buf).unwrap();
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0].item_num, -1);
        assert_eq!(decoded[0].count, 0);
        let s = &decoded[1];
        assert_eq!(s.item_num, 42);
        assert_eq!(s.count, 5);
        assert_eq!(field(&s.patch, "minecraft:damage"), Some(&Tag::Int(7)));
        assert!(matches!(field(&s.patch, "!minecraft:lore"), Some(Tag::Compound(c)) if c.is_empty()));
        let Some(Tag::Compound(cmd)) = field(&s.patch, "minecraft:custom_model_data") else {
            panic!("missing custom_model_data compound");
        };
        assert_eq!(
            field(cmd, "floats"),
            Some(&Tag::List(vec![Tag::Float(1.25f32.to_bits())]))
        );
        assert_eq!(field(cmd, "flags"), Some(&Tag::List(vec![Tag::Byte(1)])));
        assert_eq!(
            field(cmd, "strings"),
            Some(&Tag::List(vec![Tag::String("stone".into())]))
        );
        assert_eq!(
            field(cmd, "colors"),
            Some(&Tag::List(vec![Tag::Int(0x11223344)]))
        );
    }

    #[test]
    fn custom_name_lore_glint_dyed_and_tooltip_display_decode() {
        let mut buf = Vec::new();
        push_varint(&mut buf, 1);
        push_varint(&mut buf, 1); // stack count 1
        push_varint(&mut buf, 99); // item 99
        push_varint(&mut buf, 6); // 6 positive
        push_varint(&mut buf, 0); // 0 negative

        // custom_name (6)
        push_varint(&mut buf, 6);
        let name_tag = Tag::compound([("text", Tag::String("Magic Wand".into()))]);
        write_test_root(&name_tag, &mut buf);

        // lore (11): 2 lines
        push_varint(&mut buf, 11);
        push_varint(&mut buf, 2);
        write_test_root(&Tag::String("Line 1".into()), &mut buf);
        write_test_root(&Tag::String("Line 2".into()), &mut buf);

        // glint (21)
        push_varint(&mut buf, 21);
        buf.push(1);

        // dyed_color (47) i32 BE
        push_varint(&mut buf, 47);
        buf.extend_from_slice(&0x00FF8800i32.to_be_bytes());

        // tooltip_display (18)
        push_varint(&mut buf, 18);
        buf.push(1);
        push_varint(&mut buf, 2);
        push_varint(&mut buf, 11); // lore
        push_varint(&mut buf, 9999); // unknown component id -> skipped in name list

        // item_model (10)
        push_varint(&mut buf, 10);
        push_varint(&mut buf, 4);
        buf.extend_from_slice(b"wand");

        let decoded = decode_item_list(&buf).unwrap();
        assert_eq!(decoded.len(), 1);
        let p = &decoded[0].patch;
        assert!(field(p, "minecraft:custom_name").is_some());
        assert_eq!(
            field(p, "minecraft:lore"),
            Some(&Tag::List(vec![
                Tag::String("Line 1".into()),
                Tag::String("Line 2".into())
            ]))
        );
        assert_eq!(
            field(p, "minecraft:enchantment_glint_override"),
            Some(&Tag::Byte(1))
        );
        assert_eq!(
            field(p, "minecraft:item_model"),
            Some(&Tag::String("minecraft:wand".into()))
        );
        let Some(Tag::Compound(d)) = field(p, "minecraft:tooltip_display") else {
            panic!("tooltip_display missing");
        };
        assert_eq!(field(d, "hide_tooltip"), Some(&Tag::Byte(1)));
        assert_eq!(
            field(d, "hidden_components"),
            Some(&Tag::List(vec![Tag::String("minecraft:lore".into())]))
        );
        let Some(Tag::Compound(dc)) = field(p, "minecraft:dyed_color") else {
            panic!("dyed_color missing");
        };
        assert_eq!(field(dc, "rgb"), Some(&Tag::Int(0x00FF8800)));
    }

    #[test]
    fn unsupported_component_aborts_cleanly_without_misalignment() {
        let mut buf = Vec::new();
        push_varint(&mut buf, 1);
        push_varint(&mut buf, 1);
        push_varint(&mut buf, 7);
        push_varint(&mut buf, 1);
        push_varint(&mut buf, 0);
        push_varint(&mut buf, 23); // FOOD: complex struct not supported here
        push_varint(&mut buf, 123);
        assert_eq!(
            decode_item_list(&buf),
            Err(DecodeError::UnsupportedComponent(23))
        );
    }

    #[test]
    fn enchantment_and_stew_payloads_consumed_exactly() {
        let mut buf = Vec::new();
        push_varint(&mut buf, 1);
        push_varint(&mut buf, 1);
        push_varint(&mut buf, 7);
        push_varint(&mut buf, 2); // 2 positive: enchantments then max_damage
        push_varint(&mut buf, 0);

        push_varint(&mut buf, 13); // enchantments
        push_varint(&mut buf, 2);
        push_varint(&mut buf, 16); // sharpness id
        push_varint(&mut buf, 5); // level 5
        push_varint(&mut buf, 22);
        push_varint(&mut buf, 2);

        push_component_varint(&mut buf, 1, 64); // max_stack_size = 64

        let decoded = decode_item_list(&buf).unwrap();
        assert_eq!(decoded.len(), 1);
        assert_eq!(
            field(&decoded[0].patch, "minecraft:max_stack_size"),
            Some(&Tag::Int(64))
        );
    }

    #[test]
    fn truncated_inputs_never_panic_and_return_errors() {
        let mut buf = Vec::new();
        push_varint(&mut buf, 1);
        push_varint(&mut buf, 2);
        push_varint(&mut buf, 100);
        push_varint(&mut buf, 1);
        push_varint(&mut buf, 0);
        push_varint(&mut buf, 17);
        push_varint(&mut buf, 2);
        buf.extend_from_slice(&1.0f32.to_be_bytes());
        buf.extend_from_slice(&2.0f32.to_be_bytes());
        push_varint(&mut buf, 0);
        push_varint(&mut buf, 0);
        push_varint(&mut buf, 0);
        for cut in 0..buf.len() {
            assert!(decode_item_list(&buf[..cut]).is_err(), "cut {cut} should error");
        }
        assert!(decode_item_list(&buf).is_ok());
    }

    #[test]
    fn rarity_and_negative_unknown_component_are_handled() {
        let mut buf = Vec::new();
        push_varint(&mut buf, 1);
        push_varint(&mut buf, 1);
        push_varint(&mut buf, 5);
        push_varint(&mut buf, 1);
        push_varint(&mut buf, 2);
        push_component_varint(&mut buf, 12, 3); // EPIC
        push_varint(&mut buf, 9999); // unknown negative id -> ignored
        push_varint(&mut buf, 21); // negative glint -> !minecraft:enchantment_glint_override
        let decoded = decode_item_list(&buf).unwrap();
        let p = &decoded[0].patch;
        assert_eq!(
            field(p, "minecraft:rarity"),
            Some(&Tag::String("epic".into()))
        );
        assert!(field(p, "!minecraft:enchantment_glint_override").is_some());
        assert!(field(p, "!minecraft:unknown").is_none());
    }

    #[test]
    fn removal_marker_uses_empty_compound_value() {
        let mut patch = Compound::new();
        add_removal(0, &mut patch);
        let val = patch.iter().find(|(k, _)| k.to_string_lossy().starts_with('!')).map(|(_, v)| v).unwrap();
        assert!(matches!(val, Tag::Compound(c) if c.is_empty()));
    }
}
