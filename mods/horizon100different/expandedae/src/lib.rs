//! Horizon port of Expanded AE (`expandedae`).
//!
//! Pure domain rules, math, catalogs, and state machines live in [`rules`] (zero Horizon types,
//! unit-tested in `tests/logic/`). Horizon host glue, parts, block entities, and commands live here.

pub mod rules;
mod game;
mod optional_data;

use mod_api::*;
use rules::{
    cluster_parallel_ops, cluster_total_threads, compute_pattern_refill, format_compact_number,
    io_port_power_draw_ae_t, io_port_transfer_rate, scale_pattern_amounts, should_block_push,
    upgrades_for_machine, AeColor, BlockingMode, ColorableDriveState, ControllerConfig, ExpTier,
    IoPortState, PatternProviderState, ALL_BLOCKS, ALL_ITEMS, COLORABLE_DRIVE_SLOTS,
    EXP_PATTERN_PROVIDER_SLOTS, IO_PORT_CELL_SLOTS, IO_PORT_MAX_UPGRADE_SLOTS,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const BE_PATTERN_PROVIDER: &str = "exp_pattern_provider";
const BE_IO_PORT: &str = "exp_io_port";
const BE_COLORABLE_DRIVE: &str = "colorable_drive";

const BLOCK_PATTERN_PROVIDER: &str = "expandedae:exp_pattern_provider";
const BLOCK_IO_PORT: &str = "expandedae:exp_io_port";
const BLOCK_COLORABLE_DRIVE: &str = "expandedae:colorable_drive";

const ITEM_PATTERN_PROVIDER_PART: &str = "expandedae:exp_pattern_provider_part";
const ITEM_ENCODING_TERMINAL: &str = "expandedae:exp_encoding_terminal";
const ITEM_PATTERN_PROVIDER_UPGRADE: &str = "expandedae:exp_pattern_provider_upgrade";
const ITEM_AUTO_COMPLETE_CARD: &str = "expandedae:auto_complete_card";
const ITEM_PATTERN_REFILLER_CARD: &str = "expandedae:pattern_refiller_card";
const ITEM_GREATER_ACCEL_CARD: &str = "expandedae:greater_accel_card";
const ITEM_WIRELESS_EXP_ENCODING_TERMINAL: &str = "expandedae:wireless_exp_encoding_terminal";

const NBT_STATE_KEY: &str = "eae_state";

type WorldPos = (String, [i32; 3]);

/// Shared mutable state held across Horizon hooks and Parts.
#[derive(Default)]
pub struct State {
    providers: Mutex<HashMap<WorldPos, PatternProviderState>>,
    io_ports: Mutex<HashMap<WorldPos, IoPortState>>,
    drives: Mutex<HashMap<WorldPos, ColorableDriveState>>,
    controller_config: Mutex<ControllerConfig>,
    loaded_mods: Mutex<Vec<String>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
pub struct Expandedae {
    s: Arc<State>,
}

/// Commands exposed by the Expanded AE Horizon port.
const COMMANDS: [&str; 9] = [
    "expandedae probe",
    "expandedae status",
    "expandedae tiers",
    "expandedae ioport <speed:integer> <greater:integer>",
    "expandedae scale <factor:integer> <a:long> <b:long>",
    "expandedae format <value:long>",
    "expandedae blockmode <mode:word> <target_item:id> <pattern_input:id>",
    "expandedae upgrades <machine:word>",
    "expandedae controller <max_size:integer> <ignore_rules:boolean>",
];

/// Read a command argument that Horizon may deliver as either `Id` or `String`.
fn arg_id_or_string(command: &CommandInvocation, name: &str) -> Option<String> {
    match command.argument(name) {
        Some(CommandArgumentValue::Id(id)) => Some(id.to_string()),
        Some(CommandArgumentValue::String(v)) => Some(v.clone()),
        _ => None,
    }
}

/// Return the cross-mod data pack files enabled for the given loaded mod IDs.
pub fn data_pack_files_for_mods(loaded_ids: &[&str]) -> Vec<(String, Vec<u8>)> {
    optional_data::OPTIONAL_CROSS_MOD_RECIPES
        .iter()
        .filter(|(_, required, forbidden, _)| {
            required.iter().all(|m| loaded_ids.contains(m))
                && forbidden.iter().all(|m| !loaded_ids.contains(m))
        })
        .map(|(path, _, _, bytes)| ((*path).to_string(), (*bytes).to_vec()))
        .collect()
}

/// Execute a parsed `/expandedae` command, returning `None` if it is not ours.
pub fn run_command(s: &State, command: &CommandInvocation) -> Option<String> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"expandedae") {
        return None;
    }
    let out = match words.as_slice() {
        ["expandedae", "probe"] => format!(
            "expandedae ok blocks={} items={} tiers={} max_controller={}",
            ALL_BLOCKS.len(),
            ALL_ITEMS.len(),
            ExpTier::ALL.len(),
            lock(&s.controller_config).max_controller_size
        ),
        ["expandedae", "status"] => {
            let pp = lock(&s.providers).len();
            let io = lock(&s.io_ports).len();
            let dr = lock(&s.drives).len();
            let cfg = *lock(&s.controller_config);
            format!(
                "Expanded AE: blocks={} items={} active_be(pp={pp}, io={io}, drive={dr}) controller(max={}, ignore_rules={})",
                ALL_BLOCKS.len(),
                ALL_ITEMS.len(),
                cfg.max_controller_size,
                cfg.ignore_controller_rules
            )
        }
        ["expandedae", "tiers"] => {
            let summary = ExpTier::ALL
                .iter()
                .map(|t| format!("{}={}", t.affix(), t.threads()))
                .collect::<Vec<_>>()
                .join(" ");
            format!("Expanded AE crafting tiers ({}): {summary}", ExpTier::ALL.len())
        }
        ["expandedae", "ioport"] => {
            let speed = match command.argument("speed") {
                Some(CommandArgumentValue::Integer(v)) => (*v).clamp(0, 5) as u8,
                _ => return None,
            };
            let greater = match command.argument("greater") {
                Some(CommandArgumentValue::Integer(v)) => (*v).clamp(0, 5) as u8,
                _ => return None,
            };
            let rate = io_port_transfer_rate(speed, greater);
            let power = io_port_power_draw_ae_t(speed, greater);
            format!(
                "IO Port (speed={speed}, greater={greater}): {} B/tick ({rate}), power={power} AE/t",
                format_compact_number(rate)
            )
        }
        ["expandedae", "scale"] => {
            let factor = match command.argument("factor") {
                Some(CommandArgumentValue::Integer(v)) => *v,
                _ => return None,
            };
            let a = match command.argument("a") {
                Some(CommandArgumentValue::Long(v)) => *v,
                _ => return None,
            };
            let b = match command.argument("b") {
                Some(CommandArgumentValue::Long(v)) => *v,
                _ => return None,
            };
            match scale_pattern_amounts(&[a, b], factor) {
                Some(res) => format!("scaled({factor}): [{}, {}] -> [{}, {}]", a, b, res[0], res[1]),
                None => format!("scaled({factor}): rejected (overflow or non-divisible)"),
            }
        }
        ["expandedae", "format"] => {
            let value = match command.argument("value") {
                Some(CommandArgumentValue::Long(v)) if *v >= 0 => *v as u128,
                Some(CommandArgumentValue::Long(v)) => return Some(format!("format({v}): negative unsupported")),
                _ => return None,
            };
            format!("format({value}) = {}", format_compact_number(value))
        }
        ["expandedae", "blockmode"] => {
            let mode_str = match command.argument("mode") {
                Some(CommandArgumentValue::String(v)) => v.as_str(),
                _ => return None,
            };
            let Some(target) = arg_id_or_string(command, "target_item") else {
                return None;
            };
            let Some(input) = arg_id_or_string(command, "pattern_input") else {
                return None;
            };
            let Some(mode) = BlockingMode::parse(mode_str) else {
                return Some(format!("unknown blocking mode '{mode_str}' (use default|all|smart)"));
            };
            let target_list = if target == "empty" || target == "-" {
                Vec::new()
            } else {
                vec![target.as_str()]
            };
            let blocked = should_block_push(mode, &target_list, &[input.as_str()]);
            format!(
                "blockmode={} target={target} input={input} -> blocked={blocked} ({})",
                mode.as_str(),
                mode.description()
            )
        }
        ["expandedae", "upgrades"] => {
            let machine = match command.argument("machine") {
                Some(CommandArgumentValue::String(v)) => v.as_str(),
                _ => return None,
            };
            let rules = upgrades_for_machine(machine);
            if rules.is_empty() {
                format!("no Expanded AE upgrade rules for '{machine}'")
            } else {
                let list = rules
                    .iter()
                    .map(|r| format!("{} (max {})", r.card_id, r.max_count))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("upgrades({machine}): {list}")
            }
        }
        ["expandedae", "controller"] => {
            let max_size = match command.argument("max_size") {
                Some(CommandArgumentValue::Integer(v)) => *v,
                _ => return None,
            };
            let ignore = match command.argument("ignore_rules") {
                Some(CommandArgumentValue::Boolean(v)) => *v,
                _ => return None,
            };
            let mut cfg = lock(&s.controller_config);
            cfg.set_max_size(max_size);
            cfg.ignore_controller_rules = ignore;
            format!(
                "controller config updated: max_controller_size={} ignore_controller_rules={}",
                cfg.max_controller_size, cfg.ignore_controller_rules
            )
        }
        _ => return None,
    };
    Some(out)
}

// ---------------------------------------------------------------------------
// Block & BlockEntity Parts
// ---------------------------------------------------------------------------

pub struct PatternProviderPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockEntityPart for PatternProviderPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let key = (host.dimension().to_string(), event.pos);
        let mut map = lock(&self.0.providers);
        let encoded_opt = game::read_nbt_string(&event.entity.nbt, NBT_STATE_KEY);
        let entry = map
            .entry(key)
            .or_insert_with(|| encoded_opt.as_deref().map(PatternProviderState::decode).unwrap_or_default());
        let encoded = entry.encode();
        if encoded_opt.as_deref() != Some(encoded.as_str()) {
            game::write_nbt_string(&mut event.entity.nbt, NBT_STATE_KEY, encoded);
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for PatternProviderPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let dim = event.click.dimension.key().id().to_string();
        let key = (dim, event.click.pos);
        let held = event.click.stack.map(|st| game::item_id(&*host, st)).unwrap_or_default();
        let msg = {
            let mut map = lock(&self.0.providers);
            let st = map.entry(key).or_default();
            if held == ITEM_AUTO_COMPLETE_CARD {
                if st.install_auto_complete() {
                    format!(
                        "Installed Auto Complete Card (1/1) in ME Expanded Pattern Provider ({} slots).",
                        EXP_PATTERN_PROVIDER_SLOTS
                    )
                } else {
                    "Auto Complete Card is already installed (max 1).".to_string()
                }
            } else {
                st.blocking_mode = st.blocking_mode.next();
                format!(
                    "ME Expanded Pattern Provider: slots={EXP_PATTERN_PROVIDER_SLOTS}, blocking={} ({}), auto_complete={}",
                    st.blocking_mode.as_str(),
                    st.blocking_mode.description(),
                    st.auto_complete_card
                )
            }
        };
        game::tell(host, event.click.player, msg);
        Some(InteractionResult::Success)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let dim = event.click.dimension.key().id().to_string();
        let key = (dim, event.click.pos);
        let msg = {
            let mut map = lock(&self.0.providers);
            let st = map.entry(key).or_default();
            st.blocking_mode = st.blocking_mode.next();
            format!(
                "ME Expanded Pattern Provider: slots={EXP_PATTERN_PROVIDER_SLOTS}, blocking={} ({}), auto_complete={}",
                st.blocking_mode.as_str(),
                st.blocking_mode.description(),
                st.auto_complete_card
            )
        };
        game::tell(host, event.click.player, msg);
        Some(InteractionResult::Success)
    }
}

pub struct IoPortPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockEntityPart for IoPortPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let key = (host.dimension().to_string(), event.pos);
        let mut map = lock(&self.0.io_ports);
        let encoded_opt = game::read_nbt_string(&event.entity.nbt, NBT_STATE_KEY);
        let entry = map
            .entry(key)
            .or_insert_with(|| encoded_opt.as_deref().map(IoPortState::decode).unwrap_or_default());
        let moved = entry.tick_transfer();
        let encoded = entry.encode();
        if moved > 0 || encoded_opt.as_deref() != Some(encoded.as_str()) {
            game::write_nbt_string(&mut event.entity.nbt, NBT_STATE_KEY, encoded);
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for IoPortPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let dim = event.click.dimension.key().id().to_string();
        let key = (dim, event.click.pos);
        let held = event.click.stack.map(|st| game::item_id(&*host, st)).unwrap_or_default();
        let msg = {
            let mut map = lock(&self.0.io_ports);
            let st = map.entry(key).or_default();
            if held == ITEM_GREATER_ACCEL_CARD {
                if st.install_greater_accel_card() {
                    format!(
                        "Installed Greater Acceleration Card ({}/{IO_PORT_MAX_UPGRADE_SLOTS}): {} B/tick, {} AE/t",
                        st.used_upgrade_slots(),
                        format_compact_number(st.transfer_rate()),
                        st.power_draw()
                    )
                } else {
                    format!("IO Port upgrade slots full ({IO_PORT_MAX_UPGRADE_SLOTS}/{IO_PORT_MAX_UPGRADE_SLOTS}).")
                }
            } else {
                st.fullness_mode = st.fullness_mode.next();
                format!(
                    "ME Expanded IO Port: cells={IO_PORT_CELL_SLOTS}+{IO_PORT_CELL_SLOTS}, mode={}, rate={} B/tick, upgrades={}/{IO_PORT_MAX_UPGRADE_SLOTS} (speed={}, greater={}), power={} AE/t",
                    st.fullness_mode.as_str(),
                    format_compact_number(st.transfer_rate()),
                    st.used_upgrade_slots(),
                    st.speed_cards,
                    st.greater_accel_cards,
                    st.power_draw()
                )
            }
        };
        game::tell(host, event.click.player, msg);
        Some(InteractionResult::Success)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let dim = event.click.dimension.key().id().to_string();
        let key = (dim, event.click.pos);
        let msg = {
            let mut map = lock(&self.0.io_ports);
            let st = map.entry(key).or_default();
            st.fullness_mode = st.fullness_mode.next();
            format!(
                "ME Expanded IO Port: mode={}, rate={} B/tick, power={} AE/t",
                st.fullness_mode.as_str(),
                format_compact_number(st.transfer_rate()),
                st.power_draw()
            )
        };
        game::tell(host, event.click.player, msg);
        Some(InteractionResult::Success)
    }
}

pub struct ColorableDrivePart(Arc<State>);

#[mod_api::horizon_part]
impl BlockEntityPart for ColorableDrivePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let key = (host.dimension().to_string(), event.pos);
        let mut map = lock(&self.0.drives);
        let encoded_opt = game::read_nbt_string(&event.entity.nbt, NBT_STATE_KEY);
        let entry = map
            .entry(key)
            .or_insert_with(|| encoded_opt.as_deref().map(ColorableDriveState::decode).unwrap_or_default());
        let encoded = entry.encode();
        if encoded_opt.as_deref() != Some(encoded.as_str()) {
            game::write_nbt_string(&mut event.entity.nbt, NBT_STATE_KEY, encoded);
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for ColorableDrivePart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let dim = event.click.dimension.key().id().to_string();
        let key = (dim, event.click.pos);
        let held = event.click.stack.map(|st| game::item_id(&*host, st)).unwrap_or_default();
        let msg = {
            let mut map = lock(&self.0.drives);
            let st = map.entry(key).or_default();
            if let Some(color) = AeColor::from_dye_item_id(&held) {
                st.recolor(color);
                format!(
                    "ME Colorable Drive recolored to {} ({COLORABLE_DRIVE_SLOTS} cell slots).",
                    st.color.as_str()
                )
            } else {
                format!(
                    "ME Colorable Drive: color={}, slots={}/{COLORABLE_DRIVE_SLOTS} (right-click with dye to recolor).",
                    st.color.as_str(),
                    st.cells_installed
                )
            }
        };
        game::tell(host, event.click.player, msg);
        Some(InteractionResult::Success)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let dim = event.click.dimension.key().id().to_string();
        let key = (dim, event.click.pos);
        let msg = {
            let mut map = lock(&self.0.drives);
            let st = map.entry(key).or_default();
            format!(
                "ME Colorable Drive: color={}, slots={}/{COLORABLE_DRIVE_SLOTS} (right-click with dye to recolor).",
                st.color.as_str(),
                st.cells_installed
            )
        };
        game::tell(host, event.click.player, msg);
        Some(InteractionResult::Success)
    }
}

/// Interactive inspection part for all 21 crafting unit / co-processor blocks.
pub struct CraftingUnitPart;

impl CraftingUnitPart {
    fn describe(&self, host: &mut dyn ServerHost, state: BlockState, click: &BlockClick<'_>) -> Option<InteractionResult> {
        let block_id = state.block().id(&*host);
        let Some(tier) = ExpTier::from_block_id(&block_id) else {
            return None;
        };
        let msg = if let Some(level) = host.level(click.dimension.key().id()) {
            let cluster = game::scan_crafting_cluster(&*host, level, click.pos);
            let total_threads = cluster_total_threads(&cluster);
            let parallel = cluster_parallel_ops(&cluster);
            format!(
                "{}: {} threads | connected cluster: {} blocks, {} threads ({} parallel ops)",
                tier.display_name(),
                format_compact_number(tier.threads() as u128),
                cluster.len(),
                format_compact_number(total_threads as u128),
                format_compact_number(parallel as u128),
            )
        } else {
            format!("{}: {} threads", tier.display_name(), tier.threads())
        };
        game::tell(host, click.player, msg);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockPart for CraftingUnitPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        self.describe(host, event.state, event.click)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        self.describe(host, event.state, event.click)
    }
}

// ---------------------------------------------------------------------------
// Item Parts
// ---------------------------------------------------------------------------

pub struct InfoCardPart(&'static str);

#[mod_api::horizon_part]
impl ItemPart for InfoCardPart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        if let HostSide::Server(host) = host {
            game::tell(host, event.player, self.0);
        }
        Some(InteractionResult::Success)
    }
}

pub struct ProviderUpgradeItemPart;

#[mod_api::horizon_part]
impl ItemPart for ProviderUpgradeItemPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let dim = host.dimension().to_string();
        let Some(level) = host.level(&dim) else {
            return None;
        };
        let target_id = game::block_id_at(&*host, level, event.pos).unwrap_or_default();
        if target_id == "ae2:pattern_provider" || target_id == "extendedae:ex_pattern_provider" {
            if game::set_block(host, level, event.pos, BLOCK_PATTERN_PROVIDER) {
                game::tell(
                    host,
                    event.player,
                    "Upgraded Pattern Provider to ME Expanded Pattern Provider (72 slots).",
                );
                return Some(InteractionResult::Success);
            }
        }
        game::tell(
            host,
            event.player,
            format!("Expanded Pattern Provider Upgrade: target '{target_id}' is not an AE2/ExtendedAE Pattern Provider."),
        );
        Some(InteractionResult::Pass)
    }
}

pub struct TerminalItemPart {
    wireless: bool,
}

#[mod_api::horizon_part]
impl ItemPart for TerminalItemPart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        if let HostSide::Server(host) = host {
            let (pull, after) = compute_pattern_refill(0, 64);
            let label = if self.wireless {
                "Wireless Expanded Pattern Encoding Terminal"
            } else {
                "Expanded Pattern Encoding Terminal"
            };
            game::tell(
                host,
                event.player,
                format!(
                    "{label}: use `/expandedae scale <factor> <a> <b>` for multiply/divide scaling (Shift=2x, Ctrl=8x, refill example: +{pull} -> {after})."
                ),
            );
        }
        Some(InteractionResult::Success)
    }
}

// ---------------------------------------------------------------------------
// Hooks
// ---------------------------------------------------------------------------

#[mod_api::horizon_mod]
impl Hooks for Expandedae {
    fn register(&self, r: &mut dyn Registrar, ctx: &RegistrationContext) {
        let s = &self.s;
        *lock(&s.loaded_mods) = ctx.mods().ids().map(str::to_owned).collect();

        // Block entities matching ExpBlockEntities
        let pp_be = r
            .block_entity_type(BE_PATTERN_PROVIDER)
            .blocks(&[BLOCK_PATTERN_PROVIDER])
            .build();
        let io_be = r
            .block_entity_type(BE_IO_PORT)
            .blocks(&[BLOCK_IO_PORT])
            .build();
        let drive_be = r
            .block_entity_type(BE_COLORABLE_DRIVE)
            .blocks(&[BLOCK_COLORABLE_DRIVE])
            .build();

        let _ = r.block_entity_part(&pp_be, PatternProviderPart(s.clone()));
        let _ = r.block_entity_part(&io_be, IoPortPart(s.clone()));
        let _ = r.block_entity_part(&drive_be, ColorableDrivePart(s.clone()));

        for tier in ExpTier::ALL {
            let key = r.block_key(tier.block_id());
            r.block_part(key, CraftingUnitPart);
        }

        // Item parts matching ExpItems
        let pp_part_key = r.item_key(ITEM_PATTERN_PROVIDER_PART);
        r.item_part(
            pp_part_key,
            InfoCardPart("Expanded Pattern Provider Part: 72 pattern slots, Smart/All/Default blocking modes (AE2 cable bus required for live attachment)."),
        );
        let upgrade_key = r.item_key(ITEM_PATTERN_PROVIDER_UPGRADE);
        r.item_part(upgrade_key, ProviderUpgradeItemPart);
        let auto_key = r.item_key(ITEM_AUTO_COMPLETE_CARD);
        r.item_part(
            auto_key,
            InfoCardPart("Auto Complete Card: automatically completes single-request crafting jobs (max 1 per Pattern Provider)."),
        );
        let refill_key = r.item_key(ITEM_PATTERN_REFILLER_CARD);
        r.item_part(
            refill_key,
            InfoCardPart("Pattern Refiller Card: automatically refills blank patterns up to 64 in encoding terminals (max 1)."),
        );
        let greater_key = r.item_key(ITEM_GREATER_ACCEL_CARD);
        r.item_part(
            greater_key,
            InfoCardPart("Greater Acceleration Card: multiplies ME Expanded IO Port throughput by 2^(3n-1) at high AE/t cost (max 5)."),
        );
        let term_key = r.item_key(ITEM_ENCODING_TERMINAL);
        r.item_part(term_key, TerminalItemPart { wireless: false });
        let wterm_key = r.item_key(ITEM_WIRELESS_EXP_ENCODING_TERMINAL);
        r.item_part(wterm_key, TerminalItemPart { wireless: true });
    }

    fn data_pack_files(&self, _host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        let mods = lock(&self.s.loaded_mods);
        let ids: Vec<&str> = mods.iter().map(String::as_str).collect();
        event.files.extend(data_pack_files_for_mods(&ids));
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match run_command(&self.s, event.command) {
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

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("expandedae", Box::new(Expandedae::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut cmds = Vec::new();
            let mut reg_ev = RegisterCommandsEvent { commands: &mut cmds };
            let mod_inst = Expandedae::default();
            mod_inst.register_commands(&mut host, &mut reg_ev);
            assert_eq!(cmds.len(), COMMANDS.len());
            assert!(rules::is_valid_id("expandedae"));
        });
    }

    #[test]
    fn command_handlers_produce_expected_outputs() {
        let state = State::default();
        let dim = DimensionKey::OVERWORLD;
        let origin = [0.0, 64.0, 0.0];
        let arg = |name: &str, val: CommandArgumentValue| CommandArgument::new(name.into(), val);

        let probe_cmd = CommandInvocation::new(vec!["expandedae".into(), "probe".into()], vec![], dim, origin);
        let probe = run_command(&state, &probe_cmd).expect("probe handled");
        assert!(probe.contains("expandedae ok blocks=24 items=7 tiers=21"), "{probe}");

        let status_cmd = CommandInvocation::new(vec!["expandedae".into(), "status".into()], vec![], dim, origin);
        let status = run_command(&state, &status_cmd).expect("status handled");
        assert!(status.contains("blocks=24 items=7"), "{status}");

        let tiers_cmd = CommandInvocation::new(vec!["expandedae".into(), "tiers".into()], vec![], dim, origin);
        let tiers = run_command(&state, &tiers_cmd).expect("tiers handled");
        assert!(tiers.contains("1m=1048576"), "{tiers}");

        let ioport_cmd = CommandInvocation::new(
            vec!["expandedae".into(), "ioport".into()],
            vec![
                arg("speed", CommandArgumentValue::Integer(5)),
                arg("greater", CommandArgumentValue::Integer(5)),
            ],
            dim,
            origin,
        );
        let ioport = run_command(&state, &ioport_cmd).expect("ioport handled");
        assert!(ioport.contains("power=2103 AE/t"), "{ioport}");

        let scale_ok_cmd = CommandInvocation::new(
            vec!["expandedae".into(), "scale".into()],
            vec![
                arg("factor", CommandArgumentValue::Integer(8)),
                arg("a", CommandArgumentValue::Long(2)),
                arg("b", CommandArgumentValue::Long(4)),
            ],
            dim,
            origin,
        );
        let scale_ok = run_command(&state, &scale_ok_cmd).expect("scale handled");
        assert!(scale_ok.contains("[2, 4] -> [16, 32]"), "{scale_ok}");

        let scale_bad_cmd = CommandInvocation::new(
            vec!["expandedae".into(), "scale".into()],
            vec![
                arg("factor", CommandArgumentValue::Integer(-2)),
                arg("a", CommandArgumentValue::Long(8)),
                arg("b", CommandArgumentValue::Long(3)),
            ],
            dim,
            origin,
        );
        let scale_bad = run_command(&state, &scale_bad_cmd).expect("scale handled");
        assert!(scale_bad.contains("rejected"), "{scale_bad}");

        let fmt_cmd = CommandInvocation::new(
            vec!["expandedae".into(), "format".into()],
            vec![arg("value", CommandArgumentValue::Long(4_194_303))],
            dim,
            origin,
        );
        let fmt = run_command(&state, &fmt_cmd).expect("format handled");
        assert!(fmt.contains("4.19M"), "{fmt}");

        let bm_smart_cmd = CommandInvocation::new(
            vec!["expandedae".into(), "blockmode".into()],
            vec![
                arg("mode", CommandArgumentValue::String("smart".into())),
                arg("target_item", CommandArgumentValue::String("minecraft:iron_ingot".into())),
                arg("pattern_input", CommandArgumentValue::String("minecraft:iron_ingot".into())),
            ],
            dim,
            origin,
        );
        let bm_smart = run_command(&state, &bm_smart_cmd).expect("blockmode handled");
        assert!(bm_smart.contains("blocked=false"), "{bm_smart}");

        let upg_cmd = CommandInvocation::new(
            vec!["expandedae".into(), "upgrades".into()],
            vec![arg("machine", CommandArgumentValue::String("exp_io_port".into()))],
            dim,
            origin,
        );
        let upg = run_command(&state, &upg_cmd).expect("upgrades handled");
        assert!(upg.contains("greater_accel_card"), "{upg}");

        let ctrl_cmd = CommandInvocation::new(
            vec!["expandedae".into(), "controller".into()],
            vec![
                arg("max_size", CommandArgumentValue::Integer(12)),
                arg("ignore_rules", CommandArgumentValue::Boolean(true)),
            ],
            dim,
            origin,
        );
        let ctrl = run_command(&state, &ctrl_cmd).expect("controller handled");
        assert!(ctrl.contains("max_controller_size=12 ignore_controller_rules=true"), "{ctrl}");

        let foreign = CommandInvocation::new(vec!["other".into(), "probe".into()], vec![], dim, origin);
        assert!(run_command(&state, &foreign).is_none());
    }

    #[test]
    fn pattern_provider_and_io_port_state_isolated_in_mod_state() {
        let state = State::default();
        let pos = ("minecraft:overworld".to_string(), [0, 64, 0]);
        {
            let mut pps = lock(&state.providers);
            let st = pps.entry(pos.clone()).or_default();
            assert!(st.install_auto_complete());
            st.blocking_mode = BlockingMode::Smart;
        }
        {
            let mut ios = lock(&state.io_ports);
            let st = ios.entry(pos.clone()).or_default();
            assert!(st.install_greater_accel_card());
            st.input_bytes[0] = 10_000;
            assert_eq!(st.tick_transfer(), 10_000);
        }
        {
            let mut drives = lock(&state.drives);
            let st = drives.entry(pos.clone()).or_default();
            assert!(st.recolor(AeColor::Cyan));
        }
        assert_eq!(lock(&state.providers)[&pos].blocking_mode, BlockingMode::Smart);
        assert_eq!(lock(&state.io_ports)[&pos].total_transferred, 10_000);
        assert_eq!(lock(&state.drives)[&pos].color, AeColor::Cyan);
    }

    #[test]
    fn blockmode_handles_both_id_and_string_arguments() {
        let state = State::default();
        let dim = DimensionKey::OVERWORLD;
        let origin = [0.0, 100.0, 0.0];
        let arg = |name: &str, val: CommandArgumentValue| CommandArgument::new(name.into(), val);

        let id_target = Identifier::from_parts("minecraft", "gold_ingot").expect("valid id");
        let id_input = Identifier::from_parts("minecraft", "iron_ingot").expect("valid id");

        // Upstream Default blocks only when target contains a pattern input
        let default_unrelated = CommandInvocation::new(
            vec!["expandedae".into(), "blockmode".into()],
            vec![
                arg("mode", CommandArgumentValue::String("default".into())),
                arg("target_item", CommandArgumentValue::Id(id_target.clone())),
                arg("pattern_input", CommandArgumentValue::Id(id_input.clone())),
            ],
            dim,
            origin,
        );
        let out_u = run_command(&state, &default_unrelated).expect("handled");
        assert!(out_u.contains("blocked=false"), "{out_u}");

        let default_match = CommandInvocation::new(
            vec!["expandedae".into(), "blockmode".into()],
            vec![
                arg("mode", CommandArgumentValue::String("default".into())),
                arg("target_item", CommandArgumentValue::Id(id_input.clone())),
                arg("pattern_input", CommandArgumentValue::Id(id_input.clone())),
            ],
            dim,
            origin,
        );
        let out_m = run_command(&state, &default_match).expect("handled");
        assert!(out_m.contains("blocked=true"), "{out_m}");

        // Smart allows matching input, blocks unrelated item
        let smart_unrelated = CommandInvocation::new(
            vec!["expandedae".into(), "blockmode".into()],
            vec![
                arg("mode", CommandArgumentValue::String("smart".into())),
                arg("target_item", CommandArgumentValue::Id(id_target)),
                arg("pattern_input", CommandArgumentValue::Id(id_input)),
            ],
            dim,
            origin,
        );
        let out_s = run_command(&state, &smart_unrelated).expect("handled");
        assert!(out_s.contains("blocked=true"), "{out_s}");

        // Negative format & unknown mode & unknown machine
        let neg_fmt = CommandInvocation::new(
            vec!["expandedae".into(), "format".into()],
            vec![arg("value", CommandArgumentValue::Long(-5))],
            dim,
            origin,
        );
        assert!(run_command(&state, &neg_fmt).unwrap().contains("negative unsupported"));

        let bad_mode = CommandInvocation::new(
            vec!["expandedae".into(), "blockmode".into()],
            vec![
                arg("mode", CommandArgumentValue::String("bogus".into())),
                arg("target_item", CommandArgumentValue::String("empty".into())),
                arg("pattern_input", CommandArgumentValue::String("minecraft:stone".into())),
            ],
            dim,
            origin,
        );
        assert!(run_command(&state, &bad_mode).unwrap().contains("unknown blocking mode"));

        let bad_upg = CommandInvocation::new(
            vec!["expandedae".into(), "upgrades".into()],
            vec![arg("machine", CommandArgumentValue::String("nonexistent".into()))],
            dim,
            origin,
        );
        assert!(run_command(&state, &bad_upg).unwrap().contains("no Expanded AE upgrade rules"));
    }

    #[test]
    fn optional_cross_mod_recipes_gated_on_loaded_mods() {
        // Standalone: 0 cross-mod recipes emitted
        assert!(data_pack_files_for_mods(&[]).is_empty());
        assert!(data_pack_files_for_mods(&["expandedae"]).is_empty());

        // With AE2 only: AE2 base & fallback recipes enabled (not *_ext, *_mega, or ae2wtlib)
        let ae2_only: Vec<String> = data_pack_files_for_mods(&["ae2"])
            .into_iter()
            .map(|(p, _)| p)
            .collect();
        assert_eq!(ae2_only.len(), 9, "got: {ae2_only:?}");
        assert!(ae2_only.iter().any(|p| p.ends_with("exp_io_port_ae.json")));
        assert!(ae2_only.iter().any(|p| p.ends_with("exp_crafting_unit_ae.json")));
        assert!(!ae2_only.iter().any(|p| p.ends_with("exp_io_port_ext.json")));
        assert!(!ae2_only.iter().any(|p| p.ends_with("exp_crafting_unit_mega.json")));
        assert!(!ae2_only.iter().any(|p| p.ends_with("wireless_exp_encoding_terminal.json")));

        // With AE2 + ExtendedAE + MEGACells + AE2WTLib: overrides replace AE2 fallbacks
        let all_mods: Vec<String> = data_pack_files_for_mods(&["ae2", "extendedae", "megacells", "ae2wtlib"])
            .into_iter()
            .map(|(p, _)| p)
            .collect();
        assert_eq!(all_mods.len(), 10, "got: {all_mods:?}");
        assert!(all_mods.iter().any(|p| p.ends_with("exp_io_port_ext.json")));
        assert!(!all_mods.iter().any(|p| p.ends_with("exp_io_port_ae.json")));
        assert!(all_mods.iter().any(|p| p.ends_with("exp_crafting_unit_mega.json")));
        assert!(!all_mods.iter().any(|p| p.ends_with("exp_crafting_unit_ae.json")));
        assert!(all_mods.iter().any(|p| p.ends_with("wireless_exp_encoding_terminal.json")));
    }

    #[test]
    fn data_pack_files_hook_emits_nothing_on_bare_fake_host() {
        let entries = vec![ModEntry::new("expandedae", Box::new(Expandedae::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mod_inst = Expandedae::default();
            let mut files = Vec::new();
            let mut ev = DataPackFilesEvent { files: &mut files };
            mod_inst.data_pack_files(&mut host, &mut ev);
            assert!(files.is_empty(), "bare host should emit 0 cross-mod recipes, got {}", files.len());

            *lock(&mod_inst.s.loaded_mods) = vec!["ae2".into()];
            let mut files2 = Vec::new();
            let mut ev2 = DataPackFilesEvent { files: &mut files2 };
            mod_inst.data_pack_files(&mut host, &mut ev2);
            assert_eq!(files2.len(), 9, "ae2 loaded should emit 9 recipes, got {}", files2.len());
        });
    }
}
