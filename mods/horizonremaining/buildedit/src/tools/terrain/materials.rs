//! Which block a painter puts for another, clipboards to read, and rows of blocks to blend.
use crate::editor::form::Hint;
use crate::editor::form;
use crate::noise::white;
use crate::tools::brush::Here;
use crate::tools::keep::choices;
use crate::world::clip::Clip;
use crate::world::states::{States, is};
use crate::world::{AIR, P, S, index_in, section_of};
use std::collections::HashMap;
use std::sync::Arc;

/// Longest first: `wall_sign` is no wall.
const SHAPES: [&str; 20] = [
    "wall_hanging_sign", "hanging_sign", "wall_sign", "pressure_plate", "fence_gate", "trapdoor", "stairs", "carpet", "sapling", "leaves", "button", "fence", "slab", "wall", "sign", "door", "wood", "log", "shelf", "pane",
];
/// `stone_brick` and `stairs` of `minecraft:stone_brick_stairs`; whole blocks have the shape "".
pub fn family(id: &str) -> (String, &'static str) {
    for shape in SHAPES {
        if let Some(base) = id.strip_suffix(shape).and_then(|b| b.strip_suffix('_')) {
            return (base.to_owned(), shape);
        }
    }
    let base = ["_planks", "_block", "_wool"].iter().find_map(|s| id.strip_suffix(s)).unwrap_or(id);
    let base = if base.ends_with("bricks") || base.ends_with("tiles") || base.ends_with(":bricks") { &base[..base.len() - 1] } else { base };
    (base.to_owned(), "")
}
/// `to`'s material in `from`'s shape ("Type replace"); None where there is no such block.
pub fn retype(states: &States, from: u32, to: u32) -> Option<u32> {
    // Beds, stripped logs, polished stone and the like, as in normal play.
    if let Some(s) = crate::ingame::blocks::same_shape(states, from, to) {
        return Some(s);
    }
    let (old, new) = (states.of(from)?, states.of(to)?);
    let ((_, shape), (base, own)) = (family(&old.id), family(&new.id));
    let found = if shape == own {
        to
    } else if shape.is_empty() {
        ["", "s", "_planks", "_block", "_wool"].iter().find_map(|s| states.block(&format!("{base}{s}")))?.default
    } else {
        states.block(&format!("{base}_{shape}"))?.default
    };
    Some(states.alike(from, found))
}
/// How painters change a block.
#[derive(Clone, Copy, Default)]
pub struct Paint {
    pub surface: bool,
    pub copy: bool,
    pub retype: bool,
}
impl crate::tools::keep::Keep for Paint {
    fn keep(&mut self, k: &mut crate::tools::keep::Keeper) {
        k.field("mask_surface", &mut self.surface);
        k.field("copy_properties", &mut self.copy);
        k.field("type_replace", &mut self.retype);
    }
}
impl Paint {
    pub fn options(&mut self, ui: &mut egui::Ui) {
        self.options_of(ui, true);
    }
    /// `brushed`: not a surface that was found, where the ground under it is safe already.
    pub fn options_of(&mut self, ui: &mut egui::Ui, brushed: bool) {
        let state = form::on(&[(self.surface && brushed, "Surface"), (self.copy, "Direction kept"), (self.retype, "Shapes kept")], "Everything");
        form::group_with(ui, "What it replaces", &state, true, |ui| {
        if brushed {
            form::check(ui, &mut self.surface, "Surface only").hint("Leaves everything alone that is not open to the air, so the ground under the surface stays as it is.");
        }
        form::check(ui, &mut self.copy, "Keep direction").hint("A new stair or log faces the way the old one did.");
        form::check(ui, &mut self.retype, "Keep stairs and slabs").hint("Changes only the material: stairs stay stairs and slabs stay slabs.");
        });
    }
    /// Paints one block: existing solid ones, and others only where the tool mask takes them.
    pub fn apply(&self, h: &mut Here<'_>, p: P, state: impl FnOnce(&mut Here<'_>) -> Option<u32>) {
        let old = h.get(p);
        if !h.states.is(old, is::SOLID) {
            if !h.asked(p) {
                return;
            }
        } else if self.surface && !crate::masks::surface(&mut h.blocks, h.states, p) {
            return;
        }
        let Some(mut new) = state(h) else { return };
        if (self.copy || self.retype) && old != AIR {
            let states = h.states;
            let retyped = self.retype;
            new = *h.known.entry((old, new)).or_insert_with(|| if retyped { retype(states, old, new).unwrap_or(old) } else { states.alike(old, new) });
        }
        h.set(p, new);
    }
}

/// A clip to look blocks up in.
pub struct Tiles {
    clip: Arc<Clip>,
    at: HashMap<S, usize>,
}
impl Tiles {
    pub fn new(clip: Arc<Clip>) -> Option<Self> {
        let at = clip.edit.sections.iter().enumerate().map(|(i, s)| (s.at, i)).collect();
        clip.size.iter().all(|n| *n > 0).then_some(Self { clip, at })
    }
    pub fn size(&self) -> P {
        self.clip.size
    }
    /// None outside, where nothing was copied, and for air.
    pub fn get(&self, p: P) -> Option<u32> {
        let s = &self.clip.edit.sections[*self.at.get(&section_of(p))?];
        let i = index_in(p);
        s.mask.get(i).then(|| s.states.get(i)).filter(|s| *s != AIR)
    }
    /// The clip repeated over the world, one of them at `origin`.
    pub fn tiled(&self, p: P, origin: P) -> Option<u32> {
        self.get(std::array::from_fn(|i| (p[i] - origin[i]).rem_euclid(self.clip.size[i])))
    }
}

choices! {
    pub enum Blend {
        Nearest = "Nearest" => "Hard steps",
        Linear = "Linear" => "Even",
        Bezier = "Bezier" => "Gentle ends",
    }
}
/// Blocks in a row, mixed where they meet.
#[derive(Clone)]
pub struct Row {
    pub blocks: Vec<u32>,
    pub blend: Blend,
    pub seed: u64,
}
impl Row {
    /// `v` from 0 to 1 along the row.
    pub fn at(&self, v: f32, p: P) -> Option<u32> {
        let n = self.blocks.len();
        let v = v.clamp(0.0, 1.0);
        if self.blend == Blend::Nearest || n < 2 {
            return self.blocks.get(((v * n as f32) as usize).min(n.checked_sub(1)?)).copied();
        }
        let along = v * (n - 1) as f32;
        let i = (along as usize).min(n - 2);
        let part = along - i as f32;
        let part = if self.blend == Blend::Bezier { super::field::smooth_step(part) } else { part };
        Some(self.blocks[i + usize::from(white(p, self.seed) < part)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::states::{Block, State};
    #[test]
    fn material_changes_and_shape_stays() {
        let ids = ["air", "oak_planks", "oak_stairs", "oak_log", "stone", "stone_stairs", "stone_bricks", "stone_brick_stairs", "birch_planks", "birch_log", "dirt", "white_wool", "white_carpet", "red_wool", "red_carpet"];
        let state = |i| State { block: i, properties: vec![], is: is::SOLID };
        let blocks = ids.iter().enumerate().map(|(i, id)| Block { id: format!("minecraft:{id}"), name: String::new(), default: i as u32, states: vec![], item: true }).collect();
        let s = States::new((0..ids.len() as u32).map(state).collect(), blocks);
        let n = |id: &str| s.block(id).unwrap().default;
        for (from, to, is) in [
            ("oak_stairs", "stone_bricks", Some("stone_brick_stairs")),
            ("oak_stairs", "stone", Some("stone_stairs")),
            ("stone", "oak_stairs", Some("oak_planks")),
            ("oak_log", "birch_planks", Some("birch_log")),
            ("oak_stairs", "dirt", None),
            ("dirt", "stone", Some("stone")),
            ("white_carpet", "red_wool", Some("red_carpet")),
        ] {
            assert_eq!(retype(&s, n(from), n(to)), is.map(n), "{from} {to}");
        }
    }
    #[test]
    fn rows_blend_from_end_to_end() {
        for blend in Blend::ALL {
            let r = Row { blocks: vec![1, 2, 3], blend: *blend, seed: 0 };
            assert_eq!([r.at(0.0, [0; 3]), r.at(1.0, [0; 3])], [Some(1), Some(3)]);
            let share = (0..1000).filter(|x| r.at(0.25, [*x, 0, 0]) == Some(1)).count();
            assert!(if *blend == Blend::Nearest { share == 1000 } else { (440..560).contains(&share) }, "{blend:?} {share}");
        }
    }
}
