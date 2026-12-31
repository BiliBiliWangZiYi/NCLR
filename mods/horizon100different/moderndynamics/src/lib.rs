//! Modern Dynamics — the item and fluid pipes, their connections and attachments, as one
//! `impl Hooks`.
//!
//! Upstream a pipe is a block entity whose node keeps, per side, one attachment and the two
//! connection masks; the item host runs each extractor's operation every forty ticks, and the
//! fluid host moves millibuckets every tick into a combined network tank. Here the attachments
//! are the pipe block entity's saved masks, the connections are the block's six boolean
//! properties (recomputed in the pipe's own tick), the item pipe moves its batches through the
//! `horizon:items` capability and the fluid pipe keeps its own saved tank, moving through
//! `horizon:fluids`.
//!
//! The rules — the faces, the rates, the network walk, the destination order, the batch
//! budget and the tank arithmetic — live in [`runtime`] and are tested by `cargo test` without
//! the game. This file is only the game glue.
pub mod runtime;

use std::collections::{BTreeSet, HashSet};

use mod_api::serde_json;
use mod_api::{
    self, BlockEntityPart, BlockEntityRef, BlockEntityTickEvent, BlockEntityTicksEvent, BlockPart,
    BlockSide, BlockState, BlockUpdateFlags, Capability, CapabilityKey, ClientHost, Command,
    CommandArgumentValue, Compound, Direction, ENERGY, EnergyHandler, FLUIDS, Flow, FluidIdentity,
    FluidResource, FluidStack, FluidState, Hand, Hooks, Host, HostTransaction, ITEMS, Identifier,
    InteractionResult, ItemKey, ItemPlace, ItemResource, ItemStack, LevelHost, LevelRef,
    LevelTicksHost, MenuButtonEvent, MenuContainer, MenuPart, MenuSlotContext, MenuSlotRulesEvent,
    ModContainer, ModEnergyBuffer, PackType, RegisterCommandsEvent, Registrar, RegistrationContext,
    ResourceHandler, RunModCommandEvent, Screen, ScreenClickEvent, ScreenDrawEvent, ScreenEvent,
    ScreenSlot, ServerHost, StateForPlacementEvent, Tag, Text, Transaction, UpdateShapeEvent,
    UseItemOnEvent, UseWithoutItemEvent, move_resources,
};

use runtime::{
    ADMIN_LEVEL, AttachmentKind, Attachments, CableTier, Endpoint, FACE_COUNT, FACE_NAMES,
    FILTER_SLOTS, Face, FilterDamage, FilterMod, FilterMode, FilterModes, FilterNbt, FilterSimilar,
    Filters, ITEMS_PER_OPERATION, MAX_FILTER, MAX_NETWORK_PIPES, MaxInInventory, MaxItems,
    Neighbour, OPERATION_TICK_DELAY, Oversending, PlacementFluid, Pos, Reach, RedstoneMode,
    RoutingMode, SCREEN_SLOTS, Stuffed, Tank, UPGRADE_SLOTS, UpgradeTotals, UpgradeType, Upgrades,
    advance_cursor, affordable, attractor_sources, clamp_energy, connection_bits, demote,
    destination_order, face_named, face_normal, fluid_distribution_order, grant_credit_with,
    is_connected, is_operation_tick_with, may_administer, mod_id, phase_of, placement_waterlogged,
    reachable, route_order, route_seed, separate, side_slot, slot_side, slot_upgrade, spend_budget,
    step, transferable, upgrade_resource_path, upgrade_slot, water_tick,
};
use runtime::{Blacklist, WrenchAction, opposite, wrench_action};

/// The item pipe block (and its item).
const PIPE: &str = "moderndynamics:item_pipe";
/// The fluid pipe block (and its item).
const FLUID_PIPE: &str = "moderndynamics:fluid_pipe";
/// The extractor attachment item.
const EXTRACTOR: &str = "moderndynamics:extractor";
/// The attractor attachment item.
const ATTRACTOR: &str = "moderndynamics:attractor";
/// The filter attachment item.
const FILTER: &str = "moderndynamics:filter";
/// The inhibitor attachment item.
const INHIBITOR: &str = "moderndynamics:inhibitor";
/// The wrench item: it toggles a pipe side's connection, takes an attachment off and
/// changes a placement when held in the off hand.
const WRENCH: &str = "moderndynamics:wrench";
/// The debug tool item: right-clicking a pipe with it prints that pipe's network.
const DEBUG_TOOL: &str = "moderndynamics:debug_tool";
/// The machine extender block (and its item): it forwards the block below's capability.
const MACHINE_EXTENDER: &str = "moderndynamics:machine_extender";
/// The five energy cables, weakest first: the block ids and the tier each carries.
const CABLES: [(&str, CableTier); 5] = [
    ("moderndynamics:lv_cable", CableTier::Lv),
    ("moderndynamics:mv_cable", CableTier::Mv),
    ("moderndynamics:hv_cable", CableTier::Hv),
    ("moderndynamics:ev_cable", CableTier::Ev),
    (
        "moderndynamics:superconductor_cable",
        CableTier::Superconductor,
    ),
];

/// The menu a pipe's attachment screen opens: the pipe block's registered container
/// (`Registrar::block_container`), declared in
/// `data/moderndynamics/horizon/menu/attachment.json` with one row per side (its
/// filter slots and four upgrade slots) plus one data slot per side's filter mode,
/// redstone mode and filter size.
const ATTACHMENT_MENU: &str = "moderndynamics:attachment";

/// The attachment screen's geometry in GUI pixels: one row per side, each row
/// carrying the side's filter slots (up to `MAX_FILTER`) and its four upgrade
/// slots, with the player's inventory under the rows.
const SCREEN_WIDTH: f32 = 432.0;
const SCREEN_HEIGHT: f32 = 228.0;
const ROW_TOP: f32 = 18.0;
const ROW_HEIGHT: f32 = 20.0;
const FILTER_SLOT_X: f32 = 84.0;
/// The first upgrade slot's x: the side's fifteen filter positions come first.
const UPGRADE_SLOT_X: f32 = FILTER_SLOT_X + MAX_FILTER as f32 * 18.0;
const SCREEN_INVENTORY_Y: f32 = 148.0;
/// The summary block beside the inventory: each side's mode, redstone and size.
const SUMMARY_X: f32 = 180.0;
/// The five buttons at the head of each side's row, the oversending one, the
/// NBT matching one, the damage matching one, the mod matching one and the
/// similar matching one: their left edges, width, height and the gap under the
/// row's top, in GUI pixels (the row's filter slots start at [`FILTER_SLOT_X`]).
const OVERSEND_BUTTON_X: f32 = 2.0;
const NBT_BUTTON_X: f32 = 42.0;
const DAMAGE_BUTTON_X: f32 = 82.0;
const MOD_BUTTON_X: f32 = 122.0;
const SIMILAR_BUTTON_X: f32 = 162.0;
const ROW_BUTTON_WIDTH: f32 = 38.0;
const ROW_BUTTON_HEIGHT: f32 = 14.0;
const ROW_BUTTON_TOP: f32 = 3.0;
/// The menu button id of a side's oversending button: the base plus the side.
const OVERSEND_BUTTON: i32 = 100;
/// The menu button id of a side's NBT matching button: the base plus the side.
const NBT_BUTTON: i32 = 200;
/// The menu button id of a side's damage matching button: the base plus the side.
const DAMAGE_BUTTON: i32 = 300;
/// The menu button id of a side's mod matching button: the base plus the side.
const MOD_BUTTON: i32 = 400;
/// The menu button id of a side's similar matching button: the base plus the side.
const SIMILAR_BUTTON: i32 = 500;

/// What a pipe carries. The two hosts' networks never join upstream, so a pipe only
/// connects to its own kind and only reaches the matching capability.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Medium {
    Item,
    Fluid,
}

impl Medium {
    /// The pipe block this medium's network is made of.
    const fn pipe_id(self) -> &'static str {
        match self {
            Medium::Item => PIPE,
            Medium::Fluid => FLUID_PIPE,
        }
    }

    /// The name the `/moderndynamics info` readout opens with.
    const fn title(self) -> &'static str {
        match self {
            Medium::Item => "Item Pipe",
            Medium::Fluid => "Fluid Pipe",
        }
    }
}

// The pipe's saved attachments are kept in the shapes a mod block entity's compound holds, as the
// retired bundle saved them: one `attachments` int, a bit per side.
//
// A compound's key type is UTF-16 and the API does not export it, so a key is taken from
// `Tag::String`'s own payload: the same conversion a mod's NBT string uses, with no name needed.

fn key_tag(name: &str) -> Tag {
    Tag::String(name.into())
}

fn tag<'a>(nbt: &'a Compound, name: &str) -> Option<&'a Tag> {
    let Tag::String(utf16) = key_tag(name) else {
        return None;
    };
    nbt.get(&utf16)
}

fn put(nbt: &mut Compound, name: &str, value: Tag) {
    if let Tag::String(utf16) = key_tag(name) {
        nbt.insert(utf16, value);
    }
}

fn drop_tag(nbt: &mut Compound, name: &str) {
    if let Tag::String(utf16) = key_tag(name) {
        nbt.remove(&utf16);
    }
}

fn int(nbt: &Compound, name: &str) -> Option<i32> {
    match tag(nbt, name) {
        Some(Tag::Int(value)) => Some(*value),
        _ => None,
    }
}

/// A pipe's saved attachments; a fresh pipe has none.
fn read_attachments(nbt: &Compound) -> Attachments {
    Attachments::from_saved(
        int(nbt, "attachments").unwrap_or(0),
        int(nbt, "attractors").unwrap_or(0),
        int(nbt, "filters").unwrap_or(0),
        int(nbt, "inhibitors").unwrap_or(0),
    )
}

fn write_attachments(nbt: &mut Compound, attachments: &Attachments) {
    put(nbt, "attachments", Tag::Int(attachments.extractor_mask()));
    put(nbt, "attractors", Tag::Int(attachments.attractor_mask()));
    put(nbt, "filters", Tag::Int(attachments.filter_mask()));
    put(nbt, "inhibitors", Tag::Int(attachments.inhibitor_mask()));
}

/// A pipe's saved connection blacklist; a fresh pipe has none.
fn read_blacklist(nbt: &Compound) -> Blacklist {
    Blacklist::from_saved(int(nbt, "connection_blacklist").unwrap_or(0))
}

fn write_blacklist(nbt: &mut Compound, blacklist: Blacklist) {
    put(nbt, "connection_blacklist", Tag::Int(blacklist.mask()));
}

/// A list of strings from a saved tag, dropping entries of other kinds.
fn string_list(nbt: &Compound, name: &str) -> Vec<String> {
    match tag(nbt, name) {
        Some(Tag::List(entries)) => entries
            .iter()
            .filter_map(|entry| match entry {
                Tag::String(id) => Some(id.to_string_lossy()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The saved mode of one side's filter (`filter_<side>_mode`): the default
/// (blacklist) when absent or unknown.
fn filter_mode_at(nbt: &Compound, face: Face) -> FilterMode {
    match tag(nbt, &format!("filter_{}_mode", FACE_NAMES[face])) {
        Some(Tag::String(mode)) => FilterMode::named(&mode.to_string_lossy()).unwrap_or_default(),
        _ => FilterMode::default(),
    }
}

/// Every side's saved filter mode.
fn saved_modes(nbt: &Compound) -> [FilterMode; FACE_COUNT] {
    std::array::from_fn(|face| filter_mode_at(nbt, face))
}

/// Write one side's filter mode.
fn put_mode(nbt: &mut Compound, face: Face, mode: FilterMode) {
    put(
        nbt,
        &format!("filter_{}_mode", FACE_NAMES[face]),
        Tag::String(mode.name().into()),
    );
}

/// The saved NBT matching mode of one side's filter (`filter_<side>_nbt`): the
/// default (respect) when absent or unknown.
fn filter_nbt_at(nbt: &Compound, face: Face) -> FilterNbt {
    match tag(nbt, &format!("filter_{}_nbt", FACE_NAMES[face])) {
        Some(Tag::String(mode)) => FilterNbt::named(&mode.to_string_lossy()).unwrap_or_default(),
        _ => FilterNbt::default(),
    }
}

/// Write one side's NBT matching mode; the default drops the key, so an unset
/// side and an explicit respect are the same saved state.
fn put_filter_nbt(nbt: &mut Compound, face: Face, mode: FilterNbt) {
    let name = format!("filter_{}_nbt", FACE_NAMES[face]);
    if mode == FilterNbt::default() {
        drop_tag(nbt, &name);
    } else {
        put(nbt, &name, Tag::String(mode.name().into()));
    }
}

/// The saved damage matching mode of one side's filter (`filter_<side>_damage`):
/// the default (respect) when absent or unknown.
fn filter_damage_at(nbt: &Compound, face: Face) -> FilterDamage {
    match tag(nbt, &format!("filter_{}_damage", FACE_NAMES[face])) {
        Some(Tag::String(mode)) => FilterDamage::named(&mode.to_string_lossy()).unwrap_or_default(),
        _ => FilterDamage::default(),
    }
}

/// Write one side's damage matching mode; the default drops the key, so an
/// unset side and an explicit respect are the same saved state.
fn put_filter_damage(nbt: &mut Compound, face: Face, mode: FilterDamage) {
    let name = format!("filter_{}_damage", FACE_NAMES[face]);
    if mode == FilterDamage::default() {
        drop_tag(nbt, &name);
    } else {
        put(nbt, &name, Tag::String(mode.name().into()));
    }
}

/// The saved mod matching mode of one side's filter (`filter_<side>_mod`): the
/// default (ignore) when absent or unknown.
fn filter_mod_at(nbt: &Compound, face: Face) -> FilterMod {
    match tag(nbt, &format!("filter_{}_mod", FACE_NAMES[face])) {
        Some(Tag::String(mode)) => FilterMod::named(&mode.to_string_lossy()).unwrap_or_default(),
        _ => FilterMod::default(),
    }
}

/// Write one side's mod matching mode; the default drops the key, so an unset
/// side and an explicit ignore are the same saved state.
fn put_filter_mod(nbt: &mut Compound, face: Face, mode: FilterMod) {
    let name = format!("filter_{}_mod", FACE_NAMES[face]);
    if mode == FilterMod::default() {
        drop_tag(nbt, &name);
    } else {
        put(nbt, &name, Tag::String(mode.name().into()));
    }
}

/// The saved similar matching mode of one side's filter (`filter_<side>_similar`):
/// the default (ignore) when absent or unknown.
fn filter_similar_at(nbt: &Compound, face: Face) -> FilterSimilar {
    let Some(Tag::String(mode)) = tag(nbt, &format!("filter_{}_similar", FACE_NAMES[face])) else {
        return FilterSimilar::default();
    };
    FilterSimilar::named(&mode.to_string_lossy()).unwrap_or_default()
}

/// Write one side's similar matching mode; the default drops the key, so an
/// unset side and an explicit ignore are the same saved state.
fn put_filter_similar(nbt: &mut Compound, face: Face, mode: FilterSimilar) {
    let name = format!("filter_{}_similar", FACE_NAMES[face]);
    if mode == FilterSimilar::default() {
        drop_tag(nbt, &name);
    } else {
        put(nbt, &name, Tag::String(mode.name().into()));
    }
}

/// Every saved matching mode of one side's filter.
fn filter_modes_at(nbt: &Compound, face: Face) -> FilterModes {
    FilterModes {
        nbt: filter_nbt_at(nbt, face),
        damage: filter_damage_at(nbt, face),
        mods: filter_mod_at(nbt, face),
        similar: filter_similar_at(nbt, face),
    }
}

/// The saved redstone mode of one side's attachment (`redstone_<side>`): the
/// default (ignored) when absent or unknown.
fn redstone_mode_at(nbt: &Compound, face: Face) -> RedstoneMode {
    match tag(nbt, &format!("redstone_{}", FACE_NAMES[face])) {
        Some(Tag::String(mode)) => RedstoneMode::named(&mode.to_string_lossy()).unwrap_or_default(),
        _ => RedstoneMode::default(),
    }
}

/// Every side's saved redstone mode.
fn saved_redstone(nbt: &Compound) -> [RedstoneMode; FACE_COUNT] {
    std::array::from_fn(|face| redstone_mode_at(nbt, face))
}

/// Write one side's redstone mode.
fn put_redstone_mode(nbt: &mut Compound, face: Face, mode: RedstoneMode) {
    put(
        nbt,
        &format!("redstone_{}", FACE_NAMES[face]),
        Tag::String(mode.name().into()),
    );
}

/// The saved max-items setting of one side's attachment (`max_<side>`): the
/// default (the side's ceiling) when absent or out of range.
fn max_items_at(nbt: &Compound, face: Face) -> MaxItems {
    MaxItems::from_saved(int(nbt, &format!("max_{}", FACE_NAMES[face])).unwrap_or(0))
}

/// Every side's saved max-items setting.
fn saved_max_items(nbt: &Compound) -> [MaxItems; FACE_COUNT] {
    std::array::from_fn(|face| max_items_at(nbt, face))
}

/// Write one side's max-items setting; the default (unset) drops the key, so a
/// side follows its upgrades' ceiling until a number is chosen.
fn put_max_items(nbt: &mut Compound, face: Face, max: MaxItems) {
    let name = format!("max_{}", FACE_NAMES[face]);
    if max == MaxItems::default() {
        drop_tag(nbt, &name);
    } else {
        put(nbt, &name, Tag::Int(max.count() as i32));
    }
}

/// The saved max-in-inventory setting of one side's attachment (`maxinv_<side>`):
/// infinite when absent or out of range.
fn max_in_inventory_at(nbt: &Compound, face: Face) -> MaxInInventory {
    MaxInInventory::from_saved(int(nbt, &format!("maxinv_{}", FACE_NAMES[face])).unwrap_or(0))
}

/// Every side's saved max-in-inventory setting.
fn saved_max_in_inventory(nbt: &Compound) -> [MaxInInventory; FACE_COUNT] {
    std::array::from_fn(|face| max_in_inventory_at(nbt, face))
}

/// Write one side's max-in-inventory setting; infinite drops the key, so an
/// unset side and an explicit "Infinite" are the same saved state.
fn put_max_in_inventory(nbt: &mut Compound, face: Face, max: MaxInInventory) {
    let name = format!("maxinv_{}", FACE_NAMES[face]);
    if max.is_infinite() {
        drop_tag(nbt, &name);
    } else {
        put(nbt, &name, Tag::Int(max.count() as i32));
    }
}

/// The saved routing mode of one side's attachment (`route_<side>`): the default
/// (closest) when absent or unknown.
fn routing_mode_at(nbt: &Compound, face: Face) -> RoutingMode {
    let Some(Tag::String(mode)) = tag(nbt, &format!("route_{}", FACE_NAMES[face])) else {
        return RoutingMode::default();
    };
    RoutingMode::named(&mode.to_string_lossy()).unwrap_or_default()
}

/// Write one side's routing mode.
fn put_routing_mode(nbt: &mut Compound, face: Face, mode: RoutingMode) {
    let name = format!("route_{}", FACE_NAMES[face]);
    put(nbt, &name, Tag::String(mode.name().into()));
}

/// The saved oversending setting of one side's attachment (`oversend_<side>`):
/// prevent when absent or unknown (upstream's default).
fn oversending_at(nbt: &Compound, face: Face) -> Oversending {
    let Some(Tag::String(mode)) = tag(nbt, &format!("oversend_{}", FACE_NAMES[face])) else {
        return Oversending::default();
    };
    Oversending::named(&mode.to_string_lossy()).unwrap_or_default()
}

/// Write one side's oversending setting; the default drops the key, so an unset
/// side and an explicit prevent are the same saved state.
fn put_oversending(nbt: &mut Compound, face: Face, mode: Oversending) {
    let name = format!("oversend_{}", FACE_NAMES[face]);
    if mode == Oversending::default() {
        drop_tag(nbt, &name);
    } else {
        put(nbt, &name, Tag::String(mode.name().into()));
    }
}

/// The saved round-robin cursor of one side's attachment (`route_index_<side>`),
/// 0 when absent or negative.
fn round_robin_at(nbt: &Compound, face: Face) -> u32 {
    let saved = int(nbt, &format!("route_index_{}", FACE_NAMES[face])).unwrap_or(0);
    saved.max(0) as u32
}

/// Write one side's round-robin cursor; zero drops the key, as upstream saves
/// the index only when it is not 0.
fn put_round_robin(nbt: &mut Compound, face: Face, cursor: u32) {
    let name = format!("route_index_{}", FACE_NAMES[face]);
    if cursor == 0 {
        drop_tag(nbt, &name);
    } else {
        put(nbt, &name, Tag::Int(cursor as i32));
    }
}

/// One side's stuffed items, from its saved compound: the item ids and their
/// counts as two lists in the same order (`stuffed_<side>`,
/// `stuffed_<side>_counts`).
fn read_stuffed(nbt: &Compound, face: Face) -> Stuffed {
    let ids = string_list(nbt, &format!("stuffed_{}", FACE_NAMES[face]));
    let counts = match tag(nbt, &format!("stuffed_{}_counts", FACE_NAMES[face])) {
        Some(Tag::List(entries)) => entries
            .iter()
            .map(|entry| match entry {
                Tag::Int(count) => *count,
                _ => 0,
            })
            .collect(),
        _ => Vec::new(),
    };
    Stuffed::from_saved(ids, counts)
}

/// Write one side's stuffed items; an empty buffer drops both keys, as upstream
/// saves its list only when it has entries.
fn write_stuffed(nbt: &mut Compound, face: Face, stuffed: &Stuffed) {
    let ids_name = format!("stuffed_{}", FACE_NAMES[face]);
    let counts_name = format!("stuffed_{}_counts", FACE_NAMES[face]);
    if stuffed.is_empty() {
        drop_tag(nbt, &ids_name);
        drop_tag(nbt, &counts_name);
        return;
    }
    let mut ids: Vec<Tag> = Vec::new();
    let mut counts: Vec<Tag> = Vec::new();
    for (id, amount) in stuffed.entries() {
        ids.push(Tag::String(id.as_str().into()));
        counts.push(Tag::Int(*amount as i32));
    }
    put(nbt, &ids_name, Tag::List(ids));
    put(nbt, &counts_name, Tag::List(counts));
}

/// One side's upgrade stacks, from its saved compound: the item ids and their
/// counts as two lists in slot order (`upgrade_<side>`, `upgrade_<side>_counts`).
fn upgrades_at(nbt: &Compound, face: Face) -> Upgrades {
    let ids = string_list(nbt, &format!("upgrade_{}", FACE_NAMES[face]));
    let counts = match tag(nbt, &format!("upgrade_{}_counts", FACE_NAMES[face])) {
        Some(Tag::List(entries)) => entries
            .iter()
            .map(|entry| match entry {
                Tag::Int(count) => *count,
                _ => 0,
            })
            .collect(),
        _ => Vec::new(),
    };
    Upgrades::from_saved(ids, counts)
}

/// Write one side's upgrade stacks; an empty set drops both keys.
fn write_upgrades(nbt: &mut Compound, face: Face, upgrades: &Upgrades) {
    let ids_name = format!("upgrade_{}", FACE_NAMES[face]);
    let counts_name = format!("upgrade_{}_counts", FACE_NAMES[face]);
    if upgrades.is_empty() {
        drop_tag(nbt, &ids_name);
        drop_tag(nbt, &counts_name);
        return;
    }
    let mut ids: Vec<Tag> = Vec::new();
    let mut counts: Vec<Tag> = Vec::new();
    for (id, amount) in upgrades.entries() {
        ids.push(Tag::String(id.as_str().into()));
        counts.push(Tag::Int(*amount as i32));
    }
    put(nbt, &ids_name, Tag::List(ids));
    put(nbt, &counts_name, Tag::List(counts));
}

/// One upgrade item's type, read from the pack's own data: upstream
/// `AttachmentUpgradesLoader` reads `data/moderndynamics/attachment_upgrades/**`,
/// one JSON per item named after it ([`upgrade_resource_path`]). Unknown keys (a
/// foreign mod's `neoforge:conditions`) are ignored, as Gson ignores them. `None`
/// when the pack has no readable file for the item: it is not an upgrade, or the
/// reader is a client prediction that cannot see server data.
fn upgrade_type_of(host: &dyn Host, item: &str) -> Option<UpgradeType> {
    let path = upgrade_resource_path(item)?;
    let id = Identifier::parse(&path).ok()?;
    let bytes = host.resource(PackType::ServerData, &id)?;
    let value = serde_json::from_slice::<serde_json::Value>(&bytes).ok()?;
    let integer = |name: &str| {
        value
            .get(name)
            .and_then(serde_json::Value::as_u64)
            .map_or(0, |number| number.min(u64::from(u32::MAX)) as u32)
    };
    Some(UpgradeType {
        // Gson leaves the class's own initialiser: an absent slotLimit is 1.
        slot_limit: value
            .get("slotLimit")
            .and_then(serde_json::Value::as_u64)
            .map_or(1, |limit| limit.min(u64::from(u32::MAX)) as u32),
        advanced: value
            .get("enableAdvancedBehavior")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        filter_slots: integer("addFilterSlots"),
        item_count: integer("addItemCount"),
        item_speed: integer("addItemSpeed"),
        item_frequency: integer("addItemTransferFrequency"),
        fluid_add: integer("addFluidTransfer"),
        fluid_multiply: integer("multiplyFluidTransfer"),
    })
}

/// One upgrade item's type, the dummy type (no effect, no slot) when the pack
/// has none: as upstream logs and skips a malformed file. An item this game does
/// not have can never be in a slot.
fn upgrade_type(host: &dyn Host, item: &str) -> UpgradeType {
    upgrade_type_of(host, item).unwrap_or_default()
}

/// The summed upgrade effects of one side, each stack's type read from the pack.
fn upgrade_totals(host: &dyn ServerHost, upgrades: &Upgrades) -> UpgradeTotals {
    upgrades.totals(|item| upgrade_type(host, item))
}

/// The identity of a stack's component patch, as the filter compares it: the
/// patch's full saved form without its damage component (damage has its own
/// matching mode). `Tag` prints every field and a compound is a sorted map, so
/// two patches are equal exactly when their forms are equal.
fn nbt_signature(stack: &ItemStack) -> Option<String> {
    let mut patch = stack.components()?.as_nbt().clone();
    if let Tag::String(damage_key) = key_tag("minecraft:damage") {
        patch.remove(&damage_key);
    }
    if patch.is_empty() {
        return None;
    }
    Some(format!("{patch:?}"))
}

/// The damage a stack carries, as the filter compares it: none at full
/// durability (the component is absent), else the saved `minecraft:damage`.
fn damage_of(stack: &ItemStack) -> Option<i32> {
    stack.damage_component().map(|damage| damage as i32)
}

/// The filters the attachment screen's slots and the saved modes describe: each
/// side lists what its slots hold up to its upgrade-grown size, in slot order.
fn filters_from_items(
    host: &mut dyn ServerHost,
    items: &[Option<ItemStack>],
    modes: [FilterMode; FACE_COUNT],
    sizes: [usize; FACE_COUNT],
) -> Filters {
    let mut entries: Vec<(usize, String, Option<String>, Option<i32>)> = Vec::new();
    for (slot, stack) in items.iter().enumerate().take(SCREEN_SLOTS) {
        let Some(stack) = stack else { continue };
        entries.push((
            slot,
            stack.item().id(&*host),
            nbt_signature(stack),
            damage_of(stack),
        ));
    }
    Filters::from_slots(entries, modes, sizes)
}

/// Move a pre-screen save's `filter_<side>` lists into the screen's slots once
/// (the slots are the filters' storage now), then drop the old keys. A pipe whose
/// block has no container keeps its old keys untouched.
fn migrate_filters(host: &mut dyn ServerHost, nbt: &mut Compound, items: &mut [Option<ItemStack>]) {
    if items.len() < SCREEN_SLOTS || tag(nbt, "filters_migrated").is_some() {
        return;
    }
    for (face, name) in FACE_NAMES.iter().enumerate() {
        let saved = string_list(nbt, &format!("filter_{name}"));
        for (index, id) in saved.into_iter().take(MAX_FILTER as usize).enumerate() {
            let slot = side_slot(face, index);
            if items.get(slot).is_some_and(Option::is_some) {
                continue;
            }
            let Some(id) = Identifier::parse_namespaced(&id) else {
                continue;
            };
            let Some(key) = host.item_key(&id) else {
                continue;
            };
            if let Some(cell) = items.get_mut(slot) {
                *cell = Some(ItemStack::of(key));
            }
        }
    }
    for name in FACE_NAMES {
        drop_tag(nbt, &format!("filter_{name}"));
    }
    put(nbt, "filters_migrated", Tag::Byte(1));
}

/// Grow the screen's container to its rows. A fresh block entity starts with
/// none, and a save from the three-slot screen has eighteen (three filter slots
/// per side, side-major): its stacks move into the wider rows first.
fn grow_screen_items(items: &mut Vec<Option<ItemStack>>) {
    if items.len() == FACE_COUNT * FILTER_SLOTS {
        let mut old = std::mem::take(items);
        old.resize(SCREEN_SLOTS, None);
        // Backwards, so a stack is never moved twice: the new slot is always at
        // or after the old one.
        for face in (0..FACE_COUNT).rev() {
            for index in (0..FILTER_SLOTS).rev() {
                let from = face * FILTER_SLOTS + index;
                let stack = old[from].take();
                old[side_slot(face, index)] = stack;
            }
        }
        *items = old;
    }
    if items.len() < SCREEN_SLOTS {
        items.resize(SCREEN_SLOTS, None);
    }
}

/// Move a pre-slot save's `upgrade_<side>` lists into the upgrade slots once
/// (the slots are the screen's storage now). The saved lists stay as the
/// readout's mirror, rewritten from the slots every tick.
fn migrate_upgrades(
    host: &mut dyn ServerHost,
    nbt: &mut Compound,
    items: &mut [Option<ItemStack>],
) {
    if items.len() < SCREEN_SLOTS || tag(nbt, "upgrades_migrated").is_some() {
        return;
    }
    for face in 0..FACE_COUNT {
        let upgrades = upgrades_at(nbt, face);
        for (index, (id, count)) in upgrades.entries().iter().enumerate() {
            let Some(slot) = items.get_mut(upgrade_slot(face, index)) else {
                continue;
            };
            if slot.is_some() {
                continue;
            }
            let Some(id) = Identifier::parse_namespaced(id) else {
                continue;
            };
            let Some(key) = host.item_key(&id) else {
                continue;
            };
            let Some(stack) = ItemStack::new(key, *count) else {
                continue;
            };
            *slot = Some(stack);
        }
    }
    put(nbt, "upgrades_migrated", Tag::Byte(1));
}

/// Every side's upgrade stacks, read from its four upgrade slots.
fn upgrades_from_items(items: &[Option<ItemStack>], host: &dyn Host) -> [Upgrades; FACE_COUNT] {
    std::array::from_fn(|face| {
        let mut upgrades = Upgrades::new();
        for index in 0..UPGRADE_SLOTS {
            let slot = upgrade_slot(face, index);
            let Some(stack) = items.get(slot).and_then(Option::as_ref) else {
                continue;
            };
            let id = stack.item().id(host);
            let limit = upgrade_type(host, &id).slot_limit;
            upgrades.insert(&id, stack.count(), limit);
        }
        upgrades
    })
}

/// Every side's filter size: its upgrade slots' `filterSize`.
fn side_sizes(host: &dyn Host, items: &[Option<ItemStack>]) -> [usize; FACE_COUNT] {
    let upgrades = upgrades_from_items(items, host);
    std::array::from_fn(|face| {
        upgrades[face]
            .totals(|item| upgrade_type(host, item))
            .filter_size()
    })
}

/// A pipe's filters, read from its container slots and saved modes.
fn filters_at_entity(host: &mut dyn ServerHost, entity: BlockEntityRef) -> Filters {
    let Some(data) = entity.data(host) else {
        return Filters::default();
    };
    let modes = saved_modes(&data);
    let mut items: Vec<Option<ItemStack>> = Vec::with_capacity(SCREEN_SLOTS);
    for slot in 0..SCREEN_SLOTS {
        items.push(entity.item_slot(&*host, slot as u32).ok().flatten());
    }
    let sizes = side_sizes(&*host, &items);
    filters_from_items(host, &items, modes, sizes)
}

/// One move's filter, resolved: the listed stack identities as the game's item
/// keys with their component signature and damage, the mod ids they belong to,
/// the matching modes they are compared by, and which side of the rule they are
/// on. A side with no filter is the empty blacklist, which takes everything.
#[derive(Default)]
struct Gate {
    entries: Vec<(ItemKey, Option<String>, Option<i32>)>,
    /// The mod ids (namespaces) of the listed items: the include-all-of-mod mode
    /// matches by them.
    mods: BTreeSet<String>,
    whitelist: bool,
    modes: FilterModes,
}

impl Gate {
    /// Whether `resource` may pass: upstream `ItemCachedFilter.matchesItem`,
    /// comparing the whole stack, the item alone, the damage or every item of the
    /// listed mods as the side's matching modes say. `mod_listed` is whether the
    /// resource's mod id is one the listed items belong to (see
    /// [`Gate::listed_mod_keys`]); only the mod mode reads it.
    fn accepts(&self, resource: &ItemResource, mod_listed: bool) -> bool {
        let listed = if self.modes.mods == FilterMod::IncludeAll {
            mod_listed
        } else {
            let stack = resource.as_stack();
            let nbt = nbt_signature(stack);
            let damage = damage_of(stack);
            self.entries.iter().any(|(key, entry_nbt, entry_damage)| {
                if *key != resource.item() {
                    return false;
                }
                if self.modes.similar == FilterSimilar::Include {
                    return true;
                }
                (self.modes.nbt == FilterNbt::Ignore || *entry_nbt == nbt)
                    && (self.modes.damage == FilterDamage::Ignore || *entry_damage == damage)
            })
        };
        listed == self.whitelist
    }

    /// Whether `resource`'s mod id is one the listed items belong to; only the
    /// include-all-of-mod mode asks.
    fn lists_mod(&self, host: &dyn Host, resource: &ItemResource) -> bool {
        self.modes.mods == FilterMod::IncludeAll
            && self.mods.contains(mod_id(&resource.item().id(host)))
    }

    /// The keys of the items `from` holds whose mod id one of the listed items
    /// belongs to, resolved while the host is free to borrow: an item's id is
    /// named by the host, and the filter closure `move_resources` calls may not
    /// borrow the host it moves through. Empty unless the include-all-of-mod mode
    /// applies.
    fn listed_mod_keys(
        &self,
        host: &mut dyn ServerHost,
        from: &Capability<dyn ResourceHandler<ItemResource>>,
    ) -> HashSet<ItemKey> {
        let mut keys = HashSet::new();
        if self.modes.mods != FilterMod::IncludeAll {
            return keys;
        }
        for index in 0..from.size(host) {
            let Some(resource) = from.resource(host, index) else {
                continue;
            };
            if self.lists_mod(&*host, &resource) {
                keys.insert(resource.item());
            }
        }
        keys
    }
}

/// One destination of an extraction: its index in the order, its handler, its filter
/// and how many more items its inventory may take (its max-in-inventory setting).
type Target = (
    usize,
    Capability<dyn ResourceHandler<ItemResource>>,
    Gate,
    u32,
);

/// One attractor target: its side, the destination handler and the side's summed upgrades.
type AttractorTarget = (
    Face,
    Capability<dyn ResourceHandler<ItemResource>>,
    UpgradeTotals,
);

/// One side's filter as a [`Gate`], its entries resolved against the level and
/// compared by `modes`.
fn gate_at(host: &mut dyn ServerHost, filters: &Filters, face: Face, modes: FilterModes) -> Gate {
    let filter = filters.get(face);
    let mut gate = Gate {
        whitelist: filter.mode() == FilterMode::Whitelist,
        modes,
        ..Gate::default()
    };
    for entry in filter.items() {
        let Some(id) = Identifier::parse_namespaced(entry.id()) else {
            continue;
        };
        if let Some(key) = host.item_key(&id) {
            gate.mods.insert(mod_id(entry.id()).to_owned());
            gate.entries
                .push((key, entry.nbt().map(str::to_owned), entry.damage()));
        }
    }
    gate
}

/// One side's matching modes as they actually apply: each saved mode gated by
/// that side's upgrades (upstream `ItemAttachedIo`'s gated getters).
fn filter_modes_with(host: &dyn Host, upgrades: &Upgrades, saved: FilterModes) -> FilterModes {
    let totals = upgrades.totals(|item| upgrade_type(host, item));
    FilterModes {
        nbt: totals.filter_nbt(saved.nbt),
        damage: totals.filter_damage(saved.damage),
        mods: totals.filter_mod(saved.mods),
        similar: totals.filter_similar(saved.similar),
    }
}

/// One side's effective matching modes on the pipe at `pos`, read from its saved
/// compound and its upgrades.
fn modes_at(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, face: Face) -> FilterModes {
    let Some(entity) = pipe_at(host, level, pos, None) else {
        return FilterModes::default();
    };
    let Some(data) = entity.data(host) else {
        return FilterModes::default();
    };
    filter_modes_with(
        &*host,
        &upgrades_at(&data, face),
        filter_modes_at(&data, face),
    )
}

/// The filters that gate transfers: a side's list gates only while an attachment
/// sits on it (upstream's filter IS the attachment, so a detached side keeps its
/// list for the screen but stops filtering).
fn gating_filters(filters: Filters, attachments: &Attachments) -> Filters {
    let mut gating = Filters::new();
    for face in 0..FACE_COUNT {
        if attachments.has(face) {
            gating.set(face, filters.get(face).clone());
        }
    }
    gating
}

/// The gating filter on each side of the pipe at `pos`, read from its container
/// slots and saved modes.
fn filters_at(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) -> Filters {
    let Some(entity) = pipe_at(host, level, pos, None) else {
        return Filters::default();
    };
    let attachments = attachments_at(host, level, pos);
    gating_filters(filters_at_entity(host, entity), &attachments)
}

/// The (pipe, side) pairs of `pipes` whose attachment `pick` names; the ticked
/// pipe's mask is passed in because its entity is out of the world.
fn attachment_sites(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pipes: &[Pos],
    own_pos: Pos,
    own: &Attachments,
    pick: impl Fn(AttachmentKind) -> bool,
) -> BTreeSet<(Pos, Face)> {
    let mut sites = BTreeSet::new();
    for &pipe in pipes {
        let attachments = if pipe == own_pos {
            *own
        } else {
            attachments_at(host, level, pipe)
        };
        for face in 0..FACE_COUNT {
            if let Some(kind) = attachments.kind(face)
                && pick(kind)
            {
                sites.insert((pipe, face));
            }
        }
    }
    sites
}

/// The item a kind is placed with, and the item it drops as.
const fn item_of(kind: AttachmentKind) -> &'static str {
    match kind {
        AttachmentKind::Extractor => EXTRACTOR,
        AttachmentKind::Attractor => ATTRACTOR,
        AttachmentKind::Filter => FILTER,
        AttachmentKind::Inhibitor => INHIBITOR,
    }
}

/// The authoritative level the server ticks now: the one a block entity's tick belongs to (a
/// parked level's block entities are not ticked, and a client of a server ticks no level).
fn in_place_level(host: &mut dyn ServerHost) -> Option<LevelRef> {
    host.levels()
        .list_levels()
        .into_iter()
        .find(|level| level.in_place(host))
}

/// The pipe block entity at `pos`: of `medium`'s kind, or of either kind when `None`.
fn pipe_at(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    medium: Option<Medium>,
) -> Option<BlockEntityRef> {
    let block = level.block(host, pos)?;
    let id = block.id(host);
    let is_pipe = match medium {
        Some(medium) => id == medium.pipe_id(),
        None => id == PIPE || id == FLUID_PIPE,
    };
    is_pipe.then(|| host.block_entity(level, pos)).flatten()
}

/// The attachments the pipe at `pos` carries, read from its saved compound. The pipe being
/// ticked is out of the world, so a tick passes its own mask instead (see `own` in
/// [`pipe_tick`]).
fn attachments_at(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) -> Attachments {
    pipe_at(host, level, pos, None)
        .and_then(|entity| entity.data(host))
        .map(|data| read_attachments(&data))
        .unwrap_or_default()
}

/// The connection blacklist the pipe at `pos` carries, from its saved compound.
fn blacklist_at(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) -> Blacklist {
    pipe_at(host, level, pos, None)
        .and_then(|entity| entity.data(host))
        .map(|data| read_blacklist(&data))
        .unwrap_or_default()
}

/// The redstone modes the pipe at `pos` carries, from its saved compound.
fn redstone_at(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) -> [RedstoneMode; FACE_COUNT] {
    pipe_at(host, level, pos, None)
        .and_then(|entity| entity.data(host))
        .map(|data| saved_redstone(&data))
        .unwrap_or_default()
}

/// The max-in-inventory settings the pipe at `pos` carries, from its saved compound.
fn max_in_inventory_sides(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
) -> [MaxInInventory; FACE_COUNT] {
    pipe_at(host, level, pos, None)
        .and_then(|entity| entity.data(host))
        .map(|data| saved_max_in_inventory(&data))
        .unwrap_or_default()
}

/// What the block beside face `face` of the pipe at `pos` is, given that pipe's attachments and
/// connection blacklist. A side carrying one of the moving attachments does not continue into
/// another pipe (the port's rule for the extractor and attractor; see
/// `Attachments::blocks_pipe_connection`), so it can only be a container or nothing. A filter,
/// an inhibitor or a blacklisted side never continues. A side the wrench blacklisted is neither
/// a pipe continuation nor an inventory endpoint, as upstream's connection masks drop it.
fn neighbour(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
    attachments: &Attachments,
    blacklist: Blacklist,
    medium: Medium,
) -> Neighbour {
    if blacklist.blocked(face) {
        return Neighbour::Nothing;
    }
    let beside = step(pos, face);
    if !attachments.blocks_pipe_connection(face)
        && let Some(block) = level.block(host, beside)
        && block.id(host) == medium.pipe_id()
    {
        return Neighbour::Pipe;
    }
    if has_container(host, level, beside, face, medium) {
        Neighbour::Inventory
    } else {
        Neighbour::Nothing
    }
}

fn neighbours(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    attachments: &Attachments,
    blacklist: Blacklist,
    medium: Medium,
) -> [Neighbour; FACE_COUNT] {
    std::array::from_fn(|face| neighbour(host, level, pos, face, attachments, blacklist, medium))
}

/// Whether the block beside a pipe's face reaches a container of the pipe's medium.
fn has_container(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
    medium: Medium,
) -> bool {
    match medium {
        Medium::Item => container(host, level, pos, face, &ITEMS).is_some(),
        Medium::Fluid => container(host, level, pos, face, &FLUIDS).is_some(),
    }
}

/// A resource handler of the block beside face `face` of a pipe, if that block has one
/// reachable from the touching side: the pin's `ITEMS` capability (NeoForge's
/// `Capabilities.Item.BLOCK`) or `FLUIDS` one (`Capabilities.Fluid.BLOCK`).
fn container<R: 'static>(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
    key: &CapabilityKey<dyn ResourceHandler<R>>,
) -> Option<Capability<dyn ResourceHandler<R>>> {
    // The neighbour is reached through the side facing the pipe.
    let side = Direction::ALL[face].opposite();
    let handler = level.capability(host, key, pos, Some(side))?;
    (handler.size(host) > 0).then_some(handler)
}

/// The number of items a handler holds across all its slots: what a
/// max-in-inventory setting caps.
fn item_total(
    host: &mut dyn ServerHost,
    handler: &Capability<dyn ResourceHandler<ItemResource>>,
) -> u32 {
    let mut total = 0u32;
    for index in 0..handler.size(host) {
        total = total.saturating_add(handler.amount(host, index));
    }
    total
}

/// Give the pipe at `pos` the drawn connection state `bits`, writing only the faces that
/// changed. The state is the block's six boolean properties, so the drawn arms follow it.
fn show_connections(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, bits: u8) {
    for (face, name) in FACE_NAMES.iter().enumerate() {
        let want = if is_connected(bits, face) {
            "true"
        } else {
            "false"
        };
        if level.block_property(host, pos, name).as_deref() == Some(want) {
            continue;
        }
        // `UPDATE_CLIENTS`, as a crop's growth: the clients get the write and neighbours'
        // shapes update, without neighbour updates of their own.
        host.set_block_property_with(pos, name, want, BlockUpdateFlags::CLIENTS.bits());
    }
}

/// Every pipe reachable from `start` through pipe-to-pipe links, at most
/// [`MAX_NETWORK_PIPES`] of them: the same budget the runtime's walk keeps, so a
/// griefed or machine-built pipe line cannot make one operation walk it all. A set
/// answers membership, as the runtime's walk does.
fn network_of(
    host: &mut dyn ServerHost,
    level: LevelRef,
    start: Pos,
    own: &Attachments,
    own_blacklist: Blacklist,
    medium: Medium,
) -> Vec<Pos> {
    let mut found = vec![start];
    let mut seen: BTreeSet<Pos> = BTreeSet::new();
    seen.insert(start);
    let mut next = 0;
    while next < found.len() && found.len() < MAX_NETWORK_PIPES {
        let pos = found[next];
        next += 1;
        let attachments = if pos == start {
            *own
        } else {
            attachments_at(host, level, pos)
        };
        let blacklist = if pos == start {
            own_blacklist
        } else {
            blacklist_at(host, level, pos)
        };
        for face in 0..FACE_COUNT {
            let kind = neighbour(host, level, pos, face, &attachments, blacklist, medium);
            if kind != Neighbour::Pipe {
                continue;
            }
            let beside = step(pos, face);
            if seen.insert(beside) {
                found.push(beside);
                if found.len() == MAX_NETWORK_PIPES {
                    break;
                }
            }
        }
    }
    found.sort_unstable();
    found
}

/// The inventories the network's pipes reach, in pipe then face order. `own` is the ticked
/// pipe's mask, which its out-of-the-world entity cannot be read for. A side whose attachment
/// is an extractor is not an endpoint: its inventory is what that extractor takes from
/// (upstream's `allowsItemConnection`, false for a servo only).
fn endpoints(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pipes: &[Pos],
    own_pos: Pos,
    own: &Attachments,
    own_blacklist: Blacklist,
    medium: Medium,
) -> Vec<Endpoint> {
    let mut endpoints = Vec::new();
    for &pipe in pipes {
        let attachments = if pipe == own_pos {
            *own
        } else {
            attachments_at(host, level, pipe)
        };
        let blacklist = if pipe == own_pos {
            own_blacklist
        } else {
            blacklist_at(host, level, pipe)
        };
        for face in 0..FACE_COUNT {
            if !attachments.accepts_endpoints(face) {
                continue;
            }
            let kind = neighbour(host, level, pipe, face, &attachments, blacklist, medium);
            if kind == Neighbour::Inventory {
                endpoints.push(Endpoint { pipe, face });
            }
        }
    }
    endpoints
}

/// The pipe-to-pipe links of `pipes`, as (pipe, face) pairs the network walk follows.
fn pipe_links(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pipes: &[Pos],
    own_pos: Pos,
    own: &Attachments,
    own_blacklist: Blacklist,
    medium: Medium,
) -> BTreeSet<(Pos, Face)> {
    let mut links = BTreeSet::new();
    for &pipe in pipes {
        let attachments = if pipe == own_pos {
            *own
        } else {
            attachments_at(host, level, pipe)
        };
        let blacklist = if pipe == own_pos {
            own_blacklist
        } else {
            blacklist_at(host, level, pipe)
        };
        for face in 0..FACE_COUNT {
            let kind = neighbour(host, level, pipe, face, &attachments, blacklist, medium);
            if kind == Neighbour::Pipe {
                links.insert((pipe, face));
            }
        }
    }
    links
}

/// The debug tool's lines for the pipe at `pos`: every pipe of its network and
/// every inventory endpoint the network reaches, from the same walk an
/// operation makes. `None` when no pipe of `medium` stands there.
fn debug_lines_at(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    medium: Medium,
) -> Option<Vec<String>> {
    let entity = pipe_at(host, level, pos, Some(medium))?;
    let data = entity.data(host)?;
    let attachments = read_attachments(&data);
    let blacklist = read_blacklist(&data);
    let pipes = network_of(host, level, pos, &attachments, blacklist, medium);
    let ends = endpoints(host, level, &pipes, pos, &attachments, blacklist, medium);
    Some(runtime::debug_readout(medium.title(), pos, &pipes, &ends))
}

/// Pull up to `budget` items out of `from` into a side's stuffed buffer: the part
/// of an operation's batch that left its inventory. Only items `accepts` takes
/// are pulled, so a filter's refusal never empties a source. Each slot is its
/// own transaction, so a refused take changes nothing.
fn extract_into_stuffed(
    host: &mut dyn ServerHost,
    from: &Capability<dyn ResourceHandler<ItemResource>>,
    accepts: impl Fn(&ItemResource, &dyn Host) -> bool,
    stuffed: &mut Stuffed,
    budget: u32,
) -> u32 {
    let mut took_total = 0u32;
    for index in 0..from.size(host) {
        if took_total >= budget {
            break;
        }
        let Some(resource) = from.resource(host, index) else {
            continue;
        };
        if !accepts(&resource, &*host) {
            continue;
        }
        // The stuffed buffer keys by item id, so a component-bearing stack would
        // lose its components on the retry: it stays in its source and is tried
        // again next operation (a recorded deviation from upstream's variant map).
        if resource.as_stack().components().is_some() {
            continue;
        }
        let id = resource.item().id(&*host);
        let want = budget - took_total;
        let took = host
            .transaction(|host, tx| Ok::<u32, ()>(from.extract(host, tx, index, &resource, want)))
            .unwrap_or(0)
            .min(want);
        if took > 0 {
            stuffed.merge(&id, took);
            took_total += took;
        }
    }
    took_total
}

/// Push a side's stuffed items into its operation's targets, in their order and
/// under the same filters and caps as a fresh insertion: upstream's stuffed retry
/// (`moveStuffedToStorage`). Each target's allowance shrinks as it takes, and the
/// buffer keeps whatever no target took. Returns how much moved and how many
/// targets were tried.
fn flush_stuffed(
    host: &mut dyn ServerHost,
    stuffed: &mut Stuffed,
    targets: &[Target],
    budget: u32,
) -> (u32, usize) {
    let mut allowance: Vec<u32> = targets.iter().map(|target| target.3).collect();
    let mut moved = 0u32;
    let mut tried = 0usize;
    for (id, amount) in stuffed.entries().to_vec() {
        let Some(key) = Identifier::parse_namespaced(&id).and_then(|id| host.item_key(&id)) else {
            continue;
        };
        let resource = ItemResource::of(&ItemStack::of(key));
        let mut left = amount;
        for (index, (_, to, gate, _)) in targets.iter().enumerate() {
            if left == 0 || moved >= budget {
                break;
            }
            tried += 1;
            if !gate.accepts(&resource, gate.lists_mod(&*host, &resource)) {
                continue;
            }
            let want = left.min(allowance[index]).min(budget - moved);
            if want == 0 {
                continue;
            }
            let took = host
                .transaction(|host, tx| Ok::<u32, ()>(to.insert_any(host, tx, &resource, want)))
                .unwrap_or(0)
                .min(want);
            if took > 0 {
                stuffed.take(&id, took);
                allowance[index] -= took;
                left -= took;
                moved += took;
            }
        }
    }
    (moved, tried)
}

/// Run the extraction operations of the pipe at `pos` for this tick: each attached side that
/// reaches an inventory moves up to its side's saved max-items setting (the default is
/// [`ITEMS_PER_OPERATION`]) into the network's other endpoints, in its side's saved routing
/// order (nearest first by default), one destination after another until the batch is spent.
/// A destination carrying a filter takes only what it lists, and one carrying an inhibitor is
/// tried after every plain one (upstream's endpoint filter and path weighting). An extractor
/// whose saved redstone mode disagrees with the pipe's signal does nothing, as upstream's
/// `tickAttachments` skips it; a destination whose attachment is disabled by its own mode is
/// skipped too (upstream's travel-end check). The round-robin cursor of a side advances by the
/// paths it walked, as upstream's `incrementRoundRobin` does.
#[expect(
    clippy::too_many_arguments,
    reason = "one pipe's extraction: its place and saved compound, what it carries, the network's filters, its redstone, max-items and max-in-inventory settings"
)]
fn run_extractors(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    nbt: &mut Compound,
    own: &Attachments,
    own_blacklist: Blacklist,
    own_filters: &Filters,
    own_redstone: &[RedstoneMode; FACE_COUNT],
    own_max: &[MaxItems; FACE_COUNT],
    own_max_inv: &[MaxInInventory; FACE_COUNT],
    own_upgrades: &[Upgrades; FACE_COUNT],
    powered: bool,
) {
    if (0..FACE_COUNT).all(|face| own.kind(face) != Some(AttachmentKind::Extractor)) {
        return;
    }
    let Some(game_time) = level.game_time(host) else {
        return;
    };
    let game_time = game_time.max(0) as u64;
    // The extracting sides first: a pipe whose attachments all face air or another pipe has
    // no source, so it never builds the network at all (six neighbour reads instead of a walk).
    let mut sources: Vec<Face> = Vec::new();
    for (face, redstone) in own_redstone.iter().enumerate() {
        if own.kind(face) != Some(AttachmentKind::Extractor) {
            continue;
        }
        if !redstone.allows(powered) {
            continue;
        }
        let kind = neighbour(host, level, pos, face, own, own_blacklist, Medium::Item);
        if kind == Neighbour::Inventory {
            sources.push(face);
        }
    }
    // The side's own upgrades set its cadence and its batch: a repeater halves the
    // 40-tick delay, a hopper adds five items (upstream `UpgradeContainer`). A side
    // that is not due is dropped before the network walk, as the old global check
    // returned here.
    let mut due: Vec<(Face, UpgradeTotals)> = Vec::new();
    for face in sources {
        let totals = upgrade_totals(host, &own_upgrades[face]);
        if is_operation_tick_with(game_time, phase_of(pos), totals.operation_tick_delay()) {
            due.push((face, totals));
        }
    }
    if due.is_empty() {
        return;
    }
    let pipes = network_of(host, level, pos, own, own_blacklist, Medium::Item);
    let endpoints = endpoints(host, level, &pipes, pos, own, own_blacklist, Medium::Item);
    // `reachable` takes a read-only predicate, so the links are worked out first: the
    // neighbour read needs the host mutably.
    let links = pipe_links(host, level, &pipes, pos, own, own_blacklist, Medium::Item);
    let reach = reachable(&pipes, pos, |pipe, face| links.contains(&(pipe, face)));
    // The inhibitor sides are worked out first, as `pipe_links` is: `demote`'s
    // predicate is read-only.
    let inhibitor_sites = attachment_sites(host, level, &pipes, pos, own, |kind| {
        kind == AttachmentKind::Inhibitor
    });
    for (face, totals) in due {
        let source = Endpoint { pipe: pos, face };
        // The side's saved routing mode reorders the nearest-first list (upstream
        // `rearrangePaths`); the round-robin cursor is read, and advanced by the
        // paths this operation walks. Both saved settings are answered only while
        // the side's upgrades allow the advanced behaviour (upstream's getters).
        let mode = totals.routing(routing_mode_at(nbt, face));
        let oversending = totals.oversending(oversending_at(nbt, face));
        let saved_cursor = round_robin_at(nbt, face);
        let order = route_order(
            demote(
                destination_order(&reach, &endpoints, source),
                &endpoints,
                |pipe, site| inhibitor_sites.contains(&(pipe, site)),
            ),
            mode,
            saved_cursor,
            route_seed(game_time, pos, face),
        );
        // The stuffed buffer of this side: what an operation pulled out but could
        // not insert yet. It is retried before anything new is taken (upstream's
        // `tickExtractor` branch), and a batch the network refuses whole is kept
        // here instead of staying in the source.
        let mut stuffed = read_stuffed(nbt, face);
        let mut moved = 0u32;
        let mut tried = 0usize;
        if !order.is_empty() {
            let mut targets: Vec<Target> = Vec::new();
            for &index in &order {
                let endpoint = endpoints[index];
                // The destination attachment's own redstone mode gates the insertion, as
                // upstream's travel-end check does; a side with no attachment is open.
                let (endpoint_attachments, endpoint_redstone, endpoint_max_inv) =
                    if endpoint.pipe == pos {
                        (*own, *own_redstone, *own_max_inv)
                    } else {
                        (
                            attachments_at(host, level, endpoint.pipe),
                            redstone_at(host, level, endpoint.pipe),
                            max_in_inventory_sides(host, level, endpoint.pipe),
                        )
                    };
                if !runtime::destination_allows(
                    endpoint_attachments.has(endpoint.face),
                    endpoint_redstone[endpoint.face],
                    powered,
                ) {
                    continue;
                }
                let Some(to) = container(
                    host,
                    level,
                    step(endpoint.pipe, endpoint.face),
                    endpoint.face,
                    &ITEMS,
                ) else {
                    continue;
                };
                let gate = if endpoint.pipe == pos {
                    let modes = filter_modes_with(
                        &*host,
                        &own_upgrades[endpoint.face],
                        filter_modes_at(nbt, endpoint.face),
                    );
                    gate_at(host, own_filters, endpoint.face, modes)
                } else {
                    let filters = filters_at(host, level, endpoint.pipe);
                    let modes = modes_at(host, level, endpoint.pipe, endpoint.face);
                    gate_at(host, &filters, endpoint.face, modes)
                };
                // The max-in-inventory setting of the side the batch enters caps the
                // total its inventory may hold, across all slots.
                let allowance = endpoint_max_inv[endpoint.face].allowance(item_total(host, &to));
                targets.push((index, to, gate, allowance));
            }
            let budget = own_max[face].budget(totals.items_per_operation());
            if !targets.is_empty() {
                // Upstream's oversending: take the operation's whole batch out
                // of the source first, so what the destinations refuse waits in
                // the buffer instead of staying in the source.
                if stuffed.is_empty()
                    && oversending == Oversending::Allow
                    && let Some(from) = container(host, level, step(pos, face), face, &ITEMS)
                {
                    let accepts = |item: &ItemResource, host: &dyn Host| {
                        targets.iter().any(|(_, _, gate, allowance)| {
                            *allowance > 0 && gate.accepts(item, gate.lists_mod(host, item))
                        })
                    };
                    extract_into_stuffed(host, &from, accepts, &mut stuffed, budget);
                }
                if stuffed.is_empty()
                    && let Some(from) = container(host, level, step(pos, face), face, &ITEMS)
                {
                    let mut walked = 0usize;
                    moved = spend_budget(budget, &order, |index, remaining| {
                        walked += 1;
                        let found = targets.iter().find(|(target, ..)| *target == index);
                        let Some(target) = found else {
                            return 0;
                        };
                        let (_, to, gate, allowance) = target;
                        let limit = remaining.min(*allowance);
                        if limit == 0 {
                            return 0;
                        }
                        // The mod mode compares an item's id, which only the host names and the
                        // closure may not borrow: the source's matching keys are resolved first.
                        let mod_keys = gate.listed_mod_keys(&mut *host, &from);
                        let accepts = |item: &ItemResource| {
                            gate.accepts(item, mod_keys.contains(&item.item()))
                        };
                        host.transaction(|host, tx| {
                            move_resources(host, &from, to, accepts, limit, tx)
                        })
                        .unwrap_or(0)
                    });
                    tried += walked;
                    if moved == 0 {
                        // The whole batch was refused: keep it in the buffer
                        // when a destination would take the item by its
                        // filter and has room under its own cap. A filter or
                        // cap refusal leaves it in the source, as before.
                        let accepts = |item: &ItemResource, host: &dyn Host| {
                            let mut open = false;
                            for (_, _, gate, allowance) in &targets {
                                open |= *allowance > 0
                                    && gate.accepts(item, gate.lists_mod(host, item));
                            }
                            open
                        };
                        extract_into_stuffed(host, &from, accepts, &mut stuffed, budget);
                    }
                }
                if !stuffed.is_empty() {
                    let (flushed, attempts) = flush_stuffed(host, &mut stuffed, &targets, budget);
                    moved += flushed;
                    tried += attempts;
                }
            }
        }
        write_stuffed(nbt, face, &stuffed);
        // The cursor advances by the paths walked, and only if something moved
        // (upstream increments after a successful extraction).
        if moved > 0 {
            let cursor = advance_cursor(mode, saved_cursor, tried);
            if cursor != saved_cursor {
                put_round_robin(nbt, face, cursor);
            }
        }
    }
}

/// Run the attractor operations of the pipe at `pos` for this tick: each attractor side that
/// faces an inventory pulls up to its side's saved max-items setting (the default is
/// [`ITEMS_PER_OPERATION`]) out of the network's other inventories, in its side's saved routing
/// order (nearest first by default), one source after another until the batch is spent
/// (upstream's `ItemHost.tickAttractor`, the reverse of the extractor). An attractor whose
/// saved redstone mode disagrees with the pipe's signal does nothing.
#[expect(
    clippy::too_many_arguments,
    reason = "one pipe's attraction: its place and saved compound, what it carries, the network's filters, its redstone, max-items and max-in-inventory settings"
)]
fn run_attractors(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    nbt: &mut Compound,
    own: &Attachments,
    own_blacklist: Blacklist,
    own_filters: &Filters,
    own_redstone: &[RedstoneMode; FACE_COUNT],
    own_max: &[MaxItems; FACE_COUNT],
    own_max_inv: &[MaxInInventory; FACE_COUNT],
    own_upgrades: &[Upgrades; FACE_COUNT],
    powered: bool,
) {
    if (0..FACE_COUNT).all(|face| own.kind(face) != Some(AttachmentKind::Attractor)) {
        return;
    }
    let Some(game_time) = level.game_time(host) else {
        return;
    };
    let game_time = game_time.max(0) as u64;
    // Only an attractor whose side reaches an inventory and is due has anywhere to
    // put its batch; the walk below is skipped when none is.
    let mut targets: Vec<AttractorTarget> = Vec::new();
    for (face, redstone) in own_redstone.iter().enumerate() {
        if own.kind(face) != Some(AttachmentKind::Attractor) {
            continue;
        }
        if !redstone.allows(powered) {
            continue;
        }
        let kind = neighbour(host, level, pos, face, own, own_blacklist, Medium::Item);
        if kind != Neighbour::Inventory {
            continue;
        }
        // The side's own upgrades set its cadence and its batch, as the extractor's do.
        let totals = upgrade_totals(host, &own_upgrades[face]);
        if !is_operation_tick_with(game_time, phase_of(pos), totals.operation_tick_delay()) {
            continue;
        }
        if let Some(to) = container(host, level, step(pos, face), face, &ITEMS) {
            targets.push((face, to, totals));
        }
    }
    if targets.is_empty() {
        return;
    }
    let pipes = network_of(host, level, pos, own, own_blacklist, Medium::Item);
    let endpoints = endpoints(host, level, &pipes, pos, own, own_blacklist, Medium::Item);
    let links = pipe_links(host, level, &pipes, pos, own, own_blacklist, Medium::Item);
    let reach = reachable(&pipes, pos, |pipe, face| links.contains(&(pipe, face)));
    // Which endpoint sides carry an attractor of their own: the predicate `attractor_sources`
    // takes is read-only, so the masks are worked out first, as `pipe_links` does. The
    // inhibitor sites demote their endpoints the same way.
    let attractor_sites = attachment_sites(host, level, &pipes, pos, own, |kind| {
        kind == AttachmentKind::Attractor
    });
    let inhibitor_sites = attachment_sites(host, level, &pipes, pos, own, |kind| {
        kind == AttachmentKind::Inhibitor
    });
    for (face, to, totals) in targets {
        let source = Endpoint { pipe: pos, face };
        // The attractor's side orders the sources it pulls from, as the
        // extractor's orders its destinations (upstream `rearrangePaths` in
        // `tickAttractor`); the round-robin cursor advances by the paths walked.
        // Both saved settings are gated by the advanced behaviour, as upstream's
        // getters are.
        let mode = totals.routing(routing_mode_at(nbt, face));
        let oversending = totals.oversending(oversending_at(nbt, face));
        let saved_cursor = round_robin_at(nbt, face);
        let order = route_order(
            demote(
                attractor_sources(&reach, &endpoints, source, |pipe, site| {
                    attractor_sites.contains(&(pipe, site))
                }),
                &endpoints,
                |pipe, site| inhibitor_sites.contains(&(pipe, site)),
            ),
            mode,
            saved_cursor,
            route_seed(game_time, pos, face),
        );
        let budget = own_max[face].budget(totals.items_per_operation());
        // The attractor's own side is the inventory it fills: its max-in-inventory
        // setting caps that inventory's total, across all slots.
        let allowance = own_max_inv[face].allowance(item_total(host, &to));
        // What the attractor pulled out of the network but could not insert yet,
        // retried before anything new is pulled (upstream's `tickAttractor` branch).
        let mut stuffed = read_stuffed(nbt, face);
        let mut moved = 0u32;
        let mut tried = 0usize;
        if stuffed.is_empty() {
            // With oversending the whole batch may leave the network and wait in
            // the buffer for room; without it only what the inventory takes.
            let pull_budget = match oversending {
                Oversending::Allow => budget,
                Oversending::Prevent => budget.min(allowance),
            };
            let mut pulled = 0u32;
            for &index in &order {
                if pulled >= pull_budget {
                    break;
                }
                tried += 1;
                let endpoint = endpoints[index];
                let Some(from) = container(
                    host,
                    level,
                    step(endpoint.pipe, endpoint.face),
                    endpoint.face,
                    &ITEMS,
                ) else {
                    continue;
                };
                // The source side's filter gates what the attractor pulls, as upstream's
                // `endpointFilter` does; it is resolved before the transaction, whose
                // closure may not read the host.
                let gate = if endpoint.pipe == pos {
                    let modes = filter_modes_with(
                        &*host,
                        &own_upgrades[endpoint.face],
                        filter_modes_at(nbt, endpoint.face),
                    );
                    gate_at(host, own_filters, endpoint.face, modes)
                } else {
                    let filters = filters_at(host, level, endpoint.pipe);
                    let modes = modes_at(host, level, endpoint.pipe, endpoint.face);
                    gate_at(host, &filters, endpoint.face, modes)
                };
                let accepts = |item: &ItemResource, host: &dyn Host| {
                    gate.accepts(item, gate.lists_mod(host, item))
                };
                pulled +=
                    extract_into_stuffed(host, &from, accepts, &mut stuffed, pull_budget - pulled);
            }
        }
        if !stuffed.is_empty() && allowance > 0 {
            let retry: [Target; 1] = [(0, to, Gate::default(), allowance)];
            let (flushed, attempts) = flush_stuffed(host, &mut stuffed, &retry, budget);
            moved += flushed;
            tried += attempts;
        }
        write_stuffed(nbt, face, &stuffed);
        // The cursor advances by the paths walked, and only if something moved
        // (upstream increments when the transfer took less than its maximum).
        if moved > 0 {
            let cursor = advance_cursor(mode, saved_cursor, tried);
            if cursor != saved_cursor {
                put_round_robin(nbt, face, cursor);
            }
        }
    }
}

/// One server tick of a pipe: recompute its six connections, then let each attachment move
/// its batch — the item pipe's extractors out of their sides and attractors into theirs every
/// forty ticks; the fluid pipe's into and out of its own saved tank every tick.
fn pipe_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>, medium: Medium) {
    let Some(level) = in_place_level(host) else {
        return;
    };
    let pos = event.pos;
    // One deref of the view, so the two fields borrow separately.
    let fields = &mut *event.entity;
    // The screen's container slots come from the block's declaration, but a
    // block entity the world made starts with none: grow them to the rows (the
    // game's own open path does the same for content mods' blocks), or the menu
    // would open with no container slots and its clicks would land in the
    // player's inventory.
    grow_screen_items(&mut fields.items);
    migrate_filters(host, &mut fields.nbt, &mut fields.items);
    migrate_upgrades(host, &mut fields.nbt, &mut fields.items);
    // The upgrade slots are the screen's storage; the saved lists are their
    // mirror, kept for the readout and the commands.
    let own_upgrades = upgrades_from_items(&fields.items, &*host);
    for (face, upgrades) in own_upgrades.iter().enumerate() {
        if upgrades_at(&fields.nbt, face) != *upgrades {
            write_upgrades(&mut fields.nbt, face, upgrades);
        }
    }
    let totals: [UpgradeTotals; FACE_COUNT] =
        std::array::from_fn(|face| own_upgrades[face].totals(|item| upgrade_type(&*host, item)));
    let sizes: [usize; FACE_COUNT] = std::array::from_fn(|face| totals[face].filter_size());
    let own = read_attachments(&event.entity.nbt);
    let own_filters = gating_filters(
        filters_from_items(
            host,
            &event.entity.items,
            saved_modes(&event.entity.nbt),
            sizes,
        ),
        &own,
    );
    let own_redstone = saved_redstone(&event.entity.nbt);
    let own_max = saved_max_items(&event.entity.nbt);
    let own_max_inv = saved_max_in_inventory(&event.entity.nbt);
    // The redstone signal reaching the pipe, read once for every attachment on it
    // (upstream reads it per attachment; the pipe's position is the same).
    let powered = level.has_neighbor_signal(&*host, pos);
    // The screen's data slots: the six sides' filter modes (1 whitelist, 0 blacklist),
    // their redstone modes (0 ignored, 1 high, 2 low), their filter sizes, their
    // oversending settings (1 allow), their advanced flags (1 on), their NBT
    // matching modes (1 ignore), their damage matching modes (1 ignore), their
    // mod matching modes (1 include all of the listed mods) and their similar
    // matching modes (1 include every stack of the listed items).
    let mut data: Vec<i32> = saved_modes(&event.entity.nbt)
        .iter()
        .map(|mode| i32::from(*mode == FilterMode::Whitelist))
        .collect();
    for mode in own_redstone {
        data.push(match mode {
            RedstoneMode::Ignored => 0,
            RedstoneMode::High => 1,
            RedstoneMode::Low => 2,
        });
    }
    for size in sizes {
        data.push(size as i32);
    }
    for (face, totals) in totals.iter().enumerate() {
        data.push(i32::from(
            totals.oversending(oversending_at(&event.entity.nbt, face)) == Oversending::Allow,
        ));
    }
    for totals in totals {
        data.push(i32::from(totals.advanced_behavior()));
    }
    for (face, totals) in totals.iter().enumerate() {
        data.push(i32::from(
            totals.filter_nbt(filter_nbt_at(&event.entity.nbt, face)) == FilterNbt::Ignore,
        ));
    }
    for (face, totals) in totals.iter().enumerate() {
        data.push(i32::from(
            totals.filter_damage(filter_damage_at(&event.entity.nbt, face)) == FilterDamage::Ignore,
        ));
    }
    for (face, totals) in totals.iter().enumerate() {
        data.push(i32::from(
            totals.filter_mod(filter_mod_at(&event.entity.nbt, face)) == FilterMod::IncludeAll,
        ));
    }
    for (face, totals) in totals.iter().enumerate() {
        data.push(i32::from(
            totals.filter_similar(filter_similar_at(&event.entity.nbt, face))
                == FilterSimilar::Include,
        ));
    }
    if event.entity.data != data {
        event.entity.data = data;
    }
    let mut own_blacklist = read_blacklist(&event.entity.nbt);
    let saved_blacklist = own_blacklist;
    // A neighbour pipe that blacklisted its facing side blocks ours too: upstream's
    // PipeItem.placeBlock copies the bit when a pipe is placed; here the pipe reconciles in its
    // tick, so it also survives a save. A wrench clears both sides at once, so this never
    // re-blocks a connection the player re-enabled.
    for face in 0..FACE_COUNT {
        let beside = step(pos, face);
        if pipe_at(host, level, beside, None).is_none() {
            continue;
        }
        if blacklist_at(host, level, beside).blocked(opposite(face)) {
            own_blacklist.block(face);
        }
    }
    if own_blacklist != saved_blacklist {
        write_blacklist(&mut event.entity.nbt, own_blacklist);
    }
    let bits = connection_bits(neighbours(host, level, pos, &own, own_blacklist, medium));
    show_connections(host, level, pos, bits);
    // The transfer reads the saved mask, so the tick's nbt snapshot is taken before any
    // property write: the attachment masks themselves are not changed by a tick.
    match medium {
        Medium::Item => {
            run_extractors(
                host,
                level,
                pos,
                &mut event.entity.nbt,
                &own,
                own_blacklist,
                &own_filters,
                &own_redstone,
                &own_max,
                &own_max_inv,
                &own_upgrades,
                powered,
            );
            run_attractors(
                host,
                level,
                pos,
                &mut event.entity.nbt,
                &own,
                own_blacklist,
                &own_filters,
                &own_redstone,
                &own_max,
                &own_max_inv,
                &own_upgrades,
                powered,
            );
        }
        Medium::Fluid => {
            let mut tank = read_tank(&event.entity.nbt);
            let mut extract_credit = credit(&event.entity.nbt, "extract_credit");
            let mut attract_credit = credit(&event.entity.nbt, "attract_credit");
            run_fluid_attachments(
                host,
                level,
                pos,
                &own,
                own_blacklist,
                &mut tank,
                &mut extract_credit,
                &mut attract_credit,
                &own_redstone,
                &own_upgrades,
                powered,
            );
            write_tank(&mut event.entity.nbt, &tank, extract_credit, attract_credit);
        }
    }
}

/// The pipe's saved fluid: one variant and an amount, clamped to the capacity.
fn read_tank(nbt: &Compound) -> Tank {
    let fluid = match tag(nbt, "fluid") {
        Some(Tag::String(id)) => {
            let id = id.to_string_lossy();
            (!id.is_empty()).then_some(id)
        }
        _ => None,
    };
    let amount = int(nbt, "amount").unwrap_or(0).max(0) as u32;
    Tank::from_saved(fluid, amount)
}

/// Write the pipe's fluid and its banked transfer allowances back into its saved compound.
fn write_tank(nbt: &mut Compound, tank: &Tank, extract_credit: u32, attract_credit: u32) {
    match tank.fluid() {
        Some(fluid) => put(nbt, "fluid", Tag::String(fluid.into())),
        None => drop_tag(nbt, "fluid"),
    }
    put(nbt, "amount", Tag::Int(tank.amount() as i32));
    put(nbt, "extract_credit", Tag::Int(extract_credit as i32));
    put(nbt, "attract_credit", Tag::Int(attract_credit as i32));
}

/// One side's banked transfer allowance, from the pipe's saved compound.
fn credit(nbt: &Compound, name: &str) -> u32 {
    int(nbt, name).unwrap_or(0).max(0) as u32
}

/// The saved id of a fluid identity: its canonical id, or an unresolved name verbatim.
fn fluid_id(host: &mut dyn ServerHost, fluid: FluidIdentity) -> String {
    match fluid {
        FluidIdentity::Resolved(key) => key.id(host),
        FluidIdentity::Unresolved(handle) => host.unresolved_fluid_id(handle),
        _ => String::new(),
    }
}

/// Move what the banked credit, the source and the tank's room allow out of `from` into
/// `tank`, one tank index at a time. Each take is its own transaction, so a refused move
/// leaves the source as it was.
fn pull_fluid(
    host: &mut dyn ServerHost,
    from: &Capability<dyn ResourceHandler<FluidResource>>,
    tank: &mut Tank,
    credit: &mut u32,
) {
    for index in 0..from.size(host) {
        let Some(resource) = from.resource(host, index) else {
            continue;
        };
        let id = fluid_id(host, *resource.fluid());
        if id.is_empty() {
            continue;
        }
        let want = affordable(*credit, from.amount(host, index), tank.free());
        if want == 0 {
            continue;
        }
        let took = host
            .transaction(|host, tx| Ok::<u32, ()>(from.extract(host, tx, index, &resource, want)))
            .unwrap_or(0);
        if took == 0 {
            continue;
        }
        tank.insert(&id, took);
        *credit -= took;
    }
}

/// Push `tank`'s fluid into the network's endpoint tanks, attractor sides first (upstream
/// fills attractors before the other endpoints), nearest first inside each group, until the
/// tank is empty or every endpoint refused.
fn distribute_fluid(
    host: &mut dyn ServerHost,
    level: LevelRef,
    endpoints: &[Endpoint],
    reach: &Reach,
    attractor_sites: &BTreeSet<(Pos, Face)>,
    tank: &mut Tank,
) {
    let Some(fluid) = tank.fluid().map(str::to_owned) else {
        return;
    };
    let Some(key) = host.fluid_key(&fluid) else {
        return;
    };
    let resource = FluidResource::of(&FluidStack::new(key, 1));
    let order = fluid_distribution_order(reach, endpoints, |pipe, face| {
        attractor_sites.contains(&(pipe, face))
    });
    for index in order {
        if tank.is_empty() {
            break;
        }
        let endpoint = endpoints[index];
        let Some(to) = container(
            host,
            level,
            step(endpoint.pipe, endpoint.face),
            endpoint.face,
            &FLUIDS,
        ) else {
            continue;
        };
        let want = tank.amount();
        let took = host
            .transaction(|host, tx| Ok::<u32, ()>(to.insert_any(host, tx, &resource, want)))
            .unwrap_or(0);
        tank.extract(took);
    }
}

/// Run the fluid operations of the pipe at `pos` for this tick: fill the pipe's tank from its
/// extractor sides and from the network for its attractors, then push the tank back out to
/// the network's tanks (upstream `FluidCache.doTick`, with the pipe's own tank as the share of
/// the combined network storage this pipe carries).
#[expect(
    clippy::too_many_arguments,
    reason = "one pipe's tick: its place, what it carries, its tank, two allowances and its redstone"
)]
fn run_fluid_attachments(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    own: &Attachments,
    own_blacklist: Blacklist,
    tank: &mut Tank,
    extract_credit: &mut u32,
    attract_credit: &mut u32,
    own_redstone: &[RedstoneMode; FACE_COUNT],
    own_upgrades: &[Upgrades; FACE_COUNT],
    powered: bool,
) {
    if own.is_empty() {
        return;
    }
    let pipes = network_of(host, level, pos, own, own_blacklist, Medium::Fluid);
    let endpoints = endpoints(host, level, &pipes, pos, own, own_blacklist, Medium::Fluid);
    let links = pipe_links(host, level, &pipes, pos, own, own_blacklist, Medium::Fluid);
    let reach = reachable(&pipes, pos, |pipe, face| links.contains(&(pipe, face)));
    // Which endpoint sides carry an attractor of their own: the predicate is read-only.
    let mut attractor_sites: BTreeSet<(Pos, Face)> = BTreeSet::new();
    for &pipe in &pipes {
        let attachments = if pipe == pos {
            *own
        } else {
            attachments_at(host, level, pipe)
        };
        for face in 0..FACE_COUNT {
            if attachments.kind(face) == Some(AttachmentKind::Attractor) {
                attractor_sites.insert((pipe, face));
            }
        }
    }
    for (face, redstone) in own_redstone.iter().enumerate() {
        if own.kind(face) != Some(AttachmentKind::Extractor) {
            continue;
        }
        if !redstone.allows(powered) {
            continue;
        }
        // The side's upgrades set its fluid rate (upstream `getFluidMaxIo`).
        let rate = upgrade_totals(host, &own_upgrades[face]).fluid_per_tick();
        *extract_credit = grant_credit_with(*extract_credit, rate);
        let Some(from) = container(host, level, step(pos, face), face, &FLUIDS) else {
            continue;
        };
        pull_fluid(host, &from, tank, extract_credit);
    }
    for (face, redstone) in own_redstone.iter().enumerate() {
        if own.kind(face) != Some(AttachmentKind::Attractor) {
            continue;
        }
        if !redstone.allows(powered) {
            continue;
        }
        let rate = upgrade_totals(host, &own_upgrades[face]).fluid_per_tick();
        *attract_credit = grant_credit_with(*attract_credit, rate);
        let source = Endpoint { pipe: pos, face };
        let order = attractor_sources(&reach, &endpoints, source, |pipe, site| {
            attractor_sites.contains(&(pipe, site))
        });
        for index in order {
            if *attract_credit == 0 {
                break;
            }
            let endpoint = endpoints[index];
            let Some(from) = container(
                host,
                level,
                step(endpoint.pipe, endpoint.face),
                endpoint.face,
                &FLUIDS,
            ) else {
                continue;
            };
            pull_fluid(host, &from, tank, attract_credit);
        }
    }
    distribute_fluid(host, level, &endpoints, &reach, &attractor_sites, tank);
}

// ---------------------------------------------------------------------------
// The energy cables: one buffer per cable, one network per tier, machines at the sides
// ---------------------------------------------------------------------------

/// The tier a block id names, if it is one of the five cables.
fn cable_tier(id: &str) -> Option<CableTier> {
    CABLES
        .iter()
        .find(|(name, _)| *name == id)
        .map(|(_, tier)| *tier)
}

/// The energy handler of the block beside face `face` of `pos`, reached from the touching
/// side (the pin's `horizon:energy`, NeoForge's `Capabilities.Energy.BLOCK`).
fn energy_at(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
) -> Option<Capability<dyn EnergyHandler>> {
    let side = Direction::ALL[face].opposite();
    level.capability(host, &ENERGY, pos, Some(side))
}

/// What one side of an energy cable reaches: another cable of the same tier continues the
/// network, a block with an energy handler is a machine, anything else is not connected.
fn cable_neighbour(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
    tier: CableTier,
) -> Neighbour {
    let beside = step(pos, face);
    if let Some(block) = level.block(host, beside)
        && cable_tier(&block.id(host)) == Some(tier)
    {
        return Neighbour::Pipe;
    }
    if energy_at(host, level, beside, face).is_some() {
        Neighbour::Inventory
    } else {
        Neighbour::Nothing
    }
}

/// Every cable of `tier` reachable from `start` through same-tier links, at most
/// [`MAX_NETWORK_PIPES`] of them (the same walk and budget as the item and fluid pipes).
fn cable_network(
    host: &mut dyn ServerHost,
    level: LevelRef,
    start: Pos,
    tier: CableTier,
) -> Vec<Pos> {
    let mut found = vec![start];
    let mut seen: BTreeSet<Pos> = BTreeSet::new();
    seen.insert(start);
    let mut next = 0;
    while next < found.len() && found.len() < MAX_NETWORK_PIPES {
        let pos = found[next];
        next += 1;
        for face in 0..FACE_COUNT {
            if cable_neighbour(host, level, pos, face, tier) != Neighbour::Pipe {
                continue;
            }
            let beside = step(pos, face);
            if seen.insert(beside) {
                found.push(beside);
                if found.len() == MAX_NETWORK_PIPES {
                    break;
                }
            }
        }
    }
    found.sort_unstable();
    found
}

/// The energy a cable saves in its block entity's compound (`energy`, the key the pin's
/// default energy buffer reads).
fn cable_energy(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) -> u32 {
    host.block_entity(level, pos)
        .and_then(|entity| entity.data(host))
        .map(|data| int(&data, "energy").unwrap_or(0).max(0) as u32)
        .unwrap_or(0)
}

/// Write a cable's saved energy (the network's share of it).
fn write_cable_energy(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, energy: u32) -> bool {
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let Some(mut data) = entity.data(host) else {
        return false;
    };
    put(&mut data, "energy", Tag::Int(energy as i32));
    entity.replace_data(host, data).is_ok()
}

/// The machine sides of a cable network: every face of a network cable that reaches an
/// energy handler which is not a same-tier cable, in network then face order.
fn cable_endpoints(
    host: &mut dyn ServerHost,
    level: LevelRef,
    network: &[Pos],
    tier: CableTier,
) -> Vec<Capability<dyn EnergyHandler>> {
    let mut endpoints = Vec::new();
    for &pipe in network {
        for face in 0..FACE_COUNT {
            if cable_neighbour(host, level, pipe, face, tier) != Neighbour::Inventory {
                continue;
            }
            if let Some(handler) = energy_at(host, level, step(pipe, face), face) {
                endpoints.push(handler);
            }
        }
    }
    endpoints
}

/// Run the energy network the cable at `pos` belongs to, once per tick: the network's
/// lowest cable does the work for all of them (upstream's `EnergyCache` is one storage per
/// network). It first pulls from the machine sides into the network while it has room, then
/// pushes the network's energy back into them, then separates what is left across the
/// cables by capacity (upstream `EnergyCache.doTick` with `doSeparate`).
fn run_energy(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    tier: CableTier,
    nbt: &mut Compound,
) {
    let network = cable_network(host, level, pos, tier);
    if network.first() != Some(&pos) {
        return;
    }
    let capacity = tier.capacity();
    let total_capacity = capacity.saturating_mul(network.len() as u32);
    let saved: Vec<u32> = network
        .iter()
        .map(|&pipe| {
            if pipe == pos {
                clamp_energy(int(nbt, "energy").unwrap_or(0), capacity)
            } else {
                cable_energy(host, level, pipe).min(capacity)
            }
        })
        .collect();
    let mut stored: u32 = saved.iter().sum();
    let endpoints = cable_endpoints(host, level, &network, tier);
    for endpoint in &endpoints {
        let room = total_capacity.saturating_sub(stored);
        if room == 0 {
            break;
        }
        let want = transferable(tier.transfer(), endpoint.amount(host), room);
        if want == 0 {
            continue;
        }
        let took = host
            .transaction(|host, tx| Ok::<u32, ()>(endpoint.extract(host, tx, want)))
            .unwrap_or(0);
        stored = stored.saturating_add(took.min(room));
    }
    for endpoint in &endpoints {
        if stored == 0 {
            break;
        }
        let room = endpoint
            .capacity(host)
            .saturating_sub(endpoint.amount(host));
        let want = transferable(tier.transfer(), stored, room);
        if want == 0 {
            continue;
        }
        let gave = host
            .transaction(|host, tx| Ok::<u32, ()>(endpoint.insert(host, tx, want)))
            .unwrap_or(0);
        stored = stored.saturating_sub(gave.min(stored));
    }
    let capacities = vec![capacity; network.len()];
    let shares = separate(stored, &capacities);
    for (index, &pipe) in network.iter().enumerate() {
        let share = shares[index];
        if pipe == pos {
            put(nbt, "energy", Tag::Int(share as i32));
        } else if share != saved[index] {
            write_cable_energy(host, level, pipe, share);
        }
    }
}

/// One tick of an energy cable: refresh its six connections, then run its network's
/// operation.
fn cable_tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let Some(level) = in_place_level(host) else {
        return;
    };
    let pos = event.pos;
    let Some(tier) = level
        .block(host, pos)
        .and_then(|block| cable_tier(&block.id(host)))
    else {
        return;
    };
    let neighbours: [Neighbour; FACE_COUNT] =
        std::array::from_fn(|face| cable_neighbour(host, level, pos, face, tier));
    show_connections(host, level, pos, connection_bits(neighbours));
    run_energy(host, level, pos, tier, &mut event.entity.nbt);
}

// ---------------------------------------------------------------------------
// The machine extender: the block below's capability, answered on its own sides
// ---------------------------------------------------------------------------

/// How far a machine extender column is followed down before giving up.
const MAX_EXTENDER_DEPTH: u32 = 64;

/// The handler `key` answers at `at`, looking through a column of machine extenders to
/// the block under its bottom one. Upstream's `MachineExtenderBlockEntity.forwardApi`
/// queries `getBlockPos().below()` with the direction it was asked about.
fn extended_handler<T: ?Sized + 'static>(
    host: &mut dyn ServerHost,
    at: BlockSide,
    key: &CapabilityKey<T>,
) -> Option<Capability<T>> {
    let BlockSide { level, pos, side } = at;
    let mut pos = pos;
    for _ in 0..MAX_EXTENDER_DEPTH {
        let below = [pos[0], pos[1] - 1, pos[2]];
        let block = level.block(host, below)?;
        if block.id(host) != MACHINE_EXTENDER {
            return level.capability(host, key, below, side);
        }
        pos = below;
    }
    None
}

/// An energy handler passed through a machine extender: every call goes to the handler
/// the extended block answered, and to nothing when the column ends on a block without
/// one (the read-only presence test above cannot tell for energy).
struct ForwardedEnergy(Option<Capability<dyn EnergyHandler>>);

impl EnergyHandler for ForwardedEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        self.0.as_ref().map_or(0, |handler| handler.amount(host))
    }
    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        self.0.as_ref().map_or(0, |handler| handler.capacity(host))
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &Transaction, amount: u32) -> u32 {
        self.0
            .as_ref()
            .map_or(0, |handler| handler.insert(host, tx, amount))
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &Transaction, amount: u32) -> u32 {
        self.0
            .as_ref()
            .map_or(0, |handler| handler.extract(host, tx, amount))
    }
}

/// A resource handler passed through a machine extender, the same way.
struct ForwardedResource<R>(Option<Capability<dyn ResourceHandler<R>>>);

impl<R> ResourceHandler<R> for ForwardedResource<R> {
    fn set_max_stack_size(&self, host: &mut dyn ServerHost, tx: &Transaction, limit: u32) -> bool {
        self.0
            .as_ref()
            .is_some_and(|handler| handler.set_max_stack_size(host, tx, limit))
    }
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.0.as_ref().map_or(0, |handler| handler.size(host))
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<R> {
        self.0
            .as_ref()
            .and_then(|handler| handler.resource(host, index))
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.0
            .as_ref()
            .map_or(0, |handler| handler.amount(host, index))
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &R) -> u32 {
        self.0
            .as_ref()
            .map_or(0, |handler| handler.capacity(host, index, resource))
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &R) -> bool {
        self.0
            .as_ref()
            .is_some_and(|handler| handler.is_valid(host, index, resource))
    }
    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &R,
        amount: u32,
    ) -> u32 {
        self.0.as_ref().map_or(0, |handler| {
            handler.insert(host, tx, index, resource, amount)
        })
    }
    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &R,
        amount: u32,
    ) -> u32 {
        self.0.as_ref().map_or(0, |handler| {
            handler.extract(host, tx, index, resource, amount)
        })
    }
    fn insert_any(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        resource: &R,
        amount: u32,
    ) -> u32 {
        self.0
            .as_ref()
            .map_or(0, |handler| handler.insert_any(host, tx, resource, amount))
    }
    fn extract_any(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        resource: &R,
        amount: u32,
    ) -> u32 {
        self.0
            .as_ref()
            .map_or(0, |handler| handler.extract_any(host, tx, resource, amount))
    }
}

/// The face a clicked normal names, if it names one.
fn face_of_normal(normal: [i32; 3]) -> Option<Face> {
    (0..FACE_COUNT).find(|&face| face_normal(face) == normal)
}

/// Set one side of the pipe at `pos` to `kind`, or clear it with `None`. Answers whether it
/// could be written. Used by the right-click placement and by the `/moderndynamics attach|detach`
/// harness path: upstream decides the side from the click *point* on the connector, which the
/// pin's hooks only give as the clicked face. A placed attachment re-enables a side the wrench
/// had blacklisted (upstream: "Re-enable connection when an attachment is added to it if it was
/// previously disabled"), and `wrench_offhand` inverts a new filter's mode, as upstream's
/// `AttachedIo.onPlaced` does.
fn set_attachment(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
    kind: Option<AttachmentKind>,
    wrench_offhand: bool,
) -> bool {
    let Some(entity) = pipe_at(host, level, pos, None) else {
        return false;
    };
    let Some(mut data) = entity.data(host) else {
        return false;
    };
    let current = read_attachments(&data);
    let attachments = current.with(face, kind);
    if kind == Some(AttachmentKind::Filter) && current.kind(face) != Some(AttachmentKind::Filter) {
        // A newly placed filter keeps the side's slots and starts as upstream's
        // default mode (an empty blacklist passes everything); `/moderndynamics
        // filter` and the screen then configure it. A wrench in the off hand
        // starts it as a whitelist.
        let mode = if wrench_offhand {
            FilterMode::Whitelist
        } else {
            FilterMode::Blacklist
        };
        put_mode(&mut data, face, mode);
    }
    write_attachments(&mut data, &attachments);
    if kind.is_some() {
        let mut blacklist = read_blacklist(&data);
        blacklist.clear(face);
        write_blacklist(&mut data, blacklist);
    }
    if entity.replace_data(host, data).is_err() {
        return false;
    }
    if kind.is_some() {
        mirror_blacklist(host, level, pos, face, false);
    }
    true
}

/// Write the pipe beside `pos`'s `face` the same connection decision (its opposite side):
/// upstream's `updateConnectionBlacklist` updates the neighbour pipe's mask too, so both
/// drawn arms agree.
fn mirror_blacklist(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, face: Face, block: bool) {
    let beside = step(pos, face);
    let Some(entity) = pipe_at(host, level, beside, None) else {
        return;
    };
    let Some(mut data) = entity.data(host) else {
        return;
    };
    let mut blacklist = read_blacklist(&data);
    if block {
        blacklist.block(opposite(face));
    } else {
        blacklist.clear(opposite(face));
    }
    write_blacklist(&mut data, blacklist);
    let _ = entity.replace_data(host, data);
}

/// Whether an item id is one of this mod's pipe block items: the placement a wrench in the
/// off hand affects.
fn is_pipe_item(id: &str) -> bool {
    id == PIPE || id == FLUID_PIPE || cable_tier(id).is_some()
}

/// Whether the player's off hand holds the wrench (upstream `WrenchHelper.isWrench` on
/// `player.getOffhandItem()`).
fn offhand_is_wrench(host: &mut dyn ServerHost, player: u128) -> bool {
    let place = ItemPlace::PlayerHand {
        player,
        hand: Hand::Off,
    };
    let Some(resource) = place.resource(host) else {
        return false;
    };
    let Some(stack) = resource.to_stack(1) else {
        return false;
    };
    stack.item().id(&*host) == WRENCH
}

/// The game's key for one attachment kind's item.
fn item_key_of(host: &mut dyn ServerHost, kind: AttachmentKind) -> Option<ItemKey> {
    let id = Identifier::parse_namespaced(item_of(kind))?;
    host.item_key(&id)
}

/// Give one attachment item back to the player who wrenched it off, as upstream drops the
/// attachment's drops: a creative player gets nothing.
fn refund_attachment(host: &mut dyn ServerHost, player: u128, kind: AttachmentKind) {
    let Some(player_ref) = host.player(player) else {
        return;
    };
    if player_ref.is_creative(&*host) == Some(true) {
        return;
    }
    let Some(key) = item_key_of(host, kind) else {
        return;
    };
    let _ = player_ref.drop_stack(host, ItemStack::of(key), true);
}

/// The items an attachment was holding for a retry, taken out of its side's saved
/// buffer: upstream drops them with the attachment when it is removed.
fn take_stuffed(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, face: Face) -> Stuffed {
    let Some(entity) = pipe_at(host, level, pos, None) else {
        return Stuffed::new();
    };
    let Some(mut data) = entity.data(host) else {
        return Stuffed::new();
    };
    let stuffed = read_stuffed(&data, face);
    if !stuffed.is_empty() {
        write_stuffed(&mut data, face, &Stuffed::new());
        let _ = entity.replace_data(host, data);
    }
    stuffed
}

/// Give a player the items a removed attachment was holding, one stack at a time. A
/// creative player gets nothing, as for the attachment item itself.
fn refund_stuffed(host: &mut dyn ServerHost, player: u128, stuffed: &Stuffed) {
    if stuffed.is_empty() {
        return;
    }
    let Some(player_ref) = host.player(player) else {
        return;
    };
    if player_ref.is_creative(&*host) == Some(true) {
        return;
    }
    for (id, amount) in stuffed.entries() {
        let Some(key) = Identifier::parse_namespaced(id).and_then(|id| host.item_key(&id)) else {
            continue;
        };
        let mut left = *amount;
        while left > 0 {
            let chunk = left.min(64);
            let Some(stack) = ItemStack::new(key, chunk) else {
                break;
            };
            match player_ref.drop_stack(host, stack, true) {
                Ok(None) => left -= chunk,
                Ok(Some(rest)) => {
                    let took = chunk.saturating_sub(rest.count());
                    if took == 0 {
                        break;
                    }
                    left -= took;
                }
                Err(_) => break,
            }
        }
    }
}

/// The wrench's right-click on one side of the pipe at `pos`: an attachment there is taken off
/// (and dropped outside creative), otherwise the side's connection is toggled. Either decision
/// is mirrored onto the neighbouring pipe, as upstream `updateConnectionBlacklist` does.
fn wrench_use(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
    player: u128,
) -> Option<InteractionResult> {
    let entity = pipe_at(host, level, pos, None)?;
    let mut data = entity.data(host)?;
    let attachments = read_attachments(&data);
    let mut blacklist = read_blacklist(&data);
    let action = wrench_action(&attachments, blacklist, face);
    if let WrenchAction::Remove(kind) = action {
        let next = attachments.with(face, None);
        write_attachments(&mut data, &next);
        if entity.replace_data(host, data).is_err() {
            return None;
        }
        refund_attachment(host, player, kind);
        let carried = take_stuffed(host, level, pos, face);
        refund_stuffed(host, player, &carried);
        tell(
            host,
            player,
            format!(
                "Modern Dynamics: {} removed from the {} side",
                kind.name(),
                FACE_NAMES[face]
            ),
        );
        return Some(InteractionResult::Success);
    }
    let block = action == WrenchAction::Block;
    if block {
        blacklist.block(face);
    } else {
        blacklist.clear(face);
    }
    write_blacklist(&mut data, blacklist);
    if entity.replace_data(host, data).is_err() {
        return None;
    }
    mirror_blacklist(host, level, pos, face, block);
    tell(
        host,
        player,
        format!(
            "Modern Dynamics: the {} side's connection is {}",
            FACE_NAMES[face],
            if block { "disabled" } else { "re-enabled" }
        ),
    );
    Some(InteractionResult::Success)
}

/// The faces a predicate picks, as `north,south`.
fn face_list(pick: impl Fn(Face) -> bool) -> String {
    let names: Vec<&str> = (0..FACE_COUNT)
        .filter(|&face| pick(face))
        .map(|face| FACE_NAMES[face])
        .collect();
    if names.is_empty() {
        "none".to_string()
    } else {
        names.join(",")
    }
}

fn feedback(host: &mut dyn ServerHost, line: &str) {
    let _ = host.commands().feedback(Text::literal(line));
}

fn tell(host: &mut dyn ServerHost, player: u128, line: String) {
    if let Some(player) = host.player(player) {
        let _ = player.tell(host, Text::literal(line));
    }
}

/// The energy buffer one cable declares to the game: its tier's capacity, the same as the
/// most one insert or extract moves, on every face (upstream's network storage answers
/// every side).
fn cable_battery(tier: CableTier) -> ModEnergyBuffer {
    let capacity = i32::try_from(tier.capacity()).unwrap_or(i32::MAX);
    ModEnergyBuffer {
        capacity,
        max_insert: capacity,
        max_extract: capacity,
        insert_faces: [true; FACE_COUNT],
        extract_faces: [true; FACE_COUNT],
        // The cable block has no direction-valued property: its faces are fixed to
        // the world, as upstream's network storage answers every side.
        facing: None,
    }
}

/// The five energy cables: one block entity type for every tier, each tick reading its
/// tier from the block it stands on.
struct Cable;

#[mod_api::horizon_part]
impl BlockPart for Cable {
    /// A cable is a `PipeBlock` upstream too, so it waterlogs like the pipes do.
    #[allow(
        clippy::option_option,
        reason = "the hook's answer is Some(None) to refuse a placement and Some(Some(state)) to choose one"
    )]
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        placement_state(level, event).map(Some)
    }

    /// A waterlogged cable schedules the water tick on every shape update.
    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        schedule_water_tick(level, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Cable {
    /// A cable's block entity ticks on the server.
    fn block_entity_ticks(&self, _host: &dyn mod_api::Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        cable_tick(host, event);
    }
}

/// The machine extender's block: its `top` state says whether another extender stands above
/// it (upstream's `MachineExtenderBlock.updateShape`), and the capability providers answer
/// the block below's handlers on its own sides.
struct MachineExtenderPart;

#[mod_api::horizon_part]
impl BlockPart for MachineExtenderPart {
    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        if !matches!(event.direction, Direction::Up | Direction::Down) {
            return None;
        }
        let above = [event.pos.x, event.pos.y + 1, event.pos.z];
        let above_is_extender = level
            .block_state(above)
            .is_some_and(|state| state.block() == event.state.block());
        let want = if above_is_extender { "false" } else { "true" };
        let next = level.state_with_property(event.state, "top", want)?;
        (next != event.state).then_some(next)
    }
}

/// The attachment screen's layout: one row per side, fifteen filter slots then
/// its four upgrade slots, the player's inventory below.
fn attachment_screen() -> Screen {
    let mut slots = Vec::with_capacity(SCREEN_SLOTS);
    for face in 0..FACE_COUNT {
        let y = ROW_TOP + face as f32 * ROW_HEIGHT;
        for index in 0..MAX_FILTER as usize {
            slots.push(Some(ScreenSlot {
                position: [FILTER_SLOT_X + index as f32 * 18.0, y],
                no_item_icon: None,
            }));
        }
        for index in 0..UPGRADE_SLOTS {
            slots.push(Some(ScreenSlot {
                position: [UPGRADE_SLOT_X + index as f32 * 18.0, y],
                no_item_icon: None,
            }));
        }
    }
    Screen {
        width: SCREEN_WIDTH,
        height: SCREEN_HEIGHT,
        slots,
        inventory_x: 8.0,
        inventory_y: SCREEN_INVENTORY_Y,
        ..Screen::default()
    }
}

/// The side a row button's id belongs to, if the id is that button's.
fn row_button(id: i32, base: i32) -> Option<Face> {
    let face = usize::try_from(id - base).ok()?;
    (face < FACE_COUNT).then_some(face)
}

/// How many filter slots a side has in the open menu: its upgrade slots' `filterSize`.
/// A slot whose upgrade type cannot be read (a client prediction cannot read server
/// data) is permissive: the server's answer stands and the prediction is corrected.
fn filter_size_at(host: &dyn Host, context: &MenuSlotContext, face: Face) -> usize {
    let mut upgrades = Upgrades::new();
    let mut unknown = false;
    for index in 0..UPGRADE_SLOTS {
        let slot = upgrade_slot(face, index);
        let Some(stack) = context.slot(MenuContainer::Main, slot) else {
            continue;
        };
        let id = stack.item().id(host);
        match upgrade_type_of(host, &id) {
            Some(kind) => {
                upgrades.insert(&id, stack.count(), kind.slot_limit);
            }
            None => unknown = true,
        }
    }
    if unknown {
        return MAX_FILTER as usize;
    }
    upgrades
        .totals(|item| upgrade_type(host, item))
        .filter_size()
}

/// Whether another upgrade slot of the side already holds `item` (upstream's
/// one stack per item).
fn upgrade_beside(context: &MenuSlotContext, face: Face, index: usize, item: ItemKey) -> bool {
    for other in 0..UPGRADE_SLOTS {
        if other == index {
            continue;
        }
        let taken = context.slot(MenuContainer::Main, upgrade_slot(face, other));
        if taken.is_some_and(|stack| stack.item() == item) {
            return true;
        }
    }
    false
}

/// The stack limit of an upgrade slot for `item`: its type's `slotLimit`, or `None`
/// when the type cannot be read here (permissive, as [`filter_size_at`]).
fn upgrade_slot_limit(host: &dyn Host, item: &ItemKey) -> Option<u32> {
    let id = item.id(host);
    upgrade_type_of(host, &id)
        .map(|kind| kind.slot_limit)
        .filter(|limit| *limit > 0)
}

/// The attachment menu: one item per filter slot (as upstream's filter slots hold
/// one), a side's filter slots only up to its upgrade-grown size, and the four
/// upgrade slots one stack per item.
struct AttachmentMenu;

#[mod_api::horizon_part]
impl MenuPart for AttachmentMenu {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.menu != ATTACHMENT_MENU || event.container != MenuContainer::Main {
            return;
        }
        if let Some((face, index)) = slot_side(event.slot) {
            event.max_stack = 1;
            if index >= filter_size_at(host, event.context, face) {
                event.may_place = false;
            }
        } else if let Some((face, index)) = slot_upgrade(event.slot) {
            let item = event.stack.item();
            let Some(limit) = upgrade_slot_limit(host, &item) else {
                // Unreadable here (the client prediction): leave the click to the server.
                return;
            };
            event.max_stack = limit;
            if upgrade_beside(event.context, face, index, item) {
                event.may_place = false;
            }
        }
    }
}

/// One pipe kind: its block entity (the saved attachments, the fluid tank and the tick) and
/// its block (the right-click placement with an attachment item).
struct Pipe {
    medium: Medium,
}

/// The fluid at a placement position, as the waterlogged rule reads it: a block part is
/// given no fluid keys, so the level's own water block names the key upstream compares the
/// fluid state's type with (`Fluids.WATER`).
fn placement_fluid(level: &dyn LevelHost, fluid: FluidState) -> PlacementFluid {
    if fluid.is_empty() {
        return PlacementFluid::None;
    }
    let water = level
        .block_state_id("minecraft:water")
        .and_then(|state| level.state_fluid_state(state));
    match water {
        Some(water) if water.fluid == fluid.fluid => PlacementFluid::Water,
        _ => PlacementFluid::Other,
    }
}

/// The state a pipe is placed in: upstream `PipeBlock.getStateForPlacement` sets the
/// `waterlogged` property from the fluid at the position, so a pipe placed into water keeps
/// the water inside it (and gives it back when broken).
fn placement_state(
    level: &dyn LevelHost,
    event: &mut StateForPlacementEvent<'_>,
) -> Option<BlockState> {
    let wet = placement_waterlogged(placement_fluid(level, event.fluid));
    level.state_with_property(
        event.state,
        "waterlogged",
        if wet { "true" } else { "false" },
    )
}

/// Schedule the water tick of a waterlogged pipe on a shape update, as
/// `SimpleWaterloggedBlock.updateShape` does; the pipe's own state is kept.
fn schedule_water_tick(
    level: &mut dyn LevelTicksHost,
    event: &UpdateShapeEvent,
) -> Option<BlockState> {
    let waterlogged = level.state_property(event.state, "waterlogged") == Some("true");
    if let Some(delay) = water_tick(waterlogged) {
        level.schedule_fluid_tick(
            [event.pos.x, event.pos.y, event.pos.z],
            "minecraft:water",
            delay,
        );
    }
    None
}

#[mod_api::horizon_part]
impl BlockPart for Pipe {
    /// Right-clicking a pipe with an attachment item places it on the clicked side, as
    /// upstream's `PipeBlockEntity.useItemOn` does; the item is consumed outside creative. A side
    /// that already carries one is left for the (unported) screen. A wrench toggles the side's
    /// connection or takes an attachment off, and a wrench in the off hand changes a placement.
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        let held = stack.item().id(host);
        let level = in_place_level(host)?;
        let face = face_of_normal(click.hit.face)?;
        let wrench_offhand = offhand_is_wrench(host, click.player);
        if held == WRENCH {
            return wrench_use(host, level, click.pos, face, click.player);
        }
        if held == DEBUG_TOOL {
            // Upstream's DebugToolItem: the pipe's network printed to the
            // clicking player. A pipe with no network beside it still answers
            // (no node), so the tool always reports what it read.
            let lines = debug_lines_at(host, level, click.pos, self.medium)?;
            tell(host, click.player, lines.join("\n"));
            return Some(InteractionResult::Success);
        }
        if wrench_offhand && is_pipe_item(&held) {
            // Upstream `PipeItem.placeBlock`: a wrench in the off hand blacklists every side of
            // the pipe being placed (and the facing sides of its neighbours). The pin's hook
            // reaches the clicked pipe, not the one about to appear, so its side is blocked
            // here and the new pipe adopts the bit in its own tick.
            let entity = pipe_at(host, level, click.pos, None)?;
            let mut data = entity.data(host)?;
            let mut blacklist = read_blacklist(&data);
            blacklist.block(face);
            write_blacklist(&mut data, blacklist);
            if entity.replace_data(host, data).is_err() {
                return None;
            }
            mirror_blacklist(host, level, click.pos, face, true);
            return None;
        }
        let kind = match held.as_str() {
            EXTRACTOR => AttachmentKind::Extractor,
            ATTRACTOR => AttachmentKind::Attractor,
            FILTER => AttachmentKind::Filter,
            INHIBITOR => AttachmentKind::Inhibitor,
            _ => return None,
        };
        let entity = pipe_at(host, level, click.pos, None)?;
        let data = entity.data(host)?;
        if let Some(already) = read_attachments(&data).kind(face) {
            // Upstream opens the attachment's screen here; this slice has no screen.
            tell(
                host,
                click.player,
                format!(
                    "Modern Dynamics: this side already has a {} attachment ({})",
                    already.name(),
                    FACE_NAMES[face]
                ),
            );
            return Some(InteractionResult::Success);
        }
        // One item leaves the hand and the side gets the attachment, or neither happens: both
        // writes share a transaction, so a failed placement never eats the item and a lost item
        // never leaves a free attachment behind. A creative player's hand gives without losing
        // any, as upstream's `stack.shrink` guard does.
        let place = ItemPlace::PlayerHand {
            player: click.player,
            hand: click.hand,
        };
        let resource = ItemResource::of(stack);
        let placed = host
            .transaction(|host, tx| {
                if place.extract(host, tx, &resource, 1) == 0 {
                    return Err(());
                }
                if set_attachment(host, level, click.pos, face, Some(kind), wrench_offhand) {
                    Ok(())
                } else {
                    Err(())
                }
            })
            .is_ok();
        if !placed {
            return None;
        }
        tell(
            host,
            click.player,
            format!(
                "Modern Dynamics: {} placed on the {} side",
                kind.name(),
                FACE_NAMES[face]
            ),
        );
        Some(InteractionResult::Success)
    }

    /// An empty-hand right-click on a pipe side that carries an attachment opens
    /// its attachment screen (upstream's `AttachedIoScreen`), titled by the
    /// attachment's kind; the container's slots are the six sides' filter lists.
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let level = in_place_level(host)?;
        let face = face_of_normal(click.hit.face)?;
        let entity = pipe_at(host, level, click.pos, Some(self.medium))?;
        let kind = read_attachments(&entity.data(host)?).kind(face)?;
        let _ = entity.set_name(host, Some(kind.title()));
        let player = host.player(click.player)?;
        match player.open_menu(host, entity) {
            Ok(true) => Some(InteractionResult::Success),
            _ => None,
        }
    }

    /// A pipe placed where water stands takes the waterlogged state, as upstream
    /// `PipeBlock.getStateForPlacement` sets it from the position's fluid.
    #[allow(
        clippy::option_option,
        reason = "the hook's answer is Some(None) to refuse a placement and Some(Some(state)) to choose one"
    )]
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        placement_state(level, event).map(Some)
    }

    /// A waterlogged pipe schedules the water tick on every shape update, as
    /// `SimpleWaterloggedBlock.updateShape` does.
    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        schedule_water_tick(level, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Pipe {
    /// A pipe's block entity ticks on the server (`EntityBlock.getTicker`).
    fn block_entity_ticks(&self, _host: &dyn mod_api::Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        pipe_tick(host, event, self.medium);
    }

    /// The attachment menu's screen: one row per side, its filter slots and its
    /// four upgrade slots, laid out over the pipe's container.
    fn screen(&self, _host: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        if event.block != PIPE && event.block != FLUID_PIPE {
            return None;
        }
        Some(attachment_screen())
    }

    /// Draw the side names on their rows and each side's filter mode, redstone
    /// mode and filter size beside the inventory; the title, the slot frames and
    /// the items are the engine's.
    fn screen_draw(&self, _host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let [ox, oy] = event.origin;
        for (face, name) in FACE_NAMES.iter().enumerate() {
            let y = oy + ROW_TOP + face as f32 * ROW_HEIGHT + 5.0;
            event.draw.text(name, [ox + 8.0, y], 0xFF40_4040, false);
            let mode = match event.data.get(face).copied() {
                Some(1) => "whitelist",
                _ => "blacklist",
            };
            let redstone = match event.data.get(FACE_COUNT + face).copied() {
                Some(1) => "high",
                Some(2) => "low",
                _ => "ign",
            };
            let size = event
                .data
                .get(2 * FACE_COUNT + face)
                .copied()
                .unwrap_or(FILTER_SLOTS as i32);
            let line = format!("{name}: {mode} {redstone} {size} slots");
            event.draw.text(
                &line,
                [ox + SUMMARY_X, oy + SCREEN_INVENTORY_Y + face as f32 * 12.0],
                0xFF40_4040,
                false,
            );
            // The row's five buttons: oversending (green when allowed and on,
            // brown when allowed and off, grey without the advanced upgrade,
            // where a press is ignored), the NBT matching mode (blue when
            // ignoring components, grey without the upgrade), the damage
            // matching mode (blue when ignoring damage, grey without it), the
            // mod matching mode (blue when including the listed items' mods,
            // grey without it) and the similar matching mode (blue when
            // including every stack of the listed items, grey without it).
            let top = oy + ROW_TOP + face as f32 * ROW_HEIGHT + ROW_BUTTON_TOP;
            let allowed = event.data.get(4 * FACE_COUNT + face).copied().unwrap_or(0) == 1;
            let on = event.data.get(3 * FACE_COUNT + face).copied().unwrap_or(0) == 1;
            let color = match (allowed, on) {
                (false, _) => 0xFF80_8080,
                (true, true) => 0xFF2E_7D32,
                (true, false) => 0xFF8D_6E63,
            };
            let ignoring = event.data.get(5 * FACE_COUNT + face).copied().unwrap_or(0) == 1;
            let nbt_color = match (allowed, ignoring) {
                (false, _) => 0xFF80_8080,
                (true, true) => 0xFF15_65C0,
                (true, false) => 0xFF8D_6E63,
            };
            let ignoring_damage = event.data.get(6 * FACE_COUNT + face).copied().unwrap_or(0) == 1;
            let damage_color = match (allowed, ignoring_damage) {
                (false, _) => 0xFF80_8080,
                (true, true) => 0xFF15_65C0,
                (true, false) => 0xFF8D_6E63,
            };
            let including_mod = event.data.get(7 * FACE_COUNT + face).copied().unwrap_or(0) == 1;
            let mod_color = match (allowed, including_mod) {
                (false, _) => 0xFF80_8080,
                (true, true) => 0xFF15_65C0,
                (true, false) => 0xFF8D_6E63,
            };
            let including_similar =
                event.data.get(8 * FACE_COUNT + face).copied().unwrap_or(0) == 1;
            let similar_color = match (allowed, including_similar) {
                (false, _) => 0xFF80_8080,
                (true, true) => 0xFF15_65C0,
                (true, false) => 0xFF8D_6E63,
            };
            for (x, color, label) in [
                (
                    OVERSEND_BUTTON_X,
                    color,
                    if on { "ov:on" } else { "ov:off" },
                ),
                (
                    NBT_BUTTON_X,
                    nbt_color,
                    if ignoring { "nbt:ign" } else { "nbt:res" },
                ),
                (
                    DAMAGE_BUTTON_X,
                    damage_color,
                    if ignoring_damage {
                        "dmg:ign"
                    } else {
                        "dmg:res"
                    },
                ),
                (
                    MOD_BUTTON_X,
                    mod_color,
                    if including_mod { "mod:all" } else { "mod:ign" },
                ),
                (
                    SIMILAR_BUTTON_X,
                    similar_color,
                    if including_similar {
                        "sim:inc"
                    } else {
                        "sim:ign"
                    },
                ),
            ] {
                event
                    .draw
                    .fill([ox + x, top, ROW_BUTTON_WIDTH, ROW_BUTTON_HEIGHT], color);
                event
                    .draw
                    .text(label, [ox + x + 3.0, top + 3.0], 0xFFFF_FFFF, false);
            }
        }
    }

    /// A press on a row's oversending, NBT, damage, mod or similar button asks
    /// the server to cycle that side's setting; the button id is the side plus
    /// the button's base.
    fn screen_click(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenClickEvent<'_>,
    ) -> Option<i32> {
        if event.block != PIPE && event.block != FLUID_PIPE {
            return None;
        }
        let [x, y] = event.at;
        for face in 0..FACE_COUNT {
            let top = ROW_TOP + face as f32 * ROW_HEIGHT + ROW_BUTTON_TOP;
            if !(top..=top + ROW_BUTTON_HEIGHT).contains(&y) {
                continue;
            }
            if (OVERSEND_BUTTON_X..=OVERSEND_BUTTON_X + ROW_BUTTON_WIDTH).contains(&x) {
                return Some(OVERSEND_BUTTON + face as i32);
            }
            if (NBT_BUTTON_X..=NBT_BUTTON_X + ROW_BUTTON_WIDTH).contains(&x) {
                return Some(NBT_BUTTON + face as i32);
            }
            if (DAMAGE_BUTTON_X..=DAMAGE_BUTTON_X + ROW_BUTTON_WIDTH).contains(&x) {
                return Some(DAMAGE_BUTTON + face as i32);
            }
            if (MOD_BUTTON_X..=MOD_BUTTON_X + ROW_BUTTON_WIDTH).contains(&x) {
                return Some(MOD_BUTTON + face as i32);
            }
            if (SIMILAR_BUTTON_X..=SIMILAR_BUTTON_X + ROW_BUTTON_WIDTH).contains(&x) {
                return Some(SIMILAR_BUTTON + face as i32);
            }
        }
        None
    }

    /// A press on a row's oversending, NBT, damage, mod or similar button cycles
    /// that side's saved setting, as upstream's cycle buttons do; without the
    /// advanced behaviour upgrade nothing changes, as the buttons are inactive
    /// there.
    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let id = event.context.id;
        if let Some(face) = row_button(id, OVERSEND_BUTTON) {
            let totals = upgrade_totals(host, &upgrades_at(&event.entity.nbt, face));
            if !totals.advanced_behavior() {
                return;
            }
            let next = match totals.oversending(oversending_at(&event.entity.nbt, face)) {
                Oversending::Allow => Oversending::Prevent,
                Oversending::Prevent => Oversending::Allow,
            };
            put_oversending(&mut event.entity.nbt, face, next);
        } else if let Some(face) = row_button(id, NBT_BUTTON) {
            let totals = upgrade_totals(host, &upgrades_at(&event.entity.nbt, face));
            if !totals.advanced_behavior() {
                return;
            }
            let next = match totals.filter_nbt(filter_nbt_at(&event.entity.nbt, face)) {
                FilterNbt::Respect => FilterNbt::Ignore,
                FilterNbt::Ignore => FilterNbt::Respect,
            };
            put_filter_nbt(&mut event.entity.nbt, face, next);
        } else if let Some(face) = row_button(id, DAMAGE_BUTTON) {
            let totals = upgrade_totals(host, &upgrades_at(&event.entity.nbt, face));
            if !totals.advanced_behavior() {
                return;
            }
            let next = match totals.filter_damage(filter_damage_at(&event.entity.nbt, face)) {
                FilterDamage::Respect => FilterDamage::Ignore,
                FilterDamage::Ignore => FilterDamage::Respect,
            };
            put_filter_damage(&mut event.entity.nbt, face, next);
        } else if let Some(face) = row_button(id, MOD_BUTTON) {
            let totals = upgrade_totals(host, &upgrades_at(&event.entity.nbt, face));
            if !totals.advanced_behavior() {
                return;
            }
            let next = match totals.filter_mod(filter_mod_at(&event.entity.nbt, face)) {
                FilterMod::Ignore => FilterMod::IncludeAll,
                FilterMod::IncludeAll => FilterMod::Ignore,
            };
            put_filter_mod(&mut event.entity.nbt, face, next);
        } else if let Some(face) = row_button(id, SIMILAR_BUTTON) {
            let totals = upgrade_totals(host, &upgrades_at(&event.entity.nbt, face));
            if !totals.advanced_behavior() {
                return;
            }
            let next = match totals.filter_similar(filter_similar_at(&event.entity.nbt, face)) {
                FilterSimilar::Ignore => FilterSimilar::Include,
                FilterSimilar::Include => FilterSimilar::Ignore,
            };
            put_filter_similar(&mut event.entity.nbt, face, next);
        }
    }
}

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Declare each pipe's block entity type and attach that pipe's behaviour to it.
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let item = r.block_entity_type("item_pipe").blocks(&[PIPE]).build();
        let _ = r.block_entity_part(
            &item,
            Pipe {
                medium: Medium::Item,
            },
        );
        let fluid = r
            .block_entity_type("fluid_pipe")
            .blocks(&[FLUID_PIPE])
            .build();
        let _ = r.block_entity_part(
            &fluid,
            Pipe {
                medium: Medium::Fluid,
            },
        );
        // The attachment screen: each pipe block holds one container of the six
        // sides' filter lists, whose menu is the attachment screen. Automation
        // reaches no slot (the screen is the only way in), and the lists are
        // configuration, not contents, so they do not scatter when the pipe goes.
        for block in [PIPE, FLUID_PIPE] {
            let key = r.block_key(block);
            r.block_container(
                &key,
                ModContainer {
                    slots: SCREEN_SLOTS,
                    // No face reaches the slots (the screen is the only way in),
                    // but the menu's slot engine asks `inputs` before it lets a
                    // click place anything: every slot is an input.
                    inputs: (0..SCREEN_SLOTS).collect(),
                    menu: Some(ATTACHMENT_MENU.to_string()),
                    ..ModContainer::default()
                },
            );
            r.block_container_keeps_contents(&key);
        }
        r.menu_part(ATTACHMENT_MENU, AttachmentMenu);
        // The five cables share one block entity type; each block declares its own buffer.
        let cable_ids: Vec<&str> = CABLES.iter().map(|(id, _)| *id).collect();
        let cable = r
            .block_entity_type("energy_cable")
            .blocks(&cable_ids)
            .build();
        let _ = r.block_entity_part(&cable, Cable);
        for tier in CableTier::ALL {
            let id = format!("moderndynamics:{}_cable", tier.name());
            let block = r.block_key(&id);
            r.block_energy(&block, cable_battery(tier));
        }
        // The machine extender answers what the block under its column answers, on its own
        // sides (upstream forwards every proxyable API this way). The provider decides from
        // the read-only view whether the column ends on something, and the handler is built
        // lazily: only a real lookup has the writable host the query needs.
        let extender = r.block_key(MACHINE_EXTENDER);
        r.block_capability(
            &ENERGY,
            &extender,
            |host, at: BlockSide, _state, _entity| {
                extended_handler(host, at, &ENERGY).map(|handler| {
                    Box::new(ForwardedEnergy(Some(handler))) as Box<dyn EnergyHandler>
                })
            },
        );
        r.block_capability(
            &ITEMS,
            &extender,
            |host, at: BlockSide, _state, _entity| {
                extended_handler(host, at, &ITEMS).map(|handler| {
                    Box::new(ForwardedResource(Some(handler)))
                        as Box<dyn ResourceHandler<ItemResource>>
                })
            },
        );
        r.block_capability(
            &FLUIDS,
            &extender,
            |host, at: BlockSide, _state, _entity| {
                extended_handler(host, at, &FLUIDS).map(|handler| {
                    Box::new(ForwardedResource(Some(handler)))
                        as Box<dyn ResourceHandler<FluidResource>>
                })
            },
        );
        r.block_part(extender, MachineExtenderPart);
    }

    /// `/moderndynamics info|attach|detach`. `info` is a readout of the pipe a player names
    /// and needs no authority; `attach`/`detach` edit another player's pipe from any
    /// distance, so they are registered at the operator level `/setblock` needs.
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event
            .commands
            .push(Command::new("moderndynamics info <pos:block_pos>"));
        // The debug tool's readout at a named pipe: what the item prints on a
        // right-click, for a harness that cannot aim at the pipe's face.
        event
            .commands
            .push(Command::new("moderndynamics debug <pos:block_pos>"));
        event.commands.push(Command::op(
            "moderndynamics attach <pos:block_pos> <side:word> [kind:word]",
            ADMIN_LEVEL,
        ));
        event.commands.push(Command::op(
            "moderndynamics detach <pos:block_pos> <side:word>",
            ADMIN_LEVEL,
        ));
        // The harness write path for the filter's screen-backed configuration:
        // `<item>` lists one item, `clear` empties the list, and the optional
        // mode (whitelist, the default, or blacklist) says which way it passes.
        // The item argument is the game's own `item` type, not a `word`: a word
        // cannot contain the `:` of `minecraft:stone`.
        event.commands.push(Command::op(
            "moderndynamics filter <pos:block_pos> <side:word> <item:item> [mode:word]",
            ADMIN_LEVEL,
        ));
        event.commands.push(Command::op(
            "moderndynamics filter clear <pos:block_pos> <side:word>",
            ADMIN_LEVEL,
        ));
        // The harness write path for an attachment's redstone mode (what the
        // screen's mode setting writes): ignored, high or low.
        event.commands.push(Command::op(
            "moderndynamics mode <pos:block_pos> <side:word> <mode:word>",
            ADMIN_LEVEL,
        ));
        // The harness write path for an attachment's max-items setting (what the
        // screen's max-items buttons write): the most one operation of that side moves.
        event.commands.push(Command::op(
            "moderndynamics max <pos:block_pos> <side:word> <count:integer>",
            ADMIN_LEVEL,
        ));
        // The harness write path for an attachment's max-in-inventory setting (what
        // the screen's other max-items buttons write): the most items the inventory
        // on that side may hold in total, 0 for the screen's Infinite option.
        event.commands.push(Command::op(
            "moderndynamics maxinv <pos:block_pos> <side:word> <count:integer>",
            ADMIN_LEVEL,
        ));
        // The harness write path for an attachment's routing mode (what the
        // screen's routing cycle button writes): closest, furthest, random or
        // round_robin.
        event.commands.push(Command::op(
            "moderndynamics route <pos:block_pos> <side:word> <mode:word>",
            ADMIN_LEVEL,
        ));
        // The harness write path for an attachment's oversending setting (what the
        // screen's oversending cycle button writes): allow or prevent, only while
        // the side's upgrades allow the advanced behaviour.
        event.commands.push(Command::op(
            "moderndynamics oversend <pos:block_pos> <side:word> <mode:word>",
            ADMIN_LEVEL,
        ));
        // The harness write path for an attachment's NBT matching mode (what the
        // screen's NBT cycle button writes): respect or ignore, the latter only
        // while the side's upgrades allow the advanced behaviour.
        event.commands.push(Command::op(
            "moderndynamics nbt <pos:block_pos> <side:word> <mode:word>",
            ADMIN_LEVEL,
        ));
        // The harness write path for an attachment's damage matching mode (what
        // the screen's damage cycle button writes): respect or ignore, the latter
        // only while the side's upgrades allow the advanced behaviour.
        event.commands.push(Command::op(
            "moderndynamics damage <pos:block_pos> <side:word> <mode:word>",
            ADMIN_LEVEL,
        ));
        // The harness write path for an attachment's mod matching mode (what the
        // screen's mod cycle button writes): ignore or include_all, the latter
        // only while the side's upgrades allow the advanced behaviour.
        event.commands.push(Command::op(
            "moderndynamics mod <pos:block_pos> <side:word> <mode:word>",
            ADMIN_LEVEL,
        ));
        // The harness write path for an attachment's similar matching mode (what
        // the screen's similar cycle button writes): ignore or include, the
        // latter only while the side's upgrades allow the advanced behaviour.
        event.commands.push(Command::op(
            "moderndynamics similar <pos:block_pos> <side:word> <mode:word>",
            ADMIN_LEVEL,
        ));
        // The harness write path for an attachment's four upgrade slots (what the
        // screen's upgrade panel takes): one upgrade item per call, and
        // `upgrade clear` empties the side.
        event.commands.push(Command::op(
            "moderndynamics upgrade <pos:block_pos> <side:word> <item:item> [count:integer]",
            ADMIN_LEVEL,
        ));
        event.commands.push(Command::op(
            "moderndynamics upgrade clear <pos:block_pos> <side:word>",
            ADMIN_LEVEL,
        ));
    }

    /// Run the `/moderndynamics` commands a player types: the connections, the attachments and
    /// the extraction cadence (the harness readout; upstream's screen is a gap).
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let invocation = event.command;
        let words: Vec<&str> = invocation.literals.iter().map(String::as_str).collect();
        if words.first() != Some(&"moderndynamics") {
            return Flow::Continue;
        }
        let Some(action) = words.get(1).copied() else {
            return Flow::Continue;
        };
        if !matches!(
            action,
            "info"
                | "debug"
                | "attach"
                | "detach"
                | "filter"
                | "mode"
                | "max"
                | "maxinv"
                | "route"
                | "oversend"
                | "nbt"
                | "damage"
                | "mod"
                | "similar"
                | "upgrade"
        ) {
            return Flow::Continue;
        }
        let Some(CommandArgumentValue::BlockPos(pos)) = invocation.argument("pos") else {
            feedback(
                host,
                "Usage: /moderndynamics info <x> <y> <z> or attach|detach <x> <y> <z> <side>",
            );
            return Flow::Cancel;
        };
        let pos = *pos;
        let level = host
            .levels()
            .list_levels()
            .into_iter()
            .find(|level| level.dimension() == invocation.dimension);
        let Some(level) = level else {
            feedback(host, "Modern Dynamics: no item pipe there.");
            return Flow::Cancel;
        };
        match action {
            "info" => {
                let id = level
                    .block(host, pos)
                    .map(|block| block.id(host))
                    .unwrap_or_default();
                if let Some(tier) = cable_tier(&id) {
                    let mut drawn = [false; FACE_COUNT];
                    for (face, bit) in drawn.iter_mut().enumerate() {
                        *bit = level.block_property(host, pos, FACE_NAMES[face]).as_deref()
                            == Some("true");
                    }
                    let connected = face_list(|face| drawn[face]);
                    let energy = cable_energy(host, level, pos);
                    feedback(
                        host,
                        &format!(
                            "Energy Cable ({}) at {},{},{}: links {connected}, {}/{} FE",
                            tier.name(),
                            pos[0],
                            pos[1],
                            pos[2],
                            energy,
                            tier.capacity()
                        ),
                    );
                    return Flow::Cancel;
                }
                if id == MACHINE_EXTENDER {
                    feedback(
                        host,
                        &format!(
                            "Machine Extender at {},{},{}: forwards the block below",
                            pos[0], pos[1], pos[2]
                        ),
                    );
                    return Flow::Cancel;
                }
                let Some(entity) = pipe_at(host, level, pos, None) else {
                    feedback(host, "Modern Dynamics: no pipe there.");
                    return Flow::Cancel;
                };
                let Some(data) = entity.data(host) else {
                    feedback(host, "Modern Dynamics: no pipe there.");
                    return Flow::Cancel;
                };
                let attachments = read_attachments(&data);
                let medium = if let Some(block) = level.block(host, pos)
                    && block.id(host) == FLUID_PIPE
                {
                    Medium::Fluid
                } else {
                    Medium::Item
                };
                let title = medium.title();
                let connected = face_list(|face| {
                    level.block_property(host, pos, FACE_NAMES[face]).as_deref() == Some("true")
                });
                feedback(
                    host,
                    &format!(
                        "{title} at {},{},{}: links {connected}",
                        pos[0], pos[1], pos[2]
                    ),
                );
                let extractors =
                    face_list(|face| attachments.kind(face) == Some(AttachmentKind::Extractor));
                let attractors =
                    face_list(|face| attachments.kind(face) == Some(AttachmentKind::Attractor));
                let inhibitors =
                    face_list(|face| attachments.kind(face) == Some(AttachmentKind::Inhibitor));
                let blacklist = read_blacklist(&data);
                let blocked = face_list(|face| blacklist.blocked(face));
                let filters = filters_at_entity(host, entity);
                let mut filter_lines = String::new();
                for (face, name) in FACE_NAMES.iter().enumerate() {
                    // A side's list outlives the attachment that configured it, so
                    // a side with items (or a whitelist) is printed too.
                    let filter = filters.get(face);
                    if attachments.has(face)
                        || !filter.items().is_empty()
                        || filter.mode() == FilterMode::Whitelist
                    {
                        filter_lines.push_str(&format!("; filter {name}: {}", filter.readout()));
                    }
                }
                let mut rate_lines = String::new();
                for (face, name) in FACE_NAMES.iter().enumerate() {
                    // The redstone mode, the max-items settings and the upgrades are an
                    // attachment's: only an attached side prints them.
                    if attachments.has(face) {
                        let upgrades = upgrades_at(&data, face);
                        let totals = upgrade_totals(host, &upgrades);
                        filter_lines.push_str(&format!(
                            "; redstone {name}: {}",
                            redstone_mode_at(&data, face).name()
                        ));
                        filter_lines.push_str(&format!(
                            "; max {name}: {}",
                            max_items_at(&data, face).readout(totals.items_per_operation())
                        ));
                        filter_lines.push_str(&format!(
                            "; maxinv {name}: {}",
                            max_in_inventory_at(&data, face).readout()
                        ));
                        filter_lines.push_str(&format!(
                            "; route {name}: {}",
                            totals.routing(routing_mode_at(&data, face)).name()
                        ));
                        filter_lines.push_str(&format!(
                            "; oversend {name}: {}",
                            totals.oversending(oversending_at(&data, face)).name()
                        ));
                        filter_lines.push_str(&format!(
                            "; advanced {name}: {}",
                            if totals.advanced_behavior() {
                                "on"
                            } else {
                                "off"
                            }
                        ));
                        filter_lines.push_str(&format!(
                            "; nbt {name}: {}",
                            totals.filter_nbt(filter_nbt_at(&data, face)).name()
                        ));
                        filter_lines.push_str(&format!(
                            "; damage {name}: {}",
                            totals.filter_damage(filter_damage_at(&data, face)).name()
                        ));
                        filter_lines.push_str(&format!(
                            "; mod {name}: {}",
                            totals.filter_mod(filter_mod_at(&data, face)).name()
                        ));
                        filter_lines.push_str(&format!(
                            "; similar {name}: {}",
                            totals.filter_similar(filter_similar_at(&data, face)).name()
                        ));
                        filter_lines.push_str(&format!("; upgrade {name}: {}", upgrades.readout()));
                        if !upgrades.is_empty() {
                            rate_lines.push_str(&format!(
                                "; rate {name}: {} items every {} ticks, {} mB/tick",
                                totals.items_per_operation(),
                                totals.operation_tick_delay(),
                                totals.fluid_per_tick()
                            ));
                        }
                        let stuffed = read_stuffed(&data, face);
                        if !stuffed.is_empty() {
                            filter_lines
                                .push_str(&format!("; stuffed {name}: {}", stuffed.readout()));
                        }
                    }
                }
                filter_lines.push_str(&rate_lines);
                filter_lines.push_str(&format!("; blacklist {blocked}"));
                match medium {
                    Medium::Item => feedback(
                        host,
                        &format!(
                            "{title} at {},{},{}: extractors {extractors}; attractors \
                             {attractors}; inhibitors {inhibitors}{filter_lines}; \
                             {ITEMS_PER_OPERATION} items every {OPERATION_TICK_DELAY} ticks",
                            pos[0], pos[1], pos[2]
                        ),
                    ),
                    Medium::Fluid => {
                        let tank = read_tank(&data);
                        feedback(
                            host,
                            &format!(
                                "{title} at {},{},{}: extractors {extractors}; attractors \
                                 {attractors}; inhibitors {inhibitors}{filter_lines}; tank {} mB \
                                 of {}",
                                pos[0],
                                pos[1],
                                pos[2],
                                tank.amount(),
                                tank.fluid().unwrap_or("nothing")
                            ),
                        );
                    }
                }
            }
            "debug" => {
                // The debug tool's readout at a named pipe: the same lines the
                // item prints on a right-click, for a harness that cannot aim
                // at the pipe's face.
                let medium = if let Some(block) = level.block(host, pos)
                    && block.id(host) == FLUID_PIPE
                {
                    Medium::Fluid
                } else {
                    Medium::Item
                };
                match debug_lines_at(host, level, pos, medium) {
                    Some(lines) => feedback(host, &lines.join("\n")),
                    None => feedback(host, "Modern Dynamics: no pipe there."),
                }
            }
            _ => {
                // Defence in depth: the tree already refuses a usage below its level, but a
                // merged command tree is not a guarantee this body should rely on.
                if !may_administer(event.source.permission().level()) {
                    feedback(
                        host,
                        &format!(
                            "Modern Dynamics: /moderndynamics {action} needs an operator (permission level {ADMIN_LEVEL})."
                        ),
                    );
                    return Flow::Cancel;
                }
                let Some(CommandArgumentValue::String(side)) = invocation.argument("side") else {
                    feedback(
                        host,
                        "Usage: /moderndynamics attach <x> <y> <z> <side> [extractor|attractor], detach <x> <y> <z> <side>",
                    );
                    return Flow::Cancel;
                };
                let Some(face) = face_named(&side.to_lowercase()) else {
                    feedback(
                        host,
                        &format!("Unknown side '{side}': down, up, north, south, west or east."),
                    );
                    return Flow::Cancel;
                };
                if action == "filter" {
                    // No item argument is the `clear` usage: the tree only
                    // offers one without it under the `clear` literal.
                    let item = match invocation.argument("item") {
                        Some(CommandArgumentValue::Item(stack)) => Some(stack),
                        None => None,
                        Some(_) => {
                            feedback(
                                host,
                                "Usage: /moderndynamics filter <x> <y> <z> <side> <item> [whitelist|blacklist]",
                            );
                            return Flow::Cancel;
                        }
                    };
                    let mode = match invocation.argument("mode") {
                        None => FilterMode::Whitelist,
                        Some(CommandArgumentValue::String(word)) => {
                            match FilterMode::named(&word.to_lowercase()) {
                                Some(mode) => mode,
                                None => {
                                    feedback(
                                        host,
                                        &format!(
                                            "Unknown filter mode '{word}': whitelist or blacklist."
                                        ),
                                    );
                                    return Flow::Cancel;
                                }
                            }
                        }
                        Some(_) => {
                            feedback(host, "Usage: the filter mode is whitelist or blacklist.");
                            return Flow::Cancel;
                        }
                    };
                    match set_filter_command(host, level, pos, face, item, mode) {
                        Ok(line) | Err(line) => feedback(host, &line),
                    }
                    return Flow::Cancel;
                }
                if action == "mode" {
                    let mode = match invocation.argument("mode") {
                        Some(CommandArgumentValue::String(word)) => {
                            match RedstoneMode::named(&word.to_lowercase()) {
                                Some(mode) => mode,
                                None => {
                                    feedback(
                                        host,
                                        &format!(
                                            "Unknown redstone mode '{word}': ignored, high or low."
                                        ),
                                    );
                                    return Flow::Cancel;
                                }
                            }
                        }
                        _ => {
                            feedback(
                                host,
                                "Usage: /moderndynamics mode <x> <y> <z> <side> <ignored|high|low>",
                            );
                            return Flow::Cancel;
                        }
                    };
                    match set_redstone_mode_command(host, level, pos, face, mode) {
                        Ok(line) | Err(line) => feedback(host, &line),
                    }
                    return Flow::Cancel;
                }
                if action == "max" {
                    let count = match invocation.argument("count") {
                        Some(CommandArgumentValue::Integer(value)) => *value,
                        _ => {
                            feedback(
                                host,
                                "Usage: /moderndynamics max <x> <y> <z> <side> <count>",
                            );
                            return Flow::Cancel;
                        }
                    };
                    match set_max_items_command(host, level, pos, face, count) {
                        Ok(line) | Err(line) => feedback(host, &line),
                    }
                    return Flow::Cancel;
                }
                if action == "upgrade" {
                    // No item argument is the `clear` usage: the tree only offers one
                    // without it under the `clear` literal.
                    match invocation.argument("item") {
                        Some(CommandArgumentValue::Item(stack)) => {
                            let item = stack.item().id(host);
                            let amount = match invocation.argument("count") {
                                Some(CommandArgumentValue::Integer(count)) => {
                                    u32::try_from(*count).ok()
                                }
                                None => Some(1),
                                Some(_) => None,
                            };
                            let Some(amount) = amount else {
                                feedback(
                                    host,
                                    "Usage: /moderndynamics upgrade <x> <y> <z> <side> <item> [count]",
                                );
                                return Flow::Cancel;
                            };
                            match add_upgrade_command(host, level, pos, face, &item, amount) {
                                Ok(line) | Err(line) => feedback(host, &line),
                            }
                        }
                        None => match clear_upgrades_command(host, level, pos, face) {
                            Ok(line) | Err(line) => feedback(host, &line),
                        },
                        Some(_) => {
                            feedback(
                                host,
                                "Usage: /moderndynamics upgrade <x> <y> <z> <side> <item> [count]",
                            );
                        }
                    }
                    return Flow::Cancel;
                }
                if action == "maxinv" {
                    let count = match invocation.argument("count") {
                        Some(CommandArgumentValue::Integer(value)) => *value,
                        _ => {
                            feedback(
                                host,
                                "Usage: /moderndynamics maxinv <x> <y> <z> <side> <count>",
                            );
                            return Flow::Cancel;
                        }
                    };
                    let max = match u32::try_from(count).ok().and_then(MaxInInventory::named) {
                        Some(max) => max,
                        None => {
                            feedback(
                                host,
                                &format!(
                                    "Modern Dynamics: the max in inventory is 0 (infinite) to {} items.",
                                    i32::MAX
                                ),
                            );
                            return Flow::Cancel;
                        }
                    };
                    match set_max_in_inventory_command(host, level, pos, face, max) {
                        Ok(line) | Err(line) => feedback(host, &line),
                    }
                    return Flow::Cancel;
                }
                if action == "route" {
                    let mode = match invocation.argument("mode") {
                        Some(CommandArgumentValue::String(word)) => {
                            match RoutingMode::named(&word.to_lowercase()) {
                                Some(mode) => mode,
                                None => {
                                    feedback(
                                        host,
                                        &format!(
                                            "Unknown routing mode '{word}': closest, furthest, random or round_robin."
                                        ),
                                    );
                                    return Flow::Cancel;
                                }
                            }
                        }
                        _ => {
                            feedback(
                                host,
                                "Usage: /moderndynamics route <x> <y> <z> <side> <closest|furthest|random|round_robin>",
                            );
                            return Flow::Cancel;
                        }
                    };
                    match set_routing_mode_command(host, level, pos, face, mode) {
                        Ok(line) | Err(line) => feedback(host, &line),
                    }
                    return Flow::Cancel;
                }
                if action == "oversend" {
                    let mode = match invocation.argument("mode") {
                        Some(CommandArgumentValue::String(word)) => {
                            match Oversending::named(&word.to_lowercase()) {
                                Some(mode) => mode,
                                None => {
                                    feedback(
                                        host,
                                        &format!(
                                            "Unknown oversending mode '{word}': allow or prevent."
                                        ),
                                    );
                                    return Flow::Cancel;
                                }
                            }
                        }
                        _ => {
                            feedback(
                                host,
                                "Usage: /moderndynamics oversend <x> <y> <z> <side> <allow|prevent>",
                            );
                            return Flow::Cancel;
                        }
                    };
                    match set_oversending_command(host, level, pos, face, mode) {
                        Ok(line) | Err(line) => feedback(host, &line),
                    }
                    return Flow::Cancel;
                }
                if action == "nbt" {
                    let mode = match invocation.argument("mode") {
                        Some(CommandArgumentValue::String(word)) => {
                            match FilterNbt::named(&word.to_lowercase()) {
                                Some(mode) => mode,
                                None => {
                                    feedback(
                                        host,
                                        &format!(
                                            "Unknown NBT filter mode '{word}': respect or ignore."
                                        ),
                                    );
                                    return Flow::Cancel;
                                }
                            }
                        }
                        _ => {
                            feedback(
                                host,
                                "Usage: /moderndynamics nbt <x> <y> <z> <side> <respect|ignore>",
                            );
                            return Flow::Cancel;
                        }
                    };
                    match set_filter_nbt_command(host, level, pos, face, mode) {
                        Ok(line) | Err(line) => feedback(host, &line),
                    }
                    return Flow::Cancel;
                }
                if action == "damage" {
                    let mode = match invocation.argument("mode") {
                        Some(CommandArgumentValue::String(word)) => {
                            match FilterDamage::named(&word.to_lowercase()) {
                                Some(mode) => mode,
                                None => {
                                    feedback(
                                        host,
                                        &format!(
                                            "Unknown damage filter mode '{word}': respect or ignore."
                                        ),
                                    );
                                    return Flow::Cancel;
                                }
                            }
                        }
                        _ => {
                            feedback(
                                host,
                                "Usage: /moderndynamics damage <x> <y> <z> <side> <respect|ignore>",
                            );
                            return Flow::Cancel;
                        }
                    };
                    match set_filter_damage_command(host, level, pos, face, mode) {
                        Ok(line) | Err(line) => feedback(host, &line),
                    }
                    return Flow::Cancel;
                }
                if action == "mod" {
                    let mode = match invocation.argument("mode") {
                        Some(CommandArgumentValue::String(word)) => {
                            match FilterMod::named(&word.to_lowercase()) {
                                Some(mode) => mode,
                                None => {
                                    feedback(
                                        host,
                                        &format!(
                                            "Unknown mod filter mode '{word}': ignore or include_all."
                                        ),
                                    );
                                    return Flow::Cancel;
                                }
                            }
                        }
                        _ => {
                            feedback(
                                host,
                                "Usage: /moderndynamics mod <x> <y> <z> <side> <ignore|include_all>",
                            );
                            return Flow::Cancel;
                        }
                    };
                    match set_filter_mod_command(host, level, pos, face, mode) {
                        Ok(line) | Err(line) => feedback(host, &line),
                    }
                    return Flow::Cancel;
                }
                if action == "similar" {
                    let mode = match invocation.argument("mode") {
                        Some(CommandArgumentValue::String(word)) => {
                            match FilterSimilar::named(&word.to_lowercase()) {
                                Some(mode) => mode,
                                None => {
                                    feedback(
                                        host,
                                        &format!(
                                            "Unknown similar filter mode '{word}': ignore or include."
                                        ),
                                    );
                                    return Flow::Cancel;
                                }
                            }
                        }
                        _ => {
                            feedback(
                                host,
                                "Usage: /moderndynamics similar <x> <y> <z> <side> <ignore|include>",
                            );
                            return Flow::Cancel;
                        }
                    };
                    match set_filter_similar_command(host, level, pos, face, mode) {
                        Ok(line) | Err(line) => feedback(host, &line),
                    }
                    return Flow::Cancel;
                }
                // `attach` without a kind is the extractor, as the extractor-only slice's
                // form always meant; `detach` clears whatever the side carries.
                let kind = if action == "attach" {
                    match invocation.argument("kind") {
                        None => Some(AttachmentKind::Extractor),
                        Some(CommandArgumentValue::String(word)) => {
                            let named = AttachmentKind::named(&word.to_lowercase());
                            if named.is_none() {
                                feedback(
                                    host,
                                    &format!(
                                        "Unknown attachment '{word}': extractor, attractor, filter or inhibitor."
                                    ),
                                );
                                return Flow::Cancel;
                            }
                            named
                        }
                        Some(_) => {
                            feedback(
                                host,
                                "Usage: /moderndynamics attach <x> <y> <z> <side> [extractor|attractor|filter|inhibitor]",
                            );
                            return Flow::Cancel;
                        }
                    }
                } else {
                    None
                };
                if !set_attachment_command(host, level, pos, face, kind, attach_payer(event)) {
                    feedback(
                        host,
                        "Modern Dynamics: no item pipe there, or the attachment item is not in hand.",
                    );
                    return Flow::Cancel;
                }
                // A removed or replaced attachment hands back what it was holding.
                let carried = take_stuffed(host, level, pos, face);
                if let Some(player) = attach_payer(event) {
                    refund_stuffed(host, player, &carried);
                }
                feedback(
                    host,
                    &format!(
                        "Item Pipe: {} on the {} side {}",
                        kind.unwrap_or(AttachmentKind::Extractor).name(),
                        FACE_NAMES[face],
                        if kind.is_some() { "on" } else { "off" }
                    ),
                );
            }
        }
        Flow::Cancel
    }
}

/// Who pays for an `/moderndynamics attach`: the acting player's main hand, or nobody when the
/// source has no hand (the console, a command block, a function). The administrative path is an
/// operator's, so its write is the write `/setblock` makes; the item is still the player's cost
/// when a player is the one attaching, exactly as the right-click path charges it.
fn attach_payer(event: &RunModCommandEvent<'_>) -> Option<u128> {
    match event.source {
        mod_api::CommandSource::Player { player, .. } => Some(player.uuid()),
        _ => None,
    }
}

/// Set one side to `kind`, or clear it, from a command: an `attach` from a player takes that
/// kind's item from the player's main hand inside the same transaction as the mask write (so a
/// refused placement never eats an item, and a lost item never leaves a free attachment behind).
/// `detach` costs nothing and never returns the item, as upstream's wrench takes it off.
fn set_attachment_command(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
    kind: Option<AttachmentKind>,
    payer: Option<u128>,
) -> bool {
    let Some(kind) = kind else {
        return set_attachment(host, level, pos, face, None, false);
    };
    let Some(player) = payer else {
        // No hand: the console's own path costs nothing, as `/setblock` does.
        return set_attachment(host, level, pos, face, Some(kind), false);
    };
    let Some(id) = Identifier::parse_namespaced(item_of(kind)) else {
        return false;
    };
    let Some(key) = host.item_key(&id) else {
        return false;
    };
    let resource = ItemResource::of(&ItemStack::of(key));
    let place = ItemPlace::PlayerHand {
        player,
        hand: Hand::Main,
    };
    host.transaction(|host, tx| {
        if place.extract(host, tx, &resource, 1) == 0 {
            return Err(());
        }
        if set_attachment(host, level, pos, face, Some(kind), false) {
            Ok(())
        } else {
            Err(())
        }
    })
    .is_ok()
}

/// Configure one side's filter from `/moderndynamics filter`: the side gets a
/// filter attachment if it has none, and its list gains `item` (or is emptied
/// when it is `None`, the `clear` usage) under `mode`. Answers the readout line,
/// or why nothing was written.
fn set_filter_command(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
    item: Option<&ItemStack>,
    mode: FilterMode,
) -> Result<String, String> {
    let Some(entity) = pipe_at(host, level, pos, None) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    let Some(mut data) = entity.data(host) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    let current = read_attachments(&data);
    match current.kind(face) {
        Some(AttachmentKind::Filter) | None => {}
        Some(other) => {
            return Err(format!(
                "Modern Dynamics: the {} side carries an {}; detach it first.",
                FACE_NAMES[face],
                other.name()
            ));
        }
    }
    let attachments = current.with(face, Some(AttachmentKind::Filter));
    // A side's filter slots are what its upgrades allow (at least the base three).
    let saved = upgrades_at(&data, face);
    let size = upgrade_totals(host, &saved).filter_size();
    let mut filters = filters_at_entity(host, entity);
    let mut filter = filters.get(face).clone();
    let listed = filter.items().len();
    match item {
        None => filter.clear(),
        Some(stack) => {
            filter.set_mode(mode);
            let id = stack.item().id(&*host);
            if listed >= size
                || !filter.add_variant(&id, nbt_signature(stack).as_deref(), damage_of(stack))
            {
                return Err(format!(
                    "Modern Dynamics: '{id}' is already listed or the filter is full."
                ));
            }
        }
    }
    filters.set(face, filter);
    write_attachments(&mut data, &attachments);
    put_mode(&mut data, face, filters.get(face).mode());
    if entity.replace_data(host, data).is_err() {
        return Err("Modern Dynamics: the filter could not be saved.".to_string());
    }
    // The side's filter slots are its list (the screen shows the same slots): a
    // listed stack goes to the slot after the list, a clear empties the row. The
    // other slots are left alone, so a component-bearing entry keeps its stack.
    let written = host
        .transaction(|host, tx| {
            match item {
                None => {
                    for index in 0..MAX_FILTER as usize {
                        if entity
                            .set_item_slot(host, tx, side_slot(face, index) as u32, None)
                            .is_err()
                        {
                            return Err(());
                        }
                    }
                }
                Some(stack) => {
                    let stack = (*stack).clone();
                    if entity
                        .set_item_slot(host, tx, side_slot(face, listed) as u32, Some(stack))
                        .is_err()
                    {
                        return Err(());
                    }
                }
            }
            Ok(())
        })
        .is_ok();
    if !written {
        return Err("Modern Dynamics: the filter could not be saved.".to_string());
    }
    Ok(format!(
        "Item Pipe at {},{},{}: filter {}: {}",
        pos[0],
        pos[1],
        pos[2],
        FACE_NAMES[face],
        filters.get(face).readout()
    ))
}

/// Write one attached side's saved redstone mode from `/moderndynamics mode`
/// (the write path for what the screen's mode setting does). The setting belongs
/// to the attachment, so a bare side is refused by name. Answers the readout
/// line, or why nothing was written.
fn set_redstone_mode_command(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
    mode: RedstoneMode,
) -> Result<String, String> {
    let Some(entity) = pipe_at(host, level, pos, None) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    let Some(mut data) = entity.data(host) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    if !read_attachments(&data).has(face) {
        return Err(format!(
            "Modern Dynamics: the {} side carries no attachment.",
            FACE_NAMES[face]
        ));
    }
    put_redstone_mode(&mut data, face, mode);
    if entity.replace_data(host, data).is_err() {
        return Err("Modern Dynamics: the redstone mode could not be saved.".to_string());
    }
    Ok(format!(
        "Item Pipe at {},{},{}: redstone {}: {}",
        pos[0],
        pos[1],
        pos[2],
        FACE_NAMES[face],
        mode.name()
    ))
}

/// Write one attached side's saved max-items setting from `/moderndynamics max`
/// (the write path for what the screen's max-items buttons set). The setting
/// belongs to the attachment, so a bare side is refused by name. Answers the
/// readout line, or why nothing was written.
fn set_max_items_command(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
    count: i32,
) -> Result<String, String> {
    let Some(entity) = pipe_at(host, level, pos, None) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    let Some(mut data) = entity.data(host) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    if !read_attachments(&data).has(face) {
        return Err(format!(
            "Modern Dynamics: the {} side carries no attachment.",
            FACE_NAMES[face]
        ));
    }
    // The side's upgrades set the most it can ask for (upstream's
    // `getMaxItemsExtractedMaximum` = `getItemsPerOperation()`).
    let ceiling = upgrade_totals(host, &upgrades_at(&data, face)).items_per_operation();
    let named = u32::try_from(count).ok().and_then(MaxItems::named);
    let Some(max) = named.filter(|max| max.count() <= ceiling) else {
        return Err(format!(
            "Modern Dynamics: the max is 1 to {ceiling} items on this side (its upgrades set the ceiling)."
        ));
    };
    put_max_items(&mut data, face, max);
    if entity.replace_data(host, data).is_err() {
        return Err("Modern Dynamics: the max-items setting could not be saved.".to_string());
    }
    Ok(format!(
        "Item Pipe at {},{},{}: max {}: {}",
        pos[0],
        pos[1],
        pos[2],
        FACE_NAMES[face],
        max.readout(ceiling)
    ))
}

/// Write one attached side's upgrade stacks from `/moderndynamics upgrade` (the
/// write path for what the screen's upgrade panel takes). The stacks belong to
/// the attachment, so a bare side is refused by name. Answers the readout line,
/// or why nothing was written.
fn add_upgrade_command(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
    item: &str,
    amount: u32,
) -> Result<String, String> {
    let Some(entity) = pipe_at(host, level, pos, None) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    let Some(mut data) = entity.data(host) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    if !read_attachments(&data).has(face) {
        return Err(format!(
            "Modern Dynamics: the {} side carries no attachment.",
            FACE_NAMES[face]
        ));
    }
    let kind = upgrade_type(&*host, item);
    if kind.slot_limit == 0 {
        return Err(format!("Modern Dynamics: '{item}' is not an upgrade item."));
    }
    let mut upgrades = upgrades_at(&data, face);
    let took = upgrades.insert(item, amount, kind.slot_limit);
    if took == 0 {
        return Err(format!(
            "Modern Dynamics: '{item}' is full or has no free upgrade slot."
        ));
    }
    write_upgrades(&mut data, face, &upgrades);
    // The saved lists are the readout's mirror: write the data first, then the
    // screen's upgrade slots (a data load replaces the block entity, so the
    // slots go last, as the filter command does).
    if entity.replace_data(host, data).is_err() {
        return Err("Modern Dynamics: the upgrade could not be saved.".to_string());
    }
    let mut stacks: [Option<ItemStack>; UPGRADE_SLOTS] = Default::default();
    for (index, (id, count)) in upgrades.entries().iter().enumerate() {
        let Some(id) = Identifier::parse_namespaced(id) else {
            continue;
        };
        let Some(key) = host.item_key(&id) else {
            continue;
        };
        let Some(stack) = ItemStack::new(key, *count) else {
            continue;
        };
        stacks[index] = Some(stack);
    }
    let written = host
        .transaction(|host, tx| {
            for (index, stack) in stacks.into_iter().enumerate() {
                if entity
                    .set_item_slot(host, tx, upgrade_slot(face, index) as u32, stack)
                    .is_err()
                {
                    return Err(());
                }
            }
            Ok(())
        })
        .is_ok();
    if !written {
        return Err("Modern Dynamics: the upgrade could not be saved.".to_string());
    }
    Ok(format!(
        "Item Pipe at {},{},{}: upgrade {}: {}",
        pos[0],
        pos[1],
        pos[2],
        FACE_NAMES[face],
        upgrades.readout()
    ))
}

/// Empty one attached side's upgrade stacks from `/moderndynamics upgrade clear`.
fn clear_upgrades_command(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
) -> Result<String, String> {
    let Some(entity) = pipe_at(host, level, pos, None) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    let Some(mut data) = entity.data(host) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    if !read_attachments(&data).has(face) {
        return Err(format!(
            "Modern Dynamics: the {} side carries no attachment.",
            FACE_NAMES[face]
        ));
    }
    write_upgrades(&mut data, face, &Upgrades::new());
    // The data first, then the screen's upgrade slots (a data load replaces the
    // block entity, so the slots go last).
    if entity.replace_data(host, data).is_err() {
        return Err("Modern Dynamics: the upgrades could not be saved.".to_string());
    }
    let emptied = host
        .transaction(|host, tx| {
            for index in 0..UPGRADE_SLOTS {
                if entity
                    .set_item_slot(host, tx, upgrade_slot(face, index) as u32, None)
                    .is_err()
                {
                    return Err(());
                }
            }
            Ok(())
        })
        .is_ok();
    if !emptied {
        return Err("Modern Dynamics: the upgrades could not be saved.".to_string());
    }
    Ok(format!(
        "Item Pipe at {},{},{}: upgrade {}: none",
        pos[0], pos[1], pos[2], FACE_NAMES[face]
    ))
}

/// Write one attached side's saved max-in-inventory setting from
/// `/moderndynamics maxinv` (the write path for what the screen's other
/// max-items buttons set). The setting belongs to the attachment, so a bare
/// side is refused by name. Answers the readout line, or why nothing was written.
fn set_max_in_inventory_command(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
    max: MaxInInventory,
) -> Result<String, String> {
    let Some(entity) = pipe_at(host, level, pos, None) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    let Some(mut data) = entity.data(host) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    if !read_attachments(&data).has(face) {
        return Err(format!(
            "Modern Dynamics: the {} side carries no attachment.",
            FACE_NAMES[face]
        ));
    }
    put_max_in_inventory(&mut data, face, max);
    if entity.replace_data(host, data).is_err() {
        return Err("Modern Dynamics: the max in inventory could not be saved.".to_string());
    }
    Ok(format!(
        "Item Pipe at {},{},{}: maxinv {}: {}",
        pos[0],
        pos[1],
        pos[2],
        FACE_NAMES[face],
        max.readout()
    ))
}

/// Write one attached side's saved routing mode from `/moderndynamics route`
/// (the write path for what the screen's routing cycle button sets). The setting
/// belongs to the attachment, so a bare side is refused by name. Answers the
/// readout line, or why nothing was written.
fn set_routing_mode_command(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
    mode: RoutingMode,
) -> Result<String, String> {
    let Some(entity) = pipe_at(host, level, pos, None) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    let Some(mut data) = entity.data(host) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    if !read_attachments(&data).has(face) {
        return Err(format!(
            "Modern Dynamics: the {} side carries no attachment.",
            FACE_NAMES[face]
        ));
    }
    // The modes beyond the default need the advanced behaviour upgrade
    // (upstream `getRoutingMode` answers CLOSEST without it).
    let advanced = upgrade_totals(host, &upgrades_at(&data, face)).advanced_behavior();
    if mode != RoutingMode::Closest && !advanced {
        return Err(
            "Modern Dynamics: the other routing modes need the advanced behaviour upgrade."
                .to_string(),
        );
    }
    put_routing_mode(&mut data, face, mode);
    if entity.replace_data(host, data).is_err() {
        return Err("Modern Dynamics: the routing mode could not be saved.".to_string());
    }
    Ok(format!(
        "Item Pipe at {},{},{}: route {}: {}",
        pos[0],
        pos[1],
        pos[2],
        FACE_NAMES[face],
        mode.name()
    ))
}

/// Write one attached side's saved oversending setting from
/// `/moderndynamics oversend` (the write path for what the screen's oversending
/// cycle button sets). The setting belongs to the attachment and is honoured
/// only while its upgrades allow the advanced behaviour, so a bare side or a
/// non-default setting without the upgrade is refused by name. Answers the
/// readout line, or why nothing was written.
fn set_oversending_command(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
    mode: Oversending,
) -> Result<String, String> {
    let Some(entity) = pipe_at(host, level, pos, None) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    let Some(mut data) = entity.data(host) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    if !read_attachments(&data).has(face) {
        return Err(format!(
            "Modern Dynamics: the {} side carries no attachment.",
            FACE_NAMES[face]
        ));
    }
    let advanced = upgrade_totals(host, &upgrades_at(&data, face)).advanced_behavior();
    if mode == Oversending::Allow && !advanced {
        return Err(
            "Modern Dynamics: oversending needs the advanced behaviour upgrade.".to_string(),
        );
    }
    put_oversending(&mut data, face, mode);
    if entity.replace_data(host, data).is_err() {
        return Err("Modern Dynamics: the oversending setting could not be saved.".to_string());
    }
    Ok(format!(
        "Item Pipe at {},{},{}: oversend {}: {}",
        pos[0],
        pos[1],
        pos[2],
        FACE_NAMES[face],
        mode.name()
    ))
}

/// Write one attached side's saved NBT matching mode from `/moderndynamics nbt`
/// (the write path for what the screen's NBT cycle button sets). The setting is
/// honoured only while the side's upgrades allow the advanced behaviour, so a
/// bare side or `ignore` without the upgrade is refused by name. Answers the
/// readout line, or why nothing was written.
fn set_filter_nbt_command(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
    mode: FilterNbt,
) -> Result<String, String> {
    let Some(entity) = pipe_at(host, level, pos, None) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    let Some(mut data) = entity.data(host) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    if !read_attachments(&data).has(face) {
        return Err(format!(
            "Modern Dynamics: the {} side carries no attachment.",
            FACE_NAMES[face]
        ));
    }
    let advanced = upgrade_totals(host, &upgrades_at(&data, face)).advanced_behavior();
    if mode == FilterNbt::Ignore && !advanced {
        return Err(
            "Modern Dynamics: the NBT filter mode needs the advanced behaviour upgrade."
                .to_string(),
        );
    }
    put_filter_nbt(&mut data, face, mode);
    if entity.replace_data(host, data).is_err() {
        return Err("Modern Dynamics: the NBT filter mode could not be saved.".to_string());
    }
    Ok(format!(
        "Item Pipe at {},{},{}: nbt {}: {}",
        pos[0],
        pos[1],
        pos[2],
        FACE_NAMES[face],
        mode.name()
    ))
}

/// Write one attached side's saved damage matching mode from
/// `/moderndynamics damage` (the write path for what the screen's damage cycle
/// button sets). Like the NBT mode it is honoured only while the side's upgrades
/// allow the advanced behaviour, so `ignore` without the upgrade is refused by
/// name. Answers the readout line, or why nothing was written.
fn set_filter_damage_command(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
    mode: FilterDamage,
) -> Result<String, String> {
    let Some(entity) = pipe_at(host, level, pos, None) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    let Some(mut data) = entity.data(host) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    if !read_attachments(&data).has(face) {
        return Err(format!(
            "Modern Dynamics: the {} side carries no attachment.",
            FACE_NAMES[face]
        ));
    }
    let advanced = upgrade_totals(host, &upgrades_at(&data, face)).advanced_behavior();
    if mode == FilterDamage::Ignore && !advanced {
        return Err(
            "Modern Dynamics: the damage filter mode needs the advanced behaviour upgrade."
                .to_string(),
        );
    }
    put_filter_damage(&mut data, face, mode);
    if entity.replace_data(host, data).is_err() {
        return Err("Modern Dynamics: the damage filter mode could not be saved.".to_string());
    }
    Ok(format!(
        "Item Pipe at {},{},{}: damage {}: {}",
        pos[0],
        pos[1],
        pos[2],
        FACE_NAMES[face],
        mode.name()
    ))
}

/// Write one attached side's saved mod matching mode from `/moderndynamics mod`
/// (the write path for what the screen's mod cycle button sets). Like the NBT and
/// damage modes it is honoured only while the side's upgrades allow the advanced
/// behaviour, so `include_all` without the upgrade is refused by name. Answers the
/// readout line, or why nothing was written.
fn set_filter_mod_command(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
    mode: FilterMod,
) -> Result<String, String> {
    let Some(entity) = pipe_at(host, level, pos, None) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    let Some(mut data) = entity.data(host) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    if !read_attachments(&data).has(face) {
        return Err(format!(
            "Modern Dynamics: the {} side carries no attachment.",
            FACE_NAMES[face]
        ));
    }
    let advanced = upgrade_totals(host, &upgrades_at(&data, face)).advanced_behavior();
    if mode == FilterMod::IncludeAll && !advanced {
        return Err(
            "Modern Dynamics: the mod filter mode needs the advanced behaviour upgrade."
                .to_string(),
        );
    }
    put_filter_mod(&mut data, face, mode);
    if entity.replace_data(host, data).is_err() {
        return Err("Modern Dynamics: the mod filter mode could not be saved.".to_string());
    }
    Ok(format!(
        "Item Pipe at {},{},{}: mod {}: {}",
        pos[0],
        pos[1],
        pos[2],
        FACE_NAMES[face],
        mode.name()
    ))
}

/// Write one attached side's saved similar matching mode from
/// `/moderndynamics similar` (the write path for what the screen's similar cycle
/// button sets). Like the other matching modes it is honoured only while the
/// side's upgrades allow the advanced behaviour, so `include` without the
/// upgrade is refused by name. Answers the readout line, or why nothing was
/// written.
fn set_filter_similar_command(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Face,
    mode: FilterSimilar,
) -> Result<String, String> {
    let Some(entity) = pipe_at(host, level, pos, None) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    let Some(mut data) = entity.data(host) else {
        return Err("Modern Dynamics: no pipe there.".to_string());
    };
    if !read_attachments(&data).has(face) {
        return Err(format!(
            "Modern Dynamics: the {} side carries no attachment.",
            FACE_NAMES[face]
        ));
    }
    let advanced = upgrade_totals(host, &upgrades_at(&data, face)).advanced_behavior();
    if mode == FilterSimilar::Include && !advanced {
        return Err(
            "Modern Dynamics: the similar filter mode needs the advanced behaviour upgrade."
                .to_string(),
        );
    }
    put_filter_similar(&mut data, face, mode);
    if entity.replace_data(host, data).is_err() {
        return Err("Modern Dynamics: the similar filter mode could not be saved.".to_string());
    }
    Ok(format!(
        "Item Pipe at {},{},{}: similar {}: {}",
        pos[0],
        pos[1],
        pos[2],
        FACE_NAMES[face],
        mode.name()
    ))
}
