//! Thin Horizon host glue bridging `rules` with attachments, tags, `mod_slot_*` events, and inventory transactions.

use crate::rules::{self, CuriosSlotReference, SlotMutationError, SLOT_IDENTIFIER, SLOT_SIZE};
use mod_api::*;
use std::sync::{Mutex, MutexGuard};

/// Raw NBT representation of a player's 2 Refined Storage Curios slots (`slot_0`, `slot_1`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedSlots {
    pub raw: [Option<Compound>; SLOT_SIZE],
}

impl SavedSlots {
    pub fn get(&self, index: usize) -> Option<&Compound> {
        self.raw.get(index).and_then(|s| s.as_ref())
    }

    pub fn set(&mut self, index: usize, value: Option<Compound>) -> Result<Option<Compound>, SlotMutationError> {
        if index >= SLOT_SIZE {
            return Err(SlotMutationError::InvalidSlotIndex(index as i32));
        }
        Ok(std::mem::replace(&mut self.raw[index], value))
    }
}

fn encode_slots(value: &SavedSlots) -> Result<Compound, AttachmentError> {
    let mut out = Compound::new();
    for (idx, entry) in value.raw.iter().enumerate() {
        if let Some(tag) = entry {
            out.insert(format!("slot_{idx}").as_str().into(), Tag::Compound(tag.clone()));
        }
    }
    Ok(out)
}

fn decode_slots(saved: &Compound) -> Result<SavedSlots, AttachmentError> {
    let mut raw: [Option<Compound>; SLOT_SIZE] = std::array::from_fn(|_| None);
    for (idx, slot) in raw.iter_mut().enumerate() {
        let key = format!("slot_{idx}");
        if let Some(Tag::Compound(tag)) = saved.get(&key.as_str().into()) {
            *slot = Some(tag.clone());
        }
    }
    Ok(SavedSlots { raw })
}

/// Persistent per-player attachment storing the 2 Refined Storage Curios slots.
/// `copy_on_death: true` preserves equipped wireless/portable grids across death/respawn.
pub static SLOTS: AttachmentType<SavedSlots> = AttachmentType {
    namespace: rules::MOD_ID,
    name: "slots",
    default: SavedSlots::default,
    codec: Some(AttachmentCodec {
        encode: encode_slots,
        decode: decode_slots,
    }),
    copy_on_death: true,
    sync: false,
};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Resolve an item stack's namespaced registry ID.
pub fn item_id(host: &dyn Host, item: ItemKey) -> String {
    item.id(host)
}

/// Returns whether `item` is allowed in the `refinedstorage_curios_integration` Curios slot.
///
/// Checks the merged `curios:refinedstorage_curios_integration` item tag first and returns its
/// exact answer whenever the tag is loaded (so datapack `"replace": true` overrides are honored).
/// Falls back to the canonical 6 upstream item IDs from the jar only when the tag or tag
/// membership query is unavailable (e.g. before tags finish loading or in minimal test hosts).
pub fn is_item_key_eligible(host: &dyn Host, item: ItemKey) -> bool {
    if let Ok(tag_id) = Identifier::parse(rules::ITEM_TAG) {
        let tags = host.tags();
        if tags
            .item_tag_names()
            .is_some_and(|names| names.iter().any(|n| n == &tag_id))
            && let Some(tag_key) = tags.key(&tag_id)
            && let Some(in_tag) = tags.is_in_tag(item, tag_key)
        {
            return in_tag;
        }
    }
    rules::is_eligible_item_id(&item_id(host, item))
}

/// Returns whether `stack` is allowed in the `refinedstorage_curios_integration` Curios slot.
pub fn is_item_eligible(host: &dyn Host, stack: &ItemStack) -> bool {
    is_item_key_eligible(host, stack.item())
}

/// Returns whether `resource` is allowed in the `refinedstorage_curios_integration` Curios slot.
pub fn is_resource_eligible(host: &dyn Host, resource: &ItemResource) -> bool {
    is_item_key_eligible(host, resource.item())
}

/// Read the player's saved slots attachment without inserting a default if absent.
pub fn read_saved_slots(host: &mut dyn ServerHost, player_uuid: u128) -> SavedSlots {
    SLOTS
        .get_existing(host.attachments(), Holder::Player(player_uuid))
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// Read and decode a single slot stack for `player_uuid`.
pub fn read_slot_stack(host: &mut dyn ServerHost, player_uuid: u128, index: usize) -> Option<ItemStack> {
    if index >= SLOT_SIZE {
        return None;
    }
    let saved = read_saved_slots(host, player_uuid);
    let nbt = saved.get(index)?;
    ItemStack::from_nbt(host, nbt)
}

/// Read and decode all 2 slot stacks for `player_uuid`.
pub fn read_all_slots(host: &mut dyn ServerHost, player_uuid: u128) -> [Option<ItemStack>; SLOT_SIZE] {
    let saved = read_saved_slots(host, player_uuid);
    std::array::from_fn(|idx| saved.get(idx).and_then(|tag| ItemStack::from_nbt(host, tag)))
}

/// Persist a single slot entry directly (assumes caller already fired `mod_slot_will_change`).
pub fn write_slot_stack(
    host: &mut dyn ServerHost,
    player_uuid: u128,
    index: usize,
    stack: Option<&ItemStack>,
) -> Result<(), SlotMutationError> {
    if index >= SLOT_SIZE {
        return Err(SlotMutationError::InvalidSlotIndex(index as i32));
    }
    let mut saved = read_saved_slots(host, player_uuid);
    let encoded = match stack {
        Some(s) => {
            let tag = s.to_nbt(host).ok_or_else(|| {
                SlotMutationError::PersistenceFailed(format!(
                    "failed to encode item {} as NBT",
                    item_id(host, s.item())
                ))
            })?;
            Some(tag)
        }
        None => None,
    };
    saved.set(index, encoded)?;
    SLOTS
        .set(host.attachments(), Holder::Player(player_uuid), saved)
        .map_err(|err| SlotMutationError::PersistenceFailed(format!("{err:?}")))?;
    Ok(())
}

/// Fire Horizon's Curios-equivalent `mod_slot_will_change` / write / `mod_slot_changed` sequence.
///
/// If the player is online, listeners are consulted and notified through `ServerHost`.
/// Returns `Err(SlotMutationError::Cancelled)` if any listener cancels the change.
pub fn replace_slot(
    host: &mut dyn ServerHost,
    player_uuid: u128,
    index: usize,
    new_stack: Option<ItemStack>,
    source: &str,
) -> Result<Option<ItemStack>, SlotMutationError> {
    if index >= SLOT_SIZE {
        return Err(SlotMutationError::InvalidSlotIndex(index as i32));
    }
    let old_stack = read_slot_stack(host, player_uuid, index);
    let entity = host.player(player_uuid).map(PlayerRef::entity);

    if let Some(holder) = entity {
        let allowed = host.mod_slot_will_change(
            holder,
            SLOT_IDENTIFIER,
            index,
            false,
            old_stack.clone(),
            new_stack.clone(),
            source,
        );
        if !allowed {
            return Err(SlotMutationError::Cancelled);
        }
    }

    write_slot_stack(host, player_uuid, index, new_stack.as_ref())?;

    if let Some(holder) = entity {
        host.mod_slot_changed(
            holder,
            SLOT_IDENTIFIER,
            index,
            false,
            old_stack.clone(),
            new_stack,
            source,
        );
    }

    Ok(old_stack)
}

/// Equip an eligible stack into empty slot `index`.
pub fn equip_slot(
    host: &mut dyn ServerHost,
    player_uuid: u128,
    index: usize,
    stack: ItemStack,
    source: &str,
) -> Result<(), SlotMutationError> {
    if index >= SLOT_SIZE {
        return Err(SlotMutationError::InvalidSlotIndex(index as i32));
    }
    if stack.count() != 1 {
        return Err(SlotMutationError::InvalidStackCount(stack.count()));
    }
    if !is_item_eligible(host, &stack) {
        return Err(SlotMutationError::ItemNotEligible(item_id(host, stack.item())));
    }
    if read_slot_stack(host, player_uuid, index).is_some() {
        return Err(SlotMutationError::SlotOccupied(index));
    }
    replace_slot(host, player_uuid, index, Some(stack), source)?;
    Ok(())
}

/// Unequip and return the stack from occupied slot `index`.
pub fn unequip_slot(
    host: &mut dyn ServerHost,
    player_uuid: u128,
    index: usize,
    source: &str,
) -> Result<ItemStack, SlotMutationError> {
    if index >= SLOT_SIZE {
        return Err(SlotMutationError::InvalidSlotIndex(index as i32));
    }
    if read_slot_stack(host, player_uuid, index).is_none() {
        return Err(SlotMutationError::SlotEmpty(index));
    }
    let removed = replace_slot(host, player_uuid, index, None, source)?;
    removed.ok_or(SlotMutationError::SlotEmpty(index))
}

/// Live mirror of `CuriosSlotReferenceProvider#find(Player, Set<Item>)` for a player's slots.
#[cfg(test)]
pub fn find_player_references(
    host: &mut dyn ServerHost,
    player_uuid: u128,
    allowed_items: &[&str],
) -> Vec<CuriosSlotReference> {
    let slots = read_all_slots(host, player_uuid);
    let pairs: [Option<(String, u32)>; SLOT_SIZE] =
        std::array::from_fn(|idx| slots[idx].as_ref().map(|s| (item_id(host, s.item()), s.count())));
    rules::find_references(&pairs, SLOT_IDENTIFIER, allowed_items, |(id, _)| id.as_str())
}

/// Lists references for all occupied slots whose items currently pass [`is_item_eligible`],
/// so `/rscurios find` also reflects items added via datapack tag overrides.
pub fn find_eligible_player_references(
    host: &mut dyn ServerHost,
    player_uuid: u128,
) -> Vec<CuriosSlotReference> {
    let slots = read_all_slots(host, player_uuid);
    let mut out = Vec::new();
    for (index, entry) in slots.iter().enumerate() {
        if let Some(stack) = entry
            && is_item_eligible(host, stack)
        {
            out.push(CuriosSlotReference::new(SLOT_IDENTIFIER, index as i32));
        }
    }
    out
}

/// Give `stack` into `player_uuid`'s inventory via `ENTITY_ITEMS`. Returns whatever did not fit.
pub fn give(host: &mut dyn ServerHost, player_uuid: u128, stack: ItemStack) -> Option<ItemStack> {
    let Some(entity) = host.player(player_uuid).map(PlayerRef::entity) else {
        return Some(stack);
    };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else {
        return Some(stack);
    };
    let resource = ItemResource::of(&stack);
    let count = stack.count();
    let went = host
        .transaction(|host, tx| {
            let mut inserted = 0u32;
            let slots = items.size(host);
            for slot in 0..slots {
                if inserted >= count {
                    break;
                }
                inserted += items.insert(host, tx, slot, &resource, count - inserted);
            }
            Ok::<u32, ()>(inserted)
        })
        .unwrap_or(0);
    resource.to_stack(count.saturating_sub(went))
}
