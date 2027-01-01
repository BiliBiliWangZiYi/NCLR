//! Biome Painter: biomes in cells of 4x4x4 blocks.
use crate::editor::form::Hint;
use crate::editor::form;
use crate::api::{Cx, Hit, Overlay, Region};
use crate::tools::brush::{Brush, blocks_of, circle, BrushTool, Canvas, Swept, Touch, Work, parallel};
use crate::tools::keep::{Keep, Keeper};
use crate::tuning::terrain as t;
use crate::world::edit::BiomeEdit;
use crate::world::mask::{Mask, Selection};
use crate::world::{Bounds, P, S, block_at, mesh};
use egui::{Color32, Sense, vec2};
use std::sync::Arc;

#[derive(Clone)]
pub struct BiomePainter {
    brush: Brush,
    biome: String,
    vertical: bool,
    visualize: bool,
    search: String,
    /// The world's biomes and their numbers.
    all: Vec<String>,
    /// Their grass, leaves and water.
    colors: Vec<[u32; 3]>,
    /// What the brush would colour, in the colours it would get, and what for.
    tried: Option<((P, Brush, String), Vec<Region>)>,
    /// Cells round the mouse that have the biome already, and what they were made for.
    seen: Option<(P, String, Arc<Vec<mesh::Quad>>)>,
}
impl Default for BiomePainter {
    fn default() -> Self {
        Self { brush: Brush::default(), biome: "minecraft:plains".into(), vertical: false, visualize: true, search: String::new(), all: Vec::new(), colors: Vec::new(), tried: None, seen: None }
    }
}
impl Keep for BiomePainter {
    fn keep(&mut self, k: &mut Keeper) {
        self.brush.keep(k);
        k.field("biome", &mut self.biome);
        k.field("fill_vertically", &mut self.vertical);
        k.field("visualize", &mut self.visualize);
    }
}
fn title(id: &str) -> String {
    let words = id.split_once(':').map_or(id, |i| i.1).replace(['_', '/'], " ");
    words.chars().take(1).flat_map(char::to_uppercase).chain(words.chars().skip(1)).collect()
}
/// A colour as it looks on a block: the game's grey picture under it darkens it.
fn worn(c: u32) -> [u8; 4] {
    let part = |by: u32| ((c >> by & 255) * 5 / 8) as u8;
    [part(16), part(8), part(0), 205]
}
/// The colour of the biome's grass block, beside its name.
fn swatch(ui: &mut egui::Ui, grass: u32) {
    let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
    let [r, g, b, _] = worn(grass);
    ui.painter().rect_filled(rect, 3.0, Color32::from_rgb(r, g, b));
}
impl BiomePainter {
    /// Colours the grass, leaves and water under the brush as they will be.
    fn try_out(&mut self, h: Option<Hit>, cx: &mut Cx<'_>) {
        let Some(h) = h else { return self.tried = None };
        let near = Brush { radius: self.brush.radius.min(t::BIOME_TRY), height: self.brush.height.min(t::BIOME_TRY), ..self.brush };
        let q = (h.pos, near, self.biome.clone());
        if self.tried.as_ref().is_some_and(|t| t.0 == q) {
            return;
        }
        if self.all.is_empty() {
            self.all = cx.game.biomes();
        }
        if self.colors.is_empty() {
            self.colors = cx.game.biome_colors();
        }
        let Some(colors) = self.number().and_then(|n| self.colors.get(usize::from(n)).copied()) else { return };
        let mut found: [Selection; 3] = Default::default();
        for p in near.blocks(h.pos).sections().flat_map(|(s, m)| blocks_of(s, m)) {
            let s = cx.game.state(p);
            let id = if s == crate::world::AIR { "" } else { cx.states.of(s).map_or("", |b| b.id.trim_start_matches("minecraft:")) };
            // Birch, spruce and others keep their colour everywhere.
            let kind = match id {
                "grass_block" | "short_grass" | "tall_grass" | "fern" | "large_fern" | "sugar_cane" => 0,
                "oak_leaves" | "jungle_leaves" | "acacia_leaves" | "dark_oak_leaves" | "mangrove_leaves" | "vine" => 1,
                "water" => 2,
                _ => continue,
            };
            found[kind].insert(p);
        }
        let shown = found.iter().zip(colors).filter(|(f, _)| !f.is_empty()).map(|(f, c)| Region { quads: Arc::new(mesh::build(f)), at: [0; 3], rgba: worn(c) }).collect();
        self.tried = Some((q, shown));
    }
    fn number(&self) -> Option<u16> {
        self.all.iter().position(|b| *b == self.biome).map(|n| n as u16)
    }
}
impl BrushTool for BiomePainter {
    const ID: &'static str = "biome_painter";
    const ABOUT: crate::api::About = crate::api::About { what: "Changes the biome under the brush, and with it the colour of grass, leaves and water.", verb: "Paint", hands: &[("use", "Hold and drag to paint")] };
    const NAME: &'static str = "Biome painter";
    fn brush(&mut self) -> &mut Brush {
        &mut self.brush
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        self.all = cx.game.biomes();
        self.brush.options(ui);
        form::check(ui, &mut self.vertical, "Full height");
        form::check(ui, &mut self.visualize, "Show the biome").hint("Marks where in the world the chosen biome is already.");
        ui.separator();
        self.colors = cx.game.biome_colors();
        ui.horizontal(|ui| {
            if let Some(c) = self.number().and_then(|n| self.colors.get(usize::from(n))) {
                swatch(ui, c[0]);
            }
            ui.strong(title(&self.biome));
        });
        crate::editor::form::search(ui, &mut self.search, "Search biomes");
        let wanted = self.search.to_lowercase();
        let mut shown: Vec<(String, &String)> = self.all.iter().map(|b| (title(b), b)).filter(|b| b.0.to_lowercase().contains(&wanted) || b.1.contains(&wanted)).collect();
        shown.sort();
        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            for (name, id) in shown {
                let number = self.all.iter().position(|b| b == id);
                ui.horizontal(|ui| {
                    if let Some(c) = number.and_then(|n| self.colors.get(n)) {
                        swatch(ui, c[0]);
                    }
                    if crate::editor::form::chosen(ui, self.biome == *id, name).hint(format!("{id}. The colour beside it is its grass block.")).clicked() {
                        self.biome.clone_from(id);
                    }
                });
            }
        });
    }
    fn work(&mut self, _: Hit, cx: &mut Cx<'_>) -> Option<Box<dyn Work>> {
        self.all = cx.game.biomes();
        self.seen = None;
        Some(Box::new(Painting { swept: Swept::new(self.brush), biome: self.number()?, vertical: self.vertical }))
    }
    fn hover(&mut self, h: Option<Hit>, cx: &mut Cx<'_>) {
        self.try_out(h, cx);
        let Some(h) = h.filter(|_| self.visualize) else {
            self.seen = None;
            return;
        };
        let cell = h.pos.map(|v| v >> 2);
        if self.seen.as_ref().is_some_and(|s| s.0 == cell && s.1 == self.biome) {
            return;
        }
        if self.all.is_empty() {
            self.all = cx.game.biomes();
        }
        let Some(biome) = self.number() else { return };
        let mut out = Selection::default();
        let r = t::BIOME_VIEW;
        for y in -r / 2..=r / 2 {
            for z in -r..=r {
                for x in -r..=r {
                    let p = [cell[0] + x, cell[1] + y, cell[2] + z].map(|v| v * 4);
                    // Only cells with ground in them: the biome fills the air as well.
                    let ground = |p: P| cx.game.state(p) != crate::world::AIR;
                    if x * x + z * z <= r * r && cx.game.biome(p) == biome && ground([p[0] + 2, p[1], p[2] + 2]) && !ground([p[0] + 2, p[1] + 4, p[2] + 2]) {
                        out.join(Selection::of_box(Bounds { min: p, max: p.map(|v| v + 3) }), crate::world::mask::Join::Add);
                    }
                }
            }
        }
        self.seen = Some((cell, self.biome.clone(), Arc::new(mesh::build(&out))));
    }
    fn shows(&self) -> bool {
        self.tried.as_ref().is_some_and(|t| !t.1.is_empty())
    }
    fn extra(&self, over: Option<Hit>, out: &mut Overlay) {
        if let Some((_, all)) = self.tried.as_ref().filter(|_| over.is_some()) {
            out.regions.extend(all.iter().cloned());
            if let Some(h) = over.filter(|_| !all.is_empty() && self.brush.radius > t::BIOME_TRY) {
                circle(h.pos, self.brush.radius, out);
            }
        }
        if let Some((_, _, quads)) = self.seen.as_ref().filter(|s| !s.2.is_empty()) {
            out.regions.push(Region { quads: quads.clone(), at: [0; 3], rgba: t::PAINTED });
        }
    }
}
struct Painting {
    swept: Swept,
    biome: u16,
    vertical: bool,
}
/// The number of a block's cell in its section.
fn cell(i: usize) -> usize {
    (i >> 10) << 4 | (i >> 6 & 3) << 2 | i >> 2 & 3
}
impl Work for Painting {
    fn name(&self) -> String {
        "Biome painter".into()
    }
    fn reach(&self) -> i32 {
        self.swept.brush.radius.max(self.swept.brush.tall()) + 2
    }
    fn step(&mut self, c: &mut Canvas, path: &[Touch]) {
        let moved = self.swept.add(path);
        let masks = {
            let c = &*c;
            parallel(&moved, |m| {
                let mut h = c.here();
                m.new.iter().fold(0u64, |all, i| if all >> cell(i) & 1 != 0 || !h.may(block_at(m.at, i)) { all } else { all | 1 << cell(i) })
            })
        };
        for (m, mut mask) in moved.iter().zip(masks) {
            let mut add = |s: S, mask: u64| {
                if mask != 0 {
                    c.biomes.entry(s).or_insert_with(|| BiomeEdit { at: s, mask: 0, ids: Box::new([self.biome; 64]), fine: None }).mask |= mask;
                }
            };
            if !self.vertical {
                add(m.at, mask);
                continue;
            }
            // Whole columns, as high as the world.
            mask |= mask >> 32;
            mask |= mask >> 16;
            mask = (mask & 0xFFFF) * 0x0001_0001_0001_0001;
            let mut states = Box::new([0; 4096]);
            for y in -128..128 {
                if c.blocks.section([m.at[0], y, m.at[2]], &mut states) {
                    add([m.at[0], y, m.at[2]], mask);
                }
            }
        }
    }
}
/// For the look of a stroke.
pub fn blocks(e: &BiomeEdit) -> Mask {
    let mut m = Mask::EMPTY;
    (0..4096).filter(|i| e.mask >> cell(*i) & 1 != 0).for_each(|i| m.set(i, true));
    m
}

#[cfg(test)]
mod tests {
    use super::super::field::tests::{canvas, draw};
    use super::*;
    #[test]
    fn cells_and_columns() {
        for (vertical, sections) in [(false, 1), (true, 24)] {
            let mut c = canvas(|_, _| 40);
            let brush = Brush { radius: 1, ..Default::default() };
            draw(&mut Painting { swept: Swept::new(brush), biome: 7, vertical }, &mut c, &[[5, 41, 5]], 1);
            assert_eq!(c.biomes.len(), sections);
            assert_eq!(c.biomes[&[0, 2, 0]].mask.count_ones(), if vertical { 4 } else { 1 });
        }
        assert_eq!(title("minecraft:old_growth_pine_taiga"), "Old growth pine taiga");
    }
}
