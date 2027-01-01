// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Minecraft 26.3 LegacyRandomSource / SimplexNoise / NoiseStack compatible math.

//! Self-contained, pure-Rust implementations of Minecraft 26.3's `LegacyRandomSource`,
//! `SimplexNoise`, and `NoiseStack` with bit-exact parity.

/// Java 48-bit linear congruential generator matching Minecraft's `LegacyRandomSource`
/// (and `WorldgenRandom` wrapping it, which forwards `next`/`nextInt`/`nextDouble` identically).
#[derive(Clone, Debug)]
pub struct LegacyRandom {
    state: u64,
}

impl LegacyRandom {
    const MULTIPLIER: u64 = 0x5DEE_CE66_D;
    const ADDEND: u64 = 11;
    const MASK: u64 = (1u64 << 48) - 1;

    /// Initializes the LCG state with `(seed ^ 0x5DEECE66D) & ((1 << 48) - 1)`.
    #[inline]
    pub fn new(seed: i64) -> Self {
        Self {
            state: ((seed as u64) ^ Self::MULTIPLIER) & Self::MASK,
        }
    }

    /// Advances the LCG and returns the top `bits` bits as a signed 32-bit integer.
    #[inline]
    pub fn next_bits(&mut self, bits: u32) -> i32 {
        self.state = (self.state.wrapping_mul(Self::MULTIPLIER).wrapping_add(Self::ADDEND)) & Self::MASK;
        (self.state >> (48 - bits)) as i32
    }

    /// Returns a 32-bit signed integer (`next(32)`).
    #[inline]
    pub fn next_int(&mut self) -> i32 {
        self.next_bits(32)
    }

    /// Returns a uniformly distributed integer in `[0, bound)`.
    ///
    /// Uses the exact power-of-two fast path and signed-overflow rejection loop from Java.
    #[inline]
    pub fn next_int_bound(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "bound must be positive");
        if (bound & (bound - 1)) == 0 {
            return (((bound as i64) * (self.next_bits(31) as i64)) >> 31) as i32;
        }
        loop {
            let bits = self.next_bits(31);
            let val = bits % bound;
            if bits.wrapping_sub(val).wrapping_add(bound - 1) >= 0 {
                return val;
            }
        }
    }

    /// Returns a 64-bit signed integer matching Java `((long) next(32) << 32) + next(32)`.
    #[inline]
    pub fn next_long(&mut self) -> i64 {
        let hi = self.next_bits(32) as i64;
        let lo = self.next_bits(32) as i64;
        (hi << 32).wrapping_add(lo)
    }

    /// Returns a double in `[0.0, 1.0)` matching Java `LegacyRandomSource#nextDouble`.
    #[inline]
    pub fn next_double(&mut self) -> f64 {
        const SCALE: f64 = 1.0 / ((1u64 << 53) as f64);
        let hi = self.next_bits(26) as i64;
        let lo = self.next_bits(27) as i64;
        (((hi << 27) + lo) as f64) * SCALE
    }
}

/// 2D/3D simplex noise matching Minecraft 26.3's `SimplexNoise`.
#[derive(Clone, Debug)]
pub struct SimplexNoise {
    xo: f64,
    yo: f64,
    zo: f64,
    p: [u8; 256],
}

impl SimplexNoise {
    const GRADIENTS: [[i32; 3]; 16] = [
        [1, 1, 0],
        [-1, 1, 0],
        [1, -1, 0],
        [-1, -1, 0],
        [1, 0, 1],
        [-1, 0, 1],
        [1, 0, -1],
        [-1, 0, -1],
        [0, 1, 1],
        [0, -1, 1],
        [0, 1, -1],
        [0, -1, -1],
        [1, 1, 0],
        [0, -1, 1],
        [-1, 1, 0],
        [0, -1, -1],
    ];

    /// Constructs a `SimplexNoise` with `skip_offsets = false` (offset scale `256.0`),
    /// matching `new SimplexNoise(random)` in Minecraft 26.3.
    pub fn new(random: &mut LegacyRandom) -> Self {
        Self::with_skipped_offsets(random, false)
    }

    /// Constructs a `SimplexNoise`, consuming 3 `next_double` calls and 256 `next_int_bound`
    /// calls in exact Minecraft 26.3 order.
    pub fn with_skipped_offsets(random: &mut LegacyRandom, skip_offsets: bool) -> Self {
        let scale = if skip_offsets { 0.0 } else { 256.0 };
        let xo = random.next_double() * scale;
        let yo = random.next_double() * scale;
        let zo = random.next_double() * scale;

        let mut p = [0u8; 256];
        for (i, slot) in p.iter_mut().enumerate() {
            *slot = i as u8;
        }
        for i in 0..256usize {
            let j = i + random.next_int_bound((256 - i) as i32) as usize;
            p.swap(i, j);
        }

        Self { xo, yo, zo, p }
    }

    #[inline]
    fn permute(&self, x: i32) -> usize {
        self.p[(x & 255) as usize] as usize
    }

    #[inline]
    fn floor_f64(v: f64) -> i32 {
        let i = v as i32;
        if v < i as f64 { i - 1 } else { i }
    }

    #[inline]
    fn corner(grad_idx: usize, x: f64, y: f64, z: f64, r: f64) -> f64 {
        let mut t = r - x * x - y * y - z * z;
        if t < 0.0 {
            return 0.0;
        }
        t *= t;
        let g = Self::GRADIENTS[grad_idx];
        t * t * (g[0] as f64 * x + g[1] as f64 * y + g[2] as f64 * z)
    }

    /// Evaluates 2D simplex noise, matching `SimplexNoise#getValue(double, double)` -> `float`.
    #[inline]
    pub fn get2(&self, x: f64, y: f64) -> f32 {
        let sqrt_3 = 3.0_f64.sqrt();
        let f2 = 0.5 * (sqrt_3 - 1.0);
        let g2 = (3.0 - sqrt_3) / 6.0;

        let x = x + self.xo;
        let y = y + self.yo;

        let s = (x + y) * f2;
        let i = Self::floor_f64(x + s);
        let j = Self::floor_f64(y + s);
        let t = (i + j) as f64 * g2;
        let x0 = x - (i as f64 - t);
        let y0 = y - (j as f64 - t);

        let (i1, j1) = if x0 > y0 { (1, 0) } else { (0, 1) };

        let ii = i & 255;
        let jj = j & 255;
        let g0 = self.permute(ii + self.permute(jj) as i32) % 12;
        let g1 = self.permute(ii + i1 + self.permute(jj + j1) as i32) % 12;
        let g2_idx = self.permute(ii + 1 + self.permute(jj + 1) as i32) % 12;

        let n0 = Self::corner(g0, x0, y0, 0.0, 0.5);
        let n1 = Self::corner(g1, x0 - i1 as f64 + g2, y0 - j1 as f64 + g2, 0.0, 0.5);
        let n2 = Self::corner(g2_idx, x0 - 1.0 + 2.0 * g2, y0 - 1.0 + 2.0 * g2, 0.0, 0.5);
        (70.0 * (n0 + n1 + n2)) as f32
    }

    /// Evaluates 3D simplex noise, matching `SimplexNoise#getValue(double, double, double)` -> `float`.
    #[inline]
    pub fn get3(&self, x: f64, y: f64, z: f64) -> f32 {
        let x = x + self.xo;
        let y = y + self.yo;
        let z = z + self.zo;

        let s = (x + y + z) * (1.0 / 3.0);
        let i = Self::floor_f64(x + s);
        let j = Self::floor_f64(y + s);
        let k = Self::floor_f64(z + s);
        let t = (i + j + k) as f64 * (1.0 / 6.0);
        let x0 = x - (i as f64 - t);
        let y0 = y - (j as f64 - t);
        let z0 = z - (k as f64 - t);

        let (i1, j1, k1, i2, j2, k2) = if x0 >= y0 {
            if y0 >= z0 {
                (1, 0, 0, 1, 1, 0)
            } else if x0 >= z0 {
                (1, 0, 0, 1, 0, 1)
            } else {
                (0, 0, 1, 1, 0, 1)
            }
        } else if y0 < z0 {
            (0, 0, 1, 0, 1, 1)
        } else if x0 < z0 {
            (0, 1, 0, 0, 1, 1)
        } else {
            (0, 1, 0, 1, 1, 0)
        };

        let ii = i & 255;
        let jj = j & 255;
        let kk = k & 255;
        let g0 = self.permute(ii + self.permute(jj + self.permute(kk) as i32) as i32) % 12;
        let g1 = self.permute(ii + i1 + self.permute(jj + j1 + self.permute(kk + k1) as i32) as i32) % 12;
        let g2 = self.permute(ii + i2 + self.permute(jj + j2 + self.permute(kk + k2) as i32) as i32) % 12;
        let g3 = self.permute(ii + 1 + self.permute(jj + 1 + self.permute(kk + 1) as i32) as i32) % 12;

        let n0 = Self::corner(g0, x0, y0, z0, 0.6);
        let n1 = Self::corner(
            g1,
            x0 - i1 as f64 + 1.0 / 6.0,
            y0 - j1 as f64 + 1.0 / 6.0,
            z0 - k1 as f64 + 1.0 / 6.0,
            0.6,
        );
        let n2 = Self::corner(
            g2,
            x0 - i2 as f64 + 1.0 / 3.0,
            y0 - j2 as f64 + 1.0 / 3.0,
            z0 - k2 as f64 + 1.0 / 3.0,
            0.6,
        );
        let n3 = Self::corner(g3, x0 - 0.5, y0 - 0.5, z0 - 0.5, 0.6);
        (32.0 * (n0 + n1 + n2 + n3)) as f32
    }
}

/// One frequency/amplitude layer in a [`NoiseStack`].
#[derive(Clone, Debug)]
struct NoiseLayer {
    noise: SimplexNoise,
    freq: f64,
    amp: f32,
}

/// Multi-octave sum of [`SimplexNoise`] layers matching Minecraft 26.3's `NoiseStack`.
#[derive(Clone, Debug, Default)]
pub struct NoiseStack {
    layers: Vec<NoiseLayer>,
}

impl NoiseStack {
    /// Creates an empty stack.
    pub fn new() -> Self {
        Self { layers: Vec::new() }
    }

    /// Appends a noise layer with the given frequency and `f32` amplitude.
    pub fn add(&mut self, noise: SimplexNoise, freq: f64, amp: f32) {
        self.layers.push(NoiseLayer { noise, freq, amp });
    }

    /// Evaluates the sum in `f32` precision, matching `NoiseStack#get(double, double)`.
    #[inline]
    pub fn get2(&self, x: f64, z: f64) -> f32 {
        let mut sum = 0.0_f32;
        for layer in &self.layers {
            sum += layer.amp * layer.noise.get2(x * layer.freq, z * layer.freq);
        }
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_mc26_3_pinned_vectors() {
        // Pinned vectors verified against the Minecraft 26.3 JAR (Horizon noise/mod.rs + Oracle.java).
        let mut rng = LegacyRandom::new(0);
        let simplex = SimplexNoise::with_skipped_offsets(&mut rng, true);
        assert_eq!(rng.next_long(), -6819959017335327829_i64);
        assert_eq!(simplex.get2(0.25, 0.75).to_bits(), 3146180247_u32);
        assert_eq!(simplex.get3(0.25, 0.5, 0.75).to_bits(), 1062011824_u32);
    }
}
