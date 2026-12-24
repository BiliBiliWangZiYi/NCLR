//! Resolve passive JAR assets before building the render graph. These keys are
//! candidates only: the server's configuration decides which ones are items.
use crate::mod_content::ContentMod;
use horizon_mod_package::content::{Block, Content, Item};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Catalog {
    pub namespaces: BTreeSet<String>,
    pub items: BTreeSet<String>,
    /// Local state IDs in Java enumeration order, one list per block.
    /// Empty when the asset exists but its layout cannot be established.
    pub blocks: BTreeMap<String, Vec<u32>>,
    pub vanilla_states: u32,
    #[serde(default)]
    pub(super) layout: super::layouts::Mapping,
    #[serde(default)]
    pub codecs: BTreeMap<String, String>,
    #[serde(default)]
    pub screens: super::screens::Screens,
    #[serde(default)]
    pub(super) mods: Vec<super::mod_protocol::Metadata>,
}

impl Catalog {
    pub const FILE: &'static str = "nclr-fabric-catalog.json";

    pub(crate) fn has_mods(&self) -> bool {
        !self.mods.is_empty()
    }

    pub(super) fn passive_codecs(mods: &[ContentMod]) -> BTreeMap<String, String> {
        let mut result = BTreeMap::new();
        for m in mods.iter().filter(|m| m.content.jar_profile && m.content.jar_assets_only) {
            let key = format!("assets/{}/nclr/fabric_component_codecs.json", m.id);
            if m.content.files.binary_search(&key).is_ok()
                && let Ok(data) = m.content.file(&key)
                && data.len() <= 512 * 1024
                && let Ok(codecs) = serde_json::from_slice::<BTreeMap<String, String>>(&data)
            {
                for (id, codec) in codecs.into_iter().take(1024) {
                    if id.split_once(':').is_some_and(|(ns, path)| {
                        ns != "minecraft"
                            && m.content.namespaces.iter().any(|s| s == ns)
                            && super::registry::valid_part(path, true)
                    }) {
                        result.insert(id, codec);
                    }
                }
            }
        }
        result
    }

    pub fn new(mods: &[ContentMod], vanilla_states: u32) -> Self {
        let mut c = Self {
            vanilla_states,
            codecs: Self::passive_codecs(mods),
            ..Self::default()
        };
        let mut seen_screens = BTreeSet::new();
        for m in mods.iter().filter(|m| m.content.jar_profile) {
            c.mods.extend(super::mod_protocol::read_import(m));
            if !m.content.jar_assets_only {
                continue;
            }
            if let Some(screens) = super::screens::read(&m.content, &m.id) {
                for (key, screen) in screens {
                    if seen_screens.insert(key.clone()) {
                        c.screens.insert(key, screen);
                    } else {
                        c.screens.remove(&key);
                    }
                }
            }
            c.namespaces.extend(m.content.namespaces.iter().cloned());
            c.items.extend(m.content.items.iter().map(|i| i.id.clone()));
            for b in &m.content.blocks {
                c.blocks.insert(b.id.clone(), Vec::new());
                if b.item {
                    c.items.insert(b.id.clone());
                }
            }
        }
        c
    }
}

fn asset_id(file: &str, folder: &str) -> Option<String> {
    let (namespace, rest) = file.strip_prefix("assets/")?.split_once('/')?;
    let path = rest.strip_prefix(folder)?.strip_suffix(".json")?;
    if matches!(namespace, "minecraft" | "horizon" | "c")
        || !super::registry::valid_part(namespace, false)
        || !super::registry::valid_part(path, true)
    {
        return None;
    }
    Some(format!("{namespace}:{path}"))
}

// Registry sync sends identifiers, not the default components built by
// Item.Properties.humanoidArmor. A slot tag is useful independently of any
// naming convention. A name alone is never enough to equip an item.
const ARMOR: [(&str, &str, &str); 4] = [
    ("minecraft:head_armor", "head", "helmet"),
    ("minecraft:chest_armor", "chest", "chestplate"),
    ("minecraft:leg_armor", "legs", "leggings"),
    ("minecraft:foot_armor", "feet", "boots"),
];

fn armor<'a>(
    id: &'a str,
    tagged: impl Fn(&str) -> bool,
    has_layer: impl Fn(&str, &str) -> bool,
) -> Option<(&'static str, Option<&'a str>)> {
    let mut tags = ARMOR.iter().filter(|(tag, _, _)| tagged(tag));
    let tagged = tags.next();
    if tags.next().is_some() {
        return None; // Conflicting slot declarations.
    }
    let (family, piece) = id.rsplit_once(['_', '/']).unwrap_or((id, ""));
    let &(_, slot, _) = tagged.or_else(|| ARMOR.iter().find(|(_, _, part)| *part == piece))?;
    let kind = if slot == "legs" {
        "humanoid_leggings"
    } else {
        "humanoid"
    };
    let asset = [id, family]
        .into_iter()
        .find(|candidate| has_layer(candidate, kind));
    (tagged.is_some() || asset.is_some()).then_some((slot, asset))
}

/// Resolve nested and data-pack tags after raw IDs have been remapped. Only
/// the session's additional items are eligible. Leave the shared prototypes,
/// attributes, stack patches and server's own durability calculations alone.
pub fn apply_armor_tags<'a>(
    table: &mut crate::items::Items,
    ids: impl Iterator<Item = &'a String>,
    has_layer: impl Fn(&str, &str) -> bool,
) {
    for id in ids {
        let tagged = |key: &str| table.item_tags.get(key).is_some_and(|set| set.contains(id));
        let Some((slot, asset)) = armor(id, tagged, &has_layer) else {
            continue;
        };
        let Some(info) = table.get(id) else { continue };
        if info.equip_slot.as_deref() == Some(slot) && info.equip_asset.as_deref() == asset {
            continue;
        }
        let info = std::sync::Arc::make_mut(&mut table.items)
            .get_mut(id.as_str())
            .unwrap();
        info.equip_slot = Some(slot.into());
        info.equip_asset = asset.map(str::to_owned);
        info.swappable = true;
    }
}

pub(crate) fn prepare_assets(content: &mut Content) -> crate::Result<()> {
    let mut items = BTreeSet::new();
    let mut blocks = Vec::new();
    let mut state_budget = super::states::MAX_STATES_PER_JAR;
    let mut reader = content.reader()?;
    // Older imports retain these files in the archive. Read just the four
    // direct membership lists as hints, without installing a local data pack.
    // Nested tags are expanded authoritatively by the server at login.
    let mut tags = BTreeMap::<_, BTreeSet<String>>::new();
    for (key, _, _) in ARMOR {
        let path = format!(
            "data/minecraft/tags/item/{}.json",
            &key["minecraft:".len()..]
        );
        if let Ok(bytes) = reader.read(&path)
            && bytes.len() <= 512 * 1024
            && let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes)
            && let Some(values) = json["values"].as_array()
        {
            tags.insert(
                key,
                values
                    .iter()
                    .filter_map(|v| v.as_str().or_else(|| v["id"].as_str()))
                    .take(8192)
                    .map(str::to_owned)
                    .collect(),
            );
        }
    }
    let mut equipment = BTreeMap::new();
    for file in &content.files {
        if let Some(id) = asset_id(file, "items/") {
            items.insert(id);
        } else if let Some(id) = asset_id(file, "equipment/") {
            let data = reader.read(file)?;
            if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&data) {
                let layers = ["humanoid", "humanoid_leggings"].map(|kind| {
                    json["layers"][kind]
                        .as_array()
                        .is_some_and(|v| !v.is_empty())
                });
                equipment.insert(id, layers);
            }
        } else if let Some(id) = asset_id(file, "blockstates/") {
            let data = reader.read(file)?;
            if let Some((properties, count)) = super::states::infer(&data) {
                state_budget = state_budget
                    .checked_sub(count)
                    .ok_or("Fabric JAR exceeds the block state limit")?;
                blocks.push((id, properties));
            }
        }
        if items.len() > 8192 || blocks.len() > 1024 {
            return Err("Fabric JAR exceeds the model or block limit".into());
        }
    }
    drop(reader);
    for (id, state_properties) in blocks {
        content.blocks.push(Block {
            item: items.remove(&id),
            id,
            state_properties,
            // One stateless registry row. Geometry, light and visibility are
            // resolved independently in Layouts, never inferred from the model.
            template: "minecraft:stone".into(),
            properties: horizon_mod_package::content::BlockProperties {
                occludes: Some(false),
                ..Default::default()
            },
            ..Default::default()
        });
    }
    for id in items {
        // Preserve the neutral model/name prototype. Copying a whole vanilla
        // armour template would also invent its protection, durability and recipe.
        let mut components = BTreeMap::new();
        if let Some((slot, asset)) = armor(
            &id,
            |tag| tags.get(tag).is_some_and(|ids| ids.contains(&id)),
            |key, kind| {
                equipment
                    .get(key)
                    .is_some_and(|layers| layers[usize::from(kind == "humanoid_leggings")])
            },
        ) {
            let mut equippable = serde_json::json!({"slot": slot});
            if let Some(asset) = asset {
                equippable["asset_id"] = asset.into();
            }
            components.insert("minecraft:equippable".into(), equippable);
        }
        content.items.push(Item {
            id,
            components,
            template: "minecraft:iron_nugget".into(),
            // The sync table carries no default components. A tool may have
            // a limit of one. Never manufacture a full stack from its model.
            max_stack_size: Some(1),
            ..Default::default()
        });
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn armor_requires_a_slot_tag_or_matching_layer_not_a_suffix_alone() {
        let has = |asset: &str, kind: &str| {
            matches!(
                (asset, kind),
                ("metal:opal", "humanoid") | ("metal:visor", "humanoid")
            )
        };
        let none = |_: &str| false;
        assert_eq!(armor("toy:opal_helmet", none, has), None);
        assert_eq!(armor("metal:opal_leggings", none, has), None);
        assert_eq!(
            armor("metal:opal_helmet", none, has),
            Some(("head", Some("metal:opal")))
        );
        assert_eq!(armor("metal:opal_sword", none, has), None);
        let tagged = |tag: &str| tag == "minecraft:head_armor";
        assert_eq!(
            armor("metal:visor", tagged, has),
            Some(("head", Some("metal:visor")))
        );
        assert_eq!(armor("metal:mask", tagged, has), Some(("head", None)));
        assert_eq!(armor("metal:visor", |_| true, has), None);
    }

    #[test]
    fn server_only_tags_are_session_local_and_patches_override_them() {
        use crate::items::{ItemInfo, ItemStack, Items};
        let mut base = Items::for_tests(Default::default());
        let id = "suit:opal_greaves".to_string();
        let vanilla = "minecraft:stick";
        for name in [id.as_str(), vanilla] {
            std::sync::Arc::make_mut(&mut base.items).insert(name.into(), ItemInfo::default());
        }
        let mut table = base.with_tags(
            None,
            Some(
                [(
                    "minecraft:leg_armor".to_owned(),
                    vec![id.clone(), vanilla.into()],
                )]
                .into(),
            ),
            None,
        );
        apply_armor_tags(&mut table, std::iter::once(&id), |asset, kind| {
            asset == "suit:opal" && kind == "humanoid_leggings"
        });
        assert!(base.get(&id).unwrap().equip_slot.is_none());
        assert!(table.get(vanilla).unwrap().equip_slot.is_none());
        let mut stack = ItemStack::new(id.as_str(), 1);
        let eq = crate::item_sync::equippable(&stack, &table).unwrap();
        assert_eq!(eq.slot, "legs");
        assert_eq!(eq.asset_id.as_deref(), Some("suit:opal"));
        assert!(eq.swappable && stack.wire_patch().is_none());
        stack.data_mut().set_other(
            "!minecraft:equippable",
            Some(horizon_core::nbt::Tag::Byte(1)),
        );
        assert!(crate::item_sync::equippable(&stack, &table).is_none());
    }
}
