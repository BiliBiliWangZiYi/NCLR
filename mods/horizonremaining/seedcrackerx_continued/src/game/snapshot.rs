//! A chunk as the finders read it: block names and properties by position, packed small, with no tie to the game, so it can
//! be read on another thread.
use super::scx_dimension::Dimension;
use super::scx_level::{ChunkPos, Level};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// A block state: its name without `minecraft:` and its properties.
#[derive(Debug)]
pub struct State {
    pub name: &'static str,
    pub properties: Box<[(&'static str, &'static str)]>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Text that lives as long as the game. Block, property and biome names are a small fixed set, so this stays small.
fn intern(s: &str) -> &'static str {
    static NAMES: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut names = lock(&NAMES);
    let set = names.get_or_insert_with(HashSet::new);
    if let Some(found) = set.get(s) {
        return found;
    }
    let leaked: &'static str = Box::leak(s.to_owned().into_boxed_str());
    set.insert(leaked);
    leaked
}

fn bare(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

/// `minecraft:chest[facing=north,type=single,waterlogged=false]`, read once for each distinct text.
fn state(text: &str) -> &'static State {
    static STATES: Mutex<Option<HashMap<String, &'static State>>> = Mutex::new(None);
    let mut states = lock(&STATES);
    let map = states.get_or_insert_with(HashMap::new);
    if let Some(found) = map.get(text) {
        return found;
    }
    let (name, properties) = match text.split_once('[') {
        Some((name, rest)) => (name, rest.trim_end_matches(']')),
        None => (text, ""),
    };
    let properties = properties.split(',').filter_map(|p| p.split_once('=')).map(|(k, v)| (intern(k), intern(v))).collect();
    let made: &'static State = Box::leak(Box::new(State { name: intern(bare(name)), properties }));
    map.insert(text.to_owned(), made);
    made
}

#[derive(Clone)]
enum Blocks {
    /// One state everywhere.
    Uniform,
    /// Up to 16 states: two blocks to a byte.
    Half(Box<[u8]>),
    /// Up to 256 states.
    Byte(Box<[u8]>),
    Wide(Box<[u16]>),
}

/// One 16x16x16 section.
#[derive(Clone)]
pub struct Section {
    palette: Box<[&'static State]>,
    blocks: Blocks,
    biomes: Box<[&'static str]>,
}

impl Section {
    /// From the mod API's section: palettes of text, blocks in the order `y << 8 | z << 4 | x`, biomes `y << 4 | z << 2 | x`.
    pub fn new(block_palette: &[String], blocks: &[u16], biome_palette: &[String], biomes: &[u8]) -> Section {
        let palette: Box<[&'static State]> = block_palette.iter().map(|s| state(s)).collect();
        let packed = if palette.len() <= 1 || blocks.len() != 4096 {
            Blocks::Uniform
        } else if palette.len() <= 16 {
            Blocks::Half(blocks.chunks_exact(2).map(|p| p[0] as u8 | (p[1] as u8) << 4).collect())
        } else if palette.len() <= 256 {
            Blocks::Byte(blocks.iter().map(|b| *b as u8).collect())
        } else {
            Blocks::Wide(blocks.into())
        };
        let names: Vec<&'static str> = biome_palette.iter().map(|b| intern(bare(b))).collect();
        let biomes = if names.len() <= 1 { names.into() } else { biomes.iter().map(|b| names.get(*b as usize).copied().unwrap_or("the_void")).collect() };
        Section { palette, blocks: packed, biomes }
    }

    pub fn may_hold(&self, blocks: &[&str]) -> bool {
        self.palette.iter().any(|p| blocks.contains(&p.name))
    }

    fn state(&self, x: i32, y: i32, z: i32) -> Option<&'static State> {
        let at = (y << 8 | z << 4 | x) as usize;
        let slot = match &self.blocks {
            Blocks::Uniform => 0,
            Blocks::Half(b) => (b[at >> 1] >> ((at & 1) * 4) & 15) as usize,
            Blocks::Byte(b) => b[at] as usize,
            Blocks::Wide(b) => b[at] as usize,
        };
        self.palette.get(slot).copied()
    }

    fn bytes(&self) -> usize {
        let blocks = match &self.blocks {
            Blocks::Uniform => 0,
            Blocks::Half(b) | Blocks::Byte(b) => b.len(),
            Blocks::Wide(b) => b.len() * 2,
        };
        blocks + self.palette.len() * 8 + self.biomes.len() * 16
    }
}

/// A chunk's sections, bottom to top.
#[derive(Clone)]
pub struct Chunk {
    /// The section y of the first one (`-4` in the Overworld).
    pub min_section: i32,
    pub sections: Vec<Section>,
}

impl Chunk {
    fn section(&self, y: i32) -> Option<&Section> {
        usize::try_from((y >> 4) - self.min_section).ok().and_then(|i| self.sections.get(i))
    }

    pub fn state(&self, x: i32, y: i32, z: i32) -> Option<&'static State> {
        self.section(y)?.state(x & 15, y & 15, z & 15)
    }

    /// The biome of the 4x4x4 cell a block is in.
    pub fn biome(&self, x: i32, y: i32, z: i32) -> &'static str {
        // Above and below the world the nearest section answers, as the game clamps it.
        let top = self.min_section + self.sections.len() as i32 - 1;
        let sy = (y >> 4).clamp(self.min_section, top.max(self.min_section));
        let Some(section) = usize::try_from(sy - self.min_section).ok().and_then(|i| self.sections.get(i)) else { return "the_void" };
        let at = (((y & 15) >> 2) << 4 | ((z & 15) >> 2) << 2 | (x & 15) >> 2) as usize;
        section.biomes.get(at).or(section.biomes.first()).copied().unwrap_or("the_void")
    }

    /// Whether any of the blocks is in a palette: a palette can keep a block that is gone, so true means perhaps.
    pub fn may_hold(&self, blocks: &[&str]) -> bool {
        self.sections.iter().any(|s| s.may_hold(blocks))
    }

    pub fn bytes(&self) -> usize {
        self.sections.iter().map(Section::bytes).sum()
    }
}

pub type Chunks = HashMap<(i32, i32), Arc<Chunk>>;

/// The world round one chunk: the 5x5 chunks a structure starting there can reach, looked up without hashing, and any other
/// chunk that is held.
pub struct Window<'a> {
    dimension: Dimension,
    center: ChunkPos,
    near: [Option<&'a Chunk>; 25],
    all: &'a Chunks,
}

impl<'a> Window<'a> {
    pub fn new(dimension: Dimension, center: ChunkPos, all: &'a Chunks) -> Window<'a> {
        let near = std::array::from_fn(|i| {
            let (dx, dz) = (i as i32 % 5 - 2, i as i32 / 5 - 2);
            all.get(&(center.x + dx, center.z + dz)).map(|c| &**c)
        });
        Window { dimension, center, near, all }
    }

    fn chunk(&self, cx: i32, cz: i32) -> Option<&Chunk> {
        let (dx, dz) = (cx - self.center.x + 2, cz - self.center.z + 2);
        if (0..5).contains(&dx) && (0..5).contains(&dz) {
            return self.near[(dz * 5 + dx) as usize];
        }
        self.all.get(&(cx, cz)).map(|c| &**c)
    }

    fn state(&self, x: i32, y: i32, z: i32) -> Option<&'static State> {
        self.chunk(x >> 4, z >> 4)?.state(x, y, z)
    }
}

impl Level for Window<'_> {
    fn dimension(&self) -> Dimension {
        self.dimension
    }

    fn block(&self, x: i32, y: i32, z: i32) -> &'static str {
        self.state(x, y, z).map_or("air", |s| s.name)
    }

    fn property(&self, x: i32, y: i32, z: i32, name: &str) -> Option<&'static str> {
        self.state(x, y, z)?.properties.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
    }

    fn has_block_entity(&self, x: i32, y: i32, z: i32, kind: &str) -> bool {
        // Every chest and spawner has its block entity.
        self.block(x, y, z) == kind
    }

    fn block_in_tag(&self, x: i32, y: i32, z: i32, tag: &str) -> bool {
        let block = self.block(x, y, z);
        let wooden = |s: &str| block.strip_suffix(s).is_some_and(|wood| WOODS.contains(&wood));
        let log = ["_log", "_wood", "_stem", "_hyphae"].iter().any(|s| block.ends_with(s));
        match tag {
            "logs" => log,
            // BlockTags.MINEABLE_WITH_AXE, for the blocks a wreck is made of.
            "mineable_with_axe" => {
                log || ["_planks", "_stairs", "_slab", "_fence", "_door", "_trapdoor"].iter().any(|s| wooden(s)) || matches!(block, "chest" | "barrel" | "bookshelf" | "crafting_table")
            }
            _ => false,
        }
    }

    fn noise_biome(&self, qx: i32, y: i32, qz: i32) -> &'static str {
        self.biome(qx << 2, y, qz << 2)
    }

    fn biome(&self, x: i32, y: i32, z: i32) -> &'static str {
        self.chunk(x >> 4, z >> 4).map_or("the_void", |c| c.biome(x, y, z))
    }

    fn world_surface_height(&self, _x: i32, _z: i32) -> i32 {
        // Only the biome finder asks, which this mod does not use.
        0
    }

    fn chunk_may_hold(&self, chunk_pos: ChunkPos, blocks: &[&str]) -> bool {
        self.chunk(chunk_pos.x, chunk_pos.z).is_some_and(|c| c.may_hold(blocks))
    }

    fn is_chunk_loaded(&self, chunk_x: i32, chunk_z: i32) -> bool {
        self.chunk(chunk_x, chunk_z).is_some()
    }
}

const WOODS: [&str; 12] = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak", "bamboo", "crimson", "warped"];
