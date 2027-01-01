//! Conversions between the mod API's types and the pure surface's.
//!
//! Ported from the production crate's `hooks.rs` conversion helpers
//! (`nbt_from_tag`, `compound_from_tag`, `tag_from_nbt`,
//! `compound_to_tag`, `read_stack`, `write_stack`, `slot_of`,
//! `native_slot`, `json_from_compound`), re-shaped for the new API:
//! where the old stack carried a component accessor (`stack.data()`)
//! and its item id natively, the new one carries the component patch
//! as an NBT compound (`ItemStack::components`) and an opaque item
//! key, which the bridge resolves through the host key table (see
//! [`super::keys`]). The computation — which components are read, in
//! which form, and what a write replaces — is unchanged.

use horizon_core::nbt::{Compound, JavaString, Tag};

use crate::pure::base::{Identifier, Nbt, NbtCompound};
use crate::pure::block_entity_api_v1::ItemSlot;
use crate::pure::player_api::{CustomModelData, StackData};

use super::keys;

/// The component patch key under which a stack's custom data lives.
const CUSTOM_DATA: &str = "minecraft:custom_data";

fn key(name: &str) -> JavaString {
    JavaString::from(name)
}

/// Pure NBT from a host tag (master `nbt_from_tag`): an `End` tag has
/// no pure form and yields `None`; strings cross lossily, floats and
/// doubles cross as their bit patterns' values.
pub fn tag_to_nbt(tag: &Tag) -> Option<Nbt> {
    Some(match tag {
        Tag::End => return None,
        Tag::Byte(v) => Nbt::Byte(*v),
        Tag::Short(v) => Nbt::Short(*v),
        Tag::Int(v) => Nbt::Int(*v),
        Tag::Long(v) => Nbt::Long(*v),
        Tag::Float(bits) => Nbt::Float(f32::from_bits(*bits)),
        Tag::Double(bits) => Nbt::Double(f64::from_bits(*bits)),
        Tag::ByteArray(v) => Nbt::ByteArray(v.clone()),
        Tag::String(s) => Nbt::String(s.to_string_lossy()),
        Tag::List(items) => Nbt::List(items.iter().filter_map(tag_to_nbt).collect()),
        Tag::Compound(c) => Nbt::Compound(compound_to_nbt(c)),
        Tag::IntArray(v) => Nbt::IntArray(v.clone()),
        Tag::LongArray(v) => Nbt::LongArray(v.clone()),
    })
}

/// A host compound as a pure compound (master `compound_from_tag`):
/// entries whose value has no pure form are dropped.
pub fn compound_to_nbt(compound: &Compound) -> NbtCompound {
    compound
        .iter()
        .filter_map(|(key, tag)| Some((key.to_string_lossy(), tag_to_nbt(tag)?)))
        .collect()
}

/// A host compound tag as a pure compound, when the tag is one.
pub fn compound_tag_to_nbt(tag: &Tag) -> Option<NbtCompound> {
    match tag {
        Tag::Compound(c) => Some(compound_to_nbt(c)),
        _ => None,
    }
}

/// A host compound as JSON (the form the pure recipe registries read
/// ingredient data in). The loader that produced the compound applied
/// the reverse rules (JSON booleans as `Byte` 1/0, integers at the
/// smallest width that holds them), so integers cross back as
/// integers and only `Float`/`Double` tags become JSON floats.
pub fn compound_to_json(compound: &Compound) -> serde_json::Value {
    serde_json::Value::Object(
        compound
            .iter()
            .map(|(key, tag)| (key.to_string_lossy(), tag_to_json(tag)))
            .collect(),
    )
}

fn tag_to_json(tag: &Tag) -> serde_json::Value {
    match tag {
        Tag::End => serde_json::Value::Null,
        Tag::Byte(v) => serde_json::Value::from(*v),
        Tag::Short(v) => serde_json::Value::from(*v),
        Tag::Int(v) => serde_json::Value::from(*v),
        Tag::Long(v) => serde_json::Value::from(*v),
        Tag::Float(bits) => serde_json::Number::from_f64(f64::from(f32::from_bits(*bits)))
            .map_or(serde_json::Value::Null, serde_json::Value::Number),
        Tag::Double(bits) => serde_json::Number::from_f64(f64::from_bits(*bits))
            .map_or(serde_json::Value::Null, serde_json::Value::Number),
        Tag::ByteArray(v) => {
            serde_json::Value::Array(v.iter().map(|b| serde_json::Value::from(*b)).collect())
        }
        Tag::String(s) => serde_json::Value::String(s.to_string_lossy()),
        Tag::List(items) => {
            serde_json::Value::Array(items.iter().map(tag_to_json).collect())
        }
        Tag::Compound(c) => compound_to_json(c),
        Tag::IntArray(v) => {
            serde_json::Value::Array(v.iter().map(|n| serde_json::Value::from(*n)).collect())
        }
        Tag::LongArray(v) => {
            serde_json::Value::Array(v.iter().map(|n| serde_json::Value::from(*n)).collect())
        }
    }
}

/// Pure NBT as a host tag (master `tag_from_nbt`): strings cross as
/// UTF-16 code units and floats as their bit patterns, exactly as
/// the host tree stores them.
pub fn nbt_to_tag(nbt: &Nbt) -> Tag {
    match nbt {
        Nbt::Byte(v) => Tag::Byte(*v),
        Nbt::Short(v) => Tag::Short(*v),
        Nbt::Int(v) => Tag::Int(*v),
        Nbt::Long(v) => Tag::Long(*v),
        Nbt::Float(v) => Tag::Float(v.to_bits()),
        Nbt::Double(v) => Tag::Double(v.to_bits()),
        Nbt::ByteArray(v) => Tag::ByteArray(v.clone()),
        Nbt::String(v) => Tag::String(JavaString::from(v.as_str())),
        Nbt::List(v) => Tag::List(v.iter().map(nbt_to_tag).collect()),
        Nbt::Compound(v) => Tag::Compound(nbt_to_compound(v)),
        Nbt::IntArray(v) => Tag::IntArray(v.clone()),
        Nbt::LongArray(v) => Tag::LongArray(v.clone()),
    }
}

/// A pure compound as a host compound (master `compound_to_tag`).
pub fn nbt_to_compound(compound: &NbtCompound) -> Compound {
    compound
        .iter()
        .map(|(key, nbt)| (JavaString::from(key.as_str()), nbt_to_tag(nbt)))
        .collect()
}

/// A pure compound in its JSON form (master `json_from_compound`):
/// bytes and booleans have no JSON form of their own, so a byte rides
/// as its number.
pub fn json_from_compound(compound: &NbtCompound) -> serde_json::Value {
    serde_json::Value::Object(
        compound
            .iter()
            .map(|(key, value)| (key.clone(), json_value_from_nbt(value)))
            .collect(),
    )
}

fn json_value_from_nbt(nbt: &Nbt) -> serde_json::Value {
    match nbt {
        Nbt::Byte(value) => serde_json::Value::from(*value),
        Nbt::Short(value) => serde_json::Value::from(*value),
        Nbt::Int(value) => serde_json::Value::from(*value),
        Nbt::Long(value) => serde_json::Value::from(*value),
        Nbt::Float(value) => serde_json::Number::from_f64(f64::from(*value))
            .map_or(serde_json::Value::Null, serde_json::Value::Number),
        Nbt::Double(value) => serde_json::Number::from_f64(*value)
            .map_or(serde_json::Value::Null, serde_json::Value::Number),
        Nbt::ByteArray(value) => {
            serde_json::Value::Array(value.iter().map(|b| serde_json::Value::from(*b)).collect())
        }
        Nbt::String(value) => serde_json::Value::String(value.clone()),
        Nbt::List(values) => {
            serde_json::Value::Array(values.iter().map(json_value_from_nbt).collect())
        }
        Nbt::Compound(compound) => json_from_compound(compound),
        Nbt::IntArray(values) => {
            serde_json::Value::Array(values.iter().map(|v| serde_json::Value::from(*v)).collect())
        }
        Nbt::LongArray(values) => {
            serde_json::Value::Array(values.iter().map(|v| serde_json::Value::from(*v)).collect())
        }
    }
}

/// A custom data compound from its JSON form (master `nbt_from_json`),
/// for transports that carry data as JSON: booleans read as 0/1 bytes
/// and null as an empty string.
pub fn nbt_from_json(value: &serde_json::Value) -> NbtCompound {
    match value {
        serde_json::Value::Object(map) => map
            .iter()
            .map(|(key, value)| (key.clone(), nbt_value_from_json(value)))
            .collect(),
        _ => NbtCompound::new(),
    }
}

fn nbt_value_from_json(value: &serde_json::Value) -> Nbt {
    match value {
        serde_json::Value::Null => Nbt::String(String::new()),
        serde_json::Value::Bool(flag) => Nbt::Byte(i8::from(*flag)),
        serde_json::Value::Number(number) => {
            if let Some(int) = number.as_i64() {
                if let Ok(int) = i32::try_from(int) {
                    Nbt::Int(int)
                } else {
                    Nbt::Long(int)
                }
            } else {
                Nbt::Double(number.as_f64().unwrap_or(0.0))
            }
        }
        serde_json::Value::String(text) => Nbt::String(text.clone()),
        serde_json::Value::Array(values) => {
            Nbt::List(values.iter().map(nbt_value_from_json).collect())
        }
        serde_json::Value::Object(_) => Nbt::Compound(nbt_from_json(value)),
    }
}

/// The stack's component patch, empty when it carries none.
fn patch_of(stack: &mod_api::ItemStack) -> Compound {
    stack.components().map(|c| c.as_nbt().clone()).unwrap_or_default()
}

fn patch_get<'a>(stack: &'a mod_api::ItemStack, name: &str) -> Option<&'a Tag> {
    stack.components()?.as_nbt().get(&key(name))
}

/// The stack's own enchantments (master `read_enchantments`, in the
/// form the vendored surface keeps): the `minecraft:enchantments`
/// component's levels, or `minecraft:stored_enchantments` for an
/// enchanted book. `None` when the patch carries neither (the levels
/// could not be read), an empty map when it carries an empty one.
pub fn read_enchantments(stack: &mod_api::ItemStack) -> Option<std::collections::BTreeMap<String, i32>> {
    let read = |tag: &Tag| -> Option<std::collections::BTreeMap<String, i32>> {
        let compound = compound_tag_to_nbt(tag)?;
        let mut levels = std::collections::BTreeMap::new();
        for (id, level) in &compound {
            match level {
                Nbt::Int(level) => {
                    levels.insert(id.clone(), *level);
                }
                _ => return None,
            }
        }
        Some(levels)
    };
    if let Some(tag) = patch_get(stack, "minecraft:enchantments") {
        return read(tag);
    }
    if let Some(tag) = patch_get(stack, "minecraft:stored_enchantments") {
        return read(tag);
    }
    None
}

/// The stack's data as the pure surface keeps it (master
/// `read_stack`): item, count and damage, plus the components the
/// surface reads — max damage, custom data, custom model data,
/// can-place-on and enchantments.
pub fn read_stack(host: &dyn mod_api::Host, stack: &mod_api::ItemStack) -> StackData {
    let item = keys::item_id(host, stack.item());
    let custom_data = match patch_get(stack, CUSTOM_DATA) {
        Some(tag) => compound_tag_to_nbt(tag).unwrap_or_default(),
        None => NbtCompound::new(),
    };
    let max_damage = match patch_get(stack, "minecraft:max_damage") {
        Some(Tag::Int(value)) => Some(*value),
        _ => None,
    };
    let custom_model_data = match patch_get(stack, "minecraft:custom_model_data") {
        Some(tag) => compound_tag_to_nbt(tag).map(|c| CustomModelData::from_nbt(&c)),
        None => None,
    };
    let can_place_on = patch_get(stack, "minecraft:can_place_on").and_then(tag_to_nbt);
    StackData {
        item,
        count: stack.count(),
        damage: stack.damage(),
        max_damage,
        custom_data,
        custom_model_data,
        can_place_on,
        enchantments: read_enchantments(stack).unwrap_or_default(),
    }
}

/// Writes count, damage, max damage, custom data, enchantments and
/// custom model data of `new` onto `stack` (master `write_stack`;
/// the item is not changed). On this API the write goes through the
/// stack's own record: the scalars through their setters, the rest
/// through one component-patch replacement, which the record
/// validates as a whole — a refused patch leaves the stack with only
/// the scalars changed, where the master's field writes could not
/// refuse at all.
pub fn write_stack(stack: &mut mod_api::ItemStack, new: &StackData) {
    let _ = stack.set_count(new.count);
    stack.set_damage(new.damage);
    let mut patch = patch_of(stack);
    set_patch(&mut patch, "minecraft:max_damage", new.max_damage.filter(|m| *m > 0).map(|m| Tag::Int(m)));
    set_patch(
        &mut patch,
        CUSTOM_DATA,
        (!new.custom_data.is_empty()).then(|| Tag::Compound(nbt_to_compound(&new.custom_data))),
    );
    if new.enchantments != read_enchantments(stack).unwrap_or_default() {
        set_patch(
            &mut patch,
            "minecraft:enchantments",
            (!new.enchantments.is_empty()).then(|| {
                let compound: NbtCompound = new
                    .enchantments
                    .iter()
                    .map(|(id, level)| (id.clone(), Nbt::Int(*level)))
                    .collect();
                Tag::Compound(nbt_to_compound(&compound))
            }),
        );
    }
    set_patch(
        &mut patch,
        "minecraft:custom_model_data",
        new.custom_model_data
            .as_ref()
            .filter(|data| !data.is_empty())
            .map(|data| Tag::Compound(nbt_to_compound(&data.to_nbt()))),
    );
    let _ = stack.set_components(patch);
}

fn set_patch(patch: &mut Compound, name: &str, value: Option<Tag>) {
    match value {
        Some(tag) => {
            patch.insert(key(name), tag);
        }
        None => {
            patch.remove(&key(name));
        }
    }
}

/// The pure slot for a host stack (master `slot_of`): the stack data
/// read out, the tool / attribute-modifier / profile / map components
/// the slot keeps beside it, and the native stack itself captured so
/// a slot that travels through pure code keeps every component the
/// surface does not model. `None` only when the item id does not
/// parse (a host id always should).
pub fn slot_of(host: &dyn mod_api::Host, stack: &mod_api::ItemStack) -> Option<ItemSlot> {
    let data = read_stack(host, stack);
    let mut slot = ItemSlot::new(Identifier::parse(&data.item).ok()?, data.count);
    slot.damage = data.damage;
    slot.max_damage = data.max_damage;
    slot.custom_data = data.custom_data;
    slot.tool = patch_get(stack, "minecraft:tool").and_then(compound_tag_to_nbt);
    slot.attribute_modifiers = match patch_get(stack, "minecraft:attribute_modifiers") {
        Some(Tag::List(entries)) => Some(
            entries.iter().filter_map(compound_tag_to_nbt).collect(),
        ),
        _ => None,
    };
    slot.enchantments = read_enchantments(stack);
    slot.custom_model_data = data.custom_model_data;
    slot.profile = patch_get(stack, "minecraft:profile").and_then(compound_tag_to_nbt);
    slot.map_id = match patch_get(stack, "minecraft:map_id") {
        Some(Tag::Int(value)) => Some(*value),
        _ => None,
    };
    slot.can_place_on = data.can_place_on;
    slot.capture(stack.clone());
    Some(slot)
}

/// The host stack for a pure slot (master `native_slot`): an empty
/// slot (count 0) is no stack; a slot that still captures the native
/// stack it was read from and whose modelled fields still match it
/// returns that stack untouched, so unmodelled components survive.
pub fn native_stack(host: &dyn mod_api::Host, slot: Option<ItemSlot>) -> Option<mod_api::ItemStack> {
    let slot = slot.filter(|slot| slot.count > 0)?;
    if let Some(native) = slot.captured::<mod_api::ItemStack>() {
        let current = read_stack(host, native);
        let matches = current.item == slot.item.to_string()
            && current.count == slot.count
            && current.damage == slot.damage
            && current.max_damage == slot.max_damage
            && current.custom_data == slot.custom_data
            && current.custom_model_data == slot.custom_model_data;
        if matches {
            return Some(native.clone());
        }
    }
    let item = keys::item_key(host, &slot.item.to_string())?;
    let mut stack = mod_api::ItemStack::new(item, slot.count)?;
    let data = StackData {
        item: slot.item.to_string(),
        count: slot.count,
        damage: slot.damage,
        max_damage: slot.max_damage,
        custom_data: slot.custom_data.clone(),
        custom_model_data: slot.custom_model_data.clone(),
        can_place_on: slot.can_place_on.clone(),
        enchantments: slot.enchantments.clone().unwrap_or_default(),
    };
    write_stack(&mut stack, &data);
    // The components write_stack does not model.
    let mut patch = patch_of(&stack);
    let mut extra = false;
    if let Some(tool) = &slot.tool {
        patch.insert(key("minecraft:tool"), Tag::Compound(nbt_to_compound(tool)));
        extra = true;
    }
    if let Some(modifiers) = &slot.attribute_modifiers {
        let entries: Vec<Tag> = modifiers.iter().map(|m| Tag::Compound(nbt_to_compound(m))).collect();
        patch.insert(key("minecraft:attribute_modifiers"), Tag::List(entries));
        extra = true;
    }
    if let Some(profile) = &slot.profile {
        patch.insert(key("minecraft:profile"), Tag::Compound(nbt_to_compound(profile)));
        extra = true;
    }
    if let Some(map_id) = slot.map_id {
        patch.insert(key("minecraft:map_id"), Tag::Int(map_id));
        extra = true;
    }
    if extra {
        let _ = stack.set_components(patch);
    }
    Some(stack)
}

/// The stack as the recipe surface views it (master's ingredient-test
/// conversion): the id, count and damage, and the custom data
/// compound as one NBT value. The returned owned pieces back the
/// borrowed view the caller builds.
pub struct StackViewParts {
    /// The item id.
    pub id: String,
    /// The custom data as `Nbt::Compound`, when the stack carries any.
    pub custom: Option<Nbt>,
}

impl StackViewParts {
    /// Read a host stack's view parts, resolving the item id through
    /// `host`.
    pub fn of(host: &dyn mod_api::Host, stack: &mod_api::ItemStack) -> Self {
        StackViewParts { id: keys::item_id(host, stack.item()), custom: custom_of(stack) }
    }

    /// Read a host stack's view parts from the primed key cache
    /// alone — for contexts that carry no host (the recipe loop
    /// context). `None` when the key was never resolved, which the
    /// caller treats as "no opinion".
    pub fn of_cached(stack: &mod_api::ItemStack) -> Option<Self> {
        Some(StackViewParts { id: keys::item_id_cached(stack.item())?, custom: custom_of(stack) })
    }

    /// The borrowed pure view over these parts and the stack's counts.
    pub fn view<'a>(&'a self, stack: &mod_api::ItemStack) -> crate::pure::recipe_api_v1::StackView<'a> {
        crate::pure::recipe_api_v1::StackView {
            id: &self.id,
            count: stack.count(),
            damage: stack.damage(),
            custom_data: self.custom.as_ref(),
        }
    }
}

fn custom_of(stack: &mod_api::ItemStack) -> Option<Nbt> {
    match patch_get(stack, CUSTOM_DATA) {
        Some(tag) => compound_tag_to_nbt(tag).map(Nbt::Compound),
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compound(entries: Vec<(&str, Tag)>) -> Compound {
        entries.into_iter().map(|(k, v)| (JavaString::from(k), v)).collect()
    }

    #[test]
    fn nbt_round_trips_through_host_tags() {
        let mut inner = NbtCompound::new();
        inner.insert("name".into(), Nbt::String("テスト".into()));
        inner.insert("level".into(), Nbt::Int(3));
        let mut root = NbtCompound::new();
        root.insert("inner".into(), Nbt::Compound(inner));
        root.insert("ratio".into(), Nbt::Float(0.5));
        root.insert("big".into(), Nbt::Long(1 << 40));
        root.insert("list".into(), Nbt::List(vec![Nbt::Byte(1), Nbt::Byte(0)]));
        let back = compound_to_nbt(&nbt_to_compound(&root));
        assert_eq!(back, root);
    }

    #[test]
    fn json_form_keeps_integer_widths_and_floats() {
        let data = compound(vec![
            ("flag", Tag::Byte(1)),
            ("count", Tag::Int(7)),
            ("big", Tag::Long(1 << 40)),
            ("ratio", Tag::Float(0.5f32.to_bits())),
            ("name", Tag::String(JavaString::from("x"))),
        ]);
        let json = compound_to_json(&data);
        assert_eq!(json["flag"], serde_json::json!(1));
        assert_eq!(json["count"], serde_json::json!(7));
        assert_eq!(json["big"], serde_json::json!(1i64 << 40));
        assert_eq!(json["ratio"], serde_json::json!(0.5));
        assert_eq!(json["name"], serde_json::json!("x"));
        // And the pure compound read from the same JSON keeps the
        // shapes the pure registries compare.
        let pure = nbt_from_json(&json);
        assert_eq!(pure.get("flag"), Some(&Nbt::Int(1)));
        assert_eq!(pure.get("name"), Some(&Nbt::String("x".into())));
    }

    #[test]
    fn end_tags_drop_out_of_compounds() {
        let data = compound(vec![("gone", Tag::End), ("kept", Tag::Byte(2))]);
        let pure = compound_to_nbt(&data);
        assert_eq!(pure.len(), 1);
        assert_eq!(pure.get("kept"), Some(&Nbt::Byte(2)));
    }
}
