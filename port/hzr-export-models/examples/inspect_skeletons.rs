//! Offline inspection of an audited local mod JAR. Writes JSON to stdout.
//! LayerDefinition rows are baked. GeckoLib bones keep their source units,
//! rotations and cube UVs, with child links resolved by name for inspection.
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{Cursor, Read};

fn vector(v: &Value) -> bool {
    v.as_array()
        .is_some_and(|a| a.len() == 3 && a.iter().all(Value::is_number))
}

fn skeleton(geometry: &Value) -> Result<Value, String> {
    let bones = geometry["bones"].as_array().ok_or("missing bones")?;
    if bones.is_empty() || bones.len() > 1024 {
        return Err("invalid bone count".into());
    }
    let mut index = BTreeMap::new();
    let mut parents = Vec::new();
    let mut cubes = 0;
    for (i, bone) in bones.iter().enumerate() {
        let name = bone["name"]
            .as_str()
            .filter(|v| !v.is_empty())
            .ok_or("missing bone name")?;
        if index.insert(name, i).is_some() {
            return Err(format!("duplicate bone {name}"));
        }
        if !vector(&bone["pivot"]) || bone.get("rotation").is_some_and(|v| !vector(v)) {
            return Err(format!("invalid pose on {name}"));
        }
        if let Some(items) = bone.get("cubes") {
            for cube in items.as_array().ok_or("expected cube list")? {
                if !vector(&cube["origin"])
                    || !vector(&cube["size"])
                    || !(cube["uv"].is_object()
                        || cube["uv"]
                            .as_array()
                            .is_some_and(|a| a.len() == 2 && a.iter().all(Value::is_number)))
                {
                    return Err(format!("invalid cube on {name}"));
                }
                cubes += 1;
            }
        }
        parents.push(
            bone.get("parent")
                .map(|v| v.as_str().ok_or("invalid parent"))
                .transpose()?,
        );
    }
    let mut roots = Vec::new();
    let mut children = vec![Vec::new(); bones.len()];
    for (i, parent) in parents.iter().enumerate() {
        if let Some(name) = parent {
            let p = *index
                .get(name)
                .ok_or_else(|| format!("missing parent {name}"))?;
            children[p].push(i);
        } else {
            roots.push(i);
        }
    }
    // A bone has at most one parent. A component unreachable from any root
    // necessarily contains a cycle, including the single-node self-loop.
    let mut order = roots.clone();
    let mut at = 0;
    while at < order.len() {
        order.extend_from_slice(&children[order[at]]);
        at += 1;
    }
    if order.len() != bones.len() {
        return Err("cyclic skeleton".into());
    }
    Ok(json!({"geometry":geometry, "roots":roots, "children":children, "cube_count":cubes}))
}

fn geo_files(data: &[u8]) -> Result<BTreeMap<String, Value>, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(|e| e.to_string())?;
    if zip.len() > 8192 {
        return Err("too many entries".into());
    }
    let mut budget = 16 * 1024 * 1024u64;
    let mut output = BTreeMap::new();
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let path = entry.name().map_err(|e| e.to_string())?.into_owned();
        if !(path.starts_with("assets/") && path.ends_with(".geo.json")) {
            continue;
        }
        let size = entry.size();
        if size > budget.min(2 * 1024 * 1024) {
            return Err(format!("geometry size limit: {path}"));
        }
        let mut bytes = Vec::new();
        entry
            .take(size + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 != size {
            return Err(format!("invalid size: {path}"));
        }
        budget -= size;
        let doc: Value = serde_json::from_slice(&bytes).map_err(|e| format!("{path}: {e}"))?;
        let rows = doc["minecraft:geometry"]
            .as_array()
            .ok_or_else(|| format!("{path}: missing geometry"))?;
        for (n, row) in rows.iter().enumerate() {
            let key = format!("{path}#{n}");
            let value = skeleton(row).map_err(|e| format!("{key}: {e}"))?;
            if output.insert(key.clone(), value).is_some() {
                return Err(format!("duplicate geometry: {key}"));
            }
        }
    }
    Ok(output)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let jar = std::env::args_os()
        .nth(1)
        .ok_or("expected local mod JAR path")?;
    let mut bytes = Vec::new();
    let limit = 32 * 1024 * 1024;
    std::fs::File::open(jar)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err("JAR size limit".into());
    }
    let geo = geo_files(&bytes)?;
    let mut layers = BTreeMap::new();
    let mut errors = BTreeMap::new();
    match hzr_export_models::scan_static_layers(&bytes) {
        Ok(rows) => {
            for (key, row) in rows {
                match row {
                    Ok(model) => {
                        layers.insert(key, model);
                    }
                    Err(e) => {
                        errors.insert(key, e);
                    }
                }
            }
        }
        Err(e) => {
            errors.insert("LayerDefinition".into(), e);
        }
    }
    serde_json::to_writer(
        std::io::stdout().lock(),
        &json!({"layers":layers,"geo":geo,"diagnostics":errors}),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolves_forward_parent_references_and_rejects_invalid_graphs() {
        let mut doc = json!({"bones":[
            {"name":"head","parent":"body","pivot":[0,1,0]},
            {"name":"body","pivot":[0,0,0]}]});
        assert_eq!(skeleton(&doc).unwrap()["children"], json!([[], [0]]));
        doc["bones"][1]["parent"] = json!("head");
        assert!(skeleton(&doc).unwrap_err().contains("cyclic"));
        doc["bones"][1]["parent"] = json!("missing");
        assert!(skeleton(&doc).unwrap_err().contains("missing parent"));
        doc["bones"][1]["name"] = json!("head");
        assert!(skeleton(&doc).unwrap_err().contains("duplicate"));
    }
}
