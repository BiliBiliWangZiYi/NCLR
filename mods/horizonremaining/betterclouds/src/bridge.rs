// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! State shared between the mixin helpers and the pure-Rust cloud core/render modules.
//!
//! The mixin helpers compile inside copies of game crates, so they cannot share items with
//! each other directly. All cross-hook coordination goes through this module.

use std::any::Any;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use crate::core::generator::{ChunkedGenerator, Point};
use crate::core::path::{cloud_ticks_for_generator, cloud_ticks_for_shader};
use crate::core::sampler::cloudiness_from_weather;
use crate::core::settings::{CloudConfig, TimeSource};
use crate::render::cull::{DrawRun, Frustum, build_visible_runs};
use crate::render::uniforms::{
    CloudFragUniforms, CloudVertexUniforms, CompositeUniforms, UniformInputs, build_cloud_uniforms,
};

/// What the frame knows about the sky, weather, settings, and camera, captured by `frame_fog`.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameSnapshot {
    /// The camera is in water, lava, or powder snow: no clouds are drawn.
    pub submerged: bool,
    pub camera: [f64; 3],
    /// The dimension's cloud height (`visual/cloud_height`), before `y_offset`.
    pub cloud_height: f32,
    pub cloud_color: [f32; 4],
    pub fog_color: [f32; 4],
    pub cloud_end: f32,
    pub sun_angle_deg: f32,
    pub moon_phase: u32,
    pub rain_level: f32,
    pub thunder_level: f32,
    pub night_vision: f32,
    pub game_time: i64,
    pub day_time: i64,
    pub partial_tick: f32,
    /// The biome zoom seed (hashed world seed).
    pub world_seed: i64,
    /// Vanilla `cloudRange` option in chunks.
    pub cloud_range: i32,
    /// Horizon's Improved Transparency (OIT) setting.
    pub improved_transparency: bool,
}

/// Everything the cloud draw mixin helpers need to execute the wgpu passes.
pub struct PreparedCloudDraw {
    pub vertex_uniforms: [u8; CloudVertexUniforms::BYTE_SIZE],
    pub frag_uniforms: [u8; CloudFragUniforms::BYTE_SIZE],
    pub composite_uniforms: [u8; CompositeUniforms::BYTE_SIZE],
    pub cloud_size: [u32; 2],
    /// Monotonic generator batch id; compare against the GPU slot's own uploaded id.
    pub generation_id: u64,
    pub runs: Vec<DrawRun>,
    pub total_instances: u32,
    pub total_chunks: usize,
    pub improved_transparency: bool,
    pub cloud_height: f32,
}

struct State {
    config: CloudConfig,
    /// The player's vanilla cloud option, saved while this frame hides it.
    saved_clouds: Option<String>,
    /// Better Clouds took over this frame.
    active: bool,
    /// True once a world frame has been active (used to detect leaving to the title screen).
    in_world: bool,
    /// Set on an unrecoverable render error; causes clean fallback to vanilla clouds until reload.
    render_failed: bool,
    failure_logged: bool,
    drawn_logged: bool,
    /// Incremented whenever the generator is recreated so GPU slots never confuse batches across seeds.
    generator_epoch: u64,
    frame: FrameSnapshot,
    generator: Option<ChunkedGenerator>,
    /// Pending `game.settings.cloud_range` update requested by the config UI.
    pending_cloud_range: Option<i32>,
    /// Whether `options.txt` should be saved on the next frame (after `cloud_range` changed).
    pending_save_options: bool,
    /// Set by the Done button in-world; consumed in `restore_clouds` / `client_tick_pre`.
    close_screen_requested: bool,
    /// True while Better Clouds' config screen is rendered over `Screen::Options` on the Title Screen.
    title_overlay_open: bool,
    /// Set when closing the Title Screen overlay; returns `Screen::Options` cleanly to `Page::Mods`.
    close_title_overlay_requested: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            config: CloudConfig::default(),
            saved_clouds: None,
            active: false,
            in_world: false,
            render_failed: false,
            failure_logged: false,
            drawn_logged: false,
            generator_epoch: 0,
            frame: FrameSnapshot {
                cloud_height: 192.33,
                cloud_color: [1.0; 4],
                cloud_range: 32,
                ..Default::default()
            },
            generator: None,
            pending_cloud_range: None,
            pending_save_options: false,
            close_screen_requested: false,
            title_overlay_open: false,
            close_title_overlay_requested: false,
        }
    }
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));

/// The renderer's GPU objects, kept here because mixin helpers cannot declare statics.
static GPU: Mutex<Option<Box<dyn Any + Send>>> = Mutex::new(None);
/// Monotonic client tick counter incremented in `client_tick_pre` (matches upstream `clientTicks`).
static CLIENT_TICKS: AtomicI64 = AtomicI64::new(0);

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The mod's enable switch.
pub fn is_enabled() -> bool {
    state().config.enabled
}

pub fn set_enabled(enabled: bool) {
    state().config.enabled = enabled;
}

/// Returns `true` when Better Clouds is enabled and has not fallen back after a render error.
pub fn can_take_over() -> bool {
    let s = state();
    s.config.enabled && !s.render_failed
}

/// Returns `true` when Better Clouds is active for dimension `dim_id`.
pub fn can_take_over_dimension(dim_id: &str) -> bool {
    let s = state();
    s.config.enabled
        && !s.render_failed
        && s.config.enabled_dimensions.iter().any(|d| d == dim_id)
}

/// Returns a copy of the active [`CloudConfig`].
pub fn config() -> CloudConfig {
    state().config.clone()
}

/// Updates the active [`CloudConfig`].
pub fn set_config(config: CloudConfig) {
    state().config = config;
}

/// Returns the current vanilla cloud distance (`game.settings.cloud_range`), clamped to `2..=128`.
pub fn current_cloud_range() -> i32 {
    let s = state();
    s.pending_cloud_range
        .unwrap_or(s.frame.cloud_range)
        .clamp(2, 128)
}

/// Seeds the cached `cloud_range` from `game.settings.cloud_range` (used when opening from Title Screen).
pub fn sync_cloud_range_from_game(range: i32) {
    let mut s = state();
    if s.pending_cloud_range.is_none() {
        s.frame.cloud_range = range.clamp(2, 128);
    }
}

/// Requests an immediate update to `game.settings.cloud_range` (clamped to `2..=128`).
pub fn request_cloud_range(range: i32, save_options: bool) {
    let clamped = range.clamp(2, 128);
    let mut s = state();
    s.pending_cloud_range = Some(clamped);
    s.frame.cloud_range = clamped;
    if save_options {
        s.pending_save_options = true;
    }
}

/// Requests saving `options.txt` on the next rendered frame (used on config screen close).
pub fn request_save_options() {
    state().pending_save_options = true;
}

/// Consumes any pending `cloud_range` write and `options.txt` save request.
/// Called by `src/mixins/restore_clouds.rs`.
pub fn take_pending_cloud_range() -> (Option<i32>, bool) {
    let mut s = state();
    (
        s.pending_cloud_range.take(),
        std::mem::take(&mut s.pending_save_options),
    )
}

/// Requests closing Better Clouds' `Screen::Mod` on the next client tick.
pub fn request_close_screen() {
    state().close_screen_requested = true;
}

/// Returns `true` once when a screen close was requested by the Done button.
pub fn take_close_screen_request() -> bool {
    std::mem::take(&mut state().close_screen_requested)
}

/// Opens Better Clouds' config overlay over `Screen::Options` on the Title Screen.
pub fn open_title_overlay() {
    let mut s = state();
    s.title_overlay_open = true;
    s.close_title_overlay_requested = false;
}

/// Returns `true` while the Title Screen config overlay is active.
pub fn is_title_overlay_open() -> bool {
    state().title_overlay_open
}

/// Closes the Title Screen config overlay and asks `restore_clouds` to return `Screen::Options`
/// cleanly back to `Page::Mods`.
pub fn request_close_title_overlay() {
    let mut s = state();
    if s.title_overlay_open {
        s.title_overlay_open = false;
        s.close_title_overlay_requested = true;
    }
}

/// Clears the Title Screen overlay flag without navigating Options (used on `screen_closing`).
pub fn clear_title_overlay() {
    let mut s = state();
    s.title_overlay_open = false;
    s.close_title_overlay_requested = false;
}

/// Returns `true` once when `Screen::Options` should return to `Page::Mods` after closing the overlay.
pub fn take_close_title_overlay_request() -> bool {
    std::mem::take(&mut state().close_title_overlay_requested)
}

/// Advances the monotonic client tick counter (called from `Hooks::client_tick_pre`).
pub fn tick_client() {
    CLIENT_TICKS.fetch_add(1, Ordering::Relaxed);
}

/// Stores this frame's sky, weather, settings, and camera state.
pub fn update_frame(snapshot: FrameSnapshot) {
    state().frame = snapshot;
}

/// Better Clouds takes over this frame: remembers the vanilla cloud option to restore later.
pub fn begin_takeover(original_clouds: String) {
    let mut s = state();
    s.saved_clouds = Some(original_clouds);
    s.active = true;
    s.in_world = true;
}

/// Better Clouds leaves this frame to the vanilla renderer.
pub fn mark_inactive() {
    state().active = false;
}

/// Called when rendering the title screen; frees the worker thread and GPU targets once
/// upon leaving a world.
pub fn on_title_screen() {
    let left_world = {
        let mut s = state();
        s.active = false;
        if s.in_world {
            s.in_world = false;
            if let Some(mut generator) = s.generator.take() {
                generator.close();
            }
            true
        } else {
            false
        }
    };
    if left_world {
        drop_gpu();
    }
}

/// The vanilla cloud option to put back after the frame, once.
pub fn take_saved_clouds() -> Option<String> {
    state().saved_clouds.take()
}

/// The renderer is asked to keep the world's depth when clouds will draw this frame.
pub fn wants_world_depth() -> bool {
    let s = state();
    s.config.enabled && !s.render_failed && s.active
}

/// True once, for an informational startup log message.
pub fn first_draw() -> bool {
    let mut s = state();
    !std::mem::replace(&mut s.drawn_logged, true)
}

/// Runs `f` on the slot holding the renderer's wgpu objects.
pub fn with_gpu<R>(f: impl FnOnce(&mut Option<Box<dyn Any + Send>>) -> R) -> R {
    let mut slot = GPU.lock().unwrap_or_else(PoisonError::into_inner);
    f(&mut slot)
}

/// Drops all GPU objects.
pub fn drop_gpu() {
    with_gpu(|slot| *slot = None);
}

/// Called from `Hooks::client_resources_reloaded`: drops GPU pipelines/textures and clears
/// any previous render-error fallback so a reload can recover cleanly.
pub fn on_resources_reloaded() {
    drop_gpu();
    let mut s = state();
    s.render_failed = false;
    s.failure_logged = false;
}

/// Marks rendering as failed so subsequent frames fall back cleanly to vanilla clouds.
/// Returns `true` only the first time (so the caller logs once).
pub fn mark_render_failed() -> bool {
    drop_gpu();
    let mut s = state();
    s.render_failed = true;
    s.active = false;
    !std::mem::replace(&mut s.failure_logged, true)
}

/// Advances the background [`ChunkedGenerator`], culls chunks against `view_proj`, and
/// assembles the per-frame GPU uniform buffers for both the pre-transparent and post-transparent passes.
pub fn prepare_draw(
    camera: [f64; 3],
    view_proj_cols: [f32; 16],
    jittered_cols: [f32; 16],
    color_size: [u32; 2],
    depth_size: [u32; 2],
    linear_output: bool,
) -> Option<PreparedCloudDraw> {
    let mut s = state();
    if !s.config.enabled || s.render_failed || !s.active || s.frame.submerged {
        return None;
    }

    let frame = s.frame;
    let client_ticks = CLIENT_TICKS.load(Ordering::Relaxed);
    // Sync vanilla cloud range (clamped to MC 26.3's valid [2, 128] chunk slider range).
    s.config.cloud_range_chunks = frame.cloud_range.clamp(2, 128);

    // Split borrows so we never clone `CloudConfig` (presets/strings) on every frame.
    let state_ref = &mut *s;
    let config = &state_ref.config;

    // Recreate the generator on first world frame or whenever the biome zoom seed changes.
    let need_new_gen = state_ref
        .generator
        .as_ref()
        .is_none_or(|g| g.seed() != frame.world_seed);
    if need_new_gen {
        if let Some(mut old) = state_ref.generator.take() {
            old.close();
        }
        state_ref.generator_epoch = state_ref.generator_epoch.wrapping_add(1);
        state_ref.generator = Some(ChunkedGenerator::new(frame.world_seed, config));
    }

    let raw_time = match config.time_source {
        TimeSource::World => frame.day_time,
        TimeSource::Playtime => frame.game_time,
        TimeSource::Renderer => client_ticks,
    };
    let true_cloud_ticks = cloud_ticks_for_generator(raw_time);
    let shader_cloud_ticks = cloud_ticks_for_shader(true_cloud_ticks);
    let cloudiness = cloudiness_from_weather(frame.rain_level, frame.thunder_level);

    let generator_epoch = state_ref.generator_epoch;
    let generator = state_ref.generator.as_mut().unwrap();
    generator.update(
        camera,
        true_cloud_ticks,
        client_ticks,
        frame.partial_tick,
        config,
        cloudiness,
    );

    if generator.can_swap() {
        generator.swap();
    }
    if generator.can_generate() && !generator.generating() {
        generator.generate();
    }

    let points = generator.points();
    if points.is_empty() {
        return None;
    }

    let total_instances = points.len() as u32;
    let total_chunks = generator.chunks().len();
    let generation_id = (generator_epoch << 32) | (generator.generation_id() & 0xFFFF_FFFF);
    let gen_config = generator.swapped_config().unwrap_or(config);
    let render_origin_x = generator.render_origin_x(camera[0]);
    let render_origin_z = generator.render_origin_z(camera[2]);
    let origin_x = generator.origin_x();
    let origin_z = generator.origin_z();

    let cloud_height = frame.cloud_height + config.y_offset;

    let runs = if !config.use_frustum_culling || config.shader_preset.world_curvature_size != 0 {
        vec![DrawRun {
            first_instance: 0,
            instance_count: total_instances,
        }]
    } else {
        let frustum = Frustum::from_view_proj_reverse_z(view_proj_cols);
        build_visible_runs(
            generator.chunks(),
            &frustum,
            cloud_height,
            config.size_xz,
            config.size_y,
            camera,
            origin_x,
            origin_z,
        )
    };

    if runs.is_empty() {
        return None;
    }

    let upscale = config.shader_preset.upscale_resolution_factor.clamp(0.25, 1.0);
    let cloud_w = ((color_size[0] as f32) * upscale).ceil().max(1.0) as u32;
    let cloud_h = ((color_size[1] as f32) * upscale).ceil().max(1.0) as u32;
    let cloud_size = [cloud_w.min(color_size[0].max(1)), cloud_h.min(color_size[1].max(1))];

    let fog_rgb = Some([frame.fog_color[0], frame.fog_color[1], frame.fog_color[2]]);
    let nv = (frame.night_vision > 0.0).then_some(frame.night_vision);

    let (v_uniforms, f_uniforms) = build_cloud_uniforms(
        config,
        gen_config,
        &UniformInputs {
            jittered_view_proj: jittered_cols,
            camera,
            cloud_height,
            render_origin_x,
            render_origin_z,
            shader_cloud_ticks,
            tick_delta: frame.partial_tick,
            day_time_24k: frame.day_time.rem_euclid(24_000),
            sun_angle_deg: frame.sun_angle_deg,
            moon_phase: frame.moon_phase as usize,
            rain_level: frame.rain_level,
            thunder_level: frame.thunder_level,
            fog_color: fog_rgb,
            night_vision_scale: nv,
        },
    );

    let comp_uniforms = CompositeUniforms {
        sizes: [
            color_size[0] as f32,
            color_size[1] as f32,
            depth_size[0] as f32,
            depth_size[1] as f32,
        ],
        cloud_size_flags: [
            cloud_size[0] as f32,
            cloud_size[1] as f32,
            if linear_output { 1.0 } else { 0.0 },
            0.0,
        ],
    };

    Some(PreparedCloudDraw {
        vertex_uniforms: v_uniforms.to_bytes(),
        frag_uniforms: f_uniforms.to_bytes(),
        composite_uniforms: comp_uniforms.to_bytes(),
        cloud_size,
        generation_id,
        runs,
        total_instances,
        total_chunks,
        improved_transparency: frame.improved_transparency,
        cloud_height,
    })
}

/// Returns the currently swapped cloud points as bytes (used when GPU buffers were just
/// recreated due to a color-format change).
pub fn current_points_bytes() -> Option<(Vec<u8>, u32)> {
    let s = state();
    let generator = s.generator.as_ref()?;
    let points = generator.points();
    if points.is_empty() {
        return None;
    }
    Some((encode_points(points), points.len() as u32))
}

fn encode_points(points: &[Point]) -> Vec<u8> {
    let mut out = Vec::with_capacity(points.len() * 12);
    for p in points {
        out.extend_from_slice(&p.x.to_le_bytes());
        out.extend_from_slice(&p.y.to_le_bytes());
        out.extend_from_slice(&p.z.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_client_increments_without_blocking() {
        let before = CLIENT_TICKS.load(Ordering::Relaxed);
        tick_client();
        tick_client();
        assert_eq!(CLIENT_TICKS.load(Ordering::Relaxed), before + 2);
    }
}
