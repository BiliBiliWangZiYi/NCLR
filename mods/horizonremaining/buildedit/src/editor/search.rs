//! One field for everything: tools, operations, windows, actions and blueprints by a few letters
//! of their name. What was used last stands on top.
use crate::editor::form::Hint;
use super::{Wish, config, form, icons, keys, theme, wish};
use crate::api::{Operation, Panel, Tool};
use crate::world::states::States;
use crate::tools::custom::lasting;
use egui::{Align, Color32, Key, Layout, Modifiers, Sense, vec2};
use std::path::PathBuf;
use std::sync::Mutex;

/// Shown at once; more letters find the rest.
const ROWS: usize = 12;
const KEPT: usize = 12;
const WIDTH: f32 = 420.0;

struct Item {
    /// What it does: an action, `tool.<id>`, `panel.<id>`, `setting.<tool>.<name>` or `blueprint.<path>`.
    id: String,
    name: String,
    /// Its kind, or for a setting the tool it belongs to.
    what: &'static str,
    hint: String,
}
#[derive(Default)]
struct Search {
    text: String,
    items: Vec<Item>,
    at: usize,
}
static OPEN: Mutex<Option<Search>> = Mutex::new(None);

fn all(tools: &[Box<dyn Tool>], ops: &[Box<dyn Operation>], panels: &[Box<dyn Panel>], states: &States) -> Vec<Item> {
    let item = |id: String, name: &str, what, hint: &str| Item { id, name: name.to_owned(), what, hint: hint.to_owned() };
    let folder = crate::panels::blueprints::folder();
    let blueprint = |p: PathBuf| {
        let shown = p.strip_prefix(&folder).unwrap_or(&p).with_extension("").to_string_lossy().into_owned();
        item(format!("blueprint.{}", p.display()), &shown, "Blueprint", "Load and place it")
    };
    tools
        .iter()
        .map(|t| item(format!("tool.{}", t.id()), t.name(), "Tool", t.describe().what))
        .chain(ops.iter().map(|o| item(format!("operation.{}", o.id()), o.name(), "Operation", o.describe())))
        .chain(panels.iter().filter(|p| !p.floats()).map(|p| item(format!("panel.{}", p.id()), p.title(), "Window", "")))
        .chain(keys::ACTIONS.iter().filter(|a| !["Mouse", "Movement"].contains(&a.group) && a.id != "search").map(|a| item(a.id.to_owned(), a.name, "Action", "")))
        .chain(form::glossary::settings().filter_map(|(place, setting, old, what)| {
            let of = tools.iter().find(|t| t.id() == place).map(|t| t.name()).or_else(|| ops.iter().find(|o| o.id() == place).map(|o| o.name()))?;
            let name = if old.is_empty() { setting.to_owned() } else { format!("{setting} ({})", old.to_lowercase()) };
            Some(Item { id: format!("setting.{place}.{setting}"), name, what: of, hint: what.to_owned() })
        }))
        .chain(crate::panels::blueprints::every().into_iter().map(blueprint))
        .chain(crate::editor::widgets::find(states, "").into_iter().map(|s| item(format!("block.{s}"), &crate::editor::widgets::name(states, s), "Block", "Takes this block in hand.")))
        .collect()
}
/// How well `text` fits a name, the smaller the better; None: not at all. Whole beginnings first,
/// then beginnings of words, then any part, then the letters in their order.
fn fits(name: &str, text: &str) -> Option<u32> {
    let (name, text) = (name.to_lowercase(), text.trim().to_lowercase());
    let long = name.chars().count() as u32;
    if let Some(at) = name.find(&text) {
        let word = at == 0 || !name[..at].ends_with(char::is_alphanumeric);
        return Some(if at == 0 { 0 } else if word { 1000 } else { 2000 } + long);
    }
    let mut rest = name.chars();
    // Several words in any order ("wall weather"), or the letters one after the other.
    if text.split_whitespace().all(|w| name.contains(w)) {
        return Some(3000 + long);
    }
    text.chars().filter(|c| !c.is_whitespace()).all(|c| rest.any(|n| n == c)).then_some(4000 + long)
}
/// The items that fit, best first; `recent` ones win among equals and stand first without a text.
fn found<'a>(items: &'a [Item], text: &str, recent: &[String]) -> Vec<&'a Item> {
    let place = |i: &Item| recent.iter().position(|r| *r == i.id).unwrap_or(recent.len()) as u32;
    let mut all: Vec<(u32, u32, &Item)> = items
        .iter()
        .filter_map(|i| {
            // Settings are many: they come with the third letter, after what has the word itself.
            let setting = i.id.starts_with("setting.") || i.id.starts_with("block.");
            // Of blocks all words count: "stone mossy" is found, letters here and there are not.
            if setting && (text.trim().len() < 3 || fits(&i.name, text).is_none_or(|f| f >= if i.id.starts_with("block.") { 4000 } else { 3000 })) {
                return None;
            }
            let fit = fits(&i.name, text).or_else(|| (text.trim().len() > 2 && i.hint.to_lowercase().contains(&text.trim().to_lowercase())).then_some(5000))?;
            Some(if text.trim().is_empty() { (place(i), 0, i) } else { (fit / 1000, place(i) * 1000 + fit % 1000 + if setting { 900 } else { 0 }, i) })
        })
        .collect();
    all.sort_by_key(|a| (a.0, a.1));
    all.into_iter().map(|a| a.2).collect()
}
fn start(item: &Item) {
    // The number of a block may be another one in the next version.
    config::with(|c| if !item.id.starts_with("block.") {
        c.searched.retain(|r| *r != item.id);
        c.searched.insert(0, item.id.clone());
        c.searched.truncate(KEPT);
    });
    wish(match item.id.split_once('.') {
        Some(("setting", rest)) => {
            let (place, name) = rest.split_once('.').unwrap_or((rest, ""));
            form::glossary::seek(lasting(name));
            if crate::ops::all().iter().any(|o| o.id() == place) { Wish::Action(format!("operation.{place}")) } else { Wish::Tool(lasting(place)) }
        }
        Some(("block", s)) => Wish::Block(s.parse().unwrap_or(0)),
        Some(("panel", id)) => Wish::Show(lasting(id)),
        Some(("tool", id)) => Wish::Tool(lasting(id)),
        Some(("blueprint", path)) => Wish::Place(path.into()),
        _ => Wish::Action(item.id.clone()),
    });
}

pub fn toggle(tools: &[Box<dyn Tool>], ops: &[Box<dyn Operation>], panels: &[Box<dyn Panel>], states: &States) {
    let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    *open = if open.is_some() { None } else { Some(Search { items: all(tools, ops, panels, states), ..Search::default() }) };
}
#[cfg(test)]
pub fn close() {
    *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
}
#[cfg(test)]
pub fn is_open() -> bool {
    OPEN.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}
pub fn show(ctx: &egui::Context, states: &States, world: egui::Rect) {
    let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = open.as_mut() else { return };
    let mut done = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
    let by = ctx.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, Key::ArrowDown) as isize - i.count_and_consume_key(Modifiers::NONE, Key::ArrowUp) as isize);
    let enter = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
    let place = egui::pos2(world.center().x - WIDTH / 2.0, world.top() + 48.0);
    let window = egui::Window::new("Search").title_bar(false).resizable(false).fixed_pos(place).order(egui::Order::Foreground).show(ctx, |ui| {
        ui.set_width(WIDTH);
        let field = form::search(ui, &mut s.text, "Search tools, blocks and settings");
        field.request_focus();
        if field.changed() {
            s.at = 0;
        }
        let recent = config::with(|c| c.searched.clone());
        let list = found(&s.items, &s.text, &recent);
        s.at = s.at.saturating_add_signed(by).min(list.len().min(ROWS).saturating_sub(1));
        if list.is_empty() {
            form::note(ui, "Nothing has this name.");
        }
        let t = theme::now();
        for (i, item) in list.iter().take(ROWS).enumerate() {
            let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), theme::ROW), Sense::click());
            let on = i == s.at;
            if on || r.hovered() {
                ui.painter().rect_filled(rect, 4.0, if on { t.accent } else { t.field });
            }
            let (color, weak): (Color32, Color32) = if on { (t.on_accent, t.on_accent) } else { (t.text, t.weak) };
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(theme::GAP, 0.0))).layout(Layout::left_to_right(Align::Center)), |ui| {
                if let Some(s) = item.id.strip_prefix("block.").and_then(|s| s.parse().ok()) {
                    crate::editor::widgets::block(ui, states, s, theme::ICON);
                } else {
                let (spot, _) = ui.allocate_exact_size(vec2(theme::ICON, theme::ICON), Sense::hover());
                if let Some(id) = item.id.strip_prefix("tool.") {
                    icons::draw(ui.painter(), spot, id, &item.name, color);
                }
                }
                ui.add(egui::Label::new(egui::RichText::new(&item.name).color(color).font(if on { theme::bold(theme::BODY) } else { theme::body(theme::BODY) })).selectable(false));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let key = keys::show(&item.id);
                    ui.add(egui::Label::new(egui::RichText::new(if key.is_empty() { item.what.to_owned() } else { format!("{}   {key}", item.what) }).small().color(weak)).selectable(false));
                });
            });
            let r = if item.hint.is_empty() { r } else { r.hint(&item.hint) };
            if r.clicked() || on && enter {
                start(item);
                done = true;
            }
        }
    });
    // A click beside it closes it.
    done |= window.is_some_and(|w| w.response.clicked_elsewhere());
    if done {
        *open = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_few_letters_find_it() {
        let items: Vec<Item> = ["Box Select", "Noise Painter", "Weather Wall", "Path", "Paste", "Smooth"].map(|n| Item { id: n.into(), name: n.into(), what: "", hint: if n == "Smooth" { "Evens out rough ground".into() } else { String::new() } }).into();
        let first = |text: &str, recent: &[&str]| found(&items, text, &recent.iter().map(|r| r.to_string()).collect::<Vec<_>>()).first().map(|i| i.name.clone()).unwrap_or_default();
        assert_eq!(first("pa", &[]), "Path");
        assert_eq!(first("pa", &["Paste"]), "Paste");
        assert_eq!(first("", &["Smooth"]), "Smooth");
        assert_eq!(first("sel", &[]), "Box Select");
        assert_eq!(first("wall wea", &[]), "Weather Wall");
        assert_eq!(first("npt", &[]), "Noise Painter");
        assert_eq!(first("rough", &[]), "Smooth");
        assert_eq!(first("xyz", &[]), "");
    }
}
