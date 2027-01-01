//! Every action with its keys. Click a binding, then press the new key with its modifiers; Escape
//! takes the binding away.
use crate::editor::form::Hint;
use crate::api::{Cx, Panel};
use crate::editor::{form, theme};
use crate::editor::config;
use crate::editor::keys::{self, Chord, MODIFIERS};
use std::sync::atomic::{AtomicBool, Ordering};

static CATCHING: AtomicBool = AtomicBool::new(false);
/// A binding waits for its key: the editor leaves the keys alone.
#[cfg(test)]
pub fn stop() {
    CATCHING.store(false, std::sync::atomic::Ordering::Relaxed);
}
pub fn catching() -> bool {
    CATCHING.load(Ordering::Acquire)
}

#[derive(Default)]
pub struct Keybinds {
    search: String,
    /// The action that waits for a key.
    wait: Option<String>,
}
impl Keybinds {
    /// The key pressed for it: the first one that is no modifier, or a modifier let go alone.
    fn caught(ui: &egui::Ui) -> Option<Option<Chord>> {
        crate::editor::peek(|i| {
            let chord = |key: &str, m: egui::Modifiers| Some(Some(Chord { ctrl: m.command, shift: m.shift, alt: m.alt, key: key.to_owned() }));
            let with = |key: &str| chord(key, i.modifiers);
            if i.held.contains("escape") || i.now.iter().any(|k| k.0 == "escape") {
                return Some(None);
            }
            if let Some((k, m)) = i.now.iter().find(|(k, _)| !MODIFIERS.contains(&k.as_str()) && !k.starts_with("mouse.")) {
                return chord(k, *m);
            }
            let button = ui.input(|i| i.events.iter().find_map(|e| if let egui::Event::PointerButton { button, pressed: true, .. } = e { Some(*button) } else { None }));
            if let Some(b) = button {
                return with(crate::editor::input::button_name(b));
            }
            // A modifier alone: once it was held for a moment without another key.
            let alone = i.held.iter().find(|k| MODIFIERS.contains(&k.as_str())).cloned();
            let id = egui::Id::unique("buildedit lone modifier");
            let now = ui.input(|i| i.time);
            let since: Option<f64> = ui.data(|d| d.get_temp(id));
            match (alone, since) {
                (Some(k), Some(t)) if now - t > 0.8 => {
                    ui.data_mut(|d| d.remove_temp::<f64>(id));
                    Some(Some(Chord { key: k, ..Default::default() }))
                }
                (Some(_), None) => {
                    ui.data_mut(|d| d.insert_temp(id, now));
                    None
                }
                (None, Some(_)) => {
                    ui.data_mut(|d| d.remove_temp::<f64>(id));
                    None
                }
                _ => None,
            }
        })
    }
    fn row(&mut self, ui: &mut egui::Ui, id: &str, name: &str, default: &str) {
        let bound = keys::chords(id);
        let waits = self.wait.as_deref() == Some(id);
        form::row(ui, name, |ui| {
            let text = match bound.len() {
                _ if waits => "Press a key...".to_owned(),
                0 => "No key".into(),
                _ => bound.iter().map(Chord::show).collect::<Vec<_>>().join(" or "),
            };
            // Doing one thing in two places is fine only for what depends on the tool in hand.
            let also: Vec<String> = bound.iter().flat_map(|c| keys::users(c, id)).filter(|o| !(["use", "look"].contains(&id) && ["use", "look"].contains(&o.as_str()))).collect();
            let text = if also.is_empty() { egui::RichText::new(text) } else { egui::RichText::new(text).color(theme::now().error) };
            let r = ui.add(egui::Button::new(text).selected(waits).min_size(egui::vec2(140.0, 0.0)));
            let r = if also.is_empty() { r } else { r.hint(format!("Also used by: {}", also.iter().map(|id| keys::title(id)).collect::<Vec<_>>().join(", "))) };
            if r.clicked() && !waits {
                self.wait = Some(id.to_owned());
            } else if waits && let Some(c) = Self::caught(ui) {
                self.wait = None;
                config::with(|k| k.keys.insert(id.to_owned(), c.map(|c| c.text()).unwrap_or_default()));
            }
            if config::with(|c| c.keys.contains_key(id)) && form::small(ui, "undo", "Back to the default", &if default.is_empty() { "At first this has no key.".to_owned() } else { format!("At first this is {}.", Chord::parse(default).map_or_else(|| default.to_owned(), |c| c.show())) }).clicked() {
                config::with(|c| c.keys.remove(id));
            }
        });
    }
}
impl Panel for Keybinds {
    fn id(&self) -> &'static str {
        "keybinds"
    }
    fn title(&self) -> &'static str {
        "Mouse and keys"
    }
    fn show(&mut self, ui: &mut egui::Ui, _: &mut Cx<'_>) {
        ui.horizontal(|ui| {
            ui.allocate_ui(egui::vec2((form::room(ui) - 96.0).max(100.0), theme::TALL), |ui| form::search(ui, &mut self.search, "Search a command or a key"));
            if ui.button("Reset all").clicked() {
                config::with(|c| c.keys.clear());
            }
        });
        let find = self.search.to_lowercase();
        let hand = config::with(|c| c.tools_with);
        let own = keys::ACTIONS.iter().map(|a| (a.group.to_owned(), a.id.to_owned(), a.name.to_owned(), keys::first(a, hand).to_owned()));
        let all: Vec<_> = own.chain(keys::dynamic().into_iter().map(|d| (d.group, d.id, d.name, d.default))).filter(|a| a.2.to_lowercase().contains(&find)).collect();
        for group in all.chunk_by(|a, b| a.0 == b.0) {
            form::group(ui, &group[0].0, true, |ui| group.iter().for_each(|(_, id, name, default)| self.row(ui, id, name, default)));
        }
        CATCHING.store(self.wait.is_some(), Ordering::Release);
    }
}
