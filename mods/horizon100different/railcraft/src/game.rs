//! Thin helpers bridging pure rules and Horizon host traits.

use mod_api::*;

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Resolve a `BlockKey` to its namespaced string ID.
pub fn block_name(host: &dyn Host, key: Option<BlockKey>) -> String {
    key.map(|k| k.id(host)).unwrap_or_default()
}

/// Check adjacent blocks for direct redstone power sources using read-only `LevelHost`.
pub fn level_has_adjacent_power(level: &dyn LevelHost, pos: [i32; 3]) -> bool {
    const OFFSETS: [[i32; 3]; 6] = [
        [1, 0, 0],
        [-1, 0, 0],
        [0, 0, 1],
        [0, 0, -1],
        [0, 1, 0],
        [0, -1, 0],
    ];
    for [dx, dy, dz] in OFFSETS {
        let p = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
        let Some(st) = level.block_state(p) else { continue };
        let Some(id) = level.state_block(st) else { continue };
        match id {
            "minecraft:redstone_block" => return true,
            "minecraft:redstone_torch" | "minecraft:redstone_wall_torch" => {
                if level.state_property(st, "lit") == Some("true") {
                    return true;
                }
            }
            "minecraft:lever" | "minecraft:powered_rail" | "minecraft:detector_rail" => {
                if level.state_property(st, "powered") == Some("true") {
                    return true;
                }
            }
            other if other.ends_with("_button") => {
                if level.state_property(st, "powered") == Some("true") {
                    return true;
                }
            }
            "minecraft:redstone_wire" => {
                if let Some(pw) = level.state_property(st, "power")
                    && pw != "0"
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Notify neighbors of a block state change (e.g., redstone output updated).
pub fn notify_neighbors(host: &mut dyn ServerHost, dimension: &str, pos: [i32; 3], state: BlockState) {
    if let Some(level) = host.level(dimension) {
        let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::Neighbours);
    }
}

/// Play a train whistle approximation using vanilla's flute note sound.
pub fn play_whistle(host: &mut dyn ServerHost, dimension: &str, pos: [i32; 3]) {
    if let Some(level) = host.level(dimension) {
        let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
        let _ = level.play_sound(host, "minecraft:block.note_block.flute", at, SoundSource::Blocks, 1.0, 0.8);
    }
}
