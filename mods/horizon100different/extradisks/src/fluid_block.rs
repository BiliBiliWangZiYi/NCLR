//! The 16384b fluid storage block: its saved compound, its fluid capability
//! and what a player does with it.
//!
//! The block is a block entity of the type this mod declares in `register`
//! (`extradisks:fluid_storage`, held by `extradisks:16384b_fluid_storage_block`).
//! Its storage lives in the saved compound under [`SAVED_KEY`], as the list of
//! lines [`Storage::encode`] makes; the engine saves and reloads that compound
//! with the chunk, which is what keeps the contents across a relaunch.
//!
//! Upstream the block is a Refined Storage network node with a GUI. This port
//! has no network, so its interface is the bucket right-click (a filled bucket
//! pours in, an empty one takes a bucket out), the block's own menu (an insert
//! slot that exchanges a bucket with the tank beside the stored-fluid list,
//! one bucket offer per stored fluid), the `/extradisks fluid …` commands, and
//! the break (the contents travel on the dropped item). The capacity rule, the
//! resource identity and the encoding are [`crate::runtime`]'s; this module
//! only moves them in and out of the game.
//!
//! The block also answers the game's fluid capability ([`FLUIDS`]) from its
//! saved compound, one tank index, so a pipe or another mod's machine reaches
//! the same storage a player does.

use std::sync::{Mutex, OnceLock};

use mod_api::{
    BlockClick, BlockDropsEvent, BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply,
    BlockEntityTicksEvent, BlockKey, BlockPart, BlockSide, ClientHost, Compound, FluidResource,
    FluidStack, Hand, Host, ItemKey, ItemPart, ItemStack, LevelHost, LevelRef, MenuContainer,
    MenuPart, MenuSlotContext, MenuSlotPickupEvent, MenuSlotRulesEvent, ModContainer,
    ModContainerViewersEvent, OnBlockPlacedByEvent, PlayerRef, Registrar, ResourceHandler, Screen,
    ScreenDrawEvent, ScreenEvent, ServerHost, Tag, Text, Transaction,
};

use crate::format::{fluid_summary, grouped};
use crate::runtime::{self, FluidVariant, Resource, Storage};
use crate::storage_block;

/// The saved compound key a fluid storage block's contents live under.
pub const SAVED_KEY: &str = "ExtradisksFluidStorage";
/// The block-state property the storage's comparator signal is published in.
pub const SIGNAL_KEY: &str = "signal";
/// The block entity type id this mod declares in `register`; a carried payload
/// is tagged with it so vanilla's placement loads it only into this block
/// entity.
pub const BE_TYPE_ID: &str = "extradisks:fluid_storage";
/// The vanilla component a dropped block's saved data travels in.
const BLOCK_ENTITY_DATA: &str = "minecraft:block_entity_data";
/// The rungs this slice implements; everything else in the jar is a gap.
pub const RUNGS: [FluidVariant; 5] = [
    FluidVariant::B16384,
    FluidVariant::B65536,
    FluidVariant::B262144,
    FluidVariant::B1048576,
    FluidVariant::Infinite,
];
/// The fluid storage block items, resolved once in `register`: `block_drops`
/// runs with a read-only level host that cannot name an item.
static BLOCK_ITEMS: OnceLock<Vec<(FluidVariant, ItemKey)>> = OnceLock::new();

/// The rung of the fluid storage block at `pos`, none for any other block.
pub fn rung_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<FluidVariant> {
    let block = storage_block::block_id_at(host, level, pos)?;
    let rung = FluidVariant::from_block_id(&block)?;
    RUNGS.contains(&rung).then_some(rung)
}

/// The storage a block entity's saved compound holds; empty when there is no
/// block entity or no saved key.
pub fn read(host: &dyn Host, level: LevelRef, pos: [i32; 3], rung: FluidVariant) -> Storage {
    let saved = host
        .block_entity(level, pos)
        .and_then(|entity| entity.data(host))
        .map(|data| crate::codec::saved_lines(Tag::from(&data).get(SAVED_KEY)))
        .unwrap_or_default();
    Storage::parse(runtime::fluid_capacity_for(rung), &saved)
}

/// Write a storage into a block entity's saved compound; an empty one keeps no
/// key at all.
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
        data.insert(SAVED_KEY.into(), crate::codec::lines_tag(&storage.encode()));
    }
    if entity.replace_data(host, data).is_ok() {
        publish_signal(host, level, pos, storage);
    }
}

/// Publish a storage's comparator signal into the block's [`SIGNAL_KEY`]
/// state property, which the state-only `analog_output` hook answers from.
fn publish_signal(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], storage: &Storage) {
    let signal = runtime::comparator_signal(storage.total(), storage.capacity()).to_string();
    if level.block_property(&*host, pos, SIGNAL_KEY).as_deref() == Some(signal.as_str()) {
        return;
    }
    let _ = host.set_block_property(pos, SIGNAL_KEY, &signal);
}

/// `" … 16,384,000 free"` for a feedback line.
pub fn free_note(storage: &Storage) -> String {
    format!(
        "; {} of {} free",
        grouped(storage.free()),
        grouped(storage.capacity())
    )
}

/// The block's one-line summary.
pub fn block_line(rung: FluidVariant, pos: [i32; 3], storage: &Storage) -> String {
    fluid_summary(
        &format!(
            "Extra Disks {} fluid storage block at {},{},{}",
            rung.name(),
            pos[0],
            pos[1],
            pos[2]
        ),
        storage,
    )
}

/// The block's one tank, as the game's fluid capability reaches it.
pub struct FluidTank {
    at: BlockSide,
}

impl FluidTank {
    /// A tank handler for the block entity at `at`.
    pub fn new(at: BlockSide) -> Self {
        FluidTank { at }
    }

    /// The rung and storage at the tank's block.
    fn storage(&self, host: &mut dyn ServerHost) -> Option<(FluidVariant, Storage)> {
        let rung = rung_at(&*host, self.at.level, self.at.pos)?;
        Some((rung, read(&*host, self.at.level, self.at.pos, rung)))
    }
}

impl ResourceHandler<FluidResource> for FluidTank {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        if index != 0 {
            return None;
        }
        let (_, storage) = self.storage(host)?;
        let entry = storage.entries().first()?;
        let key = host.fluid_key(entry.resource.id())?;
        Some(FluidResource::of(&FluidStack::new(key, 1)))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index != 0 {
            return 0;
        }
        self.storage(host).map_or(0, |(_, storage)| {
            u32::try_from(storage.total()).unwrap_or(u32::MAX)
        })
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> u32 {
        if index != 0 {
            return 0;
        }
        let Some((rung, storage)) = self.storage(host) else {
            return 0;
        };
        let Some(key) = resource.fluid().key() else {
            return 0;
        };
        if !storage.accepts(&Resource::new(key.id(&*host))) {
            return 0;
        }
        u32::try_from(runtime::fluid_capacity_for(rung)).unwrap_or(u32::MAX)
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        if index != 0 || resource.to_stack(amount).has_components() {
            // The tank's identity is the fluid id: a component-carrying fluid
            // (a potion) is refused rather than merged with the plain one.
            return 0;
        }
        let Some(key) = resource.fluid().key() else {
            return 0;
        };
        let Some((_rung, mut storage)) = self.storage(host) else {
            return 0;
        };
        let id = key.id(&*host);
        let took = storage.insert(Resource::new(id), u64::from(amount));
        if took > 0 {
            write(host, self.at.level, self.at.pos, &storage);
        }
        u32::try_from(took).unwrap_or(amount)
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        if index != 0 {
            return 0;
        }
        let Some(key) = resource.fluid().key() else {
            return 0;
        };
        let Some((_rung, mut storage)) = self.storage(host) else {
            return 0;
        };
        let id = key.id(&*host);
        let took = storage.extract(&Resource::new(id), u64::from(amount));
        if took > 0 {
            write(host, self.at.level, self.at.pos, &storage);
        }
        u32::try_from(took).unwrap_or(amount)
    }
}

/// The block's saved compound as the disk's component: the same lines.
fn saved_lines(data: &Compound) -> Vec<String> {
    crate::codec::saved_lines(Tag::from(data).get(SAVED_KEY))
}

/// The fluid a bucket item carries: its fluid id and the bucket it becomes.
fn bucket_fluid(item: &str) -> Option<(&'static str, &'static str)> {
    match item {
        "minecraft:water_bucket" => Some(("minecraft:water", "minecraft:bucket")),
        "minecraft:lava_bucket" => Some(("minecraft:lava", "minecraft:bucket")),
        _ => None,
    }
}

/// The bucket that holds `fluid`, none for a fluid no bucket holds.
fn bucket_for(fluid: &str) -> Option<&'static str> {
    match fluid {
        "minecraft:water" => Some("minecraft:water_bucket"),
        "minecraft:lava" => Some("minecraft:lava_bucket"),
        _ => None,
    }
}

/// Replace one item of the held stack with `with` (a bucket for a bucket):
/// the rest of the stack stays, and the new item goes to the inventory when
/// there is more than one. Answers whether the hand changed.
fn replace_one(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, with: &str) -> bool {
    let Some(slot) = storage_block::hand_slot(&*host, player, hand) else {
        return false;
    };
    let Some((_, stack)) = player
        .inventory_slots(&*host)
        .and_then(|slots| slots.into_iter().find(|(index, _)| *index == slot))
    else {
        return false;
    };
    if stack.count() > 1 {
        let mut rest = stack;
        let _ = rest.set_count(rest.count() - 1);
        if player.set_inventory_slot(host, slot, Some(rest)).is_err() {
            return false;
        }
        storage_block::give(host, player, &Resource::new(with), 1) == 1
    } else {
        let Some(new) = storage_block::stack_of(&*host, &Resource::new(with), 1) else {
            return false;
        };
        player.set_inventory_slot(host, slot, Some(new)).is_ok()
    }
}

/// Tell `player` one line.
fn tell(host: &mut dyn ServerHost, player: PlayerRef, line: String) {
    let _ = player.tell(host, Text::literal(line));
}

/// A player right-clicked a fluid storage block with a bucket: a filled one
/// pours in, an empty one takes a bucket out. Answers whether the click was
/// the storage's, so the caller can consume it (the bucket's own pour must not
/// run on top of the block).
pub fn on_right_click(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    let Some(level) = host.level(click.dimension.key().id()) else {
        return false;
    };
    let Some(rung) = rung_at(&*host, level, click.pos) else {
        return false;
    };
    let Some(player) = host.players().acting_player() else {
        return false;
    };
    let Some(stack) = click.stack.filter(|stack| stack.count() > 0) else {
        return false;
    };
    let item = stack.item().id(&*host);
    if let Some((fluid, _)) = bucket_fluid(&item) {
        pour(host, player, level, click, rung, fluid);
        true
    } else if item == "minecraft:bucket" {
        fill(host, player, level, click, rung);
        true
    } else {
        false
    }
}

/// A filled bucket pours its 1000 mB into the storage and becomes an empty
/// bucket; a full storage keeps the bucket as it is and says so.
fn pour(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    click: &BlockClick<'_>,
    rung: FluidVariant,
    fluid: &str,
) {
    let mut storage = read(&*host, level, click.pos, rung);
    let took = storage.insert(Resource::new(fluid), runtime::BUCKET);
    if took == 0 {
        tell(
            host,
            player,
            format!("The {} fluid storage block takes no more.", rung.name()),
        );
        return;
    }
    // The hand first: if it cannot be changed the storage stays as it was and
    // the player keeps the full bucket (a doubled item is worse than a retry).
    if !replace_one(host, player, click.hand, "minecraft:bucket") {
        tell(
            host,
            player,
            "Extra Disks: the fluid storage block could not reach your hand.".to_owned(),
        );
        return;
    }
    write(host, level, click.pos, &storage);
    tell(
        host,
        player,
        format!(
            "Stored {} mB of {fluid}{}",
            grouped(took),
            free_note(&storage)
        ),
    );
}

/// An empty bucket takes one bucket of the storage's first resource out and
/// becomes that fluid's bucket.
fn fill(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    click: &BlockClick<'_>,
    rung: FluidVariant,
) {
    let mut storage = read(&*host, level, click.pos, rung);
    let Some(entry) = storage.entries().first().cloned() else {
        tell(
            host,
            player,
            format!("The {} fluid storage block is empty.", rung.name()),
        );
        return;
    };
    let Some(bucket) = bucket_for(entry.resource.id()) else {
        tell(
            host,
            player,
            format!("No bucket holds {}.", entry.resource.id()),
        );
        return;
    };
    if entry.amount < runtime::BUCKET {
        tell(
            host,
            player,
            format!(
                "The {} fluid storage block holds less than a bucket of {}.",
                rung.name(),
                entry.resource.id()
            ),
        );
        return;
    }
    if !replace_one(host, player, click.hand, bucket) {
        tell(
            host,
            player,
            "Extra Disks: the fluid storage block could not reach your hand.".to_owned(),
        );
        return;
    }
    storage.extract(&entry.resource, runtime::BUCKET);
    write(host, level, click.pos, &storage);
    tell(
        host,
        player,
        format!("Filled a {bucket}{}", free_note(&storage)),
    );
}

// ---------------------------------------------------------------------------
// The menu
// ---------------------------------------------------------------------------

/// The menu every fluid storage block opens
/// (`data/extradisks/horizon/menu/fluid_storage.json`).
pub const MENU: &str = "extradisks:fluid_storage";
/// The menu's container slots: the insert bucket, the take (the list's
/// overflow), then the stored-fluid list.
const MENU_SLOTS: usize = 56;
/// The insert slot: a bucket put here exchanges with the tank.
const INSERT_SLOT: usize = 0;
/// The take slot: the list's overflow - one bucket of the first stored fluid
/// while every list slot is held.
const TAKE_SLOT: usize = 1;
/// The first stored-fluid list slot.
const LIST_START: usize = 2;
/// The list's slots: one bucket offer per stored fluid.
const LIST_SLOTS: usize = MENU_SLOTS - LIST_START;
/// The list's grid: 9 columns by the rows the screen has room for.
const LIST_COLUMNS: usize = 9;
/// The menu's offer slots (the take and the list), one saved origin each.
const OFFER_SLOTS: usize = MENU_SLOTS - TAKE_SLOT;
/// The saved compound key of where each offer sat in the tank when it was
/// taken: returning the offers in order puts the tank's order back.
const ORIGINS_KEY: &str = "ExtradisksFluidOrigins";
/// The menu's data slot (`data_slots` in the menu declaration): how full the
/// tank is, in percent. The data slots travel as shorts, so a millibucket
/// count would truncate; the infinite rung, which has no capacity, is -1.
const DATA_FULLNESS: usize = 0;
/// The player inventory's first row, under the six-row list.
const INVENTORY_Y: f32 = 152.0;
/// The tank gauge and its label, in the screen's own pixels.
const GAUGE_RECT: [f32; 4] = [44.0, 18.0, 16.0, 16.0];
const FULLNESS_AT: [f32; 2] = [64.0, 18.0];

/// The block's container: the menu's slots, reachable from no face (the fluid
/// capability is the automation surface) and shown by the menu.
pub fn menu_container() -> ModContainer {
    ModContainer { facing: None,
        slots: MENU_SLOTS,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: Vec::new(),
        outputs: Vec::new(),
        menu: Some(MENU.to_owned()),
    }
}

/// The menu's layout: the insert and take slots on the top row beside the
/// gauge, a 9 x 6 grid of stored-fluid list slots under them, the player's
/// inventory under that, and the game's own panel and slot frames.
pub fn menu_screen() -> Screen {
    let mut slots = Vec::with_capacity(MENU_SLOTS);
    slots.push(Some([8.0, 18.0]));
    slots.push(Some([26.0, 18.0]));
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

/// The fluid containers players have open, as `(dimension, pos)`: the offers
/// are made only while someone can see them, and put back when the last
/// viewer leaves. `mod_container_viewers` is the game's own opener count (it
/// rechecks leavers, deaths and lost connections), so no stale entry outlives
/// its menu.
static VIEWERS: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());

fn viewers() -> std::sync::MutexGuard<'static, Vec<(String, [i32; 3])>> {
    VIEWERS.lock().expect("the viewer list is never poisoned")
}

/// A player opened or closed a fluid storage block's menu: track it.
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

/// Whether `block` is one of this port's fluid storage blocks.
fn is_fluid_block(block: &str) -> bool {
    FluidVariant::from_block_id(block).is_some_and(|rung| RUNGS.contains(&rung))
}

/// What the insert slot holds after a bucket was clicked into it: the bucket
/// the pour made, or the same bucket when nothing moved. Only a filled bucket
/// is exchanged: an empty one in this slot stays as it is, because filling it
/// here would refill the bucket the pour just emptied and flip the tank every
/// tick (the list is where fluid leaves).
fn exchange(
    host: &dyn Host,
    storage: &mut Storage,
    stack: ItemStack,
    reserved: u64,
) -> Option<ItemStack> {
    let item = stack.item().id(host);
    let Some((fluid, _)) = bucket_fluid(&item) else {
        return Some(stack);
    };
    if !runtime::menu_can_pour(storage, reserved, fluid) {
        return Some(stack);
    }
    let empty = storage_block::stack_of(host, &Resource::new("minecraft:bucket"), 1);
    let Some(empty) = empty else {
        return Some(stack);
    };
    runtime::menu_pour(storage, fluid, reserved);
    Some(empty)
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

/// Move the menu's slots through the tank: the insert slot's bucket exchanges
/// with it, the list holds one bucket of each stored fluid while the menu is
/// open, and the offers go back to the tank when it is not. A taken offer is
/// not made again while the menu stays open (the list is a snapshot), so a
/// take is final and the tank's remainder is what the info reads. Answers
/// whether anything changed.
fn bridge(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    rung: FluidVariant,
    saved: &mut Compound,
    items: &mut [Option<ItemStack>],
    viewed: bool,
) -> bool {
    let mut storage = Storage::parse(
        runtime::fluid_capacity_for(rung),
        &crate::codec::saved_lines(Tag::from(&*saved).get(SAVED_KEY)),
    );
    let before = storage.clone();
    let mut changed = false;
    let stored_origins = {
        let mut origins = saved_origins(saved);
        origins.resize(OFFER_SLOTS, -1);
        origins
    };
    let mut origins = stored_origins.clone();
    // The offers are out of the tank but still the block's: the insert may
    // not take their room.
    let offers = items[TAKE_SLOT..].iter().flatten().count();
    let reserved = u64::try_from(offers).unwrap_or(u64::MAX) * runtime::BUCKET;
    if let Some(stack) = items[INSERT_SLOT].take() {
        let was = stack.item();
        items[INSERT_SLOT] = exchange(&*host, &mut storage, stack, reserved);
        // The reply applies the payload: an exchange that poured and was
        // offered again in the same tick leaves the tank's total equal, so
        // the slot's own change must be reported too.
        if items[INSERT_SLOT].as_ref().map(ItemStack::item) != Some(was) {
            changed = true;
        }
    }
    if viewed {
        // The list is a snapshot: it is made while every list slot is empty,
        // so a taken offer is not made again until the menu reopens.
        if items[LIST_START..].iter().all(Option::is_none) {
            let offers =
                runtime::menu_fluid_list(&mut storage, LIST_SLOTS, |id| bucket_for(id).is_some());
            for (offset, (origin, fluid, _)) in offers.into_iter().enumerate() {
                let slot = LIST_START + offset;
                let Some(stack) = bucket_for(&fluid)
                    .and_then(|id| storage_block::stack_of(&*host, &Resource::new(id), 1))
                else {
                    continue;
                };
                items[slot] = Some(stack);
                origins[slot - TAKE_SLOT] = i32::try_from(origin).unwrap_or(i32::MAX);
                changed = true;
            }
        }
        // The take slot is the list's overflow: it offers only while every
        // list slot is held.
        if items[TAKE_SLOT].is_none()
            && items[LIST_START..].iter().all(Option::is_some)
            && let Some((fluid, amount)) = runtime::menu_offer(&mut storage)
        {
            let made = bucket_for(&fluid)
                .and_then(|id| storage_block::stack_of(&*host, &Resource::new(id), 1));
            if let Some(stack) = made {
                items[TAKE_SLOT] = Some(stack);
                changed = true;
            } else {
                runtime::menu_return(&mut storage, &fluid, amount);
            }
        }
    } else {
        // Nobody has the menu open: every offer goes back to the tank at the
        // place it came from, in order, so the tank's own order comes back.
        for slot in TAKE_SLOT..MENU_SLOTS {
            let Some(offered) = items[slot].take() else {
                continue;
            };
            let Some(fluid) = bucket_fluid(&offered.item().id(&*host)).map(|(fluid, _)| fluid)
            else {
                items[slot] = Some(offered);
                continue;
            };
            let at = usize::try_from(origins[slot - TAKE_SLOT]).unwrap_or(usize::MAX);
            let (_, left) = storage.insert_at(at, Resource::new(fluid), runtime::BUCKET);
            if left > 0 {
                items[slot] = Some(offered);
            }
            changed = true;
        }
        origins.fill(-1);
    }
    if storage != before {
        if storage.is_empty() {
            saved.retain(|key, _| key.to_string_lossy() != SAVED_KEY);
        } else {
            saved.insert(SAVED_KEY.into(), crate::codec::lines_tag(&storage.encode()));
        }
        publish_signal(host, level, pos, &storage);
        changed = true;
    }
    if origins != stored_origins {
        set_origins(saved, &origins);
        changed = true;
    }
    changed
}

/// The menu's data slot: how full the tank is, in percent (the data slots
/// travel as shorts, so a millibucket count would truncate); the infinite
/// rung, which has no capacity, is -1.
fn fullness(storage: &Storage) -> i32 {
    if storage.capacity() == u64::MAX {
        return -1;
    }
    if storage.capacity() == 0 {
        return 0;
    }
    let held = u128::from(storage.total().min(storage.capacity()));
    let capacity = u128::from(storage.capacity());
    i32::try_from(held * 100 / capacity).unwrap_or(100)
}

/// `rect` moved to the screen's place in the window.
fn moved(rect: [f32; 4], origin: [f32; 2]) -> [f32; 4] {
    [rect[0] + origin[0], rect[1] + origin[1], rect[2], rect[3]]
}

/// `at` moved to the screen's place in the window.
fn moved_at(at: [f32; 2], origin: [f32; 2]) -> [f32; 2] {
    [at[0] + origin[0], at[1] + origin[1]]
}

/// The gauge and its label over the slots: how full the tank is, as a bar
/// and as a percentage. The bar is a level, not the fluid's identity - the
/// screen knows only the data slot's number.
fn draw_gauge(event: &mut ScreenDrawEvent<'_>) {
    let origin = event.origin;
    let fullness = event.data.get(DATA_FULLNESS).copied().unwrap_or(0);
    let fraction = if fullness < 0 {
        1.0
    } else {
        (fullness.clamp(0, 100) as f32) / 100.0
    };
    let gauge = moved(GAUGE_RECT, origin);
    event.draw.fill(gauge, 0xFF2B2B2B);
    let height = (GAUGE_RECT[3] - 2.0) * fraction;
    if height >= 1.0 {
        event.draw.fill(
            [
                gauge[0] + 1.0,
                gauge[1] + gauge[3] - 1.0 - height,
                gauge[2] - 2.0,
                height,
            ],
            0xFF3A7BD5,
        );
    }
    let label = if fullness < 0 {
        "unlimited".to_owned()
    } else {
        format!("{fullness}%")
    };
    event
        .draw
        .text(&label, moved_at(FULLNESS_AT, origin), 0xFFFFFFFF, false);
}

/// The fluid storage block as a menu host: it ticks (the menu's slots are
/// moved through the tank there), lays its menu's screen out, and keeps the
/// offers only while the menu is open.
pub struct FluidEntityPart;

/// `BlockEntityPart` extends `BlockPart`; this part has no block-scoped hook
/// of its own (the menu's screen and the block entity's tick are the entity's).
#[mod_api::horizon_part]
impl BlockPart for FluidEntityPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for FluidEntityPart {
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
            // Nothing to move: no bucket left in the menu and nobody has it
            // open, so the tank is left alone.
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
            // The screen's data slot: the gauge's fullness.
            let storage = Storage::parse(
                runtime::fluid_capacity_for(rung),
                &crate::codec::saved_lines(Tag::from(&event.entity.nbt).get(SAVED_KEY)),
            );
            let wanted = vec![fullness(&storage)];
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
        is_fluid_block(event.block).then(menu_screen)
    }

    /// The tank's gauge and numbers over the slots.
    fn screen_draw(&self, _host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        if !is_fluid_block(event.block) {
            return;
        }
        draw_gauge(event);
    }
}

/// The tank behind a menu ask: the block entity at the context's position, in
/// the level of the player whose menu it is.
fn menu_storage(host: &dyn Host, context: &MenuSlotContext) -> Option<Storage> {
    let pos = context.pos?;
    let player = host.player(context.player?)?;
    let level = player.level(host)?;
    let rung = rung_at(host, level, pos)?;
    Some(read(host, level, pos, rung))
}

/// The fluid storage menu's slot rules: the insert slot takes a bucket the
/// exchange would move, and the take and list slots keep their take.
pub struct FluidMenuPart;

#[mod_api::horizon_part]
impl MenuPart for FluidMenuPart {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != MenuContainer::Main || event.slot != INSERT_SLOT {
            return;
        }
        event.max_stack = 1;
        let Some(storage) = menu_storage(host, event.context) else {
            return;
        };
        let offers = (TAKE_SLOT..MENU_SLOTS)
            .filter(|slot| event.context.slot(MenuContainer::Main, *slot).is_some())
            .count();
        let reserved = u64::try_from(offers).unwrap_or(u64::MAX) * runtime::BUCKET;
        let item = event.stack.item().id(host);
        event.may_place = match bucket_fluid(&item) {
            Some((fluid, _)) => runtime::menu_can_pour(&storage, reserved, fluid),
            None => false,
        };
    }

    /// The take and list slots keep their take: a full tank is exactly when a
    /// player needs to pull a bucket out, so this part never refuses one.
    fn menu_slot_pickup(&self, _host: &dyn Host, event: &mut MenuSlotPickupEvent<'_>) {
        if event.container == MenuContainer::Main && event.slot >= TAKE_SLOT {
            event.may_pickup = true;
        }
    }
}

/// Remember the item each fluid storage block drops as: `block_drops` gets no
/// game host, so it cannot resolve an item id itself.
pub fn remember_items(items: &[(FluidVariant, ItemKey)]) {
    let _ = BLOCK_ITEMS.set(items.to_vec());
}

/// The item `rung`'s fluid storage block drops as, once `register` resolved it.
fn item_for(rung: FluidVariant) -> Option<ItemKey> {
    BLOCK_ITEMS
        .get()?
        .iter()
        .find(|(stored, _)| *stored == rung)
        .map(|(_, item)| *item)
}

/// A broken fluid storage block's item carries its contents (upstream's
/// `ExtraStorageBlockLootFunction` on the fluid block: the block item is a
/// storage container).
pub fn on_block_drops(level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) {
    let Some(rung) = level
        .state_block(event.state)
        .and_then(FluidVariant::from_block_id)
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
    if saved_lines(&saved).is_empty() {
        return;
    }
    let mut payload = saved;
    payload.insert("id".into(), Tag::String(BE_TYPE_ID.into()));
    let mut patch = Compound::new();
    patch.insert(BLOCK_ENTITY_DATA.into(), Tag::Compound(payload));
    for drop in event.drops.iter_mut() {
        if drop.stack.item() == item {
            let _ = drop.stack.apply_components(&patch);
        }
    }
}

/// A fluid storage placed from an item is clamped to capacity.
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
    let saved = saved_lines(&data);
    let storage = Storage::parse(runtime::fluid_capacity_for(rung), &saved);
    if storage.encode() != saved {
        write(host, level, pos, &storage);
    } else {
        publish_signal(host, level, pos, &storage);
    }
}

/// The fluid storage block's item: what a block placed from it keeps.
pub struct FluidItemPart;

#[mod_api::horizon_part]
impl ItemPart for FluidItemPart {
    /// Clamp the restored storage the moment the block exists.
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

/// The one line a fluid block reports, for a command that reached it.
pub fn info_line(host: &dyn Host, level: LevelRef, pos: [i32; 3], rung: FluidVariant) -> String {
    block_line(rung, pos, &read(host, level, pos, rung))
}

/// The stack a fluid id at `count` is, none for an unknown fluid.
pub fn fluid_stack(host: &dyn Host, id: &str, count: u32) -> Option<FluidStack> {
    let key = host.fluid_key(id)?;
    Some(FluidStack::new(key, count))
}

/// A held stack that is a bucket, as the fluid it carries.
pub fn held_bucket<'a>(
    host: &dyn Host,
    stack: &'a ItemStack,
) -> Option<(&'static str, &'a ItemStack)> {
    let item = stack.item().id(host);
    bucket_fluid(&item).map(|(fluid, _)| (fluid, stack))
}

/// The item key a fluid storage block is registered as, once `register` ran.
pub fn block_item(rung: FluidVariant) -> Option<ItemKey> {
    item_for(rung)
}

/// The block key a fluid storage block is registered as.
pub fn block_key(r: &mut dyn Registrar, rung: FluidVariant) -> BlockKey {
    r.block_key(&rung.block_id())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rungs this package serves. Each one needs a block declaration, a
    /// block-entity entry, a block part, a disk and its item capability; the
    /// list is the slice.
    #[test]
    fn the_served_fluid_rungs_are_the_slices_blocks() {
        let served: Vec<&str> = RUNGS.iter().map(|rung| rung.name()).collect();
        assert_eq!(
            served,
            ["16384b", "65536b", "262144b", "1048576b", "infinite"]
        );
    }
}
