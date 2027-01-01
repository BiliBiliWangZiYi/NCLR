//! Rock: a noisy blob of the active block that can grow together with the ground.
use crate::editor::form::Hint;
use crate::editor::form;
use super::field::{Blur, solidity};
use crate::api::{Cx, Hit, Lay};
use crate::noise::{random_seed, seed_field, simplex};
use crate::tools::brush::{Brush, BrushTool, Canvas, Swept, Touch, Values, Work};
use crate::tools::keep::{Keep, Keeper};
use crate::editor::widgets as ui;
use crate::tuning::terrain as t;
use crate::world::states::is;
use crate::world::{S, block_at};
use std::collections::HashSet;

#[derive(Clone)]
pub struct Rock {
    brush: Brush,
    noise: f32,
    noisiness: f32,
    seed: u64,
    random: bool,
    smoothing: f32,
    meld: f32,
}
impl Default for Rock {
    fn default() -> Self {
        // Known from the manual: smoothing 2, a new seed for each stroke.
        Self { brush: Brush::default(), noise: t::ROCK_NOISE_SCALE, noisiness: 0.5, seed: 0, random: true, smoothing: 2.0, meld: 1.0 }
    }
}
impl Keep for Rock {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("radius", &mut self.brush.radius);
        k.field("noise_radius", &mut self.noise);
        k.field("noisiness", &mut self.noisiness);
        k.field("seed", &mut self.seed);
        k.field("random_seed", &mut self.random);
        k.field("smoothing", &mut self.smoothing);
        k.field("meld", &mut self.meld);
    }
}
impl BrushTool for Rock {
    const ID: &'static str = "rock";
    const ABOUT: crate::api::About = crate::api::About { what: "Places boulders of random shape, each one different.", verb: "Place", hands: &[("use", "Click to place a rock")] };
    const NAME: &'static str = "Rock";
    const TRIES: bool = true;
    const KEY: Option<egui::Key> = Some(egui::Key::H);
    fn brush(&mut self) -> &mut Brush {
        &mut self.brush
    }
    fn options(&mut self, ui: &mut egui::Ui, _: &mut Cx<'_>) {
        form::Number::new(&mut self.brush.radius, 1..=t::RADIUS_MAX, "Size").unit("blocks").show(ui);
        form::Number::new(&mut self.noisiness, 0.0..=1.0, "Roughness").percent().hold().show(ui);
        ui::slider(ui, &mut self.noise, 0.1..=2.0, "Bump size").hint("How large the bumps are, compared with the rock. Small ones make it craggy.");
        form::check(ui, &mut self.random, "New shape each time").hint("Every rock looks different. Off, all have the shape of the seed below.");
        if !self.random {
            seed_field(ui, &mut self.seed);
        }
        let state = form::on(&[(self.smoothing > 0.0, "Smoothed"), (self.meld > 0.0, "Blended in")], "Plain");
        form::group_with(ui, "More", &state, false, |ui| {
            ui::slider(ui, &mut self.smoothing, 0.0..=5.0, "Smoothing");
            ui::slider(ui, &mut self.meld, 0.0..=3.0, "Blend into the ground").hint("Fills the corner between rock and ground, as if it had lain there for long.");
        });
    }
    /// Another shape for the next one: it is shown before the click.
    fn done(&mut self) {
        if self.random {
            self.seed = random_seed();
        }
    }
    fn work(&mut self, at: Hit, cx: &mut Cx<'_>) -> Option<Box<dyn Work>> {
        Some(Box::new(Growing::new(self, cx.lay_stroke(self.brush.bounds(at.pos)))))
    }
}
struct Growing {
    options: Rock,
    lay: Lay,
    swept: Swept,
    /// The rock alone, smoothed; and for melding with the ground.
    rock: Blur,
    alone: Blur,
    melded: Blur,
}
impl Growing {
    fn new(o: &Rock, lay: Lay) -> Self {
        // Bumps stand out by up to half the noisiness.
        let radius = ((o.brush.radius as f32 * (1.0 + o.noisiness * 0.5)).ceil() as i32).min(1 << 30) + 1;
        let meld = o.meld.max(0.0);
        Self { swept: Swept::new(Brush { radius, ..o.brush }), rock: Blur::new(o.smoothing.max(0.0)), alone: Blur::new(meld), melded: Blur::new(meld), options: o.clone(), lay }
    }
}
fn around(sections: &[S], n: i32) -> Vec<S> {
    let all: HashSet<S> = sections.iter().flat_map(|s| super::field::around(*s, n)).collect();
    all.into_iter().collect()
}
impl Work for Growing {
    fn name(&self) -> String {
        "Rock".into()
    }
    fn reach(&self) -> i32 {
        self.swept.brush.radius.min(1 << 28) + self.rock.reach() + 2 * self.melded.reach() + 2
    }
    fn effort(&self) -> f64 {
        Blur::effort(self.options.smoothing).max(Blur::effort(self.options.meld))
    }
    fn step(&mut self, c: &mut Canvas, path: &[Touch]) {
        let changed: Vec<S> = self.swept.add(path).into_iter().map(|m| m.at).collect();
        let (swept, o) = (&self.swept, &self.options);
        let size = o.brush.radius as f32 + 0.5;
        let grow = (swept.brush.radius as f32 + 0.5) / size;
        let bumps = f64::from((size * o.noise).max(0.5));
        self.rock.forget(changed.iter().copied());
        let near = around(&changed, self.rock.near().max(self.melded.near()).max(1));
        self.rock.need(near.iter().copied(), |s, out: &mut Values| {
            let Some(far) = swept.far.get(&s) else { return };
            for (i, v) in far.iter().enumerate().filter(|v| *v.1 < 1.0) {
                let p = block_at(s, i).map(|v| f64::from(v) / bumps);
                let n = simplex(p, o.seed) * 0.75 + simplex(p.map(|v| v * 2.3), o.seed ^ 1) * 0.25;
                if v * grow + n * o.noisiness * 0.5 < 1.0 {
                    out[i] = 1.0;
                }
            }
        });
        if o.meld > 0.05 {
            let rock = &self.rock;
            let inside = |s: S, i: usize| rock.done.get(&s).is_some_and(|v| v[i] > 0.5);
            self.alone.forget(near.iter().copied());
            self.alone.need(near.iter().copied(), |s, out| (0..4096).for_each(|i| out[i] = f32::from(inside(s, i))));
            self.melded.forget(near.iter().copied());
            let ground = solidity(c);
            self.melded.need(near.iter().copied(), |s, out| {
                ground(s, out);
                (0..4096).filter(|i| inside(s, *i)).for_each(|i| out[i] = 1.0);
            });
        }
        let (rock, alone, melded, lay) = (&self.rock.done, &self.alone.done, &self.melded.done, &self.lay);
        c.each(&near, |s| *s, false, |h, s, _| {
            for i in 0..4096 {
                let meld = || melded.get(&s).is_some_and(|m| m[i] > 0.5 + 1e-3) && alone[&s][i] > t::ROCK_MELD_NEAR;
                if rock[&s][i] > 0.5 || meld() {
                    let p = block_at(s, i);
                    let old = h.get(p);
                    if !h.states.is(old, is::SOLID) {
                        h.set(p, lay.at(p));
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::field::tests::{canvas, draw, now, top};
    use super::*;
    use crate::tools::brush::line;
    #[test]
    fn a_rock_of_about_its_size_and_a_foot_where_it_melds() {
        let size = |meld| {
            let mut c = canvas(|_, _| 40);
            let mut w = Growing::new(&Rock { brush: Brush { radius: 8, ..Default::default() }, meld, noisiness: 0.3, seed: 4, ..Default::default() }, Lay::one(3));
            draw(&mut w, &mut c, &[[0, 42, 0]], 1);
            assert!((46..=53).contains(&top(&c, 0, 0)), "{}", top(&c, 0, 0));
            assert_eq!([now(&c, [0, 41, 0]), now(&c, [0, 39, 0]), now(&c, [20, 41, 0])], [3, 1, 0]);
            c.parts.values().map(|p| p.mask.count()).sum::<u32>()
        };
        assert!(size(2.5) > size(0.0));
    }
    #[test]
    fn radius_32_is_quick() {
        let mut c = canvas(|x, z| 40 + (x + z).rem_euclid(3));
        let ms = draw(&mut Growing::new(&Rock { brush: Brush { radius: 32, ..Default::default() }, ..Default::default() }, Lay::one(3)), &mut c, &line([0, 41, 0], [60, 41, 30]), 5);
        println!("MS rock radius 32: worst step {ms:.1}");
    }
}
