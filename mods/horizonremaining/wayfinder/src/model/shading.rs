//! Pure shading maths for map pixels:
//! light attenuation, depth brightness and directional slope shading.

/// How a shaded pixel is produced.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadeSettings {
    /// Apply height-based depth brightness.
    pub terrain_depth: bool,
    /// 0 off, 1 height difference, 2+ directional shading.
    pub terrain_slopes: u8,
    /// Apply the map light level (0..15) as brightness attenuation.
    pub light_shading: bool,
    /// Cave maps keep overlays readable with a flatter shading model.
    pub legible_caves: bool,
    /// Ambient shadow tint for the dimension (default cool sky tint for overworld,
    /// warm crimson tint for the Nether, neutral white otherwise).
    pub shadow: [f32; 3],
    /// Global dimension/daylight brightness, floor of the per-pixel light multiplier (day ~1.0,
    /// night and the Nether ~0.375 + ambient light).
    pub brightness: f32,
}

impl Default for ShadeSettings {
    fn default() -> Self {
        Self {
            terrain_depth: true,
            terrain_slopes: 2,
            light_shading: true,
            legible_caves: true,
            shadow: [0.55, 0.70, 1.0],
            brightness: 1.0,
        }
    }
}

/// Linear light attenuation factor spanning `0.375` (dark) to `1.0` (full light).
pub fn light_factor(light: u8) -> f32 {
    0.375 + 0.625 * (light.min(15) as f32 / 15.0)
}

/// Surface depth brightness for a top height: lower ground is darker.
pub fn depth_factor(height: i32, slopes: u8) -> f32 {
    let raw = height as f32 / 63.0;
    let max = if slopes >= 2 { 1.0 } else { 1.15 };
    let min = if slopes >= 2 { 0.9 } else { 0.7 };
    raw.clamp(min, max)
}

/// Cave depth brightness inside the cave band `cave_bottom..=cave_top` (block Ys).
/// `full_cave` folds heights into 64-block bands; `logical_height` scales the alternative full mode.
pub fn cave_depth_factor(
    height: i32,
    cave_bottom: i32,
    cave_top: i32,
    full_cave: bool,
    _logical_height: i32,
    slopes: u8,
) -> f32 {
    if full_cave {
        // 64-block sawtooth bands so deep caves remain distinguishable.
        let band = height.div_euclid(64);
        let odd = band & 1;
        let local = height & 63;
        let folded = 63 * odd + (1 - 2 * odd) * local;
        let raw = (1.0 + 16.0 + folded as f32) / (16.0 + 64.0);
        return raw.clamp(0.2, 1.0);
    }
    let span = (cave_top - cave_bottom).max(1) as f32;
    let raw = (1.0 + 16.0 + (height - cave_bottom) as f32) / (16.0 + span);
    let max = if slopes >= 2 { 1.0 } else { 1.15 };
    let min = if slopes >= 2 { 0.45 } else { 0.35 };
    raw.clamp(min, max)
}

/// Height differences used by the slope shading: `vertical` against the north neighbour and
/// `diagonal` against the north-west neighbour (`0` when unknown).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SlopeDeltas {
    pub vertical: i32,
    pub diagonal: i32,
}

/// Multipliers applied to the base RGB for the slope setting.
pub fn slope_factors(deltas: SlopeDeltas, slopes: u8, glowing: bool, shadow: [f32; 3]) -> [f32; 3] {
    if slopes == 0 {
        return [1.0, 1.0, 1.0];
    }
    if slopes == 1 {
        if deltas.vertical > 0 {
            return [1.14, 1.14, 1.14];
        } else if deltas.vertical < 0 {
            return [0.86, 0.86, 0.86];
        }
        return [1.0, 1.0, 1.0];
    }
    let nz = -(deltas.vertical as f32);
    let nx = if slopes == 2 {
        (deltas.vertical - deltas.diagonal) as f32
    } else {
        0.0
    };
    let inv_len = 1.0 / (nx * nx + 1.0 + nz * nz).sqrt();
    let ndotl = ((1.0 - nz) * inv_len * std::f32::consts::FRAC_1_SQRT_2).clamp(0.0, 1.0);
    let (sky, base, direct) = if glowing {
        (0.0, 0.96, 0.18 * ndotl)
    } else {
        (0.18, 0.50, 0.62 * ndotl)
    };
    [
        shadow[0] * sky + base + direct,
        shadow[1] * sky + base + direct,
        shadow[2] * sky + base + direct,
    ]
}

/// Combine everything into a shading multiplier for one pixel.
pub fn combined_factor(
    settings: &ShadeSettings,
    light: u8,
    height: i32,
    slopes: SlopeDeltas,
    glowing: bool,
    cave: Option<(i32, i32, bool, i32)>,
) -> [f32; 3] {
    let mut factor = [1.0f32; 3];
    if settings.light_shading && !glowing {
        // Local light 0 means "no local light" and falls back to the global brightness instead of
        // going dark; legible cave maps stay fully lit.
        let pixel_light = if light == 0 { 0.0 } else { light_factor(light) };
        let l = if cave.is_some() && settings.legible_caves {
            1.0
        } else {
            pixel_light.max(settings.brightness)
        };
        factor = [factor[0] * l, factor[1] * l, factor[2] * l];
    }
    if settings.terrain_depth {
        let depth = match cave {
            Some((bottom, top, full, logical)) => {
                cave_depth_factor(height, bottom, top, full, logical, settings.terrain_slopes)
            }
            None => depth_factor(height, settings.terrain_slopes),
        };
        factor = [factor[0] * depth, factor[1] * depth, factor[2] * depth];
    }
    if settings.terrain_slopes > 0 {
        let s = slope_factors(slopes, settings.terrain_slopes, glowing, settings.shadow);
        factor = [factor[0] * s[0], factor[1] * s[1], factor[2] * s[2]];
    }
    factor
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_factor_endpoints() {
        assert!((light_factor(0) - 0.375).abs() < 1e-6);
        assert!((light_factor(15) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn depth_factor_clamps() {
        assert!((depth_factor(0, 2) - 0.9).abs() < 1e-6);
        assert!((depth_factor(63, 2) - 1.0).abs() < 1e-6);
        assert!((depth_factor(300, 2) - 1.0).abs() < 1e-6);
        assert!((depth_factor(0, 0) - 0.7).abs() < 1e-6);
        assert!((depth_factor(63, 0) - 1.0).abs() < 1e-6);
        assert!((depth_factor(100, 0) - 1.15).abs() < 1e-6);
    }

    #[test]
    fn zero_light_uses_global_brightness() {
        let day = ShadeSettings {
            light_shading: true,
            terrain_depth: false,
            terrain_slopes: 0,
            brightness: 1.0,
            ..ShadeSettings::default()
        };
        let night = ShadeSettings {
            brightness: 0.375,
            ..day
        };
        let flat = combined_factor(&day, 0, 64, SlopeDeltas::default(), false, None);
        assert!((flat[0] - 1.0).abs() < 1e-6);
        let dark = combined_factor(&night, 0, 64, SlopeDeltas::default(), false, None);
        assert!((dark[0] - 0.375).abs() < 1e-6);
        let lit = combined_factor(&night, 15, 64, SlopeDeltas::default(), false, None);
        assert!((lit[0] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn flat_slope_is_mid_brightness() {
        let f = slope_factors(SlopeDeltas::default(), 2, false, [0.55, 0.70, 1.0]);
        let expected = 0.55 * 0.18 + 0.50 + 0.62 * std::f32::consts::FRAC_1_SQRT_2;
        assert!((f[0] - expected).abs() < 1e-4, "got {}", f[0]);
        assert!(f[2] > f[0], "shadow colour tints slopes");
    }

    #[test]
    fn slope_setting_one_is_symmetric_multiplier() {
        assert_eq!(
            slope_factors(
                SlopeDeltas {
                    vertical: 2,
                    diagonal: 0
                },
                1,
                false,
                [1.0; 3]
            ),
            [1.14, 1.14, 1.14]
        );
        assert_eq!(
            slope_factors(
                SlopeDeltas {
                    vertical: -2,
                    diagonal: 0
                },
                1,
                false,
                [1.0; 3]
            ),
            [0.86, 0.86, 0.86]
        );
    }

    #[test]
    fn cave_depth_range() {
        let bottom = 40;
        let top = 50;
        let low = cave_depth_factor(bottom, bottom, top, false, 384, 2);
        let high = cave_depth_factor(top, bottom, top, false, 384, 2);
        assert!(
            low < high,
            "expected lower cave floor to be darker: {low} vs {high}"
        );
        assert!((low - 17.0 / 26.0).abs() < 1e-4, "got {low}");
        assert!((high - 1.0).abs() < 1e-5, "got {high}");
        // Full cave 64-block sawtooth folds symmetrically across band boundaries.
        let a = cave_depth_factor(63, -64, 320, true, 384, 2);
        let b = cave_depth_factor(64, -64, 320, true, 384, 2);
        assert!((a - b).abs() < 1e-5, "sawtooth seam mismatch: {a} vs {b}");
    }
}
