//! `/buildedit bench x y z w h d`: fills the box, undoes, redoes and undoes, and logs the times, the
//! frames meanwhile, and whether blocks, light and block entities came back the same.
use crate::api::Client;
use crate::world::edit::Edit;
use crate::world::history::{Answer, History, Job, Kind, send};
use crate::world::mask::Selection;
use crate::world::{Bounds, P, S};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    Baseline,
    Probe,
    Edit(Kind),
    Settle(Kind),
}
const STEPS: [Step; 11] = {
    use Step::*;
    [Probe, Baseline, Edit(Kind::Do), Settle(Kind::Do), Probe, Edit(Kind::Undo), Settle(Kind::Undo), Probe, Edit(Kind::Redo), Settle(Kind::Redo), Probe]
};

pub struct Bench {
    selection: Selection,
    corners: [P; 2],
    state: u32,
    at: usize,
    begun: bool,
    done: bool,
    since: Instant,
    seen: Option<f64>,
    /// When the client last had light or meshes to make.
    busy: f64,
    frames: Vec<f64>,
    probes: Vec<(u64, u64, u64, usize)>,
}
impl Bench {
    pub fn new(at: P, size: [i32; 3], state: u32) -> Self {
        let b = Bounds::of(at, std::array::from_fn(|i| at[i] + size[i] - 1));
        Self { selection: Selection::of_box(b), corners: [b.min, b.max], state, at: 0, begun: false, done: false, since: Instant::now(), seen: None, busy: 0.0, frames: vec![], probes: vec![] }
    }
    pub fn heard(&mut self, a: &Answer) {
        match a {
            Answer::Done { inverse, kind, stats, .. } => {
                log::info!("bench {kind:?}: {} blocks, server {:.1} ms in {} ticks (worst tick {:.1} ms), inverse {} KiB", stats.changed, stats.ms, stats.ticks, stats.worst_ms, inverse.heap_bytes() / 1024);
            }
            Answer::Probe { blocks, light, tiles, tile_count } => self.probes.push((*blocks, *light, *tiles, *tile_count)),
            Answer::Refused { why, .. } => log::warn!("bench: {why}"),
            Answer::Copied(_) | Answer::Fixed { .. } => return,
        }
        self.done = true;
    }
    fn report(&mut self, what: &str) {
        let f = &mut self.frames;
        if f.is_empty() {
            return;
        }
        f.sort_by(f64::total_cmp);
        let sum: f64 = f.iter().sum();
        log::info!("bench {what}: {:.0} ms, {} frames, {:.0} fps, 99% {:.1} ms, worst {:.1} ms", self.since.elapsed().as_secs_f64() * 1e3, f.len(), f.len() as f64 / sum, f[(f.len() - 1) * 99 / 100] * 1e3, f[f.len() - 1] * 1e3);
        f.clear();
    }
    /// True once finished.
    pub fn frame(&mut self, seconds: f64, game: &mut dyn Client, history: &mut History, dimension: &str) -> bool {
        let Some(&step) = STEPS.get(self.at) else {
            let same = |a: usize, b: usize| self.probes[a] == self.probes[b];
            log::info!("bench result: undo restores everything: {}, redo repeats the fill: {}, {} block entities", same(0, 2), same(1, 3), self.probes[0].3);
            if !same(0, 2) || !same(1, 3) {
                log::warn!("bench probes (blocks, light, block entities, count): {:?}", self.probes);
            }
            history.undo(dimension);
            return true;
        };
        if self.begun {
            self.frames.push(seconds);
        } else {
            if history.busy {
                return false;
            }
            self.begun = true;
            if !matches!(step, Step::Settle(_)) {
                (self.done, self.since, self.seen, self.busy) = (false, Instant::now(), None, 0.0);
            }
            let sections: Vec<S> = self.selection.sections().map(|(s, _)| s).collect();
            match step {
                Step::Probe => send(Job::Probe { sections, dimension: dimension.into() }),
                Step::Edit(Kind::Do) => history.run(Edit::fill("Bench", &self.selection, self.state), dimension),
                Step::Edit(Kind::Undo) => drop(history.undo(dimension)),
                Step::Edit(Kind::Redo) => drop(history.redo(dimension)),
                _ => {}
            }
        }
        let elapsed = self.since.elapsed().as_secs_f64();
        let over = match step {
            Step::Baseline => elapsed > 3.0,
            Step::Probe | Step::Edit(_) => self.done,
            Step::Settle(kind) => {
                // Too far for the client: only the server's side counts.
                let far = |c: P| !game.section(crate::world::section_of(c), &mut [0; 4096]);
                if self.seen.is_none() && self.corners.iter().all(|&c| far(c) || (game.state(c) == self.state) == (kind != Kind::Undo)) {
                    self.seen = Some(elapsed);
                }
                if game.pending() > 0 {
                    self.busy = elapsed;
                }
                self.seen.is_some_and(|s| elapsed > s.max(self.busy) + 0.5) || elapsed > 60.0
            }
        };
        if over {
            match step {
                Step::Baseline => self.report("baseline"),
                Step::Settle(kind) => {
                    log::info!("bench {kind:?}: client has it after {:.0} ms, its light and meshes are done after {:.0} ms", self.seen.unwrap_or(f64::NAN) * 1e3, self.busy * 1e3);
                    self.report(&format!("{kind:?} until half a second after that"));
                }
                Step::Edit(_) => {}
                Step::Probe => {
                    log::info!("bench: server's light was done {:.0} ms after the probe was asked for", elapsed * 1e3);
                    self.frames.clear();
                }
            }
            self.at += 1;
            self.begun = false;
        }
        false
    }
}
