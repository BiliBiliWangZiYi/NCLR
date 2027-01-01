//! The items that aren't blocks.

use mod_api::Item;

use crate::{automata, chunk_controller, inventory_manager};

/// The ones a turtle keeps something on, or a player binds: one to a slot.
fn single() -> impl Iterator<Item = &'static str> {
    automata::items().chain([inventory_manager::CARD])
}

pub fn all() -> impl Iterator<Item = Item> {
    let item = |id, most| {
        let mut item = Item::new(id, "minecraft:paper");
        item.max_stack_size = Some(most);
        item
    };
    single().map(move |id| item(id, 1)).chain([item(chunk_controller::ITEM, 64)])
}
