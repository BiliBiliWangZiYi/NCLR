//! Thin helpers bridging pure rules and Horizon 26.4.1 host traits.

use crate::rules::{BackpackMeta, META_KEY};
use mod_api::*;

/// NBT-passthrough data component adapter.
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

/// Resolve an item's registered ID string from an `ItemKey`.
pub fn item_id(host: &dyn Host, key: ItemKey) -> String {
    key.id(host)
}

/// Resolve a stack's item ID string.
pub fn stack_id(host: &dyn Host, stack: &ItemStack) -> String {
    item_id(host, stack.item())
}

/// Construct a plain `ItemStack` of `count` items by namespaced ID.
pub fn make_stack(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    let ident = Identifier::parse(id).ok()?;
    let key = host.item_key(&ident)?;
    ItemStack::new(key, count)
}

/// Read a compound component from `stack`.
pub fn get_compound(stack: &ItemStack, component_id: &'static str) -> Option<Compound> {
    match stack.get(&NbtComponent(component_id))? {
        Tag::Compound(c) => Some(c),
        _ => None,
    }
}

/// Write a compound component onto `stack`.
pub fn set_compound(stack: &mut ItemStack, component_id: &'static str, value: Compound) {
    let _ = stack.set(&NbtComponent(component_id), Tag::Compound(value));
}

/// Read `BackpackMeta` from `stack`'s `minecraft:custom_data.sbp_meta`.
pub fn read_meta(stack: &ItemStack) -> BackpackMeta {
    let Some(custom) = get_compound(stack, "minecraft:custom_data") else {
        return BackpackMeta::default();
    };
    let Some(Tag::String(raw)) = custom.get(&META_KEY.into()) else {
        return BackpackMeta::default();
    };
    BackpackMeta::decode(&raw.to_string_lossy())
}

/// Write `BackpackMeta` into `stack`'s `minecraft:custom_data.sbp_meta`.
pub fn write_meta(stack: &mut ItemStack, meta: &BackpackMeta) {
    let mut custom = get_compound(stack, "minecraft:custom_data").unwrap_or_default();
    let encoded = meta.encode();
    custom.insert(META_KEY.into(), Tag::String(encoded.as_str().into()));
    set_compound(stack, "minecraft:custom_data", custom);
}

/// Read `BackpackMeta` from a block entity's saved NBT compound (`sbp_meta` string).
pub fn read_be_meta(nbt: &Compound) -> Option<BackpackMeta> {
    let Tag::String(raw) = nbt.get(&META_KEY.into())? else {
        return None;
    };
    Some(BackpackMeta::decode(&raw.to_string_lossy()))
}

/// Build a small NBT patch compound carrying `sbp_meta` for `BlockEntityRef::merge_data`.
pub fn make_be_meta_patch(meta: &BackpackMeta) -> Compound {
    let mut c = Compound::new();
    let encoded = meta.encode();
    c.insert(META_KEY.into(), Tag::String(encoded.as_str().into()));
    c
}

/// Whether `entity` is a ground item marked never-pickup (`PickupDelay >= 32767`).
pub fn is_never_pickup_entity(host: &mut dyn ServerHost, entity: EntityRef) -> bool {
    let Some(nbt) = entity.nbt(host) else {
        return false;
    };
    match nbt.get(&"PickupDelay".into()) {
        Some(Tag::Short(d)) => *d >= 32767,
        Some(Tag::Int(d)) => *d >= 32767,
        _ => false,
    }
}

/// Insert `count` of `resource` into the backpack item container at `place` inside a transaction.
/// Returns the exact number of items actually inserted.
pub fn insert_into_backpack_place(
    host: &mut dyn ServerHost,
    place: &ItemPlace,
    resource: &ItemResource,
    count: u32,
) -> u32 {
    if count == 0 {
        return 0;
    }
    let Some(cap) = place.capability(host, &ITEM_ITEMS) else {
        return 0;
    };
    host.transaction(|host, tx| Ok::<u32, ()>(insert_any(&*cap, host, tx, resource, count)))
        .unwrap_or(0)
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Insert `count` of `resource` into the first slots that accept it inside a `ResourceHandler`.
pub fn insert_any(
    handler: &dyn ResourceHandler<ItemResource>,
    host: &mut dyn ServerHost,
    tx: &Transaction,
    resource: &ItemResource,
    mut count: u32,
) -> u32 {
    let mut inserted = 0u32;
    let size = handler.size(host);
    for slot in 0..size {
        if count == 0 {
            break;
        }
        let put = handler.insert(host, tx, slot, resource, count);
        inserted += put;
        count -= put;
    }
    inserted
}

/// Give `stack` to `player`'s inventory. Returns leftover items that didn't fit.
pub fn give_stack(host: &mut dyn ServerHost, player: u128, stack: ItemStack) -> Option<ItemStack> {
    let p = host.player(player)?;
    let inv = p.entity().capability(host, &ENTITY_ITEMS, ())?;
    let resource = ItemResource::of(&stack);
    let count = stack.count();
    let inserted = host
        .transaction(|host, tx| Ok::<u32, ()>(insert_any(&*inv, host, tx, &resource, count)))
        .unwrap_or(0);
    resource.to_stack(count.saturating_sub(inserted))
}

/// Replace the stack stored at an `ItemPlace` by extracting what's there and inserting `new_stack`.
pub fn replace_place_stack(
    host: &mut dyn ServerHost,
    place: ItemPlace,
    old_stack: &ItemStack,
    new_stack: Option<ItemStack>,
) -> bool {
    let old_res = ItemResource::of(old_stack);
    let old_count = old_stack.count();
    host.transaction(|host, tx| {
        let _ = place.extract(host, tx, &old_res, old_count);
        if let Some(ref next) = new_stack {
            let next_res = ItemResource::of(next);
            let want = next.count();
            let put = place.insert(host, tx, &next_res, want);
            if put == want {
                Ok(())
            } else {
                Err(())
            }
        } else {
            Ok(())
        }
    })
    .is_ok()
}

/// Read the `ItemStack` currently in `player`'s `hand` (main or off).
pub fn hand_stack(host: &dyn Host, pref: PlayerRef, hand: Hand) -> Option<ItemStack> {
    let target_slot: u32 = match hand {
        Hand::Main => pref.selected_slot(host)? as u32,
        Hand::Off => 40,
    };
    pref.inventory_slots(host)?
        .into_iter()
        .find(|(slot, _)| *slot == target_slot)
        .map(|(_, stack)| stack)
}

/// Convert a player `Inventory.tick` slot number (0..35, 100..103 armor, -106 offhand) to `ItemPlace`.
pub fn player_place(player: u128, slot: i32) -> Option<ItemPlace> {
    if (0..36).contains(&slot) || (100..=103).contains(&slot) || slot == -106 {
        Some(ItemPlace::PlayerSlot { player, slot })
    } else {
        None
    }
}

/// Convert a `Hand` to its corresponding `ItemPlace::PlayerSlot` slot number.
pub fn hand_place(host: &dyn Host, pref: PlayerRef, hand: Hand) -> ItemPlace {
    let slot = match hand {
        Hand::Main => pref.selected_slot(host).unwrap_or(0) as i32,
        Hand::Off => -106,
    };
    ItemPlace::PlayerSlot {
        player: pref.uuid(),
        slot,
    }
}

/// Read all slots from a backpack's `ITEM_ITEMS` capability at `place`.
pub fn read_item_container_slots(
    host: &mut dyn ServerHost,
    place: ItemPlace,
    expected_slots: usize,
) -> Vec<Option<ItemStack>> {
    let Some(cap) = place.capability(host, &ITEM_ITEMS) else {
        return vec![None; expected_slots];
    };
    let size = cap.size(host).max(expected_slots);
    let mut out = Vec::with_capacity(size);
    for slot in 0..expected_slots {
        let amt = cap.amount(host, slot);
        let stack = if amt > 0 {
            cap.resource(host, slot).and_then(|r| r.to_stack(amt))
        } else {
            None
        };
        out.push(stack);
    }
    out
}

/// Set a block state by id at `pos`.
#[allow(dead_code)]
pub fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = host.block_state_id(name) else {
        return false;
    };
    level
        .set_block(
            host,
            pos,
            state,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        )
        .unwrap_or(false)
}
