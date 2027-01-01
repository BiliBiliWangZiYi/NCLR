//! `com.redlimerl.detailab.config.ConfigEnumType`.

use crate::java_awt_color::Color;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtectionEffect {
    None,
    Aura,
    Outline,
    Static,
}

impl ProtectionEffect {
    pub const NAMES: [(&'static str, Self); 4] =
        [("NONE", Self::None), ("AURA", Self::Aura), ("OUTLINE", Self::Outline), ("STATIC", Self::Static)];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectSpeed {
    VerySlow,
    Slow,
    Normal,
    Fast,
    VeryFast,
}

impl EffectSpeed {
    pub const NAMES: [(&'static str, Self); 5] = [
        ("VERY_SLOW", Self::VerySlow),
        ("SLOW", Self::Slow),
        ("NORMAL", Self::Normal),
        ("FAST", Self::Fast),
        ("VERY_FAST", Self::VeryFast),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Animation {
    Static,
    Animation,
}

impl Animation {
    pub const NAMES: [(&'static str, Self); 2] = [("STATIC", Self::Static), ("ANIMATION", Self::Animation)];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UniformColor {
    Aqua,
    Purple,
    Yellow,
    Orange,
    White,
    Green,
    Blue,
    Red,
}

impl UniformColor {
    pub const NAMES: [(&'static str, Self); 8] = [
        ("AQUA", Self::Aqua),
        ("PURPLE", Self::Purple),
        ("YELLOW", Self::Yellow),
        ("ORANGE", Self::Orange),
        ("WHITE", Self::White),
        ("GREEN", Self::Green),
        ("BLUE", Self::Blue),
        ("RED", Self::Red),
    ];

    pub fn get_color(self) -> Color {
        match self {
            Self::Aqua => Color::rgba(153, 255, 255, 80),
            Self::Purple => Color::rgba(112, 51, 173, 80),
            Self::Yellow => Color::rgba(255, 255, 0, 80),
            Self::Orange => Color::rgba(210, 56, 0, 80),
            Self::White => Color::rgba(255, 255, 255, 80),
            Self::Green => Color::rgba(0, 255, 0, 80),
            Self::Blue => Color::rgba(0, 0, 255, 80),
            Self::Red => Color::rgba(255, 0, 0, 80),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DurabilityThreshold {
    Half,
    Quarter,
    Low,
    Critical,
}

impl DurabilityThreshold {
    /// `DurabilityThreshold.values()`, in declaration order.
    pub const VALUES: [Self; 4] = [Self::Half, Self::Quarter, Self::Low, Self::Critical];

    pub fn get_percentage(self) -> i32 {
        match self {
            Self::Half => 50,
            Self::Quarter => 25,
            Self::Low => 10,
            Self::Critical => 5,
        }
    }

    pub fn get_color(self) -> Color {
        match self {
            Self::Half => Color::rgb(255, 255, 0),
            Self::Quarter => Color::rgb(255, 165, 0),
            Self::Low => Color::rgb(255, 100, 0),
            Self::Critical => Color::rgb(255, 0, 0),
        }
    }

    pub fn get_color_with_alpha(self, alpha: i32) -> Color {
        let c = self.get_color();
        Color::rgba(c.get_red(), c.get_green(), c.get_blue(), alpha)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudPosition {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl HudPosition {
    pub const NAMES: [(&'static str, Self); 4] = [
        ("TOP_LEFT", Self::TopLeft),
        ("TOP_RIGHT", Self::TopRight),
        ("BOTTOM_LEFT", Self::BottomLeft),
        ("BOTTOM_RIGHT", Self::BottomRight),
    ];
}

/// Gson's enum name lookup.
pub fn from_name<T: Copy>(names: &[(&'static str, T)], name: &str) -> Option<T> {
    names.iter().find(|(n, _)| *n == name).map(|(_, v)| *v)
}

/// Gson's enum name writer.
pub fn to_name<T: Copy + PartialEq>(names: &[(&'static str, T)], value: T) -> &'static str {
    names.iter().find(|(_, v)| *v == value).map(|(n, _)| *n).unwrap_or("")
}
