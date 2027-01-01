// Dark Loading Screen for Horizon: a port of A5b84's Dark Loading Screen (LGPL-3.0-or-later).
// Translated from `io/github/a5b84/darkloadingscreen/config/Config.java` (v1.6.20).

/// `LoadingOverlay.FADE_IN_TIME`: Horizon's overlay fades in over the same 500 ms.
pub const FADE_IN_TIME: f32 = 500.0;
/// `LoadingOverlay.FADE_OUT_TIME`: Horizon's overlay fades out over the same 1000 ms.
pub const FADE_OUT_TIME: f32 = 1000.0;

/// Factor to convert time from the config (in seconds) to the actual number of milliseconds to
/// use.
// (Dividing by 2 because the game waits twice as long)
const FADE_DURATION_FACTOR: f32 = FADE_OUT_TIME / 2.0;

pub const MAX_FADE_DURATION: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    // Colors
    pub background_color: i32,
    pub bar_color: i32,
    pub bar_background_color: i32,
    pub bar_border_color: i32,
    pub logo_color: i32,

    // RGB channels of some colors
    pub background_red: f32,
    pub background_green: f32,
    pub background_blue: f32,
    pub logo_red: f32,
    pub logo_green: f32,
    pub logo_blue: f32,

    // Fade durations
    pub fade_in_duration: f32,
    pub fade_out_duration: f32,
    pub fade_in_millis: f32,
    pub fade_out_millis: f32,
}

/// `ARGB.redFloat` and its siblings.
fn red_float(color: i32) -> f32 {
    ((color >> 16) & 0xff) as f32 / 255.0
}
fn green_float(color: i32) -> f32 {
    ((color >> 8) & 0xff) as f32 / 255.0
}
fn blue_float(color: i32) -> f32 {
    (color & 0xff) as f32 / 255.0
}

impl Config {
    pub fn default_config() -> Config {
        Config::new(
            0x14181c,
            0xe22837,
            0x14181c,
            0x303336,
            0xffffff,
            FADE_IN_TIME / FADE_DURATION_FACTOR,
            FADE_OUT_TIME / FADE_DURATION_FACTOR,
        )
    }

    /// `fade_in_duration`: fade in time in seconds; `fade_out_duration`: fade out time in seconds.
    pub fn new(
        background_color: i32,
        bar_color: i32,
        bar_background_color: i32,
        bar_border_color: i32,
        logo_color: i32,
        fade_in_duration: f32,
        fade_out_duration: f32,
    ) -> Config {
        Config {
            background_color,
            bar_color,
            bar_background_color,
            bar_border_color,
            logo_color,
            // `Math.min(fadeInDuration, MAX_FADE_DURATION)`
            fade_in_duration: java_min(fade_in_duration, MAX_FADE_DURATION),
            fade_out_duration: java_min(fade_out_duration, MAX_FADE_DURATION),

            background_red: red_float(background_color),
            background_green: green_float(background_color),
            background_blue: blue_float(background_color),
            logo_red: red_float(logo_color),
            logo_green: green_float(logo_color),
            logo_blue: blue_float(logo_color),

            // The Java constructor uses the unclamped parameters here.
            fade_in_millis: fade_in_duration * FADE_DURATION_FACTOR,
            fade_out_millis: fade_out_duration * FADE_DURATION_FACTOR,
        }
    }
}

/// `Math.min(float, float)`: NaN when either is NaN.
fn java_min(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() { f32::NAN } else { a.min(b) }
}
