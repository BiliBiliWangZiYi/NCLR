//! `InventoryOverlayHandler` with `tweakInventoryPreview`: the looked-at container's contents. The
//! server's world holds them, so its tick reads what the client asks for.

use std::sync::{Mutex, MutexGuard};

use mod_api::{ClientHost, Host, HostBlockStates, CrosshairTarget, DrawContext, ItemStack, ServerHost, Tag, Text, TooltipElement};

use crate::tools::{field, number};
use crate::tooltip::{Kind, Panel};
use crate::{flags, servux};

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Block([i32; 3]),
    /// By its network id, which the server shares.
    Entity(u32),
}

/// One panel of slots (`renderInventoryBackground` and `renderInventoryStacks`).
#[derive(Clone)]
struct Grid {
    kind: Kind,
    per_row: i32,
    total: i32,
    slots: Vec<(i32, ItemStack)>,
    /// A crafter's switched-off slots.
    disabled: Vec<i32>,
    tint: u32,
    /// `InventoryProperties`' width and height.
    size: (i32, i32),
}

#[derive(Default, Clone)]
struct Found {
    look: Option<Look>,
    entity: bool,
    inventory: Option<Grid>,
    /// The column beside a horse, wolf and the like: each slot with its empty icon.
    armor: Vec<(Option<ItemStack>, &'static str)>,
    ender: Option<Vec<(i32, ItemStack)>>,
    /// A trader's wares and the profession's colour.
    trades: Option<(Vec<ItemStack>, u32)>,
    /// Head, chest, legs, feet, main hand, off hand of a living entity.
    equipment: Option<[Option<ItemStack>; 6]>,
}

static REQUEST: Mutex<Option<(String, Look, u128)>> = Mutex::new(None);
static FOUND: Mutex<Option<Found>> = Mutex::new(None);

fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The player whose ender chest a tooltip is showing, and what the server found in it.
static ENDER_ASK: Mutex<Option<u128>> = Mutex::new(None);
static ENDER: Mutex<Vec<(i32, ItemStack)>> = Mutex::new(Vec::new());

/// The player's own ender chest, for the tooltip of the item: asked for now, as last answered.
pub fn own_ender_chest(me: u128) -> Vec<(i32, ItemStack)> {
    *lock(&ENDER_ASK) = Some(me);
    lock(&ENDER).clone()
}

fn ender_chest(host: &dyn ServerHost, me: u128) -> Option<Vec<(i32, ItemStack)>> {
    let player = host.players().server_players().into_iter().find(|p| p.uuid() == me)?;
    Some(player.ender_chest(host)?.into_iter().map(|(i, s)| (i as i32, s)).collect())
}

/// The `Items` of a saved block entity, each at its slot.
fn items(host: &dyn Host, data: &[(String, Tag)]) -> Vec<(i32, ItemStack)> {
    let Some((_, Tag::List(list))) = data.iter().find(|(k, _)| k == "Items") else { return Vec::new() };
    list.iter()
        .filter_map(|entry| {
            let slot = field(entry, "Slot").and_then(number)? as i32;
            let Tag::Compound(item) = entry else { return None };
            Some((slot, ItemStack::from_nbt(host, item)?))
        })
        .collect()
}

/// The block's name and properties at `pos`.
fn block_at(host: &dyn Host, level: mod_api::LevelRef, pos: [i32; 3]) -> Option<(String, String)> {
    let state = level.block_state(host, pos)?;
    let full = host.block_state_string(state)?;
    let (name, properties) = full.split_once('[').map_or((full.as_str(), ""), |(n, p)| (n, p.trim_end_matches(']')));
    Some((name.strip_prefix("minecraft:").unwrap_or(name).to_string(), properties.to_string()))
}

fn property<'a>(properties: &'a str, key: &str) -> Option<&'a str> {
    properties.split(',').find_map(|p| p.split_once('=').filter(|(k, _)| *k == key).map(|(_, v)| v))
}

fn get<'a>(data: &'a [(String, Tag)], key: &str) -> Option<&'a Tag> {
    data.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn pairs(tag: &Tag) -> Vec<(String, Tag)> {
    let Tag::Compound(c) = tag else { return Vec::new() };
    c.iter().map(|(k, v)| (k.to_string_lossy(), v.clone())).collect()
}

fn stack(host: &dyn Host, tag: Option<&Tag>) -> Option<ItemStack> {
    let Some(Tag::Compound(item)) = tag else { return None };
    ItemStack::from_nbt(host, item)
}

fn block_data(host: &dyn Host, level: mod_api::LevelRef, pos: [i32; 3]) -> Option<Vec<(String, Tag)>> {
    let data = host.block_entity(level, pos).and_then(|be| be.data(host))?;
    Some(data.iter().map(|(k, v)| (k.to_string_lossy(), v.clone())).collect())
}

/// `getInventoryPropsTemp` and the panel each type is drawn on.
fn grid(kind: Kind, total: i32, slots: Vec<(i32, ItemStack)>) -> Grid {
    let per_row = match kind {
        Kind::Dispenser => 3,
        Kind::Hopper => 5,
        Kind::Villager => 2,
        _ => 9,
    };
    let size = match kind {
        Kind::Dispenser => (68, 68),
        Kind::Hopper => (105, 32),
        Kind::Furnace => (96, 68),
        Kind::Brewing => (109, 72),
        Kind::Villager => (50, 86),
        _ => (per_row.min(total) * 18 + 14, (total + per_row - 1) / per_row * 18 + 14),
    };
    Grid { kind, per_row, total, slots, disabled: Vec::new(), tint: 0xFFFF_FFFF, size }
}

/// A generic panel with its own slots a row (single items, bookshelves, shelves, horses).
fn rows(per_row: i32, total: i32, size: (i32, i32), slots: Vec<(i32, ItemStack)>) -> Grid {
    Grid { kind: Kind::Generic, per_row, total, slots, disabled: Vec::new(), tint: 0xFFFF_FFFF, size }
}

/// `own`: the slots of the own ender chest; `block_data`: what is known of a block entity.
fn look_up(
    host: &dyn Host,
    level: mod_api::LevelRef,
    pos: [i32; 3],
    own: &dyn Fn() -> Option<Vec<(i32, ItemStack)>>,
    block_data: &dyn Fn([i32; 3]) -> Option<Vec<(String, Tag)>>,
) -> Option<Found> {
    let (name, properties) = block_at(host, level, pos)?;
    let mut found = Found::default();
    if name == "ender_chest" {
        let slots = own()?;
        found.inventory = Some(grid(Kind::Generic, 27, slots));
        return Some(found);
    }
    let data = block_data(pos)?;
    let single = |key: &str| {
        let slots = stack(host, get(&data, key)).map(|s| (0, s)).into_iter().collect();
        rows(1, 1, (32, 32), slots)
    };
    let kind = match name.as_str() {
        "chest" | "trapped_chest" | "barrel" => Some((Kind::Fixed27, 27)),
        _ if name.ends_with("_chest") => Some((Kind::Fixed27, 27)),
        _ if name.ends_with("shulker_box") => Some((Kind::Fixed27, 27)),
        "hopper" => Some((Kind::Hopper, 5)),
        "dispenser" | "dropper" | "crafter" => Some((Kind::Dispenser, 9)),
        "furnace" | "blast_furnace" | "smoker" => Some((Kind::Furnace, 3)),
        "brewing_stand" => Some((Kind::Brewing, 5)),
        _ => None,
    };
    let mut inventory = match (kind, name.as_str()) {
        (Some((kind, total)), _) => grid(kind, total, items(host, &data)),
        (None, "jukebox") => single("RecordItem"),
        (None, "lectern") => single("Book"),
        (None, "decorated_pot") => single("item"),
        (None, "chiseled_bookshelf") => rows(3, 6, (68, 50), items(host, &data)),
        (None, _) if name.ends_with("_shelf") => rows(3, 3, (68, 50), items(host, &data)),
        // Any other block entity: its items, or the one empty slot MaLiLib stands in with.
        (None, _) => {
            let slots = items(host, &data);
            let total = slots.iter().map(|(i, _)| i + 1).max().unwrap_or(1).max(1);
            rows(9, total, (9.min(total) * 18 + 14, (total + 8) / 9 * 18 + 14), slots)
        }
    };
    // A double chest: the right half's slots come first.
    if let (Some(half @ ("left" | "right")), Some(facing)) = (property(&properties, "type"), property(&properties, "facing")) {
        let ahead: [i32; 2] = match facing {
            "north" => [0, -1],
            "south" => [0, 1],
            "west" => [-1, 0],
            _ => [1, 0],
        };
        // `getConnectedDirection`: clockwise of the facing from the left half.
        let side = if half == "left" { [-ahead[1], ahead[0]] } else { [ahead[1], -ahead[0]] };
        let other = [pos[0] + side[0], pos[1], pos[2] + side[1]];
        let theirs = block_data(other).map_or_else(Vec::new, |d| items(host, &d));
        let (mut first, second) = if half == "right" {
            (std::mem::take(&mut inventory.slots), theirs)
        } else {
            (theirs, std::mem::take(&mut inventory.slots))
        };
        first.extend(second.into_iter().map(|(slot, s)| (slot + 27, s)));
        inventory = grid(Kind::Fixed54, 54, first);
    }
    if name.ends_with("shulker_box") && flags::bool("shulkerDisplayBgColor") {
        inventory.tint = 0xFF00_0000 | crate::tooltip::dye(&name);
    }
    if name == "crafter"
        && let Some(Tag::IntArray(off)) = get(&data, "disabled_slots")
    {
        inventory.disabled = off.clone();
    }
    found.inventory = Some(inventory);
    Some(found)
}

/// `getVillagerProfessionColor`.
fn profession_color(profession: &str) -> u32 {
    match profession.strip_prefix("minecraft:").unwrap_or(profession) {
        "none" => 0xFF5F_44B6,
        "armorer" => 0xFF85_8078,
        "butcher" => 0xFFCE_6D9F,
        "cartographer" => 0xFF97_CAF6,
        "cleric" => 0xFF6A_2868,
        "farmer" => 0xFFDB_C549,
        "fisherman" => 0xFF6B_9F93,
        "fletcher" => 0xFF9A_5030,
        "leatherworker" => 0xFF85_5636,
        "librarian" => 0xFF9A_2323,
        "mason" => 0xFF36_3230,
        "nitwit" => 0xFF5D_744F,
        "shepherd" => 0xFFF4_F4E1,
        "toolsmith" => 0xFF61_5026,
        "weaponsmith" => 0xFF19_1919,
        _ => 0xFF4E_B349,
    }
}

type Data = Vec<(String, Tag)>;
fn data_of(nbt: &mod_api::Compound) -> Data {
    nbt.iter().map(|(k, v)| (k.to_string_lossy(), v.clone())).collect()
}

fn look_at(host: &mut dyn ServerHost, id: u32) -> Option<Found> {
    let entity = host.entity(id)?;
    let kind = entity.kind(host)?.id(host).to_string();
    let data = data_of(&entity.nbt(host)?);
    let worn = get(&data, "equipment").map(pairs).unwrap_or_default();
    entity_found(&*host, &kind, data, &worn)
}

/// `getTargetInventoryFromEntity` and what `InventoryOverlayScreen` shows of it. `worn`: the entity's equipment.
fn entity_found(host: &dyn Host, kind: &str, data: Data, worn: &[(String, Tag)]) -> Option<Found> {
    let kind = kind.strip_prefix("minecraft:").unwrap_or(kind);
    let mut found = Found { entity: true, ..Found::default() };
    let wear = |host: &dyn Host, slot: &str| stack(host, get(worn, slot));
    let living = kind == "player" || get(&data, "Health").is_some() && kind != "item";
    if living {
        found.equipment = Some(["head", "chest", "legs", "feet", "mainhand", "offhand"].map(|slot| wear(host, slot)));
    }
    // A list of item compounds without slot numbers.
    let listed = |host: &dyn Host, key: &str| -> Vec<(i32, ItemStack)> {
        let Some(Tag::List(list)) = get(&data, key) else { return Vec::new() };
        list.iter().filter_map(|e| stack(host, Some(e))).enumerate().map(|(i, s)| (i as i32, s)).collect()
    };
    let horse = matches!(kind, "horse" | "donkey" | "mule" | "skeleton_horse" | "zombie_horse" | "camel" | "camel_husk" | "llama" | "trader_llama");
    if kind.ends_with("minecart") || kind.ends_with("_boat") || kind.ends_with("_raft") {
        let slots = items(host, &data);
        if !slots.is_empty() {
            found.inventory = Some(match kind {
                "hopper_minecart" => grid(Kind::Hopper, 5, slots),
                _ => grid(Kind::Fixed27, 27, slots),
            });
        }
    } else if matches!(kind, "villager" | "piglin" | "wandering_trader") {
        let slots = listed(host, "Inventory");
        let offers = get(&data, "Offers").map(pairs).unwrap_or_default();
        let wares: Vec<ItemStack> = match get(&offers, "Recipes") {
            Some(Tag::List(list)) => list.iter().filter_map(|o| stack(host, get(&pairs(o), "sell"))).collect(),
            _ => Vec::new(),
        };
        if slots.is_empty() && wares.is_empty() {
            return None;
        }
        found.inventory = Some(match kind {
            "wandering_trader" => grid(Kind::Generic, 8, slots),
            _ => grid(Kind::Villager, 8, slots),
        });
        if !wares.is_empty() {
            let color = match get(&data, "VillagerData").map(pairs).as_deref().and_then(|d| get(d, "profession")) {
                Some(Tag::String(p)) if flags::bool("inventoryPreviewVillagerBGColor") => profession_color(&p.to_string_lossy()),
                _ => 0xFFFF_FFFF,
            };
            found.trades = Some((wares, color));
        }
    } else if horse {
        let slots = items(host, &data);
        let saddle = wear(host, "saddle");
        if slots.is_empty() && saddle.is_none() {
            return None;
        }
        let llama = kind.ends_with("llama");
        let icon = if llama { "container/slot/llama_armor" } else { "container/slot/horse_armor" };
        found.armor = vec![(wear(host, "body"), icon), (saddle, "container/slot/saddle")];
        let chested = matches!(get(&data, "ChestedHorse"), Some(Tag::Byte(b)) if *b != 0);
        let total = match (chested, get(&data, "Strength").and_then(number)) {
            (false, _) => 0,
            (true, Some(strength)) if llama => strength as i32 * 3,
            (true, _) => 15,
        };
        let per_row = (total / 3).max(1);
        found.inventory = Some(rows(per_row, total, (total * 18 / 3 + 14, 68), slots));
    } else if kind.ends_with("nautilus") {
        found.armor = vec![(wear(host, "body"), "container/slot/nautilus_armor_inventory"), (wear(host, "saddle"), "container/slot/saddle")];
    } else if matches!(kind, "wolf" | "happy_ghast" | "sulfur_cube") {
        found.armor = vec![(wear(host, "body"), "container/slot/horse_armor")];
    } else if kind == "copper_golem" {
        found.armor = vec![(wear(host, "saddle"), "container/slot/saddle")];
    } else if kind == "player" {
        let slots: Vec<(i32, ItemStack)> = items(host, &pairs_of("Items", get(&data, "Inventory")));
        let slots: Vec<_> = slots.into_iter().filter(|(i, _)| *i < 36).collect();
        found.inventory = Some(grid(Kind::Generic, 36, slots));
        found.ender = Some(items(host, &pairs_of("Items", get(&data, "EnderItems"))));
    } else if !living {
        return None;
    }
    Some(found)
}

/// `list` under the name `items` reads.
fn pairs_of(key: &str, list: Option<&Tag>) -> Vec<(String, Tag)> {
    list.map(|l| (key.to_string(), l.clone())).into_iter().collect()
}

pub fn server_tick(host: &mut dyn ServerHost) {
    let asked = lock(&ENDER_ASK).take();
    if let Some(slots) = asked.and_then(|me| ender_chest(host, me)) {
        *lock(&ENDER) = slots;
    }
    let request = lock(&REQUEST).clone();
    let found = request.and_then(|(dim, look, me)| {
        let found = match look {
            Look::Block(pos) => {
                let host: &dyn ServerHost = host;
                host.level(&dim).and_then(|level| look_up(host, level, pos, &|| ender_chest(host, me), &|p| block_data(host, level, p)))
            }
            Look::Entity(id) => look_at(host, id),
        };
        found.map(|mut f| {
            f.look = Some(look);
            f
        })
    });
    let mut last = lock(&FOUND);
    // An entity that has nothing left to show keeps its last view while it is looked at.
    if found.is_some() || last.as_ref().is_none_or(|l| Some(l.look) != lock(&REQUEST).as_ref().map(|r| Some(r.1))) {
        *last = found;
    }
}

fn draw_grid(draw: &mut dyn DrawContext, grid: &Grid, x: i32, y: i32) {
    let mut panel = Panel { draw, color: grid.tint, texture: "generic_54" };
    panel.background(grid.kind, x, y, grid.per_row, grid.total);
    for (slot, stack) in &grid.slots {
        let slot = *slot;
        if !(0..grid.total).contains(&slot) {
            continue;
        }
        let at = match grid.kind {
            Kind::Furnace => [(8, 8), (8, 44), (68, 26)][slot as usize],
            Kind::Brewing => [(47, 42), (70, 49), (93, 42), (70, 8), (8, 8)][slot as usize],
            _ => (8 + slot % grid.per_row * 18, 8 + slot / grid.per_row * 18),
        };
        panel.stack(stack, x + at.0, y + at.1);
    }
    for slot in &grid.disabled {
        let at = [(x + 7 + slot % 3 * 18) as f32, (y + 7 + slot / 3 * 18) as f32, 18.0, 18.0];
        panel.draw.sprite("container/crafter/disabled_slot", [0.0, 0.0, 18.0, 18.0], at, None);
    }
}

fn icon(draw: &mut dyn DrawContext, name: &str, x: i32, y: i32) {
    draw.sprite(name, [0.0, 0.0, 16.0, 16.0], [x as f32, y as f32, 16.0, 16.0], None);
}

/// `renderEquipmentOverlayBackground` and `renderEquipmentStacks`.
fn draw_equipment(draw: &mut dyn DrawContext, worn: &[Option<ItemStack>; 6], x: i32, y: i32) {
    let mut panel = Panel { draw, color: 0xFFFF_FFFF, texture: "dispenser" };
    panel.part(x, y, 0, 0, 50, 83);
    panel.part(x + 50, y, 173, 0, 3, 83);
    panel.part(x, y + 83, 0, 163, 50, 3);
    panel.part(x + 50, y + 83, 173, 163, 3, 3);
    const ICONS: [&str; 6] = ["helmet", "chestplate", "leggings", "boots", "sword", "shield"];
    for (i, (worn, name)) in worn.iter().zip(ICONS).enumerate() {
        let (sx, sy) = if i < 4 { (x + 7, y + 7 + i as i32 * 18) } else { (x + 28, y + 7 + (i as i32 - 2) * 18) };
        panel.part(sx, sy, 61, 16, 18, 18);
        match worn {
            Some(stack) => panel.stack(stack, sx + 1, sy + 1),
            None => icon(&mut *panel.draw, &format!("container/slot/{name}"), sx + 1, sy + 1),
        }
    }
}

/// While the key is held: asks for what is under the crosshair.
pub fn tick(host: &mut dyn ClientHost, held: bool) {
    let mut aimed = None;
    let target = held.then(|| host.crosshair_target()).flatten().and_then(|t| match t {
        CrosshairTarget::Block { pos, .. } => Some(Look::Block([pos.x, pos.y, pos.z])),
        CrosshairTarget::Entity { entity, .. } => {
            aimed = Some(entity);
            Some(Look::Entity(entity.id()))
        }
        _ => None,
    });
    let me = host.local_player().map(|p| p.uuid());
    if !integrated(host) {
        let found = target.and_then(|look| {
            let mut f = match look {
                Look::Block(pos) => remote_block(host, pos),
                Look::Entity(id) => remote_entity(host, id),
            }?;
            f.look = target;
            Some(f)
        });
        *lock(&CLIENT) = match target {
            Some(Look::Entity(id)) => Client { id: Some(id), entity: aimed, data: lock(&CLIENT).data.take().filter(|d| d.0 == id) },
            _ => Client::default(),
        };
        if target.is_some() {
            let mut last = lock(&FOUND);
            if found.is_some() || last.as_ref().is_none_or(|l| l.look != target) {
                *last = found;
            }
        } else if !held {
            *lock(&FOUND) = None;
        }
    }
    *lock(&REQUEST) = target.zip(me).map(|(look, me)| (host.dimension().to_string(), look, me));
}

pub fn integrated(host: &dyn ClientHost) -> bool {
    host.client_session().client_server().is_some_and(|s| s.integrated_local)
}

/// The entity looked at on a server, and what the client itself has of it, read again each tick (`mixin/remote_entity.rs`).
#[derive(Default)]
struct Client {
    id: Option<u32>,
    entity: Option<mod_api::EntityRef>,
    data: Option<(u32, mod_api::Compound)>,
}
static CLIENT: Mutex<Client> = Mutex::new(Client { id: None, entity: None, data: None });
pub fn client_entity() -> Option<mod_api::EntityRef> {
    lock(&CLIENT).entity
}
pub fn client_entity_data(entity: mod_api::EntityRef, nbt: mod_api::Compound) {
    lock(&CLIENT).data = Some((entity.id(), nbt));
}

/// `requestEntity`, then the same as for an own world. What is worn is the client's own entity's.
fn remote_entity(host: &dyn ClientHost, id: u32) -> Option<Found> {
    let own = lock(&CLIENT).data.clone().filter(|d| d.0 == id).map(|d| d.1);
    let known = {
        let (key, now) = (servux::Key::Entity(id as i32), servux::now());
        let mut sync = servux::sync();
        let known = sync.get(key, now);
        if let (None, Some(own)) = (&known, &own) {
            sync.keep(key, own.clone(), now);
        }
        known.or_else(|| own.clone())?
    };
    let kind = host.crosshair_target().and_then(|t| match t {
        CrosshairTarget::Entity { entity, .. } => Some(entity.kind(host)?.id(host).to_string()),
        _ => None,
    })?;
    let worn = own.map(|o| data_of(&o)).and_then(|o| get(&o, "equipment").map(pairs)).unwrap_or_default();
    entity_found(host, &kind, data_of(&known), &worn)
}

/// The preview on a server: the client's own block entity, and what the server said of it.
fn remote_block(host: &dyn ClientHost, pos: [i32; 3]) -> Option<Found> {
    let level = host.client_session().client_level()?;
    if host.block_entity(level, pos).is_some() {
        crate::link::look_at_block(pos);
    }
    let known = |p: [i32; 3]| {
        // `instanceof EntityBlock`
        if host.block_states().has_block_entity(level.block_state(host, p)?) != Some(true) {
            return None;
        }
        let (key, now) = (servux::Key::Block(p), servux::now());
        if let Some(c) = servux::sync().get(key, now) {
            return Some(data_of(&c));
        }
        let own = host.block_entity(level, p).and_then(|be| be.data(host))?;
        let data = data_of(&own);
        servux::sync().keep(key, own, now);
        Some(data)
    };
    look_up(host, level, pos, &|| Some(remote_ender_chest(host).unwrap_or_default()), &known)
}

/// The own ender chest on a server, as far as the server told it.
pub fn remote_ender_chest(host: &dyn ClientHost) -> Option<Vec<(i32, ItemStack)>> {
    let me = host.local_player()?.entity().id() as i32;
    let own = servux::sync().get(servux::Key::Entity(me), servux::now())?;
    Some(items(host, &pairs_of("Items", get(&data_of(&own), "EnderItems"))))
}

/// Draws what came back for it.
pub fn draw(draw: &mut dyn DrawContext, held: bool) {
    if let Some(found) = current(held) {
        draw_found(draw, &found);
    }
}

/// What the preview shows now.
fn current(held: bool) -> Option<Found> {
    let target = lock(&REQUEST).as_ref().map(|r| r.1).filter(|_| held);
    lock(&FOUND).as_ref().filter(|f| f.look.is_some() && f.look == target).cloned()
}

/// `inventoryPreviewToggleScreen`: the preview kept on a screen, where stacks show their tooltips.
pub struct Peek(Found);

impl Peek {
    pub fn take() -> Option<Self> {
        current(true).map(Self)
    }

    pub fn render(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
        crate::tooltip::record_stacks();
        draw_found(draw, &self.0);
        let hovered = crate::tooltip::recorded_stacks().into_iter().find(|(x, y, _)| {
            let (dx, dy) = (mouse[0] - *x as f32, mouse[1] - *y as f32);
            (-1.0..17.0).contains(&dx) && (-1.0..17.0).contains(&dy)
        });
        let Some(elements) = hovered.and_then(|(.., stack)| mod_api::ItemResource::of(&stack).tooltip(host, false, false)) else { return };
        let lines: Vec<Text> = elements
            .into_iter()
            .filter_map(|element| match element {
                TooltipElement::Text(text, _) => Some(text),
                TooltipElement::Image(_) => None,
            })
            .collect();
        let _ = draw.gui_tooltip(&lines, mouse);
    }
}

fn draw_found(draw: &mut dyn DrawContext, found: &Found) {
    let [sw, sh] = draw.size();
    let (xc, yc) = (sw as i32 / 2, sh as i32 / 2);
    let size = found.inventory.as_ref().map_or((0, 68), |g| g.size);
    let (mut x, mut y) = (xc - 26, yc - 92);
    let (mut inv_x, mut inv_y) = (xc - size.0 / 2, yc - size.1 - 6);
    let lines = found.inventory.as_ref().map_or(0, |g| (g.total + g.per_row - 1) / g.per_row);
    if lines > 6 {
        inv_y -= (lines - 6) * 18;
        y -= (lines - 6) * 18;
    }
    if found.entity {
        (x, inv_x) = (xc - 55, xc + 2);
        inv_y = inv_y.min(yc - 92);
    }
    if !found.armor.is_empty() {
        let count = found.armor.len() as i32;
        let mut panel = Panel { draw: &mut *draw, color: 0xFFFF_FFFF, texture: "generic_54" };
        panel.background(Kind::Generic, inv_x, inv_y, 1, count);
        for (i, (worn, empty)) in found.armor.iter().enumerate() {
            let (sx, sy) = (inv_x + 8, inv_y + 8 + i as i32 * 18);
            match worn {
                Some(stack) => panel.stack(stack, sx, sy),
                None => icon(&mut *panel.draw, empty, sx, sy),
            }
        }
        inv_x += 36;
    }
    if let Some(grid) = found.inventory.as_ref().filter(|g| g.total > 0) {
        draw_grid(&mut *draw, grid, inv_x, inv_y);
    }
    if let Some(ender) = &found.ender {
        let grid = Grid { slots: ender.clone(), ..grid(Kind::Generic, 27, Vec::new()) };
        draw_grid(&mut *draw, &grid, inv_x, yc + 6);
    }
    if let Some((wares, color)) = &found.trades {
        let count = if wares.len() > 9 { 18 } else { 9 };
        let left = xc - 55 - size.0 / 2;
        let slots = wares.iter().enumerate().map(|(i, s)| (i as i32, s.clone())).collect();
        let grid = Grid { tint: *color, ..grid(Kind::Generic, count, slots) };
        draw_grid(&mut *draw, &grid, left - 8, yc + 6);
    }
    if let Some(worn) = &found.equipment {
        draw_equipment(draw, worn, x, y);
    }
}
