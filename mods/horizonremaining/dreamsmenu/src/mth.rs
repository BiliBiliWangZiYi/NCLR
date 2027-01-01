// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Vanilla 26.4's sines and its seeded random numbers.
use std::sync::OnceLock;

const SCALE: f64 = 10430.378350470453;

fn table() -> &'static [f32] {
    static SINE: OnceLock<Vec<f32>> = OnceLock::new();
    SINE.get_or_init(|| {
        let mut t: Vec<f32> = (0..65536).map(|i| (i as f64 / SCALE).sin() as f32).collect();
        (t[0], t[16384], t[32768], t[49152]) = (0.0, 1.0, 0.0, -1.0);
        t
    })
}
pub fn sin(v: f32) -> f32 {
    let v = v as f64;
    let at = table()[((v.abs() * SCALE + 0.5) as i64 & 65535) as usize];
    if v >= 0.0 { at } else { -at }
}
pub fn cos(v: f32) -> f32 {
    table()[(((v as f64).abs() * SCALE + 16384.5) as i64 & 65535) as usize]
}
pub fn lerp(t: f32, a: f32, b: f32) -> f32 {
    a + t * (b - a)
}

/// `RandomSource.create(seed)`: the same numbers for the same seed, as in Java.
pub struct Random(u64);

impl Random {
    const MULTIPLIER: u64 = 0x5_DEEC_E66D;

    pub fn new(seed: i64) -> Self {
        Self((seed as u64 ^ Self::MULTIPLIER) & ((1 << 48) - 1))
    }
    fn next(&mut self, bits: u32) -> i32 {
        self.0 = self.0.wrapping_mul(Self::MULTIPLIER).wrapping_add(11) & ((1 << 48) - 1);
        (self.0 >> (48 - bits)) as i32
    }
    pub fn int(&mut self, bound: i32) -> i32 {
        if bound & (bound - 1) == 0 {
            return ((i64::from(bound) * i64::from(self.next(31))) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let value = bits % bound;
            if bits.wrapping_sub(value).wrapping_add(bound - 1) >= 0 {
                return value;
            }
        }
    }
    pub fn float(&mut self) -> f32 {
        self.next(24) as f32 / (1 << 24) as f32
    }
    pub fn double(&mut self) -> f64 {
        let high = i64::from(self.next(26)) << 27;
        (high + i64::from(self.next(27))) as f64 / (1_i64 << 53) as f64
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn random_is_javas() {
        // new java.util.Random(42): nextInt(100) three times
        let mut r = super::Random::new(42);
        assert_eq!([r.int(100), r.int(100), r.int(100)], [30, 63, 48]);
    }
}
