//! A run of blocks from one end to the other: each with a share of its own, and how they meet.
use super::materials::Blend;
use super::field::smooth_step;
use crate::api::Cx;
use crate::editor::form::{self, Hint, Number};
use crate::editor::thumbnail::{TILE, tiles};
use crate::editor::{theme, widgets};
use crate::noise::{simplex, white};
use crate::tools::keep::{BlockList, Keep, Keeper, Values};
use crate::world::P;
use egui::{Align2, Color32, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};

/// Ready-made ones: a name and the blocks with their shares.
const READY: &[(&str, &[(&str, f32)])] = &[
    ("Stone, dark to light", &[("deepslate", 1.0), ("tuff", 1.0), ("cobblestone", 1.0), ("stone", 1.5), ("andesite", 1.0), ("diorite", 0.7)]),
    ("Deepslate to stone", &[("deepslate_bricks", 1.0), ("deepslate", 1.0), ("tuff", 1.0), ("stone", 1.5)]),
    ("Mossy wall", &[("mossy_cobblestone", 1.0), ("mossy_stone_bricks", 1.0), ("cracked_stone_bricks", 0.6), ("stone_bricks", 2.0)]),
    ("Dirt to grass", &[("mud", 0.6), ("coarse_dirt", 1.0), ("dirt", 1.0), ("rooted_dirt", 0.6), ("grass_block", 1.4)]),
    ("Wood, dark to light", &[("dark_oak_planks", 1.0), ("spruce_planks", 1.0), ("oak_planks", 1.0), ("birch_planks", 1.0)]),
    ("Sand to sandstone", &[("sand", 1.2), ("smooth_sandstone", 1.0), ("sandstone", 1.0), ("cut_sandstone", 1.0)]),
    ("Mud and bricks", &[("packed_mud", 1.0), ("mud_bricks", 1.4), ("bricks", 1.0), ("terracotta", 1.0)]),
    ("Black to white", &[("black_concrete", 1.0), ("gray_concrete", 1.0), ("light_gray_concrete", 1.0), ("white_concrete", 1.0)]),
    ("Sunset", &[("purple_concrete", 1.0), ("magenta_concrete", 1.0), ("red_concrete", 1.0), ("orange_concrete", 1.0), ("yellow_concrete", 1.0)]),
    ("Ice and snow", &[("blue_ice", 1.0), ("packed_ice", 1.0), ("snow_block", 1.6)]),
];

#[derive(Clone)]
pub struct Ramp {
    pub blocks: BlockList,
    pub blend: Blend,
    /// How much of the way between two blocks they are mixed on, 0 to 1.
    pub soft: f32,
    /// How large the patches of one block are where two are mixed.
    pub grain: i32,
    /// How far the borders wander, as part of the whole; and the size of their waves in blocks.
    pub wave: f32,
    pub long: f32,
    pub seed: u64,
    shown: Option<Shown>,
    ready: Vec<egui::TextureHandle>,
    chosen: usize,
}
/// The picture of the run and what it was made from.
#[derive(Clone)]
struct Shown {
    of: u64,
    picture: egui::TextureHandle,
}
impl Default for Ramp {
    fn default() -> Self {
        Self { blocks: made(0), blend: Blend::Linear, soft: 1.0, grain: 1, wave: 0.0, long: 8.0, seed: 0, shown: None, ready: vec![], chosen: 0 }
    }
}
impl Keep for Ramp {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("blocks", &mut self.blocks);
        k.field("interpolation", &mut self.blend);
        k.field("blend_width", &mut self.soft);
        k.field("patch_size", &mut self.grain);
        k.field("waviness", &mut self.wave);
        k.field("wave_size", &mut self.long);
        k.field("seed", &mut self.seed);
    }
}
/// A ready-made one, its shares as parts of 100.
fn made(n: usize) -> BlockList {
    let all = READY[n].1;
    let sum: f32 = all.iter().map(|b| b.1).sum();
    let mut names: Vec<(String, f32)> = all.iter().map(|(b, v)| (format!("minecraft:{b}"), (v / sum * 100.0).round())).collect();
    // What rounding took or gave.
    let off = 100.0 - names.iter().map(|n| n.1).sum::<f32>();
    names[all.len() / 2].1 += off;
    BlockList::of(&names.iter().map(|(b, v)| (b.as_str(), *v)).collect::<Vec<_>>())
}
impl Ramp {
    pub fn run(&self) -> Run {
        let some: Vec<(u32, f32)> = self.blocks.0.iter().map(|(b, v)| (b.state, v.max(0.0))).filter(|b| b.1 > 0.0 && b.0 != u32::MAX && b.0 != crate::world::AIR).collect();
        let whole: f32 = some.iter().map(|b| b.1).sum();
        let mut end = 0.0;
        let parts = some.iter().map(|(b, v)| { let from = end; end += v / whole; Band { state: *b, from, to: end } }).collect();
        Run { parts, blend: self.blend, soft: self.soft.clamp(0.0, 1.0), grain: self.grain.max(1), wave: self.wave.max(0.0), long: self.long.max(0.5), seed: self.seed }
    }
    /// The bar, the blocks with their shares, and the ready-made ones. `ends` names both sides.
    pub fn blocks(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, ends: (&str, &str)) {
        self.blocks.find(cx.states);
        self.bar(ui, cx);
        ui.horizontal(|ui| {
            form::note(ui, ends.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| form::note(ui, ends.1));
        });
        form::pictures(ui, "Blocks meet", &mut self.blend, &[
            (Blend::Nearest, "meet_flat", "Flat layers", "Each block in a clean layer of its own, without any noise between them."),
            (Blend::Linear, "meet_mixed", "Mixed", "Blocks are scattered into each other, evenly all the way."),
            (Blend::Bezier, "meet_soft", "Soft mix", "Mixed around the borders, clean in the middle of each block."),
        ]);
        if self.blend != Blend::Nearest {
            form::percent(ui, &mut self.soft, "Blend width").hint("How much of the way from one block to the next both are mixed on. At 0 they meet in a clean line.");
        }
        self.blocks.options(ui, cx, "gradient blocks", Values::Percent);
        let (mut round, mut sort) = (false, false);
        form::halves(ui, |ui| round = ui.button("Reverse").hint("Turns the gradient round: the last block comes first.").clicked(), |ui| {
            sort = ui.button("Dark to light").hint("Puts the blocks in order by how bright they look.").clicked();
        });
        if round {
            self.blocks.0.reverse();
        }
        if sort {
            let all = tiles(cx, &self.blocks.states());
            let bright = |i: usize| all[i].iter().map(|c| 0.3 * f32::from(c[0]) + 0.59 * f32::from(c[1]) + 0.11 * f32::from(c[2])).sum::<f32>();
            let mut order: Vec<usize> = (0..all.len()).collect();
            order.sort_by(|a, b| bright(*a).total_cmp(&bright(*b)));
            self.blocks.0 = order.into_iter().map(|i| self.blocks.0[i].clone()).collect();
        }
        form::group_with(ui, "Ready-made gradients", &format!("{} to choose from", READY.len()), false, |ui| self.ready(ui, cx));
    }
    /// How the blocks meet.
    pub fn meeting(&mut self, ui: &mut Ui) {
        let state = form::on(&[(self.wave > 0.0, "Wavy")], "Straight");
        form::group_with(ui, "Borders", &state, false, |ui| {
            if self.blend != Blend::Nearest {
                Number::new(&mut self.grain, 1..=8, "Patch size").unit("blocks").least(1.0).show(ui).hint("Where two blocks mix: 1 scatters single blocks, more makes patches.");
            }
            form::percent(ui, &mut self.wave, "Waviness").hint("Bends the borders between the blocks, so that they do not look drawn with a ruler.");
            if self.wave > 0.0 {
                Number::new(&mut self.long, 1.0..=64.0, "Wave size").unit("blocks").least(0.5).show(ui).hint("How long the waves of the borders are, in blocks.");
            }
            if self.blend != Blend::Nearest || self.wave > 0.0 {
                crate::noise::seed_field(ui, &mut self.seed);
            }
        });
    }
    /// What it looks like as a wall, with its borders to drag.
    fn bar(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        let run = self.run();
        let t = theme::now();
        let (rect, whole) = ui.allocate_exact_size(vec2(form::room(ui), 48.0), Sense::hover());
        if run.parts.is_empty() {
            ui.painter().rect_filled(rect, 5.0, t.deep);
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Add a block below", theme::body(theme::BODY), t.weak);
            return;
        }
        let (across, down) = ((rect.width() / 8.0) as usize, 6);
        let of = crate::tools::build::question(&(&run, across));
        if self.shown.as_ref().is_none_or(|s| s.of != of) {
            self.shown = Some(Shown { of, picture: picture(ui, cx, &run, across, down, "buildedit gradient") });
        }
        if let Some(s) = &self.shown {
            egui::Image::new((s.picture.id(), rect.size())).corner_radius(CornerRadius::same(5)).paint_at(ui, rect);
        }
        // Shares of none have no band.
        let of_list: Vec<usize> = self.blocks.0.iter().enumerate().filter(|b| b.1.1 > 0.0).map(|b| b.0).collect();
        let sum: f32 = self.blocks.0.iter().map(|b| b.1.max(0.0)).sum();
        let x = |v: f32| rect.left() + v * rect.width();
        for (n, p) in run.parts.iter().enumerate() {
            let band = Rect::from_min_max(pos2(x(p.from), rect.top()), pos2(x(p.to), rect.bottom()));
            let r = ui.interact(band, whole.id.with(("band", n)), Sense::click());
            if r.clicked() {
                self.chosen = of_list[n];
                widgets::choose(whole.id.with("change"));
            }
            widgets::named(r, cx.states, p.state, &format!("{:.0} % of the gradient. Click to choose another block.", (p.to - p.from) * 100.0));
        }
        if let Some(s) = widgets::chosen(whole.id.with("change")) && let Some(b) = self.blocks.0.get_mut(self.chosen) {
            b.0 = crate::tools::keep::Chosen::new(s, cx.states);
        }
        for (n, p) in run.parts.iter().enumerate().skip(1) {
            let at = x(p.from).round();
            let r = ui.interact(Rect::from_center_size(pos2(at, rect.center().y), vec2(11.0, rect.height())), whole.id.with(("border", n)), Sense::drag());
            let live = r.hovered() || r.dragged();
            if live {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if r.dragged() && let Some(m) = r.interact_pointer_pos() {
                let (a, b) = (of_list[n - 1], of_list[n]);
                let (from, to) = (run.parts[n - 1].from, p.to);
                // At least a hundredth stays of each, so that no border hides the next.
                let v = ((m.x - rect.left()) / rect.width()).clamp(from + 0.01, (to - 0.01).max(from + 0.01));
                self.blocks.0[a].1 = (v - from) * sum;
                self.blocks.0[b].1 = (to - v) * sum;
            }
            let ink = if live { t.accent } else { Color32::WHITE };
            ui.painter().vline(at, rect.y_range(), Stroke::new(3.0, Color32::from_black_alpha(110)));
            ui.painter().vline(at, rect.y_range(), Stroke::new(1.5, ink));
            ui.painter().rect(Rect::from_center_size(pos2(at, rect.center().y), vec2(7.0, 15.0)), 3.0, ink, Stroke::new(1.0, Color32::from_black_alpha(130)), egui::StrokeKind::Outside);
            let place = format!("Drag it to give one block more room and the other less. It lies at {:.0} %.", p.from * 100.0);
            r.explain("Border", "", &place);
        }
    }
    fn ready(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        if form::learn::learns() {
            return;
        }
        let wide = form::room(ui);
        if self.ready.is_empty() {
            self.ready = (0..READY.len()).map(|n| {
                let mut r = Self { blocks: made(n), ..Self::default() };
                r.blocks.find(cx.states);
                r.blocks.0.retain(|b| b.0.state != 0);
                picture(ui, cx, &r.run(), (wide / 8.0) as usize, 3, "buildedit ready gradient")
            }).collect();
        }
        for (n, (name, _)) in READY.iter().enumerate() {
            let (rect, r) = ui.allocate_exact_size(vec2(wide, 42.0), Sense::click());
            let t = theme::now();
            let live = r.hovered() || r.has_focus();
            ui.painter().text(rect.left_top(), Align2::LEFT_TOP, *name, theme::body(theme::SMALL), if live { t.text } else { t.weak });
            let strip = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 24.0), rect.max);
            egui::Image::new((self.ready[n].id(), strip.size())).corner_radius(CornerRadius::same(4)).paint_at(ui, strip);
            if live {
                ui.painter().rect_stroke(strip, 4.0, Stroke::new(2.0, t.accent), egui::StrokeKind::Inside);
            }
            if r.explain(name, "", "Click to take these blocks. You can change each of them afterwards.").clicked() {
                self.blocks = made(n);
                self.blocks.find(cx.states);
                self.blocks.0.retain(|b| b.0.state != 0);
            }
        }
    }
}
fn picture(ui: &Ui, cx: &mut Cx<'_>, run: &Run, across: usize, down: usize, name: &str) -> egui::TextureHandle {
    let across = across.max(4);
    let states: Vec<u32> = run.parts.iter().map(|p| p.state).collect();
    let faces: std::collections::HashMap<u32, _> = states.iter().copied().zip(tiles(cx, &states)).collect();
    let mut out = vec![Color32::from_gray(40); across * TILE * down * TILE];
    for (cx, cy) in (0..across * down).map(|i| (i % across, i / across)) {
        let v = (cx as f32 + 0.5) / across as f32;
        let Some(face) = run.at(v, [cx as i32, (down - cy) as i32, 0]).and_then(|s| faces.get(&s)) else { continue };
        for i in 0..TILE * TILE {
            let [r, g, b] = face[i];
            out[(cy * TILE + i / TILE) * across * TILE + cx * TILE + i % TILE] = Color32::from_rgb(r, g, b);
        }
    }
    ui.ctx().load_texture(name, egui::ColorImage::new([across * TILE, down * TILE], out), egui::TextureOptions::NEAREST)
}
/// A block's part of the way, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub state: u32,
    from: f32,
    to: f32,
}
impl Band {
    pub fn span(&self) -> (f32, f32) {
        (self.from, self.to)
    }
}
/// A gradient ready to be asked, on any thread.
#[derive(Clone, Debug)]
pub struct Run {
    pub parts: Vec<Band>,
    pub blend: Blend,
    pub soft: f32,
    pub grain: i32,
    pub wave: f32,
    pub long: f32,
    pub seed: u64,
}
impl Run {
    /// The block at `v`, 0 to 1 along it. Where two mix they do so evenly on both sides of their
    /// border: each keeps its share.
    pub fn at(&self, v: f32, p: P) -> Option<u32> {
        let mut v = v;
        if self.wave > 0.0 {
            v += simplex(p.map(|c| f64::from(c) / f64::from(self.long)), self.seed ^ 0x5eed) * self.wave * 0.5;
        }
        let v = v.clamp(0.0, 1.0);
        let i = self.parts.partition_point(|b| b.to <= v).min(self.parts.len().checked_sub(1)?);
        let here = self.parts[i];
        // The border next to it.
        let left = if v < (here.from + here.to) / 2.0 { i.checked_sub(1) } else { Some(i).filter(|i| i + 1 < self.parts.len()) };
        let (Some(l), true) = (left, self.blend != Blend::Nearest) else { return Some(here.state) };
        let (a, b) = (self.parts[l], self.parts[l + 1]);
        let half = (a.to - a.from).min(b.to - b.from) / 2.0 * self.soft;
        let off = v - a.to;
        if off.abs() >= half {
            return Some(here.state);
        }
        let part = (off + half) / (2.0 * half);
        let part = if self.blend == Blend::Bezier { smooth_step(part) } else { part };
        let chance = if self.grain > 1 {
            // Cells with ragged edges instead of cubes.
            let shake = |i: usize| ((white(p, self.seed ^ (i as u64 + 1)) - 0.5) * self.grain as f32 * 0.7).round() as i32;
            white(std::array::from_fn(|i| (p[i] + shake(i)).div_euclid(self.grain)), self.seed)
        } else {
            white(p, self.seed)
        };
        Some(if chance < part { b.state } else { a.state })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(shares: &[f32], blend: Blend) -> Run {
        let mut r = Ramp { blend, ..Default::default() };
        r.blocks = BlockList(shares.iter().enumerate().map(|(i, v)| (crate::tools::keep::Chosen::new(i as u32 + 1, &crate::world::states::sample()), *v)).collect());
        r.run()
    }
    #[test]
    fn each_block_gets_the_share_that_was_typed() {
        // They need not add up to 100.
        for blend in Blend::ALL {
            let r = run(&[60.0, 10.0, 30.0, 20.0, 0.0], *blend);
            let mut n = [0f32; 6];
            for i in 0..120_000 {
                n[r.at((i as f32 + 0.5) / 120_000.0, [i, 0, 0]).unwrap() as usize] += 1.0 / 1000.0;
            }
            for (i, want) in [(1, 60.0), (2, 10.0), (3, 30.0), (4, 20.0), (5, 0.0)] {
                assert!((n[i] - want).abs() < 1.0, "{blend:?}: {i} has {} of {want}", n[i]);
            }
            assert_eq!([r.at(0.0, [0; 3]), r.at(1.0, [0; 3])], [Some(1), Some(4)]);
        }
        assert_eq!(run(&[], Blend::Linear).at(0.5, [0; 3]), None);
        assert_eq!(run(&[5.0], Blend::Linear).at(0.5, [0; 3]), Some(1));
    }
}
