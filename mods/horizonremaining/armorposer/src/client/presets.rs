//! `poses/UserPoseHandler`: `config/armorposer/User_poses.json`, written as Gson writes it.

use mod_api::{ClientHost, ConfigPath};

const FILE: &str = "armorposer/User_poses.json";

#[derive(Clone)]
pub struct Pose {
    pub name: String,
    pub data: String,
}

/// `loadUserPoses`; a missing file is made, empty.
pub fn load(host: &dyn ClientHost) -> Vec<Pose> {
    let Ok(path) = ConfigPath::new(FILE) else { return Vec::new() };
    let Ok(bytes) = host.config_files().read(&path) else {
        if matches!(host.config_files().stat(&path), Ok(None)) {
            save(host, &[]);
        }
        return Vec::new();
    };
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        eprintln!("Unable to load file User_poses.json. Please make sure it's a valid json.");
        return Vec::new();
    };
    let text = |v: &serde_json::Value, key: &str| v.get(key).and_then(serde_json::Value::as_str).map(str::to_owned);
    json.get("poses")
        .and_then(serde_json::Value::as_array)
        .map(|poses| {
            poses
                .iter()
                .filter_map(|p| Some(Pose { name: text(p, "name")?, data: text(p, "data")? }))
                .collect()
        })
        .unwrap_or_default()
}

/// `saveUserPoses`.
pub fn save(host: &dyn ClientHost, poses: &[Pose]) {
    let list: Vec<serde_json::Value> =
        poses.iter().map(|p| serde_json::json!({ "name": p.name, "data": p.data })).collect();
    let Ok(text) = serde_json::to_string_pretty(&serde_json::json!({ "poses": list })) else { return };
    // Gson escapes these for HTML; none of them is part of the JSON's own syntax.
    let text = text
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('=', "\\u003d")
        .replace('\'', "\\u0027")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    if let Ok(path) = ConfigPath::new(FILE)
        && let Err(e) = host.config_files().write(&path, text.as_bytes())
    {
        eprintln!("Failed to write user presets {e:?}");
    }
}
