//! Runtime MC 1.21.1 -> Horizon 26.4.1 loot table JSON normalizer.
//!
//! Because `hellish_trials` is `CLEAN_ROOM_ORIGINAL`, its loot tables load unmodified from the
//! player's local jar cache. This module upgrades `hellish_trials:*` loot table JSON in
//! memory during Horizon's `loot_table_load` hook without redistributing any upstream bytes.

use crate::rules;
use mod_api::serde_json::{Map, Value, json};

/// Counts of upgrades performed on one loot table JSON tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LootUpgradeStats {
    pub entry_types_qualified: usize,
    pub functions_converted: usize,
    pub conditions_converted: usize,
    pub components_upgraded: usize,
    pub empty_arrays_removed: usize,
    pub providers_typed: usize,
    pub names_normalized: usize,
}

impl LootUpgradeStats {
    /// True if any transformation modified the table.
    pub fn changed(&self) -> bool {
        self.entry_types_qualified > 0
            || self.functions_converted > 0
            || self.conditions_converted > 0
            || self.components_upgraded > 0
            || self.empty_arrays_removed > 0
            || self.providers_typed > 0
            || self.names_normalized > 0
    }
}

/// Upgrade a single MC 1.21.1 loot table JSON document to Horizon 26.4.1's codec shape.
pub fn upgrade_loot_table(table: &mut Value) -> LootUpgradeStats {
    let mut stats = LootUpgradeStats::default();
    let Some(obj) = table.as_object_mut() else {
        return stats;
    };
    obj.remove("neoforge:conditions");
    convert_conditions_field(obj, &mut stats);
    convert_functions_field(obj, &mut stats);
    if let Some(Value::Array(pools)) = obj.get_mut("pools") {
        for pool in pools {
            upgrade_pool(pool, &mut stats);
        }
    }
    stats
}

fn upgrade_pool(pool: &mut Value, stats: &mut LootUpgradeStats) {
    let Some(obj) = pool.as_object_mut() else {
        return;
    };
    obj.remove("neoforge:conditions");
    ensure_uniform_provider(obj.get_mut("rolls"), stats);
    ensure_uniform_provider(obj.get_mut("bonus_rolls"), stats);
    convert_conditions_field(obj, stats);
    convert_functions_field(obj, stats);
    if let Some(Value::Array(entries)) = obj.get_mut("entries") {
        for entry in entries {
            upgrade_entry(entry, stats);
        }
    }
}

fn ensure_uniform_provider(val: Option<&mut Value>, stats: &mut LootUpgradeStats) {
    let Some(Value::Object(map)) = val else {
        return;
    };
    if !map.contains_key("type") && map.contains_key("min") && map.contains_key("max") {
        map.insert("type".to_owned(), Value::String("minecraft:uniform".to_owned()));
        stats.providers_typed += 1;
    }
}

fn upgrade_entry(entry: &mut Value, stats: &mut LootUpgradeStats) {
    let Some(obj) = entry.as_object_mut() else {
        return;
    };
    obj.remove("neoforge:conditions");
    if let Some(Value::String(t)) = obj.get("type")
        && !t.contains(':')
    {
        let q = rules::qualify_mc_id(t);
        obj.insert("type".to_owned(), Value::String(q));
        stats.entry_types_qualified += 1;
    }
    convert_conditions_field(obj, stats);
    convert_functions_field(obj, stats);
    if let Some(Value::Array(children)) = obj.get_mut("children") {
        for child in children {
            upgrade_entry(child, stats);
        }
    }
}

fn convert_conditions_field(obj: &mut Map<String, Value>, stats: &mut LootUpgradeStats) {
    if let Some(mut cond) = obj.remove("condition") {
        normalize_condition(&mut cond, stats);
        obj.insert("condition".to_owned(), cond);
    }
    let Some(conds_val) = obj.remove("conditions") else {
        return;
    };
    match conds_val {
        Value::Array(mut arr) => {
            if arr.is_empty() {
                stats.empty_arrays_removed += 1;
                return;
            }
            for item in &mut arr {
                normalize_condition(item, stats);
            }
            let collapsed = if arr.len() == 1 {
                arr.pop().unwrap_or(Value::Null)
            } else {
                json!({
                    "type": "minecraft:all_of",
                    "terms": arr,
                })
            };
            stats.conditions_converted += 1;
            obj.insert("condition".to_owned(), collapsed);
        }
        mut other => {
            normalize_condition(&mut other, stats);
            stats.conditions_converted += 1;
            obj.insert("condition".to_owned(), other);
        }
    }
}

fn normalize_condition(cond: &mut Value, stats: &mut LootUpgradeStats) {
    let Some(obj) = cond.as_object_mut() else {
        return;
    };
    obj.remove("neoforge:conditions");
    if let Some(Value::String(name)) = obj.remove("condition") {
        obj.insert("type".to_owned(), Value::String(rules::qualify_mc_id(&name)));
        stats.conditions_converted += 1;
    } else if let Some(Value::String(name)) = obj.get("type")
        && !name.contains(':')
    {
        let q = rules::qualify_mc_id(name);
        obj.insert("type".to_owned(), Value::String(q));
        stats.conditions_converted += 1;
    }
    if obj.get("type").and_then(Value::as_str) == Some("minecraft:block_state_property") {
        obj.insert("type".to_owned(), Value::String("minecraft:match_block".to_owned()));
        if let Some(block) = obj.remove("block") {
            obj.insert("blocks".to_owned(), block);
        }
        if let Some(props) = obj.remove("properties") {
            obj.insert("state".to_owned(), props);
        }
        stats.conditions_converted += 1;
    }
    if let Some(Value::Array(terms)) = obj.get_mut("terms") {
        for term in terms {
            normalize_condition(term, stats);
        }
    }
    if let Some(term) = obj.get_mut("term") {
        normalize_condition(term, stats);
    }
}

fn convert_functions_field(obj: &mut Map<String, Value>, stats: &mut LootUpgradeStats) {
    if let Some(existing) = obj.get_mut("modifier") {
        match existing {
            Value::Array(arr) => {
                for f in arr {
                    normalize_modifier(f, stats);
                }
            }
            single => normalize_modifier(single, stats),
        }
    }
    let Some(funcs_val) = obj.remove("functions") else {
        return;
    };
    match funcs_val {
        Value::Array(mut arr) => {
            if arr.is_empty() {
                stats.empty_arrays_removed += 1;
                return;
            }
            for f in &mut arr {
                normalize_modifier(f, stats);
                stats.functions_converted += 1;
            }
            match obj.get_mut("modifier") {
                Some(Value::Array(existing)) => existing.extend(arr),
                Some(_) => {
                    if let Some(prev) = obj.remove("modifier") {
                        let mut merged = Vec::with_capacity(arr.len() + 1);
                        merged.push(prev);
                        merged.extend(arr);
                        obj.insert("modifier".to_owned(), Value::Array(merged));
                    }
                }
                None => {
                    obj.insert("modifier".to_owned(), Value::Array(arr));
                }
            }
        }
        mut single => {
            normalize_modifier(&mut single, stats);
            stats.functions_converted += 1;
            obj.insert("modifier".to_owned(), single);
        }
    }
}

fn normalize_modifier(modifier: &mut Value, stats: &mut LootUpgradeStats) {
    let Some(obj) = modifier.as_object_mut() else {
        return;
    };
    obj.remove("neoforge:conditions");
    if let Some(Value::String(name)) = obj.remove("function") {
        obj.insert("type".to_owned(), Value::String(rules::qualify_mc_id(&name)));
    } else if let Some(Value::String(name)) = obj.get("type")
        && !name.contains(':')
    {
        let q = rules::qualify_mc_id(name);
        obj.insert("type".to_owned(), Value::String(q));
    }
    convert_conditions_field(obj, stats);

    let kind = obj.get("type").and_then(Value::as_str).unwrap_or("");
    if kind == "minecraft:set_count" {
        ensure_uniform_provider(obj.get_mut("count"), stats);
    } else if kind == "minecraft:set_damage" {
        ensure_uniform_provider(obj.get_mut("damage"), stats);
    } else if kind == "minecraft:set_name" {
        if let Some(name_val) = obj.get_mut("name") {
            match name_val {
                Value::Array(arr) if arr.len() == 1 => {
                    if let Some(only) = arr.pop() {
                        *name_val = only;
                        stats.names_normalized += 1;
                    }
                }
                Value::Array(arr) if !arr.is_empty() => {
                    let extra = std::mem::take(arr);
                    *name_val = json!({ "text": "", "extra": extra });
                    stats.names_normalized += 1;
                }
                _ => {}
            }
        }
        if !obj.contains_key("target") {
            obj.insert("target".to_owned(), Value::String("custom_name".to_owned()));
            stats.names_normalized += 1;
        }
    } else if kind == "minecraft:set_components"
        && let Some(Value::Object(components)) = obj.get_mut("components")
        && components.remove("minecraft:fire_resistant").is_some()
    {
        components.insert(
            "minecraft:damage_resistant".to_owned(),
            json!({ "types": "#minecraft:is_fire" }),
        );
        stats.components_upgraded += 1;
    }

    if let Some(Value::Array(children)) = obj.get_mut("functions") {
        for child in children {
            normalize_modifier(child, stats);
        }
    }
    if let Some(Value::Array(entries)) = obj.get_mut("entries") {
        for entry in entries {
            upgrade_entry(entry, stats);
        }
    }
}
