//! Thin helpers bridging `rules.rs` and Horizon host traits.

use crate::rules::{
    AlternatorState, BearingState, FuelOxidizerState, GyroscopeLinkState, IndustrialMotorState,
    ProcessingUpgradeType, RcsThrusterState, ScissorPistonState, SmartBatteryState, ThrusterMode,
    ThrusterState, FOCUSED_MODE_FE_CAPACITY, THRUSTER_DEFAULT_BEAM_COLOR, THRUSTER_FUEL_CAPACITY_MB,
};
use mod_api::*;

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Return the namespaced ID of an item stack.
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Check if an item stack's id matches `target`.
pub fn is_item(host: &dyn Host, stack: &ItemStack, target: &str) -> bool {
    stack.item().id(host) == target
}

/// Read an integer from a block entity NBT compound if present.
pub fn nbt_i32(nbt: &Compound, key: &str) -> Option<i32> {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Long(v)) => Some(*v as i32),
        Some(Tag::Short(v)) => Some(i32::from(*v)),
        Some(Tag::Byte(v)) => Some(i32::from(*v)),
        _ => None,
    }
}

/// Read an i64 from a block entity NBT compound if present.
pub fn nbt_i64(nbt: &Compound, key: &str) -> Option<i64> {
    match nbt.get(&key.into()) {
        Some(Tag::Long(v)) => Some(*v),
        Some(Tag::Int(v)) => Some(i64::from(*v)),
        _ => None,
    }
}

/// Read an f64 from a block entity NBT compound if present.
pub fn nbt_f64(nbt: &Compound, key: &str) -> Option<f64> {
    match nbt.get(&key.into()) {
        Some(Tag::Double(bits)) => Some(f64::from_bits(*bits)),
        Some(Tag::Float(bits)) => Some(f64::from(f32::from_bits(*bits))),
        Some(Tag::Int(v)) => Some(f64::from(*v)),
        Some(Tag::Long(v)) => Some(*v as f64),
        _ => None,
    }
}

/// Read a bool (stored as Byte 0/1) from a compound.
pub fn nbt_bool(nbt: &Compound, key: &str) -> Option<bool> {
    match nbt.get(&key.into()) {
        Some(Tag::Byte(v)) => Some(*v != 0),
        _ => None,
    }
}

/// Read a string from a compound.
pub fn nbt_str(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => s.to_string().ok(),
        _ => None,
    }
}

/// Read a 3-int position from NBT.
pub fn nbt_pos(nbt: &Compound, key: &str) -> Option<[i32; 3]> {
    match nbt.get(&key.into()) {
        Some(Tag::IntArray(arr)) if arr.len() == 3 => Some([arr[0], arr[1], arr[2]]),
        _ => None,
    }
}

pub fn set_bool(nbt: &mut Compound, key: &str, v: bool) {
    nbt.insert(key.into(), Tag::Byte(i8::from(v)));
}

pub fn set_i32(nbt: &mut Compound, key: &str, v: i32) {
    nbt.insert(key.into(), Tag::Int(v));
}

pub fn set_i64(nbt: &mut Compound, key: &str, v: i64) {
    nbt.insert(key.into(), Tag::Long(v));
}

pub fn set_f64(nbt: &mut Compound, key: &str, v: f64) {
    nbt.insert(key.into(), Tag::Double(v.to_bits()));
}

pub fn set_str(nbt: &mut Compound, key: &str, v: &str) {
    nbt.insert(key.into(), Tag::String(v.into()));
}

pub fn set_pos(nbt: &mut Compound, key: &str, p: [i32; 3]) {
    nbt.insert(key.into(), Tag::IntArray(vec![p[0], p[1], p[2]]));
}

// --- Block Entity NBT codecs ---

pub fn load_thruster(nbt: &Compound) -> ThrusterState {
    let mut t = ThrusterState::default();
    t.enabled = nbt_bool(nbt, "enabled").unwrap_or(false);
    t.set_throttle(nbt_f64(nbt, "throttle").unwrap_or(1.0));
    t.mode = nbt_str(nbt, "mode")
        .as_deref()
        .and_then(ThrusterMode::parse)
        .unwrap_or(ThrusterMode::Standard);
    t.set_propulsion_tier(nbt_i32(nbt, "propulsion_tier").unwrap_or(0).clamp(0, 4) as u8);
    let kind = nbt_str(nbt, "processing_type")
        .as_deref()
        .and_then(ProcessingUpgradeType::parse)
        .unwrap_or(ProcessingUpgradeType::None);
    let ptier = nbt_i32(nbt, "processing_tier").unwrap_or(0).clamp(0, 4) as u8;
    t.set_processing_upgrade(kind, ptier);
    t.oxidized_propellant = nbt_bool(nbt, "oxidized_propellant").unwrap_or(false);
    t.infinite_solid_fuel = nbt_bool(nbt, "infinite_solid_fuel").unwrap_or(false);
    t.solid_fuel_ticks = nbt_i32(nbt, "solid_fuel_ticks").unwrap_or(0).max(0) as u32;
    t.fuel_mb = nbt_f64(nbt, "fuel_mb").unwrap_or(0.0).clamp(0.0, THRUSTER_FUEL_CAPACITY_MB);
    t.fuel_capacity_mb = nbt_f64(nbt, "fuel_capacity_mb").unwrap_or(THRUSTER_FUEL_CAPACITY_MB);
    t.energy_fe = nbt_i64(nbt, "energy_fe").unwrap_or(0).max(0) as u64;
    t.energy_capacity_fe = nbt_i64(nbt, "energy_capacity_fe")
        .unwrap_or(FOCUSED_MODE_FE_CAPACITY as i64)
        .max(1) as u64;
    t.fuel_propulsion = nbt_f64(nbt, "fuel_propulsion").unwrap_or(1.0);
    t.fuel_weight = nbt_f64(nbt, "fuel_weight").unwrap_or(1.0);
    t.beam_color = nbt_i32(nbt, "beam_color").unwrap_or(THRUSTER_DEFAULT_BEAM_COLOR as i32) as u32;
    t
}

pub fn save_thruster(nbt: &mut Compound, t: &ThrusterState) {
    set_bool(nbt, "enabled", t.enabled);
    set_f64(nbt, "throttle", t.throttle);
    set_str(nbt, "mode", t.mode.as_str());
    set_i32(nbt, "propulsion_tier", i32::from(t.propulsion_tier));
    set_str(nbt, "processing_type", t.processing_type.as_str());
    set_i32(nbt, "processing_tier", i32::from(t.processing_tier));
    set_bool(nbt, "oxidized_propellant", t.oxidized_propellant);
    set_bool(nbt, "infinite_solid_fuel", t.infinite_solid_fuel);
    set_i32(nbt, "solid_fuel_ticks", t.solid_fuel_ticks as i32);
    set_f64(nbt, "fuel_mb", t.fuel_mb);
    set_f64(nbt, "fuel_capacity_mb", t.fuel_capacity_mb);
    set_i64(nbt, "energy_fe", t.energy_fe as i64);
    set_i64(nbt, "energy_capacity_fe", t.energy_capacity_fe as i64);
    set_f64(nbt, "fuel_propulsion", t.fuel_propulsion);
    set_f64(nbt, "fuel_weight", t.fuel_weight);
    set_i32(nbt, "beam_color", t.beam_color as i32);
}

pub fn load_rcs(nbt: &Compound, creative: bool) -> RcsThrusterState {
    RcsThrusterState {
        throttle: nbt_f64(nbt, "throttle").unwrap_or(1.0).clamp(0.0, 1.0),
        creative,
        powered: nbt_bool(nbt, "powered").unwrap_or(false),
    }
}

pub fn save_rcs(nbt: &mut Compound, s: &RcsThrusterState) {
    set_f64(nbt, "throttle", s.throttle);
    set_bool(nbt, "powered", s.powered);
}

pub fn load_alternator(nbt: &Compound) -> AlternatorState {
    AlternatorState {
        rpm: nbt_f64(nbt, "rpm").unwrap_or(0.0),
        stored_fe: nbt_i64(nbt, "stored_fe").unwrap_or(0).max(0) as u64,
        last_generated_fe: nbt_i64(nbt, "last_generated_fe").unwrap_or(0),
    }
}

pub fn save_alternator(nbt: &mut Compound, s: &AlternatorState) {
    set_f64(nbt, "rpm", s.rpm);
    set_i64(nbt, "stored_fe", s.stored_fe as i64);
    set_i64(nbt, "last_generated_fe", s.last_generated_fe);
}

pub fn load_motor(nbt: &Compound) -> IndustrialMotorState {
    let mut s = IndustrialMotorState::default();
    s.enabled = nbt_bool(nbt, "enabled").unwrap_or(false);
    s.set_target_rpm(nbt_f64(nbt, "target_rpm").unwrap_or(s.target_rpm));
    s.stored_fe = nbt_i64(nbt, "stored_fe").unwrap_or(0).max(0) as u64;
    s.active = nbt_bool(nbt, "active").unwrap_or(false);
    s.last_consumption_fe = nbt_i64(nbt, "last_consumption_fe").unwrap_or(0);
    s
}

pub fn save_motor(nbt: &mut Compound, s: &IndustrialMotorState) {
    set_bool(nbt, "enabled", s.enabled);
    set_f64(nbt, "target_rpm", s.target_rpm);
    set_i64(nbt, "stored_fe", s.stored_fe as i64);
    set_bool(nbt, "active", s.active);
    set_i64(nbt, "last_consumption_fe", s.last_consumption_fe);
}

pub fn load_battery(nbt: &Compound) -> SmartBatteryState {
    SmartBatteryState {
        block_count: nbt_i32(nbt, "block_count").unwrap_or(1).max(1) as u32,
        energy: nbt_i64(nbt, "Energy").unwrap_or(0).max(0) as u64,
    }
}

pub fn save_battery(nbt: &mut Compound, s: &SmartBatteryState) {
    set_i32(nbt, "block_count", s.block_count as i32);
    set_i64(nbt, "Energy", s.energy as i64);
}

pub fn load_bearing(nbt: &Compound) -> BearingState {
    let mut s = BearingState::default();
    s.current_deg = nbt_f64(nbt, "current_deg").unwrap_or(0.0);
    s.target_deg = nbt_f64(nbt, "target_deg").unwrap_or(0.0);
    s.debounce_counter = nbt_i32(nbt, "debounce_counter").unwrap_or(0).max(0) as u32;
    s
}

pub fn save_bearing(nbt: &mut Compound, s: &BearingState) {
    set_f64(nbt, "current_deg", s.current_deg);
    set_f64(nbt, "target_deg", s.target_deg);
    set_i32(nbt, "debounce_counter", s.debounce_counter as i32);
}

pub fn load_gyro(pos: [i32; 3], nbt: &Compound) -> GyroscopeLinkState {
    GyroscopeLinkState {
        origin: pos,
        linked_pos: nbt_pos(nbt, "linked_pos"),
        pitch_deg: nbt_f64(nbt, "pitch_deg").unwrap_or(0.0),
        roll_deg: nbt_f64(nbt, "roll_deg").unwrap_or(0.0),
        yaw_deg: nbt_f64(nbt, "yaw_deg").unwrap_or(0.0),
        ticks_since_update: nbt_i32(nbt, "ticks_since_update").unwrap_or(0).max(0) as u32,
    }
}

pub fn save_gyro(nbt: &mut Compound, s: &GyroscopeLinkState) {
    if let Some(p) = s.linked_pos {
        set_pos(nbt, "linked_pos", p);
    } else {
        nbt.remove(&"linked_pos".into());
    }
    set_f64(nbt, "pitch_deg", s.pitch_deg);
    set_f64(nbt, "roll_deg", s.roll_deg);
    set_f64(nbt, "yaw_deg", s.yaw_deg);
    set_i32(nbt, "ticks_since_update", s.ticks_since_update as i32);
}

pub fn load_oxidizer(nbt: &Compound) -> FuelOxidizerState {
    FuelOxidizerState {
        progress_ticks: nbt_i32(nbt, "progress_ticks").unwrap_or(0).max(0) as u32,
        input_charges: nbt_i32(nbt, "input_charges").unwrap_or(0).max(0) as u32,
        output_charges: nbt_i32(nbt, "output_charges").unwrap_or(0).max(0) as u32,
        active: nbt_bool(nbt, "active").unwrap_or(false),
    }
}

pub fn save_oxidizer(nbt: &mut Compound, s: &FuelOxidizerState) {
    set_i32(nbt, "progress_ticks", s.progress_ticks as i32);
    set_i32(nbt, "input_charges", s.input_charges as i32);
    set_i32(nbt, "output_charges", s.output_charges as i32);
    set_bool(nbt, "active", s.active);
}

pub fn load_scissor(nbt: &Compound) -> ScissorPistonState {
    ScissorPistonState {
        extension: nbt_i32(nbt, "extension").unwrap_or(0),
        target_extension: nbt_i32(nbt, "target_extension").unwrap_or(0),
    }
}

pub fn save_scissor(nbt: &mut Compound, s: &ScissorPistonState) {
    set_i32(nbt, "extension", s.extension);
    set_i32(nbt, "target_extension", s.target_extension);
}
