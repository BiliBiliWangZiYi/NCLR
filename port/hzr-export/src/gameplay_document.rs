//! Re-serialises the exact 27-field gameplay table in the bundle's canonical compact form.
//!
//! `gameplay_final_fields` patches the compact document in place, so its rows carry the right
//! values but the dictionaries keep the values that were replaced and the indices are no longer
//! the bundle's first-appearance order. This module decodes the patched table back into the
//! semantic `[state][field]` matrix and then re-compresses it exactly like
//! `gameplay::compact` does, which produces the canonical dictionaries, `per_block` rows and
//! `per_state` rows of `_shared/gameplay.compact.json`.
//!
//! Nothing here reads `ship.hzr3`.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

#[path = "gameplay_final_fields.rs"]
#[allow(dead_code)]
mod final_fields;

/// The file `ship.hzr3` carries, below the bundle root.
pub const TABLE: &str = final_fields::TABLE;

/// The 27 field names, in the bundle's order.
pub const FIELDS: [&str; 27] = final_fields::FIELDS;

/// What was produced, and what could not be.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Coverage {
    pub produced: Vec<String>,
}

/// Builds the canonical whole document from the jar.
pub fn document(jar_path: &Path) -> Result<Value, String> {
    let patched = final_fields::document(jar_path)?;
    let facts = decode(&patched)?;
    Ok(compact(&facts))
}

/// Writes the canonical document below `root`.
pub fn write(jar_path: &Path, root: &Path) -> Result<Coverage, String> {
    let document = document(jar_path)?;
    let text = serde_json::to_string(&document).map_err(|error| error.to_string())?;
    let path = root.join(TABLE);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Coverage {
        produced: vec![TABLE.to_string()],
    })
}

// ---------------------------------------------------------------------------
// The compact document
// ---------------------------------------------------------------------------

/// The `Facts` shape `gameplay::compact` compresses.
struct Facts<'a> {
    fields: Vec<String>,
    blocks: Vec<String>,
    values: Vec<Vec<&'a Value>>,
    blocks_per_state: Vec<usize>,
}

fn strings(value: &Value, what: &str) -> Result<Vec<String>, String> {
    value
        .as_array()
        .ok_or_else(|| format!("{what} is not an array"))?
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_string)
                .ok_or_else(|| format!("{what} holds a non-string"))
        })
        .collect()
}

/// Turns the compact table back into the semantic `[state][field]` matrix.
fn decode(document: &Value) -> Result<Facts<'_>, String> {
    let fields = strings(&document["fields"], "fields")?;
    let blocks = strings(&document["blocks"], "blocks")?;
    let constant_fields = strings(&document["constant_fields"], "constant_fields")?;
    let varying_fields = strings(&document["varying_fields"], "varying_fields")?;
    let blocks_per_state = document["blocks_per_state"]
        .as_array()
        .ok_or("blocks_per_state is not an array")?
        .iter()
        .map(|value| {
            value
                .as_u64()
                .map(|index| index as usize)
                .ok_or_else(|| "blocks_per_state holds a non-number".to_string())
        })
        .collect::<Result<Vec<usize>, String>>()?;
    let mut constant_slots: BTreeMap<&str, usize> = BTreeMap::new();
    for (slot, field) in constant_fields.iter().enumerate() {
        constant_slots.insert(field.as_str(), slot);
    }
    let mut varying_slots: BTreeMap<&str, usize> = BTreeMap::new();
    for (slot, field) in varying_fields.iter().enumerate() {
        varying_slots.insert(field.as_str(), slot);
    }
    let per_state = document["per_state"]
        .as_array()
        .ok_or("per_state is not an array")?;
    let dictionaries = document["dictionaries"]
        .as_object()
        .ok_or("dictionaries is not an object")?;
    let mut values = Vec::with_capacity(blocks_per_state.len());
    for (state, block_index) in blocks_per_state.iter().enumerate() {
        let mut row = Vec::with_capacity(fields.len());
        for field in &fields {
            let value = if let Some(slot) = constant_slots.get(field.as_str()) {
                let block = blocks
                    .get(*block_index)
                    .ok_or_else(|| format!("state {state} names block {block_index}"))?;
                let row = document["per_block"]
                    .get(block)
                    .and_then(Value::as_array)
                    .ok_or_else(|| format!("per_block has no {block}"))?;
                let index = row
                    .get(*slot)
                    .and_then(Value::as_u64)
                    .ok_or_else(|| format!("{block} slot {slot} is not a number"))?
                    as usize;
                dictionaries
                    .get(field)
                    .and_then(Value::as_array)
                    .and_then(|dictionary| dictionary.get(index))
                    .ok_or_else(|| format!("{field} has no entry {index}"))?
            } else if let Some(slot) = varying_slots.get(field.as_str()) {
                let index = per_state
                    .get(state)
                    .and_then(Value::as_array)
                    .and_then(|row| row.get(*slot))
                    .and_then(Value::as_u64)
                    .ok_or_else(|| format!("state {state} slot {slot} is not a number"))?
                    as usize;
                dictionaries
                    .get(field)
                    .and_then(Value::as_array)
                    .and_then(|dictionary| dictionary.get(index))
                    .ok_or_else(|| format!("{field} has no entry {index}"))?
            } else {
                return Err(format!("{field} is neither constant nor varying"));
            };
            row.push(value);
        }
        values.push(row);
    }
    Ok(Facts {
        fields,
        blocks,
        values,
        blocks_per_state,
    })
}

#[path = "gameplay_compact.rs"]
mod gameplay_compact;

fn compact(facts: &Facts) -> Value {
    gameplay_compact::encode(&facts.fields, &facts.blocks, &facts.values, &facts.blocks_per_state)
}
