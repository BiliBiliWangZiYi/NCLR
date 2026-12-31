//! Pure rules for the Utility Vest port (no `mod_api` types, no world access).
//!
//! Upstream (`Satherov/Utility-Vest`, `UVVestCapability.java`) gives each vest tier `banks`
//! hotbars of nine slots, stores both a filter set and a storage set on the item, and defines
//! four actions: `saveHotbar`, `loadHotbar`, `swap` and `collectItems` (restock). This module
//! holds the decisions of those actions; [`crate::support`] does the reading and writing.
//!
//! A vest is never a valid filter (upstream `matchFilter` refuses `utilityvest:utility_vest`),
//! an empty filter set matches everything, and otherwise an item matches when any filter names
//! that item id (`ItemStack.isSameItem`). Stacks stack to 64.

/// The five vest item ids, leather -> netherite, one per tier.
pub const VEST_IDS: [&str; 5] = [
    "utilityvest:leather_utility_vest",
    "utilityvest:iron_utility_vest",
    "utilityvest:gold_utility_vest",
    "utilityvest:diamond_utility_vest",
    "utilityvest:netherite_utility_vest",
];

/// The number of nine-slot banks each tier holds (upstream `UVRegistry`'s `maxBanks`).
pub const BANKS: [u8; 5] = [1, 2, 3, 4, 5];

/// Slots in one bank (a hotbar).
pub const HOTBAR_SLOTS: usize = 9;

/// The vanilla maximum stack size used by the port's restock planner.
pub const MAX_STACK: u32 = 64;

/// The offhand slot in `PlayerRef::inventory_slots` numbering (0..35 main, 36..39 feet to
/// head, 40 offhand, 41 body, 42 saddle; the pin's `native_player_inventory.rs`).
pub const OFFHAND_SLOT: u32 = 40;

/// The body equipment slot in the same numbering (the port's stand-in for Curios' body slot).
pub const BODY_SLOT: u32 = 41;

/// One stack as the pure rules see it: an item id and a count (components are carried by the
/// game glue, which copies real stacks; the planner only needs identity and amount).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotStack {
    pub item: String,
    pub count: u32,
}

impl SlotStack {
    pub fn new(item: &str, count: u32) -> Self {
        Self {
            item: item.to_owned(),
            count,
        }
    }
}

/// One restock move: take `count` of `inv_slot` and put it in `vest_slot`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Move {
    pub inv_slot: u32,
    pub vest_slot: usize,
    pub count: u32,
}

/// Whether `id` is one of the five vest items.
pub fn is_vest(id: &str) -> bool {
    VEST_IDS.contains(&id)
}

/// The container slot count of a vest tier (`banks * 9`), or `None` for a non-vest item.
pub fn slots_for(id: &str) -> Option<u32> {
    VEST_IDS
        .iter()
        .position(|vest| *vest == id)
        .map(|tier| u32::from(BANKS[tier]) * HOTBAR_SLOTS as u32)
}

/// The half-open slot range of `bank` (1-based) inside a container of `banks` banks.
pub fn bank_range(bank: u8, banks: u8) -> Option<(usize, usize)> {
    if bank == 0 || bank > banks {
        return None;
    }
    let start = (usize::from(bank) - 1) * HOTBAR_SLOTS;
    Some((start, start + HOTBAR_SLOTS))
}

/// One handler's slot count for a tier (`banks * 9`).
fn handler_slots(banks: u8) -> usize {
    usize::from(banks) * HOTBAR_SLOTS
}

/// The container registered for a vest holds **storage only** (`banks * 9` slots).
/// Filter templates are item ids/counts in the vest's `minecraft:custom_data`, never
/// container slots: templates are written without consuming their sources, so a
/// template stack in `minecraft:container` would be minted as a real item when the
/// vest is destroyed and its container contents spill (#1880, fixed in 0.1.14; the
/// 0.1.3–0.1.13 two-half registration spilled templates exactly that way).
pub fn container_slot_count(id: &str) -> Option<u32> {
    slots_for(id)
}

/// A storage slot in the lower handler half: hotbar index `offset` of `bank` (1-based).
pub fn storage_slot(bank: u8, offset: usize, banks: u8) -> Option<usize> {
    bank_range(bank, banks)
        .and_then(|(start, end)| (start + offset < end).then_some(start + offset))
}

/// A filter-template index in the template store (item ids/counts in custom data),
/// hotbar index `offset` of `bank` (1-based). Only `save` and the filter menu write
/// templates; the container never holds them, so `take`, `store` and `swap` can
/// never address one and destroying the vest spills none.
pub fn template_slot(bank: u8, offset: usize, banks: u8) -> Option<usize> {
    bank_range(bank, banks)
        .and_then(|(start, end)| (start + offset < end).then_some(start + offset))
}

/// The template ids of the template store, one option per template index. Restock
/// matches against these, never against what is currently stored.
pub fn filter_ids_of(templates: &[Option<SlotStack>]) -> Vec<Option<String>> {
    templates
        .iter()
        .map(|slot| slot.as_ref().map(|stack| stack.item.clone()))
        .collect()
}

/// One bank's nine template entries, sliced out of the whole `banks * 9` template
/// store: `load` reads the named bank's window, never bank 1's. An out-of-range
/// bank yields an all-empty window (its caller refuses the bank before acting).
pub fn bank_templates(
    bank: u8,
    banks: u8,
    templates: &[Option<SlotStack>],
) -> Vec<Option<SlotStack>> {
    let Some((start, end)) = bank_range(bank, banks) else {
        return vec![None; HOTBAR_SLOTS];
    };
    (start..end)
        .map(|index| templates.get(index).cloned().flatten())
        .collect()
}

/// Upstream `UVVestCapability.matchFilter`: vests never match; no filters matches everything;
/// otherwise a stack matches when any filter names the same item id.
pub fn matches_filter(filters: &[Option<String>], item: &str) -> bool {
    if is_vest(item) {
        return false;
    }
    if filters.iter().all(Option::is_none) {
        return true;
    }
    filters.iter().any(|filter| filter.as_deref() == Some(item))
}

/// Plan `collectItems`: move every inventory stack that matches the filters into the vest,
/// filling slots that already hold the same item before empty slots, capped at `MAX_STACK`.
/// Returns the moves in the order they should be applied; a caller that applies them to the
/// real container gets exactly what upstream's `insertWithOverflow` would store.
pub fn restock_plan(
    inventory: &[(u32, SlotStack)],
    filters: &[Option<String>],
    storage: &[Option<SlotStack>],
) -> Vec<Move> {
    let mut virtual_storage: Vec<Option<SlotStack>> = storage.to_vec();
    let mut moves = Vec::new();
    for (inv_slot, stack) in inventory {
        if is_vest(&stack.item) || !matches_filter(filters, &stack.item) || stack.count == 0 {
            continue;
        }
        let mut remaining = stack.count;
        // Stack onto slots already holding the same item first (upstream's first pass).
        for (slot, held) in virtual_storage.iter_mut().enumerate() {
            if remaining == 0 {
                break;
            }
            if let Some(held) = held
                && held.item == stack.item
                && held.count < MAX_STACK
            {
                let take = remaining.min(MAX_STACK - held.count);
                held.count += take;
                remaining -= take;
                moves.push(Move {
                    inv_slot: *inv_slot,
                    vest_slot: slot,
                    count: take,
                });
            }
        }
        // Then fill empty slots (upstream's second pass).
        for (slot, held) in virtual_storage.iter_mut().enumerate() {
            if remaining == 0 {
                break;
            }
            if held.is_none() {
                let take = remaining.min(MAX_STACK);
                *held = Some(SlotStack::new(&stack.item, take));
                remaining -= take;
                moves.push(Move {
                    inv_slot: *inv_slot,
                    vest_slot: slot,
                    count: take,
                });
            }
        }
    }
    moves
}

/// Plan `saveHotbar`: the nine `(template_index, stack)` writes that copy the hotbar
/// into the template store's `bank`. `None` for a bank above the vest's tier.
pub fn save_plan(
    hotbar: &[Option<SlotStack>],
    bank: u8,
    banks: u8,
) -> Option<Vec<(usize, Option<SlotStack>)>> {
    (0..HOTBAR_SLOTS)
        .map(|i| {
            template_slot(bank, i, banks).map(|index| (index, hotbar.get(i).cloned().flatten()))
        })
        .collect()
}

/// Hotbar slots whose stack `save` must remove. Upstream writes the hotbar into a
/// *separate filter handler* as match-only templates, so the source stacks stay.
/// This port keeps templates as ids/counts in custom data (since 0.1.14): they are
/// not items at all, so `save` is a non-destructive write and no template can ever
/// be withdrawn or spilled. Kept as a named, tested rule so the 0.1.2
/// conserving-move workaround cannot be reinstated by accident.
pub fn save_source_slots(_hotbar: &[Option<SlotStack>]) -> Vec<usize> {
    Vec::new()
}

/// How many units of `item` a main inventory (`slots`, one entry per inventory slot,
/// `None` for empty) can still receive: the headroom of stacks already holding that
/// item plus one full stack per empty slot. Item-id based, like every rule here —
/// the pure layer carries no components, so `Support` treats a component-differing
/// stack as the same item for capacity purposes.
#[must_use]
pub fn receive_capacity(slots: &[Option<SlotStack>], item: &str) -> u32 {
    slots
        .iter()
        .map(|slot| match slot {
            None => MAX_STACK,
            Some(held) if held.item == item => MAX_STACK.saturating_sub(held.count),
            Some(_) => 0,
        })
        .sum()
}

/// Whether a main inventory can receive every stack in `incoming` whole, simulated
/// sequentially against a virtual copy (later stacks compete for the room earlier
/// ones consumed). This is the all-or-nothing gate for `take` and `load`: a transfer
/// whose destination fills mid-way is refused *before* anything is extracted, so the
/// source keeps the whole stack instead of stranding a partial delivery.
#[must_use]
pub fn can_receive(slots: &[Option<SlotStack>], incoming: &[SlotStack]) -> bool {
    let mut virtual_slots: Vec<Option<SlotStack>> = slots.to_vec();
    for stack in incoming {
        let mut remaining = stack.count;
        for held in virtual_slots.iter_mut() {
            if remaining == 0 {
                break;
            }
            if let Some(held) = held
                && held.item == stack.item
                && held.count < MAX_STACK
            {
                let take = remaining.min(MAX_STACK - held.count);
                held.count += take;
                remaining -= take;
            }
        }
        for held in virtual_slots.iter_mut() {
            if remaining == 0 {
                break;
            }
            if held.is_none() {
                let take = remaining.min(MAX_STACK);
                *held = Some(SlotStack::new(&stack.item, take));
                remaining -= take;
            }
        }
        if remaining > 0 {
            return false;
        }
    }
    true
}

/// One hotbar stack that `load` banks into the vest before it fills the hotbar (upstream's
/// hotbar-first pass: what you already carry is stored, then the template pulls it back).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotbarToStorage {
    pub hotbar_slot: usize,
    pub storage_slot: usize,
    pub count: u32,
}

/// One storage slot `load` draws from, and how much of it the template names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageDraw {
    pub storage_slot: usize,
    pub count: u32,
}

/// The whole decision of `loadHotbar`: what to bank, what to draw, what the hotbar must look
/// like afterwards, and the old stacks that go back to the inventory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadPlan {
    /// Applied first: matching hotbar stacks move into storage, freeing their slots.
    pub into_storage: Vec<HotbarToStorage>,
    /// Applied second: the template counts, drawn out of storage.
    pub draws: Vec<StorageDraw>,
    /// Applied last: the hotbar exactly as it must look (one entry per hotbar slot).
    pub hotbar_after: Vec<Option<SlotStack>>,
    /// Old hotbar stacks that no template names, returned to the inventory.
    pub overflow: Vec<SlotStack>,
}

/// Whether a bank's template set names `item`, i.e. whether `load` banks or pulls it.
///
/// Deliberately **not** [`matches_filter`]: an empty filter set matches everything for
/// `restock`, but an empty template bank must load nothing and bank nothing — using the
/// restock rule here would empty the hotbar into storage on every `load` of a blank bank.
pub fn template_names(templates: &[Option<SlotStack>], item: &str) -> bool {
    if is_vest(item) {
        return false;
    }
    templates
        .iter()
        .flatten()
        .any(|template| template.item == item)
}

/// Plan `loadHotbar` (upstream `UVVestCapability.loadHotbar`): the bank's **template** set
/// decides the hotbar, not the bank's storage.
///
/// Three passes, in upstream's order:
/// 1. a hotbar stack the templates name is banked into storage first (so it is not lost and
///    the template can pull it straight back);
/// 2. each template draws its count out of storage, filling the template's own hotbar slot;
/// 3. whatever the hotbar still holds that no template named goes back as overflow.
///
/// `insurance` is the count a template records (upstream stores the banked hotbar count), and
/// `current_hotbar` is the hotbar before the load, indices 0..9. `None` for a bank the tier
/// does not have.
pub fn load_plan(
    bank: u8,
    banks: u8,
    storage: &[Option<SlotStack>],
    templates: &[Option<SlotStack>],
    current_hotbar: &[Option<SlotStack>],
) -> Option<LoadPlan> {
    let (bank_start, bank_end) = bank_range(bank, banks)?;
    let template_slots: Vec<Option<SlotStack>> = (0..HOTBAR_SLOTS)
        .map(|i| templates.get(i).cloned().flatten())
        .collect();
    // Snapshot before any pass rewrites it: pass 3 hands these back as overflow, and pass 1
    // clears a slot it has banked, so the live vector cannot answer "what did the player hold".
    let before: Vec<Option<SlotStack>> = (0..HOTBAR_SLOTS)
        .map(|i| current_hotbar.get(i).cloned().flatten())
        .collect();
    let mut hotbar: Vec<Option<SlotStack>> = before.clone();

    let mut virtual_storage: Vec<Option<SlotStack>> = storage.to_vec();
    let mut into_storage = Vec::new();
    let mut overflow = Vec::new();

    // Pass 1: bank a matching hotbar stack into a storage slot of this bank.
    for (hotbar_slot, stack) in hotbar.iter_mut().enumerate() {
        let Some(held) = stack.clone() else { continue };
        if !template_names(&template_slots, &held.item) {
            continue;
        }
        let free = (bank_start..bank_end).find(|slot| virtual_storage[*slot].is_none());
        let Some(storage_slot) = free else {
            // No room in this bank: the stack cannot be banked, so it is not pulled back
            // either. It stays where it is and is not overflow (the template named it).
            continue;
        };
        let count = held.count;
        virtual_storage[storage_slot] = Some(held);
        into_storage.push(HotbarToStorage {
            hotbar_slot,
            storage_slot,
            count,
        });
        *stack = None;
    }

    // Pass 2: each template pulls its count, filling its own hotbar slot.
    let mut draws: Vec<StorageDraw> = Vec::new();
    for (hotbar_slot, template) in template_slots.iter().enumerate() {
        let Some(wanted) = template.as_ref() else {
            continue;
        };
        let mut remaining = wanted.count;
        // Upstream pulls the template's count out of the vest's storage wherever it is stored,
        // not only out of the bank being loaded: `save` writes templates for one bank while the
        // items may sit in another bank's storage.
        for (storage_slot, held) in virtual_storage.iter_mut().enumerate() {
            if remaining == 0 {
                break;
            }
            let Some(here) = held.clone() else {
                continue;
            };
            if here.item != wanted.item {
                continue;
            }
            let take = remaining.min(here.count);
            let left = here.count - take;
            *held = (left > 0).then(|| SlotStack::new(&here.item, left));
            remaining -= take;
            match draws
                .iter_mut()
                .find(|draw| draw.storage_slot == storage_slot)
            {
                Some(draw) => draw.count += take,
                None => draws.push(StorageDraw {
                    storage_slot,
                    count: take,
                }),
            }
            let filled = hotbar[hotbar_slot].as_ref().map_or(0, |held| held.count);
            hotbar[hotbar_slot] = Some(SlotStack::new(
                &wanted.item,
                (filled + take).min(wanted.count).min(MAX_STACK),
            ));
        }
    }

    // Pass 3: what no template named leaves the hotbar as overflow, read from the **pre-load**
    // hotbar — pass 2 already rewrote the slots, so reading `hotbar` here would lose the old
    // stacks instead of returning them.
    for held in before.iter().flatten() {
        if template_names(&template_slots, &held.item) {
            continue;
        }
        overflow.push(held.clone());
    }

    Some(LoadPlan {
        into_storage,
        draws,
        hotbar_after: hotbar,
        overflow,
    })
}

/// Whether an `item_crafted` take is a tier upgrade, and which tiers: the recipe id is the
/// result vest's own id (each upgrade recipe is named for the tier it makes), the result is a
/// vest above leather, and the grid held the vest one tier below. Returns
/// `(lower_tier, upper_tier)` as indices into [`VEST_IDS`]; `None` for every other craft
/// (including the base leather recipe, which has no lower vest to carry from).
pub fn upgrade_tier(
    recipe: &str,
    result_id: &str,
    inputs: &[Option<String>],
) -> Option<(usize, usize)> {
    if recipe != result_id {
        return None;
    }
    let upper = VEST_IDS.iter().position(|vest| *vest == result_id)?;
    if upper == 0 {
        return None;
    }
    let lower = upper - 1;
    inputs
        .iter()
        .flatten()
        .any(|id| id == VEST_IDS[lower])
        .then_some((lower, upper))
}

/// Map a lower vest's filled **storage** container slots onto the upgraded vest's
/// slots, as `(upper_slot, lower_slot)` pairs in lower-slot order. Storage keeps its
/// index (the upper vest's container starts at 0 and is wider). Templates are not
/// container slots any more, so they carry separately in their own store (see
/// [`templates_carry`]). `None` when the tiers do not ascend or `lower` is wider
/// than a container of `lower_banks` banks.
pub fn upgrade_carry(
    lower: &[Option<SlotStack>],
    lower_banks: u8,
    upper_banks: u8,
) -> Option<Vec<(usize, usize)>> {
    if upper_banks <= lower_banks || lower_banks == 0 {
        return None;
    }
    if lower.len() > handler_slots(lower_banks) {
        return None;
    }
    let mut carry = Vec::new();
    for (lower_slot, stack) in lower.iter().enumerate() {
        if stack.is_none() {
            continue;
        }
        carry.push((lower_slot, lower_slot));
    }
    Some(carry)
}

/// Carry a lower vest's templates onto the upgraded vest: template indices keep
/// their place in the wider upper window (the new banks start empty), padded to
/// `upper_banks * 9` entries. `None` when the tiers do not ascend or `lower` is
/// wider than a template store of `lower_banks` banks.
pub fn templates_carry(
    lower: &[Option<SlotStack>],
    lower_banks: u8,
    upper_banks: u8,
) -> Option<Vec<Option<SlotStack>>> {
    if upper_banks <= lower_banks || lower_banks == 0 {
        return None;
    }
    if lower.len() > handler_slots(lower_banks) {
        return None;
    }
    let mut carried = vec![None; handler_slots(upper_banks)];
    for (index, template) in lower.iter().enumerate() {
        carried[index] = template.clone();
    }
    Some(carried)
}

/// The container slot `swap` targets: an explicit slot in range, or the first empty slot when
/// `idx` is `None` (upstream's `-1`). `None` when nothing can be swapped.
pub fn swap_index(idx: Option<usize>, storage: &[Option<SlotStack>]) -> Option<usize> {
    match idx {
        Some(slot) if slot < storage.len() => Some(slot),
        Some(_) => None,
        None => storage.iter().position(Option::is_none),
    }
}

/// The slot a worn vest is anchored in while an action addresses it (the pin
/// has no `ItemPlace` for body slot 41): a free **main-inventory** slot
/// (9..36) when one exists, else any free slot except the selected one.
/// Main-inventory first is load-bearing, not cosmetic: `save` and `load`
/// plan from hotbar slots 0..9, so an anchored vest sitting in the hotbar
/// becomes a phantom template stack, and `load`'s planned hotbar write can
/// overwrite the anchor slot — after which restoring "the vest at the
/// anchor" moves the loaded stack to the body slot instead (measured in
/// game by the 0.1.9 chord leg). `None` when every slot is occupied or is
/// the selected one.
pub fn anchor_slot(occupied: &[u32], selected: u32) -> Option<u32> {
    (9..36)
        .find(|slot| *slot != selected && !occupied.contains(slot))
        .or_else(|| (0..36).find(|slot| *slot != selected && !occupied.contains(slot)))
}

/// The inventory slot `wear` takes its vest from: the main hand first, then the off hand,
/// then the body slot, then the first vest in slot order.
///
/// Upstream `UVVestReference.findFirstAccessible` checks the main hand, the off hand and the
/// Curios slots in that order; the body equipment slot stands in for Curios here, and
/// searching plain inventory slots is this port's extension (upstream never looks there, so
/// a carried vest loses to a worn one exactly as it would upstream).
pub fn wear_source(slots: &[(u32, SlotStack)], selected: u32) -> Option<u32> {
    let rank = |slot: u32| {
        if slot == selected {
            0
        } else if slot == OFFHAND_SLOT {
            1
        } else if slot == BODY_SLOT {
            2
        } else {
            3
        }
    };
    slots
        .iter()
        .filter(|(_, stack)| is_vest(&stack.item))
        .min_by_key(|(slot, _)| (rank(*slot), *slot))
        .map(|(slot, _)| *slot)
}

/// The registered swap keybind's id within this mod (`Registrar::register_key_mapping`).
pub const SWAP_KEY_ID: &str = "swap";

/// The swap keybind's default key (rebindable in Options > Controls).
pub const SWAP_KEY_DEFAULT: &str = "key.keyboard.v";

/// The server command a consumed swap-key click sends. `None` without a click,
/// so a held or released key never acts (fail-closed).
pub fn swap_key_command(click: bool) -> Option<String> {
    click.then(|| "/utilityvest swap 0".to_owned())
}

/// Whether a key event is a fresh press of the key a binding currently names
/// (the player's saved binding, or the declared default). Releases,
/// repeats-as-non-presses, other keys, and an unbound mapping never act.
pub fn binding_presses(binding_key: Option<&str>, event_key: &str, press: bool) -> bool {
    press && binding_key == Some(event_key)
}

/// Whether a key event is a fresh press of the key the swap binding currently
/// names (the player's saved binding, or the declared default). Releases,
/// repeats-as-non-presses, other keys, and an unbound mapping never act.
pub fn swap_key_presses(binding_key: Option<&str>, event_key: &str, press: bool) -> bool {
    binding_presses(binding_key, event_key, press)
}

/// The registered restock keybind's id within this mod (`Registrar::register_key_mapping`).
pub const RESTOCK_KEY_ID: &str = "restock";

/// The restock keybind's default key (upstream `UVKeybindManager`'s
/// `GLFW_KEY_X`; rebindable in Options > Controls).
pub const RESTOCK_KEY_DEFAULT: &str = "key.keyboard.x";

/// The server command a restock-key press sends. `None` without a press,
/// so a held or released key never acts (fail-closed), like [`swap_key_command`].
pub fn restock_key_command(press: bool) -> Option<String> {
    press.then(|| "/utilityvest restock".to_owned())
}

/// The registered save keybind's id within this mod. Upstream binds SAVE to
/// the LEFT_ALT key itself and reads digit presses while it is held, so the
/// id names a modifier chord, not a standalone key.
pub const SAVE_KEY_ID: &str = "save";

/// The save keybind's default key (upstream `UVKeybindManager`'s
/// `GLFW_KEY_LEFT_ALT`; rebindable in Options > Controls).
pub const SAVE_KEY_DEFAULT: &str = "key.keyboard.left.alt";

/// The registered load keybind's id within this mod (upstream LEFT_CONTROL,
/// the mirror of [`SAVE_KEY_ID`]).
pub const LOAD_KEY_ID: &str = "load";

/// The load keybind's default key (upstream `UVKeybindManager`'s
/// `GLFW_KEY_LEFT_CONTROL`; rebindable in Options > Controls).
pub const LOAD_KEY_DEFAULT: &str = "key.keyboard.left.control";

/// GLFW modifier bit for Control in `input_key` events (shift 1, control 2,
/// alt 4, super 8 — the encoding the screen hooks use).
pub const MODIFIER_CONTROL: u32 = 2;

/// GLFW modifier bit for Alt in `input_key` events.
pub const MODIFIER_ALT: u32 = 4;

/// The bank a digit key names: upstream reads `event.getKey() - GLFW_KEY_1`
/// and refuses rows at or past 5, so only physical `key.keyboard.1`..`.5`
/// name a bank (the layout key is deliberately not consulted).
pub fn bank_for_digit_key(key: &str) -> Option<u8> {
    match key {
        "key.keyboard.1" => Some(1),
        "key.keyboard.2" => Some(2),
        "key.keyboard.3" => Some(3),
        "key.keyboard.4" => Some(4),
        "key.keyboard.5" => Some(5),
        _ => None,
    }
}

/// The server command for a save/load chord: a bank digit pressed while its
/// modifier is held. Held means upstream's `SAVE.isDown()` (the registered
/// mapping `save_held`/`load_held` the glue reads), or — for a binding that
/// still names that modifier key — the event's own modifier bit, which is
/// the same physical fact read at the event. SAVE wins when both are held,
/// exactly upstream's `if SAVE ... else if LOAD` order. `None` for a
/// non-bank key or a bare digit with no modifier held.
pub fn save_load_key_command(
    digit_key: &str,
    modifiers: u32,
    save_binding: Option<&str>,
    load_binding: Option<&str>,
    save_held: bool,
    load_held: bool,
) -> Option<String> {
    let bank = bank_for_digit_key(digit_key)?;
    let alt_binding = save_binding.is_some_and(|binding| {
        binding == "key.keyboard.left.alt" || binding == "key.keyboard.right.alt"
    });
    let control_binding = load_binding.is_some_and(|binding| {
        binding == "key.keyboard.left.control" || binding == "key.keyboard.right.control"
    });
    let save_active = save_held || (alt_binding && modifiers & MODIFIER_ALT != 0);
    let load_active = load_held || (control_binding && modifiers & MODIFIER_CONTROL != 0);
    if save_active {
        Some(format!("/utilityvest save {bank}"))
    } else if load_active {
        Some(format!("/utilityvest load {bank}"))
    } else {
        None
    }
}

/// The filter-menu key's registration id (upstream `KEY_GUI`).
pub const GUI_KEY_ID: &str = "gui";

/// Upstream `KEY_GUI` default: GLFW key 82 (`R`), measured from the jar's
/// `UVKeybindManager.<clinit>` constants (`bipush 82`).
pub const GUI_KEY_DEFAULT: &str = "key.keyboard.r";

/// A fresh press of the gui binding opens the filter menu (the server action
/// behind `/utilityvest filters`); a release sends nothing.
pub fn gui_key_command(press: bool) -> Option<String> {
    press.then(|| "/utilityvest filters".to_owned())
}

/// Rows of the filter menu for a vest tier: one row per bank (upstream opens
/// one menu type per row count, `FILTER_MENU_ONE..FIVE`).
pub fn filter_menu_rows(banks: u8) -> Option<u8> {
    // `open_menu` takes 1..=6 rows; a vest tier has 1..=5 banks, one row each.
    (1..=5).contains(&banks).then_some(banks)
}

/// The template index of filter-menu index `index` (0-based over all banks):
/// the menu shows the whole template store, whose indices are the menu's own.
pub fn filter_menu_template_index(index: usize, banks: u8) -> Option<usize> {
    (index < handler_slots(banks)).then_some(index)
}

/// `ClickType.QUICK_MOVE`'s id in `menu_clicked`'s `mode` (shift-click):
/// the pin names it at `native_quick_move.rs:11` ("ClickType.QUICK_MOVE's
/// id in ServerboundContainerClickPacket").
pub const QUICK_MOVE_MODE: i32 = 1;

/// Whether a `menu_clicked` mode is a shift-click quick-move.
pub fn is_quick_move(mode: i32) -> bool {
    mode == QUICK_MOVE_MODE
}

/// `ClickType.SWAP`'s id (number-key / offhand-swap over a slot).
pub const SWAP_MODE: i32 = 2;

/// `ClickType.CLONE`'s id (middle-click pick in creative).
pub const CLONE_MODE: i32 = 3;

/// `ClickType.THROW`'s id (`Q` over a slot: one item, or the whole stack
/// with Control held).
pub const THROW_MODE: i32 = 4;

/// `ClickType.QUICK_CRAFT`'s id (a drag distributing the carried stack).
pub const QUICK_CRAFT_MODE: i32 = 5;

/// `ClickType.PICKUP_ALL`'s id (double-click gather).
pub const PICKUP_ALL_MODE: i32 = 6;

/// Whether a `menu_clicked` mode is a hotbar swap.
pub fn is_swap(mode: i32) -> bool {
    mode == SWAP_MODE
}

/// Whether a `menu_clicked` mode is a creative clone.
pub fn is_clone(mode: i32) -> bool {
    mode == CLONE_MODE
}

/// Whether a `menu_clicked` mode is a throw.
pub fn is_throw(mode: i32) -> bool {
    mode == THROW_MODE
}

/// Whether a `menu_clicked` mode is a quick-craft drag op.
pub fn is_drag(mode: i32) -> bool {
    mode == QUICK_CRAFT_MODE
}

/// Whether a `menu_clicked` mode is a double-click gather.
pub fn is_pickup_all(mode: i32) -> bool {
    mode == PICKUP_ALL_MODE
}

/// The stack capacity the pure rules assume for `item`: a vest stacks to
/// one, everything else to [`MAX_STACK`] (the port's existing simplification
/// for per-item limits — see the notes' clone/gather deviation).
fn stack_capacity(item: &str) -> u32 {
    if is_vest(item) { 1 } else { MAX_STACK }
}

/// Whether a SWAP click exchanges the clicked slot with the hotbar slot (or
/// off hand) named by `button` (vanilla `AbstractContainerMenu` SWAP over
/// the checked places). `clicked_player_index` is the clicked slot's player
/// inventory index when it is one (`None` for a vest-side slot): swapping a
/// slot with itself does nothing, and armour targets (36..40) are refused
/// because equippability is not a pure rule. A vest coming from the hotbar
/// may never land in a storage slot (upstream `mayPlace`); the player's own
/// slots take it as vanilla allows.
pub fn swap_plan(
    region: MenuRegion,
    slot: Option<&SlotStack>,
    other: Option<&SlotStack>,
    button: i32,
    clicked_player_index: Option<usize>,
) -> bool {
    if !(0..=8).contains(&button) && button != 40 {
        return false;
    }
    if clicked_player_index == Some(button as usize) {
        return false;
    }
    if clicked_player_index.is_some_and(|index| (36..40).contains(&index)) {
        return false;
    }
    if slot.is_none() && other.is_none() {
        return false;
    }
    match region {
        MenuRegion::Storage(_) => !other.is_some_and(|other| is_vest(&other.item)),
        MenuRegion::Inventory(_) => true,
        MenuRegion::Filter(_) => false,
    }
}

/// How many items a THROW click drops from the clicked slot: one for
/// button 0, the whole stack for button 1, with an empty cursor (vanilla
/// refuses a throw while carrying). `None` moves nothing.
pub fn throw_plan(slot: Option<&SlotStack>, button: i32, carried_empty: bool) -> Option<u32> {
    if !carried_empty {
        return None;
    }
    let slot = slot?;
    if slot.count == 0 {
        return None;
    }
    match button {
        0 => Some(1),
        1 => Some(slot.count),
        _ => None,
    }
}

/// The cursor count a CLONE click creates from the clicked slot: a full
/// stack at the item's capacity, creative players with an empty cursor
/// only (vanilla CLONE). `None` creates nothing.
pub fn clone_plan(slot: Option<&SlotStack>, creative: bool, carried_empty: bool) -> Option<u32> {
    if !creative || !carried_empty {
        return None;
    }
    let slot = slot?;
    (slot.count > 0).then_some(stack_capacity(&slot.item))
}

/// One gather move of a PICKUP_ALL plan: take `count` from snapshot slot
/// `slot` onto the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PickUpAllMove {
    pub slot: usize,
    pub count: u32,
}

/// Plan a double-click gather (vanilla PICKUP_ALL): same-item stacks walk
/// into the carried stack in menu order (button 0 forward, otherwise
/// backward), stacks already at capacity only in the second pass. A filled
/// pickable clicked slot refuses the whole click, as vanilla does, and
/// unpickable slots (filter templates, the anchored vest) never give.
pub fn pickup_all_plan(
    carried: Option<&SlotStack>,
    clicked_index: usize,
    button: i32,
    slots: &[Option<SlotStack>],
    pickable: &[bool],
) -> Vec<PickUpAllMove> {
    let Some(carried) = carried else {
        return Vec::new();
    };
    if carried.count == 0 {
        return Vec::new();
    }
    let Some(clicked) = slots.get(clicked_index) else {
        return Vec::new();
    };
    if clicked.is_some() && pickable.get(clicked_index).copied().unwrap_or(false) {
        return Vec::new();
    }
    let capacity = stack_capacity(&carried.item);
    let mut room = capacity.saturating_sub(carried.count);
    if room == 0 {
        return Vec::new();
    }
    let order: Vec<usize> = if button == 0 {
        (0..slots.len()).collect()
    } else {
        (0..slots.len()).rev().collect()
    };
    let mut taken = vec![0_u32; slots.len()];
    let mut moves = Vec::new();
    for pass in 0..2 {
        for &index in &order {
            if room == 0 {
                break;
            }
            if !pickable.get(index).copied().unwrap_or(false) {
                continue;
            }
            let Some(stack) = &slots[index] else {
                continue;
            };
            if stack.item != carried.item {
                continue;
            }
            let available = stack.count.saturating_sub(taken[index]);
            if available == 0 {
                continue;
            }
            if pass == 0 && stack.count >= stack_capacity(&stack.item) {
                continue;
            }
            let take = room.min(available);
            taken[index] += take;
            room -= take;
            moves.push(PickUpAllMove {
                slot: index,
                count: take,
            });
        }
    }
    moves
}

// Quick-craft drags (mode 5) have no pure plan in 0.1.13: no control verb
// can make the client send a multi-slot drag into a mod menu at this pin
// (it degenerates to a one-slot pickup — see the notes' per-mode table,
// `blocked(ctl-quick-craft-drag)`), so mode 5 moves nothing here.

/// One destination of a planned quick-move: put `count` into destination
/// index `dest` (an index into the destination list the caller supplies,
/// in menu order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuickMove {
    pub dest: usize,
    pub count: u32,
}

/// Plan upstream `UVInventoryMenu.quickMoveStack`'s destination loop: each
/// destination slot is tried once, in the given (menu) order — a same-item
/// stack merges up to [`MAX_STACK`], an empty slot takes a full remainder,
/// any other stack is skipped (NeoForge `insertItem` remainder semantics).
/// A vest source moves nothing (upstream returns `EMPTY` before the loop),
/// as does an empty source. Counts are conserved: the moves sum to at most
/// the source count, and what is left stays in the clicked slot.
pub fn quick_move_plan(
    source: Option<&SlotStack>,
    destinations: &[Option<SlotStack>],
) -> Vec<QuickMove> {
    let Some(source) = source else {
        return Vec::new();
    };
    if source.count == 0 || is_vest(&source.item) {
        return Vec::new();
    }
    let mut remaining = source.count;
    let mut moves = Vec::new();
    for (dest, held) in destinations.iter().enumerate() {
        if remaining == 0 {
            break;
        }
        let room = match held {
            None => MAX_STACK,
            Some(held) if held.item == source.item => MAX_STACK.saturating_sub(held.count),
            Some(_) => 0,
        };
        let take = remaining.min(room);
        if take > 0 {
            moves.push(QuickMove { dest, count: take });
            remaining -= take;
        }
    }
    moves
}

/// Which part of the filter menu a click landed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuRegion {
    /// Filter-menu slot `index` (the vest's filter half).
    Filter(usize),
    /// Storage-menu slot `index` (the vest's storage half).
    Storage(usize),
    /// A player-inventory slot of the menu (`index` is the menu slot index).
    Inventory(usize),
}

/// What one click in the filter menu does. `menu_clicked` moves nothing by
/// itself; the glue executes this plan with checked counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterClick {
    /// Nothing moves (unsupported click mode, empty-on-empty, the vest slot).
    Nothing,
    /// Write a one-count copy of the cursor stack as the filter template.
    SetTemplate {
        /// Filter-menu index to write.
        filter_index: usize,
    },
    /// Clear the filter template (empty cursor on a filled filter slot).
    ClearTemplate {
        /// Filter-menu index to clear.
        filter_index: usize,
    },
    /// The cursor holds a vest: upstream rejects it and closes the menu.
    RejectVest,
    /// Take the whole inventory slot stack onto the cursor.
    PickUp,
    /// Put the whole cursor stack into the inventory slot (merging if same item).
    PutDown,
    /// Exchange the cursor and inventory slot stacks.
    Swap,
    /// Take `amount` off the inventory slot onto an empty cursor (right click).
    PickUpHalf {
        /// How many items the half-pickup takes (half, rounded up).
        amount: u32,
    },
    /// Place one cursor item into the inventory slot (right click).
    PlaceOne,
}

/// Plan one filter-menu click. Filter slots follow upstream `UVFilterMenu`:
/// a carried stack copies one item into the slot unconsumed, a vest is
/// rejected, and an empty cursor clears the template. Inventory slots follow
/// vanilla pickup semantics (left: whole/swap; right: one/half), which the
/// player needs to load the cursor in the first place. `mode` is the click's
/// `ClickType` id: plain pickup (0) is the cursor move above; shift-click
/// (1) moves nothing between the halves (`quickMoveStack` returns `EMPTY`)
/// and clears a filter slot's template; SWAP (2) and PICKUP_ALL (6) on a
/// filter slot follow the same `clicked` branch as pickup (a vest cursor
/// simply does nothing there); CLONE/THROW/drag ops (3/4/5) on a filter
/// slot fall into `clicked`'s default branch, which clears the template.
/// Inventory-slot clicks in the other modes are handled by the shared
/// new-mode plans in the glue and answer `Nothing` here.
pub fn filter_click(
    region: MenuRegion,
    slot: Option<&SlotStack>,
    cursor: Option<&SlotStack>,
    right: bool,
    mode: i32,
) -> FilterClick {
    if is_quick_move(mode) {
        return match region {
            MenuRegion::Filter(index) if slot.is_some() => FilterClick::ClearTemplate {
                filter_index: index,
            },
            _ => FilterClick::Nothing,
        };
    }
    if is_swap(mode) || is_pickup_all(mode) {
        return match region {
            MenuRegion::Filter(index) => match cursor {
                Some(carried) if is_vest(&carried.item) => FilterClick::Nothing,
                Some(_) => FilterClick::SetTemplate {
                    filter_index: index,
                },
                None if slot.is_some() => FilterClick::ClearTemplate {
                    filter_index: index,
                },
                None => FilterClick::Nothing,
            },
            _ => FilterClick::Nothing,
        };
    }
    if is_clone(mode) || is_throw(mode) || is_drag(mode) {
        return match region {
            MenuRegion::Filter(index) if slot.is_some() => FilterClick::ClearTemplate {
                filter_index: index,
            },
            _ => FilterClick::Nothing,
        };
    }
    if mode != 0 {
        return FilterClick::Nothing;
    }
    match region {
        MenuRegion::Filter(index) => match cursor {
            Some(carried) if is_vest(&carried.item) => FilterClick::RejectVest,
            Some(_) => FilterClick::SetTemplate {
                filter_index: index,
            },
            None if slot.is_some() => FilterClick::ClearTemplate {
                filter_index: index,
            },
            None => FilterClick::Nothing,
        },
        MenuRegion::Inventory(_) => match (slot, cursor) {
            (None, None) => FilterClick::Nothing,
            (Some(in_slot), None) => {
                if right {
                    FilterClick::PickUpHalf {
                        amount: in_slot.count.div_ceil(2),
                    }
                } else {
                    FilterClick::PickUp
                }
            }
            (None, Some(_)) => {
                if right {
                    FilterClick::PlaceOne
                } else {
                    FilterClick::PutDown
                }
            }
            (Some(in_slot), Some(carried)) => {
                if in_slot.item == carried.item {
                    if right {
                        FilterClick::PlaceOne
                    } else {
                        FilterClick::PutDown
                    }
                } else {
                    FilterClick::Swap
                }
            }
        },
        MenuRegion::Storage(_) => FilterClick::Nothing,
    }
}

/// Which of the vest's two menus a use opens (upstream `UVVestItem.use`):
/// crouching opens the filter menu, standing opens the inventory (storage)
/// menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VestMenuKind {
    /// The storage/inventory menu (standing use).
    Storage,
    /// The filter menu (crouching use).
    Filters,
}

/// The menu a right-click use of a held vest opens, by sneaking state.
pub fn use_open_kind(sneaking: bool) -> VestMenuKind {
    if sneaking {
        VestMenuKind::Filters
    } else {
        VestMenuKind::Storage
    }
}

/// Rows of the storage menu for a vest tier: one row per bank (upstream opens
/// one menu type per row count, `INVENTORY_MENU_ONE..FIVE`).
pub fn storage_menu_rows(banks: u8) -> Option<u8> {
    filter_menu_rows(banks)
}

/// The container slot of storage-menu index `index` (0-based over all banks):
/// the menu shows the storage half, which is the container's first half.
pub fn storage_menu_global_slot(index: usize, banks: u8) -> Option<usize> {
    (index < handler_slots(banks)).then_some(index)
}

/// What one click in the storage menu does. `menu_clicked` moves nothing by
/// itself; the glue executes this plan with checked counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StorageClick {
    /// Nothing moves (unsupported click mode, empty-on-empty, the vest slot).
    Nothing,
    /// The cursor holds a vest: upstream `mayPlace` refuses it in a storage
    /// slot, so nothing moves and the cursor keeps the vest.
    RejectVestPlacement,
    /// Take the whole slot stack onto the cursor.
    PickUp,
    /// Put the whole cursor stack into the slot (merging if same item).
    PutDown,
    /// Exchange the cursor and slot stacks.
    Swap,
    /// Take `amount` off the slot onto an empty cursor (right click).
    PickUpHalf {
        /// How many items the half-pickup takes (half, rounded up).
        amount: u32,
    },
    /// Place one cursor item into the slot (right click).
    PlaceOne,
    /// Shift-click: move the clicked slot's whole stack toward the other
    /// side of the menu (upstream `UVInventoryMenu.quickMoveStack`). The
    /// caller plans the destinations with [`quick_move_plan`] and executes
    /// the moves checked; the cursor is not involved.
    QuickMove,
}

/// Plan one storage-menu click. Storage slots follow upstream
/// `UVInventoryMenu`'s slot handler: a vest item can never be placed there
/// (`mayPlace` refuses it); every other stack moves with vanilla pickup
/// semantics. The player's own inventory slots are vanilla slots, vest
/// included. `mode` is the click's `ClickType` id: plain pickup (0) is the
/// vanilla cursor move above, shift-click (1) plans a [`quick_move_plan`]
/// toward the other side (a vest source is refused whole, as upstream
/// returns `EMPTY` for it), and every other mode (drags included) moves
/// nothing.
pub fn storage_click(
    region: MenuRegion,
    slot: Option<&SlotStack>,
    cursor: Option<&SlotStack>,
    right: bool,
    mode: i32,
) -> StorageClick {
    if is_quick_move(mode) {
        return match slot {
            Some(stack) if !is_vest(&stack.item) && stack.count > 0 => StorageClick::QuickMove,
            _ => StorageClick::Nothing,
        };
    }
    if mode != 0 {
        return StorageClick::Nothing;
    }
    if matches!(region, MenuRegion::Storage(_))
        && cursor.is_some_and(|carried| is_vest(&carried.item))
    {
        return StorageClick::RejectVestPlacement;
    }
    match (slot, cursor) {
        (None, None) => StorageClick::Nothing,
        (Some(in_slot), None) => {
            if right {
                StorageClick::PickUpHalf {
                    amount: in_slot.count.div_ceil(2),
                }
            } else {
                StorageClick::PickUp
            }
        }
        (None, Some(_)) => {
            if right {
                StorageClick::PlaceOne
            } else {
                StorageClick::PutDown
            }
        }
        (Some(in_slot), Some(carried)) => {
            if in_slot.item == carried.item {
                if right {
                    StorageClick::PlaceOne
                } else {
                    StorageClick::PutDown
                }
            } else {
                StorageClick::Swap
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swap_key_press_matches_only_the_bound_key_on_press() {
        assert!(swap_key_presses(
            Some("key.keyboard.v"),
            "key.keyboard.v",
            true
        ));
        assert!(!swap_key_presses(
            Some("key.keyboard.v"),
            "key.keyboard.b",
            true
        ));
        assert!(!swap_key_presses(
            Some("key.keyboard.v"),
            "key.keyboard.v",
            false
        ));
        assert!(!swap_key_presses(None, "key.keyboard.v", true));
    }

    #[test]
    fn swap_key_click_sends_only_the_swap_zero_command() {
        assert_eq!(SWAP_KEY_ID, "swap");
        assert_eq!(SWAP_KEY_DEFAULT, "key.keyboard.v");
        assert_eq!(
            swap_key_command(true),
            Some("/utilityvest swap 0".to_owned())
        );
        assert_eq!(swap_key_command(false), None);
    }

    #[test]
    fn restock_key_click_sends_only_the_restock_command() {
        assert_eq!(RESTOCK_KEY_ID, "restock");
        assert_eq!(RESTOCK_KEY_DEFAULT, "key.keyboard.x");
        assert_eq!(
            restock_key_command(true),
            Some("/utilityvest restock".to_owned())
        );
        assert_eq!(restock_key_command(false), None);
    }

    // --- 0.1.9: worn-vest anchor slot preference (load/save hotbar pollution) ---
    //
    // `placed_vest` anchors a worn vest in a free slot so the pin can address
    // it. Anchoring in the hotbar (0..9) pollutes the hotbar reads `save` and
    // `load` plan from — templates gained a vest stack, and `load`'s planned
    // hotbar write overwrote the anchored vest, after which the restore moved
    // the *loaded* stack to the body slot (measured in game, 0.1.9 chord leg).
    #[test]
    fn anchor_slot_prefers_the_main_inventory_over_the_hotbar() {
        // Slot 0 free (the selected slot is 1): the anchor must still be in
        // the main inventory, never in the hotbar `save`/`load` read.
        assert_eq!(anchor_slot(&[1, 2], 1), Some(9));
        // Main inventory full: fall back to a free hotbar slot != selected.
        let main_full: Vec<u32> = (9..36).collect();
        assert_eq!(anchor_slot(&main_full, 3), Some(0));
        // The selected slot is never the anchor, even in the fallback.
        let only_selected_free: Vec<u32> = (0..36).filter(|s| *s != 7).collect();
        assert_eq!(anchor_slot(&only_selected_free, 7), None);
        assert_eq!(anchor_slot(&(0..36).collect::<Vec<_>>(), 0), None);
    }

    #[test]
    fn binding_press_matches_only_the_bound_key_on_press() {
        assert!(binding_presses(
            Some("key.keyboard.x"),
            "key.keyboard.x",
            true
        ));
        assert!(!binding_presses(
            Some("key.keyboard.x"),
            "key.keyboard.b",
            true
        ));
        assert!(!binding_presses(
            Some("key.keyboard.x"),
            "key.keyboard.x",
            false
        ));
        assert!(!binding_presses(None, "key.keyboard.x", true));
    }

    // --- 0.1.9: save/load key+number bank selection (gap 2 remainder) ---
    //
    // Upstream (`UVKeybindManager`): SAVE is itself bound to LEFT_ALT and LOAD
    // to LEFT_CONTROL; pressing digit 1..5 while SAVE `isDown()` sends
    // `SaveLoadPayload(save=true, row)`, while LOAD is held `save=false`.
    // SAVE is checked first. The digit is the physical key, not the layout key.
    const SAVE_ALT: u32 = 4;
    const LOAD_CTRL: u32 = 2;

    #[test]
    fn bank_for_digit_key_names_only_banks_one_to_five() {
        assert_eq!(bank_for_digit_key("key.keyboard.1"), Some(1));
        assert_eq!(bank_for_digit_key("key.keyboard.2"), Some(2));
        assert_eq!(bank_for_digit_key("key.keyboard.5"), Some(5));
        assert_eq!(bank_for_digit_key("key.keyboard.0"), None);
        assert_eq!(bank_for_digit_key("key.keyboard.6"), None);
        assert_eq!(bank_for_digit_key("key.keyboard.9"), None);
        assert_eq!(bank_for_digit_key("key.keyboard.x"), None);
    }

    #[test]
    fn save_load_chord_sends_the_named_bank_only_with_its_modifier() {
        // Held-mapping path (upstream `SAVE.isDown()` / `LOAD.isDown()`).
        assert_eq!(
            save_load_key_command("key.keyboard.3", 0, None, None, true, false),
            Some("/utilityvest save 3".to_owned())
        );
        assert_eq!(
            save_load_key_command("key.keyboard.2", 0, None, None, false, true),
            Some("/utilityvest load 2".to_owned())
        );
        // Neither held: a bare digit press selects a hotbar slot, nothing else.
        assert_eq!(
            save_load_key_command("key.keyboard.1", 0, None, None, false, false),
            None
        );
        // A digit past bank 5 names no bank even with a modifier held.
        assert_eq!(
            save_load_key_command("key.keyboard.9", 0, None, None, true, true),
            None
        );
    }

    #[test]
    fn save_load_chord_falls_back_to_the_modifier_bit_only_for_its_own_binding() {
        // Event modifier bits count only while the binding still names that
        // modifier key (the upstream defaults), so rebinding SAVE away from
        // Alt stops Alt+digit from saving.
        assert_eq!(
            save_load_key_command(
                "key.keyboard.1",
                SAVE_ALT,
                Some(SAVE_KEY_DEFAULT),
                Some(LOAD_KEY_DEFAULT),
                false,
                false,
            ),
            Some("/utilityvest save 1".to_owned())
        );
        assert_eq!(
            save_load_key_command(
                "key.keyboard.4",
                LOAD_CTRL,
                Some(SAVE_KEY_DEFAULT),
                Some(LOAD_KEY_DEFAULT),
                false,
                false,
            ),
            Some("/utilityvest load 4".to_owned())
        );
        assert_eq!(
            save_load_key_command(
                "key.keyboard.1",
                SAVE_ALT,
                Some("key.keyboard.y"),
                Some(LOAD_KEY_DEFAULT),
                false,
                false,
            ),
            None,
            "SAVE rebound to Y: the Alt bit alone no longer saves"
        );
        assert_eq!(SAVE_KEY_ID, "save");
        assert_eq!(SAVE_KEY_DEFAULT, "key.keyboard.left.alt");
        assert_eq!(LOAD_KEY_ID, "load");
        assert_eq!(LOAD_KEY_DEFAULT, "key.keyboard.left.control");
    }

    #[test]
    fn save_wins_over_load_when_both_modifiers_are_held() {
        // Upstream checks SAVE first (`if SAVE.isDown() ... else if LOAD`).
        assert_eq!(
            save_load_key_command("key.keyboard.2", 0, None, None, true, true),
            Some("/utilityvest save 2".to_owned())
        );
    }

    fn stack(item: &str, count: u32) -> Option<SlotStack> {
        Some(SlotStack::new(item, count))
    }

    #[test]
    fn each_tier_has_banks_times_nine_slots() {
        assert_eq!(slots_for(VEST_IDS[0]), Some(9));
        assert_eq!(slots_for(VEST_IDS[1]), Some(18));
        assert_eq!(slots_for(VEST_IDS[2]), Some(27));
        assert_eq!(slots_for(VEST_IDS[3]), Some(36));
        assert_eq!(slots_for(VEST_IDS[4]), Some(45));
        assert_eq!(slots_for("minecraft:stone"), None);
    }

    #[test]
    fn only_the_five_vest_ids_are_vests() {
        assert!(is_vest(VEST_IDS[4]));
        assert!(!is_vest("minecraft:stone"));
        assert!(!is_vest("utilityvest:utility_vest"));
    }

    #[test]
    fn bank_ranges_are_nine_slots_and_bounds_checked() {
        assert_eq!(bank_range(1, 1), Some((0, 9)));
        assert_eq!(bank_range(1, 5), Some((0, 9)));
        assert_eq!(bank_range(5, 5), Some((36, 45)));
        assert_eq!(bank_range(0, 5), None);
        assert_eq!(bank_range(6, 5), None);
    }

    #[test]
    fn empty_filters_match_everything_but_a_vest_is_never_a_filter() {
        assert!(matches_filter(&[], "minecraft:stone"));
        assert!(matches_filter(&[None, None], "minecraft:stone"));
        assert!(matches_filter(
            &[Some("minecraft:stone".into())],
            "minecraft:stone"
        ));
        assert!(!matches_filter(
            &[Some("minecraft:stone".into())],
            "minecraft:dirt"
        ));
        assert!(!matches_filter(&[Some(VEST_IDS[0].into())], VEST_IDS[0]));
    }

    #[test]
    fn restock_fills_same_item_slots_before_empty_slots() {
        let inv = [(3, SlotStack::new("minecraft:stone", 80))];
        let filters = [Some("minecraft:stone".into())];
        let storage = [stack("minecraft:stone", 10), None, None];
        assert_eq!(
            restock_plan(&inv, &filters, &storage),
            vec![
                Move {
                    inv_slot: 3,
                    vest_slot: 0,
                    count: 54,
                },
                Move {
                    inv_slot: 3,
                    vest_slot: 1,
                    count: 26,
                },
            ]
        );
    }

    #[test]
    fn restock_leaves_unmatched_stacks_and_vests_alone() {
        let inv = [
            (0, SlotStack::new("minecraft:dirt", 5)),
            (1, SlotStack::new(VEST_IDS[0], 1)),
        ];
        let filters = [Some("minecraft:stone".into())];
        let storage = [None, None];
        assert!(restock_plan(&inv, &filters, &storage).is_empty());
    }

    #[test]
    fn save_writes_the_hotbar_into_the_selected_bank() {
        let hotbar = [
            stack("minecraft:stone", 3),
            None,
            stack("minecraft:dirt", 2),
        ];
        let got = save_plan(&hotbar, 2, 3).unwrap();
        assert_eq!(got.len(), 9);
        // Templates are ids/counts in custom data, indexed by bank window only:
        // bank 2's templates start at template index 9 (no container offset).
        assert_eq!(got[0], (9, stack("minecraft:stone", 3)));
        assert_eq!(got[1], (10, None));
        assert_eq!(got[2], (11, stack("minecraft:dirt", 2)));
        assert_eq!(save_plan(&hotbar, 4, 3), None);
        assert_eq!(save_plan(&hotbar, 0, 3), None);
    }

    #[test]
    fn save_leaves_every_hotbar_slot_intact() {
        let hotbar = [
            stack("minecraft:diamond", 12),
            stack(VEST_IDS[0], 1),
            None,
            stack("minecraft:dirt", 3),
        ];
        assert!(save_source_slots(&hotbar).is_empty());
    }

    #[test]
    fn load_reads_the_bank_and_returns_the_old_hotbar_as_overflow() {
        let mut storage = vec![None; 27];
        storage[18] = stack("minecraft:stone", 5);
        let mut templates = vec![None; 9];
        templates[0] = stack("minecraft:stone", 5);
        let current = [stack("minecraft:dirt", 2), None];
        let plan = load_plan(3, 3, &storage, &templates, &current).unwrap();
        assert_eq!(plan.hotbar_after[0], stack("minecraft:stone", 5));
        assert_eq!(plan.hotbar_after[1], None);
        assert_eq!(plan.overflow, vec![SlotStack::new("minecraft:dirt", 2)]);
        assert_eq!(load_plan(4, 3, &storage, &templates, &current), None);
    }

    // --- 0.1.5: `load` follows the bank's template set, not the bank's storage ---

    /// An empty template set loads nothing: `template_names` must not inherit `restock`'s
    /// "an empty filter set matches everything", or `load` of a blank bank would empty the
    /// whole hotbar into storage.
    #[test]
    fn an_empty_template_set_names_nothing() {
        assert!(!template_names(&[], "minecraft:stone"));
        assert!(!template_names(&[None, None], "minecraft:stone"));
        assert!(template_names(
            &[None, stack("minecraft:stone", 3)],
            "minecraft:stone"
        ));
        assert!(!template_names(&[stack(VEST_IDS[0], 1)], VEST_IDS[0]));
    }

    /// The gap-8 case: a leather vest whose bank-1 template names dirt, with seven dirt in
    /// **storage bank 2** and seven stone in the hotbar. `load 1` must put seven dirt in the
    /// hotbar (a template-driven pull from storage across banks) and return the stone as
    /// overflow. The pre-0.1.5 rule read bank 1's own storage, which is empty.
    #[test]
    fn load_pulls_the_template_count_out_of_storage_across_banks() {
        let mut storage = vec![None; 18];
        storage[9] = stack("minecraft:dirt", 7);
        let mut templates = vec![None; 9];
        templates[0] = stack("minecraft:dirt", 7);
        let current = [stack("minecraft:stone", 7)];
        let plan = load_plan(1, 2, &storage, &templates, &current).unwrap();
        assert_eq!(plan.hotbar_after[0], stack("minecraft:dirt", 7));
        assert_eq!(plan.hotbar_after[1], None);
        assert_eq!(
            plan.overflow,
            vec![SlotStack::new("minecraft:stone", 7)],
            "storage holds no stone, so the old hotbar stone cannot be banked and must be returned"
        );
    }

    /// A hotbar stack the template names is banked **first**, then pulled back — upstream's
    /// hotbar-first pass. The net hotbar keeps the stack and the count is conserved.
    #[test]
    fn load_banks_a_matching_hotbar_stack_before_it_pulls() {
        let storage = vec![None; 9];
        let mut templates = vec![None; 9];
        templates[2] = stack("minecraft:dirt", 5);
        let current = [stack("minecraft:dirt", 5)];
        let plan = load_plan(1, 1, &storage, &templates, &current).unwrap();
        assert_eq!(
            plan.into_storage,
            vec![HotbarToStorage {
                hotbar_slot: 0,
                storage_slot: 0,
                count: 5,
            }],
            "the matching hotbar stack is banked into the bank's first free storage slot"
        );
        assert_eq!(
            plan.draws,
            vec![StorageDraw {
                storage_slot: 0,
                count: 5,
            }],
            "the template then draws that banked count back out"
        );
        assert_eq!(plan.hotbar_after[2], stack("minecraft:dirt", 5));
        assert_eq!(plan.hotbar_after[0], None);
        assert!(
            plan.overflow.is_empty(),
            "the template named it, so it is not overflow"
        );
    }

    /// A template part-filled by storage draws what is there and no more; the rest of the
    /// hotbar it occupied stays empty rather than borrowing another item.
    #[test]
    fn load_draws_only_what_storage_holds_of_the_template_item() {
        let mut storage = vec![None; 9];
        storage[3] = stack("minecraft:dirt", 2);
        storage[4] = stack("minecraft:stone", 9);
        let mut templates = vec![None; 9];
        templates[0] = stack("minecraft:dirt", 7);
        let plan = load_plan(1, 1, &storage, &templates, &[]).unwrap();
        assert_eq!(plan.hotbar_after[0], stack("minecraft:dirt", 2));
        assert_eq!(
            plan.draws,
            vec![StorageDraw {
                storage_slot: 3,
                count: 2,
            }]
        );
    }

    /// Template positions decide the hotbar positions: slot 4's template lands in hotbar slot 4
    /// even when storage holds that item in an earlier slot.
    #[test]
    fn load_places_each_template_in_its_own_hotbar_slot() {
        let mut storage = vec![None; 9];
        storage[0] = stack("minecraft:dirt", 4);
        let mut templates = vec![None; 9];
        templates[4] = stack("minecraft:dirt", 4);
        let plan = load_plan(1, 1, &storage, &templates, &[]).unwrap();
        assert_eq!(plan.hotbar_after[4], stack("minecraft:dirt", 4));
        assert_eq!(plan.hotbar_after[0], None);
    }

    /// Bank 5 of a netherite vest is still its own window: its templates are the nine template
    /// indices `template_slot(5, ..)` names (36..45 in template space) and its storage is
    /// 36..45 in container space. The caller slices the bank's template window, as
    /// `support::load` does with the templates it reads, so `load_plan` sees nine templates
    /// whichever bank is asked for.
    #[test]
    fn load_of_bank_five_reads_its_own_template_and_storage_windows() {
        let mut storage = vec![None; 45];
        storage[40] = stack("minecraft:dirt", 3);
        let mut templates = vec![None; 9];
        templates[0] = stack("minecraft:dirt", 3);
        let plan = load_plan(5, 5, &storage, &templates, &[]).unwrap();
        assert_eq!(plan.hotbar_after[0], stack("minecraft:dirt", 3));
        assert_eq!(
            plan.draws,
            vec![StorageDraw {
                storage_slot: 40,
                count: 3,
            }]
        );
        assert_eq!(load_plan(6, 5, &storage, &templates, &[]), None);
    }

    /// A named bank's window is what `load` restores: bank 2's templates are the nine
    /// indices `template_slot(2, ..)` names (9..18), never bank 1's. The pre-fix caller
    /// handed `load_plan` the whole `banks * 9` store, so `load 2` silently restored
    /// bank 1's templates (found in game, 2026-12-16).
    #[test]
    fn bank_templates_slice_the_named_banks_window() {
        let mut templates = vec![None; 18];
        templates[10] = stack("minecraft:dirt", 2);
        let bank2 = bank_templates(2, 2, &templates);
        assert_eq!(bank2.len(), HOTBAR_SLOTS);
        assert_eq!(bank2[1], stack("minecraft:dirt", 2));
        assert!(
            bank_templates(1, 2, &templates).iter().all(Option::is_none),
            "bank 1's window is empty: a load 1 must not see bank 2's dirt"
        );
    }

    #[test]
    fn swap_uses_an_explicit_slot_or_the_first_empty_one() {
        let storage = [
            stack("minecraft:stone", 1),
            None,
            stack("minecraft:dirt", 2),
        ];
        assert_eq!(swap_index(Some(2), &storage), Some(2));
        assert_eq!(swap_index(None, &storage), Some(1));
        assert_eq!(swap_index(Some(3), &storage), None);
        assert_eq!(swap_index(None, &[stack("minecraft:stone", 1)]), None);
    }

    // --- 0.1.14: templates are ids/counts in custom data, never container slots ---

    #[test]
    fn each_tier_registers_storage_slots_only_never_template_slots() {
        // The registered `minecraft:container` holds REAL storage stacks only.
        // Templates live as ids/counts in the vest's custom data, so destroying
        // a dropped vest can never spill a template as a minted item (#1880).
        for (id, banks) in VEST_IDS.iter().zip(BANKS.iter()) {
            assert_eq!(
                container_slot_count(id),
                Some(u32::from(*banks) * HOTBAR_SLOTS as u32),
                "tier {id} registers its storage slots and no template slots"
            );
            assert_eq!(container_slot_count(id), slots_for(id));
        }
        assert_eq!(container_slot_count("minecraft:stone"), None);
    }

    #[test]
    fn template_indices_are_bank_windows_in_their_own_store() {
        // Storage container slots (0..banks*9) and template indices (0..banks*9)
        // are the same numbering in two disjoint stores: writing a template can
        // never occupy or withdraw a container slot.
        assert_eq!(storage_slot(1, 0, 1), Some(0));
        assert_eq!(storage_slot(1, 8, 1), Some(8));
        assert_eq!(template_slot(1, 0, 1), Some(0));
        assert_eq!(template_slot(1, 8, 1), Some(8));
        // Bank 2 of 3: storage 9..18, templates 9..18 (in the template store).
        assert_eq!(storage_slot(2, 0, 3), Some(9));
        assert_eq!(template_slot(2, 0, 3), Some(9));
        assert_eq!(template_slot(3, 8, 3), Some(26));
        assert_eq!(template_slot(0, 0, 3), None);
        assert_eq!(template_slot(4, 0, 3), None);
    }

    #[test]
    fn save_writes_templates_by_index_and_consumes_no_hotbar_slot() {
        let hotbar = [stack("minecraft:dirt", 4), None, None];
        let writes = save_plan(&hotbar, 1, 1).unwrap();
        assert_eq!(writes[0], (0, stack("minecraft:dirt", 4)));
        assert!(save_source_slots(&hotbar).is_empty());
    }

    #[test]
    fn filter_ids_are_read_from_the_templates_only() {
        let mut templates = vec![None; 9];
        templates[0] = stack("minecraft:dirt", 2);
        let mut storage = vec![None; 9];
        storage[0] = stack("minecraft:stone", 5);
        assert_eq!(
            filter_ids_of(&templates)[0],
            Some("minecraft:dirt".to_owned())
        );
        assert_eq!(filter_ids_of(&templates)[1], None);
        // Storage is never a filter source: its stone names no template.
        assert_eq!(storage[0], stack("minecraft:stone", 5));
        assert_eq!(storage[1], None);
    }

    /// The higher tiers are the artefact's headline content: `maxBanks` 1..5 gives
    /// 9/18/27/36/45 storage slots and the same number of template indices in their
    /// own store. Bank 5 of a netherite vest is storage 36..45 and templates 36..45 —
    /// same numbering, disjoint stores, so a bank-5 template is not in bank 1's window
    /// and never occupies a container slot.
    #[test]
    fn bank_five_maps_to_its_own_storage_and_template_windows() {
        let netherite = VEST_IDS[4];
        assert_eq!(container_slot_count(netherite), Some(45));
        assert_eq!(storage_slot(5, 0, 5), Some(36));
        assert_eq!(storage_slot(5, 8, 5), Some(44));
        assert_eq!(template_slot(5, 0, 5), Some(36));
        assert_eq!(template_slot(5, 8, 5), Some(44));
        // `save 5` writes templates into that template window, not bank 1's.
        let hotbar = [stack("minecraft:dirt", 2), None, None];
        let writes = save_plan(&hotbar, 5, 5).unwrap();
        assert_eq!(writes[0], (36, stack("minecraft:dirt", 2)));
        assert_eq!(writes[8], (44, None));
        // `filter_ids_of` reads the templates, so the bank-5 template is a restock
        // filter while the storage slot at the same index stays real and separate.
        let mut templates = vec![None; 45];
        templates[36] = stack("minecraft:dirt", 2);
        let mut storage = vec![None; 45];
        storage[36] = stack("minecraft:stone", 7);
        let filters = filter_ids_of(&templates);
        assert_eq!(filters[36], Some("minecraft:dirt".to_owned()));
        assert_eq!(storage.len(), 45);
        assert_eq!(storage[36], stack("minecraft:stone", 7));
    }

    // --- 0.1.6: atomic transfers (#1880 item 5) — receiving capacity is a pure rule ---

    /// A full main inventory (36 slots) offers a new item no room at all, so a `take`
    /// must be refused before anything is extracted: extracting first and giving second
    /// would strand the extracted stack on the ground or lose it.
    #[test]
    fn a_full_inventory_cannot_receive_the_take_count() {
        let full: Vec<Option<SlotStack>> = (0..36)
            .map(|_| stack("minecraft:stone", MAX_STACK))
            .collect();
        assert_eq!(receive_capacity(&full, "minecraft:dirt"), 0);
        assert!(
            !can_receive(&full, &[SlotStack::new("minecraft:dirt", 7)]),
            "7 dirt cannot be received by a full inventory"
        );
        assert!(can_receive(&full, &[]), "receiving nothing always fits");
    }

    /// Capacity is matching-stack headroom plus empty slots at `MAX_STACK` each; a
    /// destination that fills mid-transfer receives only part, so the all-or-nothing
    /// check must refuse the whole count rather than deliver a partial stack.
    #[test]
    fn receive_capacity_counts_matching_headroom_and_empty_slots() {
        let mut slots: Vec<Option<SlotStack>> = (0..36)
            .map(|_| stack("minecraft:stone", MAX_STACK))
            .collect();
        slots[0] = stack("minecraft:dirt", 60);
        assert_eq!(receive_capacity(&slots, "minecraft:dirt"), 4);
        assert!(
            !can_receive(&slots, &[SlotStack::new("minecraft:dirt", 7)]),
            "headroom 4 cannot receive a take of 7 whole"
        );
        assert!(
            can_receive(&slots, &[SlotStack::new("minecraft:dirt", 4)]),
            "headroom 4 receives exactly 4"
        );
        slots[1] = None;
        assert_eq!(receive_capacity(&slots, "minecraft:dirt"), 4 + MAX_STACK);
        assert!(
            can_receive(&slots, &[SlotStack::new("minecraft:dirt", 7)]),
            "one empty slot makes room for the whole take"
        );
    }

    /// Sequential receives compete for the same headroom: two stacks that each fit
    /// alone need not fit together, and `load`'s overflow check must account for all.
    #[test]
    fn can_receive_simulates_sequential_stacks() {
        let mut slots: Vec<Option<SlotStack>> = vec![None; 36];
        slots[0] = stack("minecraft:dirt", 60);
        for slot in slots.iter_mut().skip(1) {
            *slot = stack("minecraft:stone", MAX_STACK);
        }
        // Only 4 dirt headroom exists: dirt 4 fits, then a second dirt stack does not.
        assert!(can_receive(&slots, &[SlotStack::new("minecraft:dirt", 4)]));
        assert!(
            !can_receive(
                &slots,
                &[
                    SlotStack::new("minecraft:dirt", 4),
                    SlotStack::new("minecraft:dirt", 1),
                ]
            ),
            "the second stack needs the headroom the first one consumed"
        );
        assert!(
            !can_receive(&slots, &[SlotStack::new("minecraft:dirt", 65)]),
            "65 dirt needs a second empty slot, and there is none"
        );
    }

    /// Save conservation (#1880): writing the hotbar templates must not change the
    /// withdrawable storage at all — templates are ids/counts in custom data, in a
    /// store disjoint from the container, so `take` after `save` can never mint a
    /// copy and destroying the vest spills no template.
    #[test]
    fn save_templates_leave_withdrawable_storage_unchanged() {
        let mut storage: Vec<Option<SlotStack>> = vec![None; 9];
        storage[0] = stack("minecraft:stone", 32);
        let storage_before = storage.clone();
        let mut templates: Vec<Option<SlotStack>> = vec![None; 9];
        let hotbar = [
            stack("minecraft:diamond", 12),
            None,
            stack("minecraft:dirt", 3),
        ];
        let writes = save_plan(&hotbar, 1, 1).unwrap();
        for (index, stack) in writes {
            templates[index] = stack;
        }
        assert_eq!(
            storage, storage_before,
            "save wrote templates only; withdrawable storage is unchanged"
        );
        let filters = filter_ids_of(&templates);
        assert_eq!(filters[0], Some("minecraft:diamond".to_owned()));
        assert_eq!(filters[1], None);
        assert_eq!(filters[2], Some("minecraft:dirt".to_owned()));
        let withdrawable: u32 = storage.iter().flatten().map(|stack| stack.count).sum();
        assert_eq!(
            withdrawable, 32,
            "only the pre-stored stone is withdrawable"
        );
    }

    /// `load` must refuse before writing anything when its overflow cannot fit the
    /// post-load inventory: the plan's hotbar replaces slots 0..9, so the room for the
    /// returned old stacks is what remains after that replacement.
    #[test]
    fn load_overflow_must_fit_the_post_load_inventory() {
        let mut storage = vec![None; 9];
        storage[0] = stack("minecraft:dirt", 7);
        let mut templates = vec![None; 9];
        templates[0] = stack("minecraft:dirt", 7);
        let current = [stack("minecraft:stone", 7)];
        let plan = load_plan(1, 1, &storage, &templates, &current).unwrap();
        assert_eq!(plan.overflow, vec![SlotStack::new("minecraft:stone", 7)]);
        // Post-load main inventory: the planned hotbar (dirt 7 in slot 0, the other
        // eight hotbar slots filled with full stone stacks) and 27 more full stone
        // slots. The stone overflow finds no headroom and no empty slot, so it does
        // not fit.
        assert_eq!(plan.hotbar_after[0], stack("minecraft:dirt", 7));
        let mut post: Vec<Option<SlotStack>> = (0..36)
            .map(|_| stack("minecraft:stone", MAX_STACK))
            .collect();
        post[0] = stack("minecraft:dirt", 7);
        assert!(
            !can_receive(&post, &plan.overflow),
            "a full post-load inventory cannot receive the overflow, so load must refuse whole"
        );
        post[9] = None;
        assert!(
            can_receive(&post, &plan.overflow),
            "one empty post-load slot receives the overflow whole"
        );
    }

    // --- 0.1.7: tier upgrade carries the container (gap 4) ---

    #[test]
    fn upgrade_carry_keeps_storage_indices() {
        // Leather (1 bank): storage slot 0 holds dirt. Storage keeps its index on
        // the wider upper vest; templates ride their own store (see below).
        let mut lower: Vec<Option<SlotStack>> = vec![None; 9];
        lower[0] = stack("minecraft:dirt", 7);
        lower[8] = stack("minecraft:stone", 3);
        assert_eq!(upgrade_carry(&lower, 1, 2), Some(vec![(0, 0), (8, 8)]));
        // An empty lower vest carries nothing.
        let empty: Vec<Option<SlotStack>> = vec![None; 9];
        assert_eq!(upgrade_carry(&empty, 1, 2), Some(Vec::new()));
    }

    #[test]
    fn templates_carry_keeps_template_indices_into_the_wider_window() {
        // Leather templates at indices 0 and 8 ride onto the iron vest at the same
        // template indices; the new bank's window (9..18) starts empty.
        let mut lower: Vec<Option<SlotStack>> = vec![None; 9];
        lower[0] = stack("minecraft:stone", 3);
        lower[8] = stack("minecraft:diamond", 1);
        let carried = templates_carry(&lower, 1, 2).unwrap();
        assert_eq!(carried.len(), 18);
        assert_eq!(carried[0], stack("minecraft:stone", 3));
        assert_eq!(carried[8], stack("minecraft:diamond", 1));
        assert_eq!(carried[9], None);
        assert_eq!(carried[17], None);
        // An empty lower vest carries an all-empty upper window.
        let empty: Vec<Option<SlotStack>> = vec![None; 9];
        assert_eq!(templates_carry(&empty, 1, 2), Some(vec![None; 18]));
    }

    #[test]
    fn upgrade_carry_refuses_non_ascending_tiers_and_foreign_widths() {
        let lower: Vec<Option<SlotStack>> = vec![None; 9];
        assert_eq!(upgrade_carry(&lower, 1, 1), None);
        assert_eq!(upgrade_carry(&lower, 2, 1), None);
        // Wider than a 1-bank container (9 slots): not this tier's container.
        let wide: Vec<Option<SlotStack>> = vec![None; 10];
        assert_eq!(upgrade_carry(&wide, 1, 2), None);
        assert_eq!(templates_carry(&lower, 1, 1), None);
        assert_eq!(templates_carry(&lower, 2, 1), None);
        assert_eq!(templates_carry(&wide, 1, 2), None);
        assert_eq!(templates_carry(&lower, 0, 2), None);
    }

    #[test]
    fn upgrade_tier_recognizes_only_the_consecutive_upgrade_craft() {
        let leather = Some(VEST_IDS[0].to_owned());
        let inputs = [None, leather.clone(), None];
        assert_eq!(
            upgrade_tier(VEST_IDS[1], VEST_IDS[1], &inputs),
            Some((0, 1)),
            "iron recipe, iron result, leather centre"
        );
        // The base leather recipe has no lower vest.
        assert_eq!(upgrade_tier(VEST_IDS[0], VEST_IDS[0], &inputs), None);
        // A wrong centre (a stick where the previous vest belongs) is not an upgrade.
        let stick = [Some("minecraft:stick".to_owned())];
        assert_eq!(upgrade_tier(VEST_IDS[1], VEST_IDS[1], &stick), None);
        // A recipe/result mismatch is not an upgrade either.
        assert_eq!(upgrade_tier(VEST_IDS[2], VEST_IDS[1], &inputs), None);
        // The last step of the chain works the same way.
        let diamond = [Some(VEST_IDS[3].to_owned())];
        assert_eq!(
            upgrade_tier(VEST_IDS[4], VEST_IDS[4], &diamond),
            Some((3, 4))
        );
        // A non-vest result never upgrades.
        assert_eq!(
            upgrade_tier("minecraft:stone", "minecraft:stone", &inputs),
            None
        );
    }

    #[test]
    fn restock_matches_the_filter_set_independently_of_what_is_stored() {
        let inv = [
            (0, SlotStack::new("minecraft:dirt", 3)),
            (1, SlotStack::new("minecraft:stone", 4)),
        ];
        let filters = [Some("minecraft:dirt".to_owned())];
        let storage = [stack("minecraft:stone", 1), None];
        assert_eq!(
            restock_plan(&inv, &filters, &storage),
            vec![Move {
                inv_slot: 0,
                vest_slot: 1,
                count: 3,
            }]
        );
    }

    fn dirt(count: u32) -> SlotStack {
        SlotStack::new("minecraft:dirt", count)
    }

    fn stone(count: u32) -> SlotStack {
        SlotStack::new("minecraft:stone", count)
    }

    #[test]
    fn gui_key_press_opens_filters_and_release_sends_nothing() {
        assert_eq!(
            gui_key_command(true).as_deref(),
            Some("/utilityvest filters")
        );
        assert_eq!(gui_key_command(false), None);
    }

    #[test]
    fn filter_menu_rows_follow_the_bank_count() {
        assert_eq!(filter_menu_rows(1), Some(1));
        assert_eq!(filter_menu_rows(5), Some(5));
        assert_eq!(filter_menu_rows(0), None);
        assert_eq!(filter_menu_rows(6), None);
        assert_eq!(filter_menu_template_index(0, 1), Some(0));
        assert_eq!(filter_menu_template_index(8, 1), Some(8));
        assert_eq!(filter_menu_template_index(9, 1), None);
        assert_eq!(filter_menu_template_index(44, 5), Some(44));
    }

    #[test]
    fn a_carried_stack_copies_one_template_into_a_filter_slot() {
        let cursor = dirt(5);
        assert_eq!(
            filter_click(MenuRegion::Filter(0), None, Some(&cursor), false, 0),
            FilterClick::SetTemplate { filter_index: 0 }
        );
        let filled = stone(1);
        assert_eq!(
            filter_click(MenuRegion::Filter(3), Some(&filled), Some(&cursor), true, 0),
            FilterClick::SetTemplate { filter_index: 3 }
        );
    }

    #[test]
    fn a_vest_on_the_cursor_is_rejected_and_an_empty_cursor_clears() {
        let vest = SlotStack::new("utilityvest:leather_utility_vest", 1);
        assert_eq!(
            filter_click(MenuRegion::Filter(0), None, Some(&vest), false, 0),
            FilterClick::RejectVest
        );
        let filled = dirt(1);
        assert_eq!(
            filter_click(MenuRegion::Filter(2), Some(&filled), None, false, 0),
            FilterClick::ClearTemplate { filter_index: 2 }
        );
        assert_eq!(
            filter_click(MenuRegion::Filter(2), None, None, false, 0),
            FilterClick::Nothing
        );
    }

    #[test]
    fn inventory_clicks_follow_vanilla_pickup_semantics() {
        let slot = dirt(5);
        let cursor = stone(3);
        assert_eq!(
            filter_click(MenuRegion::Inventory(300), Some(&slot), None, false, 0),
            FilterClick::PickUp
        );
        assert_eq!(
            filter_click(MenuRegion::Inventory(300), None, Some(&slot), false, 0),
            FilterClick::PutDown
        );
        assert_eq!(
            filter_click(
                MenuRegion::Inventory(300),
                Some(&slot),
                Some(&cursor),
                false,
                0
            ),
            FilterClick::Swap
        );
        let same = dirt(3);
        assert_eq!(
            filter_click(
                MenuRegion::Inventory(300),
                Some(&slot),
                Some(&same),
                false,
                0
            ),
            FilterClick::PutDown
        );
    }

    #[test]
    fn right_clicks_place_one_or_pick_up_half() {
        let slot = dirt(5);
        let cursor = stone(3);
        assert_eq!(
            filter_click(MenuRegion::Inventory(300), None, Some(&cursor), true, 0),
            FilterClick::PlaceOne
        );
        assert_eq!(
            filter_click(MenuRegion::Inventory(300), Some(&slot), None, true, 0),
            FilterClick::PickUpHalf { amount: 3 }
        );
        let four = dirt(4);
        assert_eq!(
            filter_click(MenuRegion::Inventory(300), Some(&four), None, true, 0),
            FilterClick::PickUpHalf { amount: 2 }
        );
        assert_eq!(
            filter_click(
                MenuRegion::Inventory(300),
                Some(&slot),
                Some(&cursor),
                true,
                0
            ),
            FilterClick::Swap
        );
    }

    #[test]
    fn swap_pickup_all_and_other_modes_follow_the_filter_branch() {
        // Upstream UVFilterMenu.clicked handles SWAP/PICKUP/PICKUP_ALL in its
        // filter branch (a carried stack copies a template, an empty cursor
        // clears) and every other mode falls into the default branch, which
        // clears the slot. Inventory slots stay with the shared new-mode plans
        // in the glue, so filter_click still answers Nothing there.
        let slot = dirt(5);
        assert_eq!(
            filter_click(MenuRegion::Filter(0), None, Some(&slot), false, SWAP_MODE),
            FilterClick::SetTemplate { filter_index: 0 }
        );
        assert_eq!(
            filter_click(
                MenuRegion::Filter(0),
                None,
                Some(&slot),
                false,
                PICKUP_ALL_MODE
            ),
            FilterClick::SetTemplate { filter_index: 0 }
        );
        let vest = SlotStack::new("utilityvest:leather_utility_vest", 1);
        assert_eq!(
            filter_click(MenuRegion::Filter(0), None, Some(&vest), false, SWAP_MODE),
            FilterClick::Nothing
        );
        let filled = dirt(1);
        assert_eq!(
            filter_click(
                MenuRegion::Filter(2),
                Some(&filled),
                None,
                false,
                PICKUP_ALL_MODE
            ),
            FilterClick::ClearTemplate { filter_index: 2 }
        );
        for mode in [CLONE_MODE, THROW_MODE, QUICK_CRAFT_MODE] {
            assert_eq!(
                filter_click(MenuRegion::Filter(2), Some(&filled), None, false, mode),
                FilterClick::ClearTemplate { filter_index: 2 },
                "mode {mode}"
            );
            assert_eq!(
                filter_click(MenuRegion::Filter(2), None, None, false, mode),
                FilterClick::Nothing,
                "mode {mode} on an empty slot"
            );
        }
        assert_eq!(
            filter_click(
                MenuRegion::Inventory(300),
                Some(&slot),
                None,
                false,
                SWAP_MODE
            ),
            FilterClick::Nothing
        );
    }

    #[test]
    fn storage_menu_rows_and_slots_follow_the_bank_count() {
        assert_eq!(storage_menu_rows(1), Some(1));
        assert_eq!(storage_menu_rows(5), Some(5));
        assert_eq!(storage_menu_rows(0), None);
        assert_eq!(storage_menu_rows(6), None);
        // The storage half comes first: menu index == container slot.
        assert_eq!(storage_menu_global_slot(0, 1), Some(0));
        assert_eq!(storage_menu_global_slot(8, 1), Some(8));
        assert_eq!(storage_menu_global_slot(9, 1), None);
        assert_eq!(storage_menu_global_slot(44, 5), Some(44));
        assert_eq!(storage_menu_global_slot(45, 5), None);
    }

    #[test]
    fn use_opens_storage_standing_and_filters_crouching() {
        assert_eq!(use_open_kind(false), VestMenuKind::Storage);
        assert_eq!(use_open_kind(true), VestMenuKind::Filters);
    }

    #[test]
    fn storage_clicks_move_stacks_like_vanilla() {
        let banked = dirt(7);
        let carried = stone(6);
        assert_eq!(
            storage_click(MenuRegion::Storage(0), Some(&banked), None, false, 0),
            StorageClick::PickUp
        );
        assert_eq!(
            storage_click(MenuRegion::Storage(1), None, Some(&carried), false, 0),
            StorageClick::PutDown
        );
        assert_eq!(
            storage_click(
                MenuRegion::Storage(0),
                Some(&banked),
                Some(&carried),
                false,
                0
            ),
            StorageClick::Swap
        );
        let same = dirt(3);
        assert_eq!(
            storage_click(MenuRegion::Storage(0), Some(&banked), Some(&same), false, 0),
            StorageClick::PutDown
        );
        assert_eq!(
            storage_click(MenuRegion::Storage(0), Some(&banked), None, true, 0),
            StorageClick::PickUpHalf { amount: 4 }
        );
        assert_eq!(
            storage_click(MenuRegion::Storage(1), None, Some(&carried), true, 0),
            StorageClick::PlaceOne
        );
        assert_eq!(
            storage_click(MenuRegion::Storage(1), None, Some(&carried), false, 2),
            StorageClick::Nothing
        );
    }

    #[test]
    fn a_vest_cursor_is_refused_by_storage_slots_but_not_by_the_inventory() {
        let vest = SlotStack::new("utilityvest:leather_utility_vest", 1);
        let banked = dirt(7);
        assert_eq!(
            storage_click(MenuRegion::Storage(0), None, Some(&vest), false, 0),
            StorageClick::RejectVestPlacement
        );
        assert_eq!(
            storage_click(MenuRegion::Storage(0), Some(&banked), Some(&vest), true, 0),
            StorageClick::RejectVestPlacement
        );
        // The player's own inventory slots are vanilla slots: a vest may be
        // put down there (upstream `mayPlace` guards only the vest slots).
        assert_eq!(
            storage_click(MenuRegion::Inventory(300), None, Some(&vest), false, 0),
            StorageClick::PutDown
        );
    }

    // --- 0.1.12: shift-click quick-move (upstream `UVInventoryMenu.quickMoveStack`) ---
    //
    // Upstream tries destination slots once each, in menu order, merging into a
    // same-item stack or filling an empty slot (insertItem remainder semantics),
    // and refuses a vest source outright. The filter menu's quickMoveStack is
    // EMPTY unconditionally, and its clicked() default clears a filter slot.

    #[test]
    fn quick_move_mode_is_click_type_one() {
        assert_eq!(QUICK_MOVE_MODE, 1);
        assert!(is_quick_move(QUICK_MOVE_MODE));
        assert!(!is_quick_move(0));
        assert!(!is_quick_move(2));
    }

    #[test]
    fn quick_move_plans_a_whole_stack_into_the_first_free_destination() {
        let source = stone(6);
        let destinations = [None, None];
        assert_eq!(
            quick_move_plan(Some(&source), &destinations),
            vec![QuickMove { dest: 0, count: 6 }]
        );
    }

    #[test]
    fn quick_move_merges_then_fills_in_destination_order() {
        // Slot order is tried once each: the same-item partial first, then the
        // empty slot takes what is left.
        let source = stone(10);
        let destinations = [
            stack("minecraft:stone", 60),
            None,
            stack("minecraft:dirt", 3),
        ];
        assert_eq!(
            quick_move_plan(Some(&source), &destinations),
            vec![
                QuickMove { dest: 0, count: 4 },
                QuickMove { dest: 1, count: 6 },
            ]
        );
        // An empty slot ahead of a partial fills first (no merge-first pass,
        // unlike restock): upstream iterates slots in order.
        let destinations = [None, stack("minecraft:stone", 60)];
        assert_eq!(
            quick_move_plan(Some(&source), &destinations),
            vec![QuickMove { dest: 0, count: 10 }]
        );
    }

    #[test]
    fn quick_move_refuses_a_vest_source_and_moves_nothing_else() {
        let vest = SlotStack::new(VEST_IDS[0], 1);
        assert!(quick_move_plan(Some(&vest), &[None]).is_empty());
        assert!(quick_move_plan(None, &[None]).is_empty());
        let stone_stack = stone(5);
        assert!(quick_move_plan(Some(&stone_stack), &[stack("minecraft:dirt", 2)]).is_empty());
    }

    #[test]
    fn shift_clicks_in_the_storage_menu_plan_a_quick_move() {
        let loose = stone(6);
        assert_eq!(
            storage_click(
                MenuRegion::Inventory(300),
                Some(&loose),
                None,
                false,
                QUICK_MOVE_MODE
            ),
            StorageClick::QuickMove
        );
        let banked = dirt(7);
        assert_eq!(
            storage_click(
                MenuRegion::Storage(0),
                Some(&banked),
                None,
                false,
                QUICK_MOVE_MODE
            ),
            StorageClick::QuickMove
        );
        // A vest shift-clicked out of the inventory is refused whole (upstream
        // returns EMPTY for a vest source): nothing is planned to move.
        let vest = SlotStack::new(VEST_IDS[0], 1);
        assert_eq!(
            storage_click(
                MenuRegion::Inventory(300),
                Some(&vest),
                None,
                false,
                QUICK_MOVE_MODE
            ),
            StorageClick::Nothing
        );
        // Non-shift modes are unchanged: plain pickup still picks up.
        assert_eq!(
            storage_click(MenuRegion::Inventory(300), Some(&loose), None, false, 0),
            StorageClick::PickUp
        );
    }

    #[test]
    fn shift_clicks_in_the_filter_menu_move_nothing_but_clear_a_template() {
        // Inventory side: upstream quickMoveStack is EMPTY — nothing moves.
        let loose = stone(6);
        assert_eq!(
            filter_click(
                MenuRegion::Inventory(300),
                Some(&loose),
                None,
                false,
                QUICK_MOVE_MODE
            ),
            FilterClick::Nothing
        );
        // Filter side: upstream clicked()'s default branch clears the slot.
        let template = dirt(1);
        assert_eq!(
            filter_click(
                MenuRegion::Filter(2),
                Some(&template),
                None,
                false,
                QUICK_MOVE_MODE
            ),
            FilterClick::ClearTemplate { filter_index: 2 }
        );
    }

    // --- 0.1.13: remaining vanilla click modes (SWAP/THROW/CLONE/PICKUP_ALL/drag) ---
    //
    // Vanilla `AbstractContainerMenu.clicked` semantics over the same checked
    // moves, as mirrored by the pin's menu engine: SWAP exchanges the clicked
    // slot with a hotbar slot (button 0..8) or the off hand (40); THROW drops
    // one (button 0) or the whole stack (button 1) from the clicked slot with
    // an empty cursor; CLONE fills the cursor at max stack in creative only;
    // PICKUP_ALL gathers same-item stacks into the carried stack (a filled
    // clicked slot refuses); a drag distributes the carried stack over the
    // dragged slots (split / one-per-slot / creative fill).

    #[test]
    fn click_mode_ids_match_vanilla_click_types() {
        assert_eq!(SWAP_MODE, 2);
        assert_eq!(CLONE_MODE, 3);
        assert_eq!(THROW_MODE, 4);
        assert_eq!(QUICK_CRAFT_MODE, 5);
        assert_eq!(PICKUP_ALL_MODE, 6);
        assert!(is_swap(SWAP_MODE) && is_clone(CLONE_MODE) && is_throw(THROW_MODE));
        assert!(is_drag(QUICK_CRAFT_MODE) && is_pickup_all(PICKUP_ALL_MODE));
        assert!(!is_swap(1) && !is_throw(0) && !is_drag(6));
    }

    #[test]
    fn swap_exchanges_the_clicked_slot_with_the_named_hotbar_slot() {
        let banked = dirt(7);
        let hotbar = stone(6);
        // Storage slot <-> hotbar slot, both directions conserve by exchange.
        assert!(swap_plan(
            MenuRegion::Storage(0),
            Some(&banked),
            Some(&hotbar),
            1,
            None
        ));
        assert!(swap_plan(
            MenuRegion::Inventory(9),
            Some(&hotbar),
            Some(&banked),
            3,
            Some(20)
        ));
        // Empty <-> filled swaps move the whole stack either way.
        assert!(swap_plan(
            MenuRegion::Storage(0),
            None,
            Some(&hotbar),
            1,
            None
        ));
        assert!(swap_plan(
            MenuRegion::Storage(0),
            Some(&banked),
            None,
            1,
            None
        ));
    }

    #[test]
    fn swap_refuses_same_slot_armour_and_bad_buttons() {
        let banked = dirt(7);
        let hotbar = stone(6);
        assert!(!swap_plan(MenuRegion::Storage(0), None, None, 1, None));
        // The clicked slot IS the named hotbar slot: vanilla does nothing.
        assert!(!swap_plan(
            MenuRegion::Inventory(1),
            Some(&banked),
            Some(&hotbar),
            1,
            Some(1)
        ));
        // Armour targets take only equippable stacks; the pure plan cannot
        // prove equippability and refuses them whole.
        assert!(!swap_plan(
            MenuRegion::Inventory(500),
            None,
            Some(&hotbar),
            1,
            Some(37)
        ));
        for button in [-1, 9, 39, 41] {
            assert!(!swap_plan(
                MenuRegion::Storage(0),
                Some(&banked),
                Some(&hotbar),
                button,
                None
            ));
        }
        // Off hand: button 40 swaps with the off hand, never with itself.
        assert!(swap_plan(
            MenuRegion::Storage(0),
            Some(&banked),
            Some(&hotbar),
            40,
            None
        ));
        assert!(!swap_plan(
            MenuRegion::Inventory(504),
            Some(&banked),
            Some(&hotbar),
            40,
            Some(40)
        ));
    }

    #[test]
    fn swap_refuses_a_vest_into_a_storage_slot_but_not_the_inventory() {
        let vest = SlotStack::new("utilityvest:leather_utility_vest", 1);
        let banked = dirt(7);
        // Upstream storage mayPlace refuses UVVestItem in a storage slot.
        assert!(!swap_plan(
            MenuRegion::Storage(0),
            Some(&banked),
            Some(&vest),
            1,
            None
        ));
        assert!(!swap_plan(
            MenuRegion::Storage(0),
            None,
            Some(&vest),
            1,
            None
        ));
        // A player's own slots are vanilla: a vest may swap onto one.
        assert!(swap_plan(
            MenuRegion::Inventory(9),
            None,
            Some(&vest),
            1,
            Some(20)
        ));
    }

    #[test]
    fn throw_drops_one_or_the_whole_clicked_stack_with_an_empty_cursor() {
        let slot = stone(6);
        assert_eq!(throw_plan(Some(&slot), 0, true), Some(1));
        assert_eq!(throw_plan(Some(&slot), 1, true), Some(6));
        assert_eq!(throw_plan(Some(&slot), 2, true), None);
        // Vanilla refuses a throw while a stack is carried.
        assert_eq!(throw_plan(Some(&slot), 0, false), None);
        assert_eq!(throw_plan(None, 0, true), None);
    }

    #[test]
    fn clone_fills_the_cursor_at_max_stack_in_creative_only() {
        let slot = dirt(7);
        assert_eq!(clone_plan(Some(&slot), true, true), Some(MAX_STACK));
        assert_eq!(clone_plan(Some(&slot), false, true), None);
        assert_eq!(clone_plan(Some(&slot), true, false), None);
        assert_eq!(clone_plan(None, true, true), None);
        let vest = SlotStack::new("utilityvest:leather_utility_vest", 1);
        assert_eq!(clone_plan(Some(&vest), true, true), Some(1));
    }

    #[test]
    fn pickup_all_gathers_same_item_stacks_full_stacks_second() {
        // Menu order: [storage dirt7, dirt64, dirt5, clicked empty, stone4].
        let slots: Vec<Option<SlotStack>> = vec![
            Some(dirt(7)),
            Some(dirt(64)),
            Some(dirt(5)),
            None,
            Some(stone(4)),
        ];
        let pickable = [true, true, true, true, true];
        let carried = dirt(3);
        // Pass one skips the max stack (dirt64), pass two takes 49 of it.
        assert_eq!(
            pickup_all_plan(Some(&carried), 3, 0, &slots, &pickable),
            vec![
                PickUpAllMove { slot: 0, count: 7 },
                PickUpAllMove { slot: 2, count: 5 },
                PickUpAllMove { slot: 1, count: 49 },
            ]
        );
        // Button 1 walks the menu backwards, full stacks still second.
        assert_eq!(
            pickup_all_plan(Some(&carried), 3, 1, &slots, &pickable),
            vec![
                PickUpAllMove { slot: 2, count: 5 },
                PickUpAllMove { slot: 0, count: 7 },
                PickUpAllMove { slot: 1, count: 49 },
            ]
        );
    }

    #[test]
    fn pickup_all_refuses_a_filled_clicked_slot_and_unpickable_slots() {
        let slots: Vec<Option<SlotStack>> = vec![Some(dirt(7)), Some(dirt(5)), None];
        let carried = dirt(3);
        // Clicked slot already holds a pickable stack: vanilla returns.
        assert!(pickup_all_plan(Some(&carried), 0, 0, &slots, &[true, true, true]).is_empty());
        // Unpickable slots (filter templates, the anchor) never give items.
        assert_eq!(
            pickup_all_plan(Some(&carried), 2, 0, &slots, &[false, true, true]),
            vec![PickUpAllMove { slot: 1, count: 5 }]
        );
        // No carried stack, and a vest carried (its max stack is one).
        assert!(pickup_all_plan(None, 2, 0, &slots, &[true, true, true]).is_empty());
        let vest = SlotStack::new("utilityvest:leather_utility_vest", 1);
        let vest_slots: Vec<Option<SlotStack>> =
            vec![Some(SlotStack::new("utilityvest:leather_utility_vest", 1))];
        assert!(pickup_all_plan(Some(&vest), 1, 0, &vest_slots, &[true]).is_empty());
    }

    fn vest(tier: usize) -> SlotStack {
        SlotStack::new(VEST_IDS[tier], 1)
    }

    // --- 0.1.18: wear's source choice (upstream `UVVestReference.findFirstAccessible`) ---
    //
    // Upstream finds the vest in the main hand first, then the off hand, then the
    // Curios slots; the port's body equipment slot 41 stands in for Curios, and
    // searching plain inventory slots is this port's extension. `wear` must follow
    // that order instead of taking the first vest in inventory-slot order (which
    // re-wears the body's own vest when it is the first one numbered).
    #[test]
    fn wear_source_prefers_the_main_hand_over_off_hand_body_and_rest() {
        let slots = vec![(41, vest(0)), (40, vest(1)), (20, vest(2)), (3, vest(3))];
        assert_eq!(wear_source(&slots, 3), Some(3));
    }

    #[test]
    fn wear_source_prefers_the_off_hand_over_the_body() {
        let slots = vec![(41, vest(0)), (40, vest(1))];
        assert_eq!(wear_source(&slots, 0), Some(40));
    }

    #[test]
    fn wear_source_prefers_the_body_over_other_carried_slots() {
        let slots = vec![(20, vest(0)), (41, vest(1))];
        assert_eq!(wear_source(&slots, 0), Some(41));
    }

    #[test]
    fn wear_source_falls_back_to_the_first_vest_in_slot_order() {
        let slots = vec![(30, vest(0)), (10, vest(1))];
        assert_eq!(wear_source(&slots, 0), Some(10));
    }

    #[test]
    fn wear_source_ignores_non_vests_and_answers_none_without_one() {
        let slots = vec![(0, stone(7)), (41, vest(0))];
        assert_eq!(wear_source(&slots, 0), Some(41));
        assert_eq!(wear_source(&[(0, stone(7))], 0), None);
        assert_eq!(wear_source(&[], 0), None);
    }
}
