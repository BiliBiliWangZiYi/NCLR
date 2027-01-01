//! Thin helpers bridging pure rules and Horizon host traits.

use crate::rules::{
    ChemicalStorage, ChemicalStorageVariant, STORAGE_COMPONENT_ID, STORAGE_DATA_KEY,
    STORAGE_VARIANT_KEY,
};
use mod_api::*;

/// A mod-owned data component read/written whole as NBT.
pub struct Nbt(pub &'static str);

impl Component for Nbt {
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

/// Returns a stack's canonical namespaced item ID.
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Looks up an `ItemKey` by namespaced ID string.
pub fn find_item(host: &dyn Host, id: &str) -> Option<ItemKey> {
    let ident = Identifier::parse(id).ok()?;
    host.item_key(&ident)
}

/// Looks up the `LivingRef` for a player UUID.
pub fn living(host: &dyn ServerHost, player: u128) -> Option<LivingRef> {
    let entity = host.player(player)?.entity();
    host.living(entity)
}

/// Sends a plain chat message to a player if online.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Encodes a `ChemicalStorage` into an NBT `Compound` (`variant`, `chemicals`).
pub fn storage_compound(storage: &ChemicalStorage) -> Compound {
    let mut c = Compound::new();
    c.insert(
        STORAGE_VARIANT_KEY.into(),
        Tag::String(storage.variant().name().into()),
    );
    c.insert(
        STORAGE_DATA_KEY.into(),
        Tag::String(storage.encode_contents().as_str().into()),
    );
    c
}

/// Decodes a `ChemicalStorage` from an NBT `Compound`, defaulting to empty `fallback_variant`.
pub fn decode_storage_compound(
    c: &Compound,
    fallback_variant: ChemicalStorageVariant,
) -> ChemicalStorage {
    let variant = match c.get(&STORAGE_VARIANT_KEY.into()) {
        Some(Tag::String(s)) => {
            ChemicalStorageVariant::parse(&s.to_string_lossy()).unwrap_or(fallback_variant)
        }
        _ => fallback_variant,
    };
    let encoded = match c.get(&STORAGE_DATA_KEY.into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    };
    ChemicalStorage::decode_contents(variant, &encoded)
}

/// Reads a `ChemicalStorage` from an `ItemStack`'s custom component, defaulting to empty.
pub fn read_storage(stack: &ItemStack, fallback_variant: ChemicalStorageVariant) -> ChemicalStorage {
    let Some(Tag::Compound(c)) = stack.get(&Nbt(STORAGE_COMPONENT_ID)) else {
        return ChemicalStorage::new(fallback_variant);
    };
    decode_storage_compound(&c, fallback_variant)
}

/// Writes a `ChemicalStorage` into an `ItemStack`'s custom component.
pub fn write_storage(stack: &mut ItemStack, storage: &ChemicalStorage) {
    let _ = stack.set(&Nbt(STORAGE_COMPONENT_ID), Tag::Compound(storage_compound(storage)));
}

/// Reads a `ChemicalStorage` from a placed block entity's saved NBT.
pub fn read_be_storage(
    host: &dyn Host,
    be: BlockEntityRef,
    fallback_variant: ChemicalStorageVariant,
) -> ChemicalStorage {
    let Some(nbt) = be.data(host) else {
        return ChemicalStorage::new(fallback_variant);
    };
    read_storage_from_be_nbt(&nbt, fallback_variant)
}

/// Reads a `ChemicalStorage` from a raw block entity NBT compound.
pub fn read_storage_from_be_nbt(
    nbt: &Compound,
    fallback_variant: ChemicalStorageVariant,
) -> ChemicalStorage {
    if let Some(Tag::Compound(nested)) = nbt.get(&STORAGE_COMPONENT_ID.into()) {
        return decode_storage_compound(nested, fallback_variant);
    }
    decode_storage_compound(nbt, fallback_variant)
}

/// Writes a `ChemicalStorage` into a placed block entity using `replace_data` so clearing
/// genuinely removes stale chemical entries (unlike `merge_data`).
pub fn write_be_storage(
    host: &mut dyn ServerHost,
    be: BlockEntityRef,
    storage: &ChemicalStorage,
) -> bool {
    let payload = storage_compound(storage);
    be.replace_data(host, payload).unwrap_or(false)
}

/// Resolves the `ChemicalStorageVariant` of the block standing at `pos` in `level`.
pub fn block_variant_at(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<ChemicalStorageVariant> {
    let block = level.block(host, pos)?;
    let id = block.id(host);
    ChemicalStorageVariant::from_block_id(&id)
}

/// Gives a stack to a player through the `ENTITY_ITEMS` capability in a transaction.
pub fn give_item_by_id(host: &mut dyn ServerHost, player: u128, id: &str, count: u32) -> bool {
    let Some(key) = find_item(host, id) else {
        return false;
    };
    let Some(stack) = ItemStack::new(key, count) else {
        return false;
    };
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return false;
    };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else {
        return false;
    };
    let resource = ItemResource::of(&stack);
    let inserted = host
        .transaction(|host, tx| Ok::<u32, ()>(items.insert_any(host, tx, &resource, count)))
        .unwrap_or(0);
    inserted > 0
}
