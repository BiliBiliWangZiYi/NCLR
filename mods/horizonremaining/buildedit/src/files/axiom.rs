//! Takes over the files of an Axiom folder (`config/axiom`): blueprints, hotbars, tool presets.
//! They are only read there; copies go into `config/buildedit`.
use super::int;
use crate::editor::config;
use crate::world::nbt::{Compound, Tag};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(Default, Debug, PartialEq)]
pub struct Taken {
    pub blueprints: usize,
    pub hotbars: usize,
    pub presets: usize,
    /// Files that were there already, with the same name.
    pub known: usize,
    pub failed: Vec<String>,
}
impl Taken {
    pub fn text(&self) -> String {
        let mut t = format!("{} blueprints, {} hotbars, {} presets imported", self.blueprints, self.hotbars, self.presets);
        if self.known > 0 {
            t += &format!(", {} were there already", self.known);
        }
        if !self.failed.is_empty() {
            t += &format!(", {} could not be read: {}", self.failed.len(), self.failed.join(", "));
        }
        t
    }
}

fn files(folder: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()).collect();
    all.sort();
    all
}
fn name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
/// Copies `from` (a folder like `config/axiom`) into `to` (`config/buildedit`).
pub fn import(from: &Path, to: &Path) -> Taken {
    let mut out = Taken::default();
    blueprints(&from.join("blueprints"), &to.join("blueprints"), &mut out);
    for f in files(&from.join("hotbars")).into_iter().filter(|f| f.is_file() && !name(f).starts_with('.')) {
        let read = std::fs::read(&f).map_err(|e| e.to_string()).and_then(|b| hotbars(&b).map(|_| b));
        put(read, &to.join("hotbars").join(name(&f)), &f, &mut out, |t| &mut t.hotbars);
    }
    for folder in files(&from.join("tool_presets")).into_iter().filter(|f| f.is_dir()) {
        for f in files(&folder).into_iter().filter(|f| f.extension().is_some_and(|e| e == "nbt")) {
            let read = std::fs::read(&f).map_err(|e| e.to_string()).and_then(|b| preset(&name(&folder), &b));
            match read {
                Err(e) => out.failed.push(format!("{} ({e})", name(&f))),
                Ok((kind, title, v)) => {
                    // The user's folders may hold one name twice.
                    let folder_name = name(&folder);
                    let title = if folder_name == kind { title } else { format!("{title} ({folder_name})") };
                    let at = to.join("tool_presets").join(kind).join(config::file_name(&title) + ".json");
                    put(serde_json::to_vec_pretty(&v).map_err(|e| e.to_string()), &at, &f, &mut out, |t| &mut t.presets);
                }
            }
        }
    }
    out
}
/// Folders within folders too, and the order file of each.
fn blueprints(from: &Path, to: &Path, out: &mut Taken) {
    for f in files(from) {
        if f.is_dir() {
            blueprints(&f, &to.join(name(&f)), out);
        } else if name(&f) == ".axiom_blueprint_ordering" {
            if let Ok(b) = std::fs::read(&f) {
                let at = to.join(crate::files::pick::ORDER);
                if !at.exists() {
                    let _ = config::write(&at, &b);
                }
            }
        } else if f.extension().is_some_and(|e| e == "bp") {
            let read = std::fs::read(&f).map_err(|e| e.to_string()).and_then(|b| super::blueprint::head(&b).map(|_| ()).map(|()| b));
            put(read, &to.join(name(&f)), &f, out, |t| &mut t.blueprints);
        }
    }
}
fn put(read: Result<Vec<u8>, String>, to: &Path, from: &Path, out: &mut Taken, count: fn(&mut Taken) -> &mut usize) {
    if to.exists() {
        out.known += 1;
        return;
    }
    match read.and_then(|b| config::write(to, &b)) {
        Ok(()) => *count(out) += 1,
        Err(e) => out.failed.push(format!("{} ({e})", name(from))),
    }
}

/// Rows of 9 item slots, as `{id, count, components}`; a file holds a map from slot to item, or a
/// list with a `Slot` in each.
#[derive(Debug, PartialEq)]
pub struct Hotbars {
    pub items: Vec<(usize, Compound)>,
    pub active: usize,
    pub version: i32,
}
pub fn hotbars(bytes: &[u8]) -> Result<Hotbars, String> {
    let c = super::nbt(bytes)?;
    let items = match c.get("Items") {
        Some(Tag::Compound(l)) => l.0.iter().filter_map(|(k, v)| Some((k.parse().ok()?, v.compound()?.clone()))).collect(),
        Some(Tag::List(l)) => l.iter().filter_map(|v| Some((v.compound()?.number("Slot")? as usize, v.compound()?.clone()))).collect(),
        _ => Vec::new(),
    };
    Ok(Hotbars { items, active: int(&c, "ActiveHotbarIndex").max(0) as usize, version: int(&c, "DataVersion") })
}

/// A preset as our tool of the same id keeps it: the tool, the preset's name, its options.
pub fn preset(folder: &str, bytes: &[u8]) -> Result<(String, String, Value), String> {
    let c = super::nbt(bytes)?;
    let s = c.compound("Settings").ok_or("no settings")?;
    let title = c.text("Name").unwrap_or("unnamed").to_owned();
    if let Some(script) = s.text("Script") {
        return Ok(("script_brush".into(), title, json!({ "script": script })));
    }
    let float = |k: &str| s.number(k).unwrap_or(0.0);
    let on = |k: &str| float(k) != 0.0;
    let value = match folder {
        "noise_painter" => {
            // 0 are parts of 100.
            let threshold = float("BlockMode") != 0.0;
            let blocks: Vec<Value> = s.list("BlockThresholds").unwrap_or_default().iter().filter_map(Tag::compound).map(|b| json!({ "block": b.text("Block"), "value": b.number("Percentage") })).collect();
            let seed = s.text("NoiseSeed").map_or(0, crate::noise::seed_of);
            let scale = ["X", "Y", "Z"].map(|a| float(&format!("NoiseScale{a}")));
            let weights = ["W1", "W2", "W3"].map(float);
            json!({
                "shape": s.text("BrushShape"), "radius": float("BrushRadius"), "height": s.number("BrushHeight").unwrap_or(float("BrushRadius")),
                "noise": {
                    "type": float("NoiseType") as u64, "seed": seed, "scale": scale,
                    "octaves": float("Octaves") as u64, "lacunarity": float("Lacunarity"), "gain": float("Gain"), "jitter": float("Jitter"),
                    "weights": weights, "range": float("MetaballRange"),
                },
                "three_dimensional": on("ThreeDimensional"), "mask_surface": on("MaskSurface"),
                "block_mode": if threshold { "Threshold" } else { "Percent" }, "blocks": blocks,
            })
        }
        // Other tools' names are not known: ours that match are taken, in our writing.
        _ => Value::Object(s.0.iter().filter_map(|(k, v)| Some((snake(k), plain(v)?))).collect()),
    };
    Ok((folder.into(), title, value))
}
/// `BrushRadius` as `brush_radius`, and the brush's own fields as ours are called.
fn snake(k: &str) -> String {
    let mut out = String::new();
    for c in k.strip_prefix("Brush").filter(|r| !r.is_empty()).unwrap_or(k).chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    out
}
fn plain(t: &Tag) -> Option<Value> {
    Some(match t {
        Tag::Byte(b @ 0..=1) => json!(*b == 1),
        Tag::Text(s) => json!(s),
        Tag::List(l) => l.iter().filter_map(plain).collect(),
        Tag::Compound(c) => Value::Object(c.0.iter().filter_map(|(k, v)| Some((snake(k), plain(v)?))).collect()),
        t => json!(t.number()?),
    })
}
/// The Axiom folder of this game, if there is one. Others are for the player to name.
pub fn found(game: &Path) -> Option<PathBuf> {
    Some(game.join("config").join("axiom")).filter(|p| p.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_folder_given_by_hand() {
        // AXIOM=folder: everything in a copy of config/axiom is taken over once.
        let Ok(from) = std::env::var("AXIOM") else { return };
        let to = std::env::temp_dir().join(format!("buildedit-import-{}", std::process::id()));
        let t = import(Path::new(&from), &to);
        println!("{}", t.text());
        assert!(t.failed.is_empty() && t.known == 0, "{t:?}");
        assert_eq!(import(Path::new(&from), &to).known, t.blueprints + t.hotbars + t.presets);
        std::fs::remove_dir_all(to).unwrap();
    }
    #[test]
    fn names() {
        assert_eq!([snake("BrushRadius"), snake("MaskSurface"), snake("Brush")], ["radius", "mask_surface", "brush"]);
    }
}
