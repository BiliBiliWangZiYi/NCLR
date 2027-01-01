// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! Time-of-day mapping, sun/moon direction, halo size, and world curvature math
//! matching `MathUtil.java` and `Blaze3DRenderer.java`.

use std::f32::consts::{FRAC_PI_2, PI};

/// Vanilla Minecraft moon brightness per phase (`DimensionType.MOON_BRIGHTNESS_PER_PHASE`).
pub const MOON_BRIGHTNESS_PER_PHASE: [f32; 8] = [1.0, 0.75, 0.5, 0.25, 0.0, 0.25, 0.5, 0.75];

/// Cubic Hermite smoothstep in `f32` (`MathUtil#smoothstep`).
#[inline]
pub fn smoothstep_f32(x: f32, edge0: f32, edge1: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Linear range remapping without clamping (`MathUtil#map`).
#[inline]
pub fn map_f32(x: f32, from_min: f32, from_max: f32, to_min: f32, to_max: f32) -> f32 {
    let f = (x - from_min) / (from_max - from_min);
    f * (to_max - to_min) + to_min
}

/// Smooth day/night blend factor in `[0.0, 1.0]` (`MathUtil#interpolateDayNightFactor`).
///
/// `time` is the overworld day time in `[0, 24000)`.
#[inline]
pub fn interpolate_day_night_factor(
    mut time: f32,
    rise_start: f32,
    rise_end: f32,
    set_start: f32,
    set_end: f32,
) -> f32 {
    if time <= 6000.0 || time > 18000.0 {
        if time > 18000.0 {
            time -= 24000.0;
        }
        smoothstep_f32(time, rise_start, rise_end)
    } else {
        1.0 - smoothstep_f32(time, set_start, set_end)
    }
}

/// Remaps custom sunrise/sunset windows back onto vanilla day time for the lighting gradient
/// texture (`MathUtil#mapTimeOfDay`).
#[inline]
pub fn map_time_of_day(
    mut time: f32,
    rise_start: f32,
    rise_end: f32,
    set_start: f32,
    set_end: f32,
) -> f32 {
    if time <= 6000.0 || time > 18000.0 {
        if time > 18000.0 {
            time -= 24000.0;
        }
        if time < rise_start {
            time = map_f32(time, -6000.0, rise_start, -6000.0, -785.0);
        } else if time > rise_end {
            time = map_f32(time, rise_end, 6000.0, 1163.0, 6000.0);
        } else {
            time = map_f32(time, rise_start, rise_end, -785.0, 1163.0);
        }
    } else if time < set_start {
        time = map_f32(time, 6000.0, set_start, 6000.0, 10837.0);
    } else if time > set_end {
        time = map_f32(time, set_end, 18000.0, 12785.0, 18000.0);
    } else {
        time = map_f32(time, set_start, set_end, 10837.0, 12785.0);
    }
    time
}

/// Computes the sun/moon halo exponent passed as `uHaloSize` (`Blaze3DRenderer#prepare`).
///
/// Larger values produce a tighter (smaller) halo.
#[inline]
pub fn halo_size(
    day_time: i64,
    sunset_end_time: i32,
    sun_halo_multiplier: f32,
    moon_halo_multiplier: f32,
    moon_phase: usize,
) -> f32 {
    if day_time < sunset_end_time as i64 {
        2.05_f32 - sun_halo_multiplier
    } else {
        let phase_brightness = MOON_BRIGHTNESS_PER_PHASE[moon_phase % MOON_BRIGHTNESS_PER_PHASE.len()];
        (5.0_f64 * 0.06217_f64.powf((moon_halo_multiplier * phase_brightness) as f64)) as f32
    }
}

/// Returns `(sun_axis_y, sun_axis_z)` for the given `sun_path_angle` in degrees.
#[inline]
pub fn sun_axis(sun_path_angle_deg: f32) -> (f32, f32) {
    let rad = sun_path_angle_deg * (PI / 180.0);
    (rad.sin(), rad.cos())
}

/// Computes the world-space unit sun direction vector matching JOML
/// `new Vector3f(1, 0, 0).rotateAxis(skyAngleRad + HALF_PI, 0, sunAxisY, sunAxisZ)`.
#[inline]
pub fn sun_dir(sky_angle_rad: f32, sun_path_angle_deg: f32) -> [f32; 3] {
    let (ay, az) = sun_axis(sun_path_angle_deg);
    let angle = sky_angle_rad + FRAC_PI_2;
    let c = angle.cos();
    let s = angle.sin();
    // Rodrigues rotation of v = (1, 0, 0) around unit k = (0, ay, az):
    // k . v = 0, k x v = (0, az, -ay) => v' = (c, az * s, -ay * s).
    [c, az * s, -ay * s]
}

/// Computes `uWorldCurvature` (`Math.pow(2, Math.abs(size)) * Math.signum(size)`).
#[inline]
pub fn world_curvature(size: i32) -> f32 {
    if size == 0 {
        0.0
    } else {
        (2.0_f64.powi(size.abs()) as f32) * (size.signum() as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daytime_functions_match_java_oracle_bit_exact() {
        // Vectors from Oracle.java (JDK 21) with default sunrise/sunset bounds.
        let cases: &[(f32, u32, u32)] = &[
            (0.0, 0x3eb66bff, 0x00000000),
            (6000.0, 0x3f800000, 0x45bb8000),
            (12000.0, 0x3eb66c00, 0x463b8000),
            (13000.0, 0x00000000, 0x464b2000),
            (18000.0, 0x00000000, 0x468ca000),
            (23500.0, 0x3d6d5e52, 0xc3fa0000),
        ];

        for &(t, exp_factor, exp_mapped) in cases {
            let factor = interpolate_day_night_factor(t, -785.0, 1163.0, 10837.0, 12785.0);
            let mapped = map_time_of_day(t, -785.0, 1163.0, 10837.0, 12785.0);
            assert_eq!(
                factor.to_bits(),
                exp_factor,
                "factor mismatch at t={t}: got 0x{:08x} ({factor}), expected 0x{exp_factor:08x}",
                factor.to_bits()
            );
            assert_eq!(
                mapped.to_bits(),
                exp_mapped,
                "mapped mismatch at t={t}: got 0x{:08x} ({mapped}), expected 0x{exp_mapped:08x}",
                mapped.to_bits()
            );
        }
    }

    #[test]
    fn sun_dir_and_curvature_sanity() {
        // Noon: sky_angle_rad = 0, sun_path_angle = 0 => (0, 1, 0)
        let noon = sun_dir(0.0, 0.0);
        assert!(noon[0].abs() < 1e-6);
        assert!((noon[1] - 1.0).abs() < 1e-6);
        assert!(noon[2].abs() < 1e-6);

        assert_eq!(world_curvature(0), 0.0);
        assert_eq!(world_curvature(10), 1024.0);
        assert_eq!(world_curvature(-10), -1024.0);

        // Day halo vs full moon / new moon halo
        assert!((halo_size(6000, 12785, 1.0, 1.0, 0) - 1.05).abs() < 1e-6);
        let full_moon = halo_size(18000, 12785, 1.0, 1.0, 0);
        let new_moon = halo_size(18000, 12785, 1.0, 1.0, 4);
        assert!((full_moon - 5.0 * 0.06217).abs() < 1e-5);
        assert!((new_moon - 5.0).abs() < 1e-5);
    }
}
