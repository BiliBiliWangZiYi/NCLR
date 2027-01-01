//! Modelling: bodies and surfaces through points. Points are set as for a path; those of the
//! curved surfaces stand in rows.
use crate::editor::form::Hint;
use crate::editor::{form, theme};
use super::curve::Curve;
use super::points::Points;
use super::{Later, commit, ghost_of, question, surface};
use crate::api::{Cx, Ghost, Line, Overlay, Pointer, Tool};
use crate::tools::keep::{Keep, Keeper, choices};
use crate::world::clip::Clip;
use crate::world::edit::Edit;
use crate::world::mask::Selection;
use egui::{Key, Modifiers};
use glam::DVec3;
use serde_json::Value;

choices! {
    pub enum Form {
        Hull = "Convex hull" => "Wrapped",
        Strip = "Triangle strip" => "Band",
        Fan = "Triangle fan" => "Fan",
        Flat = "Flat surface" => "Flat",
        CatmullRom = "Catmull-Rom surface" => "Curved",
        Bezier = "Bezier surface" => "Curved, softer",
        Smart = "Smart surface" => "Automatic",
    }
}
impl Form {
    fn rows(self) -> bool {
        matches!(self, Form::Flat | Form::CatmullRom | Form::Bezier)
    }
    fn loops(self) -> bool {
        !matches!(self, Form::Hull | Form::Smart)
    }
}
#[derive(Clone, Default, PartialEq, Debug)]
struct Extra {
    row: i32,
}
#[derive(Clone, Debug)]
struct Options {
    form: Form,
    looped: bool,
    offset: bool,
    keep: bool,
    extend: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self { form: Form::Hull, looped: false, offset: false, keep: false, extend: false }
    }
}
impl Keep for Options {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("shape", &mut self.form);
        k.field("looped", &mut self.looped);
        k.field("offset_target", &mut self.offset);
        k.field("keep_existing", &mut self.keep);
        k.field("extend_to_ground", &mut self.extend);
    }
}
#[derive(Default)]
pub struct Modelling {
    o: Options,
    points: Points<Extra>,
    /// The row new points go into.
    row: i32,
    made: Later<Clip>,
    /// Why nothing is made of the points.
    trouble: Option<String>,
}
/// The points of each row, by its number.
fn rows(points: &[(DVec3, i32)]) -> Vec<Vec<DVec3>> {
    let mut all: std::collections::BTreeMap<i32, Vec<DVec3>> = Default::default();
    points.iter().for_each(|(p, r)| all.entry(*r).or_default().push(*p));
    all.into_values().collect()
}
fn blocks(o: &Options, points: &[(DVec3, i32)]) -> Selection {
    let mut out = Selection::default();
    let at: Vec<DVec3> = points.iter().map(|p| p.0).collect();
    // A Bezier surface only bends towards its middle points.
    if o.form != Form::Bezier || at.len() < 3 {
        at.iter().for_each(|p| out.insert(p.floor().as_ivec3().to_array()));
    }
    match o.form {
        Form::Hull => return crate::world::shape::hull(&out).unwrap_or(out),
        Form::Smart => surface::smart(&at, &mut out),
        _ if at.len() == 2 => surface::line(at[0], at[1], &mut out),
        Form::Strip => {
            let n = at.len();
            let last = if o.looped && n > 3 { n } else { n.saturating_sub(2) };
            (0..last).for_each(|i| surface::triangle(at[i], at[(i + 1) % n], at[(i + 2) % n], &mut out));
        }
        Form::Fan => {
            (1..at.len().saturating_sub(1)).for_each(|i| surface::triangle(at[0], at[i], at[i + 1], &mut out));
            if o.looped && at.len() > 3 {
                surface::triangle(at[0], at[at.len() - 1], at[1], &mut out);
            }
        }
        Form::Flat => surface::patch(&rows(points), Curve::Dda, o.looped, &mut out),
        Form::CatmullRom => surface::patch(&rows(points), Curve::CatmullRom, o.looped, &mut out),
        Form::Bezier => surface::patch(&rows(points), Curve::Bezier, o.looped, &mut out),
    }
    out
}
impl Modelling {
    fn asked(&self, cx: &Cx<'_>) -> (u64, impl FnOnce() -> Edit + Send + 'static) {
        let points: Vec<(DVec3, i32)> = self.points.all.iter().map(|p| (p.at, p.more.row)).collect();
        let (o, lay) = (self.o.clone(), cx.lay());
        (question(&(&o, &points, &lay)), move || lay.edit(Edit::fill("", &blocks(&o, &points), lay.active())))
    }
    /// The points are too far apart for a surface.
    fn too_large(&self) -> Option<String> {
        let at = || self.points.all.iter().map(|p| p.at);
        let d = at().fold(DVec3::NEG_INFINITY, DVec3::max) - at().fold(DVec3::INFINITY, DVec3::min);
        crate::editor::too_large(if self.points.all.is_empty() { 0.0 } else { d.x * d.y + d.y * d.z + d.z * d.x + d.element_sum() }, crate::tuning::build::SURFACE_BLOCKS)
    }
    fn update(&mut self, cx: &mut Cx<'_>) {
        self.trouble = self.too_large();
        if self.trouble.is_some() {
            return;
        }
        let (q, make) = self.asked(cx);
        self.made.ask(q, false, move || ghost_of(make()));
    }
    fn place(&mut self, cx: &mut Cx<'_>, keep: bool) {
        if self.points.all.is_empty() {
            return;
        }
        if let Some(why) = self.too_large() {
            return crate::editor::say(why);
        }
        let (q, make) = self.asked(cx);
        let edit = match self.made.now().filter(|_| self.made.is(q)) {
            Some(c) => c.edit.clone(),
            None => make(),
        };
        // Too few for a surface: then it only puts them away.
        if !keep && self.points.all.len() < 3 && edit.blocks() == 0 {
            return self.points.clear();
        }
        let lay = Some(cx.lay());
        if commit(cx, "Modelling", edit, self.o.keep, self.o.extend, lay) {
            if keep {
                self.points.kept(cx.history.runs);
            } else {
                self.points.placed(cx.history.runs);
                self.row = 0;
            }
        }
    }
    /// A point that was just added belongs to the row in hand.
    fn enlist(&mut self, before: usize) {
        if self.points.all.len() == before + 1 && let Some(p) = self.points.selected.and_then(|i| self.points.all.get_mut(i)) {
            p.more.row = self.row;
        }
    }
}
impl Tool for Modelling {
    fn id(&self) -> &'static str {
        "modelling"
    }
    fn describe(&self) -> crate::api::About {
        crate::api::About { what: "Spans a surface between points, for sails, tents and curved roofs.", verb: "Set a point", hands: &[("use", "Click to add a point, drag one to move it")] }
    }
    fn name(&self) -> &'static str {
        "Modelling"
    }
    fn settings(&self) -> Value {
        Keeper::save(&mut self.o.clone())
    }
    fn set_settings(&mut self, v: &Value) {
        Keeper::load(&mut self.o, v);
    }
    fn each_frame(&mut self, cx: &mut Cx<'_>) {
        self.points.settle(cx.history);
    }
    fn clicks(&self) -> bool {
        true
    }
    fn pressed(&mut self, key: Key, m: Modifiers, cx: &mut Cx<'_>) -> bool {
        if key == Key::Enter && !self.points.all.is_empty() {
            if !self.points.enough() {
                self.place(cx, false);
            }
            return true;
        }
        let before = self.points.all.len();
        let used = self.points.pressed(key, m, cx);
        if key == Key::E {
            self.enlist(before);
        }
        used
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let o = &mut self.o;
        o.form.combo(ui, "Surface");
        ui.add_enabled_ui(o.form.loops(), |ui| form::check(ui, &mut o.looped, "Close the ring"));
        if self.o.form.rows() {
            form::row(ui, "New points in line", |ui| {
                form::Number::new(&mut self.row, i32::MIN..=i32::MAX, "Row").bare(ui, ui.scope_id().with("row"), 90.0);
                if ui.button("New line").clicked() {
                    self.row = self.points.all.iter().map(|p| p.more.row.saturating_add(1)).max().unwrap_or(0);
                    // After the last point, so its order in the row is as clicked.
                    self.points.select(None);
                }
            });
        }
        if let Some(i) = self.points.options(ui)
            && self.o.form.rows()
        {
            let mut row = self.points.all[i].more.row;
            if form::numbers(ui, "Line", std::slice::from_mut(&mut row), i32::MIN..=i32::MAX, 0.05) {
                self.points.change();
                self.points.all[i].more.row = row;
            }
        }
        let o = &mut self.o;
        let state = form::on(&[(o.offset, "Beside blocks"), (o.keep, "Only empty space"), (o.extend, "To the ground")], "Standard");
        form::group_with(ui, "Placing", &state, false, |ui| {
            form::check(ui, &mut o.offset, "Points beside blocks").hint("A point goes in front of the block you click, not into it.");
            form::check(ui, &mut o.keep, "Keep existing blocks").hint("Leaves the blocks that are there and fills only air.");
            form::check(ui, &mut o.extend, "Extend to ground");
        });
        self.update(cx);
        if let Some(t) = &self.trouble {
            form::problem(ui, t);
        }
        ui.add_enabled_ui(!self.points.all.is_empty() && !cx.history.busy, |ui| {
            ui.add_space(theme::GAP);
            ui.horizontal_wrapped(|ui| {
                if form::primary(ui, true, "Place", "confirm").clicked() {
                    self.place(cx, false);
                }
                if ui.button("Place and keep").hint("Places it and keeps the points, to change them and place it again.").clicked() {
                    self.place(cx, true);
                }
            });
        });
    }
    fn pointer(&mut self, mut e: Pointer, cx: &mut Cx<'_>) {
        if let Some(h) = e.hit.as_mut().filter(|_| self.o.offset) {
            h.pos = std::array::from_fn(|i| h.pos[i] + h.face[i]);
        }
        let (before, selected) = (self.points.all.len(), self.points.selected);
        self.points.pointer(&e);
        self.enlist(before);
        // Who takes a point goes on in its row.
        if self.points.selected != selected && let Some(p) = self.points.selected.and_then(|i| self.points.all.get(i)) {
            self.row = p.more.row;
        }
        self.update(cx);
    }
    fn draw(&self, out: &mut Overlay) {
        if let Some(clip) = self.made.now().filter(|c| self.trouble.is_none() && !c.edit.sections.is_empty() && !self.points.all.is_empty()) {
            out.ghosts.push(Ghost::new(clip, [0; 3]));
        }
        if self.o.form.rows() {
            const COLORS: [[u8; 4]; 4] = [[255, 150, 90, 255], [110, 220, 130, 255], [110, 180, 255, 255], [230, 130, 230, 255]];
            let points: Vec<(DVec3, i32)> = self.points.all.iter().map(|p| (p.at, p.more.row)).collect();
            for (i, r) in rows(&points).iter().enumerate() {
                out.lines.extend(r.windows(2).map(|w| Line { from: w[0].to_array(), to: w[1].to_array(), rgba: COLORS[i % 4], width: -2.0 }));
            }
        }
        self.points.draw(out);
    }
}
