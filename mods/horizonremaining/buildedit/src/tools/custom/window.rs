//! "Custom Tools": the scripts of the folder, what went wrong with them, new ones from a
//! template, and the editor for one.
use crate::editor::form::Hint;
use super::{Entry, entries, folder, lock, look_now};
use crate::api::{Cx, Panel};
use crate::editor::{Wish, config, form, theme, wish};
use crate::script::declare::Kind;
use crate::tools::build::script;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

// The scripts lie in `.rs` files, each one text: a mod's package takes no others from `src`.
pub const TEMPLATES: &[(&str, &str, &str)] = &[
    ("Brush", "Paints with a brush, block by block", include!("templates/brush.rs")),
    ("Points", "Builds between points you click", include!("templates/points.rs")),
    ("Box", "Builds in a box of two corners", include!("templates/box.rs")),
    ("Operation", "Changes the selection", include!("templates/operation.rs")),
];
pub const EXAMPLES: &[(&str, &str)] = &[
    ("overgrow.lua", include!("examples/overgrow.rs")),
    ("scatter.lua", include!("examples/scatter.rs")),
    ("arch_bridge.lua", include!("examples/arch_bridge.rs")),
    ("roof.lua", include!("examples/roof.rs")),
    ("weather_wall.lua", include!("examples/weather_wall.rs")),
    ("spiral_stairs.lua", include!("examples/spiral_stairs.rs")),
];

/// `docs/CUSTOM-TOOLS.md` (`test/check.sh` copies it), put beside the scripts under a name that is
/// no tool.
pub const REFERENCE: &str = include!("reference.rs");

/// The example that was clicked, by the name its tool gets: taken in hand once it can be read.
static TAKE: Mutex<Option<String>> = Mutex::new(None);
/// The examples as a list; a click puts one among the tools and takes it in hand.
pub fn ready(ui: &mut egui::Ui) {
    let t = theme::now();
    for (file, text) in EXAMPLES {
        let said = |key: &str| text.split_once(&format!("{key} = \"")).and_then(|r| r.1.split_once('"')).map_or("", |r| r.0);
        let (title, about) = (said("name"), said("about"));
        let first = about.split_inclusive(". ").next().unwrap_or(about).trim();
        let wide = form::room(ui);
        let name = ui.painter().layout_no_wrap(title.into(), theme::body(theme::BODY), t.text);
        let what = ui.painter().layout(first.into(), theme::body(theme::SMALL), t.weak, wide - 20.0);
        let (rect, r) = ui.allocate_exact_size(egui::vec2(wide, name.size().y + what.size().y + 14.0), egui::Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
        theme::tile(ui, rect, r.hovered() || r.has_focus(), false);
        let at = rect.min + egui::vec2(10.0, 6.0);
        let below = at + egui::vec2(0.0, name.size().y + 2.0);
        ui.painter().galley(at, name, t.text);
        ui.painter().galley(below, what, t.weak);
        if r.hint("Puts this tool into the toolbox and takes it in hand. Window > Custom tools shows and changes its script.").clicked() {
            let path = folder().join(file);
            if path.exists() || write(&path, text) {
                *lock(&TAKE) = Some(format!("custom_{}", file.trim_end_matches(".lua")));
            }
        }
    }
}
fn take_ready() {
    let mut take = lock(&TAKE);
    let found = take.as_ref().and_then(|id| entries().into_iter().find(|e| e.id == id)).and_then(|e| Some((e.id, e.version()?.spec.kind)));
    if let Some((id, kind)) = found {
        *take = None;
        wish(if kind == Kind::Operation { Wish::Action(format!("operation.{id}")) } else { Wish::Tool(id) });
    }
}

/// The script being written.
struct Open {
    path: PathBuf,
    text: String,
    /// As it is in the file.
    saved: String,
    /// A click on "x" with changes asks first.
    closing: bool,
}
static OPEN: Mutex<Option<Open>> = Mutex::new(None);
static FRONT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(test)]
pub fn close() {
    *lock(&OPEN) = None;
}
pub fn edit(path: &Path) {
    let mut o = lock(&OPEN);
    // The list it was opened from must not cover it.
    FRONT.store(true, std::sync::atomic::Ordering::Relaxed);
    if o.as_ref().is_some_and(|o| o.path == path || o.text != o.saved) {
        if o.as_ref().is_some_and(|o| o.path != path) {
            crate::editor::say("Save the script in the editor first");
        }
        return;
    }
    match std::fs::read(path) {
        Ok(b) => {
            let text = String::from_utf8_lossy(&b).replace("\r\n", "\n");
            *o = Some(Open { path: path.into(), saved: text.clone(), text, closing: false });
        }
        Err(e) => crate::editor::say(format!("{}: {e}", path.display())),
    }
}
/// The rules of a tool made of such, else its script.
pub fn open(path: &Path) {
    if std::fs::read_to_string(path).is_ok_and(|t| super::blocks::Recipe::read(&t.replace("\r\n", "\n")).is_some()) {
        super::blocks::edit(path);
    } else {
        edit(path);
    }
}
pub(super) fn free(name: &str, end: &str) -> PathBuf {
    let of = |n: String| folder().join(config::file_name(&n) + end);
    (1..).map(|i| of(if i == 1 { name.to_owned() } else { format!("{name} {i}") })).find(|p| !p.exists()).unwrap_or_default()
}
pub(super) fn write(path: &Path, text: &str) -> bool {
    let r = config::write(path, text.as_bytes());
    if let Err(e) = &r {
        crate::editor::say(format!("{}: {e}", path.display()));
    }
    look_now();
    r.is_ok()
}
/// The script under another name, in its `tool { name = "..." }` too.
fn renamed(text: &str, name: &str) -> String {
    let at = |from: usize| Some(from + text[from..].find("name")? + 4);
    let mut from = text.find("tool").and_then(at);
    while let Some(i) = from {
        let rest = text[i..].trim_start();
        if let Some(q) = rest.strip_prefix('=').map(str::trim_start).filter(|r| r.starts_with(['"', '\''])) {
            let (a, mark) = (text.len() - q.len() + 1, &q[..1]);
            if let Some(n) = text[a..].find(mark) {
                return format!("{}{}{}", &text[..a], name.replace(['"', '\'', '\\'], ""), &text[a + n..]);
            }
        }
        from = at(i);
    }
    text.to_owned()
}
fn duplicate(e: &Entry) {
    let whole = e.path.ends_with("tool.lua");
    let from = if whole { e.path.parent().unwrap_or(&e.path) } else { &e.path };
    let to = free(&format!("{} copy", from.file_stem().unwrap_or_default().to_string_lossy()), if whole { "" } else { ".lua" });
    let Ok(text) = std::fs::read_to_string(&e.path) else { return crate::editor::say("The script cannot be read") };
    let text = renamed(&text, &format!("{} Copy", e.title()));
    let script = if whole { to.join("tool.lua") } else { to.clone() };
    if write(&script, &text) {
        let (old, new) = if whole { (from.join("icon.png"), to.join("icon.png")) } else { (from.with_extension("png"), to.with_extension("png")) };
        if old.is_file() {
            let _ = std::fs::copy(old, new);
        }
        edit(&script);
    }
}

#[derive(Default)]
pub struct Tools {
    log: bool,
}
impl Panel for Tools {
    fn id(&self) -> &'static str {
        "custom_tools"
    }
    fn title(&self) -> &'static str {
        "Custom tools"
    }
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("New tool", super::blocks::menu).response.hint("Put together from rules, without code. Ready-made ones are there too.");
            ui.menu_button("New script", |ui| {
                for (name, what, text) in TEMPLATES {
                    if ui.button(*name).hint(*what).clicked() {
                        let path = free(&format!("My {name}"), ".lua");
                        let title = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                        if write(&path, &renamed(text, &title)) {
                            edit(&path);
                        }
                    }
                }
            });
            if ui.button("Open folder").hint("Scripts put there become tools at once. A text about all functions lies there too.").clicked() {
                // The reference comes along, always the one of this version.
                let r = config::write(&folder().join("_REFERENCE.md"), REFERENCE.as_bytes()).and_then(|()| cx.game.open_folder(&folder()));
                if let Err(e) = r {
                    crate::editor::say(format!("The folder could not be opened: {e}"));
                }
            }
            let missing: Vec<_> = EXAMPLES.iter().filter(|e| !folder().join(e.0).exists()).collect();
            if !missing.is_empty() && ui.button("Add examples").hint("Puts six small tools into the folder, to use and to learn from.").clicked() {
                missing.iter().for_each(|(name, text)| _ = write(&folder().join(name), text));
            }
        });
        ui.separator();
        let all = entries();
        if all.is_empty() {
            form::note(ui, "No custom tools yet. New tool puts one together from rules, without code.");
        }
        for e in &all {
            row(ui, e);
        }
        ui.separator();
        let lines: Vec<String> = lock(&super::LIBRARY).log.iter().cloned().collect();
        ui.horizontal(|ui| {
            ui.toggle_value(&mut self.log, format!("Log ({})", lines.len())).hint("What scripts print, their mistakes and hints.");
            if self.log && !lines.is_empty() && ui.button("Clear").clicked() {
                lock(&super::LIBRARY).log.clear();
            }
        });
        if self.log {
            egui::ScrollArea::vertical().id_salt("custom log").max_height(200.0).stick_to_bottom(true).auto_shrink([false, true]).show(ui, |ui| lines.iter().for_each(|l| _ = ui.monospace(l)));
        }
    }
}
fn row(ui: &mut egui::Ui, e: &Arc<Entry>) {
    let version = e.version();
    ui.push_id(e.id, |ui| {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(theme::ICON, theme::ICON), egui::Sense::hover());
            crate::editor::icons::draw(ui.painter(), rect, e.id, &e.title(), theme::now().text);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Copy").hint("Makes a second script from this one, to change it without losing the first.").clicked() {
                    duplicate(e);
                }
                if ui.button("Edit").hint("Opens its rules, or its script. Saving takes the change into use.").clicked() {
                    open(&e.path);
                }
                let kind = version.as_ref().map(|v| v.spec.kind);
                if ui.add_enabled(kind.is_some(), egui::Button::new("Use")).hint("Takes the tool in hand, or opens the operation.").clicked() {
                    wish(if kind == Some(Kind::Operation) { Wish::Action(format!("operation.{}", e.id)) } else { Wish::Tool(e.id) });
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(e.title()).truncate()).hint(version.as_ref().map_or("", |v| &v.spec.about));
                });
            });
        });
        if let Some((t, _)) = e.trouble() {
            form::problem(ui, t.to_string());
        }
    });
}
/// The editor's window, whatever tool is in hand.
pub fn show(ctx: &egui::Context) {
    take_ready();
    let mut slot = lock(&OPEN);
    let Some(o) = slot.as_mut() else { return };
    let entry = entries().into_iter().find(|e| e.path == o.path);
    // Another program saved the file: that is what is shown, unless there are changes here.
    if let Some(now) = entry.as_ref().and_then(|_| ctx.data_mut(|d| changed(d, &o.path))) {
        if o.text == o.saved {
            o.text.clone_from(&now);
        }
        o.saved = now;
    }
    let mut stays = true;
    let dirty = o.text != o.saved;
    let trouble = entry.as_ref().and_then(|e| e.trouble()).map(|t| t.0);
    let title = format!("{}{}", o.path.strip_prefix(folder()).unwrap_or(&o.path).display(), if dirty { " *" } else { "" });
    let said: Vec<String> = {
        let who = format!("{}: ", entry.as_ref().map(|e| e.title()).unwrap_or_default());
        lock(&super::LIBRARY).log.iter().filter_map(|l| l.strip_prefix(&who)).rev().take(40).map(str::to_owned).collect::<Vec<_>>().into_iter().rev().collect()
    };
    let (mut save, mut drop, closing) = (false, false, o.closing);
    let window = egui::Id::unique("buildedit custom script");
    if FRONT.swap(false, std::sync::atomic::Ordering::Relaxed) {
        ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, window));
    }
    script::window(ctx, window, &title, &mut o.text, trouble.as_ref(), &said, if dirty { "Not saved" } else { "Saved; the tool is up to date" }, &mut stays, |ui, _| {
        ui.horizontal(|ui| {
            save = ui.add_enabled(dirty, egui::Button::new("Save").shortcut_text("Ctrl+S")).clicked() || dirty && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S));
            if closing && dirty {
                ui.label("There are changes.");
                drop = ui.button("Close without saving").clicked();
            }
        });
    });
    if save && write(&o.path, &o.text) {
        o.saved.clone_from(&o.text);
    }
    if !stays {
        o.closing = true;
    }
    if drop || o.closing && o.text == o.saved {
        *slot = None;
    }
}
/// The text of the file if it was written since the last look, once a second.
fn changed(d: &mut egui::util::IdTypeMap, path: &Path) -> Option<String> {
    type Seen = (PathBuf, Option<std::time::SystemTime>, std::time::Instant);
    let id = egui::Id::unique("buildedit custom seen");
    let old: Option<Seen> = d.get_temp(id);
    if old.as_ref().is_some_and(|o| o.0 == path && o.2.elapsed().as_secs() < 1) {
        return None;
    }
    let time = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    d.insert_temp(id, (path.to_owned(), time, std::time::Instant::now()));
    old.filter(|o| o.0 == path && o.1 != time).and_then(|_| std::fs::read_to_string(path).ok()).map(|t| t.replace("\r\n", "\n"))
}
