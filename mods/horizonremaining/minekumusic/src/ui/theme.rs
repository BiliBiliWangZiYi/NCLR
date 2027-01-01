//! Port of upstream `Theme.kt` palette and `Accent.kt` cover accent colour extraction.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorF {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl ColorF {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self { Self { r, g, b, a } }

    pub const fn hex(rgb: u32) -> Self {
        Self {
            r: ((rgb >> 16) & 0xFF) as f32 / 255.0,
            g: ((rgb >> 8) & 0xFF) as f32 / 255.0,
            b: (rgb & 0xFF) as f32 / 255.0,
            a: 1.0,
        }
    }

    pub fn with_alpha(self, a: f32) -> Self { Self { a: a.clamp(0.0, 1.0), ..self } }

    pub fn scale_alpha(self, m: f32) -> Self {
        Self { a: (self.a * m).clamp(0.0, 1.0), ..self }
    }

    pub fn to_argb(self, alpha_mul: f32) -> u32 {
        let a = (self.a * alpha_mul).clamp(0.0, 1.0);
        let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
        ((a * 255.0).round() as u32) << 24 | ch(self.r) << 16 | ch(self.g) << 8 | ch(self.b)
    }

    pub fn mix(self, other: Self, t: f32) -> Self {
        let k = t.clamp(0.0, 1.0);
        Self {
            r: self.r + (other.r - self.r) * k,
            g: self.g + (other.g - self.g) * k,
            b: self.b + (other.b - self.b) * k,
            a: self.a + (other.a - self.a) * k,
        }
    }
}

pub const TEXT_PRIMARY: ColorF = ColorF::new(1.0, 1.0, 1.0, 0.96);
pub const TEXT_SECONDARY: ColorF = ColorF::new(0.92, 0.92, 0.96, 0.62);
pub const TEXT_TERTIARY: ColorF = ColorF::new(0.92, 0.92, 0.96, 0.38);
pub const ACCENT_BLUE: ColorF = ColorF::hex(0x0A84FF);
pub const GREEN: ColorF = ColorF::hex(0x30D158);
pub const RED_DEFAULT: ColorF = ColorF::hex(0xFF375F);
pub const SWITCH_OFF: ColorF = ColorF::new(0.47, 0.47, 0.50, 0.36);
pub const TRACK: ColorF = ColorF::new(0.47, 0.47, 0.50, 0.30);
pub const CARD: ColorF = ColorF::new(1.0, 1.0, 1.0, 0.055);
pub const CARD_HOVER: ColorF = ColorF::new(1.0, 1.0, 1.0, 0.085);
pub const SEPARATOR: ColorF = ColorF::new(1.0, 1.0, 1.0, 0.07);
pub const ICON_DISABLED: ColorF = ColorF::new(0.38, 0.38, 0.42, 1.0);
pub const PANEL_WINDOW: ColorF = ColorF::new(0.085, 0.085, 0.10, 1.0);
pub const PANEL_RAISED: ColorF = ColorF::new(0.135, 0.135, 0.155, 1.0);
pub const PANEL_BORDER: ColorF = ColorF::new(1.0, 1.0, 1.0, 0.08);
pub const PANEL_SELECTION: ColorF = ColorF::new(1.0, 1.0, 1.0, 0.10);
pub const PANEL_SELECTION_BORDER: ColorF = ColorF::new(1.0, 1.0, 1.0, 0.12);
pub const WINDOW_RADIUS: f32 = 14.0;

fn rgb_to_hsb(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d <= 1e-6 {
        0.0
    } else if (max - r).abs() < 1e-6 {
        (((g - b) / d + 6.0) / 6.0).rem_euclid(1.0)
    } else if (max - g).abs() < 1e-6 {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    let s = if max <= 1e-6 { 0.0 } else { d / max };
    (h, s, max)
}

fn hsb_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let h = (h - h.floor()).max(0.0) * 6.0;
    let i = h.floor() as i32 % 6;
    let f = h - h.floor();
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    match i {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    }
}

/// Exact port of `Accent.pick`: 24 hue buckets weighted by `s^2 * v`, neighbour smoothing,
/// second colour at least 4 bins (60 degrees) away, saturation 0.52..=0.82, value 0.92..=1.0,
/// then luma bounded to [0.30, 0.60]. Returns `None` for near-monochrome covers.
pub fn pick_accent(rgba: &[u8], width: usize, height: usize) -> Option<(ColorF, ColorF)> {
    if width == 0 || height == 0 || rgba.len() < width * height * 4 {
        return None;
    }
    let bins = 24usize;
    let mut wt = [0.0f64; 24];
    let (mut rs, mut gs, mut bs) = ([0.0f64; 24], [0.0f64; 24], [0.0f64; 24]);
    let step = (width / 48).max(1);
    let mut total = 0.0f64;
    let mut count = 0.0f64;
    let mut y = 0usize;
    while y < height {
        let mut x = 0usize;
        while x < width {
            let i = (y * width + x) * 4;
            let r = rgba[i] as f32 / 255.0;
            let g = rgba[i + 1] as f32 / 255.0;
            let b = rgba[i + 2] as f32 / 255.0;
            count += 1.0;
            let (h, s, v) = rgb_to_hsb(r, g, b);
            if s > 0.18 && v > 0.18 {
                let w = (s * s * v) as f64;
                let k = ((h * bins as f32) as usize).min(bins - 1);
                wt[k] += w;
                rs[k] += r as f64 * w;
                gs[k] += g as f64 * w;
                bs[k] += b as f64 * w;
                total += w;
            }
            x += step;
        }
        y += step;
    }
    if count == 0.0 || total / count < 0.012 {
        return None;
    }
    let mut best = 0usize;
    let mut best_score = -1.0f64;
    for k in 0..bins {
        let score = wt[k] + 0.5 * (wt[(k + 1) % bins] + wt[(k + bins - 1) % bins]);
        if score > best_score {
            best_score = score;
            best = k;
        }
    }
    let mut other: Option<usize> = None;
    let mut other_score = best_score * 0.18;
    for k in 0..bins {
        let diff = (k as i32 - best as i32).unsigned_abs() as usize;
        let d = if diff > bins / 2 { bins - diff } else { diff };
        if d < 4 || wt[k] <= 0.0 {
            continue;
        }
        let score = wt[k] + 0.5 * (wt[(k + 1) % bins] + wt[(k + bins - 1) % bins]);
        if score > other_score {
            other_score = score;
            other = Some(k);
        }
    }
    let tuned = |k: usize| -> ColorF {
        let w = wt[k].max(1e-6);
        let (h, s, v) = rgb_to_hsb(
            (rs[k] / w) as f32,
            (gs[k] / w) as f32,
            (bs[k] / w) as f32,
        );
        let (mut r, mut g, mut b) = hsb_to_rgb(h, s.clamp(0.52, 0.82), v.clamp(0.92, 1.0));
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        if luma > 0.60 {
            let k2 = 0.60 / luma;
            r *= k2; g *= k2; b *= k2;
        } else if luma < 0.30 {
            let k2 = (0.30 - luma) / (1.0 - luma);
            r += (1.0 - r) * k2; g += (1.0 - g) * k2; b += (1.0 - b) * k2;
        }
        ColorF::new(r, g, b, 1.0)
    };
    let first = tuned(best);
    Some((first, other.map(tuned).unwrap_or(first)))
}

/// Live `Accent` state: smooth exponential transition (time constant 260ms) toward the cover's colours.
pub struct Accent {
    pub color: ColorF,
    pub second: ColorF,
    target: ColorF,
    target2: ColorF,
    key: String,
    resolved: bool,
    pending_since_ms: u64,
}

impl Default for Accent {
    fn default() -> Self {
        Self {
            color: RED_DEFAULT,
            second: RED_DEFAULT,
            target: RED_DEFAULT,
            target2: RED_DEFAULT,
            key: String::new(),
            resolved: true,
            pending_since_ms: 0,
        }
    }
}

impl Accent {
    pub fn tick(&mut self, dt_ms: f32, track_key: Option<&str>, cover_colors: Option<(ColorF, ColorF)>, now_ms: u64) {
        let k = track_key.unwrap_or("");
        if k != self.key {
            self.key = k.to_owned();
            self.resolved = track_key.is_none() || cover_colors.is_some();
            self.pending_since_ms = now_ms;
            if let Some((a, b)) = cover_colors {
                self.target = a;
                self.target2 = b;
            } else {
                self.target = RED_DEFAULT;
                self.target2 = RED_DEFAULT;
            }
        } else if !self.resolved {
            if let Some((a, b)) = cover_colors {
                self.target = a;
                self.target2 = b;
                self.resolved = true;
            } else if now_ms.saturating_sub(self.pending_since_ms) > 5000 {
                self.target = RED_DEFAULT;
                self.target2 = RED_DEFAULT;
            }
        }
        let f = 1.0 - (-dt_ms.max(0.0) / 260.0).exp();
        self.color = self.color.mix(self.target, f).with_alpha(1.0);
        self.second = self.second.mix(self.target2, f).with_alpha(1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vivid_red_cover_picks_red_and_gray_returns_none() {
        let mut rgba = Vec::new();
        for i in 0..(32 * 32) {
            let c = if i % 7 == 0 { (240u8, 30u8, 40u8) } else { (200u8, 20u8, 30u8) };
            rgba.extend_from_slice(&[c.0, c.1, c.2, 255]);
        }
        let (c, _) = pick_accent(&rgba, 32, 32).expect("red cover accent");
        assert!(c.r > 0.6 && c.g < 0.4, "got c={:?}", c);
        let gray = vec![128u8; 32 * 32 * 4].into_iter().enumerate().map(|(i, v)| if i % 4 == 3 { 255 } else { v }).collect::<Vec<u8>>();
        assert!(pick_accent(&gray, 32, 32).is_none());
    }
}
