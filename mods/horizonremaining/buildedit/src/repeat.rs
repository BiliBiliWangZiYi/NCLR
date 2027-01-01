//! What is held, placed many times at once: in a row, a grid or a circle.
use crate::editor::form::Hint;
use crate::editor::form;
use crate::tuning as t;
use crate::world::clip::Clip;
use crate::world::states::States;
use crate::world::turn::Turn;
use crate::world::P;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Way {
    #[default]
    Once,
    Line,
    Grid,
    Circle,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Repeat {
    pub way: Way,
    pub count: u32,
    /// From one copy of a line to the next.
    pub step: P,
    pub grid: [u32; 3],
    /// Free blocks between the copies of a grid.
    pub gap: P,
    pub radius: f64,
    /// Copies of a circle turn with it, by quarters.
    pub turns: bool,
}
impl Default for Repeat {
    fn default() -> Self {
        Self { way: Way::Once, count: 5, step: [0; 3], grid: [3, 1, 3], gap: [1; 3], radius: 16.0, turns: true }
    }
}
/// No copy is further off than this.
const FAR: i32 = 100_000_000;
/// Copies with their place beside the held one.
pub type Copies = Vec<(Arc<Clip>, P)>;

impl Repeat {
    /// Where the copies go, seen from the held one, and their quarter turns.
    fn places(&self, size: P) -> Vec<(P, u32)> {
        let most = t::COPIES as u32;
        match self.way {
            Way::Once => vec![([0; 3], 0)],
            Way::Line => (0..self.count.min(most) as i32).map(|n| (self.step.map(|s| s.saturating_mul(n).clamp(-FAR, FAR)), 0)).collect(),
            Way::Grid => {
                let [x, y, z] = self.grid.map(|n| n.min(most) as i32);
                let all = (0..y).flat_map(|y| (0..z).flat_map(move |z| (0..x).map(move |x| [x, y, z])));
                all.take(t::COPIES).map(|n| (std::array::from_fn(|i| n[i].saturating_mul(size[i].saturating_add(self.gap[i])).clamp(-FAR, FAR)), 0)).collect()
            }
            // The held one is the middle and is not placed itself.
            Way::Circle => (0..self.count.min(most))
                .map(|n| {
                    let a = f64::from(n) / f64::from(self.count.min(most)) * std::f64::consts::TAU;
                    // The first stands in the north; clockwise from above, as quarter turns go.
                    let quarter = if self.turns { (a / std::f64::consts::FRAC_PI_2).round() as u32 % 4 } else { 0 };
                    let r = self.radius.min(f64::from(FAR));
                    ([(a.sin() * r).round() as i32, 0, (-a.cos() * r).round() as i32], quarter)
                })
                .collect(),
        }
    }
    pub fn copies(&self, clip: &Arc<Clip>, states: &States) -> Copies {
        let mut turned: [Option<Arc<Clip>>; 4] = [Some(clip.clone()), None, None, None];
        let turns: [Turn; 4] = std::array::from_fn(|n| (0..n).fold(Turn::NONE, |t, _| t.then(Turn::quarter(1))));
        let mut out: Copies = Vec::new();
        let mut taken = std::collections::HashSet::new();
        for (at, q) in self.places(clip.size) {
            let c = turned[q as usize].get_or_insert_with(|| Arc::new(clip.turned(turns[q as usize], states))).clone();
            // Turned copies keep their middle where it was.
            let at = [at[0] + (clip.size[0] - c.size[0]) / 2, at[1], at[2] + (clip.size[2] - c.size[2]) / 2];
            if taken.insert(at) {
                out.push((c, at));
            }
        }
        out
    }
    /// The options; `size` is that of the held blocks.
    pub fn options(&mut self, ui: &mut egui::Ui, size: P) {
        if form::pick(ui, "Repeat", &mut self.way, &[(Way::Once, "Once"), (Way::Line, "Line"), (Way::Grid, "Grid"), (Way::Circle, "Circle")]) && self.way == Way::Line && self.step == [0; 3] {
            // Side by side, along the longer side.
            let along = if size[2] > size[0] { 2 } else { 0 };
            self.step[along] = size[along];
        }
        let most = t::COPIES as u32;
        match self.way {
            Way::Once => {}
            Way::Line => {
                form::slider(ui, &mut self.count, 1..=64, "Copies").hint("How many stand in the row, the held one included.");
                form::numbers(ui, "Step", &mut self.step, -1000..=1000, 0.1);
                form::note(ui, "Blocks from one copy to the next: east, up and south.");
            }
            Way::Grid => {
                form::numbers(ui, "Copies", &mut self.grid, 1..=64, 0.05);
                form::numbers(ui, "Gap", &mut self.gap, -1000..=1000, 0.1);
                form::note(ui, "Copies to the east, up and south, and the free blocks between them.");
            }
            Way::Circle => {
                form::slider(ui, &mut self.count, 1..=64, "Copies").hint("How many stand on the circle. The held one is its middle and is not placed.");
                form::slider(ui, &mut self.radius, 1.0..=128.0, "Radius").hint("Blocks from the middle to the copies.");
                form::check(ui, &mut self.turns, "Turn with the circle").hint("Each copy looks outwards, as far as quarter turns allow.");
            }
        }
        let all = if self.way == Way::Grid { self.grid.iter().fold(1u64, |a, n| a.saturating_mul(u64::from(*n))) } else { u64::from(self.count) };
        if self.way != Way::Once && all > u64::from(most) {
            form::warning(ui, format!("Only the first {most} copies are placed."));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copies_stand_where_they_should() {
        let states = crate::world::states::sample();
        let clip = Arc::new(Clip { size: [3, 1, 5], ..Default::default() });
        let at = |r: Repeat| r.copies(&clip, &states).into_iter().map(|c| c.1).collect::<Vec<_>>();
        let r = Repeat { count: 4, step: [3, 1, 0], radius: 10.0, grid: [2, 1, 2], gap: [1, 0, 2], ..Repeat::default() };
        assert_eq!(at(r.clone()), [[0, 0, 0]]);
        assert_eq!(at(Repeat { way: Way::Line, ..r.clone() }), [[0, 0, 0], [3, 1, 0], [6, 2, 0], [9, 3, 0]]);
        assert_eq!(at(Repeat { way: Way::Grid, ..r.clone() }), [[0, 0, 0], [4, 0, 0], [0, 0, 7], [4, 0, 7]]);
        // Those in the east and west lie across: their middles stay on the ring.
        assert_eq!(at(Repeat { way: Way::Circle, ..r.clone() }), [[0, 0, -10], [9, 0, 1], [0, 0, 10], [-11, 0, 1]]);
        assert_eq!(at(Repeat { way: Way::Circle, turns: false, ..r }), [[0, 0, -10], [10, 0, 0], [0, 0, 10], [-10, 0, 0]]);
        // Any numbers: no more copies than there is room for.
        for n in [0, 10_000, 1_000_000_000, u32::MAX] {
            for way in [Way::Line, Way::Grid, Way::Circle] {
                assert!(at(Repeat { way, count: n, step: [n as i32; 3], radius: f64::from(n), grid: [n; 3], gap: [n as i32; 3], ..r.clone() }).len() <= t::COPIES);
            }
        }
        // Two on one place are one.
        assert_eq!(at(Repeat { way: Way::Line, step: [0; 3], ..Repeat::default() }).len(), 1);
    }
}
