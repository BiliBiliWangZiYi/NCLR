//! Clean-room JSON recipe parser turning foreign mod recipe JSON from Horizon's
//! `Host::recipes_of_type` into `rules::SourceRecipe` entries for all 16 upstream
//! Ars Unification processors.

use crate::rules::{ProcessorKind, RecipeOutput, SourceMetadata, SourceRecipe};
use mod_api::serde_json::Value;

/// Extract concrete item IDs from a NeoForge / vanilla ingredient JSON value,
/// expanding `#tag` / `{"tag": "..."}` entries through `expand_tag` when provided.
fn extract_ingredient_items(
    val: &Value,
    expand_tag: &mut dyn FnMut(&str) -> Vec<String>,
    out: &mut Vec<String>,
) {
    match val {
        Value::String(s) if !s.is_empty() => {
            if let Some(tag) = s.strip_prefix('#') {
                if !tag.is_empty() {
                    out.extend(expand_tag(tag));
                }
            } else {
                out.push(s.clone());
            }
        }
        Value::Object(map) => {
            if let Some(item) = map.get("item").and_then(Value::as_str) {
                if !item.is_empty() {
                    out.push(item.to_owned());
                }
            } else if let Some(tag) = map.get("tag").and_then(Value::as_str) {
                let normalized = tag.strip_prefix('#').unwrap_or(tag);
                if !normalized.is_empty() {
                    out.extend(expand_tag(normalized));
                }
            } else if let Some(inner) = map.get("ingredient") {
                extract_ingredient_items(inner, expand_tag, out);
            } else if let Some(base) = map.get("base_predicate") {
                extract_ingredient_items(base, expand_tag, out);
            } else if let Some(children) = map.get("children").and_then(Value::as_array) {
                for c in children {
                    extract_ingredient_items(c, expand_tag, out);
                }
            } else if let Some(items) = map.get("items").and_then(Value::as_array) {
                for c in items {
                    extract_ingredient_items(c, expand_tag, out);
                }
            }
        }
        Value::Array(arr) => {
            for elem in arr {
                extract_ingredient_items(elem, expand_tag, out);
            }
        }
        _ => {}
    }
}

/// Remove duplicate IDs while preserving first-seen order.
fn dedup_preserve_order(items: &mut Vec<String>) {
    let mut seen = std::collections::BTreeSet::new();
    items.retain(|id| !id.is_empty() && seen.insert(id.clone()));
}

/// Extract an optional ingredient count/amount integer (defaults to 1).
fn extract_input_count(val: &Value) -> i32 {
    if let Some(obj) = val.as_object() {
        for key in ["count", "amount"] {
            if let Some(n) = obj.get(key).and_then(Value::as_i64) {
                return n as i32;
            }
        }
    }
    1
}

/// Parse a single item stack JSON object (`{"id": "...", "count": N}` or `{"item": "...", "count": N}`).
fn parse_stack(val: &Value, default_chance: f32) -> Option<RecipeOutput> {
    match val {
        Value::String(s) if !s.is_empty() => Some(RecipeOutput::chance(s.clone(), 1, default_chance)),
        Value::Object(map) => {
            let chance = map
                .get("chance")
                .or_else(|| map.get("probability"))
                .and_then(Value::as_f64)
                .map(|c| c as f32)
                .unwrap_or(default_chance);

            let (item_id, nested_count) = if let Some(id) = map.get("id").and_then(Value::as_str) {
                (id, None)
            } else if let Some(item) = map.get("item").and_then(Value::as_str) {
                (item, None)
            } else if let Some(sub) = map.get("item").and_then(Value::as_object) {
                let id = sub.get("id").or_else(|| sub.get("item")).and_then(Value::as_str)?;
                let cnt = sub.get("count").or_else(|| sub.get("amount")).and_then(Value::as_i64);
                (id, cnt)
            } else if let Some(sub) = map.get("stack").and_then(Value::as_object) {
                let id = sub.get("id").or_else(|| sub.get("item")).and_then(Value::as_str)?;
                let cnt = sub.get("count").or_else(|| sub.get("amount")).and_then(Value::as_i64);
                (id, cnt)
            } else if let Some(sub) = map.get("result").and_then(Value::as_object) {
                let id = sub.get("id").or_else(|| sub.get("item")).and_then(Value::as_str)?;
                let cnt = sub.get("count").or_else(|| sub.get("amount")).and_then(Value::as_i64);
                (id, cnt)
            } else {
                return None;
            };

            let count = map
                .get("count")
                .or_else(|| map.get("amount"))
                .and_then(Value::as_i64)
                .or(nested_count)
                .unwrap_or(1) as i32;

            let max_range = map
                .get("maxRange")
                .or_else(|| map.get("max_range"))
                .and_then(Value::as_i64)
                .unwrap_or(1) as i32;

            if item_id.is_empty() || count <= 0 || chance <= 0.0 {
                return None;
            }
            Some(RecipeOutput::ranged(item_id, count, chance, max_range))
        }
        _ => None,
    }
}

/// Extract fluid input IDs from a JSON array of fluid ingredient entries.
fn extract_fluid_ids(val: &Value, out: &mut Vec<String>) {
    if let Some(arr) = val.as_array() {
        for entry in arr {
            if let Some(id) = entry
                .get("fluid")
                .or_else(|| entry.get("id"))
                .and_then(Value::as_str)
            {
                if !id.is_empty() {
                    out.push(id.to_owned());
                }
            }
        }
    } else if let Some(id) = val
        .get("fluid")
        .or_else(|| val.get("id"))
        .and_then(Value::as_str)
    {
        if !id.is_empty() {
            out.push(id.to_owned());
        }
    }
}

/// Collect item IDs from an existing `ars_nouveau:crush`, `ars_unification:cut`,
/// or `ars_unification:press` recipe JSON (concrete items only).
#[cfg(test)]
pub fn extract_existing_inputs(json: &Value) -> Vec<String> {
    extract_existing_inputs_with_tags(json, &mut |_| Vec::new())
}

/// Collect item IDs from an existing target recipe JSON, expanding `#tag` entries via `expand_tag`.
pub fn extract_existing_inputs_with_tags(
    json: &Value,
    expand_tag: &mut dyn FnMut(&str) -> Vec<String>,
) -> Vec<String> {
    let mut items = Vec::new();
    if let Some(input) = json.get("input") {
        extract_ingredient_items(input, expand_tag, &mut items);
    }
    dedup_preserve_order(&mut items);
    items
}

/// Parse a raw foreign mod recipe JSON object into a `SourceRecipe` (concrete items only).
#[cfg(test)]
pub fn parse_source_recipe(processor: ProcessorKind, id: &str, json: &Value) -> Option<SourceRecipe> {
    parse_source_recipe_with_tags(processor, id, json, &mut |_| Vec::new())
}

/// Parse a raw foreign mod recipe JSON object into a `SourceRecipe` for `processor`,
/// expanding `#tag` / `{"tag": "..."}` entries through `expand_tag`.
/// Returns `None` if the recipe has no resolved item inputs or no valid item outputs.
pub fn parse_source_recipe_with_tags(
    processor: ProcessorKind,
    id: &str,
    json: &Value,
    expand_tag: &mut dyn FnMut(&str) -> Vec<String>,
) -> Option<SourceRecipe> {
    let obj = json.as_object()?;
    let mut inputs = Vec::new();
    let mut outputs = Vec::new();
    let mut meta = SourceMetadata {
        occultism_min_tier: -1,
        occultism_max_tier: -1,
        input_count: 1,
        ae2_is_inscribe: true,
        ..Default::default()
    };

    match processor {
        ProcessorKind::OccultismCrusher => {
            if let Some(ing) = obj.get("ingredient") {
                extract_ingredient_items(ing, expand_tag, &mut inputs);
                meta.input_count = extract_input_count(ing);
            }
            if let Some(res) = obj.get("result").and_then(|v| parse_stack(v, 1.0)) {
                outputs.push(res);
            }
            meta.occultism_min_tier = obj.get("min_tier").and_then(Value::as_i64).unwrap_or(-1) as i32;
            meta.occultism_max_tier = obj.get("max_tier").and_then(Value::as_i64).unwrap_or(-1) as i32;
            meta.occultism_ignore_multiplier = obj
                .get("ignore_crushing_multiplier")
                .and_then(Value::as_bool)
                .unwrap_or(false);
        }
        ProcessorKind::IntegratedDynamicsSqueezer => {
            if let Some(ing) = obj.get("input_item") {
                extract_ingredient_items(ing, expand_tag, &mut inputs);
                meta.input_count = extract_input_count(ing);
            }
            if let Some(fluid) = obj.get("output_fluid") {
                meta.has_fluid_output = !fluid.is_null() && fluid.as_object().is_some_and(|m| !m.is_empty());
            }
            if let Some(arr) = obj.get("output_items").and_then(Value::as_array) {
                for entry in arr {
                    if let Some(s) = parse_stack(entry, 1.0) {
                        outputs.push(s);
                    }
                }
            }
        }
        ProcessorKind::MekanismCrusher => {
            if let Some(ing) = obj.get("input") {
                extract_ingredient_items(ing, expand_tag, &mut inputs);
                meta.input_count = extract_input_count(ing);
            }
            if let Some(out) = obj.get("output").and_then(|v| parse_stack(v, 1.0)) {
                outputs.push(out);
            }
        }
        ProcessorKind::MekanismSawmill => {
            if let Some(ing) = obj.get("input") {
                extract_ingredient_items(ing, expand_tag, &mut inputs);
                meta.input_count = extract_input_count(ing);
            }
            if let Some(main) = obj.get("main_output").and_then(|v| parse_stack(v, 1.0)) {
                outputs.push(main);
            }
            if let Some(sec_val) = obj.get("secondary_output") {
                let sec_chance = obj
                    .get("secondary_chance")
                    .and_then(Value::as_f64)
                    .unwrap_or(1.0) as f32;
                if let Some(sec) = parse_stack(sec_val, sec_chance) {
                    outputs.push(sec);
                }
            }
        }
        ProcessorKind::FarmersDelightCuttingBoard => {
            // Upstream `FarmersDelightCuttingBoardProcessor.getIngredient` requires `ingredients.size() == 1`.
            if let Some(arr) = obj.get("ingredients").and_then(Value::as_array) {
                if arr.len() != 1 {
                    return None;
                }
                let first = &arr[0];
                extract_ingredient_items(first, expand_tag, &mut inputs);
                meta.input_count = extract_input_count(first);
            } else {
                return None;
            }
            if let Some(arr) = obj.get("result").and_then(Value::as_array) {
                for entry in arr {
                    if let Some(s) = parse_stack(entry, 1.0) {
                        outputs.push(s);
                    }
                }
            }
        }
        ProcessorKind::EnderIoSagMill => {
            if let Some(ing) = obj.get("input") {
                extract_ingredient_items(ing, expand_tag, &mut inputs);
                meta.input_count = extract_input_count(ing);
            }
            if let Some(arr) = obj.get("outputs").and_then(Value::as_array) {
                for entry in arr {
                    if let Some(s) = parse_stack(entry, 1.0) {
                        outputs.push(s);
                    }
                }
            }
        }
        ProcessorKind::ActuallyAdditionsCrusher => {
            if let Some(ing) = obj.get("ingredient") {
                extract_ingredient_items(ing, expand_tag, &mut inputs);
                meta.input_count = extract_input_count(ing);
            }
            if let Some(arr) = obj.get("result").and_then(Value::as_array) {
                for entry in arr {
                    if let Some(s) = parse_stack(entry, 1.0) {
                        outputs.push(s);
                    }
                }
            }
        }
        ProcessorKind::ImmersiveEngineeringCrusher | ProcessorKind::ImmersiveEngineeringSawmill => {
            if let Some(ing) = obj.get("input") {
                extract_ingredient_items(ing, expand_tag, &mut inputs);
                meta.input_count = extract_input_count(ing);
            }
            if let Some(res) = obj.get("result").and_then(|v| parse_stack(v, 1.0)) {
                outputs.push(res);
            }
            if let Some(arr) = obj.get("secondaries").and_then(Value::as_array) {
                for entry in arr {
                    let chance = entry
                        .get("chance")
                        .and_then(Value::as_f64)
                        .unwrap_or(1.0) as f32;
                    let stack_val = entry.get("output").unwrap_or(entry);
                    if let Some(s) = parse_stack(stack_val, chance) {
                        outputs.push(s);
                    }
                }
            }
            if processor == ProcessorKind::ImmersiveEngineeringSawmill {
                // Upstream `ImmersiveEngineeringSawmillProcessor.processCommon` also appends `secondaryStripping`.
                for key in ["strippingSecondaries", "secondaryStripping"] {
                    if let Some(arr) = obj.get(key).and_then(Value::as_array) {
                        for entry in arr {
                            let stack_val = entry.get("output").unwrap_or(entry);
                            if let Some(s) = parse_stack(stack_val, 1.0) {
                                outputs.push(s);
                            }
                        }
                    }
                }
            }
        }
        ProcessorKind::ModernIndustrializationMacerator
        | ProcessorKind::ModernIndustrializationCuttingMachine
        | ProcessorKind::ModernIndustrializationCompressor => {
            if let Some(arr) = obj.get("item_inputs").and_then(Value::as_array) {
                if arr.len() != 1 {
                    return None;
                }
                let first = &arr[0];
                extract_ingredient_items(first, expand_tag, &mut inputs);
                meta.input_count = extract_input_count(first);
            } else {
                return None;
            }
            if let Some(fi) = obj.get("fluid_inputs") {
                extract_fluid_ids(fi, &mut meta.fluid_inputs);
            }
            if let Some(fo) = obj.get("fluid_outputs").and_then(Value::as_array) {
                meta.has_fluid_output = !fo.is_empty();
            }
            if let Some(arr) = obj.get("item_outputs").and_then(Value::as_array) {
                for entry in arr {
                    if let Some(s) = parse_stack(entry, 1.0) {
                        outputs.push(s);
                    }
                }
            }
        }
        ProcessorKind::OritechPulverizer | ProcessorKind::OritechFragmentForge => {
            if let Some(arr) = obj.get("ingredients").and_then(Value::as_array) {
                if arr.len() != 1 {
                    return None;
                }
                extract_ingredient_items(&arr[0], expand_tag, &mut inputs);
                meta.input_count = extract_input_count(&arr[0]);
            } else {
                return None;
            }
            if let Some(fi) = obj.get("fluidInput") {
                extract_fluid_ids(fi, &mut meta.fluid_inputs);
            }
            if let Some(fo) = obj.get("fluidOutput") {
                meta.has_fluid_output = !fo.is_null() && fo.as_object().is_some_and(|m| !m.is_empty());
            }
            if let Some(arr) = obj.get("results").and_then(Value::as_array) {
                for entry in arr {
                    if let Some(s) = parse_stack(entry, 1.0) {
                        outputs.push(s);
                    }
                }
            }
        }
        ProcessorKind::Ae2InscriberCrush | ProcessorKind::Ae2InscriberCircuitPrinting => {
            let mode = obj.get("mode").and_then(Value::as_str).unwrap_or("inscribe");
            meta.ae2_is_inscribe = mode.eq_ignore_ascii_case("inscribe");
            let ings = obj.get("ingredients")?.as_object()?;
            if let Some(middle) = ings.get("middle") {
                extract_ingredient_items(middle, expand_tag, &mut inputs);
            }
            if let Some(top) = ings.get("top") {
                extract_ingredient_items(top, expand_tag, &mut meta.ae2_top_items);
                dedup_preserve_order(&mut meta.ae2_top_items);
            }
            if let Some(bottom) = ings.get("bottom") {
                extract_ingredient_items(bottom, expand_tag, &mut meta.ae2_bottom_items);
                dedup_preserve_order(&mut meta.ae2_bottom_items);
            }
            if let Some(res) = obj.get("result").and_then(|v| parse_stack(v, 1.0)) {
                outputs.push(res);
            }
        }
    }

    dedup_preserve_order(&mut inputs);
    if inputs.is_empty() || outputs.is_empty() {
        return None;
    }

    Some(SourceRecipe {
        processor,
        id: id.to_owned(),
        inputs,
        outputs,
        meta,
    })
}
