//! What a blueprint keeps of each kind of block, what it takes to build it, and its building (`BptBlock` and its kinds).

use super::ground::is_air;
use super::{is_pipe, named, pipe_kit};
use bc::builders::architect::Block;
use bc::oil::refinery::Refinery;
use mod_api::*;
use rekkit_hooks::{Game, component_text, machine};
use std::collections::{BTreeMap, HashMap};

const REFINERY: &str = "buildrust:refinery";
/// The slots that hold a recipe or a pattern, which a blueprint copies and pays for.
const GRID: usize = 9;
const SIGN: [&str; 3] = ["front_text", "back_text", "is_waxed"];

/// The block at `pos` and its state; None for air.
pub fn read(game: &Game, pos: [i32; 3]) -> Option<Block> {
    let state = game.level.block_state(&*game.host, pos)?;
    let states = game.host.block_states();
    let id = BlockMetadata::name(&states, state.block())
        .ok()?
        .to_string();
    if is_air(&id) {
        return None;
    }
    let mut properties = BTreeMap::new();
    let read = state.visit_properties(&states, |key, value| {
        properties.insert(key.to_string(), value.to_string());
    });
    read.ok()?;
    Some(Block {
        id,
        state: properties,
        needs: Vec::new(),
        data: String::new(),
    })
}

/// `initializeFromWorld` for every block of the box.
pub fn scan(game: &mut Game, (min, max): ([i32; 3], [i32; 3])) -> HashMap<[i32; 3], Block> {
    let mut found = HashMap::new();
    for x in min[0]..=max[0] {
        for y in min[1]..=max[1] {
            for z in min[2]..=max[2] {
                if let Some(mut block) = read(game, [x, y, z]) {
                    keep(game, [x, y, z], &mut block);
                    found.insert([x, y, z], block);
                }
            }
        }
    }
    found
}

/// `BptBlockCustomStack`, `BptBlockLiquid`: the item of a block whose drops are something else.
fn made_of(block: &str) -> Option<&'static str> {
    Some(match block {
        "minecraft:stone" => "minecraft:stone",
        "minecraft:redstone_wire" => "minecraft:redstone",
        "minecraft:cake" => "minecraft:cake",
        "minecraft:wheat" => "minecraft:wheat_seeds",
        "minecraft:carrots" => "minecraft:carrot",
        "minecraft:potatoes" => "minecraft:potato",
        "minecraft:pumpkin_stem" => "minecraft:pumpkin_seeds",
        "minecraft:melon_stem" => "minecraft:melon_seeds",
        "minecraft:water" => "minecraft:water_bucket",
        "minecraft:lava" => "minecraft:lava_bucket",
        "buildrust:oil" => "buildrust:bucket_oil",
        _ => return None,
    })
}

fn has_grid(id: &str) -> bool {
    matches!(id, "buildrust:auto_workbench" | "buildrust:filler")
}

/// Notes what `block` takes and holds. A filler's box is not kept, so one that is built waits for marks of its own.
fn keep(game: &mut Game, pos: [i32; 3], block: &mut Block) {
    if block.ignored() {
        return;
    }
    if matches!(
        block.id.as_str(),
        "minecraft:grass_block" | "minecraft:farmland"
    ) {
        block.id = "minecraft:dirt".into();
        block.state.clear();
    }
    let own = block.id.starts_with("buildrust:") || block.id == "minecraft:dirt";
    if let Some(item) = made_of(&block.id) {
        block.needs.push(item.to_string());
    } else if !own {
        for stack in game.block_drops(pos) {
            let count = stack.count as usize;
            let items = std::iter::repeat_n(stack.item, count);
            block.needs.extend(items);
        }
    }
    if block.needs.is_empty() {
        block.needs.push(block.id.clone());
    }
    if has_grid(&block.id) {
        let mut slots = game.item_slots(pos);
        slots.truncate(GRID);
        let mut kept = Vec::new();
        for item in &slots {
            let Some(item) = item else {
                kept.push(None);
                continue;
            };
            let stack = game.stack(item);
            let items = std::iter::repeat_n(stack.item, stack.count as usize);
            block.needs.extend(items);
            kept.push(game.host.item_to_snbt(item));
        }
        block.data = ::serde_json::to_string(&kept).unwrap_or_default();
        return;
    }
    let entity = game.host.block_entity(game.level, pos);
    let Some(nbt) = entity.and_then(|entity| entity.data(&*game.host)) else {
        return;
    };
    if is_pipe(&block.id) {
        if let Some((plan, needs)) = pipe_kit::plan(&nbt) {
            block.data = plan;
            block.needs.extend(needs);
        }
    } else if block.id == REFINERY {
        let filters = machine::load::<Refinery>(&nbt).map(|refinery| refinery.filters);
        block.data = ::serde_json::to_string(&filters.unwrap_or_default()).unwrap_or_default();
    } else if block.id.ends_with("_sign") {
        block.data = component_text::write(&super::builders::sent(&nbt, &SIGN)).unwrap_or_default();
    }
}

/// `buildBlock`: the block, its other half, and what it kept.
pub fn build(game: &mut Game, pos: [i32; 3], block: &Block) {
    let set = |game: &mut Game, pos, change: Option<(&str, &str)>| {
        let state = block.state.iter().map(|(k, v)| (k.as_str(), v.as_str()));
        let state: Vec<_> = state
            .map(|(k, v)| match change {
                Some((key, value)) if key == k => (k, value),
                _ => (k, v),
            })
            .collect();
        game.set_block_with(pos, &block.id, &state);
    };
    set(game, pos, None);
    let is = |key: &str, value| block.state.get(key).is_some_and(|found| found == value);
    let [x, y, z] = pos;
    if is("half", "lower") {
        set(game, [x, y + 1, z], Some(("half", "upper")));
    } else if is("part", "foot")
        && let Some(way) = block.state.get("facing").and_then(|way| named(way))
    {
        set(game, super::pipes::next(pos, way), Some(("part", "head")));
    }
    if block.data.is_empty() {
        return;
    }
    if is_pipe(&block.id) {
        pipe_kit::equip(game, pos, &block.data);
    } else if has_grid(&block.id) {
        let kept: Vec<Option<String>> = ::serde_json::from_str(&block.data).unwrap_or_default();
        for (slot, item) in (0..).zip(kept) {
            let item = item.and_then(|item| game.host.item_from_snbt(&item));
            if item.is_some() {
                game.set_item_slot(pos, slot, item);
            }
        }
    } else if block.id == REFINERY {
        let filters = ::serde_json::from_str(&block.data).unwrap_or_default();
        game.native_with_mod_block_entity(pos, |entity| {
            let mut refinery: Refinery = machine::load(&entity.nbt).unwrap_or_default();
            refinery.filters = filters;
            machine::store(&mut entity.nbt, &refinery);
        });
    } else if let Some(text) = component_text::read(&block.data) {
        game.native_with_mod_block_entity(pos, |entity| {
            for (key, tag) in text.iter() {
                entity.nbt.insert(key.clone(), tag.clone());
            }
        });
        game.sync(pos);
    }
}
