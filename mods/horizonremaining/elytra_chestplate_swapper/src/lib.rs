//! Elytra Chestplate Swapper for Horizon: Saphjyr's Elytra Chestplate Swapper 2.1.0 (CC0), translated.
//!
//! Java classes and their Rust counterparts:
//! - `ChestItem`, `ItemClassifier`, `SwapPlanner`, `ECSKeybind`, `SwapKeyBinding`: this file.
//! - `InventoryUtils`: `swap_chestplate` here (reads the inventory, plans) and `src/native/inventory_utils.rs`
//!   (sends the clicks), a support module in the game's native client session module.
//! - `mixin/client/KeyboardMixin` (HEAD of `KeyboardHandler.keyPress`): the `input_key` hook here, and
//!   `src/mixin/keyboard_mixin.rs`, which runs the clicks before Horizon's key event returns.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

use mod_api::{self, ClientHost, Hand, Hooks, InputKeyEvent, ItemStack, KeyAction, KeyRegistration, Registrar, RegistrationContext};

const MOD_ID: &str = "elytra_chestplate_swapper";

/// What a stack means to this mod, ignoring everything else about the item.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChestItem {
    /// An empty slot.
    None,
    Elytra,
    Chestplate,
    /// An item this mod does not swap, such as a random block or a mod's own armour.
    Other,
}

/// ItemClassifier: reduces a stack to the only distinction `SwapPlanner` cares about.
mod item_classifier {
    use super::*;
    use mod_api::Tag;

    /// The stack's component `id` after its own patch (`ItemStack.get`): the patch's value, nothing where the
    /// patch removes it, else the item's default.
    fn component(host: &dyn ClientHost, stack: &ItemStack, id: &str) -> Option<Tag> {
        if let Some(patch) = stack.components() {
            let removed = format!("!{id}");
            for (key, value) in patch.as_nbt() {
                match key.to_string() {
                    Ok(key) if key == removed => return None,
                    Ok(key) if key == id => return Some(value.clone()),
                    _ => {}
                }
            }
        }
        host.item_default_component(stack.item(), id)
    }

    pub fn classify(host: &dyn ClientHost, stack: Option<&ItemStack>) -> ChestItem {
        let Some(stack) = stack else { return ChestItem::None };
        if is_elytra(host, stack) {
            return ChestItem::Elytra;
        }
        if is_chestplate(host, stack) {
            return ChestItem::Chestplate;
        }
        ChestItem::Other
    }

    pub fn is_elytra(host: &dyn ClientHost, stack: &ItemStack) -> bool {
        component(host, stack, "minecraft:glider").is_some()
    }

    pub fn is_chestplate(host: &dyn ClientHost, stack: &ItemStack) -> bool {
        let Some(equippable) = component(host, stack, "minecraft:equippable") else {
            return false;
        };
        let id = stack.item().id(host as &dyn mod_api::Host).to_string();
        if id == "minecraft:elytra" {
            return false; // Elytra is not a chestplate
        }
        let slot = match equippable.get("slot") {
            Some(Tag::String(s)) => s.to_string().unwrap_or_default(),
            _ => String::new(),
        };
        if slot != "chest" {
            return false; // Check if the item is in the chest slot
        }
        // Item.toString() is the item's registry path; lowercased with Locale.ROOT
        let path = id.rsplit(':').next().unwrap_or(&id).to_lowercase();
        if !path.contains("chestplate") {
            return false; // Not a chestplate by name
        }
        true
    }
}

/// SwapPlanner: decides which inventory slot should be swapped into the chest slot.
mod swap_planner {
    use super::ChestItem;

    /// Returned when nothing should be swapped.
    pub const NO_SWAP: i32 = -1;
    const HOTBAR_SIZE: i32 = 9;
    const MAIN_SIZE: i32 = 36;
    const SLOT_OFFHAND: i32 = 40;

    /// Slots in the order they are searched, so the chosen item is the most top-left one: main inventory
    /// (9-35), then the off hand (40), then the hotbar (0-8).
    pub fn search_order() -> Vec<i32> {
        let mut range = Vec::with_capacity((MAIN_SIZE + 1) as usize);
        // Main inventory
        range.extend(HOTBAR_SIZE..MAIN_SIZE);
        // Off hand
        range.push(SLOT_OFFHAND);
        // Hotbar
        range.extend(0..HOTBAR_SIZE);
        range
    }

    pub fn plan(inventory: impl Fn(i32) -> ChestItem, worn: ChestItem, dead: bool) -> i32 {
        if dead {
            return NO_SWAP;
        }
        let mut elytra_slot = NO_SWAP;
        let mut chestplate_slot = NO_SWAP;
        for slot in search_order() {
            let item = inventory(slot);
            if item == ChestItem::Elytra && elytra_slot < 0 {
                elytra_slot = slot;
            } else if item == ChestItem::Chestplate && chestplate_slot < 0 {
                chestplate_slot = slot;
            }
        }
        // An empty chest slot, or a worn chestplate, means we reach for the elytra;
        // a worn elytra means we reach for the chestplate
        match worn {
            ChestItem::None | ChestItem::Chestplate => elytra_slot,
            ChestItem::Elytra => chestplate_slot,
            // Something we do not recognise is worn, leave it alone
            ChestItem::Other => NO_SWAP,
        }
    }
}

/// ECSKeybind.TRANSLATION_KEY, registered as the mod's key `swap`.
pub const TRANSLATION_KEY: &str = "key.ecs.swap";
/// ECSKeybind.DEFAULT_KEY: InputConstants.KEY_GRAVE.
pub const DEFAULT_KEY: &str = "key.keyboard.grave.accent";
const SWAP_ID: &str = "swap";

/// SwapKeyBinding.pressedBypass
static PRESSED_BYPASS: AtomicBool = AtomicBool::new(false);
/// The slots InventoryUtils.sendSwapPackets is to click before the key event returns (keyboard_mixin.rs).
static SWAP: AtomicI32 = AtomicI32::new(swap_planner::NO_SWAP);
static BYPASS_SWAP: AtomicI32 = AtomicI32::new(swap_planner::NO_SWAP);

fn take(slot: &AtomicI32) -> Option<i32> {
    let slot = slot.swap(swap_planner::NO_SWAP, Ordering::Relaxed);
    (slot != swap_planner::NO_SWAP).then_some(slot)
}
/// The swap SwapKeyBinding.setDown(true) planned, if any.
pub fn take_swap() -> Option<i32> {
    take(&SWAP)
}
/// The swap SwapKeyBinding.onPressBypass planned, if any; it is made only over the inventory screen or the
/// creative inventory tab.
pub fn take_bypass_swap() -> Option<i32> {
    take(&BYPASS_SWAP)
}

/// InventoryUtils.swapChestplate's reading and planning half.
fn swap_chestplate(host: &dyn ClientHost) -> i32 {
    let Some(player) = host.local_player() else { return swap_planner::NO_SWAP };
    let Some(inventory) = host.local_inventory() else { return swap_planner::NO_SWAP };
    let offhand = host.local_held_stack(Hand::Off);
    // LivingEntity.isDeadOrDying: getHealth() <= 0
    let dead = host
        .living(player.entity())
        .and_then(|living| living.health(host as &dyn mod_api::Host))
        .is_some_and(|health| health <= 0.0);
    swap_planner::plan(
        |index| {
            let stack = match index {
                40 => offhand.as_ref(),
                i => inventory.get(i as usize).and_then(Option::as_ref),
            };
            item_classifier::classify(host, stack)
        },
        item_classifier::classify(host, host.local_chest_armor().as_ref()),
        dead,
    )
}

#[derive(Default)]
struct ElytraChestplateSwapper;

impl ElytraChestplateSwapper {
    /// SwapKeyBinding.setDown
    fn set_down(host: &dyn ClientHost, pressed: bool) {
        if pressed {
            // onPressed
            SWAP.store(swap_chestplate(host), Ordering::Relaxed);
        }
    }

    /// SwapKeyBinding.setPressedBypass
    fn set_pressed_bypass(host: &dyn ClientHost, pressed: bool) {
        let was_pressed = PRESSED_BYPASS.swap(pressed, Ordering::Relaxed);
        if pressed && !was_pressed {
            // onPressBypass: the screen test is made with the clicks (inventory_utils.rs)
            BYPASS_SWAP.store(swap_chestplate(host), Ordering::Relaxed);
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for ElytraChestplateSwapper {
    /// ECSKeybind.create, registered by ElytraChestplateSwapperFabric.
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        r.register_key_mapping(
            KeyRegistration::new(SWAP_ID, DEFAULT_KEY)
                .label(TRANSLATION_KEY)
                .category("key.category.ecs.swap"),
        );
    }

    /// KeyboardMixin.onKey (HEAD of KeyboardHandler.keyPress), then the KeyMapping.set(key, action != RELEASE)
    /// keyPress makes with no screen open, which is SwapKeyBinding.setDown.
    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        let Some(binding) = host
            .all_keybinds()
            .into_iter()
            .find(|b| b.owner == MOD_ID && b.id == SWAP_ID)
        else {
            return;
        };
        // matches() covers both the unbound key and the wrong key
        if binding.key == "key.keyboard.unknown" || binding.key != event.key {
            return;
        }
        match event.action {
            KeyAction::Press => Self::set_pressed_bypass(host, true),
            KeyAction::Release => Self::set_pressed_bypass(host, false),
            _ => {}
        }
        if host.current_screen().is_none() {
            Self::set_down(host, event.action != KeyAction::Release);
        }
    }
}

/// SwapPlannerTest (common/src/test/java/saphjyr/ecs/SwapPlannerTest.java).
#[cfg(test)]
mod swap_planner_test {
    use super::swap_planner::{self, NO_SWAP};
    use super::ChestItem;
    use std::collections::HashMap;

    const MAIN_SLOT: i32 = 9;
    const LATER_MAIN_SLOT: i32 = 20;
    const HOTBAR_SLOT: i32 = 0;
    const OFFHAND_SLOT: i32 = 40;

    #[derive(Default)]
    struct T {
        inventory: HashMap<i32, ChestItem>,
    }
    impl T {
        fn put(&mut self, slot: i32, item: ChestItem) {
            self.inventory.insert(slot, item);
        }
        fn plan(&self, worn: ChestItem) -> i32 {
            self.plan_dead(worn, false)
        }
        fn plan_dead(&self, worn: ChestItem, dead: bool) -> i32 {
            swap_planner::plan(|slot| *self.inventory.get(&slot).unwrap_or(&ChestItem::None), worn, dead)
        }
    }

    #[test]
    fn empty_chest_equips_elytra() {
        let mut t = T::default();
        t.put(MAIN_SLOT, ChestItem::Elytra);
        assert_eq!(MAIN_SLOT, t.plan(ChestItem::None));
    }
    #[test]
    fn empty_chest_without_elytra_does_nothing() {
        let mut t = T::default();
        t.put(MAIN_SLOT, ChestItem::Other);
        assert_eq!(NO_SWAP, t.plan(ChestItem::None));
    }
    #[test]
    fn worn_elytra_swaps_to_chestplate() {
        let mut t = T::default();
        t.put(MAIN_SLOT, ChestItem::Chestplate);
        assert_eq!(MAIN_SLOT, t.plan(ChestItem::Elytra));
    }
    #[test]
    fn worn_chestplate_swaps_to_elytra() {
        let mut t = T::default();
        t.put(MAIN_SLOT, ChestItem::Elytra);
        assert_eq!(MAIN_SLOT, t.plan(ChestItem::Chestplate));
    }
    #[test]
    fn worn_chestplate_without_elytra_does_nothing() {
        assert_eq!(NO_SWAP, T::default().plan(ChestItem::Chestplate));
    }
    #[test]
    fn worn_elytra_without_chestplate_does_nothing() {
        assert_eq!(NO_SWAP, T::default().plan(ChestItem::Elytra));
    }
    #[test]
    fn unrecognised_worn_item_is_left_alone() {
        let mut t = T::default();
        t.put(MAIN_SLOT, ChestItem::Elytra);
        assert_eq!(NO_SWAP, t.plan(ChestItem::Other));
    }
    #[test]
    fn elytra_in_offhand_is_equipped() {
        let mut t = T::default();
        t.put(OFFHAND_SLOT, ChestItem::Elytra);
        assert_eq!(OFFHAND_SLOT, t.plan(ChestItem::None));
    }
    #[test]
    fn elytra_in_hotbar_is_equipped() {
        let mut t = T::default();
        t.put(HOTBAR_SLOT, ChestItem::Elytra);
        assert_eq!(HOTBAR_SLOT, t.plan(ChestItem::None));
    }
    #[test]
    fn main_inventory_is_preferred_over_hotbar() {
        let mut t = T::default();
        t.put(HOTBAR_SLOT, ChestItem::Elytra);
        t.put(MAIN_SLOT, ChestItem::Elytra);
        assert_eq!(MAIN_SLOT, t.plan(ChestItem::None));
    }
    #[test]
    fn main_inventory_is_preferred_over_offhand() {
        let mut t = T::default();
        t.put(OFFHAND_SLOT, ChestItem::Elytra);
        t.put(MAIN_SLOT, ChestItem::Elytra);
        assert_eq!(MAIN_SLOT, t.plan(ChestItem::None));
    }
    #[test]
    fn offhand_is_preferred_over_hotbar() {
        let mut t = T::default();
        t.put(HOTBAR_SLOT, ChestItem::Elytra);
        t.put(OFFHAND_SLOT, ChestItem::Elytra);
        assert_eq!(OFFHAND_SLOT, t.plan(ChestItem::None));
    }
    #[test]
    fn the_top_left_most_elytra_wins() {
        let mut t = T::default();
        t.put(LATER_MAIN_SLOT, ChestItem::Elytra);
        t.put(MAIN_SLOT, ChestItem::Elytra);
        assert_eq!(MAIN_SLOT, t.plan(ChestItem::None));
    }
    #[test]
    fn dead_player_does_not_swap() {
        let mut t = T::default();
        t.put(MAIN_SLOT, ChestItem::Elytra);
        assert_eq!(NO_SWAP, t.plan_dead(ChestItem::None, true));
    }
    #[test]
    fn chestplate_is_not_picked_when_an_elytra_is_wanted_and_absent() {
        let mut t = T::default();
        t.put(MAIN_SLOT, ChestItem::Chestplate);
        assert_eq!(NO_SWAP, t.plan(ChestItem::None));
    }
    #[test]
    fn search_order_visits_every_slot_exactly_once() {
        let order = swap_planner::search_order();
        assert_eq!(36 + 1, order.len());
        let mut distinct = order.clone();
        distinct.sort();
        distinct.dedup();
        assert_eq!(order.len(), distinct.len());
        assert!(order.contains(&OFFHAND_SLOT));
    }
    #[test]
    fn search_order_puts_main_inventory_first_then_offhand_then_hotbar() {
        let order = swap_planner::search_order();
        let main_count = 36 - 9;
        assert_eq!(9, order[0]);
        assert_eq!(OFFHAND_SLOT, order[main_count]);
        assert_eq!(0, order[main_count + 1]);
    }
}
