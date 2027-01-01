//! Named settings of a tool, an operation or the masks: a file each in
//! `config/buildedit/tool_presets/<kind>/`.
use super::{config, form, theme, widgets};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;

static LISTS: Mutex<Option<HashMap<String, Vec<String>>>> = Mutex::new(None);

fn folder(kind: &str) -> std::path::PathBuf {
    config::dir().join("tool_presets").join(kind)
}
/// The names kept for `kind`, sorted.
pub fn names(kind: &str) -> Vec<String> {
    let mut l = LISTS.lock().unwrap_or_else(|e| e.into_inner());
    l.get_or_insert_default().entry(kind.to_owned()).or_insert_with(|| {
        let files = std::fs::read_dir(folder(kind)).into_iter().flatten().flatten();
        let mut n: Vec<String> = files.filter_map(|f| f.file_name().to_string_lossy().strip_suffix(".json").map(str::to_owned)).collect();
        n.sort_by_key(|n| n.to_lowercase());
        n
    }).clone()
}
fn forget(kind: &str) {
    if let Some(l) = LISTS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        l.remove(kind);
    }
}
/// Files came from elsewhere: all lists are read anew.
pub fn refresh() {
    *LISTS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}
pub fn save(kind: &str, name: &str, settings: &Value) -> Result<(), String> {
    let r = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string()).and_then(|b| config::write(&folder(kind).join(config::file_name(name) + ".json"), &b));
    forget(kind);
    r
}
pub fn load(kind: &str, name: &str) -> Result<Value, String> {
    let b = std::fs::read(folder(kind).join(config::file_name(name) + ".json")).map_err(|e| e.to_string())?;
    serde_json::from_slice(&b).map_err(|e| e.to_string())
}
/// The preset row: a drop-down to search, "+" to name and keep `now`, "-" to remove the chosen
/// one. The settings to take, once one is chosen.
pub fn row(ui: &mut egui::Ui, kind: &str, now: &Value) -> Option<Value> {
    row_with(ui, kind, now, None)
}
/// [`row`] with a button that takes the settings as they are at `first`.
pub fn row_with(ui: &mut egui::Ui, kind: &str, now: &Value, first: Option<&Value>) -> Option<Value> {
    let id = egui::Id::unique(("buildedit preset", kind));
    let mut shown: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let mut naming: Option<String> = ui.data(|d| d.get_temp(id.with("name")));
    let mut out = None;
    ui.horizontal(|ui| {
        let all = names(kind);
        let text = if shown.is_empty() { "Presets" } else { &shown };
        let own = all.contains(&shown);
        let wide = form::room(ui) - (theme::TALL + 6.0) * (1.0 + f32::from(u8::from(own)) + f32::from(u8::from(first.is_some())));
        let wide = wide.max(24.0);
        if let Some(i) = ui.allocate_ui(egui::vec2(wide, theme::TALL), |ui| widgets::search(ui, id, text, &all)).inner {
            match load(kind, &all[i]) {
                Ok(v) => out = Some(v),
                Err(e) => super::say(format!("Preset {}: {e}", all[i])),
            }
            shown = all[i].clone();
        }
        if form::icon_button(ui, "add", "Save as a preset", "", "Keeps the settings as they are now under a name, to take them again later.", false, theme::TALL).clicked() {
            naming = if naming.is_some() { None } else { Some(shown.clone()) };
            // What is typed next goes into the name.
            ui.data_mut(|d| d.insert_temp(id.with("new"), true));
        }
        if let Some(f) = first {
            // It keeps its place, so that nothing moves with the first change.
            let r = ui.add_enabled_ui(f != now, |ui| form::icon_button(ui, "reset", "Reset all", "", "Sets every option of this tool back to what it was at first.", false, theme::TALL)).inner;
            if r.clicked() {
                out = Some(f.clone());
                shown.clear();
            }
        }
        if own && form::icon_button(ui, "delete", "Delete preset", "", "Removes the chosen preset. The settings in use stay as they are.", false, theme::TALL).clicked() {
            if let Err(e) = std::fs::remove_file(folder(kind).join(config::file_name(&shown) + ".json")) {
                super::say(format!("Preset {shown}: {e}"));
            }
            forget(kind);
            shown.clear();
        }
    });
    if let Some(name) = &mut naming {
        let done = ui.horizontal(|ui| {
            let r = { let wide = (form::room(ui) - 62.0).max(24.0); form::line(ui, "preset name", egui::TextEdit::singleline(name).hint_text("Name"), wide) };
            if ui.data_mut(|d| d.remove_temp::<bool>(id.with("new"))).is_some() {
                r.request_focus();
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            (ui.add_enabled(!name.trim().is_empty(), egui::Button::new("Save")).clicked() || enter) && !name.trim().is_empty()
        }).inner;
        if done {
            match save(kind, name, now) {
                Ok(()) => shown = config::file_name(name),
                Err(e) => super::say(format!("Preset {name}: {e}")),
            }
            naming = None;
        }
    }
    ui.data_mut(|d| {
        d.insert_temp(id, shown);
        match naming {
            Some(n) => _ = d.insert_temp(id.with("name"), n),
            None => _ = d.remove_temp::<String>(id.with("name")),
        }
    });
    out
}
