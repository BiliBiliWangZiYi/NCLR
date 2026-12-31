//! Runtime MC 1.21.1 (DataVersion 3955) -> Horizon 26.4.1 block entity NBT normalizer.
//!
//! Because `hellish_trials` is `CLEAN_ROOM_ORIGINAL`, its 47 `.nbt` structure templates load unmodified
//! from the player's local jar cache. This module upgrades `hellish_trials`-owned
//! `minecraft:trial_spawner` and `minecraft:vault` block entity payloads in memory at runtime
//! without redistributing any upstream bytes.

use crate::rules;
use mod_api::serde_json::{self, Value};
use mod_api::{Compound, Tag};
use std::collections::BTreeMap;

/// Counts of in-memory NBT upgrades performed on one block entity compound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NbtUpgradeStats {
    pub attributes_renamed: usize,
    pub equipment_migrated: usize,
    pub drop_chances_migrated: usize,
    pub enchantments_flattened: usize,
    pub components_upgraded: usize,
    pub custom_names_converted: usize,
    pub canonical_key_repaired: usize,
}

impl NbtUpgradeStats {
    /// True if any field in the block entity compound was modified.
    pub fn changed(&self) -> bool {
        self.attributes_renamed > 0
            || self.equipment_migrated > 0
            || self.drop_chances_migrated > 0
            || self.enchantments_flattened > 0
            || self.components_upgraded > 0
            || self.custom_names_converted > 0
            || self.canonical_key_repaired > 0
    }
}

/// Infer the compound key type (`JavaString`) without importing `horizon_core` directly.
fn key_of<K: for<'a> From<&'a str>>(_: &BTreeMap<K, Tag>, k: &str) -> K {
    K::from(k)
}

fn c_get<'a>(c: &'a Compound, k: &str) -> Option<&'a Tag> {
    let key = key_of(c, k);
    c.get(&key)
}

fn c_get_mut<'a>(c: &'a mut Compound, k: &str) -> Option<&'a mut Tag> {
    let key = key_of(c, k);
    c.get_mut(&key)
}

fn c_remove(c: &mut Compound, k: &str) -> Option<Tag> {
    let key = key_of(c, k);
    c.remove(&key)
}

fn c_insert(c: &mut Compound, k: &str, v: Tag) {
    let key = key_of(c, k);
    c.insert(key, v);
}

fn c_contains(c: &Compound, k: &str) -> bool {
    let key = key_of(c, k);
    c.contains_key(&key)
}

fn tag_to_string(tag: &Tag) -> Option<String> {
    match tag {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

fn tag_to_f64(tag: &Tag) -> Option<f64> {
    match tag {
        Tag::Double(bits) => Some(f64::from_bits(*bits)),
        Tag::Float(bits) => Some(f64::from(f32::from_bits(*bits))),
        Tag::Byte(v) => Some(f64::from(*v)),
        Tag::Short(v) => Some(f64::from(*v)),
        Tag::Int(v) => Some(f64::from(*v)),
        Tag::Long(v) => Some(*v as f64),
        _ => None,
    }
}

fn new_compound(entries: impl IntoIterator<Item = (&'static str, Tag)>) -> Compound {
    let mut c = Compound::new();
    for (k, v) in entries {
        c_insert(&mut c, k, v);
    }
    c
}

/// Return true if a `minecraft:trial_spawner` compound belongs to `hellish_trials`.
pub fn is_hellish_trials_spawner(data: &Compound) -> bool {
    for cfg_key in ["normal_config", "ominous_config"] {
        if let Some(Tag::Compound(cfg)) = c_get(data, cfg_key)
            && let Some(Tag::List(list)) = c_get(cfg, "loot_tables_to_eject")
        {
            for entry in list {
                if let Tag::Compound(entry_c) = entry
                    && let Some(id) = c_get(entry_c, "data").and_then(tag_to_string)
                    && rules::is_hellish_trials_loot_table(&id)
                {
                    return true;
                }
            }
        }
    }
    false
}

/// Return the vault's `config.loot_table` string if present.
pub fn vault_loot_table(data: &Compound) -> Option<String> {
    let Tag::Compound(cfg) = c_get(data, "config")? else {
        return None;
    };
    c_get(cfg, "loot_table").and_then(tag_to_string)
}

/// Return true if a `minecraft:vault` compound belongs to `hellish_trials`.
pub fn is_hellish_trials_vault(data: &Compound) -> bool {
    vault_loot_table(data)
        .as_deref()
        .is_some_and(rules::is_hellish_trials_loot_table)
}

/// Extract any legacy `minecraft:generic.*` attribute base values matching `mob_id` from a
/// `hellish_trials` trial spawner compound so `finalize_spawn` can apply them directly.
pub fn extract_legacy_attributes(
    data: &Compound,
    ominous: bool,
    mob_id: &str,
) -> Vec<(&'static str, f64)> {
    let mut out = Vec::new();
    let cfg_key = if ominous { "ominous_config" } else { "normal_config" };
    let Some(Tag::Compound(cfg)) = c_get(data, cfg_key) else {
        return out;
    };
    let Some(Tag::List(potentials)) = c_get(cfg, "spawn_potentials") else {
        return out;
    };
    for pot in potentials {
        let Tag::Compound(pot_c) = pot else { continue };
        let Some(Tag::Compound(d)) = c_get(pot_c, "data") else { continue };
        let Some(Tag::Compound(entity)) = c_get(d, "entity") else { continue };
        if c_get(entity, "id").and_then(tag_to_string).as_deref() != Some(mob_id) {
            continue;
        }
        if let Some(Tag::List(attrs)) = c_get(entity, "attributes") {
            for attr in attrs {
                let Tag::Compound(attr_c) = attr else { continue };
                let Some(raw_id) = c_get(attr_c, "id").and_then(tag_to_string) else { continue };
                let Some(base) = c_get(attr_c, "base").and_then(tag_to_f64) else { continue };
                if let Some(modern) = rules::legacy_attribute_to_modern(&raw_id)
                    && base.is_finite()
                {
                    out.push((modern, base));
                }
            }
        }
        break;
    }
    out
}

/// Upgrade a `hellish_trials` `minecraft:trial_spawner` block entity payload in place.
/// Leaves non-`hellish_trials` spawners completely untouched. Idempotent.
pub fn upgrade_trial_spawner_nbt(data: &mut Compound) -> NbtUpgradeStats {
    let mut stats = NbtUpgradeStats::default();
    if !is_hellish_trials_spawner(data) {
        return stats;
    }
    for cfg_key in ["normal_config", "ominous_config"] {
        if let Some(Tag::Compound(cfg)) = c_get_mut(data, cfg_key) {
            if let Some(Tag::List(potentials)) = c_get_mut(cfg, "spawn_potentials") {
                for pot in potentials {
                    if let Tag::Compound(pot_c) = pot
                        && let Some(Tag::Compound(d)) = c_get_mut(pot_c, "data")
                        && let Some(Tag::Compound(entity)) = c_get_mut(d, "entity")
                    {
                        upgrade_entity_nbt(entity, &mut stats);
                    }
                }
            }
        }
    }
    if let Some(Tag::Compound(sd)) = c_get_mut(data, "spawn_data")
        && let Some(Tag::Compound(entity)) = c_get_mut(sd, "entity")
    {
        upgrade_entity_nbt(entity, &mut stats);
    }
    stats
}

fn upgrade_entity_nbt(entity: &mut Compound, stats: &mut NbtUpgradeStats) {
    // 1. Rename minecraft:generic.* attributes to 26.4.1 unprefixed IDs.
    if let Some(Tag::List(attrs)) = c_get_mut(entity, "attributes") {
        for attr in attrs {
            if let Tag::Compound(attr_c) = attr
                && let Some(raw_id) = c_get(attr_c, "id").and_then(tag_to_string)
                && let Some(modern) = rules::legacy_attribute_to_modern(&raw_id)
            {
                c_insert(attr_c, "id", Tag::String(modern.into()));
                stats.attributes_renamed += 1;
            }
        }
    }

    // 2. Migrate HandItems / ArmorItems -> equipment compound.
    let hand_items = c_remove(entity, "HandItems");
    let armor_items = c_remove(entity, "ArmorItems");
    if hand_items.is_some() || armor_items.is_some() {
        let mut equipment = match c_remove(entity, "equipment") {
            Some(Tag::Compound(existing)) => existing,
            _ => Compound::new(),
        };
        if let Some(Tag::List(hands)) = hand_items {
            for (slot, item) in ["mainhand", "offhand"].into_iter().zip(hands) {
                if let Tag::Compound(mut item_c) = item
                    && !item_c.is_empty()
                {
                    upgrade_item_stack_nbt(&mut item_c, stats);
                    c_insert(&mut equipment, slot, Tag::Compound(item_c));
                }
            }
        }
        if let Some(Tag::List(armor)) = armor_items {
            for (slot, item) in ["feet", "legs", "chest", "head"].into_iter().zip(armor) {
                if let Tag::Compound(mut item_c) = item
                    && !item_c.is_empty()
                {
                    upgrade_item_stack_nbt(&mut item_c, stats);
                    c_insert(&mut equipment, slot, Tag::Compound(item_c));
                }
            }
        }
        if !equipment.is_empty() {
            c_insert(entity, "equipment", Tag::Compound(equipment));
        }
        stats.equipment_migrated += 1;
    } else if let Some(Tag::Compound(equipment)) = c_get_mut(entity, "equipment") {
        // Already migrated container — still normalize nested item components if needed.
        for item in equipment.values_mut() {
            if let Tag::Compound(item_c) = item {
                upgrade_item_stack_nbt(item_c, stats);
            }
        }
    }

    // 3. Migrate HandDropChances / ArmorDropChances -> drop_chances compound.
    let hand_drops = c_remove(entity, "HandDropChances");
    let armor_drops = c_remove(entity, "ArmorDropChances");
    if hand_drops.is_some() || armor_drops.is_some() {
        let mut drop_chances = match c_remove(entity, "drop_chances") {
            Some(Tag::Compound(existing)) => existing,
            _ => Compound::new(),
        };
        if let Some(Tag::List(hands)) = hand_drops {
            for (slot, val) in ["mainhand", "offhand"].into_iter().zip(hands) {
                if matches!(val, Tag::Float(_) | Tag::Double(_)) {
                    c_insert(&mut drop_chances, slot, val);
                }
            }
        }
        if let Some(Tag::List(armor)) = armor_drops {
            for (slot, val) in ["feet", "legs", "chest", "head"].into_iter().zip(armor) {
                if matches!(val, Tag::Float(_) | Tag::Double(_)) {
                    c_insert(&mut drop_chances, slot, val);
                }
            }
        }
        if !drop_chances.is_empty() {
            c_insert(entity, "drop_chances", Tag::Compound(drop_chances));
        }
        stats.drop_chances_migrated += 1;
    }
}

/// Upgrade a `hellish_trials` `minecraft:vault` block entity payload in place.
/// Leaves non-`hellish_trials` vaults completely untouched. Idempotent.
pub fn upgrade_vault_nbt(data: &mut Compound) -> NbtUpgradeStats {
    let mut stats = NbtUpgradeStats::default();
    let Some(loot_table) = vault_loot_table(data) else {
        return stats;
    };
    if !rules::is_hellish_trials_loot_table(&loot_table) {
        return stats;
    }
    let canonical = rules::vault_profile_for_loot_table(&loot_table);
    let Some(Tag::Compound(cfg)) = c_get_mut(data, "config") else {
        return stats;
    };

    if let Some(Tag::Compound(key_item)) = c_get_mut(cfg, "key_item") {
        upgrade_item_stack_nbt(key_item, &mut stats);
    }

    // If Horizon dropped 1.21.1 components while loading the vault template, repair the
    // canonical Nether Trial Key / Ominous Key metadata from `rules::VAULT_PROFILES`.
    if let Some(profile) = canonical {
        let needs_repair = match c_get(cfg, "key_item") {
            Some(Tag::Compound(key_item)) => {
                match c_get(key_item, "components") {
                    Some(Tag::Compound(comps)) => {
                        !c_contains(comps, "minecraft:damage_resistant")
                            || !matches!(c_get(comps, "minecraft:custom_name"), Some(Tag::Compound(_)))
                    }
                    _ => true,
                }
            }
            _ => true,
        };
        if needs_repair {
            let key_item = build_canonical_vault_key(profile);
            c_insert(cfg, "key_item", Tag::Compound(key_item));
            stats.canonical_key_repaired += 1;
        }
    }

    stats
}

/// Build the 26.4.1 `config.key_item` compound for a canonical [`rules::VaultProfile`].
pub fn build_canonical_vault_key(profile: &rules::VaultProfile) -> Compound {
    let custom_name = new_compound([
        ("text", Tag::String(profile.key_name.into())),
        ("color", Tag::String(profile.key_color.into())),
        ("bold", Tag::Byte(1)),
        ("italic", Tag::Byte(0)),
    ]);
    let dmg_res = new_compound([("types", Tag::String("#minecraft:is_fire".into()))]);
    let comps = new_compound([
        ("minecraft:damage_resistant", Tag::Compound(dmg_res)),
        ("minecraft:custom_name", Tag::Compound(custom_name)),
    ]);
    new_compound([
        ("id", Tag::String(profile.key_item.into())),
        ("count", Tag::Int(1)),
        ("components", Tag::Compound(comps)),
    ])
}

/// Upgrade 1.21.1 item stack components inside an NBT compound (`{ id, count, components }`).
pub fn upgrade_item_stack_nbt(item: &mut Compound, stats: &mut NbtUpgradeStats) {
    let Some(Tag::Compound(comps)) = c_get_mut(item, "components") else {
        return;
    };

    // 1. Flatten minecraft:enchantments: { levels: { ... } } -> { ... }.
    if let Some(Tag::Compound(ench)) = c_get_mut(comps, "minecraft:enchantments")
        && let Some(Tag::Compound(levels)) = c_remove(ench, "levels")
    {
        for (k, v) in levels {
            ench.insert(k, v);
        }
        stats.enchantments_flattened += 1;
    }

    // 2. Replace minecraft:fire_resistant: {} -> minecraft:damage_resistant: { types: "#minecraft:is_fire" }.
    if c_remove(comps, "minecraft:fire_resistant").is_some() {
        let dmg_res = new_compound([("types", Tag::String("#minecraft:is_fire".into()))]);
        c_insert(comps, "minecraft:damage_resistant", Tag::Compound(dmg_res));
        stats.components_upgraded += 1;
    }

    // 3. Convert JSON-string minecraft:custom_name -> 26.4.1 text component compound.
    if let Some(Tag::String(raw)) = c_get(comps, "minecraft:custom_name") {
        let json_str = raw.to_string_lossy();
        if let Some(converted) = json_text_to_nbt_compound(&json_str) {
            c_insert(comps, "minecraft:custom_name", Tag::Compound(converted));
            stats.custom_names_converted += 1;
        }
    }
}

/// Convert a 1.21.1 JSON text component string into a 26.4.1 NBT compound.
pub fn json_text_to_nbt_compound(raw_json: &str) -> Option<Compound> {
    let val: Value = serde_json::from_str(raw_json).ok()?;
    match val {
        Value::Object(_) => json_value_to_tag(&val).and_then(|t| match t {
            Tag::Compound(c) => Some(c),
            _ => None,
        }),
        Value::Array(mut arr) if arr.len() == 1 => {
            let first = arr.pop()?;
            json_value_to_tag(&first).and_then(|t| match t {
                Tag::Compound(c) => Some(c),
                _ => None,
            })
        }
        Value::Array(arr) if !arr.is_empty() => {
            let extra: Vec<Tag> = arr.iter().filter_map(json_value_to_tag).collect();
            Some(new_compound([
                ("text", Tag::String("".into())),
                ("extra", Tag::List(extra)),
            ]))
        }
        Value::String(s) => Some(new_compound([("text", Tag::String(s.as_str().into()))])),
        _ => None,
    }
}

fn json_value_to_tag(val: &Value) -> Option<Tag> {
    match val {
        Value::Bool(b) => Some(Tag::Byte(i8::from(*b))),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                if let Ok(i32v) = i32::try_from(i) {
                    Some(Tag::Int(i32v))
                } else {
                    Some(Tag::Long(i))
                }
            } else {
                n.as_f64().map(|f| Tag::Double(f.to_bits()))
            }
        }
        Value::String(s) => Some(Tag::String(s.as_str().into())),
        Value::Array(arr) => Some(Tag::List(arr.iter().filter_map(json_value_to_tag).collect())),
        Value::Object(map) => {
            let mut c = Compound::new();
            for (k, v) in map {
                if let Some(t) = json_value_to_tag(v) {
                    c_insert(&mut c, k.as_str(), t);
                }
            }
            Some(Tag::Compound(c))
        }
        Value::Null => None,
    }
}
