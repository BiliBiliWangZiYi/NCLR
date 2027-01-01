//! The Bumblezone's pure slice-1 data contract: registered ids and the values of
//! the jar's `dimension_type`. No `mod_api` types live here — only the numbers
//! the typed glue in `lib.rs` hands to `Registrar`.
//!
//! Evidence: `tools/dimension_contract.json`, authored from
//! `data/the_bumblezone/dimension{,_type}/the_bumblezone.json` and the constant
//! pool of `BzDimension.class` by `tools/carry.py`; no jar byte is packaged.
//!
//! Slice 0.1.2 adds the nine biome files' mob spawner lists as compiled values
//! (`src/spawner_data.rs`, generated from `tools/spawner_contract.json`) and a
//! parsed readout. The 26.3 game decodes them from the authored biome JSON.

#[path = "attribute_data.rs"]
mod attribute_data;
#[path = "feature_data.rs"]
mod feature_data;
#[path = "spawner_data.rs"]
mod spawner_data;
#[path = "structure_data.rs"]
mod structure_data;
#[cfg(test)]
#[path = "surface_data.rs"]
mod surface_data;
#[cfg(test)]
#[path = "tag_data.rs"]
mod tag_data;

/// The dimension id, namespaced by the registrar from the short name
/// `the_bumblezone` (the package owns that namespace).
pub const DIMENSION_ID: &str = "the_bumblezone:the_bumblezone";
/// The Java name in `data/the_bumblezone/dimension/the_bumblezone.json`.
pub const CHUNK_GENERATOR_ID: &str = "the_bumblezone:chunk_generator";
/// The Java name in that dimension's `biome_source` object.
pub const BIOME_SOURCE_ID: &str = "the_bumblezone:biome_source";
/// The `settings` id the dimension file names.
pub const NOISE_SETTINGS_ID: &str = "the_bumblezone:bz_noise_settings";

/// The nine biomes of the artefact's `data/the_bumblezone/worldgen/biome/`,
/// in the order of its `tags/worldgen/biome/the_bumblezone.json`. They are
/// authored as 26.3-shape JSON by `tools/gen_biomes.py` from the values in
/// `tools/biome_contract.json` (no jar byte is carried). The registered source
/// answers these instead of four vanilla stand-ins.
pub const BIOMES: [&str; 9] = [
    "the_bumblezone:hive_pillar",
    "the_bumblezone:hive_wall",
    "the_bumblezone:pollinated_fields",
    "the_bumblezone:pollinated_pillar",
    "the_bumblezone:sugar_water_floor",
    "the_bumblezone:crystal_canyon",
    "the_bumblezone:floral_meadow",
    "the_bumblezone:howling_constructs",
    "the_bumblezone:bumbling_beepartments",
];

/// The seven `BzBiomeSource` layer classes, named from the artefact's
/// `BzBiomeSource.class` constant pool (read as strings, no decompilation).
/// The deterministic selector below composes their behaviour in the same
/// order: base → pillar → scale → blob → pollinated pillar → pollinated
/// fields → merge. It is a clean-room behavioural shape, not a Java port.
pub const LAYER_FAMILIES: [&str; 7] = [
    "BzBiomeLayer",
    "BzBiomePillarLayer",
    "BzBiomeScaleLayer",
    "BzBiomeBlobLayer",
    "BzBiomePollinatedPillarLayer",
    "BzBiomePollinatedFieldsLayer",
    "BzBiomeMergeLayer",
];

/// One spawn entry from a biome's `spawners` object (jar values, authored as
/// data). `min_count`/`max_count` become the 26.3 range count
/// `{"min_inclusive":…, "max_inclusive":…}`, so neither bound is lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpawnEntry {
    pub entity: &'static str,
    pub weight: u32,
    pub min_count: u32,
    pub max_count: u32,
}

/// One biome's non-empty categories: `(category, entries)`.
pub type SpawnCategories = [(&'static str, &'static [SpawnEntry])];
/// The compiled value contract: `(biome id, its categories)` for nine biomes.
pub type SpawnTable = [(&'static str, &'static SpawnCategories)];

/// One spawn-cost entry from a biome's `spawn_costs` object (jar values,
/// authored as data). 26.3 reads it inside the `natural_mob_spawns` argument;
/// the values are the jar's per-entity energy budget and charge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpawnCost {
    pub entity: &'static str,
    pub energy_budget: f64,
    pub charge: f64,
}

/// The eight spawn categories of the 26.3 `natural_mob_spawns` attribute, in
/// the artefact's own key order.
pub const SPAWN_CATEGORIES: [&str; 8] = [
    "ambient",
    "axolotls",
    "creature",
    "misc",
    "monster",
    "underground_water_creature",
    "water_ambient",
    "water_creature",
];

/// The jar's `dimension_type` values, field for field where the SDK has a field.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[must_use]
pub struct DimensionValues {
    pub min_y: i32,
    pub height: i32,
    pub logical_height: i32,
    pub ambient_light: f32,
    pub has_skylight: bool,
    pub has_ceiling: bool,
    pub coordinate_scale: f64,
    pub monster_spawn_block_light_limit: i32,
    pub monster_spawn_light_level: (i32, i32),
    pub fixed_time: i32,
    pub can_start_raid: bool,
    pub respawn_anchor_works: bool,
    pub piglins_zombify: bool,
    pub bed_works: bool,
    pub ultrawarm: bool,
}

/// The values transcribed from `data/the_bumblezone/dimension_type/the_bumblezone.json`.
/// The jar's `has_raids: false` and `piglin_safe: true` are stored as their SDK
/// inverses (`can_start_raid`, `piglins_zombify`); the unit test asserts both.
pub fn dimension_values() -> DimensionValues {
    DimensionValues {
        min_y: 0,
        height: 256,
        logical_height: 256,
        ambient_light: 0.15,
        has_skylight: false,
        has_ceiling: true,
        coordinate_scale: 4.0,
        monster_spawn_block_light_limit: 12,
        monster_spawn_light_level: (11, 11),
        fixed_time: 6000,
        can_start_raid: false,
        respawn_anchor_works: false,
        piglins_zombify: false,
        bed_works: true,
        ultrawarm: false,
    }
}

/// The jar's `bz_noise_settings` noise block: the terrain spans y 0..256.
pub const TERRAIN_MIN_Y: i32 = 0;
/// The noise block's height (`min_y + height` is the first y outside it).
pub const TERRAIN_HEIGHT: i32 = 256;
/// The noise settings' `default_block`: what the noise fill writes where the
/// density is positive. The surface rule (a vanilla stage this port does not
/// ask for) would repaint the top few blocks; without it the fill is this block.
pub const TERRAIN_DEFAULT_BLOCK: &str = "minecraft:honeycomb_block";

/// One `y_clamped_gradient` of the jar's density functions: the value runs
/// linearly from `from_value` at `from_y` to `to_value` at `to_y` and is
/// clamped to those ends outside the range (vanilla `YClampedGradient`).
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct Gradient {
    pub from_y: i32,
    pub to_y: i32,
    pub from_value: f64,
    pub to_value: f64,
}

impl Gradient {
    /// The gradient at `y`, clamped to its declared ends.
    pub fn sample(self, y: i32) -> f64 {
        if y <= self.from_y {
            return self.from_value;
        }
        if y >= self.to_y {
            return self.to_value;
        }
        let t = f64::from(y - self.from_y) / f64::from(self.to_y - self.from_y);
        self.from_value + (self.to_value - self.from_value) * t
    }
}

// The y_clamped_gradient rows of the jar's density functions, values only
// (tools/terrain_contract.json is the checked-in snapshot; --check re-reads the
// jar and these constants).
pub const FLOOR_FINAL: Gradient = Gradient {
    from_y: 8,
    to_y: 38,
    from_value: 0.6,
    to_value: -0.5,
};
pub const CEILING_FINAL: Gradient = Gradient {
    from_y: 230,
    to_y: 248,
    from_value: -0.35,
    to_value: 1.0,
};
pub const COAST: Gradient = Gradient {
    from_y: 39,
    to_y: 50,
    from_value: 0.65,
    to_value: 0.0,
};
pub const FLOOR: Gradient = Gradient {
    from_y: 15,
    to_y: 135,
    from_value: 1.0,
    to_value: -2.0,
};
pub const CEILING: Gradient = Gradient {
    from_y: 95,
    to_y: 240,
    from_value: -2.0,
    to_value: 1.0,
};
/// `final_density`'s `clamp` bounds.
pub const FINAL_DENSITY_MIN: f64 = -0.0825;
pub const FINAL_DENSITY_MAX: f64 = 0.05;

/// The y-only skeleton of the jar's `final_density`: every pure-y term summed
/// and clamped exactly as the density function declares, with both noises and
/// the biome-function term read as 0. `tools/terrain_contract.json` records
/// them; the noise layer and the biome function below are measured against
/// this view.
#[cfg(test)]
pub fn final_density_y_only(y: i32) -> f64 {
    clamped_terms(y, FLOOR.sample(y).max(CEILING.sample(y)), 0.0)
}

/// The clamped sum of the pure-y terms, the taller floor/ceiling value and the
/// biome-function term.
fn clamped_terms(y: i32, taller: f64, biome_term: f64) -> f64 {
    let y_only = FLOOR_FINAL.sample(y) + CEILING_FINAL.sample(y) + COAST.sample(y);
    (y_only + biome_term + taller).clamp(FINAL_DENSITY_MIN, FINAL_DENSITY_MAX)
}

// ----- the two noise terms of final_density (vanilla NormalNoise) -----

/// One `minecraft:noise` term of `final_density`: the octave configuration of
/// its `worldgen/noise/<id>.json` and the input scales its density function
/// applies. Values only: `tools/terrain_contract.json` is the checked snapshot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoiseSpec {
    /// The noise's resource id: vanilla derives every lattice seed from it.
    pub id: &'static str,
    /// The density function's horizontal and vertical input scales.
    pub xz_scale: f64,
    pub y_scale: f64,
    /// The lowest octave's exponent (vanilla `NoiseParameters.firstOctave`).
    pub first_octave: i32,
    /// The per-octave amplitudes, from the lowest octave up.
    pub amplitudes: &'static [f64],
}

/// The `the_bumblezone:floor` noise (the jar's `worldgen/noise/floor.json`).
pub const FLOOR_NOISE: NoiseSpec = NoiseSpec {
    id: "the_bumblezone:floor",
    xz_scale: 0.66,
    y_scale: 0.2,
    first_octave: -5,
    amplitudes: &[1.0, 0.5, 0.75, 0.5, 1.0, 1.0],
};

/// The `the_bumblezone:ceiling` noise: the same octaves under its own id.
pub const CEILING_NOISE: NoiseSpec = NoiseSpec {
    id: "the_bumblezone:ceiling",
    xz_scale: 0.66,
    y_scale: 0.2,
    first_octave: -5,
    amplitudes: &[1.0, 0.5, 0.75, 0.5, 1.0, 1.0],
};

/// One octave's standard deviation vanilla normalises a noise's amplitude to.
const TARGET_DEVIATION: f64 = 0.270_224_783_124_521_1;

/// The frequency ratio between an octave's two lattices (vanilla `NormalNoise`).
const INPUT_FACTOR: f64 = 1.018_126_888_217_522_7;

/// The 128-bit seed vanilla derives from a resource id: MD5 of its bytes, the
/// digest's two halves as big-endian words (vanilla `RandomSupport.seedFromHashOf`).
fn name_seed(name: &str) -> [u64; 2] {
    let digest = md5(name.as_bytes());
    [
        u64::from_be_bytes(digest[..8].try_into().expect("an 8-byte half")),
        u64::from_be_bytes(digest[8..].try_into().expect("an 8-byte half")),
    ]
}

/// The per-round left rotations of MD5 (RFC 1321 §3.4).
const MD5_SHIFT: [[u32; 4]; 4] = [
    [7, 12, 17, 22],
    [5, 9, 14, 20],
    [4, 11, 16, 23],
    [6, 10, 15, 21],
];

/// MD5's sine-derived constants, `floor(abs(sin(i)) * 2^32)` (RFC 1321 §3.4).
const MD5_SINE: [u32; 64] = [
    0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
    0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
    0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
    0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
    0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
    0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
    0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
    0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
];

/// MD5 (RFC 1321) of `input`. A pure seed transform, not a security function:
/// vanilla hashes a resource id into its two state words this way.
fn md5(input: &[u8]) -> [u8; 16] {
    let mut state: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut padded = input.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_le_bytes());
    let (blocks, _) = padded.as_chunks::<64>();
    for block in blocks {
        let words: [u32; 16] = std::array::from_fn(|i| {
            u32::from_le_bytes(block[i * 4..i * 4 + 4].try_into().expect("a 4-byte word"))
        });
        let [mut a, mut b, mut c, mut d] = state;
        for (round, sine) in MD5_SINE.iter().enumerate() {
            let (mix, word) = match round / 16 {
                0 => ((b & c) | (!b & d), round),
                1 => ((d & b) | (!d & c), (5 * round + 1) % 16),
                2 => (b ^ c ^ d, (3 * round + 5) % 16),
                _ => (c ^ (b | !d), (7 * round) % 16),
            };
            let rotated = a
                .wrapping_add(mix)
                .wrapping_add(*sine)
                .wrapping_add(words[word])
                .rotate_left(MD5_SHIFT[round / 16][round % 4]);
            (a, b, c, d) = (d, b.wrapping_add(rotated), b, c);
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d]) {
            *slot = slot.wrapping_add(value);
        }
    }
    std::array::from_fn(|i| state[i / 4].to_le_bytes()[i % 4])
}

/// The worldgen random vanilla seeds a noise's lattices from
/// (`Xoroshiro128++`), reduced to the draws a noise needs.
#[derive(Clone, Debug)]
struct Xoroshiro {
    lo: u64,
    hi: u64,
}

impl Xoroshiro {
    const GOLDEN_RATIO: u64 = 0x9e37_79b9_7f4a_7c15;
    const SILVER_RATIO: u64 = 0x6a09_e667_f3bc_c909;

    /// The stream a level seed opens (vanilla `XoroshiroRandomSource`).
    fn new(seed: i64) -> Self {
        let lo = (seed as u64) ^ Self::SILVER_RATIO;
        Self::from_state(
            mix_stafford13(lo),
            mix_stafford13(lo.wrapping_add(Self::GOLDEN_RATIO)),
        )
    }

    /// A stream from its two state words; the all-zero state is replaced by
    /// the default (vanilla refuses it).
    fn from_state(lo: u64, hi: u64) -> Self {
        if lo | hi == 0 {
            Self {
                lo: Self::GOLDEN_RATIO,
                hi: Self::SILVER_RATIO,
            }
        } else {
            Self { lo, hi }
        }
    }

    /// One 64-bit draw (`Xoroshiro128++`).
    fn next_long(&mut self) -> u64 {
        let lo = self.lo;
        let hi = self.hi ^ lo;
        let result = lo.wrapping_add(self.hi).rotate_left(17).wrapping_add(lo);
        self.lo = lo.rotate_left(49) ^ hi ^ (hi << 21);
        self.hi = hi.rotate_left(28);
        result
    }

    /// The low 32 bits as a signed int (vanilla `nextInt`).
    fn next_int(&mut self) -> i32 {
        self.next_long() as i32
    }

    /// A uniform draw in `0..bound` (vanilla `nextInt(bound)`); `bound` is positive.
    fn next_int_bound(&mut self, bound: i32) -> i32 {
        debug_assert!(bound > 0, "bound must be positive: {bound}");
        let bound = bound as u32;
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let product = u64::from(self.next_int() as u32) * u64::from(bound);
            if product as u32 >= threshold {
                return (product >> 32) as i32;
            }
        }
    }

    /// A uniform double in `[0, 1)` (vanilla `nextDouble`).
    fn next_double(&mut self) -> f64 {
        (self.next_long() >> 11) as f64 * (1.0 / 9_007_199_254_740_992.0)
    }
}

/// The Stafford 13 mixer vanilla expands a 64-bit seed with.
fn mix_stafford13(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

/// Vanilla's 16 Perlin gradient directions, indexed by `perm & 15`.
const GRADIENTS: [[f32; 3]; 16] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
    [1.0, 1.0, 0.0],
    [0.0, -1.0, 1.0],
    [-1.0, 1.0, 0.0],
    [0.0, -1.0, -1.0],
];

/// One improved-noise lattice of a normal noise (vanilla `ImprovedNoise`):
/// a permutation table and three offsets drawn from its own seeded stream.
struct Lattice {
    offsets: [f64; 3],
    /// The 256 entries with `perm[0]` mirrored at 256, so a corner lookup
    /// never wraps by hand.
    perm: [u8; 257],
}

impl Lattice {
    /// The lattice a positional stream seeds: three offsets, then the
    /// Fisher-Yates shuffle of the permutation (vanilla `ImprovedNoise`).
    fn new(random: &mut Xoroshiro) -> Self {
        let offsets = std::array::from_fn(|_| random.next_double() * 256.0);
        let mut perm = [0u8; 257];
        for (index, slot) in perm.iter_mut().take(256).enumerate() {
            *slot = index as u8;
        }
        for index in 0..256 {
            let other = index + random.next_int_bound((256 - index) as i32) as usize;
            perm.swap(index, other);
        }
        perm[256] = perm[0];
        Self { offsets, perm }
    }

    /// The lattice at `(x, y, z)` (vanilla `ImprovedNoise.noise`): eight corner
    /// gradient dots of the point inside its cell, faded and trilinearly mixed.
    fn sample(&self, x: f64, y: f64, z: f64) -> f32 {
        let shifted = [
            wrap(x) + self.offsets[0],
            wrap(y) + self.offsets[1],
            wrap(z) + self.offsets[2],
        ];
        let cell = shifted.map(|value| value.floor() as i32);
        let dx = (shifted[0] - f64::from(cell[0])) as f32;
        let dy = (shifted[1] - f64::from(cell[1])) as f32;
        let dz = (shifted[2] - f64::from(cell[2])) as f32;
        let (dx1, dy1, dz1) = (dx - 1.0, dy - 1.0, dz - 1.0);
        let column = (cell[0] & 255) as usize;
        let p = i32::from(self.perm[column]);
        let q = i32::from(self.perm[column + 1]);
        let y0 = (p.wrapping_add(cell[1]) & 255) as usize;
        let y1 = (q.wrapping_add(cell[1]) & 255) as usize;
        let rows = [
            self.perm[y0],
            self.perm[y1],
            self.perm[y0 + 1],
            self.perm[y1 + 1],
        ];
        let gradients: [usize; 8] = std::array::from_fn(|corner| {
            let z = (i32::from(rows[corner & 3]).wrapping_add(cell[2]) & 255) as usize;
            usize::from(self.perm[z + usize::from(corner >= 4)] & 15)
        });
        let mut values = [0.0f32; 8];
        for (corner, value) in values.iter_mut().enumerate() {
            let gradient = GRADIENTS[gradients[corner]];
            let offset_x = if corner & 1 == 0 { dx } else { dx1 };
            let offset_y = if corner & 2 == 0 { dy } else { dy1 };
            let offset_z = if corner & 4 == 0 { dz } else { dz1 };
            *value = gradient[0] * offset_x + gradient[1] * offset_y + gradient[2] * offset_z;
        }
        lerp3([smoothstep(dx), smoothstep(dy), smoothstep(dz)], values)
    }
}

/// Vanilla's periodic coordinate reduction (`Mth.wrap`), with the far-lands
/// flag off: the input is folded into one 2^25-wide period.
fn wrap(value: f64) -> f64 {
    const PERIOD: f64 = 33_554_432.0;
    let half = f64::from_bits(16_777_216.0_f64.to_bits() - 1);
    if (-half..half).contains(&value) {
        value
    } else {
        value - (value / PERIOD + 0.5).floor() * PERIOD
    }
}

/// Vanilla's quintic fade `6t^5 - 15t^4 + 10t^3`.
fn smoothstep(value: f32) -> f32 {
    value * value * value * (value * (value * 6.0 - 15.0) + 10.0)
}

fn lerp(delta: f32, start: f32, end: f32) -> f32 {
    start + delta * (end - start)
}

fn lerp2(a: f32, b: f32, values: [f32; 4]) -> f32 {
    lerp(
        b,
        lerp(a, values[0], values[1]),
        lerp(a, values[2], values[3]),
    )
}

fn lerp3(fade: [f32; 3], values: [f32; 8]) -> f32 {
    lerp(
        fade[2],
        lerp2(
            fade[0],
            fade[1],
            [values[0], values[1], values[2], values[3]],
        ),
        lerp2(
            fade[0],
            fade[1],
            [values[4], values[5], values[6], values[7]],
        ),
    )
}

/// One octave layer: a lattice sampled at a frequency, scaled by its share of
/// the noise's amplitude.
struct NoiseLayer {
    lattice: Lattice,
    frequency: f64,
    amplitude: f32,
}

/// Vanilla's `NormalNoise`: the octave sum a `minecraft:noise` density term
/// samples, seeded from the level seed and the noise's resource id.
pub struct NormalNoise {
    /// The summed lattice layers, in the order vanilla adds them.
    layers: Vec<NoiseLayer>,
    xz_scale: f64,
    y_scale: f64,
}

impl NormalNoise {
    /// The noise `spec` describes for a level seed, seeded as vanilla seeds
    /// it: the level seed opens a positional stream, the noise id hashes into
    /// its state, and each octave lattice is named `octave_<index>`.
    pub fn new(spec: NoiseSpec, seed: i64) -> Self {
        let mut stream = Xoroshiro::new(seed);
        let root = [stream.next_long(), stream.next_long()];
        let [name_lo, name_hi] = name_seed(spec.id);
        let mut random = Xoroshiro::from_state(root[0] ^ name_lo, root[1] ^ name_hi);
        let first = [random.next_long(), random.next_long()];
        let second = [random.next_long(), random.next_long()];
        let octaves = octave_amplitudes(spec);
        let sum_abs = compensated_sum(octaves.iter().map(|(_, _, amplitude)| amplitude.abs()));
        let variance: f64 = octaves
            .iter()
            .map(|(_, _, amplitude)| (TARGET_DEVIATION * amplitude.abs()).powi(2))
            .sum();
        let normalization = (sum_abs / 3.0) / (variance.sqrt() * std::f64::consts::SQRT_2);
        let mut layers = Vec::with_capacity(octaves.len() * 2);
        for (index, frequency, amplitude) in octaves {
            let name = format!("octave_{index}");
            let [octave_lo, octave_hi] = name_seed(&name);
            let scaled = (normalization * amplitude) as f32;
            let mut first_stream =
                Xoroshiro::from_state(first[0] ^ octave_lo, first[1] ^ octave_hi);
            layers.push(NoiseLayer {
                lattice: Lattice::new(&mut first_stream),
                frequency,
                amplitude: scaled,
            });
            let mut second_stream =
                Xoroshiro::from_state(second[0] ^ octave_lo, second[1] ^ octave_hi);
            layers.push(NoiseLayer {
                lattice: Lattice::new(&mut second_stream),
                frequency: frequency * INPUT_FACTOR,
                amplitude: scaled,
            });
        }
        Self {
            layers,
            xz_scale: spec.xz_scale,
            y_scale: spec.y_scale,
        }
    }

    /// The noise at block `(x, y, z)`: every layer's lattice at its scaled,
    /// frequency-multiplied input, summed in vanilla's order as f32.
    pub fn sample(&self, x: i32, y: i32, z: i32) -> f64 {
        let x = f64::from(x) * self.xz_scale;
        let y = f64::from(y) * self.y_scale;
        let z = f64::from(z) * self.xz_scale;
        let mut value = 0.0f32;
        for layer in &self.layers {
            let frequency = layer.frequency;
            let sample = layer
                .lattice
                .sample(x * frequency, y * frequency, z * frequency);
            value += layer.amplitude * sample;
        }
        f64::from(value)
    }
}

/// The non-silent octaves of `spec` as `(octave index, frequency, amplitude)`,
/// with vanilla's octave-count amplitude normalisation applied.
fn octave_amplitudes(spec: NoiseSpec) -> Vec<(i32, f64, f64)> {
    let count = spec.amplitudes.len() as i32;
    let mut frequency = 2f64.powi(spec.first_octave);
    let mut amplitude = 2f64.powi(count - 1) / (2f64.powi(count) - 1.0);
    let mut octaves = Vec::new();
    for (index, multiplier) in spec.amplitudes.iter().enumerate() {
        if *multiplier != 0.0 {
            let octave = spec.first_octave + index as i32;
            octaves.push((octave, frequency, amplitude * multiplier));
        }
        frequency *= 2.0;
        amplitude *= 0.5;
    }
    octaves
}

/// Java `DoubleStream.sum`: compensated summation, so the normalisation sees
/// the same left-to-right sum vanilla computes.
fn compensated_sum(values: impl Iterator<Item = f64>) -> f64 {
    let (mut sum, mut correction, mut simple) = (0.0, 0.0, 0.0);
    for value in values {
        let adjusted = value - correction;
        let next = sum + adjusted;
        correction = (next - sum) - adjusted;
        sum = next;
        simple += value;
    }
    let result = sum - correction;
    if result.is_nan() && simple.is_infinite() {
        simple
    } else {
        result
    }
}

/// Both `minecraft:noise` terms of `final_density`, seeded once per level.
pub struct TerrainNoise {
    floor: NormalNoise,
    ceiling: NormalNoise,
}

impl TerrainNoise {
    /// The two noises for a level seed.
    pub fn new(seed: i64) -> Self {
        Self {
            floor: NormalNoise::new(FLOOR_NOISE, seed),
            ceiling: NormalNoise::new(CEILING_NOISE, seed),
        }
    }
}

/// The jar's `final_density` at one block: the pure-y terms, the taller of the
/// floor and ceiling gradients (each moved by its own noise) and the
/// biome-function term, clamped as the density function declares. Positive
/// means solid.
pub fn final_density(x: i32, y: i32, z: i32, noise: &TerrainNoise, biome_term: f64) -> f64 {
    let floor = FLOOR.sample(y) + noise.floor.sample(x, y, z);
    let ceiling = CEILING.sample(y) + noise.ceiling.sample(x, y, z);
    clamped_terms(y, floor.max(ceiling), biome_term)
}

/// The solid runs of one block column: the floor run from the bottom of the
/// noise block and the ceiling run from its top, each ending at the first
/// non-positive density (the same two-run shape the y-only skeleton has, now
/// moved per column by the two noises and the biome-function term).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnTerrain {
    /// The last solid y of the floor run, or `TERRAIN_MIN_Y - 1` when empty.
    pub floor_top: i32,
    /// The first solid y of the ceiling run, or the first y above the noise
    /// block when empty.
    pub ceiling_bottom: i32,
}

impl ColumnTerrain {
    /// The two run boundaries at block column `(x, z)` for a biome term.
    #[must_use]
    pub fn at(x: i32, z: i32, noise: &TerrainNoise, biome_term: f64) -> Self {
        let top = TERRAIN_MIN_Y + TERRAIN_HEIGHT;
        let mut floor_top = TERRAIN_MIN_Y - 1;
        let mut y = TERRAIN_MIN_Y;
        while y < top && final_density(x, y, z, noise, biome_term) > 0.0 {
            floor_top = y;
            y += 1;
        }
        let mut ceiling_bottom = top;
        let mut y = top - 1;
        while y >= TERRAIN_MIN_Y && final_density(x, y, z, noise, biome_term) > 0.0 {
            ceiling_bottom = y;
            y -= 1;
        }
        Self {
            floor_top,
            ceiling_bottom,
        }
    }

    /// Whether the terrain writes its block at `y`.
    #[must_use]
    pub fn solid(self, y: i32) -> bool {
        y <= self.floor_top || y >= self.ceiling_bottom
    }
}

// ----- the biome-function term of final_density (the Java BiomeInfluencedNoiseSampler) -----

/// One biome's terrain influence (the Java `BzBiomeHeightRegistry.BiomeTerrain`):
/// a depth and the weight modifier the 5x5 average blends its neighbours with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BiomeTerrain {
    /// The biome's depth offset, in the Java registry's units.
    pub depth: f32,
    /// How strongly a neighbour is blended toward the centre biome's depth.
    pub weight_modifier: f32,
}

/// The nine carried biomes' terrain influence, in [`BIOMES`] order. The values
/// are the upstream `BzBiomeHeightRegistry` table: the jar's biome JSONs carry
/// no depth/scale at 1.21, while its `BzBiomeHeightRegistry.class` constant
/// pool carries the same float constants (`tools/terrain_contract.py` checks
/// both the table and the pool).
pub const BIOME_TERRAIN: [BiomeTerrain; 9] = [
    BiomeTerrain {
        depth: 22.0,
        weight_modifier: 0.35,
    }, // hive_pillar
    BiomeTerrain {
        depth: 19.0,
        weight_modifier: 0.25,
    }, // hive_wall
    BiomeTerrain {
        depth: 5.4,
        weight_modifier: 0.9,
    }, // pollinated_fields
    BiomeTerrain {
        depth: 22.5,
        weight_modifier: 0.05,
    }, // pollinated_pillar
    BiomeTerrain {
        depth: -3.7,
        weight_modifier: 0.75,
    }, // sugar_water_floor
    BiomeTerrain {
        depth: 0.0,
        weight_modifier: 0.75,
    }, // crystal_canyon
    BiomeTerrain {
        depth: 0.2,
        weight_modifier: 0.75,
    }, // floral_meadow
    BiomeTerrain {
        depth: 0.18,
        weight_modifier: 0.78,
    }, // howling_constructs
    BiomeTerrain {
        depth: 18.5,
        weight_modifier: 0.225,
    }, // bumbling_beepartments
];

/// The Java registry's fallback for a biome it has no row for (unreachable
/// here: the carried source answers only the nine biomes).
pub const BIOME_TERRAIN_DEFAULT: BiomeTerrain = BiomeTerrain {
    depth: 4.0,
    weight_modifier: 1.0,
};

/// The half-width of the Java sampler's weighted biome-depth window (`RADIUS`).
const BIOME_INFLUENCE_RADIUS: i32 = 2;
/// The divisor the Java sampler applies to its weighted depth sum.
const BIOME_INFLUENCE_DIVISOR: f32 = 60.0;

/// One biome's terrain influence, or the Java fallback for an unknown biome.
fn biome_terrain(index: u16) -> BiomeTerrain {
    BIOME_TERRAIN
        .get(usize::from(index))
        .copied()
        .unwrap_or(BIOME_TERRAIN_DEFAULT)
}

/// One cell's weight in the 5x5 window: the Java table's
/// `10 / sqrt(x² + z² + 0.2) / 22`, in f32. The weights are not normalised
/// (they sum to 7.0187...), so the sampler's 60 divisor scales that sum down.
fn biome_weight(x_offset: i32, z_offset: i32) -> f32 {
    let distance_squared = (x_offset * x_offset + z_offset * z_offset) as f32;
    (10.0 / (distance_squared + 0.2).sqrt()) / 22.0
}

/// The Java `the_bumblezone:biome_function` density term at block column
/// `(x, z)`: the 5x5 window of biome depths around the column's quart cell,
/// each weighted by [`biome_weight`] and blended toward the centre biome by
/// its weight modifier, divided by 60. The port's own [`biome_index`] answers
/// the biome at a quart, so the term follows the carried biome model.
#[must_use]
pub fn biome_function(x: i32, z: i32, seed: i64) -> f64 {
    let quart = [x >> 2, 40, z >> 2];
    let center = biome_terrain(biome_index(quart, seed));
    let mut total = 0.0f32;
    for x_offset in -BIOME_INFLUENCE_RADIUS..=BIOME_INFLUENCE_RADIUS {
        for z_offset in -BIOME_INFLUENCE_RADIUS..=BIOME_INFLUENCE_RADIUS {
            let cell = [quart[0] + x_offset, quart[1], quart[2] + z_offset];
            let mut depth = biome_terrain(biome_index(cell, seed)).depth;
            let weight = biome_weight(x_offset, z_offset);
            if depth != center.depth {
                depth += center.weight_modifier * (center.depth - depth);
            }
            total += depth * weight;
        }
    }
    f64::from(total / BIOME_INFLUENCE_DIVISOR)
}

// Index groups the artefact's biome tags select from (see biome_contract.json).
const PILLARS: [u16; 2] = [0, 3]; // tags/worldgen/biome/pillars.json
const BLOBS: [u16; 3] = [5, 0, 1]; // blob_biomes.json + the hive_wall filler
const RARE_BLOBS: [u16; 3] = [6, 7, 8]; // rare_blob_biomes.json
const POLLINATED: [u16; 2] = [3, 2]; // tags/worldgen/biome/pollinated.json
const SUGAR_WATER: u16 = 4; // tags/worldgen/biome/sugar_water.json

// Independent salts keep each layer's random field uncorrelated. Values are
// arbitrary odd 64-bit constants; only their distinctness matters.
const SALT_BASE: u64 = 0x9E37_79B9_7F4A_7C15;
const SALT_PILLAR: u64 = 0xBF58_476D_1CE4_E5B9;
const SALT_BLOB: u64 = 0x94D0_49BB_1331_11EB;
const SALT_FIELD: u64 = 0xD1B5_4A32_D192_ED03;
const SALT_SUGAR: u64 = 0x27D4_EB2F_165A_4507;
const SALT_RARE: u64 = 0x5851_F42D_4C95_7F2D;

/// A stable hash of one layer's cell and seed. SplitMix-style mixing gives a
/// well-distributed field without any dependency (R9 forbids one).
fn cell_hash(cell: [i32; 3], seed: i64, salt: u64) -> u64 {
    let mut hash = (seed as u64) ^ salt;
    for (axis, coordinate) in cell.iter().enumerate() {
        hash = hash.wrapping_mul(SALT_BASE)
            ^ ((*coordinate as u64)
                .wrapping_add(axis as u64)
                .wrapping_mul(SALT_PILLAR));
    }
    // SplitMix64 finalizer: avalanches the low bits so `% 100` and `% group`
    // are uniform for neighbouring cells instead of inheriting their pattern.
    hash ^= hash >> 30;
    hash = hash.wrapping_mul(SALT_PILLAR);
    hash ^= hash >> 27;
    hash = hash.wrapping_mul(SALT_BLOB);
    hash ^ (hash >> 31)
}

/// Pick one index from a layer's tag group, deterministic for a cell and seed.
fn pick(group: &[u16], quart: [i32; 3], seed: i64, salt: u64) -> u16 {
    group[usize::try_from(cell_hash(quart, seed, salt) % group.len() as u64)
        .expect("a modulo by a non-empty group fits usize")]
}

/// The biome index a quart cell gets from the registered source. Each branch
/// is one `BzBiomeSource` layer family, composed in the jar's order and settled
/// by the merge layer's priority. Pure and stateless, so a seed and cell always
/// answer the same biome; no game handle reaches this function.
#[must_use]
pub fn biome_index(quart: [i32; 3], seed: i64) -> u16 {
    let [x, y, z] = quart;
    // BzBiomePollinatedFieldsLayer: broad, flat fields.
    if cell_hash([x >> 5, 0, z >> 5], seed, SALT_FIELD) % 100 < 22 {
        return POLLINATED[1];
    }
    // BzBiomeBlobLayer: its rare blobs are a sparser, larger overlay.
    if cell_hash([x >> 4, y >> 3, z >> 4], seed, SALT_RARE) % 100 < 12 {
        return pick(&RARE_BLOBS, quart, seed, SALT_RARE ^ SALT_BASE);
    }
    let blob = cell_hash([x >> 3, y >> 2, z >> 3], seed, SALT_BLOB);
    if blob % 100 < 24 {
        return pick(&BLOBS, quart, seed, SALT_PILLAR);
    }
    // BzBiomePillarLayer, zoomed by BzBiomeScaleLayer; pollinated pillars split off.
    let pillar = cell_hash([x >> 2, y >> 3, z >> 2], seed, SALT_PILLAR);
    if pillar % 100 < 32 {
        return if pillar.is_multiple_of(3) {
            pick(&POLLINATED, quart, seed, SALT_FIELD)
        } else {
            pick(&PILLARS, quart, seed, SALT_BLOB)
        };
    }
    // Sugar-water floor, low in the column.
    if cell_hash([x >> 2, y, z >> 2], seed, SALT_SUGAR) % 100 < 18 {
        return SUGAR_WATER;
    }
    // BzBiomeLayer base: the dimension's main biome dominates.
    PILLARS[0]
}

/// The spawner readout for one biome, from the compiled value contract. Each
/// non-empty category prints its name, summed weight and entry count. The
/// fail-capable in-game leg parses those numbers from the game-side reply.
#[must_use]
pub fn spawners_line(biome: &str) -> String {
    let Some((_, categories)) = spawner_data::SPAWNERS.iter().find(|(id, _)| *id == biome) else {
        return format!("{biome} spawns: unknown biome");
    };
    let mut line = format!("{biome} spawns:");
    for category in SPAWN_CATEGORIES {
        if let Some((_, entries)) = categories.iter().find(|(name, _)| *name == category) {
            let weight: u32 = entries.iter().map(|entry| entry.weight).sum();
            line.push_str(&format!(
                " {category} weight={weight} ({} entries)",
                entries.len()
            ));
        }
    }
    line
}

/// Feature types this port can actually place today: the jar's
/// `beehive_beeswax_boundaries`, whose Java body writes only the mod's own
/// boundary wax and needs nothing else the port has not carried. Every other
/// configured feature the jar's biomes reference needs a custom `FeatureType`
/// whose Java body places blocks, fluids, entities or NBT templates the port
/// does not carry. The readout prints the count of entries it carries.
pub const CARRIED_TYPES: [&str; 1] = ["the_bumblezone:beehive_beeswax_boundaries"];

/// The boundary rows the jar's `beehive_beeswax_boundaries` feature writes, in
/// its draw order: the ceiling run top-down, then the floor run bottom-up, each
/// `(y, diff)` with `diff` the distance from the level edge the jar tests
/// (`maxY - y` for the ceiling, `y - minY` for the floor).
#[must_use]
pub fn wax_boundary_layers(min_y: i32, max_y: i32) -> Vec<(i32, i32)> {
    let mut rows = Vec::with_capacity(13);
    for y in (max_y - 5..=max_y).rev() {
        rows.push((y, max_y + 1 - y));
    }
    for y in min_y..=min_y + 6 {
        rows.push((y, y - min_y));
    }
    rows
}

/// The jar's per-row rule: `None` when a row is always filled (`diff <= 4`),
/// `Some(threshold)` when it fills only rows whose draw is above the threshold
/// (`(diff - 4) / 3f < nextFloat()`).
#[must_use]
pub fn wax_layer_threshold(diff: i32) -> Option<f32> {
    (diff > 4).then(|| (diff - 4) as f32 / 3.0)
}

/// The feature readout for one biome, from the compiled value contract: the
/// jar's decoration-step entry count, the steps that hold entries, the carver
/// count, the distinct configured types (and how many are carried) and each
/// carried placed id with its step. The fail-capable in-game leg parses these
/// numbers from the game-side reply.
#[must_use]
pub fn features_line(biome: &str) -> String {
    let Some(list) = feature_data::BIOME_FEATURES
        .iter()
        .find(|list| list.biome == biome)
    else {
        return format!("{biome} features: unknown biome");
    };
    let mut steps: Vec<u8> = Vec::new();
    let mut ids: Vec<&str> = Vec::new();
    let mut kinds: Vec<&str> = Vec::new();
    for entry in list.entries {
        if !steps.contains(&entry.step) {
            steps.push(entry.step);
        }
        if !ids.contains(&entry.id) {
            ids.push(entry.id);
        }
        if !kinds.contains(&entry.kind) {
            kinds.push(entry.kind);
        }
    }
    let steps = if steps.is_empty() {
        "none".to_owned()
    } else {
        steps
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(",")
    };
    let carried = list
        .entries
        .iter()
        .filter(|entry| CARRIED_TYPES.contains(&entry.kind))
        .count();
    let mut line = format!(
        "{biome} features: {} entries in steps {steps}; carvers {}; {} placed ids -> {} types ({carried} carried)",
        list.entries.len(),
        list.carvers,
        ids.len(),
        kinds.len()
    );
    let mut carried_ids: Vec<(&str, u8)> = Vec::new();
    for entry in list.entries {
        if CARRIED_TYPES.contains(&entry.kind) && !carried_ids.contains(&(entry.id, entry.step)) {
            carried_ids.push((entry.id, entry.step));
        }
    }
    for (id, step) in carried_ids {
        line.push_str(&format!("; carried {id} (step {step})"));
    }
    line
}

/// The compiled climate/effects row for one biome, if the contract has one.
fn attributes(biome: &str) -> Option<&'static attribute_data::BiomeAttributes> {
    attribute_data::BIOME_ATTRIBUTES
        .iter()
        .find(|row| row.biome == biome)
}

/// The biome readout for one biome: the climate, effects and colour values the
/// 26.3 decoder reads, compiled from the jar by `tools/attribute_contract.py`.
/// An unknown biome is refused with its own text. The fail-capable in-game leg
/// parses this exact line.
#[must_use]
pub fn biome_line(biome: &str) -> String {
    let Some(values) = attributes(biome) else {
        return format!("{biome} biome: unknown biome");
    };
    format!(
        "{biome} biome: temperature={} downfall={} sky={} fog={} water={} water_fog={} foliage={} grass={}",
        values.temperature,
        values.downfall,
        values.sky,
        values.fog,
        values.water,
        values.water_fog,
        values.foliage,
        values.grass
    )
}

/// The spawn-cost overlay for one biome: the jar's per-entity entries, which
/// 26.3 reads from the `natural_mob_spawns` argument. Empty for most biomes.
#[must_use]
pub fn costs_line(biome: &str) -> String {
    let Some(values) = attributes(biome) else {
        return format!("{biome} costs: unknown biome");
    };
    let mut line = format!("{biome} costs: {} entries", values.spawn_costs.len());
    for cost in values.spawn_costs {
        line.push_str(&format!(
            "; {} budget={} charge={}",
            cost.entity, cost.energy_budget, cost.charge
        ));
    }
    line
}

/// The tag id without its optional leading `#` and surrounding space, as the
/// game accepts it (`LevelRef::biome_in_tag` strips the `#` itself).
fn tag_id(tag: &str) -> &str {
    let tag = tag.trim();
    tag.strip_prefix('#').unwrap_or(tag)
}

/// Whether a carried biome tag names `biome`, from the compiled contract. The
/// tag may be written with or without its leading `#`, as the game accepts it;
/// a tag no pack defines holds nothing (`false`), the game's own rule.
#[cfg(test)]
#[must_use]
pub fn biome_in_tag(biome: &str, tag: &str) -> bool {
    let tag = tag_id(tag);
    tag_data::BIOME_TAGS
        .iter()
        .find(|row| row.tag == tag)
        .is_some_and(|row| row.members.contains(&biome))
}

/// The biome-tag readout for one biome and one tag, as the game's tag tables
/// answered it (`LevelRef::biome_in_tag`): the tag canonically with its `#`,
/// then the membership or the refusal. The fail-capable in-game leg parses
/// this exact line.
#[must_use]
pub fn biome_tag_line(biome: &str, tag: &str, member: Result<bool, DecodeGap>) -> String {
    let tag = format!("#{}", tag_id(tag));
    match member {
        Ok(member) => format!("{biome} in {tag}: {member}"),
        Err(gap) => format!("{biome} in {tag}: {}", gap.text()),
    }
}

/// What the game's decoded biome table holds for one biome, in plain values:
/// the climate `BiomeProperties` carries and the colours `BiomeEffects`
/// carries. `lib.rs` fills it from the host's `biome_properties`/`biome_effects`
/// reads; keeping it plain keeps `mod_api` types out of this file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DecodedBiome {
    pub temperature: f32,
    pub downfall: f32,
    pub has_precipitation: bool,
    pub frozen: bool,
    pub sky: Option<u32>,
    pub fog: Option<u32>,
    pub water: u32,
    pub water_fog: u32,
}

/// Why the game's decoded view answered nothing for a biome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeGap {
    /// No open level for the Bumblezone dimension (a stale or absent world).
    LevelUnavailable,
    /// The level's biome table has no such biome (an id no data pack defines).
    UnknownBiome,
}

impl DecodeGap {
    /// The refusal text the readout prints after the biome id.
    #[must_use]
    pub fn text(self) -> &'static str {
        match self {
            Self::LevelUnavailable => "level unavailable",
            Self::UnknownBiome => "unknown biome",
        }
    }
}

/// One spawn entry as the game's decoded biome table holds it: the 26.3
/// decoder's reading of one `natural_mob_spawns` entry. `constant` is true for
/// a fixed count (sampling draws nothing), false for a uniform range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedSpawnEntry {
    pub entity: String,
    pub weight: u32,
    pub min: u32,
    pub max: u32,
    pub constant: bool,
}

/// One spawn category as the game's decoded biome table holds it: the
/// category name and its entries in the biome file's order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedSpawnCategory {
    pub category: String,
    pub entries: Vec<DecodedSpawnEntry>,
}

/// The count text of one decoded entry: a range keeps both bounds (`1..=1`
/// included, so a range is never mistaken for a constant), a constant prints
/// its one number.
fn count_text(entry: &DecodedSpawnEntry) -> String {
    if entry.constant {
        entry.min.to_string()
    } else {
        format!("{}..={}", entry.min, entry.max)
    }
}

/// The decoded spawner readout for one biome: what the 26.3 decoder
/// (`BiomeInfo::from_json`) holds in `BiomeInfo.spawns` after reading the
/// authored biome JSON, as the level's biome table answers it. Every category
/// the file declares prints (an empty one as `weight=0 (0 entries)`), then each
/// entry's weight and count. This is the game's own reading, not this port's
/// compiled contract (`spawners_line`).
#[must_use]
pub fn spawners_decoded_line(
    biome: &str,
    decoded: Result<Vec<DecodedSpawnCategory>, DecodeGap>,
) -> String {
    let categories = match decoded {
        Ok(categories) => categories,
        Err(gap) => return format!("{biome} spawns decoded: {}", gap.text()),
    };
    let mut line = format!("{biome} spawns decoded:");
    for category in &categories {
        let weight: u32 = category.entries.iter().map(|entry| entry.weight).sum();
        line.push_str(&format!(
            " {} weight={weight} ({} entries)",
            category.category,
            category.entries.len()
        ));
        if category.entries.is_empty() {
            continue;
        }
        let mut entries: Vec<String> = Vec::new();
        for entry in &category.entries {
            entries.push(format!(
                "{} weight={} count={}",
                entry.entity,
                entry.weight,
                count_text(entry)
            ));
        }
        line.push_str(&format!(" [{}]", entries.join("; ")));
    }
    line
}

/// A colour as the decoded readout prints it: decimal, or `none` for an
/// omitted declaration (`BiomeEffects.sky`/`fog` preserve omission).
fn colour(value: Option<u32>) -> String {
    value.map_or_else(|| "none".to_owned(), |value| value.to_string())
}

/// The decoded readout for one biome: what the 26.3 decoder
/// (`BiomeInfo::from_json`) holds after reading the authored biome JSON, not
/// this port's compiled contract. The palette colours (grass/foliage/dry
/// foliage) are not in `BiomeEffects` and stay out:
/// `blocked(no-headless-client-meshing)`.
#[must_use]
pub fn decoded_line(biome: &str, decoded: Result<DecodedBiome, DecodeGap>) -> String {
    match decoded {
        Ok(decoded) => format!(
            "{biome} decoded: temperature={} downfall={} sky={} fog={} water={} water_fog={} precipitation={} frozen={}",
            decoded.temperature,
            decoded.downfall,
            colour(decoded.sky),
            colour(decoded.fog),
            decoded.water,
            decoded.water_fog,
            decoded.has_precipitation,
            decoded.frozen
        ),
        Err(gap) => format!("{biome} decoded: {}", gap.text()),
    }
}

/// The structure type id the jar's `hive_temple.json` names: its Java class is
/// `GenericOptimizedStructure`, and this port registers a Rust type under the
/// same id, so the carried declaration keeps its `type`.
pub const STRUCTURE_TYPE_ID: &str = "the_bumblezone:generic_optimized_structure";

/// The second Java structure type the jar declares: `honey_cave_room` is its
/// own class, so this port registers a Rust type under the same id.
pub const HONEY_CAVE_ROOM_TYPE_ID: &str = "the_bumblezone:honey_cave_room";

/// One material of the regenerated temple, in plain names: the glue maps it to
/// a host `BlockKey`, so no `mod_api` type lives in this file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TempleMaterial {
    /// `minecraft:honey_block`, the temple's shell.
    HoneyBlock,
    /// `minecraft:honeycomb_block`, its floor and pillars.
    HoneycombBlock,
    /// The red pillar trigger.
    RedGlass,
    /// The orange pillar trigger.
    OrangeGlass,
    /// The yellow pillar trigger.
    YellowGlass,
}

impl TempleMaterial {
    /// The jar processor's trigger block, for the three glass placeholders.
    #[must_use]
    pub fn trigger(self) -> Option<&'static str> {
        match self {
            Self::RedGlass => Some("minecraft:red_stained_glass"),
            Self::OrangeGlass => Some("minecraft:orange_stained_glass"),
            Self::YellowGlass => Some("minecraft:yellow_stained_glass"),
            Self::HoneyBlock | Self::HoneycombBlock => None,
        }
    }
}

/// One block of the regenerated temple, in absolute level coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TempleBlock {
    pub pos: [i32; 3],
    pub material: TempleMaterial,
}

/// The temple's footprint: thirteen wide and deep, five tall.
pub const TEMPLE_SIZE: [i32; 3] = [13, 5, 13];

/// The stained-glass placeholders of the temple, in the order their pillar
/// lengths draw from the layout's own stream: the roof's centre and diagonals,
/// then one window per wall. Each is the trigger of one carried
/// `pillar_processor` row, and each becomes a downward pillar of
/// `honeycomb_block` exactly as that processor describes (direction `down`,
/// a uniform length inside its range).
const TEMPLE_MARKERS: [([i32; 3], TempleMaterial); 10] = [
    ([6, 4, 6], TempleMaterial::RedGlass),
    ([3, 4, 3], TempleMaterial::OrangeGlass),
    ([9, 4, 9], TempleMaterial::OrangeGlass),
    ([3, 4, 9], TempleMaterial::YellowGlass),
    ([9, 4, 3], TempleMaterial::YellowGlass),
    ([0, 2, 6], TempleMaterial::RedGlass),
    ([12, 2, 6], TempleMaterial::RedGlass),
    ([6, 2, 12], TempleMaterial::OrangeGlass),
    ([3, 2, 0], TempleMaterial::YellowGlass),
    ([9, 2, 0], TempleMaterial::YellowGlass),
];

/// SplitMix64: one step of a deterministic stream. The layout draws from this
/// instead of the game's random so a saved seed rebuilds the temple exactly.
fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The pillar length range of one marker's carried `pillar_processor` row.
fn pillar_range(material: TempleMaterial) -> (i32, i32) {
    let Some(trigger) = material.trigger() else {
        return (0, 0);
    };
    structure_data::PILLAR_PROCESSORS
        .iter()
        .find(|row| row.trigger == trigger)
        .map_or((0, 0), |row| (row.min, row.max))
}

/// The regenerated hive temple at `origin`: a 13x13 honeycomb floor, honey
/// walls with a doorway, a honey roof, and one downward honeycomb pillar under
/// each stained-glass marker of the jar's `pillar_processor` rows.
///
/// The jar's own 37x33x21 template is ARR art and is not carried (the port's
/// provenance gate forbids any jar byte); this is the port's clean-room
/// equivalent, built from the template's measured census (size and block mix
/// recorded in `tools/structure_contract.json`) with a layout of its own. The
/// pillar lengths are the only random part and draw from `seed` alone.
#[must_use]
pub fn hive_temple(origin: [i32; 3], seed: u64) -> Vec<TempleBlock> {
    let mut blocks = Vec::new();
    let mut put = |rel: [i32; 3], material: TempleMaterial| {
        blocks.push(TempleBlock {
            pos: [origin[0] + rel[0], origin[1] + rel[1], origin[2] + rel[2]],
            material,
        });
    };
    let [width, _, depth] = TEMPLE_SIZE;
    for x in 0..width {
        for z in 0..depth {
            put([x, 0, z], TempleMaterial::HoneycombBlock);
        }
    }
    for y in 1..=3 {
        for x in 0..width {
            for z in 0..depth {
                let edge = x == 0 || x == width - 1 || z == 0 || z == depth - 1;
                // The south wall's doorway stays open two blocks high.
                if !edge || (z == 0 && x == 6 && y <= 2) {
                    continue;
                }
                put([x, y, z], TempleMaterial::HoneyBlock);
            }
        }
    }
    for x in 0..width {
        for z in 0..depth {
            put([x, 4, z], TempleMaterial::HoneyBlock);
        }
    }
    let mut state = seed;
    for (rel, material) in TEMPLE_MARKERS {
        let (min, max) = pillar_range(material);
        if max < min {
            continue;
        }
        let span = (max - min + 1) as u64;
        let length = min + (splitmix64(&mut state) % span) as i32;
        // `pillar_length` is the pillar's own length: the marker is its first
        // block and the rest go below it.
        for dy in 0..length {
            let y = rel[1] - dy;
            // The floor is the temple's bottom: the jar's pillar processor
            // reaches into the terrain, which the air dimension has none of.
            if y < 1 {
                break;
            }
            put([rel[0], y, rel[2]], TempleMaterial::HoneycombBlock);
        }
    }
    blocks
}

/// The structure readout for one carried structure: its declaration values, or
/// the refusal. The fail-capable in-game leg parses this exact line.
#[must_use]
pub fn structure_line(id: &str) -> String {
    let Some(row) = structure_data::STRUCTURES.iter().find(|row| row.id == id) else {
        return format!("{id} structure: unknown structure");
    };
    let start_height = match row.start_height {
        structure_data::StartHeight::Absolute(value) => format!("absolute {value}"),
        structure_data::StartHeight::Uniform { min, max } => format!("uniform {min}..={max}"),
    };
    format!(
        "{} structure: type {} | start_pool {} | biomes #{} | size {} | step {} | start_height {}",
        row.id, row.ty, row.start_pool, row.biomes, row.size, row.step, start_height
    )
}

/// The `has_structure` biome tag a carried structure names, if this port
/// carries its row.
#[must_use]
pub fn structure_tag(id: &str) -> Option<&'static str> {
    let row = structure_data::STRUCTURES.iter().find(|row| row.id == id)?;
    structure_data::HAS_STRUCTURE_TAGS
        .iter()
        .find(|(tag, _)| *tag == row.biomes)
        .map(|(tag, _)| *tag)
}

/// The carried structure id one start pool belongs to: a structure JSON's own
/// `start_pool` is unique, so it identifies the declaration a mod type serves.
#[must_use]
pub fn structure_id_for_pool(pool: &str) -> Option<&'static str> {
    structure_data::STRUCTURES
        .iter()
        .find(|row| row.start_pool == pool)
        .map(|row| row.id)
}

/// A carried structure id, canonicalised: the saved piece stores it as text.
#[must_use]
pub fn structure_id(id: &str) -> Option<&'static str> {
    structure_data::STRUCTURES
        .iter()
        .find(|row| row.id == id)
        .map(|row| row.id)
}

/// The measured census box of one carried structure's primary template.
#[must_use]
pub fn structure_template_size(id: &str) -> Option<[i32; 3]> {
    structure_data::STRUCTURES
        .iter()
        .find(|row| row.id == id)
        .map(|row| row.template_size)
}

/// The jar's `project_start_to_heightmap` for one carried structure.
#[must_use]
pub fn structure_project_heightmap(id: &str) -> Option<&'static str> {
    structure_data::STRUCTURES
        .iter()
        .find(|row| row.id == id)
        .and_then(|row| row.project_start_to_heightmap)
}

/// The biome-tag row of the structure readout, as the game's tag tables
/// answered it (`LevelRef::biome_in_tag`): the tag canonically with its `#`,
/// then each carried biome's membership (`unknown` when the game has no
/// answer), and how many answered.
#[must_use]
pub fn structure_tag_line(tag: &str, answers: &[(&str, Option<bool>)]) -> String {
    let mut line = format!("#{}:", tag.trim_start_matches('#'));
    let mut known = 0;
    for (biome, answer) in answers {
        match answer {
            Some(member) => {
                line.push_str(&format!(" {biome}={member}"));
                known += 1;
            }
            None => line.push_str(&format!(" {biome}=unknown")),
        }
    }
    line.push_str(&format!(" ({known} of {})", answers.len()));
    line
}

/// The material slot of one regenerated structure block. The layout names a
/// slot; the glue resolves it to a host block key per structure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    /// The census's dominant solid.
    Primary,
    /// The second material.
    Secondary,
    /// The accent.
    Accent,
}

/// One block of a regenerated structure layout, in absolute level coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StructureBlock {
    pub pos: [i32; 3],
    pub kind: BlockKind,
}

/// The layout family of one carried structure, chosen from its template's
/// measured shape (the census in `tools/structure_contract.json`): the port's
/// own clean-room design, not a copy of the jar template.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutShape {
    /// A hull, a deck and a mast.
    Ship,
    /// A walled hut with a roof.
    House,
    /// An open yard with a back wall and rail lines.
    Range,
    /// A tiled dance floor with a light ring.
    DanceFloor,
    /// A round basin with a central column.
    Fountain,
    /// A fenced pen with a shed.
    Ranch,
    /// A standing stone on a plinth.
    Monolith,
    /// A stepped pyramid with a spear.
    Shrine,
    /// A climbing trail of platforms.
    Parkour,
    /// A hollow underground room with honey piles.
    CaveRoom,
    /// A hollow tower: a perimeter shell, a floor every eight levels, a shaft.
    Tower,
    /// A walled grid: a floor, a perimeter wall and internal walls with doors.
    Maze,
    /// A trunk with a layered canopy over a root floor.
    Grove,
    /// A walled yard with a gate, corner posts and a central dais.
    Arena,
}

/// One regenerated layout's design: its shape and the three material slots as
/// plain block ids. The glue resolves the ids through the host registry.
pub struct LayoutSpec {
    pub id: &'static str,
    pub shape: LayoutShape,
    pub primary: &'static str,
    pub secondary: &'static str,
    pub accent: &'static str,
}

/// The port's regenerated layouts, one per carried structure except
/// `hive_temple`, whose layout is [`hive_temple`] itself. Materials are this
/// port's own vanilla choices; the box each layout fills is the primary
/// template's measured census size in `structure_data::StructureRow`.
pub const LAYOUTS: &[LayoutSpec] = &[
    LayoutSpec {
        id: "the_bumblezone:pirate_ship",
        shape: LayoutShape::Ship,
        primary: "minecraft:honeycomb_block",
        secondary: "minecraft:honey_block",
        accent: "minecraft:oak_log",
    },
    LayoutSpec {
        id: "the_bumblezone:bee_house",
        shape: LayoutShape::House,
        primary: "minecraft:yellow_wool",
        secondary: "minecraft:brown_wool",
        accent: "minecraft:white_wool",
    },
    LayoutSpec {
        id: "the_bumblezone:cannon_range",
        shape: LayoutShape::Range,
        primary: "minecraft:honey_block",
        secondary: "minecraft:honeycomb_block",
        accent: "minecraft:rail",
    },
    LayoutSpec {
        id: "the_bumblezone:dance_floor",
        shape: LayoutShape::DanceFloor,
        primary: "minecraft:black_concrete",
        secondary: "minecraft:honey_block",
        accent: "minecraft:yellow_stained_glass",
    },
    LayoutSpec {
        id: "the_bumblezone:honey_fountain",
        shape: LayoutShape::Fountain,
        primary: "minecraft:honeycomb_block",
        secondary: "minecraft:honey_block",
        accent: "minecraft:glowstone",
    },
    LayoutSpec {
        id: "the_bumblezone:honey_slime_ranch",
        shape: LayoutShape::Ranch,
        primary: "minecraft:honeycomb_block",
        secondary: "minecraft:bamboo_planks",
        accent: "minecraft:bamboo_block",
    },
    LayoutSpec {
        id: "the_bumblezone:ice_monolith",
        shape: LayoutShape::Monolith,
        primary: "minecraft:ice",
        secondary: "minecraft:snow_block",
        accent: "minecraft:amethyst_block",
    },
    LayoutSpec {
        id: "the_bumblezone:stinger_spear_shrine",
        shape: LayoutShape::Shrine,
        primary: "minecraft:honeycomb_block",
        secondary: "minecraft:honey_block",
        accent: "minecraft:yellow_stained_glass",
    },
    LayoutSpec {
        id: "the_bumblezone:candle_parkour",
        shape: LayoutShape::Parkour,
        primary: "minecraft:polished_andesite",
        secondary: "minecraft:honeycomb_block",
        accent: "minecraft:glowstone",
    },
    LayoutSpec {
        id: "the_bumblezone:honey_cave_room",
        shape: LayoutShape::CaveRoom,
        primary: "minecraft:honeycomb_block",
        secondary: "minecraft:honey_block",
        accent: "minecraft:moss_block",
    },
    LayoutSpec {
        id: "the_bumblezone:ancient_hoops",
        shape: LayoutShape::Arena,
        primary: "minecraft:polished_blackstone",
        secondary: "minecraft:chiseled_polished_blackstone",
        accent: "minecraft:gilded_blackstone",
    },
    LayoutSpec {
        id: "the_bumblezone:ancient_shrine",
        shape: LayoutShape::Shrine,
        primary: "minecraft:deepslate_tiles",
        secondary: "minecraft:polished_deepslate",
        accent: "minecraft:amethyst_block",
    },
    LayoutSpec {
        id: "the_bumblezone:battle_cubes",
        shape: LayoutShape::Arena,
        primary: "minecraft:red_concrete",
        secondary: "minecraft:blue_concrete",
        accent: "minecraft:glowstone",
    },
    LayoutSpec {
        id: "the_bumblezone:bumbling_beepartments",
        shape: LayoutShape::Tower,
        primary: "minecraft:honeycomb_block",
        secondary: "minecraft:honey_block",
        accent: "minecraft:yellow_stained_glass",
    },
    LayoutSpec {
        id: "the_bumblezone:cell_maze",
        shape: LayoutShape::Maze,
        primary: "minecraft:polished_blackstone_bricks",
        secondary: "minecraft:blackstone",
        accent: "minecraft:glowstone",
    },
    LayoutSpec {
        id: "the_bumblezone:cherry_veteran_tree",
        shape: LayoutShape::Grove,
        primary: "minecraft:cherry_log",
        secondary: "minecraft:grass_block",
        accent: "minecraft:cherry_leaves",
    },
    LayoutSpec {
        id: "the_bumblezone:gazebuzz_cluster",
        shape: LayoutShape::Tower,
        primary: "minecraft:honeycomb_block",
        secondary: "minecraft:honey_block",
        accent: "minecraft:glowstone",
    },
    LayoutSpec {
        id: "the_bumblezone:goliath_honey_fountain",
        shape: LayoutShape::Fountain,
        primary: "minecraft:honeycomb_block",
        secondary: "minecraft:honey_block",
        accent: "minecraft:glowstone",
    },
    LayoutSpec {
        id: "the_bumblezone:hanging_garden",
        shape: LayoutShape::Grove,
        primary: "minecraft:moss_block",
        secondary: "minecraft:oak_log",
        accent: "minecraft:flowering_azalea_leaves",
    },
    LayoutSpec {
        id: "the_bumblezone:honitel",
        shape: LayoutShape::Tower,
        primary: "minecraft:honeycomb_block",
        secondary: "minecraft:honey_block",
        accent: "minecraft:red_stained_glass",
    },
    LayoutSpec {
        id: "the_bumblezone:mite_fortress",
        shape: LayoutShape::Tower,
        primary: "minecraft:cobbled_deepslate",
        secondary: "minecraft:deepslate",
        accent: "minecraft:glowstone",
    },
    LayoutSpec {
        id: "the_bumblezone:overgrown_flower",
        shape: LayoutShape::Grove,
        primary: "minecraft:moss_block",
        secondary: "minecraft:grass_block",
        accent: "minecraft:magenta_wool",
    },
    LayoutSpec {
        id: "the_bumblezone:phantasm_aviary",
        shape: LayoutShape::Tower,
        primary: "minecraft:white_wool",
        secondary: "minecraft:light_gray_wool",
        accent: "minecraft:glass",
    },
    LayoutSpec {
        id: "the_bumblezone:pollinated_stream",
        shape: LayoutShape::Grove,
        primary: "minecraft:moss_block",
        secondary: "minecraft:grass_block",
        accent: "minecraft:light_blue_stained_glass",
    },
    LayoutSpec {
        id: "the_bumblezone:sempiternal_sanctum_blue",
        shape: LayoutShape::Tower,
        primary: "minecraft:blue_concrete",
        secondary: "minecraft:honeycomb_block",
        accent: "minecraft:honey_block",
    },
    LayoutSpec {
        id: "the_bumblezone:sempiternal_sanctum_green",
        shape: LayoutShape::Tower,
        primary: "minecraft:green_concrete",
        secondary: "minecraft:honeycomb_block",
        accent: "minecraft:honey_block",
    },
    LayoutSpec {
        id: "the_bumblezone:sempiternal_sanctum_purple",
        shape: LayoutShape::Tower,
        primary: "minecraft:purple_concrete",
        secondary: "minecraft:honeycomb_block",
        accent: "minecraft:honey_block",
    },
    LayoutSpec {
        id: "the_bumblezone:sempiternal_sanctum_red",
        shape: LayoutShape::Tower,
        primary: "minecraft:red_concrete",
        secondary: "minecraft:honeycomb_block",
        accent: "minecraft:honey_block",
    },
    LayoutSpec {
        id: "the_bumblezone:sempiternal_sanctum_white",
        shape: LayoutShape::Tower,
        primary: "minecraft:white_concrete",
        secondary: "minecraft:honeycomb_block",
        accent: "minecraft:honey_block",
    },
    LayoutSpec {
        id: "the_bumblezone:sempiternal_sanctum_yellow",
        shape: LayoutShape::Tower,
        primary: "minecraft:yellow_concrete",
        secondary: "minecraft:honeycomb_block",
        accent: "minecraft:honey_block",
    },
    LayoutSpec {
        id: "the_bumblezone:subway",
        shape: LayoutShape::Maze,
        primary: "minecraft:stone_bricks",
        secondary: "minecraft:andesite",
        accent: "minecraft:redstone_lamp",
    },
    LayoutSpec {
        id: "the_bumblezone:throne_pillar",
        shape: LayoutShape::Tower,
        primary: "minecraft:quartz_block",
        secondary: "minecraft:chiseled_quartz_block",
        accent: "minecraft:gold_block",
    },
];

/// The layout design of one carried structure, if the port regenerates it.
#[must_use]
pub fn layout_spec(id: &str) -> Option<&'static LayoutSpec> {
    LAYOUTS.iter().find(|spec| spec.id == id)
}

/// Builds one layout inside the template's measured box. A block outside the
/// box is dropped, so a shape can never write past its census footprint.
struct LayoutBuilder {
    origin: [i32; 3],
    size: [i32; 3],
    seed: u64,
    blocks: Vec<StructureBlock>,
}

impl LayoutBuilder {
    fn new(origin: [i32; 3], size: [i32; 3], seed: u64) -> Self {
        Self {
            origin,
            size,
            seed,
            blocks: Vec::new(),
        }
    }

    fn put(&mut self, rel: [i32; 3], kind: BlockKind) {
        let inside = (0..3).all(|axis| rel[axis] >= 0 && rel[axis] < self.size[axis]);
        if !inside {
            return;
        }
        let [x, y, z] = rel;
        let pos = [self.origin[0] + x, self.origin[1] + y, self.origin[2] + z];
        self.blocks.push(StructureBlock { pos, kind });
    }

    /// One deterministic draw from the layout's own stream (the piece's saved
    /// seed), never the game's random.
    fn next(&mut self) -> u64 {
        splitmix64(&mut self.seed)
    }

    fn finish(self) -> Vec<StructureBlock> {
        self.blocks
    }
}

/// A hull with a deck, railings and a mast.
fn ship(b: &mut LayoutBuilder) {
    let [width, height, depth] = b.size;
    for y in 0..=4 {
        for x in 0..width {
            for z in 0..depth {
                if x == 0 || x == width - 1 || z == 0 || z == depth - 1 {
                    b.put([x, y, z], BlockKind::Primary);
                }
            }
        }
    }
    // The keel spine keeps the hull's centre column solid for the whole height.
    for z in 2..depth - 2 {
        for y in 0..=4 {
            b.put([width / 2, y, z], BlockKind::Primary);
        }
    }
    for x in 0..width {
        for z in 0..depth {
            b.put([x, 5, z], BlockKind::Secondary);
            if x == 0 || x == width - 1 || z == 0 || z == depth - 1 {
                b.put([x, 6, z], BlockKind::Secondary);
            }
        }
    }
    let (mx, mz) = (width / 2, depth / 2);
    for y in 7..=height - 3 {
        b.put([mx, y, mz], BlockKind::Accent);
    }
    for x in mx - 3..=mx + 3 {
        b.put([x, height - 10, mz], BlockKind::Accent);
    }
    for x in mx - 1..=mx + 1 {
        for z in mz - 1..=mz + 1 {
            b.put([x, height - 4, z], BlockKind::Accent);
        }
    }
}

/// A walled hut with a doorway and a stepped roof.
fn house(b: &mut LayoutBuilder) {
    let [width, _, depth] = b.size;
    for x in 0..width {
        for z in 0..depth {
            b.put([x, 0, z], BlockKind::Secondary);
            b.put([x, 5, z], BlockKind::Accent);
        }
    }
    for y in 1..=4 {
        for x in 0..width {
            for z in 0..depth {
                if x == 0 || x == width - 1 || z == 0 || z == depth - 1 {
                    let door = z == 0 && (x == width / 2 || x == width / 2 + 1) && y <= 2;
                    if !door {
                        b.put([x, y, z], BlockKind::Primary);
                    }
                }
            }
        }
    }
    for x in 2..width - 2 {
        for z in 1..depth - 1 {
            b.put([x, 6, z], BlockKind::Accent);
        }
    }
    for y in 1..=2 {
        b.put([4, y, 2], BlockKind::Accent);
        b.put([width - 4, y, 2], BlockKind::Accent);
    }
}

/// An open yard with a back wall and two rail lines.
fn range(b: &mut LayoutBuilder) {
    let [width, _, depth] = b.size;
    for x in 0..width {
        for z in 0..depth {
            b.put([x, 0, z], BlockKind::Primary);
        }
    }
    for x in 0..width {
        for y in 1..=3 {
            b.put([x, y, 0], BlockKind::Secondary);
        }
        b.put([x, 1, depth - 1], BlockKind::Secondary);
    }
    for z in 2..depth - 2 {
        b.put([4, 1, z], BlockKind::Accent);
        b.put([width - 5, 1, z], BlockKind::Accent);
    }
    for x in (6..width - 6).step_by(6) {
        b.put([x, 2, 1], BlockKind::Accent);
    }
}

/// A tiled dance floor with a light ring and a DJ stand.
fn dance_floor(b: &mut LayoutBuilder) {
    let [width, _, depth] = b.size;
    for x in 0..width {
        for z in 0..depth {
            let middle = (3..width - 3).contains(&x) && (3..depth - 3).contains(&z);
            let tile = middle && (x + z) % 2 == 0;
            let kind = if tile {
                BlockKind::Accent
            } else {
                BlockKind::Primary
            };
            b.put([x, 0, z], kind);
        }
    }
    for x in (1..width - 1).step_by(4) {
        for z in (1..depth - 1).step_by(4) {
            b.put([x, 1, z], BlockKind::Accent);
        }
    }
    for x in (2..width - 1).step_by(3) {
        b.put([x, 1, 0], BlockKind::Secondary);
        b.put([x, 1, depth - 1], BlockKind::Secondary);
    }
    for y in 1..=2 {
        b.put([width / 2, y, depth - 2], BlockKind::Secondary);
    }
}

/// A round basin with a central column.
fn fountain(b: &mut LayoutBuilder) {
    let [width, height, depth] = b.size;
    let (cx, cz) = (width / 2, depth / 2);
    let radius = width.min(depth) / 2 - 1;
    for x in 0..width {
        for z in 0..depth {
            let (dx, dz) = (x - cx, z - cz);
            let distance = dx * dx + dz * dz;
            if distance <= radius * radius {
                b.put([x, 0, z], BlockKind::Primary);
                let rim = distance > (radius - 2) * (radius - 2);
                let kind = if rim {
                    BlockKind::Primary
                } else {
                    BlockKind::Secondary
                };
                b.put([x, 1, z], kind);
            }
        }
    }
    for y in 2..=height - 4 {
        b.put([cx, y, cz], BlockKind::Primary);
    }
    for x in cx - 1..=cx + 1 {
        for z in cz - 1..=cz + 1 {
            b.put([x, height - 3, z], BlockKind::Accent);
        }
    }
}

/// A fenced pen with a shed in the corner.
fn ranch(b: &mut LayoutBuilder) {
    let [width, _, depth] = b.size;
    for x in 0..width {
        for z in 0..depth {
            b.put([x, 0, z], BlockKind::Secondary);
        }
    }
    for y in 1..=2 {
        for x in 0..width {
            let gate = x == width / 2 || x == width / 2 + 1;
            if !gate {
                b.put([x, y, 0], BlockKind::Primary);
            }
            b.put([x, y, depth - 1], BlockKind::Primary);
        }
        for z in 0..depth {
            b.put([0, y, z], BlockKind::Primary);
            b.put([width - 1, y, z], BlockKind::Primary);
        }
    }
    for x in 4..12 {
        for z in 4..10 {
            let edge = x == 4 || x == 11 || z == 4 || z == 9;
            if edge {
                for y in 1..=3 {
                    b.put([x, y, z], BlockKind::Accent);
                }
            }
            b.put([x, 4, z], BlockKind::Primary);
        }
    }
}

/// A standing stone on a plinth.
fn monolith(b: &mut LayoutBuilder) {
    let [width, height, depth] = b.size;
    let (cx, cz) = (width / 2, depth / 2);
    for x in cx - 3..=cx + 3 {
        for z in cz - 3..=cz + 3 {
            b.put([x, 0, z], BlockKind::Secondary);
            b.put([x, 1, z], BlockKind::Secondary);
        }
    }
    for y in 2..=height - 2 {
        b.put([cx, y, cz], BlockKind::Primary);
        b.put([cx - 1, y, cz], BlockKind::Primary);
        b.put([cx, y, cz - 1], BlockKind::Primary);
        if y <= height / 2 {
            b.put([cx + 1, y, cz + 1], BlockKind::Primary);
        }
    }
    for y in (4..height - 2).step_by(4) {
        b.put([cx, y, cz + 1], BlockKind::Accent);
    }
}

/// A stepped pyramid with a spear and corner posts.
fn shrine(b: &mut LayoutBuilder) {
    let [width, height, depth] = b.size;
    for level in 0..5 {
        for x in level..width - level {
            for z in level..depth - level {
                b.put([x, level, z], BlockKind::Primary);
            }
        }
    }
    for y in 5..=height - 1 {
        b.put([width / 2, y, depth / 2], BlockKind::Accent);
    }
    for y in 1..=3 {
        for (x, z) in [
            (0, 0),
            (width - 1, 0),
            (0, depth - 1),
            (width - 1, depth - 1),
        ] {
            b.put([x, y, z], BlockKind::Secondary);
        }
    }
}

/// A climbing trail of platforms up to a finish pillar.
fn parkour(b: &mut LayoutBuilder) {
    let [width, height, depth] = b.size;
    for x in 1..=4 {
        for z in 1..=4 {
            b.put([x, 0, z], BlockKind::Primary);
        }
    }
    let mut x = 5;
    let mut y = 0;
    while x + 2 < width - 2 && y + 1 < height - 1 {
        for dx in 0..3 {
            for dz in 0..3 {
                b.put([x + dx, y, 3 + dz], BlockKind::Secondary);
            }
        }
        b.put([x + 1, y + 1, 4], BlockKind::Accent);
        x += 4;
        y += 2;
    }
    for step in 1..height - 2 {
        b.put([width - 3, step, depth - 3], BlockKind::Primary);
    }
    b.put([width - 3, height - 2, depth - 3], BlockKind::Accent);
}

/// A hollow underground room with seeded honey piles.
fn cave_room(b: &mut LayoutBuilder) {
    let [width, height, depth] = b.size;
    for x in 0..width {
        for z in 0..depth {
            b.put([x, 0, z], BlockKind::Primary);
            b.put([x, height - 1, z], BlockKind::Primary);
        }
    }
    for y in 1..height - 1 {
        for x in 0..width {
            b.put([x, y, 0], BlockKind::Primary);
            b.put([x, y, depth - 1], BlockKind::Primary);
        }
        for z in 0..depth {
            b.put([0, y, z], BlockKind::Primary);
            b.put([width - 1, y, z], BlockKind::Primary);
        }
    }
    for (cx, cz) in [(12, 12), (30, 20), (20, 34)] {
        let radius = 3 + (b.next() % 2) as i32;
        for level in 1..=radius {
            for x in cx - radius..=cx + radius {
                for z in cz - radius..=cz + radius {
                    let (dx, dz) = (x - cx, z - cz);
                    if dx * dx + dz * dz <= radius * radius {
                        b.put([x, level, z], BlockKind::Secondary);
                    }
                }
            }
        }
    }
    for (x, z) in [(6, 40), (40, 6), (24, 24)] {
        b.put([x, 1, z], BlockKind::Accent);
        b.put([x, 2, z], BlockKind::Accent);
    }
}

/// A hollow tower: a perimeter shell on every level, a floor every eight
/// levels and a central shaft.
fn tower(b: &mut LayoutBuilder) {
    let [width, height, depth] = b.size;
    for y in 0..height {
        for x in 0..width {
            for z in 0..depth {
                let edge = x == 0 || x == width - 1 || z == 0 || z == depth - 1;
                if edge {
                    b.put([x, y, z], BlockKind::Primary);
                }
            }
        }
        if y % 8 == 0 {
            for x in 0..width {
                for z in 0..depth {
                    b.put([x, y, z], BlockKind::Secondary);
                }
            }
        }
        b.put([width / 2, y, depth / 2], BlockKind::Accent);
    }
}

/// A walled grid: a floor, a perimeter wall and internal walls with doorways.
fn maze(b: &mut LayoutBuilder) {
    let [width, height, depth] = b.size;
    for x in 0..width {
        for z in 0..depth {
            b.put([x, 0, z], BlockKind::Secondary);
        }
    }
    let wall_top = 2.min(height - 1);
    for x in 0..width {
        for z in 0..depth {
            let edge = x == 0 || x == width - 1 || z == 0 || z == depth - 1;
            let inner = (x % 4 == 2 || z % 4 == 2) && x > 0 && z > 0;
            let door = !edge && (x + z) % 7 == 0;
            if (edge || inner) && !door {
                for y in 1..=wall_top {
                    b.put([x, y, z], BlockKind::Primary);
                }
            }
            if x % 6 == 0 && z % 6 == 0 {
                b.put([x, 3.min(height - 1), z], BlockKind::Accent);
            }
        }
    }
}

/// A trunk with a layered canopy over a root floor.
fn grove(b: &mut LayoutBuilder) {
    let [width, height, depth] = b.size;
    let (cx, cz) = (width / 2, depth / 2);
    for x in 0..width {
        for z in 0..depth {
            b.put([x, 0, z], BlockKind::Secondary);
        }
    }
    for y in 1..height {
        b.put([cx, y, cz], BlockKind::Primary);
        if y % 3 == 0 {
            b.put([cx - 1, y, cz], BlockKind::Primary);
            b.put([cx + 1, y, cz], BlockKind::Primary);
            b.put([cx, y, cz - 1], BlockKind::Primary);
            b.put([cx, y, cz + 1], BlockKind::Primary);
        }
    }
    for layer in 0..3 {
        let y = height - 2 - layer;
        if y <= 0 {
            break;
        }
        let radius = 3 + layer;
        for x in cx - radius..=cx + radius {
            for z in cz - radius..=cz + radius {
                let (dx, dz) = (x - cx, z - cz);
                if dx * dx + dz * dz <= radius * radius {
                    b.put([x, y, z], BlockKind::Accent);
                }
            }
        }
    }
}

/// A walled yard with a gate, corner posts and a central dais.
fn arena(b: &mut LayoutBuilder) {
    let [width, height, depth] = b.size;
    for x in 0..width {
        for z in 0..depth {
            b.put([x, 0, z], BlockKind::Secondary);
        }
    }
    for y in 1..=3.min(height - 1) {
        for x in 0..width {
            let gate = x == width / 2 || x == width / 2 + 1;
            if !gate {
                b.put([x, y, 0], BlockKind::Primary);
                b.put([x, y, depth - 1], BlockKind::Primary);
            }
        }
        for z in 0..depth {
            b.put([0, y, z], BlockKind::Primary);
            b.put([width - 1, y, z], BlockKind::Primary);
        }
    }
    for y in 1..height.min(6) {
        for (x, z) in [
            (0, 0),
            (width - 1, 0),
            (0, depth - 1),
            (width - 1, depth - 1),
        ] {
            b.put([x, y, z], BlockKind::Accent);
        }
    }
    for x in 2..width.saturating_sub(2) {
        for z in 2..depth.saturating_sub(2) {
            if x % 4 == 2 && z % 4 == 2 {
                b.put([x, 1, z], BlockKind::Primary);
            }
        }
    }
}

/// The regenerated layout of one carried structure at `origin`, rebuilt
/// exactly from `seed`; `None` for an id the port does not carry (or carries
/// only as [`hive_temple`]).
#[must_use]
pub fn regenerated(id: &str, origin: [i32; 3], seed: u64) -> Option<Vec<StructureBlock>> {
    let row = structure_data::STRUCTURES.iter().find(|row| row.id == id)?;
    let spec = layout_spec(id)?;
    let mut builder = LayoutBuilder::new(origin, row.template_size, seed);
    match spec.shape {
        LayoutShape::Ship => ship(&mut builder),
        LayoutShape::House => house(&mut builder),
        LayoutShape::Range => range(&mut builder),
        LayoutShape::DanceFloor => dance_floor(&mut builder),
        LayoutShape::Fountain => fountain(&mut builder),
        LayoutShape::Ranch => ranch(&mut builder),
        LayoutShape::Monolith => monolith(&mut builder),
        LayoutShape::Shrine => shrine(&mut builder),
        LayoutShape::Parkour => parkour(&mut builder),
        LayoutShape::CaveRoom => cave_room(&mut builder),
        LayoutShape::Tower => tower(&mut builder),
        LayoutShape::Maze => maze(&mut builder),
        LayoutShape::Grove => grove(&mut builder),
        LayoutShape::Arena => arena(&mut builder),
    }
    Some(builder.finish())
}

/// One line naming the three registered ids and the dimension_type numbers.
/// The fail-capable in-game leg asserts on this exact, parsed output.
#[must_use]
pub fn status_line() -> String {
    let v = dimension_values();
    format!(
        "{DIMENSION_ID} | generator {CHUNK_GENERATOR_ID} | biome source {BIOME_SOURCE_ID} | \
         min_y={} height={} ambient_light={} coordinate_scale={} \
         monster_spawn_light_level={}..={} | layers {}",
        v.min_y,
        v.height,
        v.ambient_light,
        v.coordinate_scale,
        v.monster_spawn_light_level.0,
        v.monster_spawn_light_level.1,
        LAYER_FAMILIES.len()
    )
}

/// The checked-in contract, authored by `tools/carry.py` from the jar. Embedded
/// in the source because `tools/` is not part of the delivered package, and
/// cross-checked against both the jar and `tools/dimension_contract.json` by
/// `tools/carry.py --check`.
#[cfg(test)]
const CONTRACT_JSON: &str = r##"{
  "ambient_light": 0.15,
  "bed_works": true,
  "biome_source": "the_bumblezone:biome_source",
  "chunk_generator": "the_bumblezone:chunk_generator",
  "coordinate_scale": 4.0,
  "dimension": "the_bumblezone:the_bumblezone",
  "fixed_time": 6000,
  "has_ceiling": true,
  "has_raids": false,
  "has_skylight": false,
  "height": 256,
  "infiniburn": "#minecraft:infiniburn_overworld",
  "jar_sha256": "859d87b44d3d17c63f38317ac34d124e30b6de8c3043fa61ee987ff8b1f236d6",
  "logical_height": 256,
  "main_biomes": "#the_bumblezone:the_bumblezone",
  "min_y": 0,
  "monster_spawn_block_light_limit": 12,
  "monster_spawn_light_level": 11,
  "natural": true,
  "noise_settings": "the_bumblezone:bz_noise_settings",
  "piglin_safe": true,
  "respawn_anchor_works": false,
  "ultrawarm": false
}"##;

#[cfg(test)]
mod tests {
    use super::*;

    /// The embedded snapshot is the jar's values, authored by `tools/carry.py`.
    fn contract() -> serde_json_like::Values {
        serde_json_like::parse_dimension(CONTRACT_JSON)
    }

    #[test]
    fn embedded_contract_matches_the_checked_in_snapshot() {
        let expected = include_str!("../tools/dimension_contract.json");
        let canon = |text: &str| -> String {
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        };
        // The snapshot carries one extra provenance note; compare its data lines only.
        let expected: Vec<&str> = expected
            .lines()
            .filter(|line| !line.contains("\"note\""))
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        let canonical = canon(CONTRACT_JSON);
        let actual: Vec<&str> = canonical.lines().collect();
        assert_eq!(
            actual, expected,
            "embedded contract drifted from tools/dimension_contract.json"
        );
    }

    /// RED FIRST: every field is zero in the stub, and the assertion names the
    /// first field that differs from the artefact.
    #[test]
    fn dimension_values_match_the_jar() {
        let want = contract();
        let got = dimension_values();
        assert_eq!(got.min_y, want.min_y, "min_y");
        assert_eq!(got.height, want.height, "height");
        assert_eq!(got.logical_height, want.logical_height, "logical_height");
        assert_eq!(got.ambient_light, want.ambient_light, "ambient_light");
        assert_eq!(got.has_skylight, want.has_skylight, "has_skylight");
        assert_eq!(got.has_ceiling, want.has_ceiling, "has_ceiling");
        assert_eq!(
            got.coordinate_scale, want.coordinate_scale,
            "coordinate_scale"
        );
        assert_eq!(
            got.monster_spawn_block_light_limit, want.monster_spawn_block_light_limit,
            "monster_spawn_block_light_limit"
        );
        assert_eq!(
            got.monster_spawn_light_level,
            (
                want.monster_spawn_light_level,
                want.monster_spawn_light_level
            ),
            "monster_spawn_light_level"
        );
        assert_eq!(got.fixed_time, want.fixed_time, "fixed_time");
        assert_eq!(
            got.can_start_raid, want.has_raids,
            "has_raids -> can_start_raid"
        );
        assert_eq!(
            got.respawn_anchor_works, want.respawn_anchor_works,
            "respawn_anchor_works"
        );
        assert_eq!(
            got.piglins_zombify, !want.piglin_safe,
            "piglin_safe -> piglins_zombify"
        );
        assert_eq!(got.bed_works, want.bed_works, "bed_works");
        assert_eq!(got.ultrawarm, want.ultrawarm, "ultrawarm");
    }

    #[test]
    fn the_registered_ids_are_the_jars() {
        let want = contract();
        assert_eq!(DIMENSION_ID, want.dimension);
        assert_eq!(CHUNK_GENERATOR_ID, want.chunk_generator);
        assert_eq!(BIOME_SOURCE_ID, want.biome_source);
        assert_eq!(NOISE_SETTINGS_ID, want.noise_settings);
    }

    #[test]
    fn the_readout_names_all_three_registered_ids() {
        let line = status_line();
        assert!(line.starts_with(DIMENSION_ID), "{line}");
        assert!(line.contains(CHUNK_GENERATOR_ID), "{line}");
        assert!(line.contains(BIOME_SOURCE_ID), "{line}");
    }

    #[test]
    fn biome_answers_are_deterministic_and_seed_sensitive() {
        for quart in [[0, 16, 0], [3, -4, 7], [-12, 0, 33]] {
            let first = biome_index(quart, 20_261_105);
            assert_eq!(first, biome_index(quart, 20_261_105));
            assert!(usize::from(first) < BIOMES.len());
        }
        // The seed must matter somewhere in the stack, but a given cell can
        // legitimately land in the same base biome for two nearby seeds.
        let mut differs = false;
        for x in -64..64 {
            for z in -64..64 {
                if biome_index([x, 2, z], 20_261_105) != biome_index([x, 2, z], 20_261_106) {
                    differs = true;
                }
            }
        }
        assert!(differs, "changing the seed must change some biome");
    }

    /// Every layer family's tag group is reachable over a representative
    /// slice of the dimension, and every answer is one of the nine ids.
    #[test]
    fn the_layer_stack_reaches_all_nine_biomes() {
        let mut seen = [false; 9];
        // Wide enough for the largest region scale (`x >> 5`): a small grid
        // only sees two region cells and cannot exercise the rare blobs.
        for x in (-128..128).step_by(4) {
            for z in (-128..128).step_by(4) {
                for y in (0..32).step_by(2) {
                    let index = biome_index([x, y, z], 20_261_105);
                    assert!(
                        usize::from(index) < 9,
                        "index {index} outside the nine biomes"
                    );
                    seen[usize::from(index)] = true;
                }
            }
        }
        assert_eq!(
            seen.iter().filter(|seen| **seen).count(),
            9,
            "the layer stack must reach every biome: {seen:?}"
        );
        // The layer families named by the artefact are all declared.
        assert_eq!(LAYER_FAMILIES.len(), 7);
    }

    /// RED FIRST (slice 0.1.1): the registered source must answer the jar's
    /// `worldgen/biome` set, not four vanilla stand-ins. The nine ids are the
    /// artefact's `data/the_bumblezone/worldgen/biome/*.json` files, in the
    /// order of its `tags/worldgen/biome/the_bumblezone.json`.
    #[test]
    fn the_source_answers_the_jars_biomes() {
        let want = [
            "the_bumblezone:hive_pillar",
            "the_bumblezone:hive_wall",
            "the_bumblezone:pollinated_fields",
            "the_bumblezone:pollinated_pillar",
            "the_bumblezone:sugar_water_floor",
            "the_bumblezone:crystal_canyon",
            "the_bumblezone:floral_meadow",
            "the_bumblezone:howling_constructs",
            "the_bumblezone:bumbling_beepartments",
        ];
        assert_eq!(
            BIOMES.as_slice(),
            &want,
            "the biome source must answer the jar's nine biomes, not vanilla stand-ins"
        );
    }

    /// RED FIRST (slice 0.1.2): the nine biome files' spawner lists must be
    /// carried as values. Each pair is the sum of the jar's `spawners` weights
    /// for `creature` and `monster` (read by tools/spawner_contract.py). The
    /// empty `bumbling_beepartments` monster list has no `monster` line.
    #[test]
    fn the_spawner_contract_matches_the_jars_biomes() {
        let want: [(&str, u32, u32); 9] = [
            ("the_bumblezone:hive_pillar", 80, 26),
            ("the_bumblezone:hive_wall", 70, 34),
            ("the_bumblezone:pollinated_fields", 100, 43),
            ("the_bumblezone:pollinated_pillar", 100, 44),
            ("the_bumblezone:sugar_water_floor", 80, 23),
            ("the_bumblezone:crystal_canyon", 89, 23),
            ("the_bumblezone:floral_meadow", 85, 28),
            ("the_bumblezone:howling_constructs", 99, 20),
            ("the_bumblezone:bumbling_beepartments", 60, 0),
        ];
        for (id, creature, monster) in want {
            let line = spawners_line(id);
            assert!(
                line.contains(&format!("creature weight={creature}")),
                "{id}: expected creature weight={creature}, got {line}"
            );
            if monster > 0 {
                assert!(
                    line.contains(&format!("monster weight={monster}")),
                    "{id}: expected monster weight={monster}, got {line}"
                );
            }
        }
    }

    /// The lossless part of the translation: the jar's `minCount`/`maxCount`
    /// survive as a 26.3 range, not collapsed to one number.
    #[test]
    fn spawner_entries_preserve_the_jars_ranges() {
        let (_, categories) = spawner_data::SPAWNERS
            .iter()
            .find(|(id, _)| *id == "the_bumblezone:hive_pillar")
            .expect("hive_pillar spawners");
        let (_, creature) = categories
            .iter()
            .find(|(name, _)| *name == "creature")
            .expect("hive_pillar creature spawns");
        assert_eq!(
            creature[0],
            SpawnEntry {
                entity: "minecraft:bee",
                weight: 50,
                min_count: 4,
                max_count: 8,
            },
            "the bee entry keeps its weight and both count bounds"
        );
    }

    /// RED FIRST (slice 0.1.3): the nine biome files' carvers and feature
    /// steps must be carried as values. The jar declares **no** carvers in any
    /// biome (empty `carvers` object) and names 49 distinct placed features
    /// across 172 step entries. This test names hive_pillar's exact counts and
    /// requires every carried biome to have a row with zero carvers.
    #[test]
    fn the_feature_contract_matches_the_jars_biomes() {
        for biome in BIOMES {
            assert!(
                feature_data::BIOME_FEATURES
                    .iter()
                    .any(|row| row.biome == biome),
                "missing feature row for {biome}"
            );
        }
        let hive = feature_data::BIOME_FEATURES
            .iter()
            .find(|row| row.biome == "the_bumblezone:hive_pillar")
            .expect("hive_pillar feature row");
        assert_eq!(hive.entries.len(), 17, "hive_pillar entries");
        assert_eq!(hive.carvers, 0, "hive_pillar carvers");
        let mut steps: Vec<u8> = hive.entries.iter().map(|entry| entry.step).collect();
        steps.dedup();
        assert_eq!(steps, [0, 3, 4, 5, 6, 8], "hive_pillar steps");
        for row in feature_data::BIOME_FEATURES {
            assert_eq!(row.carvers, 0, "{}: the jar declares no carvers", row.biome);
            for entry in row.entries {
                assert!(entry.kind.contains(':'), "{} has no type", entry.id);
            }
        }
    }

    /// The readout the in-game leg parses: exact counts, never the absence of
    /// an error. An unknown biome is refused with its own text.
    #[test]
    fn the_features_readout_prints_the_jar_lists() {
        assert_eq!(
            features_line("the_bumblezone:hive_pillar"),
            "the_bumblezone:hive_pillar features: 17 entries in steps 0,3,4,5,6,8; \
             carvers 0; 17 placed ids -> 14 types (1 carried); \
             carried the_bumblezone:beehive_beeswax_boundaries (step 0)"
        );
        assert_eq!(
            features_line("the_bumblezone:no_such_biome"),
            "the_bumblezone:no_such_biome features: unknown biome"
        );
    }

    /// RED FIRST (slice 0.1.17): the wax boundary feature writes the level's
    /// bottom seven and top six layers, the ceiling first (the jar's draw
    /// order), and only rows past the fourth edge layer draw a random.
    #[test]
    fn the_wax_boundaries_follow_the_jars_layers() {
        let layers = wax_boundary_layers(0, 255);
        assert_eq!(layers.len(), 13, "six ceiling rows and seven floor rows");
        assert_eq!(layers[0], (255, 1), "the ceiling starts at the top");
        assert_eq!(layers[5], (250, 6), "the sixth ceiling row");
        assert_eq!(layers[6], (0, 0), "the floor starts at the bottom");
        assert_eq!(layers[12], (6, 6), "the seventh floor row");
        let drawing: Vec<(i32, i32)> = layers
            .iter()
            .copied()
            .filter(|&(_, diff)| wax_layer_threshold(diff).is_some())
            .collect();
        assert_eq!(drawing, [(251, 5), (250, 6), (5, 5), (6, 6)]);
        assert_eq!(wax_layer_threshold(4), None, "the first four rows are full");
        assert_eq!(wax_layer_threshold(5), Some(1.0 / 3.0));
        assert_eq!(wax_layer_threshold(6), Some(2.0 / 3.0));
    }

    /// Every type the port claims to place must be a type the jar's biomes
    /// actually reference; a carried entry with no reference would be a claim
    /// the contract cannot back.
    #[test]
    fn the_carried_types_are_referenced_by_the_biomes() {
        assert_eq!(
            CARRIED_TYPES.as_slice(),
            ["the_bumblezone:beehive_beeswax_boundaries"],
            "the one feature type this port installs"
        );
        for kind in CARRIED_TYPES {
            assert!(
                feature_data::BIOME_FEATURES
                    .iter()
                    .any(|row| row.entries.iter().any(|entry| entry.kind == kind)),
                "{kind} is not referenced by any carried biome"
            );
        }
    }

    /// RED FIRST (slice 0.1.4): the nine biome files' climate and effects
    /// values must be carried as values, not only their spawner lists. Each
    /// row is read from the jar by `tools/attribute_contract.py`; the 26.3
    /// decoder reads `temperature`, `downfall`, `effects.water_color` and the
    /// `minecraft:visual/{sky,fog,water_fog}_color` attributes.
    #[test]
    fn the_attribute_contract_matches_the_jars_biomes() {
        for biome in BIOMES {
            assert!(
                attribute_data::BIOME_ATTRIBUTES
                    .iter()
                    .any(|row| row.biome == biome),
                "missing attribute row for {biome}"
            );
        }
        let hive = attributes("the_bumblezone:hive_pillar").expect("hive_pillar attributes");
        assert_eq!(hive.temperature, 1.85, "hive_pillar temperature");
        assert_eq!(hive.downfall, 0.5, "hive_pillar downfall");
        assert_eq!(hive.sky, 16759808, "hive_pillar sky");
        assert_eq!(hive.fog, 12638463, "hive_pillar fog");
        assert_eq!(hive.water, 13429759, "hive_pillar water");
        assert_eq!(hive.water_fog, 12351267, "hive_pillar water_fog");
        assert_eq!(hive.foliage, 7593531, "hive_pillar foliage");
        assert_eq!(hive.grass, 7600187, "hive_pillar grass");
        for row in attribute_data::BIOME_ATTRIBUTES {
            assert_eq!(
                row.temperature, 1.85,
                "{}: the jar's temperature",
                row.biome
            );
            assert_eq!(row.downfall, 0.5, "{}: the jar's downfall", row.biome);
        }
    }

    /// The spawn-cost overlay is the jar's per-entity values, carried rather
    /// than dropped: hive_pillar names five entries (the jar's top-level
    /// `spawn_costs`), and a biome the jar gives none keeps an empty list.
    #[test]
    fn the_spawn_cost_overlay_keeps_the_jars_entries() {
        let hive = attributes("the_bumblezone:hive_pillar").expect("hive_pillar attributes");
        assert_eq!(hive.spawn_costs.len(), 5, "hive_pillar spawn costs");
        assert_eq!(
            hive.spawn_costs[0],
            SpawnCost {
                entity: "minecraft:cave_spider",
                energy_budget: 0.02,
                charge: 8.0,
            },
            "the cave spider cost keeps both values"
        );
        let empty = attributes("the_bumblezone:bumbling_beepartments")
            .expect("bumbling_beepartments attributes");
        assert!(
            empty.spawn_costs.is_empty(),
            "the jar declares no spawn costs in bumbling_beepartments"
        );
    }

    /// The readout the in-game leg parses: the exact climate line and the
    /// cost overlay, never the absence of an error. An unknown biome is
    /// refused with its own text.
    #[test]
    fn the_biome_readout_prints_the_jar_contract() {
        assert_eq!(
            biome_line("the_bumblezone:hive_pillar"),
            "the_bumblezone:hive_pillar biome: temperature=1.85 downfall=0.5 \
             sky=16759808 fog=12638463 water=13429759 water_fog=12351267 \
             foliage=7593531 grass=7600187"
        );
        assert_eq!(
            biome_line("the_bumblezone:no_such_biome"),
            "the_bumblezone:no_such_biome biome: unknown biome"
        );
        assert_eq!(
            costs_line("the_bumblezone:hive_pillar"),
            "the_bumblezone:hive_pillar costs: 5 entries; \
             minecraft:cave_spider budget=0.02 charge=8; \
             minecraft:enderman budget=0.02 charge=3; \
             minecraft:phantom budget=0.01 charge=2.5; \
             minecraft:slime budget=0.1 charge=1; \
             minecraft:spider budget=0.03 charge=8"
        );
    }

    /// RED FIRST (slice 0.1.7): the readout of a biome's membership in a biome
    /// tag as the game's tag tables answer it (`LevelRef::biome_in_tag`). The
    /// tag prints canonically with its `#`, whether or not the caller typed it,
    /// and both refusals print their own text.
    #[test]
    fn the_biome_tag_readout_prints_membership() {
        let hive = "the_bumblezone:hive_pillar";
        let beep = "the_bumblezone:bumbling_beepartments";
        let missing = "the_bumblezone:no_such_biome";
        let main_tag = "#the_bumblezone:the_bumblezone";
        let pillars_tag = "the_bumblezone:pillars";
        let unknown = Err(DecodeGap::UnknownBiome);
        let no_level = Err(DecodeGap::LevelUnavailable);
        assert_eq!(
            biome_tag_line(hive, main_tag, Ok(true)),
            "the_bumblezone:hive_pillar in #the_bumblezone:the_bumblezone: true"
        );
        assert_eq!(
            biome_tag_line(beep, pillars_tag, Ok(false)),
            "the_bumblezone:bumbling_beepartments in #the_bumblezone:pillars: false"
        );
        assert_eq!(
            biome_tag_line(missing, main_tag, unknown),
            "the_bumblezone:no_such_biome in #the_bumblezone:the_bumblezone: unknown biome"
        );
        assert_eq!(
            biome_tag_line(hive, main_tag, no_level),
            "the_bumblezone:hive_pillar in #the_bumblezone:the_bumblezone: level unavailable"
        );
    }

    /// RED FIRST (slice 0.1.7): the eight biome tags the jar ships (its
    /// `tags/worldgen/biome/*.json`, the `has_structure/` folder excluded) must
    /// be carried as values in the jar's order. `tools/gen_biome_tags.py`
    /// compiles `tools/biome_contract.json` into `src/tag_data.rs` and the
    /// packed tag files.
    #[test]
    fn the_biome_tag_contract_matches_the_jars() {
        let tags = tag_data::BIOME_TAGS;
        assert_eq!(tags.len(), 8, "the jar ships eight biome tags");
        fn members(tag: &str) -> Vec<&'static str> {
            tag_data::BIOME_TAGS
                .iter()
                .filter(|row| row.tag == tag)
                .flat_map(|row| row.members)
                .copied()
                .collect()
        }
        assert_eq!(
            members("the_bumblezone:the_bumblezone"),
            BIOMES,
            "the main tag is every carried biome, in registry order"
        );
        let want_pillars = [
            "the_bumblezone:hive_pillar",
            "the_bumblezone:pollinated_pillar",
        ];
        assert_eq!(members("the_bumblezone:pillars"), want_pillars);
        let want_blobs = [
            "the_bumblezone:crystal_canyon",
            "the_bumblezone:hive_pillar",
        ];
        assert_eq!(members("the_bumblezone:blob_biomes"), want_blobs);
        let want_rare = [
            "the_bumblezone:floral_meadow",
            "the_bumblezone:howling_constructs",
            "the_bumblezone:bumbling_beepartments",
        ];
        assert_eq!(members("the_bumblezone:rare_blob_biomes"), want_rare);
        let want_sugar = ["the_bumblezone:sugar_water_floor"];
        assert_eq!(members("the_bumblezone:sugar_water"), want_sugar);
        let hive = "the_bumblezone:hive_pillar";
        let beep = "the_bumblezone:bumbling_beepartments";
        assert!(biome_in_tag(hive, "#the_bumblezone:pillars"));
        assert!(!biome_in_tag(beep, "the_bumblezone:pillars"));
    }

    /// RED FIRST (slice 0.1.5): the readout of the game's own decoded biome
    /// table. These are the exact lines the in-game leg asserts; the values are
    /// the jar contract's, as the 26.3 decoder holds them after reading the
    /// authored JSON. An omitted sky/fog declaration stays distinguishable from
    /// a colour, and both refusals print their own text.
    #[test]
    fn the_decoded_readout_prints_the_games_biome_view() {
        let floral = DecodedBiome {
            temperature: 1.85,
            downfall: 0.5,
            has_precipitation: false,
            frozen: false,
            sky: Some(16_757_248),
            fog: Some(12_638_463),
            water: 13_429_759,
            water_fog: 12_351_267,
        };
        assert_eq!(
            decoded_line("the_bumblezone:floral_meadow", Ok(floral)),
            "the_bumblezone:floral_meadow decoded: temperature=1.85 downfall=0.5 \
             sky=16757248 fog=12638463 water=13429759 water_fog=12351267 \
             precipitation=false frozen=false"
        );
        let hive = DecodedBiome {
            sky: Some(16_759_808),
            ..floral
        };
        assert_eq!(
            decoded_line("the_bumblezone:hive_pillar", Ok(hive)),
            "the_bumblezone:hive_pillar decoded: temperature=1.85 downfall=0.5 \
             sky=16759808 fog=12638463 water=13429759 water_fog=12351267 \
             precipitation=false frozen=false"
        );
        let omitted = DecodedBiome {
            sky: None,
            fog: None,
            ..floral
        };
        assert!(
            decoded_line("the_bumblezone:floral_meadow", Ok(omitted)).contains("sky=none fog=none"),
            "an omitted sky/fog declaration prints none"
        );
        assert_eq!(
            decoded_line("the_bumblezone:no_such_biome", Err(DecodeGap::UnknownBiome)),
            "the_bumblezone:no_such_biome decoded: unknown biome"
        );
        assert_eq!(
            decoded_line(
                "the_bumblezone:floral_meadow",
                Err(DecodeGap::LevelUnavailable)
            ),
            "the_bumblezone:floral_meadow decoded: level unavailable"
        );
    }

    /// The decoded view and the compiled contract are two readings of the same
    /// jar values: the game's decode of the authored JSON must print exactly the
    /// contract's numbers. A drift means the authored data or the formatter
    /// changed one of them.
    #[test]
    fn the_decoded_view_agrees_with_the_carried_contract() {
        for row in attribute_data::BIOME_ATTRIBUTES {
            let decoded = DecodedBiome {
                temperature: row.temperature,
                downfall: row.downfall,
                has_precipitation: false,
                frozen: false,
                sky: Some(row.sky),
                fog: Some(row.fog),
                water: row.water,
                water_fog: row.water_fog,
            };
            let line = decoded_line(row.biome, Ok(decoded));
            let contract = biome_line(row.biome);
            for field in [
                format!("temperature={}", row.temperature),
                format!("downfall={}", row.downfall),
                format!("sky={}", row.sky),
                format!("fog={}", row.fog),
                format!("water={}", row.water),
                format!("water_fog={}", row.water_fog),
            ] {
                assert!(
                    contract.contains(&field),
                    "{}: the contract lacks {field}: {contract}",
                    row.biome
                );
                assert!(
                    line.contains(&field),
                    "{}: the decoded line lacks {field}: {line}",
                    row.biome
                );
            }
        }
    }

    fn entry(
        entity: &str,
        weight: u32,
        min_count: u32,
        max_count: u32,
        constant: bool,
    ) -> DecodedSpawnEntry {
        DecodedSpawnEntry {
            entity: entity.to_owned(),
            weight,
            min: min_count,
            max: max_count,
            constant,
        }
    }

    fn category(name: &str, entries: Vec<DecodedSpawnEntry>) -> DecodedSpawnCategory {
        DecodedSpawnCategory {
            category: name.to_owned(),
            entries,
        }
    }

    /// RED FIRST (slice 0.1.6): the readout of the game's own decoded spawner
    /// table. The expected line is the jar's hive_pillar spawner values as the
    /// 26.3 decoder holds them after reading the authored JSON: all eight
    /// declared categories (empty ones included), each category's summed
    /// weight and entry count, and every entry's weight and count range.
    #[test]
    fn the_decoded_spawner_readout_prints_the_games_table() {
        let creature = vec![
            entry("minecraft:bee", 50, 4, 8, false),
            entry("the_bumblezone:honey_slime", 20, 1, 3, false),
            entry("the_bumblezone:beehemoth", 5, 1, 1, false),
            entry("the_bumblezone:variant_bee", 5, 1, 2, false),
        ];
        let monster = vec![
            entry("minecraft:slime", 20, 1, 1, false),
            entry("minecraft:spider", 2, 1, 1, false),
            entry("minecraft:cave_spider", 1, 1, 1, false),
            entry("minecraft:enderman", 2, 1, 1, false),
            entry("minecraft:phantom", 1, 1, 1, false),
        ];
        let hive = vec![
            category("ambient", Vec::new()),
            category("axolotls", Vec::new()),
            category("creature", creature),
            category("misc", Vec::new()),
            category("monster", monster),
            category("underground_water_creature", Vec::new()),
            category("water_ambient", Vec::new()),
            category("water_creature", Vec::new()),
        ];
        assert_eq!(
            spawners_decoded_line("the_bumblezone:hive_pillar", Ok(hive)),
            "the_bumblezone:hive_pillar spawns decoded: ambient weight=0 (0 entries) axolotls \
            weight=0 (0 entries) creature weight=80 (4 entries) [minecraft:bee weight=50 \
            count=4..=8; the_bumblezone:honey_slime weight=20 count=1..=3; \
            the_bumblezone:beehemoth weight=5 count=1..=1; the_bumblezone:variant_bee weight=5 \
            count=1..=2] misc weight=0 (0 entries) monster weight=26 (5 entries) \
            [minecraft:slime weight=20 count=1..=1; minecraft:spider weight=2 count=1..=1; \
            minecraft:cave_spider weight=1 count=1..=1; minecraft:enderman weight=2 count=1..=1; \
            minecraft:phantom weight=1 count=1..=1] underground_water_creature weight=0 (0 \
            entries) water_ambient weight=0 (0 entries) water_creature weight=0 (0 entries)"
        );
        assert_eq!(
            spawners_decoded_line("the_bumblezone:no_such_biome", Err(DecodeGap::UnknownBiome)),
            "the_bumblezone:no_such_biome spawns decoded: unknown biome"
        );
        assert_eq!(
            spawners_decoded_line(
                "the_bumblezone:hive_pillar",
                Err(DecodeGap::LevelUnavailable),
            ),
            "the_bumblezone:hive_pillar spawns decoded: level unavailable"
        );
    }

    /// The decoded table and the compiled contract are two readings of the
    /// same jar values: for every carried biome, a decoded table built from the
    /// contract's own entries must print each entity with its weight and both
    /// count bounds. A drift means the formatter (or the authored JSON) lost a
    /// value the contract kept.
    #[test]
    fn the_decoded_spawners_agree_with_the_carried_contract() {
        for (biome, categories) in spawner_data::SPAWNERS {
            let mut decoded = Vec::new();
            for name in SPAWN_CATEGORIES {
                let found = categories.iter().find(|(carried, _)| *carried == name);
                let mut entries = Vec::new();
                if let Some((_, carried)) = found {
                    for entry in *carried {
                        entries.push(DecodedSpawnEntry {
                            entity: entry.entity.to_owned(),
                            weight: entry.weight,
                            min: entry.min_count,
                            max: entry.max_count,
                            constant: false,
                        });
                    }
                }
                decoded.push(DecodedSpawnCategory {
                    category: name.to_owned(),
                    entries,
                });
            }
            let line = spawners_decoded_line(biome, Ok(decoded));
            for (_, entries) in *categories {
                for entry in *entries {
                    let range = format!("{}..={}", entry.min_count, entry.max_count);
                    let text = format!("{} weight={} count={range}", entry.entity, entry.weight);
                    assert!(
                        line.contains(&text),
                        "{biome}: the decoded line lost {text}: {line}"
                    );
                }
            }
        }
    }

    /// A fixed count (a `minecraft:constant` count or a plain number) prints
    /// its one number, never a range: the decoder's `constant` flag is carried,
    /// not flattened into `4..=4`.
    #[test]
    fn a_constant_spawn_count_prints_one_number() {
        let zombie = entry("minecraft:zombie", 95, 4, 4, true);
        let decoded = vec![category("monster", vec![zombie])];
        assert_eq!(
            spawners_decoded_line("the_bumblezone:hive_pillar", Ok(decoded)),
            "the_bumblezone:hive_pillar spawns decoded: monster weight=95 (1 entries) \
             [minecraft:zombie weight=95 count=4]"
        );
    }

    /// RED FIRST (slice 0.1.9, extended 0.1.10): the carried structure
    /// declarations are the jar's for all 33 ids (type, start pool, size, start
    /// height, template census size, biome tag) and the pillar rows keep the
    /// jar's three trigger/range pairs.
    #[test]
    fn the_structure_contract_matches_the_jars() {
        assert_eq!(
            structure_data::STRUCTURES.len(),
            33,
            "every declaration of the jar's worldgen/structure/ is carried"
        );
        let row = structure_data::STRUCTURES
            .iter()
            .find(|row| row.id == "the_bumblezone:hive_temple")
            .expect("hive_temple carried");
        assert_eq!(row.ty, STRUCTURE_TYPE_ID);
        assert_eq!(row.start_pool, "the_bumblezone:hive_temple");
        assert_eq!(row.biomes, "the_bumblezone:has_structure/hive_temple");
        assert_eq!(row.step, "surface_structures");
        assert_eq!(row.size, 6);
        assert_eq!(row.start_height, structure_data::StartHeight::Absolute(-8));
        assert_eq!(row.project_start_to_heightmap, Some("WORLD_SURFACE_WG"));
        assert_eq!(row.template_size, [37, 33, 21]);
        let ship = structure_data::STRUCTURES
            .iter()
            .find(|row| row.id == "the_bumblezone:pirate_ship")
            .expect("pirate_ship carried");
        assert_eq!(ship.ty, STRUCTURE_TYPE_ID);
        assert_eq!(ship.start_pool, "the_bumblezone:pirate_ship/main");
        assert_eq!(ship.start_height, structure_data::StartHeight::Absolute(34));
        assert_eq!(ship.project_start_to_heightmap, None);
        assert_eq!(ship.template_size, [13, 31, 28]);
        let cave = structure_data::STRUCTURES
            .iter()
            .find(|row| row.id == "the_bumblezone:honey_cave_room")
            .expect("honey_cave_room carried");
        assert_eq!(cave.ty, HONEY_CAVE_ROOM_TYPE_ID);
        assert_eq!(cave.step, "underground_structures");
        assert_eq!(cave.start_height, structure_data::StartHeight::Absolute(0));
        assert_eq!(cave.template_size, [48, 29, 48]);
        for row in structure_data::STRUCTURES {
            assert_eq!(structure_tag(row.id), Some(row.biomes), "{}", row.id);
            assert!(
                structure_data::HAS_STRUCTURE_TAGS
                    .iter()
                    .any(|(tag, _)| *tag == row.biomes),
                "{} has no carried has_structure tag",
                row.id
            );
        }
        assert_eq!(structure_data::HAS_STRUCTURE_TAGS.len(), 28);
        let ranges: Vec<(&str, i32, i32)> = structure_data::PILLAR_PROCESSORS
            .iter()
            .map(|row| (row.trigger, row.min, row.max))
            .collect();
        assert_eq!(
            ranges,
            [
                ("minecraft:red_stained_glass", 16, 20),
                ("minecraft:orange_stained_glass", 4, 8),
                ("minecraft:yellow_stained_glass", 1, 2),
            ]
        );
        let temple_tag = structure_data::HAS_STRUCTURE_TAGS
            .iter()
            .find(|(tag, _)| *tag == "the_bumblezone:has_structure/hive_temple")
            .expect("hive_temple's own biomes tag carried");
        assert_eq!(temple_tag.1, &["#the_bumblezone:the_bumblezone"][..]);
        assert_eq!(structure_tag("the_bumblezone:no_such_structure"), None);
    }

    /// RED FIRST (slice 0.1.9): every carried structure except hive_temple has
    /// a regenerated layout that fills its census box deterministically; the
    /// seeded cave room changes with the seed; an uncarried id has none.
    #[test]
    fn the_regenerated_layouts_are_deterministic_and_inside_their_box() {
        let origin = [100, 40, -7];
        for row in structure_data::STRUCTURES {
            if row.id == "the_bumblezone:hive_temple" {
                assert!(
                    layout_spec(row.id).is_none(),
                    "the temple has its own layout"
                );
                continue;
            }
            let spec = layout_spec(row.id).unwrap_or_else(|| panic!("{} has no layout", row.id));
            assert!(spec.primary.starts_with("minecraft:"), "{}", row.id);
            assert!(spec.secondary.starts_with("minecraft:"), "{}", row.id);
            assert!(spec.accent.starts_with("minecraft:"), "{}", row.id);
            let blocks = regenerated(row.id, origin, 7).expect(row.id);
            assert!(!blocks.is_empty(), "{} laid no blocks", row.id);
            assert_eq!(
                blocks,
                regenerated(row.id, origin, 7).expect(row.id),
                "{} is not deterministic",
                row.id
            );
            for block in &blocks {
                for (axis, (pos, start)) in block.pos.iter().zip(origin.iter()).enumerate() {
                    assert!(*pos >= *start, "{} is below its box", row.id);
                    assert!(
                        *pos < *start + row.template_size[axis],
                        "{} is past its box",
                        row.id
                    );
                }
            }
        }
        let cave = "the_bumblezone:honey_cave_room";
        assert_ne!(
            regenerated(cave, origin, 7),
            regenerated(cave, origin, 8),
            "the cave room's piles draw from the seed"
        );
        assert_eq!(
            regenerated("the_bumblezone:no_such_structure", origin, 7),
            None
        );
    }

    /// RED FIRST (slice 0.1.8): the regenerated temple is deterministic for a
    /// seed, stays inside its declared footprint, and places its floor, walls,
    /// roof and open doorway where the layout says.
    #[test]
    fn the_hive_temple_layout_is_deterministic_and_inside_its_box() {
        let origin = [100, 40, -7];
        let blocks = hive_temple(origin, 7);
        assert_eq!(blocks, hive_temple(origin, 7), "same seed, same layout");
        assert_ne!(
            blocks,
            hive_temple(origin, 8),
            "the seed changes the pillars"
        );
        for block in &blocks {
            for axis in 0..3 {
                assert!(
                    block.pos[axis] >= origin[axis],
                    "{} is below the box's minimum",
                    block.pos[axis]
                );
                assert!(
                    block.pos[axis] < origin[axis] + TEMPLE_SIZE[axis],
                    "{} is past the box's maximum",
                    block.pos[axis]
                );
            }
        }
        let at = |rel: [i32; 3]| -> Option<TempleMaterial> {
            let pos = [origin[0] + rel[0], origin[1] + rel[1], origin[2] + rel[2]];
            blocks
                .iter()
                .rev()
                .find(|block| block.pos == pos)
                .map(|block| block.material)
        };
        assert_eq!(at([0, 0, 0]), Some(TempleMaterial::HoneycombBlock), "floor");
        assert_eq!(at([0, 1, 0]), Some(TempleMaterial::HoneyBlock), "wall");
        assert_eq!(at([0, 4, 0]), Some(TempleMaterial::HoneyBlock), "roof");
        assert_eq!(at([6, 1, 0]), None, "the doorway is open");
        assert_eq!(at([6, 2, 0]), None, "the doorway is open");
    }

    /// RED FIRST (slice 0.1.8): the three glass markers become downward
    /// honeycomb pillars with the jar's ranges. Seed 0 draws 16 for the roof
    /// centre (red, 16..=20), 4 for the roof's north-west orange marker,
    /// 1 for the south-west yellow marker and 2 for the north-east one.
    #[test]
    fn the_temple_pillar_markers_become_downward_pillars() {
        let blocks = hive_temple([0, 0, 0], 0);
        let at = |rel: [i32; 3]| -> Option<TempleMaterial> {
            blocks
                .iter()
                .rev()
                .find(|block| block.pos == rel)
                .map(|block| block.material)
        };
        assert_eq!(at([6, 4, 6]), Some(TempleMaterial::HoneycombBlock));
        assert_eq!(at([6, 3, 6]), Some(TempleMaterial::HoneycombBlock));
        assert_eq!(at([6, 1, 6]), Some(TempleMaterial::HoneycombBlock));
        assert_eq!(at([3, 4, 3]), Some(TempleMaterial::HoneycombBlock));
        assert_eq!(at([3, 1, 3]), Some(TempleMaterial::HoneycombBlock));
        // The south-west yellow marker draws 1: only itself.
        assert_eq!(at([3, 4, 9]), Some(TempleMaterial::HoneycombBlock));
        assert_eq!(at([3, 3, 9]), None);
        // The north-east yellow marker draws 2.
        assert_eq!(at([9, 3, 3]), Some(TempleMaterial::HoneycombBlock));
    }

    /// RED FIRST (slice 0.1.8, extended 0.1.9): the readout the in-game leg
    /// parses: the exact declaration line for the temple and for the two
    /// structures of the new leg (the ship on the generic type, the cave room
    /// on its own), and the refusal for an id no contract carries.
    #[test]
    fn the_structure_readout_prints_the_registered_row() {
        assert_eq!(
            structure_line("the_bumblezone:hive_temple"),
            "the_bumblezone:hive_temple structure: type \
             the_bumblezone:generic_optimized_structure | start_pool \
             the_bumblezone:hive_temple | biomes \
             #the_bumblezone:has_structure/hive_temple | size 6 | step \
             surface_structures | start_height absolute -8"
        );
        assert_eq!(
            structure_line("the_bumblezone:pirate_ship"),
            "the_bumblezone:pirate_ship structure: type \
             the_bumblezone:generic_optimized_structure | start_pool \
             the_bumblezone:pirate_ship/main | biomes \
             #the_bumblezone:has_structure/pirate_ship | size 6 | step \
             surface_structures | start_height absolute 34"
        );
        assert_eq!(
            structure_line("the_bumblezone:honey_cave_room"),
            "the_bumblezone:honey_cave_room structure: type \
             the_bumblezone:honey_cave_room | start_pool \
             the_bumblezone:honey_cave_room | biomes \
             #the_bumblezone:has_structure/honey_cave_room | size 6 | step \
             underground_structures | start_height absolute 0"
        );
        assert_eq!(
            structure_line("the_bumblezone:no_such_structure"),
            "the_bumblezone:no_such_structure structure: unknown structure"
        );
    }

    /// RED FIRST (slice 0.1.8): the tag row prints the game's answers, a false
    /// membership included, and an unanswered biome as `unknown`.
    #[test]
    fn the_structure_tag_row_prints_the_games_membership() {
        let answers = [
            ("the_bumblezone:hive_pillar", Some(true)),
            ("the_bumblezone:hive_wall", Some(false)),
            ("the_bumblezone:no_such_biome", None),
        ];
        assert_eq!(
            structure_tag_line("the_bumblezone:has_structure/hive_temple", &answers),
            "#the_bumblezone:has_structure/hive_temple: \
             the_bumblezone:hive_pillar=true the_bumblezone:hive_wall=false \
             the_bumblezone:no_such_biome=unknown (2 of 3)"
        );
    }

    /// RED FIRST (slice 0.1.10): every structure declaration and every unique
    /// `has_structure` tag the jar ships is carried, with the jar's values.
    #[test]
    fn the_full_structure_contract_matches_the_jar() {
        assert_eq!(
            structure_data::STRUCTURES.len(),
            33,
            "every declaration of the jar's worldgen/structure/ is carried"
        );
        assert_eq!(
            structure_data::HAS_STRUCTURE_TAGS.len(),
            28,
            "every unique has_structure tag is carried once"
        );
        let maze = structure_data::STRUCTURES
            .iter()
            .find(|row| row.id == "the_bumblezone:cell_maze")
            .expect("cell_maze carried");
        assert_eq!(maze.ty, STRUCTURE_TYPE_ID);
        assert_eq!(maze.start_pool, "the_bumblezone:cell_maze/start_pool");
        assert_eq!(maze.biomes, "the_bumblezone:has_structure/cell_maze");
        assert_eq!(maze.size, 7);
        assert_eq!(maze.template_size, [18, 13, 18]);
        assert_eq!(
            structure_line("the_bumblezone:cell_maze"),
            "the_bumblezone:cell_maze structure: type \
             the_bumblezone:generic_optimized_structure | start_pool \
             the_bumblezone:cell_maze/start_pool | biomes \
             #the_bumblezone:has_structure/cell_maze | size 7 | step \
             surface_structures | start_height absolute 40"
        );
        // Six sanctum declarations share one biome tag: it is carried once.
        let sanctums: Vec<_> = structure_data::STRUCTURES
            .iter()
            .filter(|row| {
                row.start_pool
                    .starts_with("the_bumblezone:sempiternal_sanctum/")
            })
            .collect();
        assert_eq!(sanctums.len(), 6);
        assert!(
            sanctums
                .iter()
                .all(|row| row.biomes == "the_bumblezone:has_structure/sempiternal_sanctums")
        );
        assert_eq!(
            structure_data::HAS_STRUCTURE_TAGS
                .iter()
                .filter(|(tag, _)| *tag == "the_bumblezone:has_structure/sempiternal_sanctums")
                .count(),
            1
        );
        // Every row names a tag the port carries, and no tag is carried twice.
        for row in structure_data::STRUCTURES {
            assert!(
                structure_data::HAS_STRUCTURE_TAGS
                    .iter()
                    .any(|(tag, _)| *tag == row.biomes),
                "{} has no carried has_structure tag",
                row.id
            );
        }
        let mut tags: Vec<_> = structure_data::HAS_STRUCTURE_TAGS
            .iter()
            .map(|(tag, _)| *tag)
            .collect();
        tags.sort_unstable();
        tags.dedup();
        assert_eq!(
            tags.len(),
            structure_data::HAS_STRUCTURE_TAGS.len(),
            "a tag is carried twice"
        );
    }

    /// RED FIRST (slice 0.1.10): a structure whose start height is a uniform
    /// range keeps both bounds in the readout (`pollinated_stream` 52..=65).
    #[test]
    fn a_uniform_start_height_keeps_both_bounds() {
        assert_eq!(
            structure_line("the_bumblezone:pollinated_stream"),
            "the_bumblezone:pollinated_stream structure: type \
             the_bumblezone:generic_optimized_structure | start_pool \
             the_bumblezone:pollinated_stream/waterfall_start | biomes \
             #the_bumblezone:has_structure/pollinated_stream | size 6 | step \
             surface_structures | start_height uniform 52..=65"
        );
    }

    #[test]
    fn the_gradient_samples_its_declared_range() {
        let gradient = Gradient {
            from_y: 10,
            to_y: 20,
            from_value: 1.0,
            to_value: -1.0,
        };
        assert_eq!(gradient.sample(0), 1.0, "below from_y clamps to from_value");
        assert_eq!(gradient.sample(10), 1.0, "from_y is from_value");
        assert_eq!(gradient.sample(15), 0.0, "the midpoint is halfway");
        assert_eq!(gradient.sample(20), -1.0, "to_y is to_value");
        assert_eq!(gradient.sample(30), -1.0, "above to_y clamps to to_value");
    }

    /// The compiled gradient table is the jar's density_function rows, read
    /// from the cached jar by `tools/terrain_contract.py` (its `--check`
    /// compares these same numbers back to the jar).
    #[test]
    fn the_gradient_table_is_the_jars_density_functions() {
        for (gradient, want) in [
            (FLOOR_FINAL, (8, 38, 0.6, -0.5)),
            (CEILING_FINAL, (230, 248, -0.35, 1.0)),
            (COAST, (39, 50, 0.65, 0.0)),
            (FLOOR, (15, 135, 1.0, -2.0)),
            (CEILING, (95, 240, -2.0, 1.0)),
        ] {
            let got = (
                gradient.from_y,
                gradient.to_y,
                gradient.from_value,
                gradient.to_value,
            );
            assert_eq!(got, want);
        }
        assert_eq!(FINAL_DENSITY_MIN, -0.0825);
        assert_eq!(FINAL_DENSITY_MAX, 0.05);
        assert_eq!(TERRAIN_MIN_Y, 0);
        assert_eq!(TERRAIN_HEIGHT, 256);
        assert_eq!(TERRAIN_DEFAULT_BLOCK, "minecraft:honeycomb_block");
    }

    /// RED FIRST (slice 0.1.11): the y-only skeleton of `final_density`. The
    /// expected numbers are re-derived by hand from the six density_function
    /// JSONs recorded in `tools/terrain_contract.json`, not from this code:
    /// y=41: floor_final -0.5 + ceiling_final -0.35 + coast (0.65 - 2*0.65/11)
    ///       + max(ceiling -2, floor (1 - 26*3/120)) = 0.03181818181818186
    /// y=42: the same rows one block up = -0.05227272727272725.
    #[test]
    fn the_y_only_density_matches_the_jars_density_functions() {
        assert_eq!(
            final_density_y_only(0),
            FINAL_DENSITY_MAX,
            "the bottom sum 1.9 is clamped to the jar's max 0.05"
        );
        assert!(
            (final_density_y_only(41) - 0.031_818_181_818_181_86).abs() < 1e-12,
            "y=41: {}",
            final_density_y_only(41)
        );
        assert!(
            (final_density_y_only(42) - (-0.052_272_727_272_727_25)).abs() < 1e-12,
            "y=42: {}",
            final_density_y_only(42)
        );
        assert_eq!(
            final_density_y_only(250),
            FINAL_DENSITY_MAX,
            "the top sum 1.5 is clamped to the jar's max 0.05"
        );
    }

    /// The y-only skeleton keeps the jar's two solid runs: the floor ends at
    /// 41 and the ceiling starts at 231. The numbers are re-derived by hand
    /// from the density rows in `tools/terrain_contract.json`:
    /// y=41: -0.5 - 0.35 + (0.65 - 2*0.65/11) + max(-2, 1 - 26*3/120)
    ///       = 0.03181818181818186;
    /// y=42: the same rows one block up = -0.05227272727272725;
    /// y=230: -0.5 - 0.35 + 23/29 = -1.65/29 = -0.05689655172413793;
    /// y=231: -0.5 - 0.275 + (-2 + 408/145) = 5.625/145 = 0.03879310344827586.
    #[test]
    fn the_y_only_skeleton_keeps_the_jars_two_runs() {
        let mut floor_top = TERRAIN_MIN_Y - 1;
        let mut y = TERRAIN_MIN_Y;
        while y < TERRAIN_MIN_Y + TERRAIN_HEIGHT && final_density_y_only(y) > 0.0 {
            floor_top = y;
            y += 1;
        }
        assert_eq!(floor_top, 41, "the first solid run ends at 41");
        assert!(final_density_y_only(41) > 0.0, "the last solid y");
        assert!(final_density_y_only(42) <= 0.0, "the first air y");
        let mut ceiling_bottom = TERRAIN_MIN_Y + TERRAIN_HEIGHT;
        let mut y = TERRAIN_MIN_Y + TERRAIN_HEIGHT - 1;
        while y >= TERRAIN_MIN_Y && final_density_y_only(y) > 0.0 {
            ceiling_bottom = y;
            y -= 1;
        }
        assert_eq!(ceiling_bottom, 231, "the second solid run starts at 231");
        assert!(final_density_y_only(230) <= 0.0, "the last air y under it");
        assert!(final_density_y_only(255) > 0.0, "the top of the block");
    }

    #[test]
    fn the_noise_specs_are_the_jars_octave_config() {
        for spec in [FLOOR_NOISE, CEILING_NOISE] {
            assert_eq!(spec.xz_scale, 0.66);
            assert_eq!(spec.y_scale, 0.2);
            assert_eq!(spec.first_octave, -5);
            assert_eq!(spec.amplitudes, [1.0, 0.5, 0.75, 0.5, 1.0, 1.0].as_slice());
        }
        assert_eq!(FLOOR_NOISE.id, "the_bumblezone:floor");
        assert_eq!(CEILING_NOISE.id, "the_bumblezone:ceiling");
    }

    /// RED FIRST (slice 0.1.13): the two noises move both solid-run boundaries
    /// per column. The expected boundaries are re-derived from the octave
    /// config by `tools/terrain_noise.py --probe <x> <z>` (an independent
    /// Python sampler of the same vanilla algorithm), not read from this code:
    /// column (0,0) floor top 46 / ceiling bottom 213; column (14,0) keeps the
    /// y-only 41 / 231. The biome-function term is 0 here: this test is the
    /// noise layer alone.
    #[test]
    fn the_noise_moves_both_run_boundaries_per_column() {
        let noise = TerrainNoise::new(20261105);
        let moved = ColumnTerrain::at(0, 0, &noise, 0.0);
        assert_eq!(
            (moved.floor_top, moved.ceiling_bottom),
            (46, 213),
            "the pinned boundaries at column (0,0)"
        );
        let kept = ColumnTerrain::at(14, 0, &noise, 0.0);
        assert_eq!(
            (kept.floor_top, kept.ceiling_bottom),
            (41, 231),
            "a column whose boundaries keep the y-only values"
        );
        assert!(moved.solid(41) && moved.solid(250), "both slabs stay solid");
        assert!(!moved.solid(47), "above the moved floor");
        assert!(!moved.solid(212), "below the moved ceiling");
    }

    /// The raw samples the boundaries are derived from, from the same
    /// independent probe (`--probe 0 0` prints them): the floor noise at its
    /// top and the ceiling noise at its bottom (f32, so a tolerance).
    #[test]
    fn the_noise_sampler_reads_the_reference_values() {
        let noise = TerrainNoise::new(20261105);
        let floor = noise.floor.sample(0, 46, 0);
        assert!(
            (floor - 0.441_846_67).abs() < 1e-6,
            "floor noise at [0,46,0]: {floor}"
        );
        let ceiling = noise.ceiling.sample(0, 213, 0);
        assert!(
            (ceiling - 0.419_036_95).abs() < 1e-6,
            "ceiling noise at [0,213,0]: {ceiling}"
        );
    }

    #[test]
    fn the_noise_is_deterministic_and_seeded() {
        let noise = TerrainNoise::new(20261105);
        let again = TerrainNoise::new(20261105);
        assert_eq!(
            ColumnTerrain::at(0, 0, &noise, 0.0),
            ColumnTerrain::at(0, 0, &again, 0.0),
            "the same seed gives the same column"
        );
        let other = TerrainNoise::new(20261106);
        assert_ne!(
            ColumnTerrain::at(0, 0, &noise, 0.0),
            ColumnTerrain::at(0, 0, &other, 0.0),
            "a different seed moves the column"
        );
        assert_ne!(
            noise.floor.sample(0, 41, 0),
            noise.ceiling.sample(0, 41, 0),
            "the two ids are two noises"
        );
    }

    /// The Java `BzBiomeHeightRegistry` table, recorded as values (depth and
    /// weight modifier per biome, in the carried biome order).
    #[test]
    fn the_biome_terrain_table_is_the_javas_registry() {
        let expected = [
            ("the_bumblezone:hive_pillar", 22.0f32, 0.35f32),
            ("the_bumblezone:hive_wall", 19.0, 0.25),
            ("the_bumblezone:pollinated_fields", 5.4, 0.9),
            ("the_bumblezone:pollinated_pillar", 22.5, 0.05),
            ("the_bumblezone:sugar_water_floor", -3.7, 0.75),
            ("the_bumblezone:crystal_canyon", 0.0, 0.75),
            ("the_bumblezone:floral_meadow", 0.2, 0.75),
            ("the_bumblezone:howling_constructs", 0.18, 0.78),
            ("the_bumblezone:bumbling_beepartments", 18.5, 0.225),
        ];
        for (index, (biome, depth, weight_modifier)) in expected.iter().enumerate() {
            assert_eq!(BIOMES[index], *biome);
            let want = BiomeTerrain {
                depth: *depth,
                weight_modifier: *weight_modifier,
            };
            assert_eq!(BIOME_TERRAIN[index], want, "{biome}");
        }
        let fallback = BiomeTerrain {
            depth: 4.0,
            weight_modifier: 1.0,
        };
        assert_eq!(BIOME_TERRAIN_DEFAULT, fallback, "the Java fallback");
    }

    /// The Java weight table's formula and its measured sum: the table is not
    /// normalised, so the 60 divisor scales a sum of 7.0187... down.
    #[test]
    fn the_biome_weights_are_the_javas_formula() {
        assert_eq!(biome_weight(0, 0), 10.0 / 0.2f32.sqrt() / 22.0);
        assert_eq!(biome_weight(1, 0), 10.0 / 1.2f32.sqrt() / 22.0);
        assert_eq!(
            biome_weight(0, 2),
            biome_weight(2, 0),
            "the window is symmetric"
        );
        let mut sum = 0.0f32;
        for x_offset in -2..=2 {
            for z_offset in -2..=2 {
                sum += biome_weight(x_offset, z_offset);
            }
        }
        assert!((sum - 7.018_747).abs() < 1e-4, "weight sum: {sum}");
    }

    /// RED FIRST (slice 0.1.14): the 5x5 weighted depth average, re-derived by
    /// `tools/terrain_noise.py --probe` (an independent Python sampler), not
    /// from this code: (0,0) 2.3090734481811523, (28,-13) -0.015816563740372658,
    /// (-56,-40) 2.573540449142456 (a uniform hive_pillar window:
    /// 22 * 7.0187... / 60).
    #[test]
    fn the_biome_influence_is_the_weighted_5x5_depth_average() {
        for (x, z, want) in [
            (0, 0, 2.309_073_448_181_152_3),
            (28, -13, -0.015_816_563_740_372_658),
            (-56, -40, 2.573_540_449_142_456),
        ] {
            let got = biome_function(x, z, 20261105);
            assert!((got - want).abs() < 1e-6, "biome_function({x},{z}): {got}");
        }
    }

    /// RED FIRST (slice 0.1.14): the biome term moves the solid runs. At
    /// (14,0) the +2.2438 term turns the noise-only slab (41/231) into a cave
    /// band 102..119 (floor top 101, ceiling bottom 120); at (0,0) the +2.3091
    /// term fills the whole column; at (28,-13) the -0.0158 term keeps both
    /// noise-only boundaries (41/232). Re-derived by `tools/terrain_noise.py`.
    #[test]
    fn the_biome_term_moves_the_run_boundaries() {
        let noise = TerrainNoise::new(20261105);
        let cave = ColumnTerrain::at(14, 0, &noise, biome_function(14, 0, 20261105));
        assert_eq!(
            (cave.floor_top, cave.ceiling_bottom),
            (101, 120),
            "the cave band"
        );
        assert!(cave.solid(101), "the cave floor");
        assert!(!cave.solid(102), "the first cave air");
        assert!(!cave.solid(119), "the last cave air");
        assert!(cave.solid(120), "the cave ceiling");
        let solid = ColumnTerrain::at(0, 0, &noise, biome_function(0, 0, 20261105));
        assert_eq!(
            (solid.floor_top, solid.ceiling_bottom),
            (255, 0),
            "the filled column"
        );
        assert!(solid.solid(0) && solid.solid(150) && solid.solid(255));
        let kept = ColumnTerrain::at(28, -13, &noise, biome_function(28, -13, 20261105));
        assert_eq!(
            (kept.floor_top, kept.ceiling_bottom),
            (41, 232),
            "the kept column"
        );
        let noise_only = ColumnTerrain::at(14, 0, &noise, 0.0);
        assert_eq!((noise_only.floor_top, noise_only.ceiling_bottom), (41, 231));
    }

    // ----- the jar's surface rule (the material rule over the terrain) -----

    /// One position's material-rule context, as the 26.3 surface worker binds
    /// it (`material_condition.rs`): the biome at the position, its y, the
    /// surface depth noise, the solid counts above and below, and the
    /// secondary depth noise.
    struct SurfaceContext<'a> {
        biome: &'a str,
        y: i32,
        depth: i32,
        stone_above: i32,
        stone_below: i32,
        secondary: f64,
    }

    /// The material the jar's rule gives at one position, if any. The mirror
    /// is the flat post-order list in `surface_data`, generated from
    /// `tools/surface_contract.json`.
    #[rustfmt::skip] // hand-formatted with its test table below
    fn surface_material(index: usize, context: &SurfaceContext<'_>) -> Option<&'static str> {
        match &surface_data::NODES[index] {
            surface_data::Node::Block(material) => Some(*material),
            surface_data::Node::Sequence(children) => children
                .iter()
                .find_map(|child| surface_material(*child, context)),
            surface_data::Node::Condition {
                condition,
                then_run,
            } => {
                if surface_condition(*condition, context) {
                    surface_material(*then_run, context)
                } else {
                    None
                }
            }
        }
    }

    /// One material condition, tested as the 26.3 worker tests it.
    #[rustfmt::skip] // hand-formatted with its test table below
    fn surface_condition(index: usize, context: &SurfaceContext<'_>) -> bool {
        match &surface_data::CONDITIONS[index] {
            surface_data::Condition::Biome(names) => names.contains(&context.biome),
            surface_data::Condition::YAbove {
                anchor,
                surface_depth_multiplier,
                add_stone_depth,
            } => {
                let y = context.y
                    + if *add_stone_depth {
                        context.stone_above
                    } else {
                        0
                    };
                y >= *anchor + context.depth * *surface_depth_multiplier
            }
            surface_data::Condition::StoneDepth {
                offset,
                add_surface_depth,
                secondary_depth_range,
                ceiling,
            } => {
                let stone = if *ceiling {
                    context.stone_below
                } else {
                    context.stone_above
                };
                let surface = if *add_surface_depth { context.depth } else { 0 };
                let secondary = if *secondary_depth_range == 0 {
                    0
                } else {
                    (((context.secondary + 1.0) / 2.0) * f64::from(*secondary_depth_range)) as i32
                };
                stone <= 1 + *offset + surface + secondary
            }
            surface_data::Condition::Not(child) => !surface_condition(*child, context),
        }
    }

    /// The compiled mirror names every material and condition the jar's
    /// `surface_rule` declares (`tools/surface_contract.json` carries the tree).
    #[test]
    fn the_surface_rule_is_the_jars_material_rule() {
        let materials: Vec<&str> = surface_data::NODES
            .iter()
            .filter_map(|node| match node {
                surface_data::Node::Block(material) => Some(*material),
                _ => None,
            })
            .collect();
        for want in [
            "minecraft:dirt",
            "minecraft:grass_block[snowy=false]",
            "minecraft:honeycomb_block",
            "the_bumblezone:beehive_beeswax",
            "the_bumblezone:carvable_wax",
            "the_bumblezone:carvable_wax[carving=wavy]",
            "the_bumblezone:filled_porous_honeycomb_block",
            "the_bumblezone:porous_honeycomb_block",
        ] {
            assert!(
                materials.contains(&want),
                "missing material {want}: {materials:?}"
            );
        }
        assert_eq!(materials.len(), 13, "the jar declares 13 block results");
        assert_eq!(
            surface_data::CONDITIONS.len(),
            25,
            "the jar declares 25 conditions"
        );
    }

    /// RED FIRST (slice 0.1.15): the rule's answer at exact contexts,
    /// re-derived by hand from the jar's tree, not read from the mirror. In a
    /// hive biome the top block is porous when `not y_above(40, x2, +stone)`
    /// holds (depth 0: 41 + 1 >= 40), filled when it does not (depth 3:
    /// 42 < 46), and the honeycomb fallback once the stone depth passes the
    /// band (10 > 1 + 3 + secondary). crystal_canyon paints carvable wax (the
    /// wavy variant inside a hollow: y 30 < 41), floral_meadow grass over
    /// dirt, bumbling_beepartments beeswax on the floor and the filled block on
    /// the ceiling above y 100; y 200 outside bumbling matches nothing.
    #[test]
    #[rustfmt::skip] // the case table is hand-aligned
    fn the_surface_rule_picks_the_jars_materials() {
        const POROUS: &str = "the_bumblezone:porous_honeycomb_block";
        const FILLED: &str = "the_bumblezone:filled_porous_honeycomb_block";
        const WAX: &str = "the_bumblezone:carvable_wax";
        const WAX_WAVY: &str = "the_bumblezone:carvable_wax[carving=wavy]";
        const BEESWAX: &str = "the_bumblezone:beehive_beeswax";
        const HONEYCOMB: &str = "minecraft:honeycomb_block";
        const GRASS: &str = "minecraft:grass_block[snowy=false]";
        const DIRT: &str = "minecraft:dirt";
        let case = |biome: &'static str, y: i32, depth: i32, stone_above: i32, secondary: f64| {
            SurfaceContext {
                biome,
                y,
                depth,
                stone_above,
                stone_below: 0,
                secondary,
            }
        };
        for (context, want) in [
            (
                case("the_bumblezone:hive_pillar", 41, 0, 1, 0.0),
                Some(POROUS),
            ),
            (
                case("the_bumblezone:hive_pillar", 41, 3, 1, 0.0),
                Some(FILLED),
            ),
            (
                case("the_bumblezone:hive_pillar", 41, 3, 10, 0.0),
                Some(HONEYCOMB),
            ),
            (
                case("the_bumblezone:crystal_canyon", 41, 0, 1, 0.0),
                Some(WAX),
            ),
            (
                case("the_bumblezone:crystal_canyon", 30, 0, 0, 0.0),
                Some(WAX_WAVY),
            ),
            (
                case("the_bumblezone:floral_meadow", 41, 0, 1, 0.0),
                Some(GRASS),
            ),
            (
                case("the_bumblezone:floral_meadow", 39, 0, 3, 0.0),
                Some(DIRT),
            ),
            (
                case("the_bumblezone:bumbling_beepartments", 41, 0, 1, 0.0),
                Some(BEESWAX),
            ),
            (
                case("the_bumblezone:hive_pillar", 200, 0, 1, 0.0),
                None,
            ),
        ] {
            assert_eq!(
                surface_material(surface_data::ROOT, &context),
                want,
                "{} at y {}",
                context.biome,
                context.y
            );
        }
        let ceiling = SurfaceContext {
            biome: "the_bumblezone:bumbling_beepartments",
            y: 120,
            depth: 0,
            stone_above: 0,
            stone_below: 1,
            secondary: 0.0,
        };
        assert_eq!(
            surface_material(surface_data::ROOT, &ceiling),
            Some(FILLED),
            "the ceiling block above y 100 in bumbling_beepartments"
        );
    }
}

/// A dependency-free reader for the six values the tests need from the
/// checked-in snapshot (R9 allows no serde in the package).
#[cfg(test)]
mod serde_json_like {
    #[derive(Debug)]
    pub struct Values {
        pub min_y: i32,
        pub height: i32,
        pub logical_height: i32,
        pub ambient_light: f32,
        pub has_skylight: bool,
        pub has_ceiling: bool,
        pub coordinate_scale: f64,
        pub monster_spawn_block_light_limit: i32,
        pub monster_spawn_light_level: i32,
        pub fixed_time: i32,
        pub has_raids: bool,
        pub respawn_anchor_works: bool,
        pub piglin_safe: bool,
        pub bed_works: bool,
        pub ultrawarm: bool,
        pub dimension: String,
        pub chunk_generator: String,
        pub biome_source: String,
        pub noise_settings: String,
    }

    pub fn parse_dimension(text: &str) -> Values {
        let number = |key: &str| -> f64 {
            let needle = format!("\"{key}\": ");
            let rest = text
                .split_once(&needle)
                .unwrap_or_else(|| panic!("no {key}"))
                .1;
            rest.split([',', '\n', '}'])
                .next()
                .unwrap_or_default()
                .trim()
                .parse::<f64>()
                .unwrap_or_else(|_| panic!("{key} is not a number"))
        };
        let boolean = |key: &str| -> bool {
            let needle = format!("\"{key}\": ");
            let rest = text
                .split_once(&needle)
                .unwrap_or_else(|| panic!("no {key}"))
                .1;
            rest.starts_with("true")
        };
        let string = |key: &str| -> String {
            let needle = format!("\"{key}\": \"");
            let rest = text
                .split_once(&needle)
                .unwrap_or_else(|| panic!("no {key}"))
                .1;
            rest.split_once('"')
                .unwrap_or_else(|| panic!("{key} unterminated"))
                .0
                .to_owned()
        };
        Values {
            min_y: number("min_y") as i32,
            height: number("height") as i32,
            logical_height: number("logical_height") as i32,
            ambient_light: number("ambient_light") as f32,
            has_skylight: boolean("has_skylight"),
            has_ceiling: boolean("has_ceiling"),
            coordinate_scale: number("coordinate_scale"),
            monster_spawn_block_light_limit: number("monster_spawn_block_light_limit") as i32,
            monster_spawn_light_level: number("monster_spawn_light_level") as i32,
            fixed_time: number("fixed_time") as i32,
            has_raids: boolean("has_raids"),
            respawn_anchor_works: boolean("respawn_anchor_works"),
            piglin_safe: boolean("piglin_safe"),
            bed_works: boolean("bed_works"),
            ultrawarm: boolean("ultrawarm"),
            dimension: string("dimension"),
            chunk_generator: string("chunk_generator"),
            biome_source: string("biome_source"),
            noise_settings: string("noise_settings"),
        }
    }
}
