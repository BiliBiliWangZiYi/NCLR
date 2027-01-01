// Converts between the game's block entity and item types and the domain crate's mirrors.

use crate::{Entity, Game, Stack};
use mod_api::{Compound, ItemStack, Tag};
use std::collections::HashMap;

fn text(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

/// Scalar tags as text; lists and compounds stay with the engine's entity.
fn scalar(tag: &Tag) -> Option<String> {
    Some(match tag {
        Tag::String(s) => text(&s.0),
        Tag::Byte(v) => v.to_string(),
        Tag::Short(v) => v.to_string(),
        Tag::Int(v) => v.to_string(),
        Tag::Long(v) => v.to_string(),
        _ => return None,
    })
}

/// `value` in the type `old` had, so a number stays a number.
fn retag(old: Option<&Tag>, value: &str) -> Tag {
    let typed = match old {
        Some(Tag::Byte(_)) => value.parse().ok().map(Tag::Byte),
        Some(Tag::Short(_)) => value.parse().ok().map(Tag::Short),
        Some(Tag::Int(_)) => value.parse().ok().map(Tag::Int),
        Some(Tag::Long(_)) => value.parse().ok().map(Tag::Long),
        _ => None,
    };
    typed.unwrap_or_else(|| Tag::String(value.into()))
}

pub fn stack(s: &Stack) -> rekkit_core::inventory::ItemStack {
    let mut out = rekkit_core::inventory::ItemStack::new(s.item.clone(), s.count);
    out.damage = s.damage.min(u16::MAX as u32) as u16;
    out.extra = s.extra.clone();
    out
}

pub fn engine_stack(s: &rekkit_core::inventory::ItemStack) -> Stack {
    Stack {
        item: s.item_id.to_string(),
        count: s.count,
        damage: u32::from(s.damage),
        extra: s.extra.clone(),
    }
}

pub fn nbt(map: &Compound) -> HashMap<String, String> {
    map.iter()
        .filter_map(|(k, v)| Some((text(&k.0), scalar(v)?)))
        .collect()
}

pub fn entity(game: &Game, e: &Entity) -> rekkit_core::hooks::ModBlockEntity {
    rekkit_core::hooks::ModBlockEntity {
        id: e.id().to_string(),
        nbt: nbt(&e.nbt),
        items: e
            .items
            .iter()
            .map(|s| s.as_ref().map(|s| stack(&game.stack(s))))
            .collect(),
        data: e.data.clone(),
    }
}

/// Writes what changed between `before` and `after` into a saved compound.
pub fn write(
    before: &HashMap<String, String>,
    after: &HashMap<String, String>,
    nbt: &mut Compound,
) {
    for (k, v) in after {
        if before.get(k) != Some(v) {
            let tag = retag(nbt.get(&k.as_str().into()), v);
            nbt.insert(k.as_str().into(), tag);
        }
    }
    for k in before.keys().filter(|k| !after.contains_key(*k)) {
        nbt.remove(&k.as_str().into());
    }
}

/// Writes what changed between `before` and `after` onto the engine's entity.
pub fn store(
    game: &Game,
    before: &rekkit_core::hooks::ModBlockEntity,
    after: &rekkit_core::hooks::ModBlockEntity,
    e: &mut Entity,
) {
    write(&before.nbt, &after.nbt, &mut e.nbt);
    if before.data != after.data {
        e.data = after.data.clone();
    }
    if before.items != after.items {
        // The engine keeps as many slots as the block's container has.
        for i in 0..e.items.len() {
            let new = after.items.get(i).and_then(Option::as_ref);
            if before.items.get(i).and_then(Option::as_ref) == new {
                continue;
            }
            let new = new.filter(|s| s.count > 0).map(engine_stack);
            e.items[i] = new.and_then(|s| game.engine(&s));
        }
    }
}

/// The block entity at `pos`.
pub fn copy(game: &mut Game, pos: [i32; 3]) -> Option<rekkit_core::hooks::ModBlockEntity> {
    let nbt = game.native_with_mod_block_entity(pos, |e| nbt(&e.nbt))?;
    let items = game.item_slots(pos);
    Some(rekkit_core::hooks::ModBlockEntity {
        id: game.native_block(pos),
        nbt,
        items: items
            .iter()
            .map(|s| s.as_ref().map(|s| stack(&game.stack(s))))
            .collect(),
        data: Vec::new(),
    })
}

/// Writes what changed since `copy` back to `pos`.
pub fn save(
    game: &mut Game,
    pos: [i32; 3],
    before: &rekkit_core::hooks::ModBlockEntity,
    after: &rekkit_core::hooks::ModBlockEntity,
) {
    game.native_with_mod_block_entity(pos, |e| write(&before.nbt, &after.nbt, &mut e.nbt));
    for (i, (old, new)) in before.items.iter().zip(&after.items).enumerate() {
        if old != new {
            let new = new.as_ref().filter(|s| s.count > 0).map(engine_stack);
            let new = new.and_then(|s| game.engine(&s));
            game.set_item_slot(pos, i as u32, new);
        }
    }
}

/// `custom_data` of a stack whose components are kept as text.
pub fn custom_data_text(extra: Option<&str>) -> HashMap<String, String> {
    let patch = extra.and_then(crate::component_text::read);
    match patch
        .as_ref()
        .and_then(|p| p.get(&"minecraft:custom_data".into()))
    {
        Some(Tag::Compound(data)) => nbt(data),
        _ => HashMap::new(),
    }
}

/// The text entries of a stack's `minecraft:custom_data`.
pub fn custom_data(s: &ItemStack) -> HashMap<String, String> {
    let patch = s.components().map(|c| c.as_nbt());
    match patch.and_then(|p| p.get(&"minecraft:custom_data".into())) {
        Some(Tag::Compound(data)) => nbt(data),
        _ => HashMap::new(),
    }
}

/// Takes one entry out of a stack's `minecraft:custom_data`: `set_custom_data` only adds and replaces.
pub fn remove_custom_data(s: &mut ItemStack, entry: &str) {
    let key = "minecraft:custom_data".into();
    let Some(mut patch) = s.components().map(|c| c.as_nbt().clone()) else {
        return;
    };
    let Some(Tag::Compound(mut data)) = patch.get(&key).cloned() else {
        return;
    };
    data.remove(&entry.into());
    if data.is_empty() {
        patch.remove(&key);
    } else {
        patch.insert(key, Tag::Compound(data));
    }
    if let Err(error) = s.set_components(patch) {
        log::error!("{entry} could not be taken off an item: {error:?}");
    }
}

/// Sets entries of a stack's `minecraft:custom_data`, keeping what else is there, and names the
/// stack when `name` is given.
pub fn set_custom_data(s: &mut ItemStack, entries: &HashMap<String, String>, name: Option<&str>) {
    let patch = s.components().map(|c| c.as_nbt());
    let mut data = match patch.and_then(|p| p.get(&"minecraft:custom_data".into())) {
        Some(Tag::Compound(data)) => data.clone(),
        _ => Compound::default(),
    };
    for (k, v) in entries {
        data.insert(k.as_str().into(), Tag::String(v.as_str().into()));
    }
    let mut patch = Compound::default();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    if let Some(name) = name.filter(|n| !n.is_empty()) {
        patch.insert("minecraft:custom_name".into(), Tag::String(name.into()));
    }
    if let Err(error) = s.apply_components(&patch) {
        log::error!("a disk's contents could not be written: {error:?}");
    }
}
