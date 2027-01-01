//! Rows of the context menu's hotbar swapper, a file per world in `config/buildedit/hotbars/`.
use crate::world::nbt::Tag;
use mod_api::{ClientHost, ItemStack};
use std::path::PathBuf;

pub type Row = [Option<ItemStack>; 9];
#[derive(Default)]
pub struct Hotbars {
    pub rows: Vec<Row>,
    /// The row that is the live hotbar.
    pub active: usize,
    world: Option<String>,
}
impl Hotbars {
    fn file(world: &str) -> PathBuf {
        let name: String = world.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' }).collect();
        crate::editor::config::dir().join("hotbars").join(format!("{name}.json"))
    }
    /// Reads the world's rows once; then the live hotbar goes into the active one.
    pub fn load(&mut self, host: &dyn ClientHost, world: &str, folder: &str) {
        if world == SHARED && self.world.is_some() && !Self::file(world).exists() {
            // The set for all worlds begins with the hotbars of this one.
            self.world = Some(world.into());
        }
        if self.world.as_deref() != Some(world) {
            *self = Self { world: Some(world.into()), ..Default::default() };
            let kept: Option<(usize, Vec<Vec<String>>)> = std::fs::read(Self::file(world)).ok().and_then(|b| serde_json::from_slice(&b).map_err(|e| {
                log::warn!("hotbars of {world}: {e}; the file is kept with the ending .bad");
                let _ = std::fs::rename(Self::file(world), Self::file(world).with_extension("json.bad"));
            }).ok());
            if let Some((active, rows)) = kept {
                self.active = active;
                self.rows = rows.iter().map(|r| std::array::from_fn(|i| r.get(i).filter(|t| !t.is_empty()).and_then(|t| host.item_from_json(t).ok().flatten()))).collect();
            } else if let Some((rows, active)) = [world, folder].iter().find_map(|n| imported(host, n)) {
                (self.rows, self.active) = (rows, active);
            }
        }
        let (n, live) = (self.active, live(host));
        *self.row(n) = live;
    }
    /// Another world's rows as new pages after the last one in use; the first of them.
    pub fn take(&mut self, host: &dyn ClientHost, name: &str) -> Option<usize> {
        let (rows, _) = imported(host, name)?;
        let used = self.rows.iter().rposition(|r| r.iter().any(Option::is_some)).map_or(0, |r| r + 1).max(self.active + 1);
        let first = used.div_ceil(9) * 9;
        self.rows.truncate(first);
        self.rows.resize_with(first, Default::default);
        self.rows.extend(rows);
        Some(first)
    }
    pub fn row(&mut self, n: usize) -> &mut Row {
        if self.rows.len() <= n {
            self.rows.resize_with(n + 1, Default::default);
        }
        &mut self.rows[n]
    }
    pub fn save(&self, host: &dyn ClientHost) {
        let Some(world) = &self.world else { return };
        let text = |i: &Option<ItemStack>| i.as_ref().and_then(|i| host.item_to_json(Some(i)).ok()).unwrap_or_default();
        let rows: Vec<Vec<String>> = self.rows.iter().map(|r| r.iter().map(text).collect()).collect();
        let file = Self::file(world);
        let kept = serde_json::to_vec(&(self.active, rows)).map_err(|e| e.to_string()).and_then(|b| crate::editor::config::write(&file, &b));
        if let Err(e) = kept {
            log::warn!("{} was not written: {e}", file.display());
        }
    }
}
pub fn live(host: &dyn ClientHost) -> Row {
    let all = host.local_inventory().unwrap_or_default();
    std::array::from_fn(|i| all.get(i).cloned().flatten().filter(|s| s.count() > 0))
}

/// The name of the set for all worlds; no world's file has it.
pub const SHARED: &str = "-all worlds-";
fn folder() -> PathBuf {
    crate::editor::config::dir().join("hotbars")
}
/// The files the import brought from an Axiom folder have no ending; one is named after its world.
fn imported(host: &dyn ClientHost, world: &str) -> Option<(Vec<Row>, usize)> {
    if world.is_empty() || world.contains(['/', '\\']) {
        return None;
    }
    let bytes = std::fs::read(folder().join(world)).ok()?;
    let read = crate::files::axiom::hotbars(&bytes).map_err(|e| log::warn!("hotbars of {world}: {e}")).ok()?;
    let mut rows: Vec<Row> = Vec::new();
    for (slot, item) in read.items.iter().filter(|i| i.0 < 9000) {
        let text = snbt(&Tag::Compound(item.clone()));
        let Some(stack) = host.item_from_snbt(&text) else {
            log::warn!("hotbars of {world}: slot {slot} has an item this game does not know: {text}");
            continue;
        };
        if rows.len() <= slot / 9 {
            rows.resize_with(slot / 9 + 1, Default::default);
        }
        rows[slot / 9][slot % 9] = Some(stack);
    }
    log::info!("hotbars of {world}: {} items, row {}", read.items.len(), read.active);
    Some((rows, read.active))
}
/// The imported hotbars of other worlds.
pub fn others(world: &str, save: &str) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(folder()).into_iter().flatten().flatten().filter(|f| f.path().is_file()).map(|f| f.file_name().to_string_lossy().into_owned()).filter(|n| !n.ends_with(".json") && !n.starts_with('.') && n != world && n != save).collect();
    all.sort();
    all
}
/// NBT as the game's commands write it.
fn snbt(t: &Tag) -> String {
    let list = |all: Vec<String>, kind: &str| format!("[{kind}{}]", all.join(","));
    match t {
        Tag::Byte(v) => format!("{v}b"),
        Tag::Short(v) => format!("{v}s"),
        Tag::Int(v) => v.to_string(),
        Tag::Long(v) => format!("{v}L"),
        Tag::Float(v) => format!("{v}f"),
        Tag::Double(v) => format!("{v}d"),
        Tag::Text(v) => quoted(v),
        Tag::List(l) => list(l.iter().map(snbt).collect(), ""),
        Tag::Compound(c) => format!("{{{}}}", c.0.iter().map(|(k, v)| format!("{}:{}", quoted(k), snbt(v))).collect::<Vec<_>>().join(",")),
        Tag::Bytes(l) => list(l.iter().map(|v| format!("{v}b")).collect(), "B;"),
        Tag::Ints(l) => list(l.iter().map(i32::to_string).collect(), "I;"),
        Tag::Longs(l) => list(l.iter().map(|v| format!("{v}L")).collect(), "L;"),
    }
}
fn quoted(t: &str) -> String {
    format!("\"{}\"", t.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::nbt::Compound;
    #[test]
    fn an_item_as_the_game_reads_it() {
        let name = Compound(vec![("minecraft:custom_name".into(), Tag::Text("a \"b\"".into())), ("minecraft:damage".into(), Tag::Int(3))]);
        let item = Compound(vec![("id".into(), Tag::Text("minecraft:stone".into())), ("components".into(), Tag::Compound(name))]);
        assert_eq!(snbt(&Tag::Compound(item)), r#"{"id":"minecraft:stone","components":{"minecraft:custom_name":"a \"b\"","minecraft:damage":3}}"#);
    }
}
