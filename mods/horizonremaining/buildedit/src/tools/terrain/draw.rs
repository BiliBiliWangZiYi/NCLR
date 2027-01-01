//! Freehand Draw: the blocks in hand along the mouse.
use crate::editor::form::Hint;
use crate::editor::form;
use crate::api::{Cx, Hit, Lay};
use crate::tools::brush::{Brush, BrushTool, Canvas, Swept, Touch, Work, blocks_of};
use crate::tools::keep::{Keep, Keeper};
use crate::world::{P, block_at};
use crate::world::blocks::Reader;
use crate::world::states::is;

#[derive(Clone, Default)]
pub struct Freehand {
    brush: Brush,
    keep: bool,
    /// What hangs in the air goes on down to the ground.
    extend: bool,
}
impl Keep for Freehand {
    fn keep(&mut self, k: &mut Keeper) {
        self.brush.keep(k);
        k.field("keep_existing", &mut self.keep);
        k.field("extend_to_ground", &mut self.extend);
    }
}
impl BrushTool for Freehand {
    const ID: &'static str = "freehand_draw";
    const ABOUT: crate::api::About = crate::api::About { what: "Draws a line of blocks on the surface under the mouse. Good for vines, cracks and rough edges.", verb: "Draw", hands: &[("use", "Hold and drag to draw")] };
    const NAME: &'static str = "Freehand draw";
    const TRIES: bool = true;
    const KEY: Option<egui::Key> = Some(egui::Key::G);
    fn brush(&mut self) -> &mut Brush {
        &mut self.brush
    }
    fn options(&mut self, ui: &mut egui::Ui, _: &mut Cx<'_>) {
        self.brush.options(ui);
        form::check(ui, &mut self.keep, "Keep existing blocks").hint("Leaves the blocks that are there. Air, water and plants are filled.");
        form::check(ui, &mut self.extend, "Extend to ground").hint("What hangs in the air goes on down to the ground when you let go. Good for walls and cliffs.");
    }
    /// Drawn on the ground, not into it.
    fn middle(&self, h: Hit) -> P {
        std::array::from_fn(|i| h.pos[i] + h.face[i])
    }
    fn work(&mut self, at: Hit, cx: &mut Cx<'_>) -> Option<Box<dyn Work>> {
        Some(Box::new(Drawing { swept: Swept::new(self.brush), lay: cx.lay_stroke(self.brush.bounds(self.middle(at))), keep: self.keep, extend: self.extend }))
    }
}
struct Drawing {
    swept: Swept,
    lay: Lay,
    keep: bool,
    extend: bool,
}
impl Work for Drawing {
    fn name(&self) -> String {
        "Freehand draw".into()
    }
    fn reach(&self) -> i32 {
        self.swept.brush.radius.max(self.swept.brush.tall()) + 2
    }
    fn step(&mut self, c: &mut Canvas, path: &[Touch]) {
        let moved = self.swept.add(path);
        let (lay, keep) = (&self.lay, self.keep);
        c.each(&moved, |m| m.at, true, |h, s, m| {
            for p in blocks_of(s, &m.new) {
                let old = h.get(p);
                if !keep || h.states.is(old, is::AIR | is::FLUID | is::REPLACEABLE) {
                    h.set(p, lay.at(p));
                }
            }
        });
    }
    fn end(&mut self, c: &mut Canvas) {
        if !self.extend {
            return;
        }
        let (blocks, states) = (c.blocks.clone(), c.states.clone());
        let all = crate::placement::extended(c.edit(""), &*blocks, &states, Some(&self.lay));
        let (mut now, mut here) = (Reader::new(&*blocks), Vec::new());
        for s in &all.sections {
            here.extend(s.mask.iter().map(|i| (block_at(s.at, i), s.states.get(i))));
        }
        // Never through what the tool mask protects.
        let free: Vec<bool> = { let mut h = c.here(); here.iter().map(|(p, _)| h.may(*p)).collect() };
        here.into_iter().zip(free).filter(|(_, may)| *may).for_each(|((p, state), _)| c.put(p, state, &mut now));
    }
}

#[cfg(test)]
mod tests {
    use super::super::field::tests::{canvas, draw, now};
    use super::*;
    #[test]
    fn what_hangs_goes_down_to_the_ground() {
        let mut c = canvas(|_, _| 40);
        let brush = Brush { radius: 1, ..Default::default() };
        let mut hanging = |extend| {
            c.parts.clear();
            draw(&mut Drawing { swept: Swept::new(brush), lay: Lay::one(3), keep: false, extend }, &mut c, &[[4, 50, 4]], 1);
            [now(&c, [4, 50, 4]), now(&c, [4, 44, 4]), now(&c, [4, 41, 4]), now(&c, [9, 44, 4])]
        };
        assert_eq!(hanging(false), [3, 0, 0, 0]);
        assert_eq!(hanging(true), [3, 3, 3, 0]);
    }
}
