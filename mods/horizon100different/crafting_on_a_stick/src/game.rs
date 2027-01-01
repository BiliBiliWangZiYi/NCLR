//! Thin helpers bridging pure rules and Horizon 26.4.1 host traits.

use crate::rules::CRAFTING_GRID_SLOTS;
use mod_api::*;

/// Raw NBT wrapper for reading/writing standard Minecraft data components such as
/// `minecraft:container`.
pub struct NbtComponent(pub &'static str);

impl Component for NbtComponent {
    type Value = Tag;

    fn id(&self) -> &str {
        self.0
    }

    fn decode(&self, value: &Tag) -> Option<Tag> {
        Some(value.clone())
    }

    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

/// Look up a `MenuKey` by its canonical registry id (e.g. `"minecraft:crafting"`).
pub fn find_menu_key(host: &dyn Host, id: &str) -> Option<MenuKey> {
    host.menu_keys().into_iter().find(|k| k.id(host) == id)
}

/// Look up an `ItemKey` by its canonical registry id.
pub fn find_item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    Identifier::parse(id).ok().and_then(|parsed| host.item_key(&parsed))
}

/// Whether `stack` currently carries a `minecraft:container` component patch.
pub fn has_container_component(stack: &ItemStack) -> bool {
    stack.get(&NbtComponent("minecraft:container")).is_some()
}

/// Clear `minecraft:container` from `stack`.
pub fn clear_container_component(stack: &mut ItemStack) {
    stack.remove(&NbtComponent("minecraft:container"));
}

/// Read the 9 crafting grid input slots from a stack's `minecraft:container` component.
///
/// Matches Minecraft 1.21+ / 26.4.1 `ItemContainerContents` NBT encoding:
/// a `List` of `{ "slot": Int, "item": ItemStackNbt }`.
pub fn read_container_slots(host: &dyn Host, stack: &ItemStack) -> Vec<Option<ItemStack>> {
    let mut slots = vec![None; CRAFTING_GRID_SLOTS];
    let Some(Tag::List(entries)) = stack.get(&NbtComponent("minecraft:container")) else {
        return slots;
    };
    for entry in entries {
        let Tag::Compound(map) = entry else {
            continue;
        };
        let slot_idx = match map.get(&"slot".into()) {
            Some(Tag::Int(i)) => *i,
            Some(Tag::Short(i)) => i32::from(*i),
            Some(Tag::Byte(i)) => i32::from(*i),
            _ => continue,
        };
        if !(0..CRAFTING_GRID_SLOTS as i32).contains(&slot_idx) {
            continue;
        }
        let Some(Tag::Compound(item_nbt)) = map.get(&"item".into()) else {
            continue;
        };
        if let Some(decoded) = ItemStack::from_nbt(host, item_nbt) {
            slots[slot_idx as usize] = Some(decoded);
        }
    }
    slots
}

/// Write non-empty crafting grid slots into `stack`'s `minecraft:container` component.
///
/// Removes the component if all slots are empty. Returns `true` if at least one item was stored.
pub fn write_container_slots(
    host: &dyn Host,
    stack: &mut ItemStack,
    slots: &[Option<ItemStack>],
) -> bool {
    let mut entries = Vec::new();
    for (idx, maybe_stack) in slots.iter().take(CRAFTING_GRID_SLOTS).enumerate() {
        let Some(item) = maybe_stack else {
            continue;
        };
        let Some(nbt) = item.to_nbt(host) else {
            continue;
        };
        let mut entry = Compound::new();
        entry.insert("slot".into(), Tag::Int(idx as i32));
        entry.insert("item".into(), Tag::Compound(nbt));
        entries.push(Tag::Compound(entry));
    }
    if entries.is_empty() {
        clear_container_component(stack);
        false
    } else {
        let _ = stack.set(&NbtComponent("minecraft:container"), Tag::List(entries));
        true
    }
}

/// Play a station sound at the player's current position.
pub fn play_player_sound(host: &mut dyn ServerHost, player: PlayerRef, sound_id: &str) {
    let level_opt = player.entity().level(&*host);
    let pos_opt = player.entity().position(&*host);
    if let (Some(level), Some(pos)) = (level_opt, pos_opt) {
        let _ = level.play_sound(host, sound_id, pos, SoundSource::Blocks, 1.0, 1.0);
    }
}

/// Return `(slot_index, item_id)` for every slot in the player's inventory (main, hotbar, offhand).
pub fn inventory_slot_ids(host: &dyn Host, player: PlayerRef) -> Vec<(u32, String)> {
    let Some(slots) = player.inventory_slots(host) else {
        return Vec::new();
    };
    slots
        .into_iter()
        .map(|(slot, stack)| (slot, stack.item().id(host)))
        .collect()
}
