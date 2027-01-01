//! Horizon port of ExtraStorage (`extrastorage`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic`).
//! Horizon host glue, parts, block entities, upgrade recipe serializer, loot preservation,
//! and `/extrastorage` commands live here.

pub mod rules;
mod game;
mod gated_data;

use mod_api::*;
use rules::{
    ALL_BLOCKS, BE_AUTOCRAFTER, BE_CABLE_BUS, BE_STORAGE_BLOCK, CableBusState, CrafterConfig,
    CrafterState, CrafterTier, Facing, FluidStorageVariant, ItemStorageVariant, STORAGE_COMPONENT,
    StorageCell, StorageKind, UPGRADE_RECIPE_TYPE, UpgradeRecipeDef,
};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const NBT_CRAFTER: &str = "es_crafter";
const NBT_STORAGE: &str = "es_storage";
const NBT_CABLE: &str = "es_cable";

const COMMANDS: &[&str] = &[
    "extrastorage info",
    "extrastorage crafter <tier:word>",
    "extrastorage crafter <tier:word> <upgrades:integer>",
    "extrastorage storage <variant:word>",
    "extrastorage upgrade <base:id> <part:id>",
];

type PosKey = (String, [i32; 3]);

/// Shared in-memory state synced with block entity NBT.
#[derive(Default)]
pub struct State {
    pub config: CrafterConfig,
    pub crafters: Mutex<BTreeMap<PosKey, CrafterState>>,
    pub storages: Mutex<BTreeMap<PosKey, StorageCell>>,
    pub cables: Mutex<BTreeMap<PosKey, CableBusState>>,
}

impl State {
    fn key(host: &dyn ServerHost, pos: [i32; 3]) -> PosKey {
        (host.dimension().to_string(), pos)
    }

    pub fn load_or_create_crafter(&self, host: &dyn ServerHost, pos: [i32; 3], tier: CrafterTier) -> CrafterState {
        let k = Self::key(host, pos);
        let mut map = game::lock(&self.crafters);
        map.entry(k).or_insert_with(|| CrafterState::new(tier)).clone()
    }

    pub fn load_or_create_storage(&self, host: &dyn ServerHost, pos: [i32; 3], kind: StorageKind) -> StorageCell {
        let k = Self::key(host, pos);
        let mut map = game::lock(&self.storages);
        map.entry(k).or_insert_with(|| StorageCell::from_kind(kind)).clone()
    }

    pub fn load_or_create_cable(&self, host: &dyn ServerHost, pos: [i32; 3], is_exporter: bool) -> CableBusState {
        let k = Self::key(host, pos);
        let mut map = game::lock(&self.cables);
        map.entry(k).or_insert_with(|| CableBusState::new(is_exporter)).clone()
    }
}

/// Maps the player click face to a Horizon `direction` property string.
fn facing_from_face(face: Direction) -> Facing {
    match face {
        Direction::North => Facing::North,
        Direction::East => Facing::East,
        Direction::South => Facing::South,
        Direction::West => Facing::West,
        Direction::Up => Facing::Up,
        Direction::Down => Facing::Down,
    }
}

/// Wire-serializable wrapper around pure `UpgradeRecipeDef` (keeps `rules.rs` zero-Horizon-deps).
#[derive(Debug, Clone, PartialEq, Eq, mod_api::Wire)]
struct UpgradeRecipeWire {
    base_candidates: Vec<String>,
    storage_part: String,
    result_id: String,
    result_count: u32,
}

impl From<UpgradeRecipeDef> for UpgradeRecipeWire {
    fn from(d: UpgradeRecipeDef) -> Self {
        Self {
            base_candidates: d.base_candidates,
            storage_part: d.storage_part,
            result_id: d.result_id,
            result_count: d.result_count,
        }
    }
}

impl UpgradeRecipeWire {
    fn matches_pair(&self, a: &str, b: &str) -> bool {
        (self.storage_part == a && self.base_candidates.iter().any(|c| c == b))
            || (self.storage_part == b && self.base_candidates.iter().any(|c| c == a))
    }
}

/// Custom `extrastorage:upgrade_recipe` crafting recipe serializer.
///
/// Matches a pair of `(base disk/block, storage part)` in any crafting grid slots
/// and preserves serialized `extrastorage:storage_cell` component data on the output.
struct UpgradeRecipeKind {
    known_ids: std::collections::HashMap<ItemKey, String>,
}

impl UpgradeRecipeKind {
    fn new(r: &mut dyn Registrar) -> Self {
        let mut known_ids = std::collections::HashMap::new();
        for &id in rules::ALL_ITEMS.iter().chain(rules::ALL_BLOCKS.iter()) {
            known_ids.insert(r.item_key(id), id.to_string());
        }
        Self { known_ids }
    }

    fn key_id(&self, key: ItemKey) -> Option<&str> {
        self.known_ids.get(&key).map(String::as_str)
    }

    fn grid_pair(&self, grid: &CraftingGrid) -> Option<(ItemStack, String, ItemStack, String)> {
        let mut found: Vec<(ItemStack, String)> = Vec::new();
        for slot in &grid.cells {
            if let Some(stack) = slot {
                let id = self.key_id(stack.item())?.to_string();
                found.push((stack.clone(), id));
                if found.len() > 2 {
                    return None;
                }
            }
        }
        if found.len() != 2 {
            return None;
        }
        let (a_stack, a_id) = found.remove(0);
        let (b_stack, b_id) = found.remove(0);
        Some((a_stack, a_id, b_stack, b_id))
    }
}

impl CraftingRecipeKind for UpgradeRecipeKind {
    type Value = UpgradeRecipeWire;

    fn codec(&self) -> Option<CraftingRecipeCodec<Self::Value>> {
        Some(CraftingRecipeCodec::wire())
    }

    fn decode(&self, json: &str) -> Result<Self::Value, String> {
        rules::parse_upgrade_recipe_json(json).map(Into::into)
    }

    fn write(&self, value: &Self::Value) -> Result<String, String> {
        let bases = value
            .base_candidates
            .iter()
            .map(|id| format!("{{\"item\":\"{id}\"}}"))
            .collect::<Vec<_>>()
            .join(",");
        Ok(format!(
            "{{\"type\":\"{}\",\"base_disk\":[{}],\"storage_part\":{{\"item\":\"{}\"}},\"result\":{{\"id\":\"{}\",\"count\":{}}}}}",
            UPGRADE_RECIPE_TYPE, bases, value.storage_part, value.result_id, value.result_count
        ))
    }

    fn matches(&self, value: &Self::Value, grid: CraftingGrid) -> bool {
        let Some((_, a_id, _, b_id)) = self.grid_pair(&grid) else {
            return false;
        };
        value.matches_pair(&a_id, &b_id)
    }

    fn assemble(&self, value: &Self::Value, grid: CraftingGrid) -> Option<ItemStack> {
        let (a_stack, a_id, b_stack, b_id) = self.grid_pair(&grid)?;
        if !value.matches_pair(&a_id, &b_id) {
            return None;
        }
        let base_stack = if a_id == value.storage_part { b_stack } else { a_stack };
        let (result_key, _) = self.known_ids.iter().find(|(_, id)| id.as_str() == value.result_id)?;
        let mut out = ItemStack::new(*result_key, value.result_count)?;
        // Preserve stored resource data from the upgraded base disk/block!
        if let Some(encoded) = game::get_str_component(&base_stack, STORAGE_COMPONENT)
            && let Some(cell) = StorageCell::decode(&encoded)
            && let Some(new_kind) = StorageKind::from_any_id(&value.result_id)
            && let Ok(upgraded) = cell.upgrade_to(new_kind.capacity())
        {
            game::set_str_component(&mut out, STORAGE_COMPONENT, upgraded.encode());
        }
        Some(out)
    }

    fn remaining_items(&self, value: &Self::Value, grid: CraftingGrid) -> Option<Vec<Option<ItemStack>>> {
        let mut out = vec![None; grid.cells.len()];
        // Match ESStorageContainerUpgradeRecipe.getRemainingItems: return the old
        // base storage part left behind when upgrading a disk or storage block.
        for (i, slot) in grid.cells.iter().enumerate() {
            let Some(stack) = slot else { continue };
            let Some(item_id) = self.key_id(stack.item()) else { continue };
            if item_id == value.storage_part {
                continue;
            }
            if let Some(part_id) = rules::base_storage_part(item_id)
                && let Some((part_key, _)) = self.known_ids.iter().find(|(_, id)| id.as_str() == part_id)
            {
                out[i] = ItemStack::new(*part_key, 1);
            }
        }
        Some(out)
    }
}

/// Block & BlockEntity part for the 4 Advanced Autocrafters.
struct CrafterPart {
    s: Arc<State>,
    tier: CrafterTier,
}

#[mod_api::horizon_part]
impl BlockPart for CrafterPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let dir = facing_from_face(event.context.face).as_str();
        let placed = level
            .state_with_property(event.state, "direction", dir)
            .and_then(|st| level.state_with_property(st, "active", "true"));
        placed.map(Some)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let k = State::key(host, pos);
        let sneaking = game::is_sneaking(host, player);
        let (msg, new_active) = {
            let mut map = game::lock(&self.s.crafters);
            let st = map.entry(k).or_insert_with(|| CrafterState::new(self.tier));
            if sneaking {
                let locked = st.toggle_lock();
                (
                    format!(
                        "{}: {}",
                        self.tier.display_name(),
                        if locked { "LOCKED (inactive)" } else { "UNLOCKED (active)" }
                    ),
                    Some(st.active),
                )
            } else {
                (
                    format!(
                        "{} | speed={}x (steps={}, tick={}t) | patterns={}/{} | upgrades={}/{} | energy={} FE/t | locked={} | crafts={}",
                        self.tier.display_name(),
                        self.tier.crafting_speed(),
                        st.steps(&self.s.config, None),
                        st.tick_rate(),
                        st.pattern_count,
                        self.tier.pattern_slots(),
                        st.speed_upgrades,
                        rules::MAX_SPEED_UPGRADES,
                        st.energy_usage(&self.s.config),
                        st.locked,
                        st.total_crafts,
                    ),
                    None,
                )
            }
        };
        if let Some(active) = new_active {
            game::set_property(host, pos, "active", if active { "true" } else { "false" });
        }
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
        let held_id = event
            .click
            .stack
            .as_ref()
            .map(|st| game::id(host, st))
            .unwrap_or("");
        let k = State::key(host, pos);
        let msg = {
            let mut map = game::lock(&self.s.crafters);
            let st = map.entry(k).or_insert_with(|| CrafterState::new(self.tier));
            if held_id == "minecraft:sugar" || held_id == "refinedstorage:speed_upgrade" {
                if st.add_speed_upgrade() {
                    format!(
                        "{}: installed speed upgrade ({}/{}), steps={}, tick_rate={}t",
                        self.tier.display_name(),
                        st.speed_upgrades,
                        rules::MAX_SPEED_UPGRADES,
                        st.steps(&self.s.config, None),
                        st.tick_rate(),
                    )
                } else {
                    format!(
                        "{}: speed upgrades full ({}/{})",
                        self.tier.display_name(),
                        st.speed_upgrades,
                        rules::MAX_SPEED_UPGRADES,
                    )
                }
            } else if held_id == "minecraft:paper" || held_id == "refinedstorage:pattern" {
                if st.add_pattern() {
                    format!(
                        "{}: added pattern ({}/{}), energy={} FE/t",
                        self.tier.display_name(),
                        st.pattern_count,
                        self.tier.pattern_slots(),
                        st.energy_usage(&self.s.config),
                    )
                } else {
                    format!(
                        "{}: pattern inventory full ({}/{})",
                        self.tier.display_name(),
                        st.pattern_count,
                        self.tier.pattern_slots(),
                    )
                }
            } else {
                format!(
                    "{} | patterns={}/{} | upgrades={}/{} | steps={} | energy={} FE/t (use paper/sugar to simulate pattern/speed upgrade, sneak-click to lock)",
                    self.tier.display_name(),
                    st.pattern_count,
                    self.tier.pattern_slots(),
                    st.speed_upgrades,
                    rules::MAX_SPEED_UPGRADES,
                    st.steps(&self.s.config, None),
                    st.energy_usage(&self.s.config),
                )
            }
        };
        game::tell(host, player, msg);
        Some(InteractionResult::Success)
    }
}

struct CrafterBePart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for CrafterBePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for CrafterBePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let k = State::key(host, pos);
        let mut map = game::lock(&self.0.crafters);
        let existing_nbt = game::nbt_str(&event.entity.nbt, NBT_CRAFTER);
        let entry = if let Some(st) = map.get_mut(&k) {
            st
        } else if let Some(st) = existing_nbt.as_deref().and_then(CrafterState::decode) {
            map.entry(k).or_insert(st)
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let _ = entry.tick(&self.0.config, None);
        let encoded = entry.encode();
        if existing_nbt.as_deref() != Some(encoded.as_str()) {
            game::nbt_set_str(&mut event.entity.nbt, NBT_CRAFTER, encoded);
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// Block & BlockEntity part for the 8 Advanced Storage Blocks.
struct StorageBlockPart {
    s: Arc<State>,
    kind: StorageKind,
}

#[mod_api::horizon_part]
impl BlockPart for StorageBlockPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let cell = self.s.load_or_create_storage(host, pos, self.kind);
        let pct = cell.fill_ratio() * 100.0;
        game::tell(
            host,
            player,
            format!(
                "{} storage | {} ({:.2}%) | {} types | energy={} FE/t",
                self.kind.label(),
                cell.occupied_space_label(),
                pct,
                cell.entries.len(),
                self.kind.energy_usage(),
            ),
        );
        Some(InteractionResult::Success)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let Some(ref held) = event.click.stack else {
            return None;
        };
        let held_id = game::id(host, held).to_string();
        let count = u64::from(held.count());
        let k = State::key(host, pos);
        let msg = {
            let mut map = game::lock(&self.s.storages);
            let cell = map.entry(k).or_insert_with(|| StorageCell::from_kind(self.kind));
            if game::is_sneaking(host, player) {
                let inserted = cell.insert(&held_id, count);
                format!(
                    "{} storage: stored {}x {} | {}",
                    self.kind.label(),
                    inserted,
                    held_id,
                    cell.occupied_space_label(),
                )
            } else {
                format!(
                    "{} storage | {} | {} types | energy={} FE/t (sneak-click to record held stack)",
                    self.kind.label(),
                    cell.occupied_space_label(),
                    cell.entries.len(),
                    self.kind.energy_usage(),
                )
            }
        };
        game::tell(host, player, msg);
        Some(InteractionResult::Success)
    }
}

struct StorageBePart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for StorageBePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for StorageBePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let k = State::key(host, event.pos);
        if let Some(cell) = game::lock(&self.0.storages).get(&k) {
            let encoded = cell.encode();
            if game::nbt_str(&event.entity.nbt, NBT_STORAGE).as_deref() != Some(encoded.as_str()) {
                game::nbt_set_str(&mut event.entity.nbt, NBT_STORAGE, encoded);
                *event.reply = BlockEntityTickReply::Changed;
            } else {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
        } else if let Some(encoded) = game::nbt_str(&event.entity.nbt, NBT_STORAGE)
            && let Some(cell) = StorageCell::decode(&encoded)
        {
            game::lock(&self.0.storages).insert(k, cell);
            *event.reply = BlockEntityTickReply::Unchanged;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// Block & BlockEntity part for Advanced Importer and Advanced Exporter (18 filter slots).
struct CableBusPart {
    s: Arc<State>,
    is_exporter: bool,
}

#[mod_api::horizon_part]
impl BlockPart for CableBusPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let dir = facing_from_face(event.context.face).as_str();
        level.state_with_property(event.state, "direction", dir).map(Some)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let sneaking = game::is_sneaking(host, player);
        let k = State::key(host, pos);
        let label = if self.is_exporter { "Advanced Exporter" } else { "Advanced Importer" };
        let msg = {
            let mut map = game::lock(&self.s.cables);
            let st = map.entry(k).or_insert_with(|| CableBusState::new(self.is_exporter));
            if sneaking {
                if self.is_exporter {
                    st.scheduling_mode = st.scheduling_mode.next();
                    format!("{label}: scheduling={}", st.scheduling_mode.as_str())
                } else {
                    st.filter_mode = st.filter_mode.toggle();
                    format!("{label}: filter_mode={}", st.filter_mode.as_str())
                }
            } else {
                format!(
                    "{label} | filters={}/{} | mode={} | scheduling={} | fuzzy={} | transferred={}",
                    st.filters.len(),
                    rules::ADVANCED_FILTER_SLOTS,
                    st.filter_mode.as_str(),
                    st.scheduling_mode.as_str(),
                    st.fuzzy_mode,
                    st.transferred_total,
                )
            }
        };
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
        let Some(ref held) = event.click.stack else {
            return None;
        };
        let held_id = game::id(host, held).to_string();
        let label = if self.is_exporter { "Advanced Exporter" } else { "Advanced Importer" };
        let k = State::key(host, pos);
        let msg = {
            let mut map = game::lock(&self.s.cables);
            let st = map.entry(k).or_insert_with(|| CableBusState::new(self.is_exporter));
            match st.toggle_filter(&held_id) {
                Ok(true) => format!(
                    "{label}: added filter {held_id} ({}/{})",
                    st.filters.len(),
                    rules::ADVANCED_FILTER_SLOTS
                ),
                Ok(false) => format!(
                    "{label}: removed filter {held_id} ({}/{})",
                    st.filters.len(),
                    rules::ADVANCED_FILTER_SLOTS
                ),
                Err(e) => format!("{label}: {e}"),
            }
        };
        game::tell(host, player, msg);
        Some(InteractionResult::Success)
    }
}

struct CableBePart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for CableBePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for CableBePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let k = State::key(host, event.pos);
        if let Some(bus) = game::lock(&self.0.cables).get(&k) {
            let encoded = bus.encode();
            if game::nbt_str(&event.entity.nbt, NBT_CABLE).as_deref() != Some(encoded.as_str()) {
                game::nbt_set_str(&mut event.entity.nbt, NBT_CABLE, encoded);
                *event.reply = BlockEntityTickReply::Changed;
            } else {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
        } else if let Some(encoded) = game::nbt_str(&event.entity.nbt, NBT_CABLE)
            && let Some(bus) = CableBusState::decode(&encoded)
        {
            game::lock(&self.0.cables).insert(k, bus);
            *event.reply = BlockEntityTickReply::Unchanged;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// Evaluate `/extrastorage ...` command line. Returns `Some(reply)` when handled.
pub fn run_command(state: &State, cmd: &str) -> Option<String> {
    let tokens: Vec<&str> = cmd.split_whitespace().collect();
    if tokens.first().copied() != Some("extrastorage") {
        return None;
    }
    match tokens.get(1).copied() {
        Some("info") | None => Some(rules::format_info()),
        Some("crafter") => {
            let tier_arg = tokens.get(2).copied().unwrap_or("iron");
            let upgrades = tokens.get(3).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
            match CrafterTier::from_name(tier_arg) {
                Some(t) => Some(rules::format_crafter_info(t, upgrades, &state.config)),
                None => Some(format!(
                    "Unknown crafter tier '{tier_arg}'. Valid: iron, gold, diamond, netherite"
                )),
            }
        }
        Some("storage") => {
            let var_arg = tokens.get(2).copied().unwrap_or("256k");
            match StorageKind::from_any_id(var_arg) {
                Some(k) => Some(rules::format_storage_info(k)),
                None => Some(format!(
                    "Unknown storage variant '{var_arg}'. Valid: 256k, 1024k, 4096k, 16384k, 16384b, 65536b, 262144b, 1048576b"
                )),
            }
        }
        Some("upgrade") => {
            let (Some(base), Some(part)) = (tokens.get(2).copied(), tokens.get(3).copied()) else {
                return Some("Usage: /extrastorage upgrade <base_id> <part_id>".into());
            };
            let full_base = if base.contains(':') { base.to_string() } else { format!("extrastorage:{base}") };
            let full_part = if part.contains(':') { part.to_string() } else { format!("extrastorage:{part}") };
            match rules::resolve_upgrade_recipe(&full_base, &full_part) {
                Some(res) => Some(format!("Upgrade recipe: {full_base} + {full_part} -> {res}")),
                None => Some(format!("No ExtraStorage upgrade recipe for {full_base} + {full_part}")),
            }
        }
        Some(other) => Some(format!(
            "Unknown subcommand '{other}'. Valid: info, crafter, storage, upgrade"
        )),
    }
}

#[derive(Default)]
pub struct Extrastorage {
    pub state: Arc<State>,
}

#[mod_api::horizon_mod]
impl Hooks for Extrastorage {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = &self.state;

        // Custom recipe serializer for the 16 `extrastorage:upgrade_recipe` JSONs.
        r.register_recipe_type(UPGRADE_RECIPE_TYPE);
        let upgrade_kind = UpgradeRecipeKind::new(r);
        r.register_crafting_recipe_serializer(UPGRADE_RECIPE_TYPE, upgrade_kind);

        // Block entity types.
        let crafter_blocks: Vec<&str> = CrafterTier::ALL.iter().map(|t| t.block_id()).collect();
        let storage_blocks: Vec<&str> = ItemStorageVariant::ALL
            .iter()
            .map(|v| v.block_id())
            .chain(FluidStorageVariant::ALL.iter().map(|v| v.block_id()))
            .collect();
        let cable_blocks = ["extrastorage:advanced_importer", "extrastorage:advanced_exporter"];

        let be_crafter = r
            .block_entity_type(BE_AUTOCRAFTER.strip_prefix("extrastorage:").unwrap())
            .blocks(&crafter_blocks)
            .build();
        let be_storage = r
            .block_entity_type(BE_STORAGE_BLOCK.strip_prefix("extrastorage:").unwrap())
            .blocks(&storage_blocks)
            .build();
        let be_cable = r
            .block_entity_type(BE_CABLE_BUS.strip_prefix("extrastorage:").unwrap())
            .blocks(&cable_blocks)
            .build();

        let _ = r.block_entity_part(&be_crafter, CrafterBePart(s.clone()));
        let _ = r.block_entity_part(&be_storage, StorageBePart(s.clone()));
        let _ = r.block_entity_part(&be_cable, CableBePart(s.clone()));

        // Attach BlockParts for all 4 crafters.
        for tier in CrafterTier::ALL {
            let key = r.block_key(tier.block_id());
            r.block_part(key, CrafterPart { s: s.clone(), tier });
        }

        // Attach BlockParts for all 8 storage blocks.
        for v in ItemStorageVariant::ALL {
            let key = r.block_key(v.block_id());
            r.block_part(
                key,
                StorageBlockPart {
                    s: s.clone(),
                    kind: StorageKind::Item(v),
                },
            );
        }
        for v in FluidStorageVariant::ALL {
            let key = r.block_key(v.block_id());
            r.block_part(
                key,
                StorageBlockPart {
                    s: s.clone(),
                    kind: StorageKind::Fluid(v),
                },
            );
        }

        // Attach BlockParts for Advanced Importer & Advanced Exporter.
        let imp_key = r.block_key("extrastorage:advanced_importer");
        r.block_part(imp_key, CableBusPart { s: s.clone(), is_exporter: false });
        let exp_key = r.block_key("extrastorage:advanced_exporter");
        r.block_part(exp_key, CableBusPart { s: s.clone(), is_exporter: true });

        // Keep reference to ALL_BLOCKS verified at compile time.
        debug_assert_eq!(ALL_BLOCKS.len(), 14);
    }

    fn data_pack_files(&self, host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        let has_rs = host.mods().get("refinedstorage").is_some();
        event.files.extend(gated_data::collect_gated_files(has_rs));
    }

    fn component_types(&self, _ctx: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.types.push(STORAGE_COMPONENT.to_string());
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let line = match event.command.literals.first().map(String::as_str) {
            Some("extrastorage") => {
                let mut parts: Vec<String> = event.command.literals.clone();
                for name in ["tier", "upgrades", "variant", "base", "part"] {
                    if let Some(val) = event.command.argument(name) {
                        match val {
                            CommandArgumentValue::Id(id) => {
                                parts.push(id.to_string());
                            }
                            CommandArgumentValue::String(s) => {
                                parts.push(s.clone());
                            }
                            CommandArgumentValue::Integer(n) => {
                                parts.push(n.to_string());
                            }
                            CommandArgumentValue::Long(n) => {
                                parts.push(n.to_string());
                            }
                            _ => {}
                        }
                    }
                }
                run_command(&self.state, &parts.join(" "))
            }
            _ => None,
        };
        match line {
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
            None => Flow::Continue,
        }
    }

    fn loot_drops(&self, host: &mut dyn ServerHost, event: &mut LootDropsEvent<'_>) {
        // Clean-room replacement for `extrastorage:storage_block` loot function:
        // preserve serialized cell contents on dropped storage block item.
        let Some((pos, _)) = event.context.block else {
            return;
        };
        let k = (event.context.dimension.to_string(), pos);
        let removed = game::lock(&self.state.storages).remove(&k);
        if let Some(cell) = removed {
            let encoded = cell.encode();
            for stack in event.drops.iter_mut() {
                let item_id = game::id(host, stack);
                if StorageKind::from_any_id(item_id).is_some() {
                    game::set_str_component(stack, STORAGE_COMPONENT, encoded.clone());
                }
            }
        }
        // Clean up cached crafter/cable entries when broken.
        game::lock(&self.state.crafters).remove(&k);
        game::lock(&self.state.cables).remove(&k);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("extrastorage", Box::new(Extrastorage::default()))];
        testing::with_mods(entries.into(), || {
            let host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert_eq!(ALL_BLOCKS.len(), 14);
            assert_eq!(rules::ALL_ITEMS.len(), 18);
            let _ = host;
        });
    }

    #[test]
    fn commands_report_exact_stats() {
        let state = State::default();
        let info = run_command(&state, "extrastorage info").unwrap();
        assert!(info.contains("14 blocks"));
        assert!(info.contains("18 items"));
        assert!(info.contains("18-slot"));

        let netherite = run_command(&state, "extrastorage crafter netherite 4").unwrap();
        assert!(netherite.contains("speed=125x"));
        assert!(netherite.contains("slots=81"));
        assert!(netherite.contains("steps=225"));
        assert!(netherite.contains("tick_rate=2t"));

        let storage = run_command(&state, "extrastorage storage 16384k").unwrap();
        assert!(storage.contains("16384000"));
        assert!(storage.contains("16 FE/t"));

        let upg = run_command(
            &state,
            "extrastorage upgrade refinedstorage:64k_storage_disk extrastorage:storagepart_256k",
        )
        .unwrap();
        assert!(upg.contains("extrastorage:disk_256k"));

        assert!(run_command(&state, "minecraft:say hi").is_none());
    }

    #[test]
    fn state_persistence_roundtrip() {
        let state = State::default();
        let mut cell = StorageCell::new_item(ItemStorageVariant::Tier5);
        assert_eq!(cell.insert("minecraft:diamond_block", 128), 128);
        let decoded = StorageCell::decode(&cell.encode()).unwrap();
        assert_eq!(decoded, cell);
        let _ = state;
    }

    #[test]
    fn upgrade_recipe_json_decodes_real_schema() {
        let json = r#"{
          "type": "extrastorage:upgrade_recipe",
          "base_disk": [
            {"item": "refinedstorage:64k_storage_disk"},
            {"item": "refinedstorage:1k_storage_disk"}
          ],
          "storage_part": {"item": "extrastorage:storagepart_256k"},
          "result": {"count": 1, "id": "extrastorage:disk_256k"}
        }"#;
        let def = rules::parse_upgrade_recipe_json(json).unwrap();
        assert!(def.matches_pair("refinedstorage:64k_storage_disk", "extrastorage:storagepart_256k"));
        assert!(def.matches_pair("extrastorage:storagepart_256k", "refinedstorage:1k_storage_disk"));
        assert!(!def.matches_pair("minecraft:dirt", "extrastorage:storagepart_256k"));
        assert_eq!(def.result_id, "extrastorage:disk_256k");
    }

    #[test]
    fn upgrade_recipe_decodes_tag_entries_and_reclaims_base_part() {
        let json = r#"{
          "type": "extrastorage:upgrade_recipe",
          "base_disk": [
            {"item": "refinedstorage:64k_storage_disk"},
            {"tag": "refinedstorage:disks/items/256k"},
            {"tag": "refinedstorage:disks/items/1024k"}
          ],
          "storage_part": {"item": "extrastorage:storagepart_4096k"},
          "result": {"count": 1, "id": "extrastorage:disk_4096k"}
        }"#;
        let def = rules::parse_upgrade_recipe_json(json).unwrap();
        assert!(def.matches_pair("extrastorage:disk_256k", "extrastorage:storagepart_4096k"));
        assert!(def.matches_pair("extrastorage:disk_1024k", "extrastorage:storagepart_4096k"));
        assert_eq!(
            rules::base_storage_part("extrastorage:disk_256k"),
            Some("extrastorage:storagepart_256k")
        );
        assert_eq!(
            rules::base_storage_part("extrastorage:block_262144b_fluid"),
            Some("extrastorage:storagepart_262144b_fluid")
        );
    }

    #[test]
    fn gated_data_pack_files_gate_on_refinedstorage() {
        assert!(gated_data::collect_gated_files(false).is_empty());
        let files = gated_data::collect_gated_files(true);
        let n_recipes = files.iter().filter(|(p, _)| p.starts_with("recipe/")).count();
        let n_advs = files.iter().filter(|(p, _)| p.starts_with("advancement/")).count();
        assert_eq!(n_recipes, 52, "expected 52 RS-dependent recipes");
        assert_eq!(n_advs, 36, "expected 36 RS-dependent advancements");
        assert_eq!(files.len(), 88);
        for (path, bytes) in &files {
            assert!(!bytes.is_empty(), "empty gated payload: {path}");
            assert!(bytes.starts_with(b"{") && bytes.ends_with(b"}"), "non-JSON payload: {path}");
        }
    }

    #[test]
    fn command_placeholders_use_name_kind_and_id_for_upgrade() {
        for usage in COMMANDS {
            for tok in usage.split_whitespace() {
                if tok.starts_with('<') {
                    assert!(tok.ends_with('>') && tok.contains(':'), "bad placeholder: {tok}");
                }
            }
        }
        assert!(COMMANDS.iter().any(|u| *u == "extrastorage upgrade <base:id> <part:id>"));
    }

    #[test]
    fn run_mod_command_accepts_identifier_arguments() {
        let entries = vec![ModEntry::new("extrastorage", Box::new(Extrastorage::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mod_inst = Extrastorage::default();
            let source = CommandSource::Console {
                permission: PermissionLevel::All,
            };
            let cmd = CommandInvocation::new(
                vec!["extrastorage".to_string(), "upgrade".to_string()],
                vec![
                    CommandArgument::new(
                        "base".to_string(),
                        CommandArgumentValue::Id(
                            Identifier::parse("extrastorage:disk_256k").unwrap(),
                        ),
                    ),
                    CommandArgument::new(
                        "part".to_string(),
                        CommandArgumentValue::Id(
                            Identifier::parse("extrastorage:storagepart_1024k").unwrap(),
                        ),
                    ),
                ],
                DimensionKey::OVERWORLD,
                [0.0, 100.0, 0.0],
            );
            let mut event = RunModCommandEvent {
                cancelled: false,
                source: &source,
                command: &cmd,
            };
            assert_eq!(mod_inst.run_mod_command(&mut host, &mut event), Flow::Cancel);
        });
    }
}
