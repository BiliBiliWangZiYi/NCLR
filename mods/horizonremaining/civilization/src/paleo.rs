//! Items shared by hunting, the camp and composite tools.
mod basket;
mod camp;
pub(crate) mod climate;
pub(crate) mod haft;
mod kit;
pub(crate) mod lighting;
use crate::{
    journal,
    lang::{number, tr},
};
pub(crate) use basket::{ID as BASKET, basket_click};
pub use camp::{click, covered, deep_sleep, raining, sleep};
pub use kit::{heat, heated, tooltip};
use mod_api::*;
pub const MATERIALS: &str = "carcass raw_hide thick_fur sinew bone antler animal_fat fang claw rawhide_strip tanned_hide bone_glue hide_glue waterproof_glue resin resin_glue birch_tar bitumen hardened_handle bone_sleeve antler_sleeve sleeved_handle";
pub const HUNTING: &str = "wooden_hook bone_hook atlatl snare bone_needle fish_gorge shell_hook primitive_fishing_rod hide_pouch gathering_basket spear_bag";
pub const CAMP: &str = "grass_cloak bark_poncho hide_bracers hide_leggings hide_robe fur_coat shelter straw_mat hide_mat burning_stick bundle_torch grease_lamp";
pub fn blocks(e: &mut BlocksEvent) {
    camp::blocks(e);
    basket::blocks(e);
}
pub fn items(e: &mut ItemsEvent) {
    for name in [MATERIALS, HUNTING, CAMP]
        .into_iter()
        .flat_map(str::split_whitespace)
    {
        let armor = kit::armor(name);
        let mut item = Item::new(
            format!("civilization:{name}"),
            armor.map_or("minecraft:flint", |v| v.0),
        );
        if item.id == basket::ID {
            item.block = Some(basket::ID.into());
        }
        let durability = match name {
            "bone_needle" => 24,
            "primitive_fishing_rod" => 32,
            "atlatl" => 64,
            _ => armor.map_or(0, |v| v.1),
        };
        item.max_stack_size = Some(
            if durability > 0
                || matches!(
                    name,
                    "gathering_basket"
                        | "hide_pouch"
                        | "spear_bag"
                        | "burning_stick"
                        | "bundle_torch"
                        | "grease_lamp"
                        | "shelter"
                        | "straw_mat"
                        | "hide_mat"
                        | "hardened_handle"
                        | "sleeved_handle"
                        | "carcass"
                )
            {
                1
            } else {
                16
            },
        );
        if durability > 0 {
            item.components
                .push(("minecraft:max_damage".into(), Some(Tag::Int(durability))));
            item.components
                .push(("minecraft:damage".into(), Some(Tag::Int(0))));
        }
        if let Some((_, _, points, slot)) = armor {
            let dye = match name {
                "grass_cloak" => 0x999052,
                "bark_poncho" => 0xb58959,
                "hide_leggings" | "hide_bracers" => 0x9f653a,
                "hide_robe" => 0xb87b4b,
                _ => 0x5c4235,
            };
            item.components
                .push(("minecraft:dyed_color".into(), Some(Tag::Int(dye))));
            item.components.push((
                "minecraft:attribute_modifiers".into(),
                Some(Tag::List(vec![Tag::compound([
                    ("type", Tag::String("minecraft:armor".into())),
                    (
                        "id",
                        Tag::String(format!("civilization:{name}").as_str().into()),
                    ),
                    ("amount", Tag::Double(points.to_bits())),
                    ("operation", Tag::String("add_value".into())),
                    ("slot", Tag::String(slot.into())),
                ])])),
            ));
        }
        e.items.push(item);
    }
}
pub fn register(r: &mut dyn Registrar) {
    haft::register(r);
    kit::register(r);
    camp::register(r);
    climate::register(r);
    basket::register(r);
    lighting::register(r);
}
pub fn stack(h: &dyn Host, id: &str, n: u32) -> Option<ItemStack> {
    ItemStack::new(h.item_key(&Identifier::parse(id).ok()?)?, n)
}
pub fn give(h: &mut dyn ServerHost, p: PlayerRef, s: ItemStack) {
    if p.give_stack(h, s.clone()).is_err() {
        let _ = LivingRef::new(p.entity()).drop(h, s, false, false);
    }
}
pub fn data(s: &ItemStack) -> Option<&Compound> {
    match s
        .components()?
        .as_nbt()
        .get(&"minecraft:custom_data".into())?
    {
        Tag::Compound(d) => Some(d),
        _ => None,
    }
}
pub fn patch(
    s: &mut ItemStack,
    edits: impl IntoIterator<Item = (&'static str, Tag)>,
) -> Option<()> {
    let mut d = data(s).cloned().unwrap_or_default();
    for (name, v) in edits {
        d.insert(name.into(), v);
    }
    let Tag::Compound(patch) = Tag::compound([("minecraft:custom_data", Tag::Compound(d))]) else {
        return None;
    };
    s.apply_components(&patch).ok()
}
pub fn int(s: &ItemStack, k: &str) -> Option<i32> {
    if let Tag::Int(n) = data(s)?.get(&k.into())? {
        Some(*n)
    } else {
        None
    }
}
pub fn slot(n: i32) -> Option<u32> {
    match n {
        0..=35 => Some(n as u32),
        -106 => Some(40),
        100..=103 => Some(n as u32 - 64),
        _ => None,
    }
}
pub fn rainwear(h: &dyn Host, p: PlayerRef) -> bool {
    LivingRef::new(p.entity())
        .equipment(h, EquipmentSlot::Chest)
        .is_some_and(|s| rainproof(&s.item().id(h)))
}
fn rainproof(id: &str) -> bool {
    matches!(id, "civilization:grass_cloak" | "civilization:bark_poncho")
}
pub fn tick_player(h: &mut dyn ServerHost, p: PlayerRef) {
    kit::tick_player(h, p);
    lighting::tick_player(h, p);
    if let Some(l) = p.level(h)
        && let Some(now) = l.game_time(h)
        && now % 10 == 0
    {
        camp::wake_notice(h, p, now);
        climate::tick(h, p, l, now);
    }
}
pub fn flame(h: &dyn Host, l: LevelRef, s: &ItemStack) -> bool {
    matches!(
        s.item().id(h).as_str(),
        "civilization:burning_stick" | lighting::TORCH
    ) && kit::expires(s)
        .zip(l.game_time(h))
        .is_some_and(|(end, now)| end > now)
}
pub fn braced(h: &dyn Host, p: PlayerRef) -> bool {
    LivingRef::new(p.entity())
        .equipment(h, EquipmentSlot::Feet)
        .is_some_and(|s| s.item().id(h) == "civilization:hide_bracers")
}
