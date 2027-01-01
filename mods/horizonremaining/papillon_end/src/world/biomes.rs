//! Which of our biomes stands where in the End, and what its ground is made of.
use super::sculptor::{B, Noise};

/// The End's biomes, in the order the game's mapper indexes them.
pub const END_BIOMES: [&str; 7] = [
    "papillon_end:chorus_forest",
    "papillon_end:crystal_fields",
    "papillon_end:void_marsh",
    "papillon_end:obsidian_desert",
    "papillon_end:star_glacier",
    "papillon_end:amber_grove",
    "papillon_end:ember_wastes",
];
/// A biome region is about this many quarts wide (4 blocks each).
const REGION: i32 = 96;

/// The biome over a quart column of the outer End; `None` keeps the game's own. Each biome gets the
/// same share, and one region in fifteen stays vanilla.
pub fn end_biome(x: i32, z: i32, seed: i64) -> Option<usize> {
    let noise = Noise(seed ^ 0x5041_5049);
    let (cx, cz) = (x.div_euclid(REGION), z.div_euclid(REGION));
    let nearest = (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| (cx + dx, cz + dz))).min_by_key(|&(rx, rz)| {
        let px = i64::from(rx * REGION + noise.hash(rx, 1, rz) % REGION - x);
        let pz = i64::from(rz * REGION + noise.hash(rx, 2, rz) % REGION - z);
        px * px + pz * pz
    })?;
    let pick = (noise.hash(nearest.0, 3, nearest.1) >> 4) as usize % 15;
    (pick < 14).then_some(pick / 2)
}
/// The vanilla End biomes that ours may replace: an island's top, slopes and rim.
pub fn replaceable(base: &str) -> bool {
    matches!(base, "minecraft:end_highlands" | "minecraft:end_midlands" | "minecraft:end_barrens")
}

/// What a biome's ground is made of: the top block, the three under it, and the rest.
#[derive(Debug, PartialEq)]
pub struct Ground {
    pub biomes: &'static [&'static str],
    pub floor: B,
    pub under: B,
    pub rest: B,
    /// The top block under water.
    pub wet: B,
}
const fn ground(biomes: &'static [&'static str], [floor, under, rest, wet]: [B; 4]) -> Ground {
    Ground { biomes, floor, under, rest, wet }
}
/// What the End and the Dawn are made of before their biomes paint them.
pub const BASE: B = "minecraft:end_stone";
const DAWN: B = "dawnstone";
pub static GROUNDS: [Ground; 11] = [
    ground(&[END_BIOMES[0]], ["end_moss", "plum_stone", "plum_stone", "plum_stone"]),
    ground(&[END_BIOMES[1]], ["frosted_end_stone", "moonstone", "moonstone", "moonstone"]),
    ground(&[END_BIOMES[2]], ["void_soil", "void_soil", "void_slate", "void_soil"]),
    ground(&[END_BIOMES[3]], ["end_sand", "end_sand", "end_sandstone", "end_sand"]),
    ground(&[END_BIOMES[4]], ["star_snow", "star_snow", "star_ice", "star_ice"]),
    ground(&[END_BIOMES[5]], ["amber_moss", "amber_stone", "amber_stone", "amber_stone"]),
    ground(&[END_BIOMES[6]], ["ember_ash", "ember_stone", "ember_stone", "ember_stone"]),
    ground(
        &["minecraft:end_highlands", "minecraft:end_midlands", "minecraft:end_barrens", "minecraft:small_end_islands"],
        ["weathered_end_stone"; 4],
    ),
    ground(&["papillon_end:golden_cliffs"], ["sunstone", "sunstone", DAWN, "sunstone"]),
    ground(&["papillon_end:crystal_lakes"], ["dawn_grass", "moonstone", DAWN, "moonstone"]),
    ground(&["papillon_end:dawn_meadows", "papillon_end:opal_forest"], ["dawn_grass", "dawn_soil", DAWN, "dawn_soil"]),
];

/// The Dawn has a floor of bedrock, five blocks ragged; the End has none.
pub fn bedrock(ground: &Ground, up: i32, hash: i32) -> bool {
    ground.rest == DAWN && up <= hash.rem_euclid(5)
}

/// The ember wastes glow in patches: smooth value noise over 12-block cells.
pub fn glowing(x: i32, z: i32, seed: i64) -> bool {
    const CELL: i32 = 12;
    let noise = Noise(seed ^ 0x454D_4245);
    let (cx, cz) = (x.div_euclid(CELL), z.div_euclid(CELL));
    let ease = |v: i32| {
        let t = f64::from(v.rem_euclid(CELL)) / f64::from(CELL);
        t * t * (3.0 - 2.0 * t)
    };
    let (tx, tz) = (ease(x), ease(z));
    let corner = |dx, dz| f64::from(noise.hash(cx + dx, 0, cz + dz) % 1000) / 1000.0;
    let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
    mix(mix(corner(0, 0), corner(1, 0), tx), mix(corner(0, 1), corner(1, 1), tx), tz) > 0.66
}

/// What a column's block becomes, walking down from the sky.
#[derive(Default)]
pub struct Column {
    /// Blocks of ground above this one since the last gap.
    depth: i32,
    wet: bool,
}
pub enum Seen {
    Air,
    Fluid,
    Base,
    Other,
}
impl Column {
    /// The block to write, or `None` to leave this one.
    pub fn next(&mut self, seen: Seen, ground: &Ground, glow: bool) -> Option<B> {
        match seen {
            Seen::Air | Seen::Fluid => {
                (self.depth, self.wet) = (0, matches!(seen, Seen::Fluid));
                return None;
            }
            Seen::Other => {
                self.depth += 1;
                return None;
            }
            Seen::Base => self.depth += 1,
        }
        Some(match self.depth {
            1 if self.wet => ground.wet,
            1 if glow => "smoldering_stone",
            1 => ground.floor,
            2..=4 => ground.under,
            _ => ground.rest,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_end_biome_gets_a_fair_share() {
        for seed in [0, 1234, -987_654_321] {
            let mut seen = [0; 8];
            let mut total = 0;
            for x in (-12_000..12_000).step_by(48) {
                for z in (-12_000..12_000).step_by(48) {
                    seen[end_biome(x, z, seed).unwrap_or(7)] += 1;
                    total += 1;
                }
            }
            for (i, n) in seen.iter().enumerate() {
                let percent = 100.0 * f64::from(*n) / f64::from(total);
                let range = if i == 7 { 4.5..9.0 } else { 11.0..16.0 };
                assert!(range.contains(&percent), "seed {seed}: biome {i} covers {percent:.1} %");
            }
        }
    }

    #[test]
    fn a_column_gets_its_top_layer_under_every_gap() {
        let mut column = Column::default();
        let desert = &GROUNDS[3];
        let mut dig = |seen| column.next(seen, desert, false);
        assert_eq!(dig(Seen::Air), None);
        for _ in 0..4 {
            assert_eq!(dig(Seen::Base), Some("end_sand"));
        }
        assert_eq!(dig(Seen::Base), Some("end_sandstone"));
        assert_eq!(dig(Seen::Air), None);
        assert_eq!(dig(Seen::Base), Some("end_sand"));
    }

    #[test]
    fn grass_never_grows_under_water() {
        let mut column = Column::default();
        assert_eq!(column.next(Seen::Fluid, &GROUNDS[10], false), None);
        assert_eq!(column.next(Seen::Base, &GROUNDS[10], false), Some("dawn_soil"));
    }

    #[test]
    fn only_the_dawn_has_bedrock_and_never_a_hole_in_it() {
        for hash in -7..7 {
            assert!(bedrock(&GROUNDS[10], 0, hash) && !bedrock(&GROUNDS[10], 5, hash));
            assert!(!bedrock(&GROUNDS[0], 0, hash));
        }
    }
}
