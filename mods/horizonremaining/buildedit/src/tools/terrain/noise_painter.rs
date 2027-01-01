//! Noise Painter: a list of blocks spread by noise.
use crate::editor::form::Hint;
use crate::editor::form;
use crate::editor::thumbnail::{TILE, apart, tiles};
use std::collections::HashMap;
use super::materials::Paint;
use crate::api::{Cx, Hit};
use crate::noise::Noise;
use crate::tools::brush::{Brush, BrushTool, Canvas, Swept, Touch, Work};
use crate::tools::keep::{BlockList, Keep, Keeper, Values, choices};
use crate::tuning::terrain as t;
use crate::world::states::States;
use crate::tools::surface::{Goes, Surface};
use crate::world::{P, block_at};

choices! {
    pub enum By {
        Threshold = "Threshold" => "Limit",
        Percent = "Percent" => "Share",
    }
}
#[derive(Clone)]
pub struct NoisePainter {
    brush: Brush,
    noise: Noise,
    /// Off: the same all the way down.
    deep: bool,
    paint: Paint,
    by: By,
    blocks: BlockList,
    /// Every block with a direction faces another way.
    turned: bool,
    goes: Goes,
    surface: Surface,
    shown: Option<Shown>,
}
impl Default for NoisePainter {
    fn default() -> Self {
        let blocks = BlockList::of(&[("minecraft:stone", 0.4), ("minecraft:cobblestone", 0.7), ("minecraft:andesite", 1.0)]);
        Self { brush: Brush::default(), noise: Noise::default(), deep: true, paint: Paint { surface: true, ..Default::default() }, by: By::Threshold, blocks, turned: false, goes: Goes::Brush, surface: Surface::default(), shown: None }
    }
}
/// Blocks beside and below each other in the preview.
const SEEN: [usize; 2] = [44, 20];
/// The previews and what they were made from.
#[derive(Clone)]
struct Shown {
    noise: Noise,
    deep: bool,
    limits: Vec<(u32, f32)>,
    picture: egui::TextureHandle,
    samples: Vec<f32>,
}
impl Keep for NoisePainter {
    fn keep(&mut self, k: &mut Keeper) {
        self.brush.keep(k);
        k.field("noise", &mut self.noise);
        k.field("three_dimensional", &mut self.deep);
        self.paint.keep(k);
        k.field("block_mode", &mut self.by);
        k.field("blocks", &mut self.blocks);
        k.field("random_direction", &mut self.turned);
        k.field("covers", &mut self.goes);
        self.surface.keep(k);
    }
}
impl NoisePainter {
    /// The block of a place, for filling without the brush (operation "Noise fill").
    pub fn filler(&mut self, states: &States) -> impl Fn(P) -> Option<u32> + Send + use<> {
        self.blocks.find(states);
        let (limits, noise, deep) = (self.limits(), self.noise.clone(), self.deep || self.noise.stands());
        let ways = self.ways(states);
        move |p| choose(&limits, noise.block(if deep { p } else { [p[0], 0, p[2]] })).map(|b| way(&ways, b, p))
    }
    /// The options without the brush's own.
    pub fn mixture(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        form::check(ui, &mut self.deep, "In depth").hint("On, the pattern changes with height too. Off, it is seen from above and runs straight down.");
        self.preview(ui, cx);
        self.noise.options(ui);
        ui.separator();
        self.list(ui, cx);
    }
    fn list(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        if self.by.pick(ui, "Split by") {
            self.blocks.spread(if self.by == By::Percent { Values::Percent } else { Values::Threshold });
        }
        self.blocks.options(ui, cx, "noise blocks", if self.by == By::Percent { Values::Percent } else { Values::Threshold });
        form::check(ui, &mut self.turned, "Random direction").hint("Logs, stairs, glazed terracotta and other blocks with a direction each face a way by chance.");
        self.curves(ui);
    }
    /// The states each block of the list is taken from by chance; empty if all face as in the list.
    fn ways(&self, states: &States) -> HashMap<u32, Vec<u32>> {
        if !self.turned {
            return HashMap::new();
        }
        self.blocks.states().into_iter().map(|s| (s, turned(states, s))).filter(|w| w.1.len() > 1).collect()
    }
    /// Each block and the highest noise it is for.
    fn limits(&self) -> Vec<(u32, f32)> {
        match self.by {
            By::Threshold => self.blocks.0.iter().map(|(b, v)| (b.state, *v)).collect(),
            By::Percent => {
                let samples = self.noise.samples(t::NOISE_SAMPLES, !self.deep);
                let all: f32 = self.blocks.0.iter().map(|b| b.1).sum();
                let mut sum = 0.0;
                let n = self.blocks.0.len();
                let part = |(i, (b, v)): (usize, &(crate::tools::keep::Chosen, f32))| {
                    sum += v / all.max(1e-6);
                    (b.state, if i + 1 == n { 1.0 } else { samples[((sum * samples.len() as f32) as usize).min(samples.len() - 1)] })
                };
                self.blocks.0.iter().enumerate().map(part).collect()
            }
        }
    }
    /// What it lays, from above: one small tile for each block.
    fn preview(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        if self.shown.as_ref().is_none_or(|s| s.noise != self.noise || s.deep != self.deep) || ui.input(|i| i.pointer.any_down()) || self.shown.as_ref().is_some_and(|s| s.limits.len() != self.blocks.0.len()) {
            let limits = self.limits();
            if self.shown.as_ref().is_none_or(|s| s.noise != self.noise || s.deep != self.deep || s.limits != limits) {
                let mut faces: Vec<_> = tiles(cx, &limits.iter().map(|l| l.0).collect::<Vec<_>>()).iter().map(|t| **t).collect();
                apart(&mut faces);
                let faces: HashMap<u32, _> = limits.iter().map(|l| l.0).zip(faces).collect();
                let mut out = vec![egui::Color32::from_gray(28); SEEN[0] * TILE * SEEN[1] * TILE];
                for (x, z) in (0..SEEN[0] * SEEN[1]).map(|i| (i % SEEN[0], i / SEEN[0])) {
                    let Some(face) = choose(&limits, self.noise.block(if self.noise.stands() { [x as i32, -(z as i32), 0] } else { [x as i32, 0, z as i32] })).and_then(|b| faces.get(&b)) else { continue };
                    for (i, [r, g, b]) in face.iter().enumerate() {
                        out[(z * TILE + i / TILE) * SEEN[0] * TILE + x * TILE + i % TILE] = egui::Color32::from_rgb(*r, *g, *b);
                    }
                }
                let picture = ui.ctx().load_texture("buildedit noise", egui::ColorImage::new(SEEN.map(|n| n * TILE), out), egui::TextureOptions::LINEAR);
                self.shown = Some(Shown { noise: self.noise.clone(), deep: self.deep, limits, picture, samples: self.noise.samples(t::NOISE_SAMPLES, !self.deep) });
            }
        }
        let Some(s) = &self.shown else { return };
        let wide = form::room(ui);
        ui.add_space(crate::editor::theme::GAP);
        ui.add(egui::Image::new((s.picture.id(), egui::vec2(wide, wide * SEEN[1] as f32 / SEEN[0] as f32))).corner_radius(5.0)).explain("Preview", "", "What it lays with your blocks, seen from above.");
        ui.add_space(crate::editor::theme::GAP);
    }
    fn curves(&self, ui: &mut egui::Ui) {
        let Some(s) = &self.shown else { return };
        let plot = |ui: &mut egui::Ui, name: &str, f: &dyn Fn(f32) -> f32| {
            form::note(ui, name);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(144.0, 34.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 2.0, ui.visuals().extreme_bg_color);
            let line = (0..=72).map(|i| i as f32 / 72.0).map(|x| egui::pos2(rect.left() + x * rect.width(), rect.bottom() - 1.0 - f(x).clamp(0.0, 1.0) * (rect.height() - 2.0)));
            ui.painter().add(egui::Shape::line(line.collect(), egui::Stroke::new(1.5, ui.visuals().selection.bg_fill)));
            for (_, v) in &s.limits {
                let x = rect.left() + v.clamp(0.0, 1.0) * rect.width();
                ui.painter().line_segment([egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())], egui::Stroke::new(1.0, ui.visuals().weak_text_color()));
            }
        };
        let below = |v: f32| s.samples.partition_point(|x| *x <= v) as f32 / s.samples.len() as f32;
        plot(ui, "How much lies below each value", &below);
        let near = |v: f32| below(v + 0.03) - below(v - 0.03);
        let most = (0..=72).map(|i| near(i as f32 / 72.0)).fold(1e-6, f32::max);
        plot(ui, "How often each value comes", &|v| near(v) / most);
    }
}
/// The states of a block that differ from `state` only in where they face.
fn turned(states: &States, state: u32) -> Vec<u32> {
    const DIRECTIONS: [&str; 4] = ["facing", "axis", "rotation", "orientation"];
    let rest = |s: u32| states.states.get(s as usize).map(|b| b.properties.iter().filter(|p| !DIRECTIONS.contains(&&*p.0)).cloned().collect::<Vec<_>>());
    let own = rest(state);
    states.of(state).map_or(vec![state], |b| b.states.iter().copied().filter(|s| rest(*s) == own).collect())
}
fn way(ways: &HashMap<u32, Vec<u32>>, block: u32, p: P) -> u32 {
    ways.get(&block).map_or(block, |w| w[((crate::noise::white(p, 0x7157) * w.len() as f32) as usize).min(w.len() - 1)])
}
fn choose(limits: &[(u32, f32)], v: f32) -> Option<u32> {
    limits.iter().find(|l| v <= l.1).map(|l| l.0)
}
/// Thresholds run up to 1; a share is the step from one to the next.
impl crate::api::Shares for NoisePainter {
    fn all(&mut self, states: &States) -> Vec<(u32, f32)> {
        let all = self.blocks.all(states);
        if self.by == By::Percent {
            return all;
        }
        let mut last = 0.0f32;
        all.into_iter().map(|(b, v)| {
            let to = v.clamp(last, 1.0);
            (b, (to - std::mem::replace(&mut last, to)) * 100.0)
        }).collect()
    }
    fn put(&mut self, mut all: Vec<(u32, f32)>, states: &States) {
        if self.by != By::Percent {
            let whole = all.iter().map(|a| a.1.max(0.0)).sum::<f32>().max(1e-3);
            let mut sum = 0.0;
            for a in &mut all {
                sum += a.1.max(0.0) / whole;
                a.1 = sum;
            }
        }
        self.blocks.put(all, states);
    }
}
impl BrushTool for NoisePainter {
    const ID: &'static str = "noise_painter";
    const ABOUT: crate::api::About = crate::api::About { what: "Paints a natural mix of blocks over surfaces.", verb: "Paint", hands: &[("use", "Hold and drag to paint")] };
    const NAME: &'static str = "Noise painter";
    const KEY: Option<egui::Key> = Some(egui::Key::O);
    const TRIES: bool = true;
    fn brush(&mut self) -> &mut Brush {
        &mut self.brush
    }
    fn blocks(&mut self) -> Option<&mut dyn crate::api::Shares> {
        Some(self)
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        form::section(ui, "Brush");
        self.goes.show(ui);
        let whole = self.goes == Goes::Whole;
        if !whole {
            self.brush.main(ui);
            self.brush.shape.show(ui);
        } else {
            crate::tools::surface::within(ui, cx);
            self.surface.options(ui);
        }
        form::section(ui, "Pattern");
        self.preview(ui, cx);
        self.noise.types(ui);
        self.noise.special(ui);
        if self.noise.kind != crate::noise::Kind::White && self.noise.scale[0] == self.noise.scale[1] && self.noise.scale[0] == self.noise.scale[2] {
            form::Number::new(&mut self.noise.scale[0], 0.5..=t::SCALE_MAX, "Patch size").log().decimals(1).show(ui).hint("How large the patches of one block grow, in blocks. For a drawing, how many blocks one square takes.");
            self.noise.scale = [self.noise.scale[0]; 3];
        }
        form::group(ui, "Finer pattern", false, |ui| {
            self.noise.pattern(ui);
            form::check(ui, &mut self.deep, "In depth").hint("On, the pattern changes with height too. Off, it is seen from above and runs straight down.");
        });
        form::group_with(ui, "Shares and directions", &format!("{} blocks", self.blocks.0.len()), false, |ui| self.list(ui, cx));
        self.paint.options_of(ui, !whole);
    }
    fn whole(&self) -> Option<Surface> {
        (self.goes == Goes::Whole).then_some(self.surface)
    }
    fn lays(&mut self, cx: &Cx<'_>) -> Vec<u32> {
        self.blocks.find(cx.states);
        self.blocks.states()
    }
    fn work(&mut self, _: Hit, cx: &mut Cx<'_>) -> Option<Box<dyn Work>> {
        self.blocks.find(cx.states);
        (!self.blocks.0.is_empty()).then(|| Box::new(Spreading { swept: Swept::new(self.brush), noise: self.noise.clone(), deep: self.deep || self.noise.stands(), paint: Paint { surface: self.paint.surface && self.goes == Goes::Brush, ..self.paint }, limits: self.limits(), ways: self.ways(cx.states) }) as Box<dyn Work>)
    }
}
struct Spreading {
    swept: Swept,
    noise: Noise,
    deep: bool,
    paint: Paint,
    limits: Vec<(u32, f32)>,
    ways: HashMap<u32, Vec<u32>>,
}
impl Work for Spreading {
    fn name(&self) -> String {
        "Noise painter".into()
    }
    fn reach(&self) -> i32 {
        self.swept.brush.radius.max(self.swept.brush.tall()) + 2
    }
    fn step(&mut self, c: &mut Canvas, path: &[Touch]) {
        let moved = self.swept.add(path);
        let this = &*self;
        c.each(&moved, |m| m.at, true, |h, s, m| {
            for i in m.new.iter() {
                let p = block_at(s, i);
                let at: P = if this.deep { p } else { [p[0], 0, p[2]] };
                this.paint.apply(h, p, |_| choose(&this.limits, this.noise.block(at)).map(|b| way(&this.ways, b, p)));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::field::tests::{canvas, draw, now};
    use super::*;
    #[test]
    fn directions_are_mixed_and_shapes_stay() {
        let states = crate::world::states::sample();
        let stairs = states.states.iter().position(|s| s.properties.iter().any(|p| &*p.0 == "facing")).unwrap() as u32;
        let all = turned(&states, stairs);
        assert!(all.len() > 1 && all.contains(&stairs) && all.iter().all(|s| states.of(*s).unwrap().id == states.of(stairs).unwrap().id));
        assert_eq!(turned(&states, 1), [1]);
        let ways = HashMap::from([(stairs, all.clone())]);
        let seen: std::collections::BTreeSet<u32> = (0..200).map(|x| way(&ways, stairs, [x, 0, 0])).collect();
        assert_eq!((seen.len(), way(&ways, 1, [0; 3])), (all.len(), 1));
    }
    #[test]
    fn percentages_are_met_on_the_ground() {
        // Those of few values cannot be divided as one likes.
        for kind in crate::noise::Kind::ALL.into_iter().filter(|k| !k.planned()) {
            let mut tool = NoisePainter { by: By::Percent, noise: Noise { kind, scale: [4.0; 3], ..Default::default() }, blocks: BlockList::of(&[("dirt", 30.0), ("stone", 70.0)]), ..Default::default() };
            let mut c = canvas(|_, _| 40);
            tool.blocks.find(&c.states);
            let mut w = Spreading { swept: Swept::new(Brush { radius: 32, ..Default::default() }), noise: tool.noise.clone(), deep: true, paint: tool.paint, limits: tool.limits(), ways: HashMap::new() };
            let ms = draw(&mut w, &mut c, &[[0, 40, 0]], 1);
            println!("MS noise painter {kind:?} radius 32: whole brush {ms:.1}");
            let of = |b| (-20..20).flat_map(|x| (-20..20).map(move |z| [x, 40, z])).filter(|p| now(&c, *p) == b).count() as f32 / 1600.0;
            assert!((of(3) - 0.3).abs() < 0.13 && of(2) == 0.0, "{kind:?} {}", of(3));
        }
    }
}
