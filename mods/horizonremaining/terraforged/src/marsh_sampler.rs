//! Original swamp-surface material noise and Java double-literal comparisons.
//! Adapted from MIT ReTerraForged SwampSurfaceFeature; see LICENSE-RETERRAFORGED.
use crate::{
    graph::{GraphError, Noise},
    java_random::JavaRandom,
    noises,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Clay,
    Gravel,
    Dirt,
}
impl Material {
    pub fn id(self) -> &'static str {
        match self {
            Self::Clay => "minecraft:clay",
            Self::Gravel => "minecraft:gravel",
            Self::Dirt => "minecraft:dirt",
        }
    }
}
#[derive(Clone, Debug)]
pub struct MarshSampler {
    material: Noise,
    permutation: [u8; 256],
}
impl MarshSampler {
    pub fn new() -> Result<Self, GraphError> {
        // Biome-info noise uses a fixed permutation independent of the world.
        // The three unused double offsets still advance Java's RNG twice each.
        let mut random = JavaRandom::new(2345);
        for _ in 0..6 {
            random.next_i32();
        }
        let mut permutation = std::array::from_fn(|i| i as u8);
        for i in 0..256 {
            let offset = random
                .bounded_i32(256 - i as i32)
                .expect("positive shuffle bound");
            permutation.swap(i, i + offset as usize);
        }
        Ok(Self {
            material: noises::warp_white(noises::simplex(23, 40, 2)?, 213, 2, 4.0)?,
            permutation,
        })
    }
    /// Single-octave simplex noise deciding whether the water surface is replaced.
    /// Keep the three corner contributions in double precision through the sign test.
    pub fn biome_info(&self, x: i32, z: i32) -> f64 {
        let (x, z) = (f64::from(x) * 0.25, f64::from(z) * 0.25);
        let root = 3.0f64.sqrt();
        let skew = (x + z) * (0.5 * (root - 1.0));
        let unskew = (3.0 - root) / 6.0;
        let (i, j) = ((x + skew).floor(), (z + skew).floor());
        let origin = (i + j) * unskew;
        let (dx, dz) = (x - (i - origin), z - (j - origin));
        let p = |index: i32| i32::from(self.permutation[(index & 255) as usize]);
        let corner = |u: i32, v: i32| {
            let offset = f64::from(u + v) * unskew;
            let a = dx - f64::from(u) + offset;
            let b = dz - f64::from(v) + offset;
            let weight = (0.5 - a * a - b * b).max(0.0);
            let dot = match p(i as i32 + u + p(j as i32 + v)) % 12 {
                0 => a + b,
                1 => b - a,
                2 => a - b,
                3 => -a - b,
                4 | 6 => a,
                5 | 7 => -a,
                8 | 10 => b,
                _ => -b,
            };
            let squared = weight * weight;
            squared * squared * dot
        };
        let middle = if dx > dz { corner(1, 0) } else { corner(0, 1) };
        70.0 * (corner(0, 0) + middle + corner(1, 1))
    }
    pub fn value(&self, x: i32, z: i32) -> f32 {
        self.material.compute(x as f32, z as f32, 0)
    }
    pub fn material(&self, x: i32, y: i32, z: i32, water_y: i32) -> Material {
        Self::select(self.value(x, z), y, water_y)
    }
    pub fn select(value: f32, y: i32, water_y: i32) -> Material {
        // Java promotes the float operand for the source's 0.6/0.75 double literals.
        if f64::from(value) > 0.6 {
            if f64::from(value) < 0.75 && y < water_y {
                Material::Clay
            } else {
                Material::Gravel
            }
        } else {
            Material::Dirt
        }
    }
}
