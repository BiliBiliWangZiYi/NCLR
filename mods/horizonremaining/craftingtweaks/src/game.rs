//! Thin helpers bridging pure `rules` and Horizon host traits.

use std::collections::BTreeSet;

use mod_api::*;

use crate::rules::{
    self, ClickOp, CompressionRule, CraftingTweaksConfig, CraftingTweaksMode, SlotItem,
};

/// Deterministic 64-bit FNV-1a hash used to distinguish stacks with different
/// component/damage payloads without leaking Horizon types into `rules.rs`.
fn fnv1a_hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Convert a Horizon `ItemStack` to our pure `SlotItem` representation.
pub fn to_slot_item(host: &dyn Host, stack: &ItemStack) -> SlotItem {
    let item_id = stack.item().id(host);
    let max_stack = host.max_stack_size(stack.item()).unwrap_or(64).max(1);
    let mut fp = 0u64;
    if stack.damage() != 0 || stack.components().is_some() {
        let key = format!("{:?}|{:?}", stack.damage_component(), stack.components());
        fp = fnv1a_hash(key.as_bytes());
    }
    SlotItem::new(item_id, stack.count(), max_stack).with_fingerprint(fp)
}

/// Convert an optional `ItemStack` from a menu slot into an optional `SlotItem`.
pub fn opt_slot_item(host: &dyn Host, stack: Option<&ItemStack>) -> Option<SlotItem> {
    stack.map(|s| to_slot_item(host, s))
}

/// Map a pure `ClickOp` to Horizon's `MenuClick`.
pub fn to_menu_click(op: ClickOp) -> MenuClick {
    match op {
        ClickOp::PickupLeft(slot) => MenuClick::Pickup {
            slot: Some(slot),
            button: MouseButton::Left,
        },
        ClickOp::PickupRight(slot) => MenuClick::Pickup {
            slot: Some(slot),
            button: MouseButton::Right,
        },
        ClickOp::PickupOutsideLeft => MenuClick::Pickup {
            slot: None,
            button: MouseButton::Left,
        },
        ClickOp::QuickMove(slot) => MenuClick::QuickMove { slot },
        ClickOp::ThrowWhole(slot) => MenuClick::Throw {
            slot,
            whole_stack: true,
        },
    }
}

/// Clean-room keybind definitions mirroring upstream `ModKeyMappings`.
pub fn key_registrations() -> Vec<KeyRegistration> {
    let cat = "key.categories.craftingtweaks";
    vec![
        KeyRegistration::new("rotate", "key.keyboard.unknown")
            .label("key.craftingtweaks.rotate")
            .category(cat)
            .context(KeyConflictContext::Gui),
        KeyRegistration::new("rotate_counter_clockwise", "key.keyboard.unknown")
            .label("key.craftingtweaks.rotate_counter_clockwise")
            .category(cat)
            .context(KeyConflictContext::Gui),
        KeyRegistration::new("balance", "key.keyboard.unknown")
            .label("key.craftingtweaks.balance")
            .category(cat)
            .context(KeyConflictContext::Gui),
        KeyRegistration::new("spread", "key.keyboard.unknown")
            .label("key.craftingtweaks.spread")
            .category(cat)
            .context(KeyConflictContext::Gui),
        KeyRegistration::new("clear", "key.keyboard.unknown")
            .label("key.craftingtweaks.clear")
            .category(cat)
            .context(KeyConflictContext::Gui),
        KeyRegistration::new("force_clear", "key.keyboard.unknown")
            .label("key.craftingtweaks.force_clear")
            .category(cat)
            .context(KeyConflictContext::Gui),
        KeyRegistration::new("compress_one", "key.keyboard.k")
            .label("key.craftingtweaks.compress_one")
            .modifiers(ClientModifiers::new(2))
            .category(cat)
            .context(KeyConflictContext::Gui),
        KeyRegistration::new("compress_stack", "key.keyboard.k")
            .label("key.craftingtweaks.compress_stack")
            .category(cat)
            .context(KeyConflictContext::Gui),
        KeyRegistration::new("compress_all", "key.keyboard.k")
            .label("key.craftingtweaks.compress_all")
            .modifiers(ClientModifiers::new(1))
            .category(cat)
            .context(KeyConflictContext::Gui),
        KeyRegistration::new("decompress_one", "key.keyboard.unknown")
            .label("key.craftingtweaks.decompress_one")
            .category(cat)
            .context(KeyConflictContext::Gui),
        KeyRegistration::new("decompress_stack", "key.keyboard.unknown")
            .label("key.craftingtweaks.decompress_stack")
            .category(cat)
            .context(KeyConflictContext::Gui),
        KeyRegistration::new("decompress_all", "key.keyboard.unknown")
            .label("key.craftingtweaks.decompress_all")
            .category(cat)
            .context(KeyConflictContext::Gui),
        KeyRegistration::new("refill_last", "key.keyboard.tab")
            .label("key.craftingtweaks.refill_last")
            .modifiers(ClientModifiers::new(2))
            .category(cat)
            .context(KeyConflictContext::Gui),
        KeyRegistration::new("refill_last_stack", "key.keyboard.tab")
            .label("key.craftingtweaks.refill_last_stack")
            .category(cat)
            .context(KeyConflictContext::Gui),
        KeyRegistration::new("transfer_stack", "key.keyboard.unknown")
            .label("key.craftingtweaks.transfer_stack")
            .category(cat)
            .context(KeyConflictContext::Gui),
    ]
}

/// Register Horizon client settings matching upstream `CraftingTweaksConfigData`.
pub fn setting_specs() -> Vec<SettingSpec> {
    vec![
        SettingSpec::choice(
            "mode",
            "craftingtweaks.setting.mode",
            [
                "craftingtweaks.mode.default",
                "craftingtweaks.mode.buttons",
                "craftingtweaks.mode.hotkeys",
                "craftingtweaks.mode.disabled",
            ],
            CraftingTweaksMode::Default.to_choice_index(),
        )
        .tooltip("craftingtweaks.setting.mode.tooltip"),
        SettingSpec::toggle(
            "right_click_crafts_stack",
            "craftingtweaks.setting.right_click_crafts_stack",
            true,
        )
        .tooltip("craftingtweaks.setting.right_click_crafts_stack.tooltip"),
        SettingSpec::toggle(
            "hide_vanilla_crafting_guide",
            "craftingtweaks.setting.hide_vanilla_crafting_guide",
            false,
        )
        .tooltip("craftingtweaks.setting.hide_vanilla_crafting_guide.tooltip"),
        SettingSpec::range(
            "vanilla_crafting_guide_offset_x",
            "craftingtweaks.setting.guide_offset_x",
            -200.0,
            200.0,
            1.0,
            f64::from(rules::DEFAULT_GUIDE_OFFSET_X),
        ),
        SettingSpec::range(
            "vanilla_crafting_guide_offset_y",
            "craftingtweaks.setting.guide_offset_y",
            -200.0,
            200.0,
            1.0,
            f64::from(rules::DEFAULT_GUIDE_OFFSET_Y),
        ),
        SettingSpec::toggle(
            "compress_requires_crafting_grid",
            "craftingtweaks.setting.compress_requires_grid",
            true,
        )
        .tooltip("craftingtweaks.setting.compress_requires_grid.tooltip"),
        SettingSpec::toggle("debug_mode", "craftingtweaks.setting.debug_mode", false),
    ]
}

/// Clean-room English runtime translations registered via `ClientHost::set_translations`.
///
/// No upstream ARR lang files are copied into the repository or `.hmod`.
pub fn clean_room_en_us_translations() -> Vec<(String, String)> {
    let pairs = [
        ("key.categories.craftingtweaks", "Crafting Tweaks"),
        ("key.craftingtweaks.rotate", "Rotate Grid"),
        (
            "key.craftingtweaks.rotate_counter_clockwise",
            "Rotate Grid (Counter-Clockwise)",
        ),
        ("key.craftingtweaks.balance", "Balance Grid"),
        ("key.craftingtweaks.spread", "Spread Grid"),
        ("key.craftingtweaks.clear", "Clear Grid"),
        ("key.craftingtweaks.force_clear", "Force Clear Grid"),
        ("key.craftingtweaks.compress_one", "Compress One"),
        ("key.craftingtweaks.compress_stack", "Compress Stack"),
        ("key.craftingtweaks.compress_all", "Compress All"),
        ("key.craftingtweaks.decompress_one", "Decompress One"),
        ("key.craftingtweaks.decompress_stack", "Decompress Stack"),
        ("key.craftingtweaks.decompress_all", "Decompress All"),
        ("key.craftingtweaks.refill_last", "Refill Last Recipe"),
        (
            "key.craftingtweaks.refill_last_stack",
            "Refill Last Recipe (Stack)",
        ),
        (
            "key.craftingtweaks.transfer_stack",
            "Transfer Stack to Grid",
        ),
        ("craftingtweaks.setting.mode", "Mode"),
        (
            "craftingtweaks.setting.mode.tooltip",
            "Choose whether buttons, hotkeys, both, or neither are active.",
        ),
        ("craftingtweaks.mode.default", "Buttons + Hotkeys"),
        ("craftingtweaks.mode.buttons", "Buttons Only"),
        ("craftingtweaks.mode.hotkeys", "Hotkeys Only"),
        ("craftingtweaks.mode.disabled", "Disabled"),
        (
            "craftingtweaks.setting.right_click_crafts_stack",
            "Right-Click Crafts Stack",
        ),
        (
            "craftingtweaks.setting.right_click_crafts_stack.tooltip",
            "Right-clicking the crafting result slot crafts a full stack.",
        ),
        (
            "craftingtweaks.setting.hide_vanilla_crafting_guide",
            "Hide Vanilla Recipe Book Button",
        ),
        (
            "craftingtweaks.setting.hide_vanilla_crafting_guide.tooltip",
            "Hides the recipe book button on crafting screens.",
        ),
        (
            "craftingtweaks.setting.guide_offset_x",
            "Recipe Book Offset X",
        ),
        (
            "craftingtweaks.setting.guide_offset_y",
            "Recipe Book Offset Y",
        ),
        (
            "craftingtweaks.setting.compress_requires_grid",
            "Compress Requires Crafting Grid",
        ),
        (
            "craftingtweaks.setting.compress_requires_grid.tooltip",
            "Limit compress/decompress hotkeys to open crafting grids.",
        ),
        ("craftingtweaks.setting.debug_mode", "Debug Mode"),
        ("tooltip.craftingtweaks.rotate", "Rotate Grid"),
        ("tooltip.craftingtweaks.balance", "Balance Grid"),
        ("tooltip.craftingtweaks.spread", "Spread Grid"),
        ("tooltip.craftingtweaks.clear", "Clear Grid"),
        ("tooltip.craftingtweaks.forceClear", "Force Clear Grid"),
        (
            "tooltip.craftingtweaks.forceClearInfo",
            "Hold Shift to drop items that do not fit in your inventory.",
        ),
    ];
    pairs
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect()
}

/// Read effective config from Horizon's client settings overlaid on defaults.
pub fn effective_client_config(
    host: &dyn ClientHost,
    base: &CraftingTweaksConfig,
) -> CraftingTweaksConfig {
    let mut cfg = base.clone();
    if let Some(choice) = host.setting_choice("mode") {
        cfg.mode = CraftingTweaksMode::from_choice_index(choice);
    }
    if let Some(v) = host.setting_bool("right_click_crafts_stack") {
        cfg.right_click_crafts_stack = v;
    }
    if let Some(v) = host.setting_bool("hide_vanilla_crafting_guide") {
        cfg.hide_vanilla_crafting_guide = v;
    }
    if let Some(v) = host.setting_f64("vanilla_crafting_guide_offset_x") {
        cfg.vanilla_crafting_guide_offset_x = v.round() as i32;
    }
    if let Some(v) = host.setting_f64("vanilla_crafting_guide_offset_y") {
        cfg.vanilla_crafting_guide_offset_y = v.round() as i32;
    }
    if let Some(v) = host.setting_bool("compress_requires_crafting_grid") {
        cfg.compress_requires_crafting_grid = v;
    }
    if let Some(v) = host.setting_bool("debug_mode") {
        cfg.debug_mode = v;
    }
    cfg
}

/// Extract compression & decompression rules from Horizon's live `minecraft:crafting` table.
pub fn build_compression_rules(
    host: &dyn Host,
    denylist: &BTreeSet<String>,
) -> Vec<CompressionRule> {
    let recipes = host.recipes_of_type("minecraft:crafting");
    let mut rules_out = Vec::new();

    for recipe in recipes.iter() {
        let Some(result) = recipe.results.first() else {
            continue;
        };
        let out_id = result.item().id(host);
        if out_id.is_empty() {
            continue;
        }
        let out_count = result.count();

        let json = &*recipe.json;
        let rtype = json
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or_default();

        if rtype == "minecraft:crafting_shaped" {
            let Some(pattern) = json.get("pattern").and_then(|v| v.as_array()) else {
                continue;
            };
            let Some(key_map) = json.get("key").and_then(|v| v.as_object()) else {
                continue;
            };
            let height = pattern.len();
            let width = pattern
                .iter()
                .filter_map(|row| row.as_str().map(str::len))
                .max()
                .unwrap_or(0);
            if !((width == 1 && height == 1)
                || (width == 2 && height == 2)
                || (width == 3 && height == 3))
            {
                continue;
            }
            let mut items: Vec<Option<String>> = Vec::with_capacity(width * height);
            let mut valid = true;
            for row in pattern {
                let Some(row_str) = row.as_str() else {
                    valid = false;
                    break;
                };
                for ch in row_str.chars() {
                    if ch == ' ' {
                        items.push(None);
                    } else if let Some(val) = key_map.get(&ch.to_string()) {
                        let id_opt = val.as_str().or_else(|| {
                            val.get("item").and_then(|i| i.as_str())
                        });
                        if let Some(raw) = id_opt {
                            let canonical = if raw.contains(':') {
                                raw.to_owned()
                            } else {
                                format!("minecraft:{raw}")
                            };
                            items.push(Some(canonical));
                        } else {
                            valid = false;
                            break;
                        }
                    } else {
                        valid = false;
                        break;
                    }
                }
                if !valid {
                    break;
                }
            }
            if !valid {
                continue;
            }
            let refs: Vec<Option<&str>> = items.iter().map(|s| s.as_deref()).collect();
            if let Some(rule) = rules::classify_compression_recipe(
                &recipe.id,
                &refs,
                &out_id,
                out_count,
                width,
                height,
                denylist,
            ) {
                rules_out.push(rule);
            }
        } else if rtype == "minecraft:crafting_shapeless" {
            let Some(ings) = json.get("ingredients").and_then(|v| v.as_array()) else {
                continue;
            };
            let (gw, gh) = match ings.len() {
                1 => (1, 1),
                4 => (2, 2),
                9 => (3, 3),
                _ => continue,
            };
            let mut items: Vec<Option<String>> = Vec::with_capacity(ings.len());
            let mut valid = true;
            for val in ings {
                let id_opt = val
                    .as_str()
                    .or_else(|| val.get("item").and_then(|i| i.as_str()));
                if let Some(raw) = id_opt {
                    let canonical = if raw.contains(':') {
                        raw.to_owned()
                    } else {
                        format!("minecraft:{raw}")
                    };
                    items.push(Some(canonical));
                } else {
                    valid = false;
                    break;
                }
            }
            if !valid {
                continue;
            }
            let refs: Vec<Option<&str>> = items.iter().map(|s| s.as_deref()).collect();
            if let Some(rule) = rules::classify_compression_recipe(
                &recipe.id,
                &refs,
                &out_id,
                out_count,
                gw,
                gh,
                denylist,
            ) {
                rules_out.push(rule);
            }
        }
    }

    rules_out
}
