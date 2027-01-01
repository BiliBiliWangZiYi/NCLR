//! Selection tools: box, magic, freehand, lasso; and what they share.
pub mod box_select;
mod freehand;
mod lasso;
mod magic;
pub mod ops;
pub mod popup;

use crate::api::Cx;
use crate::world::blocks::Reader;
use crate::world::mask::{Join, Mask, Selection};
use crate::world::block_at;

pub fn all() -> Vec<Box<dyn crate::api::Tool>> {
    vec![Box::new(box_select::BoxSelect::default()), Box::<magic::Magic>::default(), Box::<freehand::Freehand>::default(), Box::<lasso::Lasso>::default()]
}

pub fn joins(ui: &mut egui::Ui, join: &mut Join) {
    use Join::{Add, Intersect, Replace, Subtract};
    crate::editor::form::pick(ui, "Old selection", join, &[(Add, "Add to it"), (Subtract, "Take from it"), (Replace, "Replace it"), (Intersect, "Keep overlap")]);
}
/// Joins what a tool has found, as far as the tool mask lets it through.
pub fn join(cx: &mut Cx<'_>, found: Selection, how: Join) {
    let found = masked(cx, found);
    cx.selection.join(found, how);
}
/// Only the blocks that `keep` lets through.
pub fn only(cx: &mut Cx<'_>, found: Selection, keep: impl Fn(u32) -> bool) -> Selection {
    let Some(b) = found.bounds() else { return found };
    let blocks = cx.game.snapshot(b);
    let mut reader = Reader::new(&*blocks);
    let mut out = Selection::default();
    for (s, m) in found.sections() {
        let mut kept = Mask::EMPTY;
        m.iter().filter(|&i| keep(reader.get(block_at(s, i)))).for_each(|i| kept.set(i, true));
        out.put(s, kept);
    }
    out
}
pub fn masked(cx: &mut Cx<'_>, found: Selection) -> Selection {
    let (Some(mask), Some(b)) = (cx.mask.clone(), found.bounds()) else { return found };
    let blocks = cx.game.snapshot(crate::world::Bounds { min: b.min.map(|v| v - 16), max: b.max.map(|v| v + 16) });
    let mut reader = Reader::new(&*blocks);
    let mut out = Selection::default();
    for (s, m) in found.sections() {
        let mut kept = Mask::EMPTY;
        m.iter().filter(|&i| mask.test(&mut reader, cx.states, block_at(s, i))).for_each(|i| kept.set(i, true));
        out.put(s, kept);
    }
    out
}
