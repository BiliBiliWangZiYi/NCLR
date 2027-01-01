//! Sculpt Draw: pushes the surface out (or in) along its normal, with the blocks that are there.
use crate::editor::form::Hint;
use crate::editor::form;
use super::field::plus;
use crate::api::{Cx, Hit};
use crate::masks::{SIDES, normal};
use crate::tools::brush::{Brush, BrushTool, Canvas, Here, Touch, Work, parallel, sections_of};
use crate::tools::keep::{Keep, Keeper};
use crate::tuning::terrain as t;
use crate::world::states::is;
use crate::world::{AIR, P, S, block_at, index_in, section_of};
use std::collections::{HashMap, HashSet};

#[derive(Clone)]
pub struct Sculpt {
    brush: Brush,
    strength: f32,
    invert: bool,
    mask_y: bool,
    denoise: bool,
}
impl Default for Sculpt {
    fn default() -> Self {
        Self { brush: Brush::default(), strength: 1.0, invert: false, mask_y: false, denoise: true }
    }
}
impl Keep for Sculpt {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("radius", &mut self.brush.radius);
        k.field("strength", &mut self.strength);
        k.field("invert", &mut self.invert);
        k.field("mask_y", &mut self.mask_y);
        k.field("denoise", &mut self.denoise);
    }
}
impl BrushTool for Sculpt {
    const ID: &'static str = "sculpt_draw";
    const ABOUT: crate::api::About = crate::api::About { what: "Pushes terrain out or in along its own surface, so it works on cliffs and overhangs too.", verb: "Sculpt", hands: &[("use", "Hold and drag over the surface")] };
    const NAME: &'static str = "Sculpt draw";
    const TRIES: bool = true;
    fn brush(&mut self) -> &mut Brush {
        &mut self.brush
    }
    fn options(&mut self, ui: &mut egui::Ui, _: &mut Cx<'_>) {
        form::Number::new(&mut self.brush.radius, 1..=t::RADIUS_MAX, "Size").unit("blocks").show(ui);
        form::Number::new(&mut self.strength, 0.0..=5.0, "Strength").log().show(ui);
        form::check(ui, &mut self.invert, "Carve instead");
        form::check(ui, &mut self.mask_y, "Only up and down").hint("Moves the ground straight up or down, not out of the side of a cliff.");
        form::check(ui, &mut self.denoise, "Tidy up").hint("Takes away single blocks and fills single holes the stroke would leave.");
    }
    fn work(&mut self, _: Hit, _: &mut Cx<'_>) -> Option<Box<dyn Work>> {
        (self.strength > 0.0).then(|| Box::new(Pushing::new(self)) as Box<dyn Work>)
    }
}
/// How strongly a block is pushed (0 to 1), and the sum of the ways.
type Push = [f32; 4];
struct Pushing {
    options: Sculpt,
    /// Blocks the middle is pushed.
    far: f32,
    field: HashMap<S, Box<[Push; 4096]>>,
    /// The ground after pushing, before the denoising.
    warped: HashMap<S, Box<[u32; 4096]>>,
    last: Option<P>,
}
impl Pushing {
    fn new(options: &Sculpt) -> Self {
        let r = options.brush.radius as f32;
        let [a, b, most] = t::SCULPT_PUSH;
        Self { options: options.clone(), far: (options.strength * (a + r * b)).min(1.0 + r * most), field: HashMap::new(), warped: HashMap::new(), last: None }
    }
}
impl Work for Pushing {
    fn name(&self) -> String {
        "Sculpt draw".into()
    }
    fn reach(&self) -> i32 {
        self.options.brush.radius * 2 + self.far.ceil() as i32 * 2 + 2
    }
    fn step(&mut self, c: &mut Canvas, path: &[Touch]) {
        let r = self.options.brush.radius;
        let gap = r / t::TOUCHES_PER_RADIUS;
        let mut touches: Vec<(P, [f32; 3])> = Vec::new();
        for (i, p) in path.iter().enumerate() {
            if self.last.is_some_and(|l| l == p.at || i + 1 < path.len() && (0..3).all(|k| (l[k] - p.at[k]).abs() < gap)) {
                continue;
            }
            self.last = Some(p.at);
            let mut h = c.here();
            let n = normal(&mut h.blocks, &c.states, p.at, (r / 2).clamp(2, 10)).unwrap_or(p.face.map(|v| v as f32));
            touches.push((p.at, if self.options.mask_y { [0.0, if n[1] < -0.3 { -1.0 } else { 1.0 }, 0.0] } else { n }));
        }
        if touches.is_empty() {
            return;
        }
        let (far, size) = (self.far, r as f32 + 0.5);
        let around = r + far.ceil() as i32 + 1;
        let mut sections: Vec<S> = touches.iter().flat_map(|(at, _)| sections_of(&crate::world::Bounds { min: at.map(|v| v - around), max: at.map(|v| v + around) })).collect();
        sections.sort_unstable();
        sections.dedup();
        let invert = self.options.invert;
        let field = &self.field;
        let fields = parallel(&sections, |s| {
            let mut out = field.get(s).cloned().unwrap_or_else(|| Box::new([[0.0; 4]; 4096]));
            let mut changed = false;
            for (at, n) in &touches {
                let low: P = std::array::from_fn(|i| (at[i] - around).max(s[i] * 16));
                let high: P = std::array::from_fn(|i| (at[i] + around).min(s[i] * 16 + 15));
                for y in low[1]..=high[1] {
                    for z in low[2]..=high[2] {
                        for x in low[0]..=high[0] {
                            let d = [x - at[0], y - at[1], z - at[2]].map(|v| v as f32);
                            let along = d[0] * n[0] + d[1] * n[1] + d[2] * n[2];
                            let beside = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2] - along * along).max(0.0) / (size * size);
                            if beside >= 1.0 {
                                continue;
                            }
                            // Full where the surface goes, fading out behind it and far before it.
                            let fade = if invert { if along > 0.0 { 1.0 - along / size } else { 1.0 + (along + far).min(0.0) / size } } else if along > far + 0.5 { 0.0 } else { 1.0 + along.min(0.0) / size };
                            let w = (1.0 - beside) * (1.0 - beside) * fade.max(0.0);
                            if w > 0.0 {
                                let p = &mut out[index_in([x, y, z])];
                                p[0] = p[0].max(w);
                                (0..3).for_each(|i| p[i + 1] += n[i] * w * w);
                                changed = true;
                            }
                        }
                    }
                }
            }
            changed.then_some(out)
        });
        let mut dirty: Vec<S> = Vec::new();
        for (s, f) in sections.into_iter().zip(fields) {
            if let Some(f) = f {
                self.field.insert(s, f);
                dirty.push(s);
            }
        }
        let way = if invert { far } else { -far };
        let field = &self.field;
        let warped = parallel(&dirty, |s| {
            let mut h = c.here();
            let mut out = Box::new([0; 4096]);
            c.blocks.section(*s, &mut out);
            for (i, f) in field[s].iter().enumerate().filter(|f| f.1[0] > 0.0) {
                let long = (f[1] * f[1] + f[2] * f[2] + f[3] * f[3]).sqrt().max(1e-6);
                let p = block_at(*s, i);
                let from: P = std::array::from_fn(|k| p[k] + (f[k + 1] / long * way * f[0]).round() as i32);
                if from != p {
                    out[i] = h.get(from);
                }
            }
            out
        });
        self.warped.extend(dirty.iter().copied().zip(warped));
        // Denoising looks one block over the border.
        let mut near: HashSet<S> = HashSet::new();
        for s in &dirty {
            near.extend((0..27).map(|i| plus(*s, [i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1])).filter(|s| self.field.contains_key(s)));
        }
        let near: Vec<S> = near.into_iter().collect();
        let this = &*self;
        c.each(&near, |s| *s, false, |h, s, _| {
            for (i, f) in this.field[&s].iter().enumerate() {
                if f[0] > 0.0 {
                    let p = block_at(s, i);
                    let state = if this.options.denoise { this.cleaned(h, p) } else { this.at(h, p) };
                    h.set(p, state);
                }
            }
        });
    }
}
impl Pushing {
    /// The pushed ground at `p`.
    fn at(&self, h: &mut Here<'_>, p: P) -> u32 {
        self.warped.get(&section_of(p)).map_or_else(|| h.get(p), |o| o[index_in(p)])
    }
    fn solid(&self, h: &mut Here<'_>, p: P) -> bool {
        let s = self.at(h, p);
        h.states.is(s, is::SOLID)
    }
    /// Solid once single blocks and holes are gone: what most of the 27 blocks round it are.
    fn stays(&self, h: &mut Here<'_>, p: P) -> bool {
        let own = self.solid(h, p);
        let pushed = self.field.get(&section_of(p)).is_some_and(|f| f[index_in(p)][0] * self.far >= 0.5);
        // Only the border can have noise.
        if !pushed || SIDES.iter().all(|d| self.solid(h, plus(p, *d)) == own) {
            return own;
        }
        (0..27).filter(|i| self.solid(h, plus(p, [i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1]))).count() >= 14
    }
    fn cleaned(&self, h: &mut Here<'_>, p: P) -> u32 {
        let state = self.at(h, p);
        let (up, down) = (plus(p, [0, 1, 0]), plus(p, [0, -1, 0]));
        let was = h.states.is(state, is::SOLID);
        if !self.stays(h, p) {
            return if was { AIR } else { state };
        }
        let (over, stays) = (self.solid(h, up), self.stays(h, up));
        // The top block stays the top one.
        let from = match (was, over, stays) {
            (true, true, false) => Some(up),
            (true, false, true) => Some(down),
            (false, _, false) => Some(down),
            (false, ..) => SIDES[2..].iter().chain(&SIDES[..2]).map(|d| plus(p, *d)).find(|q| self.solid(h, *q)),
            _ => None,
        };
        from.map(|q| self.at(h, q)).filter(|s| h.states.is(*s, is::SOLID)).unwrap_or(state)
    }
}

#[cfg(test)]
mod tests {
    use super::super::field::tests::{canvas, draw, now, top};
    use super::*;
    use crate::tools::brush::line;
    fn tool(r: i32, strength: f32) -> Sculpt {
        Sculpt { brush: Brush { radius: r, ..Default::default() }, strength, ..Default::default() }
    }
    #[test]
    fn a_stroke_makes_a_ridge_of_the_same_ground() {
        let mut c = canvas(|_, _| 40);
        let mut w = Pushing::new(&tool(8, 3.0));
        draw(&mut w, &mut c, &line([0, 40, 0], [30, 40, 0]), 4);
        let far = w.far.round() as i32;
        assert!(far >= 3);
        for x in 5..25 {
            let y = top(&c, x, 0);
            assert!((y - 40 - far).abs() <= 1, "{x}: {y}");
            assert_eq!([now(&c, [x, y, 0]), now(&c, [x, y - 1, 0])], [2, 1]);
        }
        assert_eq!([top(&c, 15, 9), top(&c, -9, 0)], [40, 40]);
        let mut c = canvas(|_, _| 40);
        draw(&mut Pushing::new(&Sculpt { invert: true, ..tool(8, 3.0) }), &mut c, &line([0, 40, 0], [30, 40, 0]), 4);
        assert!((top(&c, 15, 0) - 40 + far).abs() <= 1, "{}", top(&c, 15, 0));
        assert_eq!(now(&c, [15, top(&c, 15, 0), 0]), 2);
    }
    #[test]
    fn walls_are_pushed_sideways() {
        let mut c = canvas(|x, _| if x < 0 { 70 } else { 20 });
        draw(&mut Pushing::new(&tool(8, 3.0)), &mut c, &[[-1, 45, 0]], 1);
        assert_ne!(now(&c, [2, 45, 0]), AIR);
        assert_eq!(now(&c, [0, 58, 0]), AIR);
    }
    #[test]
    fn radius_32_is_quick() {
        let mut c = canvas(|x, z| 40 + (x + z).rem_euclid(3));
        let ms = draw(&mut Pushing::new(&tool(32, 3.0)), &mut c, &line([0, 41, 0], [60, 41, 30]), 5);
        println!("MS sculpt radius 32: worst step {ms:.1}");
    }
}
