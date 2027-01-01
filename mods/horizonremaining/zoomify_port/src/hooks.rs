//! What the mixins in `src/mixins/` ask: the bodies of Zoomify's Java mixins
//! (Zoomify 2.17.2 by isXander, LGPL-3.0-or-later).

use crate::settings::{self, OverlayVisibility, SoundBehaviour, SpyglassBehaviour};
use crate::state::{self, Facts};

/// Before each tick of the camera: what the tick's spyglass rules read.
pub fn set_facts(facts: Facts) {
    state::with(|s| s.facts = facts);
}

/// `CameraMixin.modifyFovWithZoom`.
pub fn fov(fov: f32, partial: f32) -> f32 {
    fov / state::with(|s| s.zoom_divisor(partial))
}

/// `CameraMixin.modifyHudFovWithZoom`.
pub fn hud_fov(fov: f32, partial: f32) -> f32 {
    if settings::get().affect_hand_fov { fov / state::with(|s| s.zoom_divisor(partial)) } else { fov }
}

/// `CameraMixin.modifyBobbingIntensity`.
pub fn bob(bob: f32) -> f32 {
    if !settings::get().relative_view_bobbing {
        return bob;
    }
    let previous = state::with(|s| s.previous_divisor());
    (f64::from(bob) / (1.0 + 0.2 * (previous - 1.0))) as f32
}

/// `AbstractClientPlayerEntityMixin`: the 0.1 of a scoping first-person player becomes 1 unless the zooms combine.
pub fn field_of_view_modifier(modifier: f32) -> f32 {
    if modifier == 0.1 && settings::get().spyglass_behaviour != SpyglassBehaviour::Combine { 1.0 } else { modifier }
}

/// `HudMixin.shouldRenderSpyglassOverlay`, in place of `isScoping`.
pub fn spyglass_overlay(scoping: bool) -> bool {
    state::with(|s| s.render_overlay(scoping, s.facts.holding, s.facts.carrying))
}

/// `SpyglassItemMixin.zoomify$shouldPlaySpyglassSound`.
pub fn spyglass_item_sound() -> bool {
    let s = settings::get();
    !(s.spyglass_sound_behaviour == SoundBehaviour::Never
        || (s.spyglass_sound_behaviour == SoundBehaviour::WithOverlay && s.spyglass_overlay_visibility == OverlayVisibility::Never))
}

/// `secondary.HudMixin.preventHudRender`.
pub fn hud_hidden() -> bool {
    settings::get().secondary_hide_hud_on_zoom && state::with(|s| s.secondary_zooming)
}

/// `MouseMixin.scrollStepCounter`: whether the zoom takes this scroll (`scroll.y + scroll.x`).
pub fn scroll(delta: i32) -> bool {
    let s = settings::get();
    state::with(|state| {
        let takes = s.scroll_zoom && state.zooming && delta != 0;
        if takes {
            state.mouse_zoom(delta);
        }
        takes
    })
}

/// `MouseMixin.smoothCameraIfZoom`.
pub fn smooth_camera(original: bool) -> bool {
    original || state::with(|s| s.secondary_zooming || (s.zooming && settings::get().cinematic_camera > 0))
}

/// `MouseMixin.shouldApplySpyglassSensitivity`.
pub fn spyglass_sensitivity(scoping: bool) -> bool {
    settings::get().spyglass_behaviour == SpyglassBehaviour::Combine && scoping
}

/// `MouseMixin.applyRelativeSensitivity`: `scales` are `sensitivityMod` and the `sens` made from it.
///
/// The game cubes `option * 0.6 + 0.2`, so the option that gives that cube divided by `by` is
/// `(ss / cbrt(by) - 0.2) / 0.6`.
pub fn sensitivity(option: f64) -> f64 {
    let previous = state::with(|s| s.previous_divisor());
    let k = f64::from(settings::get().relative_sensitivity) / 100.0;
    let by = 1.0 + k * (previous - 1.0);
    if by == 1.0 || by <= 0.0 {
        return option;
    }
    let (scale, base) = (f64::from(0.6f32), f64::from(0.2f32));
    ((option * scale + base) / by.cbrt() - base) / scale
}

/// `MouseMixin.modifyCinematicSmoothness`.
pub fn cinematic_smoothness(smoother: f64) -> f64 {
    let amount = settings::get().cinematic_camera;
    if amount > 0 && state::with(|s| s.zooming) { smoother / (f64::from(amount) / 100.0) } else { smoother }
}

/// The clock the mouse smoothing reads, with [`cinematic_smoothness`] applied to every step.
pub fn look_time(now: f64) -> f64 {
    static CLOCK: std::sync::Mutex<Option<(f64, f64)>> = std::sync::Mutex::new(None);
    let mut clock = CLOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (last, shown) = clock.unwrap_or((now, now));
    let shown = shown + cinematic_smoothness(now - last);
    *clock = Some((now, shown));
    shown
}
