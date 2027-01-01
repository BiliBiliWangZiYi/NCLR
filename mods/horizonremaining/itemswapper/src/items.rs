//! `ClientProviderManager`, `ItemManager`, `util/ItemUtil` and the name providers.

use crate::creative;
use std::sync::{Mutex, PoisonError};

use mod_api::{
    ClientHost, ComponentId, Host, Identifier, ItemKey, ItemResource, ItemStack, MenuClick, SwapWith, Tag, Text,
    TooltipElement,
};

use crate::groups::{Entry, Manager};
use crate::net::{self, RemoteItem, Writer};
use crate::config;

/// An item by id; `None` is air, or an item the game does not know.
pub fn key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    if id == crate::groups::AIR {
        return None;
    }
    host.item_key(&Identifier::parse_namespaced(id)?)
}

/// `Item.toString()`.
pub fn id_of(host: &dyn Host, item: Option<ItemKey>) -> String {
    item.map_or_else(|| crate::groups::AIR.to_owned(), |k| k.id(host))
}

pub fn item_of(stack: &Option<ItemStack>) -> Option<ItemKey> {
    stack.as_ref().map(ItemStack::item)
}

/// `ItemStack.isSameItemSameComponents`, two empty stacks included.
pub fn same(a: &Option<ItemStack>, b: &Option<ItemStack>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.same_item(b) && a.same_components(b),
        _ => false,
    }
}

/// `getDefaultInstance`.
pub fn default_stack(host: &dyn Host, id: &str) -> Option<ItemStack> {
    key(host, id).map(ItemStack::of)
}

pub fn selected(host: &dyn ClientHost) -> usize {
    host.local_selected_slot().map_or(0, usize::from)
}

/// The 36 main inventory slots.
pub fn inventory(host: &dyn ClientHost) -> Vec<Option<ItemStack>> {
    let mut items = host.local_inventory().unwrap_or_default();
    items.resize(36, None);
    items
}

pub fn main_hand(host: &dyn ClientHost) -> Option<ItemStack> {
    inventory(host).swap_remove(selected(host))
}

pub fn is_creative(host: &dyn ClientHost) -> bool {
    host.local_player().is_some_and(|p| p.is_creative(host) == Some(true))
}

/// `AvailableSlot`: `inventory` -1 is the player's own.
#[derive(Clone, Debug)]
pub struct Avail {
    pub inventory: i32,
    pub slot: usize,
    pub stack: Option<ItemStack>,
    pub amount: u32,
    pub remote: Option<RemoteItem>,
}

impl Avail {
    /// `AvailableSlot.equals`: the place, not what is in it.
    pub fn same_slot(&self, other: &Self) -> bool {
        self.inventory == other.inventory && self.slot == other.slot
    }

    pub fn local(slot: usize, stack: Option<ItemStack>) -> Self {
        let amount = stack.as_ref().map_or(0, ItemStack::count);
        Self { inventory: -1, slot, stack, amount, remote: None }
    }
}

/// `addUnstackableItems`: equal stacks are one entry with the counts added.
fn add(found: &mut Vec<Avail>, new: Avail) {
    if let Some(have) = found.iter_mut().find(|a| same(&a.stack, &new.stack)) {
        have.amount += new.stack.as_ref().map_or(0, ItemStack::count);
    } else {
        found.push(new);
    }
}

/// `findSlotsMatchingItem(item, false, ignoreHotbar)`.
pub fn find(host: &dyn ClientHost, remote: &[RemoteItem], item: Option<ItemKey>, ignore_hotbar: bool) -> Vec<Avail> {
    let mut found = Vec::new();
    for (i, stack) in inventory(host).into_iter().enumerate() {
        if (!ignore_hotbar || i >= 9) && item_of(&stack) == item {
            add(&mut found, Avail::local(i, stack));
        }
    }
    for r in remote {
        if item_of(&r.stack) == item {
            let amount = r.count.max(0) as u32;
            let slot = usize::try_from(r.slot).unwrap_or(0);
            add(&mut found, Avail { inventory: -2, slot, stack: r.stack.clone(), amount, remote: Some(r.clone()) });
        }
    }
    found
}

/// `findSlotsMatchingItem(item, limit = true)`: the first place alone.
pub fn first(host: &dyn ClientHost, remote: &[RemoteItem], item: &str) -> Option<Avail> {
    let item = key(host, item);
    let local = inventory(host).into_iter().enumerate().find(|(_, stack)| item_of(stack) == item);
    if let Some((i, stack)) = local {
        return Some(Avail::local(i, stack));
    }
    let r = remote.iter().find(|r| item_of(&r.stack) == item)?;
    let amount = r.count.max(0) as u32;
    let slot = usize::try_from(r.slot).unwrap_or(0);
    Some(Avail { inventory: -2, slot, stack: r.stack.clone(), amount, remote: Some(r.clone()) })
}

/// What waits for the overlay to close, in the order it was asked.
enum Pending {
    Swap(usize),
    Give(ItemStack),
}

static PENDING: Mutex<Vec<Pending>> = Mutex::new(Vec::new());

fn pending() -> std::sync::MutexGuard<'static, Vec<Pending>> {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `ItemUtil.swapWithSlot`: a SWAP click in the inventory menu, `slot` in the main inventory.
/// The game takes inventory clicks from the world only, so a swap asked while the overlay is up
/// is held until it closes.
pub fn swap_with(host: &mut dyn ClientHost, slot: usize) {
    if !pending().is_empty() || !click_swap(host, slot) {
        pending().push(Pending::Swap(slot));
    }
}

/// Runs what was held, once the overlay has closed.
pub fn send_pending(host: &mut dyn ClientHost) {
    if host.mod_screen().is_some() {
        return;
    }
    let held = std::mem::take(&mut *pending());
    for action in held {
        match action {
            Pending::Swap(slot) => {
                if !click_swap(host, slot) {
                    log::debug!("the swap with slot {slot} was refused");
                }
            }
            Pending::Give(stack) => creative::overwrite(host, stack),
        }
    }
}

fn click_swap(host: &mut dyn ClientHost, slot: usize) -> bool {
    let hud_slot = if slot < 9 { 36 + slot } else { slot };
    let with = SwapWith::Hotbar(selected(host) as u8);
    let Some(menu) = host.local_player().and_then(|p| p.container_menu(host)) else { return false };
    menu.click(host, &[MenuClick::Swap { slot: hud_slot, with }])
}

/// `handleCreativeModeItemAdd` into the selected slot, with the client's copy set too.
pub fn creative_set(host: &mut dyn ClientHost, stack: ItemStack) {
    // Behind a held swap, so that what was in hand is put away first.
    if pending().is_empty() {
        creative::overwrite(host, stack);
    } else {
        pending().push(Pending::Give(stack));
    }
}

/// `createEmptySlotPayload`: the slot to store away and the items that go with it.
pub fn empty_slot(host: &dyn ClientHost, groups: &Manager, slot: usize, w: Writer) -> Writer {
    let mut items: Vec<String> = Vec::new();
    if let Some(stack) = inventory(host).get(slot).cloned().flatten() {
        let id = id_of(host, Some(stack.item()));
        let pages = groups.item_pages(&id);
        let all = config::general().sort_with_all_palettes;
        for page in pages.iter().take(if all { pages.len() } else { 1 }) {
            let new: Vec<String> =
                groups.groups[*page].items.iter().map(|e| e.item.clone()).filter(|i| !items.contains(i)).collect();
            items.extend(new);
        }
    }
    net::listing(w.int(slot as i32), &items)
}

pub fn send_empty_slot(host: &dyn ClientHost, groups: &Manager, slot: usize) {
    net::send(host, net::EMPTY_SLOT, empty_slot(host, groups, slot, Writer::default()));
}

/// `grabLocalItem(slot)`. Only the player's own slots can be swapped here.
pub fn grab_slot(host: &mut dyn ClientHost, found: &Avail) -> bool {
    if found.inventory != -1 {
        return false;
    }
    swap_with(host, found.slot);
    true
}

/// `grabLocalItem(item, ignoreHotbar)`: from the inventory, else the server is asked.
pub fn grab(
    host: &mut dyn ClientHost,
    groups: &Manager,
    remote: &[RemoteItem],
    item: &str,
    ignore_hotbar: bool,
) -> bool {
    let item_key = key(host, item);
    if let Some(found) = find(host, remote, item_key, ignore_hotbar).iter().find(|a| a.inventory == -1) {
        return grab_slot(host, found);
    }
    let w = empty_slot(host, groups, selected(host), Writer::default().utf(item));
    net::send(host, net::REQUEST_ANY_ITEM, w);
    false
}

/// `processRestock`.
pub fn restock(host: &dyn ClientHost) {
    for (i, stack) in inventory(host).iter().enumerate() {
        // An empty slot has max stack size 64 and count 0, so the Java asks for it as well.
        let full = stack.as_ref().is_some_and(|s| {
            ItemResource::of(s)
                .value(host, &component("minecraft:max_stack_size"))
                .and_then(|t| tag_int(&t))
                .is_some_and(|max| s.count() as i64 >= max)
        });
        if !full {
            net::send(host, net::REFILL, Writer::default().int(i as i32));
        }
    }
}

fn component(id: &str) -> ComponentId {
    ComponentId::new(id).expect("a fixed component id")
}

fn tag_int(tag: &Tag) -> Option<i64> {
    match tag {
        Tag::Int(v) => Some(i64::from(*v)),
        Tag::Byte(v) => Some(i64::from(*v)),
        Tag::Short(v) => Some(i64::from(*v)),
        Tag::Long(v) => Some(*v),
        _ => None,
    }
}

fn tag_string(tag: &Tag) -> Option<String> {
    match tag {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

fn hover_name(host: &dyn ClientHost, stack: &Option<ItemStack>) -> Text {
    match stack {
        Some(s) => host.hover_name_text(s).unwrap_or_else(|_| Text::literal("")),
        None => Text::translate("block.minecraft.air", Vec::new()),
    }
}

fn translation_key(text: &Text) -> Option<&str> {
    match &text.content {
        mod_api::text::TextContent::Translatable { key, .. } => Some(key),
        _ => None,
    }
}

/// `PotionNameProvider`: the effects as the tooltip words them, joined with commas. The tooltip
/// builds each line as the provider does (name, potency, duration).
fn potion_name(host: &dyn ClientHost, stack: &ItemStack) -> Option<Text> {
    let lines = ItemResource::of(stack).tooltip(host, false, false)?;
    let mut out: Option<Text> = None;
    for line in lines.iter().skip(1) {
        let TooltipElement::Text(text, _) = line else { break };
        let effect = translation_key(text).is_some_and(|k| {
            k != "effect.none" && (k.starts_with("effect.") || k.starts_with("potion.with"))
        });
        if !effect {
            break;
        }
        let mut text = text.clone();
        text.style.color = None;
        out = Some(match out {
            None => Text::literal("").append(text),
            Some(all) => all.append(Text::literal(", ")).append(text),
        });
    }
    out
}

/// `ItemManager.getDisplayname(ItemStack)`.
pub fn display_name(host: &dyn ClientHost, stack: &Option<ItemStack>) -> Text {
    let Some(s) = stack else { return hover_name(host, stack) };
    if s.display_name(host).is_some() {
        return hover_name(host, stack);
    }
    let resource = ItemResource::of(s);
    let id = id_of(host, Some(s.item()));
    if matches!(
        id.as_str(),
        "minecraft:potion" | "minecraft:splash_potion" | "minecraft:lingering_potion" | "minecraft:tipped_arrow"
    ) && let Some(name) = potion_name(host, s)
    {
        return name;
    }
    // `InstrumentItemNameProvider`.
    if let Some(instrument) =
        resource.value(host, &component("minecraft:instrument")).and_then(|t| tag_string(&t))
        && let Some((namespace, path)) = instrument.split_once(':')
    {
        return Text::translate(format!("instrument.{namespace}.{}", path.replace('/', ".")), Vec::new());
    }
    // `RecordNameProvider`: the song's description, grey.
    if resource.value(host, &component("minecraft:jukebox_playable")).is_some()
        && let Some(song) = host.jukebox_song(s)
    {
        let mut text = Text::translate(
            format!("jukebox_song.{}.{}", song.id.namespace(), song.id.path().replace('/', ".")),
            Vec::new(),
        );
        text.style.color = Some("gray".to_owned());
        return text;
    }
    hover_name(host, stack)
}

/// `getDisplayname(ItemEntry)`.
pub fn entry_name(host: &dyn ClientHost, entry: &Entry) -> Text {
    match &entry.name {
        Some(key) => Text::translate(key.clone(), Vec::new()),
        None => display_name(host, &default_stack(host, &entry.item)),
    }
}
