//! `InventoryUtils`, the parts that only move stacks between the 36 main slots and the chest.

use mod_api::{ClientHost, Hand, ItemStack, MenuClick, SwapWith, Tag};

use crate::flags;
use crate::options::tw;
use crate::tools::{component, field, number};

/// The player inventory menu's order over `isRegularInventorySlot`: the backpack, then the hotbar.
fn slot_order() -> impl DoubleEndedIterator<Item = usize> {
    (9..36).chain(0..9)
}

pub(crate) fn id(host: &dyn ClientHost, stack: &ItemStack) -> String {
    stack.item().id(host)
}

pub(crate) fn max_damage(host: &dyn ClientHost, stack: &ItemStack) -> u32 {
    let patch = stack.components().and_then(|c| {
        c.as_nbt()
            .iter()
            .find(|(k, _)| k.to_string_lossy() == "minecraft:max_damage")
            .and_then(|(_, v)| format!("{v:?}").chars().filter(char::is_ascii_digit).collect::<String>().parse().ok())
    });
    patch.or_else(|| host.max_damage(stack.item())).unwrap_or(0)
}

pub(crate) fn remaining(host: &dyn ClientHost, stack: &ItemStack) -> u32 {
    max_damage(host, stack).saturating_sub(stack.damage())
}

pub(crate) fn enchant(stack: &ItemStack, name: &str) -> u32 {
    let full = format!("minecraft:{name}");
    stack.enchantments().into_iter().find(|(id, _)| *id == full).map_or(0, |(_, level)| level)
}

/// `getMinDurability`.
pub(crate) fn min_durability(host: &dyn ClientHost, stack: &ItemStack) -> u32 {
    if !flags::tweak(tw::SWAP_ALMOST_BROKEN_TOOLS)
        || (flags::bool("toolSwapAllowUnenchantedToBreak") && stack.enchantments().is_empty())
    {
        return 0;
    }
    let mut min = flags::int("itemSwapDurabilityThreshold") as u32;
    let max = max_damage(host, stack);
    if max <= 100 && min <= 20 && f64::from(min) / f64::from(max) > 0.08 {
        min = (f64::from(max) * 0.08).ceil() as u32;
    }
    min
}

/// `hasSameIshEnchantments`.
fn same_ish_enchants(reference: &ItemStack, stack: &ItemStack) -> bool {
    for name in ["silk_touch", "fortune"] {
        let level = enchant(reference, name);
        if level > 0 {
            return enchant(stack, name) >= level;
        }
    }
    true
}

/// `findSlotWithSuitableReplacementToolWithDurabilityLeft`.
fn replacement(host: &dyn ClientHost, inv: &[Option<ItemStack>], reference: &ItemStack, left: u32) -> Option<usize> {
    slot_order().find(|&i| {
        inv[i].as_ref().is_some_and(|s| {
            s.same_item(reference) && remaining(host, s) >= left && same_ish_enchants(reference, s)
        })
    })
}

/// `swapItemToHand` for the main hand.
pub(crate) fn to_hand(host: &mut dyn ClientHost, slot: usize) -> bool {
    let Some(selected) = host.local_selected_slot() else { return false };
    if slot < 9 {
        host.select_hotbar_slot(slot as u8).is_ok()
    } else {
        host.swap_inventory_slots(slot as u8, selected)
    }
}

fn main_hand(host: &dyn ClientHost) -> Option<(u8, Vec<Option<ItemStack>>)> {
    let selected = host.local_selected_slot()?;
    let inv = host.local_inventory().filter(|i| i.len() >= 36)?;
    Some((selected, inv))
}

/// An inventory slot's number in the player's own menu.
pub(crate) fn menu_slot(slot: usize) -> usize {
    if slot < 9 { 36 + slot } else { slot }
}

/// `swapItemToHand` for either hand.
fn to_either_hand(host: &mut dyn ClientHost, slot: usize, off: bool) -> bool {
    if !off {
        return to_hand(host, slot);
    }
    let Some(menu) = host.local_player().and_then(|p| p.container_menu(host)) else { return false };
    menu.click(host, &[MenuClick::Swap { slot: menu_slot(slot), with: SwapWith::Offhand }])
}

/// `trySwapCurrentToolIfNearlyBroken`, both hands.
pub fn swap_if_nearly_broken(host: &mut dyn ClientHost) {
    if !flags::tweak(tw::SWAP_ALMOST_BROKEN_TOOLS) || host.screen_menu().is_some() {
        return;
    }
    for off in [false, true] {
        swap_hand_if_nearly_broken(host, off);
    }
}

fn swap_hand_if_nearly_broken(host: &mut dyn ClientHost, off: bool) {
    let Some((selected, inv)) = main_hand(host) else { return };
    let held = if off { host.local_held_stack(Hand::Off) } else { inv[usize::from(selected)].clone() };
    let Some(stack) = held else { return };
    let min = min_durability(host, &stack);
    if max_damage(host, &stack) == 0 || remaining(host, &stack) > min {
        return;
    }
    let found = replacement(host, &inv, &stack, min + 1)
        .map(|slot| (slot, "Swapped a low durability item for one with more durability"))
        .or_else(|| {
            let empty = slot_order().find(|&i| inv[i].is_none())?;
            Some((empty, "Swapped a low durability item off the player's hand"))
        })
        .or_else(|| {
            let dummy = slot_order().find(|&i| inv[i].as_ref().is_some_and(|s| max_damage(host, s) == 0))?;
            Some((dummy, "Swapped a low durability item for a dummy item"))
        });
    if let Some((slot, message)) = found
        && to_either_hand(host, slot, off)
    {
        flags::message(message.to_string());
    }
}

const TOTEM: &str = "minecraft:totem_of_undying";

/// The player's own singleplayer world. Horizon's mod registry only allows replacing a used totem there.
fn own_world(host: &dyn ClientHost) -> bool {
    host.client_session().client_server().is_some_and(|s| s.integrated_local)
}

/// `stackBeforeUse` and `hotbarSlot` for both hands, with `tryRestockHand`.
#[derive(Default)]
pub struct Restock {
    cached: [Option<(u8, ItemStack)>; 2],
    /// Client ticks since attack and use were let go: the server's answer comes a little later.
    idle: u32,
    /// A totem that just saved the player, per hand, and the ticks left to replace it.
    totem: [u8; 2],
}

impl Restock {
    fn allowed(host: &dyn ClientHost, stack: &ItemStack) -> bool {
        let id = id(host, stack);
        if id == TOTEM && !own_world(host) {
            return false;
        }
        crate::tweaks::allowed("handRestockListType", "handRestockBlackList", "handRestockWhiteList", &id)
            && crate::link::restock_allowed(&id)
    }

    /// `cacheStackInHand`.
    pub fn cache(&mut self, host: &dyn ClientHost) {
        if !flags::tweak(tw::HAND_RESTOCK) {
            return;
        }
        let Some((selected, inv)) = main_hand(host) else { return };
        let held = [inv[usize::from(selected)].clone(), host.local_held_stack(Hand::Off)];
        for (hand, stack) in held.into_iter().enumerate() {
            if let Some(stack) = stack
                && Self::allowed(host, &stack)
            {
                self.cached[hand] = Some((selected, stack));
                self.idle = 0;
            }
        }
    }

    /// `MixinClientPacketListener`: a totem in a hand is about to be used up.
    pub fn totem_used(&mut self, host: &dyn ClientHost) {
        if !flags::tweak(tw::HAND_RESTOCK) || !own_world(host) {
            return;
        }
        for (hand, side) in [Hand::Main, Hand::Off].into_iter().enumerate() {
            if host.local_held_stack(side).is_some_and(|s| id(host, &s) == TOTEM) {
                self.totem[hand] = 10;
                // The server takes the main hand's first.
                return;
            }
        }
    }

    pub fn tick(&mut self, host: &mut dyn ClientHost, clicking: bool) {
        self.idle = if clicking { 0 } else { self.idle.saturating_add(1) };
        for off in [false, true] {
            self.tick_totem(host, off);
        }
        if self.idle > 4 || !flags::tweak(tw::HAND_RESTOCK) || host.screen_menu().is_some() {
            self.cached = [None, None];
            return;
        }
        for off in [false, true] {
            self.tick_hand(host, off);
        }
    }

    fn tick_totem(&mut self, host: &mut dyn ClientHost, off: bool) {
        let hand = usize::from(off);
        if self.totem[hand] == 0 || host.screen_menu().is_some() {
            return;
        }
        self.totem[hand] -= 1;
        let Some((selected, inv)) = main_hand(host) else { return };
        let held = if off { host.local_held_stack(Hand::Off) } else { inv[usize::from(selected)].clone() };
        // Until the server's slot update arrives the used totem is still shown.
        if held.is_some() {
            return;
        }
        self.totem[hand] = 0;
        let totem = |i: &usize| inv[*i].as_ref().is_some_and(|s| id(host, s) == TOTEM);
        if let Some(found) = slot_order().rev().find(totem) {
            to_either_hand(host, found, off);
        }
    }

    fn tick_hand(&mut self, host: &mut dyn ClientHost, off: bool) {
        let Some((slot, reference)) = &self.cached[usize::from(off)] else { return };
        if !crate::link::restock_allowed(&id(host, reference)) {
            return;
        }
        let Some((selected, inv)) = main_hand(host) else { return };
        if selected != *slot {
            return;
        }
        let held = if off { host.local_held_stack(Hand::Off) } else { inv[usize::from(selected)].clone() };
        if let Some(held) = held.as_ref().filter(|s| s.same_item(reference)) {
            if !off {
                pre_restock(host, &inv, held, selected);
            }
            return;
        }
        let found = if max_damage(host, reference) > 0 {
            replacement(host, &inv, reference, min_durability(host, reference))
        } else {
            let hotbar = !flags::tweak(tw::HOTBAR_SLOT_CYCLE) && !flags::tweak(tw::HOTBAR_SLOT_RANDOMIZER);
            let mut wanted = reference.clone();
            wanted.set_damage(0);
            slot_order().rev().find(|&i| {
                (hotbar || i >= 9)
                    && (!off || i != usize::from(selected))
                    && inv[i].as_ref().is_some_and(|s| {
                        let mut s = s.clone();
                        s.set_damage(0);
                        s.same_item(&wanted) && s.same_components(&wanted)
                    })
            })
        };
        if let Some(found) = found {
            to_either_hand(host, found, off);
        }
    }
}

/// `preRestockHand`: a stack running low is topped up from another before it runs out.
fn pre_restock(host: &dyn ClientHost, inv: &[Option<ItemStack>], held: &ItemStack, selected: u8) {
    let threshold = flags::int("handRestockPreThreshold");
    let max = i64::from(host.max_stack_size(held.item()).unwrap_or(64));
    let count = i64::from(held.count());
    if !flags::bool("handRestockPre") || count > threshold || max <= threshold || host.current_screen().is_some() {
        return;
    }
    let hotbar = !flags::tweak(tw::HOTBAR_SLOT_CYCLE) && !flags::tweak(tw::HOTBAR_SLOT_RANDOMIZER);
    let equal = |s: &ItemStack| {
        let (mut a, mut b) = (s.clone(), held.clone());
        a.set_damage(0);
        b.set_damage(0);
        a.same_item(&b) && a.same_components(&b)
    };
    // Menu order: the backpack, then the hotbar.
    let found = slot_order().find(|&i| {
        (hotbar || i >= 9) && i != usize::from(selected) && inv[i].as_ref().is_some_and(equal)
    });
    if let Some(found) = found {
        let fits = inv[found].as_ref().is_some_and(|s| i64::from(s.count()) + count <= max);
        flags::click_later(&[(found, i32::from(!fits)), (usize::from(selected), 0)]);
    }
}

/// `swapHotbarWithInventoryRow`.
pub fn swap_hotbar_with_row(host: &mut dyn ClientHost, row: usize) {
    let row = row.min(2);
    for hotbar in 0..9 {
        host.swap_inventory_slots((row * 9 + 9 + hotbar) as u8, hotbar as u8);
    }
}

/// The vanilla chest pieces' armor and toughness added up (`getArmorAndArmorToughnessValue`).
fn chest_armor_value(id: &str) -> Option<f64> {
    Some(1.0 + match id.strip_prefix("minecraft:")? {
        "netherite_chestplate" => 11.0,
        "diamond_chestplate" => 10.0,
        "iron_chestplate" | "copper_chestplate" => 6.0,
        "chainmail_chestplate" | "golden_chestplate" => 5.0,
        "leather_chestplate" => 3.0,
        _ => return None,
    })
}

/// The vanilla items whose equippable slot is the chest.
fn is_chest_piece(host: &dyn ClientHost, stack: &ItemStack) -> bool {
    let id = id(host, stack);
    id.ends_with("_chestplate") || id == "minecraft:elytra"
}

fn good_elytra(host: &dyn ClientHost, stack: &ItemStack) -> bool {
    id(host, stack) == "minecraft:elytra" && remaining(host, stack) > 10
}

/// `equipBestElytra`.
pub fn equip_best_elytra(host: &mut dyn ClientHost) {
    let Some(inv) = host.local_inventory().filter(|i| i.len() >= 36) else { return };
    let mut best: Option<(usize, &ItemStack)> = None;
    for i in slot_order() {
        let Some(s) = inv[i].as_ref().filter(|s| good_elytra(host, s)) else { continue };
        let better = best.is_none_or(|(_, b)| {
            let (new, old) = (enchant(s, "unbreaking"), enchant(b, "unbreaking"));
            new > old || new == old && s.damage() <= b.damage()
        });
        if better {
            best = Some((i, s));
        }
    }
    if let Some((slot, _)) = best {
        host.swap_chest_armor(slot as u8);
    }
}

/// `swapElytraAndChestPlate`.
pub fn swap_elytra_and_chestplate(host: &mut dyn ClientHost) {
    if host.current_screen().is_some() {
        return;
    }
    if host.local_chest_armor().is_none_or(|s| is_chest_piece(host, &s) && id(host, &s) != "minecraft:elytra") {
        equip_best_elytra(host);
        return;
    }
    let Some(inv) = host.local_inventory().filter(|i| i.len() >= 36) else { return };
    let value = |s: &ItemStack| chest_armor_value(&id(host, s)).filter(|_| remaining(host, s) > 10);
    let mut best: Option<(usize, f64, u32)> = None;
    for i in slot_order() {
        let Some(s) = inv[i].as_ref() else { continue };
        let Some(armor) = value(s) else { continue };
        let protection = enchant(s, "protection");
        if best.is_none_or(|(_, a, p)| armor > a || armor == a && protection >= p) {
            best = Some((i, armor, protection));
        }
    }
    if let Some((slot, ..)) = best {
        host.swap_chest_armor(slot as u8);
    }
}

/// A firework rocket `equipBestFlightRockets` takes, as (flight duration, count).
fn rocket(host: &dyn ClientHost, stack: &ItemStack) -> Option<(f64, u32)> {
    if id(host, stack) != "minecraft:firework_rocket" {
        return None;
    }
    let data = component(host, stack, "minecraft:fireworks");
    let explodes = matches!(
        data.as_ref().and_then(|d| field(d, "explosions")),
        Some(Tag::List(list)) if !list.is_empty()
    );
    if explodes && !flags::bool("rocketSwapAllowExplosions") {
        return None;
    }
    let flight = data.as_ref().and_then(|d| field(d, "flight_duration")).and_then(number);
    Some((flight.unwrap_or(0.0), stack.count()))
}

/// `getHandSlot(UTILITY_HAND_SLOT)`: whether that is the off hand.
fn utility_off_hand(host: &dyn ClientHost) -> bool {
    match flags::string("utilityHandSlot").to_lowercase().as_str() {
        "off_hand" => true,
        "main_hand" => false,
        _ => {
            host.local_held_stack(Hand::Off).is_some() && host.local_held_stack(Hand::Main).is_some()
        }
    }
}

/// Where `swapSpyglassToHand` took the spyglass from.
static SPYGLASS_FROM: std::sync::Mutex<Option<usize>> = std::sync::Mutex::new(None);

/// The spyglass in `slot` goes to the utility hand, or back.
fn exchange_with_hand(host: &mut dyn ClientHost, slot: usize) {
    let Some(selected) = host.local_selected_slot() else { return };
    let selected_slot = usize::from(selected);
    match (utility_off_hand(host), slot == OFF_HAND) {
        (false, false) => {
            to_hand(host, slot);
        }
        (false, true) => {
            let _ = host.click_mapping("key.swapOffhand");
        }
        (true, false) if slot == selected_slot => {
            let _ = host.click_mapping("key.swapOffhand");
        }
        (true, false) => {
            // Through the selected slot: in, across to the off hand, and the slot back.
            if host.swap_inventory_slots(slot as u8, selected) && host.click_mapping("key.swapOffhand").is_ok() {
                *SWAP_BACK.lock().unwrap_or_else(|e| e.into_inner()) = Some((slot as u8, selected, 1));
            }
        }
        (true, true) => {}
    }
}

/// The second half of an off-hand exchange: the slots, and the ticks still to wait for the click.
static SWAP_BACK: std::sync::Mutex<Option<(u8, u8, u8)>> = std::sync::Mutex::new(None);

pub fn finish_exchange(host: &mut dyn ClientHost) {
    let mut pending = SWAP_BACK.lock().unwrap_or_else(|e| e.into_inner());
    match *pending {
        Some((slot, selected, 0)) => {
            *pending = None;
            host.swap_inventory_slots(slot, selected);
        }
        Some((slot, selected, wait)) => *pending = Some((slot, selected, wait - 1)),
        None => {}
    }
}

/// `swapSpyglassToHand`, pressed.
pub fn swap_spyglass(host: &mut dyn ClientHost) {
    if host.current_screen().is_some() {
        return;
    }
    let Some(inv) = host.local_inventory().filter(|i| i.len() >= 36) else { return };
    let offhand = host.local_held_stack(Hand::Off);
    let spyglass = |host: &dyn ClientHost, s: Option<&ItemStack>| s.is_some_and(|s| id(host, s) == "minecraft:spyglass");
    let found = slot_order()
        .rev()
        .find(|&i| spyglass(host, inv[i].as_ref()))
        .or_else(|| spyglass(host, offhand.as_ref()).then_some(OFF_HAND));
    let Some(slot) = found else { return };
    *SPYGLASS_FROM.lock().unwrap_or_else(|e| e.into_inner()) = Some(slot);
    exchange_with_hand(host, slot);
    let _ = host.set_mapping_down("key.use", true);
}

/// `returnSpyglassToInventory`, released.
pub fn return_spyglass(host: &mut dyn ClientHost) {
    let Some(slot) = SPYGLASS_FROM.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    let _ = host.set_mapping_down("key.use", false);
    exchange_with_hand(host, slot);
}

/// The off hand in the slot numbering used here.
const OFF_HAND: usize = 40;

/// `MiscUtils`' climbing test (`LivingEntity.onClimbable`).
fn climbing(host: &dyn ClientHost) -> bool {
    let Some(at) = host.local_player().and_then(|p| p.entity().position_at(host, 1.0)) else { return false };
    let Some(level) = host.client_session().client_level() else { return false };
    let pos = at.map(|v| v.floor() as i32);
    level
        .block_state(host, pos)
        .and_then(|s| host.block_state_string(s))
        .and_then(|s| host.block_key(s.split('[').next().unwrap_or_default()))
        .and_then(|k| host.block_in_tag(k, "minecraft:climbable"))
        == Some(true)
}

/// `hasEffect(MobEffects.LEVITATION)`.
fn levitating(host: &dyn ClientHost) -> bool {
    host.local_player()
        .and_then(|p| host.living(p.entity()))
        .and_then(|l| l.effects(host))
        .is_some_and(|effects| effects.iter().any(|e| e.id.id(host) == "minecraft:levitation"))
}

/// `MixinLocalPlayer_elytraSwap`.
#[derive(Default)]
pub struct Elytra {
    jump_was: bool,
    flying_was: bool,
    /// `autoSwitchElytraChestplate`: what the chest held before the elytra.
    previous: Option<ItemStack>,
    /// `autoSwitchFireworkHand`: what the utility hand held before the rockets.
    held: Option<ItemStack>,
    /// The second half of an off hand swap: the inventory slot and the hotbar slot it went through.
    swap_back: Option<(u8, u8)>,
}

impl Elytra {
    /// `swapItemToHand` from `slot` (`OFF_HAND` for the off hand).
    fn put_in_hand(&mut self, host: &mut dyn ClientHost, slot: usize, off: bool) {
        let Some(selected) = host.local_selected_slot() else { return };
        match (off, slot == OFF_HAND) {
            (false, false) => {
                to_hand(host, slot);
            }
            (false, true) | (true, false) if slot == OFF_HAND || slot == usize::from(selected) => {
                let _ = host.click_mapping("key.swapOffhand");
            }
            (true, false) => {
                if host.swap_inventory_slots(slot as u8, selected) && host.click_mapping("key.swapOffhand").is_ok() {
                    self.swap_back = Some((slot as u8, selected));
                }
            }
            _ => {}
        }
    }

    /// `equipBestFlightRockets`.
    fn equip_rockets(&mut self, host: &mut dyn ClientHost, off: bool) {
        if host.current_screen().is_some() {
            return;
        }
        let Some(inv) = host.local_inventory().filter(|i| i.len() >= 36) else { return };
        let offhand = host.local_held_stack(Hand::Off);
        let mut best: Option<(usize, (f64, u32))> = None;
        let slots = slot_order().map(|i| (i, inv[i].as_ref())).chain([(OFF_HAND, offhand.as_ref())]);
        for (i, stack) in slots {
            let Some(found) = stack.and_then(|s| rocket(host, s)) else { continue };
            if best.is_none_or(|(_, b)| found.0 > b.0 || found.0 == b.0 && found.1 > b.1) {
                best = Some((i, found));
            }
        }
        if let Some((slot, _)) = best {
            self.put_in_hand(host, slot, off);
        }
    }

    pub fn tick(&mut self, host: &mut dyn ClientHost, jump: bool) {
        if let Some((slot, selected)) = self.swap_back.take() {
            host.swap_inventory_slots(slot, selected);
        }
        let pressed = jump && !std::mem::replace(&mut self.jump_was, jump);
        let flying = host.local_is_fall_flying();
        let stopped = std::mem::replace(&mut self.flying_was, flying) && !flying;
        let elytra = flags::tweak(tw::AUTO_SWITCH_ELYTRA);
        let rockets = flags::tweak(tw::AUTO_SWITCH_ROCKETS);
        if !elytra && !rockets {
            (self.previous, self.held) = (None, None);
            return;
        }
        let Some(player) = host.local_player().map(|p| p.entity()) else { return };
        if pressed
            && !flying
            && !flags::grounded()
            && player.vehicle(host).is_none()
            && !player.is_in_water(host).unwrap_or(false)
            && !player.is_in_lava(host).unwrap_or(false)
            && !climbing(host)
            && !levitating(host)
        {
            if elytra {
                let chest = host.local_chest_armor();
                let worn = chest.as_ref().is_some_and(|s| {
                    id(host, s) == "minecraft:elytra" && remaining(host, s) >= 10
                });
                self.previous = None;
                if !worn {
                    self.previous = chest;
                    equip_best_elytra(host);
                }
            }
            if rockets {
                let off = utility_off_hand(host);
                let held = host.local_held_stack(if off { Hand::Off } else { Hand::Main });
                self.held = None;
                if !held.as_ref().is_some_and(|s| id(host, s) == "minecraft:firework_rocket") {
                    self.held = held;
                    self.equip_rockets(host, off);
                }
            }
        }
        if !stopped {
            return;
        }
        if elytra && host.local_chest_armor().is_some_and(|s| id(host, &s) == "minecraft:elytra") {
            match self.previous.take().filter(|s| id(host, s) != "minecraft:elytra") {
                Some(previous) => {
                    let found = host
                        .local_inventory()
                        .and_then(|inv| slot_order().find(|&i| inv[i].as_ref().is_some_and(|s| s.same_item(&previous))));
                    if let Some(slot) = found {
                        host.swap_chest_armor(slot as u8);
                    }
                }
                None => swap_elytra_and_chestplate(host),
            }
        }
        if rockets && host.current_screen().is_none() {
            let off = utility_off_hand(host);
            let holds = host
                .local_held_stack(if off { Hand::Off } else { Hand::Main })
                .is_some_and(|s| id(host, &s) == "minecraft:firework_rocket");
            let previous = self.held.clone().filter(|s| id(host, s) != "minecraft:firework_rocket");
            if let Some(previous) = previous.filter(|_| holds) {
                let found = host.local_inventory().filter(|i| i.len() >= 36).and_then(|inv| {
                    slot_order().find(|&i| inv[i].as_ref().is_some_and(|s| s.same_item(&previous) && s.same_components(&previous)))
                });
                if let Some(slot) = found {
                    self.put_in_hand(host, slot, off);
                    self.held = None;
                }
            }
        }
    }
}
