//! Counts the selected blocks.
use crate::editor::form::Hint;
use crate::editor::form;
use crate::api::{Cx, Operation};
use crate::editor::{grouped, widgets};
use crate::world::states::is;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, channel};

#[derive(Default)]
pub struct Analyze {
    /// Of the selection with this revision: a state of each block, and how many.
    found: Vec<(u32, u64)>,
    coming: Option<Receiver<Vec<(u32, u64)>>>,
    data: bool,
    air: bool,
}
impl Operation for Analyze {
    fn id(&self) -> &'static str {
        "analyze"
    }
    fn describe(&self) -> &'static str {
        "Counts the blocks of the selection and lists them by kind."
    }
    fn name(&self) -> &'static str {
        "Analyze"
    }
    fn verb(&self) -> &'static str {
        "Count"
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        if let Some(f) = self.coming.as_ref().and_then(|c| c.try_recv().ok()) {
            self.found = f;
            self.coming = None;
        }
        form::check(ui, &mut self.air, "Count air");
        form::check(ui, &mut self.data, "Only blocks with contents").hint("Chests, signs, banners and other blocks that keep something (block entities).");
        let states = cx.states.clone();
        let shown: Vec<&(u32, u64)> = self.found.iter().filter(|(s, _)| (self.air || !states.is(*s, is::AIR)) && (!self.data || states.is(*s, is::DATA))).collect();
        let all: u64 = shown.iter().map(|s| s.1).sum();
        ui.label(format!("{} blocks of {} kinds", grouped(all), shown.len()));
        egui::ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
            for (s, n) in shown {
                ui.horizontal(|ui| {
                    widgets::block(ui, &states, *s, 22.0);
                    ui.label(widgets::name(&states, *s));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        form::note(ui, format!("{:.1} %", *n as f64 * 100.0 / all.max(1) as f64));
                        ui.label(grouped(*n));
                    });
                });
            }
        });
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        self.coming = count(cx);
    }
}
/// The kinds of blocks in the selection and how many of each there are, most first; worked out on
/// a thread.
pub fn count(cx: &mut Cx<'_>) -> Option<Receiver<Vec<(u32, u64)>>> {
    let Some(b) = cx.selection.bounds() else {
        crate::editor::say("Select blocks first");
        return None;
    };
    let (blocks, at, states) = (cx.game.snapshot(b), cx.selection.clone(), cx.states.clone());
    let (send, receive) = channel();
    std::thread::spawn(move || {
        let mut counts: HashMap<u32, u64> = HashMap::new();
        let mut cells = Box::new([0u32; 4096]);
        for (s, m) in at.sections() {
            cells.fill(0);
            blocks.section(s, &mut cells);
            m.iter().for_each(|i| *counts.entry(cells[i]).or_default() += 1);
        }
        // States of one block together, shown by the one it is placed as.
        let mut kinds: HashMap<u32, u64> = HashMap::new();
        for (s, n) in counts {
            *kinds.entry(states.of(s).map_or(s, |b| b.default)).or_default() += n;
        }
        let mut all: Vec<(u32, u64)> = kinds.into_iter().collect();
        all.sort_by_key(|(s, n)| (std::cmp::Reverse(*n), *s));
        log::info!("analyze: {:?}", all.iter().take(5).map(|(s, n)| (states.text(*s), n)).collect::<Vec<_>>());
        let _ = send.send(all);
    });
    Some(receive)
}
