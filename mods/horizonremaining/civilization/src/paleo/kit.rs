use super::*;
pub fn armor(name: &str) -> Option<(&'static str, i32, f64, &'static str)> {
    Some(match name {
        "grass_cloak" => ("minecraft:leather_chestplate", 24, 0., "chest"),
        "bark_poncho" => ("minecraft:leather_chestplate", 42, 0., "chest"),
        "hide_bracers" => ("minecraft:leather_boots", 58, 1., "feet"),
        "hide_leggings" => ("minecraft:leather_leggings", 70, 1., "legs"),
        "hide_robe" => ("minecraft:leather_chestplate", 80, 2., "chest"),
        "fur_coat" => ("minecraft:leather_chestplate", 96, 2., "chest"),
        _ => return None,
    })
}
pub(super) const STORED: &str = "civilization:contents";
pub(super) const UNTIL: &str = "civilization:burn_until";
const BRAND: &str = "civilization:burning_stick";
const NEEDLE: &str = "civilization:bone_needle";
const POUCH: &str = "civilization:hide_pouch";
const SPEAR_BAG: &str = "civilization:spear_bag";
const BAGS: [&str; 2] = [POUCH, SPEAR_BAG];
pub fn register(r: &mut dyn Registrar) {
    for id in BAGS {
        let k = r.item_key(id);
        r.item_part(k, Carrier);
    }
    let k = r.item_key(NEEDLE);
    r.item_part(k, Needle);
    let k = r.item_key(BRAND);
    r.item_part(k, Burn);
}
struct Needle;
#[mod_api::horizon_part]
impl ItemPart for Needle {
    fn crafting_remainder(&self, _: &dyn Host, e: &mut CraftingRemainderEvent) {
        let mut s = e.stack.clone();
        let damage = s.damage() + 1;
        s.set_damage(damage);
        *e.remainder = (damage < 24).then_some(s);
    }
}
pub fn expires(s: &ItemStack) -> Option<i64> {
    if let Tag::Long(n) = data(s)?.get(&UNTIL.into())? {
        Some(*n)
    } else {
        None
    }
}
pub fn heat(id: &str, sneak: bool) -> Option<&'static str> {
    Some(match id {
        "minecraft:stick" if sneak => BRAND,
        "minecraft:stick" => "civilization:hardened_handle",
        "civilization:raw_hide" | "civilization:rawhide_strip" => "civilization:hide_glue",
        "civilization:bone" => "civilization:bone_glue",
        "civilization:birch_bark" => "civilization:birch_tar",
        _ => return None,
    })
}
pub fn heated(h: &dyn Host, l: LevelRef, id: &str) -> Option<ItemStack> {
    let mut s = stack(h, id, 1)?;
    if id == BRAND {
        patch(&mut s, [(UNTIL, Tag::Long(l.game_time(h)? + 600))])?;
    }
    Some(s)
}
struct Burn;
#[mod_api::horizon_part]
impl ItemPart for Burn {
    fn inventory_tick(&self, h: &mut dyn ServerHost, e: &mut InventoryTickEvent) {
        let _ = burn(h, e);
    }
}
fn burn(h: &mut dyn ServerHost, e: &InventoryTickEvent) -> Option<()> {
    let p = h.players().acting_player()?;
    let l = p.level(h)?;
    let now = l.game_time(h)?;
    let active = e.selected || e.slot == -106;
    let deadline = expires(e.stack);
    let slot = slot(e.slot)?;
    let exposed = active
        && (p.entity().is_in_water(h) == Some(true)
            || raining(h, l, p.entity().block_position(h)?)?);
    if exposed || deadline.is_some_and(|end| now >= end) {
        p.set_inventory_slot(h, slot, None).ok()?;
        let _ = p.action_bar(h, tr("action.civilization.ember_out"));
    } else if deadline.is_none() {
        let mut s = e.stack.clone();
        patch(&mut s, [(UNTIL, Tag::Long(now + 600))])?;
        p.set_inventory_slot(h, slot, Some(s)).ok()?;
    }
    Some(())
}
pub fn tick_player(h: &mut dyn ServerHost, p: PlayerRef) {
    let a = p.entity();
    if a.ticks_frozen(h).is_some_and(|n| n > 0)
        && LivingRef::new(a)
            .equipment(h, EquipmentSlot::Chest)
            .is_some_and(|s| s.item().id(h) == "civilization:fur_coat")
    {
        a.set_ticks_frozen(h, 0);
    }
}
fn capacity(id: &str) -> Option<usize> {
    match id {
        POUCH => Some(4),
        SPEAR_BAG => Some(6),
        _ => None,
    }
}
fn accepts(bag: &str, id: &str) -> bool {
    if bag != POUCH {
        return bag == SPEAR_BAG && crate::wildlife::hunt::SPEARS.contains(&id);
    }
    if matches!(
        id,
        "minecraft:flint"
            | "civilization:obsidian_shard"
            | "civilization:basalt_chunk"
            | "civilization:sandstone_chunk"
            | "civilization:limestone_chunk"
            | "civilization:quartzite_pebble"
            | "civilization:pyrite"
            | "civilization:clam_shell"
            | "civilization:cattail_head"
    ) {
        return true;
    }
    id.strip_prefix("civilization:")
        .is_some_and(|name| crate::forage::FOODS.iter().any(|f| f.0 == name))
}
pub(super) fn contents(s: &ItemStack) -> Option<Vec<Tag>> {
    match data(s).and_then(|d| d.get(&STORED.into())) {
        Some(Tag::List(entries)) => Some(entries.clone()),
        None => Some(vec![]),
        _ => None,
    }
}
struct Carrier;
#[mod_api::horizon_part]
impl ItemPart for Carrier {
    fn use_item(&self, side: HostSide, e: &mut UseItemEvent) -> Option<InteractionResult> {
        if let HostSide::Server(h) = side {
            let p = h.player(e.player)?;
            if pack(h, p, e).is_none() {
                let _ = p.action_bar(h, tr("action.civilization.bag"));
            }
        }
        Some(InteractionResult::Success)
    }
}
fn pack(h: &mut dyn ServerHost, p: PlayerRef, e: &UseItemEvent) -> Option<()> {
    if p.is_spectator(h)? {
        return None;
    }
    let living = LivingRef::new(p.entity());
    let other = if e.hand == Hand::Main {
        Hand::Off
    } else {
        Hand::Main
    };
    let mut bag = living.hand_item(h, e.hand)?;
    if &bag != e.stack {
        return None;
    }
    let id = bag.item().id(h);
    let max = capacity(&id)?;
    let mut stored = contents(&bag)?;
    let held = living.hand_item(h, other);
    let mut withdrawing = None;
    if held.is_none() || p.entity().is_shift_key_down(h)? {
        let Tag::Compound(tag) = stored.pop()? else {
            return None;
        };
        let saved = ItemStack::from_saved_nbt(h, &tag)?;
        if !accepts(&id, &saved.item().id(h)) {
            return None;
        }
        withdrawing = Some(saved);
    } else {
        let input = held.as_ref()?;
        if !accepts(&id, &input.item().id(h)) || stored.len() >= max {
            return None;
        }
        stored.push(Tag::Compound(input.to_saved_nbt(h)?));
    }
    let n = stored.len();
    patch(&mut bag, [(STORED, Tag::List(stored))])?;
    if withdrawing.is_none() && living.set_hand_item(h, other, None) != Ok(true) {
        return None;
    }
    if living.set_hand_item(h, e.hand, Some(bag)) != Ok(true) {
        if withdrawing.is_none() {
            let _ = living.set_hand_item(h, other, held);
        }
        return None;
    }
    if let Some(s) = withdrawing {
        give(h, p, s);
    }
    let _ = p.action_bar(
        h,
        Text::translate("tooltip.civilization.bag", vec![number(n), number(max)]),
    );
    Some(())
}
pub fn tooltip(h: &dyn ClientHost, e: &mut ItemTooltipEvent) {
    haft::tooltip(e);
    if lighting::tooltip(h, e) {
        return;
    }
    if let Some(end) = expires(e.stack)
        && end > 0
        && let Some(now) = h
            .client_session()
            .client_level()
            .and_then(|l| l.game_time(h))
    {
        e.lines.push((
            Text::translate(
                "tooltip.civilization.brand",
                vec![number(((end - now).max(0) + 19) / 20)],
            ),
            0xffffad55,
        ));
    }
    let id = e.stack.item().id(h);
    if id == basket::ID {
        e.lines
            .push((tr("tooltip.civilization.gathering_basket"), 0xff8ccbb5));
    }
    let slots = if id == basket::ID {
        Some(basket::SLOTS)
    } else {
        capacity(&id)
    };
    if let Some(max) = slots
        && let Some(list) = contents(e.stack)
        && (id != basket::ID || !list.is_empty())
    {
        e.lines.push((
            Text::translate(
                "tooltip.civilization.bag",
                vec![number(list.len()), number(max)],
            ),
            0xff8ccbb5,
        ));
        for v in list.iter().rev().take(max) {
            if let Tag::Compound(tag) = v
                && let Some(s) = ItemStack::from_saved_nbt(h, tag)
                && let Some(name) = s.display_name(h)
            {
                e.lines.push((
                    Text::translate("tooltip.civilization.inside", vec![number(s.count()), name]),
                    0xffccbda8,
                ));
            }
        }
    }
}
#[test]
fn containers_are_specialised_and_cannot_nest() {
    assert_eq!(capacity(basket::ID), None);
    for bag in BAGS {
        for other in [POUCH, SPEAR_BAG, basket::ID] {
            assert!(!accepts(bag, other));
        }
        assert!(!accepts(bag, "minecraft:chest"));
        assert_eq!(accepts(bag, "civilization:flint_spear"), bag == SPEAR_BAG);
        assert_eq!(accepts(bag, "civilization:river_clam"), bag != SPEAR_BAG);
        assert_eq!(accepts(bag, "minecraft:flint"), bag != SPEAR_BAG);
    }
}
