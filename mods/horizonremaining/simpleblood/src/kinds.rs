//! `BloodKind.java`, `BloodColor.Color`, `BloodMix.java`.

use crate::config;

/// Set in a stain's colour when the blood glows.
pub const GLOW_BIT: i32 = 0x0100_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BloodKind {
    Liquid,
    Debris,
    Ember,
    Powder,
    Bone,
    Metal,
    Wood,
    Spirit,
    Wind,
}

impl BloodKind {
    pub fn parse(name: Option<&str>) -> Self {
        match name.unwrap_or("").trim().to_lowercase().as_str() {
            "debris" => Self::Debris,
            "ember" => Self::Ember,
            "powder" | "snow" => Self::Powder,
            "bone" => Self::Bone,
            "metal" => Self::Metal,
            "wood" => Self::Wood,
            "spirit" => Self::Spirit,
            "wind" => Self::Wind,
            _ => Self::Liquid,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Liquid => "liquid",
            Self::Debris => "debris",
            Self::Ember => "ember",
            Self::Powder => "powder",
            Self::Bone => "bone",
            Self::Metal => "metal",
            Self::Wood => "wood",
            Self::Spirit => "spirit",
            Self::Wind => "wind",
        }
    }
    pub fn paints_surfaces(self) -> bool {
        matches!(self, Self::Liquid | Self::Powder)
    }
    pub fn has_pieces(self) -> bool {
        matches!(self, Self::Ember | Self::Bone | Self::Metal | Self::Wood | Self::Spirit | Self::Wind)
    }
    pub fn is_solid(self) -> bool {
        matches!(self, Self::Debris | Self::Bone | Self::Metal | Self::Wood)
    }
}

/// `BloodColor.Color`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub [f32; 3]);

impl Rgb {
    /// `BloodColor.DEFAULT_RED`
    pub const DEFAULT: Self = Self([0.40, 0.012, 0.012]);

    pub fn hex(hex: i32) -> Self {
        Self([16, 8, 0].map(|shift| (hex >> shift & 0xff) as f32 / 255.0))
    }
    pub fn to_rgb(self) -> i32 {
        self.0.iter().fold(0, |out, c| out << 8 | java_round(c * 255.0).clamp(0, 255))
    }
    /// The channels cut, not rounded, as a drop's stain takes them.
    pub fn cut(self) -> i32 {
        self.0.iter().fold(0, |out, c| out << 8 | (c * 255.0) as i32)
    }
    /// `addColorVariation`, `random` from 0 to 1.
    pub fn varied(self, mut random: impl FnMut() -> f32) -> Self {
        Self(self.0.map(|c| (c * (1.0 + (random() * 2.0 - 1.0) * 0.10)).clamp(0.0, 1.0)))
    }
}

/// `Math.round(float)`
pub fn java_round(value: f32) -> i32 {
    (f64::from(value) + 0.5).floor() as i32
}

/// `BloodMix`
pub mod mix {
    use std::sync::OnceLock;

    use super::{GLOW_BIT, config, java_round};

    const PIGMENT: f32 = 0.55;
    const FLOOR: f32 = 0.004;
    const DRY_SHARE: f32 = 0.3;

    fn linear(channel: i32) -> f32 {
        static TABLE: OnceLock<[f32; 256]> = OnceLock::new();
        TABLE.get_or_init(|| {
            std::array::from_fn(|i| {
                let c = i as f32 / 255.0;
                if c <= 0.04045 { c / 12.92 } else { f64::from((c + 0.055) / 1.055).powf(f64::from(2.4f32)) as f32 }
            })
        })[(channel & 0xff) as usize]
    }

    fn to_srgb(linear: f32) -> i32 {
        let c = linear.clamp(0.0, 1.0);
        let s = if c <= 0.003_130_8 {
            c * 12.92
        } else {
            1.055 * f64::from(c).powf(f64::from(1.0f32 / 2.4)) as f32 - 0.055
        };
        java_round(s * 255.0).clamp(0, 255)
    }

    pub fn join(old: i32, old_units: f32, added: i32, add_units: f32, wet: f32, spot: f32, dither: f32) -> i32 {
        let surfaces = &config::get().surfaces;
        if old == added || add_units <= 0.0 || !surfaces.mixing {
            return added;
        }
        let marbling = surfaces.marbling.clamp(0, 100) as f32 / 100.0;
        let old_share = old_units.max(0.0) * (DRY_SHARE + (1.0 - DRY_SHARE) * wet.clamp(0.0, 1.0));
        let t = add_units / (add_units + old_share) * ((1.0 - marbling) + marbling * 2.0 * spot);
        mix(old, added, t.clamp(0.02, 1.0), dither)
    }

    pub fn mix(a: i32, b: i32, t: f32, dither: f32) -> i32 {
        let mut rgb = 0;
        for shift in [16, 8, 0] {
            let (la, lb) = (linear(a >> shift), linear(b >> shift));
            let light = la + (lb - la) * t;
            let log = |c: f32| f64::from(c + FLOOR).ln();
            let pigment = (f64::from(1.0 - t) * log(la) + f64::from(t) * log(lb)).exp() as f32 - FLOOR;
            rgb |= to_srgb(light + (pigment - light) * PIGMENT) << shift;
        }
        let glowing = if a & GLOW_BIT != 0 { 1.0 - t } else { 0.0 } + if b & GLOW_BIT != 0 { t } else { 0.0 };
        if dither < glowing {
            rgb |= GLOW_BIT;
        }
        rgb
    }

    pub fn spot(x: i32, y: i32, salt: i32) -> f32 {
        let mut h = x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663) ^ salt.wrapping_mul(83_492_791);
        h ^= (h as u32 >> 13) as i32;
        h = h.wrapping_mul(0x5bd1_e995);
        h ^= (h as u32 >> 15) as i32;
        (h & 0xffff) as f32 / 65536.0
    }

    pub fn wetness(now: i32, born: i32, life: i32) -> f32 {
        let age = (now - born) as f32 / life.max(1) as f32;
        (1.0 - (age - 0.3) / 0.4).clamp(0.0, 1.0)
    }
}

/// `GibletColours.parse`
pub fn giblet_parse(setting: Option<&str>) -> Option<i32> {
    let hex = setting?.strip_prefix('#').filter(|h| h.len() == 6)?;
    i32::from_str_radix(hex, 16).ok()
}

/// `GibletColours.forBlood`: red blood means meat.
pub fn giblet_for_blood(blood: i32) -> i32 {
    const FLESH: i32 = 0xD8706A;
    if !is_red(blood) {
        return blood;
    }
    parts(blood).into_iter().zip(parts(FLESH)).fold(0, |out, (a, b)| out << 8 | (a + b) / 2)
}

fn parts(rgb: i32) -> [i32; 3] {
    [16, 8, 0].map(|s| rgb >> s & 0xFF)
}

/// `isRed`
pub fn is_red(rgb: i32) -> bool {
    let [r, g, b] = parts(rgb).map(|v| v as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    max > 0.0 && (max - min) / max >= 0.3 && max == r && 60.0 * (g - b).abs() / (max - min) <= 25.0
}
