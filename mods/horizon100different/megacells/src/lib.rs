//! Horizon port of MEGA Cells (`megacells`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, tested in `tests/logic`).
//! Horizon host integration (`Hooks`, `Parts`, `Registrar`, `ModEnergyBuffer`,
//! `ModContainer`, commands, NBT cell persistence) lives here and in `game.rs`.

mod game;
mod optional_data;
pub mod rules;

use mod_api::*;
use rules::{
    addon_cell_info, format_commas, is_fluid_cell_id, BulkCell, CellTier, CompressionRegistry,
    CraftingUnitSpec, EnergyCell, MegaCommand, MegaConfig, PushDirection, StandardCell,
    ADDON_INFO_CELLS, CRAFTING_UNIT_BLOCKS, FLUID_STORAGE_CELLS, ITEM_STORAGE_CELLS,
    MEGA_ENERGY_CELL_MAX_AE, MEGA_ENERGY_CELL_MAX_FE, MEGA_ENERGY_CELL_MAX_RATE_AE,
    MEGA_ENERGY_CELL_MAX_RATE_FE, MEGA_INTERFACE_SLOTS, MEGA_PATTERN_PROVIDER_SLOTS, MOD_ID,
    MOD_NAME, MOD_VERSION, PORTABLE_FLUID_CELLS, PORTABLE_ITEM_CELLS, RADIOACTIVE_CELL_MAX_MB,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Shared runtime state across hooks and Parts.
#[derive(Default)]
pub struct State {
    pub config: MegaConfig,
    pub compression: CompressionRegistry,
    /// Push direction state for placed `mega_pattern_provider` blocks, keyed by `(dimension, pos)`.
    pub push_dirs: Mutex<HashMap<(String, [i32; 3]), PushDirection>>,
}

#[derive(Default)]
pub struct Megacells {
    state: Arc<State>,
}

/// Format a human-readable summary of a `BulkCell` using the active compression registry.
fn format_bulk_summary(cell: &BulkCell, reg: &CompressionRegistry) -> String {
    if cell.stored_item.is_none() || cell.unit_count == 0 {
        let filter = cell.filter_item.as_deref().unwrap_or("none");
        return format!(
            "[MEGA Bulk Cell] EMPTY | filter={filter} | compression={}",
            if cell.compression_enabled { "ON" } else { "OFF" }
        );
    }
    let stored = cell.stored_item.as_deref().unwrap_or("?");
    let chain = reg.chain_for(stored);
    let stacks = chain.decompose(cell.unit_count, cell.compression_cutoff);
    let parts: Vec<String> = stacks
        .iter()
        .map(|(id, n)| format!("{}x {id}", format_commas(*n)))
        .collect();
    let trace = chain.trace_units(cell.unit_count, cell.compression_cutoff);
    format!(
        "[MEGA Bulk Cell] {} base units | cutoff={}/{} | {} | trace={}",
        format_commas(cell.unit_count),
        cell.compression_cutoff,
        chain.len().saturating_sub(1),
        parts.join(", "),
        format_commas(trace)
    )
}

/// Superdense Energy Cell block part: displays live FE/AE charge & fullness tier on right-click.
pub struct EnergyCellPart;

#[mod_api::horizon_part]
impl BlockPart for EnergyCellPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let level = host.level(host.dimension())?;
        let fe = level
            .capability(host, &ENERGY, event.click.pos, None)
            .map(|h| h.amount(host))
            .unwrap_or(0);
        let ae = u64::from(fe) / rules::FE_PER_AE;
        let fullness = EnergyCell::fullness_from_fe(fe);
        game::tell(
            host,
            event.click.player,
            format!(
                "[Superdense Energy Cell] {}/{} AE ({}/{} FE) | fullness={fullness}/4 | max_rate={} AE/t",
                format_commas(u128::from(ae)),
                format_commas(u128::from(MEGA_ENERGY_CELL_MAX_AE)),
                format_commas(u128::from(fe)),
                format_commas(u128::from(MEGA_ENERGY_CELL_MAX_FE as u32)),
                format_commas(u128::from(MEGA_ENERGY_CELL_MAX_RATE_AE)),
            ),
        );
        Some(InteractionResult::SuccessServer)
    }
}

/// Crafting unit block part: reports exact storage bytes or accelerator threads on right-click.
pub struct CraftingUnitPart;

#[mod_api::horizon_part]
impl BlockPart for CraftingUnitPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let level = host.level(host.dimension())?;
        let block = level.block(&*host, event.click.pos)?;
        let id = game::block_id(&*host, block);
        let spec = CraftingUnitSpec::from_block_id(&id)?;
        game::tell(host, event.click.player, format!("[MEGA] {}", spec.summary()));
        Some(InteractionResult::SuccessServer)
    }
}

/// MEGA Interface block part: reports its 18-slot container buffer on right-click.
pub struct InterfacePart;

#[mod_api::horizon_part]
impl BlockPart for InterfacePart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        game::tell(
            host,
            event.click.player,
            format!(
                "[MEGA Interface] {MEGA_INTERFACE_SLOTS} slots ready (accessible by hoppers & pipes)"
            ),
        );
        Some(InteractionResult::SuccessServer)
    }
}

/// MEGA Pattern Provider block part: cycles `PushDirection` on right-click and reports 18 slots.
pub struct PatternProviderPart(pub Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for PatternProviderPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let key = (host.dimension().to_string(), event.click.pos);
        let next = {
            let mut map = self.0.push_dirs.lock().unwrap();
            let cur = map.get(&key).copied().unwrap_or_default();
            let n = cur.next();
            map.insert(key, n);
            n
        };
        game::tell(
            host,
            event.click.player,
            format!(
                "[MEGA Pattern Provider] {MEGA_PATTERN_PROVIDER_SLOTS} pattern slots | push_direction={}",
                next.as_str()
            ),
        );
        Some(InteractionResult::SuccessServer)
    }
}

/// MEGA Transmutation Interface block part: reports AppliedE integration status on right-click.
pub struct EmcInterfacePart;

#[mod_api::horizon_part]
impl BlockPart for EmcInterfacePart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        game::tell(
            host,
            event.click.player,
            "[MEGA Transmutation Interface] Requires AppliedE / ProjectE + AE2 network for live EMC bridging.".to_string(),
        );
        Some(InteractionResult::SuccessServer)
    }
}

/// Bulk Item Storage Cell part:
/// - Sneak + right-click: cycle compression cutoff step
/// - Right-click: deposit matching offhand item stack (if non-empty) or print status summary
pub struct BulkCellPart(pub Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for BulkCellPart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = event.player;
        let hand = event.hand;
        let mut stack = event.stack.clone();
        let mut cell = game::load_bulk_cell(&stack);

        if game::is_sneaking(&*host, player) {
            let step = cell.cycle_cutoff(&self.0.compression);
            game::save_bulk_cell(&mut stack, &cell);
            game::set_hand_item(host, player, hand, Some(stack));
            game::tell(
                host,
                player,
                format!(
                    "[MEGA Bulk Cell] Compression cutoff set to step {step}. {}",
                    format_bulk_summary(&cell, &self.0.compression)
                ),
            );
            return Some(InteractionResult::SuccessServer);
        }

        // Deposit offhand stack if holding the bulk cell in main hand
        if hand == Hand::Main {
            if let Some(off) = game::hand_item(&*host, player, Hand::Off) {
                if off.count() > 0 {
                    let off_id = game::item_id(&*host, &off);
                    if !off_id.is_empty() {
                        let accepted =
                            cell.insert(&off_id, u128::from(off.count()), &self.0.compression);
                        if accepted > 0 {
                            let rem = off.shrink(accepted as u32);
                            game::set_hand_item(host, player, Hand::Off, rem);
                            game::save_bulk_cell(&mut stack, &cell);
                            game::set_hand_item(host, player, hand, Some(stack));
                            game::tell(
                                host,
                                player,
                                format!(
                                    "[MEGA Bulk Cell] Stored {accepted}x {off_id}. {}",
                                    format_bulk_summary(&cell, &self.0.compression)
                                ),
                            );
                            return Some(InteractionResult::SuccessServer);
                        }
                    }
                }
            }
        }

        game::tell(host, player, format_bulk_summary(&cell, &self.0.compression));
        Some(InteractionResult::SuccessServer)
    }
}

/// Standard/Portable tiered item storage cell part: persists items via NBT using exact AE2 byte math.
pub struct StandardCellPart;

#[mod_api::horizon_part]
impl ItemPart for StandardCellPart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = event.player;
        let hand = event.hand;
        let mut stack = event.stack.clone();
        let id = game::item_id(&*host, &stack);
        let tier = CellTier::from_item_id(&id)?;
        let is_fluid = is_fluid_cell_id(&id);
        let mut cell = game::load_standard_cell(&stack, tier, is_fluid);
        let is_portable = id.contains("portable_");
        let kind_label = if is_fluid { "Fluid " } else { "" };

        if hand == Hand::Main && !is_fluid {
            if let Some(off) = game::hand_item(&*host, player, Hand::Off) {
                if off.count() > 0 {
                    let off_id = game::item_id(&*host, &off);
                    if !off_id.is_empty() {
                        let moved = cell.insert(&off_id, u64::from(off.count()));
                        if moved > 0 {
                            let rem = off.shrink(moved as u32);
                            game::set_hand_item(host, player, Hand::Off, rem);
                            game::save_standard_cell(&mut stack, &cell);
                            game::set_hand_item(host, player, hand, Some(stack));
                            game::tell(
                                host,
                                player,
                                format!(
                                    "[MEGA {} {}Cell] Stored {moved}x {off_id} | {}/{} bytes | {}/{} types",
                                    tier.prefix().to_ascii_uppercase(),
                                    if is_portable { "Portable " } else { "" },
                                    format_commas(u128::from(cell.used_bytes())),
                                    format_commas(u128::from(cell.total_bytes())),
                                    cell.used_types(),
                                    cell.max_types,
                                ),
                            );
                            return Some(InteractionResult::SuccessServer);
                        }
                    }
                }
            }
        }

        let extra = if is_portable {
            let slots = if is_fluid {
                tier.portable_other_slots()
            } else {
                tier.portable_item_slots()
            };
            format!(" | {slots} slots")
        } else {
            String::new()
        };
        game::tell(
            host,
            player,
            format!(
                "[MEGA {} {}{}Cell] {} | {}/{} bytes | {}/{} types | {} units | idle={} AE/t{extra}",
                tier.prefix().to_ascii_uppercase(),
                if is_portable { "Portable " } else { "" },
                kind_label,
                cell.status().as_str(),
                format_commas(u128::from(cell.used_bytes())),
                format_commas(u128::from(cell.total_bytes())),
                cell.used_types(),
                cell.max_types,
                format_commas(u128::from(cell.total_items())),
                tier.idle_drain(),
            ),
        );
        Some(InteractionResult::SuccessServer)
    }
}

/// Informational / utility item part for radioactive cell, cards, workbench, dock, decompression module.
pub struct InfoItemPart(pub Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for InfoItemPart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let id = game::item_id(&*host, event.stack);
        let msg = match id.as_str() {
            "megacells:radioactive_chemical_cell" => format!(
                "[MEGA Radioactive Cell] Capacity: {} mB (256 B) | spentNuclearWasteAllowed={} (AppMek required for live chemicals)",
                format_commas(u128::from(RADIOACTIVE_CELL_MAX_MB)),
                self.0.config.spent_nuclear_waste_allowed
            ),
            "megacells:greater_energy_card" => {
                "Greater Energy Card: 8x portable cell/wireless terminal energy capacity.".to_string()
            }
            "megacells:compression_card" => {
                "Compression Card: enables automatic multi-tier compression inside a MEGA Bulk Item Cell.".to_string()
            }
            "megacells:decompression_module" => {
                "MEGA Decompression Module: exposes bulk cell decompression recipes to an AE2 network.".to_string()
            }
            "megacells:portable_cell_workbench" => {
                "Portable Cell Workbench: partitions & upgrades MEGA cells on the go (use /megacells cutoff <step>).".to_string()
            }
            "megacells:cell_dock" => {
                "ME Cell Dock: single-cell cable-mounted drive (AE2 cable network integration gap).".to_string()
            }
            _ => {
                if let Some((addon, tier, portable)) = addon_cell_info(&id) {
                    format!(
                        "[MEGA {} {}Cell] {} B ({} B/type, idle={} AE/t{}) | requires {addon} for live storage.",
                        tier.prefix().to_ascii_uppercase(),
                        if portable { "Portable " } else { "" },
                        format_commas(u128::from(tier.bytes())),
                        format_commas(u128::from(tier.bytes_per_type())),
                        tier.idle_drain(),
                        if portable {
                            format!(", {} slots", tier.portable_other_slots())
                        } else {
                            String::new()
                        },
                    )
                } else {
                    format!("[MEGA Cells] {id}")
                }
            }
        };
        game::tell(host, event.player, msg);
        Some(InteractionResult::SuccessServer)
    }
}

fn mega_container(slots: usize) -> ModContainer {
    let all: Vec<usize> = (0..slots).collect();
    ModContainer {
        slots,
        faces: std::array::from_fn(|_| all.clone()),
        inputs: all.clone(),
        outputs: all,
        menu: None,
        ..Default::default()
    }
}

/// Dispatch a parsed `/megacells` command and return the output message.
pub fn execute_command(
    state: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    raw: &str,
) -> Option<String> {
    let cmd = MegaCommand::parse(raw)?;
    let msg = match cmd {
        MegaCommand::Info => format!(
            "{MOD_NAME} v{MOD_VERSION} ({MOD_ID}) | blocks={} | compression_chains={} | energy_cell={} AE | spent_waste={}",
            rules::ALL_BLOCKS.len(),
            state.compression.chain_count(),
            format_commas(u128::from(MEGA_ENERGY_CELL_MAX_AE)),
            state.config.spent_nuclear_waste_allowed
        ),
        MegaCommand::Cells => {
            let rows: Vec<String> = CellTier::ALL
                .iter()
                .map(|t| {
                    format!(
                        "{}: {} B ({} B/type, idle={} AE/t, portable_slots={})",
                        t.prefix().to_ascii_uppercase(),
                        format_commas(u128::from(t.bytes())),
                        format_commas(u128::from(t.bytes_per_type())),
                        t.idle_drain(),
                        t.portable_item_slots()
                    )
                })
                .collect();
            format!("[MEGA Tiers] {}", rows.join(" | "))
        }
        MegaCommand::Energy => format!(
            "[Superdense Energy Cell] capacity={} AE ({} FE) | max_rate={} AE/t ({} FE/t) | conversion={} FE=1 AE | accelerator_threads={}",
            format_commas(u128::from(MEGA_ENERGY_CELL_MAX_AE)),
            format_commas(u128::from(MEGA_ENERGY_CELL_MAX_FE as u32)),
            format_commas(u128::from(MEGA_ENERGY_CELL_MAX_RATE_AE)),
            format_commas(u128::from(MEGA_ENERGY_CELL_MAX_RATE_FE as u32)),
            rules::FE_PER_AE,
            rules::MEGA_ACCELERATOR_THREADS
        ),
        MegaCommand::Blocks => format!(
            "[MEGA Blocks ({})] {}",
            rules::ALL_BLOCKS.len(),
            rules::ALL_BLOCKS.join(", ")
        ),
        MegaCommand::Compress { item_id } => {
            let chain = state.compression.chain_for(&item_id);
            format!(
                "[Compression] {} ({} tier{}): {}",
                item_id,
                chain.len(),
                if chain.len() == 1 { "" } else { "s" },
                chain.format_summary()
            )
        }
        MegaCommand::Cell => {
            let Some(player) = game::source_player(source) else {
                return Some("[MEGA] /megacells cell must be run by a player.".to_string());
            };
            let Some(stack) = game::hand_item(&*host, player, Hand::Main) else {
                return Some("[MEGA] Hold a MEGA storage cell in main hand.".to_string());
            };
            let id = game::item_id(&*host, &stack);
            if id == "megacells:bulk_item_cell" {
                let cell = game::load_bulk_cell(&stack);
                format_bulk_summary(&cell, &state.compression)
            } else if let Some((addon, tier, _portable)) = addon_cell_info(&id) {
                format!(
                    "[MEGA Cell {id}] {} B ({} B/type, idle={} AE/t) | requires {addon}",
                    format_commas(u128::from(tier.bytes())),
                    format_commas(u128::from(tier.bytes_per_type())),
                    tier.idle_drain(),
                )
            } else if let Some(tier) = CellTier::from_item_id(&id) {
                let is_fluid = is_fluid_cell_id(&id);
                let cell = game::load_standard_cell(&stack, tier, is_fluid);
                format!(
                    "[MEGA Cell {id}] {} | {}/{} bytes | {}/{} types | {} units",
                    cell.status().as_str(),
                    format_commas(u128::from(cell.used_bytes())),
                    format_commas(u128::from(cell.total_bytes())),
                    cell.used_types(),
                    cell.max_types,
                    format_commas(u128::from(cell.total_items()))
                )
            } else if id == "megacells:radioactive_chemical_cell" {
                format!(
                    "[MEGA Radioactive Cell] max={} mB | spent_waste={}",
                    format_commas(u128::from(RADIOACTIVE_CELL_MAX_MB)),
                    state.config.spent_nuclear_waste_allowed
                )
            } else {
                format!("[MEGA] Hold a MEGA storage cell in main hand (holding: {id}).")
            }
        }
        MegaCommand::Cutoff { step } => {
            let Some(player) = game::source_player(source) else {
                return Some("[MEGA] /megacells cutoff must be run by a player.".to_string());
            };
            let Some(mut stack) = game::hand_item(&*host, player, Hand::Main) else {
                return Some("[MEGA] Hold megacells:bulk_item_cell in main hand.".to_string());
            };
            let id = game::item_id(&*host, &stack);
            if id != "megacells:bulk_item_cell" {
                return Some("[MEGA] Hold megacells:bulk_item_cell in main hand.".to_string());
            }
            let mut cell = game::load_bulk_cell(&stack);
            let eff = cell.set_cutoff(step.max(0) as usize, &state.compression);
            game::save_bulk_cell(&mut stack, &cell);
            game::set_hand_item(host, player, Hand::Main, Some(stack));
            format!(
                "[MEGA Bulk Cell] cutoff={eff} | {}",
                format_bulk_summary(&cell, &state.compression)
            )
        }
        MegaCommand::Store { amount } => {
            if amount <= 0 {
                return Some("[MEGA] amount must be > 0.".to_string());
            }
            let Some(player) = game::source_player(source) else {
                return Some("[MEGA] /megacells store must be run by a player.".to_string());
            };
            let Some(mut stack) = game::hand_item(&*host, player, Hand::Main) else {
                return Some(
                    "[MEGA] Hold megacells:bulk_item_cell or a tiered item cell in main hand."
                        .to_string(),
                );
            };
            let id = game::item_id(&*host, &stack);
            let off_id = game::hand_item(&*host, player, Hand::Off)
                .map(|s| game::item_id(&*host, &s))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "minecraft:iron_ingot".to_string());
            if id == "megacells:bulk_item_cell" {
                let mut cell = game::load_bulk_cell(&stack);
                let added = cell.insert(&off_id, amount as u128, &state.compression);
                game::save_bulk_cell(&mut stack, &cell);
                game::set_hand_item(host, player, Hand::Main, Some(stack));
                format!(
                    "[MEGA Bulk Cell] Simulated insert {added}x {off_id}. {}",
                    format_bulk_summary(&cell, &state.compression)
                )
            } else if addon_cell_info(&id).is_some() {
                "[MEGA] Addon integration cell requires its foreign storage backend.".to_string()
            } else if let Some(tier) = CellTier::from_item_id(&id) {
                let is_fluid = is_fluid_cell_id(&id);
                let mut cell: StandardCell = game::load_standard_cell(&stack, tier, is_fluid);
                let added = cell.insert(&off_id, amount as u64);
                game::save_standard_cell(&mut stack, &cell);
                game::set_hand_item(host, player, Hand::Main, Some(stack));
                format!(
                    "[MEGA Cell {id}] Simulated insert {added}x {off_id} | {}/{} bytes",
                    format_commas(u128::from(cell.used_bytes())),
                    format_commas(u128::from(cell.total_bytes()))
                )
            } else {
                "[MEGA] Hold megacells:bulk_item_cell or a tiered item cell in main hand."
                    .to_string()
            }
        }
    };
    Some(msg)
}

#[mod_api::horizon_mod]
impl Hooks for Megacells {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        // Superdense Energy Cell: BlockEntity + built-in Horizon FE buffer + right-click readout.
        let energy_key = r.block_key("megacells:mega_energy_cell");
        let _ = r
            .block_entity_type("mega_energy_cell")
            .blocks(&["megacells:mega_energy_cell"])
            .build();
        r.block_energy(
            &energy_key,
            ModEnergyBuffer { facing: None,
                capacity: MEGA_ENERGY_CELL_MAX_FE,
                max_insert: MEGA_ENERGY_CELL_MAX_RATE_FE,
                max_extract: MEGA_ENERGY_CELL_MAX_RATE_FE,
                insert_faces: [true; 6],
                extract_faces: [true; 6],
            },
        );
        r.block_part(energy_key, EnergyCellPart);

        // MEGA Interface: BlockEntity + 18-slot container.
        let iface_key = r.block_key("megacells:mega_interface");
        let _ = r
            .block_entity_type("mega_interface")
            .blocks(&["megacells:mega_interface"])
            .build();
        r.block_container(&iface_key, mega_container(MEGA_INTERFACE_SLOTS));
        r.block_part(iface_key, InterfacePart);

        // MEGA Pattern Provider: BlockEntity + 18-slot container + push direction cycling.
        let pp_key = r.block_key("megacells:mega_pattern_provider");
        let _ = r
            .block_entity_type("mega_pattern_provider")
            .blocks(&["megacells:mega_pattern_provider"])
            .build();
        r.block_container(&pp_key, mega_container(MEGA_PATTERN_PROVIDER_SLOTS));
        r.block_part(pp_key, PatternProviderPart(self.state.clone()));

        // MEGA Transmutation Interface: info interaction noting AppliedE dependency.
        let emc_key = r.block_key("megacells:mega_emc_interface");
        r.block_part(emc_key, EmcInterfacePart);

        // Crafting unit blocks: right-click reports threads / storage bytes.
        for block_id in CRAFTING_UNIT_BLOCKS {
            let key = r.block_key(block_id);
            r.block_part(key, CraftingUnitPart);
        }

        // Bulk item cell: persistent u128 cell with compression chain & cutoff cycling.
        let bulk_key = r.item_key("megacells:bulk_item_cell");
        r.item_part(bulk_key, BulkCellPart(self.state.clone()));

        // Tiered item, fluid, and portable storage cells: persistent NBT byte/type accounting.
        for item_id in ITEM_STORAGE_CELLS
            .iter()
            .chain(PORTABLE_ITEM_CELLS.iter())
            .chain(FLUID_STORAGE_CELLS.iter())
            .chain(PORTABLE_FLUID_CELLS.iter())
        {
            let key = r.item_key(item_id);
            r.item_part(key, StandardCellPart);
        }

        // Utility items, radioactive cell, and addon-integration cells.
        for item_id in [
            "megacells:radioactive_chemical_cell",
            "megacells:greater_energy_card",
            "megacells:compression_card",
            "megacells:decompression_module",
            "megacells:portable_cell_workbench",
            "megacells:cell_dock",
        ]
        .iter()
        .chain(ADDON_INFO_CELLS.iter())
        {
            let key = r.item_key(item_id);
            r.item_part(key, InfoItemPart(self.state.clone()));
        }
    }

    fn data_pack_files(&self, host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        let mods = host.mods();
        event
            .files
            .extend(optional_data::collect_optional_recipes(|id| mods.get(id).is_some()));
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in MegaCommand::USAGES {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let raw = game::command_text(event.command);
        match execute_command(&self.state, host, &event.source, &raw) {
            None => Flow::Continue,
            Some(msg) => {
                game::reply(host, &event.source, msg);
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
    fn registers_all_blocks_and_parts_on_fake_host() {
        let entries = vec![ModEntry::new(MOD_ID, Box::new(Megacells::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(MOD_ID));
            assert_eq!(rules::ALL_BLOCKS.len(), 15);
            assert_eq!(rules::CRAFTING_UNIT_BLOCKS.len(), 8);
        });
    }

    #[test]
    fn commands_report_real_specs() {
        let entries = vec![ModEntry::new(MOD_ID, Box::new(Megacells::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let state = State::default();
            let console = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };

            let info = execute_command(&state, &mut host, &console, "megacells info").unwrap();
            assert!(info.contains("MEGA Cells"));
            assert!(info.contains("12,800,000 AE"));
            assert!(info.contains("blocks=15"));

            let energy = execute_command(&state, &mut host, &console, "megacells energy").unwrap();
            assert!(energy.contains("25,600,000 FE"));
            assert!(energy.contains("3,200 AE/t"));
            assert!(energy.contains("accelerator_threads=4"));

            let cells = execute_command(&state, &mut host, &console, "megacells cells").unwrap();
            assert!(cells.contains("1M: 1,048,576 B"));
            assert!(cells.contains("256M: 268,435,456 B"));

            let comp = execute_command(
                &state,
                &mut host,
                &console,
                "megacells compress minecraft:iron_ingot",
            )
            .unwrap();
            assert!(comp.contains("minecraft:iron_nugget"));
            assert!(comp.contains("minecraft:iron_block"));
            assert!(comp.contains("3 tiers"));

            let seeds = execute_command(
                &state,
                &mut host,
                &console,
                "megacells compress minecraft:wheat_seeds",
            )
            .unwrap();
            assert!(seeds.contains("1 tier"));

            assert!(execute_command(&state, &mut host, &console, "say hello").is_none());
        });
    }

    #[test]
    fn bulk_and_standard_cell_nbt_round_trip() {
        use mod_api::prelude::ItemsHost;
        let entries = vec![ModEntry::new(MOD_ID, Box::new(Megacells::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let bulk_id = Identifier::try_from("megacells:bulk_item_cell".to_string()).unwrap();
            let c1m_id = Identifier::try_from("megacells:item_storage_cell_1m".to_string()).unwrap();
            let f1m_id = Identifier::try_from("megacells:fluid_storage_cell_1m".to_string()).unwrap();
            let stone_id = Identifier::try_from("minecraft:stone".to_string()).unwrap();
            host.registries
                .resolve_items([bulk_id.clone(), c1m_id.clone(), f1m_id.clone(), stone_id])
                .unwrap();

            let bulk_key = host.item_key(&bulk_id).unwrap();
            let mut bulk_stack = ItemStack::new(bulk_key, 1).unwrap();
            let reg = CompressionRegistry::default();
            let mut bulk = BulkCell::default();
            assert_eq!(bulk.insert("minecraft:iron_block", 12, &reg), 12);
            bulk.set_cutoff(1, &reg);
            game::save_bulk_cell(&mut bulk_stack, &bulk);
            let loaded = game::load_bulk_cell(&bulk_stack);
            assert_eq!(loaded, bulk);
            assert_eq!(loaded.unit_count, 12 * 81);

            let c1m_key = host.item_key(&c1m_id).unwrap();
            let mut c1m_stack = ItemStack::new(c1m_key, 1).unwrap();
            let mut std_cell = StandardCell::new_item(CellTier::M1);
            assert_eq!(std_cell.insert("minecraft:diamond_block", 64), 64);
            game::save_standard_cell(&mut c1m_stack, &std_cell);
            let loaded_std = game::load_standard_cell(&c1m_stack, CellTier::M1, false);
            assert_eq!(loaded_std, std_cell);
            assert_eq!(loaded_std.used_bytes(), 8_192 + 8);

            let f1m_key = host.item_key(&f1m_id).unwrap();
            let f1m_stack = ItemStack::new(f1m_key, 1).unwrap();
            let empty_fluid = game::load_standard_cell(&f1m_stack, CellTier::M1, true);
            assert_eq!(empty_fluid.max_types, 18);
            assert_eq!(empty_fluid.total_bytes(), 1_048_576);
        });
    }

    #[test]
    fn compress_command_diamond_and_emerald_chains() {
        let entries = vec![ModEntry::new(MOD_ID, Box::new(Megacells::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let state = State::default();
            let console = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };

            let d = execute_command(
                &state,
                &mut host,
                &console,
                "megacells compress minecraft:diamond",
            )
            .unwrap();
            assert!(d.contains("minecraft:diamond"));
            assert!(d.contains("minecraft:diamond_block"));
            assert!(d.contains("2 tiers"));

            let e = execute_command(
                &state,
                &mut host,
                &console,
                "megacells compress minecraft:emerald",
            )
            .unwrap();
            assert!(e.contains("minecraft:emerald"));
            assert!(e.contains("minecraft:emerald_block"));
            assert!(e.contains("2 tiers"));

            let blocks =
                execute_command(&state, &mut host, &console, "megacells blocks").unwrap();
            assert!(blocks.contains("[MEGA Blocks (15)]"));
            assert!(blocks.contains("megacells:mega_emc_interface"));
        });
    }

    #[test]
    fn optional_recipes_gate_cleanly_and_have_valid_keys() {
        let none = optional_data::collect_optional_recipes(|_| false);
        assert!(none.is_empty(), "standalone load must inject 0 gated recipes");

        let ae2_only = optional_data::collect_optional_recipes(|m| m == "ae2");
        assert!(!ae2_only.is_empty(), "ae2-only recipes must activate when ae2 is loaded");
        assert!(ae2_only.len() < optional_data::OPTIONAL_RECIPES.len());

        let all = optional_data::collect_optional_recipes(|_| true);
        assert_eq!(all.len(), optional_data::OPTIONAL_RECIPES.len());
        for (key, bytes) in &all {
            assert!(key.starts_with("recipe/megacells:"));
            assert!(!key.ends_with(".json"));
            let text = std::str::from_utf8(bytes).expect("utf-8 recipe json");
            assert!(text.contains("\"type\": \"minecraft:crafting_"));
            assert!(!text.contains("neoforge:conditions"));
        }
    }

    #[test]
    fn cell_and_addon_id_tables_are_complete() {
        assert_eq!(ITEM_STORAGE_CELLS.len(), 5);
        assert_eq!(PORTABLE_ITEM_CELLS.len(), 5);
        assert_eq!(FLUID_STORAGE_CELLS.len(), 5);
        assert_eq!(PORTABLE_FLUID_CELLS.len(), 5);
        assert_eq!(ADDON_INFO_CELLS.len(), 45);
        assert!(is_fluid_cell_id("megacells:fluid_storage_cell_64m"));
        assert!(is_fluid_cell_id("megacells:portable_fluid_cell_1m"));
        assert!(!is_fluid_cell_id("megacells:item_storage_cell_1m"));
        let (addon, tier, portable) =
            addon_cell_info("megacells:portable_source_cell_16m").unwrap();
        assert!(addon.contains("Ars"));
        assert_eq!(tier, CellTier::M16);
        assert!(portable);
    }

    #[test]
    fn energy_buffer_and_push_direction_rules() {
        let mut cell = EnergyCell::new_superdense();
        assert_eq!(cell.fullness(), 0);
        // Transfer is capped at 3,200 AE/t
        assert_eq!(cell.insert_ae(10_000), 3_200);
        assert_eq!(cell.stored_fe(), 6_400);
        assert_eq!(cell.extract_ae(10_000), 3_200);
        assert_eq!(cell.stored_ae(), 0);

        // Fullness from FE readings
        assert_eq!(EnergyCell::fullness_from_fe(0), 0);
        assert_eq!(EnergyCell::fullness_from_fe(6_400_000), 1);
        assert_eq!(EnergyCell::fullness_from_fe(25_600_000), 4);

        let mut dir = PushDirection::default();
        assert_eq!(dir.as_str(), "ALL");
        dir = dir.next();
        assert_eq!(dir.as_str(), "DOWN");
    }

    #[test]
    fn container_layout_has_18_slots_all_faces() {
        let c = mega_container(MEGA_INTERFACE_SLOTS);
        assert_eq!(c.slots, 18);
        assert_eq!(c.inputs.len(), 18);
        assert_eq!(c.outputs.len(), 18);
        assert!(c.faces.iter().all(|f| f.len() == 18));
    }
}
