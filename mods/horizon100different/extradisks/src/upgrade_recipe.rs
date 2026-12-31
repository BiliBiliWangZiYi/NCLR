//! The jar's `extradisks:upgrade_recipe` as a crafting kind: a storage
//! container and the next rung's storage part make the upgraded container,
//! with the base's stored resources moved onto the result.
//!
//! Upstream the recipe is `StorageContainerUpgradeRecipe`, a shapeless
//! `minecraft:crafting` recipe with its own serializer: `base_disk` is a list of
//! alternatives (item or tag), `storage_part` one item, `result` the upgraded
//! container. This port registers the same type through the pin's
//! `register_crafting_recipe_serializer`, so the game's own crafting menu runs
//! it; the grid rule and the storage move are [`crate::runtime`]'s.
//!
//! The kind's Wire value is the recipe's canonical JSON text: a plain `String`
//! keeps the mod's public surface free of its own Wire type, and the text is
//! what the game syncs to the client anyway.

use mod_api::serde_json::{Value, json};
use mod_api::{
    Compound, CraftingGrid, CraftingRecipeCodec, CraftingRecipeKind, ItemKey, ItemStack, Registrar,
    Tag,
};

use crate::runtime::{self, Upgrade};
use crate::{disk, fluid_block, fluid_disk, storage_block};

/// The serializer name the jar's recipes declare
/// (`"type": "extradisks:upgrade_recipe"`).
pub const RECIPE_TYPE: &str = "extradisks:upgrade_recipe";

/// The vanilla component a dropped storage block's payload travels in.
const BLOCK_ENTITY_DATA: &str = "minecraft:block_entity_data";

/// Decode the recipe object (its `type` field already removed).
pub fn parse_upgrade(text: &str) -> Result<Upgrade, String> {
    let value: Value = mod_api::serde_json::from_str(text).map_err(|error| error.to_string())?;
    let entries = value
        .get("base_disk")
        .and_then(Value::as_array)
        .ok_or("base_disk must be a list")?;
    let mut base = Vec::new();
    for entry in entries {
        if let Some(item) = entry.get("item").and_then(Value::as_str) {
            base.push(item.to_owned());
        } else if let Some(tag) = entry.get("tag").and_then(Value::as_str) {
            base.push(format!("#{tag}"));
        }
    }
    if base.is_empty() {
        return Err("base_disk names no item or tag".into());
    }
    let part = value
        .get("storage_part")
        .and_then(|part| part.get("item"))
        .and_then(Value::as_str)
        .ok_or("storage_part.item is missing")?;
    let result = value
        .get("result")
        .and_then(|result| result.get("id"))
        .and_then(Value::as_str)
        .ok_or("result.id is missing")?;
    let count = value
        .get("result")
        .and_then(|result| result.get("count"))
        .and_then(Value::as_u64)
        .unwrap_or(1);
    let count = u32::try_from(count).map_err(|_| "result.count is not a u32")?;
    Ok(Upgrade {
        base,
        part: part.to_owned(),
        result: result.to_owned(),
        count,
    })
}

/// Write a decoded recipe back as the canonical JSON the kind carries.
pub fn write_upgrade(upgrade: &Upgrade) -> String {
    let base = upgrade
        .base
        .iter()
        .map(|entry| match entry.strip_prefix('#') {
            Some(tag) => json!({ "tag": tag }),
            None => json!({ "item": entry }),
        })
        .collect::<Vec<_>>();
    json!({
        "base_disk": base,
        "result": { "count": upgrade.count, "id": upgrade.result.as_str() },
        "storage_part": { "item": upgrade.part.as_str() },
    })
    .to_string()
}

/// The registered `extradisks:upgrade_recipe` kind. It holds every item id a
/// carried recipe may name, resolved once at registration, because a crafting
/// callback gets no game host to resolve one with.
pub struct UpgradeKind {
    keys: Vec<(String, ItemKey)>,
}

impl UpgradeKind {
    /// Resolve this port's own item ids. A foreign id (`refinedstorage:`)
    /// cannot exist in this game, so it is never resolved and never matches.
    pub fn resolve(r: &mut dyn Registrar) -> Self {
        let mut keys = Vec::new();
        for rung in runtime::Variant::ALL {
            for id in [rung.block_id(), rung.disk_id(), rung.part_id()] {
                keys.push((id.clone(), r.item_key(&id)));
            }
        }
        for rung in runtime::FluidVariant::ALL {
            for id in [rung.block_id(), rung.disk_id(), rung.part_id()] {
                keys.push((id.clone(), r.item_key(&id)));
            }
        }
        UpgradeKind { keys }
    }

    /// The key an id was resolved to, none for a foreign or unknown id.
    fn key(&self, id: &str) -> Option<ItemKey> {
        self.keys
            .iter()
            .find_map(|(name, key)| (name == id).then_some(*key))
    }

    /// The id a grid item is, none for an item no carried recipe names.
    fn id(&self, key: ItemKey) -> Option<&str> {
        self.keys
            .iter()
            .find_map(|(id, known)| (*known == key).then_some(id.as_str()))
    }

    /// The grid as the pure rule reads it. An item no recipe names is a
    /// non-empty cell that matches nothing (`<other>`).
    fn cells(&self, grid: &CraftingGrid) -> Vec<Option<(String, u32)>> {
        grid.cells
            .iter()
            .map(|cell| {
                cell.as_ref().map(|stack| {
                    let id = self.id(stack.item()).unwrap_or("<other>");
                    (id.to_owned(), stack.count())
                })
            })
            .collect()
    }

    /// The capacity of the container a result id names: its rung's, or the
    /// whole addressable range for an id this port does not know.
    fn capacity(&self, result: &str) -> u64 {
        let item = runtime::Variant::from_block_id(result)
            .or_else(|| runtime::Variant::from_disk_id(result));
        if let Some(rung) = item {
            return runtime::capacity_for(rung);
        }
        let fluid = runtime::FluidVariant::from_block_id(result)
            .or_else(|| runtime::FluidVariant::from_disk_id(result));
        if let Some(rung) = fluid {
            return runtime::fluid_capacity_for(rung);
        }
        u64::MAX
    }
}

/// Rewrite the block entity payload a base carried at the result's capacity.
/// The payload keeps its id (every rung of a kind shares one block entity
/// type) and every key but the storage list, which is the moved storage.
fn move_block_storage(stack: &mut ItemStack, capacity: u64) {
    let Some(Tag::Compound(mut payload)) = stack.components().and_then(|components| {
        Tag::from(components.as_nbt())
            .get(BLOCK_ENTITY_DATA)
            .cloned()
    }) else {
        return;
    };
    let mut moved = false;
    for key in [storage_block::SAVED_KEY, fluid_block::SAVED_KEY] {
        if Tag::from(&payload).get(key).is_none() {
            continue;
        }
        let saved = crate::codec::saved_lines(Tag::from(&payload).get(key));
        let merged = runtime::upgrade_storage(capacity, &saved);
        if merged.is_empty() {
            payload.retain(|field, _| field.to_string_lossy() != key);
        } else {
            payload.insert(key.into(), crate::codec::lines_tag(&merged));
        }
        moved = true;
    }
    if moved {
        let mut patch = Compound::new();
        patch.insert(BLOCK_ENTITY_DATA.into(), Tag::Compound(payload));
        let _ = stack.apply_components(&patch);
    }
}

impl CraftingRecipeKind for UpgradeKind {
    /// The canonical recipe JSON, encoded by the shared Wire codec.
    type Value = String;

    fn codec(&self) -> Option<CraftingRecipeCodec<String>> {
        Some(CraftingRecipeCodec::wire())
    }

    fn decode(&self, text: &str) -> Result<String, String> {
        Ok(write_upgrade(&parse_upgrade(text)?))
    }

    fn write(&self, value: &String) -> Result<String, String> {
        Ok(value.clone())
    }

    fn matches(&self, value: &String, grid: CraftingGrid) -> bool {
        let upgrade = match parse_upgrade(value) {
            Ok(upgrade) => upgrade,
            Err(_) => return false,
        };
        runtime::upgrade_cells(&upgrade, &self.cells(&grid)).is_some()
    }

    fn assemble(&self, value: &String, grid: CraftingGrid) -> Option<ItemStack> {
        let upgrade = parse_upgrade(value).ok()?;
        let cells = self.cells(&grid);
        let (base, _) = runtime::upgrade_cells(&upgrade, &cells)?;
        let source = grid.cells.get(base)?.as_ref()?;
        let result = self.key(&upgrade.result)?;
        let mut out = ItemStack::new(result, upgrade.count)?;
        let capacity = self.capacity(&upgrade.result);
        // The base's stored resources move onto the result, rewritten at its
        // capacity: the block payload, then either disk component.
        out.copy_component_from(source, BLOCK_ENTITY_DATA);
        move_block_storage(&mut out, capacity);
        if let Some(tag) = source.get(&disk::SavedStorage) {
            let saved = crate::codec::saved_lines(Some(&tag));
            disk::write(&mut out, &runtime::Storage::parse(capacity, &saved));
        }
        if let Some(tag) = source.get(&fluid_disk::SavedFluidStorage) {
            let saved = crate::codec::saved_lines(Some(&tag));
            fluid_disk::write(&mut out, &runtime::Storage::parse(capacity, &saved));
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_upgrade_recipe_is_the_jars() {
        let json = r#"{"base_disk":[{"item":"refinedstorage:64k_storage_block"},{"tag":"refinedstorage:disks/items/256k"},{"item":"extradisks:256k_item_storage_block"}],"result":{"count":1,"id":"extradisks:1024k_item_storage_block"},"storage_part":{"item":"extradisks:1024k_item_storage_part"}}"#;
        let upgrade = parse_upgrade(json).expect("the jar's upgrade recipe decodes");
        assert_eq!(upgrade.base.len(), 3);
        assert_eq!(upgrade.base[0], "refinedstorage:64k_storage_block");
        assert_eq!(upgrade.base[1], "#refinedstorage:disks/items/256k");
        assert_eq!(upgrade.base[2], "extradisks:256k_item_storage_block");
        assert_eq!(upgrade.part, "extradisks:1024k_item_storage_part");
        assert_eq!(upgrade.result, "extradisks:1024k_item_storage_block");
        assert_eq!(upgrade.count, 1);
        let written = write_upgrade(&upgrade);
        assert_eq!(
            parse_upgrade(&written).expect("what we write decodes"),
            upgrade
        );
        assert!(parse_upgrade("{}").is_err(), "a recipe with no base");
        assert!(parse_upgrade("not json").is_err());
    }

    /// The fluid upgrades this port carries, as the jar declares them: the
    /// file, the base alternatives that name this port's own containers (in
    /// the jar's order), the storage part it consumes and the container it
    /// makes. The 16384b pair is absent: every base alternative it names is
    /// `refinedstorage:`'s, which this game cannot have.
    const FLUID_UPGRADES: [(&str, &[&str], &str, &str); 8] = [
        (
            "65536b_fluid_storage_block_upgrade.json",
            &["extradisks:16384b_fluid_storage_block"],
            "extradisks:65536b_fluid_storage_part",
            "extradisks:65536b_fluid_storage_block",
        ),
        (
            "262144b_fluid_storage_block_upgrade.json",
            &[
                "extradisks:16384b_fluid_storage_block",
                "extradisks:65536b_fluid_storage_block",
            ],
            "extradisks:262144b_fluid_storage_part",
            "extradisks:262144b_fluid_storage_block",
        ),
        (
            "1048576b_fluid_storage_block_upgrade.json",
            &[
                "extradisks:262144b_fluid_storage_block",
                "extradisks:16384b_fluid_storage_block",
                "extradisks:65536b_fluid_storage_block",
            ],
            "extradisks:1048576b_fluid_storage_part",
            "extradisks:1048576b_fluid_storage_block",
        ),
        (
            "infinite_fluid_storage_block_upgrade.json",
            &[
                "extradisks:262144b_fluid_storage_block",
                "extradisks:1048576b_fluid_storage_block",
                "extradisks:16384b_fluid_storage_block",
                "extradisks:65536b_fluid_storage_block",
            ],
            "extradisks:infinite_fluid_storage_part",
            "extradisks:infinite_fluid_storage_block",
        ),
        (
            "65536b_fluid_storage_disk_upgrade.json",
            &["extradisks:16384b_fluid_storage_disk"],
            "extradisks:65536b_fluid_storage_part",
            "extradisks:65536b_fluid_storage_disk",
        ),
        (
            "262144b_fluid_storage_disk_upgrade.json",
            &[
                "extradisks:65536b_fluid_storage_disk",
                "extradisks:16384b_fluid_storage_disk",
            ],
            "extradisks:262144b_fluid_storage_part",
            "extradisks:262144b_fluid_storage_disk",
        ),
        (
            "1048576b_fluid_storage_disk_upgrade.json",
            &[
                "extradisks:262144b_fluid_storage_disk",
                "extradisks:65536b_fluid_storage_disk",
                "extradisks:16384b_fluid_storage_disk",
            ],
            "extradisks:1048576b_fluid_storage_part",
            "extradisks:1048576b_fluid_storage_disk",
        ),
        (
            "infinite_fluid_storage_disk_upgrade.json",
            &[
                "extradisks:262144b_fluid_storage_disk",
                "extradisks:65536b_fluid_storage_disk",
                "extradisks:1048576b_fluid_storage_disk",
                "extradisks:16384b_fluid_storage_disk",
            ],
            "extradisks:infinite_fluid_storage_part",
            "extradisks:infinite_fluid_storage_disk",
        ),
    ];

    #[test]
    fn the_carried_fluid_upgrades_are_the_jars() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("data/extradisks/recipe/storage_upgrade");
        for (file, bases, part, result) in FLUID_UPGRADES {
            let path = root.join(file);
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            let upgrade = parse_upgrade(&text).unwrap_or_else(|error| panic!("{file}: {error}"));
            assert_eq!(upgrade.part, part, "{file}: the storage part");
            assert_eq!(upgrade.result, result, "{file}: the result");
            assert_eq!(upgrade.count, 1, "{file}: the result count");
            let ours: Vec<&str> = upgrade
                .base
                .iter()
                .map(String::as_str)
                .filter(|entry| entry.starts_with("extradisks:"))
                .collect();
            assert_eq!(ours, bases, "{file}: the base alternatives of ours");
        }
        for file in [
            "16384b_fluid_storage_block_upgrade.json",
            "16384b_fluid_storage_disk_upgrade.json",
        ] {
            assert!(
                !root.join(file).exists(),
                "{file}: every base alternative it names is refinedstorage:'s"
            );
        }
    }
}
