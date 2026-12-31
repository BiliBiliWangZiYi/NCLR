//! Saved-data and menu data-slot helpers.

use mod_api::Tag;

/// A saved int, 0 when absent or of another type.
pub(crate) fn int(saved: &Tag, key: &str) -> i32 {
    match saved.get(key) {
        Some(Tag::Int(value)) => *value,
        _ => 0,
    }
}

/// A saved byte as a flag, `default` when absent.
pub(crate) fn flag(saved: &Tag, key: &str, default: bool) -> bool {
    match saved.get(key) {
        Some(Tag::Byte(b)) => *b != 0,
        _ => default,
    }
}

/// Menu data slots travel as shorts: a value up to 2^30 - 1 in two 15-bit
/// slots, low first.
pub(crate) fn pack_u30(val: i32) -> (i32, i32) {
    let v = val.max(0);
    (v & 0x7FFF, (v >> 15) & 0x7FFF)
}

pub(crate) fn unpack_u30(data: &[i32], lo_idx: usize) -> i32 {
    let lo = data.get(lo_idx).copied().unwrap_or(0) & 0x7FFF;
    let hi = data.get(lo_idx + 1).copied().unwrap_or(0) & 0x7FFF;
    lo | (hi << 15)
}
