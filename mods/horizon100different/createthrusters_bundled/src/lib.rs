//! Horizon port of Create Gadgets & Gizmos Bundled (`createthrusters_bundled`).
//!
//! Asset policy: `ARR_USE_JAR` — 100% clean-room Rust implementation, zero upstream assets bundled.
//! Pure domain rules live in `rules.rs` (zero Horizon types); Horizon host glue lives here and in `game.rs`.

pub mod rules;
mod game;

use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const NS: &str = rules::MOD_ID;

/// Shared runtime state across hooks and Parts.
#[derive(Default)]
pub struct State {
    /// Per-player pending linker origin for `contraption_network_linker`.
    linker_origins: Mutex<HashMap<u128, [i32; 3]>>,
    /// Per-player scorching fuel cooldown tick counters (slot index -> elapsed ticks).
    scorch_ticks: Mutex<HashMap<(u128, usize), u32>>,
}

#[derive(Default)]
pub struct CreatethrustersBundled {
    s: Arc<State>,
}

// --- Commands ---

pub const COMMANDS: &[&str] = &[
    "createthrusters info",
    "createthrusters thruster <throttle:integer> <tier:integer>",
    "createthrusters focused <throttle:integer> <tier:integer>",
    "createthrusters fuel <fuel:id>",
    "createthrusters alternator <rpm:integer>",
    "createthrusters motor <rpm:integer>",
    "createthrusters battery <blocks:integer>",
    "createthrusters tank <blocks:integer>",
    "createthrusters mass <block:id>",
    "createthrusters graph <nodes:integer>",
];

fn arg_i32(cmd: &CommandInvocation, name: &str) -> Option<i32> {
    match cmd.argument(name)? {
        CommandArgumentValue::Integer(v) => Some(*v),
        _ => None,
    }
}

fn arg_id(cmd: &CommandInvocation, name: &str) -> Option<String> {
    match cmd.argument(name)? {
        CommandArgumentValue::Id(s) => Some(s.to_string()),
        CommandArgumentValue::String(s) => Some(s.clone()),
        _ => None,
    }
}

/// Evaluate a `createthrusters` command into a response string. Pure wrt host so tests can assert exact output.
pub fn eval_command(cmd: &CommandInvocation) -> Option<String> {
    let words: Vec<&str> = cmd.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"createthrusters") {
        return None;
    }
    let out = match words.as_slice() {
        ["createthrusters", "info"] => format!(
            "Create Gadgets & Gizmos Bundled ({NS}): {} blocks, {} items, {} fuel profiles | base thrust={} airflow={} fuel={}mB/t max_battery={}FE",
            rules::BLOCK_COUNT,
            rules::ITEM_COUNT,
            rules::DEFAULT_FUEL_PROFILES.len(),
            rules::THRUSTER_BASE_THRUST,
            rules::THRUSTER_BASE_AIRFLOW,
            rules::THRUSTER_BASE_FUEL_USE_PER_TICK,
            rules::SMART_BATTERY_FULL_CAPACITY,
        ),
        ["createthrusters", "thruster"] => {
            let throttle = arg_i32(cmd, "throttle")?.clamp(0, 100);
            let tier = arg_i32(cmd, "tier")?.clamp(0, 4) as u8;
            let (thrust, fuel, _) = rules::compute_thruster_summary(throttle, tier, false);
            let airflow = rules::THRUSTER_BASE_AIRFLOW * (f64::from(throttle) / 100.0);
            format!(
                "Thruster ({throttle}% T{tier}): thrust={thrust:.1} fuel={fuel:.2}mB/t airflow={airflow:.1}"
            )
        }
        ["createthrusters", "focused"] => {
            let throttle = arg_i32(cmd, "throttle")?.clamp(0, 100);
            let tier = arg_i32(cmd, "tier")?.clamp(0, 4) as u8;
            let (thrust, _, fe) = rules::compute_thruster_summary(throttle, tier, true);
            format!("Focused Thruster ({throttle}% T{tier}): thrust={thrust:.1} fe={fe}FE/t")
        }
        ["createthrusters", "fuel"] => {
            let id = arg_id(cmd, "fuel")?;
            match rules::lookup_fuel_profile(&id) {
                Some(p) => format!(
                    "Fuel {id}: burn={}t weight={:.2} propulsion={:.3} oxidized={} infinite={}",
                    p.burn_time_ticks, p.weight, p.propulsion, p.oxidized, p.infinite_burn
                ),
                None => format!("Unknown fuel profile: {id}"),
            }
        }
        ["createthrusters", "alternator"] => {
            let rpm = arg_i32(cmd, "rpm")?;
            let fe = rules::alternator_fe_per_tick(f64::from(rpm));
            let su = rules::alternator_stress_impact(f64::from(rpm));
            format!("Alternator ({rpm} RPM): output={fe}FE/t stress={su:.1}SU")
        }
        ["createthrusters", "motor"] => {
            let rpm = arg_i32(cmd, "rpm")?;
            let fe = rules::motor_energy_consumption(f64::from(rpm));
            let cap = rules::motor_stress_capacity_base(f64::from(rpm.abs()));
            format!("Industrial Motor ({rpm} RPM): cost={fe}FE/t capacity_per_rpm={cap:.2}SU")
        }
        ["createthrusters", "battery"] => {
            let blocks = arg_i32(cmd, "blocks")?.max(1) as u32;
            let cap = rules::smart_battery_capacity(blocks);
            format!("Smart Battery ({blocks} blocks): capacity={cap}FE")
        }
        ["createthrusters", "tank"] => {
            let blocks = arg_i32(cmd, "blocks")?.max(1) as u32;
            let cap = rules::smart_tank_capacity_mb(blocks);
            format!("Smart Tank ({blocks} blocks): capacity={cap}mB")
        }
        ["createthrusters", "mass"] => {
            let id = arg_id(cmd, "block")?;
            match rules::block_mass(&id) {
                Some(m) => format!("Block {id}: mass={m}"),
                None => format!("Unknown block mass: {id}"),
            }
        }
        ["createthrusters", "graph"] => {
            let nodes = arg_i32(cmd, "nodes")?.max(0) as usize;
            let ok = nodes <= rules::ADVANCED_CONTROLLER_MAX_NODES;
            format!(
                "Controller Graph ({nodes}/{} nodes): {}",
                rules::ADVANCED_CONTROLLER_MAX_NODES,
                if ok { "valid" } else { "exceeds_limit" }
            )
        }
        _ => return None,
    };
    Some(out)
}

// --- Block entity parts ---

fn block_entity_state_summary(id: &str, state: &rules::ThrusterState) -> String {
    format!(
        "{id}: enabled={} mode={} throttle={:.0}% T{} proc={}:T{} thrust={:.1} fuel={:.0}/{:.0}mB solid={}t fe={}/{}",
        state.enabled,
        state.mode.as_str(),
        state.throttle * 100.0,
        state.propulsion_tier,
        state.processing_type.as_str(),
        state.processing_tier,
        state.effective_thrust(),
        state.fuel_mb,
        state.fuel_capacity_mb,
        state.solid_fuel_ticks,
        state.energy_fe,
        state.energy_capacity_fe,
    )
}

/// Apply an item click onto a thruster state. Returns `(consumed, message)` if handled.
fn apply_thruster_item(t: &mut rules::ThrusterState, item_id: &str) -> Option<(bool, String)> {
    match item_id {
        "createthrusters_bundled:propulsion_upgrade_t1" => {
            t.set_propulsion_tier(1);
            Some((true, "Installed Propulsion Upgrade T1 (2x thrust)".into()))
        }
        "createthrusters_bundled:propulsion_upgrade_t2" => {
            t.set_propulsion_tier(2);
            Some((true, "Installed Propulsion Upgrade T2 (4x thrust)".into()))
        }
        "createthrusters_bundled:propulsion_upgrade_t3" => {
            t.set_propulsion_tier(3);
            Some((true, "Installed Propulsion Upgrade T3 (8x thrust)".into()))
        }
        "createthrusters_bundled:propulsion_upgrade_t4" => {
            t.set_propulsion_tier(4);
            Some((true, "Installed Propulsion Upgrade T4 (16x thrust)".into()))
        }
        "createthrusters_bundled:processing_upgrade_smelting_t1" => {
            t.set_processing_upgrade(rules::ProcessingUpgradeType::Smelting, 1);
            Some((true, "Installed Smelting Upgrade T1".into()))
        }
        "createthrusters_bundled:processing_upgrade_smelting_t2" => {
            t.set_processing_upgrade(rules::ProcessingUpgradeType::Smelting, 2);
            Some((true, "Installed Smelting Upgrade T2".into()))
        }
        "createthrusters_bundled:processing_upgrade_smelting_t3" => {
            t.set_processing_upgrade(rules::ProcessingUpgradeType::Smelting, 3);
            Some((true, "Installed Smelting Upgrade T3".into()))
        }
        "createthrusters_bundled:processing_upgrade_smelting_t4" => {
            t.set_processing_upgrade(rules::ProcessingUpgradeType::Smelting, 4);
            Some((true, "Installed Smelting Upgrade T4".into()))
        }
        "createthrusters_bundled:processing_upgrade_smoking_t1" => {
            t.set_processing_upgrade(rules::ProcessingUpgradeType::Smoking, 1);
            Some((true, "Installed Smoking Upgrade T1".into()))
        }
        "createthrusters_bundled:processing_upgrade_smoking_t2" => {
            t.set_processing_upgrade(rules::ProcessingUpgradeType::Smoking, 2);
            Some((true, "Installed Smoking Upgrade T2".into()))
        }
        "createthrusters_bundled:processing_upgrade_smoking_t3" => {
            t.set_processing_upgrade(rules::ProcessingUpgradeType::Smoking, 3);
            Some((true, "Installed Smoking Upgrade T3".into()))
        }
        "createthrusters_bundled:processing_upgrade_smoking_t4" => {
            t.set_processing_upgrade(rules::ProcessingUpgradeType::Smoking, 4);
            Some((true, "Installed Smoking Upgrade T4".into()))
        }
        "createthrusters_bundled:processing_upgrade_haunting_t1" => {
            t.set_processing_upgrade(rules::ProcessingUpgradeType::Haunting, 1);
            Some((true, "Installed Haunting Upgrade T1".into()))
        }
        "createthrusters_bundled:processing_upgrade_haunting_t2" => {
            t.set_processing_upgrade(rules::ProcessingUpgradeType::Haunting, 2);
            Some((true, "Installed Haunting Upgrade T2".into()))
        }
        "createthrusters_bundled:processing_upgrade_haunting_t3" => {
            t.set_processing_upgrade(rules::ProcessingUpgradeType::Haunting, 3);
            Some((true, "Installed Haunting Upgrade T3".into()))
        }
        "createthrusters_bundled:processing_upgrade_haunting_t4" => {
            t.set_processing_upgrade(rules::ProcessingUpgradeType::Haunting, 4);
            Some((true, "Installed Haunting Upgrade T4".into()))
        }
        "createthrusters_bundled:thruster_lense" => {
            t.mode = rules::ThrusterMode::Focused;
            Some((false, "Switched thruster to Focused/Beam mode (1.5x thrust)".into()))
        }
        "createthrusters_bundled:oxidized_creative_blaze_cake" => {
            t.infinite_solid_fuel = true;
            t.oxidized_propellant = true;
            t.fuel_propulsion = 1.5;
            Some((true, "Loaded Oxidized Creative Blaze Cake (infinite burn, 1.5x oxidized)".into()))
        }
        "minecraft:lava_bucket" => {
            t.fuel_mb = (t.fuel_mb + 1_000.0).min(rules::THRUSTER_FUEL_CAPACITY_MB);
            t.fuel_propulsion = 1.0;
            t.fuel_weight = 1.0;
            t.oxidized_propellant = false;
            Some((false, format!("Refueled +1000mB lava ({:.0}/{}mB)", t.fuel_mb, rules::THRUSTER_FUEL_CAPACITY_MB)))
        }
        "createthrusters_bundled:diagnostic_tablet" => {
            Some((false, block_entity_state_summary("Thruster", t)))
        }
        other => {
            if let Some(profile) = rules::lookup_fuel_profile(other) {
                if profile.infinite_burn {
                    t.infinite_solid_fuel = true;
                    t.oxidized_propellant = profile.oxidized;
                    t.fuel_propulsion = profile.propulsion;
                    return Some((true, format!("Loaded infinite fuel {other}")));
                }
                if profile.burn_time_ticks > 0 {
                    t.solid_fuel_ticks = t.solid_fuel_ticks.saturating_add(profile.burn_time_ticks);
                    t.oxidized_propellant = profile.oxidized;
                    t.fuel_propulsion = profile.propulsion;
                    t.fuel_weight = profile.weight;
                    return Some((
                        true,
                        format!("Loaded {other} (+{}t solid fuel, total {}t)", profile.burn_time_ticks, t.solid_fuel_ticks),
                    ));
                }
            }
            None
        }
    }
}

fn is_block_at(host: &mut dyn ServerHost, pos: [i32; 3], target_id: &str) -> bool {
    let dim = host.dimension().to_string();
    let Some(level) = host.level(&dim) else {
        return false;
    };
    level
        .block_state(&*host, pos)
        .is_some_and(|st| st.block().id(&*host) == target_id)
}

fn with_be_nbt<R>(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    f: impl FnOnce(&mut Compound) -> R,
) -> Option<R> {
    let dim = host.dimension().to_string();
    let level = host.level(&dim)?;
    let be = host.block_entity(level, pos)?;
    let mut nbt = be.data(&*host)?;
    let res = f(&mut nbt);
    let _ = be.replace_data(host, nbt);
    Some(res)
}

fn with_be_nbt_if_some<R>(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    f: impl FnOnce(&mut Compound) -> Option<R>,
) -> Option<R> {
    let dim = host.dimension().to_string();
    let level = host.level(&dim)?;
    let be = host.block_entity(level, pos)?;
    let mut nbt = be.data(&*host)?;
    let res = f(&mut nbt)?;
    let _ = be.replace_data(host, nbt);
    Some(res)
}

pub struct ThrusterPart;

#[mod_api::horizon_part]
impl BlockPart for ThrusterPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let sneaking = host
            .player(player)
            .and_then(|p| p.entity().is_crouching(&*host))
            .unwrap_or(false);
        let msg = with_be_nbt(host, pos, |nbt| {
            let mut t = game::load_thruster(nbt);
            if sneaking {
                t.mode = t.mode.next();
            } else {
                t.enabled = !t.enabled;
                if t.throttle <= 0.0 {
                    t.throttle = 1.0;
                }
            }
            game::save_thruster(nbt, &t);
            block_entity_state_summary("Thruster", &t)
        })?;
        game::tell(host, player, msg);
        Some(InteractionResult::Success)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let item = game::item_id(&*host, event.click.stack?);
        let res = with_be_nbt_if_some(host, pos, |nbt| {
            let mut t = game::load_thruster(nbt);
            let out = apply_thruster_item(&mut t, &item)?;
            game::save_thruster(nbt, &t);
            Some(out)
        })?;
        game::tell(host, player, res.1);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ThrusterPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, _host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let mut t = game::load_thruster(&event.entity.nbt);
        if t.step_tick() {
            game::save_thruster(&mut event.entity.nbt, &t);
        }
    }
}

pub struct RcsThrusterPart;

#[mod_api::horizon_part]
impl BlockPart for RcsThrusterPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let creative = event.state.block().id(&*host) == "createthrusters_bundled:creative_rcs_thruster";
        let msg = with_be_nbt(host, pos, |nbt| {
            let mut s = game::load_rcs(nbt, creative);
            s.powered = !s.powered;
            game::save_rcs(nbt, &s);
            format!(
                "RCS Thruster ({}): powered={} thrust={:.1}pN",
                if creative { "creative" } else { "standard" },
                s.powered,
                s.thrust()
            )
        })?;
        game::tell(host, player, msg);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for RcsThrusterPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = false;
    }
}

pub struct FuelOxidizerPart;

#[mod_api::horizon_part]
impl BlockPart for FuelOxidizerPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let (gave, msg) = with_be_nbt(host, pos, |nbt| {
            let mut s = game::load_oxidizer(nbt);
            let mut gave = false;
            if s.output_charges > 0 {
                s.output_charges -= 1;
                gave = true;
            }
            game::save_oxidizer(nbt, &s);
            let msg = format!(
                "Fuel Oxidizer: active={} in={} out={} progress={}/{}t",
                s.active,
                s.input_charges,
                s.output_charges,
                s.progress_ticks,
                rules::OXIDIZER_PROCESS_TICKS
            );
            (gave, msg)
        })?;
        if gave {
            let item = Identifier::parse("createthrusters_bundled:oxidized_solid_fuel")
                .ok()
                .and_then(|id| host.item_key(&id));
            if let (Some(k), Some(p)) = (item, host.player(player))
                && let Some(stack) = ItemStack::new(k, 1)
            {
                let _ = p.give_stack(host, stack);
            }
        }
        game::tell(host, player, msg);
        Some(InteractionResult::Success)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let item = game::item_id(&*host, event.click.stack?);
        if !matches!(
            item.as_str(),
            "minecraft:coal" | "minecraft:charcoal" | "minecraft:blaze_powder" | "minecraft:blaze_rod"
        ) {
            return None;
        }
        let pos = event.click.pos;
        let player = event.click.player;
        let msg = with_be_nbt(host, pos, |nbt| {
            let mut s = game::load_oxidizer(nbt);
            s.input_charges = s.input_charges.saturating_add(1);
            s.active = true;
            game::save_oxidizer(nbt, &s);
            format!(
                "Fuel Oxidizer: queued {item} (in={} out={} progress={}/{}t)",
                s.input_charges,
                s.output_charges,
                s.progress_ticks,
                rules::OXIDIZER_PROCESS_TICKS
            )
        })?;
        game::tell(host, player, msg);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for FuelOxidizerPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, _host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let mut s = game::load_oxidizer(&event.entity.nbt);
        let before = s;
        let _ = s.tick();
        if s != before {
            game::save_oxidizer(&mut event.entity.nbt, &s);
        }
    }
}

pub struct AlternatorPart;

#[mod_api::horizon_part]
impl BlockPart for AlternatorPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let msg = with_be_nbt(host, pos, |nbt| {
            let mut s = game::load_alternator(nbt);
            s.rpm = match s.rpm as i32 {
                0 => 64.0,
                64 => 128.0,
                128 => 256.0,
                _ => 0.0,
            };
            game::save_alternator(nbt, &s);
            format!(
                "Alternator: rpm={:.0} output={}FE/t stress={:.1}SU stored={}/{}FE",
                s.rpm,
                rules::alternator_fe_per_tick(s.rpm),
                rules::alternator_stress_impact(s.rpm),
                s.stored_fe,
                rules::ALTERNATOR_CAPACITY
            )
        })?;
        game::tell(host, player, msg);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for AlternatorPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, _host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let mut s = game::load_alternator(&event.entity.nbt);
        let before = s;
        let _ = s.tick();
        if s != before {
            game::save_alternator(&mut event.entity.nbt, &s);
        }
    }
}

pub struct IndustrialMotorPart;

#[mod_api::horizon_part]
impl BlockPart for IndustrialMotorPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let sneaking = host
            .player(player)
            .and_then(|p| p.entity().is_crouching(&*host))
            .unwrap_or(false);
        let msg = with_be_nbt(host, pos, |nbt| {
            let mut s = game::load_motor(nbt);
            if sneaking {
                s.target_rpm = match s.target_rpm as i32 {
                    64 => 128.0,
                    128 => 192.0,
                    192 => 256.0,
                    256 => -128.0,
                    _ => 64.0,
                };
            } else {
                s.enabled = !s.enabled;
            }
            game::save_motor(nbt, &s);
            format!(
                "Industrial Motor: enabled={} target={:.0}RPM cost={}FE/t stored={}/{}FE",
                s.enabled,
                s.target_rpm,
                rules::motor_energy_consumption(s.target_rpm),
                s.stored_fe,
                rules::ELECTRIC_MOTOR_CAPACITY
            )
        })?;
        game::tell(host, player, msg);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for IndustrialMotorPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, _host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let mut s = game::load_motor(&event.entity.nbt);
        let before = s;
        let _ = s.tick();
        if s != before {
            game::save_motor(&mut event.entity.nbt, &s);
        }
    }
}

pub struct SmartBatteryPart;

#[mod_api::horizon_part]
impl BlockPart for SmartBatteryPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let dim = host.dimension().to_string();
        let neighbors = {
            let level = host.level(&dim)?;
            let mut count = 1u32;
            for d in [
                [1, 0, 0],
                [-1, 0, 0],
                [0, 1, 0],
                [0, -1, 0],
                [0, 0, 1],
                [0, 0, -1],
            ] {
                let np = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
                if let Some(st) = level.block_state(&*host, np)
                    && st.block().id(&*host) == "createthrusters_bundled:smart_battery"
                {
                    count += 1;
                }
            }
            count
        };
        let msg = with_be_nbt(host, pos, |nbt| {
            let mut s = game::load_battery(nbt);
            s.block_count = s.block_count.max(neighbors);
            game::save_battery(nbt, &s);
            format!(
                "Smart Battery ({} blocks): {}/{}FE ({:.1}%)",
                s.block_count,
                s.energy,
                s.capacity(),
                s.fill_ratio() * 100.0
            )
        })?;
        game::tell(host, player, msg);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for SmartBatteryPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = false;
    }
}

pub struct GyroscopeLinkPart;

#[mod_api::horizon_part]
impl BlockPart for GyroscopeLinkPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let msg = with_be_nbt(host, pos, |nbt| {
            let s = game::load_gyro(pos, nbt);
            format!(
                "Gyroscope Link: linked={:?} pitch={:.1} roll={:.1} yaw={:.1} age={}t",
                s.linked_pos, s.pitch_deg, s.roll_deg, s.yaw_deg, s.ticks_since_update
            )
        })?;
        game::tell(host, player, msg);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for GyroscopeLinkPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, _host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let mut s = game::load_gyro(event.pos, &event.entity.nbt);
        let before = s;
        let _ = s.tick();
        if s != before {
            game::save_gyro(&mut event.entity.nbt, &s);
        }
    }
}

pub struct BearingPart;

#[mod_api::horizon_part]
impl BlockPart for BearingPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let msg = with_be_nbt(host, pos, |nbt| {
            let mut s = game::load_bearing(nbt);
            let next = match s.target_deg.round() as i32 {
                -90 => -45.0,
                -45 => 0.0,
                0 => 45.0,
                45 => 90.0,
                _ => -90.0,
            };
            s.set_target(next);
            game::save_bearing(nbt, &s);
            format!(
                "Servo Bearing: current={:.1}deg target={:.1}deg (debounce={}t)",
                s.current_deg, s.target_deg, s.debounce_counter
            )
        })?;
        game::tell(host, player, msg);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for BearingPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, _host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let mut s = game::load_bearing(&event.entity.nbt);
        let before = s;
        let _ = s.tick();
        if s != before {
            game::save_bearing(&mut event.entity.nbt, &s);
        }
    }
}

pub struct ScissorPistonPart;

#[mod_api::horizon_part]
impl BlockPart for ScissorPistonPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let msg = with_be_nbt(host, pos, |nbt| {
            let mut s = game::load_scissor(nbt);
            let next = match s.target_extension {
                0 => 4,
                4 => 8,
                8 => 16,
                16 => rules::SCISSOR_PISTON_MAX_RANGE,
                _ => 0,
            };
            s.set_target(next);
            game::save_scissor(nbt, &s);
            format!(
                "Scissor Piston: extension={}/{} (target={})",
                s.extension,
                rules::SCISSOR_PISTON_MAX_RANGE,
                s.target_extension
            )
        })?;
        game::tell(host, player, msg);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ScissorPistonPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, _host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let mut s = game::load_scissor(&event.entity.nbt);
        let before = s;
        let _ = s.step();
        if s != before {
            game::save_scissor(&mut event.entity.nbt, &s);
        }
    }
}

// --- Item parts ---

pub struct ScorchingFuelPart(pub Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for ScorchingFuelPart {
    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        let Some(p) = host.players().acting_player() else { return };
        let player = p.uuid();
        let slot = usize::try_from(event.slot).unwrap_or(0);
        let in_water = p.entity().is_in_water(&*host).unwrap_or(false);
        let key = (player, slot);
        let (elapsed, step) = {
            let mut map = self.0.scorch_ticks.lock().unwrap_or_else(|e| e.into_inner());
            let prev = map.get(&key).copied().unwrap_or(0);
            let (next, step) = rules::step_scorching_fuel(prev, in_water);
            if step.cooled {
                map.remove(&key);
            } else {
                map.insert(key, next);
            }
            (next, step)
        };
        if step.cooled {
            let cooled_key = Identifier::parse("createthrusters_bundled:oxidized_solid_fuel")
                .ok()
                .and_then(|id| host.item_key(&id));
            if let Some(cooled_key) = cooled_key
                && let Some(cooled_stack) = ItemStack::new(cooled_key, 1)
            {
                let hot_res = ItemResource::of(event.stack);
                let cooled_res = ItemResource::of(&cooled_stack);
                let count = event.stack.count();
                if let Some(items) = p.entity().capability(host, &ENTITY_ITEMS, ()) {
                    let _ = host.transaction(|host, tx| {
                        let removed = items.extract(host, tx, slot, &hot_res, count);
                        if removed > 0 {
                            let _ = items.insert(host, tx, slot, &cooled_res, removed);
                        }
                        Ok::<(), ()>(())
                    });
                }
                let _ = p.tell(
                    host,
                    Text::literal(if in_water {
                        "Scorching Oxidized Solid Fuel quenched in water!"
                    } else {
                        "Scorching Oxidized Solid Fuel has cooled."
                    }),
                );
            }
        } else if step.inflict_fire_damage && elapsed > 0 {
            let _ = p.entity().hurt(
                host,
                "minecraft:on_fire",
                rules::SCORCH_FIRE_DAMAGE,
                None,
                None,
            );
        }
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        event.lines.push((
            Text::literal("Hot! Cools in 30s (600t) or instantly in water."),
            0xFFFF5555,
        ));
    }
}

pub struct DiagnosticTabletPart;

#[mod_api::horizon_part]
impl ItemPart for DiagnosticTabletPart {
    fn use_item(&self, host: HostSide<'_>, _event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.players().acting_player()?.uuid();
        game::tell(
            host,
            player,
            format!(
                "Smart Tablet: {} blocks | {} items | {} fuel profiles | max thruster T4={:.0} | max battery={}FE",
                rules::BLOCK_COUNT,
                rules::ITEM_COUNT,
                rules::DEFAULT_FUEL_PROFILES.len(),
                rules::THRUSTER_BASE_THRUST * rules::propulsion_upgrade_multiplier(4),
                rules::SMART_BATTERY_FULL_CAPACITY,
            ),
        );
        Some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        event.lines.push((
            Text::literal("Right-click a thruster/machine for telemetry."),
            0xFFAAAAAA,
        ));
    }
}

pub struct NetworkLinkerPart(pub Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for NetworkLinkerPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = event.player;
        let clicked = event.pos;
        let prev = {
            let mut map = self.0.linker_origins.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(origin) = map.remove(&player) {
                Some(origin)
            } else {
                map.insert(player, clicked);
                None
            }
        };
        match prev {
            None => {
                game::tell(
                    host,
                    player,
                    format!(
                        "Selected link origin [{}, {}, {}]. Right-click a Gyroscope Link within {} blocks.",
                        clicked[0], clicked[1], clicked[2], rules::GYROSCOPE_LINK_RANGE
                    ),
                );
            }
            Some(origin) => {
                if !rules::GyroscopeLinkState::is_within_range(origin, clicked) {
                    game::tell(
                        host,
                        player,
                        format!(
                            "Out of range! Max gyroscope link distance is {} blocks.",
                            rules::GYROSCOPE_LINK_RANGE
                        ),
                    );
                } else if !is_block_at(host, clicked, "createthrusters_bundled:gyroscope_link") {
                    game::tell(
                        host,
                        player,
                        "Target is not a Gyroscope Link block.",
                    );
                } else {
                    let ok = with_be_nbt_if_some(host, clicked, |nbt| {
                        let mut g = game::load_gyro(clicked, nbt);
                        if g.try_link(origin) {
                            game::save_gyro(nbt, &g);
                            Some(())
                        } else {
                            None
                        }
                    })
                    .is_some();
                    if ok {
                        game::tell(
                            host,
                            player,
                            format!(
                                "Linked [{}, {}, {}] -> [{}, {}, {}].",
                                clicked[0], clicked[1], clicked[2], origin[0], origin[1], origin[2]
                            ),
                        );
                    } else {
                        game::tell(
                            host,
                            player,
                            "Target is not a Gyroscope Link block.",
                        );
                    }
                }
            }
        }
        Some(InteractionResult::SuccessServer)
    }
}

pub struct EntityLauncherPart;

#[mod_api::horizon_part]
impl ItemPart for EntityLauncherPart {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        event.lines.push((
            Text::literal(format!(
                "Max knockback: {:.1} | Grapple cap: {:.2} blocks/t",
                rules::ENTITY_LAUNCHER_MAX_KNOCKBACK,
                rules::ENTITY_LAUNCHER_GRAPPLE_MAX_VEL
            )),
            0xFFAAAAAA,
        ));
    }
}

// --- Hooks ---

#[mod_api::horizon_mod]
impl Hooks for CreatethrustersBundled {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = &self.s;

        // Block entity types — attach BlockEntityPart ONLY (never double-attach r.block_part!).
        let thruster_be = r
            .block_entity_type("thruster")
            .blocks(&["createthrusters_bundled:thruster"])
            .build();
        let _ = r.block_entity_part(&thruster_be, ThrusterPart);

        let rcs_be = r
            .block_entity_type("rcs_thruster")
            .blocks(&[
                "createthrusters_bundled:rcs_thruster",
                "createthrusters_bundled:creative_rcs_thruster",
            ])
            .build();
        let _ = r.block_entity_part(&rcs_be, RcsThrusterPart);

        let oxidizer_be = r
            .block_entity_type("fuel_oxidizer")
            .blocks(&["createthrusters_bundled:fuel_oxidizer"])
            .build();
        let _ = r.block_entity_part(&oxidizer_be, FuelOxidizerPart);

        let alternator_be = r
            .block_entity_type("alternator")
            .blocks(&["createthrusters_bundled:alternator"])
            .build();
        let _ = r.block_entity_part(&alternator_be, AlternatorPart);

        let motor_be = r
            .block_entity_type("industrial_motor")
            .blocks(&["createthrusters_bundled:industrial_motor"])
            .build();
        let _ = r.block_entity_part(&motor_be, IndustrialMotorPart);

        let battery_be = r
            .block_entity_type("smart_battery")
            .blocks(&["createthrusters_bundled:smart_battery"])
            .build();
        let _ = r.block_entity_part(&battery_be, SmartBatteryPart);

        let gyro_be = r
            .block_entity_type("gyroscope_link")
            .blocks(&["createthrusters_bundled:gyroscope_link"])
            .build();
        let _ = r.block_entity_part(&gyro_be, GyroscopeLinkPart);

        let bearing_be = r
            .block_entity_type("servo_bearing")
            .blocks(&[
                "createthrusters_bundled:thruster_bearing",
                "createthrusters_bundled:aileron_bearing",
                "createthrusters_bundled:vector_bearing",
            ])
            .build();
        let _ = r.block_entity_part(&bearing_be, BearingPart);

        let scissor_be = r
            .block_entity_type("scissor_piston")
            .blocks(&["createthrusters_bundled:scissor_piston"])
            .build();
        let _ = r.block_entity_part(&scissor_be, ScissorPistonPart);

        // Item parts
        let scorching = r.item_key("createthrusters_bundled:scorching_oxidized_solid_fuel");
        r.item_part(scorching, ScorchingFuelPart(s.clone()));

        let tablet = r.item_key("createthrusters_bundled:diagnostic_tablet");
        r.item_part(tablet, DiagnosticTabletPart);

        let linker = r.item_key("createthrusters_bundled:contraption_network_linker");
        r.item_part(linker, NetworkLinkerPart(s.clone()));

        let launcher = r.item_key("createthrusters_bundled:entity_launcher");
        r.item_part(launcher, EntityLauncherPart);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        match eval_command(event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    fn cmd(literals: &[&str], args: Vec<(&str, CommandArgumentValue)>) -> CommandInvocation {
        CommandInvocation::new(
            literals.iter().map(|s| s.to_string()).collect(),
            args.into_iter()
                .map(|(k, v)| CommandArgument::new(k.to_string(), v))
                .collect(),
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        )
    }

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            "createthrusters_bundled",
            Box::new(CreatethrustersBundled::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert_eq!(COMMANDS.len(), 10);
        });
    }

    #[test]
    fn command_info_and_math_readouts() {
        let info = eval_command(&cmd(&["createthrusters", "info"], vec![])).unwrap();
        assert!(info.contains("51 blocks"));
        assert!(info.contains("37 items"));
        assert!(info.contains("5000000000FE"));

        let thr = eval_command(&cmd(
            &["createthrusters", "thruster"],
            vec![
                ("throttle", CommandArgumentValue::Integer(100)),
                ("tier", CommandArgumentValue::Integer(4)),
            ],
        ))
        .unwrap();
        assert!(thr.contains("thrust=14400.0"), "{thr}");

        let foc = eval_command(&cmd(
            &["createthrusters", "focused"],
            vec![
                ("throttle", CommandArgumentValue::Integer(100)),
                ("tier", CommandArgumentValue::Integer(0)),
            ],
        ))
        .unwrap();
        assert!(foc.contains("thrust=1350.0"), "{foc}");
        assert!(foc.contains("fe=30FE/t"), "{foc}");

        let alt = eval_command(&cmd(
            &["createthrusters", "alternator"],
            vec![("rpm", CommandArgumentValue::Integer(256))],
        ))
        .unwrap();
        assert!(alt.contains("output=5000FE/t"), "{alt}");

        let mot = eval_command(&cmd(
            &["createthrusters", "motor"],
            vec![("rpm", CommandArgumentValue::Integer(256))],
        ))
        .unwrap();
        assert!(mot.contains("cost=5883FE/t"), "{mot}");

        let bat = eval_command(&cmd(
            &["createthrusters", "battery"],
            vec![("blocks", CommandArgumentValue::Integer(81))],
        ))
        .unwrap();
        assert!(bat.contains("capacity=5000000000FE"), "{bat}");

        let tank = eval_command(&cmd(
            &["createthrusters", "tank"],
            vec![("blocks", CommandArgumentValue::Integer(4))],
        ))
        .unwrap();
        assert!(tank.contains("capacity=64000mB"), "{tank}");

        let fuel = eval_command(&cmd(
            &["createthrusters", "fuel"],
            vec![(
                "fuel",
                CommandArgumentValue::Id(
                    Identifier::parse("createthrusters_bundled:oxidized_solid_fuel").unwrap(),
                ),
            )],
        ))
        .unwrap();
        assert!(fuel.contains("burn=3200t"), "{fuel}");
        assert!(fuel.contains("oxidized=true"), "{fuel}");

        let mass = eval_command(&cmd(
            &["createthrusters", "mass"],
            vec![(
                "block",
                CommandArgumentValue::Id(
                    Identifier::parse("createthrusters_bundled:acc_display_half_panel").unwrap(),
                ),
            )],
        ))
        .unwrap();
        assert!(mass.contains("mass=0.025"), "{mass}");

        let g_ok = eval_command(&cmd(
            &["createthrusters", "graph"],
            vec![("nodes", CommandArgumentValue::Integer(512))],
        ))
        .unwrap();
        assert!(g_ok.contains("valid"), "{g_ok}");

        let g_bad = eval_command(&cmd(
            &["createthrusters", "graph"],
            vec![("nodes", CommandArgumentValue::Integer(513))],
        ))
        .unwrap();
        assert!(g_bad.contains("exceeds_limit"), "{g_bad}");

        assert!(eval_command(&cmd(&["other", "info"], vec![])).is_none());
    }

    #[test]
    fn nbt_roundtrips_for_all_block_entities() {
        let mut nbt = Compound::new();
        let mut t = rules::ThrusterState::default();
        t.enabled = true;
        t.set_throttle(0.75);
        t.mode = rules::ThrusterMode::Focused;
        t.set_propulsion_tier(3);
        t.set_processing_upgrade(rules::ProcessingUpgradeType::Smelting, 2);
        t.fuel_mb = 12_345.0;
        t.energy_fe = 45_000;
        game::save_thruster(&mut nbt, &t);
        let t2 = game::load_thruster(&nbt);
        assert_eq!(t, t2);

        let mut bat = rules::SmartBatteryState { block_count: 27, energy: 987_654_321 };
        game::save_battery(&mut nbt, &bat);
        assert_eq!(bat, game::load_battery(&nbt));
        bat.receive(1_000);

        let alt = rules::AlternatorState { rpm: 128.0, stored_fe: 2500, last_generated_fe: 2500 };
        game::save_alternator(&mut nbt, &alt);
        assert_eq!(alt, game::load_alternator(&nbt));

        let mot = rules::IndustrialMotorState { enabled: true, target_rpm: 192.0, stored_fe: 4000, active: true, last_consumption_fe: 4413 };
        game::save_motor(&mut nbt, &mot);
        assert_eq!(mot, game::load_motor(&nbt));

        let ox = rules::FuelOxidizerState { progress_ticks: 42, input_charges: 3, output_charges: 1, active: true };
        game::save_oxidizer(&mut nbt, &ox);
        assert_eq!(ox, game::load_oxidizer(&nbt));

        let mut br = rules::BearingState::default();
        br.set_target(45.0);
        br.current_deg = 12.5;
        game::save_bearing(&mut nbt, &br);
        assert_eq!(br, game::load_bearing(&nbt));

        let mut gy = rules::GyroscopeLinkState::default();
        gy.origin = [1, 2, 3];
        assert!(gy.try_link([10, 20, 30]));
        gy.push_orientation(15.0, -20.0, 180.0);
        game::save_gyro(&mut nbt, &gy);
        assert_eq!(gy, game::load_gyro([1, 2, 3], &nbt));

        let sc = rules::ScissorPistonState { extension: 7, target_extension: 16 };
        game::save_scissor(&mut nbt, &sc);
        assert_eq!(sc, game::load_scissor(&nbt));
    }

    #[test]
    fn thruster_item_interaction_rules() {
        let mut t = rules::ThrusterState::default();
        let (_, msg) = apply_thruster_item(&mut t, "createthrusters_bundled:propulsion_upgrade_t4").unwrap();
        assert!(msg.contains("16x"));
        assert_eq!(t.propulsion_tier, 4);

        let (_, _) = apply_thruster_item(&mut t, "createthrusters_bundled:oxidized_solid_fuel").unwrap();
        assert_eq!(t.solid_fuel_ticks, 3_200);
        assert!(t.oxidized_propellant);

        let (_, _) = apply_thruster_item(&mut t, "createthrusters_bundled:thruster_lense").unwrap();
        assert_eq!(t.mode, rules::ThrusterMode::Focused);

        let (_, _) = apply_thruster_item(&mut t, "createthrusters_bundled:oxidized_creative_blaze_cake").unwrap();
        assert!(t.infinite_solid_fuel);

        let (consumed, msg) = apply_thruster_item(&mut t, "createthrusters_bundled:processing_upgrade_smelting_t2").unwrap();
        assert!(consumed);
        assert!(msg.contains("Smelting Upgrade T2"));
        assert_eq!(t.processing_type, rules::ProcessingUpgradeType::Smelting);
        assert_eq!(t.processing_tier, 2);

        assert!(apply_thruster_item(&mut t, "minecraft:stick").is_none());
    }
}
