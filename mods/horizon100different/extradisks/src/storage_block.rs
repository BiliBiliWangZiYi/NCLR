//! The 1024k storage block: its saved compound, and what a player does with it.
//!
//! The block is a block entity of the type this mod declares in `register`
//! (`extradisks:item_storage`, held by `extradisks:1024k_item_storage_block`).
//! Its storage lives in the saved compound under one key, as the list of lines
//! [`Storage::encode`] makes; the engine saves and reloads that compound with the
//! chunk, which is what keeps the contents across a relaunch.
//!
//! Upstream the block is a Refined Storage network node with a GUI. This port has
//! no network, so its interface is the menu the block opens (an insert slot
//! beside a storage list of take-only slots), the `/extradisks` commands, and
//! the break (the contents travel on the item). The capacity rule, the resource
//! identity and the encoding are [`crate::runtime`]'s; this module only moves
//! them in and out of the game.

use std::sync::{Mutex, OnceLock};

use mod_api::client::widgets::{Outcome, TextField, WidgetId, Widgets};
use mod_api::{
    AnalogOutputEvent, BlockDropsEvent, BlockEntityPart, BlockEntityTickEvent,
    BlockEntityTickReply, BlockEntityTicksEvent, BlockKey, BlockPart, BlockSide, ClientHost,
    ClientTickPreEvent, Compound, DrawContext, Flow, Hand, HasAnalogOutputEvent, Host,
    IPayloadContext, ItemKey, ItemPart, ItemResource, ItemStack, LevelHost, LevelRef,
    MenuButtonEvent, ModContainer, ModContainerViewersEvent, OnBlockPlacedByEvent,
    PAYLOAD_DECODE_BUDGET, PayloadBytes, PayloadId, PlayerRef, ResourceHandler, Screen,
    ScreenCharTypedPreEvent, ScreenClickEvent, ScreenDrawEvent, ScreenEvent,
    ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent, ServerHost, Tag, Text, Transaction,
    encode_payload,
};
use mod_api::{MenuContainer, MenuPart};
use mod_api::{MenuSlotContext, MenuSlotPickupEvent, MenuSlotRulesEvent};

use crate::codec;
use crate::format::grouped;
use crate::runtime::{self, Resource, Storage, Variant};

/// The saved compound key a storage block's contents live under.
pub const SAVED_KEY: &str = "ExtradisksStorage";
/// The saved compound key the storage menu's page lives under (0-based): the
/// page is the block's, kept across a close, a save and a relaunch.
pub const PAGE_KEY: &str = "ExtradisksPage";
/// The saved compound key of the page whose offers sit in the list slots: the
/// offers are out of the storage, so returning them at their places needs the
/// page they were made for.
const OFFERED_KEY: &str = "ExtradisksOfferedPage";
/// The saved compound key of the menu's search filter: the box's text, kept
/// while a player has the menu open and dropped when the last one closes.
pub const FILTER_KEY: &str = "ExtradisksFilter";
/// The saved compound key of the filter the list's offers were made under: a
/// changed filter re-makes them, as a changed page does.
const OFFERED_FILTER_KEY: &str = "ExtradisksOfferedFilter";
/// The saved compound key of the menu's sort mode (see [`runtime::SortMode`]):
/// like the page it is the block's, kept across a close and a relaunch.
pub const SORT_KEY: &str = "ExtradisksSort";
/// The saved compound key of the sort the list's offers were made under: a
/// changed mode re-makes them, as a changed filter does.
const OFFERED_SORT_KEY: &str = "ExtradisksOfferedSort";
/// The saved compound key of where each offer sat in the storage when it was
/// taken: returning the offers in reverse puts the storage's order back.
const ORIGINS_KEY: &str = "ExtradisksOfferOrigins";
/// The payload a typed filter travels to the server in: its body is
/// `"<x> <y> <z> <filter>"` for the String codec.
pub const SEARCH_PAYLOAD: &str = "extradisks:search";
/// The search box in the screen's own pixels, on the insert slot's row between
/// it and the sort button.
const SEARCH_RECT: [f32; 4] = [28.0, 18.0, 60.0, 14.0];
/// The search box's longest filter, in characters.
const SEARCH_MAX: usize = 32;
/// The sort button in the screen's own pixels, between the search box and the
/// page arrows: a press cycles the list's order.
const SORT_RECT: [f32; 4] = [92.0, 18.0, 18.0, 14.0];
/// The block-state property the storage's comparator signal is published in.
/// `analog_output` is handed only a `LevelHost`, which has no block-entity
/// lookup (that is on `Host`), so the signal must travel in the state.
pub const SIGNAL_KEY: &str = "signal";
/// The block entity type id this mod declares in `register`; a carried payload is
/// tagged with it so vanilla's placement loads it only into this block entity.
pub const BE_TYPE_ID: &str = "extradisks:item_storage";
/// The vanilla component a dropped block's saved data travels in: placement reads it
/// back into the block entity (`BlockItem.updateCustomBlockEntityTag`).
const BLOCK_ENTITY_DATA: &str = "minecraft:block_entity_data";
/// The rungs this slice implements; everything else in the jar is a gap.
pub const RUNGS: [Variant; 8] = [
    Variant::K256,
    Variant::K1024,
    Variant::K4096,
    Variant::K16384,
    Variant::K65536,
    Variant::K262144,
    Variant::K1048576,
    Variant::Infinite,
];
/// The storage block items, resolved once in `register`: `block_drops` runs with a
/// read-only level host that cannot name an item.
static BLOCK_ITEMS: OnceLock<Vec<(Variant, ItemKey)>> = OnceLock::new();

/// The block id at `pos`, none when it is not loaded.
pub fn block_id_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    if !level.is_loaded(host, pos) {
        return None;
    }
    let block: BlockKey = level.block(host, pos)?;
    Some(block.id(host))
}

/// The rung of the storage block at `pos`, none for any other block.
pub fn rung_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Variant> {
    let rung = Variant::from_block_id(&block_id_at(host, level, pos)?)?;
    RUNGS.contains(&rung).then_some(rung)
}

/// The storage a block entity's saved compound holds; empty when there is no
/// block entity or no saved key.
pub fn read(host: &dyn Host, level: LevelRef, pos: [i32; 3], rung: Variant) -> Storage {
    let saved = host
        .block_entity(level, pos)
        .and_then(|entity| entity.data(host))
        .map(|data| codec::saved_lines(Tag::from(&data).get(SAVED_KEY)))
        .unwrap_or_default();
    Storage::parse(runtime::capacity_for(rung), &saved)
}

/// Write a storage into a block entity's saved compound; an empty one keeps no
/// key at all, so a fresh block entity's compound stays empty.
pub fn write(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], storage: &Storage) {
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let Some(mut data) = entity.data(host) else {
        return;
    };
    if storage.is_empty() {
        data.retain(|key, _| key.to_string_lossy() != SAVED_KEY);
    } else {
        data.insert(SAVED_KEY.into(), codec::lines_tag(&storage.encode()));
    }
    // A stale handle (the block went away mid-interaction) writes nothing; the
    // storage then simply did not move, which the caller's feedback states.
    if entity.replace_data(host, data).is_ok() {
        publish_signal(host, level, pos, storage);
    }
}

/// Publish a storage's comparator signal into the block's [`SIGNAL_KEY`]
/// state property, which the state-only `analog_output` hook answers from.
/// `set_block_property` uses `Level.setBlock`'s UPDATE_ALL, so a changed state
/// tells comparators beside the block to read again.
fn publish_signal(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], storage: &Storage) {
    let signal = runtime::comparator_signal(storage.total(), storage.capacity()).to_string();
    if level.block_property(&*host, pos, SIGNAL_KEY).as_deref() == Some(signal.as_str()) {
        return;
    }
    let _ = host.set_block_property(pos, SIGNAL_KEY, &signal);
}

/// The resource a stack is: its item and its components, without its count.
/// Upstream's `ItemResource` is the same pair, which is why two named diamonds
/// are two resources.
pub fn resource_of(host: &dyn Host, stack: &ItemStack) -> Resource {
    let id = stack.item().id(host);
    let key = codec::component_key(stack.components().map(|components| components.as_nbt()));
    Resource::with_extra(id, key)
}

/// A stack of `resource` at `count`; none when the item id is unknown to this
/// world or `count` is zero.
pub fn stack_of(host: &dyn Host, resource: &Resource, count: u32) -> Option<ItemStack> {
    let id = mod_api::Identifier::parse(resource.id()).ok()?;
    let item = host.item_key(&id)?;
    let mut stack = ItemStack::new(item, count)?;
    if let Some(patch) = codec::patch(resource.extra()) {
        // A patch the game refuses leaves a plain stack: the resource is still
        // the item, only its decoration was damaged.
        let _ = stack.set_components(patch);
    }
    Some(stack)
}

/// The item's own stack size, at least one.
fn stack_size(host: &dyn Host, resource: &Resource) -> u32 {
    stack_of(host, resource, 1)
        .and_then(|stack| host.max_stack_size(stack.item()))
        .unwrap_or(1)
        .max(1)
}

/// Hand up to `count` of `resource` to `player`, answering how many were handed
/// over. `/give` semantics: what the inventory cannot hold is thrown at the
/// player's feet and stays theirs, so nothing is lost and the whole count counts
/// as given.
pub fn give(host: &mut dyn ServerHost, player: PlayerRef, resource: &Resource, count: u64) -> u64 {
    let per = u64::from(stack_size(host, resource));
    let mut given = 0;
    while given < count {
        let piece = (count - given).min(per);
        let Ok(piece) = u32::try_from(piece) else {
            break;
        };
        let Some(stack) = stack_of(host, resource, piece) else {
            break;
        };
        let asked = u64::from(stack.count());
        if player.give_stack(host, stack).is_err() {
            break;
        }
        given += asked;
    }
    given
}

/// `" … 1,048,576 free"` for a feedback line.
pub fn free_note(storage: &Storage) -> String {
    format!(
        "; {} of {} free",
        grouped(storage.free()),
        grouped(storage.capacity())
    )
}

/// The hand slot a click came from: the selected hotbar slot for the main hand,
/// 40 for the off hand.
pub fn hand_slot(host: &dyn Host, player: PlayerRef, hand: Hand) -> Option<u32> {
    if matches!(hand, Hand::Off) {
        return Some(40);
    }
    u32::try_from(player.selected_slot(host)?).ok()
}

/// Remember the item each storage block drops as: `block_drops` gets no game
/// host, so it cannot resolve an item id itself.
pub fn remember_items(items: &[(Variant, ItemKey)]) {
    let _ = BLOCK_ITEMS.set(items.to_vec());
}

/// The item `rung`'s storage block drops as, once `register` resolved it.
fn item_for(rung: Variant) -> Option<ItemKey> {
    BLOCK_ITEMS
        .get()?
        .iter()
        .find(|(stored, _)| *stored == rung)
        .map(|(_, item)| *item)
}

/// A broken storage block's item carries its contents (upstream's
/// `ExtraStorageBlockLootFunction`: the block item is a storage container). The
/// engine has already built the drops and removed the block entity; its saved data
/// is held through the event, so the drop is given the same
/// `minecraft:block_entity_data` payload vanilla's placement applies.
pub fn on_block_drops(level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) {
    let Some(rung) = level
        .state_block(event.state)
        .and_then(Variant::from_block_id)
    else {
        return;
    };
    if !RUNGS.contains(&rung) {
        return;
    }
    let Some(item) = item_for(rung) else {
        return;
    };
    let Some(entity) = event.block_entity else {
        return;
    };
    let Some(saved) = level.block_entity_data(entity) else {
        return;
    };
    let lines = codec::saved_lines(Tag::from(&saved).get(SAVED_KEY));
    if lines.is_empty() {
        // An empty block's item stays a plain item, as an empty storage is a
        // plain stack.
        return;
    }
    let mut payload = saved;
    payload.insert("id".into(), Tag::String(BE_TYPE_ID.into()));
    let mut patch = Compound::new();
    patch.insert(BLOCK_ENTITY_DATA.into(), Tag::Compound(payload));
    for drop in event.drops.iter_mut() {
        if drop.stack.item() == item {
            // A refused patch leaves the drop as it was; the storage then stays
            // with the removed block entity and nothing can bring it back.
            let _ = drop.stack.apply_components(&patch);
        }
    }
}

/// A storage placed from an item is clamped to capacity: the carried payload is
/// the item's to shape, so a doctored or cut-off one is trimmed like a loaded save.
fn clamp_placed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(rung) = rung_at(&*host, level, pos) else {
        return;
    };
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let Some(data) = entity.data(&*host) else {
        return;
    };
    let saved = codec::saved_lines(Tag::from(&data).get(SAVED_KEY));
    let storage = Storage::parse(runtime::capacity_for(rung), &saved);
    if storage.encode() != saved {
        write(host, level, pos, &storage);
    } else {
        // The stored data is canonical, but the signal state a fresh placement
        // starts from is the default: publish what the carried storage is.
        publish_signal(host, level, pos, &storage);
    }
}

/// The storage block itself: what comparators read from it.
pub struct StorageBlockPart;

#[mod_api::horizon_part]
impl BlockPart for StorageBlockPart {
    /// Comparators read this block: its signal is in the state ([`SIGNAL_KEY`]).
    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    /// The signal [`write`] published in the block's state; a state that does
    /// not parse reads 0, and the game clamps anything else to 0..=15.
    fn analog_output(&self, level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        let signal = level
            .state_property(event.state, SIGNAL_KEY)
            .and_then(|value| value.parse::<i32>().ok())
            .unwrap_or(0);
        event.output = signal.clamp(0, 15);
    }
}

/// The storage block's items, as the game's item capability reaches it: a
/// hopper (or any other automation) sees one index per stored resource and
/// inserts into the one storage behind them.
pub struct StorageItems {
    at: BlockSide,
}

impl StorageItems {
    /// A handler for the block entity at `at`.
    pub fn new(at: BlockSide) -> Self {
        StorageItems { at }
    }

    /// The rung and storage at the handler's block.
    fn storage(&self, host: &mut dyn ServerHost) -> Option<(Variant, Storage)> {
        let rung = rung_at(&*host, self.at.level, self.at.pos)?;
        Some((rung, read(&*host, self.at.level, self.at.pos, rung)))
    }
}

impl ResourceHandler<ItemResource> for StorageItems {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.storage(host)
            .map_or(0, |(_, storage)| runtime::capability_slots(&storage))
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        let (_, storage) = self.storage(host)?;
        let entry = storage.entries().get(index)?;
        let stack = stack_of(&*host, &entry.resource, 1)?;
        Some(ItemResource::of(&stack))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        let Some((_, storage)) = self.storage(host) else {
            return 0;
        };
        let amount = storage.entries().get(index).map_or(0, |entry| entry.amount);
        u32::try_from(amount).unwrap_or(u32::MAX)
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> u32 {
        let Some((_, storage)) = self.storage(host) else {
            return 0;
        };
        let resource = resource_of(&*host, resource.as_stack());
        u32::try_from(runtime::capability_capacity(&storage, index, &resource)).unwrap_or(u32::MAX)
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        let Some((_, mut storage)) = self.storage(host) else {
            return 0;
        };
        if index >= runtime::capability_slots(&storage) {
            return 0;
        }
        let resource = resource_of(&*host, resource.as_stack());
        let took = storage.insert(resource, u64::from(amount));
        if took > 0 {
            write(host, self.at.level, self.at.pos, &storage);
        }
        u32::try_from(took).unwrap_or(0)
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        let Some((_, mut storage)) = self.storage(host) else {
            return 0;
        };
        let Some(entry) = storage.entries().get(index) else {
            return 0;
        };
        if entry.resource != resource_of(&*host, resource.as_stack()) {
            return 0;
        }
        let resource = entry.resource.clone();
        let took = storage.extract(&resource, u64::from(amount));
        if took > 0 {
            write(host, self.at.level, self.at.pos, &storage);
        }
        u32::try_from(took).unwrap_or(0)
    }
}

// ---------------------------------------------------------------------------
// The menu
// ---------------------------------------------------------------------------

/// The menu every item storage block opens
/// (`data/extradisks/horizon/menu/storage.json`).
pub const MENU: &str = "extradisks:storage";
/// The menu's container slots: the insert, then the storage list.
const MENU_SLOTS: usize = 55;
const INSERT_SLOT: usize = 0;
/// The first storage-list slot; it is the old take-all, now resource 0's.
const LIST_START: usize = 1;
/// The storage-list slots: one offer per stored resource (upstream's list).
const LIST_SLOTS: usize = MENU_SLOTS - LIST_START;
/// The list's grid: 9 columns by the rows the screen has room for.
const LIST_COLUMNS: usize = 9;
/// The player inventory's first row, under the six-row list.
const INVENTORY_Y: f32 = 152.0;
/// The menu's data slots (`data_slots` in the menu declaration): the page the
/// list shows (0-based), how many pages there are, and the sort mode. The block
/// entity's `data` is what the menu syncs to the screen.
const DATA_PAGE: usize = 0;
const DATA_PAGES: usize = 1;
const DATA_SORT: usize = 2;
/// The menu's page buttons, as `screen_click` sends them: the previous page,
/// the next one, and the sort button.
const BUTTON_PREV: i32 = 0;
const BUTTON_NEXT: i32 = 1;
const BUTTON_SORT: i32 = 2;
/// The page controls in the screen's own pixels, on the insert slot's row:
/// the arrows either side of the page's number. They are drawn as the game's
/// buttons, so `ctl screen` reports their rectangles and a press is hit the
/// same way a player sees them.
const PREV_RECT: [f32; 4] = [116.0, 18.0, 16.0, 14.0];
const LABEL_RECT: [f32; 4] = [134.0, 18.0, 24.0, 14.0];
const NEXT_RECT: [f32; 4] = [160.0, 18.0, 14.0, 14.0];

/// The block's container: the menu's slots, reachable from no face (the
/// item capability is the automation surface) and shown by the menu.
pub fn menu_container() -> ModContainer {
    ModContainer { facing: None,
        slots: MENU_SLOTS,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: Vec::new(),
        outputs: Vec::new(),
        menu: Some(MENU.to_owned()),
    }
}

/// The menu's layout: the insert slot over a 9 x 6 grid of storage-list
/// slots, the player's inventory under them, and the game's own panel and
/// slot frames.
pub fn menu_screen() -> Screen {
    let mut slots = Vec::with_capacity(MENU_SLOTS);
    slots.push(Some([8.0, 18.0]));
    for index in 0..LIST_SLOTS {
        let column = (index % LIST_COLUMNS) as f32;
        let row = (index / LIST_COLUMNS) as f32;
        slots.push(Some([8.0 + column * 18.0, 40.0 + row * 18.0]));
    }
    Screen {
        width: 176.0,
        height: INVENTORY_Y + 84.0,
        slots: slots.into_iter().map(|slot| slot.map(|position| mod_api::ScreenSlot { position, no_item_icon: None })).collect(),
        inventory_x: 8.0,
        inventory_y: INVENTORY_Y,
        ..Screen::default()
    }
}

/// The mod containers players have open, as `(dimension, pos)`. The list's
/// offers are made only while someone can see them, and put back when the last
/// viewer leaves: `mod_container_viewers` is the game's own opener count (it
/// rechecks leavers, deaths and lost connections), so no stale entry outlives
/// its menu.
static VIEWERS: std::sync::Mutex<Vec<(String, [i32; 3])>> = std::sync::Mutex::new(Vec::new());

fn viewers() -> std::sync::MutexGuard<'static, Vec<(String, [i32; 3])>> {
    VIEWERS.lock().expect("the viewer list is never poisoned")
}

/// A player opened or closed a mod container: track the ones at a storage
/// block of this port, so its menu knows whether it is seen.
pub fn on_container_viewers(host: &mut dyn ServerHost, event: &mut ModContainerViewersEvent<'_>) {
    let dimension = event.dimension.to_owned();
    let pos = event.pos;
    // Another mod's container is not ours to track.
    let Some(level) = host.level(&dimension) else {
        return;
    };
    if rung_at(&*host, level, pos).is_none() {
        return;
    }
    let mut open = viewers();
    open.retain(|(at_dimension, at)| at_dimension != &dimension || *at != pos);
    if event.viewers > 0 {
        open.push((dimension, pos));
    }
}

/// Whether a player has the menu at `pos` of `dimension` open.
fn has_viewer(dimension: &str, pos: [i32; 3]) -> bool {
    viewers()
        .iter()
        .any(|(at_dimension, at)| at_dimension == dimension && *at == pos)
}

/// Whether `block` is one of this port's item storage blocks.
fn is_storage_block(block: &str) -> bool {
    Variant::from_block_id(block).is_some_and(|rung| RUNGS.contains(&rung))
}

/// `rect` moved to the screen's place in the window.
fn moved(rect: [f32; 4], origin: [f32; 2]) -> [f32; 4] {
    [rect[0] + origin[0], rect[1] + origin[1], rect[2], rect[3]]
}

/// Whether `at` is inside `rect` (half-open, as a widget's bounds are).
fn inside(rect: [f32; 4], at: [f32; 2]) -> bool {
    (rect[0]..rect[0] + rect[2]).contains(&at[0]) && (rect[1]..rect[1] + rect[3]).contains(&at[1])
}

/// The page the menu's data slots carry, and how many pages there are.
fn data_page(data: &[i32]) -> usize {
    usize::try_from(data.get(DATA_PAGE).copied().unwrap_or(0)).unwrap_or(0)
}

fn data_pages(data: &[i32]) -> usize {
    usize::try_from(data.get(DATA_PAGES).copied().unwrap_or(1))
        .unwrap_or(1)
        .max(1)
}

/// The sort mode the menu's data slots carry.
fn data_sort(data: &[i32]) -> runtime::SortMode {
    usize::try_from(data.get(DATA_SORT).copied().unwrap_or(0))
        .map(runtime::SortMode::from_saved)
        .unwrap_or(runtime::SortMode::Storage)
}

/// An integer the saved compound keeps under `key`, 0 when absent.
fn saved_int(saved: &Compound, key: &str) -> usize {
    match Tag::from(saved).get(key) {
        Some(Tag::Int(value)) => usize::try_from(*value).unwrap_or(0),
        _ => 0,
    }
}

/// Keep `value` in the saved compound under `key`.
fn set_int(saved: &mut Compound, key: &str, value: usize) {
    saved.insert(
        key.into(),
        Tag::Int(i32::try_from(value).unwrap_or(i32::MAX)),
    );
}

/// A string the saved compound keeps under `key`, empty when absent.
fn saved_str(saved: &Compound, key: &str) -> String {
    match Tag::from(saved).get(key) {
        Some(Tag::String(value)) => value.to_string_lossy(),
        _ => String::new(),
    }
}

/// Keep `value` in the saved compound under `key`.
fn set_str(saved: &mut Compound, key: &str, value: &str) {
    saved.insert(key.into(), Tag::String(value.into()));
}

/// The menu's sort mode from the saved compound: an absent or unknown value is
/// the storage's own order.
fn saved_sort(saved: &Compound) -> runtime::SortMode {
    runtime::SortMode::from_saved(saved_int(saved, SORT_KEY))
}

/// The sort the list's offers were made under.
fn offered_sort(saved: &Compound) -> runtime::SortMode {
    runtime::SortMode::from_saved(saved_int(saved, OFFERED_SORT_KEY))
}

/// The sort button's label: the mode the list is in.
fn sort_label(mode: runtime::SortMode) -> &'static str {
    match mode {
        runtime::SortMode::Storage => "idx",
        runtime::SortMode::Count => "cnt",
        runtime::SortMode::Id => "a-z",
    }
}

/// The recorded origin of each offer slot, -1 for an empty one.
fn saved_origins(saved: &Compound) -> Vec<i32> {
    match Tag::from(saved).get(ORIGINS_KEY) {
        Some(Tag::IntArray(items)) => items.clone(),
        _ => Vec::new(),
    }
}

/// Keep the recorded origins in the saved compound.
fn set_origins(saved: &mut Compound, origins: &[i32]) {
    saved.insert(ORIGINS_KEY.into(), Tag::IntArray(origins.to_vec()));
}

/// The resources a storage block lists under `filter`, the list's held offers
/// counted with it: the matching saved entries plus each matching offer whose
/// resource no entry holds any more (an offer is out of the storage but still
/// the block's).
fn resource_count(
    host: &dyn Host,
    saved: &Compound,
    items: &[Option<ItemStack>],
    filter: &str,
) -> usize {
    let storage = Storage::parse(
        u64::MAX,
        &codec::saved_lines(Tag::from(saved).get(SAVED_KEY)),
    );
    let held = items[LIST_START..]
        .iter()
        .flatten()
        .map(|offer| resource_of(host, offer))
        .filter(|resource| runtime::matches_filter(resource.id(), filter))
        .filter(|resource| storage.amount(resource) == 0)
        .count();
    runtime::filtered(storage.entries(), filter).len() + held
}

/// Put every held offer back into the storage at the place it came from (its
/// recorded origin), so the list's order survives a page switch, a filter
/// change or a close. Answers whether anything moved; an offer the storage
/// cannot take in full stays in its slot.
fn release(
    host: &dyn Host,
    storage: &mut Storage,
    items: &mut [Option<ItemStack>],
    origins: &mut [i32],
) -> bool {
    let mut changed = false;
    // Reverse order: each origin was recorded after the offers before it were
    // taken, so putting them back last-first restores the storage's order.
    for index in (0..LIST_SLOTS).rev() {
        let origin = std::mem::replace(&mut origins[index], -1);
        let Some(offer) = items[LIST_START + index].take() else {
            continue;
        };
        let resource = resource_of(host, &offer);
        let count = u64::from(offer.count());
        let at = usize::try_from(origin).unwrap_or(usize::MAX);
        let (_, left) = storage.insert_at(at, resource, count);
        if left > 0 {
            let mut rest = offer;
            let _ = rest.set_count(u32::try_from(left).unwrap_or(u32::MAX));
            items[LIST_START + index] = Some(rest);
            origins[index] = origin;
        }
        changed = true;
    }
    changed
}

/// Take one stack of each of `page`'s resources (the filter's matches, in the
/// sort's order) into the list's empty slots, recording where in the storage
/// each came from.
fn offer_page(
    host: &dyn Host,
    storage: &mut Storage,
    items: &mut [Option<ItemStack>],
    origins: &mut [i32],
    page: usize,
    filter: &str,
    sort: runtime::SortMode,
) -> bool {
    let resources: Vec<Resource> = runtime::listed(storage.entries(), filter, sort)
        .into_iter()
        .skip(page * LIST_SLOTS)
        .take(LIST_SLOTS)
        .collect();
    let mut changed = false;
    for (index, resource) in resources.iter().enumerate() {
        if items[LIST_START + index].is_some() {
            continue;
        }
        let Some(at) = storage
            .entries()
            .iter()
            .position(|entry| &entry.resource == resource)
        else {
            continue;
        };
        let amount = storage.entries()[at].amount;
        let count = amount.min(u64::from(stack_size(host, resource)));
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        let Some(offer) = stack_of(host, resource, count) else {
            continue;
        };
        if storage.extract(resource, u64::from(offer.count())) == 0 {
            continue;
        }
        origins[index] = i32::try_from(at).unwrap_or(i32::MAX);
        items[LIST_START + index] = Some(offer);
        changed = true;
    }
    changed
}

/// Move the menu's slots through the storage: the insert slot's stack goes in
/// (what does not fit stays in the slot), the list holds one stack of each of
/// the shown page's resources while the menu is open, and the offers go back
/// when it is not. The search filter narrows what the list shows; a changed
/// filter re-makes the offers like a changed page. Answers whether anything
/// changed.
fn bridge(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    rung: Variant,
    saved: &mut Compound,
    items: &mut [Option<ItemStack>],
    viewed: bool,
) -> bool {
    let mut storage = Storage::parse(
        runtime::capacity_for(rung),
        &codec::saved_lines(Tag::from(&*saved).get(SAVED_KEY)),
    );
    let before = storage.clone();
    let mut changed = false;
    let filter = saved_str(saved, FILTER_KEY);
    let sort = saved_sort(saved);
    // The page the list shows, clamped to what the storage has under the
    // filter: the offers are out of the storage but still the block's, so they
    // count with it.
    let resources = resource_count(&*host, saved, items, &filter);
    let page = runtime::clamp_page(saved_int(saved, PAGE_KEY), resources, LIST_SLOTS);
    if saved_int(saved, PAGE_KEY) != page {
        set_int(saved, PAGE_KEY, page);
        changed = true;
    }
    let offered_page = saved_int(saved, OFFERED_KEY);
    let offered_filter = saved_str(saved, OFFERED_FILTER_KEY);
    let offered_mode = offered_sort(saved);
    let stored_origins = saved_origins(saved);
    let mut origins = stored_origins.clone();
    origins.resize(LIST_SLOTS, -1);
    if viewed {
        if offered_page != page || offered_filter != filter || offered_mode != sort {
            // The offers belong to another page, filter or sort: put them back
            // where they were, then take this page's under this filter and
            // sort. The marker change below is a change by itself.
            release(&*host, &mut storage, items, &mut origins);
            offer_page(
                &*host,
                &mut storage,
                items,
                &mut origins,
                page,
                &filter,
                sort,
            );
            set_int(saved, OFFERED_KEY, page);
            set_str(saved, OFFERED_FILTER_KEY, &filter);
            set_int(saved, OFFERED_SORT_KEY, sort.saved());
            changed = true;
        } else {
            // A taken offer leaves its slot empty: the page's next resource
            // takes it.
            changed |= offer_page(
                &*host,
                &mut storage,
                items,
                &mut origins,
                page,
                &filter,
                sort,
            );
        }
    } else {
        // Nobody has the menu open: every offer goes back to the storage it
        // came from, and the filter is the menu's only while it is seen.
        changed |= release(&*host, &mut storage, items, &mut origins);
        if !offered_filter.is_empty() {
            set_str(saved, OFFERED_FILTER_KEY, "");
            changed = true;
        }
        if !filter.is_empty() {
            saved.retain(|key, _| key.to_string_lossy() != FILTER_KEY);
            changed = true;
        }
    }
    if origins != stored_origins {
        set_origins(saved, &origins);
    }
    // The offers are out of the storage but still the block's: the insert may
    // not take their room.
    let offers = items[LIST_START..].iter().flatten();
    let reserved = runtime::menu_reserved(offers.map(|offer| offer.count()));
    if let Some(stack) = items[INSERT_SLOT].take() {
        let amount = u64::from(stack.count());
        let room = runtime::menu_insert_room(&storage, reserved);
        let (took, _) =
            runtime::menu_insert(&mut storage, resource_of(&*host, &stack), amount.min(room));
        let left = amount - took;
        if left > 0 {
            let mut rest = stack;
            let _ = rest.set_count(u32::try_from(left).unwrap_or(u32::MAX));
            items[INSERT_SLOT] = Some(rest);
        }
        changed |= took > 0;
    }
    if storage != before {
        if storage.is_empty() {
            saved.retain(|key, _| key.to_string_lossy() != SAVED_KEY);
        } else {
            saved.insert(SAVED_KEY.into(), codec::lines_tag(&storage.encode()));
        }
        publish_signal(host, level, pos, &storage);
        changed = true;
    }
    changed
}

/// The storage block as a menu host: it ticks (the menu's slots are moved
/// through the storage there), lays its menu's screen out, and keeps the
/// list's offers only while the menu is open.
pub struct StorageEntityPart;

/// `BlockEntityPart` extends `BlockPart`; this part has no block-scoped hook
/// of its own (the menu's screen and the block entity's tick are the entity's).
#[mod_api::horizon_part]
impl BlockPart for StorageEntityPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for StorageEntityPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let mut changed = false;
        if event.entity.items.len() != MENU_SLOTS {
            event.entity.items.resize(MENU_SLOTS, None);
            changed = true;
        }
        let dimension = host.dimension();
        if let Some(level) = host.level(dimension)
            && let Some(rung) = rung_at(&*host, level, pos)
        {
            let viewed = has_viewer(dimension, pos);
            // Nothing to move: no click left a stack in the menu and nobody
            // has it open, so the storage is left alone.
            if viewed || event.entity.items.iter().any(Option::is_some) {
                let mut saved = std::mem::take(&mut event.entity.nbt);
                changed |= bridge(
                    host,
                    level,
                    pos,
                    rung,
                    &mut saved,
                    &mut event.entity.items,
                    viewed,
                );
                event.entity.nbt = saved;
            }
            // The screen's data slots: the page the list shows, how many pages
            // there are and the sort mode, so it can draw the arrows, the
            // page's number and the sort button's label.
            let filter = saved_str(&event.entity.nbt, FILTER_KEY);
            let resources = resource_count(&*host, &event.entity.nbt, &event.entity.items, &filter);
            let pages = runtime::page_count(resources, LIST_SLOTS);
            let page = runtime::clamp_page(
                saved_int(&event.entity.nbt, PAGE_KEY),
                resources,
                LIST_SLOTS,
            );
            let sort = saved_sort(&event.entity.nbt);
            let wanted = vec![
                i32::try_from(page).unwrap_or(i32::MAX),
                i32::try_from(pages).unwrap_or(i32::MAX),
                i32::try_from(sort.saved()).unwrap_or(i32::MAX),
            ];
            if event.entity.data != wanted {
                event.entity.data = wanted;
                changed = true;
            }
        }
        if !changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    /// The menu's screen: the game's container screen over the slots the menu
    /// declares (a block's menu uses its block's screen).
    fn screen(&self, _host: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        if is_storage_block(event.block) {
            return Some(menu_screen());
        }
        None
    }

    /// The page controls over the slots: the page's number between the two
    /// arrows, drawn as the game's buttons so a press is where a player sees
    /// them (and `ctl screen` reports the same rectangles), and the search box
    /// above the list.
    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        if !is_storage_block(event.block) {
            return;
        }
        let origin = event.origin;
        let page = data_page(event.data);
        let pages = data_pages(event.data);
        let label = Text::literal((page + 1).to_string());
        let _ = event
            .draw
            .widget_button(moved(LABEL_RECT, origin), &label, false, false);
        if pages > 1 {
            let _ = event.draw.widget_button(
                moved(PREV_RECT, origin),
                &Text::literal("<"),
                page > 0,
                false,
            );
            let _ = event.draw.widget_button(
                moved(NEXT_RECT, origin),
                &Text::literal(">"),
                page + 1 < pages,
                false,
            );
        }
        // The sort button: its label is the mode the list is in, and it is
        // always pressable (a one-resource list cycles too, unchanged).
        let sort = Text::literal(sort_label(data_sort(event.data)));
        let _ = event
            .draw
            .widget_button(moved(SORT_RECT, origin), &sort, true, false);
        draw_search(host, event.draw, origin);
    }

    /// A press on an arrow is a menu button; one that would move past an end
    /// is not.
    fn screen_click(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenClickEvent<'_>,
    ) -> Option<i32> {
        if !is_storage_block(event.block) {
            return None;
        }
        // The sort button is always live, whatever the page count.
        if inside(SORT_RECT, event.at) {
            return Some(BUTTON_SORT);
        }
        let page = data_page(event.data);
        let pages = data_pages(event.data);
        if pages <= 1 {
            return None;
        }
        if inside(PREV_RECT, event.at) && page > 0 {
            return Some(BUTTON_PREV);
        }
        if inside(NEXT_RECT, event.at) && page + 1 < pages {
            return Some(BUTTON_NEXT);
        }
        None
    }

    /// The page arrows' and the sort button's press: the page and the sort
    /// mode live in the block entity's saved data (out of the world here), and
    /// the data slots carry them back to the screen.
    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        if event.context.id == BUTTON_SORT {
            let mode = saved_sort(&event.entity.nbt).next();
            set_int(&mut event.entity.nbt, SORT_KEY, mode.saved());
            // A new order starts at the first page, as a new filter does.
            set_int(&mut event.entity.nbt, PAGE_KEY, 0);
        } else {
            let filter = saved_str(&event.entity.nbt, FILTER_KEY);
            let resources = resource_count(&*host, &event.entity.nbt, &event.entity.items, &filter);
            let pages = runtime::page_count(resources, LIST_SLOTS);
            let page = runtime::clamp_page(
                saved_int(&event.entity.nbt, PAGE_KEY),
                resources,
                LIST_SLOTS,
            );
            let next = runtime::page_after(event.context.id, page, pages);
            if next != page {
                set_int(&mut event.entity.nbt, PAGE_KEY, next);
            }
        }
        let filter = saved_str(&event.entity.nbt, FILTER_KEY);
        let resources = resource_count(&*host, &event.entity.nbt, &event.entity.items, &filter);
        let pages = runtime::page_count(resources, LIST_SLOTS);
        let page = runtime::clamp_page(
            saved_int(&event.entity.nbt, PAGE_KEY),
            resources,
            LIST_SLOTS,
        );
        let sort = saved_sort(&event.entity.nbt);
        let wanted = vec![
            i32::try_from(page).unwrap_or(i32::MAX),
            i32::try_from(pages).unwrap_or(i32::MAX),
            i32::try_from(sort.saved()).unwrap_or(i32::MAX),
        ];
        if event.entity.data != wanted {
            event.entity.data = wanted;
        }
    }
}

/// The storage block's item: what a block placed from it keeps.
pub struct StorageItemPart;

#[mod_api::horizon_part]
impl ItemPart for StorageItemPart {
    /// Clamp the restored storage the moment the block exists, so a hostile or
    /// cut-off payload cannot make it hold more than its capacity.
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(player) = event.placer else {
            return;
        };
        let Some(level) = player.level(&*host) else {
            return;
        };
        clamp_placed(host, level, event.pos);
    }
}

/// The storage behind a menu ask: the block entity at the context's position,
/// in the level of the player whose menu it is.
fn menu_storage(host: &dyn Host, context: &MenuSlotContext) -> Option<Storage> {
    let pos = context.pos?;
    let player = host.player(context.player?)?;
    let level = player.level(host)?;
    let rung = rung_at(host, level, pos)?;
    Some(read(host, level, pos, rung))
}

/// The storage block's menu rules: what the menu's slots let a click do, on
/// top of the menu's own declaration.
pub struct StorageMenuPart;

#[mod_api::horizon_part]
impl MenuPart for StorageMenuPart {
    /// The insert slot refuses a stack the block could not take at all: the
    /// storage is full beyond the list's offers, or it holds its 256
    /// resources and the stack is a new one. The list slots are results;
    /// nothing is placed there.
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != MenuContainer::Main || event.slot != INSERT_SLOT {
            return;
        }
        let Some(storage) = menu_storage(host, event.context) else {
            return;
        };
        // The offers are out of the storage but still the block's.
        let offers = (LIST_START..MENU_SLOTS)
            .filter_map(|slot| event.context.slot(MenuContainer::Main, slot))
            .map(|offer| offer.count());
        let reserved = runtime::menu_reserved(offers);
        let resource = resource_of(host, event.stack);
        event.may_place = runtime::menu_may_place(&storage, reserved, &resource);
    }

    /// Every list slot keeps its take: a full block is exactly when a player
    /// needs to pull a stack out, so this part never refuses one.
    fn menu_slot_pickup(&self, _host: &dyn Host, event: &mut MenuSlotPickupEvent<'_>) {
        if event.container == MenuContainer::Main && event.slot >= LIST_START {
            event.may_pickup = true;
        }
    }
}

// ---------------------------------------------------------------------------
// The search box
// ---------------------------------------------------------------------------

/// The search box's client state: the field the screen draws and the input
/// edits. It exists only while the menu is open (a client tick without it
/// drops it), so a reopen starts from an empty box.
static SEARCH: Mutex<Option<SearchField>> = Mutex::new(None);

/// An open search box.
struct SearchField {
    widgets: Widgets,
    field: WidgetId,
}

impl SearchField {
    /// The box at `origin`, the screen's place in the window: its rect is where
    /// the screen draws it, so a click and a draw agree.
    fn new(origin: [f32; 2]) -> Self {
        let mut widgets = Widgets::new();
        let mut field = TextField::new(moved(SEARCH_RECT, origin), SEARCH_MAX);
        field.message = "Search".to_owned();
        let field = widgets.add_text_field(field);
        SearchField { widgets, field }
    }

    /// Put the box at `origin`; the text it holds is kept.
    fn place(&mut self, origin: [f32; 2]) {
        if let Some(field) = self.widgets.text_field_mut(self.field) {
            field.rect = moved(SEARCH_RECT, origin);
        }
    }

    /// The filter's text.
    fn value(&self) -> String {
        self.widgets
            .text_field(self.field)
            .map(|field| field.value().to_owned())
            .unwrap_or_default()
    }
}

/// Run `edit` on the open search box, making it at `origin` first if needed.
fn with_search<T>(origin: [f32; 2], edit: impl FnOnce(&mut SearchField) -> T) -> T {
    let mut open = SEARCH.lock().expect("the search box is never poisoned");
    let search = open.get_or_insert_with(|| SearchField::new(origin));
    search.place(origin);
    edit(search)
}

/// Draw the search box over the menu's slots (`screen_draw`): the game's own
/// text-field widget, focused or not, with a grey hint while it is empty.
pub fn draw_search(host: &dyn ClientHost, draw: &mut dyn DrawContext, origin: [f32; 2]) {
    with_search(origin, |search| {
        if let Some(field) = search.widgets.text_field_mut(search.field) {
            let empty = field.value().is_empty();
            field.suggestion = empty.then(|| "Search".to_owned());
        }
        // A refused label is not drawn; the box stays usable.
        let _ = search.widgets.draw(draw, host, [0.0, 0.0]);
    });
}

/// Send the box's filter to the server with the block's position, as the
/// payload the menu's handler reads. A refused send leaves the text alone: the
/// next change sends it.
fn send_filter(host: &dyn ClientHost, filter: &str) {
    let Some(pos) = host.screen_pos() else {
        return;
    };
    let body = format!("{} {} {} {filter}", pos[0], pos[1], pos[2]);
    let Ok(bytes) = encode_payload(&body, PAYLOAD_DECODE_BUDGET) else {
        return;
    };
    let _ =
        host.queue_payload_to_server(&PayloadId(SEARCH_PAYLOAD.to_owned()), PayloadBytes(bytes));
}

/// A mouse press on the open menu: a press inside the search box focuses it and
/// is consumed, one anywhere else leaves the game's click alone (and takes the
/// focus away, as a text box loses it).
pub fn on_mouse_pressed(
    host: &dyn ClientHost,
    event: &mut ScreenMouseButtonPressedPreEvent<'_>,
) -> Flow {
    if event.screen.menu != Some(MENU) || event.button != 0 {
        return Flow::Continue;
    }
    let origin = [event.screen.rect[0], event.screen.rect[1]];
    let at = event.screen.mouse;
    let modifiers = event.modifiers;
    let handled = with_search(origin, |search| {
        search
            .widgets
            .mouse_pressed(host, at, 0, modifiers)
            .handled()
    });
    if handled {
        event.cancelled = true;
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

/// A key press on the open menu: the focused search box edits with it
/// (backspace, delete, the arrows, home/end, Ctrl+A, Enter), and a key it took
/// is consumed. Every other key is the game's.
pub fn on_key_pressed(host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
    if event.screen.menu != Some(MENU) {
        return Flow::Continue;
    }
    let origin = [event.screen.rect[0], event.screen.rect[1]];
    let outcome = with_search(origin, |search| {
        search.widgets.key_pressed(host, event.key, event.modifiers)
    });
    if !outcome.handled() {
        return Flow::Continue;
    }
    if let Outcome::Changed(_) = outcome {
        let filter = with_search(origin, |search| search.value());
        send_filter(host, &filter);
    }
    event.cancelled = true;
    Flow::Cancel
}

/// A character typed on the open menu: the focused search box takes it, and it
/// never reaches anything else. The box's own filter is sent to the server on
/// every change.
pub fn on_char_typed(host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
    if event.screen.menu != Some(MENU) {
        return Flow::Continue;
    }
    let origin = [event.screen.rect[0], event.screen.rect[1]];
    let c = event.c;
    let outcome = with_search(origin, |search| search.widgets.char_typed(host, c));
    if !outcome.handled() {
        return Flow::Continue;
    }
    if let Outcome::Changed(_) = outcome {
        let filter = with_search(origin, |search| search.value());
        send_filter(host, &filter);
    }
    event.cancelled = true;
    Flow::Cancel
}

/// Drop the search box when its menu is no longer open: a reopen starts empty.
pub fn on_client_tick(host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
    let open = host
        .current_screen()
        .is_some_and(|screen| screen.menu.as_deref() == Some(MENU));
    if !open {
        *SEARCH.lock().expect("the search box is never poisoned") = None;
    }
}

/// Read a search payload: the block position and the filter, or none when the
/// body is not the port's own.
fn parse_search(body: &str) -> Option<([i32; 3], String)> {
    let mut parts = body.splitn(4, ' ');
    let x = parts.next()?.parse().ok()?;
    let y = parts.next()?.parse().ok()?;
    let z = parts.next()?.parse().ok()?;
    let filter = parts.next()?.to_owned();
    Some(([x, y, z], filter))
}

/// The server side of the search payload: the filter a player typed becomes the
/// menu's while that player has it open.
pub fn on_search_payload(body: String, context: &mut dyn IPayloadContext) -> Result<(), String> {
    let Some((pos, filter)) = parse_search(&body) else {
        return Err("the search payload is not \"x y z filter\"".to_owned());
    };
    let player = context
        .player()
        .map_err(|error| format!("no player on the search payload: {error:?}"))?;
    let host = context
        .server_host()
        .map_err(|error| format!("no server host on the search payload: {error:?}"))?;
    apply_filter(host, player, pos, &filter);
    Ok(())
}

/// Write `filter` into the storage block at `pos`, if `player` has its menu
/// open: a filter is the menu's, so only a viewer can set it.
fn apply_filter(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3], filter: &str) {
    let Some(level) = player.level(&*host) else {
        return;
    };
    if rung_at(&*host, level, pos).is_none() {
        return;
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let viewing = entity
        .viewers(&*host)
        .is_some_and(|viewers| viewers.contains(&player));
    if !viewing {
        return;
    }
    let Some(mut data) = entity.data(&*host) else {
        return;
    };
    if filter.is_empty() {
        data.retain(|key, _| key.to_string_lossy() != FILTER_KEY);
    } else {
        data.insert(FILTER_KEY.into(), Tag::String(filter.into()));
    }
    set_int(&mut data, PAGE_KEY, 0);
    let _ = entity.replace_data(host, data);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rungs this package serves. Each one needs a block declaration, a
    /// block-entity entry, a block part and a disk item; the 4096k slice made
    /// the plumbing a loop over this list, so the list is the slice.
    #[test]
    fn the_served_rungs_are_the_slices_blocks() {
        let served: Vec<&str> = RUNGS.iter().map(|rung| rung.name()).collect();
        assert_eq!(
            served,
            [
                "256k", "1024k", "4096k", "16384k", "65536k", "262144k", "1048576k", "infinite"
            ]
        );
    }
}
