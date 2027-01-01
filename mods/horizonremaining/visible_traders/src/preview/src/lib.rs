//! Pure, game-type-free logic for Visible Traders.
//!
//! Everything here is deliberately free of game types so it can be unit tested
//! with ordinary `cargo test` and reused by the game-side support module
//! (`src/mixins/state.rs`) that does hold game types.

use std::sync::atomic::{AtomicU64, Ordering};

/// The on-disk schema version of [`Preview`].
pub const VERSION: u32 = 2;

/// The highest villager trade level (`VillagerData.MAX_LEVEL`).
pub const MAX_LEVEL: i32 = 5;

/// The highest trade level worth previewing is [`MAX_LEVEL`].
pub const fn max_level() -> i32 {
    MAX_LEVEL
}

/// One future trade level's preview, generic over the offer type `O`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry<O> {
    /// The trade level this entry previews (`2..=5`).
    pub level: i32,
    /// The offers the generator produced for that level.
    pub offers: Vec<O>,
    /// The generator's xoroshiro state words *before* these offers were rolled.
    pub seq_lo: u64,
    pub seq_hi: u64,
}

/// A villager's persisted preview, generic over the offer type `O`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview<O> {
    pub version: u32,
    /// Independent per-villager seed for the future levels (`2..=5`).
    pub seed: u64,
    /// Hash of the immutable parts of the real level-1 offers while the
    /// villager is a novice (`level == 1 && xp == 0`); `0` when not tracked.
    pub novice_sig: u64,
    /// The villager profession id at generation time (`minecraft:farmer`).
    pub profession: String,
    /// The villager type (variant) id at generation time (`minecraft:plains`).
    pub variant: String,
    /// The villager's level at generation time.
    pub level: i32,
    /// One entry per future level, sorted ascending by `level`.
    pub levels: Vec<Entry<O>>,
}

/// SplitMix64, the same mixing used for the per-villager streams.
pub fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

static SEED_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A fresh non-zero seed for one villager: nanosecond time, an optional
/// entity UUID and a process-wide counter mixed with SplitMix64.
pub fn fresh_seed(uuid: Option<u128>) -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0u128, |d| d.as_nanos());
    let counter = SEED_COUNTER.fetch_add(1, Ordering::Relaxed) as u128;
    let uuid = uuid.unwrap_or(0);
    let mixed = splitmix64(nanos as u64)
        ^ splitmix64(((nanos >> 64) as u64) ^ (uuid as u64))
        ^ splitmix64(((uuid >> 64) as u64) ^ (counter as u64))
        ^ splitmix64(counter as u64);
    if mixed == 0 { 1 } else { mixed }
}

/// Deterministically derive the two Xoroshiro state words for
/// `(villager_seed, level)` (levels `2..=5`).
pub fn derive_level_seed(seed: u64, level: i32) -> (u64, u64) {
    let level_word = (level as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let lo = splitmix64(seed ^ level_word);
    let hi = splitmix64(seed.wrapping_add(level_word) ^ 0xd1b5_4a32_d192_ed03);
    if (lo | hi) == 0 { (1, 0) } else { (lo, hi) }
}

/// Whether a novice (`level == 1 && xp == 0`) must reroll because the
/// immutable parts of its real level-1 offers changed. Higher levels and
/// experienced villagers never reroll from offer price/demand changes.
pub fn novice_invalidated(stored_sig: u64, current_sig: u64, level: i32, xp: i32) -> bool {
    level == 1 && xp == 0 && stored_sig != current_sig
}

/// The future levels previewed for a villager currently at `level`.
///
/// Returns the inclusive range `level+1 ..= MAX_LEVEL`, clamped so a level past
/// the maximum (or a wandering trader's level 0) previews nothing.
pub fn future_levels(level: i32) -> std::ops::RangeInclusive<i32> {
    level.saturating_add(1)..=MAX_LEVEL
}

/// Whether `level` still has any future levels to preview.
pub fn has_future(level: i32) -> bool {
    *future_levels(level).start() <= MAX_LEVEL && level < MAX_LEVEL
}

/// A rendered row: a real offer, or a locked future offer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row<O> {
    Real(O),
    Future { level: i32, offer: O },
}

/// Merge real offers and future previews for rendering: real first, then each
/// future level's offers in ascending level order.
pub fn merge<O: Clone>(real: &[O], preview: &Preview<O>) -> Vec<Row<O>> {
    let mut rows = Vec::with_capacity(real.len() + total_future(preview));
    rows.extend(real.iter().cloned().map(Row::Real));
    for entry in &preview.levels {
        for offer in &entry.offers {
            rows.push(Row::Future {
                level: entry.level,
                offer: offer.clone(),
            });
        }
    }
    rows
}

/// The number of future (locked) rows a preview adds.
pub fn total_future<O>(preview: &Preview<O>) -> usize {
    preview.levels.iter().map(|e| e.offers.len()).sum()
}

/// Total rendered rows (real + future).
pub fn total_rows<O>(real_len: usize, preview: &Preview<O>) -> usize {
    real_len + total_future(preview)
}

/// Whether the 0-based rendered row `index` is a locked future row.
pub fn is_future_row(index: usize, real_len: usize) -> bool {
    index >= real_len
}

/// The compact label shown on a locked row: `"Lv 2"` .. `"Lv 5"`.
pub fn level_label(level: i32) -> String {
    format!("Lv {level}")
}

/// Clamp a scroll offset by a wheel delta of `d` rows into `0..=max`.
pub fn scrolled(scroll: usize, max: usize, d: f32) -> usize {
    ((scroll as f64 - f64::from(d)) as i32).clamp(0, max as i32) as usize
}

/// Whether a stored preview no longer matches the villager it was made for.
pub fn invalidated<O>(
    preview: &Preview<O>,
    profession: &str,
    variant: &str,
    level: i32,
) -> bool {
    preview.profession != profession
        || preview.variant != variant
        || preview.level != level
}

/// Whether a preview entry is stale: its stored xoroshiro state no longer
/// matches the sequence's current state (something else drew from it).
pub fn stale<O>(entry: &Entry<O>, current_lo: u64, current_hi: u64) -> bool {
    entry.seq_lo != current_lo || entry.seq_hi != current_hi
}

/// Reconcile a preview after the villager reached `new_level`.
///
/// Only consumed levels (`<= new_level`) are dropped; the villager seed and
/// the remaining future levels stay untouched.
pub fn prune<O>(preview: &mut Preview<O>, new_level: i32) {
    preview.level = new_level;
    preview.levels.retain(|entry| entry.level > new_level);
}

// ---------------------------------------------------------------------------
// Serialization
// ---------------------------------------------------------------------------

/// A game-type-free description of a single trade offer, for round-trip tests
/// of the preview data model (the game-side codec serializes the real
/// `MerchantOffer` values through NBT instead).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfferWire {
    /// Cost A: item id and count.
    pub buy: (String, u32),
    /// Optional cost B.
    pub buy_b: Option<(String, u32)>,
    /// Result item id and count.
    pub sell: (String, u32),
    pub uses: i32,
    pub max_uses: i32,
    pub xp: i32,
}

fn push_str(out: &mut Vec<u8>, s: &str) {
    out.extend((s.len() as u32).to_le_bytes());
    out.extend(s.as_bytes());
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend(v.to_le_bytes());
}

fn push_i32(out: &mut Vec<u8>, v: i32) {
    out.extend(v.to_le_bytes());
}

fn push_u64(out: &mut Vec<u8>, v: u64) {
    out.extend(v.to_le_bytes());
}

/// Encode a preview of wire offers to a byte vector. Returns `None` if a
/// string is not ASCII (the wire format is deliberately ASCII-only).
pub fn encode(preview: &Preview<OfferWire>) -> Option<Vec<u8>> {
    if preview.profession.is_ascii()
        && preview.variant.is_ascii()
        && preview
            .levels
            .iter()
            .all(|e| e.offers.iter().all(offer_ascii))
    {
        let mut out = Vec::new();
        push_u32(&mut out, preview.version);
        push_u64(&mut out, preview.seed);
        push_u64(&mut out, preview.novice_sig);
        push_str(&mut out, &preview.profession);
        push_str(&mut out, &preview.variant);
        push_i32(&mut out, preview.level);
        push_u32(&mut out, preview.levels.len() as u32);
        for entry in &preview.levels {
            push_i32(&mut out, entry.level);
            push_u32(&mut out, entry.seq_lo as u32);
            push_u32(&mut out, (entry.seq_lo >> 32) as u32);
            push_u32(&mut out, entry.seq_hi as u32);
            push_u32(&mut out, (entry.seq_hi >> 32) as u32);
            push_u32(&mut out, entry.offers.len() as u32);
            for offer in &entry.offers {
                push_str(&mut out, &offer.buy.0);
                push_u32(&mut out, offer.buy.1);
                match &offer.buy_b {
                    Some((id, n)) => {
                        push_u32(&mut out, 1);
                        push_str(&mut out, id);
                        push_u32(&mut out, *n);
                    }
                    None => push_u32(&mut out, 0),
                }
                push_str(&mut out, &offer.sell.0);
                push_u32(&mut out, offer.sell.1);
                push_i32(&mut out, offer.uses);
                push_i32(&mut out, offer.max_uses);
                push_i32(&mut out, offer.xp);
            }
        }
        Some(out)
    } else {
        None
    }
}

fn offer_ascii(o: &OfferWire) -> bool {
    o.buy.0.is_ascii()
        && o.sell.0.is_ascii()
        && o.buy_b.as_ref().is_none_or(|(id, _)| id.is_ascii())
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.pos + n > self.bytes.len() {
            return None;
        }
        let s = &self.bytes[self.pos..self.pos + n];
        self.pos += n;
        Some(s)
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn i32(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn str(&mut self) -> Option<String> {
        let n = self.u32()? as usize;
        Some(String::from_utf8(self.take(n)?.to_vec()).ok()?)
    }
}

/// Decode a preview of wire offers from [`encode`].
pub fn decode(bytes: &[u8]) -> Option<Preview<OfferWire>> {
    let mut r = Reader { bytes, pos: 0 };
    let version = r.u32()?;
    let seed = r.u64()?;
    let novice_sig = r.u64()?;
    let profession = r.str()?;
    let variant = r.str()?;
    let level = r.i32()?;
    let levels_len = r.u32()? as usize;
    let mut levels = Vec::with_capacity(levels_len.min(64));
    for _ in 0..levels_len {
        let level = r.i32()?;
        let lo = (r.u32()? as u64) | ((r.u32()? as u64) << 32);
        let hi = (r.u32()? as u64) | ((r.u32()? as u64) << 32);
        let offers_len = r.u32()? as usize;
        let mut offers = Vec::with_capacity(offers_len.min(64));
        for _ in 0..offers_len {
            let buy_id = r.str()?;
            let buy_n = r.u32()?;
            let buy_b = match r.u32()? {
                0 => None,
                _ => Some((r.str()?, r.u32()?)),
            };
            let sell_id = r.str()?;
            let sell_n = r.u32()?;
            let uses = r.i32()?;
            let max_uses = r.i32()?;
            let xp = r.i32()?;
            offers.push(OfferWire {
                buy: (buy_id, buy_n),
                buy_b,
                sell: (sell_id, sell_n),
                uses,
                max_uses,
                xp,
            });
        }
        levels.push(Entry {
            level,
            offers,
            seq_lo: lo,
            seq_hi: hi,
        });
    }
    Some(Preview {
        version,
        seed,
        novice_sig,
        profession,
        variant,
        level,
        levels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire(id: &str) -> OfferWire {
        OfferWire {
            buy: ("minecraft:emerald".into(), 1),
            buy_b: None,
            sell: (id.into(), 1),
            uses: 0,
            max_uses: 4,
            xp: 1,
        }
    }

    fn preview() -> Preview<OfferWire> {
        Preview {
            version: VERSION,
            seed: 0x0123_4567_89ab_cdef,
            novice_sig: 0xfedc_ba98_7654_3210,
            profession: "minecraft:farmer".into(),
            variant: "minecraft:plains".into(),
            level: 1,
            levels: vec![
                Entry {
                    level: 2,
                    offers: vec![wire("minecraft:bread"), wire("minecraft:pumpkin_pie")],
                    seq_lo: 0x1111_2222_3333_4444,
                    seq_hi: 0xaaaa_bbbb_cccc_dddd,
                },
                Entry {
                    level: 3,
                    offers: vec![wire("minecraft:cookie")],
                    seq_lo: 1,
                    seq_hi: 2,
                },
            ],
        }
    }

    #[test]
    fn merge_puts_real_offers_first_then_future_in_level_order() {
        let p = preview();
        let real = vec![wire("minecraft:apple")];
        let rows = merge(&real, &p);
        assert!(matches!(rows[0], Row::Real(_)));
        assert!(matches!(rows[1], Row::Future { level: 2, .. }));
        assert!(matches!(rows[2], Row::Future { level: 2, .. }));
        assert!(matches!(rows[3], Row::Future { level: 3, .. }));
        assert_eq!(rows.len(), 4);
    }

    #[test]
    fn total_rows_and_future_row_classification() {
        let p = preview();
        let real_len = 3usize;
        let total = total_rows(real_len, &p);
        assert_eq!(total, 3 + 3);
        assert!(!is_future_row(0, real_len));
        assert!(!is_future_row(2, real_len));
        assert!(is_future_row(3, real_len));
        assert!(is_future_row(5, real_len));
    }

    #[test]
    fn future_levels_clamp_to_five() {
        assert_eq!(future_levels(1), 2..=5);
        assert_eq!(future_levels(4), 5..=5);
        assert_eq!(*future_levels(5).start(), 6);
        assert_eq!(*future_levels(5).end(), 5);
        assert!(future_levels(5).is_empty());
        assert!(!has_future(5));
        assert!(has_future(4));
        // A wandering trader (level 0) still previews 1..5 through future_levels.
        assert_eq!(future_levels(0), 1..=5);
    }

    #[test]
    fn level_labels_are_compact() {
        assert_eq!(level_label(2), "Lv 2");
        assert_eq!(level_label(5), "Lv 5");
    }

    #[test]
    fn scroll_clamps_and_moves_by_the_wheel_delta() {
        assert_eq!(scrolled(3, 5, 1.0), 2);
        assert_eq!(scrolled(3, 5, -1.0), 4);
        assert_eq!(scrolled(0, 5, 1.0), 0);
        assert_eq!(scrolled(5, 5, -1.0), 5);
    }

    #[test]
    fn invalidation_detects_profession_type_and_level_changes() {
        let p = preview();
        assert!(!invalidated(&p, "minecraft:farmer", "minecraft:plains", 1));
        assert!(invalidated(&p, "minecraft:librarian", "minecraft:plains", 1));
        assert!(invalidated(&p, "minecraft:farmer", "minecraft:desert", 1));
        assert!(invalidated(&p, "minecraft:farmer", "minecraft:plains", 2));
    }

    #[test]
    fn prune_drops_consumed_levels_and_keeps_seed_and_remaining_levels() {
        let mut p = preview();
        p.levels.push(Entry {
            level: 4,
            offers: vec![wire("minecraft:name_tag")],
            seq_lo: 3,
            seq_hi: 4,
        });
        let seed = p.seed;
        let sig = p.novice_sig;
        let remaining: Vec<i32> = p
            .levels
            .iter()
            .filter(|e| e.level > 2)
            .map(|e| e.level)
            .collect();
        prune(&mut p, 2);
        assert_eq!(p.level, 2);
        assert_eq!(p.seed, seed);
        assert_eq!(p.novice_sig, sig);
        assert_eq!(
            p.levels.iter().map(|e| e.level).collect::<Vec<_>>(),
            remaining
        );
        assert_eq!(p.levels[0].level, 3);
        assert_eq!(p.levels[1].level, 4);
    }

    #[test]
    fn level_seed_derivation_is_deterministic_and_separates_seeds_and_levels() {
        let a = derive_level_seed(12345, 2);
        assert_eq!(a, derive_level_seed(12345, 2));
        assert_ne!(a, derive_level_seed(12346, 2));
        assert_ne!(a, derive_level_seed(12345, 3));
        assert_ne!(derive_level_seed(7, 2), derive_level_seed(8, 2));
        let b = derive_level_seed(999, 2);
        assert_ne!(a.0, b.0);
        assert_ne!(a.1, b.1);
    }

    #[test]
    fn fresh_seeds_are_nonzero_and_distinct() {
        let a = fresh_seed(Some(42));
        let b = fresh_seed(Some(42));
        let c = fresh_seed(None);
        assert_ne!(a, 0);
        assert_ne!(b, 0);
        assert_ne!(c, 0);
        assert_ne!(a, b);
        assert_ne!(b, c);
    }

    #[test]
    fn novice_signature_only_invalidates_level_one_without_xp() {
        assert!(novice_invalidated(1, 2, 1, 0));
        assert!(!novice_invalidated(1, 1, 1, 0));
        assert!(!novice_invalidated(1, 2, 2, 0));
        assert!(!novice_invalidated(1, 2, 3, 10));
        assert!(!novice_invalidated(1, 2, 1, 5));
    }

    #[test]
    fn serialization_round_trips() {
        let p = preview();
        let bytes = encode(&p).expect("ascii preview encodes");
        let back = decode(&bytes).expect("decodes");
        assert_eq!(p, back);
    }

    #[test]
    fn serialization_round_trips_buy_b_empty_levels_and_full_width_sequence_words() {
        // The clientbound payload's data model: a second cost, an empty future
        // level, and sequence words using every bit.
        let p = Preview {
            version: VERSION,
            seed: u64::MAX,
            novice_sig: 123,
            profession: "minecraft:librarian".into(),
            variant: "minecraft:snow".into(),
            level: 3,
            levels: vec![
                Entry {
                    level: 4,
                    offers: vec![
                        OfferWire {
                            buy: ("minecraft:emerald".into(), 5),
                            buy_b: Some(("minecraft:book".into(), 1)),
                            sell: ("minecraft:enchanted_book".into(), 1),
                            uses: 2,
                            max_uses: 12,
                            xp: 5,
                        },
                        OfferWire {
                            buy: ("minecraft:emerald".into(), 64),
                            buy_b: None,
                            sell: ("minecraft:name_tag".into(), 1),
                            uses: 0,
                            max_uses: 12,
                            xp: 1,
                        },
                    ],
                    seq_lo: u64::MAX,
                    seq_hi: u64::MAX,
                },
                Entry {
                    level: 5,
                    offers: Vec::new(),
                    seq_lo: 0,
                    seq_hi: 0,
                },
            ],
        };
        let bytes = encode(&p).expect("ascii preview encodes");
        let back = decode(&bytes).expect("decodes");
        assert_eq!(p, back);
    }

    #[test]
    fn serialization_refuses_non_ascii() {
        let mut p = preview();
        p.profession = "minecraft:fármér".into();
        assert!(encode(&p).is_none());
    }
}
