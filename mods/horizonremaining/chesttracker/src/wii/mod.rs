//! Where Is It, which the Chest Tracker jar carries inside.
pub mod client;
pub mod command;
pub mod criteria;
pub mod displays;
pub mod net;
pub mod render;
pub mod server;

use mod_api::*;

/// Every stack of a container entity.
pub fn entity_items(h: &mut dyn ServerHost, entity: EntityRef) -> Vec<ItemStack> {
    let items = entity.capability(h, &ENTITY_ITEMS, ());
    items.map(|i| stacks(h, &*i)).unwrap_or_default()
}

pub fn stacks(h: &mut dyn ServerHost, items: &dyn ResourceHandler<ItemResource>) -> Vec<ItemStack> {
    (0..items.size(h))
        .filter_map(|slot| {
            let resource = items.resource(h, slot)?;
            resource.to_stack(items.amount(h, slot))
        })
        .collect()
}
