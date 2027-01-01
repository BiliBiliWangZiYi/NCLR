//! 1:1 port of upstream SmoothGui config (MIT (c) Ezzenix):
//! `com/ezzenix/smoothgui/config/ModConfig.java`, `ScreenMode.java`,
//! `AnimationDirection.java` and `EasingStyle.java`. Field names, defaults,
//! ranges and the easing formulas are upstream's exactly.

use std::collections::HashSet;

/// `config/EasingStyle.java`: the ten styles with their exact formulas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EasingStyle {
    Flat,
    Sine,
    Quad,
    Cubic,
    Quart,
    Quint,
    Expo,
    Circ,
    Back,
    Elastic,
}

impl EasingStyle {
    /// `apply(x)`: the exact upstream lambda per style.
    pub fn apply(&self, x: f64) -> f64 {
        match self {
            EasingStyle::Flat => x,
            EasingStyle::Sine => 0.5 - (x * std::f64::consts::PI).cos() / 2.0,
            EasingStyle::Quad => x * x,
            EasingStyle::Cubic => x * x * x,
            EasingStyle::Quart => x * x * x * x,
            EasingStyle::Quint => x * x * x * x * x,
            EasingStyle::Expo => {
                if x == 0.0 {
                    0.0
                } else {
                    2f64.powf(10.0 * x - 10.0)
                }
            }
            EasingStyle::Circ => 1.0 - (1.0 - x * x).sqrt(),
            EasingStyle::Back => 2.70158 * x * x * x - 1.70158 * x * x,
            EasingStyle::Elastic => {
                if x == 0.0 {
                    0.0
                } else if x == 1.0 {
                    1.0
                } else {
                    -2f64.powf(10.0 * x - 10.0)
                        * ((x * 10.0 - 10.75) * ((2.0 * std::f64::consts::PI) / 3.0)).sin()
                }
            }
        }
    }

    /// `applyReverse(x)`: `1 - apply(1 - x)`.
    pub fn apply_reverse(&self, x: f64) -> f64 {
        1.0 - self.apply(1.0 - x)
    }

    /// The setting's choice index, in enum-declaration order.
    pub fn index(&self) -> usize {
        match self {
            EasingStyle::Flat => 0,
            EasingStyle::Sine => 1,
            EasingStyle::Quad => 2,
            EasingStyle::Cubic => 3,
            EasingStyle::Quart => 4,
            EasingStyle::Quint => 5,
            EasingStyle::Expo => 6,
            EasingStyle::Circ => 7,
            EasingStyle::Back => 8,
            EasingStyle::Elastic => 9,
        }
    }

    /// `values()[index]`, in enum-declaration order.
    pub fn from_index(index: usize) -> Option<Self> {
        Some(match index {
            0 => EasingStyle::Flat,
            1 => EasingStyle::Sine,
            2 => EasingStyle::Quad,
            3 => EasingStyle::Cubic,
            4 => EasingStyle::Quart,
            5 => EasingStyle::Quint,
            6 => EasingStyle::Expo,
            7 => EasingStyle::Circ,
            8 => EasingStyle::Back,
            9 => EasingStyle::Elastic,
            _ => return None,
        })
    }

    /// The enum constant name, as the config screen shows it.
    pub fn name(&self) -> &'static str {
        match self {
            EasingStyle::Flat => "FLAT",
            EasingStyle::Sine => "SINE",
            EasingStyle::Quad => "QUAD",
            EasingStyle::Cubic => "CUBIC",
            EasingStyle::Quart => "QUART",
            EasingStyle::Quint => "QUINT",
            EasingStyle::Expo => "EXPO",
            EasingStyle::Circ => "CIRC",
            EasingStyle::Back => "BACK",
            EasingStyle::Elastic => "ELASTIC",
        }
    }

    /// `EasingStyle.values()`, in declaration order.
    pub const ALL: [EasingStyle; 10] = [
        EasingStyle::Flat,
        EasingStyle::Sine,
        EasingStyle::Quad,
        EasingStyle::Cubic,
        EasingStyle::Quart,
        EasingStyle::Quint,
        EasingStyle::Expo,
        EasingStyle::Circ,
        EasingStyle::Back,
        EasingStyle::Elastic,
    ];
}

/// `config/AnimationDirection.java`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimationDirection {
    Up,
    Down,
}

impl AnimationDirection {
    pub fn index(&self) -> usize {
        match self {
            AnimationDirection::Up => 0,
            AnimationDirection::Down => 1,
        }
    }

    pub fn from_index(index: usize) -> Option<Self> {
        Some(match index {
            0 => AnimationDirection::Up,
            1 => AnimationDirection::Down,
            _ => return None,
        })
    }
}

/// `config/ScreenMode.java`: ON, OFF, DEFAULT, with `next()` cycling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenMode {
    On,
    Off,
    Default,
}

impl ScreenMode {
    /// `next()`: `values[(ordinal + 1) % values.length]`.
    pub fn next(self) -> Self {
        match self {
            ScreenMode::On => ScreenMode::Off,
            ScreenMode::Off => ScreenMode::Default,
            ScreenMode::Default => ScreenMode::On,
        }
    }
}

/// `config/ModConfig.java`: the fields, defaults and ranges exactly.
#[derive(Clone, Debug)]
pub struct ModConfig {
    pub enable_animation: bool,
    /// `animationTime`, range 10..=1000 ms.
    pub animation_time: i64,
    /// `animationScale`, range 0.5..=3.0.
    pub animation_scale: f64,
    pub animation_style: EasingStyle,
    pub animation_direction: AnimationDirection,
    pub modify_background: bool,
    /// `backgroundOpacity`, range 0.0..=1.0.
    pub background_opacity: f64,
    /// `backgroundFadeTime`, range 0..=800 ms.
    pub background_fade_time: i64,
    pub always_blur_background: bool,
    pub repeat_same_screen: bool,
    pub default_only_inventories: bool,
    pub config_mode: bool,
    pub smooth_hotbar: bool,
    /// `hotbarSpeed`, range 5..=50.
    pub hotbar_speed: i64,
    /// `screensForceEnabled` (upstream keeps it `@Hidden`).
    pub screens_force_enabled: HashSet<String>,
    /// `screensForceDisabled` (upstream keeps it `@Hidden`).
    pub screens_force_disabled: HashSet<String>,
}

impl Default for ModConfig {
    fn default() -> Self {
        ModConfig {
            enable_animation: true,
            animation_time: 220,
            animation_scale: 1.0,
            animation_style: EasingStyle::Back,
            animation_direction: AnimationDirection::Down,
            modify_background: true,
            background_opacity: 0.65,
            background_fade_time: 150,
            always_blur_background: false,
            repeat_same_screen: false,
            default_only_inventories: false,
            config_mode: false,
            smooth_hotbar: true,
            hotbar_speed: 35,
            screens_force_enabled: HashSet::new(),
            screens_force_disabled: HashSet::new(),
        }
    }
}

impl ModConfig {
    /// `ModConfig.getScreenMode(screen)`, on the screen's canonical name.
    pub fn get_screen_mode(&self, screen_name: Option<&str>) -> ScreenMode {
        let Some(screen_name) = screen_name else {
            return ScreenMode::Default;
        };
        if self.screens_force_enabled.contains(screen_name) {
            ScreenMode::On
        } else if self.screens_force_disabled.contains(screen_name) {
            ScreenMode::Off
        } else {
            ScreenMode::Default
        }
    }

    /// `ModConfig.nextScreenMode(screen)`: cycles the screen's mode through
    /// ON, OFF, DEFAULT and saves, exactly as upstream does.
    pub fn next_screen_mode(&mut self, screen_name: Option<&str>) {
        let Some(screen_name) = screen_name else {
            return;
        };
        let screen_name = screen_name.to_string();
        match self.get_screen_mode(Some(&screen_name)).next() {
            ScreenMode::On => {
                self.screens_force_enabled.insert(screen_name.clone());
                self.screens_force_disabled.remove(&screen_name);
            }
            ScreenMode::Off => {
                self.screens_force_disabled.insert(screen_name.clone());
                self.screens_force_enabled.remove(&screen_name);
            }
            ScreenMode::Default => {
                self.screens_force_enabled.remove(&screen_name);
                self.screens_force_disabled.remove(&screen_name);
            }
        }
        // EmConfig.save(MOD_ID): the host persists the settings (the command
        // writes them back through the settings surface).
    }
}
