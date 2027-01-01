//! Pure domain rules for Simple Weather (`simple_weather`).
//!
//! Zero Horizon types, zero external crates — compiles standalone in `tests/logic/`.
//! Every default, range bound, probability, color conversion, and physics step matches
//! `simple_weather-1.0.13-hotfix.jar`.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "simple_weather";

/// Qualified particle type id for raindrops.
pub const RAIN_PARTICLE_ID: &str = "simple_weather:rain";
/// Qualified particle type id for snowflakes.
pub const SNOW_PARTICLE_ID: &str = "simple_weather:snow";
/// Qualified vanilla splash particle id spawned when rain collides.
pub const VANILLA_RAIN_SPLASH_ID: &str = "minecraft:rain";

/// Render group id for rain particles.
pub const RAIN_GROUP_ID: &str = "simple_weather:rain_group";
/// Render group id for snow particles.
pub const SNOW_GROUP_ID: &str = "simple_weather:snow_group";

/// Config filename under Horizon's owned mod config directory.
pub const CONFIG_FILE_NAME: &str = "simple_weather-client.toml";

/// Spawn attempt probability per loop iteration (`0.00625f` = 1/160).
pub const SPAWN_ATTEMPT_CHANCE: f32 = 0.00625;
/// Rain level threshold above which custom weather spawns (`0.001f`).
pub const MIN_RAIN_LEVEL: f32 = 0.001;
/// Thunder level threshold above which thunderstorm particle count is used (`0.1f`).
pub const THUNDER_LEVEL_THRESHOLD: f32 = 0.1;
/// Rain spawn exclusion half-width around the player center (`|dx| < 3 && |dz| < 3`).
pub const RAIN_EXCLUSION_RADIUS: i32 = 3;
/// Vertical offset added when lifting or retrying rain spawn checks.
pub const RAIN_SPAWN_Y_OFFSET: i32 = 24;
/// Player velocity lead multiplier applied to spawn center.
pub const VELOCITY_LEAD_FACTOR: f32 = 32.0;
/// Base RGB24 snow particle color (`13421772` = `0xCCCCCC`).
pub const SNOW_COLOR_RGB24: u32 = 0x00CC_CCCC;
/// Tint brightness multiplier applied to rain color (`0.8f`).
pub const RAIN_TINT_MULTIPLIER: f32 = 0.8;
/// Alpha threshold above which particles use opaque blending (`0.95f`).
pub const OPAQUE_ALPHA_THRESHOLD: f32 = 0.95;
/// Vanilla gravity base acceleration per tick (`0.04`).
pub const GRAVITY_ACCEL_BASE: f64 = 0.04;
/// Particle gravity multiplier passed to `BaseAshSmokeParticle` (`0.0125f`).
pub const PARTICLE_GRAVITY: f32 = 0.0125;
/// Rain drag/friction per tick (`1.0f`).
pub const RAIN_FRICTION: f64 = 1.0;
/// Snow drag/friction per tick (`BaseAshSmokeParticle` default `0.96f`).
pub const SNOW_FRICTION: f64 = 0.96;
/// Normalized age threshold past which rain and snow shrink each tick (`0.7f`).
pub const SHRINK_AGE_RATIO: f32 = 0.7;
/// Per-tick size shrink multiplier past `SHRINK_AGE_RATIO` (`0.9f`).
pub const SHRINK_FACTOR: f32 = 0.9;
/// Rain turbulence application probability per tick (`0.1f`).
pub const RAIN_TURBULENCE_CHANCE: f32 = 0.1;
/// Rain horizontal X turbulence multiplier (`1.05d`).
pub const RAIN_TURBULENCE_X: f64 = 1.05;
/// Rain horizontal Z turbulence multiplier (`1.05f` cast to f64, matching upstream bytecode).
pub const RAIN_TURBULENCE_Z: f64 = 1.049_999_952_316_284_2;
/// Rain vertical turbulence multiplier (`0.95f` cast to f64).
pub const RAIN_TURBULENCE_Y: f64 = 0.949_999_988_079_071;
/// Base ambient rain sound volume (vanilla `WeatherEffectRenderer.tickRain`).
pub const RAIN_SOUND_VOLUME: f32 = 0.2;
/// Muffled rain sound volume when under a roof/cover (`minecraft:weather.rain.above`).
pub const RAIN_ABOVE_SOUND_VOLUME: f32 = 0.1;
/// Ambient rain sound pitch when exposed to sky.
pub const RAIN_SOUND_PITCH: f32 = 1.0;
/// Muffled rain sound pitch when under a roof/cover.
pub const RAIN_ABOVE_SOUND_PITCH: f32 = 0.5;
/// Sound event id for exposed ambient rain.
pub const RAIN_SOUND_EVENT: &str = "minecraft:weather.rain";
/// Sound event id for muffled rain heard from under cover.
pub const RAIN_ABOVE_SOUND_EVENT: &str = "minecraft:weather.rain.above";
/// Horizontal search radius for ambient rain sound emission.
pub const RAIN_SOUND_RANGE: i32 = 10;
/// Unit-box tolerance used when matching `isCollisionShapeFullBlock`.
const FULL_BLOCK_EPS: f64 = 1e-6;
/// Base quad size conversion from config scale (`scale * 0.1`).
pub const BASE_QUAD_SIZE: f32 = 0.1;
/// Vertical offset added to rain collision splashes (`0.25`).
pub const SPLASH_Y_OFFSET: f64 = 0.25;
/// April Fools rainbow cycle period in milliseconds (`10_000`).
pub const FOOLS_CYCLE_MS: u64 = 10_000;
/// Color blend interpolation rate per partial tick (`0.01f`).
pub const COLOR_BLEND_RATE: f32 = 0.01;
/// Maximum number of column height queries per client tick (safety cap).
pub const MAX_COLUMNS_PER_TICK: usize = 512;

/// Validate a Horizon identifier or namespace.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Deterministic Xorshift64 PRNG for pure rules and weather spawning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Xorshift64 {
    state: u64,
}

impl Xorshift64 {
    /// Create a seeded generator (zero seed is remapped to a non-zero constant).
    pub fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9E37_79B9_7F4A_7C15
            } else {
                seed
            },
        }
    }

    /// Generate the next raw 64-bit value.
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// Generate a float in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as u32) as f32 / (1u32 << 24) as f32
    }

    /// Generate a double in `[0.0, 1.0)`.
    pub fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) / ((1u64 << 53) as f64)
    }

    /// Generate an integer uniformly in `0..bound` (returns 0 if `bound <= 0`).
    pub fn next_int(&mut self, bound: i32) -> i32 {
        if bound <= 0 {
            return 0;
        }
        (self.next_u64() % bound as u64) as i32
    }

    /// Generate an integer uniformly in `min..=max`.
    pub fn next_int_inclusive(&mut self, min: i32, max: i32) -> i32 {
        if max <= min {
            return min;
        }
        let span = (max as i64 - min as i64 + 1) as u64;
        min + (self.next_u64() % span) as i32
    }
}

/// Vanilla particle quality setting mirroring `ParticleStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleQuality {
    /// All particles (`divisor = 1`).
    All,
    /// Decreased particles (`divisor = 2`).
    Decreased,
    /// Minimal particles (`divisor = 4`).
    Minimal,
}

impl ParticleQuality {
    /// Map Horizon's `ClientGraphicsOptions.particles` (`0 = all, 1 = decreased, 2 = minimal`).
    pub fn from_option(value: u8) -> Self {
        match value {
            0 => Self::All,
            1 => Self::Decreased,
            _ => Self::Minimal,
        }
    }

    /// Divisor applied to the configured weather particle count.
    pub fn divisor(self) -> i32 {
        match self {
            Self::All => 1,
            Self::Decreased => 2,
            Self::Minimal => 4,
        }
    }
}

/// Biome precipitation classification (pure equivalent of `Biome.Precipitation`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrecipitationKind {
    None,
    Rain,
    Snow,
}

/// All 17 client configuration options from `SimpleWeatherConfig`.
#[derive(Clone, Debug, PartialEq)]
pub struct WeatherConfig {
    pub override_weather: bool,
    pub weather_particle_count: i32,
    pub weather_particle_thunder_count: i32,
    pub rain_particle_alpha: f64,
    pub rain_particle_scale: f64,
    pub rain_lifetime: i32,
    pub rain_range: i32,
    pub rain_random: bool,
    pub rain_collision_percent: i32,
    pub rain_color_blending_frequency: i32,
    pub use_cached_aabb: bool,
    pub full_biome_lookup: bool,
    pub snow_particle_alpha: f64,
    pub snow_particle_scale: f64,
    pub snow_lifetime: i32,
    pub snow_range: i32,
    pub snow_outer_range: i32,
}

impl Default for WeatherConfig {
    fn default() -> Self {
        Self {
            override_weather: true,
            weather_particle_count: 4500,
            weather_particle_thunder_count: 7875,
            rain_particle_alpha: 0.8,
            rain_particle_scale: 1.65,
            rain_lifetime: 70,
            rain_range: 22,
            rain_random: true,
            rain_collision_percent: 100,
            rain_color_blending_frequency: 4,
            use_cached_aabb: true,
            full_biome_lookup: true,
            snow_particle_alpha: 1.0,
            snow_particle_scale: 1.4,
            snow_lifetime: 30,
            snow_range: 12,
            snow_outer_range: 16,
        }
    }
}

/// Canonical list of all 17 config keys in order.
pub const CONFIG_KEYS: &[&str] = &[
    "override_weather",
    "weather_particle_count",
    "weather_particle_thunder_count",
    "rain_particle_alpha",
    "rain_particle_scale",
    "rain_lifetime",
    "rain_range",
    "rain_random",
    "rain_collision_percent",
    "rain_color_blending_frequency",
    "use_cached_aabb",
    "full_biome_lookup",
    "snow_particle_alpha",
    "snow_particle_scale",
    "snow_lifetime",
    "snow_range",
    "snow_outer_range",
];

impl WeatherConfig {
    /// Reset all settings to Simple Weather defaults.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Read a setting value as a formatted string.
    pub fn get(&self, key: &str) -> Option<String> {
        Some(match key {
            "override_weather" => self.override_weather.to_string(),
            "weather_particle_count" => self.weather_particle_count.to_string(),
            "weather_particle_thunder_count" => self.weather_particle_thunder_count.to_string(),
            "rain_particle_alpha" => fmt_f64(self.rain_particle_alpha),
            "rain_particle_scale" => fmt_f64(self.rain_particle_scale),
            "rain_lifetime" => self.rain_lifetime.to_string(),
            "rain_range" => self.rain_range.to_string(),
            "rain_random" => self.rain_random.to_string(),
            "rain_collision_percent" => self.rain_collision_percent.to_string(),
            "rain_color_blending_frequency" => self.rain_color_blending_frequency.to_string(),
            "use_cached_aabb" => self.use_cached_aabb.to_string(),
            "full_biome_lookup" => self.full_biome_lookup.to_string(),
            "snow_particle_alpha" => fmt_f64(self.snow_particle_alpha),
            "snow_particle_scale" => fmt_f64(self.snow_particle_scale),
            "snow_lifetime" => self.snow_lifetime.to_string(),
            "snow_range" => self.snow_range.to_string(),
            "snow_outer_range" => self.snow_outer_range.to_string(),
            _ => return None,
        })
    }

    /// Validate and apply a setting update by key and string value.
    pub fn set(&mut self, key: &str, raw: &str) -> Result<String, String> {
        let v = raw.trim();
        match key {
            "override_weather" => self.override_weather = parse_bool(key, v)?,
            "weather_particle_count" => {
                self.weather_particle_count = parse_i32_range(key, v, 100, 20000)?
            }
            "weather_particle_thunder_count" => {
                self.weather_particle_thunder_count = parse_i32_range(key, v, 100, 20000)?
            }
            "rain_particle_alpha" => {
                self.rain_particle_alpha = parse_f64_range(key, v, 0.2, 1.0)?
            }
            "rain_particle_scale" => {
                self.rain_particle_scale = parse_f64_range(key, v, 0.1, 4.0)?
            }
            "rain_lifetime" => self.rain_lifetime = parse_i32_range(key, v, 10, 120)?,
            "rain_range" => self.rain_range = parse_i32_range(key, v, 5, 64)?,
            "rain_random" => self.rain_random = parse_bool(key, v)?,
            "rain_collision_percent" => {
                self.rain_collision_percent = parse_i32_range(key, v, 0, 100)?
            }
            "rain_color_blending_frequency" => {
                self.rain_color_blending_frequency = parse_i32_range(key, v, 0, 20)?
            }
            "use_cached_aabb" => self.use_cached_aabb = parse_bool(key, v)?,
            "full_biome_lookup" => self.full_biome_lookup = parse_bool(key, v)?,
            "snow_particle_alpha" => {
                self.snow_particle_alpha = parse_f64_range(key, v, 0.2, 1.0)?
            }
            "snow_particle_scale" => {
                self.snow_particle_scale = parse_f64_range(key, v, 0.1, 4.0)?
            }
            "snow_lifetime" => self.snow_lifetime = parse_i32_range(key, v, 10, 100)?,
            "snow_range" => self.snow_range = parse_i32_range(key, v, 5, 64)?,
            "snow_outer_range" => self.snow_outer_range = parse_i32_range(key, v, 5, 64)?,
            _ => return Err(format!("unknown config key `{key}`")),
        }
        Ok(self.get(key).unwrap_or_default())
    }

    /// Serialize to a clean NeoForge-compatible TOML layout (`simple_weather-client.toml`).
    pub fn to_toml(&self) -> String {
        format!(
            "# Simple Weather client configuration (Horizon clean-room port)\n\
override_weather = {}\n\
weather_particle_count = {}\n\
weather_particle_thunder_count = {}\n\
\n\
[Rain]\n\
rain_particle_alpha = {}\n\
rain_particle_scale = {}\n\
rain_lifetime = {}\n\
rain_range = {}\n\
rain_random = {}\n\
rain_collision_percent = {}\n\
rain_color_blending_frequency = {}\n\
use_cached_aabb = {}\n\
full_biome_lookup = {}\n\
\n\
[Snow]\n\
snow_particle_alpha = {}\n\
snow_particle_scale = {}\n\
snow_lifetime = {}\n\
snow_range = {}\n\
snow_outer_range = {}\n",
            self.override_weather,
            self.weather_particle_count,
            self.weather_particle_thunder_count,
            fmt_f64(self.rain_particle_alpha),
            fmt_f64(self.rain_particle_scale),
            self.rain_lifetime,
            self.rain_range,
            self.rain_random,
            self.rain_collision_percent,
            self.rain_color_blending_frequency,
            self.use_cached_aabb,
            self.full_biome_lookup,
            fmt_f64(self.snow_particle_alpha),
            fmt_f64(self.snow_particle_scale),
            self.snow_lifetime,
            self.snow_range,
            self.snow_outer_range,
        )
    }

    /// Parse TOML text into a validated `WeatherConfig`. Invalid lines/values keep defaults.
    pub fn from_toml(text: &str) -> Self {
        let mut cfg = Self::default();
        for raw_line in text.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() || line.starts_with('[') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val = v.trim();
            let _ = cfg.set(key, val);
        }
        cfg
    }
}

fn fmt_f64(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{v:.1}")
    } else {
        format!("{v}")
    }
}

fn parse_bool(key: &str, v: &str) -> Result<bool, String> {
    match v.to_ascii_lowercase().as_str() {
        "true" | "1" | "on" | "yes" => Ok(true),
        "false" | "0" | "off" | "no" => Ok(false),
        _ => Err(format!("`{key}` expects true or false, got `{v}`")),
    }
}

fn parse_i32_range(key: &str, v: &str, min: i32, max: i32) -> Result<i32, String> {
    let parsed = v
        .parse::<i32>()
        .map_err(|_| format!("`{key}` expects an integer in {min}..={max}, got `{v}`"))?;
    if !(min..=max).contains(&parsed) {
        return Err(format!("`{key}` must be in {min}..={max}, got {parsed}"));
    }
    Ok(parsed)
}

fn parse_f64_range(key: &str, v: &str, min: f64, max: f64) -> Result<f64, String> {
    let parsed = v
        .parse::<f64>()
        .map_err(|_| format!("`{key}` expects a number in {min}..={max}, got `{v}`"))?;
    if !parsed.is_finite() || parsed < min || parsed > max {
        return Err(format!("`{key}` must be in {min}..={max}, got {parsed}"));
    }
    Ok(parsed)
}

/// Returns true on April 1st (`IsFools` Easter egg).
pub fn is_april_fools(month: u32, day: u32) -> bool {
    month == 4 && day == 1
}

/// Exact port of `ColorUtils.HSBtoFRGB(hue, saturation, brightness)` returning ARGB (`0xFFRRGGBB`).
pub fn hsb_to_rgb24(hue: f32, saturation: f32, brightness: f32) -> u32 {
    let (r, g, b): (i32, i32, i32) = if saturation == 0.0 {
        let c = (brightness * 255.0 + 0.5) as i32;
        (c, c, c)
    } else {
        let h = (hue - hue.floor()) * 6.0;
        let f = h - h.floor();
        let p = brightness * (1.0 - saturation);
        let q = brightness * (1.0 - saturation * f);
        let t = brightness * (1.0 - saturation * (1.0 - f));
        let to_u8 = |v: f32| (v * 255.0 + 0.5) as i32;
        match h as i32 {
            0 => (to_u8(brightness), to_u8(t), to_u8(p)),
            1 => (to_u8(q), to_u8(brightness), to_u8(p)),
            2 => (to_u8(p), to_u8(brightness), to_u8(t)),
            3 => (to_u8(p), to_u8(q), to_u8(brightness)),
            4 => (to_u8(t), to_u8(p), to_u8(brightness)),
            5 => (to_u8(brightness), to_u8(p), to_u8(q)),
            _ => (0, 0, 0),
        }
    };
    0xFF00_0000 | ((r & 0xFF) as u32) << 16 | ((g & 0xFF) as u32) << 8 | ((b & 0xFF) as u32)
}

/// Convert ARGB/RGB32 integer into normalized `[r, g, b, a]` matching `ColorUtils.convertToRGBAVec`.
pub fn argb_to_rgba(color: u32) -> [f32; 4] {
    let a = ((color >> 24) & 0xFF) as f32 / 255.0;
    let r = ((color >> 16) & 0xFF) as f32 / 255.0;
    let g = ((color >> 8) & 0xFF) as f32 / 255.0;
    let b = (color & 0xFF) as f32 / 255.0;
    [r, g, b, a]
}

/// Convert normalized RGB floats `[r, g, b]` into packed RGB24 (`0x00RRGGBB`).
pub fn rgb_floats_to_rgb24(rgb: [f32; 3]) -> u32 {
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    (ch(rgb[0]) << 16) | (ch(rgb[1]) << 8) | ch(rgb[2])
}

/// Compute the April Fools rainbow hue `[0.0, 1.0)` for `time_millis` and particle `salt`.
pub fn april_fools_hue(time_millis: u64, salt: u64) -> f32 {
    let offset = salt % FOOLS_CYCLE_MS;
    ((time_millis.wrapping_add(offset)) % FOOLS_CYCLE_MS) as f32 / FOOLS_CYCLE_MS as f32
}

/// Compute final raindrop tint RGB24 matching `RainParticle.invalidateTint`.
///
/// Multiplies the biome water color (or April Fools HSB rainbow) by `0.8`.
pub fn rain_tint_rgb24(biome_water_color: u32, is_fools: bool, time_millis: u64, salt: u64) -> u32 {
    let base = if is_fools {
        hsb_to_rgb24(april_fools_hue(time_millis, salt), 1.0, 1.0)
    } else {
        biome_water_color | 0xFF00_0000
    };
    let rgba = argb_to_rgba(base);
    rgb_floats_to_rgb24([
        rgba[0] * RAIN_TINT_MULTIPLIER,
        rgba[1] * RAIN_TINT_MULTIPLIER,
        rgba[2] * RAIN_TINT_MULTIPLIER,
    ])
}

/// Compute final snowflake tint RGB24 matching `SnowParticle` (`0xCCCCCC`, or rainbow on April Fools).
pub fn snow_tint_rgb24(is_fools: bool, time_millis: u64, salt: u64) -> u32 {
    if is_fools {
        hsb_to_rgb24(april_fools_hue(time_millis, salt), 1.0, 1.0) & 0x00FF_FFFF
    } else {
        SNOW_COLOR_RGB24
    }
}

/// Linearly blend previous color toward target color by `partial * 0.01` (`RainParticle.render`).
pub fn blend_rain_color(prev: [f32; 4], target: [f32; 4], partial: f32) -> [f32; 4] {
    let t = (partial * COLOR_BLEND_RATE).clamp(0.0, 1.0);
    [
        prev[0] + (target[0] - prev[0]) * t,
        prev[1] + (target[1] - prev[1]) * t,
        prev[2] + (target[2] - prev[2]) * t,
        prev[3] + (target[3] - prev[3]) * t,
    ]
}

/// Returns true if an alpha value selects opaque rendering (`> 0.95f`).
pub fn is_opaque_alpha(alpha: f32) -> bool {
    alpha > OPAQUE_ALPHA_THRESHOLD
}

/// Pack a 24-bit RGB integer losslessly inside an `f32` (exact integer precision up to 2^24).
pub fn pack_rgb24_f32(rgb24: u32) -> f32 {
    (rgb24 & 0x00FF_FFFF) as f32
}

/// Unpack a 24-bit RGB integer previously stored by `pack_rgb24_f32`.
pub fn unpack_rgb24_f64(v: f64) -> u32 {
    (v.round().clamp(0.0, 16_777_215.0) as u32) & 0x00FF_FFFF
}

/// Whether weather particles should run this tick.
pub fn should_run_weather_tick(
    cfg: &WeatherConfig,
    is_paused: bool,
    runs_normally: bool,
    rain_level: f32,
) -> bool {
    cfg.override_weather && !is_paused && runs_normally && rain_level > MIN_RAIN_LEVEL
}

/// Compute loop iterations per client tick matching `SimpleWeather$NeoBus.renderWeather`.
pub fn spawn_count_per_tick(cfg: &WeatherConfig, thunder_level: f32, quality: ParticleQuality) -> i32 {
    let base = if thunder_level <= THUNDER_LEVEL_THRESHOLD {
        cfg.weather_particle_count
    } else {
        cfg.weather_particle_thunder_count
    };
    base / quality.divisor()
}

/// Lead the horizontal spawn center ahead of player movement by `velocity * 32`.
pub fn spawn_lead_center(cam_x: i32, cam_z: i32, vel_x: f32, vel_z: f32) -> (i32, i32) {
    let cx = (cam_x as f32 + vel_x * VELOCITY_LEAD_FACTOR) as i32;
    let cz = (cam_z as f32 + vel_z * VELOCITY_LEAD_FACTOR) as i32;
    (cx, cz)
}

/// Roll the per-iteration spawn chance (`<= 0.00625f`).
pub fn should_spawn_attempt(rng: &mut Xorshift64) -> bool {
    rng.next_f32() <= SPAWN_ATTEMPT_CHANCE
}

/// Check if an offset `(dx, dz)` falls inside the 5x5 rain exclusion square around the camera.
pub fn is_inside_rain_exclusion(dx: i32, dz: i32) -> bool {
    dx.abs() < RAIN_EXCLUSION_RADIUS && dz.abs() < RAIN_EXCLUSION_RADIUS
}

/// Choose a candidate block position for rain spawning, or `None` if chance/exclusion skips it.
pub fn choose_rain_candidate(
    rng: &mut Xorshift64,
    center: (i32, i32),
    cam_y: i32,
    range: i32,
) -> Option<(i32, i32, i32)> {
    if !should_spawn_attempt(rng) {
        return None;
    }
    let x = center.0 + rng.next_int_inclusive(-range, range);
    let z = center.1 + rng.next_int_inclusive(-range, range);
    if is_inside_rain_exclusion(x - center.0, z - center.1) {
        return None;
    }
    Some((x, cam_y, z))
}

/// Resolve final rain spawn Y matching `addRain` (tries `cam_y`, retries `cam_y + 24`, lifts `+24`).
pub fn resolve_rain_spawn_y(cam_y: i32, can_at_base: bool, can_at_above: bool) -> Option<i32> {
    if can_at_base || can_at_above {
        Some(cam_y + RAIN_SPAWN_Y_OFFSET)
    } else {
        None
    }
}

/// Choose a candidate block position for snowflake spawning, or `None` if chance skips it.
pub fn choose_snow_candidate(
    rng: &mut Xorshift64,
    center: (i32, i32),
    cam_y: i32,
    range: i32,
) -> Option<(i32, i32, i32)> {
    if !should_spawn_attempt(rng) {
        return None;
    }
    let x = center.0 + rng.next_int_inclusive(-range, range);
    let y = cam_y + rng.next_int_inclusive(-range, range);
    let z = center.1 + rng.next_int_inclusive(-range, range);
    Some((x, y, z))
}

/// Pure precipitation check matching `shouldNotPrecipitateAt`.
pub fn can_precipitate_at(
    block_y: i32,
    motion_blocking_height: i32,
    can_see_sky: bool,
    is_full_collision_block: bool,
    biome_precip: PrecipitationKind,
    expected: PrecipitationKind,
) -> bool {
    if motion_blocking_height > block_y {
        return false;
    }
    if !can_see_sky {
        return false;
    }
    if is_full_collision_block {
        return false;
    }
    biome_precip == expected
}

/// Exact port of `RainParticle$Provider` / `SnowParticle$Provider` velocity randomization.
pub fn provider_initial_velocity(rng: &mut Xorshift64, base: [f64; 3]) -> [f64; 3] {
    let vx = (rng.next_f32() as f64) * -1.9 * (rng.next_f32() as f64) * 0.1 + base[0];
    let vy = (rng.next_f32() as f64) * -0.5 * (rng.next_f32() as f64) * 0.5 + base[1];
    let vz = (rng.next_f32() as f64) * -1.9 * (rng.next_f32() as f64) * 0.1 + base[2];
    [vx, vy, vz]
}

/// Exact port of `RainParticle` constructor velocity adjustment.
pub fn rain_init_velocity(rng: &mut Xorshift64, base: [f64; 3], is_random: bool) -> [f64; 3] {
    let mut v = provider_initial_velocity(rng, base);
    v[1] += (rng.next_f32() as f64) * -0.2 - 0.699_999_988_079_071;
    if !is_random {
        v[0] = 0.0;
        v[2] = 0.0;
    } else {
        v[0] += (rng.next_f32() as f64) * 0.1 + 0.100_000_001_490_116_12;
        v[2] += (rng.next_f32() as f64) * 0.1 + 0.100_000_001_490_116_12;
    }
    v
}

/// Exact port of `SnowParticle` constructor velocity adjustment.
pub fn snow_init_velocity(rng: &mut Xorshift64, base: [f64; 3]) -> [f64; 3] {
    let mut v = provider_initial_velocity(rng, base);
    v[1] += (rng.next_f32() as f64) * -0.1 - 0.050_000_000_745_058_06;
    v
}

/// Check if a raindrop collision triggers a splash particle (`rand(0..100) <= percent`).
pub fn should_spawn_collision_splash(rng: &mut Xorshift64, collision_percent: i32) -> bool {
    if collision_percent <= 0 {
        return false;
    }
    if collision_percent >= 100 {
        return true;
    }
    rng.next_int(100) <= collision_percent
}

/// Pure simulation state of a single raindrop particle.
#[derive(Clone, Debug, PartialEq)]
pub struct RainParticleState {
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub age: i32,
    pub lifetime: i32,
    pub size: f32,
    pub surface_y: f64,
    pub removed: bool,
}

/// Outcome of advancing a raindrop by one tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RainStepOutcome {
    Alive,
    Expired,
    Collided { spawn_splash: bool },
}

/// Advance a single raindrop particle by one tick (`RainParticle.tick`).
pub fn step_rain_particle(
    p: &mut RainParticleState,
    cfg: &WeatherConfig,
    rng: &mut Xorshift64,
) -> RainStepOutcome {
    let old_age = p.age;
    p.age += 1;
    if old_age >= p.lifetime {
        p.removed = true;
        return RainStepOutcome::Expired;
    }

    p.vel[1] -= GRAVITY_ACCEL_BASE * PARTICLE_GRAVITY as f64;
    let prev_y = p.pos[1];
    p.pos[0] += p.vel[0];
    p.pos[1] += p.vel[1];
    p.pos[2] += p.vel[2];

    if p.pos[1] <= p.surface_y || p.pos[1] == prev_y {
        p.pos[1] = p.surface_y;
        p.removed = true;
        return RainStepOutcome::Collided {
            spawn_splash: should_spawn_collision_splash(rng, cfg.rain_collision_percent),
        };
    }

    p.vel[0] *= RAIN_FRICTION;
    p.vel[1] *= RAIN_FRICTION;
    p.vel[2] *= RAIN_FRICTION;

    if p.lifetime > 0 && (p.age as f32 / p.lifetime as f32) > SHRINK_AGE_RATIO {
        p.size *= SHRINK_FACTOR;
    }

    if cfg.rain_random && rng.next_f32() < RAIN_TURBULENCE_CHANCE {
        p.vel[0] *= RAIN_TURBULENCE_X;
        p.vel[2] *= RAIN_TURBULENCE_Z;
        p.vel[1] *= RAIN_TURBULENCE_Y;
    }

    RainStepOutcome::Alive
}

/// Pure simulation state of a single snowflake particle.
#[derive(Clone, Debug, PartialEq)]
pub struct SnowParticleState {
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub age: i32,
    pub lifetime: i32,
    pub size: f32,
    pub surface_y: f64,
    pub removed: bool,
}

/// Advance a single snowflake particle by one tick (`SnowParticle.tick`).
/// Returns `true` if the snowflake remains alive.
pub fn step_snow_particle(p: &mut SnowParticleState) -> bool {
    let old_age = p.age;
    p.age += 1;
    if old_age >= p.lifetime {
        p.removed = true;
        return false;
    }

    p.vel[1] -= GRAVITY_ACCEL_BASE * PARTICLE_GRAVITY as f64;
    let prev_y = p.pos[1];
    p.pos[0] += p.vel[0];
    p.pos[1] += p.vel[1];
    p.pos[2] += p.vel[2];

    if p.pos[1] <= p.surface_y || p.pos[1] == prev_y {
        p.pos[1] = p.surface_y;
        p.removed = true;
        return false;
    }

    p.vel[0] *= SNOW_FRICTION;
    p.vel[1] *= SNOW_FRICTION;
    p.vel[2] *= SNOW_FRICTION;

    if p.lifetime > 0 && (p.age as f32 / p.lifetime as f32) > SHRINK_AGE_RATIO {
        p.size *= SHRINK_FACTOR;
    }

    true
}

/// Parsed `/simpleweather` command action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandAction {
    Status,
    List,
    Get(String),
    Set(String, String),
    Toggle,
    Reset,
    Help,
    Error(String),
}

/// Parse subcommand literals and argument values into a `CommandAction`.
pub fn parse_command_action(sub: Option<&str>, key: Option<&str>, value: Option<&str>) -> CommandAction {
    match sub.map(|s| s.to_ascii_lowercase()).as_deref() {
        None | Some("status") => CommandAction::Status,
        Some("list") => CommandAction::List,
        Some("toggle") => CommandAction::Toggle,
        Some("reset") => CommandAction::Reset,
        Some("help") => CommandAction::Help,
        Some("get") => match key {
            Some(k) => CommandAction::Get(k.to_ascii_lowercase()),
            None => CommandAction::Error("usage: /simpleweather get <key>".into()),
        },
        Some("set") => match (key, value) {
            (Some(k), Some(v)) => CommandAction::Set(k.to_ascii_lowercase(), v.to_owned()),
            _ => CommandAction::Error("usage: /simpleweather set <key> <value>".into()),
        },
        Some(other) => CommandAction::Error(format!(
            "unknown subcommand `{other}`; try status, list, get, set, toggle, reset, help"
        )),
    }
}

/// Format a concise status summary for `/simpleweather status`.
pub fn format_status(cfg: &WeatherConfig, is_fools: bool) -> String {
    format!(
        "[simple_weather] enabled={} count={}/{} rain(alpha={}, scale={}, life={}, range={}, rand={}, splash={}%, blend={}) snow(alpha={}, scale={}, life={}, range={}/{}) fools={}",
        cfg.override_weather,
        cfg.weather_particle_count,
        cfg.weather_particle_thunder_count,
        fmt_f64(cfg.rain_particle_alpha),
        fmt_f64(cfg.rain_particle_scale),
        cfg.rain_lifetime,
        cfg.rain_range,
        cfg.rain_random,
        cfg.rain_collision_percent,
        cfg.rain_color_blending_frequency,
        fmt_f64(cfg.snow_particle_alpha),
        fmt_f64(cfg.snow_particle_scale),
        cfg.snow_lifetime,
        cfg.snow_range,
        cfg.snow_outer_range,
        is_fools,
    )
}

/// Returns `true` if any collision box in `boxes` covers the entire unit cube at `pos`.
pub fn is_full_unit_collision_box(pos: [i32; 3], boxes: &[[f64; 6]]) -> bool {
    let min_x = pos[0] as f64;
    let min_y = pos[1] as f64;
    let min_z = pos[2] as f64;
    let max_x = min_x + 1.0;
    let max_y = min_y + 1.0;
    let max_z = min_z + 1.0;
    boxes.iter().any(|b| {
        b[0] <= min_x + FULL_BLOCK_EPS
            && b[1] <= min_y + FULL_BLOCK_EPS
            && b[2] <= min_z + FULL_BLOCK_EPS
            && b[3] >= max_x - FULL_BLOCK_EPS
            && b[4] >= max_y - FULL_BLOCK_EPS
            && b[5] >= max_z - FULL_BLOCK_EPS
    })
}

/// Vanilla-style ambient rain sound timer state (restores audio when `tick_weather_effects` cancels).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RainSoundTimer {
    pub elapsed: i32,
}

impl RainSoundTimer {
    /// Reset timer when weather stops or is disabled.
    pub fn reset(&mut self) {
        self.elapsed = 0;
    }

    /// Advance the timer by one tick and return `true` when an ambient rain sound should play.
    ///
    /// Mirrors vanilla's `rainSoundTime++ > random.nextInt(3)` cadence, scaled softly by `rain_level`
    /// (`rain_level <= MIN_RAIN_LEVEL` resets the timer and returns `false`).
    pub fn should_play(&mut self, rain_level: f32, rng: &mut Xorshift64) -> bool {
        if rain_level <= MIN_RAIN_LEVEL {
            self.elapsed = 0;
            return false;
        }
        let threshold = rng.next_int(3);
        let next = self.elapsed.saturating_add(1);
        if next > threshold {
            self.elapsed = 0;
            true
        } else {
            self.elapsed = next;
            false
        }
    }
}

/// Resolved ambient rain sound parameters for a sampled surface position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RainSoundSpec {
    pub event: &'static str,
    pub position: [f64; 3],
    pub volume: f32,
    pub pitch: f32,
}

/// Pick the vanilla ambient rain sound (`weather.rain` or muffled `weather.rain.above`).
pub fn select_rain_sound(
    camera_y: i32,
    sample_x: i32,
    surface_y: i32,
    sample_z: i32,
    rain_level: f32,
    can_see_sky_at_camera: bool,
) -> Option<RainSoundSpec> {
    if rain_level <= MIN_RAIN_LEVEL {
        return None;
    }
    let scale = rain_level.clamp(0.0, 1.0);
    let muffled = surface_y > camera_y + 1 && !can_see_sky_at_camera;
    if muffled {
        Some(RainSoundSpec {
            event: RAIN_ABOVE_SOUND_EVENT,
            position: [sample_x as f64 + 0.5, surface_y as f64 + 0.5, sample_z as f64 + 0.5],
            volume: RAIN_ABOVE_SOUND_VOLUME * scale,
            pitch: RAIN_ABOVE_SOUND_PITCH,
        })
    } else {
        Some(RainSoundSpec {
            event: RAIN_SOUND_EVENT,
            position: [sample_x as f64 + 0.5, surface_y as f64 + 0.5, sample_z as f64 + 0.5],
            volume: RAIN_SOUND_VOLUME * scale,
            pitch: RAIN_SOUND_PITCH,
        })
    }
}

/// Format all 17 keys and values for `/simpleweather list`.
pub fn format_list(cfg: &WeatherConfig) -> String {
    let pairs: Vec<String> = CONFIG_KEYS
        .iter()
        .map(|k| format!("{k}={}", cfg.get(k).unwrap_or_default()))
        .collect();
    format!("[simple_weather] {}", pairs.join(", "))
}
