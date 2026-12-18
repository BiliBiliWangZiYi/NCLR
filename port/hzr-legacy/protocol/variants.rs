//! 1.7–1.12 put several item variants in a signed short rather than
//! the item registry. Never use this short as a generic four-bit index.
use super::super::v1_20_2_ids::OLD_ITEM_NAMES;
use super::*;

fn find_item(key: &str) -> Option<i32> {
    number(OLD_ITEM_NAMES, key)
}

fn compound(t: &mut Tag) -> Result<&mut horizon_core::nbt::Compound> {
    if *t == Tag::End {
        *t = Tag::Compound(Default::default());
    }
    let Tag::Compound(data) = t else {
        return Err(fail("expected item compound"));
    };
    Ok(data)
}

fn legacy_potion(damage: i16) -> String {
    let kind = match damage & 15 {
        1 => "regeneration",
        2 => "swiftness",
        3 => "fire_resistance",
        4 => "poison",
        5 => "healing",
        6 => "night_vision",
        8 => "weakness",
        9 => "strength",
        10 => "slowness",
        11 => "leaping",
        12 => "harming",
        13 => "water_breathing",
        14 => "invisibility",
        _ => match damage & 0x7f {
            16 => "awkward",
            32 => "thick",
            64 => "mundane",
            _ => "water",
        },
    };
    let prefix = if damage & 32 != 0 && matches!(damage & 15, 1 | 2 | 4 | 5 | 9 | 11 | 12) {
        "strong_"
    } else if damage & 64 != 0
        && matches!(damage & 15, 1 | 2 | 3 | 4 | 6 | 8 | 9 | 10 | 11 | 13 | 14)
    {
        "long_"
    } else {
        ""
    };
    format!("minecraft:{prefix}{kind}")
}

fn potion_id(value: &str, splash: bool) -> Option<i16> {
    let raw = value.strip_prefix("minecraft:").unwrap_or(value);
    let (modifier, kind) = if let Some(s) = raw.strip_prefix("strong_") {
        (32, s)
    } else if let Some(s) = raw.strip_prefix("long_") {
        (64, s)
    } else {
        (0, raw)
    };
    let id = match kind {
        "water" => 0,
        "awkward" => 16,
        "thick" => 32,
        "mundane" => 64,
        "regeneration" => 1,
        "swiftness" => 2,
        "fire_resistance" => 3,
        "poison" => 4,
        "healing" => 5,
        "night_vision" => 6,
        "weakness" => 8,
        "strength" => 9,
        "slowness" => 10,
        "leaping" => 11,
        "harming" => 12,
        "water_breathing" => 13,
        "invisibility" => 14,
        _ => return None,
    };
    let bits = if splash {
        0x4000
    } else if (1..16).contains(&id) {
        0x2000
    } else {
        0
    };
    let damage = id | modifier | bits;
    (legacy_potion(damage) == format!("minecraft:{raw}")).then_some(damage)
}

pub(super) fn enchantments(tag: &mut Tag, up: bool) {
    let Tag::Compound(data) = tag else { return };
    let (from, to) = if up {
        ("ench", "Enchantments")
    } else {
        ("Enchantments", "ench")
    };
    if let Some(value) = data.remove(&from.into()) {
        data.insert(to.into(), value);
    }
    for key in [to, "StoredEnchantments"] {
        let Some(Tag::List(enchants)) = data.get_mut(&key.into()) else {
            continue;
        };
        for e in enchants {
            if let Some(id) = e.get_mut("id") {
                if up {
                    let n = match id {
                        Tag::Short(n) => i32::from(*n),
                        Tag::Int(n) => *n,
                        _ => continue,
                    };
                    if let Some(&(_, key)) = tables::ENCHANTMENTS.iter().find(|&&(i, _)| i == n) {
                        *id = Tag::String(key.into());
                    }
                } else if let Tag::String(name) = id {
                    let key = name.to_string_lossy();
                    if let Some(&(i, _)) = tables::ENCHANTMENTS.iter().find(|&&(_, s)| s == key) {
                        *id = Tag::Short(i as i16);
                    }
                }
            }
        }
    }
}

pub(super) fn item(p: i32, id: i32, damage: i16, tag: &mut Tag) -> Result<Option<i32>> {
    if id == 373 && p < 107 {
        compound(tag)?.insert(
            "Potion".into(),
            Tag::String(legacy_potion(damage).as_str().into()),
        );
        return Ok(find_item(if damage & 0x4000 != 0 {
            "minecraft:splash_potion"
        } else {
            "minecraft:potion"
        }));
    }
    if id != 383 {
        return Ok(None);
    }
    let named = match tag.get("EntityTag").and_then(|v| v.get("id")) {
        Some(Tag::String(key)) => Some(key.to_string_lossy()),
        _ => None,
    };
    let by_name = named.as_ref().and_then(|key| {
        let name = key.strip_prefix("minecraft:").unwrap_or(key);
        tables::SPAWN_EGGS
            .iter()
            .find(|&&(_, old, new, _)| !name.is_empty() && (old == name || new == name))
    });
    let by_number = || {
        tables::SPAWN_EGGS
            .iter()
            .find(|&&(n, old, _, _)| n == i32::from(damage) && !old.is_empty())
    };
    let Some(&(_, _, _, mapped)) = by_name.or_else(|| (p < 107).then(by_number).flatten()) else {
        return Ok(None);
    };
    // Keep modifiers such as a custom name, not the obsolete type spelling.
    if let Some(Tag::Compound(entity)) = tag.get_mut("EntityTag") {
        entity.remove(&"id".into());
        if entity.is_empty() {
            compound(tag)?.remove(&"EntityTag".into());
        }
    }
    Ok(Some(mapped))
}

pub(super) fn original(p: i32, item: i32, tag: &mut Tag) -> Result<Option<(i32, i16)>> {
    let Some(&name) = OLD_ITEM_NAMES.get(item as usize) else {
        return Ok(None);
    };
    if p < 107 && matches!(name, "minecraft:potion" | "minecraft:splash_potion") {
        let data = compound(tag)?;
        let key = match data.remove(&"Potion".into()) {
            Some(Tag::String(v)) => v.to_string_lossy(),
            _ => "minecraft:water".into(),
        };
        return Ok(potion_id(&key, name == "minecraft:splash_potion").map(|value| (373, value)));
    }
    if !name.ends_with("_spawn_egg") {
        return Ok(None);
    }
    let Some(&(entity, old, key, _)) = tables::SPAWN_EGGS.iter().find(|&&(_, _, _, m)| item == m)
    else {
        return Ok(None);
    };
    if p < 315 && old.is_empty() {
        return Ok(None);
    }
    if p < 107 {
        return Ok(Some((383, entity as i16)));
    }
    let entity = compound(tag)?.entry("EntityTag".into()).or_insert(Tag::End);
    let key = if p < 315 {
        old.to_owned()
    } else {
        format!("minecraft:{key}")
    };
    compound(entity)?.insert("id".into(), Tag::String(key.as_str().into()));
    Ok(Some((383, 0)))
}
