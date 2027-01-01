// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! Weather, fog, moon, and night-vision cloud tint computation matching
//! `com.qendolin.betterclouds.mixin.provider.EffectTintProvider`.

use std::f32::consts::PI;

const LUMA_R: f32 = 0.299;
const LUMA_G: f32 = 0.587;
const LUMA_B: f32 = 0.114;

/// Computes vanilla-derived base cloud color from rain, sun angle (degrees), and thunder
/// (`EffectTintProvider#getCloudsColor`).
pub fn clouds_color(rain: f32, sun_angle_deg: f32, thunder: f32) -> [f32; 3] {
    let mut r = 1.0_f32;
    let mut g = 1.0_f32;
    let mut b = 1.0_f32;

    // Rain darkening/desaturation
    let luma1 = r * LUMA_R + g * LUMA_G + b * LUMA_B;
    let rain_target = luma1 * 0.6;
    let rain_t = rain * 0.95;
    r += (rain_target - r) * rain_t;
    g += (rain_target - g) * rain_t;
    b += (rain_target - b) * rain_t;

    // Sun height darkening
    let sky = sun_angle_deg / 360.0;
    let sun = ((sky as f64 * (PI as f64 * 2.0)).cos() as f32 * 2.0 + 0.5).clamp(0.0, 1.0);
    r *= sun * 0.9 + 0.1;
    g *= sun * 0.9 + 0.1;
    b *= sun * 0.85 + 0.15;

    // Thunder darkening/desaturation
    let luma2 = r * LUMA_R + g * LUMA_G + b * LUMA_B;
    let thunder_target = luma2 * 0.2;
    let thunder_t = thunder * 0.95;
    r += (thunder_target - r) * thunder_t;
    g += (thunder_target - g) * thunder_t;
    b += (thunder_target - b) * thunder_t;

    [r, g, b]
}

/// Converts sRGB-approximated gamma space to linear (`pow(c, 2.2)` in `f64`).
#[inline]
pub fn gamma_to_linear(c: [f32; 3]) -> [f32; 3] {
    [
        (c[0] as f64).powf(2.2) as f32,
        (c[1] as f64).powf(2.2) as f32,
        (c[2] as f64).powf(2.2) as f32,
    ]
}

/// Converts linear color back to gamma space (`pow(c, 1/2.2)` in `f64`).
#[inline]
pub fn linear_to_gamma(c: [f32; 3]) -> [f32; 3] {
    const INV_GAMMA: f64 = 1.0 / 2.2;
    [
        (c[0] as f64).powf(INV_GAMMA) as f32,
        (c[1] as f64).powf(INV_GAMMA) as f32,
        (c[2] as f64).powf(INV_GAMMA) as f32,
    ]
}

/// Computes the final RGB cloud effect tint multiplier (`EffectTintProvider#getEffectTint`).
///
/// - `rain`, `thunder`: weather gradients in `[0, 1]` at the current partial tick.
/// - `sun_angle_deg`: dimension sun angle in degrees (`0` at noon, `180` at midnight).
/// - `fog_color`: optional RGB atmospheric fog color in `[0, 1]` gamma space.
/// - `night_vision_scale`: optional night-vision intensity in `[0, 1]` when active.
pub fn effect_tint(
    rain: f32,
    thunder: f32,
    sun_angle_deg: f32,
    fog_color: Option<[f32; 3]>,
    night_vision_scale: Option<f32>,
) -> [f32; 3] {
    let base = gamma_to_linear(clouds_color(rain, sun_angle_deg, thunder));
    let base_luma = base[0] * LUMA_R + base[1] * LUMA_G + base[2] * LUMA_B;
    let (mut cx, mut cy, mut cz) = if base_luma < 0.0001 {
        (1.0_f32, 1.0_f32, 1.0_f32)
    } else {
        (base[0] / base_luma, base[1] / base_luma, base[2] / base_luma)
    };

    let sun_angle_rad = sun_angle_deg * (PI / 180.0);
    let moon = ((-(sun_angle_rad as f64).cos()) as f32).clamp(-0.25, 0.25) * 2.0 + 0.5;
    let mut cw = base_luma + moon * 0.65;

    if let Some(fog) = fog_color {
        let fog_lin = gamma_to_linear(fog);
        let fog_luma = fog_lin[0] * LUMA_R + fog_lin[1] * LUMA_G + fog_lin[2] * LUMA_B;
        let (fcx, fcy, fcz) = if fog_luma < 0.0001 {
            (1.0_f32, 1.0_f32, 1.0_f32)
        } else {
            (fog_lin[0] / fog_luma, fog_lin[1] / fog_luma, fog_lin[2] / fog_luma)
        };
        cx = ((fcx * cx) as f64).sqrt() as f32;
        cy = ((fcy * cy) as f64).sqrt() as f32;
        cz = ((fcz * cz) as f64).sqrt() as f32;
        let sq = (fog_luma as f64).sqrt() as f32 + (cw as f64).sqrt() as f32;
        cw = (sq * sq) / 4.0;
    }

    cw *= 1.0 / 0.9777;
    cw = cw.clamp(0.0, 2.0);
    let sat = (cw as f64).powf(1.0 / 2.2) as f32;
    let dx = cx * sat + cw * (1.0 - sat);
    let dy = cy * sat + cw * (1.0 - sat);
    let dz = cz * sat + cw * (1.0 - sat);

    let mut out = linear_to_gamma([(dx * cw).min(1.0), (dy * cw).min(1.0), (dz * cw).min(1.0)]);

    if let Some(nv_scale) = night_vision_scale {
        let min_c = out[0].min(out[1].min(out[2]));
        let denom = 1.0 + nv_scale * (min_c - 1.0);
        out[0] /= denom;
        out[1] /= denom;
        out[2] /= denom;
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_bit_exact(got: [f32; 3], expected_bits: [u32; 3], label: &str) {
        for i in 0..3 {
            let exp = f32::from_bits(expected_bits[i]);
            assert_eq!(
                got[i].to_bits(),
                expected_bits[i],
                "{label}[{i}] mismatch: got 0x{:08x} ({}), expected 0x{:08x} ({exp})",
                got[i].to_bits(),
                got[i],
                expected_bits[i]
            );
        }
    }

    #[test]
    fn effect_tint_matches_java_oracle() {
        // Vectors from Oracle.java (JDK 21).
        let clear = effect_tint(0.0, 0.0, 0.0, Some([0.75, 0.85, 1.0]), None);
        assert_bit_exact(clear, [0x3f60ae40, 0x3f6e3e7b, 0x3f800000], "clear");

        let rain = effect_tint(1.0, 0.0, 90.0, Some([0.4, 0.45, 0.5]), None);
        assert_bit_exact(rain, [0x3eea0121, 0x3ef5791c, 0x3f02a5a1], "rain");

        let thunder_nv = effect_tint(1.0, 1.0, 180.0, Some([0.05, 0.05, 0.08]), Some(1.0));
        assert_bit_exact(thunder_nv, [0x3f800000, 0x3f800000, 0x3fa2c3b2], "thunderNV");
    }
}
