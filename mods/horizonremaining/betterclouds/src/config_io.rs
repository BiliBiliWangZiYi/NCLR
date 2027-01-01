// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! Pure-Rust JSON persistence for `config/betterclouds/config.json`.
//!
//! Uses zero external crates to stay aligned with Horizon's prebuilt `Cargo.lock`.
//! Corrupt config files never crash the game: the raw bytes are copied to a backup
//! (`betterclouds/config.json.corrupt[.N]`) and defaults are loaded cleanly.

use std::collections::BTreeMap;

use mod_api::{ClientHost, ConfigFileError, ConfigFiles, ConfigPath};

use crate::core::settings::{
    CloudConfig, NamedNoisePreset, NamedShaderPreset, ShaderPreset, TimeSource,
    builtin_noise_presets, builtin_shader_presets,
};

/// Relative path under `config/` for Better Clouds' configuration file.
pub const CONFIG_FILE_PATH: &str = "betterclouds/config.json";

/// Loads configuration from `config/betterclouds/config.json` via Horizon's `ConfigFiles`.
///
/// If the file is missing, defaults are returned. If the file cannot be read as valid UTF-8
/// or valid JSON, a copy of the corrupt bytes is written beside it and defaults are loaded.
pub fn load_from_host(host: &dyn ClientHost) -> CloudConfig {
    load_from_store(host.config_files())
}

/// Saves configuration to `config/betterclouds/config.json` via Horizon's `ConfigFiles`.
pub fn save_to_host(host: &dyn ClientHost, cfg: &CloudConfig) {
    save_to_store(host.config_files(), cfg);
}

/// Loads configuration from any [`ConfigFiles`] store (used at runtime and in unit tests).
pub fn load_from_store(store: &dyn ConfigFiles) -> CloudConfig {
    let Ok(path) = ConfigPath::new(CONFIG_FILE_PATH) else {
        return CloudConfig::default();
    };
    let bytes = match store.read(&path) {
        Ok(b) => b,
        Err(ConfigFileError::NotFound) => return CloudConfig::default(),
        Err(err) => {
            eprintln!("betterclouds: could not read {CONFIG_FILE_PATH} ({err:?}); using defaults");
            return CloudConfig::default();
        }
    };

    let parse_result = std::str::from_utf8(&bytes)
        .map_err(|e| format!("invalid UTF-8: {e}"))
        .and_then(deserialize_config);

    match parse_result {
        Ok(cfg) => cfg,
        Err(reason) => {
            let backup = write_corrupt_backup(store, &bytes);
            eprintln!(
                "betterclouds: corrupt {CONFIG_FILE_PATH} ({reason}); backed up to {backup} and loaded defaults"
            );
            let defaults = CloudConfig::default();
            save_to_store(store, &defaults);
            defaults
        }
    }
}

/// Writes `cfg` as pretty JSON into `store`.
pub fn save_to_store(store: &dyn ConfigFiles, cfg: &CloudConfig) {
    let Ok(path) = ConfigPath::new(CONFIG_FILE_PATH) else {
        return;
    };
    let json = serialize_config(cfg);
    if let Err(err) = store.write(&path, json.as_bytes()) {
        eprintln!("betterclouds: failed to save {CONFIG_FILE_PATH}: {err:?}");
    }
}

fn write_corrupt_backup(store: &dyn ConfigFiles, raw: &[u8]) -> String {
    let mut candidates = Vec::with_capacity(10);
    candidates.push(format!("{CONFIG_FILE_PATH}.corrupt"));
    for n in 1..=9 {
        candidates.push(format!("{CONFIG_FILE_PATH}.corrupt.{n}"));
    }

    let chosen = candidates
        .iter()
        .find(|name| {
            ConfigPath::new(name)
                .ok()
                .is_some_and(|p| matches!(store.read(&p), Err(ConfigFileError::NotFound)))
        })
        .cloned()
        .unwrap_or_else(|| format!("{CONFIG_FILE_PATH}.corrupt"));

    if let Ok(path) = ConfigPath::new(&chosen) {
        if let Err(err) = store.write(&path, raw) {
            eprintln!("betterclouds: failed to write corrupt backup {chosen}: {err:?}");
        }
    }
    chosen
}

// ---------------------------------------------------------------------------
// Config <-> JSON mapping
// ---------------------------------------------------------------------------

/// Serializes `cfg` to pretty-printed JSON.
pub fn serialize_config(cfg: &CloudConfig) -> String {
    let mut out = String::with_capacity(4096);
    out.push_str("{\n");
    let mut first = true;

    fn field_bool(out: &mut String, first: &mut bool, k: &str, v: bool) {
        comma_nl(out, first);
        push_key(out, 2, k);
        out.push_str(if v { "true" } else { "false" });
    }
    fn field_f32(out: &mut String, first: &mut bool, k: &str, v: f32) {
        comma_nl(out, first);
        push_key(out, 2, k);
        push_f32(out, v);
    }
    fn field_i32(out: &mut String, first: &mut bool, k: &str, v: i32) {
        comma_nl(out, first);
        push_key(out, 2, k);
        out.push_str(&v.to_string());
    }
    fn field_str(out: &mut String, first: &mut bool, k: &str, v: &str) {
        comma_nl(out, first);
        push_key(out, 2, k);
        push_json_str(out, v);
    }

    field_bool(&mut out, &mut first, "enabled", cfg.enabled);
    field_f32(&mut out, &mut first, "randomPlacement", cfg.random_placement);
    field_f32(&mut out, &mut first, "fuzziness", cfg.fuzziness);
    field_f32(&mut out, &mut first, "yRange", cfg.y_range);
    field_f32(&mut out, &mut first, "yOffset", cfg.y_offset);
    field_f32(&mut out, &mut first, "bottomSparsity", cfg.bottom_sparsity);
    field_f32(&mut out, &mut first, "sparsity", cfg.sparsity);
    field_f32(&mut out, &mut first, "spacing", cfg.spacing);
    field_f32(&mut out, &mut first, "sizeXZ", cfg.size_xz);
    field_f32(&mut out, &mut first, "sizeY", cfg.size_y);
    field_f32(&mut out, &mut first, "travelSpeed", cfg.travel_speed);
    field_f32(&mut out, &mut first, "windEffectFactor", cfg.wind_effect_factor);
    field_f32(&mut out, &mut first, "windSpeedFactor", cfg.wind_speed_factor);
    field_f32(&mut out, &mut first, "colorVariationFactor", cfg.color_variation_factor);
    field_bool(&mut out, &mut first, "celestialBodyHalo", cfg.celestial_body_halo);
    field_f32(&mut out, &mut first, "sunHaloSizeMultiplier", cfg.sun_halo_size_multiplier);
    field_f32(&mut out, &mut first, "moonHaloSizeMultiplier", cfg.moon_halo_size_multiplier);
    field_bool(&mut out, &mut first, "nearCloudFade", cfg.near_cloud_fade);
    field_i32(&mut out, &mut first, "chunkSize", cfg.chunk_size);
    field_f32(&mut out, &mut first, "samplingScale", cfg.sampling_scale);
    field_f32(&mut out, &mut first, "scaleFalloffMin", cfg.scale_falloff_min);
    field_f32(&mut out, &mut first, "fogRangeFactor", cfg.fog_range_factor);
    field_f32(&mut out, &mut first, "fogDensityFactor", cfg.fog_density_factor);
    field_f32(&mut out, &mut first, "fogEndFactor", cfg.fog_end_factor);
    field_str(&mut out, &mut first, "timeSource", time_source_to_str(cfg.time_source));
    field_bool(&mut out, &mut first, "usePersistentBuffers", cfg.use_persistent_buffers);
    field_bool(&mut out, &mut first, "useFrustumCulling", cfg.use_frustum_culling);
    field_bool(&mut out, &mut first, "useSamplerCaching", cfg.use_sampler_caching);
    field_i32(&mut out, &mut first, "selectedPreset", cfg.selected_preset as i32);
    field_i32(&mut out, &mut first, "selectedNoisePreset", cfg.selected_noise_preset as i32);

    // enabledDimensions
    comma_nl(&mut out, &mut first);
    push_key(&mut out, 2, "enabledDimensions");
    out.push('[');
    for (i, dim) in cfg.enabled_dimensions.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        push_json_str(&mut out, dim);
    }
    out.push(']');

    // Shader presets (only persist editable / custom presets plus any modified default,
    // or persist all presets with their key/editable flags so indices stay stable).
    comma_nl(&mut out, &mut first);
    push_key(&mut out, 2, "presets");
    out.push_str("[\n");
    for (idx, entry) in cfg.presets.iter().enumerate() {
        if idx > 0 {
            out.push_str(",\n");
        }
        write_shader_preset(&mut out, entry);
    }
    out.push_str("\n  ]");

    // Noise presets
    comma_nl(&mut out, &mut first);
    push_key(&mut out, 2, "noisePresets");
    out.push_str("[\n");
    for (idx, entry) in cfg.noise_presets.iter().enumerate() {
        if idx > 0 {
            out.push_str(",\n");
        }
        write_noise_preset(&mut out, entry);
    }
    out.push_str("\n  ]");

    out.push_str("\n}\n");
    out
}

fn write_shader_preset(out: &mut String, entry: &NamedShaderPreset) {
    let p = &entry.preset;
    out.push_str("    {\n");
    if let Some(key) = &entry.key {
        out.push_str("      \"key\": ");
        push_json_str(out, key);
        out.push_str(",\n");
    }
    out.push_str("      \"title\": ");
    push_json_str(out, &entry.title);
    out.push_str(",\n      \"description\": ");
    push_json_str(out, &entry.description);
    out.push_str(",\n      \"editable\": ");
    out.push_str(if entry.editable { "true" } else { "false" });
    out.push_str(",\n      \"upscaleResolutionFactor\": ");
    push_f32(out, p.upscale_resolution_factor);
    out.push_str(",\n      \"gamma\": ");
    push_f32(out, p.gamma);
    out.push_str(",\n      \"sunPathAngle\": ");
    push_f32(out, p.sun_path_angle);
    out.push_str(",\n      \"sunriseStartTime\": ");
    out.push_str(&p.sunrise_start_time.to_string());
    out.push_str(",\n      \"sunriseEndTime\": ");
    out.push_str(&p.sunrise_end_time.to_string());
    out.push_str(",\n      \"sunsetStartTime\": ");
    out.push_str(&p.sunset_start_time.to_string());
    out.push_str(",\n      \"sunsetEndTime\": ");
    out.push_str(&p.sunset_end_time.to_string());
    out.push_str(",\n      \"dayBrightness\": ");
    push_f32(out, p.day_brightness);
    out.push_str(",\n      \"nightBrightness\": ");
    push_f32(out, p.night_brightness);
    out.push_str(",\n      \"saturation\": ");
    push_f32(out, p.saturation);
    out.push_str(",\n      \"opacity\": ");
    push_f32(out, p.opacity);
    out.push_str(",\n      \"opacityFactor\": ");
    push_f32(out, p.opacity_factor);
    out.push_str(",\n      \"opacityExponent\": ");
    push_f32(out, p.opacity_exponent);
    out.push_str(",\n      \"topColor\": [");
    push_f32(out, p.top_color[0]);
    out.push_str(", ");
    push_f32(out, p.top_color[1]);
    out.push_str(", ");
    push_f32(out, p.top_color[2]);
    out.push_str("],\n      \"bottomColor\": [");
    push_f32(out, p.bottom_color[0]);
    out.push_str(", ");
    push_f32(out, p.bottom_color[1]);
    out.push_str(", ");
    push_f32(out, p.bottom_color[2]);
    out.push_str("],\n      \"colorTransitionEnd\": ");
    push_f32(out, p.color_transition_end);
    out.push_str(",\n      \"worldCurvatureSize\": ");
    out.push_str(&p.world_curvature_size.to_string());
    out.push_str("\n    }");
}

fn write_noise_preset(out: &mut String, entry: &NamedNoisePreset) {
    out.push_str("    {\n");
    if let Some(key) = &entry.key {
        out.push_str("      \"key\": ");
        push_json_str(out, key);
        out.push_str(",\n");
    }
    out.push_str("      \"title\": ");
    push_json_str(out, &entry.title);
    out.push_str(",\n      \"description\": ");
    push_json_str(out, &entry.description);
    out.push_str(",\n      \"editable\": ");
    out.push_str(if entry.editable { "true" } else { "false" });
    out.push_str(",\n      \"octaves\": [");
    for (i, row) in entry.octaves.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push('[');
        for (j, oct) in row.iter().enumerate() {
            if j > 0 {
                out.push_str(", ");
            }
            out.push_str(&oct.to_string());
        }
        out.push(']');
    }
    out.push_str("]\n    }");
}

/// Deserializes a `config.json` string into [`CloudConfig`].
///
/// Missing fields fall back to Better Clouds 1.15.2 defaults; invalid JSON or a non-object
/// root returns `Err`.
pub fn deserialize_config(text: &str) -> Result<CloudConfig, String> {
    let val = parse_json(text)?;
    let obj = match val {
        JsonValue::Object(map) => map,
        _ => return Err("root JSON value must be an object".into()),
    };

    let mut cfg = CloudConfig::default();

    if let Some(v) = get_bool(&obj, "enabled")? {
        cfg.enabled = v;
    }
    if let Some(v) = get_f32(&obj, "randomPlacement")? {
        cfg.random_placement = v.clamp(0.0, 1.0);
    }
    if let Some(v) = get_f32(&obj, "fuzziness")? {
        cfg.fuzziness = v.clamp(0.0, 1.0);
    }
    if let Some(v) = get_f32(&obj, "yRange")? {
        cfg.y_range = v.clamp(0.0, 265.0);
    }
    if let Some(v) = get_f32(&obj, "yOffset")? {
        cfg.y_offset = v.clamp(-384.0, 256.0);
    }
    if let Some(v) = get_f32(&obj, "bottomSparsity")? {
        cfg.bottom_sparsity = v.clamp(0.0, 1.0);
    }
    if let Some(v) = get_f32(&obj, "sparsity")? {
        cfg.sparsity = v.clamp(0.0, 1.0);
    }
    if let Some(v) = get_f32(&obj, "spacing")? {
        cfg.spacing = v.clamp(2.0, 64.0);
    }
    if let Some(v) = get_f32(&obj, "sizeXZ")? {
        cfg.size_xz = v.clamp(2.0, 64.0);
    }
    if let Some(v) = get_f32(&obj, "sizeY")? {
        cfg.size_y = v.clamp(0.0, 32.0);
    }
    if let Some(v) = get_f32(&obj, "travelSpeed")? {
        cfg.travel_speed = v.clamp(0.0, 0.4);
    }
    if let Some(v) = get_f32(&obj, "windEffectFactor")? {
        cfg.wind_effect_factor = v.clamp(0.0, 1.0);
    }
    if let Some(v) = get_f32(&obj, "windSpeedFactor")? {
        cfg.wind_speed_factor = v.clamp(0.0, 1.0);
    }
    if let Some(v) = get_f32(&obj, "colorVariationFactor")? {
        cfg.color_variation_factor = v.clamp(0.0, 1.0);
    }
    if let Some(v) = get_bool(&obj, "celestialBodyHalo")? {
        cfg.celestial_body_halo = v;
    }
    if let Some(v) = get_f32(&obj, "sunHaloSizeMultiplier")? {
        cfg.sun_halo_size_multiplier = v.clamp(0.05, 2.0);
    }
    if let Some(v) = get_f32(&obj, "moonHaloSizeMultiplier")? {
        cfg.moon_halo_size_multiplier = v.clamp(0.05, 2.0);
    }
    if let Some(v) = get_bool(&obj, "nearCloudFade")? {
        cfg.near_cloud_fade = v;
    }
    if let Some(v) = get_i32(&obj, "chunkSize")? {
        cfg.chunk_size = v.clamp(16, 128);
    }
    if let Some(v) = get_f32(&obj, "samplingScale")? {
        cfg.sampling_scale = v.clamp(0.25, 4.0);
    }
    if let Some(v) = get_f32(&obj, "scaleFalloffMin")? {
        cfg.scale_falloff_min = v.clamp(0.0, 1.0);
    }
    if let Some(v) = get_f32(&obj, "fogRangeFactor")? {
        cfg.fog_range_factor = v.clamp(0.1, 8.0);
    }
    if let Some(v) = get_f32(&obj, "fogDensityFactor")? {
        cfg.fog_density_factor = v.clamp(0.1, 8.0);
    }
    if let Some(v) = get_f32(&obj, "fogEndFactor")? {
        cfg.fog_end_factor = v.clamp(0.1, 8.0);
    }
    if let Some(s) = get_str(&obj, "timeSource")? {
        cfg.time_source = str_to_time_source(s);
    }
    if let Some(v) = get_bool(&obj, "usePersistentBuffers")? {
        cfg.use_persistent_buffers = v;
    }
    if let Some(v) = get_bool(&obj, "useFrustumCulling")? {
        cfg.use_frustum_culling = v;
    }
    if let Some(v) = get_bool(&obj, "useSamplerCaching")? {
        cfg.use_sampler_caching = v;
    }

    if let Some(JsonValue::Array(arr)) = obj.get("enabledDimensions") {
        let mut dims = Vec::new();
        for item in arr {
            match item {
                JsonValue::String(s) if !s.trim().is_empty() => dims.push(s.clone()),
                _ => return Err("enabledDimensions must contain strings".into()),
            }
        }
        cfg.enabled_dimensions = dims;
    } else if obj.contains_key("enabledDimensions") {
        return Err("enabledDimensions must be an array".into());
    }

    if let Some(val) = obj.get("presets") {
        let JsonValue::Array(arr) = val else {
            return Err("presets must be an array".into());
        };
        let mut loaded = Vec::with_capacity(arr.len());
        for item in arr {
            loaded.push(parse_shader_preset(item)?);
        }
        if !loaded.is_empty() {
            cfg.presets = loaded;
        } else {
            cfg.presets = builtin_shader_presets();
        }
    }
    if let Some(idx) = get_i32(&obj, "selectedPreset")? {
        cfg.selected_preset = idx.max(0) as usize;
    }

    if let Some(val) = obj.get("noisePresets") {
        let JsonValue::Array(arr) = val else {
            return Err("noisePresets must be an array".into());
        };
        let mut loaded = Vec::with_capacity(arr.len());
        for item in arr {
            loaded.push(parse_noise_preset(item)?);
        }
        if !loaded.is_empty() {
            cfg.noise_presets = loaded;
        } else {
            cfg.noise_presets = builtin_noise_presets();
        }
    }
    if let Some(idx) = get_i32(&obj, "selectedNoisePreset")? {
        cfg.selected_noise_preset = idx.max(0) as usize;
    }

    cfg.sync_from_selected_presets();
    Ok(cfg)
}

fn parse_shader_preset(val: &JsonValue) -> Result<NamedShaderPreset, String> {
    let JsonValue::Object(map) = val else {
        return Err("shader preset entry must be an object".into());
    };
    let mut p = ShaderPreset::default();
    if let Some(v) = get_f32(map, "upscaleResolutionFactor")? {
        p.upscale_resolution_factor = v.clamp(0.25, 1.0);
    }
    if let Some(v) = get_f32(map, "gamma")? {
        p.gamma = if v.abs() < 0.01 { 1.0 } else { v.clamp(-5.0, 5.0) };
    }
    if let Some(v) = get_f32(map, "sunPathAngle")? {
        p.sun_path_angle = v.clamp(-60.0, 60.0);
    }
    if let Some(v) = get_i32(map, "sunriseStartTime")? {
        p.sunrise_start_time = v.clamp(-6000, 6000);
    }
    if let Some(v) = get_i32(map, "sunriseEndTime")? {
        p.sunrise_end_time = v.clamp(-6000, 6000);
    }
    if let Some(v) = get_i32(map, "sunsetStartTime")? {
        p.sunset_start_time = v.clamp(6000, 18000);
    }
    if let Some(v) = get_i32(map, "sunsetEndTime")? {
        p.sunset_end_time = v.clamp(6000, 18000);
    }
    if let Some(v) = get_f32(map, "dayBrightness")? {
        p.day_brightness = v.clamp(0.1, 4.0);
    }
    if let Some(v) = get_f32(map, "nightBrightness")? {
        p.night_brightness = v.clamp(0.1, 4.0);
    }
    if let Some(v) = get_f32(map, "saturation")? {
        p.saturation = v.clamp(0.0, 2.0);
    }
    if let Some(v) = get_f32(map, "opacity")? {
        p.opacity = v.clamp(0.0, 1.0);
    }
    if let Some(v) = get_f32(map, "opacityFactor")? {
        p.opacity_factor = v.clamp(0.0, 1.0);
    }
    if let Some(v) = get_f32(map, "opacityExponent")? {
        p.opacity_exponent = v.clamp(0.25, 4.0);
    }
    if let Some(rgb) = get_rgb(map, "topColor")? {
        p.top_color = rgb;
    }
    if let Some(rgb) = get_rgb(map, "bottomColor")? {
        p.bottom_color = rgb;
    }
    if let Some(v) = get_f32(map, "colorTransitionEnd")? {
        p.color_transition_end = v.clamp(0.0, 1.0);
    }
    if let Some(v) = get_i32(map, "worldCurvatureSize")? {
        p.world_curvature_size = v;
    }

    let key = get_str(map, "key")?.map(str::to_owned);
    let title = get_str(map, "title")?.unwrap_or("Default").to_owned();
    let description = get_str(map, "description")?.unwrap_or("").to_owned();
    let editable = get_bool(map, "editable")?.unwrap_or(true);
    Ok(NamedShaderPreset {
        key,
        title,
        description,
        editable,
        preset: p,
    })
}

fn parse_noise_preset(val: &JsonValue) -> Result<NamedNoisePreset, String> {
    let JsonValue::Object(map) = val else {
        return Err("noise preset entry must be an object".into());
    };
    let key = get_str(map, "key")?.map(str::to_owned);
    let title = get_str(map, "title")?.unwrap_or("Default").to_owned();
    let description = get_str(map, "description")?.unwrap_or("").to_owned();
    let editable = get_bool(map, "editable")?.unwrap_or(true);

    let mut octaves = Vec::new();
    if let Some(ov) = map.get("octaves") {
        let JsonValue::Array(rows) = ov else {
            return Err("noise preset octaves must be an array".into());
        };
        for row_val in rows {
            let JsonValue::Array(nums) = row_val else {
                return Err("noise preset octave row must be an array".into());
            };
            let mut row = Vec::with_capacity(nums.len());
            for n in nums {
                let JsonValue::Number(f) = n else {
                    return Err("noise preset octave entry must be a number".into());
                };
                if !f.is_finite() {
                    return Err("non-finite octave".into());
                }
                row.push(f.round() as i32);
            }
            if !row.is_empty() {
                octaves.push(row);
            }
        }
    }
    if octaves.is_empty() {
        octaves = vec![vec![-1, 0, 1, 2]];
    }
    Ok(NamedNoisePreset {
        key,
        title,
        description,
        editable,
        octaves,
    })
}

fn time_source_to_str(ts: TimeSource) -> &'static str {
    match ts {
        TimeSource::World => "WORLD",
        TimeSource::Playtime => "PLAYTIME",
        TimeSource::Renderer => "RENDERER",
    }
}

fn str_to_time_source(s: &str) -> TimeSource {
    if s.eq_ignore_ascii_case("PLAYTIME") {
        TimeSource::Playtime
    } else if s.eq_ignore_ascii_case("RENDERER") {
        TimeSource::Renderer
    } else {
        TimeSource::World
    }
}

fn get_bool(map: &BTreeMap<String, JsonValue>, key: &str) -> Result<Option<bool>, String> {
    match map.get(key) {
        None => Ok(None),
        Some(JsonValue::Bool(b)) => Ok(Some(*b)),
        _ => Err(format!("field '{key}' must be a boolean")),
    }
}

fn get_f32(map: &BTreeMap<String, JsonValue>, key: &str) -> Result<Option<f32>, String> {
    match map.get(key) {
        None => Ok(None),
        Some(JsonValue::Number(n)) if n.is_finite() => Ok(Some(*n as f32)),
        _ => Err(format!("field '{key}' must be a finite number")),
    }
}

fn get_i32(map: &BTreeMap<String, JsonValue>, key: &str) -> Result<Option<i32>, String> {
    match map.get(key) {
        None => Ok(None),
        Some(JsonValue::Number(n)) if n.is_finite() => Ok(Some(n.round() as i32)),
        _ => Err(format!("field '{key}' must be an integer")),
    }
}

fn get_str<'a>(
    map: &'a BTreeMap<String, JsonValue>,
    key: &str,
) -> Result<Option<&'a str>, String> {
    match map.get(key) {
        None => Ok(None),
        Some(JsonValue::String(s)) => Ok(Some(s.as_str())),
        _ => Err(format!("field '{key}' must be a string")),
    }
}

fn get_rgb(map: &BTreeMap<String, JsonValue>, key: &str) -> Result<Option<[f32; 3]>, String> {
    match map.get(key) {
        None => Ok(None),
        Some(JsonValue::Array(arr)) if arr.len() == 3 => {
            let mut out = [0.0f32; 3];
            for (i, v) in arr.iter().enumerate() {
                let JsonValue::Number(n) = v else {
                    return Err(format!("field '{key}' must contain 3 numbers"));
                };
                if !n.is_finite() {
                    return Err(format!("field '{key}' contains non-finite number"));
                }
                out[i] = (*n as f32).clamp(0.0, 1.0);
            }
            Ok(Some(out))
        }
        _ => Err(format!("field '{key}' must be an array of 3 numbers")),
    }
}

fn comma_nl(out: &mut String, first: &mut bool) {
    if *first {
        *first = false;
    } else {
        out.push_str(",\n");
    }
}

fn push_key(out: &mut String, indent: usize, key: &str) {
    for _ in 0..indent {
        out.push(' ');
    }
    push_json_str(out, key);
    out.push_str(": ");
}

fn push_f32(out: &mut String, v: f32) {
    if !v.is_finite() {
        out.push('0');
        return;
    }
    let s = format!("{v}");
    out.push_str(&s);
}

fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

// ---------------------------------------------------------------------------
// Minimal strict RFC-8259 JSON parser (zero external crates)
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

fn parse_json(input: &str) -> Result<JsonValue, String> {
    let mut p = JsonParser {
        bytes: input.as_bytes(),
        pos: 0,
        depth: 0,
    };
    p.skip_ws();
    let v = p.parse_value()?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return Err(format!("trailing characters at byte {}", p.pos));
    }
    Ok(v)
}

impl<'a> JsonParser<'a> {
    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Result<JsonValue, String> {
        self.skip_ws();
        self.depth += 1;
        if self.depth > 64 {
            return Err("JSON nesting too deep".into());
        }
        let res = match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string().map(JsonValue::String),
            Some(b't') => self.expect_lit(b"true", JsonValue::Bool(true)),
            Some(b'f') => self.expect_lit(b"false", JsonValue::Bool(false)),
            Some(b'n') => self.expect_lit(b"null", JsonValue::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_number().map(JsonValue::Number),
            Some(c) => Err(format!("unexpected byte '{}' at {}", c as char, self.pos)),
            None => Err("unexpected end of JSON".into()),
        };
        self.depth -= 1;
        res
    }

    fn expect_lit(&mut self, lit: &[u8], val: JsonValue) -> Result<JsonValue, String> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("invalid literal at byte {}", self.pos))
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue, String> {
        self.pos += 1; // '{'
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(map));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(format!("expected string key at byte {}", self.pos));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!("expected ':' at byte {}", self.pos));
            }
            self.pos += 1;
            let val = self.parse_value()?;
            map.insert(key, val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(map));
                }
                _ => return Err(format!("expected ',' or '}}' at byte {}", self.pos)),
            }
        }
    }

    fn parse_array(&mut self) -> Result<JsonValue, String> {
        self.pos += 1; // '['
        self.skip_ws();
        let mut arr = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(arr));
        }
        loop {
            let val = self.parse_value()?;
            arr.push(val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(arr));
                }
                _ => return Err(format!("expected ',' or ']' at byte {}", self.pos)),
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.pos += 1; // '"'
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = *self
                    .bytes
                    .get(self.pos)
                    .ok_or_else(|| "unterminated escape".to_string())?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.parse_hex4()?;
                        if (0xD800..=0xDBFF).contains(&code) {
                            // Surrogate pair
                            if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                return Err("missing low surrogate".into());
                            }
                            self.pos += 2;
                            let low = self.parse_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err("invalid low surrogate".into());
                            }
                            let cp =
                                0x10000 + (((code as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                            let ch =
                                char::from_u32(cp).ok_or_else(|| "invalid unicode".to_string())?;
                            out.push(ch);
                        } else {
                            let ch = char::from_u32(code as u32)
                                .ok_or_else(|| "invalid unicode".to_string())?;
                            out.push(ch);
                        }
                    }
                    _ => return Err(format!("invalid escape '\\{}'", esc as char)),
                }
            } else if b < 0x20 {
                return Err(format!("unescaped control byte at {}", self.pos));
            } else {
                // Copy full UTF-8 character safely.
                let rest = std::str::from_utf8(&self.bytes[self.pos..])
                    .map_err(|_| "invalid UTF-8 in string".to_string())?;
                let ch = rest.chars().next().unwrap();
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err("unterminated string".into())
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        let slice = self
            .bytes
            .get(self.pos..self.pos + 4)
            .ok_or_else(|| "truncated \\u escape".to_string())?;
        let s = std::str::from_utf8(slice).map_err(|_| "bad \\u escape".to_string())?;
        let v = u16::from_str_radix(s, 16).map_err(|_| "bad hex in \\u escape".to_string())?;
        self.pos += 4;
        Ok(v)
    }

    fn parse_number(&mut self) -> Result<f64, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(format!("invalid number at byte {start}")),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("expected digit after '.' at byte {}", self.pos));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("expected exponent digit at byte {}", self.pos));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "invalid number utf8".to_string())?;
        s.parse::<f64>()
            .map_err(|_| format!("invalid float '{s}'"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::{ConfigEntry, ConfigStat};
    use std::sync::Mutex;

    #[derive(Default)]
    struct MemConfigFiles {
        files: Mutex<BTreeMap<String, Vec<u8>>>,
    }

    impl ConfigFiles for MemConfigFiles {
        fn read(&self, file: &ConfigPath) -> Result<Vec<u8>, ConfigFileError> {
            self.files
                .lock()
                .unwrap()
                .get(file.as_str())
                .cloned()
                .ok_or(ConfigFileError::NotFound)
        }

        fn write(&self, file: &ConfigPath, bytes: &[u8]) -> Result<(), ConfigFileError> {
            self.files
                .lock()
                .unwrap()
                .insert(file.as_str().to_owned(), bytes.to_vec());
            Ok(())
        }

        fn list(
            &self,
            _folder: &ConfigPath,
            _after: Option<&str>,
            _limit: u32,
        ) -> Result<Vec<ConfigEntry>, ConfigFileError> {
            Ok(Vec::new())
        }

        fn stat(&self, _path: &ConfigPath) -> Result<Option<ConfigStat>, ConfigFileError> {
            Ok(None)
        }

        fn delete(&self, file: &ConfigPath) -> Result<(), ConfigFileError> {
            self.files
                .lock()
                .unwrap()
                .remove(file.as_str())
                .map(|_| ())
                .ok_or(ConfigFileError::NotFound)
        }
    }

    #[test]
    fn config_json_roundtrip_preserves_values_and_presets() {
        let mut cfg = CloudConfig::default();
        cfg.enabled = false;
        cfg.spacing = 7.5;
        cfg.size_xz = 24.0;
        cfg.size_y = 12.0;
        cfg.sampling_scale = 1.75;
        cfg.shader_preset.opacity = 0.45;
        cfg.shader_preset.opacity_factor = 0.85;
        cfg.sync_shader_preset_to_selected();
        cfg.enabled_dimensions = vec!["minecraft:overworld".into(), "mod:sky".into()];

        let json = serialize_config(&cfg);
        let parsed = deserialize_config(&json).expect("valid json");

        assert_eq!(parsed.enabled, false);
        assert_eq!(parsed.spacing, 7.5);
        assert_eq!(parsed.size_xz, 24.0);
        assert_eq!(parsed.size_y, 12.0);
        assert_eq!(parsed.sampling_scale, 1.75);
        assert!((parsed.shader_preset.opacity - 0.45).abs() < 1e-6);
        assert!((parsed.shader_preset.opacity_factor - 0.85).abs() < 1e-6);
        assert_eq!(parsed.presets.len(), 10);
        assert_eq!(parsed.noise_presets.len(), 5);
        assert_eq!(parsed.enabled_dimensions, cfg.enabled_dimensions);
    }

    #[test]
    fn corrupt_config_backs_up_old_file_and_loads_defaults() {
        let store = MemConfigFiles::default();
        let path = ConfigPath::new(CONFIG_FILE_PATH).unwrap();
        let garbage = b"{ \"enabled\": [BROKEN JSON!!!";
        store.write(&path, garbage).unwrap();

        let loaded = load_from_store(&store);
        assert_eq!(loaded, CloudConfig::default());

        let backup_path = ConfigPath::new("betterclouds/config.json.corrupt").unwrap();
        let backed_up = store.read(&backup_path).expect("backup file must exist");
        assert_eq!(backed_up, garbage);

        // And config.json was replaced with clean defaults so next load succeeds cleanly.
        let reloaded = load_from_store(&store);
        assert_eq!(reloaded, CloudConfig::default());
        assert!(store
            .read(&ConfigPath::new("betterclouds/config.json.corrupt.1").unwrap())
            .is_err());
    }

    #[test]
    fn corrupt_non_utf8_config_does_not_panic() {
        let store = MemConfigFiles::default();
        let path = ConfigPath::new(CONFIG_FILE_PATH).unwrap();
        let invalid = &[0xFF, 0xFE, 0x00, 0x80];
        store.write(&path, invalid).unwrap();

        let loaded = load_from_store(&store);
        assert_eq!(loaded, CloudConfig::default());

        let backup_path = ConfigPath::new("betterclouds/config.json.corrupt").unwrap();
        assert_eq!(store.read(&backup_path).unwrap(), invalid);
    }

    #[test]
    fn en_and_ru_lang_files_are_valid_json_with_matching_keys() {
        let en = include_str!("../assets/betterclouds/lang/en_us.json");
        let ru = include_str!("../assets/betterclouds/lang/ru_ru.json");
        let JsonValue::Object(en_map) = parse_json(en).expect("valid en_us.json") else {
            panic!("en_us.json root must be object");
        };
        let JsonValue::Object(ru_map) = parse_json(ru).expect("valid ru_ru.json") else {
            panic!("ru_ru.json root must be object");
        };
        for key in en_map.keys() {
            assert!(ru_map.contains_key(key), "ru_ru.json missing key: {key}");
        }
        for key in ru_map.keys() {
            assert!(en_map.contains_key(key), "en_us.json missing key: {key}");
        }
    }
}
