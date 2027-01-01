//! Files of the File and Edit menus: schematics in, the selection out, blueprints.
use crate::editor::form::Hint;
use crate::editor::form;
use crate::api::{Cx, Operation};
use crate::editor::{config, say, thumbnail};
use crate::files::pick::{self, Pick};
use crate::files::{self, Format, axiom, blueprint, litematic, sponge, structure, table};
use crate::panels::blueprints;
use crate::placement::{COPYING, FETCHED, Take, take};
use crate::world::P;
use crate::world::clip::Clip;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The selection's blocks as the server has them, asked for once per selection and window.
#[derive(Default)]
pub struct Fetch {
    of: Option<u64>,
    /// "Copy air", "Copy entities", "Copy biomes" as they were then: they can be changed elsewhere too.
    with: [bool; 3],
    seen: f64,
    pub got: Option<(Arc<Clip>, P)>,
}
impl Fetch {
    /// Each frame the window is open; true when new blocks came.
    pub fn show(&mut self, ui: &egui::Ui, cx: &mut Cx<'_>, air: bool) -> bool {
        let now = ui.input(|i| i.time);
        if self.of != Some(cx.selection.revision) || self.with != switches() || now - self.seen > 0.5 {
            self.of = Some(cx.selection.revision);
            self.ask(cx, air);
        }
        self.seen = now;
        let new = FETCHED.lock().unwrap_or_else(|e| e.into_inner()).take();
        let came = new.is_some();
        if came {
            self.got = new;
        }
        came
    }
    pub fn ask(&mut self, cx: &mut Cx<'_>, air: bool) {
        self.got = None;
        self.with = switches();
        FETCHED.lock().unwrap_or_else(|e| e.into_inner()).take();
        if !cx.selection.is_empty() {
            take(cx, Take::Fetch, air);
        }
    }
}
fn switches() -> [bool; 3] {
    let o = COPYING.lock().unwrap_or_else(|e| e.into_inner());
    [o.air, o.entities, o.biomes]
}
fn air() -> bool {
    COPYING.lock().unwrap_or_else(|e| e.into_inner()).air
}

#[derive(Default)]
pub struct Import(Pick);
impl Operation for Import {
    fn id(&self) -> &'static str {
        "import_schematic"
    }
    fn describe(&self) -> &'static str {
        "Opens a .litematic, .schem, .schematic, .nbt or .bp file and holds it over the world, ready to place."
    }
    fn name(&self) -> &'static str {
        "Open file..."
    }
    fn menu(&self) -> &'static str {
        "File"
    }
    fn verb(&self) -> &'static str {
        "Place"
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        form::note(ui, "Litematics, schematics, structures and blueprints. A click takes one in hand, ready to place.");
        // Where Litematica and WorldEdit users keep them.
        if let Some(f) = self.0.show(ui, &cx.game.host().instance_dir().join("schematics"), &files::ends()) {
            crate::editor::wish(crate::editor::Wish::Place(f));
        }
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        if cx.clipboard.is_some() {
            crate::editor::wish(crate::editor::Wish::Action("paste".into()));
        }
    }
}

/// Takes over blueprints, hotbars and presets.
#[derive(Default)]
pub struct Axiom {
    folder: String,
    looked: bool,
    said: String,
}
impl Operation for Axiom {
    fn id(&self) -> &'static str {
        "import_axiom"
    }
    fn describe(&self) -> &'static str {
        "Copies blueprints, palettes and presets of the Axiom mod into this one. Your files there stay as they are."
    }
    fn name(&self) -> &'static str {
        "Import Axiom files..."
    }
    fn menu(&self) -> &'static str {
        "File"
    }
    fn verb(&self) -> &'static str {
        "Import"
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        if !self.looked {
            self.looked = true;
            self.folder = axiom::found(&cx.game.host().instance_dir()).map_or_else(String::new, |f| f.display().to_string());
        }
        form::note(ui, "Blueprints, hotbars and tool presets are copied; the folder itself is not changed. For a folder of another game, type its path.");
        form::text(ui, "folder", &mut self.folder, ".../config/axiom");
        if !self.said.is_empty() {
            ui.label(&self.said);
        }
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        if self.folder.is_empty() {
            self.folder = axiom::found(&cx.game.host().instance_dir()).map_or_else(String::new, |f| f.display().to_string());
        }
        let from = PathBuf::from(self.folder.trim());
        if self.folder.trim().is_empty() || !from.is_dir() {
            self.said = "This folder does not exist".into();
            return;
        }
        let taken = axiom::import(&from, &config::dir());
        self.said = taken.text();
        log::info!("import: {}", self.said);
        crate::editor::presets::refresh();
        blueprints::changed();
    }
}

/// Writes a table of the selection.
#[derive(Default)]
pub struct Table {
    name: String,
    fetch: Fetch,
}
impl Operation for Table {
    fn id(&self) -> &'static str {
        "export_csv"
    }
    fn describe(&self) -> &'static str {
        "Writes a table with every selected block and its place, for spreadsheets."
    }
    fn name(&self) -> &'static str {
        "Save selection as CSV..."
    }
    fn menu(&self) -> &'static str {
        "File"
    }
    fn verb(&self) -> &'static str {
        "Save"
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        // It lists air only if copying does.
        self.fetch.show(ui, cx, false);
        form::row(ui, "Name", |ui| form::text(ui, "name", &mut self.name, ""));
        match &self.fetch.got {
            Some((c, _)) => _ = form::note(ui, format!("{} blocks, {} x {} x {}", c.edit.blocks(), c.size[0], c.size[1], c.size[2])),
            None => _ = form::note(ui, if cx.selection.is_empty() { "Select blocks first" } else { "Reading the blocks..." }),
        }
        open_folder(ui, &pick::own("tables"));
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        let Some((clip, at)) = self.fetch.got.clone() else {
            say("Select blocks first");
            return;
        };
        let to = pick::free(&pick::own("tables"), &self.name, "csv");
        let states = cx.states.clone();
        std::thread::spawn(move || kept(&to, Ok(table::csv(&clip, at, air(), &states).into_bytes())));
    }
}
fn open_folder(ui: &mut egui::Ui, folder: &Path) {
    if form::quiet(ui, "Open folder").hint("Shows the folder with your files outside the game.").clicked() {
        pick::reveal(folder);
    }
}
/// Writes a file and says how it went.
fn kept(to: &Path, bytes: Result<Vec<u8>, String>) {
    match bytes.and_then(|b| config::write(to, &b)) {
        Ok(()) => {
            log::info!("saved {}", pick::label(to));
            say(format!("Saved {} in {}", pick::label(to), to.parent().map(pick::label).unwrap_or_default()));
            blueprints::changed();
        }
        Err(e) => say(format!("It could not be saved: {e}")),
    }
}

/// The kinds of files blocks can be saved as.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum As {
    Blueprint,
    Litematic,
    Schematic,
    Structure,
}
impl As {
    pub const ALL: [(As, &'static str); 4] = [(As::Blueprint, "Blueprint"), (As::Litematic, "Litematic"), (As::Schematic, "Schematic"), (As::Structure, "Structure")];
    fn end(self) -> &'static str {
        match self {
            As::Blueprint => "bp",
            As::Litematic => "litematic",
            As::Schematic => "schem",
            As::Structure => "nbt",
        }
    }
    fn what(self) -> &'static str {
        match self {
            As::Blueprint => ".bp: with a picture and tags, for this editor and for Axiom.",
            As::Litematic => ".litematic: for Litematica and its printer. It appears in Litematica's own list.",
            As::Schematic => ".schem: for WorldEdit, FAWE and most other building tools.",
            As::Structure => ".nbt: for structure blocks and data packs.",
        }
    }
    fn last() -> Self {
        let end = config::with(|c| c.save_as.clone());
        Self::ALL.iter().map(|a| a.0).find(|a| a.end() == end).unwrap_or(As::Blueprint)
    }
    /// Where they lie: litematics and schematics where those mods look for them.
    fn folder(self, cx: &mut Cx<'_>) -> PathBuf {
        match self {
            As::Blueprint => blueprints::folder(),
            As::Litematic | As::Schematic => cx.game.host().instance_dir().join("schematics"),
            As::Structure => pick::own("structures"),
        }
    }
}

/// Edge of a blueprint's picture, and the rays to a side of its pixels.
const EDGE: usize = 512;
const RAYS: usize = 3;
/// The clip that is to be saved instead of the selection, once.
static HELD: Mutex<Option<Arc<Clip>>> = Mutex::new(None);
/// Opens the window for blocks that were copied already.
pub fn save_clip(clip: Arc<Clip>) {
    *HELD.lock().unwrap_or_else(|e| e.into_inner()) = Some(clip);
    crate::editor::wish(crate::editor::Wish::Action("operation.save_blueprint".into()));
}
#[derive(Default)]
pub struct Save {
    fetch: Fetch,
    /// It saves the clipboard, not the selection.
    held: bool,
    header: Option<blueprint::Header>,
    tag: String,
    folder: PathBuf,
    picture: thumbnail::Turning,
}
pub fn png(rgba: &[u8], edge: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, edge as u32, edge as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    // Writing into memory does not fail.
    let _ = e.write_header().and_then(|mut w| w.write_image_data(rgba));
    out
}
impl Operation for Save {
    fn id(&self) -> &'static str {
        "save_blueprint"
    }
    fn describe(&self) -> &'static str {
        "Saves the selection as a blueprint, a litematic, a schematic or a structure, to place it again later."
    }
    fn name(&self) -> &'static str {
        "Save selection as..."
    }
    fn menu(&self) -> &'static str {
        "File"
    }
    fn key(&self) -> &'static str {
        "ctrl+p"
    }
    fn verb(&self) -> &'static str {
        "Save"
    }
    fn missing(&self, cx: &Cx<'_>) -> Option<&'static str> {
        if cx.selection.is_empty() && self.fetch.got.is_none() {
            Some("Select the blocks to save first.")
        } else {
            self.header.as_ref().is_none_or(|h| h.name.trim().is_empty()).then_some("Give it a name first.")
        }
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let now = ui.input(|i| i.time);
        if let Some(clip) = HELD.lock().unwrap_or_else(|e| e.into_inner()).take() {
            (self.held, self.fetch) = (true, Fetch { got: Some((clip, [0; 3])), seen: now, ..Default::default() });
        }
        self.held &= now - self.fetch.seen < 0.5;
        if self.held {
            self.fetch.seen = now;
        } else {
            self.fetch.show(ui, cx, air());
        }
        let h = self.header.get_or_insert_with(|| blueprint::Header { author: crate::entities::player(), ..Default::default() });
        let side = egui::Vec2::splat(form::room(ui).clamp(160.0, 268.0));
        match &self.fetch.got {
            Some((clip, _)) => {
                (self.picture.view.yaw, self.picture.view.pitch) = (h.yaw.into(), h.pitch.into());
                self.picture.show(ui, cx, clip, side).hint("Drag to turn the picture");
                (h.yaw, h.pitch) = (self.picture.view.yaw as f32, self.picture.view.pitch as f32);
            }
            None => {
                let (rect, _) = ui.allocate_exact_size(side, egui::Sense::hover());
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, if cx.selection.is_empty() { "Select blocks first" } else { "..." }, egui::FontId::proportional(crate::editor::theme::BODY), ui.visuals().weak_text_color());
            }
        }
        form::first(&form::row(ui, "Name", |ui| form::text(ui, "blueprint name", &mut h.name, "")).inner);
        let mut kind = As::last();
        form::combo(ui, "File type", As::ALL.iter().find(|a| a.0 == kind).map_or("", |a| a.1), |ui| {
            for (a, name) in As::ALL {
                form::choice(ui, &mut kind, a, name);
            }
        });
        if kind != As::last() {
            config::with(|c| c.save_as = kind.end().into());
            self.folder = PathBuf::new();
        }
        form::note(ui, kind.what());
        let base = kind.folder(cx);
        let title = |f: &Path| if f.as_os_str().is_empty() { pick::label(&base) } else { f.display().to_string() };
        form::combo(ui, "Folder", title(&self.folder), |ui| {
            for f in folders(&base) {
                let text = title(&f);
                form::choice(ui, &mut self.folder, f, text);
            }
        });
        open_folder(ui, &base.join(&self.folder));
        if matches!(kind, As::Blueprint | As::Litematic) {
            form::row(ui, "Author", |ui| form::text(ui, "author", &mut h.author, ""));
        }
        if kind == As::Blueprint {
            ui.label("Tags");
            ui.horizontal_wrapped(|ui| {
                for t in blueprints::tags(h.tags.iter()) {
                    let on = h.tags.contains(&t);
                    if crate::editor::form::chosen(ui, on, &t).clicked() {
                        h.tags.retain(|k| *k != t);
                        h.tags.extend((!on).then_some(t));
                    }
                }
                let r = form::line(ui, "tag", egui::TextEdit::singleline(&mut self.tag).hint_text("New tag"), 100.0);
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (form::small(ui, "add", "Add tag", "Makes this tag and gives it to the blueprint.").clicked() || enter) && !self.tag.trim().is_empty() {
                    let t = self.tag.trim().to_owned();
                    blueprints::keep_tag(&t);
                    h.tags.retain(|k| *k != t);
                    h.tags.push(t);
                    self.tag.clear();
                }
            });
        }
        if self.held {
            return;
        }
        let mut o = COPYING.lock().unwrap_or_else(|e| e.into_inner());
        form::check(ui, &mut o.air, "Copy air").hint("Empty places are kept as well, and clear what stands in their place later.");
        form::check(ui, &mut o.entities, "Copy entities").hint("Item frames, armour stands and other entities come along.");
        form::check(ui, &mut o.biomes, "Copy biomes").hint("Remembers which biome the blocks stood in, so the grass and water can have the same colours where you paste them.");
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        let (Some((clip, _)), Some(h)) = (self.fetch.got.clone(), self.header.clone()) else {
            say("Select blocks first");
            return;
        };
        let kind = As::last();
        let to = pick::free(&kind.folder(cx).join(&self.folder), h.name.trim(), kind.end());
        let (states, model, view) = (cx.states.clone(), self.picture.model(), self.picture.view);
        std::thread::spawn(move || {
            let bytes = match kind {
                As::Blueprint => {
                    let picture = model.map(|m| png(&m.render(view, [EDGE; 2], RAYS), EDGE)).unwrap_or_default();
                    Ok(blueprint::write(&clip, &h, &picture, &states))
                }
                As::Litematic => litematic::write(&clip, &states, &h.name, &h.author),
                As::Schematic => sponge::Sponge.write(&clip, &states).unwrap_or_else(|| unreachable!()),
                As::Structure => structure::Structure.write(&clip, &states).unwrap_or_else(|| unreachable!()),
            };
            kept(&to, bytes);
        });
    }
}
/// The folders below `base`, the first one empty.
fn folders(base: &Path) -> Vec<PathBuf> {
    fn below(base: &Path, at: PathBuf, out: &mut Vec<PathBuf>) {
        let inner = pick::list(&base.join(&at), &[]).0;
        out.push(at.clone());
        inner.iter().for_each(|f| below(base, at.join(pick::label(f)), out));
    }
    let mut out = Vec::new();
    below(base, PathBuf::new(), &mut out);
    out
}
