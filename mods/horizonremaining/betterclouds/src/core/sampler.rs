// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! Cloud noise field sampler (`Sampler.java`) and weather cloudiness (`CloudinessProvider.java`).

use crate::core::hash::hash_to_float;
use crate::core::noise::{LegacyRandom, NoiseStack, SimplexNoise};
use crate::core::settings::DEFAULT_NOISE_OCTAVES;

/// Region blend scale in blocks (`Sampler.REGION_SIZE`).
pub const REGION_SIZE: f32 = 2048.0;

/// Base fuzziness threshold (`Sampler.BASE_FUZZINESS`).
pub const BASE_FUZZINESS: f32 = 0.9;

/// Cloud density noise field constructed from a world biome-zoom seed and octave presets.
#[derive(Clone, Debug)]
pub struct Sampler {
    seed: i64,
    region_noise: SimplexNoise,
    coverage_noise: SimplexNoise,
    detail_noises: Vec<NoiseStack>,
}

impl Sampler {
    /// Builds a sampler with the default octave lists from `noise_presets.json`.
    pub fn with_default_octaves(seed: i64) -> Self {
        Self::new(seed, DEFAULT_NOISE_OCTAVES)
    }

    /// Builds a sampler consuming `LegacyRandom` in the exact order of `Sampler.java`:
    /// 1. `region_random = LegacyRandom::new(random.next_int() as i64)`
    /// 2. `region_noise = SimplexNoise::new(&mut region_random)`
    /// 3. `coverage_noise = SimplexNoise::new(&mut random)`
    /// 4. One [`NoiseStack`] per octave list, constructing a `SimplexNoise` for every integer
    ///    octave from `max` down to `min` (consuming `random` even when an octave is omitted).
    pub fn new<T: AsRef<[i32]>>(seed: i64, octave_lists: &[T]) -> Self {
        let mut random = LegacyRandom::new(seed);
        let mut region_random = LegacyRandom::new(random.next_int() as i64);

        let region_noise = SimplexNoise::new(&mut region_random);
        let coverage_noise = SimplexNoise::new(&mut random);

        let mut detail_noises = Vec::with_capacity(octave_lists.len());
        for list in octave_lists {
            let octaves = list.as_ref();
            if octaves.is_empty() {
                continue;
            }
            let min = *octaves.iter().min().unwrap();
            let max = *octaves.iter().max().unwrap();
            let norm = 2.0_f64.powi(max - min + 1) - 1.0;

            let mut stack = NoiseStack::new();
            for octave in (min..=max).rev() {
                let noise = SimplexNoise::with_skipped_offsets(&mut random, false);
                if octaves.contains(&octave) {
                    let freq = 2.0_f64.powi(octave);
                    let amp = (2.0_f64.powi(max - octave) / norm) as f32;
                    stack.add(noise, freq, amp);
                }
            }
            detail_noises.push(stack);
        }

        Self {
            seed,
            region_noise,
            coverage_noise,
            detail_noises,
        }
    }

    /// Returns the world seed used by this sampler.
    #[inline]
    pub fn seed(&self) -> i64 {
        self.seed
    }

    /// Evaluates a single detail stack (used in tests and diagnostics).
    #[inline]
    pub fn detail_noise(&self, stack_index: usize, x: f64, z: f64) -> f32 {
        self.detail_noises[stack_index].get2(x, z)
    }

    /// Samples cloud density at world block coordinates `(x, z)` matching `Sampler#sample`.
    ///
    /// Returns a value `<= 0.0` for clear sky, or `> 0.0` for cloud height/thickness.
    #[inline]
    pub fn sample(&self, x: i32, z: i32, cloudiness: f32, fuzziness: f32, scale: f32) -> f32 {
        if self.detail_noises.is_empty() {
            return 0.0;
        }

        let detail_x = ((x as f32 / scale) / 128.0_f32) as f64;
        let detail_z = ((z as f32 / scale) / 128.0_f32) as f64;

        let mut value: f64 = if self.detail_noises.len() > 1 {
            let reg_x = (x as f32 / REGION_SIZE) as f64;
            let reg_z = (z as f32 / REGION_SIZE) as f64;
            let region_noise_value = (self.region_noise.get2(reg_x, reg_z) as f64 * 0.5 + 0.5)
                * (self.detail_noises.len() as f64);
            let noise_ind_i32 = region_noise_value as i32;
            let n = self.detail_noises.len();
            let idx1 = noise_ind_i32.clamp(0, (n - 1) as i32) as usize;
            let idx2 = (idx1 + 1) % n;
            let t = (region_noise_value - noise_ind_i32 as f64).clamp(0.0, 1.0);
            let blend = t.powf(5.0);
            let v1 = self.detail_noises[idx1].get2(detail_x, detail_z) as f64;
            let v2 = self.detail_noises[idx2].get2(detail_x, detail_z) as f64;
            lerp_f64(blend, v1, v2)
        } else {
            self.detail_noises[0].get2(detail_x, detail_z) as f64
        };

        value = value / 2.0 + 0.5;
        value = (value - (1.0_f32 - cloudiness) as f64) / (cloudiness as f64);

        let cov_x = (x as f32 / 1024.0_f32) as f64;
        let cov_z = (z as f32 / 1024.0_f32) as f64;
        let cov = self.coverage_noise.get2(cov_x, cov_z) as f64;
        value *= smoothstep_f64(-0.6 * (cloudiness as f64) - 0.5, -0.6 * (cloudiness as f64), cov);

        let random = hash_to_float(self.seed, &[b'B' as i32, x, z]);
        if (random as f64) > value + (BASE_FUZZINESS - fuzziness) as f64 {
            value = 0.0;
        }
        value as f32
    }

    /// Deterministic horizontal X placement jitter in `[0, 1)` (`Sampler#randomOffsetX`).
    #[inline]
    pub fn random_offset_x(&self, x: i32, z: i32, pass: i32) -> f32 {
        hash_to_float(self.seed, &[b'S' as i32, x, z, b'X' as i32, pass])
    }

    /// Deterministic horizontal Z placement jitter in `[0, 1)` (`Sampler#randomOffsetZ`).
    #[inline]
    pub fn random_offset_z(&self, x: i32, z: i32, pass: i32) -> f32 {
        hash_to_float(self.seed, &[b'S' as i32, x, z, b'Z' as i32, pass])
    }
}

/// Linear interpolation matching `Mth.lerp(double delta, double start, double end)`.
#[inline]
pub fn lerp_f64(delta: f64, start: f64, end: f64) -> f64 {
    start + delta * (end - start)
}

/// Cubic Hermite smoothstep in `f64` matching `Sampler#smoothstep`.
#[inline]
pub fn smoothstep_f64(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Computes cloud coverage in `[0.0, 1.0]` from rain and thunder gradients
/// (`CloudinessProvider#getCloudiness`, without Serene Seasons).
#[inline]
pub fn cloudiness_from_weather(rain: f32, thunder: f32) -> f32 {
    let weather = (0.6_f32 * rain).max(thunder);
    (weather * 0.3_f32 + 0.5_f32).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detail_noise_matches_java_oracle_bit_exact() {
        // Vectors from Oracle.java (JDK 21).
        let cases: &[(i64, usize, f64, f64, u32)] = &[
            (1337, 0, 0.0, 0.0, 0x3db6af1e),
            (1337, 0, 1.25, -3.5, 0xbe7062b7),
            (1337, 0, -12.75, 44.125, 0xbcdd4960),
            (1337, 0, 100.0, -250.5, 0x3ebd70e4),
            (1337, 1, 0.0, 0.0, 0x3e892eb0),
            (1337, 1, 1.25, -3.5, 0x3eceaabb),
            (1337, 1, -12.75, 44.125, 0xbecc7aae),
            (1337, 1, 100.0, -250.5, 0x3eed1b8a),
            (1337, 2, 0.0, 0.0, 0x3e976fc1),
            (1337, 2, 1.25, -3.5, 0x3d809928),
            (1337, 2, -12.75, 44.125, 0x3e90a7df),
            (1337, 2, 100.0, -250.5, 0x3da6c558),
            (1337, 3, 0.0, 0.0, 0xbe6db4bb),
            (1337, 3, 1.25, -3.5, 0xbd944d4f),
            (1337, 3, -12.75, 44.125, 0xbd06ca10),
            (1337, 3, 100.0, -250.5, 0x3d5997ce),
            (-42, 0, 0.0, 0.0, 0xbea66ee3),
            (-42, 0, 1.25, -3.5, 0xbe17b360),
            (-42, 0, -12.75, 44.125, 0x3e0c39dc),
            (-42, 0, 100.0, -250.5, 0xbecf0bc4),
            (-42, 1, 0.0, 0.0, 0xbdbb92f6),
            (-42, 1, 1.25, -3.5, 0xbe83a91a),
            (-42, 1, -12.75, 44.125, 0xbe9bd962),
            (-42, 1, 100.0, -250.5, 0xbe2221da),
            (-42, 2, 0.0, 0.0, 0xbeaeff4e),
            (-42, 2, 1.25, -3.5, 0xbd3c1ced),
            (-42, 2, -12.75, 44.125, 0xbe958a23),
            (-42, 2, 100.0, -250.5, 0xbdeefeb3),
            (-42, 3, 0.0, 0.0, 0xbe66ed1d),
            (-42, 3, 1.25, -3.5, 0x3e295bb7),
            (-42, 3, -12.75, 44.125, 0x3e3d34de),
            (-42, 3, 100.0, -250.5, 0x3f254f10),
        ];

        let s1337 = Sampler::with_default_octaves(1337);
        let sm42 = Sampler::with_default_octaves(-42);
        for &(seed, stack, x, z, expected_bits) in cases {
            let s = if seed == 1337 { &s1337 } else { &sm42 };
            let got = s.detail_noise(stack, x, z);
            assert_eq!(
                got.to_bits(),
                expected_bits,
                "detail_noise mismatch for seed={seed} stack={stack} ({x},{z}): got 0x{:08x} ({got})",
                got.to_bits()
            );
        }
    }

    #[test]
    fn sample_grid_matches_java_oracle_bit_exact() {
        // Non-zero and zero entries from Oracle.java over the 2 seeds x 3 cloudiness x 20 grid points.
        let non_zero: &[(i64, u32, i32, i32, u32)] = &[
            (1337, 0.65_f32.to_bits(), -256, 64, 0x3e63393e),
            (1337, 0.65_f32.to_bits(), 0, 0, 0x3e9953e3),
            (1337, 0.65_f32.to_bits(), 512, 420, 0x3ebd0ab3),
            (1337, 0.80_f32.to_bits(), -256, -300, 0x3e952de5),
            (1337, 0.80_f32.to_bits(), -256, 64, 0x3ebc4f42),
            (1337, 0.80_f32.to_bits(), 0, -300, 0x3edf4474),
            (1337, 0.80_f32.to_bits(), 0, 0, 0x3edc9429),
            (1337, 0.80_f32.to_bits(), 512, 420, 0x3f05adfd),
            (-7777777777777, 0.65_f32.to_bits(), 512, 0, 0x3e9eb1b6),
            (-7777777777777, 0.80_f32.to_bits(), 0, 64, 0x3e88498a),
            (-7777777777777, 0.80_f32.to_bits(), 105, -300, 0x3ede9763),
            (-7777777777777, 0.80_f32.to_bits(), 105, 0, 0x3ec4180c),
            (-7777777777777, 0.80_f32.to_bits(), 512, 0, 0x3ee0f065),
        ];

        for &seed in &[1337_i64, -7777777777777_i64] {
            let s = Sampler::with_default_octaves(seed);
            for &c in &[0.5_f32, 0.65_f32, 0.8_f32] {
                for &x in &[-256, -5, 0, 105, 512] {
                    for &z in &[-300, 0, 64, 420] {
                        let expected_bits = non_zero
                            .iter()
                            .find(|&&(es, ec, ex, ez, _)| es == seed && ec == c.to_bits() && ex == x && ez == z)
                            .map(|&(_, _, _, _, b)| b)
                            .unwrap_or(0x0000_0000);
                        let got = s.sample(x, z, c, 1.0, 1.0);
                        assert_eq!(
                            got.to_bits(),
                            expected_bits,
                            "sample mismatch for seed={seed} c={c} ({x},{z}): got 0x{:08x} ({got}), expected 0x{expected_bits:08x}",
                            got.to_bits()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn cloudiness_matches_weather_formula() {
        assert_eq!(cloudiness_from_weather(0.0, 0.0), 0.5);
        assert_eq!(cloudiness_from_weather(1.0, 0.0), 0.6_f32 * 0.3_f32 + 0.5_f32);
        assert_eq!(cloudiness_from_weather(1.0, 1.0), 0.8_f32);
        assert_eq!(cloudiness_from_weather(0.0, 2.0), 1.0);
    }
}
