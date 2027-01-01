//! Thin helpers bridging pure `rules` and Horizon 26.4.1 host traits.

use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Cached registry names for items and blocks (immutable for process lifetime).
struct Names {
    items: HashMap<ItemKey, &'static str>,
    blocks: HashMap<BlockKey, &'static str>,
}

static NAMES: OnceLock<Names> = OnceLock::new();

fn names(host: &dyn Host) -> &'static Names {
    NAMES.get_or_init(|| {
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        let items: HashMap<ItemKey, &'static str> = host
            .item_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        let blocks: HashMap<BlockKey, &'static str> = host
            .block_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        Names { items, blocks }
    })
}

/// Item registry ID (`mffs:projector`), or `""` if unknown.
pub fn item_name(host: &dyn Host, item: ItemKey) -> &'static str {
    names(host).items.get(&item).copied().unwrap_or("")
}

/// Registry ID of an `ItemStack`.
pub fn stack_id(host: &dyn Host, stack: &ItemStack) -> &'static str {
    item_name(host, stack.item())
}

/// Block registry ID (`mffs:force_field`), or `""` if unknown.
pub fn block_name(host: &dyn Host, block: Option<BlockKey>) -> &'static str {
    block
        .and_then(|b| names(host).blocks.get(&b).copied())
        .unwrap_or("")
}

/// Replace a player's held item in `hand`.
pub fn set_player_hand_item(host: &mut dyn ServerHost, player: u128, hand: Hand, stack: Option<ItemStack>) {
    if let Some(p) = host.player(player)
        && let Some(living) = host.living(p.entity())
    {
        let _ = living.set_hand_item(host, hand, stack);
    }
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Set a block state by ID at `pos` inside the current level.
pub fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = host.block_state_id(name) else {
        return false;
    };
    level
        .set_block(
            host,
            pos,
            state,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        )
        .unwrap_or(false)
}

/// Update a block's `active` boolean property in-place if present.
pub fn set_active_property(host: &mut dyn ServerHost, pos: [i32; 3], active: bool) {
    let _ = host.set_block_property(pos, "active", if active { "true" } else { "false" });
}

/// Read the `mffs_state` integer field from a `Compound`.
pub fn nbt_i32(nbt: &Compound, key: &str) -> Option<i32> {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Short(v)) => Some(i32::from(*v)),
        Some(Tag::Byte(v)) => Some(i32::from(*v)),
        _ => None,
    }
}

/// Read a boolean field from a `Compound`.
pub fn nbt_bool(nbt: &Compound, key: &str) -> Option<bool> {
    match nbt.get(&key.into()) {
        Some(Tag::Byte(v)) => Some(*v != 0),
        _ => None,
    }
}

/// Read a string field from a `Compound`.
pub fn nbt_str(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// Read a `Compound` child.
pub fn nbt_compound(nbt: &Compound, key: &str) -> Option<Compound> {
    match nbt.get(&key.into()) {
        Some(Tag::Compound(c)) => Some(c.clone()),
        _ => None,
    }
}

/// Mod NBT data component wrapper for cards & custom modes.
pub struct Nbt(pub &'static str);

impl Component for Nbt {
    type Value = Tag;

    fn id(&self) -> &str {
        self.0
    }

    fn decode(&self, value: &Tag) -> Option<Tag> {
        Some(value.clone())
    }

    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

/// Read custom compound component `name` from a stack.
pub fn stack_component(stack: &ItemStack, name: &'static str) -> Option<Compound> {
    match stack.get(&Nbt(name))? {
        Tag::Compound(c) => Some(c),
        _ => None,
    }
}

/// Write custom compound component `name` to a stack.
pub fn set_stack_component(stack: &mut ItemStack, name: &'static str, value: Compound) {
    let _ = stack.set(&Nbt(name), Tag::Compound(value));
}

/// Whether a block ID can be replaced by a projected force field.
pub fn is_replaceable_for_field(block_id: &str) -> bool {
    matches!(
        block_id,
        "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
            | "minecraft:snow"
            | "minecraft:vine"
            | "minecraft:short_grass"
            | "minecraft:dead_bush"
            | "minecraft:glow_lichen"
            | "minecraft:seagrass"
            | "minecraft:tall_seagrass"
            | "minecraft:tall_grass"
            | "minecraft:kelp"
            | "minecraft:kelp_plant"
    )
}

/// Whether a block ID is a fluid that the Sponge module removes.
pub fn is_fluid_block(block_id: &str) -> bool {
    matches!(block_id, "minecraft:water" | "minecraft:lava")
}

/// Whether a block ID is indestructible (bedrock, barriers, etc.).
pub fn is_unbreakable(block_id: &str) -> bool {
    matches!(
        block_id,
        "minecraft:bedrock"
            | "minecraft:barrier"
            | "minecraft:end_portal_frame"
            | "minecraft:end_portal"
            | "minecraft:nether_portal"
            | "minecraft:command_block"
            | "minecraft:structure_block"
            | "minecraft:jigsaw"
            | "mffs:force_field"
    )
}
