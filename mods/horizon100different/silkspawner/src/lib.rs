//! Silk Spawner — pure-trait native Horizon API 0.2 mod (0 mixins, update-proof).
//! - Mine any `minecraft:spawner` with Silk Touch (>= 1) to drop it with its full NBT
//!   (`SpawnData`, `SpawnPotentials`, delays, ranges, counts) via `minecraft:block_entity_data`.
//! - Restores the full NBT on placement via `ItemPart::on_block_placed_by` + `entity.merge_data`,
//!   even in Survival where vanilla strips `block_entity_data` from op-restricted mob spawners!
//! - Automatically names the dropped item after the mob inside (e.g. `Spawner (Zombie)`).
//! - Suppresses XP drop when harvested with Silk Touch (no infinite XP exploit).
//! - Without Silk Touch: 100% vanilla behavior.
//! - Zero mcfunctions, zero `$` macros, zero scoreboards, zero raycasts, zero mixins.
use std::sync::OnceLock;

use mod_api::{
    self, BlockDropsEvent, Compound, Flow, Hooks, ItemDrop, ItemKey, ItemPart, ItemStack,
    LevelHost, OnBlockPlacedByEvent, Registrar, RegistrationContext, ServerHost, Tag,
};

const SPAWNER_BLOCK_ID: &str = "minecraft:spawner";
const SPAWNER_BE_ID: &str = "minecraft:mob_spawner";
const ENCHANTMENTS_KEY: &str = "minecraft:enchantments";
const SILK_TOUCH_ID: &str = "minecraft:silk_touch";
const BLOCK_ENTITY_DATA_KEY: &str = "minecraft:block_entity_data";
const ITEM_NAME_KEY: &str = "minecraft:item_name";
const ITEM_MODEL_KEY: &str = "minecraft:item_model";

const MODEL_MOBS: &[&str] = &[
    "zombie",
    "husk",
    "drowned",
    "skeleton",
    "stray",
    "bogged",
    "wither_skeleton",
    "creeper",
    "spider",
    "cave_spider",
    "blaze",
    "enderman",
    "slime",
    "magma_cube",
    "pig",
    "cow",
    "sheep",
    "piglin",
    "zombified_piglin",
    "vindicator",
    "pillager",
    "witch",
    "breeze",
];

fn has_silk_touch(stack: &ItemStack) -> bool {
    let Some(comps) = stack.components() else {
        return false;
    };
    let nbt = comps.as_nbt();
    let Some(Tag::Compound(ench)) = nbt.get(&ENCHANTMENTS_KEY.into()) else {
        return false;
    };
    // Support both flat `{ "minecraft:silk_touch": 1 }` (1.21.5+/26.x)
    // and nested `{ "levels": { "minecraft:silk_touch": 1 } }` (1.20.5-1.21.4).
    if let Some(level) = tag_as_i32(ench.get(&SILK_TOUCH_ID.into())) {
        return level >= 1;
    }
    if let Some(Tag::Compound(levels)) = ench.get(&"levels".into()) {
        if let Some(level) = tag_as_i32(levels.get(&SILK_TOUCH_ID.into())) {
            return level >= 1;
        }
    }
    false
}

fn tag_as_i32(tag: Option<&Tag>) -> Option<i32> {
    match tag {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Short(v)) => Some(*v as i32),
        Some(Tag::Byte(v)) => Some(*v as i32),
        Some(Tag::Long(v)) => Some(*v as i32),
        _ => None,
    }
}

fn extract_mob_full_id(data: &Compound) -> Option<(String, String)> {
    let Tag::Compound(spawn_data) = data.get(&"SpawnData".into())? else {
        return None;
    };
    let Tag::Compound(entity) = spawn_data.get(&"entity".into())? else {
        return None;
    };
    let Tag::String(id) = entity.get(&"id".into())? else {
        return None;
    };
    let id_str = id.to_string_lossy();
    let (ns, path) = match id_str.split_once(':') {
        Some((n, p)) if !n.is_empty() && !p.is_empty() => (n.to_string(), p.to_string()),
        _ if !id_str.is_empty() => ("minecraft".to_string(), id_str.to_string()),
        _ => return None,
    };
    Some((ns, path))
}

fn pretty_mob_name(data: &Compound) -> Option<String> {
    let (_, raw) = extract_mob_full_id(data)?;
    let words: Vec<String> = raw
        .split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut cs = w.chars();
            match cs.next() {
                Some(first) => first.to_uppercase().collect::<String>() + cs.as_str(),
                None => String::new(),
            }
        })
        .collect();
    Some(words.join(" "))
}

fn spawner_item_model_id(data: &Compound) -> Option<String> {
    let (_, raw) = extract_mob_full_id(data)?;
    if MODEL_MOBS.contains(&raw.as_str()) {
        Some(format!("silkspawner:spawner_{raw}"))
    } else {
        Some("silkspawner:spawner_generic".to_string())
    }
}

fn spawner_item_name_component(data: &Compound) -> Compound {
    let mut name_comp = Compound::new();
    if let Some((ns, path)) = extract_mob_full_id(data) {
        let entity_key = format!("entity.{ns}.{path}");
        let fallback = pretty_mob_name(data).unwrap_or_else(|| path.clone());
        let mut mob_comp = Compound::new();
        mob_comp.insert("translate".into(), Tag::String(entity_key.as_str().into()));
        mob_comp.insert("fallback".into(), Tag::String(fallback.as_str().into()));

        name_comp.insert(
            "translate".into(),
            Tag::String("item.silkspawner.spawner.mob".into()),
        );
        name_comp.insert(
            "fallback".into(),
            Tag::String("Spawner (%s)".into()),
        );
        name_comp.insert("with".into(), Tag::List(vec![Tag::Compound(mob_comp)]));
    } else {
        name_comp.insert(
            "translate".into(),
            Tag::String("item.silkspawner.spawner.empty".into()),
        );
        name_comp.insert("fallback".into(), Tag::String("Spawner".into()));
    }
    name_comp
}

/// Restores `minecraft:block_entity_data` onto a placed spawner in Survival & Creative.
pub struct SpawnerItemPart;

#[mod_api::horizon_part]
impl ItemPart for SpawnerItemPart {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(comps) = event.stack.components() else {
            return;
        };
        let Some(Tag::Compound(mut payload)) = comps
            .as_nbt()
            .get(&BLOCK_ENTITY_DATA_KEY.into())
            .cloned()
        else {
            return;
        };
        payload.insert("id".into(), Tag::String(SPAWNER_BE_ID.into()));
        payload.remove(&"x".into());
        payload.remove(&"y".into());
        payload.remove(&"z".into());
        let dim = host.dimension().to_owned();
        let Some(level) = host
            .levels()
            .list_levels()
            .into_iter()
            .find(|lv| lv.dimension().id(&*host).as_deref() == Some(dim.as_str()))
        else {
            return;
        };
        if let Some(entity) = host.block_entity(level, event.pos) {
            let _ = entity.merge_data(host, payload);
        }
    }
}

#[derive(Default)]
struct SilkSpawnerMod {
    spawner_item: OnceLock<ItemKey>,
}

#[mod_api::horizon_mod]
impl Hooks for SilkSpawnerMod {
    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let item = registrar.item_key(SPAWNER_BLOCK_ID);
        let _ = self.spawner_item.set(item);
        registrar.item_part(item, SpawnerItemPart);
    }

    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        let Some(block) = level.state_block(event.state) else {
            return Flow::Continue;
        };
        if block != SPAWNER_BLOCK_ID {
            return Flow::Continue;
        }
        let Some(tool) = event.tool.as_ref() else {
            return Flow::Continue;
        };
        if !has_silk_touch(tool) {
            return Flow::Continue;
        }
        let Some(&spawner_item) = self.spawner_item.get() else {
            return Flow::Continue;
        };

        // Preserve full spawner NBT cleanly without tying it to old world coordinates.
        let mut payload = event
            .block_entity
            .and_then(|be| level.block_entity_data(be))
            .unwrap_or_default();
        payload.insert("id".into(), Tag::String(SPAWNER_BE_ID.into()));
        payload.remove(&"x".into());
        payload.remove(&"y".into());
        payload.remove(&"z".into());

        let item_name = spawner_item_name_component(&payload);
        let model_id = spawner_item_model_id(&payload);

        let mut patch = Compound::new();
        patch.insert(BLOCK_ENTITY_DATA_KEY.into(), Tag::Compound(payload));
        patch.insert(ITEM_NAME_KEY.into(), Tag::Compound(item_name));
        if let Some(mid) = model_id {
            patch.insert(ITEM_MODEL_KEY.into(), Tag::String(mid.as_str().into()));
        }

        let Some(mut stack) = ItemStack::new(spawner_item, 1) else {
            return Flow::Continue;
        };
        let _ = stack.apply_components(&patch);

        let pos = [
            f64::from(event.pos.x) + 0.5,
            f64::from(event.pos.y) + 0.5,
            f64::from(event.pos.z) + 0.5,
        ];
        event.drops.clear();
        event
            .drops
            .push(ItemDrop::new(stack, pos, [0.0, 0.1, 0.0], 10));
        event.experience = 0;

        Flow::Continue
    }
}
