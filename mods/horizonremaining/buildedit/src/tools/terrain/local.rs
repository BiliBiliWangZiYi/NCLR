//! Brushes that look at the blocks as they were and decide each one for itself: weld, melt,
//! distort, roughen, shatter, blend.
use crate::editor::form::Hint;
use crate::editor::form;
use super::field::{Blur, emptied, plus, reshape, solidity};
use crate::api::{Cx, Hit, Lay};
use crate::masks::SIDES;
use crate::noise::{self, simplex, white};
use crate::tools::brush::{Brush, BrushTool, Canvas, Cover, Swept, Touch, Work};
use crate::tools::flat::Flat;
use crate::tools::keep::{Keep, Keeper, choices};
use crate::editor::widgets as ui;
use crate::tuning::terrain as t;
use crate::world::mask::Mask;
use crate::world::states::is;
use crate::world::{P, S, block_at};

fn far(b: &Brush) -> i32 {
    b.radius + 2
}

// ---- Weld and melt

#[derive(Clone)]
pub struct Weld {
    brush: Brush,
    strength: f32,
    threshold: f32,
    replace: bool,
}
impl Default for Weld {
    fn default() -> Self {
        Self { brush: Brush::default(), strength: t::WELD_STRENGTH, threshold: t::WELD_THRESHOLD, replace: false }
    }
}
impl Keep for Weld {
    fn keep(&mut self, k: &mut Keeper) {
        self.brush.keep(k);
        k.field("strength", &mut self.strength);
        k.field("threshold", &mut self.threshold);
        k.field("replace_solid", &mut self.replace);
    }
}
impl BrushTool for Weld {
    const ID: &'static str = "weld";
    const ABOUT: crate::api::About = crate::api::About { what: "Fills small gaps, holes and inner corners, joining what lies close together.", verb: "Weld", hands: &[("use", "Hold and drag")] };
    const NAME: &'static str = "Weld";
    const TRIES: bool = true;
    const KEY: Option<egui::Key> = Some(egui::Key::J);
    fn brush(&mut self) -> &mut Brush {
        &mut self.brush
    }
    fn options(&mut self, ui: &mut egui::Ui, _: &mut Cx<'_>) {
        self.brush.options(ui);
        ui::slider(ui, &mut self.strength, 0.5..=t::BLUR_MAX, "Strength");
        form::Number::new(&mut self.threshold, 0.05..=0.95, "Fills from").percent().least(0.01).most(0.99).show(ui).hint("How much of the room round a gap must be solid for it to be filled. Lower fills more.");
        form::check(ui, &mut self.replace, "Change old blocks too").hint("Also turns the solid blocks under the brush into the block in hand.");
    }
    fn work(&mut self, at: Hit, cx: &mut Cx<'_>) -> Option<Box<dyn Work>> {
        Some(Box::new(Welding { swept: Swept::new(self.brush), strength: self.strength, blur: Blur::new(self.strength.max(0.1)), threshold: self.threshold, add: Some((cx.lay_stroke(self.brush.bounds(at.pos)), self.replace)), after: Cover::default(), inside: Cover::default() }))
    }
}
#[derive(Clone, Default)]
pub struct Melt(Weld);
impl Keep for Melt {
    fn keep(&mut self, k: &mut Keeper) {
        self.0.brush.keep(k);
        k.field("strength", &mut self.0.strength);
        k.field("threshold", &mut self.0.threshold);
    }
}
impl BrushTool for Melt {
    const ID: &'static str = "melt";
    const ABOUT: crate::api::About = crate::api::About { what: "Wears away edges and thin parts, as if worn by water.", verb: "Melt", hands: &[("use", "Hold and drag")] };
    const NAME: &'static str = "Melt";
    const TRIES: bool = true;
    const KEY: Option<egui::Key> = Some(egui::Key::K);
    fn brush(&mut self) -> &mut Brush {
        &mut self.0.brush
    }
    fn options(&mut self, ui: &mut egui::Ui, _: &mut Cx<'_>) {
        self.0.brush.options(ui);
        ui::slider(ui, &mut self.0.strength, 0.5..=t::BLUR_MAX, "Strength");
        form::Number::new(&mut self.0.threshold, 0.05..=0.95, "Holds from").percent().least(0.01).most(0.99).show(ui).hint("How much of the room round a block must be solid for it to stay. Higher wears away more.");
    }
    fn work(&mut self, _: Hit, _: &mut Cx<'_>) -> Option<Box<dyn Work>> {
        Some(Box::new(Welding { swept: Swept::new(self.0.brush), strength: self.0.strength, blur: Blur::new(self.0.strength.max(0.1)), threshold: self.0.threshold, add: None, after: Cover::default(), inside: Cover::default() }))
    }
}
struct Welding {
    swept: Swept,
    strength: f32,
    blur: Blur,
    threshold: f32,
    /// The block that fills gaps, and whether it takes the place of ground too; None melts.
    add: Option<(Lay, bool)>,
    /// Melting: the blocks looked at, and those that stay.
    inside: Cover,
    after: Cover,
}
impl Work for Welding {
    fn name(&self) -> String {
        if self.add.is_some() { "Weld" } else { "Melt" }.into()
    }
    fn reach(&self) -> i32 {
        far(&self.swept.brush) + self.blur.reach() + t::MATERIAL_REACH
    }
    fn effort(&self) -> f64 {
        Blur::effort(self.strength)
    }
    fn step(&mut self, c: &mut Canvas, path: &[Touch]) {
        let moved: Vec<_> = self.swept.add(path).into_iter().filter(|m| !m.new.is_empty()).collect();
        self.blur.need(moved.iter().map(|m| m.at), solidity(c));
        let (blur, least) = (&self.blur, self.threshold);
        if let Some((lay, replace)) = &self.add {
            c.each(&moved, |m| m.at, true, |h, s, m| {
                let v = &blur.done[&s];
                for i in m.new.iter().filter(|i| v[*i] > least + 1e-4) {
                    let p = block_at(s, i);
                    if *replace || !h.solid(p) {
                        h.set(p, lay.at(p));
                    }
                }
            });
            return;
        }
        for m in &moved {
            let v = &blur.done[&m.at];
            let mut solid = Box::new([0.0; 4096]);
            solidity(c)(m.at, &mut solid);
            let inside = self.inside.0.entry(m.at).or_insert_with(|| Box::new(Mask::EMPTY));
            let after = self.after.0.entry(m.at).or_insert_with(|| Box::new(Mask::EMPTY));
            for i in m.new.iter() {
                inside.set(i, true);
                after.set(i, solid[i] > 0.5 && v[i] > least - 1e-4);
            }
        }
        let sections: Vec<S> = moved.iter().map(|m| m.at).collect();
        reshape(c, &sections, &self.inside, &self.after);
    }
}

// ---- The others: a function of a block and how far out it is

/// What a [`Local`] tool does to one block.
type Change = Box<dyn Fn(&mut crate::tools::brush::Here<'_>, P, f32) + Send + Sync>;
struct Local {
    name: &'static str,
    swept: Swept,
    more: i32,
    /// The change depends on the distance to the stroke: near blocks are decided again.
    fades: bool,
    change: Change,
}
impl Work for Local {
    fn name(&self) -> String {
        self.name.into()
    }
    fn reach(&self) -> i32 {
        far(&self.swept.brush).saturating_add(self.more)
    }
    fn step(&mut self, c: &mut Canvas, path: &[Touch]) {
        let moved = self.swept.add(path);
        let (far, change) = (&self.swept.far, &self.change);
        if self.fades {
            c.each(&moved, |m| m.at, false, |h, s, _| far[&s].iter().enumerate().filter(|v| *v.1 < 1.0).for_each(|(i, v)| change(h, block_at(s, i), *v)));
        } else {
            c.each(&moved, |m| m.at, true, |h, s, m| m.new.iter().for_each(|i| change(h, block_at(s, i), 0.0)));
        }
    }
}

#[derive(Clone)]
pub struct Distort {
    brush: Brush,
    scale: [f32; 3],
    seed: u64,
    distance: [f32; 3],
    apart: bool,
    edges: bool,
    flat: Flat,
}
impl Default for Distort {
    fn default() -> Self {
        Self { brush: Brush::default(), scale: [t::DISTORT[0]; 3], seed: 0, distance: [t::DISTORT[1]; 3], apart: false, edges: true, flat: Flat::default() }
    }
}
impl Keep for Distort {
    fn keep(&mut self, k: &mut Keeper) {
        self.brush.keep(k);
        k.field("scale", &mut self.scale);
        k.field("seed", &mut self.seed);
        k.field("distance", &mut self.distance);
        k.field("distance_per_axis", &mut self.apart);
        k.field("smooth_edges", &mut self.edges);
    }
}
impl BrushTool for Distort {
    const ID: &'static str = "distort";
    const ABOUT: crate::api::About = crate::api::About { what: "Bends blocks out of line with noise. Turns straight walls and flat cliffs into natural ones.", verb: "Distort", hands: &[("use", "Hold and drag")] };
    const NAME: &'static str = "Distort";
    const TRIES: bool = true;
    fn brush(&mut self) -> &mut Brush {
        &mut self.brush
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        self.brush.options(ui);
        let layers = ["minecraft:stone", "minecraft:dirt", "minecraft:sand"].map(|b| cx.states.parse(b).unwrap_or(0));
        let (scale, seed, far) = (self.scale, self.seed, self.distance);
        self.flat.show(ui, cx, "Straight layers after this tool went over them, seen from the side.", (scale.map(f32::to_bits), far.map(f32::to_bits), seed), &layers, |p| {
            let at = [f64::from(p[0]), f64::from(p[1])];
            let at = [at[0] / f64::from(scale[0].max(0.01)), at[1] / f64::from(scale[1].max(0.01)), 0.0];
            let y = p[1] + (simplex(at, seed.wrapping_add(7920)) * far[1]).round() as i32;
            Some(y.div_euclid(4).rem_euclid(3) as usize)
        });
        noise::scale(ui, &mut self.scale, "Wave size", t::SCALE_MAX);
        if self.apart {
            for (v, axis) in self.distance.iter_mut().zip(["X", "Y", "Z"]) {
                ui::slider(ui, v, 0.0..=32.0, &format!("Distance {axis}"));
            }
        } else {
            form::Number::new(&mut self.distance[0], 0.0..=32.0, "Distance").unit("blocks").show(ui);
            self.distance = [self.distance[0]; 3];
        }
        let state = form::on(&[(self.apart, "Own distances"), (!self.edges, "Hard edge")], "Standard");
        form::group_with(ui, "More", &state, false, |ui| {
            form::check(ui, &mut self.edges, "Soft brush edge").hint("The effect fades towards the edge of the brush, so that no step is left.");
            form::check(ui, &mut self.apart, "Distance per axis");
            noise::seed_field(ui, &mut self.seed);
        });
    }
    fn work(&mut self, _: Hit, _: &mut Cx<'_>) -> Option<Box<dyn Work>> {
        let (scale, seed, distance, edges) = (self.scale, self.seed, self.distance, self.edges);
        let more = distance.iter().fold(0.0f32, |a, b| a.max(b.abs())).ceil().min(1e9) as i32 + 1;
        let change: Change = Box::new(move |h, p, far| {
            let part = if edges { super::field::smooth_step((1.0 - far) * 2.0) } else { 1.0 };
            let at: [f64; 3] = std::array::from_fn(|i| f64::from(p[i]) / f64::from(scale[i].max(0.01)));
            let from: P = std::array::from_fn(|i| p[i] + (simplex(at, seed.wrapping_add(i as u64 * 7919 + 1)) * distance[i] * part).round() as i32);
            let state = h.get(from);
            h.set(p, state);
        });
        Some(Box::new(Local { name: "Distort", swept: Swept::new(self.brush), more, fades: edges, change }))
    }
}

#[derive(Clone)]
pub struct Roughen {
    brush: Brush,
    faces: i32,
    ratio: f32,
    /// Of the next stroke, so that it does what was shown before.
    seed: u64,
}
impl Default for Roughen {
    fn default() -> Self {
        Self { brush: Brush::default(), faces: 1, ratio: t::ROUGHEN_RATIO, seed: 0 }
    }
}
impl Keep for Roughen {
    fn keep(&mut self, k: &mut Keeper) {
        self.brush.keep(k);
        k.field("faces", &mut self.faces);
        k.field("ratio", &mut self.ratio);
    }
}
impl BrushTool for Roughen {
    const ID: &'static str = "roughen";
    const ABOUT: crate::api::About = crate::api::About { what: "Takes single blocks off smooth surfaces, so that they look weathered.", verb: "Roughen", hands: &[("use", "Hold and drag over the surface")] };
    const NAME: &'static str = "Roughen";
    const TRIES: bool = true;
    fn done(&mut self) {
        self.seed = noise::random_seed();
    }
    fn brush(&mut self) -> &mut Brush {
        &mut self.brush
    }
    fn options(&mut self, ui: &mut egui::Ui, _: &mut Cx<'_>) {
        self.brush.options(ui);
        form::Number::new(&mut self.ratio, 0.0..=1.0, "Amount").percent().hold().show(ui);
        form::Number::new(&mut self.faces, 1..=4, "Open sides").most(6.0).show(ui).hint("Takes away only blocks with at least this many sides open to the air. 1 is any surface.");
    }
    fn work(&mut self, _: Hit, _: &mut Cx<'_>) -> Option<Box<dyn Work>> {
        let (faces, ratio, seed) = (self.faces as usize, self.ratio, self.seed);
        let change: Change = Box::new(move |h, p, _| {
            if h.solid(p) && SIDES.iter().filter(|d| !h.solid(plus(p, **d))).count() >= faces && white(p, seed) < ratio {
                let to = emptied(h, p);
                h.set(p, to);
            }
        });
        Some(Box::new(Local { name: "Roughen", swept: Swept::new(self.brush), more: 1, fades: false, change }))
    }
}

choices! {
    pub enum Cracks {
        Three = "3D" => "All directions",
        X = "Along X",
        Y = "Along Y",
        Z = "Along Z",
    }
}
#[derive(Clone)]
pub struct Shatter {
    brush: Brush,
    scale: f32,
    width: f32,
    seed: u64,
    cracks: Cracks,
    fill: bool,
    flat: Flat,
}
impl Default for Shatter {
    fn default() -> Self {
        Self { brush: Brush::default(), scale: t::SHATTER[0], width: t::SHATTER[1], seed: 0, cracks: Cracks::Three, fill: false, flat: Flat::default() }
    }
}
impl Keep for Shatter {
    fn keep(&mut self, k: &mut Keeper) {
        self.brush.keep(k);
        k.field("scale", &mut self.scale);
        k.field("width", &mut self.width);
        k.field("seed", &mut self.seed);
        k.field("cracks", &mut self.cracks);
        k.field("active_block", &mut self.fill);
    }
}
impl Shatter {
    /// Whether a place lies in a crack.
    fn crack(&self) -> impl Fn(P) -> bool + Send + use<> {
        let (scale, width, seed, cracks) = (f64::from(self.scale.max(0.5)), self.width, self.seed, self.cracks);
        move |p| {
            let mut at = p.map(|v| (f64::from(v) + 0.5) / scale);
            if let Some(i) = [Cracks::X, Cracks::Y, Cracks::Z].iter().position(|c| *c == cracks) {
                at[i] = 0.5;
            }
            noise::edge(at, seed, 1.0) * scale as f32 <= width * 0.5
        }
    }
}
impl BrushTool for Shatter {
    const ID: &'static str = "shatter";
    const ABOUT: crate::api::About = crate::api::About { what: "Cracks solid blocks into pieces with gaps between them. For ruins and broken ice.", verb: "Shatter", hands: &[("use", "Hold and drag")] };
    const NAME: &'static str = "Shatter";
    const TRIES: bool = true;
    fn brush(&mut self) -> &mut Brush {
        &mut self.brush
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        self.brush.options(ui);
        let blocks = [cx.states.parse("minecraft:stone").unwrap_or(0), *cx.active];
        let (crack, fill) = (self.crack(), self.fill);
        self.flat.show(ui, cx, "The pieces and the cracks between them, seen from above.", (self.scale.to_bits(), self.width.to_bits(), self.seed, self.cracks.shown(), fill), &blocks, |p| {
            if crack([p[0], 0, p[1]]) { fill.then_some(1) } else { Some(0) }
        });
        form::Number::new(&mut self.scale, 2.0..=64.0, "Piece size").unit("blocks").show(ui);
        form::Number::new(&mut self.width, 0.5..=8.0, "Crack width").unit("blocks").show(ui);
        let state = form::on(&[(self.cracks != Cracks::Three, self.cracks.shown()), (self.fill, "Filled")], "Standard");
        form::group_with(ui, "More", &state, false, |ui| {
            self.cracks.combo(ui, "Cracks");
            form::check(ui, &mut self.fill, "Fill the cracks").hint("Lays the block in hand into the cracks instead of leaving them empty.");
            noise::seed_field(ui, &mut self.seed);
        });
    }
    fn work(&mut self, hit: Hit, cx: &mut Cx<'_>) -> Option<Box<dyn Work>> {
        let crack = self.crack();
        let fill = self.fill.then(|| cx.lay_stroke(self.brush.bounds(hit.pos)));
        let change: Change = Box::new(move |h, p, _| {
            if !h.solid(p) {
                return;
            }
            if crack(p) {
                let to = fill.as_ref().map_or_else(|| emptied(h, p), |l| l.at(p));
                h.set(p, to);
            }
        });
        Some(Box::new(Local { name: "Shatter", swept: Swept::new(self.brush), more: 1, fades: false, change }))
    }
}

/// Only the name is known: ours mixes materials where they meet.
#[derive(Clone)]
pub struct Blend {
    brush: Brush,
    range: i32,
    strength: f32,
    /// Of the next stroke, so that it does what was shown before.
    seed: u64,
    flat: Flat,
}
impl Default for Blend {
    fn default() -> Self {
        Self { brush: Brush::default(), range: 2, strength: 0.6, seed: 0, flat: Flat::default() }
    }
}
impl Keep for Blend {
    fn keep(&mut self, k: &mut Keeper) {
        self.brush.keep(k);
        k.field("range", &mut self.range);
        k.field("strength", &mut self.strength);
    }
}
impl BrushTool for Blend {
    const ID: &'static str = "blend";
    const ABOUT: crate::api::About = crate::api::About { what: "Mixes blocks where two kinds meet, so that a hard border turns soft.", verb: "Blend", hands: &[("use", "Hold and drag along the border")] };
    const NAME: &'static str = "Blend";
    const TRIES: bool = true;
    fn done(&mut self) {
        self.seed = noise::random_seed();
    }
    fn brush(&mut self) -> &mut Brush {
        &mut self.brush
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        self.brush.options(ui);
        let blocks = ["minecraft:stone", "minecraft:sand"].map(|b| cx.states.parse(b).unwrap_or(0));
        let (range, strength, seed) = (self.range.max(1), self.strength, self.seed);
        self.flat.show(ui, cx, "Two blocks beside each other after this tool went over them.", (range, strength.to_bits(), seed), &blocks, |p| {
            let half = |x: i32| usize::from(x >= crate::tools::flat::SEEN[0] as i32 / 2);
            let at = [p[0], 0, p[1]];
            let x = if white(at, seed) < strength { p[0] + (white(at, seed.wrapping_add(3)) * (2 * range + 1) as f32) as i32 - range } else { p[0] };
            Some(half(x))
        });
        form::Number::new(&mut self.range, 1..=8, "Reach").unit("blocks").show(ui).hint("How far the two materials wander into each other.");
        form::Number::new(&mut self.strength, 0.0..=1.0, "Strength").percent().show(ui);
    }
    fn work(&mut self, _: Hit, _: &mut Cx<'_>) -> Option<Box<dyn Work>> {
        let (range, strength, seed) = (self.range.max(1), self.strength, self.seed);
        let change: Change = Box::new(move |h, p, _| {
            let usable = |h: &crate::tools::brush::Here<'_>, s| h.states.is(s, is::FULL) && !h.states.is(s, is::DATA);
            let old = h.get(p);
            if !usable(h, old) || white(p, seed) >= strength || !crate::masks::surface(&mut h.blocks, h.states, p) {
                return;
            }
            // A few tries to find another place on the surface.
            for n in 1..9 {
                let q: P = std::array::from_fn(|i| p[i] + (white(p, seed.wrapping_add(n * 3 + i as u64)) * (2 * range + 1) as f32) as i32 - range);
                let s = h.get(q);
                if q != p && usable(h, s) && crate::masks::surface(&mut h.blocks, h.states, q) {
                    return h.set(p, s);
                }
            }
        });
        Some(Box::new(Local { name: "Blend", swept: Swept::new(self.brush), more: self.range.saturating_add(1), fades: false, change }))
    }
}

#[cfg(test)]
mod tests {
    use super::super::field::tests::{canvas, draw, now, top};
    use super::*;
    use crate::tools::brush::line;
    use crate::world::AIR;
    fn welding(r: i32, add: Option<(Lay, bool)>) -> Welding {
        Welding { swept: Swept::new(Brush { radius: r, ..Default::default() }), strength: 2.0, blur: Blur::new(2.0), threshold: 0.5, add, inside: Cover::default(), after: Cover::default() }
    }
    fn trench(x: i32, _: i32) -> i32 {
        if (0..2).contains(&x) { 36 } else { 40 }
    }
    fn ridge(x: i32, _: i32) -> i32 {
        if (0..2).contains(&x) { 44 } else { 40 }
    }
    #[test]
    fn welding_fills_gaps_and_melting_takes_edges() {
        let path = line([0, 40, -10], [0, 40, 10]);
        let mut c = canvas(trench);
        draw(&mut welding(6, Some((Lay::one(3), false))), &mut c, &path, 3);
        assert!(top(&c, 0, 0) >= 39 && now(&c, [0, 38, 0]) == 3 && now(&c, [4, 40, 0]) == 2, "{}", top(&c, 0, 0));
        let mut c = canvas(ridge);
        draw(&mut welding(6, None), &mut c, &path, 3);
        assert!(top(&c, 0, 0) <= 41, "{}", top(&c, 0, 0));
        assert_eq!([now(&c, [0, top(&c, 0, 0), 0]), now(&c, [5, 40, 0])], [2, 2]);
        for add in [None, Some((Lay::one(3), false))] {
            let mut c = canvas(|_, _| 40);
            draw(&mut welding(6, add), &mut c, &path, 3);
            assert_eq!(c.parts.len(), 0);
        }
    }
    #[test]
    fn local_tools_change_only_the_brush() {
        let (mut cracks, mut all) = (0, 0);
        let scale = 8.0;
        for x in -20..20 {
            for z in -20..20 {
                all += 1;
                cracks += i32::from(noise::edge([f64::from(x) / scale, 0.5, f64::from(z) / scale], 0, 1.0) * scale as f32 <= 0.75);
            }
        }
        assert!((all / 20..all / 2).contains(&cracks), "{cracks} of {all}");
        let mut c = canvas(|_, _| 40);
        let change: Change = Box::new(|h, p, _| h.set(p, AIR));
        draw(&mut Local { name: "", swept: Swept::new(Brush { radius: 2, ..Default::default() }), more: 0, fades: true, change }, &mut c, &[[0, 40, 0]], 1);
        assert_eq!([top(&c, 0, 0), top(&c, 3, 0)], [37, 40]);
    }
}
