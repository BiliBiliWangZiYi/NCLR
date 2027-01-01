//! Reading blocks away from the game's thread.
use super::{P, S, index_in, section_of};
use std::collections::HashMap;

/// The loaded blocks as they were when it was made.
pub trait Blocks: Send + Sync {
    /// Air where nothing is loaded.
    fn get(&self, p: P) -> u32;
    /// All 4096 states of a section, in section order; false where none is loaded.
    fn section(&self, s: S, out: &mut [u32; 4096]) -> bool;
    /// The biome at a block, by its number in `Client::biomes`.
    fn biome(&self, _: P) -> u16 {
        0
    }
}
/// Reads faster where neighbours are asked for one after another.
pub struct Reader<'a> {
    blocks: &'a dyn Blocks,
    kept: Vec<(S, Box<[u32; 4096]>)>,
    next: usize,
    /// The highest block of each column, by chunk.
    tops: HashMap<(i32, i32), Box<[i32; 256]>>,
}
impl<'a> Reader<'a> {
    pub fn new(blocks: &'a dyn Blocks) -> Self {
        Self { blocks, kept: Vec::new(), next: 0, tops: HashMap::new() }
    }
    pub fn get(&mut self, p: P) -> u32 {
        let s = section_of(p);
        if let Some(k) = self.kept.iter().find(|k| k.0 == s) {
            return k.1[index_in(p)];
        }
        let mut states = Box::new([0; 4096]);
        self.blocks.section(s, &mut states);
        let out = states[index_in(p)];
        if self.kept.len() < 8 {
            self.kept.push((s, states));
        } else {
            self.kept[self.next] = (s, states);
            self.next = (self.next + 1) % 8;
        }
        out
    }
    pub fn biome(&self, p: P) -> u16 {
        self.blocks.biome(p)
    }
    /// The y of the highest block of a column that is not air; None where there is none.
    pub fn top(&mut self, x: i32, z: i32) -> Option<i32> {
        let blocks = self.blocks;
        // A script could ask for columns without end.
        if self.tops.len() > 4096 {
            self.tops.clear();
        }
        let column = self.tops.entry((x >> 4, z >> 4)).or_insert_with(|| {
            let mut out = Box::new([i32::MIN; 256]);
            let mut states = Box::new([0; 4096]);
            // 2032 to -2032 are the heights a world can have.
            for y in (-127..127).rev() {
                if !out.contains(&i32::MIN) {
                    break;
                }
                if blocks.section([x >> 4, y, z >> 4], &mut states) && states.iter().any(|&s| s != super::AIR) {
                    for (i, _) in states.iter().enumerate().rev().filter(|s| *s.1 != super::AIR) {
                        out[i & 255] = out[i & 255].max(y * 16 + (i >> 8) as i32);
                    }
                }
            }
            out
        });
        Some(column[((z & 15) << 4 | x & 15) as usize]).filter(|&y| y != i32::MIN)
    }
}
