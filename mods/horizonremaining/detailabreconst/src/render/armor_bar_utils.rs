//! `com.redlimerl.detailab.render.ArmorBarUtils`.

use mod_api::{ClientHost, EquipmentSlot, ItemStack, Tag};

use crate::mc::{self, Player};

/// `getDefense`: the first `minecraft:armor` modifier of `ATTRIBUTE_MODIFIERS` that applies in `slot`.
pub fn get_defense(host: &dyn ClientHost, item_stack: &ItemStack, slot: EquipmentSlot) -> i32 {
    let Some(tag) = mc::component(host, item_stack, "minecraft:attribute_modifiers") else { return 0 };
    let list = match &tag {
        Tag::List(list) => list.clone(),
        other => match mc::field(other, "modifiers") {
            Some(Tag::List(list)) => list.clone(),
            _ => Vec::new(),
        },
    };
    for entry in &list {
        let ty = mc::field(entry, "type").and_then(mc::tag_str).unwrap_or_default();
        let group = mc::field(entry, "slot").and_then(mc::tag_str).unwrap_or_else(|| "any".into());
        if mc::slot_group_test(&group, slot) && (ty == "minecraft:armor" || ty == "armor") {
            return mc::field(entry, "amount").and_then(mc::tag_num).unwrap_or(0.0) as i32;
        }
    }
    0
}

pub fn get_armor_items(player: &Player) -> Vec<Option<ItemStack>> {
    vec![
        player.get_item_by_slot(EquipmentSlot::Head),
        player.get_item_by_slot(EquipmentSlot::Chest),
        player.get_item_by_slot(EquipmentSlot::Legs),
        player.get_item_by_slot(EquipmentSlot::Feet),
    ]
}
