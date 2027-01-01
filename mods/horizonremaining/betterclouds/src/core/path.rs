// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! Cloud drift spline path (`RandomPath.java`, `static/path.bin`) and cloud tick wrapping
//! (`CloudRenderCoordinator.java`).

/// Number of ticks between consecutive control points in `path.bin` (`RandomPath.TICKS_PER_POINT`).
pub const TICKS_PER_POINT: i32 = 20;

/// Shader time wrap period in ticks (`CloudRenderer.CLOUD_TIME_PERIOD_TICKS`).
pub const CLOUD_TIME_PERIOD_TICKS: i64 = 320_000;

/// Bundled upstream `path.bin` (MPL-2.0, 10,784 big-endian `(x, z)` control points).
const BUNDLED_PATH_BYTES: &[u8] = include_bytes!("../../assets/betterclouds/path.bin");

/// Wraps a raw clock tick value for the cloud generator (`Math.floorMod(time, Integer.MAX_VALUE)`).
#[inline]
pub fn cloud_ticks_for_generator(raw_time: i64) -> i64 {
    raw_time.rem_euclid(i32::MAX as i64)
}

/// Wraps generator cloud ticks for the cloud shader (`Math.floorMod(trueTicks, 320_000)`).
#[inline]
pub fn cloud_ticks_for_shader(true_cloud_ticks: i64) -> i64 {
    true_cloud_ticks.rem_euclid(CLOUD_TIME_PERIOD_TICKS)
}

/// Catmull-Rom spline path governing horizontal cloud drift.
#[derive(Clone, Debug)]
pub struct RandomPath {
    path: Vec<i32>,
    points: usize,
    path_wrap: i64,
}

impl RandomPath {
    /// Loads the bundled `assets/betterclouds/path.bin`, falling back to a straight `-X` path
    /// if the bytes are somehow invalid.
    pub fn bundled() -> Self {
        Self::from_bytes(BUNDLED_PATH_BYTES).unwrap_or_else(Self::fallback)
    }

    /// Parses big-endian `i32` `(x, z)` pairs from raw bytes matching `RandomPath#initialize`.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let int_count = bytes.len() / 4;
        if int_count < 4 || int_count % 2 != 0 {
            return None;
        }
        let mut path = Vec::with_capacity(int_count);
        for chunk in bytes.chunks_exact(4) {
            path.push(i32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
        }
        let points = path.len() / 2;
        let path_wrap = 2_i64 * (path[path.len() - 2] as i64) - (path[path.len() - 4] as i64);
        Some(Self {
            path,
            points,
            path_wrap,
        })
    }

    /// Straight `-X` fallback path used by upstream if `path.bin` cannot be loaded.
    pub fn fallback() -> Self {
        let mut path = vec![0_i32; 16];
        for i in (0..path.len()).step_by(2) {
            path[i] = -(i as i32) * TICKS_PER_POINT;
            path[i + 1] = 0;
        }
        let points = path.len() / 2;
        let path_wrap = 2_i64 * (path[path.len() - 2] as i64) - (path[path.len() - 4] as i64);
        Self {
            path,
            points,
            path_wrap,
        }
    }

    /// Number of `(x, z)` control points in the path.
    #[inline]
    pub fn points(&self) -> usize {
        self.points
    }

    /// X-axis wrap offset added on each full cycle through the path.
    #[inline]
    pub fn path_wrap(&self) -> i64 {
        self.path_wrap
    }

    /// Smooth X drift position in world blocks (`RandomPath#getPathX`).
    #[inline]
    pub fn path_x(&self, ticks: i64, tick_delta: f32, travel_speed: f64) -> f64 {
        self.get_path_smooth(ticks, tick_delta, travel_speed, 0)
    }

    /// Smooth Z drift position in world blocks (`RandomPath#getPathZ`).
    #[inline]
    pub fn path_z(&self, ticks: i64, tick_delta: f32, travel_speed: f64) -> f64 {
        self.get_path_smooth(ticks, tick_delta, travel_speed, 1)
    }

    fn get_path_smooth(&self, ticks: i64, tick_delta: f32, travel_speed: f64, coord: usize) -> f64 {
        // Two-term sum preserves sub-tick precision at large tick values (matching Java).
        let x = ((ticks as f64) * travel_speed / (TICKS_PER_POINT as f64)
            + (tick_delta as f64) * travel_speed / (TICKS_PER_POINT as f64))
            .max(0.0);

        let index = floor_f64(x) as i64;
        let delta = x - x.floor();

        let p0 = self.get_point_coordinate(index, coord);
        let p1 = self.get_point_coordinate(index + 1, coord);
        let p2 = self.get_point_coordinate(index + 2, coord);
        let p3 = self.get_point_coordinate(index + 3, coord);

        catmull_rom(p0, p1, p2, p3, delta)
    }

    #[inline]
    fn get_point_coordinate(&self, index: i64, coord: usize) -> f64 {
        let pts = self.points as i64;
        let wraps = index / pts;
        let rem = (index - wraps * pts) as usize;
        let mut value = self.path[rem * 2 + coord];
        if coord == 0 {
            value = value.wrapping_add((self.path_wrap.wrapping_mul(wraps)) as i32);
        }
        value as f64
    }
}

#[inline]
fn floor_f64(v: f64) -> i32 {
    let i = v as i32;
    if v < i as f64 { i - 1 } else { i }
}

#[inline]
fn catmull_rom(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_path_matches_java_oracle_bit_exact() {
        let path = RandomPath::bundled();
        assert_eq!(path.points(), 10784);
        assert_eq!(path.path_wrap(), -150831);

        let speed = 0.03_f32 as f64;
        // Exact 64-bit IEEE-754 hex patterns from Oracle.java (JDK 21) on upstream path.bin.
        let cases: &[(i64, f32, u64, u64)] = &[
            (0, 0.0, 0xc034000000000000, 0xc000000000000000),
            (0, 0.5, 0xc03403d70a3c0000, 0xc0000189118446b9),
            (1, 0.0, 0xc03407ae14780000, 0xc0000311d75db6c9),
            (1, 0.5, 0xc0340b851eb40000, 0xc000049a5160d3a3),
            (1_000_000, 0.0, 0xc0d621fff6efaecb, 0x40a88e0032899350),
            (1_000_000, 0.5, 0xc0d62200c1aad199, 0x40a88dfbc801ee34),
            (7_500_000, 0.0, 0xc10353d7f5f53fba, 0xc06960041e8e0fd4),
            (7_500_000, 0.5, 0xc10353d813e90a94, 0xc0695ff7d42d9866),
            (10_000_000, 0.0, 0xc109b23ff2f42800, 0x40ba8aff7128c955),
            (10_000_000, 0.5, 0xc109b2401023370b, 0x40ba8b00b0ad4f58),
        ];

        for &(ticks, dt, exp_x, exp_z) in cases {
            let x = path.path_x(ticks, dt, speed);
            let z = path.path_z(ticks, dt, speed);
            assert_eq!(
                x.to_bits(),
                exp_x,
                "path_x mismatch at t={ticks} dt={dt}: got 0x{:016x} ({x}), expected 0x{exp_x:016x}",
                x.to_bits()
            );
            assert_eq!(
                z.to_bits(),
                exp_z,
                "path_z mismatch at t={ticks} dt={dt}: got 0x{:016x} ({z}), expected 0x{exp_z:016x}",
                z.to_bits()
            );
        }
    }

    #[test]
    fn tick_wrapping_matches_floor_mod() {
        assert_eq!(cloud_ticks_for_generator(0), 0);
        assert_eq!(cloud_ticks_for_generator(-1), i32::MAX as i64 - 1);
        assert_eq!(cloud_ticks_for_generator(i32::MAX as i64 + 5), 5);
        assert_eq!(cloud_ticks_for_shader(320_005), 5);
        assert_eq!(cloud_ticks_for_shader(-1), 319_999);
    }

    #[test]
    fn fallback_path_moves_negative_x() {
        let fb = RandomPath::fallback();
        assert_eq!(fb.points(), 8);
        let x0 = fb.path_x(0, 0.0, 1.0);
        let x1 = fb.path_x(40, 0.0, 1.0);
        assert!(x1 < x0);
        assert_eq!(fb.path_z(40, 0.0, 1.0), 0.0);
    }
}
