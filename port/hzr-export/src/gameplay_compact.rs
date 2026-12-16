//! Canonical compression for the initial and patched gameplay documents.
use serde_json::{Map, Value};
use std::{borrow::Borrow, collections::HashMap};

pub(super) fn encode<T: Borrow<Value>>(
    fields: &[String],
    names: &[String],
    values: &[Vec<T>],
    blocks_per_state: &[usize],
) -> Value {
    let mut first = HashMap::new();
    let mut blocks = Vec::new();
    for (state, &block) in blocks_per_state.iter().enumerate() {
        let name = &names[block];
        first.entry(name).or_insert_with(|| {
            blocks.push(name);
            state
        });
    }
    let mut constant_fields = Vec::new();
    let mut varying_fields = Vec::new();
    let mut per_block = vec![Vec::new(); blocks.len()];
    let mut per_state = vec![Vec::new(); values.len()];
    let mut dictionaries = Map::new();

    // Intern one column at a time. Serialized keys preserve the existing number
    // representation (including negative zero). Never iterate the hash map for output.
    let mut ids = Vec::with_capacity(values.len());
    let mut key = Vec::new();
    for (field, name) in fields.iter().enumerate() {
        ids.clear();
        let mut indices = HashMap::<Vec<u8>, usize>::new();
        let mut dictionary = Vec::new();
        let mut constant = true;
        for (state, row) in values.iter().enumerate() {
            key.clear();
            serde_json::to_writer(&mut key, row[field].borrow()).expect("serializable JSON");
            let id = match indices.get(&key) {
                Some(&id) => id,
                None => {
                    let id = dictionary.len();
                    dictionary.push(serde_json::from_slice::<Value>(&key).unwrap_or(Value::Null));
                    indices.insert(key.clone(), id);
                    id
                }
            };
            ids.push(id);
            constant &= id == ids[first[&names[blocks_per_state[state]]]];
        }
        dictionaries.insert(name.clone(), Value::Array(dictionary));
        if constant {
            constant_fields.push(Value::String(name.clone()));
            for (row, block) in per_block.iter_mut().zip(&blocks) {
                row.push(Value::from(ids[first[block]]));
            }
        } else {
            varying_fields.push(Value::String(name.clone()));
            for (row, &id) in per_state.iter_mut().zip(&ids) {
                row.push(Value::from(id));
            }
        }
    }
    let mut root = Map::new();
    root.insert("fields".into(), Value::from(fields.to_vec()));
    root.insert("constant_fields".into(), Value::Array(constant_fields));
    root.insert("varying_fields".into(), Value::Array(varying_fields));
    root.insert("dictionaries".into(), Value::Object(dictionaries));
    root.insert(
        "blocks".into(),
        Value::Array(blocks.iter().map(|s| Value::String((*s).clone())).collect()),
    );
    root.insert(
        "per_block".into(),
        Value::Object(
            blocks
                .into_iter()
                .cloned()
                .zip(per_block.into_iter().map(Value::Array))
                .collect(),
        ),
    );
    root.insert(
        "blocks_per_state".into(),
        Value::from(blocks_per_state.to_vec()),
    );
    root.insert(
        "per_state".into(),
        Value::Array(per_state.into_iter().map(Value::Array).collect()),
    );
    Value::Object(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dictionary_and_block_order_come_from_first_appearance() {
        let rows = vec![
            vec![json!("c"), json!(-0.0)],
            vec![json!("c"), json!(0.0)],
            vec![json!("d"), json!(0.0)],
        ];
        let result = encode(
            &["kind".into(), "offset".into()],
            &["a".into(), "b".into()],
            &rows,
            &[1, 1, 0],
        );
        assert_eq!(result["blocks"], json!(["b", "a"]));
        assert_eq!(result["constant_fields"], json!(["kind"]));
        assert_eq!(result["dictionaries"]["kind"], json!(["c", "d"]));
        assert_eq!(result["per_state"], json!([[0], [1], [1]]));
        assert_eq!(result["per_block"], json!({"b":[0],"a":[1]}));
    }
}
