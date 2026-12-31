//! Horizon port of Energy Meter (`energymeter`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, tested in `tests/logic/`).
//! Horizon host integration (`Hooks`, `BlockPart`, `BlockEntityPart`, commands) lives here.

pub mod rules;
mod game;

use mod_api::*;
use rules::{
    Direction, EnergyMeterConfig, IoSetting, IoSettingWithPriority, MeasureMode, MeterCommand,
    MeterState, MonitorNbt, TransferMode,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Shared runtime cache of active Energy Meters indexed by `(dimension, pos)`.
/// Authoritative persistence lives in each block entity's NBT compound.
#[derive(Default)]
pub struct State {
    config: EnergyMeterConfig,
    meters: Mutex<HashMap<(String, [i32; 3]), MeterState>>,
}

impl State {
    pub fn meter_or_load(&self, dim: &str, pos: [i32; 3], nbt: &Compound) -> MeterState {
        let key = (dim.to_string(), pos);
        let mut map = game::lock(&self.meters);
        map.entry(key)
            .or_insert_with(|| {
                if nbt.is_empty() {
                    MeterState::new(self.config)
                } else {
                    MeterState::from_nbt(&game::decode_meter_nbt(nbt))
                }
            })
            .clone()
    }

    pub fn update_meter<F, R>(&self, dim: &str, pos: [i32; 3], nbt: Option<&Compound>, f: F) -> R
    where
        F: FnOnce(&mut MeterState) -> R,
    {
        let key = (dim.to_string(), pos);
        let mut map = game::lock(&self.meters);
        let entry = map.entry(key).or_insert_with(|| match nbt {
            Some(c) if !c.is_empty() => MeterState::from_nbt(&game::decode_meter_nbt(c)),
            _ => MeterState::new(self.config),
        });
        f(entry)
    }

    pub fn get_meter(&self, dim: &str, pos: [i32; 3]) -> Option<MeterState> {
        game::lock(&self.meters).get(&(dim.to_string(), pos)).cloned()
    }

    pub fn remove_meter(&self, dim: &str, pos: [i32; 3]) -> Option<MeterState> {
        game::lock(&self.meters).remove(&(dim.to_string(), pos))
    }

    pub fn config(&self) -> EnergyMeterConfig {
        self.config
    }
}

/// Commands exposed by `/energymeter` for inspecting, configuring, and testing meters & monitors.
const COMMANDS: [&str; 9] = [
    "energymeter status <x:integer> <y:integer> <z:integer>",
    "energymeter reset <x:integer> <y:integer> <z:integer>",
    "energymeter monitor <x:integer> <y:integer> <z:integer>",
    "energymeter inject <x:integer> <y:integer> <z:integer> <amount:integer>",
    "energymeter set <x:integer> <y:integer> <z:integer> <key:word> <value:text>",
    "energymeter io <x:integer> <y:integer> <z:integer> <dir:word> <setting:word>",
    "energymeter io <x:integer> <y:integer> <z:integer> <dir:word> <setting:word> <priority:integer>",
    "energymeter calc <expr:text>",
    "energymeter format <value:text>",
];

#[derive(Default)]
pub struct Energymeter {
    s: Arc<State>,
}

/// Combined block & block-entity behavior for `energymeter:meter`.
struct MeterPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for MeterPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (facing, _) = game::placement_orientation(event.context);
        level
            .state_with_property(event.state, "facing", facing.as_str())
            .map(Some)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let dim = host.dimension().to_string();
        let pos = event.click.pos;
        let line = if let Some(m) = self.0.get_meter(&dim, pos) {
            format!("[Energy Meter] {}", m.format_status_line())
        } else {
            let level_nbt = host
                .level(host.dimension())
                .and_then(|lvl| host.block_entity(lvl, pos))
                .and_then(|be| be.data(host))
                .unwrap_or_default();
            let m = self.0.meter_or_load(&dim, pos, &level_nbt);
            format!("[Energy Meter] {}", m.format_status_line())
        };
        game::tell(host, event.click.player, line);
        Some(InteractionResult::SuccessServer)
    }

    fn analog_output(&self, _level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        let dim = game::dim_key(event.dimension);
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if let Some(m) = self.0.get_meter(&dim, pos) {
            event.output = m.analog_signal();
        }
    }

    fn affect_neighbors_after_removal(
        &self,
        _level: &dyn LevelHost,
        event: &mut AffectNeighborsAfterRemovalEvent<'_>,
    ) {
        if !event.moved {
            let dim = game::dim_key(event.dimension);
            self.0.remove_meter(&dim, [event.pos.x, event.pos.y, event.pos.z]);
        }
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for MeterPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == rules::METER_ID {
            event.ticks = true;
        }
    }

    fn block_entity_tick(
        &self,
        host: &mut dyn ServerHost,
        event: &mut BlockEntityTickEvent<'_>,
    ) {
        let dim = host.dimension().to_string();
        let now = host
            .level(host.dimension())
            .and_then(|l| l.game_time(host))
            .unwrap_or(0);
        let pos = event.pos;
        let existing_nbt = event.entity.nbt.clone();

        let (dirty, encoded) = self.0.update_meter(&dim, pos, Some(&existing_nbt), |meter| {
            let changed = meter.tick(now);
            let nbt = changed.then(|| meter.to_nbt());
            (changed, nbt)
        });

        if dirty {
            if let Some(data) = encoded {
                game::encode_meter_nbt(&mut event.entity.nbt, &data);
            }
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// Combined block & block-entity behavior for `energymeter:monitor`.
struct MonitorPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for MonitorPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (facing, bottom) = game::placement_orientation(event.context);
        let s = level.state_with_property(event.state, "facing", facing.as_str())?;
        let s = level.state_with_property(s, "bottom", bottom.as_str())?;
        let s = level.state_with_property(s, "multiblock_type", "normal")?;
        let s = level.state_with_property(s, "controller", "false")?;
        Some(Some(s))
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let dim = host.dimension().to_string();
        let pos = event.click.pos;
        let size_label = host
            .level(host.dimension())
            .and_then(|lvl| host.block_entity(lvl, pos))
            .and_then(|be| be.data(host))
            .map(|c| game::decode_monitor_nbt(&c))
            .filter(|m| m.width > 0 && m.height > 0)
            .map(|m| format!(" ({}x{})", m.width, m.height))
            .unwrap_or_default();
        // Find any adjacent Energy Meter to display its live rate.
        let mut found = None;
        for dir in Direction::ALL {
            let adj = dir.step(pos, 1);
            if let Some(m) = self.0.get_meter(&dim, adj) {
                found = Some((adj, m));
                break;
            }
        }
        let msg = match found {
            Some((mp, m)) => format!(
                "[External Monitor{size_label}] Meter ({},{},{}): {}",
                mp[0],
                mp[1],
                mp[2],
                m.format_status_line()
            ),
            None => format!(
                "[External Monitor{size_label}] No Energy Meter adjacent. Place next to a meter or run /energymeter monitor <x> <y> <z>."
            ),
        };
        game::tell(host, event.click.player, msg);
        Some(InteractionResult::SuccessServer)
    }

    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        let Some(level) = host.level(host.dimension()) else {
            return None;
        };
        let is_ctrl = game::read_prop(host, event.state, "controller").as_deref() == Some("true");
        let mtype = game::read_prop(host, event.state, "multiblock_type");
        let formed = is_ctrl || mtype.as_deref().is_some_and(|t| t != "normal" && t != "none");
        if !formed {
            return None;
        }
        let facing = game::read_prop(host, event.state, "facing")
            .as_deref()
            .and_then(Direction::parse)
            .unwrap_or(Direction::North);
        let bottom = game::read_prop(host, event.state, "bottom")
            .as_deref()
            .and_then(Direction::parse)
            .unwrap_or(Direction::Down);

        // Locate all coplanar monitor cells sharing facing & bottom and reset them to unbound.
        let rect = rules::find_monitor_rectangle(event.pos, facing, bottom, self.0.config(), |p| {
            level.block_state(host, p).is_some_and(|st| {
                game::block_id(host, st) == rules::MONITOR_ID
                    && game::read_prop(host, st, "facing").as_deref() == Some(facing.as_str())
                    && game::read_prop(host, st, "bottom").as_deref() == Some(bottom.as_str())
            })
        });
        let stored_size = host
            .block_entity(level, rect.controller)
            .and_then(|be| be.data(host))
            .map(|c| game::decode_monitor_nbt(&c))
            .unwrap_or_default();
        let cells = if stored_size.width > 0 && stored_size.height > 0 {
            rules::monitor_cells_in_rect(
                rect.controller,
                stored_size.width,
                stored_size.height,
                facing,
                bottom,
            )
        } else {
            rect.cells.into_iter().map(|(p, _, _)| p).collect()
        };
        for cell_pos in cells {
            if cell_pos == event.pos {
                continue;
            }
            if let Some(st) = level.block_state(host, cell_pos)
                && game::block_id(host, st) == rules::MONITOR_ID
            {
                let s1 = game::with_prop(host, st, "multiblock_type", "normal").unwrap_or(st);
                let s2 = game::with_prop(host, s1, "controller", "false").unwrap_or(s1);
                let _ = level.set_block(
                    host,
                    cell_pos,
                    s2,
                    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                );
            }
            sync_monitor_nbt(host, cell_pos, MonitorNbt::default());
        }
        None
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for MonitorPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == rules::MONITOR_ID {
            event.ticks = false;
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for Energymeter {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let meter_be = r
            .block_entity_type(rules::METER_BE_NAME)
            .blocks(&[rules::METER_ID])
            .build();
        let monitor_be = r
            .block_entity_type(rules::MONITOR_BE_NAME)
            .blocks(&[rules::MONITOR_ID])
            .build();

        let _ = r.block_entity_part(&meter_be, MeterPart(self.s.clone()));
        let _ = r.block_entity_part(&monitor_be, MonitorPart(self.s.clone()));
    }

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        match handle_command(&self.s, host, event.command) {
            None => Flow::Continue,
            Some(msg) => {
                let _ = host.commands().feedback(Text::literal(msg));
                Flow::Cancel
            }
        }
    }
}

fn int_arg(cmd: &CommandInvocation, name: &str) -> Option<i32> {
    match cmd.argument(name)? {
        CommandArgumentValue::Integer(v) => Some(*v),
        CommandArgumentValue::Long(v) => i32::try_from(*v).ok(),
        _ => None,
    }
}

fn str_arg(cmd: &CommandInvocation, name: &str) -> Option<String> {
    match cmd.argument(name)? {
        CommandArgumentValue::String(s) => Some(s.clone()),
        CommandArgumentValue::Id(s) => Some(s.to_string()),
        _ => None,
    }
}

fn pos_args(cmd: &CommandInvocation) -> Option<[i32; 3]> {
    Some([int_arg(cmd, "x")?, int_arg(cmd, "y")?, int_arg(cmd, "z")?])
}

/// Persists a meter's updated state back into its live block entity NBT (when present in the world).
fn sync_meter_nbt(host: &mut dyn ServerHost, pos: [i32; 3], meter: &MeterState) {
    let Some(level) = host.level(host.dimension()) else { return };
    let Some(be) = host.block_entity(level, pos) else { return };
    let mut nbt = be.data(host).unwrap_or_default();
    game::encode_meter_nbt(&mut nbt, &meter.to_nbt());
    let _ = be.replace_data(host, nbt);
}

/// Persists a monitor's multiblock size into its block entity NBT (removing keys when zero).
fn sync_monitor_nbt(host: &mut dyn ServerHost, pos: [i32; 3], data: MonitorNbt) {
    let Some(level) = host.level(host.dimension()) else { return };
    let Some(be) = host.block_entity(level, pos) else { return };
    let mut nbt = be.data(host).unwrap_or_default();
    game::encode_monitor_nbt(&mut nbt, data);
    let _ = be.replace_data(host, nbt);
}

/// Executes a parsed `/energymeter` command against `State` and the live `ServerHost`.
fn execute_parsed_command(s: &State, host: &mut dyn ServerHost, cmd: MeterCommand) -> String {
    let dim = host.dimension().to_string();
    execute_in_dim(s, host, &dim, cmd, true)
}

fn execute_in_dim(
    s: &State,
    host: &mut dyn ServerHost,
    dim: &str,
    cmd: MeterCommand,
    sync_host: bool,
) -> String {
    match cmd {
        MeterCommand::Status { pos } => {
            let meter = s.get_meter(dim, pos).unwrap_or_else(|| {
                let nbt = if sync_host {
                    host.level(host.dimension())
                        .and_then(|l| host.block_entity(l, pos))
                        .and_then(|be| be.data(host))
                        .unwrap_or_default()
                } else {
                    Compound::new()
                };
                s.meter_or_load(dim, pos, &nbt)
            });
            format!(
                "[Energy Meter ({},{},{})] {}",
                pos[0],
                pos[1],
                pos[2],
                meter.format_status_line()
            )
        }
        MeterCommand::Reset { pos } => {
            let snap = s.update_meter(dim, pos, None, |m| {
                m.reset_total();
                m.clone()
            });
            if sync_host {
                sync_meter_nbt(host, pos, &snap);
            }
            format!("[Energy Meter] Reset total energy at ({},{},{})", pos[0], pos[1], pos[2])
        }
        MeterCommand::Inject { pos, amount } => {
            // In standalone Horizon (without external FE storage mods), route injected energy
            // using the meter's own mode, limit, and configured output count as test sinks.
            // `total_energy` and `energy_rate` are committed once per interval by `MeterState::tick`
            // (matching upstream `MeterBlockEntity.refreshEnergyValues`), preventing double counting.
            let (accepted, est_rate, snap) = s.update_meter(dim, pos, None, |m| {
                let outputs = m.io_config.outputs_by_priority_desc();
                let caps: Vec<i32> = if outputs.is_empty() && m.transfer_mode != TransferMode::Consume {
                    vec![amount.max(0)]
                } else {
                    outputs.iter().map(|_| amount.max(0)).collect()
                };
                let seed = (pos[0] as u64)
                    .wrapping_mul(31)
                    .wrapping_add(pos[1] as u64)
                    .wrapping_mul(17)
                    .wrapping_add(pos[2] as u64);
                let (acc, _alloc) = m.inject(amount, false, &caps, seed);
                let est = m.energy_handler.energy_per_interval as f64
                    / m.measure_interval.max(rules::MIN_INTERVAL) as f64;
                m.update_connection_status();
                (acc, est, m.clone())
            });
            if sync_host {
                sync_meter_nbt(host, pos, &snap);
            }
            format!(
                "[Energy Meter] Injected {accepted} FE (est. {}) at ({},{},{})",
                rules::format_energy(est_rate).energy_with_unit(),
                pos[0],
                pos[1],
                pos[2]
            )
        }
        MeterCommand::Set { pos, key, value } => {
            let result = s.update_meter(dim, pos, None, |m| -> Result<String, String> {
                match key.as_str() {
                    "transfer_mode" | "mode" => {
                        let tm = TransferMode::parse(&value)
                            .ok_or_else(|| format!("Invalid transfer_mode '{value}' (split|transfer|consume)"))?;
                        m.set_transfer_mode(tm);
                        Ok(format!("transfer_mode={}", tm.upper_str()))
                    }
                    "measure_mode" | "measure" => {
                        let mm = MeasureMode::parse(&value)
                            .ok_or_else(|| format!("Invalid measure_mode '{value}' (instant|smoothed)"))?;
                        m.set_measure_mode(mm);
                        Ok(format!("measure_mode={}", mm.upper_str()))
                    }
                    "interval" | "measure_interval" => {
                        let v = rules::eval_math_expression(&value).map_err(|e| e.to_string())?;
                        m.set_measure_interval(v.clamp(rules::MIN_INTERVAL as i64, i32::MAX as i64) as i32);
                        Ok(format!("measure_interval={}t", m.measure_interval))
                    }
                    "tolerance" | "zero_tolerance" => {
                        let v = rules::eval_math_expression(&value).map_err(|e| e.to_string())?;
                        m.set_zero_tolerance(v.clamp(rules::MIN_TOLERANCE as i64, i32::MAX as i64) as i32);
                        Ok(format!("zero_tolerance={}t", m.zero_tolerance))
                    }
                    "limit" | "transfer_limit" => {
                        let v = rules::eval_math_expression(&value).map_err(|e| e.to_string())?;
                        m.set_transfer_limit(v.max(0));
                        Ok(format!("transfer_limit={}", m.transfer_limit))
                    }
                    _ => Err(format!("Unknown setting '{key}'")),
                }
            });
            match result {
                Ok(summary) => {
                    if sync_host
                        && let Some(snap) = s.get_meter(dim, pos)
                    {
                        sync_meter_nbt(host, pos, &snap);
                    }
                    format!("[Energy Meter] Updated {summary}")
                }
                Err(err) => format!("[Energy Meter] Error: {err}"),
            }
        }
        MeterCommand::Io { pos, dir, setting, priority } => {
            let live_facing = if sync_host {
                host.level(host.dimension())
                    .and_then(|l| l.block_state(host, pos))
                    .filter(|st| game::block_id(host, *st) == rules::METER_ID)
                    .and_then(|st| game::read_prop(host, st, "facing"))
                    .as_deref()
                    .and_then(Direction::parse)
            } else {
                None
            };
            let val = IoSettingWithPriority::new(setting, priority);
            let outcome = s.update_meter(dim, pos, None, |m| {
                let res = match live_facing {
                    Some(facing) => m.io_config.set_respecting_front(facing, dir, m.transfer_mode, val),
                    None if m.transfer_mode == TransferMode::Consume && val.setting == IoSetting::Out => {
                        Err("outputs are disallowed in consume mode")
                    }
                    None => Ok(m.io_config.set(dir, val)),
                };
                match res {
                    Ok(_) => {
                        m.update_connection_status();
                        Ok(m.clone())
                    }
                    Err(err) => Err(err),
                }
            });
            match outcome {
                Ok(snap) => {
                    if sync_host {
                        sync_meter_nbt(host, pos, &snap);
                    }
                    format!(
                        "[Energy Meter] Set {} = {} (prio {}) at ({},{},{})",
                        dir.as_str(),
                        setting.upper_str(),
                        val.priority,
                        pos[0],
                        pos[1],
                        pos[2]
                    )
                }
                Err(err) => format!("[Energy Meter] Error: {err}"),
            }
        }
        MeterCommand::Calc { expr } => match rules::eval_math_expression(&expr) {
            Ok(v) => format!(
                "[Energy Meter] {expr} = {v} ({})",
                rules::format_energy(v as f64).energy_with_unit()
            ),
            Err(e) => format!("[Energy Meter] Calc error: {e}"),
        },
        MeterCommand::Format { value } => match value.parse::<f64>() {
            Ok(v) => format!(
                "[Energy Meter] {}",
                rules::format_energy(v).energy_with_unit()
            ),
            Err(_) => format!("[Energy Meter] Invalid number '{value}'"),
        },
        MeterCommand::Monitor { pos } => {
            let Some(level) = host.level(host.dimension()) else {
                return "[External Monitor] Level unavailable".to_string();
            };
            let Some(origin_state) = level.block_state(host, pos) else {
                return format!("[External Monitor] No block at ({},{},{})", pos[0], pos[1], pos[2]);
            };
            if game::block_id(host, origin_state) != rules::MONITOR_ID {
                return format!("[External Monitor] Block at ({},{},{}) is not energymeter:monitor", pos[0], pos[1], pos[2]);
            }
            let facing = game::read_prop(host, origin_state, "facing")
                .as_deref()
                .and_then(Direction::parse)
                .unwrap_or(Direction::North);
            let bottom = game::read_prop(host, origin_state, "bottom")
                .as_deref()
                .and_then(Direction::parse)
                .unwrap_or(Direction::Down);

            // Match upstream `MonitorBlock.isBindableMonitorBlock`: require matching facing & bottom.
            let rect = rules::find_monitor_rectangle(pos, facing, bottom, s.config(), |p| {
                level.block_state(host, p).is_some_and(|st| {
                    game::block_id(host, st) == rules::MONITOR_ID
                        && game::read_prop(host, st, "facing").as_deref() == Some(facing.as_str())
                        && game::read_prop(host, st, "bottom").as_deref() == Some(bottom.as_str())
                })
            });

            for (cell_pos, mtype, is_ctrl) in &rect.cells {
                if let Some(st) = level.block_state(host, *cell_pos) {
                    let s1 = game::with_prop(host, st, "multiblock_type", mtype.as_str()).unwrap_or(st);
                    let s2 = game::with_prop(host, s1, "controller", if *is_ctrl { "true" } else { "false" }).unwrap_or(s1);
                    let _ = level.set_block(
                        host,
                        *cell_pos,
                        s2,
                        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                    );
                }
                let nbt_size = if *is_ctrl {
                    MonitorNbt { width: rect.width, height: rect.height }
                } else {
                    MonitorNbt::default()
                };
                sync_monitor_nbt(host, *cell_pos, nbt_size);
            }
            format!(
                "[External Monitor] Formed {}x{} monitor (controller at {},{},{})",
                rect.width, rect.height, rect.controller[0], rect.controller[1], rect.controller[2]
            )
        }
    }
}

fn handle_command(
    s: &State,
    host: &mut dyn ServerHost,
    cmd: &CommandInvocation,
) -> Option<String> {
    let words: Vec<&str> = cmd.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&rules::MOD_ID) {
        return None;
    }
    let parsed = match words.as_slice() {
        ["energymeter", "status"] => MeterCommand::Status { pos: pos_args(cmd)? },
        ["energymeter", "reset"] => MeterCommand::Reset { pos: pos_args(cmd)? },
        ["energymeter", "monitor"] => MeterCommand::Monitor { pos: pos_args(cmd)? },
        ["energymeter", "inject"] => MeterCommand::Inject {
            pos: pos_args(cmd)?,
            amount: int_arg(cmd, "amount")?,
        },
        ["energymeter", "set"] => MeterCommand::Set {
            pos: pos_args(cmd)?,
            key: str_arg(cmd, "key")?.to_ascii_lowercase(),
            value: str_arg(cmd, "value")?,
        },
        ["energymeter", "io"] => MeterCommand::Io {
            pos: pos_args(cmd)?,
            dir: Direction::parse(&str_arg(cmd, "dir")?)?,
            setting: IoSetting::parse(&str_arg(cmd, "setting")?)?,
            priority: int_arg(cmd, "priority")
                .unwrap_or(rules::MIN_PRIORITY as i32)
                .clamp(rules::MIN_PRIORITY as i32, rules::MAX_PRIORITY as i32) as u8,
        },
        ["energymeter", "calc"] => MeterCommand::Calc {
            expr: str_arg(cmd, "expr")?,
        },
        ["energymeter", "format"] => MeterCommand::Format {
            value: str_arg(cmd, "value")?,
        },
        _ => return None,
    };
    Some(execute_parsed_command(s, host, parsed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    const OVERWORLD: &str = "minecraft:overworld";

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("energymeter", Box::new(Energymeter::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut cmds = Vec::new();
            let mut ev = RegisterCommandsEvent { commands: &mut cmds };
            Energymeter::default().register_commands(&mut host, &mut ev);
            assert_eq!(cmds.len(), COMMANDS.len());
        });
    }

    #[test]
    fn command_pipeline_configures_injects_and_resets_meter() {
        let entries = vec![ModEntry::new("energymeter", Box::new(Energymeter::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let state = State::default();
            let pos = [10, 64, -4];

            let out = execute_in_dim(
                &state,
                &mut host,
                OVERWORLD,
                MeterCommand::Io { pos, dir: Direction::North, setting: IoSetting::In, priority: 1 },
                false,
            );
            assert!(out.contains("IN"));

            let out = execute_in_dim(
                &state,
                &mut host,
                OVERWORLD,
                MeterCommand::Io { pos, dir: Direction::South, setting: IoSetting::Out, priority: 4 },
                false,
            );
            assert!(out.contains("prio 4"));

            let out = execute_in_dim(
                &state,
                &mut host,
                OVERWORLD,
                MeterCommand::Set { pos, key: "limit".into(), value: "1000*2".into() },
                false,
            );
            assert!(out.contains("transfer_limit=2000"));

            let out = execute_in_dim(
                &state,
                &mut host,
                OVERWORLD,
                MeterCommand::Inject { pos, amount: 5000 },
                false,
            );
            assert!(out.contains("Injected 2000 FE"), "got: {out}");
            assert!(out.contains("est. 400.0 FE/t"), "got: {out}");

            // Before the interval tick fires, energy is pending and NOT double-counted in total_energy.
            let pending_status = execute_in_dim(&state, &mut host, OVERWORLD, MeterCommand::Status { pos }, false);
            assert!(pending_status.contains("Pending: 2.0 kFE"), "got: {pending_status}");
            assert!(pending_status.contains("Total: 0.0 FE"), "got: {pending_status}");

            // Advance one measurement interval tick (matches live server `block_entity_tick`).
            assert!(state.update_meter(OVERWORLD, pos, None, |m| m.tick(5)));

            let out = execute_in_dim(&state, &mut host, OVERWORLD, MeterCommand::Status { pos }, false);
            assert!(out.contains("400.0 FE/t"), "got: {out}");
            assert!(out.contains("Total: 2.0 kFE"), "double-count bug if not 2.0 kFE! got: {out}");
            assert!(!out.contains("Pending:"), "got: {out}");
            assert!(out.contains("SPLITTING"), "got: {out}");

            let out = execute_in_dim(&state, &mut host, OVERWORLD, MeterCommand::Reset { pos }, false);
            assert!(out.contains("Reset total"));
            let m = state.get_meter(OVERWORLD, pos).unwrap();
            assert_eq!(m.total_energy, 0);
        });
    }

    #[test]
    fn format_command_and_io_guards_and_cache_eviction_work() {
        let entries = vec![ModEntry::new("energymeter", Box::new(Energymeter::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let state = State::default();
            let pos = [3, 100, -2];

            // Format command.
            let out = execute_in_dim(
                &state,
                &mut host,
                OVERWORLD,
                MeterCommand::Format { value: "2500000".into() },
                false,
            );
            assert!(out.contains("2.5 MFE/t"), "got: {out}");
            let bad = execute_in_dim(
                &state,
                &mut host,
                OVERWORLD,
                MeterCommand::Format { value: "nope".into() },
                false,
            );
            assert!(bad.contains("Invalid number"), "got: {bad}");

            // Consume mode rejects OUT side.
            let _ = execute_in_dim(
                &state,
                &mut host,
                OVERWORLD,
                MeterCommand::Set { pos, key: "mode".into(), value: "consume".into() },
                false,
            );
            let err = execute_in_dim(
                &state,
                &mut host,
                OVERWORLD,
                MeterCommand::Io { pos, dir: Direction::East, setting: IoSetting::Out, priority: 2 },
                false,
            );
            assert!(err.contains("disallowed in consume mode"), "got: {err}");

            // Evicting cache removes stale state.
            assert!(state.get_meter(OVERWORLD, pos).is_some());
            state.remove_meter(OVERWORLD, pos);
            assert!(state.get_meter(OVERWORLD, pos).is_none());
        });
    }

    #[test]
    fn command_specs_use_typed_placeholders() {
        for usage in COMMANDS {
            for tok in usage.split_whitespace() {
                if tok.starts_with('<') {
                    assert!(tok.ends_with('>') && tok.contains(':'), "bad placeholder in {usage}: {tok}");
                }
            }
        }
    }

    #[test]
    fn monitor_nbt_round_trip_and_clear() {
        let mut c = Compound::new();
        game::encode_monitor_nbt(&mut c, MonitorNbt { width: 3, height: 2 });
        assert_eq!(game::decode_monitor_nbt(&c), MonitorNbt { width: 3, height: 2 });
        game::encode_monitor_nbt(&mut c, MonitorNbt::default());
        assert_eq!(game::decode_monitor_nbt(&c), MonitorNbt { width: 0, height: 0 });
        assert!(c.get(&rules::NBT_MULTIBLOCK_WIDTH.into()).is_none());
        assert!(c.get(&rules::NBT_MULTIBLOCK_HEIGHT.into()).is_none());
    }

    #[test]
    fn calc_command_evaluates_expressions_and_formats() {
        let entries = vec![ModEntry::new("energymeter", Box::new(Energymeter::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let state = State::default();
            let out = execute_in_dim(
                &state,
                &mut host,
                OVERWORLD,
                MeterCommand::Calc { expr: "(10 + 5) * 100".into() },
                false,
            );
            assert!(out.contains("1500"), "got: {out}");
            assert!(out.contains("1.5 kFE/t"), "got: {out}");

            let err = execute_in_dim(
                &state,
                &mut host,
                OVERWORLD,
                MeterCommand::Calc { expr: "10 / 0".into() },
                false,
            );
            assert!(err.contains("division by zero"), "got: {err}");
        });
    }

    #[test]
    fn nbt_round_trip_preserves_all_meter_fields() {
        let mut meter = MeterState::new(EnergyMeterConfig { default_interval: 10, ..Default::default() });
        meter.io_config.set(Direction::East, IoSettingWithPriority::IN);
        meter.io_config.set(Direction::West, IoSettingWithPriority::out(3));
        meter.set_transfer_mode(TransferMode::Transfer);
        meter.set_measure_mode(MeasureMode::Smoothed);
        meter.set_zero_tolerance(20);
        meter.set_transfer_limit(50_000);
        meter.energy_rate = 1234.5;
        meter.total_energy = 987_654;

        let mut c = Compound::new();
        game::encode_meter_nbt(&mut c, &meter.to_nbt());
        let decoded = MeterState::from_nbt(&game::decode_meter_nbt(&c));

        assert_eq!(decoded.io_config, meter.io_config);
        assert_eq!(decoded.transfer_mode, TransferMode::Transfer);
        assert_eq!(decoded.measure_mode, MeasureMode::Smoothed);
        assert_eq!(decoded.measure_interval, 10);
        assert_eq!(decoded.zero_tolerance, 20);
        assert_eq!(decoded.transfer_limit, 50_000);
        assert_eq!(decoded.energy_rate, 1234.5);
        assert_eq!(decoded.total_energy, 987_654);
    }

    #[test]
    fn analog_output_part_reflects_cached_meter_signal() {
        let entries = vec![ModEntry::new("energymeter", Box::new(Energymeter::default()))];
        testing::with_mods(entries.into(), || {
            let state = Arc::new(State::default());
            let pos = [1, 64, 1];
            state.update_meter(OVERWORLD, pos, None, |m| {
                m.set_transfer_limit(1000);
                m.energy_rate = 500.0;
            });
            let m = state.get_meter(OVERWORLD, pos).unwrap();
            assert_eq!(m.analog_signal(), 8);
        });
    }
}
