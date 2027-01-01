//! The blocks in hand. One is the active block; more are laid together by their shares: by
//! chance, in patches, or as a gradient. `Cx::mix` is the one place for it: the tool options and the
//! windows show and change it, tools lay it through [`Lay`] (`cx.lay()`), in the preview and in
//! the world alike.
//!
//! For windows: `mix.parts` are the blocks in order, `mix.chosen` the one in hand. The chosen
//! part and `cx.active` are always the same block (the editor sees to it each frame), so choosing
//! a block for `cx.active`, as every window does, changes the chosen part. The functions that
//! change the list take `cx.active` with them: [`Mix::choose`], [`add`](Mix::add),
//! [`remove`](Mix::remove), [`shift`](Mix::shift) (a share), [`only`](Mix::only), [`take`](Mix::take). Shares are any numbers from
//! 0 up; [`Mix::percent`] says how much of the whole one is. [`Mix::options`] draws how they are laid.
use crate::editor::form::Hint;
use crate::api::Cx;
use crate::editor::{config, form, widgets};
use crate::noise;
use crate::tools::keep::{Keep, Keeper, choices};
use crate::tools::terrain::materials::{family, retype};
use crate::tuning::SLOT;
use crate::world::edit::{Cells, Edit};
use crate::world::states::States;
use crate::world::{Bounds, P, block_at};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

choices! {
    pub enum Way {
        Chance = "Chance",
        Patches = "Patches",
        Gradient = "Gradient",
    }
}
choices! {
    /// Where a gradient goes from its first block to its last.
    pub enum Along {
        Up = "Up",
        Down = "Down",
        North = "North",
        East = "East",
        South = "South",
        West = "West",
    }
}
impl Way {
    pub fn words(self) -> &'static str {
        match self {
            Way::Chance => "by chance",
            Way::Patches => "in patches",
            Way::Gradient => "as a gradient",
        }
    }
}
impl Along {
    fn axis(self) -> (usize, bool) {
        match self {
            Along::Up => (1, true),
            Along::Down => (1, false),
            Along::North => (2, false),
            Along::East => (0, true),
            Along::South => (2, true),
            Along::West => (0, false),
        }
    }
}
choices! {
    /// Where two blocks meet, in patches and gradients.
    pub enum Border {
        Soft = "Soft",
        Dithered = "Dithered",
        Sharp = "Sharp",
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Part {
    pub state: u32,
    pub share: f32,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Mix {
    pub parts: Vec<Part>,
    /// The part in hand, whose block is the active block.
    pub chosen: usize,
    pub way: Way,
    pub along: Along,
    pub border: Border,
    /// How far a soft or dithered border reaches: at 1 the blocks blend all the way.
    pub width: f32,
    /// Patches: about how many blocks one is wide.
    pub size: f32,
    pub seed: u64,
}
impl Default for Mix {
    fn default() -> Self {
        Self { parts: Vec::new(), chosen: 0, way: Way::Chance, along: Along::Up, border: Border::Soft, width: 0.5, size: 6.0, seed: 1 }
    }
}
impl Mix {
    /// How many blocks it holds at most.
    pub const MOST: usize = 32;
    /// More than one block is laid.
    pub fn on(&self) -> bool {
        self.parts.iter().filter(|p| p.share > 0.0).count() > 1
    }
    /// The active block was chosen elsewhere: it takes the chosen part's place.
    pub fn follow(&mut self, active: u32) {
        if self.parts.is_empty() {
            self.parts.push(Part { state: active, share: 1.0 });
        }
        self.chosen = self.chosen.min(self.parts.len() - 1);
        self.parts[self.chosen].state = active;
    }
    pub fn choose(&mut self, i: usize, active: &mut u32) {
        if let Some(p) = self.parts.get(i) {
            (self.chosen, *active) = (i, p.state);
        }
    }
    /// Adds a block with an average share and takes it in hand; one that is there is only taken.
    pub fn add(&mut self, state: u32, active: &mut u32) {
        self.follow(*active);
        let i = self.parts.iter().position(|p| p.state == state).unwrap_or(self.parts.len());
        if i == self.parts.len() {
            if i >= Self::MOST {
                return crate::editor::say(format!("A mix holds at most {} blocks", Self::MOST));
            }
            let all: f32 = self.parts.iter().map(|p| p.share).sum();
            self.parts.push(Part { state, share: if all > 0.0 { all / i as f32 } else { 1.0 } });
        }
        self.choose(i, active);
    }
    /// The last block stays.
    pub fn remove(&mut self, i: usize, active: &mut u32) {
        if self.parts.len() > 1 && i < self.parts.len() {
            self.parts.remove(i);
            let now = if self.chosen > i { self.chosen - 1 } else { self.chosen.min(self.parts.len() - 1) };
            self.choose(now, active);
        }
    }
    /// One block again: the one in hand.
    pub fn only(&mut self) {
        let Some(p) = self.parts.get(self.chosen) else { return };
        (self.parts, self.chosen) = (vec![Part { share: 1.0, ..*p }], 0);
    }
    /// Another mix as a whole, a saved one for instance.
    pub fn take(&mut self, mix: Mix, active: &mut u32) {
        if !mix.parts.is_empty() {
            *self = mix;
            self.choose(self.chosen.min(self.parts.len() - 1), active);
        }
    }
    /// Makes a part's share larger or smaller by a share of the whole, -1 to 1 (the wheel: 0.05).
    pub fn shift(&mut self, i: usize, by: f32) {
        let others: f32 = self.parts.iter().enumerate().filter(|p| p.0 != i).map(|p| p.1.share).sum();
        if by == 0.0 || i >= self.parts.len() || others <= 0.0 {
            return;
        }
        let now = (self.percent(i) / 100.0 + by).clamp(0.01, 0.99);
        self.parts[i].share = others * now / (1.0 - now);
    }
    /// How much of the whole a part is, 0 to 100.
    pub fn percent(&self, i: usize) -> f32 {
        let all: f32 = self.parts.iter().map(|p| p.share.max(0.0)).sum();
        self.parts.get(i).map_or(0.0, |p| if all > 0.0 { p.share.max(0.0) / all * 100.0 } else { 100.0 / self.parts.len() as f32 })
    }
    /// How the blocks are laid: for a popup of the tool options or a window.
    pub fn options(&mut self, ui: &mut egui::Ui) {
        form::pictures(ui, "Laid", &mut self.way, &[
            (Way::Chance, "way_chance", "Chance", "Each block is drawn by lot, by its share."),
            (Way::Patches, "way_patches", "Patches", "Blocks of one kind lie together, in patches."),
            (Way::Gradient, "gradient_painter", "Gradient", "From the first block to the last, across the shape or the stroke."),
        ]);
        if self.way == Way::Patches {
            form::slider(ui, &mut self.size, 2.0..=64.0, "Patch size").hint("About how many blocks a patch is wide");
        }
        if self.way == Way::Gradient {
            self.along.combo(ui, "Towards");
        }
        if self.way != Way::Chance {
            self.border.pick(ui, "Borders");
            if self.border != Border::Sharp {
                form::percent(ui, &mut self.width, "Border width").hint("How far the blocks reach into each other. At 100% they blend all the way");
            }
        }
        if self.way != Way::Gradient || self.border == Border::Soft {
            noise::seed_field(ui, &mut self.seed);
        }
    }
    /// A preset of a tool with the mix in hand, if there is one; [`Mix::from_preset`] takes it back.
    pub fn in_preset(&self, mut settings: Value, states: &States) -> Value {
        if self.on() && settings.is_object() {
            settings[IN_PRESET] = self.save(states);
        }
        settings
    }
    /// Presets without a mix leave the blocks in hand as they are.
    pub fn from_preset(&mut self, settings: &Value, active: &mut u32, states: &States) {
        if let Some(m) = Self::load(&settings[IN_PRESET], states) {
            self.take(m, active);
        }
    }
    fn save(&self, states: &States) -> Value {
        let mut kept = Keeper::save(&mut self.clone());
        kept["parts"] = self.parts.iter().map(|p| json!({ "block": states.text(p.state), "share": p.share })).collect();
        kept
    }
    /// Blocks this game does not have are left out; None if none is left.
    fn load(v: &Value, states: &States) -> Option<Self> {
        let mut m = Self::default();
        Keeper::load(&mut m, v);
        m.parts = v["parts"].as_array()?.iter().filter_map(|p| Some(Part { state: states.parse(p["block"].as_str()?)?, share: p["share"].as_f64().filter(|s| s.is_finite()).unwrap_or(1.0).max(0.0) as f32 })).take(Self::MOST).collect();
        (!m.parts.is_empty()).then_some(m)
    }
}
const IN_PRESET: &str = "mix_in_hand";
impl Keep for Mix {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("way", &mut self.way);
        k.field("along", &mut self.along);
        k.field("border", &mut self.border);
        k.field("width", &mut self.width);
        k.field("size", &mut self.size);
        k.field("seed", &mut self.seed);
    }
}

/// A mix as a tool lays it: which block belongs where. Clone it into other threads.
#[derive(Clone)]
pub struct Lay {
    mix: Mix,
    active: u32,
    states: Arc<States>,
    /// Where a gradient begins and how long it is, in blocks along its axis.
    span: (f64, f64),
    /// The parts in the shape of another block, None where there is no such block.
    shapes: Arc<Mutex<HashMap<u32, Arc<[Option<u32>]>>>>,
}
impl std::fmt::Debug for Lay {
    /// For `question`: all that changes what is laid.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (self.active, self.mix.on().then_some(&self.mix), self.span).fmt(f)
    }
}
impl Lay {
    pub fn new(mix: &Mix, active: u32, states: &Arc<States>) -> Self {
        let mut mix = mix.clone();
        mix.follow(active);
        mix.parts.iter_mut().for_each(|p| p.share = if p.share.is_finite() { p.share.max(0.0) } else { 0.0 });
        // A part without a share is not laid, unless none has one: then the block in hand is.
        if mix.parts.iter().any(|p| p.share > 0.0) {
            mix.parts.retain(|p| p.share > 0.0);
        } else {
            mix.parts = vec![Part { state: active, share: 1.0 }];
        }
        Self { mix, active, states: states.clone(), span: (0.0, 1.0), shapes: Arc::default() }
    }
    /// One block everywhere.
    pub fn one(state: u32) -> Self {
        Self::new(&Mix::default(), state, &Arc::default())
    }
    /// What a tool sets where it does not ask for each block, to be mixed later by [`Lay::edit`].
    pub fn active(&self) -> u32 {
        self.active
    }
    /// Only the active block: nothing to work out.
    pub fn plain(&self) -> bool {
        self.mix.parts.iter().all(|p| p.state == self.active)
    }
    /// A gradient goes from one side of `b` to the other.
    pub fn within(mut self, b: Bounds) -> Self {
        let (axis, _) = self.mix.along.axis();
        self.span = (f64::from(b.min[axis]), (f64::from(b.max[axis]) - f64::from(b.min[axis]) + 1.0).max(1.0));
        self
    }
    /// 0 to 1: where along the row of shares the block at `p` stands. All values are as frequent.
    fn value(&self, p: P) -> f32 {
        let m = &self.mix;
        let v = match m.way {
            Way::Chance => return noise::white(p, m.seed),
            Way::Patches => {
                let size = f64::from(m.size.clamp(1.0, 512.0)) * 1.6;
                even(noise::simplex(p.map(|v| f64::from(v) / size), m.seed))
            }
            Way::Gradient => {
                let (axis, forth) = m.along.axis();
                let v = ((f64::from(p[axis]) + 0.5 - self.span.0) / self.span.1).clamp(0.0, 1.0) as f32;
                if forth { v } else { 1.0 - v }
            }
        };
        let off = match m.border {
            Border::Sharp => return v,
            Border::Soft => noise::white(p, m.seed ^ 0x5eed),
            Border::Dithered => ordered(p),
        };
        let v = v + (off - 0.5) * 2.0 * m.width.clamp(0.0, 1.0) / m.parts.len() as f32;
        // Folded back at the ends, so that shares stay what they are.
        if v < 0.0 { -v } else if v > 1.0 { 2.0 - v } else { v }
    }
    /// The block at `p`.
    pub fn at(&self, p: P) -> u32 {
        let parts = &self.mix.parts;
        if let [one] = &parts[..] {
            return one.state;
        }
        pick(parts.iter().map(|p| (p.state, p.share)), self.value(p)).unwrap_or(self.active)
    }
    /// The block at `p` where a tool wants `form`: stairs, slabs, walls and logs stay such, made of
    /// the blocks of the mix that have this form; `form` itself if none has.
    pub fn like(&self, p: P, form: u32) -> u32 {
        if form == self.active {
            return self.at(p);
        }
        let shapes = self.shapes.lock().unwrap_or_else(|e| e.into_inner()).entry(form).or_insert_with(|| self.mix.parts.iter().map(|p| retype(&self.states, form, p.state)).collect()).clone();
        let fitting = self.mix.parts.iter().zip(&*shapes).filter_map(|(p, s)| Some(((*s)?, p.share)));
        pick(fitting, self.value(p)).unwrap_or(form)
    }
    /// One block is made of the other: the same, or another shape of it.
    fn same(&self, a: u32, b: u32) -> bool {
        a == b || self.states.of(a).zip(self.states.of(b)).is_some_and(|(a, b)| family(&a.id).0 == family(&b.id).0)
    }
    /// A block that was mixed already, once more for another place.
    pub fn again(&self, p: P, state: u32) -> u32 {
        if self.mix.parts.iter().any(|m| self.same(state, m.state)) { self.like(p, state) } else { state }
    }
    /// What a tool that knows only the active block sets at `p`: mixed if it is made of that block.
    pub fn blend(&self, p: P, state: u32) -> u32 {
        if !self.plain() && self.same(state, self.active) { self.like(p, state) } else { state }
    }
    /// The blocks of an edit that are made of the active block, mixed; a gradient goes from one
    /// side of the edit to the other. Everything else in it stays.
    pub fn edit(&self, mut edit: Edit) -> Edit {
        if self.plain() {
            return edit;
        }
        let Some(b) = bounds(&edit) else { return edit };
        let lay = self.clone().within(b);
        let made = crate::tools::brush::parallel(&edit.sections, |s| {
            let mine: Vec<u32> = s.states.palette().iter().copied().filter(|s| self.same(*s, self.active)).collect();
            if mine.is_empty() {
                return None;
            }
            let mut all = [0u32; 4096];
            for i in s.mask.iter() {
                let old = s.states.get(i);
                all[i] = if mine.contains(&old) { lay.like(block_at(s.at, i), old) } else { old };
            }
            Some(Cells::pack(&all, &s.mask))
        });
        for (s, new) in edit.sections.iter_mut().zip(made) {
            s.states = new.unwrap_or_else(|| s.states.clone());
        }
        edit
    }
    /// The same for a clip that is held over the world: its mix moves with it.
    pub fn clip(&self, mut clip: crate::world::clip::Clip) -> crate::world::clip::Clip {
        clip.edit = self.edit(clip.edit);
        clip
    }
}
pub fn bounds(e: &Edit) -> Option<Bounds> {
    e.sections.iter().filter_map(|s| s.mask.iter().map(|i| block_at(s.at, i)).fold(None, |b: Option<Bounds>, p| Some(b.map_or(Bounds::of(p, p), |b| b.union(&Bounds::of(p, p)))))).reduce(|a, b| a.union(&b))
}
fn pick(parts: impl Iterator<Item = (u32, f32)> + Clone, v: f32) -> Option<u32> {
    let mut left = v * parts.clone().map(|p| p.1).sum::<f32>();
    let mut last = None;
    for (state, share) in parts {
        last = Some(state);
        if left < share {
            break;
        }
        left -= share;
    }
    last
}
/// Which part of all simplex values is below this one.
pub fn even(v: f32) -> f32 {
    static ALL: OnceLock<Vec<f32>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        let at = |i: i32, k: u64| f64::from(noise::white([i, 0, 0], k)) * 997.0;
        let mut all: Vec<f32> = (0..8192).map(|i| noise::simplex([at(i, 1), at(i, 2), at(i, 3)], 5)).collect();
        all.sort_unstable_by(f32::total_cmp);
        all
    });
    let i = all.partition_point(|a| *a < v).clamp(1, all.len() - 1);
    let part = ((v - all[i - 1]) / (all[i] - all[i - 1]).max(1e-9)).clamp(0.0, 1.0);
    (i as f32 - 1.0 + part) / (all.len() - 1) as f32
}
/// A 4x4 pattern of even steps on floors and on walls of both ways.
fn ordered(p: P) -> f32 {
    const PATTERN: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    let (a, b) = (p[0].wrapping_add(p[1]) & 3, p[0].wrapping_add(p[2]) & 3);
    (f32::from(PATTERN[a as usize][b as usize]) + 0.5) / 16.0
}

/// Mixes saved by name, in `mixes.json`.
#[derive(Clone, PartialEq, Debug)]
pub struct Saved {
    pub name: String,
    kept: Value,
}
impl Saved {
    pub fn mix(&self, states: &States) -> Option<Mix> {
        Mix::load(&self.kept, states)
    }
}
static SAVED: Mutex<Option<Vec<Saved>>> = Mutex::new(None);
fn file() -> std::path::PathBuf {
    config::dir().join("mixes.json")
}
/// All saved mixes, in the order they were saved.
pub fn saved() -> Vec<Saved> {
    SAVED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| {
        let Ok(bytes) = std::fs::read(file()) else { return Vec::new() };
        match serde_json::from_slice::<Vec<Value>>(&bytes) {
            Ok(all) => all.into_iter().filter_map(|v| Some(Saved { name: v["name"].as_str()?.to_owned(), kept: v })).collect(),
            Err(e) => {
                log::warn!("mixes.json is not readable ({e}): kept as mixes.json.bad");
                let _ = std::fs::rename(file(), file().with_extension("json.bad"));
                Vec::new()
            }
        }
    }).clone()
}
fn change(f: impl FnOnce(&mut Vec<Saved>)) {
    let mut all = saved();
    f(&mut all);
    let list: Vec<&Value> = all.iter().map(|s| &s.kept).collect();
    if let Err(e) = serde_json::to_vec_pretty(&list).map_err(|e| e.to_string()).and_then(|b| config::write(&file(), &b)) {
        crate::editor::say(format!("The mixes could not be saved: {e}"));
    }
    *SAVED.lock().unwrap_or_else(|e| e.into_inner()) = Some(all);
}
/// Saves a mix; one of the same name is replaced.
pub fn save(name: &str, mix: &Mix, states: &States) {
    let name = name.trim().to_owned();
    if name.is_empty() {
        return;
    }
    let mut kept = mix.save(states);
    kept["name"] = json!(name);
    change(|all| match all.iter_mut().find(|s| s.name == name) {
        Some(s) => s.kept = kept,
        None => all.push(Saved { name, kept }),
    });
}
pub fn rename(old: &str, new: &str) {
    let new = new.trim();
    if new.is_empty() || new == old {
        return;
    }
    if saved().iter().any(|s| s.name == new) {
        return crate::editor::say(format!("There is a mix named {new} already"));
    }
    change(|all| {
        if let Some(s) = all.iter_mut().find(|s| s.name == old) {
            s.kept["name"] = json!(new);
            s.name = new.to_owned();
        }
    });
}
pub fn delete(name: &str) {
    change(|all| all.retain(|s| s.name != name));
}

/// The blocks in hand in a window: click takes one, right click changes it, the wheel changes its
/// share, "+" and drops add. Below: how they are laid.
pub fn window(ui: &mut egui::Ui, cx: &mut Cx<'_>) {
    let id = ui.make_persistent_id("mix");
    let mut gone = None;
    let area = ui.horizontal_wrapped(|ui| {
        for i in 0..cx.mix.parts.len() {
            ui.push_id(i, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(SLOT + 8.0);
                    let r = widgets::block(ui, cx.states, cx.mix.parts[i].state, SLOT);
                    if i == cx.mix.chosen {
                        ui.painter().rect_stroke(r.rect, 4.0, egui::Stroke::new(2.0, crate::editor::theme::now().accent), egui::StrokeKind::Outside);
                    }
                    if r.clicked() {
                        cx.mix.choose(i, cx.active);
                    }
                    let mut state = cx.mix.parts[i].state;
                    widgets::menu(&r, cx.states, &mut state, |ui, _| {
                        if ui.button("Remove").clicked() {
                            gone = Some(i);
                            ui.close();
                        }
                    });
                    if state != cx.mix.parts[i].state {
                        cx.mix.choose(i, cx.active);
                        *cx.active = state;
                        cx.mix.follow(state);
                    }
                    if r.hovered() {
                        // The window must not scroll meanwhile.
                        let by = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta).y);
                        cx.mix.shift(i, by / 200.0);
                    }
                    r.hint("Click to take it in hand, right click to change or remove it, scroll to change its share");
                    ui.label(egui::RichText::new(format!("{:.0}%", cx.mix.percent(i))).small());
                });
            });
        }
        if form::small(ui, "add", "Add a block", "Two or more blocks are laid together by their shares").clicked() {
            widgets::choose(id);
        }
    });
    if let Some(i) = gone {
        cx.mix.remove(i, cx.active);
    }
    let new = widgets::chosen(id).into_iter().chain(widgets::dropped(ui, &area.response.interact(egui::Sense::hover())).into_iter().flat_map(|d| d.0));
    for s in new.collect::<Vec<_>>() {
        cx.mix.add(s, cx.active);
    }
    if !cx.mix.on() {
        return;
    }
    cx.mix.options(ui);
    ui.horizontal_wrapped(|ui| {
        if ui.button("One block").hint("Keeps the block in hand and drops the others").clicked() {
            cx.mix.only();
        }
    });
    save_row(ui, cx);
}
/// "Save mix" with a field for its name.
pub fn save_row(ui: &mut egui::Ui, cx: &mut Cx<'_>) {
    let id = egui::Id::unique("buildedit mix name");
    // Until something is typed the name follows the blocks.
    let mut name: String = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| suggested(cx.mix, cx.states));
    ui.horizontal(|ui| {
        let wide = (form::room(ui) - 84.0).max(60.0);
        let field = form::line(ui, "mix name", egui::TextEdit::singleline(&mut name).hint_text("Name"), wide).hint("The name of this mix in the palette.");
        if field.changed() {
            ui.data_mut(|d| d.insert_temp(id, name.clone()));
        }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let r = form::quiet(ui, "Save mix").hint("Keeps the blocks, their shares and how they are laid. The mix is a group in the palette then.");
        if (r.clicked() || enter) && !name.trim().is_empty() {
            save(&name, cx.mix, cx.states);
            crate::editor::say(format!("Saved {}", name.trim()));
            ui.data_mut(|d| d.remove::<String>(id));
        }
    });
}
/// "Stone and andesite".
fn suggested(mix: &Mix, states: &States) -> String {
    let names: Vec<String> = mix.parts.iter().take(2).map(|p| widgets::name(states, p.state)).collect();
    names.join(" and ")
}
/// The saved mixes as groups of the palette: a click on the name takes the whole mix, one on a
/// block only this block.
pub fn palette(ui: &mut egui::Ui, cx: &mut Cx<'_>) {
    for s in saved() {
        let Some(mix) = s.mix(cx.states) else { continue };
        ui.push_id(("mix", &s.name), |ui| {
            let r = crate::panels::palette::head(ui, &s.name, |_| {});
            if r.drag_started() || r.dragged() {
                r.dnd_set_drag_payload(widgets::Dragged(mix.parts.iter().map(|p| p.state).collect()));
            }
            if r.clicked() {
                cx.mix.take(mix.clone(), cx.active);
            }
            r.hint(format!("A mix, laid {}. Click to take it in hand, right click for more", mix.way.words())).context_menu(|ui| {
                if ui.button("Use this mix").clicked() {
                    cx.mix.take(mix.clone(), cx.active);
                    ui.close();
                }
                if ui.button("Replace by the chosen mix").clicked() {
                    save(&s.name, cx.mix, cx.states);
                    ui.close();
                }
                let id = ui.scope_id().with("rename");
                let mut name: String = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| s.name.clone());
                let field = form::line(ui, "new mix name", egui::TextEdit::singleline(&mut name).hint_text("Name"), 180.0);
                if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    rename(&s.name, &name);
                    ui.close();
                }
                ui.data_mut(|d| d.insert_temp(id, name));
                if ui.button("Delete mix").clicked() {
                    delete(&s.name);
                    ui.close();
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (i, p) in mix.parts.iter().enumerate() {
                    let (r, mut state) = (widgets::block(ui, cx.states, p.state, SLOT), p.state);
                    widgets::menu(&r, cx.states, &mut state, |_, _| {});
                    if state != p.state {
                        let mut new = mix.clone();
                        new.parts[i].state = state;
                        save(&s.name, &new, cx.states);
                    }
                    if r.hint(format!("{:.0}% of this mix", mix.percent(i))).clicked() {
                        *cx.active = p.state;
                    }
                }
            });
        });
    }
}

/// `/buildedit mix chance|patches|gradient ... stone=3 andesite=1`: blocks with shares and options
/// (`along=up`, `border=soft`, `width=0.5`, `size=6`, `seed=1`, `save=name`), for tests.
pub fn command(words: &[&str], mix: &mut Mix, active: &mut u32, states: &States) -> Result<(), String> {
    let (mut kept, mut parts, mut name) = (serde_json::Map::new(), Vec::new(), None);
    match words {
        ["rename", old, new] => {
            rename(old, new);
            log::info!("mixes: {:?}", saved().iter().map(|s| &s.name).collect::<Vec<_>>());
            return Ok(());
        }
        ["delete", old] => {
            delete(old);
            log::info!("mixes: {:?}", saved().iter().map(|s| &s.name).collect::<Vec<_>>());
            return Ok(());
        }
        _ => {}
    }
    for w in words {
        // Properties have an "=" too.
        let (k, v) = w.rsplit_once('=').filter(|(_, v)| !v.ends_with(']')).unwrap_or((w, "1"));
        let share = || v.parse::<f64>().map_err(|_| format!("{w}: no number"));
        match k {
            "along" | "border" => _ = kept.insert(k.into(), json!(v)),
            "width" | "size" | "seed" => _ = kept.insert(k.into(), if k == "seed" { json!(noise::seed_of(v)) } else { json!(share()?) }),
            "save" => name = Some(v),
            _ if Way::ALL.iter().any(|a| a.name().eq_ignore_ascii_case(k)) => _ = kept.insert("way".into(), json!(k)),
            _ => {
                states.parse(k).ok_or_else(|| format!("no block {k}"))?;
                parts.push(json!({ "block": k, "share": share()? }));
            }
        }
    }
    kept.insert("parts".into(), json!(parts));
    mix.take(Mix::load(&Value::Object(kept), states).ok_or("no blocks")?, active);
    if let Some(n) = name {
        save(n, mix, states);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::mask::Selection;
    use crate::world::states::sample;
    /// Air, stone, oak and birch stairs.
    fn lay(parts: &[(u32, f32)], f: impl FnOnce(&mut Mix)) -> Lay {
        let mut m = Mix { parts: parts.iter().map(|(state, share)| Part { state: *state, share: *share }).collect(), ..Default::default() };
        f(&mut m);
        Lay::new(&m, parts[0].0, &Arc::new(sample()))
    }
    fn count(l: &Lay, state: u32) -> f32 {
        let all = (0..32 * 32 * 32).filter(|i| l.at([i % 32 * 3, i / 32 % 32, i / 1024 * 5]) == state).count();
        all as f32 / 32768.0
    }
    #[test]
    fn a_preset_brings_its_blocks() {
        let s = sample();
        let part = |state, share| Part { state, share };
        let mine = Mix { parts: vec![part(1, 1.0), part(2, 3.0)], way: Way::Patches, size: 9.0, ..Default::default() };
        let kept = mine.in_preset(json!({ "radius": 5 }), &s);
        let (mut now, mut active) = (Mix::default(), 3);
        now.follow(active);
        // One saved with a single block, or by an older version, changes nothing here.
        now.from_preset(&now.in_preset(json!({ "radius": 5 }), &s), &mut active, &s);
        assert_eq!((now.parts.len(), active), (1, 3));
        now.from_preset(&kept, &mut active, &s);
        assert_eq!((now.parts.clone(), now.way, now.size, active, kept["radius"].as_i64()), (mine.parts.clone(), mine.way, mine.size, 1, Some(5)));
        assert_eq!(mine.in_preset(Value::Null, &s), Value::Null);
    }
    #[test]
    fn shares_hold_in_every_way() {
        for way in Way::ALL {
            for border in Border::ALL {
                for width in [0.3, 1.0] {
                    let l = lay(&[(1, 6.0), (2, 3.0), (3, 1.0)], |m| (m.way, m.border, m.width) = (*way, *border, width)).within(Bounds::of([0; 3], [95, 31, 159]));
                    for (state, share) in [(1, 0.6), (2, 0.3), (3, 0.1)] {
                        let is = count(&l, state);
                        assert!((is - share).abs() < 0.05, "{way:?} {border:?} {width}: {state} is {is}, not {share}");
                    }
                }
            }
        }
    }
    #[test]
    fn a_gradient_goes_from_the_first_block_to_the_last() {
        let box_ = Selection::of_box(Bounds::of([-5, 60, 3], [40, 79, 9]));
        for (along, first, last) in [(Along::Up, [0, 60, 5], [0, 79, 5]), (Along::Down, [0, 79, 5], [0, 60, 5]), (Along::West, [40, 70, 5], [-5, 70, 5]), (Along::North, [0, 70, 9], [0, 70, 3])] {
            let l = lay(&[(1, 1.0), (2, 1.0)], |m| (m.way, m.along, m.border) = (Way::Gradient, along, Border::Dithered));
            let e = l.edit(Edit::fill("", &box_, 1));
            let at = |p: P| e.sections.iter().find(|s| s.at == crate::world::section_of(p)).map(|s| s.states.get(crate::world::index_in(p)));
            assert_eq!([at(first), at(last)], [Some(1), Some(2)], "{along:?}");
            assert_eq!(e.blocks(), box_.count());
        }
    }
    #[test]
    fn stairs_stay_stairs_and_others_stay_what_they_are() {
        let s = sample();
        let oak = s.parse("oak_stairs[facing=south,half=top]").unwrap();
        let birch = s.parse("birch_stairs[facing=south,half=top]").unwrap();
        // The active stairs look north; those of the tool look south.
        let l = lay(&[(3, 1.0), (7, 1.0), (1, 1.0)], |_| ());
        let all: std::collections::HashSet<u32> = (0..500).map(|x| l.like([x, 0, 0], oak)).collect();
        assert_eq!(all, [oak, birch].into(), "stone has no stairs here and is left out");
        let mut b = crate::world::edit::Builder::default();
        (0..64).for_each(|x| b.set([x, 0, 0], if x < 32 { oak } else { 1 }));
        // Stone is not made of oak.
        let l = lay(&[(3, 1.0), (7, 1.0)], |_| ());
        let e = l.edit(b.finish(""));
        assert!(e.sections.iter().all(|s| s.states.palette().iter().all(|s| [oak, birch, 1].contains(s))));
        assert_eq!(e.sections.iter().map(|s| s.mask.iter().filter(|i| s.states.get(*i) == 1).count()).sum::<usize>(), 32);
    }
    #[test]
    fn the_active_block_and_the_chosen_part_are_one() {
        let (mut m, mut active) = (Mix::default(), 1);
        m.follow(active);
        m.add(3, &mut active);
        m.add(7, &mut active);
        assert_eq!((active, m.chosen, m.parts.len(), m.percent(0).round()), (7, 2, 3, 33.0));
        m.remove(0, &mut active);
        assert_eq!((active, m.chosen), (7, 1));
        m.remove(1, &mut active);
        assert_eq!((active, m.chosen), (3, 0));
        m.remove(0, &mut active);
        assert_eq!(m.parts.len(), 1);
        m.follow(2);
        assert_eq!(m.parts[0].state, 2);
        assert!(!m.on() && Lay::new(&m, 2, &Arc::new(sample())).plain());
        // Shares of nothing: the block in hand.
        assert_eq!(lay(&[(1, 0.0), (2, f32::NAN)], |_| ()).at([5; 3]), 1);
    }
    #[test]
    fn a_saved_mix_comes_back() {
        let s = sample();
        let (mut m, mut active) = (Mix::default(), 1);
        command(&["patches", "along=east", "border=dithered", "width=0.25", "size=9", "seed=44", "oak_stairs[facing=south,half=top]=3", "stone"], &mut m, &mut active, &s).unwrap();
        assert_eq!((m.way, m.along, m.border, m.size, m.seed, m.parts[0].share, m.parts[1]), (Way::Patches, Along::East, Border::Dithered, 9.0, 44, 3.0, Part { state: 1, share: 1.0 }));
        assert_eq!(Some((m.clone(), active)), Mix::load(&m.save(&s), &s).map(|n| (n, s.parse("oak_stairs[facing=south,half=top]").unwrap())));
        assert!(command(&["nothing=2"], &mut m, &mut active, &s).is_err());
        assert_eq!(Mix::load(&json!({ "parts": [{ "block": "gone" }] }), &s), None);
    }
    #[test]
    fn a_million_blocks_are_quick() {
        let at = Selection::of_box(Bounds::of([0, 0, 0], [159, 159, 159]));
        let l = lay(&[(1, 1.0), (2, 1.0)], |m| m.way = Way::Patches);
        let t = std::time::Instant::now();
        l.edit(Edit::fill("", &at, 1));
        println!("MS four million blocks in patches: {:.0}", t.elapsed().as_secs_f64() * 1000.0);
    }
}
