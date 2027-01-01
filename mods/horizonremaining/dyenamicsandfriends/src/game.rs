//! Thin helpers bridging pure `rules` and Horizon host traits.

use mod_api::*;

/// Read the block registry ID at `pos`, or `None` if unloaded/unknown.
pub fn block_id_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    level.block(host, pos).map(|key| key.id(host))
}

/// Whether the block at `pos` allows a player to occupy it (air, replaceable, or empty collision).
pub fn is_passable_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(state) = level.block_state(host, pos) else {
        return false;
    };
    let states = host.block_states();
    if states.is_air(state) == Some(true) {
        return true;
    }
    if states.replaceable(state) == Some(true) {
        return true;
    }
    matches!(
        states.collision(state),
        Some(StateCollision::Fixed(boxes)) if boxes.is_empty()
    )
}

/// Copy matching block-state properties (e.g. `facing`, `waterlogged`, `axis`, `open`)
/// when swapping one block for a recolored variant of the same family.
pub fn set_block_preserving_state(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    target_name: &str,
) -> bool {
    let Some(old_state) = level.block_state(host, pos) else {
        return false;
    };
    let new_state = host
        .block_state_string(old_state)
        .and_then(|old_str| {
            let (_, props) = old_str.split_once('[')?;
            let candidate = format!("{target_name}[{props}");
            host.block_state_id(&candidate)
        })
        .or_else(|| host.block_state_id(target_name));
    let Some(new_state) = new_state else {
        return false;
    };
    level
        .set_block(
            host,
            pos,
            new_state,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        )
        .unwrap_or(false)
}

/// Play a sound at a block center.
pub fn play_sound_at(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    sound: &str,
    volume: f32,
    pitch: f32,
) {
    let at = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ];
    let _ = level.play_sound(host, sound, at, SoundSource::Blocks, volume, pitch);
}

/// Shrink the player's held item in `hand` by 1 when not in creative mode.
pub fn consume_one_in_hand(host: &mut dyn ServerHost, player_uuid: u128, hand: Hand) -> bool {
    let Some(player) = host.player(player_uuid) else {
        return false;
    };
    if player.is_creative(host) == Some(true) {
        return true;
    }
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let Some(held) = living.hand_item(host, hand) else {
        return false;
    };
    let left = held.shrink(1);
    living.set_hand_item(host, hand, left).is_ok_and(|changed| changed)
}
