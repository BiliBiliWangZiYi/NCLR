//! What the diggers ask of the ground (`BlockUtil`), and where they put what they dig (`Utils`).

use super::pipes::{At, next};
use super::{is_pipe, pipe_items};
use bc::Direction;
use bc::transport::connect::Family;
use bc::transport::items::NORMAL_SPEED;
use mod_api::*;
use rekkit_hooks::{Game, Stack, bridge, conduit, game};

pub fn is_air(block: &str) -> bool {
    matches!(
        block,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    )
}

/// `BlockUtil.canChangeBlock`: not what can't be broken, nor oil or lava.
pub fn can_change(game: &Game, pos: [i32; 3]) -> bool {
    let block = game.native_block(pos);
    if is_air(&block) {
        return true;
    }
    if matches!(block.as_str(), "buildrust:oil" | "minecraft:lava") {
        return false;
    }
    let state = game.level.block_state(&*game.host, pos);
    let hardness = state.and_then(|state| game.host.block_states().destroy_speed(state));
    hardness.is_some_and(|hardness| hardness >= 0.0)
}

/// `BlockUtil.isSoftBlock`: air, fluids, everything Forge calls `IPlantable`, snow and vines.
pub fn is_soft(game: &Game, pos: [i32; 3]) -> bool {
    let id = game.native_block(pos);
    let plain = matches!(
        id.as_str(),
        "minecraft:water"
            | "minecraft:lava"
            | "buildrust:oil"
            | "buildrust:fuel"
            | "minecraft:snow"
            | "minecraft:vine"
            | "minecraft:short_grass"
            | "minecraft:tall_grass"
            | "minecraft:fern"
            | "minecraft:large_fern"
            | "minecraft:dead_bush"
            | "minecraft:brown_mushroom"
            | "minecraft:red_mushroom"
            | "minecraft:sugar_cane"
            | "minecraft:cactus"
            | "minecraft:lily_pad"
            | "minecraft:nether_wart"
            | "minecraft:pumpkin_stem"
            | "minecraft:melon_stem"
    );
    if plain || is_air(&id) {
        return true;
    }
    let Some(block) = game.level.block(&*game.host, pos) else {
        return false;
    };
    let tags = ["minecraft:flowers", "minecraft:saplings", "minecraft:crops"];
    let tagged = |tag| game.host.block_in_tag(block, tag) == Some(true);
    tags.into_iter().any(tagged)
}

/// `World.rand.nextInt(below)`.
pub fn roll(game: &mut Game, below: usize) -> usize {
    let bound = below.max(1) as i32;
    let level = game.level;
    let rolled = level.with_random(game.host, |random| random.next_int_bound(bound));
    rolled.and_then(Result::ok).unwrap_or(0) as usize
}

/// `addToRandomInventory`, then `addToRandomPipeEntry`, then onto the block at `pos`.
pub fn hand_over(game: &mut Game, pos: [i32; 3], stack: Stack) {
    if let Some(left) = to_neighbours(game, pos, stack) {
        spill(game, pos, &left);
    }
}

/// Into an inventory beside `pos`, else a pipe; what neither takes is returned.
pub fn to_neighbours(game: &mut Game, pos: [i32; 3], stack: Stack) -> Option<Stack> {
    let left = to_inventory(game, pos, stack);
    left.and_then(|left| to_pipe(game, pos, left, &Direction::ALL))
}

/// `Utils.addToRandomInventory`: what did not fit comes back.
pub fn to_inventory(game: &mut Game, pos: [i32; 3], stack: Stack) -> Option<Stack> {
    let mut stores = Vec::new();
    for side in Direction::ALL {
        let (to, face) = (next(pos, side), side.opposite());
        let block = game.native_block(to);
        let engine = block.starts_with("buildrust:engine_");
        if !engine && !is_pipe(&block) && game.native_fits(to, game::face(face), &stack) {
            stores.push(side);
        }
    }
    if stores.is_empty() {
        return Some(stack);
    }
    let side = stores[roll(game, stores.len())];
    game.native_insert_item(next(pos, side), game::face(side.opposite()), stack)
}

/// `Utils.addToRandomPipeEntry`, among the pipes on `sides`, those of other mods too.
pub fn to_pipe(game: &mut Game, pos: [i32; 3], stack: Stack, sides: &[Direction]) -> Option<Stack> {
    let entry = |&side: &Direction| {
        let at = At::read(game, next(pos, side));
        at.is_some_and(|at| at.pipe.family == Family::Items && at.joins(side.opposite()))
            || conduit::item_joins(game, pos, side)
    };
    let pipes: Vec<_> = sides.iter().copied().filter(entry).collect();
    if pipes.is_empty() {
        return Some(stack);
    }
    let side = pipes[roll(game, pipes.len())];
    let to = next(pos, side);
    if !is_pipe(&game.native_block(to)) {
        return (!conduit::item_pass(game, pos, side, &stack)).then_some(stack);
    }
    let item = bridge::stack(&stack);
    let entered = pipe_items::enter(game, to, side.opposite(), item, NORMAL_SPEED, None);
    (!entered).then_some(stack)
}

/// Throws a stack up out of the block at `pos`.
fn spill(game: &mut Game, pos: [i32; 3], stack: &Stack) {
    let Some(left) = game.engine(stack) else {
        return;
    };
    let level = game.level;
    let rolls = level.with_random(game.host, |random| {
        let at: [f64; 3] = std::array::from_fn(|_| f64::from(random.next_float() * 0.8 + 0.1));
        let push: [f64; 3] = std::array::from_fn(|_| random.next_gaussian() * 0.05);
        (at, push)
    });
    let (at, push) = rolls.unwrap_or(([0.5; 3], [0.0; 3]));
    let [x, y, z] = std::array::from_fn(|i| f64::from(pos[i]) + at[i]);
    match level.spawn_item(game.host, x, y + 0.5, z, left, 10) {
        Ok(Some(item)) => {
            item.set_velocity(game.host, [push[0], push[1] + 1.0, push[2]]);
        }
        Ok(None) => {}
        Err(error) => log::error!("nothing dropped at {pos:?}: {error:?}"),
    }
}
