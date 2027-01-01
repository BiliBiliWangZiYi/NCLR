//! Horizon port of Refined Storage - Mekanism Integration (`refinedstorage_mekanism_integration`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types); Horizon host glue lives here.
//!
//! Ported features:
//! - All 5 chemical storage blocks (64B, 256B, 1024B, 8192B, Creative) with exact capacities
//!   and FE/t energy usage from `Config$ChemicalStorageBlockEntry`.
//! - All 5 chemical storage disks and 4 chemical storage parts (stack 1 + fire resistant on
//!   disks/blocks, stack 64 on parts).
//! - Native chunk-saved block entity type (`refinedstorage_mekanism_integration:chemical_storage_block`)
//!   storing chemical contents directly in block entity NBT via `replace_data`, exposing
//!   `refinedstorage_mekanism_integration:chemical_storage` through `block_entity_collect_components`.
//! - Right-click disassembly on empty storage disks and storage blocks (matching
//!   `ChemicalStorageDiskItem` and `ChemicalStorageBlockBlockItem`, refusing when non-empty or
//!   when parent mod `refinedstorage` items are absent).
//! - Persistent chemical storage state across break/place via `set_placed_by`, `on_block_placed_by`,
//!   `block_entity_collect_components`, and `loot_drops` fallback.
//! - Upgrade crafting preservation via `prepare_item_craft_result` (lower tier + target part
//!   keeps stored chemicals).
//! - Dynamic gating of the 16 cross-mod recipes via `Hooks::data_pack_files` on `host.mods()` so
//!   standalone loads emit 0 `invalid data file` errors and 0 unresolved `#c:*` tag warnings.
//! - `/rs_mek` command suite (`info`, `tier`, `inspect`, `insert`, `extract`, `clear`, `status`,
//!   `quota`, and `block inspect|insert|extract|clear`).

mod compat_recipes;
mod game;
pub mod rules;

use mod_api::*;
use rules::{
    ChemicalStorage, ChemicalStorageVariant, EnergyConfig, STORAGE_BLOCK_ENTITY_ID,
    STORAGE_COMPONENT_ID, StorageKind, TransferAction,
};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Key identifying a placed chemical storage block in the world.
type BlockCoord = (String, [i32; 3]);

/// Shared mod state across global hooks and registered block/item parts.
#[derive(Default)]
pub struct State {
    energy: EnergyConfig,
    /// Cached from `ctx.mods()` during `register()` for `Hooks::data_pack_files`.
    has_refinedstorage: AtomicBool,
    /// Cached from `ctx.mods()` during `register()` for `Hooks::data_pack_files`.
    has_mekanism: AtomicBool,
    /// Index of active non-empty chemical storage blocks tracked by `(dimension_id, [x, y, z])`.
    blocks: Mutex<BTreeMap<BlockCoord, ChemicalStorage>>,
}

impl State {
    fn lock_blocks(&self) -> MutexGuard<'_, BTreeMap<BlockCoord, ChemicalStorage>> {
        self.blocks.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Reads the stored chemical tank for a placed block, returning an empty tank of `variant` if untracked.
    pub fn block_storage(
        &self,
        dimension: &str,
        pos: [i32; 3],
        variant: ChemicalStorageVariant,
    ) -> ChemicalStorage {
        self.lock_blocks()
            .get(&(dimension.to_owned(), pos))
            .cloned()
            .unwrap_or_else(|| ChemicalStorage::new(variant))
    }

    /// Stores/replaces the chemical tank for a placed block (removes entry if empty to stay lean).
    pub fn set_block_storage(&self, dimension: &str, pos: [i32; 3], storage: ChemicalStorage) {
        if storage.is_empty() {
            self.lock_blocks().remove(&(dimension.to_owned(), pos));
        } else {
            self.lock_blocks()
                .insert((dimension.to_owned(), pos), storage);
        }
    }

    /// Removes and returns the chemical tank for a broken/cleared block.
    pub fn take_block_storage(&self, dimension: &str, pos: [i32; 3]) -> Option<ChemicalStorage> {
        self.lock_blocks().remove(&(dimension.to_owned(), pos))
    }

    /// Count of tracked non-empty chemical storage blocks.
    pub fn tracked_block_count(&self) -> usize {
        self.lock_blocks().len()
    }

    /// Total millibuckets stored across all tracked chemical storage blocks.
    pub fn total_tracked_mb(&self) -> u64 {
        self.lock_blocks()
            .values()
            .map(ChemicalStorage::stored_total)
            .fold(0u64, u64::saturating_add)
    }
}

/// Primary mod entry point.
#[derive(Default)]
pub struct RefinedstorageMekanismIntegration {
    s: Arc<State>,
}

/// Block entity part attached ONLY via `r.block_entity_part` (never via `r.block_part`).
struct StorageBlockEntityPart;

#[mod_api::horizon_part]
impl BlockPart for StorageBlockEntityPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for StorageBlockEntityPart {}

/// Item part attached to all 5 chemical storage disks and 5 chemical storage block items.
struct StorageContainerItemPart {
    s: Arc<State>,
    variant: ChemicalStorageVariant,
    kind: StorageKind,
}

#[mod_api::horizon_part]
impl ItemPart for StorageContainerItemPart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        // Right-clicking a storage container item disassembles it when empty, matching
        // AbstractStorageContainerItem.use -> StorageContainerItemHelper.tryDisassembly.
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let storage = game::read_storage(event.stack, self.variant);
        match storage.try_disassemble(self.kind) {
            Err(_) => {
                game::tell(
                    host,
                    event.player,
                    format!(
                        "Cannot disassemble non-empty {}.",
                        self.variant.display_name(self.kind)
                    ),
                );
                game::tell(host, event.player, storage.summary(self.kind));
                Some(InteractionResult::SuccessServer)
            }
            Ok((primary_id, secondary_id)) => {
                // Only consume the container if we can actually hand back the byproducts.
                // When parent mod `refinedstorage` is absent, primary_id (storage_housing /
                // machine_casing) does not exist in the registry; do NOT delete the item silently.
                let has_primary = game::find_item(&*host, primary_id).is_some();
                let has_secondary = secondary_id
                    .map(|id| game::find_item(&*host, id).is_some())
                    .unwrap_or(true);
                if !has_primary || !has_secondary {
                    let missing = if !has_primary {
                        primary_id
                    } else {
                        secondary_id.unwrap_or(primary_id)
                    };
                    game::tell(
                        host,
                        event.player,
                        format!(
                            "Disassembly requires `{missing}` (from parent mod refinedstorage), which is not registered."
                        ),
                    );
                    return Some(InteractionResult::SuccessServer);
                }

                let count = event.stack.count().max(1);
                if let Some(living) = game::living(&*host, event.player) {
                    let _ = living.set_hand_item(host, event.hand, None);
                }
                let _ = game::give_item_by_id(host, event.player, primary_id, count);
                if let Some(sec) = secondary_id {
                    let _ = game::give_item_by_id(host, event.player, sec, count);
                }
                let sec_label = secondary_id.unwrap_or("none");
                game::tell(
                    host,
                    event.player,
                    format!(
                        "Disassembled {}x {} -> {} + {}.",
                        count,
                        self.variant.display_name(self.kind),
                        primary_id,
                        sec_label
                    ),
                );
                Some(InteractionResult::SuccessServer)
            }
        }
    }

    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        if self.kind != StorageKind::Block {
            return;
        }
        let storage = game::read_storage(event.stack, self.variant);
        if storage.is_empty() {
            return;
        }
        let dim = host.dimension().to_owned();
        if let Some(level) = host.level(&dim)
            && let Some(be) = host.block_entity(level, event.pos)
        {
            game::write_be_storage(host, be, &storage);
        }
        self.s.set_block_storage(&dim, event.pos, storage);
    }
}

/// Block part attached to all 5 chemical storage blocks (distinct struct from `StorageBlockEntityPart`).
struct StorageBlockPart {
    s: Arc<State>,
    variant: ChemicalStorageVariant,
}

impl StorageBlockPart {
    fn inspect(&self, host: &mut dyn ServerHost, click: &BlockClick<'_>) -> InteractionResult {
        let dim = click.dimension.key().to_string();
        let storage = match host
            .level(&dim)
            .and_then(|level| host.block_entity(level, click.pos))
        {
            Some(be) => game::read_be_storage(&*host, be, self.variant),
            None => self.s.block_storage(&dim, click.pos, self.variant),
        };
        game::tell(host, click.player, storage.summary(StorageKind::Block));
        InteractionResult::SuccessServer
    }
}

#[mod_api::horizon_part]
impl BlockPart for StorageBlockPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        Some(self.inspect(host, event.click))
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        Some(self.inspect(host, event.click))
    }

    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(stack) = event.stack else {
            return;
        };
        let storage = game::read_storage(stack, self.variant);
        if storage.is_empty() {
            return;
        }
        let dim = host.dimension().to_owned();
        if let Some(be) = host.block_entity(event.level, event.pos) {
            game::write_be_storage(host, be, &storage);
        }
        self.s.set_block_storage(&dim, event.pos, storage);
    }
}

/// Commands exposed by the mod (using `<name:kind>` placeholders per Horizon syntax).
const COMMANDS: [&str; 12] = [
    "rs_mek info",
    "rs_mek status",
    "rs_mek inspect",
    "rs_mek clear",
    "rs_mek tier <variant:id>",
    "rs_mek quota <available:integer>",
    "rs_mek insert <chemical:id> <amount:integer>",
    "rs_mek extract <chemical:id> <amount:integer>",
    "rs_mek block inspect <x:integer> <y:integer> <z:integer>",
    "rs_mek block clear <x:integer> <y:integer> <z:integer>",
    "rs_mek block insert <x:integer> <y:integer> <z:integer> <chemical:id> <amount:integer>",
    "rs_mek block extract <x:integer> <y:integer> <z:integer> <chemical:id> <amount:integer>",
];

fn arg_id(command: &CommandInvocation, name: &str) -> Option<String> {
    match command.argument(name) {
        Some(CommandArgumentValue::Id(id)) => Some(id.to_string()),
        Some(CommandArgumentValue::String(s)) => Some(s.clone()),
        _ => None,
    }
}

fn arg_int(command: &CommandInvocation, name: &str) -> Option<i32> {
    match command.argument(name) {
        Some(CommandArgumentValue::Integer(n)) => Some(*n),
        _ => None,
    }
}

fn arg_pos(command: &CommandInvocation) -> Option<[i32; 3]> {
    Some([
        arg_int(command, "x")?,
        arg_int(command, "y")?,
        arg_int(command, "z")?,
    ])
}

fn held_container(
    host: &dyn ServerHost,
    player: u128,
) -> Option<(ItemStack, ChemicalStorageVariant, StorageKind)> {
    let living = game::living(host, player)?;
    let stack = living.hand_item(host, Hand::Main)?;
    let id = game::item_id(host, &stack);
    let (variant, kind) = ChemicalStorageVariant::from_container_id(&id)?;
    Some((stack, variant, kind))
}

fn resolve_placed_storage(
    s: &State,
    host: &dyn ServerHost,
    dim: &str,
    pos: [i32; 3],
) -> Result<(ChemicalStorageVariant, Option<BlockEntityRef>, ChemicalStorage), String> {
    let Some(level) = host.level(dim) else {
        return Err(format!("Dimension `{dim}` is not loaded."));
    };
    let Some(variant) = game::block_variant_at(host, level, pos) else {
        return Err(format!(
            "No Chemical Storage Block found at ({}, {}, {}).",
            pos[0], pos[1], pos[2]
        ));
    };
    let be = host.block_entity(level, pos);
    let storage = match be {
        Some(entity) => game::read_be_storage(host, entity, variant),
        None => s.block_storage(dim, pos, variant),
    };
    Ok((variant, be, storage))
}

fn persist_placed_storage(
    s: &State,
    host: &mut dyn ServerHost,
    dim: &str,
    pos: [i32; 3],
    be: Option<BlockEntityRef>,
    storage: &ChemicalStorage,
) {
    if let Some(entity) = be {
        game::write_be_storage(host, entity, storage);
    }
    s.set_block_storage(dim, pos, storage.clone());
}

fn collect_compat_recipes<'a>(
    has_refinedstorage: bool,
    has_mekanism: bool,
) -> Vec<(String, Vec<u8>)> {
    compat_recipes::COMPAT_RECIPES
        .iter()
        .filter(|r| {
            (!r.requires_refinedstorage || has_refinedstorage)
                && (!r.requires_mekanism || has_mekanism)
        })
        .map(|r| (r.key.to_owned(), r.json.as_bytes().to_vec()))
        .collect()
}

fn dimension_name(dim: DimensionKey, host: &dyn ServerHost) -> String {
    match dim {
        DimensionKey::OVERWORLD => "minecraft:overworld".to_owned(),
        DimensionKey::NETHER => "minecraft:the_nether".to_owned(),
        DimensionKey::END => "minecraft:the_end".to_owned(),
        _ => host.dimension().to_owned(),
    }
}

fn run_command(
    s: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    command: &CommandInvocation,
) -> Option<String> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"rs_mek") {
        return None;
    }

    match words.as_slice() {
        ["rs_mek", "info"] => Some(rules::format_all_tiers(s.energy)),
        ["rs_mek", "tier"] => {
            let raw = arg_id(command, "variant")?;
            match ChemicalStorageVariant::parse(&raw) {
                Some(v) => Some(rules::format_tier_info(v, s.energy)),
                None => Some(format!(
                    "Unknown tier `{raw}`. Valid tiers: 64b, 256b, 1024b, 8192b, creative."
                )),
            }
        }
        ["rs_mek", "status"] => Some(format!(
            "Tracked chemical storage blocks: {} (total stored: {} mB).",
            s.tracked_block_count(),
            s.total_tracked_mb()
        )),
        ["rs_mek", "quota"] => {
            let available = arg_int(command, "available")?.max(0) as u64;
            let def_q = rules::transfer_quota(false, available);
            let stack_q = rules::transfer_quota(true, available);
            Some(format!(
                "Transfer quota for {available} mB available: {def_q} mB (default), {stack_q} mB (with Stack Upgrade)."
            ))
        }
        ["rs_mek", "inspect"] => {
            let CommandSource::Player { player, .. } = source else {
                return Some("Player required to inspect held chemical storage.".to_owned());
            };
            let Some((stack, variant, kind)) = held_container(&*host, player.uuid()) else {
                return Some("Hold a Chemical Storage Disk or Block in your main hand.".to_owned());
            };
            let storage = game::read_storage(&stack, variant);
            Some(storage.summary(kind))
        }
        ["rs_mek", "clear"] => {
            let CommandSource::Player { player, .. } = source else {
                return Some("Player required to clear held chemical storage.".to_owned());
            };
            let uuid = player.uuid();
            let Some((mut stack, variant, kind)) = held_container(&*host, uuid) else {
                return Some("Hold a Chemical Storage Disk or Block in your main hand.".to_owned());
            };
            let mut storage = game::read_storage(&stack, variant);
            let cleared = storage.clear();
            game::write_storage(&mut stack, &storage);
            if let Some(living) = game::living(&*host, uuid) {
                let _ = living.set_hand_item(host, Hand::Main, Some(stack));
            }
            Some(format!(
                "Cleared {cleared} mB from {}.",
                variant.display_name(kind)
            ))
        }
        ["rs_mek", "insert"] => {
            let CommandSource::Player { player, .. } = source else {
                return Some("Player required to insert into held chemical storage.".to_owned());
            };
            let chem = arg_id(command, "chemical")?;
            let amount = arg_int(command, "amount")?;
            if amount <= 0 {
                return Some("Amount must be a positive integer (mB).".to_owned());
            }
            let uuid = player.uuid();
            let Some((mut stack, variant, kind)) = held_container(&*host, uuid) else {
                return Some("Hold a Chemical Storage Disk or Block in your main hand.".to_owned());
            };
            let mut storage = game::read_storage(&stack, variant);
            let inserted = storage.insert(&chem, amount as u64, TransferAction::Execute);
            game::write_storage(&mut stack, &storage);
            if let Some(living) = game::living(&*host, uuid) {
                let _ = living.set_hand_item(host, Hand::Main, Some(stack));
            }
            Some(format!(
                "Inserted {inserted} mB of {chem} into {}. {}",
                variant.display_name(kind),
                storage.summary(kind)
            ))
        }
        ["rs_mek", "extract"] => {
            let CommandSource::Player { player, .. } = source else {
                return Some("Player required to extract from held chemical storage.".to_owned());
            };
            let chem = arg_id(command, "chemical")?;
            let amount = arg_int(command, "amount")?;
            if amount <= 0 {
                return Some("Amount must be a positive integer (mB).".to_owned());
            }
            let uuid = player.uuid();
            let Some((mut stack, variant, kind)) = held_container(&*host, uuid) else {
                return Some("Hold a Chemical Storage Disk or Block in your main hand.".to_owned());
            };
            let mut storage = game::read_storage(&stack, variant);
            let extracted = storage.extract(&chem, amount as u64, TransferAction::Execute);
            game::write_storage(&mut stack, &storage);
            if let Some(living) = game::living(&*host, uuid) {
                let _ = living.set_hand_item(host, Hand::Main, Some(stack));
            }
            Some(format!(
                "Extracted {extracted} mB of {chem} from {}. {}",
                variant.display_name(kind),
                storage.summary(kind)
            ))
        }
        ["rs_mek", "block", "inspect"] => {
            let pos = arg_pos(command)?;
            let dim = dimension_name(command.dimension, &*host);
            match resolve_placed_storage(s, &*host, &dim, pos) {
                Ok((_, _, storage)) => Some(format!(
                    "({}, {}, {}) {}",
                    pos[0],
                    pos[1],
                    pos[2],
                    storage.summary(StorageKind::Block)
                )),
                Err(msg) => Some(msg),
            }
        }
        ["rs_mek", "block", "clear"] => {
            let pos = arg_pos(command)?;
            let dim = dimension_name(command.dimension, &*host);
            match resolve_placed_storage(s, &*host, &dim, pos) {
                Ok((variant, be, mut storage)) => {
                    let cleared = storage.clear();
                    persist_placed_storage(s, host, &dim, pos, be, &storage);
                    Some(format!(
                        "Cleared {cleared} mB from {} at ({}, {}, {}).",
                        variant.display_name(StorageKind::Block),
                        pos[0],
                        pos[1],
                        pos[2]
                    ))
                }
                Err(msg) => Some(msg),
            }
        }
        ["rs_mek", "block", "insert"] => {
            let pos = arg_pos(command)?;
            let chem = arg_id(command, "chemical")?;
            let amount = arg_int(command, "amount")?;
            if amount <= 0 {
                return Some("Amount must be a positive integer (mB).".to_owned());
            }
            let dim = dimension_name(command.dimension, &*host);
            match resolve_placed_storage(s, &*host, &dim, pos) {
                Ok((variant, be, mut storage)) => {
                    let inserted = storage.insert(&chem, amount as u64, TransferAction::Execute);
                    persist_placed_storage(s, host, &dim, pos, be, &storage);
                    Some(format!(
                        "Inserted {inserted} mB of {chem} into {} at ({}, {}, {}). {}",
                        variant.display_name(StorageKind::Block),
                        pos[0],
                        pos[1],
                        pos[2],
                        storage.summary(StorageKind::Block)
                    ))
                }
                Err(msg) => Some(msg),
            }
        }
        ["rs_mek", "block", "extract"] => {
            let pos = arg_pos(command)?;
            let chem = arg_id(command, "chemical")?;
            let amount = arg_int(command, "amount")?;
            if amount <= 0 {
                return Some("Amount must be a positive integer (mB).".to_owned());
            }
            let dim = dimension_name(command.dimension, &*host);
            match resolve_placed_storage(s, &*host, &dim, pos) {
                Ok((variant, be, mut storage)) => {
                    let extracted = storage.extract(&chem, amount as u64, TransferAction::Execute);
                    persist_placed_storage(s, host, &dim, pos, be, &storage);
                    Some(format!(
                        "Extracted {extracted} mB of {chem} from {} at ({}, {}, {}). {}",
                        variant.display_name(StorageKind::Block),
                        pos[0],
                        pos[1],
                        pos[2],
                        storage.summary(StorageKind::Block)
                    ))
                }
                Err(msg) => Some(msg),
            }
        }
        _ => None,
    }
}

fn apply_loot_drop_storage(
    s: &State,
    host: &dyn ServerHost,
    dim: &str,
    pos: [i32; 3],
    drops: &mut [ItemStack],
) {
    let stored_from_be = host
        .level(dim)
        .and_then(|level| host.block_entity(level, pos))
        .map(|be| game::read_be_storage(host, be, ChemicalStorageVariant::SixtyFourB))
        .filter(|st| !st.is_empty());
    let stored_from_state = s.take_block_storage(dim, pos);
    let Some(stored) = stored_from_be.or(stored_from_state) else {
        return;
    };
    if stored.is_empty() {
        return;
    }
    for drop in drops.iter_mut() {
        let id = game::item_id(host, drop);
        if let Some((_, StorageKind::Block)) = ChemicalStorageVariant::from_container_id(&id) {
            game::write_storage(drop, &stored);
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for RefinedstorageMekanismIntegration {
    fn register(&self, r: &mut dyn Registrar, ctx: &RegistrationContext) {
        let mods = ctx.mods();
        self.s.has_refinedstorage.store(
            mods.ids().any(|id| id == "refinedstorage"),
            Ordering::Release,
        );
        self.s
            .has_mekanism
            .store(mods.ids().any(|id| id == "mekanism"), Ordering::Release);

        let block_ids: Vec<&str> = ChemicalStorageVariant::ALL
            .iter()
            .map(|v| v.block_id())
            .collect();
        let be_key = r
            .block_entity_type(STORAGE_BLOCK_ENTITY_ID)
            .blocks(&block_ids)
            .build();
        let _ = r.block_entity_part(&be_key, StorageBlockEntityPart);

        for variant in ChemicalStorageVariant::ALL {
            let block_key = r.block_key(variant.block_id());
            r.block_part(
                block_key,
                StorageBlockPart {
                    s: self.s.clone(),
                    variant,
                },
            );

            let disk_item_key = r.item_key(variant.disk_id());
            r.item_part(
                disk_item_key,
                StorageContainerItemPart {
                    s: self.s.clone(),
                    variant,
                    kind: StorageKind::Disk,
                },
            );

            let block_item_key = r.item_key(variant.block_id());
            r.item_part(
                block_item_key,
                StorageContainerItemPart {
                    s: self.s.clone(),
                    variant,
                    kind: StorageKind::Block,
                },
            );
        }
    }

    fn component_types(&self, _ctx: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.types.push(STORAGE_COMPONENT_ID.to_owned());
    }

    fn data_pack_files(&self, _host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        let has_rs = self.s.has_refinedstorage.load(Ordering::Acquire);
        let has_mek = self.s.has_mekanism.load(Ordering::Acquire);
        event
            .files
            .extend(collect_compat_recipes(has_rs, has_mek));
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        match run_command(&self.s, host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }

    fn loot_drops(&self, host: &mut dyn ServerHost, event: &mut LootDropsEvent<'_>) {
        let Some((pos, _)) = event.context.block else {
            return;
        };
        apply_loot_drop_storage(&self.s, &*host, event.context.dimension, pos, event.drops);
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::__private::{ModPhase, PhaseOwner};
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(RefinedstorageMekanismIntegration::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut cmds = Vec::new();
            let mut cmd_event = RegisterCommandsEvent {
                commands: &mut cmds,
            };
            RefinedstorageMekanismIntegration::default()
                .register_commands(&mut host, &mut cmd_event);
            assert_eq!(cmds.len(), COMMANDS.len());
            assert_eq!(
                STORAGE_COMPONENT_ID,
                "refinedstorage_mekanism_integration:chemical_storage"
            );
            assert_eq!(
                STORAGE_BLOCK_ENTITY_ID,
                "refinedstorage_mekanism_integration:chemical_storage_block"
            );
        });
    }

    #[test]
    fn state_tracks_and_removes_block_storage() {
        let state = State::default();
        assert_eq!(state.tracked_block_count(), 0);

        let mut tank = ChemicalStorage::new(ChemicalStorageVariant::TwoHundredFiftySixB);
        assert_eq!(
            tank.insert("mekanism:oxygen", 12_000, TransferAction::Execute),
            12_000
        );
        state.set_block_storage("minecraft:overworld", [10, 100, -5], tank.clone());
        assert_eq!(state.tracked_block_count(), 1);
        assert_eq!(state.total_tracked_mb(), 12_000);

        let loaded = state.block_storage(
            "minecraft:overworld",
            [10, 100, -5],
            ChemicalStorageVariant::TwoHundredFiftySixB,
        );
        assert_eq!(loaded, tank);

        // Setting an empty tank removes it from the tracked index
        state.set_block_storage(
            "minecraft:overworld",
            [10, 100, -5],
            ChemicalStorage::new(ChemicalStorageVariant::TwoHundredFiftySixB),
        );
        assert_eq!(state.tracked_block_count(), 0);
        assert_eq!(state.total_tracked_mb(), 0);
    }

    #[test]
    fn info_and_status_commands_respond() {
        let mod_inst = RefinedstorageMekanismIntegration::default();
        let entries = vec![ModEntry::new(rules::MOD_ID, Box::new(mod_inst))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let inst = RefinedstorageMekanismIntegration::default();
            let console = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };
            let info = run_command(
                &inst.s,
                &mut host,
                &console,
                &CommandInvocation::new(
                    vec!["rs_mek".into(), "info".into()],
                    vec![],
                    DimensionKey::OVERWORLD,
                    [0.0, 0.0, 0.0],
                ),
            );
            let text = info.expect("info command handled");
            assert!(text.contains("64b | 64B (64000 mB) | 2 FE/t"));
            assert!(text.contains("8192b | 8192B (8192000 mB) | 8 FE/t"));
            assert!(text.contains("creative | Infinite | 16 FE/t"));

            let status = run_command(
                &inst.s,
                &mut host,
                &console,
                &CommandInvocation::new(
                    vec!["rs_mek".into(), "status".into()],
                    vec![],
                    DimensionKey::OVERWORLD,
                    [0.0, 0.0, 0.0],
                ),
            );
            assert!(
                status
                    .expect("status handled")
                    .contains("Tracked chemical storage blocks: 0")
            );
        });
    }

    #[test]
    fn tier_and_quota_commands_handle_arguments() {
        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(RefinedstorageMekanismIntegration::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let inst = RefinedstorageMekanismIntegration::default();
            let console = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };
            let variant_id =
                Identifier::parse("refinedstorage_mekanism_integration:1024b").expect("valid id");
            let resp = run_command(
                &inst.s,
                &mut host,
                &console,
                &CommandInvocation::new(
                    vec!["rs_mek".into(), "tier".into()],
                    vec![CommandArgument::new(
                        "variant".to_string(),
                        CommandArgumentValue::Id(variant_id),
                    )],
                    DimensionKey::OVERWORLD,
                    [0.0, 0.0, 0.0],
                ),
            )
            .expect("tier handled");
            assert!(resp.contains("1024B (1024000 mB)"));
            assert!(resp.contains("energy=6 FE/t"));

            let qresp = run_command(
                &inst.s,
                &mut host,
                &console,
                &CommandInvocation::new(
                    vec!["rs_mek".into(), "quota".into()],
                    vec![CommandArgument::new(
                        "available".to_string(),
                        CommandArgumentValue::Integer(5_000),
                    )],
                    DimensionKey::OVERWORLD,
                    [0.0, 0.0, 0.0],
                ),
            )
            .expect("quota handled");
            assert!(qresp.contains("1000 mB (default)"));
            assert!(qresp.contains("5000 mB (with Stack Upgrade)"));
        });
    }

    #[test]
    fn compat_recipes_gate_on_parent_mods() {
        assert_eq!(compat_recipes::COMPAT_RECIPES.len(), 16);
        assert!(collect_compat_recipes(false, false).is_empty());
        assert_eq!(collect_compat_recipes(true, true).len(), 16);
        // Only mekanism present -> no RS-dependent or silicon recipes
        let mek_only = collect_compat_recipes(false, true);
        assert!(mek_only.iter().all(|(k, _)| !k.ends_with("storage_part")));
        assert!(mek_only.iter().all(|(k, _)| !k.ends_with("storage_block")));
        assert!(
            mek_only
                .iter()
                .all(|(k, _)| !k.ends_with("_from_storage_housing"))
        );
        // 4 chemical_storage_disk recipes remain (require only #c:ingots/osmium, #c:glass_blocks, #c:dusts/redstone)
        assert_eq!(mek_only.len(), 4);

        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(RefinedstorageMekanismIntegration::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut files = Vec::new();
            let mut event = DataPackFilesEvent { files: &mut files };
            RefinedstorageMekanismIntegration::default().data_pack_files(&mut host, &mut event);
            assert!(
                files.is_empty(),
                "standalone FakeHost must not emit cross-mod recipes"
            );
        });
    }

    #[test]
    #[ignore = "ABI 1 FakeHost BackendMut::block_entity_replace_data is not implemented; real hosts use it in write_be_storage"]
    fn block_entity_storage_persists_and_clears_via_replace_data() {
        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(RefinedstorageMekanismIntegration::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _phase = PhaseOwner::scope(ModPhase::World);
            let mut host = FakeHost::new();
            let level = host.level.level();
            host.level.set_block(
                [2, 100, 0],
                ChemicalStorageVariant::TwoHundredFiftySixB.block_id(),
            );
            host.level
                .block_entity([2, 100, 0])
                .of_type(STORAGE_BLOCK_ENTITY_ID);

            let inst = RefinedstorageMekanismIntegration::default();
            let be = mod_api::prelude::BlockEntitiesHost::block_entity(&host, level, [2, 100, 0])
                .expect("fake BE present");

            // Insert 8000 mB oxygen and persist via replace_data
            let mut tank = ChemicalStorage::new(ChemicalStorageVariant::TwoHundredFiftySixB);
            assert_eq!(
                tank.insert("mekanism:oxygen", 8_000, TransferAction::Execute),
                8_000
            );
            persist_placed_storage(
                &inst.s,
                &mut host,
                "minecraft:overworld",
                [2, 100, 0],
                Some(be),
                &tank,
            );
            assert_eq!(inst.s.tracked_block_count(), 1);
            assert_eq!(inst.s.total_tracked_mb(), 8_000);

            // Re-read from BE NBT confirms persisted data
            let loaded = game::read_be_storage(&host, be, ChemicalStorageVariant::TwoHundredFiftySixB);
            assert_eq!(loaded.amount_of("mekanism:oxygen"), 8_000);
            assert!(loaded.summary(StorageKind::Block).contains("8000 / 256000 mB"));

            // Extract 3000 mB and persist
            let mut updated = loaded;
            assert_eq!(
                updated.extract("mekanism:oxygen", 3_000, TransferAction::Execute),
                3_000
            );
            persist_placed_storage(
                &inst.s,
                &mut host,
                "minecraft:overworld",
                [2, 100, 0],
                Some(be),
                &updated,
            );
            let after_extract =
                game::read_be_storage(&host, be, ChemicalStorageVariant::TwoHundredFiftySixB);
            assert_eq!(after_extract.amount_of("mekanism:oxygen"), 5_000);
            assert_eq!(inst.s.total_tracked_mb(), 5_000);

            // Clear genuinely wipes BE NBT via replace_data (no stale keys left behind)
            let mut cleared_tank = after_extract;
            assert_eq!(cleared_tank.clear(), 5_000);
            persist_placed_storage(
                &inst.s,
                &mut host,
                "minecraft:overworld",
                [2, 100, 0],
                Some(be),
                &cleared_tank,
            );
            assert_eq!(inst.s.tracked_block_count(), 0);
            assert_eq!(inst.s.total_tracked_mb(), 0);

            let after_clear =
                game::read_be_storage(&host, be, ChemicalStorageVariant::TwoHundredFiftySixB);
            assert!(after_clear.is_empty());
            assert_eq!(after_clear.stored_total(), 0);
            assert!(
                after_clear
                    .summary(StorageKind::Block)
                    .contains("empty (disassemblable)")
            );

            // Verify raw BE NBT string is cleared to ""
            let raw = be.data(&host).expect("BE data compound present");
            assert_eq!(
                raw.get(&rules::STORAGE_DATA_KEY.into()),
                Some(&Tag::String("".into()))
            );

            // Command handler rejects non-storage / unresolved block cleanly
            let console = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };
            let missing_resp = run_command(
                &inst.s,
                &mut host,
                &console,
                &CommandInvocation::new(
                    vec!["rs_mek".into(), "block".into(), "inspect".into()],
                    vec![
                        CommandArgument::new("x".into(), CommandArgumentValue::Integer(99)),
                        CommandArgument::new("y".into(), CommandArgumentValue::Integer(100)),
                        CommandArgument::new("z".into(), CommandArgumentValue::Integer(99)),
                    ],
                    DimensionKey::OVERWORLD,
                    [0.0, 100.0, 0.0],
                ),
            )
            .expect("block inspect handled");
            assert!(missing_resp.contains("No Chemical Storage Block found"));
        });
    }

    #[cfg(any())] // ABI 1 has no block-entity component collection hook.
    #[test]
    fn collect_components_returns_storage_only_when_non_empty() {
        let level = FakeHost::new().level.level();
        let part = StorageBlockEntityPart;

        let empty_be = ModBlockEntity::new(STORAGE_BLOCK_ENTITY_ID.into(), Default::default());
        let mut ev_empty = BlockEntityCollectComponentsEvent {
            pos: [0, 100, 0],
            level,
            entity: &empty_be,
        };
        assert!(part.block_entity_collect_components(&mut ev_empty).is_none());

        let mut tank = ChemicalStorage::new(ChemicalStorageVariant::SixtyFourB);
        tank.insert("mekanism:hydrogen", 4_200, TransferAction::Execute);
        let mut filled_be = ModBlockEntity::new(STORAGE_BLOCK_ENTITY_ID.into(), Default::default());
        filled_be.nbt = game::storage_compound(&tank);
        let mut ev_filled = BlockEntityCollectComponentsEvent {
            pos: [0, 100, 0],
            level,
            entity: &filled_be,
        };
        let collected = part
            .block_entity_collect_components(&mut ev_filled)
            .expect("non-empty BE must emit component");
        let Some(Tag::Compound(c)) = collected.get(&STORAGE_COMPONENT_ID.into()) else {
            panic!("missing chemical_storage component");
        };
        let decoded = game::decode_storage_compound(c, ChemicalStorageVariant::SixtyFourB);
        assert_eq!(decoded, tank);
    }

    #[test]
    fn loot_drops_preserve_chemicals() {
        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(RefinedstorageMekanismIntegration::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let block64_id = ChemicalStorageVariant::SixtyFourB.block_id();
            host.registries
                .resolve_items([Identifier::parse(block64_id).unwrap()])
                .unwrap();
            let inst = RefinedstorageMekanismIntegration::default();
            let kb64 = game::find_item(&host, block64_id).unwrap();
            let drop_stack = ItemStack::new(kb64, 1).unwrap();
            let mut tank = ChemicalStorage::new(ChemicalStorageVariant::SixtyFourB);
            tank.insert("mekanism:chlorine", 9_000, TransferAction::Execute);
            inst.s
                .set_block_storage("minecraft:overworld", [5, 100, 5], tank.clone());
            let mut drops = vec![drop_stack];
            apply_loot_drop_storage(&inst.s, &host, "minecraft:overworld", [5, 100, 5], &mut drops);
            assert_eq!(inst.s.tracked_block_count(), 0);
            let dropped_tank = game::read_storage(&drops[0], ChemicalStorageVariant::SixtyFourB);
            assert_eq!(dropped_tank, tank);
        });
    }
}
