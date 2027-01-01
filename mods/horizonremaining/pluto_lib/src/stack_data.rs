//! Stack-carried data, declared instead of patched: the
//! decomposition of rows 24 (`max-damage`), 214 (`tool-decode`) and
//! 215 (`tool-encode`).
//!
//! All three old surfaces patched the stack's network conversion
//! (`lan::guest::stack_to_network` RETURN ×2, `item_sync::from_network`
//! RETURN) so PlutoLib's tool data — above all the max-damage value
//! row 24 rewrote on the way out — survived the trip. The new API has
//! no such conversion functions to patch, by design (catalog verdict
//! for all three rows: VERIFIED-D — "stack wire conversion is native
//! to API types (PayloadCodec/Wire); conversion fns absent by
//! design"): an `ItemStack`'s wire form is generated from the data
//! declared on it, so the encode/decode surfaces dissolve into a
//! declaration.
//!
//! That declaration is this type: PlutoLib's per-stack data as a
//! codec struct. There is deliberately no conversion code here — the
//! host's generated conversion carries the declared fields, which is
//! the whole content of the decomposition. Behaviour (reading the
//! damage cap when a trade/render asks) reads this data off the stack
//! behind the same type.

use mod_api::{PayloadCodec, VarInt};

/// The data PlutoLib keeps on a tool stack, in wire form.
#[derive(Debug, PartialEq, PayloadCodec)]
pub struct ToolStackData {
    /// Row 24's surface, as data: the stack's damage cap. The old
    /// line rewrote this value inside `stack_to_network` on every
    /// send; here it is simply the declared field the generated
    /// conversion carries.
    pub max_damage: VarInt,
}
