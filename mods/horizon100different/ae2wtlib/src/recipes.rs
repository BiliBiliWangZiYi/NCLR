//! Custom Horizon crafting recipe serializers for `ae2wtlib:combine` and `ae2wtlib:upgrade`.
//!
//! Zero external JSON dependency: recipe files are flat objects with string fields.

use crate::game::{StateComponent, item_id_of_key, write_state};
use crate::rules::{
    self, ITEM_UNIVERSAL_TERMINAL, TerminalState, TerminalType, WutCombineRule, WutUpgradeRule,
};
use mod_api::*;

/// Minimal flat JSON string field extractor (supports `"key": "value"` and `"key": {"item": "value"}`).
fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let pattern = format!("\"{key}\"");
    let start = json.find(&pattern)? + pattern.len();
    let rest = json[start..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    if let Some(after_quote) = rest.strip_prefix('"') {
        let end = after_quote.find('"')?;
        return Some(after_quote[..end].to_string());
    }
    if rest.starts_with('{') {
        let close = rest.find('}')?;
        return extract_json_string(&rest[..=close], "item");
    }
    None
}

fn read_stack_state(stack: &ItemStack, item_name: &str) -> TerminalState {
    match stack.get(&StateComponent) {
        Some(raw) => TerminalState::decode(&raw, item_name),
        None => TerminalState::new_for_item(item_name),
    }
}

/// Decoded `ae2wtlib:combine` recipe.
#[derive(Clone, Debug, PartialEq, Eq, mod_api::Wire)]
pub struct CombineRecipe {
    pub terminal_a_item: String,
    pub terminal_b_item: String,
    pub terminal_a_name: String,
    pub terminal_b_name: String,
}

impl CombineRecipe {
    fn to_rule(&self) -> Option<WutCombineRule> {
        Some(WutCombineRule {
            terminal_a_item: self.terminal_a_item.clone(),
            terminal_b_item: self.terminal_b_item.clone(),
            terminal_a: TerminalType::from_id(&self.terminal_a_name)?,
            terminal_b: TerminalType::from_id(&self.terminal_b_name)?,
        })
    }
}

/// Horizon `CraftingRecipeKind` for `ae2wtlib:combine`.
pub struct CombineKind {
    wut_key: ItemKey,
    terminal_keys: Vec<(ItemKey, &'static str)>,
}

impl CombineKind {
    pub fn new(r: &mut dyn Registrar, ae2_loaded: bool) -> Self {
        let wut_key = r.item_key(ITEM_UNIVERSAL_TERMINAL);
        let terminal_keys = TerminalType::ALL
            .into_iter()
            .filter(|t| ae2_loaded || t.item_id().starts_with("ae2wtlib:"))
            .map(|t| (r.item_key(t.item_id()), t.item_id()))
            .collect();
        Self {
            wut_key,
            terminal_keys,
        }
    }

    fn key_name(&self, key: ItemKey) -> Option<&'static str> {
        self.terminal_keys
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, name)| *name)
    }
}

impl CraftingRecipeKind for CombineKind {
    type Value = CombineRecipe;

    fn codec(&self) -> Option<CraftingRecipeCodec<Self::Value>> {
        Some(CraftingRecipeCodec::wire())
    }

    fn decode(&self, json: &str) -> Result<Self::Value, String> {
        decode_combine_json(json)
    }

    fn write(&self, value: &Self::Value) -> Result<String, String> {
        Ok(format!(
            "{{\"terminalA\":\"{}\",\"terminalB\":\"{}\",\"terminalAName\":\"{}\",\"terminalBName\":\"{}\"}}",
            value.terminal_a_item,
            value.terminal_b_item,
            value.terminal_a_name,
            value.terminal_b_name
        ))
    }

    fn matches(&self, value: &Self::Value, grid: CraftingGrid) -> bool {
        let Some(rule) = value.to_rule() else {
            return false;
        };
        let mut items = Vec::with_capacity(2);
        for stack in grid.cells.iter().flatten() {
            let Some(name) = self.key_name(stack.item()) else {
                return false;
            };
            items.push(name);
        }
        rule.match_items(&items).is_some()
    }

    fn assemble(&self, value: &Self::Value, grid: CraftingGrid) -> Option<ItemStack> {
        let rule = value.to_rule()?;
        let stacks: Vec<&ItemStack> = grid.cells.iter().flatten().collect();
        let names: Vec<&str> = stacks
            .iter()
            .filter_map(|s| self.key_name(s.item()))
            .collect();
        let (a_idx, b_idx) = rule.match_items(&names)?;

        let state_a = read_stack_state(stacks[a_idx], names[a_idx]);
        let state_b = read_stack_state(stacks[b_idx], names[b_idx]);
        let mut merged = TerminalState::new_for_item(ITEM_UNIVERSAL_TERMINAL);
        merged.current = Some(rule.terminal_a);
        // Zero before merging so two empty terminals do not conjure default energy.
        merged.energy = 0.0;
        merged.max_energy = 0.0;
        merged.merge_terminal(&state_a, rule.terminal_a);
        merged.merge_terminal(&state_b, rule.terminal_b);

        let mut out = ItemStack::new(self.wut_key, 1)?;
        let _ = write_state(&mut out, &merged);
        Some(out)
    }
}

/// Decoded `ae2wtlib:upgrade` recipe.
#[derive(Clone, Debug, PartialEq, Eq, mod_api::Wire)]
pub struct UpgradeRecipe {
    pub terminal_item: String,
    pub terminal_name: String,
}

impl UpgradeRecipe {
    fn to_rule(&self) -> Option<WutUpgradeRule> {
        Some(WutUpgradeRule {
            terminal_item: self.terminal_item.clone(),
            terminal: TerminalType::from_id(&self.terminal_name)?,
        })
    }
}

/// Horizon `CraftingRecipeKind` for `ae2wtlib:upgrade`.
pub struct UpgradeKind {
    wut_key: ItemKey,
    terminal_keys: Vec<(ItemKey, &'static str)>,
}

impl UpgradeKind {
    pub fn new(r: &mut dyn Registrar, ae2_loaded: bool) -> Self {
        let wut_key = r.item_key(ITEM_UNIVERSAL_TERMINAL);
        let terminal_keys = TerminalType::ALL
            .into_iter()
            .filter(|t| ae2_loaded || t.item_id().starts_with("ae2wtlib:"))
            .map(|t| (r.item_key(t.item_id()), t.item_id()))
            .collect();
        Self {
            wut_key,
            terminal_keys,
        }
    }

    fn key_name(&self, key: ItemKey) -> Option<&'static str> {
        if key == self.wut_key {
            return Some(ITEM_UNIVERSAL_TERMINAL);
        }
        self.terminal_keys
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, name)| *name)
    }
}

impl CraftingRecipeKind for UpgradeKind {
    type Value = UpgradeRecipe;

    fn codec(&self) -> Option<CraftingRecipeCodec<Self::Value>> {
        Some(CraftingRecipeCodec::wire())
    }

    fn decode(&self, json: &str) -> Result<Self::Value, String> {
        decode_upgrade_json(json)
    }

    fn write(&self, value: &Self::Value) -> Result<String, String> {
        Ok(format!(
            "{{\"terminal\":\"{}\",\"terminalName\":\"{}\"}}",
            value.terminal_item, value.terminal_name
        ))
    }

    fn matches(&self, value: &Self::Value, grid: CraftingGrid) -> bool {
        let Some(rule) = value.to_rule() else {
            return false;
        };
        let mut entries = Vec::with_capacity(2);
        for stack in grid.cells.iter().flatten() {
            let Some(name) = self.key_name(stack.item()) else {
                return false;
            };
            let set = if name == ITEM_UNIVERSAL_TERMINAL {
                read_stack_state(stack, name).installed
            } else {
                rules::TerminalSet::empty()
            };
            entries.push((name, set));
        }
        rule.match_items(&entries).is_some()
    }

    fn assemble(&self, value: &Self::Value, grid: CraftingGrid) -> Option<ItemStack> {
        let rule = value.to_rule()?;
        let stacks: Vec<&ItemStack> = grid.cells.iter().flatten().collect();
        let entries: Vec<(&str, rules::TerminalSet)> = stacks
            .iter()
            .filter_map(|s| {
                let name = self.key_name(s.item())?;
                let set = if name == ITEM_UNIVERSAL_TERMINAL {
                    read_stack_state(s, name).installed
                } else {
                    rules::TerminalSet::empty()
                };
                Some((name, set))
            })
            .collect();
        let (wut_idx, term_idx) = rule.match_items(&entries)?;

        let mut merged = read_stack_state(stacks[wut_idx], ITEM_UNIVERSAL_TERMINAL);
        let added = read_stack_state(stacks[term_idx], entries[term_idx].0);
        merged.merge_terminal(&added, rule.terminal);

        let mut out = ItemStack::new(self.wut_key, 1)?;
        let _ = write_state(&mut out, &merged);
        Some(out)
    }
}

/// Parse a `ae2wtlib:combine` recipe JSON into a [`CombineRecipe`].
pub fn decode_combine_json(json: &str) -> Result<CombineRecipe, String> {
    let terminal_a_item = extract_json_string(json, "terminalA").ok_or("missing terminalA")?;
    let terminal_b_item = extract_json_string(json, "terminalB").ok_or("missing terminalB")?;
    let terminal_a_name =
        extract_json_string(json, "terminalAName").ok_or("missing terminalAName")?;
    let terminal_b_name =
        extract_json_string(json, "terminalBName").ok_or("missing terminalBName")?;
    if TerminalType::from_id(&terminal_a_name).is_none() {
        return Err(format!("unknown terminalAName: {terminal_a_name}"));
    }
    if TerminalType::from_id(&terminal_b_name).is_none() {
        return Err(format!("unknown terminalBName: {terminal_b_name}"));
    }
    Ok(CombineRecipe {
        terminal_a_item,
        terminal_b_item,
        terminal_a_name,
        terminal_b_name,
    })
}

/// Parse a `ae2wtlib:upgrade` recipe JSON into an [`UpgradeRecipe`].
pub fn decode_upgrade_json(json: &str) -> Result<UpgradeRecipe, String> {
    let terminal_item = extract_json_string(json, "terminal").ok_or("missing terminal")?;
    let terminal_name =
        extract_json_string(json, "terminalName").ok_or("missing terminalName")?;
    if TerminalType::from_id(&terminal_name).is_none() {
        return Err(format!("unknown terminalName: {terminal_name}"));
    }
    Ok(UpgradeRecipe {
        terminal_item,
        terminal_name,
    })
}

/// Helper for tests or diagnostics reusing the shared item lookup table.
#[allow(dead_code)]
pub fn debug_item_id(host: &dyn Host, stack: &ItemStack) -> String {
    item_id_of_key(host, stack.item())
}
