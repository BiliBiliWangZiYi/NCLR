// SPDX-License-Identifier: MIT
//! Easing curves ported from GUI Tween (`util/Ease.java`, `util/TweenUtil.java`).
//!
//! Formulas are kept bit-for-bit compatible with the Java original, including
//! its quirks (for example the `2.70158` constant in the Back curves).

use std::f32::consts::PI;

/// All 31 easing types of the original mod, in the original declaration order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Ease {
    #[default]
    Linear,
    InQuad,
    OutQuad,
    InOutQuad,
    InCubic,
    OutCubic,
    InOutCubic,
    InQuart,
    OutQuart,
    InOutQuart,
    InQuint,
    OutQuint,
    InOutQuint,
    InSine,
    OutSine,
    InOutSine,
    InExpo,
    OutExpo,
    InOutExpo,
    InCirc,
    OutCirc,
    InOutCirc,
    InBack,
    OutBack,
    InOutBack,
    InElastic,
    OutElastic,
    InOutElastic,
    InBounce,
    OutBounce,
    InOutBounce,
}

impl Ease {
    pub const ALL: [Ease; 31] = [
        Ease::Linear,
        Ease::InQuad,
        Ease::OutQuad,
        Ease::InOutQuad,
        Ease::InCubic,
        Ease::OutCubic,
        Ease::InOutCubic,
        Ease::InQuart,
        Ease::OutQuart,
        Ease::InOutQuart,
        Ease::InQuint,
        Ease::OutQuint,
        Ease::InOutQuint,
        Ease::InSine,
        Ease::OutSine,
        Ease::InOutSine,
        Ease::InExpo,
        Ease::OutExpo,
        Ease::InOutExpo,
        Ease::InCirc,
        Ease::OutCirc,
        Ease::InOutCirc,
        Ease::InBack,
        Ease::OutBack,
        Ease::InOutBack,
        Ease::InElastic,
        Ease::OutElastic,
        Ease::InOutElastic,
        Ease::InBounce,
        Ease::OutBounce,
        Ease::InOutBounce,
    ];

    /// Upstream constant name, e.g. `IN_OUT_SINE`.
    pub fn name(self) -> &'static str {
        const NAMES: [&str; 31] = [
            "LINEAR",
            "IN_QUAD",
            "OUT_QUAD",
            "IN_OUT_QUAD",
            "IN_CUBIC",
            "OUT_CUBIC",
            "IN_OUT_CUBIC",
            "IN_QUART",
            "OUT_QUART",
            "IN_OUT_QUART",
            "IN_QUINT",
            "OUT_QUINT",
            "IN_OUT_QUINT",
            "IN_SINE",
            "OUT_SINE",
            "IN_OUT_SINE",
            "IN_EXPO",
            "OUT_EXPO",
            "IN_OUT_EXPO",
            "IN_CIRC",
            "OUT_CIRC",
            "IN_OUT_CIRC",
            "IN_BACK",
            "OUT_BACK",
            "IN_OUT_BACK",
            "IN_ELASTIC",
            "OUT_ELASTIC",
            "IN_OUT_ELASTIC",
            "IN_BOUNCE",
            "OUT_BOUNCE",
            "IN_OUT_BOUNCE",
        ];
        NAMES[self as usize]
    }

    pub fn from_name(name: &str) -> Option<Ease> {
        Ease::ALL
            .into_iter()
            .find(|e| e.name().eq_ignore_ascii_case(name))
    }

    pub fn from_index(index: usize) -> Option<Ease> {
        Ease::ALL.get(index).copied()
    }

    /// Apply the curve to `t`. Callers normally pass `t` in `0..=1`; the
    /// result may leave that range (Back/Elastic overshoot).
    pub fn apply(self, t: f32) -> f32 {
        use Ease::*;
        let mut t = t;
        match self {
            Linear => t,

            InQuad => t * t,
            OutQuad => t * (2.0 - t),
            InOutQuad => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    -1.0 + (4.0 - 2.0 * t) * t
                }
            }

            InCubic => t * t * t,
            OutCubic => {
                t -= 1.0;
                t * t * t + 1.0
            }
            InOutCubic => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    (t - 1.0) * (2.0 * t - 2.0) * (2.0 * t - 2.0) + 1.0
                }
            }

            InQuart => t * t * t * t,
            OutQuart => {
                t -= 1.0;
                1.0 - t * t * t * t
            }
            InOutQuart => {
                if t < 0.5 {
                    8.0 * t * t * t * t
                } else {
                    1.0 - 8.0 * (t - 1.0) * (t - 1.0) * (t - 1.0) * (t - 1.0)
                }
            }

            InQuint => t * t * t * t * t,
            OutQuint => {
                t -= 1.0;
                1.0 + t * t * t * t * t
            }
            InOutQuint => {
                if t < 0.5 {
                    16.0 * t * t * t * t * t
                } else {
                    1.0 + 16.0 * (t - 1.0) * (t - 1.0) * (t - 1.0) * (t - 1.0) * (t - 1.0)
                }
            }

            // Java evaluates the trigonometric and power terms in f64 and narrows once.
            InSine => (1.0 - ((f64::from(t) * std::f64::consts::PI) / 2.0).cos()) as f32,
            OutSine => ((f64::from(t) * std::f64::consts::PI) / 2.0).sin() as f32,
            InOutSine => (-((std::f64::consts::PI * f64::from(t)).cos() - 1.0) / 2.0) as f32,

            InExpo => {
                if t == 0.0 {
                    0.0
                } else {
                    2f64.powf(10.0 * (f64::from(t) - 1.0)) as f32
                }
            }
            OutExpo => {
                if t == 1.0 {
                    1.0
                } else {
                    (1.0 - 2f64.powf(-10.0 * f64::from(t))) as f32
                }
            }
            InOutExpo => {
                if t == 0.0 {
                    return 0.0;
                }
                if t == 1.0 {
                    return 1.0;
                }
                let t = f64::from(t);
                if t < 0.5 {
                    (2f64.powf(20.0 * t - 10.0) / 2.0) as f32
                } else {
                    ((2.0 - 2f64.powf(-20.0 * t + 10.0)) / 2.0) as f32
                }
            }

            InCirc => (1.0 - f64::from(1.0 - t * t).sqrt()) as f32,
            OutCirc => {
                t -= 1.0;
                f64::from(1.0 - t * t).sqrt() as f32
            }
            InOutCirc => {
                t *= 2.0;
                if t < 1.0 {
                    (-(f64::from(1.0 - t * t).sqrt() - 1.0) / 2.0) as f32
                } else {
                    t -= 2.0;
                    ((f64::from(1.0 - t * t).sqrt() + 1.0) / 2.0) as f32
                }
            }

            // Upstream uses 2.70158 (not 2.70158 = c1 + 1 with c1 = 1.70158 exactly); kept as is.
            InBack => t * t * (2.70158 * t - 1.70158),
            OutBack => {
                t -= 1.0;
                t * t * (2.70158 * t + 1.70158) + 1.0
            }
            InOutBack => {
                t *= 2.0;
                if t < 1.0 {
                    0.5 * t * t * (2.70158 * t - 1.70158)
                } else {
                    t -= 2.0;
                    0.5 * (t * t * (2.70158 * t + 1.70158) + 2.0)
                }
            }

            InElastic => {
                let t = f64::from(t);
                ((13.0 * std::f64::consts::PI / 2.0 * t).sin() * 2f64.powf(10.0 * (t - 1.0))) as f32
            }
            OutElastic => {
                let t = f64::from(t);
                ((-13.0 * std::f64::consts::PI / 2.0 * (t + 1.0)).sin() * 2f64.powf(-10.0 * t)
                    + 1.0) as f32
            }
            InOutElastic => {
                let tf = f64::from(t);
                if t < 0.5 {
                    0.5 * ((13.0 * std::f64::consts::PI * tf).sin() * 2f64.powf(20.0 * tf - 10.0))
                        as f32
                } else {
                    0.5 * ((-13.0 * std::f64::consts::PI * (2.0 * tf - 1.0 + 1.0)).sin()
                        * 2f64.powf(-20.0 * tf + 10.0)
                        + 2.0) as f32
                }
            }

            OutBounce => bounce_out(t),
            InBounce => 1.0 - bounce_out(1.0 - t),
            InOutBounce => {
                if t < 0.5 {
                    0.5 * (1.0 - bounce_out(1.0 - 2.0 * t))
                } else {
                    0.5 * (bounce_out(2.0 * t - 1.0) + 1.0)
                }
            }
        }
    }
}

fn bounce_out(mut t: f32) -> f32 {
    if t < 1.0 / 2.75 {
        7.5625 * t * t
    } else if t < 2.0 / 2.75 {
        t -= 1.5 / 2.75;
        7.5625 * t * t + 0.75
    } else if f64::from(t) < 2.5 / 2.75 {
        t -= 2.25 / 2.75;
        7.5625 * t * t + 0.9375
    } else {
        t -= 2.625 / 2.75;
        7.5625 * t * t + 0.984375
    }
}

/// `TweenUtil.tween(start, end, progress, ease)`: progress is clamped to `0..=1`.
pub fn tween(start: f32, end: f32, progress: f32, ease: Ease) -> f32 {
    let t = progress.clamp(0.0, 1.0);
    start + (end - start) * ease.apply(t)
}

/// `TweenUtil.tween(start, end, elapsed, duration, ease)`: a non-positive duration returns `end`.
pub fn tween_timed(start: f32, end: f32, elapsed: f32, duration: f32, ease: Ease) -> f32 {
    if duration <= 0.0 {
        return end;
    }
    tween(start, end, elapsed / duration, ease)
}

/// Decaying oscillation around 1.0 (`TweenUtil.punch`).
pub fn punch(strength: f32, vibrato: i32, progress: f32) -> f32 {
    if progress >= 1.0 {
        return 1.0;
    }
    let decay = 1.0 - progress;
    let oscillation =
        (f64::from(progress) * f64::from(vibrato) * std::f64::consts::PI * 2.0).sin() as f32;
    1.0 + oscillation * strength * decay
}

pub const DEFAULT_SHAKE_SEED: i64 = 1337;

/// Deterministic noise shake (`TweenUtil.shake`), used by the hotbar/boss effects.
pub fn shake(axis: i32, time: f32, duration: f32, strength: f32) -> f32 {
    shake_with(axis, time, duration, strength, 10.0, DEFAULT_SHAKE_SEED)
}

pub fn shake_with(
    axis: i32,
    time: f32,
    duration: f32,
    strength: f32,
    frequency: f32,
    seed: i64,
) -> f32 {
    if time <= 0.0 || time >= duration {
        return 0.0;
    }
    let ft = time * frequency;
    let frame = ft.floor() as i32;
    let frac = ft - frame as f32;
    let n1 = noise(seed, axis, frame);
    let n2 = noise(seed, axis, frame + 1);
    let n = n1 + (n2 - n1) * frac;
    let decay = 1.0 - time / duration;
    n * strength * decay
}

fn noise(seed: i64, axis: i32, frame: i32) -> f32 {
    // Mirrors the Java `long` arithmetic: `int * long` promotes to i64 with wrapping.
    let mut h = seed;
    h ^= i64::from(axis).wrapping_mul(0x632B_E5AB);
    h ^= i64::from(frame).wrapping_mul(0x9E37_79B9_7F4A_7C15_u64 as i64);
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd_u64 as i64);
    h ^= h >> 33;
    h = h.wrapping_mul(0xc4ce_b9fe_1a85_ec53_u64 as i64);
    h ^= h >> 33;
    ((h & 0xFF_FFFF) as f32 / 0x7F_FFFF as f32) - 1.0
}

#[allow(dead_code)]
const _: f32 = PI;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_31_unique_curves() {
        assert_eq!(Ease::ALL.len(), 31);
        for (i, e) in Ease::ALL.iter().enumerate() {
            assert_eq!(*e as usize, i);
            assert_eq!(Ease::from_name(e.name()), Some(*e));
        }
    }

    #[test]
    fn endpoints_are_exact_for_non_overshoot_curves() {
        for e in Ease::ALL {
            let (a, b) = (e.apply(0.0), e.apply(1.0));
            assert!(a.abs() < 1e-4, "{} at 0 = {a}", e.name());
            assert!((b - 1.0).abs() < 1e-3, "{} at 1 = {b}", e.name());
        }
    }

    #[test]
    fn known_midpoints() {
        assert_eq!(Ease::Linear.apply(0.5), 0.5);
        assert_eq!(Ease::InQuad.apply(0.5), 0.25);
        assert_eq!(Ease::OutQuad.apply(0.5), 0.75);
        assert_eq!(Ease::InOutCubic.apply(0.5), 0.5);
        assert!((Ease::InOutSine.apply(0.5) - 0.5).abs() < 1e-6);
        assert!((Ease::OutBounce.apply(0.5) - 0.765625).abs() < 1e-5);
    }

    #[test]
    fn back_overshoots() {
        assert!(Ease::OutBack.apply(0.7) > 1.0);
        assert!(Ease::InBack.apply(0.2) < 0.0);
    }

    #[test]
    fn tween_clamps_progress_and_handles_zero_duration() {
        assert_eq!(tween(10.0, 20.0, 2.0, Ease::Linear), 20.0);
        assert_eq!(tween(10.0, 20.0, -1.0, Ease::Linear), 10.0);
        assert_eq!(tween_timed(0.0, 5.0, 1.0, 0.0, Ease::OutBack), 5.0);
        assert_eq!(tween_timed(0.0, 4.0, 1.0, 2.0, Ease::Linear), 2.0);
    }

    #[test]
    fn punch_and_shake_bounds() {
        assert_eq!(punch(0.5, 3, 1.0), 1.0);
        assert!((punch(0.5, 3, 0.0) - 1.0).abs() < 1e-6);
        assert_eq!(shake(0, 0.0, 10.0, 4.0), 0.0);
        assert_eq!(shake(0, 10.0, 10.0, 4.0), 0.0);
        let s = shake(1, 3.3, 10.0, 4.0);
        assert!(s.abs() <= 4.0 && s == shake(1, 3.3, 10.0, 4.0));
    }
}
