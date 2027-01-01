// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of
// the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Translated from Puzzles Lib `fuzs.puzzleslib.common.api.util.v1.ItemHelper` (Fuzss, MPL-2.0): only
// `getRarityStyle`, whose Fabric proxy returns `Style.EMPTY.withColor(rarity.color())`.

use mod_api::ItemRarity;

/// `ChatFormatting` colours of `Rarity.color()`.
pub const WHITE: u32 = 0xFFFFFF;
pub const YELLOW: u32 = 0xFFFF55;
pub const AQUA: u32 = 0x55FFFF;
pub const LIGHT_PURPLE: u32 = 0xFF55FF;

/// `ItemHelper.getRarityStyle(rarity)`: the style's colour, `0xRRGGBB`.
pub fn get_rarity_style(rarity: ItemRarity) -> u32 {
    match rarity {
        ItemRarity::Uncommon => YELLOW,
        ItemRarity::Rare => AQUA,
        ItemRarity::Epic => LIGHT_PURPLE,
        _ => WHITE,
    }
}
