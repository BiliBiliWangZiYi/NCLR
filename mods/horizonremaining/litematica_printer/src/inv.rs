//! `InventoryUtils` and `PlacementTracker`: which hotbar slot holds what, and how much of it is left once the
//! placements under way are done.
use std::collections::{HashSet, VecDeque};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use litematica::native_api::Native;
use litematica::pick;
use litematica::pos::P;
use litematica::st::St;
use mod_api::{ClientHost, ItemKey, ItemStack};

use crate::msg;
use crate::opt::{Get, o};
use crate::states as x;

struct Sent {
    sequence: i32,
    slot: usize,
    count: i32,
    at: Instant,
    unreflected: bool,
}
#[derive(Default)]
pub struct Inv {
    ptr: Option<usize>,
    pub items: HashSet<ItemKey>,
    /// `Block.asItem` of every block.
    pub of_block: std::collections::HashMap<&'static str, Option<ItemKey>>,
    last: i32,
    pub changes: i32,
    handling: Option<ItemKey>,
    previous: Option<ItemKey>,
    tracked: Option<usize>,
    ticks: u64,
    worked: u64,
    /// Slot, item and count, in the order they were taken.
    used: Vec<(usize, ItemKey, i32)>,
    sent: VecDeque<Sent>,
}
static INV: LazyLock<Mutex<Inv>> = LazyLock::new(Default::default);
pub fn inv() -> MutexGuard<'static, Inv> {
    INV.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn last_count() -> i32 {
    inv().last
}
type Stacks = Vec<Option<ItemStack>>;
pub fn stacks(h: &dyn ClientHost) -> Stacks {
    let mut l = pick::inventory(h);
    l.truncate(36);
    l
}
pub fn main_hand(h: &dyn ClientHost) -> Option<ItemStack> {
    pick::held(h, false)
}
pub fn selected(h: &dyn ClientHost) -> usize {
    h.local_selected_slot().map_or(0, usize::from)
}
pub fn item_text(h: &dyn ClientHost, k: ItemKey) -> String {
    k.id(h).to_string()
}
/// `getHoverName()` put into a text: the component, not its words.
pub fn hover(h: &dyn ClientHost, s: &ItemStack) -> String {
    let i = id(h, s);
    let i = i.strip_prefix("minecraft:").unwrap_or(&i);
    let kind = if !matches!(i, "wheat" | "nether_wart") && litematica::st::block(i).is_some() { "block" } else { "item" };
    format!("translation{{key='{kind}.minecraft.{i}', args=[]}}")
}
/// `ItemStack.toString()`.
pub fn stack_text(h: &dyn ClientHost, s: Option<&ItemStack>) -> String {
    s.map_or("0 minecraft:air".into(), |s| format!("{} {}", s.count(), id(h, s)))
}
pub fn id(h: &dyn ClientHost, s: &ItemStack) -> String {
    item_text(h, s.item())
}
/// `EquipmentUtils.isRegularTool`, and flint and steel or shears (`isToolLikeItem`).
pub fn regular_tool(h: &dyn ClientHost, s: &ItemStack) -> bool {
    let i = id(h, s);
    ["_pickaxe", "_axe", "_hoe", "_shovel"].iter().any(|t| i.ends_with(t)) || i.ends_with("shears")
}
fn tool_like(h: &dyn ClientHost, s: &ItemStack) -> bool {
    regular_tool(h, s) || id(h, s).ends_with("flint_and_steel")
}
/// `areItemsExact`.
pub fn exact(h: &dyn ClientHost, a: Option<&ItemStack>, b: Option<&ItemStack>) -> bool {
    let (Some(a), Some(b)) = (a, b) else { return a.is_none() && b.is_none() };
    a.same_item(b) && (tool_like(h, a) || o::PRINTER_IGNORE_NBT.on() || a.same_components(b))
}
/// `areItemsExactCount`.
pub fn exact_count(h: &dyn ClientHost, a: Option<&ItemStack>, b: Option<&ItemStack>, named: bool) -> bool {
    let (Some(x), Some(y)) = (a, b) else { return a.is_none() && b.is_none() };
    x.count() == y.count() && if named { exact_named(h, a, b) } else { x.same_item(y) && (o::PRINTER_IGNORE_NBT.on() || x.same_components(y)) }
}
pub fn exact_named(h: &dyn ClientHost, a: Option<&ItemStack>, b: Option<&ItemStack>) -> bool {
    let (Some(a), Some(b)) = (a, b) else { return a.is_none() && b.is_none() };
    if tool_like(h, a) || tool_like(h, b) {
        return a.same_item(b);
    }
    let named = |s: &ItemStack| s.components().is_some_and(|c| c.as_nbt().iter().any(|(k, _)| k.to_string_lossy() == "minecraft:custom_name"));
    a.same_item(b) || pick::max_stack(h, a) == pick::max_stack(h, b) && named(a) && named(b)
}

// ---- `PlacementTracker`
impl Inv {
    fn left(&mut self, all: &Stacks, creative: bool, slot: usize) -> i32 {
        self.sent.retain(|e| e.at.elapsed() <= Duration::from_secs(3));
        let n = all.get(slot).and_then(|s| s.as_ref()).map_or(0, |s| s.count() as i32);
        if creative || slot >= 9 {
            return n;
        }
        (n - self.sent.iter().filter(|e| e.slot == slot && e.unreflected).map(|e| e.count).sum::<i32>()).max(0)
    }
    fn exhausted(&mut self, all: &Stacks, creative: bool, slot: usize) -> bool {
        !creative && slot < 9 && all.get(slot).is_some_and(|s| s.is_some()) && self.left(all, creative, slot) <= 0
    }
    /// `pruneCachedSlots`.
    fn prune(&mut self, all: &Stacks, creative: bool) {
        for e in std::mem::take(&mut self.used) {
            let there = all.get(e.0).and_then(|s| s.as_ref()).is_some_and(|s| s.item() == e.1);
            if there && e.2 > 0 && !self.exhausted(all, creative, e.0) {
                self.used.push(e);
            }
        }
    }
    fn clear(&mut self) {
        self.tracked = None;
        self.previous = None;
        self.handling = None;
        self.used.clear();
        self.worked = self.ticks;
    }
    fn take(&mut self, slot: usize, item: ItemKey, count: i32) {
        match self.used.iter_mut().find(|e| e.0 == slot) {
            Some(e) => *e = (slot, item, count),
            None => self.used.push((slot, item, count)),
        }
        self.tracked = Some(slot);
        self.last = count;
        self.previous = Some(item);
        self.worked = self.ticks;
    }
    /// `getAvailableSlot`.
    fn free(&mut self, all: &Stacks, creative: bool, item: ItemKey) -> Option<usize> {
        self.prune(all, creative);
        if let Some(e) = self.used.iter().find(|e| e.1 == item) {
            return Some(e.0);
        }
        let slots = pick_slots();
        let unused = |s: &usize| !self.used.iter().any(|e| e.0 == *s);
        let empty = slots.iter().copied().find(|s| unused(s) && all.get(*s).is_none_or(|s| s.is_none()));
        if let Some(s) = empty.or_else(|| slots.iter().copied().find(unused)) {
            return Some(s);
        }
        let p = self.ptr.map_or(0, |p| p + 1) % slots.len().max(1);
        self.ptr = Some(p);
        let s = *slots.get(p)?;
        self.used.retain(|e| e.0 != s);
        Some(s)
    }
}
fn pick_slots() -> Vec<usize> {
    let mut out = vec![];
    for i in o::PICK_BLOCKABLE_SLOTS.s().split(',').filter_map(|s| s.parse::<usize>().ok()).filter(|i| (1..10).contains(i)) {
        if !out.contains(&(i - 1)) {
            out.push(i - 1);
        }
    }
    out
}
/// A placement went out with the world's sequence number.
pub fn sent(n: &dyn Native, slot: usize, count: i32) {
    if count > 0 && slot < 9 {
        inv().sent.push_back(Sent { sequence: n.sequence(), slot, count, at: Instant::now(), unreflected: false });
    }
}
pub fn acked(sequence: i32) {
    inv().sent.retain(|e| e.sequence > sequence);
}
/// The server told what is in a hotbar slot, or in all.
pub fn slot_told(slot: Option<usize>) {
    for e in &mut inv().sent {
        e.unreflected |= slot.is_none_or(|s| s == e.slot);
    }
}
pub fn world_changed() {
    inv().sent.clear();
}

// ---- the cache of used slots
pub fn clear() {
    inv().clear();
}
pub fn tick(n: &dyn Native) {
    let all = stacks(n.host());
    let creative = pick::creative(n.host());
    let mut i = inv();
    i.ticks += 1;
    if o::RENDER_ONLY_HOLDING_ITEMS.on() && i.ticks % 20 == 0 {
        let mut items = HashSet::new();
        for s in all.iter().flatten() {
            items.insert(s.item());
            if id(n.host(), s).ends_with("shulker_box") {
                items.extend(s.contained_stacks(n.host()).iter().map(|s| s.item()));
            }
        }
        i.items = items;
        if i.of_block.is_empty() {
            for b in litematica::st::table().blocks.iter() {
                if let Some(s) = litematica::st::block(&b.name) {
                    i.of_block.insert(s.name(), pick::as_item(n.host(), s).map(|s| s.item()));
                }
            }
        }
    }
    let every = o::INVENTORY_CACHE_TICKS.i();
    if every != 0 && i.ticks - i.worked > every as u64 {
        i.clear();
    }
    drop(i);
    if crate::printing(n) && !crate::cache::cache().sleeping { inv().prune(&all, creative) } else { clear() }
}
/// `decrementCount`.
pub fn used_one(h: &dyn ClientHost) {
    let creative = pick::creative(h);
    let mut i = inv();
    let tracked = i.tracked;
    let known = i.used.iter().find(|e| Some(e.0) == tracked).map(|e| e.1);
    if creative {
        i.last = 65536;
    } else if i.last > 0 && known.is_some_and(|k| !pick::stack_of(h, &item_text(h, k), 1).is_some_and(|s| tool_like(h, &s))) {
        i.last -= 1;
    } else {
        return;
    }
    let last = i.last;
    if let Some(e) = i.used.iter_mut().find(|e| Some(e.0) == tracked) {
        e.2 = last;
    }
}

// ---- finding items
/// `getSlotWithStack(player, stack)`.
pub fn slot_of(h: &dyn ClientHost, s: &ItemStack) -> Option<usize> {
    let all = stacks(h);
    let creative = pick::creative(h);
    let same = |c: &ItemStack| c.same_item(s);
    let find = |f: &dyn Fn(&ItemStack) -> bool| all.iter().position(|c| c.as_ref().is_some_and(f));
    let tool = tool_like(h, s);
    let loose = tool || o::PRINTER_IGNORE_NBT.on();
    let first = if tool { find(&same) } else { pick::find_slot(&all, s).or_else(|| loose.then(|| find(&same)).flatten()) };
    let mut i = inv();
    let slot = first?;
    if !i.exhausted(&all, creative, slot) {
        return Some(slot);
    }
    let mut fallback = None;
    for (n, c) in all.iter().enumerate() {
        let Some(c) = c.as_ref().filter(|c| n != slot && same(c)) else { continue };
        if i.exhausted(&all, creative, n) {
            continue;
        }
        if c.same_components(s) {
            return Some(n);
        }
        if loose {
            fallback.get_or_insert(n);
        }
    }
    fallback
}
/// `getStackForState`.
pub fn stack_for(n: &dyn Native, s: St, p: P) -> Option<ItemStack> {
    let h = n.host();
    let one = |i: &str| pick::stack_of(h, &format!("minecraft:{i}"), 1);
    if s.id() == "nether_portal" {
        return one(if o::PRINTER_LIT_PORTAL_USE_FIRECHARGE.on() { "fire_charge" } else { "flint_and_steel" });
    }
    let stack = if x::water_source(s) && o::PRINTER_PLACE_ICE.on() { one("ice") } else { pick::build_item(n, s, Some(p)) };
    if o::PRINTER_PRINT_DIRT_VARIANTS.on() && matches!(s.id(), "farmland" | "dirt_path") && !can_pick_item(h, stack.as_ref()) {
        return one("dirt");
    }
    stack
}
/// `canPickItem`.
pub fn can_pick_item(h: &dyn ClientHost, s: Option<&ItemStack>) -> bool {
    let Some(s) = s else { return false };
    pick::creative(h) || slot_of(h, s).is_some_and(|i| i < 9 || !o::EASY_PLACE_MODE_HOTBAR_ONLY.on())
}

// ---- getting them into the hand
/// `swapToItem`.
pub fn swap_to(n: &mut dyn Native, s: &ItemStack) -> bool {
    let item = s.item();
    msg::order(|| format!("Trying to swap item into {}", id(n.host(), s)));
    if !n.own_menu() {
        msg::order(|| "Cannot swap printer item while another container is open".into());
        return false;
    }
    let creative = pick::creative(n.host());
    let all = stacks(n.host());
    let now = selected(n.host());
    let hand = main_hand(n.host());
    let max = o::PRINTER_MAX_ITEM_CHANGES.i();
    let mut i = inv();
    if i.handling != Some(item) && max != 0 && i.changes >= max {
        drop(i);
        msg::order(|| "Exceeded item change count".into());
        return false;
    }
    let right = exact(n.host(), hand.as_ref(), Some(s));
    let known = i.used.iter().find(|e| e.0 == now).map(|e| e.2);
    let swap = i.exhausted(&all, creative, now) || !right || known.map_or_else(|| i.previous.is_some() && i.last <= 0, |c| c <= 0);
    if !swap {
        let count = if creative { 65536 } else { i.left(&all, creative, now) };
        let was = i.previous;
        i.prune(&all, creative);
        let twice = i.used.iter().any(|e| e.0 != now && e.2 > 0 && exact(n.host(), all.get(e.0).and_then(|s| s.as_ref()), Some(s)));
        i.take(now, item, count);
        drop(i);
        msg::order(|| format!("Didn't require swap for item {} previous handling item : {}", id(n.host(), s), was.map_or("null".into(), |k| item_text(n.host(), k))));
        if twice {
            msg::unchecked("Hotbar has duplicate item references, which should not happen!");
        }
        return true;
    }
    i.prune(&all, creative);
    let cached = i.used.iter().find(|e| e.2 > 0 && exact(n.host(), all.get(e.0).and_then(|s| s.as_ref()), Some(s))).map(|e| e.0);
    if let Some(slot) = cached {
        let count = if creative { 65536 } else { i.left(&all, creative, slot) };
        i.take(slot, item, count);
        i.handling = Some(item);
        drop(i);
        msg::order(|| format!("Selected slot {slot} based on cache for {}", id(n.host(), s)));
        n.select_slot(slot);
        return main_hand(n.host()).is_some();
    }
    let has = i.used.iter().any(|e| e.1 == item);
    drop(i);
    if has {
        msg::order(|| format!("Used slot contains item but cannot find exact stack {}", id(n.host(), s)));
    }
    msg::order(|| "Trying survival Swap".into());
    if survival(n, s, &all, creative) {
        {
            let mut i = inv();
            i.handling = Some(item);
            i.changes += 1;
        }
        msg::order(|| format!("Swapped to item {}", id(n.host(), s)));
        return true;
    }
    msg::order(|| "Survival swap failed, trying creative swap".into());
    if !creative {
        msg::order(|| "Player is not in creative mode".into());
        return false;
    }
    let Some(slot) = inv().free(&all, creative, item) else {
        msg::order(|| format!("No available slot for {}", id(n.host(), s)));
        return false;
    };
    msg::order(|| format!("Clicked creative stack {} for slot {slot}", id(n.host(), s)));
    n.select_slot(slot);
    n.put_in_slot(slot, Some(s));
    let mut i = inv();
    i.take(slot, item, 65536);
    i.handling = Some(item);
    i.changes += 1;
    true
}
fn survival(n: &mut dyn Native, s: &ItemStack, all: &Stacks, creative: bool) -> bool {
    let (hand, off) = (main_hand(n.host()), pick::held(n.host(), true));
    let now = selected(n.host());
    let count;
    let to;
    if exact(n.host(), off.as_ref(), Some(s)) && !exact(n.host(), hand.as_ref(), Some(s)) {
        count = off.map_or(0, |s| s.count() as i32);
        to = now;
        n.swap_hands();
    } else {
        let Some(slot) = slot_of(n.host(), s) else { return false };
        if slot < 9 {
            let known = inv().used.iter().find(|e| e.0 == slot).map(|e| e.1);
            if let Some(k) = known {
                msg::order(|| "Hotbar slot should have been handled before, so it must be error!".into());
                msg::order(|| format!("Expected : {} but current client handles : {}", item_text(n.host(), k), id(n.host(), s)));
                return false;
            }
            count = inv().left(all, creative, slot);
            to = slot;
            msg::order(|| format!("Selected hotbar Slot {slot}"));
            n.select_slot(slot);
        } else {
            let Some(t) = inv().free(all, creative, s.item()) else {
                msg::order(|| "All hotbar slots are used".into());
                return false;
            };
            count = all[slot].as_ref().map_or(0, |s| s.count() as i32);
            to = t;
            let held = |i: usize| all.get(i).and_then(|s| s.as_ref());
            msg::order(|| format!("Slot at {slot}({}) is swapped with {t}({})", held(slot).map_or("minecraft:air".into(), |s| id(n.host(), s)), held(t).map_or("0 minecraft:air".into(), |s| format!("{} {}", s.count(), id(n.host(), s)))));
            n.swap_slots(slot, t);
            n.select_slot(t);
        }
    }
    let hand = main_hand(n.host());
    if !exact(n.host(), hand.as_ref(), Some(s)) {
        let name = |s: Option<&ItemStack>| s.map_or("0 minecraft:air".into(), |s| format!("{} {}", s.count(), id(n.host(), s)));
        msg::unchecked(&format!("{} does not match with {}!", name(Some(s)), name(hand.as_ref())));
        return false;
    }
    inv().take(to, s.item(), if creative { 65536 } else { count });
    true
}
/// The first tool the test takes (`findItem`).
pub fn find_tool(h: &dyn ClientHost, tag: &str) -> Option<ItemStack> {
    let fits = |s: &ItemStack| regular_tool(h, s) && id(h, s).ends_with(tag);
    stacks(h).into_iter().flatten().chain(pick::held(h, true)).find(fits)
}

/// `BedrockBreaker.interactBlock`: the click itself. What it used up is remembered until the server answers.
pub fn interact(n: &mut dyn Native, k: litematica::native_api::Click) -> litematica::native_api::Used {
    if !crate::printer::in_reach(n, k.pos, 0.0) {
        msg::debug(|| format!("Skipped click out of server reach at {}", x::at(k.pos)));
        crate::bedrock::reject();
        return litematica::native_api::Used::Fail;
    }
    let slot = selected(n.host());
    let before = main_hand(n.host());
    let done = n.use_on(false, k);
    if let Some(b) = before.filter(|_| !pick::creative(n.host())) {
        let left = main_hand(n.host()).filter(|a| a.same_item(&b)).map_or(0, |a| a.count() as i32);
        sent(n, slot, b.count() as i32 - left);
    }
    if o::PRINTER_SHOULD_SWING_HAND.on() && done == litematica::native_api::Used::Success {
        n.swing(false);
    }
    done
}
/// `Breaker.getFastestToolSlot`: from the last slot to the first.
pub fn best_tool(n: &dyn Native, s: St) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, item) in stacks(n.host()).iter().enumerate().rev() {
        let Some(item) = item else { continue };
        let speed = n.mining_speed(item, s);
        let better = best.is_none_or(|b| speed > b.1 || speed == b.1 && !mod_api::ItemResource::of(item).damageable(n.host()));
        if speed > 1.0 && better {
            best = Some((i, speed));
        }
    }
    best.map(|b| b.0)
}
/// `ChunkRendererSchematicVboMixin`: only blocks the player has the item of are drawn.
pub fn hidden(s: St) -> bool {
    o::RENDER_ONLY_HOLDING_ITEMS.on() && {
        let i = inv();
        !i.of_block.get(s.name()).copied().flatten().is_some_and(|k| i.items.contains(&k))
    }
}
