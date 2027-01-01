//! What both mods ask of an `ItemStack`, and the step between the game's NBT and the files'.
use crate::nbt;
use mod_api::*;

pub fn to_api(t: &nbt::Tag) -> Tag {
    match t {
        nbt::Tag::Byte(v) => Tag::Byte(*v),
        nbt::Tag::Short(v) => Tag::Short(*v),
        nbt::Tag::Int(v) => Tag::Int(*v),
        nbt::Tag::Long(v) => Tag::Long(*v),
        nbt::Tag::Float(v) => Tag::Float(v.to_bits()),
        nbt::Tag::Double(v) => Tag::Double(v.to_bits()),
        nbt::Tag::ByteArray(v) => Tag::ByteArray(v.clone()),
        nbt::Tag::String(v) => Tag::String(v.as_str().into()),
        nbt::Tag::List(_, v) => Tag::List(
            v.iter()
                .map(|t| match t {
                    // `ListTag.tryUnwrap`: an entry of a list of several kinds.
                    nbt::Tag::Compound(c) if c.0.len() == 1 && c.0[0].0.is_empty() => to_api(&c.0[0].1),
                    t => to_api(t),
                })
                .collect(),
        ),
        nbt::Tag::Compound(c) => Tag::Compound(compound_to_api(c)),
        nbt::Tag::IntArray(v) => Tag::IntArray(v.clone()),
        nbt::Tag::LongArray(v) => Tag::LongArray(v.clone()),
    }
}

pub fn compound_to_api(c: &nbt::Compound) -> Compound {
    c.0.iter().map(|(k, v)| (k.as_str().into(), to_api(v))).collect()
}

pub fn from_api(t: &Tag) -> nbt::Tag {
    match t {
        Tag::End => nbt::Tag::Byte(0),
        Tag::Byte(v) => nbt::Tag::Byte(*v),
        Tag::Short(v) => nbt::Tag::Short(*v),
        Tag::Int(v) => nbt::Tag::Int(*v),
        Tag::Long(v) => nbt::Tag::Long(*v),
        Tag::Float(v) => nbt::Tag::Float(f32::from_bits(*v)),
        Tag::Double(v) => nbt::Tag::Double(f64::from_bits(*v)),
        Tag::ByteArray(v) => nbt::Tag::ByteArray(v.clone()),
        Tag::String(v) => nbt::Tag::String(v.to_string_lossy()),
        Tag::List(v) => {
            let first = v.first().map_or(0, Tag::id);
            let mixed = v.iter().any(|t| t.id() != first);
            let wrap = |t: &Tag| match from_api(t) {
                nbt::Tag::Compound(c) if !(c.0.len() == 1 && c.0[0].0.is_empty()) => nbt::Tag::Compound(c),
                t => nbt::Tag::Compound(nbt::Compound(vec![(String::new(), t)])),
            };
            nbt::Tag::list(v.iter().map(|t| if mixed { wrap(t) } else { from_api(t) }).collect())
        }
        Tag::Compound(c) => nbt::Tag::Compound(compound_from_api(c)),
        Tag::IntArray(v) => nbt::Tag::IntArray(v.clone()),
        Tag::LongArray(v) => nbt::Tag::LongArray(v.clone()),
    }
}

pub fn compound_from_api(c: &Compound) -> nbt::Compound {
    nbt::Compound(c.iter().map(|(k, v)| (k.to_string_lossy(), from_api(v))).collect())
}

/// `BuiltInRegistries.ITEM.getKey`.
pub fn id(h: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(h)
}
pub fn key(h: &dyn Host, id: &str) -> Option<ItemKey> {
    h.item_key(&Identifier::parse(id).ok()?)
}
/// `Item.getDefaultInstance`.
pub fn of(h: &dyn Host, id: &str) -> Option<ItemStack> {
    key(h, id).map(ItemStack::of)
}

/// `ItemStack.getComponentsPatch` in its codec's form.
pub fn patch(h: &dyn Host, stack: &ItemStack) -> Compound {
    match stack.to_nbt(h).as_mut().and_then(|c| c.remove(&"components".into())) {
        Some(Tag::Compound(c)) => c,
        _ => Compound::new(),
    }
}

/// A component of the stack's patch.
pub fn component<'a>(stack: &'a ItemStack, id: &str) -> Option<&'a Tag> {
    stack.components()?.as_nbt().get(&id.into())
}

/// `stack.get(EnchantmentHelper.getComponentType(stack))`.
pub fn enchantments(h: &dyn Host, stack: &ItemStack) -> Vec<(String, u32)> {
    if id(h, stack) == "minecraft:enchanted_book" { stack.stored_enchantments() } else { stack.enchantments() }
}

pub fn full(id: &str) -> String {
    if id.contains(':') { id.to_owned() } else { format!("minecraft:{id}") }
}

/// `PotionContents.potion`.
pub fn potion(stack: &ItemStack) -> Option<String> {
    let contents = component(stack, "minecraft:potion_contents")?;
    match contents.get("potion").unwrap_or(contents) {
        Tag::String(s) => Some(full(&s.to_string_lossy())),
        _ => None,
    }
}

/// `FluidStorage.ITEM`: the fluid of a full bucket or a water bottle. A bucket with a fish in it has
/// none: it is not the bucket water itself names.
pub fn fluid(h: &dyn Host, stack: &ItemStack) -> Option<String> {
    match id(h, stack).as_str() {
        "minecraft:potion" => (potion(stack)? == "minecraft:water").then(|| "minecraft:water".into()),
        "minecraft:lava_bucket" => Some("minecraft:lava".into()),
        "minecraft:water_bucket" => Some("minecraft:water".into()),
        _ => None,
    }
}

/// `ItemStack.getHoverName().getString()`.
pub fn hover_name(h: &dyn Host, stack: &ItemStack) -> String {
    h.hover_name_text(stack).map(|t| crate::cx::string(&t)).unwrap_or_default()
}

/// `NestedItemsGrabber.get`: what shulker boxes and bundles hold, and what those hold.
pub fn nested(h: &dyn Host, stack: &ItemStack) -> Vec<ItemStack> {
    let mut out = Vec::new();
    for inner in stack.contained_stacks(h) {
        let deeper = nested(h, &inner);
        out.push(inner);
        out.extend(deeper);
    }
    out
}

/// `getTooltipLines`, plain or advanced as the options say.
pub fn tooltip(h: &dyn ClientHost, stack: &ItemStack) -> Vec<Text> {
    let lines = ItemResource::of(stack).tooltip(h, h.gui_options().advanced_item_tooltips, false);
    let text = |l| match l {
        TooltipElement::Text(text, _) => Some(text),
        _ => None,
    };
    lines.into_iter().flatten().filter_map(text).collect()
}
