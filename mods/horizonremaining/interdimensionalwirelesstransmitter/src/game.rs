//! Thin helpers bridging pure `rules` and Horizon host traits.

use crate::rules;
use mod_api::*;

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Convert a Horizon `Direction` to our pure-Rust `rules::Direction`.
pub fn direction_from_mod(d: mod_api::Direction) -> rules::Direction {
    match d {
        mod_api::Direction::Down => rules::Direction::Down,
        mod_api::Direction::Up => rules::Direction::Up,
        mod_api::Direction::North => rules::Direction::North,
        mod_api::Direction::South => rules::Direction::South,
        mod_api::Direction::West => rules::Direction::West,
        mod_api::Direction::East => rules::Direction::East,
    }
}

/// Convert a `LevelDimension` to its canonical namespaced string key.
pub fn dimension_name(dim: LevelDimension) -> String {
    dim.key().to_string()
}

/// Convert a `DimensionKey` to its canonical namespaced string key.
pub fn dimension_key_name(host: &dyn ServerHost, key: DimensionKey) -> String {
    if key == DimensionKey::OVERWORLD {
        "minecraft:overworld".to_string()
    } else if key == DimensionKey::NETHER {
        "minecraft:the_nether".to_string()
    } else if key == DimensionKey::END {
        "minecraft:the_end".to_string()
    } else {
        host.dimension().to_string()
    }
}

/// Resolve the `rules::DyeColor` of a Horizon `BlockState`, returning `None` if not one of ours.
pub fn color_of_state(level: &dyn LevelHost, state: BlockState) -> Option<rules::DyeColor> {
    let block_id = level.state_block(state)?;
    rules::DyeColor::from_block_id(block_id)
}

/// Resolve the `rules::Direction` property of a transmitter `BlockState` (falls back to `Down`).
pub fn direction_of_state(level: &dyn LevelHost, state: BlockState) -> rules::Direction {
    level
        .state_property(state, "direction")
        .and_then(rules::Direction::from_name)
        .unwrap_or(rules::Direction::Down)
}

/// Resolve the `rules::Direction` property using `ServerHost` (`block_state_string`).
pub fn direction_of_server_state(host: &dyn ServerHost, state: BlockState) -> rules::Direction {
    let Some(full) = host.block_state_string(state) else {
        return rules::Direction::Down;
    };
    let Some(props) = full.split('[').nth(1).and_then(|s| s.strip_suffix(']')) else {
        return rules::Direction::Down;
    };
    props
        .split(',')
        .find_map(|pair| pair.strip_prefix("direction="))
        .and_then(rules::Direction::from_name)
        .unwrap_or(rules::Direction::Down)
}

/// Update the `"active"` boolean blockstate property on a placed transmitter block.
/// Flags: `BlockUpdateFlags::NEIGHBORS (1) | BlockUpdateFlags::CLIENTS (2) = 3`.
pub fn set_active_on_level(level: &mut dyn LevelWriteHost, pos: [i32; 3], active: bool) -> bool {
    let val = if active { "true" } else { "false" };
    level.set_block_property(pos, "active", val, 3)
}

/// Update the `"active"` boolean blockstate property via `ServerHost`.
pub fn set_active_on_server(host: &mut dyn ServerHost, pos: [i32; 3], active: bool) -> bool {
    let val = if active { "true" } else { "false" };
    host.set_block_property(pos, "active", val)
}

/// Build the help tooltip matching `InterdimensionalWirelessTransmitterBlock.HELP`.
pub fn help_tooltip() -> (Text, u32) {
    let mut text = Text::translate_with_fallback(
        rules::HELP_TOOLTIP_KEY,
        rules::HELP_TOOLTIP_FALLBACK,
        vec![],
    );
    text.style.color = Some(rules::HELP_TOOLTIP_GRAY_COLOR.to_string());
    (text, rules::HELP_TOOLTIP_GRAY_ARGB)
}

/// Format a crisp status summary matching the original screen telemetry.
pub fn format_node_status(node: &rules::TransmitterNode, energy_usage: u64) -> String {
    let state = if node.is_active() { "Active" } else { "Inactive" };
    format!(
        "Interdimensional Wireless Transmitter: {state} | Range: {} | Redstone: {} | Usage: {energy_usage} FE/t",
        node.distance_label(),
        node.redstone_mode.display_name(),
    )
}
