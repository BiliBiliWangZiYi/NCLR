//! Horizon port of IntegratedTerminals (`integratedterminals`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic`).
//! Horizon host glue (`Hooks`, `BlockPart`, `ItemPart`, `CraftingRecipeKind`, commands, ticks)
//! lives here and in `game.rs` / `recipes.rs`.

pub mod rules;
mod game;
mod recipes;

use mod_api::*;
use rules::{CraftingFilter, NetworkRegistry, SortMode, SortOrder};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

const SOUND_END_PORTAL_FRAME_FILL: &str = "minecraft:block.end_portal_frame.fill";
const DEFAULT_CRAFT_DURATION_TICKS: u32 = 40;

const COMMANDS: [&str; 12] = [
    "integratedterminals status",
    "integratedterminals network create",
    "integratedterminals network info <network:integer>",
    "integratedterminals network list <network:integer>",
    "integratedterminals network query <network:integer> <query:string>",
    "integratedterminals network sort <network:integer> <mode:word> <order:word>",
    "integratedterminals network filter <network:integer> <mode:word>",
    "integratedterminals network deposit <network:integer> <item:id> <count:integer>",
    "integratedterminals network extract <network:integer> <item:id> <count:integer>",
    "integratedterminals jobs <network:integer>",
    "integratedterminals job start <network:integer> <item:id> <count:integer>",
    "integratedterminals job cancel <network:integer> <job:integer>",
];

const EXTRA_COMMANDS: [&str; 4] = [
    "integratedterminals network fluids <network:integer>",
    "integratedterminals network fluid deposit <network:integer> <fluid:id> <amount:integer>",
    "integratedterminals link <network:integer>",
    "integratedterminals ender",
];

fn arg_id_or_string(command: &CommandInvocation, name: &str) -> Option<String> {
    match command.argument(name)? {
        CommandArgumentValue::Id(id) => Some(id.to_string()),
        CommandArgumentValue::String(s) => Some(s.clone()),
        _ => None,
    }
}

type BlockKeyPos = (String, [i32; 3]);

/// Per-block runtime metadata for placed Storage Terminals.
#[derive(Clone, Debug)]
struct PlacedTerminal {
    network_id: i32,
    ender_upgraded: bool,
}

/// Shared mod state across hooks and parts.
#[derive(Default)]
pub struct State {
    networks: Mutex<NetworkRegistry>,
    storage_terminals: Mutex<BTreeMap<BlockKeyPos, PlacedTerminal>>,
    crafting_terminals: Mutex<BTreeMap<BlockKeyPos, i32>>,
    storage_block_key: Mutex<Option<BlockKey>>,
    tick_counter: Mutex<u64>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl State {
    fn ensure_storage_terminal(&self, dim: &str, pos: [i32; 3]) -> PlacedTerminal {
        let key = (dim.to_string(), pos);
        let mut terminals = lock(&self.storage_terminals);
        if let Some(t) = terminals.get(&key) {
            return t.clone();
        }
        let mut nets = lock(&self.networks);
        let net_id = if nets.count() == 0 {
            nets.create_network()
        } else {
            1
        };
        let net = nets.get_or_create(net_id);
        net.storage_terminals = net.storage_terminals.saturating_add(1);
        let placed = PlacedTerminal {
            network_id: net_id,
            ender_upgraded: false,
        };
        terminals.insert(key, placed.clone());
        placed
    }

    fn ensure_crafting_terminal(&self, dim: &str, pos: [i32; 3]) -> i32 {
        let key = (dim.to_string(), pos);
        let mut terminals = lock(&self.crafting_terminals);
        if let Some(&net_id) = terminals.get(&key) {
            return net_id;
        }
        let mut nets = lock(&self.networks);
        let net_id = if nets.count() == 0 {
            nets.create_network()
        } else {
            1
        };
        let net = nets.get_or_create(net_id);
        net.crafting_terminals = net.crafting_terminals.saturating_add(1);
        terminals.insert(key, net_id);
        net_id
    }

    fn remove_storage_terminal(&self, dim: &str, pos: [i32; 3]) -> bool {
        let key = (dim.to_string(), pos);
        let removed = lock(&self.storage_terminals).remove(&key);
        let Some(placed) = removed else {
            return false;
        };
        let mut nets = lock(&self.networks);
        if let Some(net) = nets.get_mut(placed.network_id) {
            net.storage_terminals = net.storage_terminals.saturating_sub(1);
            if placed.ender_upgraded {
                net.ender_upgraded_terminals = net.ender_upgraded_terminals.saturating_sub(1);
            }
        }
        true
    }

    fn remove_crafting_terminal(&self, dim: &str, pos: [i32; 3]) -> bool {
        let key = (dim.to_string(), pos);
        let removed = lock(&self.crafting_terminals).remove(&key);
        let Some(net_id) = removed else {
            return false;
        };
        let mut nets = lock(&self.networks);
        if let Some(net) = nets.get_mut(net_id) {
            net.crafting_terminals = net.crafting_terminals.saturating_sub(1);
        }
        true
    }

    fn format_network_fluids(&self, net_id: i32) -> String {
        let nets = lock(&self.networks);
        let Some(net) = nets.get(net_id) else {
            return format!("[IntegratedTerminals] Network #{net_id} not found.");
        };
        if net.fluids.is_empty() {
            return format!("[IntegratedTerminals] Network #{net_id}: 0 fluids.");
        }
        let preview: Vec<String> = net
            .fluids
            .values()
            .take(12)
            .map(|e| format!("{} {} mB", e.id, e.quantity))
            .collect();
        let extra = net.fluids.len().saturating_sub(preview.len());
        if extra > 0 {
            format!(
                "[IntegratedTerminals] Network #{} ({} fluids): {} (+{} more)",
                net_id,
                net.fluids.len(),
                preview.join(", "),
                extra
            )
        } else {
            format!(
                "[IntegratedTerminals] Network #{} ({} fluids): {}",
                net_id,
                net.fluids.len(),
                preview.join(", ")
            )
        }
    }

    fn format_network_summary(&self, net_id: i32) -> String {
        let nets = lock(&self.networks);
        let Some(net) = nets.get(net_id) else {
            return format!("[IntegratedTerminals] Network #{net_id} not found.");
        };
        format!(
            "[IntegratedTerminals] Network #{}: {} item types ({} total), {} fluids, {} FE/t ({} storage, {} crafting, {} ender), sort={} ({}), filter={}, jobs={}",
            net.id,
            net.items.len(),
            net.total_item_count(),
            net.fluids.len(),
            net.energy_consumption_per_tick(),
            net.storage_terminals,
            net.crafting_terminals,
            net.ender_upgraded_terminals,
            net.sort_mode.as_str(),
            net.sort_order.as_str(),
            net.crafting_filter.as_str(),
            net.crafting_jobs.len()
        )
    }

    fn format_network_items(&self, net_id: i32, query: &str) -> String {
        let nets = lock(&self.networks);
        let Some(net) = nets.get(net_id) else {
            return format!("[IntegratedTerminals] Network #{net_id} not found.");
        };
        let hits = net.query_items(query);
        if hits.is_empty() {
            return format!(
                "[IntegratedTerminals] Network #{}: 0 matches (query='{}', filter={}, sort={} {})",
                net_id,
                query,
                net.crafting_filter.as_str(),
                net.sort_mode.as_str(),
                net.sort_order.as_str()
            );
        }
        let preview: Vec<String> = hits
            .iter()
            .take(12)
            .map(|e| format!("{} x{}", e.id, e.quantity))
            .collect();
        let extra = hits.len().saturating_sub(preview.len());
        if extra > 0 {
            format!(
                "[IntegratedTerminals] Network #{} ({} matches): {} (+{} more)",
                net_id,
                hits.len(),
                preview.join(", "),
                extra
            )
        } else {
            format!(
                "[IntegratedTerminals] Network #{} ({} matches): {}",
                net_id,
                hits.len(),
                preview.join(", ")
            )
        }
    }

    fn format_jobs(&self, net_id: i32) -> String {
        let nets = lock(&self.networks);
        let Some(net) = nets.get(net_id) else {
            return format!("[IntegratedTerminals] Network #{net_id} not found.");
        };
        let jobs = net.jobs_sorted();
        if jobs.is_empty() {
            return format!(
                "[IntegratedTerminals] Network #{} has 0 active crafting jobs. (Note: external Integrated Crafting handler is not installed.)",
                net_id
            );
        }
        let lines: Vec<String> = jobs
            .iter()
            .take(10)
            .map(|j| {
                format!(
                    "#{} {} x{} [{} {}%]",
                    j.id,
                    j.output_id,
                    j.target_count,
                    j.status.as_str(),
                    j.completion_pct()
                )
            })
            .collect();
        format!(
            "[IntegratedTerminals] Network #{} jobs ({}): {}",
            net_id,
            jobs.len(),
            lines.join(" | ")
        )
    }

    fn upgrade_terminal(&self, host: &mut dyn ServerHost, click: &BlockClick<'_>, stack: &ItemStack) -> bool {
        if !rules::config::TERMINAL_STORAGE_TAB_ENDER_CHEST_ENABLED {
            return false;
        }
        let dim = game::dim_key(click.dimension).to_string();
        let placed = self.ensure_storage_terminal(&dim, click.pos);
        if placed.ender_upgraded {
            return false;
        }
        let key = (dim.clone(), click.pos);
        {
            let mut terminals = lock(&self.storage_terminals);
            if let Some(t) = terminals.get_mut(&key) {
                t.ender_upgraded = true;
            }
        }
        {
            let mut nets = lock(&self.networks);
            if let Some(net) = nets.get_mut(placed.network_id) {
                net.ender_upgraded_terminals = net.ender_upgraded_terminals.saturating_add(1);
            }
        }
        game::shrink_hand(host, click.player, click.hand, stack);
        game::play_block_sound(host, &dim, click.pos, SOUND_END_PORTAL_FRAME_FILL);
        game::tell(
            host,
            click.player,
            format!(
                "[IntegratedTerminals] Storage Terminal upgraded with Ender Chest access (Network #{}).",
                placed.network_id
            ),
        );
        true
    }
}

/// Block behavior for `integratedterminals:part_terminal_storage`.
pub struct StorageTerminalPart(pub Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for StorageTerminalPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        level
            .state_with_property(event.state, "facing", game::facing_from_direction(event.context.face))
            .map(Some)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        if let Some(stack) = click.stack {
            let held = game::item_id(&*host, stack);
            if held == "minecraft:ender_eye" && self.0.upgrade_terminal(host, click, stack) {
                return Some(InteractionResult::SuccessServer);
            }
        }
        let dim = game::dim_key(click.dimension).to_string();
        let placed = self.0.ensure_storage_terminal(&dim, click.pos);
        let tag = if placed.ender_upgraded { " [Ender]" } else { "" };
        game::tell(
            host,
            click.player,
            format!("{}{}", self.0.format_network_summary(placed.network_id), tag),
        );
        Some(InteractionResult::SuccessServer)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let dim = game::dim_key(click.dimension).to_string();
        let placed = self.0.ensure_storage_terminal(&dim, click.pos);
        let tag = if placed.ender_upgraded { " [Ender]" } else { "" };
        game::tell(
            host,
            click.player,
            format!("{}{}", self.0.format_network_summary(placed.network_id), tag),
        );
        Some(InteractionResult::SuccessServer)
    }

    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        let dim = host.dimension().to_string();
        self.0.remove_storage_terminal(&dim, event.pos);
        None
    }
}

/// Block behavior for `integratedterminals:part_terminal_crafting_job`.
pub struct CraftingJobTerminalPart(pub Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for CraftingJobTerminalPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        level
            .state_with_property(event.state, "facing", game::facing_from_direction(event.context.face))
            .map(Some)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let dim = game::dim_key(click.dimension).to_string();
        let net_id = self.0.ensure_crafting_terminal(&dim, click.pos);
        game::tell(host, click.player, self.0.format_jobs(net_id));
        Some(InteractionResult::SuccessServer)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let dim = game::dim_key(click.dimension).to_string();
        let net_id = self.0.ensure_crafting_terminal(&dim, click.pos);
        game::tell(host, click.player, self.0.format_jobs(net_id));
        Some(InteractionResult::SuccessServer)
    }

    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        let dim = host.dimension().to_string();
        self.0.remove_crafting_terminal(&dim, event.pos);
        None
    }
}

/// Item behavior for `integratedterminals:terminal_storage_portable`.
pub struct PortableTerminalPart(pub Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for PortableTerminalPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let dim = host.dimension().to_string();
        let key = (dim.clone(), event.pos);
        let net_id = {
            let terminals = lock(&self.0.storage_terminals);
            terminals.get(&key).map(|t| t.network_id)
        }
        .or_else(|| {
            let expected = (*lock(&self.0.storage_block_key))?;
            let level = host.level(&dim)?;
            if level.block(&*host, event.pos) == Some(expected) {
                Some(self.0.ensure_storage_terminal(&dim, event.pos).network_id)
            } else {
                None
            }
        });
        let Some(net_id) = net_id else {
            return None;
        };
        let mut updated = event.stack.clone();
        game::set_group_id(&mut updated, net_id);
        if let Some(living) = game::living(&*host, event.player) {
            let _ = living.set_hand_item(host, event.hand, Some(updated));
        }
        game::tell(
            host,
            event.player,
            format!("Linked to network #{net_id}"),
        );
        Some(InteractionResult::SuccessServer)
    }

    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.players().acting_player()?.uuid();
        let Some(group_id) = game::get_group_id(event.stack) else {
            game::tell(
                host,
                player,
                "No network has been linked. Right click on a Storage Terminal or use /integratedterminals link <id>.",
            );
            return Some(InteractionResult::SuccessServer);
        };
        let exists = lock(&self.0.networks).get(group_id).is_some();
        if !exists {
            game::tell(host, player, format!("The linked network (#{group_id}) could not be found"));
            return Some(InteractionResult::SuccessServer);
        }
        let ender = if game::is_ender_upgraded(event.stack) {
            " [Ender-upgraded]"
        } else {
            ""
        };
        game::tell(
            host,
            player,
            format!("{}{}", self.0.format_network_summary(group_id), ender),
        );
        Some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        if game::is_ender_upgraded(event.stack) {
            event
                .lines
                .push((Text::literal("Ender-upgraded"), 0xFF55FF55));
        }
        match game::get_group_id(event.stack) {
            Some(id) => event
                .lines
                .push((Text::literal(format!("Linked to network #{id}")), 0xFFAAAAAA)),
            None => event
                .lines
                .push((Text::literal("No network linked"), 0xFFFFAA00)),
        }
    }
}

#[derive(Default)]
pub struct Integratedterminals {
    state: Arc<State>,
}

impl Integratedterminals {
    fn execute_command(
        &self,
        host: &mut dyn ServerHost,
        source: &CommandSource,
        command: &CommandInvocation,
    ) -> Option<Text> {
        let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
        if words.first() != Some(&"integratedterminals") {
            return None;
        }
        let player_uuid = match source {
            CommandSource::Player { player, .. } => Some(player.uuid()),
            _ => None,
        };
        let msg = match words.as_slice() {
            ["integratedterminals", "status"] => {
                let nets = lock(&self.state.networks);
                format!(
                    "[IntegratedTerminals] Ready | networks={} | total_rate={} FE/t | storage_cost={} FE/t | crafting_cost={} FE/t | max_instances={} | max_tree={}",
                    nets.count(),
                    nets.total_energy_rate(),
                    rules::config::TERMINAL_STORAGE_BASE_CONSUMPTION,
                    rules::config::TERMINAL_CRAFTING_BASE_CONSUMPTION,
                    rules::config::TERMINAL_STORAGE_PACKET_MAX_INSTANCES,
                    rules::config::TERMINAL_STORAGE_MAX_TREE_PLAN_SIZE,
                )
            }
            ["integratedterminals", "network", "create"] => {
                let id = lock(&self.state.networks).create_network();
                format!("[IntegratedTerminals] Created network #{id}.")
            }
            ["integratedterminals", "network", "info"] => {
                let Some(CommandArgumentValue::Integer(net_id)) = command.argument("network") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <network> integer."));
                };
                self.state.format_network_summary(*net_id)
            }
            ["integratedterminals", "network", "list"] => {
                let Some(CommandArgumentValue::Integer(net_id)) = command.argument("network") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <network> integer."));
                };
                self.state.format_network_items(*net_id, "")
            }
            ["integratedterminals", "network", "query"] => {
                let Some(CommandArgumentValue::Integer(net_id)) = command.argument("network") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <network> integer."));
                };
                let query = match command.argument("query") {
                    Some(CommandArgumentValue::String(s)) => s.as_str(),
                    _ => "",
                };
                self.state.format_network_items(*net_id, query)
            }
            ["integratedterminals", "network", "sort"] => {
                let Some(CommandArgumentValue::Integer(net_id)) = command.argument("network") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <network> integer."));
                };
                let mode_s = match command.argument("mode") {
                    Some(CommandArgumentValue::String(s)) => s.as_str(),
                    _ => "",
                };
                let order_s = match command.argument("order") {
                    Some(CommandArgumentValue::String(s)) => s.as_str(),
                    _ => "",
                };
                let (Some(mode), Some(order)) = (SortMode::parse(mode_s), SortOrder::parse(order_s)) else {
                    return Some(Text::literal(
                        "[IntegratedTerminals] Sort mode must be id|name|quantity and order must be asc|desc.",
                    ));
                };
                let mut nets = lock(&self.state.networks);
                let net = nets.get_or_create(*net_id);
                net.sort_mode = mode;
                net.sort_order = order;
                format!(
                    "[IntegratedTerminals] Network #{} sort set to {} ({}).",
                    net_id,
                    mode.as_str(),
                    order.as_str()
                )
            }
            ["integratedterminals", "network", "filter"] => {
                let Some(CommandArgumentValue::Integer(net_id)) = command.argument("network") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <network> integer."));
                };
                let mode_s = match command.argument("mode") {
                    Some(CommandArgumentValue::String(s)) => s.as_str(),
                    _ => "",
                };
                let Some(filter) = CraftingFilter::parse(mode_s) else {
                    return Some(Text::literal(
                        "[IntegratedTerminals] Filter must be all|craftable_first|storage|craftable.",
                    ));
                };
                let mut nets = lock(&self.state.networks);
                let net = nets.get_or_create(*net_id);
                net.crafting_filter = filter;
                format!(
                    "[IntegratedTerminals] Network #{} filter set to {}.",
                    net_id,
                    filter.as_str()
                )
            }
            ["integratedterminals", "network", "deposit"] => {
                let Some(CommandArgumentValue::Integer(net_id)) = command.argument("network") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <network> integer."));
                };
                let Some(item) = arg_id_or_string(command, "item") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <item> id."));
                };
                let Some(CommandArgumentValue::Integer(count)) = command.argument("count") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <count> integer."));
                };
                if *count <= 0 {
                    return Some(Text::literal("[IntegratedTerminals] Count must be positive."));
                }
                let total = lock(&self.state.networks)
                    .get_or_create(*net_id)
                    .deposit_item(&item, *count as u64);
                format!(
                    "[IntegratedTerminals] Deposited {}x {} into network #{} (total: {}).",
                    count, item, net_id, total
                )
            }
            ["integratedterminals", "network", "extract"] => {
                let Some(CommandArgumentValue::Integer(net_id)) = command.argument("network") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <network> integer."));
                };
                let Some(item) = arg_id_or_string(command, "item") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <item> id."));
                };
                let Some(CommandArgumentValue::Integer(count)) = command.argument("count") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <count> integer."));
                };
                if *count <= 0 {
                    return Some(Text::literal("[IntegratedTerminals] Count must be positive."));
                }
                let taken = {
                    let mut nets = lock(&self.state.networks);
                    nets.get_mut(*net_id)
                        .map_or(0, |n| n.extract_item(&item, *count as u64))
                };
                if taken == 0 {
                    format!("[IntegratedTerminals] Network #{} does not have {}.", net_id, item)
                } else {
                    if let Some(p) = player_uuid {
                        let _ = game::give_item(host, p, &item, taken.min(99) as u32);
                    }
                    format!(
                        "[IntegratedTerminals] Extracted {}x {} from network #{}.",
                        taken, item, net_id
                    )
                }
            }
            ["integratedterminals", "network", "fluids"] => {
                let Some(CommandArgumentValue::Integer(net_id)) = command.argument("network") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <network> integer."));
                };
                self.state.format_network_fluids(*net_id)
            }
            ["integratedterminals", "network", "fluid", "deposit"] => {
                let Some(CommandArgumentValue::Integer(net_id)) = command.argument("network") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <network> integer."));
                };
                let Some(fluid) = arg_id_or_string(command, "fluid") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <fluid> id."));
                };
                let Some(CommandArgumentValue::Integer(amount)) = command.argument("amount") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <amount> integer."));
                };
                if *amount <= 0 {
                    return Some(Text::literal("[IntegratedTerminals] Amount must be positive."));
                }
                let total = lock(&self.state.networks)
                    .get_or_create(*net_id)
                    .deposit_fluid(&fluid, *amount as u64);
                format!(
                    "[IntegratedTerminals] Deposited {} mB {} into network #{} (total: {} mB).",
                    amount, fluid, net_id, total
                )
            }
            ["integratedterminals", "jobs"] => {
                let Some(CommandArgumentValue::Integer(net_id)) = command.argument("network") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <network> integer."));
                };
                self.state.format_jobs(*net_id)
            }
            ["integratedterminals", "job", "start"] => {
                let Some(CommandArgumentValue::Integer(net_id)) = command.argument("network") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <network> integer."));
                };
                let Some(item) = arg_id_or_string(command, "item") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <item> id."));
                };
                let Some(CommandArgumentValue::Integer(count)) = command.argument("count") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <count> integer."));
                };
                if *count <= 0 {
                    return Some(Text::literal("[IntegratedTerminals] Count must be positive."));
                }
                let job_id = lock(&self.state.networks)
                    .get_or_create(*net_id)
                    .queue_job(&item, *count as u64, DEFAULT_CRAFT_DURATION_TICKS);
                format!(
                    "[IntegratedTerminals] Queued crafting job #{} on network #{}: {} x{}.",
                    job_id, net_id, item, count
                )
            }
            ["integratedterminals", "job", "cancel"] => {
                let Some(CommandArgumentValue::Integer(net_id)) = command.argument("network") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <network> integer."));
                };
                let Some(CommandArgumentValue::Integer(job_id)) = command.argument("job") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <job> integer."));
                };
                let cancelled = lock(&self.state.networks)
                    .get_mut(*net_id)
                    .is_some_and(|n| n.cancel_job((*job_id).max(0) as u32));
                if cancelled {
                    format!(
                        "[IntegratedTerminals] Cancelled job #{} on network #{}.",
                        job_id, net_id
                    )
                } else {
                    format!(
                        "[IntegratedTerminals] Job #{} not found on network #{}.",
                        job_id, net_id
                    )
                }
            }
            ["integratedterminals", "link"] => {
                let Some(CommandArgumentValue::Integer(net_id)) = command.argument("network") else {
                    return Some(Text::literal("[IntegratedTerminals] Missing <network> integer."));
                };
                lock(&self.state.networks).get_or_create(*net_id);
                let Some(p_uuid) = player_uuid else {
                    return Some(Text::literal(
                        "[IntegratedTerminals] Only players can link a held portable terminal.",
                    ));
                };
                let Some(living) = game::living(&*host, p_uuid) else {
                    return Some(Text::literal("[IntegratedTerminals] Player entity unavailable."));
                };
                let Some(mut held) = living.hand_item(&*host, Hand::Main) else {
                    return Some(Text::literal(
                        "[IntegratedTerminals] Hold a Portable Storage Terminal to link it.",
                    ));
                };
                if game::item_id(&*host, &held) != rules::ITEM_TERMINAL_STORAGE_PORTABLE {
                    return Some(Text::literal(
                        "[IntegratedTerminals] Hold a Portable Storage Terminal to link it.",
                    ));
                }
                game::set_group_id(&mut held, *net_id);
                let _ = living.set_hand_item(host, Hand::Main, Some(held));
                format!("[IntegratedTerminals] Linked portable terminal to network #{net_id}.")
            }
            ["integratedterminals", "ender"] => {
                let Some(p_uuid) = player_uuid else {
                    return Some(Text::literal(
                        "[IntegratedTerminals] Ender Chest tab enabled: true (craft portable terminal + eye of ender).",
                    ));
                };
                let held = game::living(&*host, p_uuid)
                    .and_then(|l| l.hand_item(&*host, Hand::Main));
                match held {
                    Some(stack) if game::item_id(&*host, &stack) == rules::ITEM_TERMINAL_STORAGE_PORTABLE => {
                        if game::is_ender_upgraded(&stack) {
                            "[IntegratedTerminals] Held Portable Storage Terminal is Ender-upgraded.".to_string()
                        } else {
                            "[IntegratedTerminals] Held Portable Storage Terminal is NOT Ender-upgraded. Combine with an Eye of Ender in crafting.".to_string()
                        }
                    }
                    _ => "[IntegratedTerminals] Hold a Portable Storage Terminal or right-click a placed Storage Terminal with an Eye of Ender.".to_string(),
                }
            }
            _ => return None,
        };
        Some(Text::literal(msg))
    }
}

#[mod_api::horizon_mod]
impl Hooks for Integratedterminals {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let storage_key = r.block_key(rules::BLOCK_PART_TERMINAL_STORAGE);
        *lock(&self.state.storage_block_key) = Some(storage_key);
        r.block_part(storage_key, StorageTerminalPart(self.state.clone()));

        let crafting_key = r.block_key(rules::BLOCK_PART_TERMINAL_CRAFTING_JOB);
        r.block_part(crafting_key, CraftingJobTerminalPart(self.state.clone()));

        let portable_key = r.item_key(rules::ITEM_TERMINAL_STORAGE_PORTABLE);
        r.item_part(portable_key, PortableTerminalPart(self.state.clone()));

        let ender_upgrade = recipes::EnderUpgradeKind::new(r);
        r.register_crafting_recipe_serializer(rules::RECIPE_ENDER_UPGRADE, ender_upgrade);
    }

    fn component_types(&self, _ctx: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.types.push(rules::COMPONENT_GROUP_ID.to_string());
        event.types.push(rules::COMPONENT_ENDER_UPGRADED.to_string());
    }

    fn server_tick(&self, _host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        let mut count = lock(&self.state.tick_counter);
        *count += 1;
        // Tick networks every 20 ticks (1 second) matching GUI update frequency.
        if *count % 20 == 0 {
            let mut nets = lock(&self.state.networks);
            let finished = nets.tick_all(20);
            for (net_id, _job_id, out_id, qty) in finished {
                nets.get_or_create(net_id).deposit_item(&out_id, qty);
            }
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS.iter().chain(EXTRA_COMMANDS.iter()) {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match self.execute_command(host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(line);
                Flow::Cancel
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_commands_on_fake_host() {
        let entries = vec![ModEntry::new(rules::MOD_ID, Box::new(Integratedterminals::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let m = Integratedterminals::default();

            let mut commands = Vec::new();
            let mut cmd_event = RegisterCommandsEvent { commands: &mut commands };
            m.register_commands(&mut host, &mut cmd_event);
            assert_eq!(commands.len(), COMMANDS.len() + EXTRA_COMMANDS.len());
        });
    }

    #[test]
    fn command_network_lifecycle_and_query() {
        let m = Integratedterminals::default();
        let id = lock(&m.state.networks).create_network();
        assert_eq!(id, 1);

        {
            let mut nets = lock(&m.state.networks);
            let net = nets.get_mut(id).unwrap();
            net.storage_terminals = 1;
            net.crafting_terminals = 1;
            net.deposit_item("minecraft:iron_ingot", 64);
            net.deposit_item("minecraft:diamond_block", 12);
            net.deposit_item("integratedterminals:menril_glass", 8);
        }

        let summary = m.state.format_network_summary(1);
        assert!(summary.contains("3 item types"));
        assert!(summary.contains("84 total"));
        assert!(summary.contains("3 FE/t"));

        let filtered = m.state.format_network_items(1, "@integratedterminals");
        assert!(filtered.contains("integratedterminals:menril_glass x8"));
        assert!(!filtered.contains("minecraft:iron_ingot"));
    }

    #[test]
    fn job_queue_and_server_tick_completion() {
        let m = Integratedterminals::default();
        let net_id = lock(&m.state.networks).create_network();
        let job_id = lock(&m.state.networks)
            .get_mut(net_id)
            .unwrap()
            .queue_job("integratedterminals:menril_glass", 4, 40);
        assert_eq!(job_id, 1);

        let mut nets = lock(&m.state.networks);
        for _ in 0..5 {
            let finished = nets.tick_all(20);
            for (nid, _jid, out_id, qty) in finished {
                nets.get_or_create(nid).deposit_item(&out_id, qty);
            }
        }
        let net = nets.get(net_id).unwrap();
        assert_eq!(net.items.get("integratedterminals:menril_glass").unwrap().quantity, 4);
        assert_eq!(net.crafting_jobs[0].status, rules::CraftingJobStatus::Finished);
        drop(nets);

        // Verify storage & crafting terminal registration tracking.
        let placed = m.state.ensure_storage_terminal("minecraft:overworld", [1, 64, 2]);
        assert_eq!(placed.network_id, 1);
        assert!(!placed.ender_upgraded);
        let craft_net = m.state.ensure_crafting_terminal("minecraft:overworld", [2, 64, 2]);
        assert_eq!(craft_net, 1);
        assert_eq!(lock(&m.state.networks).total_energy_rate(), 3);
    }

    #[test]
    fn ender_upgrade_component_round_trip() {
        let entries = vec![ModEntry::new(rules::MOD_ID, Box::new(Integratedterminals::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let portable = Identifier::parse(rules::ITEM_TERMINAL_STORAGE_PORTABLE).unwrap();
            let eye = Identifier::parse("minecraft:ender_eye").unwrap();
            host.registries
                .resolve_items([portable.clone(), eye.clone()])
                .unwrap();
            let key = host.item_key(&portable).unwrap();
            let mut stack = ItemStack::new(key, 1).unwrap();
            assert!(!game::is_ender_upgraded(&stack));
            assert_eq!(game::get_group_id(&stack), None);

            game::set_group_id(&mut stack, 42);
            game::set_ender_upgraded(&mut stack, true);
            assert!(game::is_ender_upgraded(&stack));
            assert_eq!(game::get_group_id(&stack), Some(42));
        });
    }

    #[test]
    fn command_uses_valid_horizon_argument_types() {
        for usage in COMMANDS.iter().chain(EXTRA_COMMANDS.iter()) {
            assert!(!usage.contains(":int>"), "use <name:integer> not :int in {usage}");
            for token in usage.split_whitespace() {
                if token.starts_with('<') && token.ends_with('>') {
                    assert!(token.contains(':'), "bare argument {token} in {usage}");
                }
            }
        }
    }

    #[test]
    fn command_accepts_both_id_and_string_for_item_and_fluid_args() {
        let mut host = FakeHost::new();
        let m = Integratedterminals::default();
        let src = CommandSource::Console {
            permission: PermissionLevel::Gamemasters,
        };

        let cmd_id = CommandInvocation::new(
            vec!["integratedterminals".into(), "network".into(), "deposit".into()],
            vec![
                CommandArgument::new("network".into(), CommandArgumentValue::Integer(1)),
                CommandArgument::new(
                    "item".into(),
                    CommandArgumentValue::Id(Identifier::parse("minecraft:gold_ingot").unwrap()),
                ),
                CommandArgument::new("count".into(), CommandArgumentValue::Integer(12)),
            ],
            DimensionKey::OVERWORLD,
            [0.0, 100.0, 0.0],
        );
        let out = m.execute_command(&mut host, &src, &cmd_id).unwrap();
        assert_eq!(
            out.plain(),
            "[IntegratedTerminals] Deposited 12x minecraft:gold_ingot into network #1 (total: 12)."
        );

        let cmd_str = CommandInvocation::new(
            vec!["integratedterminals".into(), "network".into(), "extract".into()],
            vec![
                CommandArgument::new("network".into(), CommandArgumentValue::Integer(1)),
                CommandArgument::new(
                    "item".into(),
                    CommandArgumentValue::String("minecraft:gold_ingot".into()),
                ),
                CommandArgument::new("count".into(), CommandArgumentValue::Integer(5)),
            ],
            DimensionKey::OVERWORLD,
            [0.0, 100.0, 0.0],
        );
        let out = m.execute_command(&mut host, &src, &cmd_str).unwrap();
        assert_eq!(
            out.plain(),
            "[IntegratedTerminals] Extracted 5x minecraft:gold_ingot from network #1."
        );

        let cmd_fluid = CommandInvocation::new(
            vec![
                "integratedterminals".into(),
                "network".into(),
                "fluid".into(),
                "deposit".into(),
            ],
            vec![
                CommandArgument::new("network".into(), CommandArgumentValue::Integer(1)),
                CommandArgument::new(
                    "fluid".into(),
                    CommandArgumentValue::Id(Identifier::parse("minecraft:water").unwrap()),
                ),
                CommandArgument::new("amount".into(), CommandArgumentValue::Integer(1000)),
            ],
            DimensionKey::OVERWORLD,
            [0.0, 100.0, 0.0],
        );
        let out = m.execute_command(&mut host, &src, &cmd_fluid).unwrap();
        assert_eq!(
            out.plain(),
            "[IntegratedTerminals] Deposited 1000 mB minecraft:water into network #1 (total: 1000 mB)."
        );

        let cmd_fluids = CommandInvocation::new(
            vec!["integratedterminals".into(), "network".into(), "fluids".into()],
            vec![CommandArgument::new("network".into(), CommandArgumentValue::Integer(1))],
            DimensionKey::OVERWORLD,
            [0.0, 100.0, 0.0],
        );
        let out = m.execute_command(&mut host, &src, &cmd_fluids).unwrap();
        assert!(out.plain().contains("minecraft:water 1000 mB"));

        let cmd_job = CommandInvocation::new(
            vec!["integratedterminals".into(), "job".into(), "start".into()],
            vec![
                CommandArgument::new("network".into(), CommandArgumentValue::Integer(1)),
                CommandArgument::new(
                    "item".into(),
                    CommandArgumentValue::Id(Identifier::parse(rules::BLOCK_MENRIL_GLASS).unwrap()),
                ),
                CommandArgument::new("count".into(), CommandArgumentValue::Integer(3)),
            ],
            DimensionKey::OVERWORLD,
            [0.0, 100.0, 0.0],
        );
        let out = m.execute_command(&mut host, &src, &cmd_job).unwrap();
        assert!(out.plain().contains("Queued crafting job #1"));
    }

    #[test]
    fn remove_terminal_decrements_network_counts_including_ender() {
        let m = Integratedterminals::default();
        let placed = m.state.ensure_storage_terminal("minecraft:overworld", [0, 100, 0]);
        assert_eq!(placed.network_id, 1);
        {
            let mut terminals = lock(&m.state.storage_terminals);
            terminals.get_mut(&("minecraft:overworld".into(), [0, 100, 0])).unwrap().ender_upgraded = true;
        }
        lock(&m.state.networks).get_mut(1).unwrap().ender_upgraded_terminals = 1;
        m.state.ensure_crafting_terminal("minecraft:overworld", [1, 100, 0]);
        assert_eq!(lock(&m.state.networks).total_energy_rate(), 3);

        assert!(m.state.remove_storage_terminal("minecraft:overworld", [0, 100, 0]));
        assert!(!m.state.remove_storage_terminal("minecraft:overworld", [0, 100, 0]));
        assert!(m.state.remove_crafting_terminal("minecraft:overworld", [1, 100, 0]));

        let nets = lock(&m.state.networks);
        let net = nets.get(1).unwrap();
        assert_eq!(net.storage_terminals, 0);
        assert_eq!(net.crafting_terminals, 0);
        assert_eq!(net.ender_upgraded_terminals, 0);
        assert_eq!(nets.total_energy_rate(), 0);
    }

    #[test]
    fn ender_upgrade_recipe_matches_and_preserves_group_id() {
        let entries = vec![ModEntry::new(rules::MOD_ID, Box::new(Integratedterminals::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let portable_id = Identifier::parse(rules::ITEM_TERMINAL_STORAGE_PORTABLE).unwrap();
            let eye_id = Identifier::parse("minecraft:ender_eye").unwrap();
            let dirt_id = Identifier::parse("minecraft:dirt").unwrap();
            host.registries
                .resolve_items([portable_id.clone(), eye_id.clone(), dirt_id.clone()])
                .unwrap();

            let portable_key = host.item_key(&portable_id).unwrap();
            let eye_key = host.item_key(&eye_id).unwrap();
            let dirt_key = host.item_key(&dirt_id).unwrap();

            let mut portable = ItemStack::new(portable_key, 1).unwrap();
            game::set_group_id(&mut portable, 7);
            let eye = ItemStack::new(eye_key, 1).unwrap();
            let dirt = ItemStack::new(dirt_key, 1).unwrap();

            let kind = recipes::EnderUpgradeKind::from_keys(portable_key, eye_key);
            let recipe = kind.decode("{}").unwrap();

            let valid_grid = CraftingGrid::new(
                2,
                2,
                vec![Some(portable.clone()), Some(eye.clone()), None, None],
            )
            .unwrap();
            assert!(kind.matches(&recipe, valid_grid.clone()));
            let out = kind.assemble(&recipe, valid_grid).unwrap();
            assert_eq!(out.count(), 1);
            assert!(game::is_ender_upgraded(&out));
            assert_eq!(game::get_group_id(&out), Some(7));

            // Already ender-upgraded terminal must not match again.
            let upgraded_grid = CraftingGrid::new(
                2,
                2,
                vec![Some(out), Some(eye.clone()), None, None],
            )
            .unwrap();
            assert!(!kind.matches(&recipe, upgraded_grid));

            // Extra item must not match.
            let extra_grid = CraftingGrid::new(
                2,
                2,
                vec![Some(portable), Some(eye), Some(dirt), None],
            )
            .unwrap();
            assert!(!kind.matches(&recipe, extra_grid));
        });
    }
}
