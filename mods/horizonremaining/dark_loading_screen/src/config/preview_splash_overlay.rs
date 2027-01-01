// Dark Loading Screen for Horizon: a port of A5b84's Dark Loading Screen (LGPL-3.0-or-later).
// Translated from `config/PreviewSplashOverlay.java` and `config/FakeReloadInstance.java`
// (v1.6.20).
//
// The Java mod shows a `LoadingOverlay` driven by a `FakeReloadInstance` that completes after
// `durationMs`. `fade.rs` keeps that clock; `mixin/preview_overlay.rs` draws Horizon's reload
// overlay with it over the screen.

/// `new PreviewSplashOverlay(durationMs, ..)` set as the overlay; `fade.rs` runs it.
pub fn show(duration_ms: u64) {
    crate::fade::show_preview(duration_ms);
}
