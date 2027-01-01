//! The Minecraft calls the Java mod makes, each written once over its Horizon counterpart (not a
//! mod file). `ItemStack.EMPTY` is `None`.

use mod_api::{ClientHost, EquipmentSlot, ItemStack, LivingRef, Tag};

/// The local player as `ArmorBarRenderer.render` and the event handlers see it.
pub struct Player<'h> {
    pub host: &'h dyn ClientHost,
    pub living: LivingRef,
    /// `Player.getArmorValue()`: the armor attribute's value.
    pub armor_value: i32,
}

impl<'h> Player<'h> {
    /// `Minecraft.getInstance().player`.
    pub fn local(host: &'h dyn ClientHost) -> Option<Self> {
        let living = host.living(host.local_player()?.entity())?;
        let armor_value = living.attribute_value(host, "minecraft:armor").unwrap_or(0.0) as i32;
        Some(Self { host, living, armor_value })
    }

    /// `getItemBySlot(slot)`.
    pub fn get_item_by_slot(&self, slot: EquipmentSlot) -> Option<ItemStack> {
        self.living.equipment(self.host, slot)
    }

    /// `getHealth()`.
    pub fn get_health(&self) -> f32 {
        self.living.health(self.host).unwrap_or(0.0)
    }
}

/// `EnchantmentHelper.getEnchantmentsForCrafting(stack)`: the stack's own `minecraft:enchantments`.
pub fn enchantments_for_crafting(stack: Option<&ItemStack>) -> Vec<(String, u32)> {
    stack.map(ItemStack::enchantments).unwrap_or_default()
}

/// `stack.getMaxDamage()`: the `minecraft:max_damage` component (the stack's, else the item's).
pub fn max_damage(host: &dyn ClientHost, stack: &ItemStack) -> i32 {
    patch_get(stack, "minecraft:max_damage")
        .and_then(tag_num)
        .map(|v| v as i32)
        .or_else(|| host.max_damage(stack.item()).map(|v| v as i32))
        .unwrap_or(0)
}

/// `stack.getDamageValue()`.
pub fn damage_value(stack: &ItemStack) -> i32 {
    stack.damage() as i32
}

/// `ItemStack.isSameItem(a, b)`.
pub fn is_same_item(a: Option<&ItemStack>, b: Option<&ItemStack>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.same_item(b),
        (None, None) => true,
        _ => false,
    }
}

/// `BuiltInRegistries.ITEM.getKey(stack.getItem())`.
pub fn item_id(host: &dyn ClientHost, stack: &ItemStack) -> String {
    stack.item().id(host).to_string()
}

/// `stack.get(type)`: the stack's own component, else the item's default.
pub fn component(host: &dyn ClientHost, stack: &ItemStack, id: &str) -> Option<Tag> {
    if let Some(tag) = patch_get(stack, id) {
        return Some(tag.clone());
    }
    host.item_default_component(stack.item(), id)
}

/// A component in the stack's own patch.
pub fn patch_get<'a>(stack: &'a ItemStack, id: &str) -> Option<&'a Tag> {
    let patch = stack.components()?.as_nbt();
    patch.iter().find(|(k, _)| k.to_string_lossy() == id).map(|(_, v)| v)
}

pub fn tag_str(tag: &Tag) -> Option<String> {
    match tag {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

pub fn tag_num(tag: &Tag) -> Option<f64> {
    match *tag {
        Tag::Byte(v) => Some(v as f64),
        Tag::Short(v) => Some(v as f64),
        Tag::Int(v) => Some(v as f64),
        Tag::Long(v) => Some(v as f64),
        Tag::Float(bits) => Some(f32::from_bits(bits) as f64),
        Tag::Double(bits) => Some(f64::from_bits(bits)),
        _ => None,
    }
}

pub fn field<'a>(tag: &'a Tag, name: &str) -> Option<&'a Tag> {
    match tag {
        Tag::Compound(c) => c.iter().find(|(k, _)| k.to_string_lossy() == name).map(|(_, v)| v),
        _ => None,
    }
}

pub fn slot_name(slot: EquipmentSlot) -> &'static str {
    match slot {
        EquipmentSlot::MainHand => "mainhand",
        EquipmentSlot::OffHand => "offhand",
        EquipmentSlot::Feet => "feet",
        EquipmentSlot::Legs => "legs",
        EquipmentSlot::Chest => "chest",
        EquipmentSlot::Head => "head",
        EquipmentSlot::Body => "body",
        EquipmentSlot::Saddle => "saddle",
    }
}

/// `EquipmentSlotGroup.test(slot)`.
pub fn slot_group_test(group: &str, slot: EquipmentSlot) -> bool {
    match group {
        "any" => true,
        "hand" => matches!(slot, EquipmentSlot::MainHand | EquipmentSlot::OffHand),
        "armor" => matches!(
            slot,
            EquipmentSlot::Feet | EquipmentSlot::Legs | EquipmentSlot::Chest | EquipmentSlot::Head | EquipmentSlot::Body
        ),
        other => other == slot_name(slot),
    }
}

/// `stack.getHoverName()`: its custom name, else its item name, else the item's translation.
pub fn hover_name(host: &dyn ClientHost, stack: &ItemStack) -> mod_api::Text {
    if let Some(name) = stack.display_name(host) {
        return name;
    }
    if let Some(name) = component(host, stack, "minecraft:item_name").and_then(|t| host.text_from_nbt(&t).ok().flatten()) {
        return name;
    }
    let id = item_id(host, stack);
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", &id));
    mod_api::Text::translate(format!("item.{ns}.{path}"), Vec::new())
}
