//! Thin helpers bridging pure `rules` and Horizon host traits.

use crate::rules::Dir;
use mod_api::*;

/// Set a block state by id string (`ns:block` or `ns:block[prop=val]`) at `pos`.
pub fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = host.block_state_id(name) else {
        return false;
    };
    level
        .set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS)
        .unwrap_or(false)
}

/// Return the registry name of the block at `pos` using a read-only `LevelHost`.
pub fn block_id_at(level: &dyn LevelHost, pos: [i32; 3]) -> Option<&str> {
    let state = level.block_state(pos)?;
    level.state_block(state)
}

/// Check if the block at `pos` in a `LevelHost` matches `target_block_id`.
pub fn is_same_block(level: &dyn LevelHost, pos: [i32; 3], target_block_id: &str) -> bool {
    block_id_at(level, pos) == Some(target_block_id)
}

/// Check if the block at `pos` in a `ServerHost` level is air.
pub fn is_air(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    match level.block_state(host, pos) {
        Some(state) => host.block_states().is_air(state).unwrap_or(false),
        None => false,
    }
}

/// Return the horizontal direction `[north, east, south, west]` flags for whether
/// adjacent horizontal blocks equal `target_block_id`.
pub fn same_block_neighbors(
    level: &dyn LevelHost,
    pos: [i32; 3],
    target_block_id: &str,
) -> (bool, bool, bool, bool) {
    let [x, y, z] = pos;
    let north = is_same_block(level, [x, y, z - 1], target_block_id);
    let east = is_same_block(level, [x + 1, y, z], target_block_id);
    let south = is_same_block(level, [x, y, z + 1], target_block_id);
    let west = is_same_block(level, [x - 1, y, z], target_block_id);
    (north, east, south, west)
}

/// ServerHost variant of [`same_block_neighbors`] used when auto-extending bridges/stairs.
pub fn same_block_neighbors_server(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    target_block_id: &str,
) -> (bool, bool, bool, bool) {
    let is_same = |p: [i32; 3]| -> bool {
        let Some(st) = level.block_state(host, p) else {
            return false;
        };
        let Some(full) = host.block_state_string(st) else {
            return false;
        };
        full.split('[').next().unwrap_or(&full) == target_block_id
    };
    let [x, y, z] = pos;
    (
        is_same([x, y, z - 1]),
        is_same([x + 1, y, z]),
        is_same([x, y, z + 1]),
        is_same([x - 1, y, z]),
    )
}

/// Return true if `dir` is a horizontal cardinal direction.
pub fn is_horizontal_dir(dir: Direction) -> bool {
    matches!(
        dir,
        Direction::North | Direction::East | Direction::South | Direction::West
    )
}

/// Resolve the registry id of an `ItemStack`.
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Determine a player's horizontal facing direction from their entity rotation yaw.
pub fn player_dir(host: &dyn Host, player: u128) -> Dir {
    let yaw = host
        .player(player)
        .and_then(|p| p.entity().rotation(host))
        .map(|rot| rot[0])
        .unwrap_or(0.0);
    Dir::from_yaw(yaw)
}

/// Consume 1 item from `player`'s `hand` unless they are in creative mode.
pub fn consume_one(host: &mut dyn ServerHost, player: u128, hand: Hand) {
    let Some(p) = host.player(player) else {
        return;
    };
    if p.is_creative(host) == Some(true) {
        return;
    }
    let Some(living) = host.living(p.entity()) else {
        return;
    };
    if let Some(held) = living.hand_item(host, hand) {
        let left = held.shrink(1);
        let _ = living.set_hand_item(host, hand, left);
    }
}

/// Play a block sound at the center of `pos`.
pub fn play_block_sound(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], sound: &str) {
    let at = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ];
    let _ = level.play_sound(host, sound, at, SoundSource::Blocks, 1.0, 1.0);
}

/// Spawn a dropped `item_id` (count 1) at `pos`.
pub fn drop_item_at(host: &mut dyn ServerHost, dimension: &str, pos: [i32; 3], item_id: &str) {
    let Some(ident) = Identifier::parse_namespaced(item_id) else {
        return;
    };
    let Some(key) = host.item_key(&ident) else {
        return;
    };
    let Some(stack) = ItemStack::new(key, 1) else {
        return;
    };
    let Some(item_nbt) = stack.to_nbt(host) else {
        return;
    };
    let mut nbt = Compound::new();
    nbt.insert("Item".into(), Tag::Compound(item_nbt));
    nbt.insert("PickupDelay".into(), Tag::Short(10));
    let at = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ];
    let _ = host.summon(dimension, "minecraft:item", at, nbt);
}

/// Check if the fluid state is a water source (matching `Fluids.WATER` in upstream `Bridge_Support`).
pub fn is_water_fluid(level: &dyn LevelHost, fluid: &FluidState) -> bool {
    if fluid.is_empty() || !fluid.is_source() {
        return false;
    }
    let Some(water_tag_id) = Identifier::parse_namespaced("minecraft:water") else {
        return false;
    };
    let tags = level.tags();
    let Some(tag_key) = tags.key(&water_tag_id) else {
        return false;
    };
    tags.fluids(tag_key)
        .is_some_and(|list| list.contains(&fluid.fluid))
}
