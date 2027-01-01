//! Game-side glue for DimStorage slice 1 (frequency-linked dimensional chests).
//!
//! [`crate::runtime`] is the pure truth: the frequency, the 54-slot [`Store`], the three-way merge
//! and the store file codec, with its tests. This module is the only place that reads the game and
//! writes it back: the chest's saved compound and item slots, the store file beside the world, the
//! break and explosion accounting, and the `/dimstorage` commands.
//!
//! Upstream keeps one `DimChestStorage` per `Frequency` in a world-global `SavedData`, and every
//! chest with that frequency points at the same `Container`. A Horizon mod block entity owns its own
//! slots, so the port keeps the store as the truth and **mirrors** it into each chest once per
//! block-entity tick, merging the two sides per slot (see `notes.md`).
//!
//! The 0.2.0 package replaced the retired `.hnmod` bundle; the mapping from the old hook helpers to
//! this module and the Parts in `lib.rs` is in `notes.md` under `## Migration to the SDK format`.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use mod_api::{
    AnalogOutputEvent, BlockEntityPart, BlockEntityRef, BlockEntityTickEvent,
    BlockEntityTicksEvent, BlockPart, BlockState, BlockUpdateFlags, Command, CommandArgumentValue,
    CommandInvocation, CommandSource, Compound, ConfigLoadingEvent, ConfigPath, Direction, FLUIDS,
    Flow, FluidResource, FluidStack, GameMode, Hand, HasAnalogOutputEvent, Host, HostTransaction,
    ITEM_FLUIDS, Identifier, InteractionResult, ItemKey, ItemPlace, ItemResource, ItemStack,
    LevelHost, LevelRef, MenuButtonEvent, MenuRef, MenuReplace, ModContainer, ModFluidTanks,
    NeighbourUpdate, PlayerRef, RegisterConfigsEvent, Registrar, RunModCommandEvent, ServerHost,
    ServerTickEvent, ServerTickPhase, Tag, Text, WorldLifecycleEvent, WorldPhase,
};
// The renderer and client-data half, kept on its own line so the big list stays as rustfmt left it.
use mod_api::{BlockEntitySubmitEvent, BlockEntityUpdateTagEvent, FluidBoxOptions};
// The chest model's layer builders (slice 35), kept on their own line for the same reason.
use mod_api::{
    CubeListBuilder, LayerDefinition, MeshDefinition, ModelPart, PartPose,
    RegisterLayerDefinitionsEvent,
};
// The screen half of a mod menu, kept on its own line so the big list stays as rustfmt left it.
use mod_api::client::widgets::{EditKey, TextEdit};
use mod_api::{ClientHost, Screen, ScreenClickEvent, ScreenDrawEvent, ScreenEvent, ScreenSlot};

use crate::runtime::{
    BucketSource, Click, FREQ_FIELD_RECT, Frequency, MAX_STACK, MenuBlock, MenuRefusal, SLOTS,
    Slot, Stack, Store, TANK_CAPACITY, TabletConfig, TabletState, Tank, TankButton, TankFluid,
    TankStore, WATER_BUCKET, change_button_channel, change_button_id, commit, may_break,
    may_manage, may_read, may_transfer, menu_refusal, plan_click, swap_moved, switch, sync,
    take_allowed, tank_analog_output, tank_bucket_source, tank_eject_amount, tank_switch,
    tank_sync, tank_transfer, typed_channel,
};

/// This mod's id: the config's owner and the registry name the game knows it by.
const MOD_ID: &str = "dimstorage";
/// The dimensional chest of slice 1 (its item has the same id).
const BLOCK: &str = "dimstorage:dimensional_chest";
/// The block entity type the block declares; it is in this mod's namespace.
const BLOCK_ENTITY: &str = "dimensional_chest";
/// The dimensional tank of slice 2 (its item has the same id).
const TANK_BLOCK: &str = "dimstorage:dimensional_tank";
/// The tank's block entity type, also in this mod's namespace.
const TANK_ENTITY: &str = "dimensional_tank";
/// The tank's own menu type (`data/dimstorage/horizon/menu/dim_tank.json`): its
/// screen is upstream's `ScreenDimTank` panel, laid over the block entity.
const TANK_MENU: &str = "dimstorage:dim_tank";
/// The item component that carries a chest's or tank's frequency (`component_types`).
pub const COMPONENT: &str = "dimstorage:frequency";
/// The tablet's item (a carried content item) and its component: the bound frequency
/// and the autocollect flag, upstream's `FrequencyTabletComponent`.
const TABLET_ITEM: &str = "dimstorage:dimensional_tablet";
pub const TABLET_COMPONENT: &str = "dimstorage:frequency_tablet";

/// Register the components that carry a frequency, before content loads.
pub fn declare_component(types: &mut Vec<String>) {
    types.push(COMPONENT.to_owned());
    types.push(TABLET_COMPONENT.to_owned());
}

/// The `dimstorage:frequency` component: the frequency as its canonical text
/// (`public,2`), the same spelling the block entity's compound and the store
/// files already use. Upstream's codec is a record; the port carries its text.
struct FrequencyTag;

impl mod_api::Component for FrequencyTag {
    type Value = Tag;

    fn id(&self) -> &str {
        COMPONENT
    }

    /// A value that is not the frequency text is not this component: the stack
    /// reads as a default-frequency item rather than being guessed at.
    fn decode(&self, value: &Tag) -> Option<Tag> {
        match value {
            Tag::String(_) => Some(value.clone()),
            _ => None,
        }
    }

    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

/// The frequency a stack carries, if any.
fn stack_frequency(stack: &ItemStack) -> Option<Frequency> {
    match stack.get(&FrequencyTag)? {
        Tag::String(text) => Frequency::parse(&text.to_string_lossy()),
        _ => None,
    }
}

/// Write a frequency into a stack's component patch; whether the stack took it.
fn write_stack_frequency(stack: &mut ItemStack, frequency: Frequency) -> bool {
    stack
        .set(&FrequencyTag, Tag::String(frequency.text().as_str().into()))
        .is_ok()
}

/// The chest's and the tank's item Part: a placed block takes the item's
/// frequency, exactly as upstream's implicit-component application does. The
/// frequency is queued into the same pending list the channel command uses;
/// the next tick of the placed block applies it.
pub struct Placed;

#[mod_api::horizon_part]
impl mod_api::ItemPart for Placed {
    fn on_block_placed_by(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::OnBlockPlacedByEvent<'_>,
    ) {
        let Some(frequency) = stack_frequency(event.stack) else {
            return;
        };
        queue_frequency(host, event.pos, frequency);
    }
}

/// Queue a frequency for the block at `pos` (placement), replacing any queued one.
fn queue_frequency(host: &dyn ServerHost, pos: [i32; 3], frequency: Frequency) {
    let dimension = host.dimension().to_owned();
    let mut guard = core();
    let state = guard.get_or_insert_with(Core::default);
    state
        .pending
        .retain(|(dim, at, _)| !(dim == &dimension && *at == pos));
    state.pending.push((dimension, pos, frequency));
}

/// Stamp the frequency onto a broken chest's or tank's own drop (upstream's
/// loot `copy_components` from the block entity). The saved compound is read
/// through the event's held block entity; explosions carry none, so their
/// drops stay plain.
pub fn on_block_drops(level: &dyn LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) -> Flow {
    let Some(block) = level.state_block(event.state) else {
        return Flow::Continue;
    };
    if block != BLOCK && block != TANK_BLOCK {
        return Flow::Continue;
    }
    let Some(entity) = event.block_entity else {
        return Flow::Continue;
    };
    let Some(saved) = level.block_entity_data(entity) else {
        return Flow::Continue;
    };
    let frequency = read_frequency(&saved);
    // Both loot tables drop exactly the block's own item (verified in data/), so every
    // drop here is that item; the hook's LevelHost cannot name items to filter by.
    for drop in event.drops.iter_mut() {
        let _ = write_stack_frequency(&mut drop.stack, frequency.clone());
    }
    Flow::Continue
}
/// The `dimstorage:frequency_tablet` component: the tablet's frequency text and its
/// autocollect flag (`public,7;1`). Upstream's codec is a record; the port carries text.
struct TabletTag;

impl mod_api::Component for TabletTag {
    type Value = Tag;

    fn id(&self) -> &str {
        TABLET_COMPONENT
    }

    /// A value that is not the tablet's text is not this component: the stack reads as
    /// an unbound tablet rather than being guessed at.
    fn decode(&self, value: &Tag) -> Option<Tag> {
        match value {
            Tag::String(_) => Some(value.clone()),
            _ => None,
        }
    }

    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

/// The tablet state a stack carries, if any.
fn stack_tablet(stack: &ItemStack) -> Option<TabletState> {
    match stack.get(&TabletTag)? {
        Tag::String(text) => TabletState::parse(&text.to_string_lossy()),
        _ => None,
    }
}

/// Write the tablet state into a stack's component patch; whether the stack took it.
fn write_stack_tablet(stack: &mut ItemStack, state: &TabletState) -> bool {
    stack
        .set(&TabletTag, Tag::String(state.text().as_str().into()))
        .is_ok()
}

/// Write a tablet state into the held stack through its place (the event's stack is read
/// only); whether the write landed.
fn set_held_tablet(
    host: &mut dyn ServerHost,
    player: u128,
    hand: Hand,
    state: &TabletState,
) -> bool {
    let place = ItemPlace::PlayerHand { player, hand };
    let state = state.clone();
    host.transaction(|host, tx| -> Result<bool, ()> {
        Ok(place.edit(host, tx, |stack| {
            write_stack_tablet(stack, &state);
        }))
    })
    .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// The tablet's allow-list config
// ---------------------------------------------------------------------------

/// The mod's config file, relative to the game's `config/` folder: the name NeoForge's
/// `registerConfig` gives a server config (`<mod id>-server.toml`) when none is chosen.
pub const CONFIG_FILE: &str = "dimstorage-server.toml";

/// The allow list in force, with the file state it was last read from.
struct TabletConfigFile {
    config: TabletConfig,
    /// The file's modification time in milliseconds at the last look. `None` means the text
    /// was just delivered by a config hook (which already includes a world's
    /// `serverconfig/` override), so the next look only records the file's state.
    modified_millis: Option<u64>,
}

static TABLET_CONFIG: Mutex<Option<TabletConfigFile>> = Mutex::new(None);

fn tablet_config_lock() -> std::sync::MutexGuard<'static, Option<TabletConfigFile>> {
    TABLET_CONFIG
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

/// Register the tablet's config: the game writes the default text to `config/` when the file is
/// missing, as upstream's `ModContainer.registerConfig` does.
pub fn register_config(event: &mut RegisterConfigsEvent<'_>) {
    let default = TabletConfig::default().format();
    event.configs.push(
        mod_api::Config::new(MOD_ID, mod_api::ConfigKind::Server, &default).file(CONFIG_FILE),
    );
}

/// A registered config was read (`ModConfigEvent.Loading`): ours becomes the allow list in
/// force. Every mod hears every config, so the id is checked.
pub fn config_loaded(event: &ConfigLoadingEvent<'_>) {
    if event.config.mod_id != MOD_ID {
        return;
    }
    let config = TabletConfig::parse(&event.config.text);
    *tablet_config_lock() = Some(TabletConfigFile {
        config,
        modified_millis: None,
    });
}

/// The allow list in force in the world phase, re-read when the file changed since the last
/// look (a mid-session edit; `config_reloading` needs no hook of its own).
fn tablet_config(host: &dyn Host) -> TabletConfig {
    let Ok(path) = ConfigPath::new(CONFIG_FILE) else {
        return TabletConfig::default();
    };
    let modified = host
        .config_files()
        .stat(&path)
        .ok()
        .flatten()
        .map(|stat| stat.modified_millis);
    let mut guard = tablet_config_lock();
    let entry = guard.get_or_insert(TabletConfigFile {
        config: TabletConfig::default(),
        modified_millis: modified,
    });
    if entry.modified_millis.is_none() {
        // The first look after a load: the loaded text stays in force, only the file's
        // state is recorded, so a world's serverconfig override is not undone here.
        entry.modified_millis = modified;
    } else if modified != entry.modified_millis {
        if let Ok(bytes) = host.config_files().read(&path) {
            entry.config = TabletConfig::parse(&String::from_utf8_lossy(&bytes));
        }
        entry.modified_millis = modified;
    }
    entry.config.clone()
}

/// Write the allow list to the mod's config file through the checked file service and put it in
/// force at once, so the running tablet's next tick reads the edited list (upstream's
/// `ALLOW_LIST.set` saves the config and the value is live). Whether the file was written.
fn write_tablet_config(host: &dyn ServerHost, config: &TabletConfig) -> bool {
    let Ok(path) = ConfigPath::new(CONFIG_FILE) else {
        return false;
    };
    let files = host.config_files();
    if files.write(&path, config.format().as_bytes()).is_err() {
        return false;
    }
    let modified_millis = files
        .stat(&path)
        .ok()
        .flatten()
        .map(|stat| stat.modified_millis);
    *tablet_config_lock() = Some(TabletConfigFile {
        config: config.clone(),
        modified_millis,
    });
    true
}

/// The tablet's item Part: upstream's `DimTablet` use, use-on and inventory tick.
pub struct Tablet;

#[mod_api::horizon_part]
impl mod_api::ItemPart for Tablet {
    /// Upstream's `onItemUseFirst`: crouching on a chest binds the tablet to it (when the
    /// player may access it), crouching elsewhere toggles autocollect.
    fn use_on(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::UseOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let mod_api::HostSide::Server(host) = host else {
            return None;
        };
        tablet_use_on(host, event)
    }

    /// Upstream's `use`: right-click in the air opens the bound store as a menu.
    fn use_item(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let mod_api::HostSide::Server(host) = host else {
            return None;
        };
        tablet_use_item(host, event)
    }

    /// Upstream's `inventoryTick`: autocollect moves the configured items from the
    /// player's inventory into the bound store.
    fn inventory_tick(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::InventoryTickEvent<'_>,
    ) {
        tablet_tick(host, event);
    }
}

/// The connected player with `uuid`, for a message from an item hook (`Players` has no
/// lookup by id; the server's player list is short).
fn player_of(host: &dyn ServerHost, uuid: u128) -> Option<PlayerRef> {
    host.players()
        .server_players()
        .into_iter()
        .find(|player| player.uuid() == uuid)
}

/// The body of the tablet's `use_on`. Returns `None` (no answer) unless it bound, so the
/// block still gets the click as before.
fn tablet_use_on(
    host: &mut dyn ServerHost,
    event: &mut mod_api::UseOnEvent<'_>,
) -> Option<InteractionResult> {
    if event.hand != Hand::Main {
        return None;
    }
    let player = player_of(&*host, event.player)?;
    if !player.entity().is_shift_key_down(&*host).unwrap_or(false) {
        return None;
    }
    // On a chest: bind the tablet to its frequency, as upstream's canAccess gate.
    if let Some(frequency) = chest_frequency(host, event.pos) {
        let mine = owner_text(event.player);
        if may_manage(false, Some(&mine), &frequency) {
            let state = TabletState {
                frequency,
                autocollect: false,
            };
            set_held_tablet(host, event.player, event.hand, &state);
            tell(host, player, "Linked to chest");
            return Some(InteractionResult::Success);
        }
        tell(host, player, "Access Denied!");
        return None;
    }
    // Elsewhere: toggle the bound tablet's autocollect.
    if let Some(mut state) = stack_tablet(event.stack) {
        state.autocollect = !state.autocollect;
        set_held_tablet(host, event.player, event.hand, &state);
        tell(
            host,
            player,
            if state.autocollect {
                "Enabled autocollect"
            } else {
                "Disabled autocollect"
            },
        );
    }
    None
}

/// The body of the tablet's `use_item`: upstream opens `DimTabletMenu` for a bound
/// frequency the player may access. The open itself is queued for the tick's end
/// (`open_tablet_menus`): inside an item use the player's state is swapped in and the
/// LAN hub is held, the moment akashictome measured as unable to open a menu.
fn tablet_use_item(
    host: &mut dyn ServerHost,
    event: &mut mod_api::UseItemEvent<'_>,
) -> Option<InteractionResult> {
    if event.hand != Hand::Main {
        return None;
    }
    let state = stack_tablet(event.stack)?;
    let player = player_of(&*host, event.player)?;
    let mine = owner_text(event.player);
    if !may_manage(false, Some(&mine), &state.frequency) {
        tell(host, player, "That frequency belongs to another player.");
        return Some(InteractionResult::Success);
    }
    {
        let mut guard = core();
        let state_core = guard.get_or_insert_with(Core::default);
        state_core
            .tablet_opens
            .retain(|(who, _)| *who != event.player);
        state_core
            .tablet_opens
            .push((event.player, state.frequency.clone()));
    }
    Some(InteractionResult::Success)
}

/// The body of the tablet's `inventory_tick`: for every player inventory slot holding an
/// item on the tablet's list, deposit what the store takes and put the rest back.
fn tablet_tick(host: &mut dyn ServerHost, event: &mut mod_api::InventoryTickEvent<'_>) {
    let Some(state) = stack_tablet(event.stack) else {
        return;
    };
    if !state.autocollect {
        return;
    }
    let Some(player) = host.players().acting_player() else {
        return;
    };
    let uuid = player.uuid();
    // The allow list in force: the config file's, read once per tick (a mid-session edit
    // is re-read here; the world's serverconfig copy arrives through `config_loading`).
    let collects = tablet_config(&*host);
    for slot in 0..MAIN_SLOTS as i32 {
        let place = ItemPlace::PlayerSlot { player: uuid, slot };
        let Some(stack) = place.stack(host) else {
            continue;
        };
        let id = stack.item().id(&*host);
        if !collects.collects(&id) {
            continue;
        }
        let Some(stored) = StoredItem::of(&*host, &stack) else {
            continue;
        };
        let left = {
            let mut guard = core();
            let state_core = guard.get_or_insert_with(Core::default);
            // Before the world loads there is no store to collect into (the first server
            // tick loads it); a deposit would land in the store the load then replaces.
            if state_core.world.is_none() {
                stored.count()
            } else {
                let left = state_core
                    .store
                    .deposit(&state.frequency, &stored, MAX_STACK);
                if left != stored.count() {
                    state_core.dirty = true;
                }
                left
            }
        };
        let moved = stored.count().saturating_sub(left);
        if moved > 0 {
            let resource = ItemResource::of(&stack);
            let _ = host.transaction(|host, tx| -> Result<u32, ()> {
                Ok(place.extract(host, tx, &resource, moved))
            });
        }
    }
}
/// The store lives beside the world, so backups and the world travel together.
const STORE_DIR: &str = "dimstorage";
const STORE_FILE: &str = "inventories.dat";
/// The tanks' contents live in their own file beside the chests': upstream keeps
/// both in one `SavedData`, and this port keeps one file per store.
const TANK_FILE: &str = "tanks.dat";
/// Write at most once a second; a crash loses at most that much.
const SAVE_INTERVAL_TICKS: u64 = 20;
/// The chest's own mod menu type (`data/dimstorage/horizon/menu/dim_chest.json`, 54 slots and
/// the state data slots its screen draws): upstream's `DimChestMenu` is the mod's own menu, not
/// a vanilla one. A mod container on a vanilla menu type is a blockless menu at c666da0, where
/// only the new `menu_button_click` fires with no block entity, so its screen buttons could
/// never reach the chest (measured: the lock presses left it unlocked, run 51423628567).
const MENU: &str = "dimstorage:dim_chest";
/// The main inventory slots a player has, for `/dimstorage take`'s room check.
const MAIN_SLOTS: u32 = 36;

// ---------------------------------------------------------------------------
// The store's slot: one item, with the id a stack is and the saved compound it carries
// ---------------------------------------------------------------------------

/// One stored item: the id the game showed, the count, and the stack's saved compound (components
/// and damage included), exactly as `ItemStack.CODEC` writes it.
///
/// [`Slot::encode`] and [`Slot::decode`] are part of the pure store and take no host, so the text is
/// the stack's **network NBT** in hex: the only lossless, host-free form the SDK offers (a saved item
/// compound, read back with `Tag::try_from`). The `i <slot> hex:<bytes>` lines are the port's own
/// format, as the notes say; the `f <frequency>` lines stay readable.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredItem {
    id: String,
    count: u32,
    nbt: Compound,
}

impl StoredItem {
    /// The store's value for a real stack; `None` for an item whose id this game does not know.
    fn of(host: &dyn Host, stack: &ItemStack) -> Option<Self> {
        let nbt = stack.to_nbt(host)?;
        Some(Self {
            id: stack.item().id(host),
            count: stack.count(),
            nbt,
        })
    }

    /// The stack a stored item stands for, including its components and damage.
    fn to_stack(&self, host: &dyn Host) -> Option<ItemStack> {
        if let Some(stack) = ItemStack::from_nbt(host, &self.nbt) {
            return Some(stack);
        }
        // A compound the game refuses falls back to the bare item and count, so a stored item is
        // never lost to a component this build does not know.
        let key: ItemKey = host.item_key(&Identifier::parse(&self.id).ok()?)?;
        ItemStack::new(key, self.count)
    }

    /// The stack's identity without its count: the id and its components, which is what
    /// `ItemStack.isSameItem` compares for a container.
    fn kind(&self) -> (String, Compound) {
        let mut kind = self.nbt.clone();
        kind.remove(&"count".into());
        (self.id.clone(), kind)
    }
}

impl Slot for StoredItem {
    fn encode(&self) -> String {
        let tag = Tag::from(&self.nbt);
        match Vec::<u8>::try_from(&tag) {
            Ok(bytes) => {
                let mut text = String::with_capacity(4 + bytes.len() * 2);
                text.push_str("hex:");
                for byte in bytes {
                    let _ = write!(text, "{byte:02x}");
                }
                text
            }
            // A compound past the network limits cannot be written; an empty slot is better than a
            // half-written file. `Store::encode` still produces a line, which drops the item.
            Err(_) => "hex:".to_owned(),
        }
    }

    fn decode(text: &str) -> Option<Self> {
        let bytes = unhex(text.strip_prefix("hex:")?)?;
        let Tag::Compound(nbt) = Tag::try_from(bytes).ok()? else {
            return None;
        };
        let id = match nbt.get(&"id".into()) {
            Some(Tag::String(id)) => id.to_string_lossy(),
            _ => return None,
        };
        let count = match nbt.get(&"count".into()) {
            Some(Tag::Int(count)) => u32::try_from(*count).ok()?,
            Some(Tag::Long(count)) => u32::try_from(*count).ok()?,
            None => 1,
            _ => return None,
        };
        (count > 0).then_some(Self { id, count, nbt })
    }
}

impl Stack for StoredItem {
    fn count(&self) -> u32 {
        self.count
    }

    /// `count` items of this kind. The pure store never asks for zero (it splits a slot only
    /// below its count), so a zero is clamped to one rather than producing an impossible stack.
    fn with_count(&self, count: u32) -> Self {
        let count = count.max(1);
        let mut nbt = self.nbt.clone();
        nbt.insert(
            "count".into(),
            Tag::Int(i32::try_from(count).unwrap_or(i32::MAX)),
        );
        Self {
            id: self.id.clone(),
            count,
            nbt,
        }
    }

    fn same_kind(&self, other: &Self) -> bool {
        self.kind() == other.kind()
    }
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    let digits = text.as_bytes();
    let mut bytes = Vec::with_capacity(text.len() / 2);
    for pair in digits.chunks(2) {
        let high = hex_digit(pair[0])?;
        let low = hex_digit(pair[1])?;
        bytes.push((high << 4) | low);
    }
    Some(bytes)
}

fn hex_digit(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        b'A'..=b'F' => Some(digit - b'A' + 10),
        _ => None,
    }
}

/// A chest's slots as the store keeps them; a stack the game cannot name is dropped (it is not
/// reachable through any id, so it cannot be shared).
fn stored_slots(host: &dyn Host, items: &[Option<ItemStack>]) -> Vec<Option<StoredItem>> {
    items
        .iter()
        .map(|slot| slot.as_ref().and_then(|stack| StoredItem::of(host, stack)))
        .collect()
}

/// The store's slots as a chest's item slots, `SLOTS` long.
fn stacks(host: &dyn Host, items: &[Option<StoredItem>]) -> Vec<Option<ItemStack>> {
    let mut out: Vec<Option<ItemStack>> = items
        .iter()
        .map(|slot| slot.as_ref().and_then(|item| item.to_stack(host)))
        .collect();
    out.resize(SLOTS, None);
    out.truncate(SLOTS);
    out
}

// ---------------------------------------------------------------------------
// The port's state
// ---------------------------------------------------------------------------

/// The port's state: the store, each chest's last synced slots, and the work a hook defers.
struct Core {
    world: Option<PathBuf>,
    store: Store<StoredItem>,
    /// Every frequency's tank contents, the world's fluid truth.
    tanks: TankStore,
    /// Each chest's last synced slots, by its own uid (it moves with the block entity, so a piston
    /// move does not confuse the merge).
    snapshots: HashMap<u64, Vec<Option<StoredItem>>>,
    /// Each tank's last contents sent to its clients, by uid: a change is re-sent as the block
    /// entity's update tag (the renderer draws from the client copy).
    tank_shown: HashMap<u64, Tank>,
    /// Each chest's last frequency and lock sent to its clients, by uid: the chest's indicator
    /// draws from the client copy, so a change is re-sent as its update tag.
    chest_shown: HashMap<u64, (Frequency, bool)>,
    /// Each chest's lid slide, by position, for the in-world renderer (upstream's
    /// `movablePartState`, stepped once per client tick from the `open` state).
    chests: HashMap<[i32; 3], LidAnim>,
    /// Frequencies a chest must take from `/dimstorage channel`; the block entity is not in the
    /// world when the command runs.
    pending: Vec<(String, [i32; 3], Frequency)>,
    /// The loaded chests of each channel, by uid, with the server tick each last ticked in. Each
    /// chest's copy of the channel is a *share* of it ([`runtime::share`]), so two loaded chests
    /// can never dispense the same items.
    mirrors: BTreeMap<Frequency, BTreeMap<u64, Mirror>>,
    /// The tablet menus a player asked to open; drained at the tick's end (the open needs the
    /// LAN hub free, which an item use is not).
    tablet_opens: Vec<(u128, Frequency)>,
    /// Each open tablet menu: the channel it shows and the slots it last synced.
    tablet_menus: HashMap<(u128, i32), TabletMenu>,
    dirty: bool,
    ticks: u64,
    last_save: u64,
}

impl Default for Core {
    fn default() -> Self {
        Core {
            world: None,
            store: Store::new(),
            tanks: TankStore::new(),
            snapshots: HashMap::new(),
            tank_shown: HashMap::new(),
            chest_shown: HashMap::new(),
            chests: HashMap::new(),
            pending: Vec::new(),
            mirrors: BTreeMap::new(),
            tablet_opens: Vec::new(),
            tablet_menus: HashMap::new(),
            dirty: false,
            ticks: 0,
            last_save: 0,
        }
    }
}

/// The store is world-global (one per frequency, shared by every chest in every dimension), so it is
/// process state rather than a field of one block entity. `Hooks` is `Send + Sync`, and a `static`
/// `Mutex` is the smallest way to keep the one store the game needs.
static CORE: Mutex<Option<Core>> = Mutex::new(None);

fn core() -> std::sync::MutexGuard<'static, Option<Core>> {
    CORE.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// The comparator strength each loaded tank currently reports, keyed by
/// (dimension, position) — the same key the tank mirror table uses. The pin's
/// `analog_output` hook receives a `&dyn LevelHost`, which cannot resolve a
/// block entity from a position, so the tank's own tick (which owns the
/// channel balance) publishes its strength here and the Part reads the mirror.
/// A tank tick runs every game tick, so the value is at most one tick old; a
/// change is woken into neighbouring comparators with an `OutputSignal`
/// neighbour update, exactly as the hook's documentation prescribes.
type AnalogCache = HashMap<(String, [i32; 3]), i32>;

static ANALOG: std::sync::LazyLock<Mutex<AnalogCache>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

fn analog_lock() -> std::sync::MutexGuard<'static, HashMap<(String, [i32; 3]), i32>> {
    ANALOG.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// The strength a comparator reads at `pos` in `dimension`, or 0 before the
/// tank there has ticked.
fn analog_at(dimension: &str, pos: [i32; 3]) -> i32 {
    analog_lock()
        .get(&(dimension.to_owned(), pos))
        .copied()
        .unwrap_or(0)
        .clamp(0, 15)
}

/// Publish one tank's comparator strength. A changed value wakes the
/// comparators beside it; an equal value does nothing, so an idle tank costs
/// no neighbour updates.
fn publish_tank_analog(host: &mut dyn ServerHost, dimension: &str, pos: [i32; 3], amount: i32) {
    let strength = tank_analog_output(amount);
    let changed = analog_lock().insert((dimension.to_owned(), pos), strength) != Some(strength);
    if changed
        && let Some(level) = host.level(dimension)
        && let Some(state) = level.block_state(&*host, pos)
    {
        let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::OutputSignal);
    }
}

/// The longest channel text the field takes: an `i32` in decimal, so every
/// channel the store can hold is typeable (upstream's EditBox caps at 3).
const FREQ_MAX_CHARS: usize = 10;

/// The tank screen's frequency field: upstream's `FrequencyText`, an EditBox at
/// [`FREQ_FIELD_RECT`]. It lives between frames because the screen is redrawn
/// every frame and the typed characters and edit keys arrive through their own
/// hooks; `channel` is the menu's channel it was last filled from, so a retune
/// updates the text while the player is not typing.
struct FreqField {
    edit: TextEdit,
    focused: bool,
    channel: Option<i32>,
    /// Whether the open screen draws the field: the chest's and the tank's do,
    /// a stock menu's does not, so only their presses may focus it.
    shown: bool,
}

impl FreqField {
    fn fresh() -> Self {
        Self {
            edit: TextEdit::new(FREQ_MAX_CHARS),
            focused: false,
            channel: None,
            shown: false,
        }
    }
}

static FREQ_FIELD: std::sync::LazyLock<Mutex<FreqField>> =
    std::sync::LazyLock::new(|| Mutex::new(FreqField::fresh()));

fn freq_field() -> std::sync::MutexGuard<'static, FreqField> {
    FREQ_FIELD
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

/// The frequency screen's settings panel: upstream's `PanelScreen` state, kept
/// between frames like the frequency field. Its toggle slides the frequency
/// widgets out and back in; a real menu starts it closed, and the chest's and
/// the tank's screens share it because only one screen is open at a time.
static SETTINGS_PANEL: std::sync::LazyLock<Mutex<crate::runtime::SettingsPanel>> =
    std::sync::LazyLock::new(|| Mutex::new(crate::runtime::SettingsPanel::closed()));

fn settings_panel() -> std::sync::MutexGuard<'static, crate::runtime::SettingsPanel> {
    SETTINGS_PANEL
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

/// The settings toggle at [`crate::runtime::SETTINGS_BUTTON_RECT`] from the
/// screen's own carried GUI `texture`: upstream's `PanelScreen` button
/// background and its open or close arrow (the arrow a few pixels left of the
/// button's own edge).
fn draw_settings_toggle(event: &mut ScreenDrawEvent<'_>, texture: &str, close_arrow: bool) {
    let [x, y] = event.origin;
    let [bx, by, width, height] = crate::runtime::SETTINGS_BUTTON_RECT;
    let [bx, by] = [x + bx, y + by];
    event.draw.sprite(
        texture,
        [176.0, 16.0, 20.0, 20.0],
        [bx, by, width, height],
        None,
    );
    let (icon_x, dx) = if close_arrow {
        (212.0, 4.0)
    } else {
        (196.0, 6.0)
    };
    event.draw.sprite(
        texture,
        [icon_x, 16.0, 8.0, 20.0],
        [bx + dx, by - 3.0, 8.0, 20.0],
        None,
    );
}

/// One frequency-screen button: a raised box with its state label, at
/// `rect` panel-relative.
fn draw_button(event: &mut ScreenDrawEvent<'_>, rect: [f32; 4], label: &str) {
    let [ox, oy] = event.origin;
    let [bx, by, width, height] = rect;
    let [bx, by] = [ox + bx, oy + by];
    event.draw.fill([bx, by, width, height], 0xFFC6_C6C6);
    event.draw.fill([bx, by, width, 1.0], 0xFF8B_8B8B);
    let at = [bx + 4.0, by + 6.0];
    event.draw.text(label, at, 0xFF40_4040, false);
}

/// The frequency text field at [`FREQ_FIELD_RECT`]: the channel shown unless the
/// player is typing, and the caret while it has the focus. It also marks the
/// field on screen, so the input hooks take presses only on a screen that draws
/// it (the chest's and the tank's menu share this one field).
fn draw_frequency_field(event: &mut ScreenDrawEvent<'_>, channel: i32) {
    let [ox, oy] = event.origin;
    let mut field = freq_field();
    if !field.focused && field.channel != Some(channel) {
        field.channel = Some(channel);
        field.edit.set_value(&channel.to_string());
    }
    field.shown = true;
    let [fx, fy, width, height] = FREQ_FIELD_RECT;
    let [fx, fy] = [ox + fx, oy + fy];
    event.draw.fill([fx, fy, width, height], 0xFF10_1010);
    event.draw.fill([fx, fy, width, 1.0], 0xFFA0_A0A0);
    event
        .draw
        .fill([fx, fy + height - 1.0, width, 1.0], 0xFFA0_A0A0);
    event
        .draw
        .text(&field.edit.value, [fx + 4.0, fy + 4.0], 0xFFE0_E0E0, false);
    if field.focused {
        let caret = 4.0 + field.edit.value.chars().count() as f32 * 6.0;
        event
            .draw
            .fill([fx + caret, fy + 3.0, 1.0, height - 6.0], 0xFFFF_FFFF);
    }
}

/// A left press on the tank's or the chest's screen: a press inside the frequency field focuses
/// it and goes no further (the typed characters arrive through their own hooks);
/// a press elsewhere drops its focus.
pub fn screen_mouse_pressed(
    _host: &dyn ClientHost,
    event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>,
) -> Flow {
    if event.button != 0 {
        return Flow::Continue;
    }
    let at = [
        event.screen.mouse[0] - event.screen.rect[0],
        event.screen.mouse[1] - event.screen.rect[1],
    ];
    let mut field = freq_field();
    // Only a screen that draws the field takes its presses: the chest's and the
    // tank's menus are stock/mod menu types, so the menu id alone cannot tell
    // them from a vanilla chest's screen.
    if !field.shown {
        return Flow::Continue;
    }
    if crate::runtime::in_rect(at, FREQ_FIELD_RECT) {
        field.focused = true;
        field.edit.move_cursor_to_end(false);
        event.cancelled = true;
        return Flow::Cancel;
    }
    field.focused = false;
    Flow::Continue
}

/// A typed character while the frequency field has the focus: the field
/// takes it (upstream's EditBox) and it goes no further.
pub fn screen_char_typed(
    _host: &dyn ClientHost,
    event: &mut mod_api::ScreenCharTypedPreEvent<'_>,
) -> Flow {
    let mut field = freq_field();
    if !field.focused {
        return Flow::Continue;
    }
    field.edit.insert_text(event.c.encode_utf8(&mut [0; 4]));
    event.cancelled = true;
    Flow::Cancel
}

/// A key press while the frequency field has the focus: the field's
/// editing keys (backspace, delete, arrows, home/end, Ctrl+A).
pub fn screen_key_pressed(
    _host: &dyn ClientHost,
    event: &mut mod_api::ScreenKeyPressedPreEvent<'_>,
) -> Flow {
    let mut field = freq_field();
    if !field.focused {
        return Flow::Continue;
    }
    let shift = event.modifiers & 1 != 0;
    let ctrl = event.modifiers & 2 != 0;
    let key = match event.key {
        "key.keyboard.backspace" => EditKey::Backspace,
        "key.keyboard.delete" => EditKey::Delete,
        "key.keyboard.left" => EditKey::Left,
        "key.keyboard.right" => EditKey::Right,
        "key.keyboard.home" => EditKey::Home,
        "key.keyboard.end" => EditKey::End,
        "key.keyboard.a" if ctrl => EditKey::SelectAll,
        _ => return Flow::Continue,
    };
    let _ = field.edit.key(key, ctrl, shift);
    event.cancelled = true;
    Flow::Cancel
}

/// A screen closed: forget the field and the settings panel, so the next menu
/// starts from its own channel with no stale focus and a closed panel (the
/// chest's menu opens it closed, as upstream's `isOpen = false`).
pub fn screen_closing(_host: &dyn ClientHost, _event: &mut mod_api::ScreenClosingEvent<'_>) {
    *freq_field() = FreqField::fresh();
    *settings_panel() = crate::runtime::SettingsPanel::closed();
}

/// A client tick: the settings panel advances one slide step, so its pace is
/// the tick's (eight steps of 10 px) rather than the render frame rate's, which
/// varies with the scene's load and made the widgets' visibility a race in the
/// hosted harness.
pub fn client_tick(_host: &mut dyn ClientHost, _event: &mut mod_api::ClientTickPostEvent) {
    settings_panel().frame();
}

/// A uid for a block entity, unique across a save: the time and a counter.
fn fresh_uid() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let count = NEXT.fetch_add(1, Ordering::Relaxed);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos() as u64);
    now.rotate_left(17) ^ count.wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// Whether a tank's saved compound carries auto-eject on (absent is off, as upstream's
/// default; a tank saved before this slice reads off and upgrades on toggle).
fn read_eject(nbt: &Compound) -> bool {
    match nbt.get(&"auto_eject".into()) {
        Some(Tag::Byte(on)) => *on != 0,
        Some(Tag::Int(on)) => *on != 0,
        _ => false,
    }
}

/// Whether a tank's saved compound is locked: upstream's `locked` on the shared frequency
/// owner (absent is unlocked, its default). A locked tank moves no fluid through it.
fn read_locked(nbt: &Compound) -> bool {
    match nbt.get(&"locked".into()) {
        Some(Tag::Byte(on)) => *on != 0,
        Some(Tag::Int(on)) => *on != 0,
        _ => false,
    }
}

/// Push this tank's channel fluid to neighbouring fluid handlers, upstream's
/// `ejectLiquid`: per tick, per side, at most [`tank_eject_amount`] millibuckets,
/// skipping a same-frequency tank neighbour (the channel is already shared). The
/// neighbour insert commits in a transaction first; only what it took is drained
/// from the channel store, so a refused push leaves the source whole.
fn eject_tick(host: &mut dyn ServerHost, dimension: &str, pos: [i32; 3], frequency: &Frequency) {
    let Some(level) = host.level(dimension) else {
        return;
    };
    const SIDES: [([i32; 3], Direction); 6] = [
        ([1, 0, 0], Direction::West),
        ([-1, 0, 0], Direction::East),
        ([0, 1, 0], Direction::Down),
        ([0, -1, 0], Direction::Up),
        ([0, 0, 1], Direction::North),
        ([0, 0, -1], Direction::South),
    ];
    for (offset, face) in SIDES {
        let npos = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
        if let Some(entity) = our_tank_entity(&*host, level, npos)
            && let Some(data) = entity.data(&*host)
            && &read_frequency(&data) == frequency
        {
            continue;
        }
        let held = {
            let guard = core();
            guard.as_ref().and_then(|state| state.tanks.get(frequency))
        };
        let Some(fluid) = held else {
            return;
        };
        let want = tank_eject_amount(fluid.amount, true);
        if want <= 0 {
            return;
        }
        let want_u32 = u32::try_from(want).unwrap_or(0);
        let Some(key) = host.fluid_key(&fluid.id) else {
            continue;
        };
        let resource = FluidResource::of(&FluidStack::new(key, 1));
        let mut inserted = 0u32;
        for _ in 0..16 {
            if inserted >= want_u32 {
                break;
            }
            let took = host
                .transaction(|host, tx| -> Result<u32, ()> {
                    let Some(tanks) = level.capability(host, &FLUIDS, npos, Some(face)) else {
                        return Ok(0);
                    };
                    Ok(tanks.insert(host, tx, 0, &resource, want_u32 - inserted))
                })
                .unwrap_or(0);
            if took == 0 {
                break;
            }
            inserted += took;
        }
        if inserted > 0 {
            let mut guard = core();
            let state = guard.get_or_insert_with(Core::default);
            if state
                .tanks
                .drain(frequency, &fluid.id, i32::try_from(inserted).unwrap_or(0))
                .is_some()
            {
                state.dirty = true;
            }
        }
    }
}

/// The chest's frequency from its saved compound; the default when absent or unreadable. Inserts
/// the default so the chest keeps it.
fn be_frequency(nbt: &mut Compound) -> Frequency {
    if let Some(Tag::String(text)) = nbt.get(&"frequency".into())
        && let Some(frequency) = Frequency::parse(&text.to_string_lossy())
    {
        return frequency;
    }
    let frequency = Frequency::DEFAULT;
    set_be_frequency(nbt, &frequency);
    frequency
}

/// The chest's frequency, read-only (the default when absent).
fn read_frequency(nbt: &Compound) -> Frequency {
    nbt.get(&"frequency".into())
        .and_then(|tag| match tag {
            Tag::String(text) => Frequency::parse(&text.to_string_lossy()),
            _ => None,
        })
        .unwrap_or(Frequency::DEFAULT)
}

fn set_be_frequency(nbt: &mut Compound, frequency: &Frequency) {
    nbt.insert(
        "frequency".into(),
        Tag::String(frequency.text().as_str().into()),
    );
}

/// The chest's uid, made and kept on first use.
fn be_uid(nbt: &mut Compound) -> u64 {
    if let Some(Tag::Long(uid)) = nbt.get(&"uid".into()) {
        return *uid as u64;
    }
    let uid = fresh_uid();
    nbt.insert("uid".into(), Tag::Long(uid as i64));
    uid
}

// ---------------------------------------------------------------------------
// The store file
// ---------------------------------------------------------------------------

fn store_path(world: &Path) -> PathBuf {
    world.join(STORE_DIR).join(STORE_FILE)
}

fn tank_path(world: &Path) -> PathBuf {
    world.join(STORE_DIR).join(TANK_FILE)
}

fn load_store(world: &Path) -> Store<StoredItem> {
    let path = store_path(world);
    let Ok(text) = fs::read_to_string(&path) else {
        return Store::new();
    };
    // A corrupt line is skipped by the decoder; its warning has no route to the player at this pin
    // (the SDK exports no logger, and a native mod may not add a crate), and the rest still loads.
    let (store, _warnings) = Store::<StoredItem>::decode(&text);
    store
}

fn load_tanks(world: &Path) -> TankStore {
    let path = tank_path(world);
    let Ok(text) = fs::read_to_string(&path) else {
        return TankStore::new();
    };
    let (tanks, _warnings) = TankStore::decode(&text);
    tanks
}

/// Write the stores atomically: a `.tmp` beside each, then a rename.
fn save_store(world: &Path) {
    let (inventories, tanks) = {
        let guard = core();
        let Some(state) = guard.as_ref() else {
            return;
        };
        if !state.dirty {
            return;
        }
        (state.store.encode(), state.tanks.encode())
    };
    let dir = world.join(STORE_DIR);
    let saved = write_file(&dir, STORE_FILE, &inventories) & write_file(&dir, TANK_FILE, &tanks);
    if saved {
        let mut guard = core();
        if let Some(state) = guard.as_mut() {
            state.dirty = false;
            state.last_save = state.ticks;
        }
    }
}

/// `<dir>/<name>` written through a temporary and a rename; whether it landed. A failed write keeps
/// the store dirty, so the next tick tries again; the SDK has no logger to tell the player with.
fn write_file(dir: &Path, name: &str, text: &str) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let temporary = dir.join(format!("{name}.tmp"));
    if fs::write(&temporary, text.as_bytes()).is_err() {
        return false;
    }
    fs::rename(&temporary, dir.join(name)).is_ok()
}

/// Load the store of the open world, once per world: `WorldOpenReady` is not a phase at this pin, so
/// the first server tick (or the first chest tick) of a world does it, and every close phase clears
/// it so the next world loads its own.
fn ensure_world(host: &mut dyn ServerHost) {
    let loaded = {
        let guard = core();
        guard.as_ref().is_some_and(|state| state.world.is_some())
    };
    if loaded {
        return;
    }
    let dir = host.world_dir();
    let Some(dir) = dir else {
        return;
    };
    let mut guard = core();
    let state = guard.get_or_insert_with(Core::default);
    if state.world.as_deref() == Some(dir.as_path()) {
        return;
    }
    state.store = load_store(&dir);
    state.tanks = load_tanks(&dir);
    state.snapshots.clear();
    state.pending.clear();
    state.chests.clear();
    state.dirty = false;
    state.ticks = 0;
    state.last_save = 0;
    state.world = Some(dir);
}

/// Forget the open world, saving it first when asked.
fn close_world(save: bool) {
    let world = {
        let guard = core();
        guard.as_ref().and_then(|state| state.world.clone())
    };
    if save && let Some(world) = world {
        save_store(&world);
    }
    let mut guard = core();
    if let Some(state) = guard.as_mut() {
        state.world = None;
        state.store = Store::new();
        state.tanks = TankStore::new();
        state.snapshots.clear();
        state.pending.clear();
        state.tablet_opens.clear();
        state.tablet_menus.clear();
        state.chests.clear();
        state.dirty = false;
    }
    // The comparator mirror's positions belong to the world that just closed.
    analog_lock().clear();
}

// ---------------------------------------------------------------------------
// Declarations
// ---------------------------------------------------------------------------

/// Declare the chest: a block entity type with its Part and its first saved compound, and the
/// 54-slot container shown as the vanilla 9x6 menu.
pub fn declare(r: &mut dyn Registrar) {
    let chest = r.block_key(BLOCK);
    let kind = r
        .block_entity_type(BLOCK_ENTITY)
        .blocks(&[BLOCK_ENTITY])
        .build();
    r.block_part(chest, Chest);
    r.block_entity_part(&kind, ChestEntity)
        .expect("the chest's Part attaches to the type this mod just declared");
    r.block_container(&chest, container());
    let chest_item = r.item_key(BLOCK);
    r.item_part(chest_item, Placed);
    let tablet = r.item_key(TABLET_ITEM);
    r.item_part(tablet, Tablet);
}

/// Declare the tank: a block entity type with its Part, and one 16000 mB tank every
/// side may fill and drain, so a bucket, a pipe or a hopper-style handler reaches it.
pub fn declare_tank(r: &mut dyn Registrar) {
    let tank = r.block_key(TANK_BLOCK);
    let kind = r
        .block_entity_type(TANK_ENTITY)
        .blocks(&[TANK_ENTITY])
        .build();
    r.block_entity_part(&kind, TankBlock)
        .expect("the tank's Part attaches to the type this mod just declared");
    r.block_fluids(&tank, tanks());
    // Upstream's DimTankMenu is the tank's screen over its block entity, with no
    // item slots of its own. The pin's menu types need at least one container
    // slot, and a block menu must match its container's count: one slot, hidden
    // by the screen, is the minimum expressible shape.
    r.block_container(&tank, tank_container());
    let tank_item = r.item_key(TANK_BLOCK);
    r.item_part(tank_item, Placed);
}

/// The tank's one container slot: reachable from no face and holding nothing the
/// port writes; the tank's screen hides it (`Screen.slots[0] = None`).
fn tank_container() -> ModContainer {
    ModContainer {
        slots: 1,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: Vec::new(),
        outputs: Vec::new(),
        menu: Some(TANK_MENU.to_owned()),
        facing: None,
    }
}

/// The tank's fluid capability: one tank of the upstream capacity, every face on
/// both the fill and the drain side.
fn tanks() -> ModFluidTanks {
    // The type is non-exhaustive, so it is built from its default.
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![TANK_CAPACITY];
    tanks.faces = [vec![0], vec![0], vec![0], vec![0], vec![0], vec![0]];
    tanks.inputs = vec![0];
    tanks.outputs = vec![0];
    tanks
}

/// 54 slots reachable from every side, shown as the vanilla 9x6 menu.
fn container() -> ModContainer {
    let all: Vec<usize> = (0..SLOTS).collect();
    ModContainer {
        slots: SLOTS,
        faces: [
            all.clone(),
            all.clone(),
            all.clone(),
            all.clone(),
            all.clone(),
            all,
        ],
        inputs: (0..SLOTS).collect(),
        outputs: (0..SLOTS).collect(),
        menu: Some(MENU.to_owned()),
        facing: None,
    }
}

/// `/dimstorage …` and its upstream alias `/dimtablet …`: the same command family under both roots.
/// Upstream registers `dimtablet` and redirects `dimstorage` to it; the pin has no redirect, so both
/// are registered and [`run_command`] folds the alias onto the canonical root.
pub fn declare_commands(commands: &mut Vec<Command>) {
    let usages = [
        "channel <pos:block_pos> <channel:integer>",
        "own <pos:block_pos>",
        "lock <pos:block_pos>",
        "info <pos:block_pos>",
        "eject <pos:block_pos>",
        "put <pos:block_pos> <count:integer>",
        "take <pos:block_pos> <slot:integer> <count:integer>",
        "add",
        "remove",
        "list",
        "removeAll",
    ];
    for root in crate::runtime::COMMAND_ROOTS {
        for usage in usages {
            commands.push(Command::new(&format!("{root} {usage}")));
        }
    }
}

// ---------------------------------------------------------------------------
// The chest's Part
// ---------------------------------------------------------------------------

/// The chest's Part: the initial compound, the tick and the per-tick merge with the shared store.
pub struct Chest;

#[mod_api::horizon_part]
impl BlockPart for Chest {
    /// A chest's inventory changed outside its tick: a player's menu or a hopper. Commit the change
    /// to the authoritative store **at once** and push the result into every other loaded chest of
    /// the channel, so no sibling can hand out contents the store no longer holds between ticks.
    fn contents_changed(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::ContentsChangedEvent,
    ) {
        on_contents_changed(host, event.level, [event.pos.x, event.pos.y, event.pos.z]);
    }
}

thread_local! {
    /// Set while one access is being pushed into the other mirrors, so those mirrors' own notices
    /// do not push it back: without it two chests of one channel would notify each other forever
    /// on the server thread.
    static SYNCING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Commit one chest's access to the store and align every other loaded mirror of the channel.
fn on_contents_changed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    if SYNCING.with(std::cell::Cell::get) {
        return;
    }
    SYNCING.with(|flag| flag.set(true));
    push_access(host, level, pos);
    SYNCING.with(|flag| flag.set(false));
}

/// The body of [`on_contents_changed`], under the re-entrancy guard.
fn push_access(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(entity) = our_entity(&*host, level, pos) else {
        return;
    };
    let Some(mut data) = entity.data(&*host) else {
        return;
    };
    let frequency = read_frequency(&data);
    let uid = be_uid(&mut data);
    let current = read_slots(&*host, entity);
    let seats: Vec<(u64, String, [i32; 3])> = {
        let mut guard = core();
        let Some(state) = guard.as_mut() else {
            return;
        };
        let snapshot = state.snapshots.get(&uid).cloned();
        let write = commit(
            &stored_slots(&*host, &current),
            snapshot.as_deref(),
            &mut state.store,
            &frequency,
        );
        if write.changed {
            state.dirty = true;
        }
        if write.refused {
            // The store refused this channel (a new frequency at the cap): drop the
            // snapshot so the chest's kept copy is re-presented as a bootstrap next
            // tick instead of being read against the store's empty answer.
            state.snapshots.remove(&uid);
        } else {
            // This chest's new snapshot is what the store holds for it, after the delta.
            state.snapshots.insert(uid, state.store.slots(&frequency));
        }
        let limit = SYNC_MIRRORS_PER_ACCESS;
        state
            .mirrors
            .get(&frequency)
            .map(|mirrors| {
                mirrors
                    .iter()
                    .filter(|(other, _)| **other != uid)
                    .take(limit)
                    .map(|(id, mirror)| (*id, mirror.dimension.clone(), mirror.pos))
                    .collect()
            })
            .unwrap_or_default()
    };
    if seats.is_empty() {
        return;
    }
    let slots = {
        let guard = core();
        guard
            .as_ref()
            .map(|state| state.store.slots(&frequency))
            .unwrap_or_default()
    };
    let stacks = stacks(&*host, &slots);
    for (other, dimension, at) in seats {
        let Some(level) = host.level(&dimension) else {
            continue;
        };
        let Some(entity) = our_entity(&*host, level, at) else {
            continue;
        };
        let _ = host.transaction(|host, tx| -> Result<(), ()> {
            for (slot, stack) in stacks.iter().enumerate() {
                let _ = entity.set_item_slot(
                    host,
                    tx,
                    u32::try_from(slot).unwrap_or(u32::MAX),
                    stack.clone(),
                );
            }
            Ok(())
        });
        let mut guard = core();
        if let Some(state) = guard.as_mut() {
            state.snapshots.insert(other, slots.clone());
        }
    }
}

/// The chest's block-entity Part: a **separate type** from the block Part, because the engine
/// refuses one part type attached to a block id twice and a block-entity part registers against
/// the block it belongs to.
pub struct ChestEntity;

#[mod_api::horizon_part]
impl BlockPart for ChestEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for ChestEntity {
    /// A fresh chest starts on the default public/1 frequency, as upstream's `new Frequency()`.
    fn block_entity(
        &self,
        _level: mod_api::LevelSide,
        _event: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        let mut nbt = Compound::new();
        set_be_frequency(&mut nbt, &Frequency::DEFAULT);
        Some(nbt)
    }

    /// The chest ticks on the server (`EntityBlock.getTicker`).
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        tick_chest(host, event);
    }

    /// What a client gets of the chest: its frequency and lock, so the
    /// renderer's indicator can draw them (upstream's update packet carries
    /// both, and the rotation).
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = Compound::new();
        tag.insert(
            "frequency".into(),
            Tag::String(read_frequency(&event.entity.nbt).text().as_str().into()),
        );
        tag.insert(
            "locked".into(),
            Tag::Byte(i8::from(read_locked(&event.entity.nbt))),
        );
        Some(tag)
    }

    /// The chest's in-world renderer (upstream's `DimChestRenderer`).
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        submit_chest(host, event);
    }

    /// Upstream's `ScreenDimChest` over the 54-slot menu: the shared 176 x 220
    /// `FrequencyScreen` panel, the chest's slots on vanilla's grid and the
    /// player inventory where `DimStorageMenu` puts it.
    fn screen(&self, _host: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        if event.block != BLOCK {
            return None;
        }
        // A screen opens with its settings panel closed, as upstream constructs
        // a fresh PanelScreen with `isOpen = false` every time.
        *settings_panel() = crate::runtime::SettingsPanel::closed();
        let slots = (0..SLOTS)
            .map(|slot| {
                let [x, y] = [slot % 9, slot / 9];
                Some(ScreenSlot {
                    position: [8.0 + x as f32 * 18.0, 18.0 + y as f32 * 18.0],
                    no_item_icon: None,
                })
            })
            .collect();
        Some(Screen {
            width: 176.0,
            height: 220.0,
            slots,
            inventory_y: 140.0,
            inventory_x: 8.0,
            own_background: true,
            ..Screen::default()
        })
    }

    /// The chest's carried GUI, with the frequency widgets upstream's
    /// `FrequencyScreen` adds to it and the settings toggle that shows or
    /// hides them (upstream's `PanelScreen`).
    fn screen_draw(&self, _host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        if event.block != BLOCK {
            return;
        }
        let [x, y] = event.origin;
        let widgets = settings_panel().widgets_visible();
        let offset = settings_panel().offset();
        let close_arrow = settings_panel().shows_close_arrow();
        // Upstream's render order: the settings strip slides out from under
        // the panel, the panel covers it while it is in, then the toggle.
        if offset > 0 {
            event.draw.sprite(
                "dimstorage:gui/dimchest",
                [176.0, 36.0, 80.0, 220.0],
                [x + 96.0 + offset as f32, y + 36.0, 80.0, 220.0],
                None,
            );
        }
        event.draw.sprite(
            "dimstorage:gui/dimchest",
            [0.0, 0.0, 176.0, 220.0],
            [x, y, 176.0, 220.0],
            None,
        );
        draw_settings_toggle(event, "dimstorage:gui/dimchest", close_arrow);
        if widgets {
            let locked = crate::runtime::chest_menu_flags(event.data);
            let owner = crate::runtime::chest_menu_owner(event.data);
            for button in crate::runtime::ChestButton::ALL {
                let label = button.label(locked, &owner);
                draw_button(event, button.rect(), &label);
            }
            let channel = crate::runtime::chest_menu_channel(event.data);
            draw_frequency_field(event, channel);
        } else {
            // A hidden field takes no presses and keeps no focus.
            let mut field = freq_field();
            field.shown = false;
            field.focused = false;
        }
    }

    /// A left press on one of the chest screen's buttons names its menu button;
    /// the press then goes no further.
    fn screen_click(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenClickEvent<'_>,
    ) -> Option<i32> {
        if event.block != BLOCK {
            return None;
        }
        // The settings toggle is outside the panel, so its press is never a
        // widget's: it is checked first and slides the widgets in or out;
        // a hidden panel swallows every other press.
        let press = crate::runtime::panel_press(&settings_panel(), event.at);
        match press {
            crate::runtime::PanelPress::Toggle => {
                settings_panel().click();
                return None;
            }
            crate::runtime::PanelPress::Ignored => return None,
            crate::runtime::PanelPress::Widgets => {}
        }
        if crate::runtime::in_rect(event.at, FREQ_FIELD_RECT) {
            let mut field = freq_field();
            field.focused = true;
            field.edit.move_cursor_to_end(false);
            return Some(crate::runtime::ChestButton::Change.id());
        }
        let button = crate::runtime::chest_button_at(event.at, event.right)?;
        if button == crate::runtime::ChestButton::Change {
            let mut field = freq_field();
            let Some(channel) = typed_channel(&field.edit.value) else {
                // Upstream restores the channel it showed when the text is not a number.
                field
                    .edit
                    .set_value(&crate::runtime::chest_menu_channel(event.data).to_string());
                return None;
            };
            return change_button_id(channel);
        }
        Some(button.id())
    }

    /// The server half of a chest screen button (`clickMenuButton`): toggle the
    /// lock or move the frequency between the clicking player and public
    /// (upstream's buttons), or retune to the change press's channel.
    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        chest_button(host, event);
    }
}

/// The body of the chest's `menu_button`.
fn chest_button(host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
    use crate::runtime::ChestButton;
    if let Some(channel) = change_button_channel(event.context.id) {
        change_menu_frequency(host, event, channel);
        return;
    }
    let Some(button) = ChestButton::from_id(event.context.id) else {
        return;
    };
    let Some(player) = host.player(event.context.player) else {
        return;
    };
    let mine = owner_text(player.uuid());
    let frequency = read_frequency(&event.entity.nbt);
    // The button belongs to whoever may open the screen: the frequency's owner
    // or anyone on a public one (upstream's canAccess; no operator path here).
    if !may_manage(false, Some(&mine), &frequency) {
        return;
    }
    match button {
        ChestButton::Lock => {
            let on = !read_locked(&event.entity.nbt);
            event
                .entity
                .nbt
                .insert("locked".into(), Tag::Byte(i8::from(on)));
        }
        ChestButton::Owner => {
            // Upstream's swapOwner: an owned frequency goes public, a public
            // one belongs to the clicking player. Queued like /dimstorage own,
            // so the chest commits its old channel on its next tick.
            let owner = if frequency.owner.is_some() {
                None
            } else {
                Some(mine)
            };
            queue_frequency(host, event.context.pos, frequency.owned(owner));
        }
        ChestButton::Change => {
            // Never sent bare: the change press carries its channel in the id.
        }
    }
}

/// How many sibling chests one access aligns. A channel with more loaded chests than this keeps
/// the rest on their tick merge; the cap keeps one click's work bounded.
const SYNC_MIRRORS_PER_ACCESS: usize = 16;

/// One loaded chest of a channel: where it is, and the server tick it last ticked in.
#[derive(Clone, Debug)]
struct Mirror {
    tick: u64,
    dimension: String,
    pos: [i32; 3],
}

/// Register this chest as a loaded mirror of `frequency` for the current tick.
///
/// Every loaded chest ticks every tick, so a uid that has not ticked for two ticks is unloaded,
/// broken or retuned. The registry is what lets an access on one chest push the store's state into
/// its siblings at once: Horizon gives each block entity its own inventory, so without that push a
/// sibling keeps a stale copy between ticks and can hand out items the store no longer holds.
fn register_mirror(
    state: &mut Core,
    frequency: &Frequency,
    uid: u64,
    dimension: &str,
    pos: [i32; 3],
) {
    let tick = state.ticks;
    let mirrors = state.mirrors.entry(frequency.clone()).or_default();
    mirrors.retain(|_, seen| tick.saturating_sub(seen.tick) <= 1);
    mirrors.insert(
        uid,
        Mirror {
            tick,
            dimension: dimension.to_owned(),
            pos,
        },
    );
}

/// One server tick of a chest: apply a queued frequency, then merge its slots with the store.
fn tick_chest(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    ensure_world(host);
    let pos = event.pos;
    let dimension = host.dimension().to_owned();
    let mut frequency = be_frequency(&mut event.entity.nbt);
    let uid = be_uid(&mut event.entity.nbt);
    let current = stored_slots(&*host, &event.entity.items);
    let mut out = current.clone();
    {
        let mut guard = core();
        let state = guard.get_or_insert_with(Core::default);
        if let Some(index) = state
            .pending
            .iter()
            .position(|(dim, at, _)| dim == &dimension && *at == pos)
        {
            let (_, _, wanted) = state.pending.remove(index);
            if wanted != frequency {
                let snapshot = state.snapshots.get(&uid).cloned();
                let (items, changed) = switch(
                    &current,
                    snapshot.as_deref(),
                    &mut state.store,
                    &frequency,
                    &wanted,
                );
                if changed {
                    state.dirty = true;
                }
                state.snapshots.insert(uid, items.clone());
                out = items;
                set_be_frequency(&mut event.entity.nbt, &wanted);
                frequency = wanted;
            }
        }
        register_mirror(state, &frequency, uid, &dimension, pos);
        let snapshot = state.snapshots.get(&uid).cloned();
        let synced = sync(&out, snapshot.as_deref(), &mut state.store, &frequency);
        if synced.store_changed {
            state.dirty = true;
        }
        if synced.refused {
            // As in `push_access`: a refused channel keeps its local copy, and the
            // snapshot is dropped so the copy retries as a bootstrap (and is kept,
            // not wiped against the store's empty answer) on the next tick.
            state.snapshots.remove(&uid);
        } else {
            state.snapshots.insert(uid, synced.items.clone());
        }
        out = synced.items;
    }
    if out != current {
        event.entity.items = stacks(&*host, &out);
    }
    // The chest screen's data slots: the lock, the channel and the owner its
    // frequency widgets draw. The pin sends a mod block entity's data to the
    // open menu even on a stock menu type when it is non-empty.
    let data = crate::runtime::chest_menu_state_data(
        read_locked(&event.entity.nbt),
        frequency.owner.as_deref(),
        frequency.channel,
    );
    if event.entity.data != data {
        event.entity.data = data;
    }
    // The renderer's indicator draws from the client copy (the update tag), so a
    // changed frequency or lock is re-sent; an unchanged one costs no packet.
    let shown = (frequency, read_locked(&event.entity.nbt));
    let resync = {
        let mut guard = core();
        let state = guard.get_or_insert_with(Core::default);
        state.chest_shown.insert(uid, shown.clone()) != Some(shown)
    };
    if resync {
        host.block_entity_sync(pos);
    }
}

// ---------------------------------------------------------------------------
// The tank's Part (slice 2)
// ---------------------------------------------------------------------------

/// The tank's Part: its first saved compound, the tick that mirrors the shared
/// channel into the entity's `fluids` list, and the bucket interaction on use.
pub struct TankBlock;

/// One tank entry from a `Fluid`/`Amount` compound: the shape the game's fluid
/// capability reads and writes (millibuckets, empty spelled `minecraft:empty`
/// with amount 0).
fn read_entry(map: &Compound) -> Tank {
    let id = match map.get(&"Fluid".into()) {
        Some(Tag::String(id)) if id.to_string_lossy() != "minecraft:empty" => id.to_string_lossy(),
        _ => return None,
    };
    let amount = match map.get(&"Amount".into()) {
        Some(Tag::Int(amount)) => *amount,
        _ => 0,
    };
    (amount > 0).then(|| TankFluid::new(id, amount))
}

/// A tank entry, as the game's `fluids` list holds one.
fn entry(tank: &Tank) -> Compound {
    let mut map = Compound::new();
    map.insert(
        "Fluid".into(),
        Tag::String(
            tank.as_ref()
                .map_or("minecraft:empty", |fluid| fluid.id.as_str())
                .into(),
        ),
    );
    map.insert(
        "Amount".into(),
        Tag::Int(tank.as_ref().map_or(0, |fluid| fluid.amount)),
    );
    map
}

/// The tank's contents from its saved compound: the first `fluids` entry.
fn read_tank(nbt: &Compound) -> Tank {
    let Some(Tag::List(list)) = nbt.get(&"fluids".into()) else {
        return None;
    };
    let Some(Tag::Compound(map)) = list.first() else {
        return None;
    };
    read_entry(map)
}

/// Write a tank's contents into the saved compound, one entry for the one tank.
fn set_tank(nbt: &mut Compound, tank: &Tank) {
    nbt.insert("fluids".into(), Tag::List(vec![Tag::Compound(entry(tank))]));
}

/// What the channel held when this tank last synced, saved beside the mirror: the
/// delta since then is a transfer the channel has not committed yet (a pipe, a
/// crash between the handler and the tick). `None` for a tank with no marker (a
/// fresh block, or one saved by 0.2.3).
fn read_synced(nbt: &Compound) -> Option<Tank> {
    match nbt.get(&"synced".into()) {
        Some(Tag::Compound(map)) => Some(read_entry(map)),
        _ => None,
    }
}

fn set_synced(nbt: &mut Compound, tank: &Tank) {
    nbt.insert("synced".into(), Tag::Compound(entry(tank)));
}

/// Free millibuckets for `id` in the channel.
fn channel_room(frequency: &Frequency, id: &str) -> i32 {
    let guard = core();
    guard
        .as_ref()
        .map_or(TANK_CAPACITY, |state| state.tanks.room(frequency, id))
}

/// Whether the channel may hold fluid at all: a known channel may, and a new one
/// while the world is below its channel cap. `room` already answers zero for one it
/// may not, so this only picks the message that tells the player the real reason.
fn channel_admits(frequency: &Frequency) -> bool {
    let guard = core();
    guard
        .as_ref()
        .is_none_or(|state| state.tanks.admits(frequency))
}

/// Whether `fluid` is water (source or flowing), the test upstream's
/// `SimpleWaterloggedBlock.getStateForPlacement` makes. The placement hook only gets a
/// `LevelHost`, which cannot read a fluid key's id (`FluidKey::id` needs a full `Host`),
/// so the identity is the one water's own block states resolve to.
fn is_water(level: &dyn LevelHost, fluid: mod_api::FluidState) -> bool {
    if fluid.is_empty() {
        return false;
    }
    ["minecraft:water", "minecraft:water[level=1]"]
        .iter()
        .any(|id| {
            level
                .block_state_id(id)
                .and_then(|state| level.state_fluid_state(state))
                .is_some_and(|water| water.fluid == fluid.fluid)
        })
}

#[mod_api::horizon_part]
impl BlockPart for TankBlock {
    /// The tank has a comparator output: upstream's tank reports its fill level.
    fn has_analog_output(&self, level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        if level.state_block(event.state) == Some(TANK_BLOCK) {
            event.output = true;
        }
    }

    /// The strength the tank's tick last published for this position (one per
    /// bucket, clamped to the wire's 0..=15 by [`tank_analog_output`]).
    fn analog_output(&self, level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        if level.state_block(event.state) == Some(TANK_BLOCK) {
            event.output = analog_at(
                event.dimension.key().id(),
                [event.pos.x, event.pos.y, event.pos.z],
            );
        }
    }

    /// The state a tank is placed in: upstream's `SimpleWaterloggedBlock.getStateForPlacement`
    /// reads the fluid at the position and sets `waterlogged` when it is water. The tank's
    /// glass template has no such property, so the tank declares it
    /// (`data/dimstorage/horizon/block/dimensional_tank.json`).
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        if level.state_block(event.state) != Some(TANK_BLOCK) {
            return None;
        }
        let value = if is_water(level, event.fluid) {
            "true"
        } else {
            "false"
        };
        level
            .state_with_property(event.state, "waterlogged", value)
            .map(Some)
    }

    /// A bucket (or any fluid container) on the tank: empty it in, or fill it out,
    /// through the game's own fluid handler over this block's `fluids` capability,
    /// so the bucket's item, sound and game event are vanilla's. The transfer is
    /// committed to the channel's one balance before this reports success.
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        Some(tank_use(host, event))
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for TankBlock {
    /// A fresh tank starts on the default public/1 frequency, as upstream's
    /// `new Frequency()`; its `fluids` list is written by the first sync.
    fn block_entity(
        &self,
        _level: mod_api::LevelSide,
        _event: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        let mut nbt = Compound::new();
        set_be_frequency(&mut nbt, &Frequency::DEFAULT);
        Some(nbt)
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        tick_tank(host, event);
    }

    /// What a client gets of the tank: its contents in the `fluids` shape the
    /// saved compound holds, so the in-world renderer draws the channel's level.
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = Compound::new();
        set_tank(&mut tag, &read_tank(&event.entity.nbt));
        Some(tag)
    }

    /// The tank's in-world renderer (upstream's `DimTankRenderer` draws the
    /// channel's fluid inside the shell, rising with the amount).
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        submit_tank(host, event);
    }

    /// Upstream's `BaseScreen` panel: 176 x 220, the player inventory at its
    /// y=140, and the menu's one container slot hidden (the pin needs one;
    /// upstream's DimTankMenu has none).
    fn screen(&self, _host: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        if event.block != TANK_BLOCK {
            return None;
        }
        // A screen opens with its settings panel closed, as upstream constructs
        // a fresh PanelScreen with `isOpen = false` every time.
        *settings_panel() = crate::runtime::SettingsPanel::closed();
        Some(Screen {
            width: 176.0,
            height: 220.0,
            slots: vec![None],
            inventory_y: 140.0,
            inventory_x: 8.0,
            own_background: true,
            ..Screen::default()
        })
    }

    /// The tank's fluid readout over the carried GUI, from the menu's data slots
    /// `[amount, capacity, id length, id words…]`, and upstream's `PanelScreen`
    /// settings toggle that shows or hides the frequency widgets.
    fn screen_draw(&self, _host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        if event.block != TANK_BLOCK {
            return;
        }
        let [x, y] = event.origin;
        let widgets = settings_panel().widgets_visible();
        let offset = settings_panel().offset();
        let close_arrow = settings_panel().shows_close_arrow();
        // Upstream's render order: the settings strip slides out from under
        // the panel, the panel covers it while it is in, then the toggle.
        if offset > 0 {
            event.draw.sprite(
                "dimstorage:gui/dimtank",
                [176.0, 36.0, 80.0, 220.0],
                [x + 96.0 + offset as f32, y + 36.0, 80.0, 220.0],
                None,
            );
        }
        event.draw.sprite(
            "dimstorage:gui/dimtank",
            [0.0, 0.0, 176.0, 220.0],
            [x, y, 176.0, 220.0],
            None,
        );
        let amount = event.data.first().copied().unwrap_or(0).max(0);
        let capacity = event.data.get(1).copied().unwrap_or(0);
        if capacity > 0 && amount > 0 {
            let filled = (amount.min(capacity) as f32 / capacity as f32) * 60.0;
            event.draw.fill(
                [x + 11.0, y + 21.0 + (60.0 - filled), 20.0, filled],
                0xFF3F_76E4,
            );
        }
        let text = crate::runtime::tank_menu_text(event.data);
        event
            .draw
            .text(&text, [x + 50.0, y + 25.0], 0xFF40_4040, false);
        draw_settings_toggle(event, "dimstorage:gui/dimtank", close_arrow);
        if widgets {
            // The owner/lock/auto-eject buttons, where upstream's FrequencyScreen
            // puts them: a panel beside the tank's at its right.
            let (locked, auto_eject) = crate::runtime::tank_menu_flags(event.data);
            let owner = crate::runtime::tank_menu_owner(event.data);
            for button in TankButton::ALL {
                let label = button.label(locked, auto_eject, &owner);
                draw_button(event, button.rect(), &label);
            }
            // The frequency field, where upstream's FrequencyScreen puts its
            // FrequencyText: over the change button that applies what it holds.
            let channel = crate::runtime::tank_menu_channel(event.data);
            draw_frequency_field(event, channel);
        } else {
            // A hidden field takes no presses and keeps no focus.
            let mut field = freq_field();
            field.shown = false;
            field.focused = false;
        }
    }

    /// A left press on the tank screen: the settings toggle first, then (only
    /// while the panel is out) the frequency field and the buttons. The press
    /// on a button names its menu button and goes no further.
    fn screen_click(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenClickEvent<'_>,
    ) -> Option<i32> {
        if event.block != TANK_BLOCK {
            return None;
        }
        // The toggle is outside the panel, so its press is never a widget's;
        // a hidden panel swallows every other press.
        let press = crate::runtime::panel_press(&settings_panel(), event.at);
        match press {
            crate::runtime::PanelPress::Toggle => {
                settings_panel().click();
                return None;
            }
            crate::runtime::PanelPress::Ignored => return None,
            crate::runtime::PanelPress::Widgets => {}
        }
        // The field press normally arrives already focused from the screen's
        // press hook (which cancels it); this is the same focus when that hook's
        // pointer position was not the panel's.
        if crate::runtime::in_rect(event.at, FREQ_FIELD_RECT) {
            let mut field = freq_field();
            field.focused = true;
            field.edit.move_cursor_to_end(false);
            return Some(TankButton::Change.id());
        }
        let button = crate::runtime::tank_button_at(event.at, event.right)?;
        if button == TankButton::Change {
            let mut field = freq_field();
            let Some(channel) = typed_channel(&field.edit.value) else {
                // Upstream restores the channel it showed when the text is not a number.
                field
                    .edit
                    .set_value(&crate::runtime::tank_menu_channel(event.data).to_string());
                return None;
            };
            return change_button_id(channel);
        }
        Some(button.id())
    }

    /// The server half of a tank screen button (`clickMenuButton`): toggle the
    /// lock or the auto-eject in the tank's saved compound, or move the
    /// frequency between the clicking player and public (upstream's buttons).
    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        tank_button(host, event);
    }
}

/// The tank's in-world renderer: upstream's `DimTankRenderer` draws the channel's
/// fluid into the tank's inner box, rising with the amount. The client copy's
/// compound is what the update tag sent; a fluid the pin cannot draw (it draws
/// water and lava) leaves the frame as it was.
fn submit_tank(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    if event.block != TANK_BLOCK {
        return;
    }
    let Some(fluid) = read_tank(&event.entity.nbt) else {
        return;
    };
    let Some(bounds) = crate::runtime::tank_fluid_box(fluid.amount) else {
        return;
    };
    let Some(key) = host.fluid_key(&fluid.id) else {
        return;
    };
    let stack = FluidStack::new(key, fluid.amount.unsigned_abs());
    // Upstream draws the fluid full bright (`light = 15728880`).
    let light = event.draw.light();
    event.draw.set_light(0xF0_00F0);
    let _ = event
        .draw
        .fluid_box(&stack, bounds, FluidBoxOptions::new(false, 0.0));
    event.draw.set_light(light);
}

// ---------------------------------------------------------------------------
// The chest's in-world renderer (slice 35): upstream's DimChestRenderer
// ---------------------------------------------------------------------------

/// The chest model's texture: the carried `textures/model/dimchest.png`.
const CHEST_TEXTURE: &str = "dimstorage:entity/dimchest";

/// The five layers upstream's `DimChestRenderer` registers: the static chest,
/// its movable lid and one indicator each for a public, an owned and a locked
/// frequency.
const CHEST_STATIC_LAYER: &str = "dimstorage:dimensional_chest#static";
const CHEST_MOVABLE_LAYER: &str = "dimstorage:dimensional_chest#movable";
const CHEST_GREEN_LAYER: &str = "dimstorage:dimensional_chest#green";
const CHEST_BLUE_LAYER: &str = "dimstorage:dimensional_chest#blue";
const CHEST_RED_LAYER: &str = "dimstorage:dimensional_chest#red";

/// Register the chest model's layers (`EntityRenderersEvent.RegisterLayerDefinitions`,
/// upstream's `ClientSetup.init`).
pub fn declare_chest_layers(event: &mut RegisterLayerDefinitionsEvent<'_>) {
    event
        .layers
        .push((CHEST_STATIC_LAYER.to_owned(), chest_static_layer()));
    event
        .layers
        .push((CHEST_MOVABLE_LAYER.to_owned(), chest_movable_layer()));
    for (layer, indicator) in [
        (CHEST_GREEN_LAYER, crate::runtime::Indicator::Green),
        (CHEST_BLUE_LAYER, crate::runtime::Indicator::Blue),
        (CHEST_RED_LAYER, crate::runtime::Indicator::Red),
    ] {
        event.layers.push((
            layer.to_owned(),
            chest_indicator_layer(crate::runtime::indicator_row(indicator)),
        ));
    }
}

/// The static chest layer: upstream `createStaticLayer`'s boxes -- a 16 x 13 x
/// 16 body and the five plates that close its top -- on a 128 x 128 texture.
fn chest_static_layer() -> LayerDefinition {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let base = CubeListBuilder::create()
        .tex_offs(0, 0)
        .mirror()
        .add_box([0.0, 0.0, 0.0], [16.0, 13.0, 16.0]);
    mesh.add_or_replace_child(root, "base", base, PartPose::offset(-8.0, 11.0, -8.0));
    let top1 = CubeListBuilder::create()
        .tex_offs(66, 2)
        .mirror()
        .add_box([0.0, 0.0, 0.0], [16.0, 3.0, 2.0]);
    mesh.add_or_replace_child(root, "top1", top1, PartPose::offset(-8.0, 8.0, -8.0));
    let top2 = CubeListBuilder::create()
        .tex_offs(0, 32)
        .mirror()
        .add_box([0.0, 0.0, 0.0], [2.0, 3.0, 14.0]);
    mesh.add_or_replace_child(root, "top2", top2, PartPose::offset(6.0, 8.0, -6.0));
    let top3 = CubeListBuilder::create()
        .tex_offs(36, 32)
        .mirror()
        .add_box([0.0, 0.0, 0.0], [2.0, 3.0, 14.0]);
    mesh.add_or_replace_child(root, "top3", top3, PartPose::offset(-8.0, 8.0, -6.0));
    let top4 = CubeListBuilder::create()
        .tex_offs(66, 10)
        .mirror()
        .add_box([0.0, 0.0, 0.0], [12.0, 3.0, 2.0]);
    mesh.add_or_replace_child(root, "top4", top4, PartPose::offset(-6.0, 8.0, 6.0));
    let top5 = CubeListBuilder::create()
        .tex_offs(72, 32)
        .mirror()
        .add_box([0.0, 0.0, 0.0], [12.0, 2.0, 6.0]);
    mesh.add_or_replace_child(root, "top5", top5, PartPose::offset(-6.0, 8.0, 0.0));
    LayerDefinition::create(mesh, 128, 128)
}

/// The movable lid layer: the flap that slides out as the chest opens
/// (upstream `createMovableLayer`).
fn chest_movable_layer() -> LayerDefinition {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let movable = CubeListBuilder::create()
        .tex_offs(70, 24)
        .mirror()
        .add_box([0.0, 0.0, 0.0], [12.0, 1.0, 6.0]);
    mesh.add_or_replace_child(
        root,
        "movable",
        movable,
        PartPose::offset(-6.0, 8.533334, -6.0),
    );
    LayerDefinition::create(mesh, 128, 128)
}

/// One indicator layer: a 2 x 1 x 1 lamp on the lid's front, at the texture row
/// `offset_y` (upstream `createIndicatorLayer`: green 0, blue 2, red 4).
fn chest_indicator_layer(offset_y: i32) -> LayerDefinition {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let lamp = CubeListBuilder::create()
        .tex_offs(0, offset_y)
        .mirror()
        .add_box([0.0, 0.0, 0.0], [2.0, 1.0, 1.0]);
    mesh.add_or_replace_child(root, "movable", lamp, PartPose::offset(-5.0, 7.5, 4.0));
    LayerDefinition::create(mesh, 128, 128)
}

/// The chest's baked model layers, kept after the first bake (a bake per frame
/// is wasteful even for a registered layer).
#[derive(Clone)]
struct ChestModels {
    static_layer: ModelPart,
    movable: ModelPart,
    green: ModelPart,
    blue: ModelPart,
    red: ModelPart,
}

static CHEST_MODELS: Mutex<Option<ChestModels>> = Mutex::new(None);

/// The chest's baked layers, baking them once on the first draw.
fn chest_models(host: &dyn ClientHost) -> Option<ChestModels> {
    let mut guard = CHEST_MODELS
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if guard.is_none() {
        let models = ChestModels {
            static_layer: host.bake_layer(CHEST_STATIC_LAYER)?,
            movable: host.bake_layer(CHEST_MOVABLE_LAYER)?,
            green: host.bake_layer(CHEST_GREEN_LAYER)?,
            blue: host.bake_layer(CHEST_BLUE_LAYER)?,
            red: host.bake_layer(CHEST_RED_LAYER)?,
        };
        *guard = Some(models);
    }
    guard.clone()
}

/// One chest's lid animation: upstream `movablePartState` (0..=0.5) plus the
/// previous tick's value, for the frame's partial-tick interpolation.
#[derive(Clone, Copy, Debug)]
struct LidAnim {
    slide: f32,
    previous: f32,
    tick: i64,
}

impl LidAnim {
    /// The state a chest starts at: the lid already where its open state says,
    /// so a chunk that loads with an open chest does not slide once.
    fn seeded(open: bool, tick: i64) -> Self {
        let slide = if open { crate::runtime::LID_MAX } else { 0.0 };
        LidAnim {
            slide,
            previous: slide,
            tick,
        }
    }

    /// Advance to `tick`: one `lid_step` per elapsed tick toward `open`. A clock
    /// that went backwards (a reloaded world) re-seeds instead of running back.
    fn advance(&mut self, tick: i64, open: bool) {
        if tick < self.tick {
            *self = LidAnim::seeded(open, tick);
            return;
        }
        while self.tick < tick {
            self.previous = self.slide;
            self.slide = crate::runtime::lid_step(self.slide, open);
            self.tick += 1;
        }
    }

    /// The frame's slide: the two ticks' values interpolated by the partial tick.
    fn at(&self, partial: f32) -> f32 {
        self.previous + (self.slide - self.previous) * partial
    }
}

/// How many chest lids the client remembers before forgetting them all (each
/// chest's entry is tiny; the bound keeps a long session from growing).
const LID_ENTRIES_MAX: usize = 4096;

/// The lid's slide at this frame for the chest at `pos`: the animation clock's
/// whole ticks step it toward the `open` state, and the frame's partial tick
/// interpolates. Without a loaded world (a client before its first tick) the
/// open state is answered directly.
fn lid_slide(pos: [i32; 3], open: bool, animation_time: f64, partial: f32) -> f32 {
    let tick = animation_time.floor() as i64;
    let mut guard = core();
    let Some(state) = guard.as_mut() else {
        return if open { crate::runtime::LID_MAX } else { 0.0 };
    };
    if state.chests.len() >= LID_ENTRIES_MAX && !state.chests.contains_key(&pos) {
        state.chests.clear();
    }
    let lid = state
        .chests
        .entry(pos)
        .or_insert_with(|| LidAnim::seeded(open, tick));
    lid.advance(tick, open);
    lid.at(partial)
}

/// The chest's renderer, upstream's `DimChestRenderer`: the static chest turned
/// to the block's facing, the movable lid slid by the chest's `open` state and
/// the indicator of its frequency (red locked, blue owned, green public).
///
/// The model is authored in the entity-model frame (16 texels a block, +y down),
/// so the pose flips it about the block's centre: upstream's
/// `translate(0.5, -0.5, 0.5); rotate y; rotate x(180); translate(0, -2, 0)` is
/// the same affine map as this `translate(0.5, 1.5, 0.5); rotate y; rotate x(180)`
/// (24 texels = 32 - 8), which fills the block 0..1 on every axis.
fn submit_chest(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    if event.block != BLOCK {
        return;
    }
    let Some(models) = chest_models(host) else {
        return;
    };
    let state = host.block_state_string(event.state).unwrap_or_default();
    let facing = crate::runtime::state_property(&state, "facing").unwrap_or("north");
    let open = crate::runtime::state_property(&state, "open") == Some("true");
    let slide = lid_slide(
        event.pos,
        open,
        event.draw.animation_time(),
        event.draw.partial(),
    );
    let frequency = read_frequency(&event.entity.nbt);
    let locked = read_locked(&event.entity.nbt);
    let indicator = crate::runtime::indicator(locked, frequency.owner.as_deref());
    event.draw.push();
    event.draw.translate([0.5, 1.5, 0.5]);
    event.draw.rotate_about(
        [0.0, 1.0, 0.0],
        crate::runtime::chest_y_rot(facing),
        [0.0, 0.0, 0.0],
    );
    event
        .draw
        .rotate_about([1.0, 0.0, 0.0], 180.0, [0.0, 0.0, 0.0]);
    let _ = event
        .draw
        .model_part(&models.static_layer, CHEST_TEXTURE, 0xFFFFFF);
    event.draw.push();
    // The movable lid's back hinge, turned by the open state (see
    // `runtime::lid_degrees`: upstream's slide is unobservable).
    event.draw.rotate_about(
        [1.0, 0.0, 0.0],
        crate::runtime::lid_degrees(slide),
        [0.0, 0.5333334, 0.0],
    );
    let _ = event
        .draw
        .model_part(&models.movable, CHEST_TEXTURE, 0xFFFFFF);
    event.draw.pop();
    let layer = match indicator {
        crate::runtime::Indicator::Green => &models.green,
        crate::runtime::Indicator::Blue => &models.blue,
        crate::runtime::Indicator::Red => &models.red,
    };
    let _ = event.draw.model_part(layer, CHEST_TEXTURE, 0xFFFFFF);
    event.draw.pop();
}

/// The body of the tank's `menu_button`.
fn tank_button(host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
    if let Some(channel) = change_button_channel(event.context.id) {
        change_menu_frequency(host, event, channel);
        return;
    }
    let Some(button) = TankButton::from_id(event.context.id) else {
        return;
    };
    let Some(player) = host.player(event.context.player) else {
        return;
    };
    let mine = owner_text(player.uuid());
    let frequency = read_frequency(&event.entity.nbt);
    // The button belongs to whoever may open the screen: the frequency's owner
    // or anyone on a public one (upstream's canAccess; the menu is no operator
    // path, so unlike /dimstorage lock there is no operator exception here).
    if !may_manage(false, Some(&mine), &frequency) {
        return;
    }
    match button {
        TankButton::Lock => {
            let on = !read_locked(&event.entity.nbt);
            event
                .entity
                .nbt
                .insert("locked".into(), Tag::Byte(i8::from(on)));
        }
        TankButton::AutoEject => {
            let on = !read_eject(&event.entity.nbt);
            event
                .entity
                .nbt
                .insert("auto_eject".into(), Tag::Byte(i8::from(on)));
        }
        TankButton::Owner => {
            // Upstream's swapOwner: an owned frequency goes public, a public
            // one belongs to the clicking player. Queued like /dimstorage own,
            // so the tank commits its old channel on its next tick.
            let owner = if frequency.owner.is_some() {
                None
            } else {
                Some(mine)
            };
            queue_frequency(host, event.context.pos, frequency.owned(owner));
        }
        TankButton::Change => {
            // Never sent bare: the change button's press carries its channel in
            // the id, handled above.
        }
    }
}

/// The tank screen's change button: retune to the typed channel, keeping the
/// owner (upstream's `ChangeButton` -> `changeFrequency`, `Frequency.setChannel`),
/// through the same queued path `/dimstorage channel` uses.
fn change_menu_frequency(host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>, channel: i32) {
    let Some(player) = host.player(event.context.player) else {
        return;
    };
    let mine = owner_text(player.uuid());
    let frequency = read_frequency(&event.entity.nbt);
    if !may_manage(false, Some(&mine), &frequency) {
        return;
    }
    queue_frequency(host, event.context.pos, frequency.retuned(channel));
}

/// What a click's container may do with the channel before the game's handler runs.
enum TankMove {
    /// Let the handler attempt the whole transfer.
    Whole,
    /// The hand holds no fluid container; the handler decides.
    NotFluid,
    /// The transfer cannot complete; say why and consume the click.
    Refused(&'static str),
}

/// The body of the tank's `use_item_on`.
fn tank_use(host: &mut dyn ServerHost, event: &mod_api::UseItemOnEvent<'_>) -> InteractionResult {
    let click = event.click;
    let Some(level) = host.level(click.dimension.key().id()) else {
        return InteractionResult::Pass;
    };
    let Some(player) = host.player(click.player) else {
        return InteractionResult::Pass;
    };
    // Upstream's canAccess in useItemOn, before the storage is touched: a public
    // frequency is open to anyone, another player's only to its owner (upstream has
    // no operator exception on the click path). A foreign tank refuses the click
    // with a message, so the bucket, the tank and its channel stay as they were.
    let Some(frequency) = tank_frequency(host, click.pos) else {
        return InteractionResult::Pass;
    };
    let mine = owner_text(player.uuid());
    if !may_manage(false, Some(&mine), &frequency) {
        tell(host, player, "That frequency belongs to another player.");
        return InteractionResult::Success;
    }
    // Upstream's DimTank is a SimpleWaterloggedBlock, so the water its state holds
    // is the block's own: an empty bucket takes it before the tank's channel. The
    // engine cannot run that pickup itself (the glass template does not implement
    // SimpleWaterlogged; no content field declares an interface), so the part does
    // what BucketPickup.pickupBlock would: clear the property, hand a water bucket
    // over. The channel is neither read nor written here.
    let states = mod_api::HostBlockStates::block_states(&*host);
    let property = event.state.property(&states, "waterlogged");
    let waterlogged = property.ok().flatten() == Some("true");
    let held = click.stack.map(|stack| stack.item().id(&*host));
    if tank_bucket_source(waterlogged, held.as_deref()) == BucketSource::Waterlogged
        && take_waterlogged(host, level, event.state, click)
    {
        return InteractionResult::Success;
    }
    let Some(at) = sync_tank_at(host, level, click.pos) else {
        return InteractionResult::Pass;
    };
    match tank_move(host, click, &at.frequency, &at.channel, at.locked) {
        TankMove::Refused(line) => {
            // A lock or capacity refusal is decided before the handler moves anything, and
            // the click is consumed so the held bucket does not try the world.
            tell(host, player, line);
            return InteractionResult::Success;
        }
        TankMove::Whole | TankMove::NotFluid => {}
    }
    if mod_api::fluid_util::interact_with_fluid_handler(
        host, player, click.hand, level, click.pos, None,
    ) {
        // The handler moved fluid into or out of this tank's copy. Commit that
        // delta to the channel's one balance now, before success is reported.
        commit_tank_at(host, level, click.pos, &at.before);
        return InteractionResult::Success;
    }
    // Upstream's BlockEntityDimTank opens its menu when the fluid handler did
    // not interact. The engine opens a mod block's menu only when the mod asks,
    // so the tank asks here (a vanilla container's own use does it for its block).
    if let Some(entity) = host.block_entity(level, click.pos)
        && matches!(player.open_menu(host, entity), Ok(true))
    {
        return InteractionResult::Success;
    }
    if click.stack.is_some() {
        // An item that is not a fluid container and could not open the menu:
        // let the game have the click.
        return InteractionResult::Pass;
    }
    // An empty hand with no menu to open: answer with the channel's contents.
    let line = tank_readout(host, click.pos);
    tell(host, player, &line);
    InteractionResult::Success
}

/// The water bucket an empty one becomes, when this game knows it.
fn water_bucket(host: &mut dyn ServerHost) -> Option<ItemStack> {
    let id = Identifier::parse(WATER_BUCKET).ok()?;
    let key = host.item_key(&id)?;
    ItemStack::new(key, 1)
}

/// The inventory slot a click's hand is (`player_inventory_slots`' numbers):
/// the selected hotbar slot for the main hand, 40 (offhand) for the other.
fn hand_slot(host: &dyn Host, player: PlayerRef, hand: Hand) -> Option<u32> {
    let slot = match hand {
        Hand::Main => player.selected_slot(host)?,
        Hand::Off => 40,
    };
    u32::try_from(slot).ok()
}

/// Take the water a tank's `waterlogged` state holds through an empty bucket, as
/// vanilla's `SimpleWaterloggedBlock.pickupBlock` does: clear the property, then
/// hand the bucket's worth back. A stack of one (or a creative player) has its
/// hand replaced by the water bucket; a bigger stack gives one bucket and puts
/// the water bucket in the inventory as `/give` does. The channel is untouched.
fn take_waterlogged(
    host: &mut dyn ServerHost,
    level: LevelRef,
    state: BlockState,
    click: &mod_api::BlockClick<'_>,
) -> bool {
    let Some(held) = click.stack else {
        return false;
    };
    let Some(player) = host.player(click.player) else {
        return false;
    };
    let Some(water) = water_bucket(host) else {
        return false;
    };
    let states = mod_api::HostBlockStates::block_states(&*host);
    let dry = state.with(&states, "waterlogged", "false").ok();
    let Some(dry) = dry else {
        return false;
    };
    // Clients only, not vanilla's flag 3: asking the pinned engine to reshape the
    // neighbours of the removed water source lets its fluid handling put
    // waterlogged=true back in the same tick (measured at c666da0: the hand gets
    // the bucket while the state reads unchanged). The block itself is written
    // either way; the client must see the dry state.
    let flags = BlockUpdateFlags::CLIENTS;
    if !matches!(level.set_block(host, click.pos, dry, flags), Ok(true)) {
        return false;
    }
    let handed = hand_slot(&*host, player, click.hand).is_some_and(|slot| {
        if player.game_mode(&*host) == Some(GameMode::Creative) || held.count() <= 1 {
            player.set_inventory_slot(host, slot, Some(water)).is_ok()
        } else {
            match ItemStack::new(held.item(), held.count() - 1) {
                Some(rest) => {
                    player.set_inventory_slot(host, slot, Some(rest)).is_ok()
                        && player.give_stack(host, water).is_ok()
                }
                // A one-item stack under a bigger count cannot happen; empty the hand.
                None => player.set_inventory_slot(host, slot, Some(water)).is_ok(),
            }
        }
    });
    if !handed {
        // A hand that cannot take the bucket must not lose the water: put it back.
        let _ = level.set_block(host, click.pos, state, flags);
    }
    handed
}

/// Decide whether the held container's whole transfer fits the channel, using the
/// item's own fluid handler: a fill needs as much free room as the container
/// holds, and a drain needs the channel to fill a container of its fluid. A
/// locked tank refuses every transfer first.
fn tank_move(
    host: &mut dyn ServerHost,
    click: &mod_api::BlockClick<'_>,
    frequency: &Frequency,
    channel: &Tank,
    locked: bool,
) -> TankMove {
    let place = ItemPlace::PlayerHand {
        player: click.player,
        hand: click.hand,
    };
    let Some(handler) = place.capability(host, &ITEM_FLUIDS) else {
        return TankMove::NotFluid;
    };
    if !may_transfer(locked) {
        return TankMove::Refused("The tank is locked.");
    }
    let held = (0..handler.size(host))
        .find_map(|index| handler.resource(host, index).map(|fluid| (index, fluid)));
    if let Some((index, fluid)) = held {
        let Some(key) = fluid.fluid().key() else {
            return TankMove::NotFluid;
        };
        let id = key.id(&*host);
        let amount = i32::try_from(handler.amount(host, index)).unwrap_or(i32::MAX);
        // A channel the world cannot create has no room either, but the reason is the
        // channel count, not this bucket: say so before the handler empties it.
        if !channel_admits(frequency) {
            return TankMove::Refused("This world already holds as many fluid channels as it can.");
        }
        if amount > channel_room(frequency, &id) {
            return TankMove::Refused("The channel has no room for that much fluid.");
        }
        return TankMove::Whole;
    }
    // An empty container to fill: the channel must give a whole load of its fluid.
    let Some(channel) = channel else {
        return TankMove::Whole;
    };
    let Some(key) = host.fluid_key(&channel.id) else {
        return TankMove::Whole;
    };
    let resource = FluidResource::of(&FluidStack::new(key, 1));
    let capacity = (0..handler.size(host))
        .map(|index| handler.capacity(host, index, &resource))
        .max()
        .unwrap_or(0);
    if capacity > 0 && u32::try_from(channel.amount).unwrap_or(0) < capacity {
        return TankMove::Refused("The channel does not hold enough fluid for that.");
    }
    TankMove::Whole
}

/// One tank's state at a click, after its copy was aligned with the channel.
struct TankAt {
    frequency: Frequency,
    /// The tank's contents before the click (the delta's base).
    before: Tank,
    /// The channel's value (what the tank now shows).
    channel: Tank,
    /// Upstream's `isLocked` on the block entity: a locked tank moves no fluid.
    locked: bool,
}

/// Mirror the tank at `pos` with the channel store before an access, as the
/// chest's `contents_changed` commits its own at the point of access. Answers the
/// channel's value (what the tank now shows) and its lock.
fn sync_tank_at(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<TankAt> {
    ensure_world(host);
    let entity = our_tank_entity(&*host, level, pos)?;
    let mut nbt = entity.data(&*host)?;
    let frequency = be_frequency(&mut nbt);
    let current = read_tank(&nbt);
    let snapshot = read_synced(&nbt);
    let locked = read_locked(&nbt);
    let (out, channel) = {
        let mut guard = core();
        let state = guard.get_or_insert_with(Core::default);
        let synced = tank_sync(&current, snapshot.as_ref(), &mut state.tanks, &frequency);
        if synced.store_changed {
            state.dirty = true;
        }
        (synced.tank, state.tanks.get(&frequency))
    };
    let mut data = Compound::new();
    set_tank(&mut data, &out);
    // The marker is the channel's value, never a local excess: a capability fill
    // the channel could not take stays visible in `fluids` and is drained first,
    // so it is not destroyed by the next sync.
    set_synced(&mut data, &channel);
    let _ = entity.merge_data(host, data);
    Some(TankAt {
        frequency,
        before: out,
        channel,
        locked,
    })
}

/// Commit a transfer the game's handler just made in this tank's copy to the
/// channel, then write the channel's balance back into that copy.
fn commit_tank_at(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], before: &Tank) {
    let Some(entity) = our_tank_entity(&*host, level, pos) else {
        return;
    };
    let Some(mut nbt) = entity.data(&*host) else {
        return;
    };
    let frequency = be_frequency(&mut nbt);
    let after = read_tank(&nbt);
    if &after == before {
        return;
    }
    let (tank, channel) = {
        let mut guard = core();
        let state = guard.get_or_insert_with(Core::default);
        let transfer = tank_transfer(before, &after, &mut state.tanks, &frequency);
        if transfer.committed {
            state.dirty = true;
        }
        // A refused write keeps the tank's own contents (never the store's empty
        // balance); the marker stays the channel's value, so the fluid is visible and
        // retried rather than destroyed.
        (transfer.tank, transfer.channel)
    };
    let mut data = Compound::new();
    set_tank(&mut data, &tank);
    set_synced(&mut data, &channel);
    let _ = entity.merge_data(host, data);
}

/// One server tick of a tank: apply a queued frequency, then merge its contents
/// with the channel store. A capability transfer since the last sync (a pipe, or
/// a crash between the handler and this tick) is the delta against the saved
/// marker, so a drained channel is never re-seeded by a stale copy.
fn tick_tank(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    ensure_world(host);
    let pos = event.pos;
    let dimension = host.dimension().to_owned();
    let mut frequency = be_frequency(&mut event.entity.nbt);
    let current = read_tank(&event.entity.nbt);
    let mut snapshot = read_synced(&event.entity.nbt);
    let mut out = current.clone();
    let channel;
    {
        let mut guard = core();
        let state = guard.get_or_insert_with(Core::default);
        if let Some(index) = state
            .pending
            .iter()
            .position(|(dim, at, _)| dim == &dimension && *at == pos)
        {
            let (_, _, wanted) = state.pending.remove(index);
            if wanted != frequency {
                let (tank, changed) = tank_switch(
                    &current,
                    snapshot.as_ref(),
                    &mut state.tanks,
                    &frequency,
                    &wanted,
                );
                if changed {
                    state.dirty = true;
                }
                out = tank.clone();
                snapshot = Some(tank);
                set_be_frequency(&mut event.entity.nbt, &wanted);
                frequency = wanted;
            }
        }
        let synced = tank_sync(&out, snapshot.as_ref(), &mut state.tanks, &frequency);
        if synced.store_changed {
            state.dirty = true;
        }
        out = synced.tank;
        channel = state.tanks.get(&frequency);
    }
    if out != current || snapshot.as_ref() != Some(&channel) {
        set_tank(&mut event.entity.nbt, &out);
        // As at an access: the marker is the channel's value, so a capability
        // fill the channel could not take stays in `fluids` instead of being
        // clamped away by the next sync.
        set_synced(&mut event.entity.nbt, &channel);
    }
    // The comparator mirror follows what this tank shows after the sync, so a
    // sibling's bucket fill is visible here within a tick of it landing.
    let shown = out.as_ref().map_or(0, |fluid| fluid.amount);
    publish_tank_analog(host, &dimension, pos, shown);
    // The tank menu's data slots: the channel's contents and the button
    // state, which its screen draws.
    let mut data = crate::runtime::tank_menu_data(&out, TANK_CAPACITY);
    data.extend(crate::runtime::tank_menu_state_data(
        read_locked(&event.entity.nbt),
        read_eject(&event.entity.nbt),
        frequency.owner.as_deref(),
        frequency.channel,
    ));
    if event.entity.data != data {
        event.entity.data = data;
    }
    if read_eject(&event.entity.nbt) {
        eject_tick(host, &dimension, pos, &frequency);
    }
    // What a client draws is the update tag's copy; a write alone sends nothing,
    // so re-send the block entity when the shown tank changed since the last
    // send (the first tick after a chunk load needs none: the chunk send
    // carried it).
    let shown = read_tank(&event.entity.nbt);
    let uid = be_uid(&mut event.entity.nbt);
    let resync = {
        let mut guard = core();
        let state = guard.get_or_insert_with(Core::default);
        let changed = state.tank_shown.get(&uid).is_none_or(|last| *last != shown);
        state.tank_shown.insert(uid, shown);
        changed
    };
    if resync {
        host.block_entity_sync(pos);
    }
}

/// The tank's state, as `/dimstorage info` prints it for a tank block.
fn tank_readout(host: &mut dyn ServerHost, pos: [i32; 3]) -> String {
    let Some(frequency) = tank_frequency(host, pos) else {
        return "No dimensional tank there.".to_owned();
    };
    let tank = {
        let guard = core();
        guard.as_ref().and_then(|state| state.tanks.get(&frequency))
    };
    let eject = {
        let level = host.level(host.dimension());
        level
            .and_then(|level| our_tank_entity(&*host, level, pos))
            .and_then(|entity| entity.data(&*host))
            .is_some_and(|data| read_eject(&data))
    };
    let locked = {
        let level = host.level(host.dimension());
        level
            .and_then(|level| our_tank_entity(&*host, level, pos))
            .and_then(|entity| entity.data(&*host))
            .is_some_and(|data| read_locked(&data))
    };
    let mut suffix = String::new();
    if locked {
        suffix.push_str(" [locked]");
    }
    if eject {
        suffix.push_str(" [auto-eject on]");
    }
    match tank {
        Some(fluid) => format!(
            "DimStorage tank: {} ({} / {TANK_CAPACITY} mB of {}){suffix}",
            frequency.label(),
            fluid.amount,
            fluid.id
        ),
        None => format!(
            "DimStorage tank: {} (0 / {TANK_CAPACITY} mB, empty){suffix}",
            frequency.label()
        ),
    }
}

/// Whether the tank block stands at `pos`.
fn tank_there(host: &mut dyn ServerHost, pos: [i32; 3]) -> bool {
    let Some(level) = host.level(host.dimension()) else {
        return false;
    };
    host.block_key(TANK_BLOCK).is_some_and(|key| {
        level
            .block_state(&*host, pos)
            .is_some_and(|state| state.block() == key)
    })
}

/// The frequency of the tank at `pos`, when the block there is the tank.
fn tank_frequency(host: &mut dyn ServerHost, pos: [i32; 3]) -> Option<Frequency> {
    let level = host.level(host.dimension())?;
    let entity = our_tank_entity(&*host, level, pos)?;
    Some(read_frequency(&entity.data(&*host)?))
}

/// The mod's tank block entity at `pos`, when the block there is the tank.
fn our_tank_entity(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<BlockEntityRef> {
    let key = host.block_key(TANK_BLOCK)?;
    if level.block(host, pos) != Some(key) {
        return None;
    }
    host.block_entity(level, pos)
}

// ---------------------------------------------------------------------------
// The world's lifecycle and the server tick
// ---------------------------------------------------------------------------

/// The world closed: save the store, then forget it.
pub fn world_lifecycle(_host: &mut dyn ServerHost, event: &mut WorldLifecycleEvent<'_>) {
    match event.phase {
        WorldPhase::WorldCloseFinal | WorldPhase::WorldCloseFailed => close_world(true),
        WorldPhase::WorldOpenFailed => close_world(false),
        // `WorldPhase` is non-exhaustive: an open phase this pin adds later needs no handling, as
        // `ensure_world` loads lazily.
        _ => {}
    }
}

/// End of a running tick: load the world on the first tick, then debounce the store write.
pub fn server_tick(host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
    let ServerTickPhase::ServerTickEnd { world_running } = event.phase else {
        return;
    };
    if !world_running {
        return;
    }
    ensure_world(host);
    // A tablet's remote menu opens at the tick's end (the item use cannot) and then mirrors
    // its channel like a chest.
    open_tablet_menus(host);
    let open_menus: Vec<(u128, i32)> = {
        let guard = core();
        guard
            .as_ref()
            .map(|state| state.tablet_menus.keys().copied().collect())
            .unwrap_or_default()
    };
    for (uuid, window) in open_menus {
        sync_tablet_menu(host, uuid, window);
    }
    let (due, world) = {
        let mut guard = core();
        let state = guard.get_or_insert_with(Core::default);
        state.ticks += 1;
        let due = state.dirty && state.ticks.saturating_sub(state.last_save) >= SAVE_INTERVAL_TICKS;
        (due, state.world.clone())
    };
    if due && let Some(world) = world {
        save_store(&world);
    }
}

/// The server is stopping: flush the store.
pub fn server_stopping(_host: &mut dyn ServerHost, _event: &mut mod_api::ServerStoppingEvent) {
    close_world(true);
}

// ---------------------------------------------------------------------------
// The tablet's remote menu
// ---------------------------------------------------------------------------

/// One open tablet menu: the channel it shows and the slots it last synced.
struct TabletMenu {
    frequency: Frequency,
    snapshot: Vec<Option<StoredItem>>,
}

/// Whether `key` names an open tablet menu.
fn tablet_menu_open(key: (u128, i32)) -> bool {
    let guard = core();
    guard
        .as_ref()
        .is_some_and(|state| state.tablet_menus.contains_key(&key))
}

/// The menu's own slots, in menu order (outer none unavailable).
fn menu_slots(host: &dyn Host, menu: MenuRef) -> Vec<Option<ItemStack>> {
    (0..SLOTS)
        .map(|slot| menu.slot(host, slot).flatten())
        .collect()
}

/// Open the queued tablet menus at the tick's end, when no player's state is swapped in.
fn open_tablet_menus(host: &mut dyn ServerHost) {
    let opens: Vec<(u128, Frequency)> = {
        let mut guard = core();
        let state = guard.get_or_insert_with(Core::default);
        std::mem::take(&mut state.tablet_opens)
    };
    for (uuid, frequency) in opens {
        let items = {
            let guard = core();
            let slots = guard
                .as_ref()
                .map_or_else(Vec::new, |state| state.store.slots(&frequency));
            stacks(&*host, &slots)
        };
        let opened = host.open_menu(
            uuid,
            6,
            Text::literal("Dimensional Tablet"),
            items,
            MenuReplace::CloseFirst,
        );
        let Ok(Some(window)) = opened else {
            continue;
        };
        let Some(menu) = host.menu(uuid, window) else {
            continue;
        };
        let current = menu_slots(&*host, menu);
        let snapshot = stored_slots(&*host, &current);
        let mut guard = core();
        let state = guard.get_or_insert_with(Core::default);
        state.tablet_menus.insert(
            (uuid, window),
            TabletMenu {
                frequency,
                snapshot,
            },
        );
    }
}

/// Merge one open tablet menu with its channel: a click's move is committed to the store and a
/// sibling chest's change is adopted into the menu, the same three-way merge a chest runs.
fn sync_tablet_menu(host: &mut dyn ServerHost, uuid: u128, window: i32) {
    let Some(menu) = host.menu(uuid, window) else {
        return;
    };
    let current = menu_slots(&*host, menu);
    let (frequency, snapshot) = {
        let guard = core();
        let Some(state) = guard.as_ref() else {
            return;
        };
        let Some(entry) = state.tablet_menus.get(&(uuid, window)) else {
            return;
        };
        (entry.frequency.clone(), entry.snapshot.clone())
    };
    let current_stored = stored_slots(&*host, &current);
    let merged = {
        let mut guard = core();
        let state = guard.get_or_insert_with(Core::default);
        let synced = sync(
            &current_stored,
            Some(snapshot.as_slice()),
            &mut state.store,
            &frequency,
        );
        if synced.store_changed {
            state.dirty = true;
        }
        synced.items
    };
    if merged != current_stored {
        let items = stacks(&*host, &merged);
        let _ = host.menu_set_items(uuid, window, items);
    }
    let mut guard = core();
    if let Some(state) = guard.as_mut()
        && let Some(entry) = state.tablet_menus.get_mut(&(uuid, window))
    {
        entry.snapshot = merged;
    }
}

/// The player's inventory index for a chest menu's player slot: the main inventory follows the
/// menu's 54 own slots (indices 9..35) and the hotbar after it (0..8), as `ChestMenu` adds them.
fn inventory_index(menu_slot: usize) -> i32 {
    if menu_slot < 27 {
        menu_slot as i32 + 9
    } else {
        (menu_slot - 27) as i32
    }
}

/// What a place holds of `resource` when it is otherwise empty: a menu slot's own
/// answer (its rules, the item's maximum) or the item's maximum elsewhere.
fn slot_capacity(host: &mut dyn ServerHost, place: &ItemPlace, resource: &ItemResource) -> u32 {
    match place {
        ItemPlace::MenuSlot { menu, slot } => menu.slot_holds(&*host, *slot, resource.as_stack()),
        _ => host.max_stack_size(resource.item()),
    }
    .unwrap_or(0)
}

/// What a place can still take of `resource`: the slot's capacity minus what it holds, and 0 for
/// one holding another kind. The menu's slots are asked the game; the player's use the item's
/// own maximum.
fn place_room(host: &mut dyn ServerHost, place: &ItemPlace, resource: &ItemResource) -> u32 {
    let held = place.stack(host);
    if let Some(held) = &held
        && !resource.matches(held)
    {
        return 0;
    }
    slot_capacity(host, place, resource).saturating_sub(held.map_or(0, |held| held.count()))
}

/// A click in a tablet menu: execute the planned move on the menu, the player's inventory and
/// the cursor, then commit the menu to the store.
pub fn menu_clicked(host: &mut dyn ServerHost, event: &mut mod_api::MenuClickedEvent) {
    if event.mode != 0 && event.mode != 1 {
        return;
    }
    if !tablet_menu_open((event.uuid, event.window)) {
        return;
    }
    let Ok(slot) = usize::try_from(event.slot) else {
        return;
    };
    if slot >= SLOTS + 36 {
        return;
    }
    let Some(menu) = host.menu(event.uuid, event.window) else {
        return;
    };
    let target_place = if slot < SLOTS {
        ItemPlace::MenuSlot { menu, slot }
    } else {
        ItemPlace::PlayerSlot {
            player: event.uuid,
            slot: inventory_index(slot - SLOTS),
        }
    };
    let carried = ItemPlace::PlayerCursor { menu }.stack(host);
    let target = target_place.stack(host);
    let same = match (&carried, &target) {
        (Some(a), Some(b)) => a.item().id(&*host) == b.item().id(&*host),
        _ => false,
    };
    let plan = plan_click(
        event.mode == 1,
        event.button == 1,
        carried.is_some(),
        target.is_some(),
        same,
    );
    if plan == Click::None {
        return;
    }
    let (uuid, window) = (event.uuid, event.window);
    let _ = host.transaction(|host, tx| -> Result<(), ()> {
        let Some(menu) = host.menu(uuid, window) else {
            return Err(());
        };
        let cursor = ItemPlace::PlayerCursor { menu };
        let target = if slot < SLOTS {
            ItemPlace::MenuSlot { menu, slot }
        } else {
            ItemPlace::PlayerSlot {
                player: uuid,
                slot: inventory_index(slot - SLOTS),
            }
        };
        match plan {
            Click::Pickup | Click::Split => {
                let Some(resource) = target.resource(host) else {
                    return Ok(());
                };
                let have = target.amount(host);
                let want = if plan == Click::Split {
                    have.div_ceil(2)
                } else {
                    have
                };
                let took = target.extract(host, tx, &resource, want);
                cursor.insert(host, tx, &resource, took);
            }
            Click::Place | Click::PlaceOne => {
                let Some(resource) = cursor.resource(host) else {
                    return Ok(());
                };
                let have = cursor.amount(host);
                let room = place_room(host, &target, &resource);
                let want = if plan == Click::PlaceOne { 1 } else { have }.min(room);
                if want == 0 {
                    return Ok(());
                }
                let took = target.insert(host, tx, &resource, want);
                cursor.extract(host, tx, &resource, took);
            }
            Click::Swap => {
                let Some(old) = target.stack(host) else {
                    return Ok(());
                };
                let old_resource = ItemResource::of(&old);
                let old_count = old.count();
                let Some(resource) = cursor.resource(host) else {
                    return Ok(());
                };
                let have = cursor.amount(host);
                // The swap empties the slot before it fills it, so the carried stack is
                // judged against the slot's own capacity, not the room beside the stack
                // it replaces (`place_room` answers 0 for a different kind, which made
                // every swap a silent no-op). What does not fit moves nothing.
                let want = swap_moved(have, slot_capacity(host, &target, &resource));
                if want == 0 {
                    return Ok(());
                }
                target.extract(host, tx, &old_resource, old_count);
                let took = target.insert(host, tx, &resource, want);
                cursor.extract(host, tx, &resource, took);
                let put = cursor.insert(host, tx, &old_resource, old_count);
                if took != want || put != old_count {
                    return Err(());
                }
            }
            Click::QuickMove => {
                let Some(stack) = target.stack(host) else {
                    return Ok(());
                };
                let resource = ItemResource::of(&stack);
                let count = stack.count();
                let mut left = count;
                if slot < SLOTS {
                    // Out of the store into the player's inventory, vanilla's order.
                    for index in (9..36).chain(0..9) {
                        let place = ItemPlace::PlayerSlot {
                            player: uuid,
                            slot: index,
                        };
                        let room = place_room(host, &place, &resource);
                        if room == 0 {
                            continue;
                        }
                        let want = left.min(room);
                        left -= place.insert(host, tx, &resource, want);
                        if left == 0 {
                            break;
                        }
                    }
                } else {
                    // Out of the inventory into the store's menu, topping up then empty slots.
                    for index in 0..SLOTS {
                        let place = ItemPlace::MenuSlot { menu, slot: index };
                        let room = place_room(host, &place, &resource);
                        if room == 0 {
                            continue;
                        }
                        let want = left.min(room);
                        left -= place.insert(host, tx, &resource, want);
                        if left == 0 {
                            break;
                        }
                    }
                }
                let moved = count - left;
                if moved > 0 {
                    target.extract(host, tx, &resource, moved);
                }
            }
            Click::None => {}
        }
        Ok(())
    });
    sync_tablet_menu(host, event.uuid, event.window);
}

/// The tablet's remote menu closed: commit its last changes and forget it.
pub fn menu_closed(host: &mut dyn ServerHost, event: &mod_api::MenuClosedEvent) {
    if !tablet_menu_open((event.uuid, event.window)) {
        return;
    }
    sync_tablet_menu(host, event.uuid, event.window);
    let mut guard = core();
    if let Some(state) = guard.as_mut() {
        state.tablet_menus.remove(&(event.uuid, event.window));
    }
}

// ---------------------------------------------------------------------------
// The blocks
// ---------------------------------------------------------------------------

/// The mod block entity at `pos`, when the block there is the chest.
fn our_entity(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<BlockEntityRef> {
    let key = host.block_key(BLOCK)?;
    if level.block(host, pos) != Some(key) {
        return None;
    }
    host.block_entity(level, pos)
}

/// Commit a chest's last changes to the store, empty its slots (so a break never spills a second
/// copy of what the store keeps), and forget its snapshot.
fn commit_and_empty(host: &mut dyn ServerHost, pos: [i32; 3]) {
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    let Some(entity) = our_entity(&*host, level, pos) else {
        return;
    };
    let Some(mut nbt) = entity.data(&*host) else {
        return;
    };
    let frequency = read_frequency(&nbt);
    let uid = be_uid(&mut nbt);
    {
        let items = read_slots(&*host, entity);
        let current = stored_slots(&*host, &items);
        let mut guard = core();
        let state = guard.get_or_insert_with(Core::default);
        let snapshot = state.snapshots.get(&uid).cloned();
        if commit(&current, snapshot.as_deref(), &mut state.store, &frequency).changed {
            state.dirty = true;
        }
        state.snapshots.remove(&uid);
    }
    // Empty the block entity before it goes: the store already keeps everything, so a slot left
    // filled would be a second copy of it. A chest's items are its slots, never a saved key.
    let _ = host.transaction(|host, tx| {
        for slot in 0..SLOTS {
            let _ = entity.set_item_slot(host, tx, slot as u32, None);
        }
        Ok::<(), ()>(())
    });
}

/// A chest's slots as the game holds them.
fn read_slots(host: &dyn Host, entity: BlockEntityRef) -> Vec<Option<ItemStack>> {
    (0..SLOTS)
        .map(|slot| entity.item_slot(host, slot as u32).unwrap_or_default())
        .collect()
}

/// Whether a state is the chest block.
fn is_chest(host: &dyn Host, state: BlockState) -> bool {
    host.block_key(BLOCK) == Some(state.block())
}

/// Whether a state is the tank block.
fn is_tank(host: &dyn Host, state: BlockState) -> bool {
    host.block_key(TANK_BLOCK) == Some(state.block())
}

/// A tank about to be removed: commit the transfer it made since its last sync
/// to the channel before the block (and its `fluids` compound) goes. A tank's
/// fluid lives in the channel, never in the block, so nothing is emptied here.
fn commit_tank(host: &mut dyn ServerHost, pos: [i32; 3]) {
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    let Some(entity) = our_tank_entity(&*host, level, pos) else {
        return;
    };
    let Some(nbt) = entity.data(&*host) else {
        return;
    };
    let frequency = read_frequency(&nbt);
    let mirror = read_tank(&nbt);
    let mut guard = core();
    let state = guard.get_or_insert_with(Core::default);
    let changed = match read_synced(&nbt) {
        Some(snapshot) => tank_transfer(&snapshot, &mirror, &mut state.tanks, &frequency).committed,
        // A tank saved by 0.2.3 (no marker): its compound is the only copy, so an
        // unknown channel is seeded from it; a known one is never overwritten.
        None => !state.tanks.knows(&frequency) && state.tanks.set(&frequency, mirror),
    };
    if changed {
        state.dirty = true;
    }
}

/// A player broke a chest or a tank: commit it, so the store keeps the contents
/// and the block drops through its ordinary loot table without a second copy. A
/// chest's slots are also emptied; a tank's fluid stays in the channel.
///
/// Upstream's `DimBlockBase.onDestroyedByPlayer` refuses the break when the
/// frequency belongs to another player (creative excepted), so a refused break
/// commits and empties nothing: the block, its block entity and its contents
/// stay exactly as they were.
pub fn break_block(host: &mut dyn ServerHost, event: &mut mod_api::BreakBlockEvent<'_>) -> Flow {
    let chest = is_chest(&*host, event.state);
    let tank = is_tank(&*host, event.state);
    if !chest && !tank {
        return Flow::Continue;
    }
    if let Some(frequency) = block_frequency(host, event.pos) {
        let actor = host.players().acting_player();
        let mine = actor.map(|player| owner_text(player.uuid()));
        let creative = actor
            .and_then(|player| player.is_creative(&*host))
            .unwrap_or(false);
        if !may_break(creative, mine.as_deref(), &frequency) {
            return Flow::Cancel;
        }
    }
    if chest {
        commit_and_empty(host, event.pos);
    } else {
        commit_tank(host, event.pos);
    }
    Flow::Continue
}

/// An explosion about to break chests or tanks: the same commit for each one.
pub fn explosion_detonate(
    host: &mut dyn ServerHost,
    event: &mut mod_api::ExplosionDetonateEvent<'_>,
) {
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    let found: Vec<([i32; 3], bool, bool)> = event
        .blocks
        .iter()
        .filter_map(|pos| {
            level
                .block_state(&*host, *pos)
                .map(|state| (*pos, is_chest(&*host, state), is_tank(&*host, state)))
        })
        .collect();
    for (pos, chest, tank) in found {
        if chest {
            commit_and_empty(host, pos);
        } else if tank {
            commit_tank(host, pos);
        }
    }
}

/// A player is opening a block's menu through the game's own open path (the static
/// container declaration the chest's 54 slots come from): refuse it on another
/// player's frequency, upstream's `canAccess` in
/// `BlockEntityFrequencyOwner.useItemOn`, and refuse a locked chest's, whose menu is
/// the inventory upstream's locked chest closes through its item handler. A tank's
/// screen stays open while its tank is locked: its lock button lives on it. The hook
/// is heard only for the game's own opens, never for a menu a mod opens
/// (`open_menu`), and a cancelled click is spent: nothing opens and the open menu
/// stays as it was.
pub fn container_opened(
    host: &mut dyn ServerHost,
    event: &mut mod_api::ContainerOpenedEvent<'_>,
) -> Flow {
    let Some(pos) = event.pos else {
        return Flow::Continue;
    };
    let Some(frequency) = block_frequency(host, pos) else {
        return Flow::Continue;
    };
    let chest = chest_there(host, pos);
    let mut locked = false;
    if chest
        && let Some(level) = host.level(host.dimension())
        && let Some(entity) = our_entity(&*host, level, pos)
        && let Some(data) = entity.data(&*host)
    {
        locked = read_locked(&data);
    }
    let block = if chest {
        MenuBlock::Chest
    } else {
        MenuBlock::Tank
    };
    let mine = owner_text(event.player);
    let Some(refusal) = menu_refusal(Some(&mine), &frequency, locked, block) else {
        return Flow::Continue;
    };
    if let Some(player) = host.players().acting_player() {
        let line = match refusal {
            MenuRefusal::Foreign => "That frequency belongs to another player.",
            MenuRefusal::Locked => "The chest is locked.",
        };
        tell(host, player, line);
    }
    event.cancelled = true;
    Flow::Cancel
}

// ---------------------------------------------------------------------------
// The commands
// ---------------------------------------------------------------------------

/// `/dimstorage channel <pos> <channel>`, `/dimstorage own <pos>`, `/dimstorage info <pos>`,
/// `/dimstorage put <pos> <count>`, `/dimstorage take <pos> <slot> <count>` and the tablet's
/// `/dimstorage add|remove|list|removeAll`. The channel and own forms queue the change for the
/// block's next tick, as the block entity is not in the world here. This is a port-owned fallback
/// for the deferred frequency screen.
pub fn run_command(host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
    let invocation = event.command;
    let mut literals: Vec<&str> = invocation.literals.iter().map(String::as_str).collect();
    // Upstream registers `dimtablet` and redirects `dimstorage` to it; the pin has no redirect,
    // so both roots are registered and the dispatch keys on the canonical one.
    if let Some(root) = literals.first_mut() {
        let folded = crate::runtime::canonical_root(root);
        *root = folded;
    }
    match literals.as_slice() {
        ["dimstorage", "channel"] => {
            let (Some(pos), Some(channel)) =
                (block_pos(invocation, "pos"), integer(invocation, "channel"))
            else {
                say(host, "Usage: /dimstorage channel <x> <y> <z> <channel>");
                return Flow::Cancel;
            };
            if !reach(host, event.source, pos) {
                say(host, "That chest is out of reach.");
                return Flow::Cancel;
            }
            let Some(frequency) = block_frequency(host, pos) else {
                say(host, "No dimensional chest or tank there.");
                return Flow::Cancel;
            };
            // A retune keeps the owner: another player's frequency is not ours to move.
            if !may_manage(
                event.source.permission().level() >= 2,
                source_player(event.source)
                    .map(|player| owner_text(player.uuid()))
                    .as_deref(),
                &frequency,
            ) {
                say(host, "That frequency belongs to another player.");
                return Flow::Cancel;
            }
            let frequency = frequency.retuned(channel);
            queue_frequency(host, pos, frequency.clone());
            say(
                host,
                &format!("DimStorage frequency: {}", frequency.label()),
            );
        }
        ["dimstorage", "own"] => {
            let Some(pos) = block_pos(invocation, "pos") else {
                say(host, "Usage: /dimstorage own <x> <y> <z>");
                return Flow::Cancel;
            };
            if !reach(host, event.source, pos) {
                say(host, "That chest is out of reach.");
                return Flow::Cancel;
            }
            let Some(player) = source_player(event.source) else {
                say(host, "Only a player can own a frequency.");
                return Flow::Cancel;
            };
            let Some(frequency) = block_frequency(host, pos) else {
                say(host, "No dimensional chest or tank there.");
                return Flow::Cancel;
            };
            let mine = owner_text(player.uuid());
            if !may_manage(
                event.source.permission().level() >= 2,
                Some(mine.as_str()),
                &frequency,
            ) {
                say(host, "That frequency belongs to another player.");
                return Flow::Cancel;
            }
            let frequency = frequency.owned(Some(mine));
            queue_frequency(host, pos, frequency.clone());
            say(
                host,
                &format!("DimStorage frequency: {}", frequency.label()),
            );
        }
        ["dimstorage", "eject"] => {
            let Some(pos) = block_pos(invocation, "pos") else {
                say(host, "Usage: /dimstorage eject <x> <y> <z>");
                return Flow::Cancel;
            };
            if !reach(host, event.source, pos) {
                say(host, "That tank is out of reach.");
                return Flow::Cancel;
            }
            let Some(level) = host.level(host.dimension()) else {
                return Flow::Cancel;
            };
            let Some(entity) = our_tank_entity(&*host, level, pos) else {
                say(host, "No dimensional tank there.");
                return Flow::Cancel;
            };
            let Some(data) = entity.data(&*host) else {
                return Flow::Cancel;
            };
            let on = !read_eject(&data);
            let mut patch = Compound::new();
            patch.insert("auto_eject".into(), Tag::Byte(i8::from(on)));
            let _ = entity.merge_data(host, patch);
            say(
                host,
                &format!("DimStorage auto-eject: {}", if on { "on" } else { "off" }),
            );
        }
        ["dimstorage", "lock"] => {
            let Some(pos) = block_pos(invocation, "pos") else {
                say(host, "Usage: /dimstorage lock <x> <y> <z>");
                return Flow::Cancel;
            };
            if !reach(host, event.source, pos) {
                say(host, "That chest is out of reach.");
                return Flow::Cancel;
            }
            let Some(entity) = our_block_entity(host, pos) else {
                say(host, "No dimensional chest or tank there.");
                return Flow::Cancel;
            };
            let Some(data) = entity.data(&*host) else {
                return Flow::Cancel;
            };
            let frequency = read_frequency(&data);
            // The screen's lock button belongs to whoever may open the screen:
            // the frequency's owner, or an operator (as channel and own).
            if !may_manage(
                event.source.permission().level() >= 2,
                source_player(event.source)
                    .map(|player| owner_text(player.uuid()))
                    .as_deref(),
                &frequency,
            ) {
                say(host, "That frequency belongs to another player.");
                return Flow::Cancel;
            }
            let on = !read_locked(&data);
            let mut patch = Compound::new();
            patch.insert("locked".into(), Tag::Byte(i8::from(on)));
            let _ = entity.merge_data(host, patch);
            say(
                host,
                &format!("DimStorage lock: {}", if on { "on" } else { "off" }),
            );
        }
        ["dimstorage", "info"] => {
            let Some(pos) = block_pos(invocation, "pos") else {
                say(host, "Usage: /dimstorage info <x> <y> <z>");
                return Flow::Cancel;
            };
            if !reach(host, event.source, pos) {
                say(host, "That chest is out of reach.");
                return Flow::Cancel;
            }
            // Upstream gates the whole menu -- every readout it serves included -- on
            // canAccess: a public frequency is open to anyone, another player's only to its
            // owner, with no operator exception. The same rule put/take apply below; the
            // readout is not produced for a frequency that belongs to another player.
            if let Some(frequency) = block_frequency(host, pos) {
                let mine = source_player(event.source).map(|player| owner_text(player.uuid()));
                if !may_manage(false, mine.as_deref(), &frequency) {
                    say(host, "That frequency belongs to another player.");
                    return Flow::Cancel;
                }
            }
            let line = if tank_there(host, pos) {
                tank_readout(host, pos)
            } else {
                readout(host, pos)
            };
            say(host, &line);
        }
        ["dimstorage", "put"] => {
            let (Some(pos), Some(count)) =
                (block_pos(invocation, "pos"), integer(invocation, "count"))
            else {
                say(host, "Usage: /dimstorage put <x> <y> <z> <count>");
                return Flow::Cancel;
            };
            if !reach(host, event.source, pos) {
                say(host, "That chest is out of reach.");
                return Flow::Cancel;
            }
            let Ok(count) = u32::try_from(count) else {
                say(host, "The count must be a positive integer.");
                return Flow::Cancel;
            };
            let Some(frequency) = chest_frequency(host, pos) else {
                say(host, "No dimensional chest there.");
                return Flow::Cancel;
            };
            let Some(player) = source_player(event.source) else {
                say(host, "Hold the stack to store.");
                return Flow::Cancel;
            };
            // Upstream's canAccess on the menu's transfer path, before the store or the hand is
            // touched: a public frequency is open to anyone, another player's only to its owner
            // (canAccess has no operator exception).
            let mine = owner_text(player.uuid());
            if !may_manage(false, Some(&mine), &frequency) {
                say(host, "That frequency belongs to another player.");
                return Flow::Cancel;
            }
            let hand = ItemPlace::PlayerHand {
                player: player.uuid(),
                hand: Hand::Main,
            };
            let Some(held) = hand.stack(host) else {
                say(host, "Hold the stack to store.");
                return Flow::Cancel;
            };
            let take = count.min(held.count());
            if take == 0 {
                say(host, "There is nothing to store.");
                return Flow::Cancel;
            }
            let Some(stored) = StoredItem::of(&*host, &held) else {
                say(host, "The held stack could not be taken.");
                return Flow::Cancel;
            };
            // Deposit on a copy first, so the amount the hand really gives decides what the store
            // takes: a hand that gives less is deposited again for what it gave.
            let mut scratch = store_copy();
            if !scratch.admits(&frequency) {
                say(
                    host,
                    "This world already holds as many dimensional channels as it can.",
                );
                return Flow::Cancel;
            }
            let left = scratch.deposit(&frequency, &stored.with_count(take), MAX_STACK);
            let moved = take - left;
            if moved == 0 {
                say(host, "The dimensional chest is full.");
                return Flow::Cancel;
            }
            let resource = ItemResource::of(&held);
            let took = host
                .transaction(|host, tx| Ok::<u32, ()>(hand.extract(host, tx, &resource, moved)))
                .unwrap_or(0);
            if took == 0 {
                say(host, "The held stack could not be taken.");
                return Flow::Cancel;
            }
            {
                let mut guard = core();
                let state = guard.get_or_insert_with(Core::default);
                settle(&mut state.store, &frequency, &scratch, &stored, took, moved);
                state.dirty = true;
            }
            let line = format!("Stored {took} x {}.", held.item().id(&*host));
            say(host, &line);
        }
        ["dimstorage", "take"] => {
            let (Some(pos), Some(slot), Some(count)) = (
                block_pos(invocation, "pos"),
                integer(invocation, "slot"),
                integer(invocation, "count"),
            ) else {
                say(host, "Usage: /dimstorage take <x> <y> <z> <slot> <count>");
                return Flow::Cancel;
            };
            if !reach(host, event.source, pos) {
                say(host, "That chest is out of reach.");
                return Flow::Cancel;
            }
            let (Ok(slot), Ok(count)) = (usize::try_from(slot), u32::try_from(count)) else {
                say(host, "The slot and count must be positive integers.");
                return Flow::Cancel;
            };
            let Some(frequency) = chest_frequency(host, pos) else {
                say(host, "No dimensional chest there.");
                return Flow::Cancel;
            };
            // Upstream's canAccess on the menu's transfer path (see put): the store is not even
            // read for a frequency that belongs to another player.
            let mine = source_player(event.source).map(|player| owner_text(player.uuid()));
            if !may_manage(false, mine.as_deref(), &frequency) {
                say(host, "That frequency belongs to another player.");
                return Flow::Cancel;
            }
            let stored = {
                let guard = core();
                guard
                    .as_ref()
                    .and_then(|state| state.store.slots(&frequency).get(slot).cloned().flatten())
            };
            let Some(stored) = stored else {
                say(host, "That slot is empty.");
                return Flow::Cancel;
            };
            let Some(stack) = stored.to_stack(&*host) else {
                say(host, "The stored item is not known to this game.");
                return Flow::Cancel;
            };
            let Some(player) = source_player(event.source) else {
                say(host, "There is no room in the inventory.");
                return Flow::Cancel;
            };
            if !take_allowed(
                player.game_mode(&*host) != Some(GameMode::Spectator),
                slot,
                count,
            ) {
                say(
                    host,
                    "A spectator cannot withdraw from a dimensional chest.",
                );
                return Flow::Cancel;
            }
            let wanted = count.min(stack.count());
            let room = room_for(&*host, player, &stack);
            let give = wanted.min(room);
            if give == 0 {
                say(host, "There is no room in the inventory.");
                return Flow::Cancel;
            }
            let Some(stack) = ItemStack::new(stack.item(), give) else {
                say(host, "There is no room in the inventory.");
                return Flow::Cancel;
            };
            // The withdrawal is reserved in the authoritative store *before* the items are handed
            // out, and given back if the hand cannot take them: the old order gave the stack first
            // and updated the store afterwards, so a chest copy could dispense the same items in
            // between, and a failed give left the store unchanged while the player held the items.
            let reserved = {
                let mut guard = core();
                let state = guard.get_or_insert_with(Core::default);
                let taken = state.store.withdraw(&frequency, slot, give);
                if taken.is_some() {
                    state.dirty = true;
                }
                taken
            };
            let Some(taken) = reserved else {
                say(host, "That slot is empty.");
                return Flow::Cancel;
            };
            if player.give_stack(host, stack).is_err() {
                let mut guard = core();
                let state = guard.get_or_insert_with(Core::default);
                state.store.deposit(&frequency, &taken, MAX_STACK);
                state.dirty = true;
                say(host, "There is no room in the inventory.");
                return Flow::Cancel;
            }
            say(host, &format!("Withdrew {give} x {}.", stored.id));
        }
        ["dimstorage", "add"] | ["dimstorage", "remove"] => {
            let add = literals[1] == "add";
            // Upstream's DimCommands reads the main-hand item of the player who ran it.
            let Some(player) = source_player(event.source) else {
                say(host, "You must select a valid item");
                return Flow::Cancel;
            };
            let hand = ItemPlace::PlayerHand {
                player: player.uuid(),
                hand: Hand::Main,
            };
            let Some(held) = hand.stack(host) else {
                say(host, "You must select a valid item");
                return Flow::Cancel;
            };
            let id = held.item().id(&*host);
            let mut config = tablet_config(&*host);
            let edited = if add {
                config.add(&id)
            } else {
                config.remove(&id)
            };
            if !edited {
                say(host, "You must select a valid item");
                return Flow::Cancel;
            }
            if !write_tablet_config(host, &config) {
                say(host, "The allow list could not be saved.");
                return Flow::Cancel;
            }
            let reply = if add {
                "Item added to the list"
            } else {
                "Item removed from the list"
            };
            say(host, reply);
        }
        ["dimstorage", "list"] => {
            // Upstream's DimCommands list: the header, then one line per listed id.
            let config = tablet_config(&*host);
            say(host, "These are the items that the DimTablet will move:");
            for id in &config.allow_list {
                say(host, id);
            }
        }
        ["dimstorage", "removeAll"] => {
            // Upstream's DimCommands removeAll: the list is set empty and saved.
            let mut config = tablet_config(&*host);
            config.clear();
            if !write_tablet_config(host, &config) {
                say(host, "The allow list could not be saved.");
                return Flow::Cancel;
            }
            say(host, "Removed all items from the list");
        }
        _ => {
            say(
                host,
                "usage: /dimstorage channel <pos> <channel>|own <pos>|lock <pos>|info <pos>|eject <pos>|put <pos> <count>|take <pos> <slot> <count>|add|remove|list|removeAll",
            );
        }
    }
    Flow::Cancel
}

/// A copy of the store, so a command can try an insert before touching the world.
fn store_copy() -> Store<StoredItem> {
    let guard = core();
    guard
        .as_ref()
        .map_or_else(Store::new, |state| state.store.clone())
}

/// Apply `/dimstorage put`'s outcome. When the hand gave exactly what the copy planned, the copy's
/// slots become the store (all of the plan landed). When it gave less, only what it really gave is
/// deposited on top of the current store: the copy's slots assumed the larger amount and must not
/// be written, or the store would hold items nobody gave.
fn settle(
    store: &mut Store<StoredItem>,
    frequency: &Frequency,
    planned: &Store<StoredItem>,
    stored: &StoredItem,
    took: u32,
    planned_take: u32,
) {
    if took == planned_take {
        store.set(frequency, planned.slots(frequency));
    } else if took > 0 {
        store.deposit(frequency, &stored.with_count(took), MAX_STACK);
    }
}

/// Whether the chest block stands at `pos`.
fn chest_there(host: &mut dyn ServerHost, pos: [i32; 3]) -> bool {
    let Some(level) = host.level(host.dimension()) else {
        return false;
    };
    host.block_key(BLOCK).is_some_and(|key| {
        level
            .block_state(&*host, pos)
            .is_some_and(|state| state.block() == key)
    })
}

/// The frequency of the chest at `pos`, when the block there is the chest.
fn chest_frequency(host: &mut dyn ServerHost, pos: [i32; 3]) -> Option<Frequency> {
    let level = host.level(host.dimension())?;
    let entity = our_entity(&*host, level, pos)?;
    Some(read_frequency(&entity.data(&*host)?))
}

/// The frequency of the mod block at `pos`, chest or tank.
fn block_frequency(host: &mut dyn ServerHost, pos: [i32; 3]) -> Option<Frequency> {
    if chest_there(host, pos) {
        chest_frequency(host, pos)
    } else {
        tank_frequency(host, pos)
    }
}

/// The mod block entity at `pos`, chest or tank.
fn our_block_entity(host: &mut dyn ServerHost, pos: [i32; 3]) -> Option<BlockEntityRef> {
    let chest = chest_there(host, pos);
    let level = host.level(host.dimension())?;
    if chest {
        our_entity(&*host, level, pos)
    } else {
        our_tank_entity(&*host, level, pos)
    }
}

/// The owner field's text for a player: the uuid as 32 hex digits, the same
/// stable spelling the store files and the block entity carry (`<owner>,<channel>`).
fn owner_text(uuid: u128) -> String {
    format!("{uuid:032x}")
}

/// The `pos` block-position argument.
fn block_pos(invocation: &CommandInvocation, name: &str) -> Option<[i32; 3]> {
    match invocation.argument(name)? {
        CommandArgumentValue::BlockPos(pos) => Some(*pos),
        _ => None,
    }
}

/// An `integer` argument.
fn integer(invocation: &CommandInvocation, name: &str) -> Option<i32> {
    match invocation.argument(name)? {
        CommandArgumentValue::Integer(value) => Some(*value),
        _ => None,
    }
}

/// The source's right to use a chest's channel: whether its permission reaches the operator level
/// (2) and the player's position when it is a player. A non-operator player may use only a chest
/// within [`crate::runtime::READ_REACH`]; any other non-operator source may use none.
fn reader(host: &dyn ServerHost, source: &CommandSource) -> (bool, Option<[f64; 3]>) {
    let operator = source.permission().level() >= 2;
    let player = match source {
        CommandSource::Player { player, .. } => player.entity().position(host),
        _ => None,
    };
    (operator, player)
}

/// Whether this source may use the chest at `pos` (see [`reader`]).
fn reach(host: &mut dyn ServerHost, source: &CommandSource, pos: [i32; 3]) -> bool {
    let (operator, player) = reader(&*host, source);
    may_read(operator, player, pos)
}

/// The player a command came from.
fn source_player(source: &CommandSource) -> Option<PlayerRef> {
    match source {
        CommandSource::Player { player, .. } => Some(*player),
        _ => None,
    }
}

/// One feedback line to the command's source, vanilla's silence and track-output rules included.
fn say(host: &mut dyn ServerHost, line: &str) {
    let _ = host.commands().feedback(Text::literal(line));
}

/// One system line to the player who clicked a block. A click is not a command, so
/// `commands().feedback` has no source and answers nowhere; the player's own chat is
/// where the answer belongs (learned in game on 0.2.5: the refusal was silent).
fn tell(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.tell(host, Text::literal(line));
}

/// How many of `stack` fit into the player's main inventory, as `/give` adds them: matching
/// stacks first, then empty slots. Zero means a give would have dropped the items.
fn room_for(host: &dyn Host, player: PlayerRef, stack: &ItemStack) -> u32 {
    let Some(slots) = player.inventory_slots(host) else {
        return 0;
    };
    let max = host.max_stack_size(stack.item()).unwrap_or(MAX_STACK);
    let mut room = 0u32;
    let mut used = 0u32;
    let kind = kind_of(host, stack);
    for (slot, other) in &slots {
        if *slot >= MAIN_SLOTS {
            continue;
        }
        used += 1;
        if kind_of(host, other) == kind {
            room += max.saturating_sub(other.count());
        }
    }
    room + MAIN_SLOTS.saturating_sub(used) * max
}

/// A stack's identity without its count: the id and its saved compound.
fn kind_of(host: &dyn Host, stack: &ItemStack) -> (String, Option<Compound>) {
    let id = stack.item().id(host);
    let nbt = stack.to_nbt(host).map(|mut nbt| {
        nbt.remove(&"count".into());
        nbt
    });
    (id, nbt)
}

/// The chest's state, as `/dimstorage info` prints it.
fn readout(host: &mut dyn ServerHost, pos: [i32; 3]) -> String {
    let Some(frequency) = chest_frequency(host, pos) else {
        return "No dimensional chest there.".to_owned();
    };
    let locked = {
        let level = host.level(host.dimension());
        level
            .and_then(|level| our_entity(&*host, level, pos))
            .and_then(|entity| entity.data(&*host))
            .is_some_and(|data| read_locked(&data))
    };
    let (used, total) = {
        let guard = core();
        let store = guard
            .as_ref()
            .map_or_else(Store::new, |state| state.store.clone());
        let slots = store.slots(&frequency);
        let total = slots
            .iter()
            .flatten()
            .map(|stack| stack.count())
            .sum::<u32>();
        (store.count(&frequency), total)
    };
    let suffix = if locked { " [locked]" } else { "" };
    format!(
        "DimStorage: {} ({used}/{SLOTS} slots, {total} items){suffix}",
        frequency.label()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A saved item compound in the shape `ItemStack.CODEC` writes.
    fn item(id: &str, count: i32, damage: Option<i32>) -> Compound {
        let mut nbt = Compound::new();
        nbt.insert("count".into(), Tag::Int(count));
        nbt.insert("id".into(), Tag::String(id.into()));
        if let Some(damage) = damage {
            let mut components = Compound::new();
            components.insert("minecraft:damage".into(), Tag::Int(damage));
            nbt.insert("components".into(), Tag::Compound(components));
        }
        nbt
    }

    fn stored(id: &str, count: u32, damage: Option<i32>) -> StoredItem {
        StoredItem {
            id: id.to_owned(),
            count,
            nbt: item(id, count as i32, damage),
        }
    }

    #[test]
    fn a_stored_item_round_trips_through_the_store_text() {
        let original = stored("minecraft:diamond", 5, Some(3));
        let text = original.encode();
        assert!(text.starts_with("hex:"), "{text}");
        assert_eq!(StoredItem::decode(&text), Some(original));

        assert_eq!(StoredItem::decode("not-a-hex-carrying-line"), None);
        assert_eq!(StoredItem::decode("hex:zz"), None);
    }

    #[test]
    fn same_kind_ignores_the_count_but_not_the_damage() {
        let five = stored("minecraft:diamond_sword", 1, Some(5));
        let other_five = stored("minecraft:diamond_sword", 7, Some(5));
        let worn = stored("minecraft:diamond_sword", 1, Some(9));
        assert!(five.same_kind(&other_five));
        assert!(!five.same_kind(&worn));
        assert_eq!(other_five.with_count(2).count(), 2);
        assert_eq!(other_five.with_count(0).count(), 1);
    }

    #[test]
    fn the_store_file_keeps_readable_frequencies_and_hex_items() {
        let mut store = Store::new();
        let mut slots = vec![None; SLOTS];
        slots[0] = Some(stored("minecraft:diamond", 3, None));
        store.set(&Frequency::public(2), slots.clone());
        let text = store.encode();
        assert!(text.contains("f public,2"), "{text}");
        assert!(text.contains("i 0 hex:"), "{text}");
        let (decoded, warnings) = Store::<StoredItem>::decode(&text);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(decoded.slots(&Frequency::public(2)), slots);
    }

    #[test]
    fn the_chest_compound_defaults_to_public_channel_one() {
        let mut nbt = Compound::new();
        assert_eq!(be_frequency(&mut nbt), Frequency::DEFAULT);
        // The default was written back, so the chest keeps it.
        assert_eq!(
            nbt.get(&"frequency".into()),
            Some(&Tag::String("public,1".into()))
        );

        set_be_frequency(&mut nbt, &Frequency::public(4));
        assert_eq!(read_frequency(&nbt), Frequency::public(4));
        let uid = be_uid(&mut nbt);
        assert_eq!(be_uid(&mut nbt), uid, "the uid is stable");
    }

    #[test]
    fn the_container_is_fifty_four_slots_on_every_face() {
        let container = container();
        assert_eq!(container.slots, SLOTS);
        assert_eq!(container.faces.len(), 6);
        assert!(container.faces.iter().all(|face| face.len() == SLOTS));
        assert_eq!(container.menu.as_deref(), Some(MENU));
    }

    #[test]
    fn the_tank_compound_round_trips_its_fluid_and_amount() {
        // The shape the game's fluid capability reads and writes: `fluids` is a
        // list of `{Fluid, Amount}` in millibuckets. A fresh compound has no list
        // and reads as empty; an emptied tank is written as minecraft:empty / 0.
        let mut nbt = Compound::new();
        assert_eq!(read_tank(&nbt), None, "no fluids list is an empty tank");

        set_tank(&mut nbt, &Some(TankFluid::new("minecraft:water", 3000)));
        assert_eq!(
            read_tank(&nbt),
            Some(TankFluid::new("minecraft:water", 3000))
        );

        set_tank(&mut nbt, &None);
        assert_eq!(read_tank(&nbt), None);
        let Some(Tag::List(list)) = nbt.get(&"fluids".into()) else {
            panic!("an emptied tank keeps its one entry so the tank number stays put");
        };
        let Some(Tag::Compound(entry)) = list.first() else {
            panic!("one entry");
        };
        assert_eq!(
            entry.get(&"Fluid".into()),
            Some(&Tag::String("minecraft:empty".into()))
        );
        assert_eq!(entry.get(&"Amount".into()), Some(&Tag::Int(0)));
    }

    #[test]
    fn the_tanks_synced_marker_round_trips_and_distinguishes_no_marker() {
        // The marker is what the channel held when this tank last synced: a tank
        // with none (0.2.3, or a fresh block) may seed an unknown channel, and one
        // with a marker may only commit its delta. An empty marker is meaningful.
        let mut nbt = Compound::new();
        assert_eq!(read_synced(&nbt), None, "no marker at all");

        set_synced(&mut nbt, &Some(TankFluid::new("minecraft:water", 4000)));
        assert_eq!(
            read_synced(&nbt),
            Some(Some(TankFluid::new("minecraft:water", 4000)))
        );

        set_synced(&mut nbt, &None);
        assert_eq!(
            read_synced(&nbt),
            Some(None),
            "synced empty is not no marker"
        );
    }

    #[test]
    fn the_tank_capability_is_one_tank_of_sixteen_buckets_on_every_face() {
        let tanks = tanks();
        assert_eq!(tanks.tanks, vec![TANK_CAPACITY]);
        assert_eq!(TANK_CAPACITY, 16_000);
        assert!(tanks.faces.iter().all(|face| face == &vec![0]));
        assert_eq!(tanks.inputs, vec![0]);
        assert_eq!(tanks.outputs, vec![0]);
    }

    #[test]
    fn a_partial_hand_deposit_settles_at_what_it_gave() {
        let frequency = Frequency::public(1);
        let diamond = stored("minecraft:diamond", 64, None);
        let mut store = Store::new();
        // `/dimstorage put … 40`: the copy plans 40.
        let mut planned = Store::new();
        planned.deposit(&frequency, &diamond.with_count(40), MAX_STACK);
        assert_eq!(planned.count(&frequency), 1);

        // The hand gave all 40: the copy becomes the store.
        settle(&mut store, &frequency, &planned, &diamond, 40, 40);
        assert_eq!(store.slots(&frequency)[0], Some(diamond.with_count(40)));

        // A hand that gave only 10 must add 10, never the copy's 40.
        let mut other = Store::new();
        settle(&mut other, &frequency, &planned, &diamond, 10, 40);
        assert_eq!(other.slots(&frequency)[0], Some(diamond.with_count(10)));
    }

    #[test]
    fn the_frequency_component_is_registered_under_the_mods_id() {
        let mut types: Vec<String> = Vec::new();
        declare_component(&mut types);
        assert_eq!(
            types,
            vec![
                "dimstorage:frequency".to_owned(),
                "dimstorage:frequency_tablet".to_owned()
            ]
        );
    }
}
