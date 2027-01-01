//! How good a dropped piece is.

use crate::cfg::{Cat, Feature, feature, on};
use crate::item;
use crate::text::tip;
use mod_api::{ItemStack, Text};

pub const FEATURES: &[Feature] = &[
    feature(
        Cat::Dungeon,
        "quality",
        "Item Quality",
        ["How good a piece the dungeon mobs drop is, and the floor it comes from, in its tooltip.", "La qualité des pièces lâchées par les mobs de donjon, et leur étage, dans leur infobulle."],
        &[],
    ),
];

/// The lines about a piece the mobs of the Catacombs dropped.
fn dropped(whole: impl Fn(&str) -> Option<i64>) -> Vec<String> {
    const FLOORS: [&str; 11] = ["E", "F1", "F2", "F3", "F4/M1", "F5/M2", "F6/M3", "F7/M4", "M5", "M6", "M7"];
    let Some(boost) = whole("baseStatBoostPercentage") else { return Vec::new() };
    let mut out = vec![format!("§cItem Quality: {boost}/50")];
    if let Some(tier) = whole("item_tier") {
        let floor = usize::try_from(tier).ok().and_then(|n| FLOORS.get(n)).map(|f| format!(" ({f})")).unwrap_or_default();
        out.push(format!("§cFloor Tier: {tier}{floor}"));
    }
    out
}
pub fn tooltip(stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
    if on("quality") && let Some(tag) = item::tag(stack) {
        lines.extend(dropped(|key| item::entry(tag, key).and_then(item::whole)).iter().map(|l| tip(l)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_piece_tells_its_quality_and_its_floor() {
        let of = |all: &[(&str, i64)]| dropped(|key| all.iter().find(|a| a.0 == key).map(|a| a.1));
        assert_eq!(of(&[("baseStatBoostPercentage", 50), ("item_tier", 10)]), ["§cItem Quality: 50/50", "§cFloor Tier: 10 (M7)"]);
        assert_eq!(of(&[("baseStatBoostPercentage", 12), ("item_tier", 5)]), ["§cItem Quality: 12/50", "§cFloor Tier: 5 (F5/M2)"]);
        assert!(of(&[("item_tier", 10)]).is_empty());
        assert_eq!(tip("§cItem Quality: 50/50").1, u32::MAX, "drawn in its own colours");
    }
}
