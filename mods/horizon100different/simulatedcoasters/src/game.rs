//! Thin helpers bridging pure `rules` and Horizon host traits.
use mod_api::*;

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Set a block state by id at `pos`.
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

/// Read the canonical block ID (without `[prop=val]`) at `pos`.
pub fn block_name_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    let state = level.block_state(host, pos)?;
    let full = host.block_state_string(state)?;
    Some(full.split('[').next().unwrap_or(&full).to_string())
}

/// Read a single block state property string at `pos`.
pub fn block_prop_at(host: &dyn Host, level: LevelRef, pos: [i32; 3], key: &str) -> Option<String> {
    let state = level.block_state(host, pos)?;
    let full = host.block_state_string(state)?;
    let props = full.split_once('[')?.1.strip_suffix(']')?;
    for pair in props.split(',') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// Update a single property on the block state at `pos`, preserving all other properties.
pub fn set_block_prop(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    key: &str,
    val: &str,
) -> bool {
    let Some(state) = level.block_state(host, pos) else {
        return false;
    };
    let Some(full) = host.block_state_string(state) else {
        return false;
    };
    let (name, rest) = match full.split_once('[') {
        Some((n, r)) => (n, r.strip_suffix(']').unwrap_or(r)),
        None => (full.as_str(), ""),
    };
    let mut updated = Vec::new();
    let mut replaced = false;
    for pair in rest.split(',').filter(|s| !s.is_empty()) {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                updated.push(format!("{k}={val}"));
                replaced = true;
            } else {
                updated.push(format!("{k}={v}"));
            }
        }
    }
    if !replaced {
        updated.push(format!("{key}={val}"));
    }
    let next = format!("{name}[{}]", updated.join(","));
    set_block(host, level, pos, &next)
}

/// Play a sound event at the center of `pos`.
pub fn play_sound_at(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    sound: &str,
    volume: f32,
    pitch: f32,
) {
    let at = [
        pos[0] as f64 + 0.5,
        pos[1] as f64 + 0.5,
        pos[2] as f64 + 0.5,
    ];
    let _ = level.play_sound(host, sound, at, SoundSource::Blocks, volume, pitch);
}
