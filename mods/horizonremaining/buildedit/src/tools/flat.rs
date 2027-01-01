//! A flat picture in a tool's options: one small tile for each block, made with the tool's own
//! formula. Only for tools whose numbers are hard to imagine.
use crate::api::Cx;
use crate::editor::form::{self, Hint};
use crate::editor::thumbnail::{TILE, apart, tiles};
use std::hash::{Hash, Hasher};

/// Blocks beside and below each other.
pub const SEEN: [usize; 2] = [44, 16];

/// The picture and what it was made from.
#[derive(Clone, Default)]
pub struct Flat(Option<(u64, egui::TextureHandle)>);
impl Flat {
    /// `at` says which of `blocks` stands at a place, or none for a gap. It is asked again only when
    /// `of` or the blocks change.
    pub fn show(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>, what: &str, of: impl Hash, blocks: &[u32], at: impl Fn([i32; 2]) -> Option<usize>) {
        if form::learn::learns() {
            return;
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (of, blocks).hash(&mut h);
        let of = h.finish();
        if self.0.as_ref().is_none_or(|s| s.0 != of) {
            let mut faces: Vec<_> = tiles(cx, blocks).iter().map(|t| **t).collect();
            apart(&mut faces);
            let mut out = vec![egui::Color32::from_gray(24); SEEN[0] * TILE * SEEN[1] * TILE];
            for (x, y) in (0..SEEN[0] * SEEN[1]).map(|i| (i % SEEN[0], i / SEEN[0])) {
                let Some(face) = at([x as i32, y as i32]).and_then(|i| faces.get(i)) else { continue };
                for (i, [r, g, b]) in face.iter().enumerate() {
                    out[(y * TILE + i / TILE) * SEEN[0] * TILE + x * TILE + i % TILE] = egui::Color32::from_rgb(*r, *g, *b);
                }
            }
            let picture = ui.ctx().load_texture("buildedit flat", egui::ColorImage::new(SEEN.map(|n| n * TILE), out), egui::TextureOptions::LINEAR);
            self.0 = Some((of, picture));
        }
        let Some((_, picture)) = &self.0 else { return };
        let wide = form::room(ui);
        ui.add(egui::Image::new((picture.id(), egui::vec2(wide, wide * SEEN[1] as f32 / SEEN[0] as f32))).corner_radius(4.0)).explain("Preview", "", what);
    }
}
