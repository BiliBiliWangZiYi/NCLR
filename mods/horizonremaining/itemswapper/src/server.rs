//! `ItemSwapperSharedServer`, `server/manger/*` and `server/provider/*`. Runs for singleplayer's
//! own server as well as a dedicated one. Every player's session has the Java's defaults
//! (shulker support and keep-last-item on), so it holds no state of its own.

use mod_api::{
    ComponentId, Compound, Host, ItemKey, ItemResource, ItemStack, PayloadBytes, PayloadId, PlayerRef, ServerHost,
    Tag,
};

use crate::config;
use crate::net::{self, Reader, RemoteItem, Writer};

const SHULKER: &str = "itemswapper:shulker";
const SHULKER_SLOTS: usize = 27;
const INVENTORY: usize = 36;

fn send(host: &mut dyn ServerHost, player: PlayerRef, channel: &str, w: Writer) {
    if let Err(e) = player.send_payload(host, &PayloadId(channel.to_owned()), PayloadBytes(w.0)) {
        log::debug!("{channel} not sent: {e:?}");
    }
}

/// `ServerPlayerManager.onJoin`.
pub fn joined(host: &mut dyn ServerHost, player: PlayerRef) {
    if config::general().server_prevent_mod_usage {
        send(host, player, net::DISABLE, Writer::default().boolean(true));
    } else {
        send(host, player, net::ENABLE_SHULKER, Writer::default().boolean(true));
        send(host, player, net::ENABLE_REFILL, Writer::default().boolean(true));
    }
}

/// `Inventory.getNonEquipmentItems`.
fn inventory(host: &dyn ServerHost, player: PlayerRef) -> Vec<Option<ItemStack>> {
    let mut items = vec![None; INVENTORY];
    for (slot, stack) in player.inventory_slots(host).unwrap_or_default() {
        if let Some(place) = items.get_mut(slot as usize) {
            *place = Some(stack);
        }
    }
    items
}

fn set_slot(host: &mut dyn ServerHost, player: PlayerRef, slot: usize, stack: Option<ItemStack>) {
    let stack = stack.filter(|s| s.count() > 0);
    if let Err(e) = player.set_inventory_slot(host, slot as u32, stack) {
        log::warn!("could not set slot {slot}: {e:?}");
    }
}

fn selected(host: &dyn ServerHost, player: PlayerRef) -> usize {
    player.selected_slot(host).unwrap_or(0)
}

fn max_size(host: &dyn Host, stack: &ItemStack) -> u32 {
    match ItemResource::of(stack).value(host, &ComponentId::new("minecraft:max_stack_size").expect("vanilla id")) {
        Some(Tag::Int(n)) => n.max(1) as u32,
        _ => host.max_stack_size(stack.item()).unwrap_or(64),
    }
}

/// `ShulkerHelper.getShulkerItems`.
fn is_shulker(host: &dyn Host, item: ItemKey) -> bool {
    let id = item.id(host);
    id.starts_with("minecraft:") && id.ends_with("shulker_box")
}

fn with_count(stack: &ItemStack, count: u32) -> Option<ItemStack> {
    if count == 0 {
        return None;
    }
    let mut stack = stack.clone();
    let _ = stack.set_count(count);
    Some(stack)
}

fn field<'a>(compound: &'a Compound, name: &str) -> Option<&'a Tag> {
    compound.iter().find(|(k, _)| k.to_string_lossy() == name).map(|(_, v)| v)
}

/// `ItemContainerContents.itemCopies`: the box's `minecraft:container`, slot by slot.
fn read_contents(host: &dyn Host, stack: &ItemStack) -> Vec<Option<ItemStack>> {
    let mut contents = vec![None; SHULKER_SLOTS];
    let entries = stack.components().and_then(|c| match field(c.as_nbt(), "minecraft:container") {
        Some(Tag::List(entries)) => Some(entries),
        _ => None,
    });
    for entry in entries.into_iter().flatten() {
        if let Tag::Compound(entry) = entry
            && let Some(Tag::Int(slot)) = field(entry, "slot")
            && let Some(Tag::Compound(item)) = field(entry, "item")
            && let Some(place) = contents.get_mut(usize::try_from(*slot).unwrap_or(SHULKER_SLOTS))
        {
            *place = ItemStack::from_nbt(host, item);
        }
    }
    contents
}

/// `ItemContainerContents.fromItems`, set on the box.
fn write_contents(host: &dyn Host, stack: &mut ItemStack, contents: &[Option<ItemStack>]) -> bool {
    let mut entries = Vec::new();
    for (slot, item) in contents.iter().enumerate() {
        let Some(item) = item else { continue };
        let Some(item) = item.to_nbt(host) else { return false };
        let mut entry = Compound::new();
        entry.insert("slot".into(), Tag::Int(slot as i32));
        entry.insert("item".into(), Tag::Compound(item));
        entries.push(Tag::Compound(entry));
    }
    let mut patch = Compound::new();
    for (name, value) in stack.components().map(|c| c.as_nbt()).into_iter().flatten() {
        if name.to_string_lossy() != "minecraft:container" {
            patch.insert(name.clone(), value.clone());
        }
    }
    // An empty box has no override: the item's own default is the empty container.
    if !entries.is_empty() {
        patch.insert("minecraft:container".into(), Tag::List(entries));
    }
    stack.set_components(patch).is_ok()
}

/// A shulker box in the inventory: `isValidContainer` wants a single one.
struct Shulker {
    slot: usize,
    stack: ItemStack,
    contents: Vec<Option<ItemStack>>,
}

fn shulker(host: &dyn ServerHost, items: &[Option<ItemStack>], slot: usize) -> Option<Shulker> {
    let stack = items.get(slot)?.clone()?;
    if stack.count() != 1 || !is_shulker(host, stack.item()) {
        return None;
    }
    let contents = read_contents(host, &stack);
    Some(Shulker { slot, stack, contents })
}

impl Shulker {
    fn remote(&self, id: usize) -> RemoteItem {
        let stack = self.contents[id].clone();
        let count = stack.as_ref().map_or(0, |s| s.count() as i32);
        RemoteItem { provider: SHULKER.to_owned(), stack, slot: self.slot as i32, id: id as i32, count }
    }

    fn item(&self, id: usize) -> Option<ItemKey> {
        self.contents.get(id)?.as_ref().map(ItemStack::item)
    }

    /// Takes up to `max` out of slot `id`.
    fn extract(&mut self, id: usize, max: u32) -> u32 {
        let Some(place) = self.contents.get_mut(id) else { return 0 };
        let held = place.as_ref().map_or(0, ItemStack::count);
        let taken = max.min(held);
        *place = place.as_ref().and_then(|s| with_count(s, held - taken));
        taken
    }

    /// `ListContainerProvider.insertItem`: matching stacks first, then empty slots.
    fn insert(&mut self, host: &dyn ServerHost, item: &ItemStack) -> u32 {
        // `canStoreinContainer`: no box inside a box.
        if is_shulker(host, item.item()) {
            return 0;
        }
        let limit = max_size(host, item);
        let mut left = item.count();
        for empty in [false, true] {
            for place in &mut self.contents {
                if left == 0 {
                    break;
                }
                let held = match place {
                    Some(held) if !empty && held.same_item(item) && held.same_components(item) => held.count(),
                    None if empty => 0,
                    _ => continue,
                };
                let add = left.min(limit.saturating_sub(held));
                if add > 0 {
                    *place = with_count(item, held + add);
                    left -= add;
                }
            }
        }
        item.count() - left
    }
}

/// Writes the box back; false when its contents could not be saved.
fn save(host: &mut dyn ServerHost, player: PlayerRef, shulker: &mut Shulker) -> bool {
    if !write_contents(host, &mut shulker.stack, &shulker.contents) {
        log::warn!("could not save the shulker box in slot {}", shulker.slot);
        return false;
    }
    set_slot(host, player, shulker.slot, Some(shulker.stack.clone()));
    true
}

/// `findRemoteItems`: every carried shulker's slots holding one of `items` (`None`: empty ones).
fn find(host: &dyn ServerHost, player: PlayerRef, items: &[Option<ItemKey>]) -> Vec<RemoteItem> {
    let inventory = inventory(host, player);
    let mut found = Vec::new();
    for slot in 0..inventory.len() {
        let Some(shulker) = shulker(host, &inventory, slot) else { continue };
        // Sorted by container, then slots from the last.
        found.extend((0..SHULKER_SLOTS).rev().filter(|id| items.contains(&shulker.item(*id))).map(|id| shulker.remote(id)));
    }
    found
}

/// The shulker a remote item of the client's names, if it is still one.
fn named(host: &dyn ServerHost, player: PlayerRef, remote: &RemoteItem) -> Option<Shulker> {
    let slot = usize::try_from(remote.slot).ok()?;
    if remote.provider != SHULKER {
        return None;
    }
    shulker(host, &inventory(host, player), slot)
}

/// `contentsOf`.
fn contents(host: &dyn ServerHost, player: PlayerRef, slot: i32) -> Option<Vec<RemoteItem>> {
    let shulker = shulker(host, &inventory(host, player), usize::try_from(slot).ok()?)?;
    let used = shulker.contents.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
    // The used slots from the last one, then the free ones.
    Some((0..used).rev().chain(used..SHULKER_SLOTS).map(|id| shulker.remote(id)).collect())
}

/// `exchangeSlot`: the stack in the shulker's slot, for the one handed in.
fn exchange(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    remote: &RemoteItem,
    hand: Option<ItemStack>,
) -> Option<Option<ItemStack>> {
    let mut shulker = named(host, player, remote)?;
    if hand.as_ref().is_some_and(|h| is_shulker(host, h.item())) {
        return None;
    }
    let id = usize::try_from(remote.id).ok().filter(|id| *id < SHULKER_SLOTS)?;
    let current = shulker.contents[id].clone();
    let unchanged = match (&current, &remote.stack) {
        (None, None) => remote.count == 0,
        (Some(a), Some(b)) => a.same_item(b) && a.same_components(b) && a.count() as i32 == remote.count,
        _ => false,
    };
    if !unchanged {
        return None;
    }
    shulker.contents[id] = hand;
    save(host, player, &mut shulker).then_some(current)
}

fn swap(host: &mut dyn ServerHost, player: PlayerRef, container: i32, slot: i32) {
    if config::general().disable_shulkers {
        return;
    }
    let Some(target) = contents(host, player, container).and_then(|c| c.into_iter().find(|r| r.id == slot)) else {
        return;
    };
    let held = selected(host, player);
    let hand = inventory(host, player).get(held).cloned().flatten();
    if let Some(taken) = exchange(host, player, &target, hand) {
        set_slot(host, player, held, taken);
    }
}

fn refill(host: &mut dyn ServerHost, player: PlayerRef, slot: i32) {
    if config::general().disable_shulkers {
        return;
    }
    let Ok(slot) = usize::try_from(slot) else { return };
    let Some(Some(target)) = inventory(host, player).get(slot).cloned() else { return };
    let mut space = max_size(host, &target).saturating_sub(target.count());
    let mut total = target.count();
    for remote in find(host, player, &[Some(target.item())]) {
        if space == 0 {
            break;
        }
        if remote.count <= 0 {
            continue;
        }
        let Some(mut shulker) = named(host, player, &remote) else { continue };
        let taken = shulker.extract(remote.id as usize, space);
        if taken > 0 && save(host, player, &mut shulker) {
            space -= taken;
            total += taken;
            set_slot(host, player, slot, with_count(&target, total));
        }
    }
}

/// `storeAwayItem`: into stacks of the same item, then of the same palette, then free slots.
fn store_away(host: &mut dyn ServerHost, player: PlayerRef, slot: usize, palette: &[Option<ItemKey>]) -> bool {
    let Some(Some(item)) = inventory(host, player).get(slot).cloned() else { return true };
    let mut left = item.count();
    let own = vec![Some(item.item())];
    for targets in [own.as_slice(), palette, &[None]] {
        if targets.is_empty() {
            continue;
        }
        for remote in find(host, player, targets) {
            let Some(mut shulker) = named(host, player, &remote) else { continue };
            let Some(rest) = with_count(&item, left) else { break };
            let inserted = shulker.insert(host, &rest);
            if inserted == 0 || !save(host, player, &mut shulker) {
                continue;
            }
            left -= inserted.min(left);
            set_slot(host, player, slot, with_count(&item, left));
            if left == 0 {
                return true;
            }
        }
    }
    false
}

/// `putIntoSlot`: one remote stack into an empty inventory slot, leaving one behind when it is
/// the only stack of its kind in that box.
fn put_into_slot(host: &mut dyn ServerHost, player: PlayerRef, remote: &RemoteItem, slot: usize) {
    let items = inventory(host, player);
    if items.get(slot).is_none_or(Option::is_some) {
        return;
    }
    let Some(mut shulker) = named(host, player, remote) else { return };
    let Some(id) = usize::try_from(remote.id).ok().filter(|id| *id < SHULKER_SLOTS) else { return };
    let (Some(target), Some(wanted)) = (shulker.contents[id].clone(), remote.stack.as_ref()) else { return };
    if target.item() != wanted.item() {
        return;
    }
    let more = (0..SHULKER_SLOTS).any(|i| i != id && shulker.item(i) == Some(target.item()));
    let keep = !more && max_size(host, &target) > 1 && target.count() != 1;
    let taken = shulker.extract(id, if keep { target.count() - 1 } else { u32::MAX });
    if let Some(stack) = with_count(&target, taken)
        && save(host, player, &mut shulker)
    {
        set_slot(host, player, slot, Some(stack));
    }
}

fn keys(host: &dyn Host, ids: &[String]) -> Vec<Option<ItemKey>> {
    ids.iter()
        .filter_map(|id| crate::items::key(host, id))
        .map(|k| (k.id(host) != crate::groups::AIR).then_some(k))
        .collect()
}

/// The serverbound packets.
pub fn receive(host: &mut dyn ServerHost, player: PlayerRef, channel: &str, data: &[u8]) -> Option<()> {
    let mut r = Reader(data);
    match channel {
        net::SWAP => {
            let (container, slot) = (r.int()?, r.int()?);
            swap(host, player, container, slot);
        }
        net::REFILL => {
            let slot = r.int()?;
            refill(host, player, slot);
        }
        net::REQUEST_AVAILABILITY => {
            let wanted = keys(host, &net::read_listing(&mut r)?);
            let mut found = find(host, player, &wanted);
            found.retain(|i| i.stack.is_some());
            let w = RemoteItem::write_list(host, Writer::default(), &found);
            send(host, player, net::ITEM_AVAILABILITY, w);
        }
        net::EMPTY_SLOT => {
            let slot = usize::try_from(r.int()?).ok()?;
            let palette = keys(host, &net::read_listing(&mut r)?);
            store_away(host, player, slot, &palette);
        }
        net::SWITCH_ITEM => {
            let slot = usize::try_from(r.int()?).ok()?;
            let remote = RemoteItem::read(host, &mut r)?;
            put_into_slot(host, player, &remote, slot);
        }
        net::REQUEST_ANY_ITEM => {
            let item = crate::items::key(host, &r.utf()?)?;
            let _ = r.int()?;
            let palette = keys(host, &net::read_listing(&mut r)?);
            if item.id(host) == crate::groups::AIR {
                return Some(());
            }
            let Some(remote) = find(host, player, &[Some(item)]).into_iter().next() else { return Some(()) };
            let held = selected(host, player);
            if inventory(host, player).get(held).is_some_and(Option::is_some)
                && !store_away(host, player, held, &palette)
            {
                return Some(());
            }
            put_into_slot(host, player, &remote, held);
        }
        net::REQUEST_CONTAINER => {
            let (request, slot) = (r.int()?, r.int()?);
            let found = if config::general().disable_shulkers { None } else { contents(host, player, slot) };
            let w = Writer::default().int(request).int(slot).boolean(found.is_some());
            let w = RemoteItem::write_list(host, w, &found.unwrap_or_default());
            send(host, player, net::CONTAINER_CONTENT, w);
        }
        net::EXCHANGE_CONTAINER_SLOT => {
            if config::general().disable_shulkers {
                return Some(());
            }
            let held = usize::try_from(r.int()?).ok().filter(|s| *s <= 8)?;
            let remote = RemoteItem::read(host, &mut r)?;
            let hand = inventory(host, player).get(held).cloned().flatten();
            if let Some(taken) = exchange(host, player, &remote, hand) {
                set_slot(host, player, held, taken);
            }
        }
        _ => {}
    }
    Some(())
}
