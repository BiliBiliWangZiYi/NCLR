//! World data without the game: positions, selections, edits and their history.
pub mod biomes;
pub mod blocks;
pub mod clip;
pub mod edit;
pub mod ghosts;
pub mod history;
pub mod journal;
pub mod mask;
pub mod mesh;
pub mod nbt;
pub mod shape;
pub mod states;
pub mod turn;

/// A block position.
pub type P = [i32; 3];
/// A section position: block position >> 4 on every axis.
pub type S = [i32; 3];

pub const AIR: u32 = 0;

pub fn section_of(p: P) -> S {
    p.map(|c| c >> 4)
}
/// The index of a block in its section, in the game's own order (y, z, x).
pub fn index_in(p: P) -> usize {
    ((p[1] & 15) << 8 | (p[2] & 15) << 4 | (p[0] & 15)) as usize
}
/// The block `i` of section `s`.
pub fn block_at(s: S, i: usize) -> P {
    [s[0] * 16 + (i & 15) as i32, s[1] * 16 + (i >> 8) as i32, s[2] * 16 + (i >> 4 & 15) as i32]
}

/// A box of blocks, both corners inside.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bounds {
    pub min: P,
    pub max: P,
}
impl Bounds {
    pub fn of(a: P, b: P) -> Self {
        Self { min: std::array::from_fn(|i| a[i].min(b[i])), max: std::array::from_fn(|i| a[i].max(b[i])) }
    }
    pub fn size(&self) -> [i32; 3] {
        std::array::from_fn(|i| self.max[i].saturating_sub(self.min[i]).saturating_add(1))
    }
    pub fn volume(&self) -> u64 {
        self.size().iter().fold(1u64, |all, &n| all.saturating_mul(n.max(0) as u64))
    }
    /// Larger than a selection may be: what is worked out for it would take all memory.
    pub fn too_large(&self) -> bool {
        (0..3).map(|i| u64::from((self.max[i] >> 4).abs_diff(self.min[i] >> 4)) + 1).fold(1u64, u64::saturating_mul) > crate::tuning::SELECTED_SECTIONS
    }
    pub fn contains(&self, p: P) -> bool {
        (0..3).all(|i| (self.min[i]..=self.max[i]).contains(&p[i]))
    }
    pub fn union(&self, o: &Bounds) -> Self {
        Self { min: std::array::from_fn(|i| self.min[i].min(o.min[i])), max: std::array::from_fn(|i| self.max[i].max(o.max[i])) }
    }
}
