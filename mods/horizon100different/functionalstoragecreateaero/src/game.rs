//! Thin helpers bridging pure `rules` logic and Horizon host traits.

use std::sync::Mutex;

use mod_api::*;

use crate::rules::{
    self, DRAWER_STORAGE_TYPE_ID, FLUID_DRAWER_STORAGE_TYPE_ID, RELOCATABLE_DRAWERS,
    SableAssemblyTracker,
};

/// Command usages registered with Horizon's server command dispatcher.
pub const COMMANDS: [&str; 6] = [
    "fsca status",
    "fsca list",
    "fsca check <block:id>",
    "fsca sim_slot <max_stack:integer> <multiplier:number>",
    "fsca sim_fluid <capacity:integer> <fill:integer>",
    "fsca hit <x:number> <y:number> <z:number>",
];

/// Shared runtime state tracking drawer interaction probes and Sable assembly moves.
#[derive(Default)]
pub struct RuntimeState {
    inner: Mutex<InnerState>,
}

#[derive(Default)]
struct InnerState {
    assembly: SableAssemblyTracker,
    drawer_left_clicks: u64,
    drawer_highlights: u64,
    last_assembly_controllers: usize,
    last_assembly_drawers: usize,
}

impl RuntimeState {
    pub fn record_drawer_left_click(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.drawer_left_clicks += 1;
        }
    }

    pub fn record_drawer_highlight(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.drawer_highlights += 1;
        }
    }

    pub fn begin_assembly(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.assembly.begin();
        }
    }

    pub fn capture_assembly<F>(
        &self,
        new_controller_pos: [i32; 3],
        old_drawer_positions: &[[i32; 3]],
        transform: F,
    ) where
        F: Fn([i32; 3]) -> [i32; 3],
    {
        if let Ok(mut g) = self.inner.lock() {
            g.assembly
                .capture(new_controller_pos, old_drawer_positions, transform);
        }
    }

    pub fn finish_assembly(&self) -> Vec<([i32; 3], Vec<[i32; 3]>)> {
        if let Ok(mut g) = self.inner.lock() {
            let restored = g.assembly.finish();
            g.last_assembly_controllers = restored.len();
            g.last_assembly_drawers = restored.iter().map(|(_, d)| d.len()).sum();
            restored
        } else {
            Vec::new()
        }
    }

    pub fn status_line(&self) -> String {
        let counts = rules::catalog_counts();
        let (clicks, highlights, active, last_ctrl, last_drawers) = self
            .inner
            .lock()
            .map(|g| {
                (
                    g.drawer_left_clicks,
                    g.drawer_highlights,
                    g.assembly.is_active(),
                    g.last_assembly_controllers,
                    g.last_assembly_drawers,
                )
            })
            .unwrap_or((0, 0, false, 0, 0));
        format!(
            "[fsca] types=({}, {}) relocatable={} (std={}, compacting={}, fluid={}, ender={}) left_clicks={} highlights={} assembly_active={} last_move={}ctrl/{}drawers",
            DRAWER_STORAGE_TYPE_ID,
            FLUID_DRAWER_STORAGE_TYPE_ID,
            counts.total,
            counts.item_standard,
            counts.compacting,
            counts.fluid,
            counts.ender,
            clicks,
            highlights,
            active,
            last_ctrl,
            last_drawers
        )
    }
}

/// Dispatch a parsed `/fsca` command invocation and return the feedback message if handled.
pub fn run_command(state: &RuntimeState, cmd: &CommandInvocation) -> Option<String> {
    if cmd.literals.first().map(String::as_str) != Some("fsca") {
        return None;
    }
    let sub = cmd.literals.get(1).map(String::as_str).unwrap_or("status");
    match sub {
        "status" => Some(state.status_line()),
        "list" => {
            let counts = rules::catalog_counts();
            Some(format!(
                "[fsca] relocatable_drawers={} standard={} compacting={} fluid={} ender={} first={} last={}",
                counts.total,
                counts.item_standard,
                counts.compacting,
                counts.fluid,
                counts.ender,
                RELOCATABLE_DRAWERS[0],
                RELOCATABLE_DRAWERS[RELOCATABLE_DRAWERS.len() - 1],
            ))
        }
        "check" => {
            let block_id = find_id_arg(cmd, "block")?;
            let reloc = rules::is_relocatable_drawer(&block_id);
            let item_mount = rules::is_mountable_item_drawer(&block_id, false);
            let fluid_mount = rules::is_mountable_fluid_drawer(&block_id);
            Some(format!(
                "[fsca] block={} relocatable={} item_mounted={} fluid_mounted={}",
                block_id, reloc, item_mount, fluid_mount
            ))
        }
        "sim_slot" => {
            let max_stack = find_int_arg(cmd, "max_stack").unwrap_or(64).max(1);
            let multiplier = find_number_arg(cmd, "multiplier").unwrap_or(1.0) as f32;
            let big = rules::MountedDrawerStorage::new_big(
                vec![rules::ItemStackData::with_max_and_components(
                    "minecraft:cobblestone",
                    0,
                    max_stack,
                    "",
                )],
                vec![0],
                multiplier,
                false,
                false,
                false,
            );
            let compact2 = rules::MountedDrawerStorage::new_compacting(
                vec![
                    rules::ItemStackData::new("minecraft:iron_block", 1),
                    rules::ItemStackData::new("minecraft:iron_ingot", 1),
                ],
                0,
                vec![9, 1],
                rules::ItemStackData::new("minecraft:iron_ingot", 1),
                multiplier,
                false,
                false,
                false,
            );
            let compact3 = rules::MountedDrawerStorage::new_compacting(
                vec![
                    rules::ItemStackData::new("minecraft:iron_block", 1),
                    rules::ItemStackData::new("minecraft:iron_ingot", 1),
                    rules::ItemStackData::new("minecraft:iron_nugget", 1),
                ],
                0,
                vec![81, 9, 1],
                rules::ItemStackData::new("minecraft:iron_nugget", 1),
                multiplier,
                false,
                false,
                false,
            );
            Some(format!(
                "[fsca] sim max_stack={} mult={:.2} big_limit={} compact2_cap={} compact3_cap={}",
                max_stack,
                multiplier,
                big.big_slot_limit(max_stack),
                rules::clamp_f64_to_i32(compact2.compacting_total_capacity()),
                rules::clamp_f64_to_i32(compact3.compacting_total_capacity()),
            ))
        }
        "sim_fluid" => {
            let capacity = find_int_arg(cmd, "capacity").unwrap_or(4000).max(0);
            let fill_amt = find_int_arg(cmd, "fill").unwrap_or(1000).max(0);
            let mut fluid_storage = rules::MountedFluidDrawerStorage::new(
                vec![rules::FluidStackData::empty(), rules::FluidStackData::empty()],
                vec![0, 0],
                vec![rules::FluidStackData::empty(), rules::FluidStackData::empty()],
                capacity,
                false,
                false,
                false,
            );
            let accepted = fluid_storage.fill(
                &rules::FluidStackData::new("minecraft:water", fill_amt),
                false,
                false,
            );
            Some(format!(
                "[fsca] fluid_sim cap={} req={} accepted={} tank0={} tank1={}",
                capacity,
                fill_amt,
                accepted,
                fluid_storage.fluid_in_tank(0).amount,
                fluid_storage.fluid_in_tank(1).amount,
            ))
        }
        "hit" => {
            let x = find_number_arg(cmd, "x").unwrap_or(0.0);
            let y = find_number_arg(cmd, "y").unwrap_or(0.0);
            let z = find_number_arg(cmd, "z").unwrap_or(0.0);
            let shapes = rules::canonical_quad_drawer_shapes();
            let slot = rules::resolve_drawer_slot(&shapes, [0, 0, 0], [0, 0, 0], [x, y, z], -1);
            Some(format!(
                "[fsca] hit local=({:.3},{:.3},{:.3}) slot={}",
                x, y, z, slot
            ))
        }
        _ => None,
    }
}

fn find_id_arg(cmd: &CommandInvocation, name: &str) -> Option<String> {
    cmd.arguments.iter().find_map(|a| {
        if a.name == name {
            match &a.value {
                CommandArgumentValue::Id(id) => Some(id.to_string()),
                CommandArgumentValue::String(s) => Some(s.clone()),
                _ => None,
            }
        } else {
            None
        }
    })
}

fn find_int_arg(cmd: &CommandInvocation, name: &str) -> Option<i32> {
    cmd.arguments.iter().find_map(|a| {
        if a.name == name {
            match a.value {
                CommandArgumentValue::Integer(v) => Some(v),
                _ => None,
            }
        } else {
            None
        }
    })
}

fn find_number_arg(cmd: &CommandInvocation, name: &str) -> Option<f64> {
    cmd.arguments.iter().find_map(|a| {
        if a.name == name {
            match a.value {
                CommandArgumentValue::Number(v) => Some(v),
                CommandArgumentValue::Integer(v) => Some(v as f64),
                _ => None,
            }
        } else {
            None
        }
    })
}

/// Send a plain chat message to a player.
#[allow(dead_code)]
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Resolve a block state ID back to its namespaced block name, if known by the host.
pub fn block_name_of(host: &dyn ServerHost, state: BlockState) -> Option<String> {
    host.block_state_string(state)
        .map(|s| s.split('[').next().unwrap_or(&s).to_string())
}

/// Resolve a block state ID back to its namespaced block name on the client host.
pub fn client_block_name_of(host: &dyn ClientHost, state: BlockState) -> Option<String> {
    host.block_state_string(state)
        .map(|s| s.split('[').next().unwrap_or(&s).to_string())
}
