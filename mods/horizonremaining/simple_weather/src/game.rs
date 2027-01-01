//! Horizon host glue bridging `rules` with `ClientHost` and `ServerHost`.
use std::collections::{BTreeMap, BTreeSet};

use crate::rules::{
    self, ParticleQuality, PrecipitationKind, RainSoundTimer, WeatherConfig, Xorshift64,
};
use mod_api::*;

/// Shared runtime particle keys issued during `Hooks::register`.
#[derive(Clone, Copy, Debug)]
pub struct ParticleKeys {
    pub rain: ParticleKey,
    pub snow: ParticleKey,
    pub splash: ParticleKey,
}

fn precipitation_at(host: &dyn ClientHost, level: LevelRef, pos: [i32; 3]) -> PrecipitationKind {
    let Some(biome) = level.biome_at(host, pos) else { return PrecipitationKind::None; };
    let Some(p) = level.biome_properties(host, &biome) else { return PrecipitationKind::None; };
    if !p.has_precipitation { PrecipitationKind::None } else if p.temperature < 0.15 { PrecipitationKind::Snow } else { PrecipitationKind::Rain }
}

/// Current UTC wall-clock milliseconds since UNIX epoch (used only for April Fools rainbow cycle).
pub fn current_millis(host: &dyn ClientHost) -> u64 { u64::try_from(host.unix_millis()).unwrap_or(0) }

/// Current UTC `(month, day)` derived without external crates (civil-from-days algorithm).
pub fn current_utc_month_day() -> (u32, u32) {
    let secs = 0i64;
    let z = secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (m as u32, d as u32)
}

/// Load `simple_weather-client.toml` through Horizon's checked config file service.
/// Returns `None` if no file exists yet or the service is unavailable.
pub fn load_config(host: &dyn Host) -> Option<WeatherConfig> {
    let path = ConfigPath::new(rules::CONFIG_FILE_NAME).ok()?;
    let bytes = host.config_files().read(&path).ok()?;
    let text = std::str::from_utf8(&bytes).ok()?;
    Some(WeatherConfig::from_toml(text))
}

/// Persist `cfg` to `simple_weather-client.toml` through Horizon's checked config file service.
pub fn save_config(host: &dyn Host, cfg: &WeatherConfig) -> bool {
    let Ok(path) = ConfigPath::new(rules::CONFIG_FILE_NAME) else {
        return false;
    };
    host.config_files()
        .write(&path, cfg.to_toml().as_bytes())
        .is_ok()
}

/// Compute per-tick camera velocity from the previous camera position.
pub fn compute_camera_velocity(prev: &mut Option<[f64; 3]>, current: [f64; 3]) -> [f32; 3] {
    let vel = match *prev {
        Some(p) => {
            let dx = current[0] - p[0];
            let dy = current[1] - p[1];
            let dz = current[2] - p[2];
            // Ignore large teleports (> 8 blocks in a single client tick).
            if dx * dx + dy * dy + dz * dz > 64.0 {
                [0.0, 0.0, 0.0]
            } else {
                [dx as f32, dy as f32, dz as f32]
            }
        }
        None => [0.0, 0.0, 0.0],
    };
    *prev = Some(current);
    vel
}

/// Combine an optional local-player velocity reading with the camera-delta fallback.
pub fn resolve_velocity_from_opt(
    local_vel: Option<[f64; 3]>,
    prev_camera: &mut Option<[f64; 3]>,
    camera: [f64; 3],
) -> [f32; 3] {
    let cam_vel = compute_camera_velocity(prev_camera, camera);
    if let Some(vel) = local_vel {
        if vel.iter().all(|v| v.is_finite()) {
            return [vel[0] as f32, vel[1] as f32, vel[2] as f32];
        }
    }
    cam_vel
}

/// Resolve player movement velocity directly from `local_player().entity().velocity()`,
/// falling back to per-tick camera delta when no local player entity is available (e.g. freecam).
pub fn resolve_player_velocity(
    host: &dyn ClientHost,
    prev_camera: &mut Option<[f64; 3]>,
    camera: [f64; 3],
) -> [f32; 3] {
    let local_vel = host.local_player().and_then(|p| p.entity().velocity(host));
    resolve_velocity_from_opt(local_vel, prev_camera, camera)
}

/// Result summary of a single `spawn_weather_particles` pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpawnCounts {
    pub rain: u32,
    pub snow: u32,
    pub splashes: u32,
    pub sound_played: bool,
}

/// Drive Simple Weather's per-tick rain, snow, splash, and ambient rain audio on the active client level.
#[allow(clippy::too_many_arguments)]
pub fn spawn_weather_particles(
    host: &mut dyn ClientHost,
    cfg: &WeatherConfig,
    keys: ParticleKeys,
    rng: &mut Xorshift64,
    sound_timer: &mut RainSoundTimer,
    dimension: &str,
    camera: [f64; 3],
    rain_level: f32,
    vel: [f32; 3],
    is_fools: bool,
) -> SpawnCounts {
    let mut counts = SpawnCounts::default();
    let runs_normally = host.tick_rate().is_none_or(|r| !r.frozen);
    if !rules::should_run_weather_tick(cfg, host.is_paused(), runs_normally, rain_level) {
        if rain_level <= rules::MIN_RAIN_LEVEL || !cfg.override_weather {
            sound_timer.reset();
        }
        return counts;
    }

    let Some(level) = host.level(dimension) else {
        return counts;
    };
    let (_, thunder_level) = level.weather(host).unwrap_or((rain_level, 0.0));
    let quality = ParticleQuality::from_option(host.graphics_options().particles);
    let iterations = rules::spawn_count_per_tick(cfg, thunder_level, quality);
    if iterations <= 0 {
        return counts;
    }

    let cam_x = camera[0].floor() as i32;
    let cam_y = camera[1].floor() as i32;
    let cam_z = camera[2].floor() as i32;
    let center = rules::spawn_lead_center(cam_x, cam_z, vel[0], vel[2]);

    // Roll all candidate positions purely first, then batch-query deduplicated column surfaces.
    let mut rain_cands: Vec<(i32, i32, i32)> = Vec::new();
    let mut snow_cands: Vec<(i32, i32, i32)> = Vec::new();
    for _ in 0..iterations {
        if let Some(pos) = rules::choose_rain_candidate(rng, center, cam_y, cfg.rain_range) {
            rain_cands.push(pos);
        }
        if let Some(pos) = rules::choose_snow_candidate(rng, center, cam_y, cfg.snow_range) {
            snow_cands.push(pos);
        }
        if let Some(pos) = rules::choose_snow_candidate(rng, center, cam_y, cfg.snow_outer_range) {
            snow_cands.push(pos);
        }
    }

    // Reserve one sample column near the camera for ambient rain sound restoration.
    let sound_col = (
        cam_x + rng.next_int_inclusive(-rules::RAIN_SOUND_RANGE, rules::RAIN_SOUND_RANGE),
        cam_z + rng.next_int_inclusive(-rules::RAIN_SOUND_RANGE, rules::RAIN_SOUND_RANGE),
    );

    let mut unique_cols: BTreeSet<(i32, i32)> = BTreeSet::new();
    unique_cols.insert(sound_col);
    for &(x, _, z) in rain_cands.iter().chain(snow_cands.iter()) {
        if unique_cols.len() >= rules::MAX_COLUMNS_PER_TICK {
            break;
        }
        unique_cols.insert((x, z));
    }
    let cols: Vec<(i32, i32)> = unique_cols.into_iter().collect();

    let surfaces = host
        .client_surface_columns(&cols, Heightmap::MotionBlocking)
        .unwrap_or_default();
    let mut surface_map: BTreeMap<(i32, i32), SurfaceColumn> = BTreeMap::new();
    for (coord, surf) in cols.into_iter().zip(surfaces.into_iter()) {
        if let Some(s) = surf {
            surface_map.insert(coord, s);
        }
    }

    let mut water_color_cache: BTreeMap<String, u32> = BTreeMap::new();
    let now_ms = if is_fools { host.unix_millis().max(0) as u64 } else { 0 };
    let rain_opts = ParticleOptions::simple(keys.rain);
    let snow_opts = ParticleOptions::simple(keys.snow);
    let splash_opts = ParticleOptions::simple(keys.splash);

    // Spawn rain particles and ground splash particles.
    for (x, base_y, z) in rain_cands {
        let Some(surf) = surface_map.get(&(x, z)) else {
            continue;
        };
        let can_base = check_precip(host, level, [x, base_y, z], surf.height, PrecipitationKind::Rain);
        let can_above = if can_base {
            false
        } else {
            check_precip(
                host,
                level,
                [x, base_y + rules::RAIN_SPAWN_Y_OFFSET, z],
                surf.height,
                PrecipitationKind::Rain,
            )
        };
        let Some(spawn_y) = rules::resolve_rain_spawn_y(base_y, can_base, can_above) else {
            continue;
        };

        let biome_id = if cfg.full_biome_lookup {
            level
                .client_biome(host, [x, spawn_y, z])
                .unwrap_or_else(|| surf.biome.clone())
        } else {
            surf.biome.clone()
        };
        let water_color = *water_color_cache
            .entry(biome_id.clone())
            .or_insert_with(|| {
                level
                    .biome_effects(host, &biome_id)
                    .map(|e| e.water)
                    .unwrap_or(0x3F76E4)
            });

        let salt = rng.next_u64() % rules::FOOLS_CYCLE_MS;
        let tint_rgb24 = rules::rain_tint_rgb24(water_color, is_fools, now_ms, salt);
        let seed_f32 = (rng.next_u64() & 0x00FF_FFFF) as f32;
        let at = [
            x as f64 + rng.next_f64(),
            spawn_y as f64 + rng.next_f64(),
            z as f64 + rng.next_f64(),
        ];
        let vel0 = rules::rain_init_velocity(rng, [0.0, 0.0, 0.0], cfg.rain_random);
        let data = [
            rules::pack_rgb24_f32(tint_rgb24),
            surf.height as f32,
            seed_f32,
            0.0,
        ];
        if { let _ = data; host.add_particle(&rain_opts, at, vel0) } {
            counts.rain += 1;

            // Because `ParticleProvider::tick` has no `Host`, emit vanilla rain splash at the
            // column surface only when rain actually spawned above a rain-receiving surface.
            let surface_rains = surf.height <= spawn_y
                && precipitation_at(host, level, [x, surf.height, z])
                    == PrecipitationKind::Rain;
            if surface_rains && rules::should_spawn_collision_splash(rng, cfg.rain_collision_percent)
            {
                let splash_at = [
                    at[0],
                    surf.height as f64 + rules::SPLASH_Y_OFFSET,
                    at[2],
                ];
                if host.add_particle(&splash_opts, splash_at, [0.0, 0.0, 0.0]) {
                    counts.splashes += 1;
                }
            }
        }
    }

    // Spawn snow particles across inner + outer snow layers.
    for (x, y, z) in snow_cands {
        let Some(surf) = surface_map.get(&(x, z)) else {
            continue;
        };
        if !check_precip(host, level, [x, y, z], surf.height, PrecipitationKind::Snow) {
            continue;
        }
        let salt = rng.next_u64() % rules::FOOLS_CYCLE_MS;
        let tint_rgb24 = rules::snow_tint_rgb24(is_fools, now_ms, salt);
        let seed_f32 = (rng.next_u64() & 0x00FF_FFFF) as f32;
        let at = [
            x as f64 + rng.next_f64(),
            y as f64 + rng.next_f64(),
            z as f64 + rng.next_f64(),
        ];
        let vel0 = rules::snow_init_velocity(rng, [0.0, 0.0, 0.0]);
        let data = [
            rules::pack_rgb24_f32(tint_rgb24),
            surf.height as f32,
            seed_f32,
            0.0,
        ];
        if { let _ = data; host.add_particle(&snow_opts, at, vel0) } {
            counts.snow += 1;
        }
    }

    // Restore vanilla ambient rain audio (suppressed when `tick_weather_effects` cancels).
    if let Some(surf) = surface_map.get(&sound_col) {
        let is_rain_surface = precipitation_at(host, level, [sound_col.0, surf.height, sound_col.1])
            == PrecipitationKind::Rain;
        if is_rain_surface && sound_timer.should_play(rain_level, rng) {
            let can_sky_cam = level.can_see_sky(host, [cam_x, cam_y, cam_z]).unwrap_or(true);
            if let Some(spec) = rules::select_rain_sound(
                cam_y,
                sound_col.0,
                surf.height,
                sound_col.1,
                rain_level,
                can_sky_cam,
            ) {
                let play = SoundPlay::at(spec.event, SoundSource::Weather, spec.position)
                    .with_volume(spec.volume)
                    .with_pitch(spec.pitch);
                if host.play_local_sound(&play, 0).is_some() {
                    counts.sound_played = true;
                }
            }
        }
    }

    counts
}

fn check_precip(
    host: &dyn ClientHost,
    level: LevelRef,
    pos: [i32; 3],
    surface_height: i32,
    expected: PrecipitationKind,
) -> bool {
    if surface_height > pos[1] {
        return false;
    }
    let can_sky = level.can_see_sky(host, pos).unwrap_or(false);
    if !can_sky {
        return false;
    }
    let precip = precipitation_at(host, level, pos);
    if precip != expected {
        return false;
    }
    // Check actual empty-context block collision shape (`isCollisionShapeFullBlock`) only for
    // candidates that already passed heightmap, sky, and biome precipitation filters.
    let aabb = [
        pos[0] as f64,
        pos[1] as f64,
        pos[2] as f64,
        pos[0] as f64 + 1.0,
        pos[1] as f64 + 1.0,
        pos[2] as f64 + 1.0,
    ];
    let is_full_block = level
        .collision_boxes(host, aabb)
        .is_some_and(|boxes| rules::is_full_unit_collision_box(pos, &boxes));
    rules::can_precipitate_at(pos[1], surface_height, can_sky, is_full_block, precip, expected)
}
