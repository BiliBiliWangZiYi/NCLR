//! screenshot-to-clipboard slice 1 (port of comp500/ScreenshotToClipboard,
//! MIT (c) 2018 comp500; upstream read at commit 8ea7131, mod 1.0.10).
//!
//! Logic-only core: the screenshot handling pipeline (mac gate, RGBA
//! format gate, byte extraction, the RGB clipboard image the AWT path
//! builds), the macOS pasteboard flow, the headless setup decision, and
//! the fabrishot hook shape. The OS clipboard, AWT and objc calls are
//! seams noted in the README.
//!
//! This root carries the mod API wiring on the pinned SDK (Horizon
//! f00125f61f, mixins e59da909, mod api 0.2): the launcher-facing entry.
//! Slice 1 registers nothing and hooks nothing yet - the original has no
//! config surface, and its entry points (the AWTHackMixin headless hack,
//! the screenshot-saved hook that hands the file path to
//! MacOSCompat.doCopyMacOS, and the fabrishot framebuffer hook) need
//! game-side hook surfaces the mod API does not expose yet; they are
//! recorded as the seams above and in the README, and get wired when
//! those surfaces land. Upstream licence: MIT, carried verbatim in
//! LICENSE. Source:
//! https://github.com/Sparticle62ops/horizon-screenshot-to-clipboard

pub mod awt_setup;
pub mod macos_compat;
pub mod screenshot_to_clipboard;

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {}

/// Upstream NativeImage.Format values the format gate checks against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Rgba,
    Rgb,
    Bgra,
    Luminance,
    LuminanceAlpha,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mod_id_matches_upstream() {
        assert_eq!(screenshot_to_clipboard::MOD_ID, "screenshotclipboard");
    }
}
