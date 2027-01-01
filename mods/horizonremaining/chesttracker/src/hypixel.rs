//! `compat/servers/hypixel`: what is remembered on Hypixel Skyblock and SMP.
use crate::item;
use crate::util::{Pos, from_long};
use mod_api::*;
use regex::Regex;

pub const PRIVATE_ISLAND: &str = "hypixel:skyblock_private";
pub const ENDER_CHEST: &str = "hypixel:skyblock_ender_chest";
pub const BACKPACKS: &str = "hypixel:skyblock_backpacks";
pub const SACKS: &str = "hypixel:skyblock_sacks";
pub const VAULT: &str = "hypixel:skyblock_vault";
/// `HypixelProvider.getIcons`, before the default ones.
pub const ICONS: [(&str, &str); 5] = [
    (PRIVATE_ISLAND, "minecraft:oak_sapling"),
    (ENDER_CHEST, "minecraft:ender_chest"),
    (BACKPACKS, "minecraft:shulker_box"),
    (SACKS, "minecraft:bundle"),
    (VAULT, "minecraft:iron_door"),
];

/// `SMP.isSMPJoinMessage`.
pub fn is_smp_join(_h: &dyn ClientHost, message: &Text) -> bool {
    let plain = crate::cx::string(message);
    plain.starts_with("SMP ID: ") && message.style.click.as_ref().is_some_and(|c| format!("{c:?}").contains("SuggestCommand"))
}

fn number(pattern: &str, title: &str) -> Option<i32> {
    Regex::new(pattern).ok()?.captures(title)?.get(1)?.as_str().parse().ok()
}
/// `getEnderChestPage`.
pub fn ender_chest_page(title: &str) -> Option<i32> {
    number(r"Ender Chest \((\d+)/\d+\)", title)
}
/// `getBackPackSlot`.
pub fn backpack_slot(title: &str) -> Option<i32> {
    number(r"Backpack§r \(Slot #(\d+)\)", title)
}
/// `getPersonalVault`.
pub fn personal_vault(title: &str) -> Option<i32> {
    (title == "Personal Vault").then_some(0)
}
/// `getFakePosForSackType`: `String.hashCode` read as a packed position.
pub fn sack_position(title: &str) -> Pos {
    let hash = title.encode_utf16().fold(0i32, |h, u| h.wrapping_mul(31).wrapping_add(u.into()));
    from_long(hash.into())
}

/// `isMenuButton`.
pub fn is_menu_button(h: &dyn Host, stack: &ItemStack) -> bool {
    let name = crate::item::hover_name(h, stack);
    match item::id(h, stack).as_str() {
        "minecraft:black_stained_glass_pane" => name.trim().is_empty(),
        "minecraft:player_head" => name.contains("Page"),
        "minecraft:arrow" => name.contains("Back"),
        "minecraft:cauldron" => name.contains("Pickup"),
        "minecraft:chest" => name.contains("Insert"),
        "minecraft:gray_dye" => true,
        "minecraft:ender_eye" => name.contains("Filter"),
        "minecraft:barrier" => name.contains("Close"),
        _ => false,
    }
}

/// `getSackItems`: each kind with the amount its description names.
pub fn sack_items(h: &dyn Host, items: Vec<ItemStack>) -> Vec<ItemStack> {
    let Ok(pattern) = Regex::new(r"Stored: (\d+)/.+") else { return Vec::new() };
    let amount = |stack: &ItemStack| {
        let Some(Tag::List(_)) = item::component(stack, "minecraft:lore") else { return None };
        for line in stack.lore(h) {
            let line = line.plain().replace(',', "");
            if let Some(m) = pattern.captures(&line) {
                return m[1].parse::<i32>().ok().filter(|n| *n > 0);
            }
        }
        None
    };
    let kept = items.into_iter().filter(|s| !is_menu_button(h, s));
    kept.filter_map(|mut s| {
        let count = amount(&s)?;
        s.set_count(count as u32).ok()?;
        Some(s)
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles() {
        assert_eq!(ender_chest_page("Ender Chest (3/9)"), Some(3));
        assert_eq!(backpack_slot("Jumbo Backpack§r (Slot #12)"), Some(12));
        assert_eq!(personal_vault("Personal Vault"), Some(0));
        assert_eq!(sack_position("Mining Sack"), sack_position("Mining Sack"));
    }
}
