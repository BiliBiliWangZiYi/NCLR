//! Thin Horizon host helpers bridging `rules.rs` and `horizon-mod-api`.

use crate::rules::{self, Direction, MeterNbt, MonitorNbt};
use mod_api::*;
use std::sync::{Mutex, MutexGuard};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Return a block state with one property set via `BlockStates`.
pub fn with_prop(host: &dyn Host, state: BlockState, name: &str, value: &str) -> Option<BlockState> {
    state.with(&host.block_states(), name, value).ok()
}

/// Read a string property from a block state via `BlockStates`.
pub fn read_prop(host: &dyn Host, state: BlockState, name: &str) -> Option<String> {
    let meta = host.block_states();
    state.property(&meta, name).ok().flatten().map(str::to_owned)
}

/// Look up a block's string id via `BlockStates`.
pub fn block_id(host: &dyn Host, state: BlockState) -> String {
    host.block_states().name(state.block()).unwrap_or_default().to_string()
}

/// Stable dimension key string for `Dimension`.
pub fn dim_key(dim: LevelDimension) -> String {
    dim.key().to_string()
}

/// Read a string tag from NBT.
pub fn nbt_str(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// Read an i32 tag from NBT (accepting Byte/Short/Int).
pub fn nbt_i32(nbt: &Compound, key: &str) -> Option<i32> {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Short(v)) => Some(i32::from(*v)),
        Some(Tag::Byte(v)) => Some(i32::from(*v)),
        _ => None,
    }
}

/// Read an i64 tag from NBT (accepting Int/Long).
pub fn nbt_i64(nbt: &Compound, key: &str) -> Option<i64> {
    match nbt.get(&key.into()) {
        Some(Tag::Long(v)) => Some(*v),
        Some(Tag::Int(v)) => Some(i64::from(*v)),
        _ => None,
    }
}

/// Read an f64 tag from NBT (accepting Float/Double/Int/Long; Horizon stores bits in Double/Float).
pub fn nbt_f64(nbt: &Compound, key: &str) -> Option<f64> {
    match nbt.get(&key.into()) {
        Some(Tag::Double(v)) => Some(f64::from_bits(*v)),
        Some(Tag::Float(v)) => Some(f64::from(f32::from_bits(*v))),
        Some(Tag::Long(v)) => Some(*v as f64),
        Some(Tag::Int(v)) => Some(f64::from(*v)),
        _ => None,
    }
}

/// Decode a `MeterNbt` snapshot from a block entity NBT `Compound`.
pub fn decode_meter_nbt(nbt: &Compound) -> MeterNbt {
    MeterNbt {
        side_config: nbt_str(nbt, rules::NBT_SIDE_CONFIG).unwrap_or_default(),
        transfer_mode: nbt_i32(nbt, rules::NBT_TRANSFER_MODE).unwrap_or(0),
        measure_mode: nbt_i32(nbt, rules::NBT_MEASURE_MODE).unwrap_or(0),
        measure_interval: nbt_i32(nbt, rules::NBT_MEASURE_INTERVAL).unwrap_or(rules::DEFAULT_INTERVAL),
        zero_tolerance: nbt_i32(nbt, rules::NBT_ZERO_TOLERANCE).unwrap_or(rules::DEFAULT_INTERVAL),
        transfer_limit: nbt_i64(nbt, rules::NBT_TRANSFER_LIMIT).unwrap_or(0),
        energy_rate: nbt_f64(nbt, rules::NBT_ENERGY_RATE).unwrap_or(0.0),
        total_energy: nbt_i64(nbt, rules::NBT_TOTAL_ENERGY).unwrap_or(0),
    }
}

/// Write a `MeterNbt` snapshot into a block entity NBT `Compound`.
pub fn encode_meter_nbt(nbt: &mut Compound, data: &MeterNbt) {
    nbt.insert(rules::NBT_SIDE_CONFIG.into(), Tag::String(data.side_config.as_str().into()));
    nbt.insert(rules::NBT_TRANSFER_MODE.into(), Tag::Int(data.transfer_mode));
    nbt.insert(rules::NBT_MEASURE_MODE.into(), Tag::Int(data.measure_mode));
    nbt.insert(rules::NBT_MEASURE_INTERVAL.into(), Tag::Int(data.measure_interval));
    nbt.insert(rules::NBT_ZERO_TOLERANCE.into(), Tag::Int(data.zero_tolerance));
    nbt.insert(rules::NBT_TRANSFER_LIMIT.into(), Tag::Long(data.transfer_limit));
    nbt.insert(rules::NBT_ENERGY_RATE.into(), Tag::Double(data.energy_rate.to_bits()));
    nbt.insert(rules::NBT_TOTAL_ENERGY.into(), Tag::Long(data.total_energy));
}

/// Decode a `MonitorNbt` snapshot (`width`, `height`) from a block entity NBT `Compound`.
pub fn decode_monitor_nbt(nbt: &Compound) -> MonitorNbt {
    MonitorNbt {
        width: nbt_i32(nbt, rules::NBT_MULTIBLOCK_WIDTH).unwrap_or(0).max(0),
        height: nbt_i32(nbt, rules::NBT_MULTIBLOCK_HEIGHT).unwrap_or(0).max(0),
    }
}

/// Write a `MonitorNbt` snapshot into a block entity NBT `Compound`.
/// When `width` or `height` is 0, those keys are removed (matching `MonitorBlockEntity.saveAdditional`).
pub fn encode_monitor_nbt(nbt: &mut Compound, data: MonitorNbt) {
    if data.width > 0 {
        nbt.insert(rules::NBT_MULTIBLOCK_WIDTH.into(), Tag::Int(data.width));
    } else {
        nbt.remove(&rules::NBT_MULTIBLOCK_WIDTH.into());
    }
    if data.height > 0 {
        nbt.insert(rules::NBT_MULTIBLOCK_HEIGHT.into(), Tag::Int(data.height));
    } else {
        nbt.remove(&rules::NBT_MULTIBLOCK_HEIGHT.into());
    }
}

/// Compute `(facing, bottom)` from a `PlacementContext`'s yaw & pitch (looking toward player).
pub fn placement_orientation(ctx: &PlacementContext) -> (Direction, Direction) {
    // Player look direction vector from yaw (deg) & pitch (deg), negated to face the player.
    let yaw = f64::from(ctx.yaw).to_radians();
    let pitch = f64::from(ctx.pitch).to_radians();
    let cos_p = pitch.cos();
    let look_x = -yaw.sin() * cos_p;
    let look_y = -pitch.sin();
    let look_z = yaw.cos() * cos_p;
    Direction::from_look_toward_player(-look_x, -look_y, -look_z)
}
