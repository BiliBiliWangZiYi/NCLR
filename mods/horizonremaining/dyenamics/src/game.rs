//! Thin helpers bridging Dyenamics pure rules and Horizon host/NBT traits.

use crate::rules::{self, FireworkStarPlan};
use mod_api::*;

/// Set a block state by id/properties string at `pos` via `ServerHost` + `LevelRef`.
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

/// Set a block state by id/properties string at `pos` via `LevelWriteHost`.
pub fn set_block_in_level(level: &mut dyn LevelWriteHost, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = level.block_state_id(name) else {
        return false;
    };
    level.set_block(
        pos,
        state,
        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
    )
}

/// Consume one item from a player's hand unless in creative mode.
pub fn consume_one(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) {
    if player
        .game_mode(host)
        .is_some_and(|m| matches!(m, GameMode::Creative))
    {
        return;
    }
    let Some(living) = host.living(player.entity()) else {
        return;
    };
    let Some(mut stack) = living.hand_item(host, hand) else {
        return;
    };
    let count = stack.count();
    if count <= 1 {
        let _ = living.set_hand_item(host, hand, None);
    } else if stack.set_count(count - 1).is_ok() {
        let _ = living.set_hand_item(host, hand, Some(stack));
    }
}

/// Check if a block at `pos` touches water (current cell or any horizontal side / above).
/// Matches vanilla `ConcretePowderBlock.touchesLiquid` (never checks below).
pub fn touches_water_in_level(level: &dyn LevelHost, pos: [i32; 3]) -> bool {
    const OFFSETS: [[i32; 3]; 6] = [
        [0, 0, 0],
        [0, 1, 0],
        [1, 0, 0],
        [-1, 0, 0],
        [0, 0, 1],
        [0, 0, -1],
    ];
    OFFSETS.iter().any(|[dx, dy, dz]| {
        let check = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
        if let Some(state) = level.block_state(check)
            && level.state_block(state) == Some("minecraft:water")
        {
            return true;
        }
        false
    })
}

/// Read an existing `minecraft:dyed_color` RGB integer from an item stack's component patch.
pub fn read_dyed_color(stack: &ItemStack) -> Option<u32> {
    let comps = stack.components()?;
    match comps.as_nbt().get(&"minecraft:dyed_color".into())? {
        Tag::Int(v) => Some((*v as u32) & 0x00FF_FFFF),
        _ => None,
    }
}

/// Apply `minecraft:dyed_color` (plain RGB int in 26.4.1) to `stack`.
pub fn apply_dyed_color(stack: &mut ItemStack, rgb: u32) -> bool {
    let mut patch = Compound::new();
    patch.insert(
        "minecraft:dyed_color".into(),
        Tag::Int((rgb & 0x00FF_FFFF) as i32),
    );
    stack.apply_components(&patch).is_ok()
}

/// Apply `minecraft:firework_explosion` component matching `plan` to a firework star stack.
pub fn apply_firework_explosion(stack: &mut ItemStack, plan: &FireworkStarPlan) -> bool {
    let mut explosion = Compound::new();
    explosion.insert("shape".into(), Tag::String(plan.shape.into()));
    explosion.insert("colors".into(), Tag::IntArray(plan.colors.clone().into()));
    explosion.insert("fade_colors".into(), Tag::IntArray(Vec::<i32>::new().into()));
    explosion.insert(
        "has_twinkle".into(),
        Tag::Byte(if plan.has_twinkle { 1 } else { 0 }),
    );
    explosion.insert(
        "has_trail".into(),
        Tag::Byte(if plan.has_trail { 1 } else { 0 }),
    );

    let mut patch = Compound::new();
    patch.insert(
        "minecraft:firework_explosion".into(),
        Tag::Compound(explosion),
    );
    stack.apply_components(&patch).is_ok()
}

/// Pop the top layer of `minecraft:banner_patterns` from `stack`.
/// Returns `Some(updated_stack)` if the banner had at least one pattern layer.
pub fn pop_banner_pattern(stack: &ItemStack) -> Option<ItemStack> {
    let comps = stack.components()?;
    let key = "minecraft:banner_patterns".into();
    let Tag::List(layers) = comps.as_nbt().get(&key)? else {
        return None;
    };
    if layers.is_empty() {
        return None;
    }
    let mut out = stack.clone();
    if out.set_count(1).is_err() {
        return None;
    }
    let mut patch = Compound::new();
    if layers.len() == 1 {
        patch.insert(
            "!minecraft:banner_patterns".into(),
            Tag::Compound(Compound::new()),
        );
    } else {
        let mut remaining = layers.clone();
        remaining.pop();
        patch.insert(key, Tag::List(remaining));
    }
    out.apply_components(&patch).ok()?;
    Some(out)
}

/// Parse the `level` property (1..=3) from a `minecraft:water_cauldron[...]` state string.
pub fn parse_water_cauldron_level(state_str: &str) -> Option<i32> {
    if !state_str.starts_with("minecraft:water_cauldron") {
        return None;
    }
    if let Some(props) = state_str.split('[').nth(1).and_then(|s| s.strip_suffix(']')) {
        for kv in props.split(',') {
            if let Some(val) = kv.strip_prefix("level=") {
                return val.parse::<i32>().ok();
            }
        }
    }
    None
}

/// Validate a Dyenamics concrete-powder neighbor/placement update and solidify if touching water.
pub fn try_solidify_concrete_powder_in_level(
    level: &mut dyn LevelWriteHost,
    pos: [i32; 3],
    state: BlockState,
) -> bool {
    let Some(block_id) = level.state_block(state) else {
        return false;
    };
    let Some(target) = rules::concrete_solidify_target(block_id) else {
        return false;
    };
    if !touches_water_in_level(level, pos) {
        return false;
    }
    set_block_in_level(level, pos, &target)
}
