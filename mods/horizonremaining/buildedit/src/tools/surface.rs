//! A whole surface from one click: the wall, floor or ceiling a block belongs to.
use super::brush::Cover;
use super::keep::{Keep, Keeper, choices};
use crate::editor::form::{self, Hint, Number};
use crate::world::blocks::{Blocks, Reader};
use crate::world::mask::Selection;
use crate::world::states::{States, is};
use crate::world::{Bounds, P};
use std::collections::VecDeque;

choices! {
    /// What a painter goes over.
    pub enum Goes {
        Brush = "Brush",
        Whole = "Whole surface",
    }
}
impl Goes {
    pub fn show(&mut self, ui: &mut egui::Ui) {
        form::pictures(ui, "Covers", self, &[
            (Goes::Brush, "cover_brush", "Brush", "Paints where you hold and drag."),
            (Goes::Whole, "cover_whole", "Whole surface", "One click paints all of the wall, floor or ceiling you point at."),
        ]);
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    /// Only the block that was clicked, whatever it faces.
    pub same: bool,
    /// How far one block may stand out from the next.
    pub steps: i32,
    /// How far from the click, to each side.
    pub reach: i32,
    /// How many blocks deep.
    pub layers: i32,
}
impl Default for Surface {
    fn default() -> Self {
        Self { same: true, steps: 1, reach: 128, layers: 1 }
    }
}
impl Keep for Surface {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("surface_same_block", &mut self.same);
        k.field("surface_steps", &mut self.steps);
        k.field("surface_reach", &mut self.reach);
        k.field("surface_layers", &mut self.layers);
        *self = Self { same: self.same, steps: self.steps.clamp(0, 8), reach: self.reach.clamp(1, REACH), layers: self.layers.clamp(1, 32) };
    }
}
const REACH: i32 = 512;
/// How far a surface with steps goes up and down in all.
const RISE: i32 = 48;

/// The blocks of a surface.
#[derive(Clone, Default)]
pub struct Found {
    pub blocks: Selection,
    pub bounds: Option<Bounds>,
}
/// A selection holds every tool in: said where all of a surface is to be covered.
pub fn within(ui: &mut egui::Ui, cx: &mut crate::api::Cx<'_>) {
    if !cx.selection.is_empty() {
        form::note(ui, "Only the part inside your selection is painted.");
        if ui.button("Deselect").hint("Clears the selection, so that the whole surface is painted.").clicked() {
            cx.selection.clear();
        }
    }
}
impl Surface {
    pub fn options(&mut self, ui: &mut egui::Ui) {
        let state = form::on(&[(self.same, "Same block")], "Every block");
        form::group_with(ui, "What belongs to the surface", &state, false, |ui| {
            form::check(ui, &mut self.same, "Same block only").hint("On: it ends where another block begins, so a stone floor stops at the grass. Off: it goes over every block, for walls that are already mixed.");
            Number::new(&mut self.steps, 0..=8, "Uneven by").unit("blocks").show(ui).hint("How far one block may stand out from the next. 0 takes only what is perfectly flat, more goes on over ledges and hills.");
            Number::new(&mut self.layers, 1..=32, "Layers").unit("blocks").show(ui).hint("How deep it goes into the wall or the ground.");
            Number::new(&mut self.reach, 1..=REACH, "Reach").unit("blocks").show(ui).hint("How far it goes from where you click, to each side.");
        });
    }
    /// All that has to be read.
    pub fn around(&self, at: P, face: P) -> Bounds {
        let r: P = std::array::from_fn(|i| if face[i] == 0 { self.reach } else if self.steps > 0 { RISE + self.steps + self.layers } else { self.layers + 1 });
        Bounds { min: std::array::from_fn(|i| at[i] - r[i]), max: std::array::from_fn(|i| at[i] + r[i]) }
    }
    /// The surface of `at` on its side `face`. Blocks named in `also` count as the same one.
    pub fn find(&self, blocks: &dyn Blocks, states: &States, at: P, face: P, also: &[u32]) -> Found {
        let Some(axis) = (0..3).find(|i| face[*i] != 0) else { return Found::default() };
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let mut read = Reader::new(blocks);
        let id = |s: u32| states.of(s).map(|b| b.id.as_str());
        let first = read.get(at);
        if !states.is(first, is::SOLID) {
            return Found::default();
        }
        let mut kinds: Vec<_> = also.iter().map(|s| id(*s)).collect();
        // A wall painted before is still one wall.
        if !kinds.contains(&id(first)) {
            kinds.clear();
        }
        kinds.push(id(first));
        let place = |d: [i32; 3]| -> P {
            let mut p = at;
            p[u] += d[0];
            p[v] += d[1];
            p[axis] += d[2];
            p
        };
        let mut open = |d: [i32; 3]| {
            let p = place(d);
            let s = read.get(p);
            states.is(s, is::SOLID) && (!self.same || kinds.contains(&id(s))) && !states.is(read.get(std::array::from_fn(|i| p[i] + face[i])), is::SOLID)
        };
        let wide = (self.reach * 2 + 1) as usize;
        let mut seen = vec![false; wide * wide];
        let cell = |d: [i32; 3]| (d[0] + self.reach) as usize * wide + (d[1] + self.reach) as usize;
        let mut all = Vec::new();
        let mut next = VecDeque::from([[0; 3]]);
        seen[cell([0; 3])] = true;
        while let Some(d) = next.pop_front() {
            all.push(d);
            for (a, b) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let to: P = [d[0] + a, d[1] + b, d[2]];
                if to[0].abs() > self.reach || to[1].abs() > self.reach || seen[cell(to)] {
                    continue;
                }
                let step = (0..=self.steps).flat_map(|n| [n, -n]).map(|n| [to[0], to[1], d[2] + n]).filter(|t| t[2].abs() <= RISE);
                if let Some(t) = step.into_iter().find(|t| open(*t)) {
                    seen[cell(t)] = true;
                    next.push_back(t);
                }
            }
        }
        let mut cover = Cover::default();
        for d in all {
            for n in 0..self.layers {
                cover.set(place([d[0], d[1], d[2] - n * face[axis]]));
            }
        }
        let blocks = cover.selection();
        Found { bounds: blocks.bounds(), blocks }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::terrain::field::tests::canvas;
    #[test]
    fn a_floor_ends_at_other_blocks_and_climbs_steps() {
        let states = crate::world::states::sample();
        // Flat ground, with a step up at x = 5.
        let c = canvas(|x, _| if x < 5 { 40 } else { 41 });
        let s = Surface { reach: 10, ..Default::default() };
        let all = s.find(&*c.blocks, &states, [0, 40, 0], [0, 1, 0], &[]);
        assert_eq!(all.blocks.count(), 21 * 21);
        assert!(all.blocks.contains([7, 41, 3]) && !all.blocks.contains([7, 40, 3]));
        let flat = Surface { steps: 0, ..s }.find(&*c.blocks, &states, [0, 40, 0], [0, 1, 0], &[]);
        assert_eq!(flat.blocks.count(), 15 * 21);
        let deep = Surface { steps: 0, layers: 3, ..s }.find(&*c.blocks, &states, [0, 40, 0], [0, 1, 0], &[]);
        assert_eq!((deep.blocks.count(), deep.bounds.map(|b| b.min[1])), (15 * 21 * 3, Some(38)));
        // The side of the step.
        let wall = s.find(&*c.blocks, &states, [5, 41, 0], [-1, 0, 0], &[]);
        assert_eq!(wall.blocks.count(), 21);
        // Air has none.
        assert_eq!(s.find(&*c.blocks, &states, [0, 60, 0], [0, 1, 0], &[]).blocks.count(), 0);
    }
}
