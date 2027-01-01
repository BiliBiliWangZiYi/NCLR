//! Special crafting recipe serializer for `integratedterminals:crafting_special_terminal_storage_portable_ender_upgrade`.
//!
//! Matches a shapeless grid containing exactly one non-ender-upgraded
//! `integratedterminals:terminal_storage_portable` and one `minecraft:ender_eye`,
//! outputting a copy of that portable terminal with `integratedterminals:ender_upgraded = 1b`
//! while preserving its linked network `group_id`.

use crate::{game, rules};
use mod_api::*;

/// Wire-encoded marker value for the ender upgrade special recipe.
#[derive(Clone, Debug, PartialEq, Eq, mod_api::Wire)]
pub struct EnderUpgradeRecipe {
    pub enabled: bool,
}

/// Horizon `CraftingRecipeKind` implementing `RecipeTerminalStoragePortableEnderUpgrade`.
pub struct EnderUpgradeKind {
    portable_key: ItemKey,
    ender_eye_key: ItemKey,
}

impl EnderUpgradeKind {
    pub fn new(r: &mut dyn Registrar) -> Self {
        Self::from_keys(
            r.item_key(rules::ITEM_TERMINAL_STORAGE_PORTABLE),
            r.item_key("minecraft:ender_eye"),
        )
    }

    pub(crate) fn from_keys(portable_key: ItemKey, ender_eye_key: ItemKey) -> Self {
        Self {
            portable_key,
            ender_eye_key,
        }
    }

    fn find_pair<'a>(&self, grid: &'a CraftingGrid) -> Option<&'a ItemStack> {
        let mut portable: Option<&ItemStack> = None;
        let mut has_eye = false;
        for stack in grid.cells.iter().flatten() {
            if stack.item() == self.portable_key {
                if portable.is_some() || game::is_ender_upgraded(stack) {
                    return None;
                }
                portable = Some(stack);
            } else if stack.item() == self.ender_eye_key {
                if has_eye {
                    return None;
                }
                has_eye = true;
            } else {
                return None;
            }
        }
        if has_eye { portable } else { None }
    }
}

impl CraftingRecipeKind for EnderUpgradeKind {
    type Value = EnderUpgradeRecipe;

    fn codec(&self) -> Option<CraftingRecipeCodec<Self::Value>> {
        Some(CraftingRecipeCodec::wire())
    }

    fn decode(&self, _json: &str) -> Result<Self::Value, String> {
        Ok(EnderUpgradeRecipe { enabled: true })
    }

    fn write(&self, _value: &Self::Value) -> Result<String, String> {
        Ok(format!(
            "{{\"category\":\"misc\",\"ingredients\":[{{\"item\":\"{}\"}},{{\"item\":\"minecraft:ender_eye\"}}]}}",
            rules::ITEM_TERMINAL_STORAGE_PORTABLE
        ))
    }

    fn matches(&self, value: &Self::Value, grid: CraftingGrid) -> bool {
        value.enabled
            && rules::config::TERMINAL_STORAGE_TAB_ENDER_CHEST_ENABLED
            && self.find_pair(&grid).is_some()
    }

    fn assemble(&self, value: &Self::Value, grid: CraftingGrid) -> Option<ItemStack> {
        if !value.enabled || !rules::config::TERMINAL_STORAGE_TAB_ENDER_CHEST_ENABLED {
            return None;
        }
        let source = self.find_pair(&grid)?;
        let mut out = source.clone();
        let _ = out.set_count(1);
        game::set_ender_upgraded(&mut out, true);
        Some(out)
    }
}
