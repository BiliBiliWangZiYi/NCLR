//! Game-side glue for the Utility Vest.
//!
//! [`crate::runtime`] holds every rule; this module is the only one that reads the game and writes
//! it back. The vest is used from the player's main hand (upstream `UVVestReference.fromHand`),
//! its nine-slot banks live in the item's container component (the pin's `item_container`
//! provider), and the body equipment slot (41) is written through `PlayerRef::set_inventory_slot`
//! to prove the wearable surface the pin exposes.
//!
//! Upstream's keybinds are client-side listen hooks here; the server actions are therefore
//! exposed as `/utilityvest ...` commands, which the dispatcher delivers to `run_mod_command`
//! (recorded as a deviation in `notes.md`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use mod_api::{
    ClientHost, Command, CommandArgumentValue, CommandInvocation, CommandSource, Compound, Flow,
    Host, HostSide, HostTransaction, Identifier, InteractionResult, ItemPart, ItemPlace,
    ItemResource, ItemStack, KeyRegistration, MenuClickedEvent, MenuClosedEvent, MenuRef,
    MenuReplace, MenuSlotBacking, PlayerRef, RegisterCommandsEvent, Registrar, RunModCommandEvent,
    ServerHost, Tag, Text, Transaction, UseItemEvent, backend_of,
};

use crate::runtime::{
    BANKS, BODY_SLOT, FilterClick, GUI_KEY_DEFAULT, GUI_KEY_ID, HOTBAR_SLOTS, LOAD_KEY_DEFAULT,
    LOAD_KEY_ID, MenuRegion, Move, RESTOCK_KEY_DEFAULT, RESTOCK_KEY_ID, SAVE_KEY_DEFAULT,
    SAVE_KEY_ID, SWAP_KEY_DEFAULT, SWAP_KEY_ID, SlotStack, StorageClick, VEST_IDS, VestMenuKind,
    bank_templates, binding_presses, can_receive, clone_plan, container_slot_count, filter_click,
    filter_ids_of, filter_menu_rows, filter_menu_template_index, gui_key_command, is_clone,
    is_pickup_all, is_swap, is_throw, is_vest, load_plan, pickup_all_plan, quick_move_plan,
    restock_key_command, restock_plan, save_load_key_command, save_plan, slots_for, storage_click,
    storage_menu_global_slot, storage_menu_rows, swap_index, swap_key_command, swap_key_presses,
    swap_plan, templates_carry, throw_plan, upgrade_carry, upgrade_tier, use_open_kind,
    wear_source,
};

/// Declare each vest item's container: `banks * 9` **storage** slots, copied from upstream
/// `UVRegistry`'s `maxBanks` (1 to 5). Filter templates are item ids/counts in the vest
/// stack's `minecraft:custom_data` (`utilityvest_filters`), never container slots: a
/// template written into `minecraft:container` without consuming its source would spill
/// as minted items when the vest is destroyed (#1880, fixed in 0.1.14).
pub fn declare(r: &mut dyn Registrar, menus: &Arc<Mutex<OpenMenus>>) {
    for id in VEST_IDS {
        let key = r.item_key(id);
        r.item_container(&key, move |_: &dyn Host| container_slot_count(id));
        // Upstream `UVVestItem.use`: a right click with a held vest opens its
        // storage menu standing, its filter menu crouching (see [`VestUse`]).
        r.item_part(
            key,
            VestUse {
                menus: Arc::clone(menus),
            },
        );
    }
    // The radial quick-select's server action as a registered keybind (pin 11cd443:
    // `Registrar::register_key_mapping` + `ClientHost::send_chat` reach the proven
    // `/utilityvest swap` command; the key itself never mutates game state here).
    r.register_key_mapping(
        KeyRegistration::new(SWAP_KEY_ID, SWAP_KEY_DEFAULT).label("key.utilityvest.swap"),
    );
    // Restock (upstream default X): the same proven route — a press of the
    // bound key sends `/utilityvest restock` as the player's own chat.
    r.register_key_mapping(
        KeyRegistration::new(RESTOCK_KEY_ID, RESTOCK_KEY_DEFAULT).label("key.utilityvest.restock"),
    );
    // Save/load (upstream defaults LEFT_ALT / LEFT_CONTROL): the mappings name
    // the modifier keys themselves; `on_input_key` reads a bank digit pressed
    // while one is held (upstream's `SAVE.isDown()` + digit row).
    r.register_key_mapping(
        KeyRegistration::new(SAVE_KEY_ID, SAVE_KEY_DEFAULT).label("key.utilityvest.save"),
    );
    r.register_key_mapping(
        KeyRegistration::new(LOAD_KEY_ID, LOAD_KEY_DEFAULT).label("key.utilityvest.load"),
    );
    // The filter-menu key (upstream `KEY_GUI`, default GLFW 82 = R): a press
    // sends `/utilityvest filters` as own chat, like every other binding here.
    // Upstream toggles the menu and branches on crouch (inventory vs filter);
    // neither branch is expressible from the client side here — recorded in
    // notes.md. The press always opens the filter menu.
    r.register_key_mapping(
        KeyRegistration::new(GUI_KEY_ID, GUI_KEY_DEFAULT).label("key.utilityvest.gui"),
    );
}

/// A press of the swap keybind's currently bound key sends the swap command
/// as this player's own chat line, so the server runs it acting-player-scoped
/// and fail-closed like every `/utilityvest` command. A refused send does
/// nothing (no local fallback mutation). Measured at `11cd443`: `input_key`
/// fires for control-socket and window keys alike, while the
/// `client_tick_post` + `consume_click` route never counted a click for this
/// both-side mod in game (see notes), so the binding is read back with
/// `mod_key` — the player's saved binding or the declared default — and
/// matched against the physical key name.
pub fn on_input_key(host: &mut dyn ClientHost, event: &mod_api::InputKeyEvent<'_>) {
    let press = event.action == mod_api::KeyAction::Press;
    // Restock first, for the same reason upstream's `handleKeybinds` checks it
    // before the radial key: one bound press sends exactly one command.
    let restock_bound = host
        .mod_key("utilityvest", RESTOCK_KEY_ID)
        .map(|(key, _mods)| key);
    if binding_presses(restock_bound.as_deref(), event.key, press)
        || binding_presses(
            restock_bound.as_deref(),
            event.layout_key.unwrap_or_default(),
            press,
        )
    {
        if let Some(line) = restock_key_command(true) {
            let _ = host.send_chat(&line);
        }
        return;
    }
    let bound = host
        .mod_key("utilityvest", SWAP_KEY_ID)
        .map(|(key, _mods)| key);
    if swap_key_presses(bound.as_deref(), event.key, press)
        || swap_key_presses(
            bound.as_deref(),
            event.layout_key.unwrap_or_default(),
            press,
        )
    {
        if let Some(line) = swap_key_command(true) {
            let _ = host.send_chat(&line);
        }
        return;
    }
    // Filter-menu key (upstream `KEY_GUI`): a fresh press of the bound key
    // sends the filters command, which opens the menu on the server.
    let gui_bound = host
        .mod_key("utilityvest", GUI_KEY_ID)
        .map(|(key, _mods)| key);
    if binding_presses(gui_bound.as_deref(), event.key, press)
        || binding_presses(
            gui_bound.as_deref(),
            event.layout_key.unwrap_or_default(),
            press,
        )
    {
        if let Some(line) = gui_key_command(press) {
            let _ = host.send_chat(&line);
        }
        return;
    }
    // Save/load bank chord: a bank digit (physical key only, as upstream's
    // `event.getKey() - GLFW_KEY_1`) pressed while the SAVE or LOAD mapping is
    // held. Both held signals are read where they are true: `is_down` is
    // upstream's own test, and the event's modifier bits are the same held
    // keys captured on the digit event itself (the pure rule decides). A fresh
    // press only (upstream's `GLFW_PRESS` gate): without it the digit's
    // release — modifiers still set — would send the command a second time
    // (measured in game: one Alt+1 tap saved twice).
    if !press {
        return;
    }
    let save_bound = host
        .mod_key("utilityvest", SAVE_KEY_ID)
        .map(|(key, _mods)| key);
    let load_bound = host
        .mod_key("utilityvest", LOAD_KEY_ID)
        .map(|(key, _mods)| key);
    let command = save_load_key_command(
        event.key,
        event.modifiers,
        save_bound.as_deref(),
        load_bound.as_deref(),
        host.is_down("utilityvest", SAVE_KEY_ID),
        host.is_down("utilityvest", LOAD_KEY_ID),
    );
    if let Some(line) = command {
        let _ = host.send_chat(&line);
    }
}

/// The `/utilityvest` usages, all at permission level 0 so a player can drive them in game.
pub fn register_commands(event: &mut RegisterCommandsEvent<'_>) {
    for usage in [
        "utilityvest wear",
        "utilityvest remove",
        "utilityvest store <slot:integer>",
        "utilityvest take <slot:integer>",
        "utilityvest save <bank:integer>",
        "utilityvest load <bank:integer>",
        "utilityvest restock",
        "utilityvest swap <slot:integer>",
        "utilityvest filters",
    ] {
        event.commands.push(Command::op(usage, 0));
    }
}

/// The canonical line of a parsed invocation (literals plus validated arguments).
fn command_words(invocation: &CommandInvocation) -> Vec<String> {
    let mut words = invocation.literals.clone();
    for argument in &invocation.arguments {
        match &argument.value {
            CommandArgumentValue::String(text) => words.push(text.clone()),
            CommandArgumentValue::Integer(value) => words.push(value.to_string()),
            _ => {}
        }
    }
    words
}

/// Dispatch one parsed `/utilityvest` line, answering the player with the parsed result.
pub fn run(
    host: &mut dyn ServerHost,
    event: &mut RunModCommandEvent<'_>,
    pending: &Mutex<PendingUpgrades>,
    menus: &Mutex<OpenMenus>,
) -> Flow {
    let words = command_words(event.command);
    if words.first().map(String::as_str) != Some("utilityvest") {
        return Flow::Continue;
    }
    let CommandSource::Player { player, .. } = event.source else {
        return Flow::Continue;
    };
    let player = *player;
    // Fail closed on a stale or unavailable acting player, before any dispatch: the
    // command's own level is 0 (a personal vest is every player's own), so the
    // authorization for a transfer is that the acting player is available *now* and
    // the vest it acts on sits in that player's own inventory (checked again
    // immediately before each write, in `acting_vest_ok`).
    if !player_available(host, player) {
        let _ = player.tell(host, Text::literal("unavailable player"));
        return Flow::Cancel;
    }
    // A tier upgrade taken a moment ago may still be waiting for its contents to be
    // carried onto the upgraded stack (see `on_item_crafted`); land it before this
    // command reads the vest, so the carry cannot be raced by the acting player.
    apply_pending_upgrades(host, player, pending, false);
    let action = words.get(1).map(String::as_str).unwrap_or_default();
    let argument = words
        .get(2)
        .and_then(|word| word.parse::<i32>().ok())
        .unwrap_or(-1);
    let answer = match (action, argument) {
        ("wear", _) => wear(host, player),
        ("remove", _) => remove(host, player),
        ("store", slot) if slot >= 0 => store(host, player, slot as u32),
        ("take", slot) if slot >= 0 => take(host, player, slot as usize),
        ("save", bank) if bank > 0 => save(host, player, bank as u8),
        ("load", bank) if bank > 0 => load(host, player, bank as u8),
        ("restock", _) => restock(host, player),
        ("swap", slot) if slot == -1 || slot >= 0 => swap(host, player, usize::try_from(slot).ok()),
        ("filters", _) => open_vest_menu(host, player, menus, VestMenuKind::Filters),
        _ => return Flow::Continue,
    };
    let _ = player.tell(host, Text::literal(answer));
    Flow::Cancel
}

/// Whether the acting player is available to authorize a write right now. A stale or
/// unavailable player handle answers `None` and every transfer fails closed.
fn player_available(host: &dyn Host, player: PlayerRef) -> bool {
    player.permission_level(host).is_some()
}

/// Whether `place` is still the acting player's own vest, checked immediately before
/// a transaction writes: the place must be that player's slot and still hold a vest.
/// This scopes every transfer to the acting player — a second player acting on their
/// own inventory can never name (let alone move) this player's vest through it.
fn acting_vest_ok(host: &mut dyn ServerHost, player: PlayerRef, place: &ItemPlace) -> bool {
    if !player_available(host, player) {
        return false;
    }
    let ItemPlace::PlayerSlot { player: owner, .. } = place else {
        return false;
    };
    if *owner != player.uuid() {
        return false;
    }
    place
        .stack(host)
        .is_some_and(|stack| is_vest(&stack.item().id(&*host)))
}

/// The acting player's main inventory (slots 0..36) as plain stacks, `None` padding
/// empty slots — the snapshot the pure receiving-capacity rules read.
fn main_snapshot(host: &dyn Host, player: PlayerRef) -> Vec<Option<SlotStack>> {
    let mut slots: Vec<Option<SlotStack>> = vec![None; 36];
    if let Some(inventory) = player.inventory_slots(host) {
        for (slot, stack) in inventory {
            if slot < 36 {
                slots[slot as usize] = Some(SlotStack {
                    item: stack.item().id(host),
                    count: stack.count(),
                });
            }
        }
    }
    slots
}

/// The place of the vest in the player's selected hotbar slot, if that stack is a vest.
fn held_vest(host: &dyn Host, player: PlayerRef) -> Option<ItemPlace> {
    let selected = player.selected_slot(host)?;
    let (slot, stack) = player
        .inventory_slots(host)?
        .into_iter()
        .find(|(slot, _)| *slot as usize == selected)?;
    if !is_vest(&stack.item().id(host)) {
        return None;
    }
    Some(ItemPlace::PlayerSlot {
        player: player.uuid(),
        slot: slot as i32,
    })
}

/// The place of a vest the player can act on: the selected held stack first, then a worn
/// vest anchored in a free main slot (the pin has no `ItemPlace` for body slot 41). The
/// returned anchor must be restored after the writes so the moved container travels with
/// the stack back into the body slot.
fn placed_vest(host: &mut dyn ServerHost, player: PlayerRef) -> Option<(ItemPlace, Option<u32>)> {
    if let Some(place) = held_vest(&*host, player) {
        return Some((place, None));
    }
    let inventory = player.inventory_slots(host)?;
    let worn = inventory
        .iter()
        .find(|(slot, _)| *slot == BODY_SLOT)
        .map(|(_, stack)| stack.clone())
        .filter(|stack| is_vest(&stack.item().id(&*host)))?;
    if !player_available(host, player) {
        return None;
    }
    let selected = player.selected_slot(host).unwrap_or(0) as u32;
    let occupied: Vec<u32> = inventory.iter().map(|(slot, _)| *slot).collect();
    // Main-inventory slots first (`runtime::anchor_slot`): a hotbar anchor
    // would be read as a hotbar stack by `save`/`load` and collide with
    // `load`'s planned hotbar writes.
    let free = crate::runtime::anchor_slot(&occupied, selected)?;
    // Write the anchor slot first and clear the body slot second, so a failed write
    // never strands the vest nowhere; on the second failure the anchor copy is undone.
    if player.set_inventory_slot(host, free, Some(worn)).is_err() {
        return None;
    }
    if player.set_inventory_slot(host, BODY_SLOT, None).is_err() {
        let _ = player.set_inventory_slot(host, free, None);
        return None;
    }
    Some((
        ItemPlace::PlayerSlot {
            player: player.uuid(),
            slot: free as i32,
        },
        Some(free),
    ))
}

/// Put an anchored vest back into the body slot, carrying the *current* stack (its
/// component was mutated by the action, so the pre-action clone would lose the writes).
fn finish_worn(host: &mut dyn ServerHost, player: PlayerRef, anchor: Option<u32>) {
    if let Some(free) = anchor {
        restore_worn_vest(host, player, free);
    }
}

/// The item id and bank count of the vest at `place`.
fn vest_at(host: &mut dyn ServerHost, place: &ItemPlace) -> Option<(String, u8)> {
    let stack = place.stack(host)?;
    let id = stack.item().id(&*host);
    let tier = VEST_IDS.iter().position(|vest| *vest == id)?;
    Some((id, BANKS[tier]))
}

/// One slot of the vest item's container.
fn nest(place: &ItemPlace, slot: usize) -> ItemPlace {
    ItemPlace::Nested {
        parent: Box::new(place.clone()),
        slot,
    }
}

/// The vest stack's `minecraft:custom_data` component id and the key inside it holding the
/// filter templates (item ids/counts, never items — see [`declare`]).
const CUSTOM_DATA_COMPONENT: &str = "minecraft:custom_data";
const TEMPLATES_KEY: &str = "utilityvest_filters";

/// The templates of one vest stack as plain `(item id, count)` stacks, `banks * 9` entries
/// (missing or malformed entries read as empty). Templates carry counts because `load`
/// restores each template's named count.
fn templates_of_stack(stack: &ItemStack, banks: u8) -> Vec<Option<SlotStack>> {
    let mut templates = vec![None; usize::from(banks) * HOTBAR_SLOTS];
    let Some(Tag::Compound(outer)) = stack
        .components()
        .and_then(|patch| patch.as_nbt().get(&CUSTOM_DATA_COMPONENT.into()))
    else {
        return templates;
    };
    let Some(Tag::Compound(inner)) = outer.get(&TEMPLATES_KEY.into()) else {
        return templates;
    };
    let Some(Tag::List(entries)) = inner.get(&"templates".into()) else {
        return templates;
    };
    for (index, entry) in entries.iter().enumerate().take(templates.len()) {
        templates[index] = match entry {
            Tag::Compound(template) => {
                let item = match template.get(&"id".into()) {
                    Some(Tag::String(id)) => id.to_string_lossy(),
                    _ => continue,
                };
                let count = match template.get(&"count".into()) {
                    Some(Tag::Int(count)) => u32::try_from(*count).unwrap_or(0),
                    Some(Tag::Long(count)) => u32::try_from(*count).unwrap_or(0),
                    _ => 0,
                };
                (count > 0 && !item.is_empty()).then(|| SlotStack::new(&item, count))
            }
            _ => None,
        };
    }
    templates
}

/// `stack` with its templates replaced (every other `custom_data` key and component kept).
fn with_templates(stack: &ItemStack, templates: &[Option<SlotStack>]) -> Option<ItemStack> {
    let mut outer = match stack
        .components()
        .and_then(|patch| patch.as_nbt().get(&CUSTOM_DATA_COMPONENT.into()))
    {
        Some(Tag::Compound(data)) => data.clone(),
        _ => Compound::new(),
    };
    let entries: Vec<Tag> = templates
        .iter()
        .map(|template| match template {
            Some(template) => {
                let mut entry = Compound::new();
                entry.insert("id".into(), Tag::String(template.item.as_str().into()));
                entry.insert(
                    "count".into(),
                    Tag::Int(i32::try_from(template.count).unwrap_or(i32::MAX)),
                );
                Tag::Compound(entry)
            }
            None => Tag::String("".into()),
        })
        .collect();
    let mut inner = Compound::new();
    inner.insert("templates".into(), Tag::List(entries));
    outer.insert(TEMPLATES_KEY.into(), Tag::Compound(inner));
    let mut patch = Compound::new();
    patch.insert(CUSTOM_DATA_COMPONENT.into(), Tag::Compound(outer));
    let mut next = stack.clone();
    next.apply_components(&patch).ok()?;
    Some(next)
}

/// The display stack one template names, built fresh for a menu slot (a template is an
/// id/count pair, never an item; the menu shows it, clicks never move it as an item).
fn template_display_stack(host: &dyn Host, template: &Option<SlotStack>) -> Option<ItemStack> {
    let template = template.as_ref()?;
    let key = host.item_key(&Identifier::parse(&template.item).ok()?)?;
    ItemStack::new(key, template.count.max(1))
}

/// The main-inventory slot number of a `PlayerSlot` place, for writing the vest stack
/// itself (its custom data) back where it sits.
fn player_slot_of(place: &ItemPlace) -> Option<u32> {
    let ItemPlace::PlayerSlot { slot, .. } = place else {
        return None;
    };
    u32::try_from(*slot).ok()
}

/// Replace the templates of the vest at `place` inside `tx` (one stack write, checked
/// by the caller aborting the transaction on `false`).
fn write_templates(
    host: &mut dyn ServerHost,
    tx: &Transaction,
    player: PlayerRef,
    place: &ItemPlace,
    templates: &[Option<SlotStack>],
) -> bool {
    let _ = tx;
    let (Some(current), Some(slot)) = (place.stack(host), player_slot_of(place)) else {
        return false;
    };
    let Some(next) = with_templates(&current, templates) else {
        return false;
    };
    player.set_inventory_slot(host, slot, Some(next)).is_ok()
}

/// Read `slots` nested container slots as plain `(item id, count)` stacks (storage).
fn read_slots(
    host: &mut dyn ServerHost,
    place: &ItemPlace,
    slots: usize,
) -> Vec<Option<SlotStack>> {
    (0..slots)
        .map(|index| {
            nest(place, index).stack(host).map(|stack| SlotStack {
                item: stack.item().id(&*host),
                count: stack.count(),
            })
        })
        .collect()
}

/// Read the player's nine hotbar stacks (slot order 0..9) as owned stacks.
fn hotbar_stacks(host: &dyn Host, player: PlayerRef) -> Vec<Option<ItemStack>> {
    let inventory = player.inventory_slots(host).unwrap_or_default();
    (0..HOTBAR_SLOTS)
        .map(|slot| {
            inventory
                .iter()
                .find(|(index, _)| *index as usize == slot)
                .map(|(_, stack)| stack.clone())
        })
        .collect()
}

/// Apply pure restock moves to the real vest and inventory, atomically. Returns the count that
/// actually went into the vest (the world is the source of truth, the plan only proposes).
fn apply_moves(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    place: &ItemPlace,
    inventory: &[(u32, ItemStack)],
    moves: &[Move],
) -> u32 {
    if !acting_vest_ok(host, player, place) {
        return 0;
    }
    let mut taken: BTreeMap<u32, u32> = BTreeMap::new();
    let result = host.transaction(|host, tx| {
        if !acting_vest_ok(host, player, place) {
            return Err(());
        }
        for movement in moves {
            let Some((_, stack)) = inventory
                .iter()
                .find(|(slot, _)| *slot == movement.inv_slot)
            else {
                continue;
            };
            let resource = ItemResource::of(stack);
            let went = nest(place, movement.vest_slot).insert(host, tx, &resource, movement.count);
            if went > 0 {
                *taken.entry(movement.inv_slot).or_default() += went;
            }
        }
        for (slot, amount) in &taken {
            let Some((_, stack)) = inventory.iter().find(|(index, _)| index == slot) else {
                continue;
            };
            let mut left = stack.clone();
            let count = left.count();
            let _ = left.set_count(count.saturating_sub(*amount));
            // Checked: an unchecked failure here would leave the source stack in place
            // while the vest already holds its copy — a minted duplicate.
            if player
                .set_inventory_slot(host, *slot, (count > *amount).then_some(left))
                .is_err()
            {
                return Err(());
            }
        }
        Ok::<(), ()>(())
    });
    if result.is_err() {
        return 0;
    }
    taken.values().sum()
}

/// Move the held vest into the body equipment slot, swapping out whatever it held.
/// Both writes are checked and the first is rolled back if the second fails, so a
/// failed wear neither duplicates the vest (written to the body but not cleared from
/// its slot) nor loses the stack it displaced.
pub fn wear(host: &mut dyn ServerHost, player: PlayerRef) -> String {
    if !player_available(host, player) {
        return "unavailable player".to_owned();
    }
    let Some(slots) = player.inventory_slots(host) else {
        return "no inventory".to_owned();
    };
    // Upstream `UVVestReference.findFirstAccessible` order: main hand, then off hand,
    // then the worn (Curios/body) vest; plain inventory slots are the port's fallback.
    let selected = player.selected_slot(host).unwrap_or(0) as u32;
    let plain: Vec<(u32, SlotStack)> = slots
        .iter()
        .map(|(slot, stack)| {
            (
                *slot,
                SlotStack::new(&stack.item().id(&*host), stack.count()),
            )
        })
        .collect();
    let Some(from) = wear_source(&plain, selected) else {
        return "no vest held or carried".to_owned();
    };
    let Some(vest) = slots
        .iter()
        .find(|(slot, _)| *slot == from)
        .map(|(_, stack)| stack.clone())
    else {
        return "no vest held or carried".to_owned();
    };
    let worn = slots
        .iter()
        .find(|(slot, _)| *slot == BODY_SLOT)
        .map(|(_, stack)| stack.clone());
    if player
        .set_inventory_slot(host, BODY_SLOT, Some(vest.clone()))
        .is_err()
    {
        return "wear failed: nothing moved".to_owned();
    }
    if player.set_inventory_slot(host, from, worn.clone()).is_err() {
        let _ = player.set_inventory_slot(host, BODY_SLOT, worn);
        return "wear failed: nothing moved".to_owned();
    }
    format!("worn vest in body slot {BODY_SLOT}")
}

/// Move the body-slot vest back into the player's selected hotbar slot, swapping with
/// whatever that slot holds (never overwriting it — the occupant goes to the body
/// slot, so `remove` conserves both stacks, and a failed second write rolls the
/// first back).
pub fn remove(host: &mut dyn ServerHost, player: PlayerRef) -> String {
    if !player_available(host, player) {
        return "unavailable player".to_owned();
    }
    let inventory = player.inventory_slots(host).unwrap_or_default();
    let worn = inventory
        .iter()
        .find(|(slot, _)| *slot == BODY_SLOT)
        .map(|(_, stack)| stack.clone());
    let Some(worn) = worn else {
        return "body slot empty".to_owned();
    };
    if !is_vest(&worn.item().id(&*host)) {
        return "body slot is not a vest".to_owned();
    }
    let destination = player.selected_slot(host).unwrap_or(0) as u32;
    let occupant = inventory
        .iter()
        .find(|(slot, _)| *slot == destination)
        .map(|(_, stack)| stack.clone());
    if player
        .set_inventory_slot(host, destination, Some(worn))
        .is_err()
    {
        return "remove failed: nothing moved".to_owned();
    }
    if player
        .set_inventory_slot(host, BODY_SLOT, occupant.clone())
        .is_err()
    {
        let _ = player.set_inventory_slot(host, destination, occupant);
        return "remove failed: nothing moved".to_owned();
    }
    format!("removed vest to slot {destination}")
}

/// Insert an inventory stack into the held vest (upstream `insertWithOverflow`).
pub fn store(host: &mut dyn ServerHost, player: PlayerRef, slot: u32) -> String {
    let Some(place) = held_vest(host, player) else {
        return "hold a vest".to_owned();
    };
    let Some((id, banks)) = vest_at(host, &place) else {
        return "hold a vest".to_owned();
    };
    let Some(inventory) = player.inventory_slots(host) else {
        return "no inventory".to_owned();
    };
    let Some((_, stack)) = inventory.iter().find(|(index, _)| *index == slot) else {
        return format!("slot {slot} empty");
    };
    let current = read_slots(host, &place, slots_for(&id).unwrap_or(0) as usize);
    let plain = [(
        slot,
        SlotStack::new(&stack.item().id(&*host), stack.count()),
    )];
    let moves = restock_plan(&plain, &[], &current);
    let moved = apply_moves(host, player, &place, &inventory, &moves);
    format!("stored {moved} from slot {slot} in {banks} bank(s)")
}

/// Extract one vest container slot into the player's inventory.
pub fn take(host: &mut dyn ServerHost, player: PlayerRef, slot: usize) -> String {
    let Some(place) = held_vest(host, player) else {
        return "hold a vest".to_owned();
    };
    let Some((id, _)) = vest_at(host, &place) else {
        return "hold a vest".to_owned();
    };
    let total = slots_for(&id).unwrap_or(0) as usize;
    if slot >= total {
        return format!("slot {slot} out of range (0..{total})");
    }
    let target = nest(&place, slot);
    let Some(stack) = target.stack(host) else {
        return format!("slot {slot} empty");
    };
    let count = stack.count();
    // All-or-nothing, checked before anything is extracted (#1880 items 3+4): the
    // acting player's main inventory must be able to receive the whole stack. The
    // old code extracted in a transaction and gave *after* it committed, so a full
    // inventory stranded the extracted stack on the ground (or lost it on a give
    // refusal) while reporting the pre-extract count as taken.
    let incoming = [SlotStack::new(&stack.item().id(&*host), count)];
    if !can_receive(&main_snapshot(host, player), &incoming) {
        return format!(
            "take refused: inventory cannot receive {count}, vest slot {slot} unchanged"
        );
    }
    if !acting_vest_ok(host, player, &place) {
        return "unavailable player".to_owned();
    }
    // One transaction now carries both halves: the extract (checked against the
    // count actually removed) and the give (an abort restores the extract), and the
    // reply reports the count the transaction actually removed.
    let result = host.transaction(|host, tx| {
        if !acting_vest_ok(host, player, &place) {
            return Err(());
        }
        let resource = ItemResource::of(&stack);
        if target.extract(host, tx, &resource, count) != count {
            return Err(());
        }
        player.give_stack(host, stack.clone()).map_err(|_| ())?;
        Ok::<u32, ()>(count)
    });
    match result {
        Ok(removed) => format!("took {removed} from vest slot {slot}"),
        Err(()) => "take failed: nothing moved".to_owned(),
    }
}

/// Copy the player's hotbar into one bank of the vest's **templates** (upstream
/// `saveHotbar`), stored as ids/counts in the vest's custom data. The source hotbar
/// is left intact and no withdrawable item exists to mint — the root fix for
/// reviewer #1880's duplication.
pub fn save(host: &mut dyn ServerHost, player: PlayerRef, bank: u8) -> String {
    let Some((place, anchor)) = placed_vest(host, player) else {
        return "hold a vest".to_owned();
    };
    let Some((id, banks)) = vest_at(host, &place) else {
        finish_worn(host, player, anchor);
        return "hold a vest".to_owned();
    };
    let hotbar = hotbar_stacks(host, player);
    let plain: Vec<Option<SlotStack>> = hotbar
        .iter()
        .map(|stack| {
            stack.as_ref().map(|stack| SlotStack {
                item: stack.item().id(&*host),
                count: stack.count(),
            })
        })
        .collect();
    let Some(writes) = save_plan(&plain, bank, banks) else {
        finish_worn(host, player, anchor);
        return format!("bank {bank} out of range (1..={banks})");
    };
    let written = writes.iter().filter(|(_, stack)| stack.is_some()).count();
    if !acting_vest_ok(host, player, &place) {
        finish_worn(host, player, anchor);
        return "unavailable player".to_owned();
    }
    // Templates are ids/counts in the vest's custom data: one checked stack write
    // inside one transaction, so a refused write aborts the whole save instead of
    // leaving a half-written bank behind a success reply. The hotbar itself is
    // never touched — a template write consumes nothing.
    let result = host.transaction(|host, tx| {
        if !acting_vest_ok(host, player, &place) {
            return Err(());
        }
        let Some(current) = place.stack(host) else {
            return Err(());
        };
        let mut templates = templates_of_stack(&current, banks);
        for (index, stack) in &writes {
            templates[*index] = stack.clone();
        }
        if write_templates(host, tx, player, &place, &templates) {
            Ok::<(), ()>(())
        } else {
            Err(())
        }
    });
    finish_worn(host, player, anchor);
    if result.is_err() {
        return "save failed".to_owned();
    }
    format!("saved {written} hotbar template(s) to filter bank {bank} of {id}")
}

/// Load one bank of the vest into the hotbar (upstream `loadHotbar`). The bank's **filter
/// templates** decide the hotbar, not the bank's storage: a matching hotbar stack is banked
/// into storage first, each template then draws its count out of storage, and whatever no
/// template named returns to the inventory as overflow.
pub fn load(host: &mut dyn ServerHost, player: PlayerRef, bank: u8) -> String {
    let Some((place, anchor)) = placed_vest(host, player) else {
        return "hold a vest".to_owned();
    };
    let Some((id, banks)) = vest_at(host, &place) else {
        finish_worn(host, player, anchor);
        return "hold a vest".to_owned();
    };
    let total = container_slot_count(&id).unwrap_or(0) as usize;
    let container = read_slots(host, &place, total);
    let storage = container;
    // `load` needs the template ids/counts (each count is the amount to restore), read
    // from the vest stack's custom data — never from the container, which holds
    // storage only.
    let Some(vest_stack) = place.stack(host) else {
        finish_worn(host, player, anchor);
        return "hold a vest".to_owned();
    };
    let template_stacks = bank_templates(bank, banks, &templates_of_stack(&vest_stack, banks));
    let hotbar = hotbar_stacks(host, player);
    let plain_hotbar: Vec<Option<SlotStack>> = hotbar
        .iter()
        .map(|stack| {
            stack.as_ref().map(|stack| SlotStack {
                item: stack.item().id(&*host),
                count: stack.count(),
            })
        })
        .collect();
    let Some(plan) = load_plan(bank, banks, &storage, &template_stacks, &plain_hotbar) else {
        finish_worn(host, player, anchor);
        return format!("bank {bank} out of range (1..={banks})");
    };
    // The plan names storage slots; the bytes moved are the real stores, so components survive.
    let storage_len = banks as usize * HOTBAR_SLOTS;
    let real_storage: Vec<Option<ItemStack>> = (0..storage_len)
        .map(|slot| nest(&place, slot).stack(host))
        .collect();
    let drawn: Vec<(usize, Option<ItemStack>)> = plan
        .draws
        .iter()
        .map(|draw| {
            (
                draw.storage_slot,
                real_storage.get(draw.storage_slot).cloned().flatten(),
            )
        })
        .collect();
    // Build the hotbar stacks the plan promises, from the real stores, before any write.
    let planned_hotbar: Vec<Option<ItemStack>> = plan
        .hotbar_after
        .iter()
        .enumerate()
        .map(|(hotbar_slot, wanted)| {
            let wanted = wanted.as_ref()?;
            // Prefer a real stack already drawn for this hotbar slot's item.
            let drawn_stack = drawn
                .iter()
                .filter_map(|(_, stack)| stack.as_ref())
                .find(|stack| stack.item().id(&*host) == wanted.item);
            let _ = hotbar_slot;
            drawn_stack.and_then(|stack| {
                let mut stack = stack.clone();
                stack.set_count(wanted.count).ok()?;
                Some(stack)
            })
        })
        .collect();
    // All-or-nothing gate (#1880 items 2+3): the overflow (old hotbar stacks no
    // template named) must fit the inventory as it will look *after* the planned
    // hotbar replaces slots 0..9. If it cannot, refuse before any write — the old
    // code removed the hotbar in the transaction and handed the overflow back
    // afterwards with unchecked gives, stranding it on the ground on failure.
    let mut post_load = main_snapshot(host, player);
    for (slot, stack) in plan.hotbar_after.iter().enumerate().take(HOTBAR_SLOTS) {
        post_load[slot] = stack.clone();
    }
    if !can_receive(&post_load, &plan.overflow) {
        finish_worn(host, player, anchor);
        return "load refused: no room for the old hotbar, nothing moved".to_owned();
    }
    // The real overflow stacks (components intact), matched to unused hotbar stacks
    // by item and count before any write.
    let mut used: BTreeSet<usize> = BTreeSet::new();
    let mut overflow_real: Vec<ItemStack> = Vec::new();
    for stack in &plan.overflow {
        let index = hotbar.iter().enumerate().find(|(index, held)| {
            !used.contains(index)
                && held.as_ref().is_some_and(|held| {
                    held.item().id(&*host) == stack.item && held.count() == stack.count
                })
        });
        if let Some((index, Some(real))) = index {
            used.insert(index);
            overflow_real.push((*real).clone());
        }
    }
    if !acting_vest_ok(host, player, &place) {
        finish_worn(host, player, anchor);
        return "unavailable player".to_owned();
    }
    let result = host.transaction(|host, tx| {
        if !acting_vest_ok(host, player, &place) {
            return Err(());
        }
        let mut ok = true;
        // Pass 1: bank the matching hotbar stacks this bank has room for.
        for movement in &plan.into_storage {
            let Some(stack) = hotbar.get(movement.hotbar_slot).and_then(Option::as_ref) else {
                continue;
            };
            let resource = ItemResource::of(stack);
            if nest(&place, movement.storage_slot).insert(host, tx, &resource, movement.count)
                != movement.count
                || player
                    .set_inventory_slot(host, movement.hotbar_slot as u32, None)
                    .is_err()
            {
                ok = false;
            }
        }
        // Pass 2: pull each template's count out of the slots the plan named.
        for draw in &plan.draws {
            let Some(stack) = drawn
                .iter()
                .find(|(slot, _)| *slot == draw.storage_slot)
                .and_then(|(_, stack)| stack.as_ref())
            else {
                continue;
            };
            let resource = ItemResource::of(stack);
            if nest(&place, draw.storage_slot).extract(host, tx, &resource, draw.count)
                != draw.count
            {
                ok = false;
            }
        }
        // Pass 3: write exactly the planned hotbar (what the templates pulled, nothing else).
        for (slot, stack) in planned_hotbar.iter().enumerate() {
            if player
                .set_inventory_slot(host, slot as u32, stack.clone())
                .is_err()
            {
                ok = false;
            }
        }
        // Overflow gives ride in the same transaction: a refusal aborts the whole
        // load (hotbar, bank and inventory all restored), never a stranded stack.
        for stack in &overflow_real {
            if player.give_stack(host, stack.clone()).is_err() {
                ok = false;
            }
        }
        if ok { Ok::<(), ()>(()) } else { Err(()) }
    });
    finish_worn(host, player, anchor);
    if result.is_err() {
        return "load failed: nothing moved".to_owned();
    }
    let filled = plan
        .hotbar_after
        .iter()
        .filter(|stack| stack.is_some())
        .count();
    format!("loaded bank {bank}: {filled} hotbar stack(s), returned old hotbar")
}

/// Move every inventory stack named by the vest's **templates** into its storage
/// container (upstream `collectItems`). An empty template set matches everything;
/// otherwise only item ids named by `save` are moved, independently of what storage
/// currently holds.
pub fn restock(host: &mut dyn ServerHost, player: PlayerRef) -> String {
    let Some((place, anchor)) = placed_vest(host, player) else {
        return "hold a vest".to_owned();
    };
    let Some((id, banks)) = vest_at(host, &place) else {
        finish_worn(host, player, anchor);
        return "hold a vest".to_owned();
    };
    let total = container_slot_count(&id).unwrap_or(0) as usize;
    let container = read_slots(host, &place, total);
    let storage = container;
    let Some(vest_stack) = place.stack(host) else {
        finish_worn(host, player, anchor);
        return "hold a vest".to_owned();
    };
    let filters = filter_ids_of(&templates_of_stack(&vest_stack, banks));
    let Some(inventory) = player.inventory_slots(host) else {
        finish_worn(host, player, anchor);
        return "no inventory".to_owned();
    };
    let plain: Vec<(u32, SlotStack)> = inventory
        .iter()
        .filter(|(slot, _)| *slot < 36)
        .map(|(slot, stack)| {
            (
                *slot,
                SlotStack::new(&stack.item().id(&*host), stack.count()),
            )
        })
        .collect();
    let moves = restock_plan(&plain, &filters, &storage);
    let moved = apply_moves(host, player, &place, &inventory, &moves);
    finish_worn(host, player, anchor);
    format!("restocked {moved} item(s) into the vest")
}

/// Quick-select swap (upstream `UVVestCapability.swap`): the held stack goes into container slot
/// `idx`, and that slot's stack comes into the hand. `None` means the first empty slot (upstream's
/// `-1`). A worn vest is preferred, with a held one as the fallback.
///
/// `ItemPlace::exchange` consumes the stack it displaces, so a two-way swap takes the stored
/// stack out first, writes it into the selected hotbar slot, then inserts the held stack into the
/// now-empty container slot — all in one transaction so a partial write cannot lose either stack.
pub fn swap(host: &mut dyn ServerHost, player: PlayerRef, idx: Option<usize>) -> String {
    let Some(inventory) = player.inventory_slots(host) else {
        return "no inventory".to_owned();
    };
    let Some(hand_slot) = player.selected_slot(host) else {
        return "no selected slot".to_owned();
    };
    // The pin's `inventory_slots` names the body slot 41, but `ItemPlace::PlayerSlot` uses
    // 100..103 for armour and has no body slot at all, so a worn vest cannot be an `ItemPlace`
    // where it sits. Anchor it in a free main slot for the duration of the swap, then restore it.
    let worn = inventory
        .iter()
        .find(|(slot, _)| *slot == BODY_SLOT)
        .map(|(_, stack)| stack.clone())
        .filter(|stack| is_vest(&stack.item().id(&*host)));
    let (place, anchor) = match worn {
        Some(vest) => {
            let occupied: BTreeSet<u32> = inventory.iter().map(|(slot, _)| *slot).collect();
            let Some(free) =
                (0..36).find(|slot| !occupied.contains(slot) && *slot != hand_slot as u32)
            else {
                return "no free slot to reach the worn vest".to_owned();
            };
            if !player_available(host, player)
                || player
                    .set_inventory_slot(host, free, Some(vest.clone()))
                    .is_err()
            {
                return "no free slot to reach the worn vest".to_owned();
            }
            if player.set_inventory_slot(host, BODY_SLOT, None).is_err() {
                let _ = player.set_inventory_slot(host, free, None);
                return "no free slot to reach the worn vest".to_owned();
            }
            (
                ItemPlace::PlayerSlot {
                    player: player.uuid(),
                    slot: free as i32,
                },
                Some(free),
            )
        }
        None => match held_vest(host, player) {
            Some(place) => (place, None),
            None => return "hold a vest".to_owned(),
        },
    };

    let id = match place.stack(host) {
        Some(stack) => stack.item().id(&*host),
        None => {
            if let Some(free) = anchor {
                restore_worn_vest(host, player, free);
            }
            return "hold a vest".to_owned();
        }
    };
    let total = slots_for(&id).unwrap_or(0) as usize;
    let answer = swap_at(host, player, &place, total, idx, hand_slot as u32);
    if let Some(free) = anchor {
        restore_worn_vest(host, player, free);
    }
    answer
}

/// Move the anchored vest back to the body slot, carrying the *current* stack: the container
/// component was mutated by the swap, so writing the pre-swap clone back would lose the move.
fn restore_worn_vest(host: &mut dyn ServerHost, player: PlayerRef, free: u32) {
    let updated = player.inventory_slots(host).and_then(|slots| {
        slots
            .into_iter()
            .find(|(slot, _)| *slot == free)
            .map(|(_, stack)| stack)
    });
    // Body slot first, anchor slot second: a failed body write leaves the vest in
    // the anchor slot (visible, recoverable) instead of nowhere.
    if player.set_inventory_slot(host, BODY_SLOT, updated).is_ok() {
        let _ = player.set_inventory_slot(host, free, None);
    }
}

/// The two-way stack exchange at an `ItemPlace` the pin can address, inside one transaction.
fn swap_at(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    place: &ItemPlace,
    total: usize,
    idx: Option<usize>,
    hand_slot: u32,
) -> String {
    let current = read_slots(host, place, total);
    let Some(slot) = swap_index(idx, &current) else {
        return format!("slot out of range (0..{total})");
    };
    let inventory = player.inventory_slots(host).unwrap_or_default();
    let held = inventory
        .iter()
        .find(|(number, _)| *number == hand_slot)
        .map(|(_, stack)| stack.clone());
    if !acting_vest_ok(host, player, place) {
        return "unavailable player".to_owned();
    }
    let target = nest(place, slot);
    let old = target.stack(host);
    // Checked counts in one transaction: a partial extract or insert aborts the
    // swap whole, so neither side's stack is stranded half-moved.
    let result = host.transaction(|host, tx| {
        if !acting_vest_ok(host, player, place) {
            return Err(());
        }
        let mut ok = true;
        if let Some(stack) = &old {
            let resource = ItemResource::of(stack);
            if target.extract(host, tx, &resource, stack.count()) != stack.count() {
                ok = false;
            }
        }
        if ok
            && player
                .set_inventory_slot(host, hand_slot, old.clone())
                .is_err()
        {
            ok = false;
        }
        if ok
            && let Some(stack) = &held
            && target.insert(host, tx, &ItemResource::of(stack), stack.count()) != stack.count()
        {
            ok = false;
        }
        if ok { Ok::<(), ()>(()) } else { Err(()) }
    });
    if result.is_err() {
        return "swap failed".to_owned();
    }
    match (held, old) {
        (Some(tool), Some(stored)) => format!(
            "swapped {} x{} into vest slot {slot}, took {} x{} to hand",
            tool.item().id(&*host),
            tool.count(),
            stored.item().id(&*host),
            stored.count()
        ),
        (Some(tool), None) => format!(
            "swapped {} x{} into empty vest slot {slot}, took nothing to hand",
            tool.item().id(&*host),
            tool.count()
        ),
        (None, stored) => format!(
            "took {} from vest slot {slot} to the empty hand",
            stored
                .map(|stack| format!("{} x{}", stack.item().id(&*host), stack.count()))
                .unwrap_or_else(|| "nothing".to_owned())
        ),
    }
}

// --- Tier upgrade carry (0.1.7, gap 4) ---
//
// The pin has no hook that can rewrite a data recipe's result before the take:
// `prepare_item_craft` is supply-only (its generated dispatch returns early when a
// result already exists, `if result.is_some() { return; }`, and its event carries
// neither the grid nor the result; `player_container_menu` refuses crafting
// tables). What exists is `item_crafted`, heard after the take with the recipe,
// the taken stack and the pre-take grid. The taken stack is already on the
// cursor (a normal click) or in the inventory (a shift-click); the cursor of a
// crafting table is not reachable, so the carry lands in two steps: build the
// upgraded stack with the lower vest's contents remapped onto it (storage at
// the same indices, filter templates at the upper tier's filter base), write it
// straight over the taken stack when that stack is already in the acting
// player's inventory, and otherwise hold it in a per-player pending queue that
// `player_tick_post` (and the next `/utilityvest` command, so a player cannot
// race it) applies to the first still-empty vest of the upgraded tier. Every
// step is scoped to the acting player and fails closed: a slot that will not
// take its whole stack drops the whole carry rather than landing half of it.

/// One in-flight upgrade carry: the upgraded stack, contents already remapped,
/// waiting to be written over the taken vest in its owner's inventory.
#[derive(Clone)]
pub struct PendingUpgrade {
    pub result_id: String,
    pub prepared: ItemStack,
    pub ticks_left: u32,
}

/// Per-player pending upgrade carries, keyed by the crafting player's UUID.
pub type PendingUpgrades = BTreeMap<u128, Vec<PendingUpgrade>>;

/// How long a carry may wait for the taken stack to reach the inventory
/// (30 s at 20 TPS): a player who keeps the result on the cursor or drops it
/// on the ground past this loses the carry, exactly as the plain recipe lost
/// the contents before — never a partial or misdirected write.
const UPGRADE_PENDING_TICKS: u32 = 600;

/// The slot of a just-crafted vest of tier `result_id` sitting empty in the
/// player's inventory: right item, count one, and no container contents yet.
/// A vest the player already loaded (or the prepared carry itself, once
/// applied) never matches, so an applied carry cannot be applied twice.
fn fresh_upgrade_slot(host: &dyn Host, player: PlayerRef, result_id: &str) -> Option<u32> {
    player
        .inventory_slots(host)?
        .iter()
        .find_map(|(slot, stack)| {
            let banks = vest_at_fresh(host, stack);
            (stack.item().id(host) == result_id
                && stack.count() == 1
                && container_slots(host, stack)
                    .is_none_or(|slots| slots.iter().all(Option::is_none))
                && banks.is_none_or(|banks| {
                    templates_of_stack(stack, banks).iter().all(Option::is_none)
                }))
            .then_some(*slot)
        })
}

/// The bank count of a vest stack, for the fresh-upgrade emptiness check.
fn vest_at_fresh(host: &dyn Host, stack: &ItemStack) -> Option<u8> {
    let id = stack.item().id(host);
    let tier = VEST_IDS.iter().position(|vest| *vest == id)?;
    Some(BANKS[tier])
}

/// The slots of one item of `stack` (its `minecraft:container`), through the
/// host backend the game's own item handler uses.
fn container_slots(host: &dyn Host, stack: &ItemStack) -> Option<Vec<Option<ItemStack>>> {
    backend_of(host)?.item_container_slots(stack)
}

/// Write `prepared` over the fresh upgraded vest in `player`'s inventory.
/// Returns whether the write landed; the caller keeps the carry pending
/// otherwise, so a refused write is retried, never lost silently mid-flight.
fn apply_prepared(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    result_id: &str,
    prepared: &ItemStack,
) -> bool {
    if !player_available(host, player) {
        return false;
    }
    let Some(slot) = fresh_upgrade_slot(&*host, player, result_id) else {
        return false;
    };
    player
        .set_inventory_slot(host, slot, Some(prepared.clone()))
        .is_ok()
}

/// Land every pending carry of `player` whose taken stack has reached their
/// inventory, expiring carries whose wait ran out. `tick` ages the queue by
/// one player tick; command entry applies without ageing, so merely using the
/// vest never burns a carry's budget.
pub fn apply_pending_upgrades(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    pending: &Mutex<PendingUpgrades>,
    tick: bool,
) {
    let uuid = player.uuid();
    // Hooks dispatch serially on the server thread, so nothing pushes a new
    // carry while this runs; snapshot, apply unlocked, write the rest back.
    let snapshot: Vec<PendingUpgrade> = {
        let guard = pending.lock().expect("upgrade pending lock poisoned");
        guard.get(&uuid).cloned().unwrap_or_default()
    };
    if snapshot.is_empty() {
        return;
    }
    let mut remaining: Vec<PendingUpgrade> = Vec::new();
    for mut carry in snapshot {
        if tick {
            carry.ticks_left = carry.ticks_left.saturating_sub(1);
        }
        if apply_prepared(host, player, &carry.result_id, &carry.prepared) {
            continue;
        }
        if carry.ticks_left > 0 {
            remaining.push(carry);
        }
    }
    let mut guard = pending.lock().expect("upgrade pending lock poisoned");
    if remaining.is_empty() {
        guard.remove(&uuid);
    } else {
        guard.insert(uuid, remaining);
    }
}

/// Hear a crafting take and, when it is a tier upgrade of a loaded vest, carry
/// the lower vest's storage and filter contents onto the upgraded stack.
pub fn on_item_crafted(
    host: &mut dyn ServerHost,
    player_uuid: u128,
    recipe: &str,
    result_stack: &ItemStack,
    inputs: &[Option<ItemStack>],
    pending: &Mutex<PendingUpgrades>,
) {
    let result_id = result_stack.item().id(&*host);
    let input_ids: Vec<Option<String>> = inputs
        .iter()
        .map(|stack| stack.as_ref().map(|stack| stack.item().id(&*host)))
        .collect();
    let Some((lower, upper)) = upgrade_tier(recipe, &result_id, &input_ids) else {
        return;
    };
    let Some(input_vest) = inputs
        .iter()
        .flatten()
        .find(|stack| stack.item().id(&*host) == VEST_IDS[lower])
    else {
        return;
    };
    let Some(lower_slots) = container_slots(&*host, input_vest) else {
        return;
    };
    let plain: Vec<Option<SlotStack>> = lower_slots
        .iter()
        .map(|stack| {
            stack.as_ref().map(|stack| SlotStack {
                item: stack.item().id(&*host),
                count: stack.count(),
            })
        })
        .collect();
    let Some(carry) = upgrade_carry(&plain, BANKS[lower], BANKS[upper]) else {
        return;
    };
    let lower_templates = templates_of_stack(input_vest, BANKS[lower]);
    let Some(carried_templates) = templates_carry(&lower_templates, BANKS[lower], BANKS[upper])
    else {
        return;
    };
    if carry.is_empty() && carried_templates.iter().all(Option::is_none) {
        return;
    }
    // Build the upgraded stack on the taken one. Each storage insert is checked
    // whole: a slot that takes only part of its stack drops the entire carry
    // instead of landing a half-remapped vest. Templates ride in custom data at
    // the same indices, widened to the upper tier's window.
    let mut prepared = result_stack.clone();
    for (upper_slot, lower_slot) in carry {
        let Some(real) = lower_slots.get(lower_slot).and_then(Option::as_ref) else {
            return;
        };
        match backend_of(&*host)
            .and_then(|backend| backend.item_container_insert_slot(&prepared, upper_slot, real))
        {
            Some((moved, next)) if moved == real.count() => prepared = next,
            _ => return,
        }
    }
    let Some(with_carried) = with_templates(&prepared, &carried_templates) else {
        return;
    };
    prepared = with_carried;
    // A shift-click put the taken stack straight into the inventory; a normal
    // click leaves it on the cursor, where the pending queue finds it once the
    // player sets it down (see the module note above).
    if let Some(player) = host.player(player_uuid)
        && apply_prepared(host, player, &result_id, &prepared)
    {
        return;
    }
    let mut guard = pending.lock().expect("upgrade pending lock poisoned");
    guard.entry(player_uuid).or_default().push(PendingUpgrade {
        result_id,
        prepared,
        ticks_left: UPGRADE_PENDING_TICKS,
    });
}

/// One open vest menu: the vest it edits (an anchored worn vest stays in its
/// anchor slot for the menu's whole life — see [`on_menu_closed`]).
#[derive(Clone)]
pub struct OpenVestMenu {
    /// The vest's place (`PlayerSlot`; the anchor slot while worn).
    vest: ItemPlace,
    /// The main-inventory anchor while the vest is worn, restored on close.
    anchor: Option<u32>,
    /// The vest tier's bank count (menu shows `banks * 9` slots of its half).
    banks: u8,
    /// Which half this menu edits: filter templates or real storage stacks.
    kind: VestMenuKind,
}

/// Open vest menus by `(player uuid, window)`; `menu_clicked` moves nothing
/// itself, so this map is how a click finds its vest again.
pub type OpenMenus = BTreeMap<(u128, i32), OpenVestMenu>;

/// The vest item's own part: upstream `UVVestItem.use` — a right click with a
/// held vest opens the storage menu standing and the filter menu crouching,
/// on the server only (`Player.isCrouching` read through the pin's
/// `is_secondary_use_active`). A consuming answer means the use took the
/// click; anything else leaves it to the game.
pub struct VestUse {
    /// The open-menu registry shared with the mod's `Hooks` (see `lib.rs`).
    pub menus: Arc<Mutex<OpenMenus>>,
}

#[mod_api::horizon_part]
impl ItemPart for VestUse {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let player = host.player(event.player)?;
        if !is_vest(&event.stack.item().id(&*host)) {
            return None;
        }
        let sneaking = player.is_secondary_use_active(&*host).unwrap_or(false);
        let answer = open_vest_menu(host, player, &self.menus, use_open_kind(sneaking));
        answer
            .contains("opened")
            .then_some(InteractionResult::Consume)
    }
}

/// The container slot menu index `index` shows for the storage half.
fn half_global_slot(kind: VestMenuKind, index: usize, banks: u8) -> Option<usize> {
    match kind {
        VestMenuKind::Filters => None,
        VestMenuKind::Storage => storage_menu_global_slot(index, banks),
    }
}

/// The menu's items. Storage shows the vest's real container stacks; filters show
/// display stacks built from the template ids/counts in custom data (a template is
/// never an item in the container, so nothing here can be withdrawn or spilled).
fn vest_menu_items(
    host: &mut dyn ServerHost,
    place: &ItemPlace,
    banks: u8,
    kind: VestMenuKind,
) -> Vec<Option<ItemStack>> {
    match kind {
        VestMenuKind::Storage => (0..usize::from(banks) * HOTBAR_SLOTS)
            .map(|index| {
                half_global_slot(kind, index, banks)
                    .and_then(|global| nest(place, global).stack(host))
            })
            .collect(),
        VestMenuKind::Filters => {
            let templates = place
                .stack(host)
                .map(|stack| templates_of_stack(&stack, banks))
                .unwrap_or_default();
            (0..usize::from(banks) * HOTBAR_SLOTS)
                .map(|index| {
                    filter_menu_template_index(index, banks)
                        .and_then(|template| templates.get(template))
                        .and_then(|template| template_display_stack(host, template))
                })
                .collect()
        }
    }
}

/// Open `kind`'s menu for the acting player's vest (upstream's menus: every
/// slot of the half, titled "Filters" or "Utility Vest"). A worn vest is
/// anchored exactly as `save`/`restock` anchor it, but the anchor is *kept*
/// until the menu closes ([`on_menu_closed`]); every failure path after
/// anchoring restores the worn vest before answering.
pub fn open_vest_menu(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    menus: &Mutex<OpenMenus>,
    kind: VestMenuKind,
) -> String {
    let Some((place, anchor)) = placed_vest(host, player) else {
        return "hold a vest".to_owned();
    };
    let Some((id, banks)) = vest_at(host, &place) else {
        finish_worn(host, player, anchor);
        return "hold a vest".to_owned();
    };
    let rows = match kind {
        VestMenuKind::Filters => filter_menu_rows(banks),
        VestMenuKind::Storage => storage_menu_rows(banks),
    };
    let Some(rows) = rows else {
        finish_worn(host, player, anchor);
        return "hold a vest".to_owned();
    };
    if !acting_vest_ok(host, player, &place) {
        finish_worn(host, player, anchor);
        return "unavailable player".to_owned();
    }
    let items = vest_menu_items(host, &place, banks, kind);
    let title = match kind {
        VestMenuKind::Filters => "Filters",
        VestMenuKind::Storage => "Utility Vest",
    };
    let window = host
        .open_menu(
            player.uuid(),
            rows,
            Text::literal(title),
            items,
            MenuReplace::CloseFirst,
        )
        .ok()
        .flatten();
    let Some(window) = window else {
        finish_worn(host, player, anchor);
        return format!("{title} menu failed to open");
    };
    menus
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(
            (player.uuid(), window),
            OpenVestMenu {
                vest: place,
                anchor,
                banks,
                kind,
            },
        );
    let label = match kind {
        VestMenuKind::Filters => "filter",
        VestMenuKind::Storage => "storage",
    };
    format!("{label} menu opened for {id}")
}

/// Re-show the vest's half in its open menu (after a write to it).
fn refresh_vest_menu(
    host: &mut dyn ServerHost,
    uuid: u128,
    window: i32,
    place: &ItemPlace,
    banks: u8,
    kind: VestMenuKind,
) {
    let items = vest_menu_items(host, place, banks, kind);
    let _ = host.menu_set_items(uuid, window, items);
}

/// A stack as the pure rules see it (item id + count).
fn plain_of(host: &dyn Host, stack: &Option<ItemStack>) -> Option<SlotStack> {
    stack.as_ref().map(|stack| SlotStack {
        item: stack.item().id(host),
        count: stack.count(),
    })
}

/// The region a menu slot belongs to, and (for player slots) its player
/// inventory index. `None` for outside slots, hidden slots past the menu,
/// and the anchored vest's own slot, which takes no click in any mode.
fn click_region(
    host: &dyn Host,
    menu: &MenuRef,
    open: &OpenVestMenu,
    slot: i32,
) -> Option<(MenuRegion, Option<usize>)> {
    let menu_slot = usize::try_from(slot).ok()?;
    match menu.slot_backing(host, menu_slot) {
        Some(MenuSlotBacking::Native(index)) if index < usize::from(open.banks) * HOTBAR_SLOTS => {
            let region = match open.kind {
                VestMenuKind::Filters => MenuRegion::Filter(index),
                VestMenuKind::Storage => MenuRegion::Storage(index),
            };
            Some((region, None))
        }
        Some(MenuSlotBacking::Player(index)) => {
            let ItemPlace::PlayerSlot {
                slot: vest_slot, ..
            } = open.vest
            else {
                return None;
            };
            if i32::try_from(index).ok() == Some(vest_slot) {
                return None;
            }
            Some((MenuRegion::Inventory(menu_slot), Some(index)))
        }
        _ => None,
    }
}

/// The place and current stack of one menu region.
fn slot_place_and_stack(
    host: &mut dyn ServerHost,
    menu: &MenuRef,
    open: &OpenVestMenu,
    region: MenuRegion,
) -> Option<(ItemPlace, Option<ItemStack>)> {
    let place = match region {
        // A filter slot has no item place: templates are ids/counts in custom
        // data. The vest's own place stands in so snapshot callers have a value;
        // filter entries are never move sources or destinations (the new-mode
        // dispatch excludes filter slots and pickup-all marks them unpickable).
        MenuRegion::Filter(_) => open.vest.clone(),
        MenuRegion::Storage(index) => {
            nest(&open.vest, storage_menu_global_slot(index, open.banks)?)
        }
        MenuRegion::Inventory(index) => ItemPlace::MenuSlot {
            menu: *menu,
            slot: index,
        },
    };
    let stack = match region {
        MenuRegion::Filter(index) => {
            let template_index = filter_menu_template_index(index, open.banks)?;
            let vest_stack = place.stack(host)?;
            let templates = templates_of_stack(&vest_stack, open.banks);
            templates
                .get(template_index)
                .and_then(|template| template_display_stack(host, template))
        }
        _ => place.stack(host),
    };
    Some((place, stack))
}

/// Clear one filter template in one checked transaction (the execution
/// behind `FilterClick::ClearTemplate`, shared with drag ops that pass a
/// filter slot), then re-show the filter half.
fn execute_clear_template(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    open: &OpenVestMenu,
    uuid: u128,
    window: i32,
    filter_index: usize,
) {
    let Some(template_index) = filter_menu_template_index(filter_index, open.banks) else {
        return;
    };
    if !acting_vest_ok(host, player, &open.vest) {
        return;
    }
    let cleared = host.transaction(|host, tx| {
        if !acting_vest_ok(host, player, &open.vest) {
            return Err(());
        }
        let Some(current) = open.vest.stack(host) else {
            return Err(());
        };
        let mut templates = templates_of_stack(&current, open.banks);
        let Some(slot) = templates.get_mut(template_index) else {
            return Err(());
        };
        *slot = None;
        if write_templates(host, tx, player, &open.vest, &templates) {
            Ok::<(), ()>(())
        } else {
            Err(())
        }
    });
    if cleared.is_ok() {
        refresh_vest_menu(
            host,
            uuid,
            window,
            &open.vest,
            open.banks,
            VestMenuKind::Filters,
        );
    }
}

/// The menu place backing player inventory index `other_index` (a hotbar
/// slot or the off hand), for SWAP. The anchored vest's own slot is never
/// a swap source: the anchor must stay put until close.
fn other_slot_place(
    host: &dyn Host,
    menu: &MenuRef,
    open: &OpenVestMenu,
    other_index: usize,
) -> Option<ItemPlace> {
    let ItemPlace::PlayerSlot {
        slot: vest_slot, ..
    } = open.vest
    else {
        return None;
    };
    if usize::try_from(vest_slot).ok() == Some(other_index) {
        return None;
    }
    let slots = usize::from(open.banks) * HOTBAR_SLOTS;
    for menu_slot in 0..slots + 64 {
        if let Some(MenuSlotBacking::Player(index)) = menu.slot_backing(host, menu_slot)
            && index == other_index
        {
            return Some(ItemPlace::MenuSlot {
                menu: *menu,
                slot: menu_slot,
            });
        }
    }
    None
}

/// Execute a SWAP click (mode 2) outside filter slots: exchange the clicked
/// slot with the hotbar slot or off hand named by `button`, whole stacks,
/// all-or-nothing in one checked transaction.
#[allow(clippy::too_many_arguments)]
fn execute_swap(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    menu: &MenuRef,
    open: &OpenVestMenu,
    event: &MenuClickedEvent,
    region: MenuRegion,
    clicked_player_index: Option<usize>,
    slot_place: &ItemPlace,
    slot_stack: &Option<ItemStack>,
) {
    let Ok(other_index) = usize::try_from(event.button) else {
        return;
    };
    let Some(other_place) = other_slot_place(&*host, menu, open, other_index) else {
        return;
    };
    let other_stack = other_place.stack(host);
    let slot_plain = plain_of(&*host, slot_stack);
    let other_plain = plain_of(&*host, &other_stack);
    if !swap_plan(
        region,
        slot_plain.as_ref(),
        other_plain.as_ref(),
        event.button,
        clicked_player_index,
    ) {
        return;
    }
    execute_swap_exchange(
        host,
        player,
        open,
        slot_place,
        slot_stack,
        &other_place,
        &other_stack,
    );
    if matches!(region, MenuRegion::Storage(_)) {
        refresh_vest_menu(
            host,
            event.uuid,
            event.window,
            &open.vest,
            open.banks,
            VestMenuKind::Storage,
        );
    }
}

/// Exchange two places' whole stacks in one checked transaction.
fn execute_swap_exchange(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    open: &OpenVestMenu,
    slot_place: &ItemPlace,
    slot_stack: &Option<ItemStack>,
    other_place: &ItemPlace,
    other_stack: &Option<ItemStack>,
) {
    let _ = host.transaction(|host, tx| {
        if !acting_vest_ok(host, player, &open.vest) {
            return Err(());
        }
        if let Some(stack) = slot_stack {
            let res = ItemResource::of(stack);
            if slot_place.extract(host, tx, &res, stack.count()) != stack.count() {
                return Err(());
            }
        }
        if let Some(stack) = other_stack {
            let res = ItemResource::of(stack);
            if other_place.extract(host, tx, &res, stack.count()) != stack.count() {
                return Err(());
            }
        }
        if let Some(stack) = other_stack {
            let res = ItemResource::of(stack);
            if slot_place.insert(host, tx, &res, stack.count()) != stack.count() {
                return Err(());
            }
        }
        if let Some(stack) = slot_stack {
            let res = ItemResource::of(stack);
            if other_place.insert(host, tx, &res, stack.count()) != stack.count() {
                return Err(());
            }
        }
        Ok::<(), ()>(())
    });
}

/// Execute a THROW click (mode 4) outside filter slots: take one or the
/// whole clicked stack out (checked), then throw it from the player's
/// eyes. A refused toss puts the stack back in its slot.
#[allow(clippy::too_many_arguments)]
fn execute_throw(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    open: &OpenVestMenu,
    event: &MenuClickedEvent,
    region: MenuRegion,
    slot_place: &ItemPlace,
    slot_stack: &Option<ItemStack>,
) {
    let slot_plain = plain_of(&*host, slot_stack);
    let Some(amount) = throw_plan(slot_plain.as_ref(), event.button, true) else {
        return;
    };
    let Some(stack) = slot_stack.clone() else {
        return;
    };
    let mut thrown = stack.clone();
    if thrown.set_count(amount).is_err() {
        return;
    }
    let res = ItemResource::of(&stack);
    let taken = host.transaction(|host, tx| {
        if !acting_vest_ok(host, player, &open.vest) {
            return Err(());
        }
        if slot_place.extract(host, tx, &res, amount) == amount {
            Ok::<(), ()>(())
        } else {
            Err(())
        }
    });
    if taken.is_err() {
        return;
    }
    // `Ok(None)` means the stack is in the world. Anything else (a mod's
    // item_toss veto hands the untouched stack back; a backend error) means
    // nothing was thrown: put the extracted stack back in its slot.
    if !matches!(player.drop_stack(host, thrown.clone(), true), Ok(None)) {
        let _ = host.transaction(|host, tx| {
            if !acting_vest_ok(host, player, &open.vest) {
                return Err(());
            }
            let res = ItemResource::of(&thrown);
            if slot_place.insert(host, tx, &res, amount) == amount {
                Ok::<(), ()>(())
            } else {
                Err(())
            }
        });
    }
    if matches!(region, MenuRegion::Storage(_)) {
        refresh_vest_menu(
            host,
            event.uuid,
            event.window,
            &open.vest,
            open.banks,
            VestMenuKind::Storage,
        );
    }
}

/// Execute a CLONE click (mode 3) outside filter slots: in creative, with
/// an empty cursor, the clicked stack copies onto the cursor at its full
/// capacity (the source slot keeps its stack).
#[allow(clippy::too_many_arguments)]
fn execute_clone(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    open: &OpenVestMenu,
    slot_stack: &Option<ItemStack>,
    cursor_place: &ItemPlace,
) {
    let creative = player.is_creative(host).unwrap_or(false);
    let slot_plain = plain_of(&*host, slot_stack);
    let Some(count) = clone_plan(slot_plain.as_ref(), creative, true) else {
        return;
    };
    let Some(stack) = slot_stack.clone() else {
        return;
    };
    let mut copy = stack.clone();
    if copy.set_count(count).is_err() {
        return;
    }
    let res = ItemResource::of(&copy);
    let _ = host.transaction(|host, tx| {
        if !acting_vest_ok(host, player, &open.vest) {
            return Err(());
        }
        if cursor_place.insert(host, tx, &res, count) == count {
            Ok::<(), ()>(())
        } else {
            Err(())
        }
    });
}

/// Execute a double-click gather (mode 6) outside filter slots over a
/// whole-menu snapshot in menu order (vest half first, then the player's
/// slots as the menu enumerates them; the anchored vest slot never gives).
#[allow(clippy::too_many_arguments)]
fn execute_pickup_all(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    menu: &MenuRef,
    open: &OpenVestMenu,
    event: &MenuClickedEvent,
    region: MenuRegion,
    cursor_place: &ItemPlace,
    cursor: &Option<ItemStack>,
) {
    struct Snap {
        place: ItemPlace,
        stack: Option<ItemStack>,
        region: MenuRegion,
        pickable: bool,
    }
    let slots = usize::from(open.banks) * HOTBAR_SLOTS;
    let mut snap: Vec<Snap> = Vec::new();
    for index in 0..slots {
        let region = match open.kind {
            VestMenuKind::Filters => MenuRegion::Filter(index),
            VestMenuKind::Storage => MenuRegion::Storage(index),
        };
        let Some((place, stack)) = slot_place_and_stack(host, menu, open, region) else {
            continue;
        };
        snap.push(Snap {
            place,
            stack,
            region,
            pickable: open.kind == VestMenuKind::Storage,
        });
    }
    let vest_slot = match open.vest {
        ItemPlace::PlayerSlot { slot, .. } => usize::try_from(slot).ok(),
        _ => None,
    };
    for menu_slot in 0..slots + 64 {
        let Some(MenuSlotBacking::Player(index)) = menu.slot_backing(host, menu_slot) else {
            continue;
        };
        if index > 40 {
            continue;
        }
        let place = ItemPlace::MenuSlot {
            menu: *menu,
            slot: menu_slot,
        };
        let stack = place.stack(host);
        snap.push(Snap {
            place,
            stack,
            region: MenuRegion::Inventory(menu_slot),
            pickable: Some(index) != vest_slot,
        });
    }
    let Some(clicked_index) = snap.iter().position(|entry| entry.region == region) else {
        return;
    };
    let plains: Vec<Option<SlotStack>> = snap.iter().map(|e| plain_of(&*host, &e.stack)).collect();
    let pickable: Vec<bool> = snap.iter().map(|e| e.pickable).collect();
    let cursor_plain = plain_of(&*host, cursor);
    let plan = pickup_all_plan(
        cursor_plain.as_ref(),
        clicked_index,
        event.button,
        &plains,
        &pickable,
    );
    if plan.is_empty() {
        return;
    }
    let touched_storage = plan
        .iter()
        .any(|mv| matches!(snap[mv.slot].region, MenuRegion::Storage(_)));
    let done = host.transaction(|host, tx| {
        if !acting_vest_ok(host, player, &open.vest) {
            return Err(());
        }
        for mv in &plan {
            let entry = &snap[mv.slot];
            let Some(stack) = entry.stack.as_ref() else {
                return Err(());
            };
            if !move_checked(host, tx, &entry.place, cursor_place, stack, mv.count) {
                return Err(());
            }
        }
        Ok::<(), ()>(())
    });
    if done.is_ok() && touched_storage {
        refresh_vest_menu(
            host,
            event.uuid,
            event.window,
            &open.vest,
            open.banks,
            VestMenuKind::Storage,
        );
    }
}

/// Dispatch one SWAP/THROW/CLONE/PICKUP_ALL click outside filter slots
/// (filter slots follow `filter_click`'s branch instead).
#[allow(clippy::too_many_arguments)]
fn execute_new_mode_click(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    menu: &MenuRef,
    open: &OpenVestMenu,
    event: &MenuClickedEvent,
    region: MenuRegion,
    clicked_player_index: Option<usize>,
    slot_place: &ItemPlace,
    slot_stack: &Option<ItemStack>,
    cursor_place: &ItemPlace,
    cursor: &Option<ItemStack>,
) {
    if !player_available(host, player) {
        return;
    }
    if is_swap(event.mode) {
        execute_swap(
            host,
            player,
            menu,
            open,
            event,
            region,
            clicked_player_index,
            slot_place,
            slot_stack,
        );
    } else if is_throw(event.mode) {
        if cursor.is_none() {
            execute_throw(host, player, open, event, region, slot_place, slot_stack);
        }
    } else if is_clone(event.mode) {
        if cursor.is_none() {
            execute_clone(host, player, open, slot_stack, cursor_place);
        }
    } else if is_pickup_all(event.mode) {
        execute_pickup_all(
            host,
            player,
            menu,
            open,
            event,
            region,
            cursor_place,
            cursor,
        );
    }
}

/// A click in an open filter menu. The pin's `menu_clicked` moved nothing:
/// this glue executes the pure `filter_click` plan — template writes against
/// the vest's filter half (checked, one transaction, acting-player scoped),
/// cursor<->inventory moves through the menu's own places. A click on the
/// anchored vest's own inventory slot is refused: the anchor must stay put
/// until close so the worn vest can be restored whole.
pub fn on_menu_clicked(
    host: &mut dyn ServerHost,
    event: &MenuClickedEvent,
    menus: &Mutex<OpenMenus>,
) {
    let open = {
        let guard = menus
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.get(&(event.uuid, event.window)).cloned()
    };
    let Some(open) = open else {
        return;
    };
    let Some(menu) = host.menu(event.uuid, event.window) else {
        return;
    };
    let Some(player) = host.player(event.uuid) else {
        return;
    };
    let Some((region, clicked_player_index)) = click_region(&*host, &menu, &open, event.slot)
    else {
        return;
    };
    let cursor_place = menu.cursor();
    let cursor = cursor_place.stack(host);
    let Some((slot_place, slot_stack)) = slot_place_and_stack(host, &menu, &open, region) else {
        return;
    };
    let slot_plain = plain_of(&*host, &slot_stack);
    let cursor_plain = plain_of(&*host, &cursor);
    if !matches!(region, MenuRegion::Filter(_))
        && (is_swap(event.mode)
            || is_throw(event.mode)
            || is_clone(event.mode)
            || is_pickup_all(event.mode))
    {
        execute_new_mode_click(
            host,
            player,
            &menu,
            &open,
            event,
            region,
            clicked_player_index,
            &slot_place,
            &slot_stack,
            &cursor_place,
            &cursor,
        );
        return;
    }
    if open.kind == VestMenuKind::Storage {
        // Storage menu: real stacks move between the cursor and the vest's
        // storage half. `RejectVestPlacement` is upstream's `mayPlace`: a
        // vest coming from the cursor is refused and nothing moves.
        let plan = storage_click(
            region,
            slot_plain.as_ref(),
            cursor_plain.as_ref(),
            event.button == 1,
            event.mode,
        );
        if matches!(plan, StorageClick::QuickMove) {
            if !player_available(host, player) {
                return;
            }
            if execute_quick_move(host, player, &menu, &open, region, &slot_place, &slot_stack) {
                refresh_vest_menu(
                    host,
                    event.uuid,
                    event.window,
                    &open.vest,
                    open.banks,
                    VestMenuKind::Storage,
                );
            }
            return;
        }
        let move_plan = match plan {
            StorageClick::Nothing | StorageClick::RejectVestPlacement => return,
            StorageClick::PickUp => MovePlan::PickUp,
            StorageClick::PutDown => MovePlan::PutDown,
            StorageClick::Swap => MovePlan::Swap,
            StorageClick::PickUpHalf { amount } => MovePlan::PickUpHalf(amount),
            StorageClick::PlaceOne => MovePlan::PlaceOne,
            // Handled above, before this match: a quick-move never reaches
            // the cursor-move executor.
            StorageClick::QuickMove => return,
        };
        if !player_available(host, player) {
            return;
        }
        let moved = execute_cursor_move(
            host,
            &slot_place,
            &cursor_place,
            &slot_stack,
            &cursor,
            move_plan,
        );
        if moved && matches!(region, MenuRegion::Storage(_)) {
            refresh_vest_menu(
                host,
                event.uuid,
                event.window,
                &open.vest,
                open.banks,
                VestMenuKind::Storage,
            );
        }
        return;
    }
    let plan = filter_click(
        region,
        slot_plain.as_ref(),
        cursor_plain.as_ref(),
        event.button == 1,
        event.mode,
    );
    match plan {
        FilterClick::Nothing => {}
        FilterClick::RejectVest => {
            // Upstream: `ERROR_REJECTED` ("Crashing entry! Rejected") and the
            // container closes. `menu_closed` restores the worn vest.
            let _ = player.tell(host, Text::literal("Crashing entry! Rejected"));
            host.close_menu(event.uuid);
        }
        FilterClick::SetTemplate { filter_index } => {
            let (Some(template_from), Some(template_index)) = (
                cursor.as_ref(),
                filter_menu_template_index(filter_index, open.banks),
            ) else {
                return;
            };
            // The template is the cursor item's id with count one, in custom data:
            // the cursor stack itself is never consumed or moved.
            let template = SlotStack::new(&template_from.item().id(&*host), 1);
            if !acting_vest_ok(host, player, &open.vest) {
                return;
            }
            let placed = host.transaction(|host, tx| {
                if !acting_vest_ok(host, player, &open.vest) {
                    return Err(());
                }
                let Some(current) = open.vest.stack(host) else {
                    return Err(());
                };
                let mut templates = templates_of_stack(&current, open.banks);
                let Some(slot) = templates.get_mut(template_index) else {
                    return Err(());
                };
                *slot = Some(template.clone());
                if write_templates(host, tx, player, &open.vest, &templates) {
                    Ok::<(), ()>(())
                } else {
                    Err(())
                }
            });
            if placed.is_ok() {
                refresh_vest_menu(
                    host,
                    event.uuid,
                    event.window,
                    &open.vest,
                    open.banks,
                    VestMenuKind::Filters,
                );
            }
        }
        FilterClick::ClearTemplate { filter_index } => {
            execute_clear_template(host, player, &open, event.uuid, event.window, filter_index);
        }
        FilterClick::PickUp
        | FilterClick::PutDown
        | FilterClick::Swap
        | FilterClick::PickUpHalf { .. }
        | FilterClick::PlaceOne => {
            if !player_available(host, player) {
                return;
            }
            let move_plan = match plan {
                FilterClick::PickUp => MovePlan::PickUp,
                FilterClick::PutDown => MovePlan::PutDown,
                FilterClick::Swap => MovePlan::Swap,
                FilterClick::PickUpHalf { amount } => MovePlan::PickUpHalf(amount),
                FilterClick::PlaceOne => MovePlan::PlaceOne,
                _ => return,
            };
            let _ = execute_cursor_move(
                host,
                &slot_place,
                &cursor_place,
                &slot_stack,
                &cursor,
                move_plan,
            );
        }
    }
}

/// One cursor<->slot move both menu kinds share (vanilla pickup semantics).
#[derive(Clone, Copy)]
enum MovePlan {
    PickUp,
    PutDown,
    Swap,
    PickUpHalf(u32),
    PlaceOne,
}

/// Execute one shift-click quick-move in the storage menu (upstream
/// `UVInventoryMenu.quickMoveStack`): inventory -> storage fills the storage
/// half in slot order, storage -> inventory fills the player's menu slots in
/// menu order (the order `slot_backing` enumerates them, as upstream's slot
/// list does). The pure [`quick_move_plan`] proposes the counts; every move
/// is checked inside one transaction, so a stale destination refuses the
/// whole click and nothing is half-moved. The anchored vest's own inventory
/// slot is never a destination.
fn execute_quick_move(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    menu: &MenuRef,
    open: &OpenVestMenu,
    region: MenuRegion,
    source_place: &ItemPlace,
    source_stack: &Option<ItemStack>,
) -> bool {
    fn plain_of(host: &dyn Host, stack: &Option<ItemStack>) -> Option<SlotStack> {
        stack.as_ref().map(|stack| SlotStack {
            item: stack.item().id(host),
            count: stack.count(),
        })
    }
    let slots = usize::from(open.banks) * HOTBAR_SLOTS;
    let mut destinations: Vec<(ItemPlace, Option<SlotStack>)> = Vec::new();
    match region {
        MenuRegion::Inventory(_) => {
            for index in 0..slots {
                let Some(global) = storage_menu_global_slot(index, open.banks) else {
                    continue;
                };
                let place = nest(&open.vest, global);
                let held = place.stack(host);
                let plain = plain_of(&*host, &held);
                destinations.push((place, plain));
            }
        }
        MenuRegion::Storage(_) => {
            let ItemPlace::PlayerSlot {
                slot: anchor_slot, ..
            } = open.vest
            else {
                return false;
            };
            // Menu slots past the vest's own are the player's, in menu order;
            // scan a generous window past them and keep the inventory slots
            // (backing `Player(0..36)`), never the anchor the vest sits in.
            for menu_slot in 0..slots + 64 {
                let Some(MenuSlotBacking::Player(index)) = menu.slot_backing(host, menu_slot)
                else {
                    continue;
                };
                if index >= 36 || i32::try_from(index).ok() == Some(anchor_slot) {
                    continue;
                }
                let place = ItemPlace::MenuSlot {
                    menu: *menu,
                    slot: menu_slot,
                };
                let held = place.stack(host);
                let plain = plain_of(&*host, &held);
                destinations.push((place, plain));
            }
        }
        MenuRegion::Filter(_) => return false,
    }
    let source_plain = plain_of(&*host, source_stack);
    let dest_plains: Vec<Option<SlotStack>> = destinations
        .iter()
        .map(|(_, plain)| plain.clone())
        .collect();
    let plan = quick_move_plan(source_plain.as_ref(), &dest_plains);
    if plan.is_empty() || !acting_vest_ok(host, player, &open.vest) {
        return false;
    }
    let Some(source) = source_stack.as_ref() else {
        return false;
    };
    host.transaction(|host, tx| {
        if !acting_vest_ok(host, player, &open.vest) {
            return Err(());
        }
        for movement in &plan {
            let Some((dest_place, _)) = destinations.get(movement.dest) else {
                return Err(());
            };
            if !move_checked(host, tx, source_place, dest_place, source, movement.count) {
                return Err(());
            }
        }
        Ok::<(), ()>(())
    })
    .is_ok()
}

/// Execute one cursor move in a single transaction with checked counts.
/// Answers whether anything moved (a partial `PutDown` still counts: the
/// cursor keeps the remainder, as vanilla does).
fn execute_cursor_move(
    host: &mut dyn ServerHost,
    from: &ItemPlace,
    to: &ItemPlace,
    slot_stack: &Option<ItemStack>,
    cursor: &Option<ItemStack>,
    plan: MovePlan,
) -> bool {
    let result = host.transaction(|host, tx| {
        let moved = match plan {
            MovePlan::PickUp => slot_stack
                .as_ref()
                .is_some_and(|stack| move_checked(host, tx, from, to, stack, stack.count())),
            MovePlan::PutDown => cursor.as_ref().is_some_and(|stack| {
                let placed = from.insert(host, tx, &ItemResource::of(stack), stack.count());
                placed > 0 && to.extract(host, tx, &ItemResource::of(stack), placed) == placed
            }),
            MovePlan::Swap => {
                let (Some(in_slot), Some(carried)) = (slot_stack, cursor) else {
                    return Err(());
                };
                let slot_resource = ItemResource::of(in_slot);
                let carried_resource = ItemResource::of(carried);
                // Extract BOTH stacks before inserting either: without extracting
                // the carried stack from the cursor (`to`), the insert below left
                // the carried stack on the cursor AND in the slot — a full-stack
                // duplication on every swap click (#1880, fixed in 0.1.14).
                from.extract(host, tx, &slot_resource, in_slot.count()) == in_slot.count()
                    && to.extract(host, tx, &carried_resource, carried.count()) == carried.count()
                    && from.insert(host, tx, &carried_resource, carried.count()) == carried.count()
                    && to.insert(host, tx, &slot_resource, in_slot.count()) == in_slot.count()
            }
            MovePlan::PickUpHalf(amount) => slot_stack
                .as_ref()
                .is_some_and(|stack| move_checked(host, tx, from, to, stack, amount)),
            MovePlan::PlaceOne => cursor.as_ref().is_some_and(|stack| {
                let placed = from.insert(host, tx, &ItemResource::of(stack), 1);
                placed == 1 && to.extract(host, tx, &ItemResource::of(stack), 1) == 1
            }),
        };
        if moved { Ok::<(), ()>(()) } else { Err(()) }
    });
    result.is_ok()
}

/// Move `count` of `stack`'s resource `from` -> `to`, both counts checked.
fn move_checked(
    host: &mut dyn ServerHost,
    tx: &Transaction,
    from: &ItemPlace,
    to: &ItemPlace,
    stack: &ItemStack,
    count: u32,
) -> bool {
    let resource = ItemResource::of(stack);
    from.extract(host, tx, &resource, count) == count
        && to.insert(host, tx, &resource, count) == count
}

/// A filter menu closed (player close, replacement, or leave): forget it and
/// put a worn vest back in the body slot, carrying its current stack. Only a
/// vest still sitting in the anchor slot is restored; anything else there
/// means the anchor was disturbed outside our clicks, and the body slot is
/// left exactly as it is rather than overwritten with a non-vest stack.
pub fn on_menu_closed(
    host: &mut dyn ServerHost,
    event: &MenuClosedEvent,
    menus: &Mutex<OpenMenus>,
) {
    let removed = menus
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(&(event.uuid, event.window));
    let Some(open) = removed else {
        return;
    };
    if let Some(free) = open.anchor
        && let Some(player) = host.player(event.uuid)
    {
        let still_vest = player
            .inventory_slots(host)
            .and_then(|slots| {
                slots
                    .into_iter()
                    .find(|(slot, _)| *slot == free)
                    .map(|(_, stack)| stack)
            })
            .is_some_and(|stack| is_vest(&stack.item().id(&*host)));
        if still_vest {
            restore_worn_vest(host, player, free);
        }
    }
}
