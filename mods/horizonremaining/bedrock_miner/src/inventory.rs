//! `InventoryManager.kt`.
use crate::mc::{self, Stack, tr};
use crate::options::*;
use crate::{auto_pilot, flow};

const INSTANT_MINE_THRESHOLD: f32 = 45.0;
/// `Inventory.getContainerSize` without the mount slots: 0-35, armour, off hand.
const SIZE: usize = 41;

pub const PISTON: &str = "minecraft:piston";
pub const TORCH: &str = "minecraft:redstone_torch";

fn stacks() -> impl Iterator<Item = (usize, Stack)> {
    (0..SIZE).filter_map(|i| Some((i, mc::stack(i)?)))
}

pub fn selected() -> Option<Stack> {
    mc::stack(mc::selected())
}

/// The first `inventoryMenu` slot with `item`, and that slot swapped with the off hand.
pub fn switch_to_offhand(item: &str) -> bool {
    // Slot ids: armour 5-8 from the head, main 9-35, hotbar 36-44, off hand 45.
    let slot = (5..9).map(|id| (id, 44 - id)).chain((9..36).map(|i| (i, i))).chain((36..45).map(|id| (id, id - 36))).chain([(45, 40)]);
    for (id, index) in slot {
        if mc::stack(index).is_some_and(|s| s.item == item) {
            mc::swap(id, 40);
            return true;
        }
    }
    false
}

fn is_pickaxe(s: &Stack) -> bool {
    is_eligible(s) || instant(s)
}

fn satisfied() -> bool {
    selected().is_some_and(|s| !is_protected(&s) && is_pickaxe(&s))
}

/// `switchToItem(DIAMOND_PICKAXE)`.
pub async fn switch_to_pickaxe() -> bool {
    if satisfied() {
        return true;
    }
    let Some(slot) = tool_slot() else { return false };
    if !mc::own_menu() {
        return false;
    }
    if slot < 9 {
        mc::select(slot);
        mc::sync_selected();
    } else {
        pick(slot);
        mc::sync_selected();
        flow::ticks(1).await;
        if !satisfied() {
            pickup_swap(slot);
            mc::sync_selected();
            flow::ticks(1).await;
        }
    }
    flow::ticks(WAIT_LOOK_TICKS.num()).await;
    let ok = satisfied();
    if ok {
        mc::action_bar(tr("bedrockminer.message.pickaxe_swapped", &[]));
        auto_pilot::external_event("bedrockminer.hud.event.pick_swapped");
    }
    ok
}

/// `Inventory.getSuitableHotbarSlot`.
fn suitable_hotbar_slot() -> usize {
    let selected = mc::selected();
    let around = || (0..9).map(|i| (selected + i) % 9);
    around()
        .find(|i| mc::stack(*i).is_none())
        .or_else(|| around().find(|i| mc::stack(*i).is_some_and(|s| !s.enchanted)))
        .unwrap_or(selected)
}

fn pick(slot: usize) {
    let hotbar = suitable_hotbar_slot();
    mc::swap(slot, hotbar);
    mc::select(hotbar);
}

/// Three clicks, for a server that did not take the swap.
fn pickup_swap(slot: usize) {
    let hotbar = suitable_hotbar_slot();
    mc::pickup(slot);
    mc::pickup(36 + hotbar);
    mc::pickup(slot);
    mc::select(hotbar);
}

fn tool_slot() -> Option<usize> {
    let usable = || stacks().filter(|(_, s)| !is_protected(s));
    if SKIP_INSTANT_MINE_CHECK.get() {
        let mut best = (None, 0.0);
        for i in 0..SIZE {
            let s = mc::stack(i);
            if s.as_ref().is_some_and(is_protected) {
                continue;
            }
            let v = speed(s.as_ref());
            if v > best.1 {
                best = (Some(i), v);
            }
        }
        return best.0;
    }
    usable().find(|(_, s)| instant(s)).or_else(|| usable().find(|(_, s)| is_eligible(s))).map(|x| x.0)
}

pub fn can_instantly_mine_piston() -> bool {
    stacks().any(|(_, s)| !is_protected(&s) && instant(&s))
}

fn remaining(s: &Stack) -> i32 {
    if s.damageable { s.max_damage - s.damage } else { i32::MAX }
}

pub fn selected_protected() -> bool {
    selected().is_some_and(|s| is_protected(&s))
}

fn is_protected(s: &Stack) -> bool {
    TOOL_PROTECT.get() && s.damageable && i64::from(remaining(s)) <= TOOL_PROTECT_THRESHOLD.num()
}

pub fn tools_worn() -> bool {
    TOOL_PROTECT.get() && !SKIP_INSTANT_MINE_CHECK.get() && !can_instantly_mine_piston() && stacks().any(|(_, s)| instant(&s))
}

pub fn active_pickaxe_durability() -> Option<i32> {
    match selected() {
        Some(s) if s.damageable && is_pickaxe(&s) => Some(remaining(&s)),
        _ => stacks().filter(|(_, s)| !is_protected(s) && is_pickaxe(s)).map(|(_, s)| remaining(&s)).filter(|r| *r != i32::MAX).max(),
    }
}

fn is_eligible(s: &Stack) -> bool {
    matches!(s.item.as_str(), "minecraft:diamond_pickaxe" | "minecraft:netherite_pickaxe") && s.efficiency >= 5
}

fn instant(s: &Stack) -> bool {
    speed(Some(s)) > INSTANT_MINE_THRESHOLD
}

/// `getBlockBreakingSpeed` of a piston.
fn speed(s: Option<&Stack>) -> f32 {
    let Some(d) = mc::digging() else { return 0.0 };
    let (mut speed, efficiency) = s.map_or((1.0, 0), |s| (s.piston_speed, s.efficiency));
    if speed > 1.0 && efficiency > 0 {
        speed += (efficiency * efficiency + 1) as f32;
    }
    if let Some(haste) = d.haste {
        speed *= 1.0 + (haste + 1) as f32 * 0.2;
    }
    if let Some(fatigue) = d.fatigue {
        speed *= match fatigue {
            0 => 0.3,
            1 => 0.09,
            2 => 0.0027,
            _ => 8.1E-4,
        };
    }
    speed *= d.break_speed;
    if let Some(submerged) = d.submerged {
        speed *= submerged;
    }
    if d.on_ground { speed } else { speed / 5.0 }
}

pub fn count(item: &str) -> i32 {
    stacks().filter(|(_, s)| s.item == item).map(|(_, s)| s.count).sum()
}

pub fn has_usable_pickaxe() -> bool {
    stacks().any(|(_, s)| !is_protected(&s) && is_pickaxe(&s))
}

pub fn select_now(slot: usize) -> bool {
    if slot < 9 {
        mc::select(slot);
    } else {
        if !mc::own_menu() {
            return false;
        }
        pick(slot);
    }
    mc::sync_selected();
    true
}

pub fn supplies_missing() -> bool {
    count(PISTON) < 2 || count(TORCH) < 1 || count(&support_block()) < 1
}

/// What is missing to break a block, as a message.
pub fn check_required() -> Option<String> {
    let say = |key: &str| Some(tr(key, &[]));
    if !mc::in_level() {
        return say("bedrockminer.message.not_in_game");
    }
    if !mc::survival() {
        return say("bedrockminer.message.survival_only");
    }
    if count(PISTON) < 2 {
        return say("bedrockminer.message.need_pistons");
    }
    if count(TORCH) < 1 {
        return say("bedrockminer.message.need_torches");
    }
    let support = support_block();
    if count(&support) < 1 {
        return Some(tr("bedrockminer.message.need_support", &[&mc::block_name(&support)]));
    }
    if !SKIP_INSTANT_MINE_CHECK.get() && !can_instantly_mine_piston() {
        return if tools_worn() { Some(worn()) } else { say("bedrockminer.message.need_efficiency") };
    }
    None
}

pub fn worn() -> String {
    tr("bedrockminer.message.tools_worn", &[&TOOL_PROTECT_THRESHOLD.num()])
}

/// `findFoodSlot`: golden carrots first.
pub fn food_slot() -> Option<usize> {
    let mut first = None;
    for (i, s) in stacks() {
        if !edible(&s) {
            continue;
        }
        if s.item == "minecraft:golden_carrot" {
            return Some(i);
        }
        first = first.or(Some(i));
    }
    first
}

pub fn edible(s: &Stack) -> bool {
    let bad = ["chorus_fruit", "rotten_flesh", "spider_eye", "poisonous_potato", "pufferfish"];
    s.food && !bad.iter().any(|b| s.item.strip_prefix("minecraft:") == Some(b))
}
