//! An item stack as programs see it.

use mod_api::{ItemStack, ServerHost};
use mainframe::computers::addon::Value;

use super::{nbt, table};

pub fn tags(host: &dyn ServerHost, stack: &ItemStack) -> Vec<String> {
    let tags = host.tags().item_tags(stack.item()).unwrap_or_default();
    tags.into_iter().filter_map(|t| host.tags().name(t)).map(|t| t.to_string()).filter(|t| !super::is_the_game_s_own(t)).collect()
}

/// Its name as a player reads it, in the server's language.
fn name(host: &dyn ServerHost, stack: &ItemStack) -> Option<String> {
    let plain = host.hover_name_text(stack).ok()?.plain();
    Some(host.translate(&plain).unwrap_or(plain))
}

pub fn components(stack: &ItemStack) -> Value {
    stack.components().map_or_else(|| Value::Table(Vec::new()), |c| nbt::compound(c.as_nbt()))
}

/// The page's "Item Stack", with its slot if it's in one.
pub fn describe(host: &dyn ServerHost, stack: &ItemStack, slot: Option<u32>) -> Value {
    table([
        ("name", stack.item().id(host).into()),
        ("count", stack.count().into()),
        ("maxStackSize", host.max_stack_size(stack.item()).unwrap_or(64).into()),
        ("displayName", name(host, stack).into()),
        ("tags", Value::list(tags(host, stack).into_iter().map(|t| Value::from(format!("minecraft:item/{t}"))))),
        ("components", components(stack)),
        ("slot", slot.into()),
    ])
}
