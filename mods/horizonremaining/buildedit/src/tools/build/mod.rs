//! Tools that add something new: shapes, paths, stamps, text, scripts, rulers.
mod annotation;
pub mod browse;
mod curve;
pub mod fetch;
mod fine;
mod fonts;
mod typeface;
mod letters;
mod modelling;
mod modify;
mod path;
pub mod points;
mod ruler;
pub mod script;
mod shape;
mod solids;
mod stamp;
mod surface;
mod text;

use crate::api::{Cx, Lay};
use crate::world::blocks::{Blocks, Reader};
use crate::world::clip::Clip;
use crate::world::edit::{Builder, Edit};
use crate::world::states::is;
use crate::world::{Bounds, block_at};
use std::sync::{Arc, Mutex};

pub fn all() -> Vec<Box<dyn crate::api::Tool>> {
    vec![Box::<shape::ShapeTool>::default(), Box::<path::Path>::default(), Box::<crate::tools::brush::Brushed<script::Script>>::default(), Box::<stamp::StampTool>::default(), Box::<text::Text>::default(), Box::<modelling::Modelling>::default(), Box::<modify::Modify>::default(), Box::<ruler::Ruler>::default(), Box::<annotation::Annotation>::default()]
}

/// The newest result of something slow, worked out on a thread of its own when its question
/// changes. Until then the one before is shown.
pub struct Later<T> {
    have: Option<(u64, Arc<T>)>,
    doing: Option<(u64, Arc<Mutex<Option<T>>>)>,
}
impl<T> Default for Later<T> {
    fn default() -> Self {
        Self { have: None, doing: None }
    }
}
impl<T: Send + 'static> Later<T> {
    /// `f` is asked again when `question` changes; at once if that is `quick`.
    pub fn ask(&mut self, question: u64, quick: bool, f: impl FnOnce() -> T + Send + 'static) -> Option<Arc<T>> {
        if let Some((q, to)) = &self.doing {
            let done = to.lock().unwrap_or_else(|e| e.into_inner()).take();
            if done.is_some() || Arc::strong_count(to) == 1 {
                if let Some(d) = done {
                    self.have = Some((*q, Arc::new(d)));
                }
                self.doing = None;
            }
        }
        if self.have.as_ref().is_none_or(|h| h.0 != question) && self.doing.is_none() {
            if quick {
                self.have = Some((question, Arc::new(f())));
            } else {
                let to = Arc::new(Mutex::new(None));
                self.doing = Some((question, to.clone()));
                std::thread::spawn(move || {
                    let done = f();
                    *to.lock().unwrap_or_else(|e| e.into_inner()) = Some(done);
                });
            }
        }
        self.now()
    }
    /// It still works on a question.
    pub fn busy(&self) -> bool {
        self.doing.as_ref().is_some_and(|(_, to)| Arc::strong_count(to) > 1)
    }
    /// Takes an answer that has come, without a new question.
    pub fn look(&mut self) -> Option<Arc<T>> {
        if let Some((q, to)) = &self.doing {
            let done = to.lock().unwrap_or_else(|e| e.into_inner()).take();
            if let Some(d) = done {
                self.have = Some((*q, Arc::new(d)));
                self.doing = None;
            }
        }
        self.now()
    }
    pub fn now(&self) -> Option<Arc<T>> {
        self.have.as_ref().map(|h| h.1.clone())
    }
    /// What it has is the answer to `question`.
    pub fn is(&self, question: u64) -> bool {
        self.have.as_ref().is_some_and(|h| h.0 == question)
    }
}
/// A number for a question made of anything that can be printed.
pub fn question(of: &impl std::fmt::Debug) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    format!("{of:?}").hash(&mut h);
    h.finish()
}
/// An edit in world coordinates as a ghost shows it.
pub fn ghost_of(edit: Edit) -> Clip {
    let b = edit.sections.iter().map(|s| crate::world::Bounds { min: s.at, max: s.at }).reduce(|a, b| a.union(&b));
    Clip { size: b.map_or([1; 3], |b| b.size().map(|n| n * 16)), edit, entities: vec![], biomes: None }
}

/// Writes blocks worked out before into the world: within the selection and the tool mask, only
/// into air if `keep`, down to the ground if `extend` (mixed as `lay`).
pub fn commit(cx: &mut Cx<'_>, name: &str, edit: Edit, keep: bool, extend: bool, lay: Option<Lay>) -> bool {
    let parts = edit.sections.iter().map(|s| Bounds { min: s.at.map(|v| v * 16 - 16), max: s.at.map(|v| v * 16 + 31) });
    let Some(b) = parts.reduce(|a, b| a.union(&b)) else { return false };
    commit_with(cx, name, b, keep, extend, true, lay, move |_| edit)
}
/// The same with an edit that is worked out on the history's thread, within `b`; `masked`: the
/// tool mask asks each block.
pub fn commit_with(cx: &mut Cx<'_>, name: &str, mut b: Bounds, keep: bool, extend: bool, masked: bool, lay: Option<Lay>, work: impl FnOnce(&dyn Blocks) -> Edit + Send + 'static) -> bool {
    if !cx.history.free() {
        return false;
    }
    if extend {
        b.min[1] = -2048;
    }
    let (states, mask, name) = (cx.states.clone(), cx.mask.clone().filter(|_| masked), name.to_owned());
    let selection = (!cx.selection.is_empty()).then(|| cx.selection.clone());
    let blocks = cx.game.snapshot(b);
    cx.history.compute(blocks, cx.dimension, move |blocks| {
        let edit = work(blocks);
        let edit = if extend { crate::placement::extended(edit, blocks, &states, lay.as_ref()) } else { edit };
        let (mut out, mut reader) = (Builder::default(), Reader::new(blocks));
        for s in &edit.sections {
            for i in s.mask.iter() {
                let p = block_at(s.at, i);
                // Grass and the like give way.
                let on = selection.as_ref().is_none_or(|s| s.contains(p)) && (!keep || states.is(reader.get(p), is::AIR | is::REPLACEABLE)) && mask.as_ref().is_none_or(|m| m.test(&mut reader, &states, p));
                if on {
                    out.set(p, s.states.get(i));
                }
            }
        }
        let tiles = edit.tiles.into_iter().filter(|t| out.get(t.pos).is_some()).collect();
        Edit { tiles, ..out.finish(&name) }
    });
    true
}
