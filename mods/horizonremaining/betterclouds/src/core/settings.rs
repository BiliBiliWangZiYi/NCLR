// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! Pure-Rust configuration structs and defaults matching upstream `Config.java`,
//! `ShaderPresetConfig.java`, and `noise_presets.json`.

/// Default octave lists from `assets/betterclouds/betterclouds/noise_presets.json`.
pub const DEFAULT_NOISE_OCTAVES: &[&[i32]] = &[
    &[-1, 0, 1, 2],
    &[-2, -1, 0, 1, 2],
    &[-2, 0, 1, 2],
    &[0, 1, 2],
];

/// Clock source used to advance cloud drift and wind animation (`Config.TimeSource`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeSource {
    /// Dimension day clock (`level.getDefaultClockTime()`).
    World,
    /// Monotonic world game time (`level.getGameTime()`).
    Playtime,
    /// Client-side render tick counter.
    Renderer,
}

/// Visual shader preset parameters (`ShaderPresetConfig.java`).
#[derive(Clone, Debug, PartialEq)]
pub struct ShaderPreset {
    pub upscale_resolution_factor: f32,
    pub gamma: f32,
    pub sun_path_angle: f32,
    pub sunrise_start_time: i32,
    pub sunrise_end_time: i32,
    pub sunset_start_time: i32,
    pub sunset_end_time: i32,
    pub day_brightness: f32,
    pub night_brightness: f32,
    pub saturation: f32,
    pub opacity: f32,
    pub opacity_factor: f32,
    pub opacity_exponent: f32,
    pub top_color: [f32; 3],
    pub bottom_color: [f32; 3],
    pub color_transition_end: f32,
    pub world_curvature_size: i32,
}

impl Default for ShaderPreset {
    fn default() -> Self {
        Self {
            upscale_resolution_factor: 1.0,
            gamma: 1.0,
            sun_path_angle: 0.0,
            sunrise_start_time: -785,
            sunrise_end_time: 1163,
            sunset_start_time: 10837,
            sunset_end_time: 12785,
            day_brightness: 1.0,
            night_brightness: 1.0,
            saturation: 1.0,
            opacity: 0.2,
            opacity_factor: 1.0,
            opacity_exponent: 1.5,
            top_color: [1.0, 1.0, 1.0],
            bottom_color: [0.75, 0.75, 0.75],
            color_transition_end: 0.5,
            world_curvature_size: 0,
        }
    }
}

impl ShaderPreset {
    /// Returns the effective gamma exponent: positive values are used as-is,
    /// negative values represent `-1.0 / gamma` (`ShaderPresetConfig#gamma()`).
    #[inline]
    pub fn effective_gamma(&self) -> f32 {
        if self.gamma.abs() < 1e-4 {
            1.0
        } else if self.gamma > 0.0 {
            self.gamma
        } else {
            -1.0 / self.gamma
        }
    }
}

/// Built-in shader preset entry matching `assets/betterclouds/betterclouds/shader_presets.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct NamedShaderPreset {
    pub key: Option<String>,
    pub title: String,
    pub description: String,
    pub editable: bool,
    pub preset: ShaderPreset,
}

/// Built-in noise preset entry matching `assets/betterclouds/betterclouds/noise_presets.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct NamedNoisePreset {
    pub key: Option<String>,
    pub title: String,
    pub description: String,
    pub editable: bool,
    pub octaves: Vec<Vec<i32>>,
}

/// Formats octave stacks into comma-separated strings (`"-1, 0, 1, 2"`), matching `NoisePresetConfig#octavesToStringList`.
pub fn format_octave_rows(octaves: &[Vec<i32>]) -> Vec<String> {
    octaves
        .iter()
        .map(|row| {
            row.iter()
                .map(i32::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .collect()
}

/// Parses and validates editable octave strings matching `NoisePresetConfig#octavesFromStringList`.
///
/// Rejects empty lists, >10 entries, blank entries, non-integers, or extreme octave spans that
/// would overflow frequency/amplitude normalization.
pub fn parse_octave_rows(rows: &[String]) -> Result<Vec<Vec<i32>>, String> {
    if rows.is_empty() {
        return Err("Octaves cannot be empty".into());
    }
    if rows.len() > 10 {
        return Err("At most 10 octave rows are allowed".into());
    }
    let mut parsed = Vec::with_capacity(rows.len());
    for row in rows {
        let trimmed = row.trim();
        if trimmed.is_empty() {
            return Err("\"\" is not an integer".into());
        }
        let mut nums = Vec::new();
        for token in trimmed.split(',') {
            let tok = token.trim();
            let v: i32 = tok
                .parse()
                .map_err(|_| format!("\"{tok}\" is not an integer"))?;
            if !(-8..=8).contains(&v) {
                return Err(format!("Octave {v} is out of range (-8..8)"));
            }
            nums.push(v);
        }
        if nums.is_empty() {
            return Err("Octave row cannot be empty".into());
        }
        parsed.push(nums);
    }
    Ok(parsed)
}

/// Returns the 10 built-in shader presets from upstream `shader_presets.json`.
///
/// Only `"default"` is editable out of the box, matching `PresetLoader.java`.
pub fn builtin_shader_presets() -> Vec<NamedShaderPreset> {
    let base = ShaderPreset::default();
    vec![
        NamedShaderPreset {
            key: Some("default".into()),
            title: "Default".into(),
            description: String::new(),
            editable: true,
            preset: base.clone(),
        },
        NamedShaderPreset {
            key: Some("soft_voxels_lite_v1".into()),
            title: "Soft Voxels Lite V1".into(),
            description: String::new(),
            editable: false,
            preset: ShaderPreset {
                upscale_resolution_factor: 0.5,
                gamma: -2.2,
                sun_path_angle: -25.0,
                day_brightness: 2.25,
                night_brightness: 1.0,
                ..base.clone()
            },
        },
        NamedShaderPreset {
            key: Some("bsl_v8".into()),
            title: "BSL V8".into(),
            description: String::new(),
            editable: false,
            preset: ShaderPreset {
                upscale_resolution_factor: 1.0,
                gamma: 1.0,
                sun_path_angle: -40.0,
                day_brightness: 1.0,
                night_brightness: 1.0,
                ..base.clone()
            },
        },
        NamedShaderPreset {
            key: Some("chocapic13_v6".into()),
            title: "Chocapic13 V6".into(),
            description: String::new(),
            editable: false,
            preset: ShaderPreset {
                upscale_resolution_factor: 1.0,
                gamma: -2.25,
                sun_path_angle: -40.0,
                day_brightness: 0.71,
                night_brightness: 0.41,
                saturation: 1.3,
                opacity_factor: 0.75,
                ..base.clone()
            },
        },
        NamedShaderPreset {
            key: Some("chocapic13_v9".into()),
            title: "Chocapic13 V9".into(),
            description: String::new(),
            editable: false,
            preset: ShaderPreset {
                upscale_resolution_factor: 0.75,
                gamma: -2.25,
                sun_path_angle: -40.0,
                day_brightness: 1.21,
                night_brightness: 0.5,
                opacity_factor: 0.5,
                ..base.clone()
            },
        },
        NamedShaderPreset {
            key: Some("complementary_reimagined_v2".into()),
            title: "Complementary Reimagined V2".into(),
            description: String::new(),
            editable: false,
            preset: ShaderPreset {
                upscale_resolution_factor: 1.0,
                gamma: 1.0,
                sun_path_angle: 0.0,
                day_brightness: 1.2,
                night_brightness: 1.0,
                saturation: 1.1,
                ..base.clone()
            },
        },
        NamedShaderPreset {
            key: Some("complementary_v4".into()),
            title: "Complementary V4".into(),
            description: String::new(),
            editable: false,
            preset: ShaderPreset {
                upscale_resolution_factor: 1.0,
                gamma: -2.25,
                sun_path_angle: -40.0,
                day_brightness: 0.6,
                night_brightness: 0.9,
                saturation: 1.3,
                ..base.clone()
            },
        },
        NamedShaderPreset {
            key: Some("kappa_v5".into()),
            title: "Kappa V5".into(),
            description: String::new(),
            editable: false,
            preset: ShaderPreset {
                upscale_resolution_factor: 0.75,
                gamma: -2.4,
                sun_path_angle: -35.0,
                sunrise_start_time: -1500,
                sunrise_end_time: 500,
                sunset_start_time: 11500,
                sunset_end_time: 13000,
                day_brightness: 4.0,
                night_brightness: 0.46,
                opacity: 0.2,
                opacity_factor: 1.0,
                opacity_exponent: 0.75,
                ..base.clone()
            },
        },
        NamedShaderPreset {
            key: Some("rethinking_voxels_v0".into()),
            title: "Rethinking Voxels V0".into(),
            description: String::new(),
            editable: false,
            preset: ShaderPreset {
                upscale_resolution_factor: 1.0,
                gamma: 1.5,
                sun_path_angle: 0.0,
                day_brightness: 1.5,
                night_brightness: 1.0,
                saturation: 0.75,
                ..base.clone()
            },
        },
        NamedShaderPreset {
            key: Some("solas_v1".into()),
            title: "Solas V1".into(),
            description: String::new(),
            editable: false,
            preset: ShaderPreset {
                gamma: 1.0,
                sun_path_angle: -40.0,
                sunrise_start_time: -785,
                sunrise_end_time: 1163,
                sunset_start_time: 10837,
                sunset_end_time: 12785,
                day_brightness: 0.86,
                night_brightness: 1.0,
                saturation: 0.8,
                ..base
            },
        },
    ]
}

/// Returns the 5 built-in noise presets from upstream `noise_presets.json`.
///
/// Only `"default"` is editable out of the box, matching `PresetLoader.java`.
pub fn builtin_noise_presets() -> Vec<NamedNoisePreset> {
    vec![
        NamedNoisePreset {
            key: Some("default".into()),
            title: "Default".into(),
            description: "Varied patches of clouds. Creates different cloud patterns every day!"
                .into(),
            editable: true,
            octaves: DEFAULT_NOISE_OCTAVES.iter().map(|s| s.to_vec()).collect(),
        },
        NamedNoisePreset {
            key: Some("fluffy".into()),
            title: "Fluffy".into(),
            description: "The old, fluffy clouds from 1.12.x Better Clouds".into(),
            editable: false,
            octaves: vec![vec![-1, 0, 1, 2]],
        },
        NamedNoisePreset {
            key: Some("sparse".into()),
            title: "Grand".into(),
            description:
                "Grand, vast fields of clouds. May be too performance-heavy on high render distance."
                    .into(),
            editable: false,
            octaves: vec![vec![-2, -1, 0, 1, 2]],
        },
        NamedNoisePreset {
            key: Some("medium".into()),
            title: "Medium".into(),
            description: "Medium-sized heaps of clouds, with fields of clear sky".into(),
            editable: false,
            octaves: vec![vec![-2, 0, 1, 2]],
        },
        NamedNoisePreset {
            key: Some("dotted".into()),
            title: "Dotted".into(),
            description: "Many patches of small clouds, with medium holes of clear sky".into(),
            editable: false,
            octaves: vec![vec![0, 1, 2]],
        },
    ]
}

/// Complete cloud generator and renderer configuration (`Config.java`).
#[derive(Clone, Debug, PartialEq)]
pub struct CloudConfig {
    pub enabled: bool,
    pub random_placement: f32,
    pub fuzziness: f32,
    pub y_range: f32,
    pub y_offset: f32,
    pub bottom_sparsity: f32,
    pub sparsity: f32,
    pub spacing: f32,
    pub size_xz: f32,
    pub size_y: f32,
    pub travel_speed: f32,
    pub wind_effect_factor: f32,
    pub wind_speed_factor: f32,
    pub color_variation_factor: f32,
    pub celestial_body_halo: bool,
    pub sun_halo_size_multiplier: f32,
    pub moon_halo_size_multiplier: f32,
    pub near_cloud_fade: bool,
    pub chunk_size: i32,
    pub sampling_scale: f32,
    pub scale_falloff_min: f32,
    pub fog_range_factor: f32,
    pub fog_density_factor: f32,
    pub fog_end_factor: f32,
    pub time_source: TimeSource,
    pub use_persistent_buffers: bool,
    pub use_frustum_culling: bool,
    pub use_sampler_caching: bool,
    pub cloud_override: bool,
    /// Vanilla cloud range in chunks (multiplied by 16 for [`Self::block_distance`]).
    /// Default 32 chunks = 512 blocks.
    pub cloud_range_chunks: i32,
    /// Detail noise octave lists (defaults to [`DEFAULT_NOISE_OCTAVES`]).
    pub noise_octaves: Vec<Vec<i32>>,
    /// Active shader preset parameters.
    pub shader_preset: ShaderPreset,
    /// Available shader presets (built-in + user copies).
    pub presets: Vec<NamedShaderPreset>,
    /// Index of the selected entry in [`Self::presets`].
    pub selected_preset: usize,
    /// Available noise presets (built-in + user copies).
    pub noise_presets: Vec<NamedNoisePreset>,
    /// Index of the selected entry in [`Self::noise_presets`].
    pub selected_noise_preset: usize,
    /// Dimension type IDs where Better Clouds is active.
    pub enabled_dimensions: Vec<String>,
}

impl Default for CloudConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            random_placement: 1.0,
            fuzziness: 1.0,
            y_range: 64.0,
            y_offset: 0.0,
            bottom_sparsity: 0.0,
            sparsity: 0.0,
            spacing: 5.25,
            size_xz: 16.0,
            size_y: 8.0,
            travel_speed: 0.03,
            wind_effect_factor: 1.0,
            wind_speed_factor: 0.8,
            color_variation_factor: 0.8,
            celestial_body_halo: true,
            sun_halo_size_multiplier: 1.0,
            moon_halo_size_multiplier: 1.0,
            near_cloud_fade: false,
            chunk_size: 64,
            sampling_scale: 1.0,
            scale_falloff_min: 0.25,
            fog_range_factor: 1.0,
            fog_density_factor: 1.0,
            fog_end_factor: 1.0,
            time_source: TimeSource::World,
            use_persistent_buffers: true,
            use_frustum_culling: true,
            use_sampler_caching: true,
            cloud_override: true,
            cloud_range_chunks: 32,
            noise_octaves: DEFAULT_NOISE_OCTAVES.iter().map(|s| s.to_vec()).collect(),
            shader_preset: ShaderPreset::default(),
            presets: builtin_shader_presets(),
            selected_preset: 0,
            noise_presets: builtin_noise_presets(),
            selected_noise_preset: 0,
            enabled_dimensions: vec!["minecraft:overworld".into()],
        }
    }
}

impl CloudConfig {
    /// Synchronizes `shader_preset` and `noise_octaves` from the active preset indices.
    pub fn sync_from_selected_presets(&mut self) {
        if self.presets.is_empty() {
            self.presets = builtin_shader_presets();
        }
        self.selected_preset = self.selected_preset.min(self.presets.len() - 1);
        self.shader_preset = self.presets[self.selected_preset].preset.clone();

        if self.noise_presets.is_empty() {
            self.noise_presets = builtin_noise_presets();
        }
        self.selected_noise_preset = self.selected_noise_preset.min(self.noise_presets.len() - 1);
        let octs = &self.noise_presets[self.selected_noise_preset].octaves;
        if !octs.is_empty() {
            self.noise_octaves = octs.clone();
        }
    }

    /// Writes `shader_preset` back into the currently selected preset entry when editable.
    pub fn sync_shader_preset_to_selected(&mut self) {
        if let Some(entry) = self.presets.get_mut(self.selected_preset) {
            if entry.editable {
                entry.preset = self.shader_preset.clone();
            }
        }
    }

    /// Cloud render distance in blocks (`cloudRange * 16`, matching `Config#blockDistance`).
    #[inline]
    pub fn block_distance(&self) -> i32 {
        self.cloud_range_chunks.max(1) * 16
    }

    /// Returns `true` when all parameters that affect generated point positions or chunks
    /// are equal between `self` and `other`.
    pub fn generator_params_eq(&self, other: &Self) -> bool {
        self.random_placement == other.random_placement
            && self.fuzziness == other.fuzziness
            && self.y_range == other.y_range
            && self.bottom_sparsity == other.bottom_sparsity
            && self.sparsity == other.sparsity
            && self.spacing == other.spacing
            && self.chunk_size == other.chunk_size
            && self.sampling_scale == other.sampling_scale
            && self.use_sampler_caching == other.use_sampler_caching
            && self.cloud_range_chunks == other.cloud_range_chunks
            && self.noise_octaves == other.noise_octaves
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_preset_effective_gamma() {
        let mut p = ShaderPreset::default();
        assert_eq!(p.effective_gamma(), 1.0);
        p.gamma = 2.2;
        assert_eq!(p.effective_gamma(), 2.2);
        p.gamma = -2.0;
        assert_eq!(p.effective_gamma(), 0.5);
    }

    #[test]
    fn block_distance_scales_cloud_range() {
        let mut c = CloudConfig::default();
        assert_eq!(c.block_distance(), 512);
        c.cloud_range_chunks = 64;
        assert_eq!(c.block_distance(), 1024);
    }
}
