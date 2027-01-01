//! `zoom/Interpolator.kt`, `zoom/ZoomHelper.kt`, `zoom/DefaultZoomHelpers.kt` and `utils/TransitionType.kt`
//! (Zoomify 2.17.2 by isXander, LGPL-3.0-or-later). No Horizon types, so it can be unit-tested.

use std::f64::consts::{LN_2, PI};

use crate::settings::Settings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transition {
    Instant,
    Linear,
    EaseInSine,
    EaseOutSine,
    EaseInOutSine,
    EaseInQuad,
    EaseOutQuad,
    EaseInOutQuad,
    EaseInCubic,
    EaseOutCubic,
    EaseInOutCubic,
    EaseInExp,
    EaseOutExp,
    EaseInOutExp,
}

impl Transition {
    pub const ALL: [Transition; 14] = [
        Transition::Instant,
        Transition::Linear,
        Transition::EaseInSine,
        Transition::EaseOutSine,
        Transition::EaseInOutSine,
        Transition::EaseInQuad,
        Transition::EaseOutQuad,
        Transition::EaseInOutQuad,
        Transition::EaseInCubic,
        Transition::EaseOutCubic,
        Transition::EaseInOutCubic,
        Transition::EaseInExp,
        Transition::EaseOutExp,
        Transition::EaseInOutExp,
    ];

    /// `getSerializedName`; also the lang key after `zoomify.transition.`.
    pub fn name(self) -> &'static str {
        [
            "instant",
            "linear",
            "ease_in_sine",
            "ease_out_sine",
            "ease_in_out_sine",
            "ease_in_quad",
            "ease_out_quad",
            "ease_in_out_quad",
            "ease_in_cubic",
            "ease_out_cubic",
            "ease_in_out_cubic",
            "ease_in_exp",
            "ease_out_exp",
            "ease_in_out_exp",
        ][self as usize]
    }

    pub fn apply(self, t: f64) -> f64 {
        let c_log2_1023 = 1023f64.ln() / LN_2;
        match self {
            Transition::Instant | Transition::Linear => t,
            Transition::EaseInSine => 1.0 - ((t * PI) / 2.0).cos(),
            Transition::EaseOutSine => ((t * PI) / 2.0).sin(),
            Transition::EaseInOutSine => -((PI * t).cos() - 1.0) / 2.0,
            Transition::EaseInQuad => t * t,
            Transition::EaseOutQuad => 1.0 - (1.0 - t) * (1.0 - t),
            Transition::EaseInOutQuad => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powf(2.0) / 2.0
                }
            }
            Transition::EaseInCubic => t.powf(3.0),
            Transition::EaseOutCubic => 1.0 - (1.0 - t).powf(3.0),
            Transition::EaseInOutCubic => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powf(3.0) / 2.0
                }
            }
            // `1/1023` is an integer division in the Java source, so the term is 0.
            Transition::EaseInExp => {
                if t == 0.0 {
                    0.0
                } else if t == 1.0 {
                    1.0
                } else {
                    2f64.powf(10.0 * t - c_log2_1023)
                }
            }
            Transition::EaseOutExp => {
                if t == 0.0 {
                    0.0
                } else if t == 1.0 {
                    1.0
                } else {
                    1.0 - 2f64.powf(10.0 - c_log2_1023 - 10.0 * t)
                }
            }
            Transition::EaseInOutExp => {
                if t == 0.0 {
                    0.0
                } else if t == 1.0 {
                    1.0
                } else if t < 0.5 {
                    2f64.powf(20.0 * t - c_log2_1023)
                } else {
                    1.0 - 2f64.powf(10.0 - c_log2_1023 - 10.0 * t)
                }
            }
        }
    }

    /// `inverse`, for the transitions that have one (`hasInverse`).
    pub fn inverse(self, x: f64) -> Option<f64> {
        Some(match self {
            Transition::EaseInSine => (-(x - 1.0)).acos() * 2.0 / PI,
            Transition::EaseOutSine => x.asin() * 2.0 / PI,
            Transition::EaseInQuad => x.sqrt(),
            Transition::EaseOutQuad => -((-(x - 1.0)).sqrt() - 1.0),
            Transition::EaseInCubic => x.powf(1.0 / 3.0),
            Transition::EaseOutCubic => -((-x + 1.0).powf(1.0 / 3.0)) + 1.0,
            Transition::EaseInExp => {
                if x == 0.0 {
                    0.0
                } else if x == 1.0 {
                    1.0
                } else {
                    (1023.0 * x + 1.0).ln() / (10.0 * LN_2)
                }
            }
            Transition::EaseOutExp => {
                if x == 0.0 {
                    0.0
                } else if x == 1.0 {
                    1.0
                } else {
                    let c_10_ln2 = 10.0 * LN_2;
                    -(((-((1023.0 * x - 1024.0) / 1023.0)).ln() - c_10_ln2 + 1023f64.ln()) / c_10_ln2)
                }
            }
            _ => return None,
        })
    }

    pub fn opposite(self) -> Transition {
        match self {
            Transition::EaseInSine => Transition::EaseOutSine,
            Transition::EaseOutSine => Transition::EaseInSine,
            Transition::EaseInQuad => Transition::EaseOutQuad,
            Transition::EaseOutQuad => Transition::EaseInQuad,
            Transition::EaseInCubic => Transition::EaseOutCubic,
            Transition::EaseOutCubic => Transition::EaseInCubic,
            Transition::EaseInExp => Transition::EaseOutExp,
            Transition::EaseOutExp => Transition::EaseInExp,
            other => other,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Kind {
    /// `RegularZoomHelper`: a transition interpolator and a smooth one.
    Regular,
    /// `SecondaryZoomHelper`: a timed interpolator and the instant one.
    Secondary,
}

/// `TransitionInterpolator`'s state (also the `goingIn` of `LinearInterpolator`).
#[derive(Clone, Debug)]
struct Initial {
    going_in: bool,
    active: Transition,
    inactive: Transition,
    prev_target: f64,
    just_swapped: bool,
}

/// `ZoomHelper` with its two interpolators.
pub struct ZoomHelper {
    kind: Kind,
    settings: Box<dyn Fn() -> Settings + Send>,
    initial: Initial,
    scroll_going_in: bool,
    prev_initial: f64,
    initial_value: f64,
    zooming_last_tick: bool,
    prev_scroll: f64,
    scroll: f64,
    last_scroll_tier: i32,
    resetting: bool,
    reset_multiplier: f64,
}

fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}

impl ZoomHelper {
    pub fn new(kind: Kind, settings: impl Fn() -> Settings + Send + 'static) -> Self {
        let s = settings();
        ZoomHelper {
            kind,
            settings: Box::new(settings),
            // Kotlin resolves these initialisers to the constructor's lambdas, not the property.
            initial: Initial { going_in: true, active: s.zoom_in_transition, inactive: s.zoom_out_transition, prev_target: 0.0, just_swapped: false },
            scroll_going_in: true,
            prev_initial: 0.0,
            initial_value: 0.0,
            zooming_last_tick: false,
            prev_scroll: 0.0,
            scroll: 0.0,
            last_scroll_tier: 0,
            resetting: false,
            reset_multiplier: 0.0,
        }
    }

    fn initial_zoom(&self, s: &Settings) -> i32 {
        match self.kind {
            Kind::Regular => s.initial_zoom,
            Kind::Secondary => s.secondary_zoom_amount,
        }
    }

    fn zoom_per_step(&self, s: &Settings) -> i32 {
        match self.kind {
            Kind::Regular => s.zoom_per_step,
            Kind::Secondary => 100,
        }
    }

    pub fn max_scroll_tiers(&self) -> i32 {
        match self.kind {
            Kind::Regular => (self.settings)().scroll_step_count,
            Kind::Secondary => 0,
        }
    }

    /// Scrolling out stops at normal FOV.
    pub fn min_scroll_tiers(&self) -> i32 {
        let s = (self.settings)();
        let step = f64::from(self.zoom_per_step(&s)) / 100.0;
        if step <= 1.0 {
            return 0;
        }
        let steps = (f64::from(self.initial_zoom(&s)).ln() / step.ln()).ceil() as i32;
        -(steps.clamp(0, self.max_scroll_tiers().max(0)))
    }

    fn times(&self, s: &Settings) -> (f64, f64) {
        match self.kind {
            Kind::Regular => (s.zoom_in_time, s.zoom_out_time),
            Kind::Secondary => (s.secondary_zoom_in_time, s.secondary_zoom_out_time),
        }
    }

    /// `TimedInterpolator.isSmooth`, without the transition interpolator's extra terms.
    fn timed_smooth(&self, s: &Settings) -> bool {
        let (time_in, time_out) = self.times(s);
        (self.initial.going_in && time_in > 0.0) || (!self.initial.going_in && time_out > 0.0)
    }

    fn initial_smooth(&self, s: &Settings) -> bool {
        match self.kind {
            Kind::Regular => !self.initial.just_swapped && self.timed_smooth(s) && self.initial.active != Transition::Instant,
            Kind::Secondary => self.timed_smooth(s),
        }
    }

    /// `LinearInterpolator.tickInterpolation` with `TimedInterpolator.getTimeIncrement`.
    fn timed_tick(&mut self, s: &Settings, target: f64, current: f64, delta: f64) -> f64 {
        let (time_in, time_out) = self.times(s);
        if target > current {
            self.initial.going_in = true;
            (current + delta / time_in).min(target)
        } else if target < current {
            self.initial.going_in = false;
            (current - delta / time_out).max(target)
        } else {
            self.initial.going_in = true;
            target
        }
    }

    fn initial_tick(&mut self, s: &Settings, target: f64, current: f64, delta: f64) -> f64 {
        if matches!(self.kind, Kind::Secondary) {
            return self.timed_tick(s, target, current, delta);
        }
        let mut current = current;
        let swap = if target > current {
            self.initial.active = s.zoom_in_transition;
            self.initial.inactive = s.zoom_out_transition.opposite();
            self.initial.prev_target < target
        } else if target < current {
            self.initial.active = s.zoom_out_transition.opposite();
            self.initial.inactive = s.zoom_in_transition;
            self.initial.prev_target > target
        } else {
            false
        };
        if swap && self.initial.active.inverse(0.0).is_some() {
            self.initial.just_swapped = true;
            current = self.initial.active.inverse(self.initial.inactive.apply(current)).unwrap_or(current);
        }
        self.initial.prev_target = target;
        if self.initial.active == Transition::Instant {
            return target;
        }
        self.timed_tick(s, target, current, delta)
    }

    fn initial_modify(&self, value: f64) -> f64 {
        match self.kind {
            Kind::Regular => self.initial.active.apply(value),
            Kind::Secondary => value,
        }
    }

    fn initial_modify_prev(&mut self, value: f64) -> f64 {
        if matches!(self.kind, Kind::Regular) && self.initial.just_swapped {
            self.initial.just_swapped = false;
            return self.initial.active.inverse(self.initial.inactive.apply(value)).unwrap_or(value);
        }
        value
    }

    /// The scroll interpolator's `smoothness`: `SmoothInterpolator` for the regular zoom.
    fn smoothness(s: &Settings) -> f64 {
        lerp(f64::from(s.scroll_zoom_smoothness) / 100.0, 1.0, 0.1)
    }

    fn scroll_smooth(&self, s: &Settings) -> bool {
        match self.kind {
            Kind::Regular => Self::smoothness(s) != 1.0,
            Kind::Secondary => false,
        }
    }

    fn scroll_tick(&mut self, s: &Settings, target: f64, current: f64, delta: f64) -> f64 {
        if !self.scroll_smooth(s) {
            return target;
        }
        let k = Self::smoothness(s);
        if target > current {
            self.scroll_going_in = true;
            (current + (target - current) * k / 0.05 * delta).min(target)
        } else if target < current {
            self.scroll_going_in = false;
            (current - (current - target) * k / 0.05 * delta).max(target)
        } else {
            self.scroll_going_in = true;
            target
        }
    }

    pub fn tick(&mut self, zooming: bool, scroll_tiers: i32) {
        self.tick_initial(zooming, 0.05);
        self.tick_scroll(scroll_tiers, 0.05);
    }

    fn tick_initial(&mut self, zooming: bool, delta: f64) {
        let s = (self.settings)();
        if zooming && !self.zooming_last_tick {
            self.resetting = false;
        }
        let target = if zooming { 1.0 } else { 0.0 };
        self.prev_initial = self.initial_value;
        self.initial_value = self.initial_tick(&s, target, self.initial_value, delta);
        self.prev_initial = self.initial_modify_prev(self.prev_initial);
        if !self.initial_smooth(&s) {
            self.prev_initial = self.initial_value;
        }
        self.zooming_last_tick = zooming;
    }

    fn tick_scroll(&mut self, scroll_tiers: i32, delta: f64) {
        let s = (self.settings)();
        if scroll_tiers.abs() > self.last_scroll_tier.abs() {
            self.resetting = false;
        }
        // Negative (zoom out) to positive (zoom in), normalised to -1..1 where 0 is the initial zoom.
        let max = self.max_scroll_tiers();
        let target = if max > 0 { f64::from(scroll_tiers) / f64::from(max) } else { 0.0 };
        self.prev_scroll = self.scroll;
        self.scroll = self.scroll_tick(&s, target, self.scroll, delta);
        // The Java code tests the initial interpolator here too.
        if !self.initial_smooth(&s) {
            self.prev_initial = self.initial_value;
        }
        self.last_scroll_tier = scroll_tiers;
    }

    pub fn zoom_divisor(&mut self, tick_delta: f32) -> f64 {
        let s = (self.settings)();
        let delta = f64::from(tick_delta);
        let initial = self.initial_multiplier(&s, delta);
        let base = 1.0 / initial;
        let scroll_t = if self.resetting {
            0.0
        } else if self.scroll_smooth(&s) {
            lerp(delta, self.prev_scroll, self.scroll)
        } else {
            self.scroll
        };
        // Geometric steps: each multiplies the divisor by `zoomPerStep`.
        let step = f64::from(self.zoom_per_step(&s)) / 100.0;
        let current_step = scroll_t * f64::from(self.max_scroll_tiers());
        let divisor = (base * step.powf(current_step)).clamp(1.0, 500.0);
        if self.initial_value == 0.0 && self.scroll == 0.0 {
            self.resetting = false;
        }
        if !self.resetting {
            self.reset_multiplier = 1.0 / divisor;
        }
        divisor
    }

    fn initial_multiplier(&mut self, s: &Settings, delta: f64) -> f64 {
        let t = if self.initial_smooth(s) { self.initial_modify(lerp(delta, self.prev_initial, self.initial_value)) } else { self.initial_value };
        let end = if !self.resetting { 1.0 / f64::from(self.initial_zoom(s)) } else { self.reset_multiplier };
        lerp(t, 1.0, end)
    }

    pub fn reset(&mut self) {
        if !self.resetting && self.scroll != 0.0 {
            self.resetting = true;
            self.scroll = 0.0;
            self.prev_scroll = 0.0;
        }
    }

    pub fn set_to_zero(&mut self, initial: bool, scroll: bool) {
        if initial {
            self.initial_value = 0.0;
            self.prev_initial = 0.0;
            self.zooming_last_tick = false;
        }
        if scroll {
            self.scroll = 0.0;
            self.prev_scroll = 0.0;
            self.last_scroll_tier = 0;
        }
        self.resetting = false;
    }

    pub fn skip_initial(&mut self) {
        self.initial_value = 1.0;
        self.prev_initial = 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings::default()
    }

    #[test]
    fn zooms_to_the_initial_zoom_and_back() {
        let mut h = ZoomHelper::new(Kind::Regular, settings);
        assert_eq!(h.zoom_divisor(1.0), 1.0);
        for _ in 0..25 {
            h.tick(true, 0);
        }
        assert!((h.zoom_divisor(1.0) - 4.0).abs() < 1e-9, "{}", h.zoom_divisor(1.0));
        for _ in 0..15 {
            h.tick(false, 0);
        }
        assert!((h.zoom_divisor(1.0) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn scroll_limits() {
        let h = ZoomHelper::new(Kind::Regular, settings);
        assert_eq!(h.min_scroll_tiers(), -4);
        assert_eq!(h.max_scroll_tiers(), 10);
        assert_eq!(ZoomHelper::new(Kind::Secondary, settings).min_scroll_tiers(), 0);
    }

    #[test]
    fn transitions_invert() {
        for t in Transition::ALL {
            // The exponential ones lose their `1/1023` to integer division in Java, so they do not invert exactly.
            if t.inverse(0.0).is_some() && !matches!(t, Transition::EaseInExp | Transition::EaseOutExp) {
                for x in [0.1, 0.5, 0.9] {
                    assert!((t.inverse(t.apply(x)).unwrap() - x).abs() < 2e-3, "{} {x}", t.name());
                }
            }
        }
    }
}
