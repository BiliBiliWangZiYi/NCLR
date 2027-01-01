//! `overlays/IndicatorOverlay`: the hit marker, the blood overlay and the directional indicator.

use std::sync::Mutex;

use mod_api::client::hud_layout::PoseOp;
use mod_api::{CameraType, ClientHost, DrawContext, GuiDraw, Identifier};

use crate::config::{self, Config};

/// The local player, as the directional indicator reads it.
#[derive(Clone, Copy, Default)]
pub struct Viewer {
    pub position: [f64; 3],
    pub yaw: f32,
    /// `Hud.isHidden`
    pub hud_hidden: bool,
}

struct State {
    damage_source: Option<[f64; 3]>,
    show_directional: bool,
    counter: f32,
    show_hitmarker: bool,
    hitmarker_counter: f32,
    was_kill: bool,
    was_crit: bool,
    show_blood: bool,
    blood_alpha: f32,
    viewer: Option<Viewer>,
}

static STATE: Mutex<State> = Mutex::new(State {
    damage_source: None,
    show_directional: false,
    counter: 0.0,
    show_hitmarker: false,
    hitmarker_counter: 0.0,
    was_kill: false,
    was_crit: false,
    show_blood: false,
    blood_alpha: 0.0,
    viewer: None,
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn set_viewer(viewer: Option<Viewer>) {
    state().viewer = viewer;
}

/// `triggerOverlay`
pub fn trigger_overlay(source: [f64; 3]) {
    let mut s = state();
    s.damage_source = Some(source);
    s.show_directional = true;
    s.counter = 0.0;
    s.show_blood = true;
    s.blood_alpha = 1.0;
}

/// `triggerHitmarker`
pub fn trigger_hitmarker(was_kill: bool, was_crit: bool) {
    let mut s = state();
    s.show_hitmarker = true;
    s.hitmarker_counter = 0.0;
    s.was_kill = was_kill;
    s.was_crit = was_crit;
}

const SUBPIXEL: i32 = 8;

fn argb(rgb: u32, alpha: f32) -> u32 {
    ((alpha.clamp(0.0, 1.0) * 255.0).round() as u32) << 24 | rgb
}

fn texture(path: &str, x: i32, y: i32, w: i32, h: i32, color: u32) -> Option<GuiDraw> {
    let id = Identifier::from_parts(crate::MODID, path).ok()?;
    Some(GuiDraw::Texture { id, x, y, w, h, uv: [0.0, 0.0], src: [w, h], tex: [w, h], color })
}

pub fn render(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    // Third person from the front (`isMirrored`).
    if host.camera_type() == CameraType::ThirdPersonFront || state().viewer.is_some_and(|v| v.hud_hidden) {
        return;
    }
    let config: Config = config::get();
    let delta = draw.game_time_delta_ticks();
    let [width, height] = draw.size();
    let (width, height) = (width as i32, height as i32);
    let (x, y) = (width / 2, height / 2);
    let mut out = Vec::new();
    let mut s = state();

    if s.show_hitmarker {
        s.hitmarker_counter += delta;
        if s.hitmarker_counter >= config.duration as f32 {
            s.show_hitmarker = false;
        } else if config.hitmarker {
            let progress = s.hitmarker_counter / config.duration as f32;
            let alpha = 1.0 - progress * progress;
            let (text, fallback) = if s.was_kill {
                (&config.kill_color, 0xFF_0000)
            } else if s.was_crit {
                (&config.crit_color, 0xFF_FF00)
            } else {
                (&config.hit_color, 0xFF_FFFF)
            };
            let color = argb(config::decode(text).unwrap_or(fallback), alpha);
            draw_x(&mut out, x, y, config.size, config.thickness, config.gap as f32, color);
        }
    }

    if s.show_blood && config.blood_overlay {
        let tint = argb(0xFF_FFFF, s.blood_alpha);
        s.blood_alpha -= 0.02 * delta;
        if s.blood_alpha <= 0.0 {
            s.show_blood = false;
            s.blood_alpha = 0.0;
        }
        out.extend(texture("textures/overlays/blood_overlay.png", 0, 0, width, height, tint));
    }

    if s.show_directional && config.directional {
        s.counter += delta;
        if s.counter >= config.indicate_time as f32 {
            s.show_directional = false;
        }
        if let (Some(mut viewer), Some(source)) = (s.viewer, s.damage_source) {
            // `player.getForward()` is this frame's, not the last tick's.
            if let Some(camera) = host.camera() {
                viewer.yaw = camera.yaw;
            }
            let rgb = config::decode(&config.color).unwrap_or(0xCE_0025);
            let mut a = config.alpha.clamp(0, 255) as f32 / 255.0;
            if config.fade_out {
                a = a * (config.indicate_time as f32 - s.counter) / config.indicate_time as f32;
            }
            let angle = final_angle(viewer, source);
            let radians = angle.to_radians() as f32;
            let radians2 = (angle - 90.0).to_radians() as f32;
            let distance = f64::from(config.distance);
            let ix = x as f32 + (distance * f64::from(radians2).cos()) as f32;
            let iy = y as f32 + (distance * f64::from(radians2).sin()) as f32;
            let path = format!("textures/directional_indicators/{}.png", config.texture);
            if let Some(image) = texture(&path, -50, -50, 100, 100, argb(rgb, a)) {
                out.push(GuiDraw::Push(vec![PoseOp::Translate(ix, iy), PoseOp::Rotate(radians)]));
                out.push(image);
                out.push(GuiDraw::Pop);
            }
        }
    } else {
        s.counter = 0.0;
    }
    drop(s);
    if !out.is_empty() {
        draw.gui_paint(&out).unwrap_or_else(|e| eprintln!("[jeremyseqsdamageindicators] overlay refused: {e:?}"));
    }
}

/// `calculateFinalAngle`, in degrees.
fn final_angle(viewer: Viewer, source: [f64; 3]) -> f64 {
    let yaw = f64::from(viewer.yaw).to_radians();
    let player = (-yaw.sin()).atan2(yaw.cos()).to_degrees();
    let dx = source[0] as f32 - viewer.position[0] as f32;
    let dz = source[2] as f32 - viewer.position[2] as f32;
    let enemy = f64::from(dx).atan2(f64::from(dz)).to_degrees();
    -(enemy - player)
}

/// `drawX`
fn draw_x(out: &mut Vec<GuiDraw>, x: i32, y: i32, size: i32, thickness: f32, gap: f32, color: u32) {
    for angle in [45.0f32, -45.0] {
        out.push(GuiDraw::Push(vec![PoseOp::Translate(x as f32, y as f32), PoseOp::Rotate(angle.to_radians())]));
        let half = thickness / 2.0;
        let length = size as f32;
        out.push(GuiDraw::Push(vec![PoseOp::Scale(1.0 / SUBPIXEL as f32, 1.0 / SUBPIXEL as f32)]));
        for (x1, x2) in [(gap, length), (-length, -gap)] {
            let q = |v: f32| (v * SUBPIXEL as f32 + 0.5).floor() as i32;
            out.push(GuiDraw::Fill { x0: q(x1), y0: q(-half), x1: q(x2), y1: q(half), color });
        }
        out.push(GuiDraw::Pop);
        out.push(GuiDraw::Pop);
    }
}
