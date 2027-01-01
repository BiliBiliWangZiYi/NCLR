//! Animated rebuild: the selection is cleared and built again block by block, spreading from its
//! middle or from structure blocks.
use crate::editor::form::Hint;
use crate::editor::form;
use super::files::Fetch;
use crate::api::{Cx, Operation};
use crate::editor::{say, widgets};
use crate::world::clip::Clip;
use crate::world::edit::{Builder, Edit, Tile};
use crate::world::history::{self, Job, Kind};
use crate::world::states::States;
use crate::world::{AIR, P};
use std::collections::{BinaryHeap, HashMap};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const NAME: &str = "Animated rebuild";

/// Delays in ticks.
#[derive(Clone, PartialEq, Debug)]
struct Delays {
    start: f32,
    max: f32,
    air: f32,
    same: f32,
    different: f32,
    random: f32,
    horizontal: f32,
    vertical: f32,
}
impl Default for Delays {
    fn default() -> Self {
        Self { start: 20.0, max: 20.0, air: 1.0, same: 1.0, different: 2.0, random: 1.0, horizontal: 1.0, vertical: 1.0 }
    }
}
#[derive(Default)]
pub struct Rebuild {
    delays: Delays,
    fetch: Fetch,
    wait: bool,
    sure: bool,
}
impl Operation for Rebuild {
    fn id(&self) -> &'static str {
        "animated_rebuild"
    }
    fn describe(&self) -> &'static str {
        "Takes the selection away and builds it up again block by block, as a show or for a video."
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn verb(&self) -> &'static str {
        "Play"
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        // Copied only once it is asked for: what stands there may have changed since.
        if self.wait {
            self.fetch.show(ui, cx, false);
        }
        let d = &mut self.delays;
        form::note(ui, "How long each block waits for the one beside it, in ticks. 20 are a second.");
        for (v, name, hint) in [
            (&mut d.start, "At the start", "How long it waits before the first block appears."),
            (&mut d.same, "Same block", "How long until a neighbour of the same block follows."),
            (&mut d.different, "Other block", "How long until a neighbour of another block follows."),
            (&mut d.air, "Across air", "How long it takes to cross each empty block."),
            (&mut d.random, "By chance", "Each block waits up to this much longer, so that it looks less even."),
            (&mut d.max, "At most", "No single step takes longer than this."),
        ] {
            widgets::slider(ui, v, 0.0..=40.0, name).hint(hint);
            *v = v.max(0.0);
        }
        for (v, name) in [(&mut d.horizontal, "Sideways"), (&mut d.vertical, "Up and down")] {
            widgets::slider(ui, v, 0.0..=8.0, name).hint("Waits in this direction are multiplied by this. 2 is twice as slow, 0 is at once.");
            *v = v.max(0.0);
        }
        form::note(ui, "Begins at the structure blocks in the selection, or in its middle. Ctrl+Z stops it and puts everything back.");
        form::warning(ui, "Leaving the world or a crash while it plays leaves the build unfinished. Keep a copy.");
        form::check(ui, &mut self.sure, "I have a copy");
        if self.wait && self.fetch.got.is_some() {
            self.run(cx);
        }
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        if !self.sure {
            return say("Say first that you have a copy of the build");
        }
        if cx.history.busy || playing() {
            return say("Something is still being built");
        }
        self.wait = self.fetch.got.is_none();
        let Some((clip, at)) = self.fetch.got.take() else { return };
        self.fetch = Fetch::default();
        if clip.edit.blocks() == 0 {
            return say("There are no blocks in the selection");
        }
        let (send, receive) = channel();
        let (states, delays, copy) = (cx.states.clone(), self.delays.clone(), clip.clone());
        std::thread::spawn(move || _ = send.send(times(&copy, &states, &delays)));
        *lock() = Some(Play { clip, at, dimension: cx.dimension.into(), world: history::world(), steps: 0, coming: Some(receive), order: Vec::new(), next: 0, began: None, last: Instant::now() });
    }
}

struct Play {
    clip: Arc<Clip>,
    at: P,
    dimension: String,
    world: u64,
    /// Steps of the history once the blocks were cleared.
    steps: usize,
    coming: Option<Receiver<Vec<(f32, P, u32)>>>,
    /// Tick, place, state.
    order: Vec<(f32, P, u32)>,
    next: usize,
    began: Option<Instant>,
    last: Instant,
}
static PLAY: Mutex<Option<Play>> = Mutex::new(None);
fn lock() -> std::sync::MutexGuard<'static, Option<Play>> {
    PLAY.lock().unwrap_or_else(|e| e.into_inner())
}
fn playing() -> bool {
    lock().is_some()
}
/// Once a frame: gives the server what is due.
pub fn frame(cx: &mut Cx<'_>) {
    let mut slot = lock();
    let Some(p) = slot.as_mut() else { return };
    if p.world != history::world() {
        *slot = None;
        return;
    }
    if let Some(c) = &p.coming {
        let Ok(order) = c.try_recv() else { return };
        if cx.history.busy {
            // Its turn comes next frame: the order is kept.
            let (send, receive) = channel();
            let _ = send.send(order);
            p.coming = Some(receive);
            return;
        }
        (p.order, p.coming) = (order, None);
        // Air where the blocks are: undoing it puts everything back, with its data.
        let mut clear = Builder::default();
        p.order.iter().for_each(|o| clear.set(std::array::from_fn(|i| o.1[i] + p.at[i]), AIR));
        cx.history.run(clear.finish(NAME), &p.dimension);
        return;
    }
    let Some(began) = p.began else {
        if !cx.history.busy {
            (p.began, p.steps) = (Some(Instant::now()), cx.history.names().0.len());
        }
        return;
    };
    // Undone, or something else was built: it ends here.
    if cx.history.busy || cx.history.names().0.len() != p.steps {
        say(format!("{NAME} stopped"));
        *slot = None;
        return;
    }
    if p.last.elapsed().as_millis() < 45 {
        return;
    }
    p.last = Instant::now();
    let tick = began.elapsed().as_secs_f32() * 20.0;
    let due = p.order[p.next..].iter().take_while(|o| o.0 <= tick).count();
    if due == 0 {
        return;
    }
    let (mut out, mut here) = (Builder::default(), HashMap::new());
    for (_, at, state) in &p.order[p.next..p.next + due] {
        let to: P = std::array::from_fn(|i| at[i] + p.at[i]);
        out.set(to, *state);
        here.insert(*at, to);
    }
    let tiles = p.clip.edit.tiles.iter().filter_map(|t| Some(Tile { pos: *here.get(&t.pos)?, nbt: t.nbt.clone() })).collect();
    history::send(Job::Edit { edit: Edit { tiles, ..out.finish(NAME) }, kind: Kind::Play, dimension: p.dimension.clone() });
    p.next += due;
    if p.next == p.order.len() {
        say(format!("{NAME}: {} blocks built", crate::editor::grouped(p.next as u64)));
        log::info!("rebuild: {} blocks in {:.1} s", p.next, began.elapsed().as_secs_f32());
        *slot = None;
    }
}

/// When each block appears: the shortest way from the start, each step with its delay.
fn times(clip: &Clip, states: &States, d: &Delays) -> Vec<(f32, P, u32)> {
    let cells: HashMap<P, u32> = crate::files::cells(clip).filter(|c| c.1 != AIR).collect();
    let block = |s: u32| states.states.get(s as usize).map(|s| s.block);
    let mut from: Vec<P> = cells.iter().filter(|(_, s)| states.of(**s).is_some_and(|b| b.id == "minecraft:structure_block")).map(|c| *c.0).collect();
    if from.is_empty() {
        let far = |p: &P| (0..3).map(|i| (2 * p[i] + 1 - clip.size[i]).pow(2)).sum::<i32>();
        from.extend(cells.keys().min_by_key(|p| (far(p), **p)));
    }
    // In thousandths of a tick.
    let whole = |t: f32| (t * 1000.0) as u64;
    let mut best: HashMap<P, u64> = HashMap::new();
    let mut heap = BinaryHeap::new();
    for p in from {
        best.insert(p, whole(d.start));
        heap.push(std::cmp::Reverse((whole(d.start), p)));
    }
    let mut out = Vec::with_capacity(cells.len());
    while let Some(std::cmp::Reverse((t, p))) = heap.pop() {
        if best.get(&p).is_some_and(|b| *b < t) {
            continue;
        }
        let here = cells.get(&p);
        if let Some(s) = here {
            out.push((t as f32 / 1000.0, p, *s));
        }
        for side in crate::masks::SIDES {
            let n: P = std::array::from_fn(|i| p[i] + side[i]);
            if (0..3).any(|i| n[i] < 0 || n[i] >= clip.size[i]) {
                continue;
            }
            let step = match (here, cells.get(&n)) {
                (_, None) => d.air,
                (Some(a), Some(b)) if block(*a) == block(*b) => d.same,
                _ => d.different,
            };
            let step = step * if side[1] == 0 { d.horizontal } else { d.vertical } + d.random * crate::noise::white(n, 11);
            let to = t + whole(step.min(d.max));
            if best.get(&n).is_none_or(|b| to < *b) {
                best.insert(n, to);
                heap.push(std::cmp::Reverse((to, n)));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_spreads_from_the_middle_and_reaches_all() {
        let mut b = Builder::default();
        (0..7).for_each(|x| b.set([x, 0, 0], if x == 5 { 2 } else { 1 }));
        b.set([3, 3, 0], 1);
        let clip = Clip { edit: b.finish(""), size: [7, 4, 1], entities: vec![], biomes: None };
        let d = Delays { start: 5.0, random: 0.0, vertical: 2.0, ..Default::default() };
        let all = times(&clip, &crate::world::states::sample(), &d);
        let at = |p: P| all.iter().find(|a| a.1 == p).unwrap().0;
        assert_eq!(all.len(), 8);
        assert!(all.is_sorted_by(|a, b| a.0 <= b.0));
        // The nearest to the middle comes first, then its neighbours a tick apart.
        assert_eq!((at([3, 0, 0]) - at([2, 0, 0])).abs(), 1.0);
        assert_eq!(all[0].0, 5.0);
        // The loose one is reached through air: two of air, one of another kind, each twice as long.
        assert_eq!((at([3, 3, 0]) - at([3, 0, 0])).abs(), 8.0);
    }
}
