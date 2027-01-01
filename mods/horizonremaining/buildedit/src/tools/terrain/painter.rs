//! Painter: changes the blocks that are there to the active block, a clipboard or a gradient.
use crate::editor::form::Hint;
use crate::editor::form;
use super::materials::{Blend, Paint, Row, Tiles};
use crate::api::{Cx, Hit, Lay};
use crate::tools::brush::{Brush, BrushTool, Canvas, Swept, Touch, Work};
use crate::tools::keep::{BlockList, Keep, Keeper, Values, choices};
use crate::tools::surface::{Goes, Surface};
use crate::world::{P, block_at};

choices! {
    pub enum Mode {
        Active = "Active block" => "Chosen block",
        Tiled = "Tiled clipboard" => "Clipboard, repeated",
        Stamped = "Stamped clipboard" => "Clipboard, once",
        Gradient = "Gradient",
    }
}
#[derive(Clone)]
pub struct Painter {
    brush: Brush,
    mode: Mode,
    paint: Paint,
    blocks: BlockList,
    blend: Blend,
    seed: u64,
    merge: bool,
    goes: Goes,
    surface: Surface,
}
impl Default for Painter {
    fn default() -> Self {
        Self { brush: Brush::default(), mode: Mode::Active, paint: Paint::default(), blocks: BlockList::default(), blend: Blend::Linear, seed: 0, merge: true, goes: Goes::Brush, surface: Surface::default() }
    }
}
impl Keep for Painter {
    fn keep(&mut self, k: &mut Keeper) {
        self.brush.keep(k);
        k.field("mode", &mut self.mode);
        self.paint.keep(k);
        k.field("blocks", &mut self.blocks);
        k.field("interpolation", &mut self.blend);
        k.field("seed", &mut self.seed);
        k.field("merge_strokes", &mut self.merge);
        k.field("covers", &mut self.goes);
        self.surface.keep(k);
    }
}
impl BrushTool for Painter {
    const ID: &'static str = "painter";
    const ABOUT: crate::api::About = crate::api::About { what: "Replaces the blocks you brush over with your own, without changing the shape of the ground.", verb: "Paint", hands: &[("use", "Hold and drag to paint")] };
    const NAME: &'static str = "Painter";
    const TRIES: bool = true;
    const KEY: Option<egui::Key> = Some(egui::Key::P);
    fn brush(&mut self) -> &mut Brush {
        &mut self.brush
    }
    fn blocks(&mut self) -> Option<&mut dyn crate::api::Shares> {
        (self.mode == Mode::Gradient).then_some(&mut self.blocks as _)
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        // What goes by the middle of the brush needs one.
        let any = matches!(self.mode, Mode::Active | Mode::Tiled);
        if any && self.goes == Goes::Whole {
            form::section(ui, "Brush");
            self.goes.show(ui);
            crate::tools::surface::within(ui, cx);
            form::section(ui, "Settings");
        } else {
            let goes = &mut self.goes;
            self.brush.options_with(ui, |ui| if any { goes.show(ui) });
        }
        let whole = any && self.goes == Goes::Whole;
        self.mode.combo(ui, "Paint with");
        match self.mode {
            Mode::Active => {}
            Mode::Tiled | Mode::Stamped if cx.clipboard.is_none() => drop(form::note(ui, "The clipboard is empty. Select blocks and copy them first.")),
            Mode::Tiled | Mode::Stamped => {}
            Mode::Gradient => {
                form::check(ui, &mut self.merge, "Merge strokes").hint("Blocks nearer to the middle of a stroke are not painted over by the next one.");
                self.blend.combo(ui, "Transition");
                if self.blend != Blend::Nearest {
                    crate::noise::seed_field(ui, &mut self.seed);
                }
                ui.label("From the middle outwards:");
                self.blocks.options(ui, cx, "painter blocks", Values::None);
            }
        }
        if whole {
            self.surface.options(ui);
        }
        self.paint.options_of(ui, !whole);
    }
    fn whole(&self) -> Option<Surface> {
        (self.goes == Goes::Whole && matches!(self.mode, Mode::Active | Mode::Tiled)).then_some(self.surface)
    }
    fn lays(&mut self, cx: &Cx<'_>) -> Vec<u32> {
        vec![*cx.active]
    }
    fn work(&mut self, at: Hit, cx: &mut Cx<'_>) -> Option<Box<dyn Work>> {
        self.blocks.find(cx.states);
        let source = match self.mode {
            Mode::Active => Source::One(cx.lay_stroke(self.brush.bounds(at.pos))),
            Mode::Tiled => Source::Tiled(Tiles::new(cx.clipboard.clone()?)?, at.pos),
            Mode::Stamped => Source::Stamped(Tiles::new(cx.clipboard.clone()?)?),
            Mode::Gradient if self.blocks.0.is_empty() => return None,
            Mode::Gradient => Source::Gradient(Row { blocks: self.blocks.states(), blend: self.blend, seed: self.seed }, self.merge),
        };
        Some(Box::new(Painting { swept: Swept::new(self.brush), paint: Paint { surface: self.paint.surface && self.whole().is_none(), ..self.paint }, source }))
    }
}
enum Source {
    One(Lay),
    Tiled(Tiles, P),
    Stamped(Tiles),
    Gradient(Row, bool),
}
struct Painting {
    swept: Swept,
    paint: Paint,
    source: Source,
}
impl Work for Painting {
    fn name(&self) -> String {
        "Painter".into()
    }
    fn reach(&self) -> i32 {
        self.swept.brush.radius.max(self.swept.brush.tall()) + 2
    }
    fn step(&mut self, c: &mut Canvas, path: &[Touch]) {
        let paint = self.paint;
        match &self.source {
            Source::Stamped(tiles) => {
                // The middle of the clip under the mouse, as far as the brush reaches.
                let half = tiles.size().map(|n| n / 2);
                for t in path {
                    let mut one = Swept::new(self.swept.brush);
                    let moved = one.add(&[*t]);
                    c.each(&moved, |m| m.at, true, |h, s, m| {
                        for i in m.new.iter() {
                            let p = block_at(s, i);
                            paint.apply(h, p, |_| tiles.get(std::array::from_fn(|k| p[k] - t.at[k] + half[k])));
                        }
                    });
                }
            }
            Source::Gradient(row, true) => {
                let moved = self.swept.add(path);
                let far = &self.swept.far;
                c.each(&moved, |m| m.at, false, |h, s, _| {
                    for (i, v) in far[&s].iter().enumerate().filter(|v| *v.1 < 1.0) {
                        let p = block_at(s, i);
                        paint.apply(h, p, |_| row.at(*v, p));
                    }
                });
            }
            Source::Gradient(row, false) => {
                let mut now = Swept::new(self.swept.brush);
                let moved = now.add(path);
                c.each(&moved, |m| m.at, true, |h, s, m| {
                    for i in m.new.iter() {
                        let p = block_at(s, i);
                        paint.apply(h, p, |_| row.at(now.far[&s][i], p));
                    }
                });
            }
            source => {
                let moved = self.swept.add(path);
                c.each(&moved, |m| m.at, true, |h, s, m| {
                    for i in m.new.iter() {
                        let p = block_at(s, i);
                        paint.apply(h, p, |h| match source {
                            // Stairs take one of the blocks that has stairs.
                            Source::One(lay) if paint.retype => Some(lay.like(p, h.get(p))),
                            Source::One(lay) => Some(lay.at(p)),
                            Source::Tiled(tiles, at) => tiles.tiled(p, *at),
                            _ => None,
                        });
                    }
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::field::tests::{canvas, draw, now};
    use super::*;
    use crate::tools::brush::line;
    use crate::world::clip::Clip;
    use crate::world::edit::Builder;
    use std::sync::Arc;
    fn painting(source: Source, r: i32, surface: bool) -> Painting {
        Painting { swept: Swept::new(Brush { radius: r, ..Default::default() }), paint: Paint { surface, ..Default::default() }, source }
    }
    #[test]
    fn paints_ground_and_not_air() {
        let mut c = canvas(|_, _| 40);
        draw(&mut painting(Source::One(Lay::one(3)), 4, true), &mut c, &line([0, 40, 0], [20, 40, 0]), 3);
        assert_eq!([now(&c, [10, 40, 0]), now(&c, [10, 39, 0]), now(&c, [10, 41, 0]), now(&c, [10, 40, 5])], [3, 1, 0, 2]);
    }
    #[test]
    fn clipboards_repeat_or_follow_the_mouse() {
        let mut b = Builder::default();
        (0..2).for_each(|x| (0..2).for_each(|z| b.set([x, 0, z], if x == z { 1 } else { 3 })));
        let clip = Arc::new(Clip { edit: b.finish(""), size: [2, 1, 2], ..Default::default() });
        let mut c = canvas(|_, _| 40);
        draw(&mut painting(Source::Tiled(Tiles::new(clip.clone()).unwrap(), [0; 3]), 6, true), &mut c, &[[0, 40, 0]], 1);
        assert_eq!([now(&c, [-3, 40, 2]), now(&c, [-3, 40, 3])], [3, 1]);
        let mut c = canvas(|_, _| 40);
        draw(&mut painting(Source::Stamped(Tiles::new(clip).unwrap()), 6, true), &mut c, &[[0, 40, 0]], 1);
        assert_eq!([now(&c, [0, 40, 0]), now(&c, [1, 40, 0]), now(&c, [2, 40, 0])], [1, 2, 2]);
    }
    #[test]
    fn a_merged_gradient_keeps_the_nearest_colour() {
        let row = Row { blocks: vec![3, 1], blend: Blend::Nearest, seed: 0 };
        let mut c = canvas(|_, _| 40);
        draw(&mut painting(Source::Gradient(row, true), 6, true), &mut c, &line([0, 40, 0], [20, 40, 0]), 1);
        assert_eq!([now(&c, [10, 40, 0]), now(&c, [10, 40, 4])], [3, 1]);
    }
    #[test]
    fn radius_32_is_quick() {
        let mut c = canvas(|x, z| 40 + (x + z).rem_euclid(3));
        let ms = draw(&mut painting(Source::One(Lay::one(3)), 32, true), &mut c, &line([0, 41, 0], [60, 41, 30]), 5);
        println!("MS painter radius 32: worst step {ms:.1}");
    }
}
