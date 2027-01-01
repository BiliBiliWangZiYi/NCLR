// SPDX-License-Identifier: Apache-2.0
//! Optional adapter to Hippeds JEI's public machine-category API.
use crate::rules::{RecipeMode, TIERS, Tier};
use jei_hzn::plugins::{MachineCategory, register_machine};

pub fn register() {
    for category in categories() {
        let _ = register_machine(category);
    }
}

fn categories() -> Vec<MachineCategory> {
    let furnaces = std::iter::once(Tier::Iron)
        .chain(TIERS.into_iter().filter(|tier| *tier != Tier::Iron))
        .map(|tier| tier.block_id().to_owned())
        .collect::<Vec<_>>();
    [
        (
            RecipeMode::Smelting,
            "smelting",
            "Iron Furnaces Smelting",
            None,
        ),
        (
            RecipeMode::Blasting,
            "blasting",
            "Iron Furnaces Blasting",
            Some("ironfurnaces:augment_blasting"),
        ),
        (
            RecipeMode::Smoking,
            "smoking",
            "Iron Furnaces Smoking",
            Some("ironfurnaces:augment_smoking"),
        ),
    ]
    .into_iter()
    .map(|(mode, id, title, catalyst)| {
        let stations = catalyst
            .map(str::to_owned)
            .into_iter()
            .chain(furnaces.iter().cloned())
            .collect();
        MachineCategory {
            id: format!("ironfurnaces:{id}"),
            recipe_type: mode.recipe_type().into(),
            title: title.into(),
            stations,
            transfer_menu: Some("ironfurnaces:machine".into()),
        }
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn all_cooking_categories_register_with_partner_and_expose_every_tier() {
        // Independent expected IDs: an omitted tier or wrong catalyst must
        // fail even if the production tier iterator itself changes.
        let furnaces = [
            "ironfurnaces:iron_furnace",
            "ironfurnaces:copper_furnace",
            "ironfurnaces:silver_furnace",
            "ironfurnaces:gold_furnace",
            "ironfurnaces:diamond_furnace",
            "ironfurnaces:emerald_furnace",
            "ironfurnaces:crystal_furnace",
            "ironfurnaces:obsidian_furnace",
            "ironfurnaces:netherite_furnace",
            "ironfurnaces:million_furnace",
            "ironfurnaces:allthemodium_furnace",
            "ironfurnaces:vibranium_furnace",
            "ironfurnaces:unobtainium_furnace",
        ];
        let expected = [
            ("ironfurnaces:smelting", "minecraft:smelting", None),
            (
                "ironfurnaces:blasting",
                "minecraft:blasting",
                Some("ironfurnaces:augment_blasting"),
            ),
            (
                "ironfurnaces:smoking",
                "minecraft:smoking",
                Some("ironfurnaces:augment_smoking"),
            ),
        ];
        let definitions = categories();
        assert_eq!(definitions.len(), expected.len());
        for (definition, (id, recipe_type, catalyst)) in definitions.iter().zip(expected) {
            assert_eq!(definition.id, id);
            assert_eq!(definition.recipe_type, recipe_type);
            assert_eq!(
                definition.transfer_menu.as_deref(),
                Some("ironfurnaces:machine")
            );
            let stations: Vec<_> = catalyst.into_iter().chain(furnaces).collect();
            let actual: Vec<_> = definition.stations.iter().map(String::as_str).collect();
            assert_eq!(actual, stations, "{id}: station order and icon");
            assert_eq!(actual.iter().collect::<BTreeSet<_>>().len(), actual.len());

            // Exercise the actual pinned partner API, not a mock. Repeated
            // registration must succeed when client setup runs twice.
            assert_eq!(register_machine(definition.clone()), Ok(()));
            assert_eq!(register_machine(definition.clone()), Ok(()));
        }
    }
}
