//! Smooth: blurs what is solid and draws the ground's border anew.
use crate::editor::form::Hint;
use crate::editor::form;
use super::field::{Blur, reshape, smooth_step, solidity};
use crate::api::{Cx, Hit};
use crate::tools::brush::{Brush, BrushTool, Canvas, Cover, Swept, Touch, Values, Work, parallel};
use crate::tools::keep::{Keep, Keeper, choices};
use crate::editor::widgets as ui;
use crate::tuning::terrain as t;
use crate::world::S;
use crate::world::mask::Mask;
use std::collections::HashMap;

choices! {
    pub enum Mode {
        /// Keeps the number of blocks.
        Stable = "Stable" => "Keep",
        Melt = "Melt" => "Take off",
        Grow = "Grow" => "Add on",
    }
}
#[derive(Clone)]
pub struct Smooth {
    brush: Brush,
    strength: f32,
    ratio: f32,
    mode: Mode,
    edges: bool,
}
impl Default for Smooth {
    fn default() -> Self {
        // Known from the manual: strength 2, ratio 100 %, Stable, edges fixed.
        Self { brush: Brush::default(), strength: 2.0, ratio: 100.0, mode: Mode::Stable, edges: true }
    }
}
impl Keep for Smooth {
    fn keep(&mut self, k: &mut Keeper) {
        self.brush.keep(k);
        k.field("strength", &mut self.strength);
        k.field("block_ratio", &mut self.ratio);
        k.field("mode", &mut self.mode);
        k.field("fix_edges", &mut self.edges);
    }
}
impl BrushTool for Smooth {
    const ID: &'static str = "smooth";
    const ABOUT: crate::api::About = crate::api::About { what: "Evens out bumps and steps. Use it after shaping terrain.", verb: "Smooth", hands: &[("use", "Hold and drag over the surface")] };
    const NAME: &'static str = "Smooth";
    const TRIES: bool = true;
    const KEY: Option<egui::Key> = Some(egui::Key::U);
    fn brush(&mut self) -> &mut Brush {
        &mut self.brush
    }
    fn options(&mut self, ui: &mut egui::Ui, _: &mut Cx<'_>) {
        self.brush.options(ui);
        ui::slider(ui, &mut self.strength, 0.5..=t::BLUR_MAX, "Strength");
        self.mode.pick(ui, "Mode");
        let state = form::on(&[(self.mode == Mode::Stable && self.ratio != 100.0, "Other amount"), (!self.edges, "Hard edge")], "Standard");
        form::group_with(ui, "More", &state, false, |ui| {
            if self.mode == Mode::Stable {
                form::Number::new(&mut self.ratio, 50.0..=150.0, "Blocks left").unit("%").show(ui);
            }
            form::check(ui, &mut self.edges, "Soft brush edge").hint("The effect fades towards the edge of the brush, so that no step is left.");
        });
    }
    fn work(&mut self, _: Hit, _: &mut Cx<'_>) -> Option<Box<dyn Work>> {
        Some(Box::new(Smoothing::new(self)))
    }
}
struct Smoothing {
    options: Smooth,
    swept: Swept,
    blur: Blur,
    /// The blurred field where the stroke went, with the edges fixed.
    soft: HashMap<S, Box<Values>>,
}
impl Smoothing {
    fn new(options: &Smooth) -> Self {
        Self { options: options.clone(), swept: Swept::new(options.brush), blur: Blur::new(options.strength.max(0.1)), soft: HashMap::new() }
    }
}
const BINS: usize = 4096;
impl Work for Smoothing {
    fn name(&self) -> String {
        "Smooth".into()
    }
    fn reach(&self) -> i32 {
        self.options.brush.radius + self.blur.reach() + t::MATERIAL_REACH
    }
    fn effort(&self) -> f64 {
        Blur::effort(self.options.strength)
    }
    fn step(&mut self, c: &mut Canvas, path: &[Touch]) {
        let moved = self.swept.add(path);
        self.blur.need(moved.iter().map(|m| m.at), solidity(c));
        let fade = (self.options.brush.radius as f32 + 0.5) / t::EDGE_BLOCKS;
        let (blur, swept, edges) = (&self.blur, &self.swept, self.options.edges);
        let made = parallel(&moved, |m| {
            let mut out = blur.done[&m.at].clone();
            let mut raw = Box::new([0.0; 4096]);
            if edges {
                solidity(c)(m.at, &mut raw);
                let far = &swept.far[&m.at];
                for i in 0..4096 {
                    let w = smooth_step((1.0 - far[i]) * fade);
                    out[i] = raw[i] + (out[i] - raw[i]) * w;
                }
            }
            out
        });
        self.soft.extend(moved.iter().map(|m| m.at).zip(made));
        // The level that leaves as many blocks as there were.
        let sections: Vec<S> = self.soft.keys().copied().collect();
        let soft = &self.soft;
        let counted = parallel(&sections, |s| {
            let (v, far) = (&soft[s], &swept.far[s]);
            let mut raw = Box::new([0.0; 4096]);
            solidity(c)(*s, &mut raw);
            let (mut bins, mut solid, mut inside) = (vec![0u32; BINS + 1], 0u32, Mask::EMPTY);
            for i in 0..4096 {
                if far[i] < 1.0 {
                    inside.set(i, true);
                    bins[(v[i].clamp(0.0, 1.0) * BINS as f32) as usize] += 1;
                    solid += u32::from(raw[i] > 0.5);
                }
            }
            (bins, solid, inside, raw)
        });
        let mode = self.options.mode;
        let level = if mode == Mode::Stable {
            let target = (counted.iter().map(|c| f64::from(c.1)).sum::<f64>() * f64::from(self.options.ratio) / 100.0) as i64;
            let mut bins = vec![0i64; BINS + 1];
            counted.iter().for_each(|c| bins.iter_mut().zip(&c.0).for_each(|(a, b)| *a += i64::from(*b)));
            // Of the levels that come nearest, the one closest to a half.
            let (mut above, mut best) = (0i64, (i64::MAX, usize::MAX, 0));
            for level in (0..=BINS).rev() {
                above += bins[level];
                best = best.min(((above - target).abs(), level.abs_diff(BINS / 2), level));
            }
            best.2 as f32 / BINS as f32
        } else {
            0.5
        };
        let (mut inside, mut after) = (Cover::default(), Cover::default());
        for (s, (_, _, here, raw)) in sections.iter().zip(counted) {
            let v = &self.soft[s];
            let mut m = Mask::EMPTY;
            for i in here.iter() {
                let was = raw[i] > 0.5;
                let is = v[i] >= level;
                m.set(i, match mode {
                    Mode::Stable => is,
                    Mode::Melt => was && is,
                    Mode::Grow => was || is,
                });
            }
            after.0.insert(*s, Box::new(m));
            inside.0.insert(*s, Box::new(here));
        }
        reshape(c, &sections, &inside, &after);
    }
}

#[cfg(test)]
mod tests {
    use super::super::field::tests::{canvas, draw, now, top};
    use super::*;
    use crate::tools::brush::line;
    fn hills(x: i32, z: i32) -> i32 {
        40 + if (x.div_euclid(3) + z.div_euclid(3)) & 1 == 0 { 3 } else { 0 }
    }
    fn count(c: &Canvas) -> i64 {
        c.parts.iter().flat_map(|(s, p)| p.mask.iter().map(move |i| (crate::world::block_at(*s, i), p.states[i]))).map(|(p, s)| i64::from(s != 0) - i64::from(c.blocks.get(p) != 0)).sum()
    }
    #[test]
    fn bumps_go_and_the_block_count_stays() {
        let mut c = canvas(hills);
        let options = Smooth { brush: Brush { radius: 10, ..Default::default() }, edges: false, ..Default::default() };
        draw(&mut Smoothing::new(&options), &mut c, &line([0, 41, 0], [12, 41, 5]), 4);
        let tops: Vec<i32> = (-5..=5).map(|x| top(&c, x, 0)).collect();
        assert!(tops.iter().max().unwrap() - tops.iter().min().unwrap() <= 1, "{tops:?}");
        assert!(count(&c).abs() < 260, "{}", count(&c));
        // The surface is grass everywhere, and only the surface.
        (-5..=5).for_each(|x| assert_eq!((now(&c, [x, top(&c, x, 0), 0]), now(&c, [x, top(&c, x, 0) - 1, 0])), (2, 1)));
    }
    #[test]
    fn flat_ground_stays() {
        let mut c = canvas(|_, _| 40);
        for mode in Mode::ALL {
            let options = Smooth { mode: *mode, ..Default::default() };
            draw(&mut Smoothing::new(&options), &mut c, &line([0, 40, 0], [30, 40, 0]), 3);
            assert_eq!(c.parts.values().map(|p| p.mask.count()).sum::<u32>(), 0, "{mode:?}");
        }
    }
    #[test]
    fn radius_32_is_quick() {
        let mut c = canvas(hills);
        let options = Smooth { brush: Brush { radius: 32, ..Default::default() }, ..Default::default() };
        let ms = draw(&mut Smoothing::new(&options), &mut c, &line([0, 41, 0], [60, 41, 30]), 5);
        println!("MS smooth radius 32: worst step {ms:.1}");
    }
}
