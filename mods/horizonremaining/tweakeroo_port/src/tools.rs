//! `InventoryUtils`: tool switch, weapon switch, repair mode and unstacking protection.

use mod_api::{BlockState, ClientHost, CrosshairTarget, EntityRef, Hand, HostBlockStates, ItemStack, MenuClick, MouseButton, Tag};

use crate::flags;
use crate::inv::{enchant, id, max_damage, min_durability, remaining, to_hand};
use crate::options::tw;

/// `parseSlotsFromString`: "1,3-5" as hotbar indices, in the order written.
fn slots(text: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut add = |n: usize| {
        if (1..=9).contains(&n) && !out.contains(&(n - 1)) {
            out.push(n - 1);
        }
    };
    if text.trim().is_empty() {
        return out;
    }
    for part in text.split(',') {
        let b = part.as_bytes();
        if b.len() == 3 && b[0].is_ascii_digit() && b[1] == b'-' && b[2].is_ascii_digit() {
            let (from, to) = (usize::from(b[0] - b'0'), usize::from(b[2] - b'0'));
            if from >= 1 && from <= to {
                (from..=to).for_each(&mut add);
            }
        } else if let Ok(n) = part.parse() {
            add(n);
        }
    }
    out
}

fn path(id: &str) -> &str {
    id.split_once(':').map_or(id, |(_, p)| p)
}

fn text(tag: &Tag) -> Option<String> {
    match tag {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

pub(crate) fn number(tag: &Tag) -> Option<f64> {
    match tag {
        Tag::Byte(v) => Some(f64::from(*v)),
        Tag::Short(v) => Some(f64::from(*v)),
        Tag::Int(v) => Some(f64::from(*v)),
        Tag::Long(v) => Some(*v as f64),
        Tag::Float(bits) => Some(f64::from(f32::from_bits(*bits))),
        Tag::Double(bits) => Some(f64::from_bits(*bits)),
        _ => None,
    }
}

pub(crate) fn field<'a>(tag: &'a Tag, name: &str) -> Option<&'a Tag> {
    match tag {
        Tag::Compound(c) => c.iter().find(|(k, _)| k.to_string_lossy() == name).map(|(_, v)| v),
        _ => None,
    }
}

/// The stack's component: its own, else the item's default.
pub(crate) fn component(host: &dyn ClientHost, stack: &ItemStack, name: &str) -> Option<Tag> {
    stack
        .components()
        .and_then(|c| c.as_nbt().iter().find(|(k, _)| k.to_string_lossy() == name).map(|(_, v)| v.clone()))
        .or_else(|| host.item_default_component(stack.item(), name))
}

/// The block being looked at, for the tool rules.
struct Target {
    state: BlockState,
    id: String,
}

impl Target {
    /// Whether the block is `entry`: an id, or a `#tag`.
    fn is(&self, host: &dyn ClientHost, entry: &str) -> bool {
        match entry.strip_prefix('#') {
            Some(tag) => host.block_key(&self.id).and_then(|k| host.block_in_tag(k, tag)) == Some(true),
            None => self.id == entry || entry == path(&self.id),
        }
    }

    fn any(&self, host: &dyn ClientHost, entries: &[&str]) -> bool {
        entries.iter().any(|e| self.is(host, e))
    }

    fn listed(&self, host: &dyn ClientHost, option: &str) -> bool {
        flags::list(option).iter().any(|e| self.is(host, e))
    }
}

const GLASS: [&str; 18] = [
    "#minecraft:impermeable", "minecraft:glass_pane", "minecraft:black_stained_glass_pane",
    "minecraft:blue_stained_glass_pane", "minecraft:brown_stained_glass_pane", "minecraft:cyan_stained_glass_pane",
    "minecraft:gray_stained_glass_pane", "minecraft:green_stained_glass_pane",
    "minecraft:light_blue_stained_glass_pane", "minecraft:light_gray_stained_glass_pane",
    "minecraft:lime_stained_glass_pane", "minecraft:magenta_stained_glass_pane",
    "minecraft:orange_stained_glass_pane", "minecraft:pink_stained_glass_pane",
    "minecraft:purple_stained_glass_pane", "minecraft:red_stained_glass_pane",
    "minecraft:yellow_stained_glass_pane", "minecraft:white_stained_glass_pane",
];

/// `buildNeedsShearsCache`.
const SHEARS: [&str; 26] = [
    "#minecraft:leaves", "#minecraft:wool", "#minecraft:wool_slabs", "#minecraft:wool_stairs", "minecraft:cave_vines",
    "minecraft:cave_vines_plant", "minecraft:cobweb", "minecraft:dead_bush", "minecraft:fern", "minecraft:glow_lichen",
    "minecraft:hanging_roots", "minecraft:large_fern", "minecraft:nether_sprouts", "minecraft:pale_hanging_moss",
    "minecraft:short_grass", "minecraft:short_dry_grass", "minecraft:seagrass", "minecraft:tall_grass",
    "minecraft:tall_dry_grass", "minecraft:tall_seagrass", "minecraft:tripwire", "minecraft:twisting_vines",
    "minecraft:twisting_vines_plant", "minecraft:weeping_vines", "minecraft:weeping_vines_plant", "minecraft:vine",
];

/// `buildNeedsSilkTouchCache`, after the glass.
const SILK: [&str; 19] = [
    "#minecraft:leaves", "#minecraft:corals", "#minecraft:wall_corals", "minecraft:calibrated_sculk_sensor",
    "minecraft:sculk", "minecraft:sculk_catalyst", "minecraft:sculk_sensor", "minecraft:sculk_shrieker",
    "minecraft:sculk_vein", "minecraft:beehive", "minecraft:bee_nest", "minecraft:bookshelf", "minecraft:blue_ice",
    "minecraft:bush", "minecraft:campfire", "minecraft:chiseled_bookshelf", "minecraft:ender_chest", "minecraft:ice",
    "minecraft:packed_ice",
];

fn needs_silk_touch(host: &dyn ClientHost, t: &Target) -> bool {
    t.any(host, &SILK) || t.any(host, &GLASS) || t.any(host, &["minecraft:soul_campfire", "minecraft:turtle_egg"])
}

fn needs_pickaxe(host: &dyn ClientHost, t: &Target) -> bool {
    t.any(host, &GLASS) || t.is(host, "minecraft:beacon")
}

/// What the rules compare.
struct Candidate<'a> {
    stack: Option<&'a ItemStack>,
    name: String,
}

impl<'a> Candidate<'a> {
    fn new(host: &dyn ClientHost, stack: Option<&'a ItemStack>) -> Self {
        let name = stack.map(|s| path(&id(host, s)).to_string()).unwrap_or_default();
        Self { stack, name }
    }

    fn has_tool(&self, host: &dyn ClientHost) -> bool {
        self.stack.is_some_and(|s| component(host, s, "minecraft:tool").is_some())
    }

    fn sword(&self) -> bool {
        self.name.contains("_sword")
    }

    fn pickaxe(&self) -> bool {
        self.name.contains("_pickaxe")
    }

    fn hoe(&self) -> bool {
        self.name.contains("_hoe")
    }

    fn shears(&self) -> bool {
        self.name == "shears"
    }

    fn regular_tool(&self, host: &dyn ClientHost) -> bool {
        let n = &self.name;
        (n.contains("_pickaxe") || n.contains("_axe") || n.contains("_hoe") || n.contains("_shovel") || self.shears())
            && self.has_tool(host)
    }

    fn enchant(&self, name: &str) -> u32 {
        self.stack.map_or(0, |s| enchant(s, name))
    }

    fn correct(&self, host: &dyn ClientHost, t: &Target) -> bool {
        self.stack.is_some_and(|s| host.block_states().is_correct_tool_for_drops(t.state, s) == Some(true))
    }

    /// `getMaterialWeight`.
    fn material(&self) -> i32 {
        let n = &self.name;
        let n = if n.is_empty() { "air" } else { n.as_str() };
        [("netherite", 6), ("diamond", 5), ("iron", 4), ("copper", 3), ("stone", 2), ("gold", 1), ("wood", 0)]
            .iter()
            .find(|(word, _)| n.contains(word))
            .map_or(-1, |&(_, w)| w)
    }

    /// `ItemStack.getRarity`, weighted.
    fn rarity(&self, host: &dyn ClientHost) -> i32 {
        let base = self
            .stack
            .and_then(|s| component(host, s, "minecraft:rarity"))
            .and_then(|t| text(&t))
            .unwrap_or_default();
        let base = match base.as_str() {
            "epic" => 4,
            "rare" => 3,
            "uncommon" => 2,
            _ => 1,
        };
        if self.stack.is_some_and(|s| !s.enchantments().is_empty()) {
            if base <= 2 { 3 } else { 4 }
        } else {
            base
        }
    }

    /// `getBaseBlockBreakingSpeed`.
    fn speed(&self, host: &dyn ClientHost, t: &Target) -> f32 {
        let mut speed = -1.0;
        if let Some(tool) = self.stack.and_then(|s| component(host, s, "minecraft:tool")) {
            speed = field(&tool, "default_mining_speed").and_then(number).unwrap_or(1.0) as f32;
            if let Some(Tag::List(rules)) = field(&tool, "rules") {
                for rule in rules {
                    let Some(value) = field(rule, "speed").and_then(number) else { continue };
                    let matched = match field(rule, "blocks") {
                        Some(Tag::List(list)) => list.iter().filter_map(text).any(|e| t.is(host, &e)),
                        Some(one) => text(one).is_some_and(|e| t.is(host, &e)),
                        None => false,
                    };
                    if matched {
                        speed = value as f32;
                        break;
                    }
                }
            }
        }
        if speed > 1.0 {
            let eff = self.enchant("efficiency");
            if eff > 0 {
                speed += (eff * eff) as f32 + 1.0;
            }
        }
        if host.block_states().requires_correct_tool(t.state) == Some(true) && !self.correct(host, t) {
            speed /= 100.0 / 30.0;
        }
        speed
    }
}

fn prefer(tested: bool, previous: bool) -> Option<bool> {
    (tested != previous).then_some(tested)
}

/// Two rules that contradict each other settle nothing.
fn combine(a: Option<bool>, b: Option<bool>) -> Option<bool> {
    match (a, b) {
        (None, x) | (x, None) => x,
        (Some(x), Some(y)) => (x == y).then_some(x),
    }
}

/// `isBetterTool`.
fn better_tool(host: &dyn ClientHost, t: &Target, a: &Candidate<'_>, b: &Candidate<'_>) -> bool {
    let has_tag_rule = [
        "#minecraft:mineable/pickaxe", "#minecraft:mineable/axe", "#minecraft:mineable/shovel", "#minecraft:mineable/hoe",
        "#minecraft:sword_efficient",
    ]
    .iter()
    .any(|e| t.is(host, e))
        || t.listed(host, "pickaxeOverride")
        || t.listed(host, "silkTouchOverride")
        || needs_silk_touch(host, t)
        || needs_pickaxe(host, t)
        || t.any(host, &SHEARS)
        || host.block_key(&t.id).is_some_and(|k| {
            ["coal", "iron", "copper", "gold", "redstone", "lapis", "diamond", "emerald"]
                .iter()
                .any(|o| host.block_in_tag(k, &format!("minecraft:{o}_ores")) == Some(true))
        });
    if !has_tag_rule {
        return false;
    }
    let on = |name: &str| flags::bool(name);
    let correct = || prefer(a.correct(host, t), b.correct(host, t));
    let silk = || prefer(a.enchant("silk_touch") > 0, b.enchant("silk_touch") > 0);
    let fortune = || prefer(a.enchant("fortune") > 0, b.enchant("fortune") > 0);
    let pick = || prefer(a.pickaxe(), b.pickaxe());
    let ore = || {
        ["coal", "iron", "copper", "gold", "redstone", "lapis", "diamond", "emerald"]
            .iter()
            .any(|o| t.is(host, &format!("#minecraft:{o}_ores")))
    };
    let mut result = None;
    macro_rules! rule {
        ($enabled:expr, $value:expr) => {
            if result.is_none() && $enabled {
                result = $value;
            }
        };
    }
    rule!(on("toolSwapBambooUsesSwordFirst") && t.id == "minecraft:bamboo", prefer(a.sword(), b.sword()));
    rule!(on("toolSwapLeavesUsesHoeFirst") && t.is(host, "#minecraft:leaves"), prefer(a.hoe(), b.hoe()));
    rule!(on("toolSwapNeedsShearsFirst") && t.any(host, &SHEARS), prefer(a.shears(), b.shears()));
    rule!(on("toolSwapNeedsPickaxeFirst") && needs_pickaxe(host, t), pick());
    rule!(on("toolSwapPickaxeOverride") && t.listed(host, "pickaxeOverride"), pick());
    rule!(on("toolSwapPreferFortuneOverride"), combine(correct(), fortune()));
    rule!(on("toolSwapPreferSilkTouch"), combine(correct(), silk()));
    rule!(on("toolSwapSilkTouchFirst") && needs_silk_touch(host, t), silk());
    rule!(on("toolSwapSilkTouchOres"), combine(correct(), if ore() { silk() } else { None }));
    rule!(on("toolSwapSilkTouchOverride") && t.listed(host, "silkTouchOverride"), silk());
    rule!(true, correct());
    let score = |x: &Candidate<'_>, y: &Candidate<'_>| {
        ["mending", "unbreaking", "efficiency", "fortune"]
            .iter()
            .map(|e| i64::from(x.enchant(e)) - i64::from(y.enchant(e)))
            .sum::<i64>()
    };
    rule!(on("toolSwapBetterEnchants"), (score(a, b) != 0).then(|| score(a, b) > 0));
    rule!(true, (a.material() != b.material()).then(|| a.material() > b.material()));
    rule!(true, {
        let (x, y) = (a.speed(host, t), b.speed(host, t));
        if x > y { Some(true) } else if x < y { Some(false) } else { None }
    });
    result.unwrap_or(false)
}

/// The slots `findSlotWithBestItemMatch` walks: the hotbar, then the backpack.
fn best_slot(inv: &[Option<ItemStack>], mut better: impl FnMut(Option<&ItemStack>, Option<&ItemStack>) -> bool) -> Option<usize> {
    let mut best: Option<usize> = None;
    for i in 0..36 {
        if better(inv[i].as_ref(), best.and_then(|b| inv[b].as_ref())) {
            best = Some(i);
        }
    }
    best
}

/// `swapToolToHand` with `getUsableHotbarSlotForTool`.
fn take_in_hand(host: &mut dyn ClientHost, inv: &[Option<ItemStack>], selected: usize, slot: usize) {
    if host.screen_menu().is_some() {
        return;
    }
    if slot < 9 {
        let _ = host.select_hotbar_slot(slot as u8);
        return;
    }
    let valid = slots(&flags::string("toolSwitchableSlots"));
    let regular = |i: usize| Candidate::new(host, inv[i].as_ref()).regular_tool(host);
    let mut first = None;
    let mut other = None;
    let mut chosen = None;
    if valid.contains(&selected) {
        if inv[selected].is_none() {
            chosen = Some(selected);
        } else if !regular(selected) {
            other = Some(selected);
        }
    }
    if chosen.is_none() {
        for &i in &valid {
            if inv[i].is_none() {
                chosen = Some(i);
                break;
            }
            if other.is_none() && !regular(i) {
                other = Some(i);
            }
            first.get_or_insert(i);
        }
    }
    let Some(hotbar) = chosen.or(other).or(first) else { return };
    if hotbar != selected && host.select_hotbar_slot(hotbar as u8).is_err() {
        return;
    }
    host.swap_inventory_slots(slot as u8, hotbar as u8);
}

fn inventory(host: &dyn ClientHost) -> Option<(usize, Vec<Option<ItemStack>>)> {
    let selected = usize::from(host.local_selected_slot()?);
    let inv = host.local_inventory().filter(|i| i.len() >= 36)?;
    let ignored = slots(&flags::string("toolSwitchIgnoredSlots"));
    (!ignored.contains(&selected)).then_some((selected, inv))
}

/// `trySwitchToEffectiveTool`.
pub fn switch_to_tool(host: &mut dyn ClientHost, state: BlockState) {
    if flags::tweak(tw::TOOL_SWITCH) {
        pick_tool(host, state);
    }
}

/// `trySwitchToEffectiveTool` (also the `toolPick` hotkey, without the tweak).
pub fn pick_tool(host: &mut dyn ClientHost, state: BlockState) {
    let Some((selected, inv)) = inventory(host) else { return };
    let full = host.block_state_string(state).unwrap_or_default();
    let t = Target { state, id: full.split('[').next().unwrap_or_default().to_string() };
    let durable = flags::tweak(tw::SWAP_ALMOST_BROKEN_TOOLS);
    let found = best_slot(&inv, |tested, previous| {
        if durable && tested.is_some_and(|s| max_damage(host, s) > 0 && remaining(host, s) <= min_durability(host, s)) {
            return false;
        }
        better_tool(host, &t, &Candidate::new(host, tested), &Candidate::new(host, previous))
    });
    if let Some(slot) = found
        && slot != selected
    {
        take_in_hand(host, &inv, selected, slot);
    }
}

fn weapon(c: &Candidate<'_>) -> bool {
    let n = c.name.as_str();
    n.contains("_sword") || n.contains("_axe") || n.contains("_spear") || n == "mace" || n == "trident"
        || n == "bow" || n == "crossbow"
}

/// `matchesWeaponMapping`: the entity type's weapons, else the default ones.
fn mapped(c: &Candidate<'_>, kind: &str) -> bool {
    let mapping = flags::list("entityWeaponMapping");
    let entry = |wanted: &str| {
        let mut found = false;
        let mut hit = false;
        for line in mapping.iter() {
            let line = line.replace(' ', "");
            let Some((entities, items)) = line.split_once("=>") else { continue };
            let full = |e: &str| if e.contains(':') || e.starts_with('<') { e.to_string() } else { format!("minecraft:{e}") };
            if entities.split(',').any(|e| full(e).eq_ignore_ascii_case(wanted)) {
                found = true;
                hit |= items != "<ignore>" && items.split(',').any(|i| path(i) == c.name);
            }
        }
        found.then_some(hit)
    };
    !c.name.is_empty() && entry(kind).or_else(|| entry("<default>")).unwrap_or(false)
}

/// `getBaseAttackDamage`: the item's attack damage modifier.
fn attack_damage(host: &dyn ClientHost, c: &Candidate<'_>) -> f64 {
    let Some(tag) = c.stack.and_then(|s| component(host, s, "minecraft:attribute_modifiers")) else { return 0.0 };
    let list = match &tag {
        Tag::List(list) => Some(list),
        other => match field(other, "modifiers") {
            Some(Tag::List(list)) => Some(list),
            _ => None,
        },
    };
    let mut damage = 0.0;
    for entry in list.into_iter().flatten() {
        if field(entry, "type").and_then(text).is_some_and(|t| path(&t) == "attack_damage") {
            damage = field(entry, "amount").and_then(number).unwrap_or(0.0);
        }
    }
    damage.max(0.0)
}

/// `isBetterWeapon`.
fn better_weapon(host: &dyn ClientHost, kind: &str, a: &Candidate<'_>, b: &Candidate<'_>) -> bool {
    if a.name == "mace" {
        return false;
    }
    if b.stack.is_none() && weapon(a) {
        return true;
    }
    if a.stack.is_none() || !weapon(a) {
        return false;
    }
    if !mapped(b, kind) {
        return true;
    }
    if !mapped(a, kind) {
        return false;
    }
    let enchants = !flags::bool("weaponSwapBetterEnchants")
        || [
            "mending", "unbreaking", "looting", "sharpness", "smite", "bane_of_arthropods", "power", "impaling", "density",
            "sweeping_edge", "fire_aspect", "punch", "infinity", "flame", "multishot", "quick_charge", "piercing",
            "riptide", "loyalty", "channeling", "breach",
        ]
        .iter()
        .map(|e| i64::from(a.enchant(e)) - i64::from(b.enchant(e)))
        .sum::<i64>()
            >= 0;
    let material = a.material() >= b.material();
    let rarity = a.rarity(host) >= b.rarity(host);
    let (x, y) = (attack_damage(host, a), attack_damage(host, b));
    if x > y {
        rarity || material
    } else if x == y {
        (rarity || material) && enchants
    } else {
        false
    }
}

/// `trySwitchToWeapon`.
pub fn switch_to_weapon(host: &mut dyn ClientHost, entity: EntityRef) {
    if !flags::tweak(tw::WEAPON_SWITCH) {
        return;
    }
    let Some((selected, inv)) = inventory(host) else { return };
    if inv[selected].as_ref().is_some_and(|s| id(host, s) == "minecraft:mace") {
        return;
    }
    let kind = entity.kind(host).map(|k| k.id(host).to_string()).unwrap_or_default();
    let durable = flags::tweak(tw::SWAP_ALMOST_BROKEN_TOOLS);
    let found = best_slot(&inv, |tested, previous| {
        if durable && tested.is_some_and(|s| max_damage(host, s) > 0 && remaining(host, s) <= min_durability(host, s)) {
            return false;
        }
        better_weapon(host, &kind, &Candidate::new(host, tested), &Candidate::new(host, previous))
    });
    if let Some(slot) = found
        && slot != selected
    {
        take_in_hand(host, &inv, selected, slot);
    }
}

/// What the attack key is on: the tool or the weapon for it is taken first.
pub fn on_attack(host: &mut dyn ClientHost) {
    match host.crosshair_target() {
        Some(CrosshairTarget::Block { state, .. }) => switch_to_tool(host, state),
        Some(CrosshairTarget::Entity { entity, .. }) => switch_to_weapon(host, entity),
        _ => {}
    }
}

/// `canUnstackingItemNotFitInInventory`: a stack of it stays unused while nothing is free.
pub fn unstacking_blocked(host: &mut dyn ClientHost) -> bool {
    if !flags::tweak(tw::ITEM_UNSTACKING_PROTECTION) {
        return false;
    }
    let listed = |stack: &ItemStack| {
        let name = id(host, stack);
        stack.count() > 1 && flags::list("unstackingItems").iter().any(|i| *i == name || path(&name) == i)
    };
    let Some(held) = [Hand::Main, Hand::Off].into_iter().filter_map(|h| host.local_held_stack(h)).find(|s| listed(s)) else {
        return false;
    };
    let full = |host: &dyn ClientHost| host.local_inventory().is_some_and(|inv| inv.iter().take(36).all(Option::is_some));
    if !full(host) {
        return false;
    }
    combine_stacks(host, &held);
    full(host)
}

/// `tryCombineStacksInInventory`: partial stacks of the item are poured together to free a slot.
fn combine_stacks(host: &mut dyn ClientHost, reference: &ItemStack) {
    let Some(menu) = host.local_player().and_then(|p| p.container_menu(host)) else { return };
    let Some(inventory) = host.local_inventory() else { return };
    let Some(max) = host.max_stack_size(reference.item()) else { return };
    // The inventory menu's slots, in its order: main 9..36, the hotbar 36..45.
    let mut slots: Vec<(usize, u32)> = (9..36)
        .chain(0..9)
        .filter_map(|i| {
            let stack = inventory.get(i)?.as_ref()?;
            let count = stack.count() as u32;
            let fits = count < max && stack.same_item(reference) && stack.same_components(reference);
            fits.then_some((if i < 9 { 36 + i } else { i }, count))
        })
        .collect();
    let pickup = |slot| MenuClick::Pickup { slot: Some(slot), button: MouseButton::Left };
    let mut clicks = Vec::new();
    let mut i = 0;
    while i < slots.len() {
        let mut j = i + 1;
        while j < slots.len() && slots[i].1 > 0 && slots[i].1 < max {
            let moved = slots[i].1.min(max - slots[j].1);
            clicks.extend([pickup(slots[i].0), pickup(slots[j].0)]);
            if moved < slots[i].1 {
                clicks.push(pickup(slots[i].0));
            }
            slots[i].1 -= moved;
            slots[j].1 += moved;
            if slots[j].1 >= max {
                slots.remove(j);
            } else {
                j += 1;
            }
        }
        i += 1;
    }
    if !clicks.is_empty() {
        menu.click(host, &clicks);
    }
}

/// `repairModeSwapItems` for the two hands.
#[derive(Default)]
pub struct Repair {
    /// The off-hand swap's second half: the backpack slot to swap back from the selected one.
    pending: Option<(u8, u8)>,
}

impl Repair {
    pub fn tick(&mut self, host: &mut dyn ClientHost) {
        if let Some((slot, selected)) = self.pending.take() {
            host.swap_inventory_slots(slot, selected);
            return;
        }
        if !flags::tweak(tw::REPAIR_MODE) || host.current_screen().is_some() {
            return;
        }
        let Some((selected, inv)) = host.local_selected_slot().zip(host.local_inventory().filter(|i| i.len() >= 36)) else {
            return;
        };
        for name in flags::list("repairModeSlots").iter() {
            let off = match name.as_str() {
                "mainhand" => false,
                "offhand" => true,
                _ => continue,
            };
            let held = host.local_held_stack(if off { Hand::Off } else { Hand::Main });
            // Fully repaired (or unrepairable) items make way for damaged ones with mending.
            let done = held.as_ref().is_some_and(|s| {
                max_damage(host, s) == 0 || s.damage() == 0 || enchant(s, "mending") == 0
            });
            if !done {
                continue;
            }
            let found = (9..36).chain(0..9).find(|&i| {
                i != usize::from(selected)
                    && inv[i].as_ref().is_some_and(|s| max_damage(host, s) > 0 && s.damage() > 0 && enchant(s, "mending") > 0)
            });
            let Some(slot) = found else { continue };
            if off {
                if host.swap_inventory_slots(slot as u8, selected) && host.click_mapping("key.swapOffhand").is_ok() {
                    self.pending = Some((slot as u8, selected));
                }
            } else {
                to_hand(host, slot);
            }
            flags::message(format!("Swapped a repairable item to {name} slot"));
            return;
        }
    }
}
