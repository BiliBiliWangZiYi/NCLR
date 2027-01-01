//! What a selection, the clipboard or a blueprint is made of, as items to collect: pieces and stacks.
use crate::editor::form::Hint;
use crate::api::{Cx, Panel};
use crate::editor::{form, grouped, theme, widgets};
use crate::world::clip::Clip;
use crate::world::states::{States, is};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Default)]
enum Of {
    #[default]
    Selection,
    Clipboard,
    Blueprint,
}
/// The blueprint asked about last.
static BLUEPRINT: Mutex<Option<(String, Arc<Clip>)>> = Mutex::new(None);
static ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn blueprint(name: String, clip: Clip) {
    *BLUEPRINT.lock().unwrap_or_else(|e| e.into_inner()) = Some((name, Arc::new(clip)));
    ASKED.store(true, std::sync::atomic::Ordering::Relaxed);
    crate::editor::wish(crate::editor::Wish::Show("materials"));
}

/// The item a block is placed with, and how many of it a block takes: a door is one for two
/// blocks, a double slab two for one.
fn item(states: &States, state: u32) -> Option<(u32, u64)> {
    if states.is(state, is::AIR) {
        return None;
    }
    let (block, text) = (states.of(state)?, states.text(state));
    let has = |p: &str| text.contains(p);
    if has("half=upper") || has("part=head") || block.id.ends_with("piston_head") {
        return None;
    }
    let several = ["layers=", "candles=", "pickles=", "eggs=", "flower_amount=", "segment_amount="].iter().find_map(|p| text.split_once(p)?.1.split([',', ']']).next()?.parse().ok());
    let n = if has("type=double") { 2 } else { several.unwrap_or(1) };
    // Torches, signs and heads on walls are other blocks than the item's.
    let standing = (!block.item && block.id.contains("wall_")).then(|| states.block(&block.id.replacen("wall_", "", 1))).flatten();
    Some((standing.map_or(block.default, |b| b.default), n))
}
fn stacks(n: u64, of: u64) -> String {
    match (n / of, n % of) {
        (0, _) => String::new(),
        (s, 0) => format!("{} st", grouped(s)),
        (s, r) => format!("{} st + {r}", grouped(s)),
    }
}
fn items(states: &States, counts: HashMap<u32, u64>) -> Vec<(u32, u64)> {
    let mut all: HashMap<u32, u64> = HashMap::new();
    for (s, n) in counts {
        if let Some((s, each)) = item(states, s) {
            *all.entry(s).or_default() += n * each;
        }
    }
    let mut all: Vec<_> = all.into_iter().collect();
    all.sort_by_key(|(s, n)| (std::cmp::Reverse(*n), *s));
    all
}
fn count(clip: &Clip) -> HashMap<u32, u64> {
    let mut counts = HashMap::new();
    for s in &clip.edit.sections {
        s.mask.iter().for_each(|i| *counts.entry(s.states.get(i)).or_default() += 1);
    }
    counts
}

#[derive(Default)]
pub struct Materials {
    of: Of,
    /// What `found` was counted for.
    done: Option<u64>,
    coming: Option<Receiver<Vec<(u32, u64)>>>,
    found: Vec<(u32, u64)>,
}
impl Panel for Materials {
    fn id(&self) -> &'static str {
        "materials"
    }
    fn title(&self) -> &'static str {
        "Materials"
    }
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        if ASKED.swap(false, std::sync::atomic::Ordering::Relaxed) {
            self.of = Of::Blueprint;
        }
        let blueprint = BLUEPRINT.lock().unwrap_or_else(|e| e.into_inner()).clone();
        ui.horizontal(|ui| {
            form::pick(ui, "", &mut self.of, &[(Of::Selection, "Selection"), (Of::Clipboard, "Clipboard"), (Of::Blueprint, "Blueprint")]);
            if self.of == Of::Selection && ui.add_enabled(self.coming.is_none(), egui::Button::new("Count again")).hint("The selection is counted when it changes. Use this after building in it.").clicked() {
                self.done = None;
            }
        });
        let clip = match self.of {
            Of::Selection => None,
            Of::Clipboard => cx.clipboard.clone(),
            Of::Blueprint => {
                if let Some((name, _)) = &blueprint {
                    form::note(ui, name);
                }
                blueprint.map(|b| b.1)
            }
        };
        let bounds = cx.selection.bounds().filter(|_| self.of == Of::Selection);
        if clip.is_none() && bounds.is_none() {
            (self.done, self.coming) = (None, None);
            self.found.clear();
            form::note(ui, match self.of {
                Of::Selection => "Select blocks to count them.",
                Of::Clipboard => "The clipboard is empty.",
                Of::Blueprint => "Right-click a blueprint and choose Count materials.",
            });
            return;
        }
        if let Some(f) = self.coming.as_ref().and_then(|c| c.try_recv().ok()) {
            (self.found, self.coming) = (f, None);
        }
        let question = crate::tools::build::question(&(clip.as_ref().map(|c| Arc::as_ptr(c) as usize), bounds.map(|b| (b.min, b.max)), cx.selection.count()));
        if self.coming.is_none() && self.done != Some(question) {
            let (send, receive) = channel();
            (self.done, self.coming) = (Some(question), Some(receive));
            let states = cx.states.clone();
            // The selection's blocks as they are now.
            let world = bounds.map(|b| (cx.game.snapshot(b), cx.selection.clone()));
            std::thread::spawn(move || {
                let mut counts = clip.as_deref().map(count).unwrap_or_default();
                if let Some((blocks, at)) = world {
                    let mut cells = Box::new([0u32; 4096]);
                    for (s, m) in at.sections() {
                        cells.fill(0);
                        blocks.section(s, &mut cells);
                        m.iter().for_each(|i| *counts.entry(cells[i]).or_default() += 1);
                    }
                }
                let _ = send.send(items(&states, counts));
            });
        }
        let states = cx.states.clone();
        let id = |s: u32| states.of(s).map_or("", |b| b.id.as_str());
        ui.horizontal(|ui| {
            ui.label(format!("{} items of {} kinds", grouped(self.found.iter().map(|f| f.1).sum()), self.found.len()));
            if form::small(ui, "copy", "Copy list", "Copies the list as text: name, pieces and stacks, a line for each.").clicked() {
                ui.ctx().copy_text(self.found.iter().map(|(s, n)| format!("{}\t{n}\t{}\n", widgets::name(&states, *s), stacks(*n, u64::from(states.stack(id(*s)))))).collect());
            }
        });
        egui::ScrollArea::vertical().auto_shrink([false, true]).show_rows(ui, theme::ROW, self.found.len(), |ui, rows| {
            for (s, n) in &self.found[rows] {
                ui.horizontal(|ui| {
                    ui.set_height(theme::ROW);
                    widgets::block(ui, &states, *s, theme::ROW);
                    ui.add(egui::Label::new(widgets::name(&states, *s)).truncate());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        form::note(ui, stacks(*n, u64::from(states.stack(id(*s)))));
                        ui.label(grouped(*n));
                    });
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocks_become_items() {
        assert_eq!([stacks(12, 64), stacks(128, 64), stacks(200, 64), stacks(20, 16)], ["", "2 st", "3 st + 8", "1 st + 4"]);
        let states = crate::world::states::sample();
        let one = |t: &str| states.parse(t).and_then(|s| item(&states, s)).map(|i| i.1);
        assert_eq!((one("stone"), one("air")), (Some(1), None));
    }
}
