//! Cached registry keys (`BlockKey`, `ItemKey`, `EffectKey`), safe SNBT/tag helpers,
//! and `Text` formatting helpers.
use mod_api::{
    ActiveEffect, BlockKey, EffectKey, ItemKey, ItemStack, Registrar, ServerHost, Text,
    text::TextStyle,
};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};

/// All vanilla block/item/effect keys registered once during `Hooks::register`.
#[derive(Clone, Default)]
pub struct Keys {
    pub blocks: HashMap<&'static str, BlockKey>,
    pub items: HashMap<&'static str, ItemKey>,
    pub effects: HashMap<&'static str, EffectKey>,
}

static KEYS: OnceLock<Mutex<Keys>> = OnceLock::new();

pub const BLOCK_NAMES: &[&str] = &[
    "minecraft:air",
    "minecraft:water",
    "minecraft:lava",
    "minecraft:nether_portal",
    "minecraft:stone",
    "minecraft:smooth_stone",
    "minecraft:smooth_stone_slab",
    "minecraft:stone_bricks",
    "minecraft:mossy_stone_bricks",
    "minecraft:quartz_block",
    "minecraft:chiseled_quartz_block",
    "minecraft:quartz_pillar",
    "minecraft:sea_lantern",
    "minecraft:glowstone",
    "minecraft:lantern",
    "minecraft:glass",
    "minecraft:light_blue_stained_glass",
    "minecraft:red_stained_glass",
    "minecraft:blue_stained_glass",
    "minecraft:lime_stained_glass",
    "minecraft:yellow_stained_glass",
    "minecraft:white_stained_glass",
    "minecraft:black_stained_glass",
    "minecraft:grass_block",
    "minecraft:moss_block",
    "minecraft:oak_planks",
    "minecraft:oak_log",
    "minecraft:oak_fence",
    "minecraft:white_wool",
    "minecraft:red_wool",
    "minecraft:blue_wool",
    "minecraft:green_wool",
    "minecraft:lime_wool",
    "minecraft:yellow_wool",
    "minecraft:red_terracotta",
    "minecraft:blue_terracotta",
    "minecraft:green_terracotta",
    "minecraft:lime_terracotta",
    "minecraft:yellow_terracotta",
    "minecraft:white_terracotta",
    "minecraft:gray_terracotta",
    "minecraft:red_concrete",
    "minecraft:blue_concrete",
    "minecraft:green_concrete",
    "minecraft:lime_concrete",
    "minecraft:yellow_concrete",
    "minecraft:light_blue_concrete",
    "minecraft:emerald_block",
    "minecraft:diamond_block",
    "minecraft:gold_block",
    "minecraft:iron_block",
    "minecraft:end_stone",
    "minecraft:sandstone",
    "minecraft:obsidian",
    "minecraft:cobblestone",
    "minecraft:chest",
    "minecraft:ender_chest",
    "minecraft:barrel",
    "minecraft:hopper",
    "minecraft:furnace",
    "minecraft:blast_furnace",
    "minecraft:smoker",
    "minecraft:dispenser",
    "minecraft:dropper",
    "minecraft:crafting_table",
    "minecraft:red_bed",
    "minecraft:blue_bed",
    "minecraft:green_bed",
    "minecraft:lime_bed",
    "minecraft:yellow_bed",
    "minecraft:ladder",
    "minecraft:tnt",
    "minecraft:slime_block",
    "minecraft:beacon",
    "minecraft:spruce_planks",
    "minecraft:dark_oak_fence",
];

pub const ITEM_NAMES: &[&str] = &[
    // Hub items
    "minecraft:compass",
    "minecraft:grass_block",
    "minecraft:red_bed",
    "minecraft:blue_bed",
    "minecraft:green_bed",
    "minecraft:lime_bed",
    "minecraft:yellow_bed",
    "minecraft:barrier",
    "minecraft:nether_star",
    "minecraft:emerald",
    "minecraft:diamond",
    "minecraft:gold_ingot",
    "minecraft:iron_ingot",
    "minecraft:paper",
    "minecraft:book",
    "minecraft:clock",
    "minecraft:gray_stained_glass_pane",
    "minecraft:black_stained_glass_pane",
    "minecraft:red_stained_glass_pane",
    "minecraft:blue_stained_glass_pane",
    "minecraft:lime_stained_glass_pane",
    "minecraft:yellow_stained_glass_pane",
    // Blocks
    "minecraft:white_wool",
    "minecraft:red_wool",
    "minecraft:blue_wool",
    "minecraft:green_wool",
    "minecraft:lime_wool",
    "minecraft:yellow_wool",
    "minecraft:red_terracotta",
    "minecraft:blue_terracotta",
    "minecraft:green_terracotta",
    "minecraft:lime_terracotta",
    "minecraft:yellow_terracotta",
    "minecraft:white_terracotta",
    "minecraft:glass",
    "minecraft:end_stone",
    "minecraft:oak_planks",
    "minecraft:ladder",
    "minecraft:obsidian",
    // Weapons
    "minecraft:wooden_sword",
    "minecraft:stone_sword",
    "minecraft:iron_sword",
    "minecraft:diamond_sword",
    "minecraft:netherite_sword",
    "minecraft:stick",
    // Armor
    "minecraft:leather_helmet",
    "minecraft:leather_chestplate",
    "minecraft:leather_leggings",
    "minecraft:leather_boots",
    "minecraft:chainmail_leggings",
    "minecraft:chainmail_boots",
    "minecraft:iron_leggings",
    "minecraft:iron_boots",
    "minecraft:diamond_leggings",
    "minecraft:diamond_boots",
    "minecraft:netherite_leggings",
    "minecraft:netherite_boots",
    "minecraft:diamond_chestplate",
    "minecraft:netherite_chestplate",
    // Tools
    "minecraft:shears",
    "minecraft:wooden_pickaxe",
    "minecraft:stone_pickaxe",
    "minecraft:iron_pickaxe",
    "minecraft:diamond_pickaxe",
    "minecraft:netherite_pickaxe",
    "minecraft:wooden_axe",
    "minecraft:stone_axe",
    "minecraft:iron_axe",
    "minecraft:diamond_axe",
    "minecraft:netherite_axe",
    // Ranged
    "minecraft:bow",
    "minecraft:arrow",
    // Utility
    "minecraft:golden_apple",
    "minecraft:fire_charge",
    "minecraft:tnt",
    "minecraft:ender_pearl",
    "minecraft:water_bucket",
    "minecraft:lava_bucket",
    "minecraft:egg",
    "minecraft:blaze_rod",
    "minecraft:sugar",
    "minecraft:rabbit_foot",
    "minecraft:feather",
    // Upgrades icons
    "minecraft:anvil",
    "minecraft:enchanted_book",
    "minecraft:furnace",
    "minecraft:beacon",
    "minecraft:golden_pickaxe",
    "minecraft:iron_chestplate",
    "minecraft:experience_bottle",
    "minecraft:red_dye",
    "minecraft:blue_dye",
    "minecraft:lime_dye",
    "minecraft:yellow_dye",
    "minecraft:gray_dye",
];

pub const EFFECT_NAMES: &[&str] = &[
    "minecraft:haste",
    "minecraft:regeneration",
    "minecraft:speed",
    "minecraft:jump_boost",
    "minecraft:resistance",
];

pub const TAG_BRIDGE_EGG: &str = "bw_bridge_egg";
pub const TAG_RESCUE_PLATFORM: &str = "bw_rescue_platform";
pub const TAG_RETURN_SCROLL: &str = "bw_return_scroll";
pub const TAG_KB_STICK: &str = "bw_kb_stick";

pub fn register_all(registrar: &mut dyn Registrar) {
    let mut keys = Keys::default();
    for &name in BLOCK_NAMES {
        keys.blocks.insert(name, registrar.block_key(name));
    }
    for &name in ITEM_NAMES {
        keys.items.insert(name, registrar.item_key(name));
    }
    for &name in EFFECT_NAMES {
        keys.effects.insert(name, registrar.effect_key(name));
    }
    if let Some(slot) = KEYS.get() {
        *slot.lock().unwrap_or_else(PoisonError::into_inner) = keys;
    } else {
        let _ = KEYS.set(Mutex::new(keys));
    }
}

pub fn block_key(name: &str) -> Option<BlockKey> {
    KEYS.get()?
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .blocks
        .get(name)
        .copied()
}

pub fn item_key(name: &str) -> Option<ItemKey> {
    KEYS.get()?
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .items
        .get(name)
        .copied()
}

pub fn effect_key(name: &str) -> Option<EffectKey> {
    KEYS.get()?
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .effects
        .get(name)
        .copied()
}

pub fn is_safe_identifier(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b':' | b'/' | b'.'))
}

pub fn is_safe_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

pub fn is_safe_color_name(s: &str) -> bool {
    matches!(
        s,
        "black"
            | "dark_blue"
            | "dark_green"
            | "dark_aqua"
            | "dark_red"
            | "dark_purple"
            | "gold"
            | "gray"
            | "dark_gray"
            | "blue"
            | "green"
            | "aqua"
            | "red"
            | "light_purple"
            | "yellow"
            | "white"
    )
}

pub fn snbt_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch.is_control() {
            continue;
        }
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            _ => out.push(ch),
        }
    }
    out
}

pub fn uuid_to_nbt_int_array(uuid: u128) -> String {
    let a = (uuid >> 96) as u32 as i32;
    let b = (uuid >> 64) as u32 as i32;
    let c = (uuid >> 32) as u32 as i32;
    let d = uuid as u32 as i32;
    format!("[I;{a},{b},{c},{d}]")
}

pub fn make_item(_host: &dyn ServerHost, id: &str, count: u32) -> Option<ItemStack> {
    if count == 0 || count > 99 {
        log::warn!("horizon_bedwars: invalid item count {count} for {id}");
        return None;
    }
    let key = item_key(id)?;
    ItemStack::new(key, count)
}

pub fn team_dyed_rgb(team: crate::model::TeamColor) -> i32 {
    match team {
        crate::model::TeamColor::Red => 0xD93838,
        crate::model::TeamColor::Blue => 0x3A6EE8,
        crate::model::TeamColor::Green => 0x4BBF3E,
        crate::model::TeamColor::Yellow => 0xE8C82E,
    }
}

/// Builds an unbreakable BedWars weapon/armor/tool stack using Minecraft 26.4.1 SNBT data components,
/// optionally dyed (`minecraft:dyed_color`), enchanted (`minecraft:enchantments`), and tagged (`minecraft:custom_data`).
/// Returns `None` on SNBT failure so callers never silently hand out nerfed breakable/unenchanted gear.
pub fn make_equipment_tagged(
    host: &dyn ServerHost,
    id: &str,
    dyed_rgb: Option<i32>,
    enchants: &[(&str, u8)],
    custom_tag: Option<&str>,
) -> Option<ItemStack> {
    if !is_safe_identifier(id) {
        log::warn!("horizon_bedwars: rejected unsafe item id {id:?}");
        return None;
    }
    let mut comps: Vec<String> = vec!["\"minecraft:unbreakable\":{}".to_string()];
    if let Some(rgb) = dyed_rgb {
        let masked = rgb & 0x00FF_FFFF;
        comps.push(format!("\"minecraft:dyed_color\":{masked}"));
    }
    let mut active_enchants: Vec<String> = Vec::new();
    for &(eid, lvl) in enchants {
        if lvl == 0 {
            continue;
        }
        if !is_safe_identifier(eid) {
            log::warn!("horizon_bedwars: rejected unsafe enchant id {eid:?}");
            return None;
        }
        active_enchants.push(format!("\"{eid}\":{lvl}"));
    }
    if !active_enchants.is_empty() {
        comps.push(format!("\"minecraft:enchantments\":{{{}}}", active_enchants.join(",")));
    }
    if let Some(tag) = custom_tag {
        let esc = snbt_escape(tag);
        comps.push(format!("\"minecraft:custom_data\":{{bw_item:\"{esc}\"}}"));
    }
    let snbt = format!("{{id:\"{id}\",count:1,components:{{{}}}}}", comps.join(","));
    if let Some(stack) = host.item_from_snbt(&snbt) {
        return Some(stack);
    }
    log::error!("horizon_bedwars: item_from_snbt failed for {snbt}");
    None
}

pub fn make_equipment(
    host: &dyn ServerHost,
    id: &str,
    dyed_rgb: Option<i32>,
    enchants: &[(&str, u8)],
) -> Option<ItemStack> {
    make_equipment_tagged(host, id, dyed_rgb, enchants, None)
}

/// Parses existing `minecraft:enchantments` entries from a stack's SNBT representation
/// (whitespace-tolerant & supports optional `levels:{...}` wrapper) so team upgrades merge
/// instead of wiping extra enchants (e.g. Knockback on a sword).
pub fn read_enchantments_from_stack(host: &dyn ServerHost, stack: &ItemStack) -> Vec<(String, u8)> {
    let Some(snbt) = host.item_to_snbt(stack) else {
        return Vec::new();
    };
    let compact: String = snbt.chars().filter(|c| !c.is_whitespace()).collect();
    let Some(start_idx) = compact
        .find("\"minecraft:enchantments\":{")
        .or_else(|| compact.find("minecraft:enchantments:{"))
    else {
        return Vec::new();
    };
    let slice = &compact[start_idx..];
    let Some(mut open) = slice.find('{') else {
        return Vec::new();
    };
    if let Some(sub) = slice[open + 1..].strip_prefix("levels:{").or_else(|| slice[open + 1..].strip_prefix("\"levels\":{")) {
        open = slice.len() - sub.len() - 1;
    }
    let Some(close) = slice[open + 1..].find('}') else {
        return Vec::new();
    };
    let inner = &slice[open + 1..open + 1 + close];
    let mut out = Vec::new();
    for pair in inner.split(',') {
        let Some((k, v)) = pair.rsplit_once(':') else {
            continue;
        };
        let key = k.trim_matches('"').trim_matches('\'');
        let val_str = v.trim_end_matches(|c: char| matches!(c, 'b' | 's' | 'l' | 'B' | 'S' | 'L'));
        if is_safe_identifier(key) {
            if let Ok(lvl) = val_str.parse::<u8>() {
                if lvl > 0 {
                    out.push((key.to_string(), lvl));
                }
            }
        }
    }
    out
}

pub fn make_display_item(
    host: &dyn ServerHost,
    id: &str,
    count: u32,
    name: Text,
    lore: &[Text],
) -> Option<ItemStack> {
    let mut stack = make_item(host, id, count)?;
    if let Err(e) = stack.set_display(host, Some(&name), lore) {
        log::warn!("horizon_bedwars: set_display failed for {id}: {e:?}");
    }
    Some(stack)
}

/// Builds a display item carrying `minecraft:custom_data:{bw_item:"<tag>"}` (plus optional enchantments)
/// so gameplay triggers match real BedWars items accurately.
pub fn make_tagged_display_item(
    host: &dyn ServerHost,
    id: &str,
    count: u32,
    name: Text,
    lore: &[Text],
    custom_tag: &str,
    enchants: &[(&str, u8)],
) -> Option<ItemStack> {
    if count == 0 || count > 99 || !is_safe_identifier(id) {
        return None;
    }
    let esc_tag = snbt_escape(custom_tag);
    let mut comps: Vec<String> = vec![format!("\"minecraft:custom_data\":{{bw_item:\"{esc_tag}\"}}")];
    if !enchants.is_empty() {
        let mut active = Vec::new();
        for &(eid, lvl) in enchants {
            if lvl > 0 && is_safe_identifier(eid) {
                active.push(format!("\"{eid}\":{lvl}"));
            }
        }
        if !active.is_empty() {
            comps.push(format!("\"minecraft:enchantments\":{{{}}}", active.join(",")));
        }
    }
    let snbt = format!("{{id:\"{id}\",count:{count},components:{{{}}}}}", comps.join(","));
    let Some(mut stack) = host.item_from_snbt(&snbt) else {
        log::error!("horizon_bedwars: item_from_snbt failed for tagged item {snbt}");
        return None;
    };
    if let Err(e) = stack.set_display(host, Some(&name), lore) {
        log::warn!("horizon_bedwars: set_display failed for tagged {id}: {e:?}");
    }
    Some(stack)
}

pub fn has_custom_tag(host: &dyn ServerHost, stack: &ItemStack, expected: &str) -> bool {
    let Some(snbt) = host.item_to_snbt(stack) else {
        return false;
    };
    let compact: String = snbt.chars().filter(|c| !c.is_whitespace()).collect();
    let esc = snbt_escape(expected);
    compact.contains(&format!("bw_item:\"{esc}\""))
        || compact.contains(&format!("\"bw_item\":\"{esc}\""))
        || compact.contains(&format!("bw_item:'{esc}'"))
}

pub fn make_effect(id: &str, duration: i32, amplifier: i32, visible: bool) -> Option<ActiveEffect> {
    if duration < -1 {
        log::warn!("horizon_bedwars: invalid effect duration {duration} for {id}");
        return None;
    }
    if !(0..=255).contains(&amplifier) {
        log::warn!("horizon_bedwars: invalid effect amplifier {amplifier} for {id}");
        return None;
    }
    let key = effect_key(id)?;
    Some(ActiveEffect::new(key, duration, amplifier, false, visible, true))
}

pub fn styled(text: impl Into<String>, color: &str, bold: bool) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.to_string());
    if bold {
        style.bold = Some(true);
    }
    style.italic = Some(false);
    Text::literal(text).with_style(style)
}

pub fn colored(text: impl Into<String>, color: &str) -> Text {
    styled(text, color, false)
}

pub fn bold(text: impl Into<String>, color: &str) -> Text {
    styled(text, color, true)
}

pub fn plain(text: impl Into<String>) -> Text {
    let mut style = TextStyle::default();
    style.italic = Some(false);
    Text::literal(text).with_style(style)
}
