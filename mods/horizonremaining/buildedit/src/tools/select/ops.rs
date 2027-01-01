//! The Select menu, and "Fix lighting/Data" of the Operations.
use crate::editor::form::Hint;
use crate::editor::form;
use crate::api::{BlockMask, Cx, Operation};
use crate::panels::masks::Masks;
use crate::placement::Placement;
use crate::world::block_at;
use crate::world::blocks::Reader;
use crate::world::edit::Edit;
use crate::world::history::{Job, send};
use crate::world::mask::{Join, Mask, Selection};
use crate::world::{Bounds, shape};
use std::path::PathBuf;
use std::sync::Arc;

pub fn all() -> Vec<Box<dyn Operation>> {
    vec![
        Box::new(Clear),
        Box::new(Move),
        Box::<Filter>::default(),
        Box::new(Grow { more: true, by: 1 }),
        Box::new(Grow { more: false, by: 1 }),
        Box::new(Distort { radius: 8.0, distance: 3.0, seed: 0 }),
        Box::new(Smooth { deviation: 1.5, threshold: 0.5 }),
        Box::new(Box_),
        Box::new(Hull),
        Box::<Keep>::default(),
        Box::new(Fix),
    ]
}
fn said(cx: &mut Cx<'_>, text: impl Into<String>) {
    cx.history.notice = Some(text.into());
}
/// The new selection, or why there is none.
fn put(cx: &mut Cx<'_>, new: Option<Selection>) {
    match new {
        Some(s) => cx.selection.join(s, Join::Replace),
        None if cx.selection.is_empty() => said(cx, "Nothing is selected"),
        None => said(cx, "Too large: this would take minutes. Make the selection or the number smaller."),
    }
}

struct Clear;
impl Operation for Clear {
    fn id(&self) -> &'static str {
        "select_clear"
    }
    fn describe(&self) -> &'static str {
        "Lets the selection go. The blocks stay as they are."
    }
    fn name(&self) -> &'static str {
        "Deselect"
    }
    fn menu(&self) -> &'static str {
        "Select"
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        cx.selection.clear();
    }
}
struct Move;
impl Operation for Move {
    fn id(&self) -> &'static str {
        "select_move"
    }
    fn describe(&self) -> &'static str {
        "Moves only the selection, not its blocks. Use it to work on the place beside."
    }
    fn name(&self) -> &'static str {
        "Move selection"
    }
    fn menu(&self) -> &'static str {
        "Select"
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        *cx.placement = Placement::of_selection(cx.selection);
    }
}

/// Keeps the blocks a mask lets through.
#[derive(Default)]
struct Filter {
    /// The rules, made with the same buttons as a tool mask.
    rules: Option<Masks>,
    out: bool,
}
impl Operation for Filter {
    fn id(&self) -> &'static str {
        "select_filter"
    }
    fn describe(&self) -> &'static str {
        "Keeps only those selected blocks that a rule lets through, such as all stone at the surface."
    }
    fn name(&self) -> &'static str {
        "Filter"
    }
    fn menu(&self) -> &'static str {
        "Select"
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        form::across(ui, "Blocks that fit", &mut self.out, &[(false, "Keep only these"), (true, "Take these out")], None);
        self.rules.get_or_insert_with(|| Masks::of("", cx.states)).edit(ui, cx);
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        let text = self.rules.as_ref().map(Masks::text).unwrap_or_default();
        if text.is_empty() {
            return said(cx, "Choose a block or another rule first");
        }
        let mask: Arc<dyn BlockMask> = match crate::masks::parse(&text, cx.states) {
            Ok(m) => m,
            Err(e) => return said(cx, e),
        };
        let out = self.out;
        let Some(b) = cx.selection.bounds() else { return };
        let blocks = cx.game.snapshot(Bounds { min: b.min.map(|v| v - 16), max: b.max.map(|v| v + 16) });
        let mut read = Reader::new(&*blocks);
        let mut left = Selection::default();
        for (s, m) in cx.selection.sections() {
            let mut kept = Mask::EMPTY;
            m.iter().filter(|&i| mask.test(&mut read, cx.states, block_at(s, i)) != out).for_each(|i| kept.set(i, true));
            left.put(s, kept);
        }
        put(cx, Some(left));
    }
}

struct Grow {
    more: bool,
    by: i32,
}
impl Operation for Grow {
    fn id(&self) -> &'static str {
        if self.more { "select_expand" } else { "select_shrink" }
    }
    fn describe(&self) -> &'static str {
        if self.more { "Grows the selection by some blocks on every side." } else { "Takes some blocks off every side of the selection." }
    }
    fn name(&self) -> &'static str {
        if self.more { "Expand" } else { "Shrink" }
    }
    fn menu(&self) -> &'static str {
        "Select"
    }
    fn options(&mut self, ui: &mut egui::Ui, _: &mut Cx<'_>) {
        form::Number::new(&mut self.by, 1..=32, "Blocks").show(ui);
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        let new = if self.more { shape::expand(cx.selection, self.by) } else { shape::shrink(cx.selection, self.by) };
        put(cx, new);
    }
}
struct Distort {
    radius: f32,
    distance: f32,
    seed: u64,
}
impl Operation for Distort {
    fn id(&self) -> &'static str {
        "select_distort"
    }
    fn describe(&self) -> &'static str {
        "Bends the edge of the selection with noise, so that a fill does not end in a straight line."
    }
    fn name(&self) -> &'static str {
        "Distort"
    }
    fn menu(&self) -> &'static str {
        "Select"
    }
    fn options(&mut self, ui: &mut egui::Ui, _: &mut Cx<'_>) {
        form::Number::new(&mut self.radius, 1.0..=64.0, "Wave size").show(ui);
        form::Number::new(&mut self.distance, 0.0..=32.0, "Distance").show(ui);
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        self.seed += 1;
        let new = shape::distort(cx.selection, self.radius, self.distance, self.seed);
        put(cx, new);
    }
}
struct Smooth {
    deviation: f64,
    threshold: f32,
}
impl Operation for Smooth {
    fn id(&self) -> &'static str {
        "select_smooth"
    }
    fn describe(&self) -> &'static str {
        "Rounds the corners of the selection and drops loose single blocks."
    }
    fn name(&self) -> &'static str {
        "Smooth"
    }
    fn menu(&self) -> &'static str {
        "Select"
    }
    fn options(&mut self, ui: &mut egui::Ui, _: &mut Cx<'_>) {
        form::Number::new(&mut self.deviation, 0.3..=8.0, "Softness").show(ui);
        form::Number::new(&mut self.threshold, 0.05..=0.95, "Holds from").percent().least(0.01).most(0.99).show(ui);
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        let new = shape::smooth(cx.selection, self.deviation, self.threshold);
        put(cx, new);
    }
}
/// Nothing if the box is too large: two single blocks can lie so far apart that all between them
/// takes hours and all memory.
fn boxed(s: &Selection) -> Option<Selection> {
    s.bounds().filter(|b| !b.too_large()).map(Selection::of_box)
}
struct Box_;
impl Operation for Box_ {
    fn id(&self) -> &'static str {
        "select_bounding_box"
    }
    fn describe(&self) -> &'static str {
        "Grows the selection to the smallest box that holds all of it."
    }
    fn name(&self) -> &'static str {
        "Bounding box"
    }
    fn menu(&self) -> &'static str {
        "Select"
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        let new = boxed(cx.selection);
        put(cx, new);
    }
}
struct Hull;
impl Operation for Hull {
    fn id(&self) -> &'static str {
        "select_convex_hull"
    }
    fn describe(&self) -> &'static str {
        "Fills the hollows of the selection, as if a sheet were stretched round it."
    }
    fn name(&self) -> &'static str {
        "Convex hull"
    }
    fn menu(&self) -> &'static str {
        "Select"
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        let new = shape::hull(cx.selection);
        put(cx, new);
    }
}

/// Selections in files: `config/buildedit/selections/NAME.selection`.
#[derive(Default)]
struct Keep {
    name: String,
}
impl Keep {
    fn folder(cx: &mut Cx<'_>) -> PathBuf {
        cx.game.host().instance_dir().join("config").join("buildedit").join("selections")
    }
    fn save(&self, cx: &mut Cx<'_>) -> std::io::Result<()> {
        let folder = Self::folder(cx);
        std::fs::create_dir_all(&folder)?;
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        Edit::fill("selection", cx.selection, 1).write(&mut z)?;
        // Whole or not at all.
        let to = folder.join(format!("{}.selection", self.name.trim()));
        std::fs::write(to.with_extension("new"), z.finish()?)?;
        std::fs::rename(to.with_extension("new"), to)
    }
    fn load(cx: &mut Cx<'_>, name: &str) -> std::io::Result<()> {
        let bytes = std::fs::read(Self::folder(cx).join(format!("{name}.selection")))?;
        let edit = Edit::read(&mut flate2::read::ZlibDecoder::new(&bytes[..]))?;
        let mut out = Selection::default();
        edit.sections.into_iter().for_each(|s| out.put(s.at, s.mask));
        cx.selection.join(out, Join::Replace);
        Ok(())
    }
}
impl Operation for Keep {
    fn id(&self) -> &'static str {
        "select_save_load"
    }
    fn describe(&self) -> &'static str {
        "Keeps selections under a name, to come back to them later."
    }
    fn name(&self) -> &'static str {
        "Save / load"
    }
    fn menu(&self) -> &'static str {
        "Select"
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        ui.horizontal(|ui| {
            ui.label("Name");
            form::text(ui, "name", &mut self.name, "");
        });
        self.name.retain(|c| c.is_alphanumeric() || " -_".contains(c));
        let files = std::fs::read_dir(Self::folder(cx)).into_iter().flatten().flatten().map(|f| f.path());
        let mut names: Vec<String> = files.filter(|p| p.extension().is_some_and(|e| e == "selection")).filter_map(|p| Some(p.file_stem()?.to_str()?.to_owned())).collect();
        names.sort();
        for n in names {
            if ui.button(&n).hint("Load").clicked() {
                match Self::load(cx, &n) {
                    Ok(()) => self.name = n,
                    Err(e) => said(cx, format!("{n} could not be read: {e}")),
                }
            }
        }
        form::note(ui, "Run saves the selection under the name");
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        if self.name.trim().is_empty() || cx.selection.is_empty() {
            said(cx, "A name and a selection are needed");
        } else if let Err(e) = self.save(cx) {
            said(cx, format!("The selection could not be saved: {e}"));
        }
    }
}

struct Fix;
impl Operation for Fix {
    fn id(&self) -> &'static str {
        "fix_lighting"
    }
    fn describe(&self) -> &'static str {
        "Works out light anew and mends chests and signs in the selection. Use it when shadows look wrong."
    }
    fn name(&self) -> &'static str {
        "Fix lighting and data"
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        if !cx.selection.is_empty() {
            send(Job::Fix { at: cx.selection.clone(), dimension: cx.dimension.into() });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_box_round_two_far_blocks_is_refused() {
        let two = |far: i32| {
            let mut s = Selection::of_box(Bounds::of([0; 3], [0; 3]));
            s.join(Selection::of_box(Bounds::of([far, 9, far], [far, 9, far])), Join::Add);
            (boxed(&s).map(|s| s.count()), shape::hull(&s).is_some())
        };
        assert_eq!((two(9), two(20_000_000)), ((Some(1000), true), (None, false)));
    }
}
