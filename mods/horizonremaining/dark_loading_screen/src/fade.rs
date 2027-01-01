// Dark Loading Screen for Horizon: a port of A5b84's Dark Loading Screen (LGPL-3.0-or-later).
// The clock behind `modifyFadeInAnim` / `modifyFadeOutAnim` (`LoadingOverlayMixin.java`) and
// `PreviewSplashOverlay.java` (v1.6.20).
//
// Java scales `fadeInAnim` and `fadeOutAnim`. Horizon's `ReloadOverlay` keeps its start and finish
// private, so the mixins hand it a start and a finish moved to where its own fixed 500 ms and
// 1000 ms fades give the scaled value at this moment.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The frame time in ticks at which the loading bar moves by a twentieth of the way:
/// `1 - 0.85^ticks = 0.05`.
pub const ONE_EASE: f32 = 0.3156143;

use crate::config::config::Config;
use crate::mixin::loading_overlay_mixin::{modify_fade_in_anim, modify_fade_out_anim};
use crate::DarkLoadingScreen;

/// A reload's `fadeInStart` and `fadeOutStart` as they really were.
#[derive(Clone, Copy, Default)]
pub struct Clock {
    pub fade_in_start: Option<Instant>,
    pub fade_out_start: Option<Instant>,
}

static RELOAD: Mutex<Clock> = Mutex::new(Clock { fade_in_start: None, fade_out_start: None });

pub fn reload_clock() -> Clock {
    *RELOAD.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn set_reload_clock(clock: Clock) {
    *RELOAD.lock().unwrap_or_else(|e| e.into_inner()) = clock;
}

/// `anim` in units of `unit` before `now`; a fade of 0 seconds is over at once.
fn moved(now: Instant, anim: f32, unit: Duration) -> Instant {
    let anim = if anim.is_finite() { anim.clamp(0.0, 600.0) } else if anim.is_nan() { 0.0 } else { 600.0 };
    now.checked_sub(unit.mul_f32(anim)).unwrap_or(now)
}

/// The start and finish that make vanilla's formulas give the modified values at `now`.
pub fn modified(clock: Clock, now: Instant, config: &Config) -> (Option<Instant>, Option<Instant>) {
    let anim = |from: Instant, unit: f32| now.saturating_duration_since(from).as_millis() as f32 / unit;
    (
        clock.fade_in_start.map(|t| moved(now, modify_fade_in_anim(anim(t, 500.0), config), Duration::from_millis(500))),
        clock.fade_out_start.map(|t| moved(now, modify_fade_out_anim(anim(t, 1000.0), config), Duration::from_secs(1))),
    )
}

/// `isReadyToFadeOut` keeps its real second: the time to ask the moved overlay with.
pub fn ready_time(frame_time: Option<Instant>) -> Option<Instant> {
    let now = frame_time?;
    let clock = reload_clock();
    let (Some(start), (Some(moved), _)) = (clock.fade_in_start, modified(clock, now, &DarkLoadingScreen::config())) else {
        return Some(now);
    };
    Some(moved + now.saturating_duration_since(start))
}

// --- `PreviewSplashOverlay` over a `FakeReloadInstance` ---

struct Preview {
    /// `FakeReloadInstance.start` and `duration`.
    start: Instant,
    duration: Duration,
    clock: Clock,
    progress: f32,
}

static PREVIEW: Mutex<Option<Preview>> = Mutex::new(None);

pub fn show_preview(duration_ms: u64) {
    *PREVIEW.lock().unwrap_or_else(|e| e.into_inner()) = Some(Preview {
        start: Instant::now(),
        duration: Duration::from_millis(duration_ms),
        clock: Clock::default(),
        progress: 0.0,
    });
}

pub fn preview_shown() -> bool {
    PREVIEW.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// One frame of the preview: the overlay's moved start and finish, its eased progress before this
/// frame, and `getActualProgress`.
pub struct PreviewFrame {
    pub now: Instant,
    pub start: Instant,
    pub finish: Option<Instant>,
    pub progress: f32,
    pub actual: f32,
}

pub fn preview_frame() -> Option<PreviewFrame> {
    let mut slot = PREVIEW.lock().unwrap_or_else(|e| e.into_inner());
    let preview = slot.as_mut()?;
    let now = Instant::now();
    let since = now.saturating_duration_since(preview.start);
    let actual = (since.as_secs_f32() / preview.duration.as_secs_f32()).clamp(0.0, 1.0);
    let start = *preview.clock.fade_in_start.get_or_insert(now);
    // `LoadingOverlay.tick`
    if preview.clock.fade_out_start.is_none()
        && since >= preview.duration
        && now.saturating_duration_since(start) >= Duration::from_secs(1)
    {
        preview.clock.fade_out_start = Some(now);
    }
    let config = DarkLoadingScreen::preview_config().unwrap_or_else(DarkLoadingScreen::config);
    let (start, finish) = modified(preview.clock, now, &config);
    let frame = PreviewFrame { now, start: start?, finish, progress: preview.progress, actual };
    preview.progress = (preview.progress * 0.95 + actual * 0.05).clamp(0.0, 1.0);
    // `fadeOutAnim >= 2.0F`: this frame is the last (`onRemoved` puts the config back).
    if finish.is_some_and(|t| now.saturating_duration_since(t) >= Duration::from_secs(2)) {
        *slot = None;
    }
    Some(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fades_follow_the_config() {
        let now = Instant::now();
        let ago = |ms| Some(now - Duration::from_millis(ms));
        let clock = Clock { fade_in_start: ago(1000), fade_out_start: ago(1000) };
        // The defaults change nothing.
        assert_eq!(modified(clock, now, &Config::default_config()), (ago(1000), ago(1000)));
        // Twice as long: half the way; 0 seconds: over.
        let slow = Config::new(0, 0, 0, 0, 0, 2.0, 4.0);
        assert_eq!(modified(clock, now, &slow), (ago(500), ago(500)));
        let none = Config::new(0, 0, 0, 0, 0, 0.0, 0.0);
        let (_, finish) = modified(clock, now, &none);
        assert!(now - finish.unwrap() >= Duration::from_secs(2));
    }
}
