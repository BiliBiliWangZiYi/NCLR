//! `api/providers` and `impl/providers`: what was clicked last, which server provider is in use,
//! and what it does when a container is opened, closed or placed.
use crate::config::ct;
use crate::hypixel;
use crate::item;
use crate::memory::{Bank, Coordinate, Memory, common_keys::*};
use crate::storage;
use crate::util::{Pos, block_id};
use crate::wii;
use mod_api::text::TextContent;
use mod_api::*;
use std::cell::RefCell;

/// A `ClientBlockSource`: `CachedClientBlockSource` keeps the state it was made with.
#[derive(Clone, Copy, Debug)]
pub struct BlockSource {
    pub pos: Pos,
    pub state: BlockState,
}

/// `InteractionTracker.EntityInteraction`.
#[derive(Clone, Copy, Debug)]
pub struct EntityInteraction {
    pub id: i32,
    pub uuid: u128,
    pub pos: Pos,
}

/// `InteractionTrackerImpl`'s last source, entity and type in one.
#[derive(Clone, Copy, Debug, Default)]
pub enum Last {
    #[default]
    None,
    Block(BlockSource),
    Entity(EntityInteraction),
}

/// `MemoryLocation`.
#[derive(Clone, Debug, PartialEq)]
pub struct Location {
    pub key: String,
    pub pos: Pos,
    /// `MemoryLocation.Override`, not a place in the world.
    pub is_override: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Default,
    Hypixel,
}

#[derive(Default)]
struct State {
    last: Last,
    provider: Option<Provider>,
    /// `ProviderHandler.lastCoordinate`.
    coordinate: Option<Coordinate>,
    /// `DefaultChestTrackerPlugin.fromEnderChestCommand`.
    from_ender_command: bool,
    /// `HypixelProvider.isOnSMP`.
    on_smp: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}
fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with_borrow_mut(f)
}

/// Entity types that are a `net.minecraft.world.Container`.
pub fn is_container_entity(h: &dyn Host, entity: EntityRef) -> bool {
    let Some(kind) = entity.kind(h) else { return false };
    let kind = kind.id(h);
    kind.ends_with("_chest_boat")
        || kind.ends_with("_chest_raft")
        || kind == "minecraft:chest_minecart"
        || kind == "minecraft:hopper_minecart"
}

/// `InteractionTracker.INSTANCE.getLastBlockSource`.
pub fn last_block() -> Option<BlockSource> {
    match with(|s| s.last) {
        Last::Block(b) => Some(b),
        _ => None,
    }
}
pub fn last() -> Last {
    with(|s| s.last)
}
pub fn set_last(last: Last) {
    with(|s| s.last = last);
}
/// `InteractionTracker.clear`.
pub fn clear() {
    set_last(Last::None);
}

/// `ProviderHandler.load` when the world joined is another one than before.
pub fn joined(h: &dyn ClientHost, coordinate: Option<Coordinate>) {
    let Some(coordinate) = coordinate else { return unload(h) };
    if with(|s| s.coordinate.as_ref() == Some(&coordinate)) {
        return;
    }
    with(|s| s.coordinate = Some(coordinate.clone()));
    if with(|s| s.provider.is_some()) {
        unload(h);
    }
    let hypixel = matches!(&coordinate, Coordinate::Multiplayer { address, .. } if address.contains("hypixel.net"));
    with(|s| s.provider = Some(if hypixel { Provider::Hypixel } else { Provider::Default }));
    storage::load_with_defaults(h, &coordinate);
}
pub fn left(h: &dyn ClientHost) {
    with(|s| s.coordinate = None);
    unload(h);
}
fn unload(h: &dyn ClientHost) {
    with(|s| {
        if s.provider.take() == Some(Provider::Hypixel) {
            s.on_smp = false;
        }
    });
    storage::unload(h);
}

pub fn current() -> Option<Provider> {
    with(|s| s.provider)
}

/// `Skyblock.isPlayerOn` and `getArea`.
fn on_skyblock(h: &dyn ClientHost) -> bool {
    crate::gps::scoreboard_title(h).is_some_and(|t| t.starts_with("SKYBLOCK"))
}
fn on_private_island(h: &dyn ClientHost) -> bool {
    crate::gps::player_list_entry(h, "Area: ").as_deref() == Some("Private Island")
}

/// `ProviderUtils.getPlayersCurrentKey`.
pub fn current_key(h: &dyn ClientHost) -> Option<String> {
    let provider = current()?;
    h.local_player()?;
    let dimension = || Some(h.dimension().to_owned());
    match provider {
        Provider::Default => dimension(),
        Provider::Hypixel if on_private_island(h) => Some(hypixel::PRIVATE_ISLAND.into()),
        Provider::Hypixel if with(|s| s.on_smp) => dimension(),
        Provider::Hypixel => None,
    }
}

/// `ServerProvider.getMemoryLocation`.
pub fn location(h: &dyn ClientHost, source: BlockSource) -> Option<Location> {
    match current()? {
        Provider::Default => default_location(h, source),
        Provider::Hypixel if on_private_island(h) => {
            Some(Location { key: hypixel::PRIVATE_ISLAND.into(), pos: source.pos, is_override: false })
        }
        Provider::Hypixel if with(|s| s.on_smp) => default_location(h, source),
        Provider::Hypixel => None,
    }
}

/// The two `DefaultProviderMemoryLocation` listeners.
fn default_location(h: &dyn ClientHost, source: BlockSource) -> Option<Location> {
    if block_id(h, source.state) == "minecraft:ender_chest" || with(|s| s.from_ender_command) {
        return Some(Location { key: ENDER_CHEST_KEY.into(), pos: [0; 3], is_override: true });
    }
    let key = current_key(h)?;
    // `ProviderUtils.defaultShouldRemember`.
    let remembered = storage::with_bank(|b| b.metadata.filtering.remembered_containers.test(h, source.state));
    if remembered != Some(true) {
        return None;
    }
    let pos = wii::server::connected(h, source.state, source.pos)[0];
    Some(Location { key, pos, is_override: false })
}

/// `onScreenOpen`: where the container just opened is kept, for the inventory button.
pub fn screen_open(h: &dyn ClientHost) -> Option<Location> {
    if current()? == Provider::Default && with(|s| s.from_ender_command) {
        return Some(Location { key: ENDER_CHEST_KEY.into(), pos: [0; 3], is_override: true });
    }
    location(h, last_block()?)
}

/// `ScreenCloseContextImpl`.
pub struct Closing {
    pub title: Text,
    /// Every slot that is not the player's.
    pub slots: Vec<Option<ItemStack>>,
}

fn translatable(t: &Text) -> bool {
    matches!(t.content, TextContent::Translatable { .. }) || t.children.iter().any(translatable)
}

/// `GetCustomName`'s one listener: a title without translated parts is a name someone gave.
pub fn custom_name(title: &Text) -> Option<Text> {
    (!translatable(title)).then(|| title.clone())
}

impl Closing {
    fn items(&self) -> Vec<ItemStack> {
        self.slots.iter().flatten().cloned().collect()
    }
    /// `getItemsWithEmpty`: up to the last slot that holds something.
    fn items_with_empty(&self) -> Vec<Option<ItemStack>> {
        let len = self.slots.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
        self.slots[..len].to_vec()
    }
    fn matching(&self, f: impl Fn(&ItemStack) -> bool) -> Vec<ItemStack> {
        self.slots.iter().flatten().filter(|s| f(s)).cloned().collect()
    }
}

fn full(items: Vec<ItemStack>) -> Vec<Option<ItemStack>> {
    items.into_iter().map(Some).collect()
}

/// `onScreenClose`.
pub fn screen_close(h: &dyn ClientHost, closing: &Closing) {
    match current() {
        Some(Provider::Default) => default_close(h, closing),
        Some(Provider::Hypixel) if on_skyblock(h) => skyblock_close(h, closing),
        Some(Provider::Hypixel) if with(|s| s.on_smp) => default_close(h, closing),
        _ => {}
    }
}

fn add(h: &dyn ClientHost, key: &str, pos: Pos, memory: Memory) {
    storage::with_bank(|b: &mut Bank| b.add(h, key, pos, memory));
}

fn default_close(h: &dyn ClientHost, closing: &Closing) {
    if storage::with_bank(|_| ()).is_none() {
        return;
    }
    let entities = ct().storage.entity_memories;
    let last = with(|s| s.last);
    if let (true, Last::Entity(e)) = (entities, last) {
        return entity_close(h, closing, e);
    }
    if entities && !matches!(last, Last::Block(_)) {
        let vehicle = h.local_player().and_then(|p| p.entity().vehicle(h)).filter(|v| is_container_entity(h, *v));
        if let Some((vehicle, at)) = vehicle.and_then(|v| Some((v, v.position(h)?))) {
            let id = vehicle.id() as i32;
            let uuid = vehicle.known_uuid(h).unwrap_or(0);
            return entity_close(h, closing, EntityInteraction { id, uuid, pos: at.map(|v| v.floor() as i32) });
        }
    }
    if let Some((key, pos, memory)) = default_memory(h, closing) {
        add(h, &key, pos, memory);
        clear();
    }
}

fn entity_close(h: &dyn ClientHost, closing: &Closing, e: EntityInteraction) {
    let Some(key) = current_key(h) else { return };
    let mut memory = Memory::new(full(closing.items()));
    memory.name = custom_name(&closing.title);
    memory.entity_id = Some(e.id);
    memory.entity_uuid = Some(e.uuid);
    add(h, &key, e.pos, memory);
    clear();
}

/// The `DefaultProviderScreenClose` listeners in their order: the ender chest, the Share Ender
/// Chest mod, then any other container.
fn default_memory(h: &dyn ClientHost, closing: &Closing) -> Option<(String, Pos, Memory)> {
    let source = last_block();
    let from_command = with(|s| std::mem::take(&mut s.from_ender_command));
    if from_command || source.is_some_and(|s| block_id(h, s.state) == "minecraft:ender_chest") {
        let mut memory = Memory::new(closing.items_with_empty());
        memory.container = Some("minecraft:ender_chest".into());
        return Some((ENDER_CHEST_KEY.into(), [0; 3], memory));
    }
    if matches!(&closing.title.content, TextContent::Literal(s) if s == "Shared Ender Chest") {
        return Some((SHARE_ENDER_CHEST.into(), [0; 3], Memory::new(full(closing.items()))));
    }
    let source = source?;
    let location = location(h, source).filter(|l| !l.is_override)?;
    let connected = wii::server::connected(h, source.state, source.pos);
    let mut memory = Memory::new(full(closing.items()));
    memory.name = custom_name(&closing.title);
    memory.container = Some(block_id(h, source.state));
    memory.other_positions = connected[1..].to_vec();
    Some((location.key, connected[0], memory))
}

/// `HypixelProvider.onScreenClose` on Skyblock.
fn skyblock_close(h: &dyn ClientHost, closing: &Closing) {
    if on_private_island(h) {
        if let Some(source) = last_block() {
            let block = block_id(h, source.state);
            if let (Some(at), "minecraft:chest" | "minecraft:trapped_chest") = (location(h, source), block.as_str()) {
                let connected = wii::server::connected(h, source.state, source.pos);
                let mut memory = Memory::new(full(closing.matching(|s| !crate::item::hover_name(h, s).trim().is_empty())));
                memory.container = Some(block);
                memory.other_positions = connected[1..].to_vec();
                return add(h, &at.key, connected[0], memory);
            }
        }
    }
    let title = crate::cx::string(&closing.title);
    let items = || closing.matching(|s| !hypixel::is_menu_button(h, s));
    let keep = |key: &str, pos: Pos, items: Vec<ItemStack>, container: &str| {
        let mut memory = Memory::new(full(items));
        memory.container = Some(container.into());
        add(h, key, pos, memory);
    };
    if let Some(page) = hypixel::ender_chest_page(&title).filter(|_| title.starts_with("Ender Chest")) {
        keep(hypixel::ENDER_CHEST, [page, 0, 0], items(), "minecraft:ender_chest");
    }
    if let Some(slot) = hypixel::backpack_slot(&title) {
        keep(hypixel::BACKPACKS, [slot, 0, 0], items(), "minecraft:shulker_box");
    }
    if title.contains("Sack") {
        if title.contains("Sack of Sacks") {
            return;
        }
        // `Block.byItem(Items.BUNDLE)` is air.
        keep(hypixel::SACKS, hypixel::sack_position(&title), hypixel::sack_items(h, closing.items()), "minecraft:air");
    }
    if let Some(page) = hypixel::personal_vault(&title) {
        keep(hypixel::VAULT, [page, 0, 0], items(), "minecraft:iron_door");
    }
}

/// `AfterPlayerPlaceBlock`: `DefaultProvider.onBlockPlaced`, the only one that handles it.
pub fn block_placed(h: &dyn ClientHost, source: BlockSource, stack: &ItemStack) {
    if current() != Some(Provider::Default) {
        return;
    }
    if storage::with_bank(|b| b.metadata.filtering.auto_add_placed_blocks.test(h, source.state)) != Some(true) {
        return;
    }
    let Some(at) = location(h, source).filter(|l| !l.is_override) else { return };
    let name = item::component(stack, "minecraft:custom_name").and_then(|t| h.text_from_nbt(t).ok()?);
    let items: Vec<_> = stack.contained_stacks(h);
    if items.is_empty() && name.is_none() {
        return;
    }
    let connected = wii::server::connected(h, source.state, source.pos);
    let mut memory = Memory::new(full(items));
    memory.name = name;
    memory.other_positions = connected[1..].to_vec();
    memory.container = Some(block_id(h, source.state));
    storage::with_bank(|b| {
        connected.iter().for_each(|p| b.remove(&at.key, *p));
        b.add(h, &at.key, connected[0], memory);
    });
}

/// `ClientSendMessageEvents.COMMAND`.
pub fn command_sent(command: &str) {
    if current() == Some(Provider::Default) {
        with(|s| s.from_ender_command = ["ec", "ender", "enderchest", "echest"].contains(&command));
    }
    clear();
}

/// `ClientReceiveMessageEvents.GAME`.
pub fn message_received(h: &dyn ClientHost, message: &Text) {
    if current() == Some(Provider::Hypixel) && hypixel::is_smp_join(h, message) {
        with(|s| s.on_smp = true);
    }
}

/// `onRespawn`.
pub fn respawned(h: &dyn ClientHost) {
    if current() == Some(Provider::Hypixel)
        && crate::gps::scoreboard_bottom(h).is_some_and(|line| line.contains("www.hypixel.net"))
    {
        with(|s| s.on_smp = false);
    }
}

/// `getMemoryKeyIcons`: key and item id, in the default order.
pub fn icons() -> Vec<(&'static str, &'static str)> {
    let mut out = Vec::new();
    if current() == Some(Provider::Hypixel) {
        out.extend(hypixel::ICONS);
    }
    out.extend([
        (ENDER_CHEST_KEY, "minecraft:ender_chest"),
        (SHARE_ENDER_CHEST, "minecraft:ender_eye"),
        (OVERWORLD, "minecraft:grass_block"),
        (THE_NETHER, "minecraft:netherrack"),
        (THE_END, "minecraft:end_stone"),
    ]);
    out
}

/// `addDebugInformation`.
pub fn debug_lines(h: &dyn ClientHost) -> Vec<String> {
    if current() != Some(Provider::Hypixel) {
        return Vec::new();
    }
    if on_skyblock(h) {
        let area = crate::gps::player_list_entry(h, "Area: ");
        return vec!["On Skyblock".into(), format!("Area: {}", area.as_deref().unwrap_or("<unknown>"))];
    }
    if with(|s| s.on_smp) { vec!["On SMP".into()] } else { Vec::new() }
}
