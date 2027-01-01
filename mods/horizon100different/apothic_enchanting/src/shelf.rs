// The Hellshelf, Seashelf and Deepshelf block halves: what the game asks a block at an
// enchanting table's bookshelf offset.
//
// Upstream's shelves are `EnchantmentStatBlock`s: their numbers live in
// `enchanting_stats` files and the Apothic table reads them. A vanilla table
// cannot read another mod's stat registry, so the pin's
// `BlockPart::enchant_power_bonus` (`IBlockExtension.getEnchantPowerBonus`)
// is the surface a shelf can answer on, and these parts answer each shelf's
// Eterna in that hook's bookshelf unit. The table's own sweep reads the same
// numbers from the stat rows in `table.rs`.

use mod_api::{BlockPart, EnchantPowerBonusEvent, Host};

use crate::runtime::{DEEPSHELF_STATS, HELLSHELF_STATS, SEASHELF_STATS, enchant_power};

/// The Hellshelf as a `BlockPart`.
pub(crate) struct ShelfPower;

#[mod_api::horizon_part]
impl BlockPart for ShelfPower {
    /// The Hellshelf's Eterna as enchant power (`eterna / 2`): `1.5`, so a
    /// vanilla table counts it as one bookshelf after truncation. `pos`,
    /// `state` and `table_pos` do not change a static shelf's answer.
    fn enchant_power_bonus(&self, _host: &dyn Host, event: &mut EnchantPowerBonusEvent) {
        event.power = enchant_power(HELLSHELF_STATS);
    }
}

/// The Seashelf as a `BlockPart`.
pub(crate) struct SeashelfPower;

#[mod_api::horizon_part]
impl BlockPart for SeashelfPower {
    /// The Seashelf's Eterna as enchant power (`eterna / 2`): `1.5`.
    fn enchant_power_bonus(&self, _host: &dyn Host, event: &mut EnchantPowerBonusEvent) {
        event.power = enchant_power(SEASHELF_STATS);
    }
}

/// The Deepshelf as a `BlockPart`.
pub(crate) struct DeepshelfPower;

#[mod_api::horizon_part]
impl BlockPart for DeepshelfPower {
    /// The Deepshelf's Eterna as enchant power (`eterna / 2`): `2.5`.
    fn enchant_power_bonus(&self, _host: &dyn Host, event: &mut EnchantPowerBonusEvent) {
        event.power = enchant_power(DEEPSHELF_STATS);
    }
}
