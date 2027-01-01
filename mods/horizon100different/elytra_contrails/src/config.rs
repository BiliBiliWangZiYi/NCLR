// SPDX-License-Identifier: MPL-2.0
// A port to Horizon of Elytra Contrails by dbrighthd (https://github.com/dbrighthd/elytratrails).

//! One trail's settings (the original's `ClientConfig` / `PlayerConfig`): what "Your Trails"
//! and "Other's Trails" hold, what a player sends the server and what a preset sets. No game
//! code here, so the encoding and the presets are tested on their own.

use std::collections::BTreeMap;

macro_rules! trail_fields {
    (
        bools { $($b:ident = $bd:expr, $bk:literal, $bl:literal, $bt:literal;)* }
        nums { $($n:ident = $nd:expr, $nk:literal, $nl:literal, $nt:literal, $min:expr, $max:expr, $step:expr;)* }
    ) => {
        /// A trail's settings, field for field the original's `ClientConfig`.
        #[derive(Clone, Debug, PartialEq)]
        pub struct TrailConfig {
            $(pub $b: bool,)*
            $(pub $n: f64,)*
            /// `0xAARRGGBB`.
            pub color: u32,
            /// `0xAARRGGBB`.
            pub color_right: u32,
            /// Index into [`TEXTURES`]; 0 is none.
            pub pride: usize,
            /// Index into [`TEXTURES`]; 0 is the left trail's.
            pub pride_right: usize,
        }

        impl Default for TrailConfig {
            fn default() -> Self {
                Self {
                    $($b: $bd,)*
                    $($n: $nd,)*
                    color: 0xFFFF_FFFF,
                    color_right: 0xFFFF_FFFF,
                    pride: 0,
                    pride_right: 0,
                }
            }
        }

        /// A yes-or-no field: its key in the original's JSON, the setting's label and tooltip.
        pub const BOOL_FIELDS: &[(&str, &str, &str)] = &[$(($bk, $bl, $bt),)*];
        /// A number field: key, label, tooltip, slider minimum, maximum and step.
        pub const NUM_FIELDS: &[(&str, &str, &str, f64, f64, f64)] =
            &[$(($nk, $nl, $nt, $min, $max, $step),)*];

        impl TrailConfig {
            /// The yes-or-no field of the original's JSON key `key`.
            pub fn bool_mut(&mut self, key: &str) -> Option<&mut bool> {
                match key {
                    $($bk => Some(&mut self.$b),)*
                    _ => None,
                }
            }
            /// The number field of the original's JSON key `key`.
            pub fn num_mut(&mut self, key: &str) -> Option<&mut f64> {
                match key {
                    $($nk => Some(&mut self.$n),)*
                    _ => None,
                }
            }
            pub fn bool_of(&self, key: &str) -> Option<bool> {
                match key {
                    $($bk => Some(self.$b),)*
                    _ => None,
                }
            }
            pub fn num_of(&self, key: &str) -> Option<f64> {
                match key {
                    $($nk => Some(self.$n),)*
                    _ => None,
                }
            }
        }
    };
}

trail_fields! {
    bools {
        enable_trail = true, "enableTrail", "Enable Elytra Trail", "Toggle if elytra trails render";
        translucent_trails = true, "translucentTrails", "Translucent Trails", "Lets trails use fading and alpha, but can cause issues with translucency sorting";
        glowing_trails = false, "glowingTrails", "Glowing Trails", "Makes trails glow";
        wireframe_trails = false, "wireframeTrails", "Wireframe Trails", "Makes trails wireframe (Is very thin!)";
        trail_moves_with_elytra_angle = true, "trailMovesWithElytraAngle", "Dynamic Wingtip Position", "Whether the calculated wingtip should change based on the elytra's spread";
        trail_moves_with_angle_of_attack = true, "trailMovesWithAngleOfAttack", "Wingtip AOA Correction", "If on, try to position the wingtip to be accurate based on Angle of Attack. if off, trail will appear from \"Vertical Wingtip Position\" defined below";
        enable_random_width = false, "enableRandomWidth", "Width Variation", "Should trails have a random factor in their width?";
        speed_dependent_trail = true, "speedDependentTrail", "Speed Dependent Trail", "Only shows trails when flying at a certain speed (defined below)";
        use_color_both = true, "useColorBoth", "Use Same Color for Both Sides", "Use the \"Trail Color\" and \"Trail Alpha\" fields for both left and right trails";
        edge_fade = false, "edgeFade", "Fade Trail Edges", "Makes the trail fade in and out on the edges";
        fade_start = false, "fadeStart", "Trail Fade-in at Start", "Should the trail fade in at the start? (REQUIRES TRANSLUCENT TRAILS)";
        end_distance_fade = false, "endDistanceFade", "Trail Fade-out at End", "Should the trail fade out at the end based on how far it is from the end? (REQUIRES TRANSLUCENT TRAILS)";
        life_time_fade = true, "lifeTimeFade", "Trail Lifetime Fadeout", "Should the trail fade away over time? (REQUIRES TRANSLUCENT TRAILS)";
        increase_width_over_time = false, "increaseWidthOverTime", "Width Changes Over Lifetime", "Whether width should be multiplied based on age (define below)";
        speed_based_alpha = false, "speedBasedAlpha", "Speed Dependent Transparency", "Change trail opacity/alpha based on speed";
        speed_based_width = false, "speedBasedWidth", "Speed Dependent Width", "Change trail width based on speed";
        aoa_based_alpha = false, "aoaBasedAlpha", "AOA Dependent Transparency", "Change trail opacity/alpha based on AOA angle";
        aoa_based_width = false, "aoaBasedWidth", "AOA Dependent Width", "Change trail width based on AOA angle";
        always_show_trail_during_twirl = false, "alwaysShowTrailDuringTwirl", "Ignore Speed For Trail When Twirling", "If turned on, trails will always show when twirling (ignores \"speed dependent trail\" settings)";
    }
    nums {
        max_width = 0.05, "maxWidth", "Trail Width", "Max trail width (blocks)", 0.0, 5.0, 0.005;
        trail_lifetime = 2.5, "trailLifetime", "Trail Duration", "How long the trail should stay for (seconds)", 0.0, 30.0, 0.1;
        trail_min_speed = 0.8, "trailMinSpeed", "Minimum Speed for Trail", "Speed at which to start showing trails (blocks per tick I think?)", 0.0, 5.0, 0.05;
        wingtip_vertical_position = 0.5, "wingtipVerticalPosition", "Vertical Wingtip Position", "Vertical Wingtip Position, 0 is bottom of elytra, 1 is top of elytra, 0.5 is middle. (Wingtip AOA Correction must be OFF)", 0.0, 1.0, 0.01;
        wingtip_horizontal_position = 1.0, "wingtipHorizontalPosition", "Horizontal Wingtip Position", "Horizontal Wingtip Position scale, 1 is end of elytra 0 is base, 0.5 is middle.", 0.0, 2.0, 0.01;
        wingtip_depth_position = 1.0, "wingtipDepthPosition", "Depth Wingtip Position", "Wingtip Depth Position scale, 1 is back of elytra 0 is front. (Dynamic Wingtip Position must be OFF)", 0.0, 2.0, 0.01;
        start_ramp_distance = 4.0, "startRampDistance", "Thickness Start Ramp Distance", "How long should it take for trails to reach their max width?", 0.0, 50.0, 0.5;
        end_ramp_distance = 10.0, "endRampDistance", "Thickness End Ramp Distance", "How long should it take for trails to reach width 0 from the end?", 0.0, 50.0, 0.5;
        random_width_variation = 0.5, "randomWidthVariation", "Width Variation Amount", "How much should width change based on randomness?", 0.0, 5.0, 0.05;
        fade_start_distance = 1.0, "fadeStartDistance", "Fade-in Distance", "How long should it take for the trail to fade in? (REQUIRES TRANSLUCENT TRAILS)", 0.0, 50.0, 0.5;
        end_distance_fade_amount = 1.0, "endDistanceFadeAmount", "Fade-out Distance", "At what distance near the end should the trail start to fade out?", 0.0, 50.0, 0.5;
        starting_width_multiplier = 1.0, "startingWidthMultiplier", "Width Start Multiplier", "Width Multiplier the trail should start with", 0.0, 50.0, 0.1;
        ending_width_multiplier = 5.0, "endingWidthMultiplier", "Width End Multiplier", "Width Multiplier the trail should end with", 0.0, 50.0, 0.1;
        distance_till_trail_start = 0.0, "distanceTillTrailStart", "Distance Before Trail Starts", "How big the gap between the wingtip and the trail start should be", 0.0, 50.0, 0.5;
        distance_till_trail_end = 0.0, "distanceTillTrailEnd", "Distance to Subtract from End", "How much shorter to make the trail at the end", 0.0, 50.0, 0.5;
        min_alpha_speed = 0.75, "minAlphaSpeed", "0 Alpha Speed", "Speed at which alpha is set to 0", 0.0, 5.0, 0.05;
        max_alpha_speed = 2.0, "maxAlphaSpeed", "Full Alpha Speed", "Speed at which alpha is set to max", 0.0, 5.0, 0.05;
        min_width_speed = 0.75, "minWidthSpeed", "0 Width Speed", "Speed at which width is set to 0", 0.0, 5.0, 0.05;
        max_width_speed = 2.0, "maxWidthSpeed", "Full Width Speed", "Speed at which width is set to max", 0.0, 5.0, 0.05;
        min_alpha_aoa = 10.0, "minAlphaAOA", "0 Alpha AOA Angle", "AOA Angle (Degrees) at which alpha is set to 0", 0.0, 180.0, 1.0;
        max_alpha_aoa = 90.0, "maxAlphaAOA", "Full Alpha AOA Angle", "AOA Angle (Degrees) at which alpha is set to max", 0.0, 180.0, 1.0;
        min_width_aoa = 10.0, "minWidthAOA", "0 Width AOA Angle", "AOA Angle (Degrees) at which width is set to 0", 0.0, 180.0, 1.0;
        max_width_aoa = 90.0, "maxWidthAOA", "Full Width AOA Angle", "AOA Angle (Degrees) at which width is set to max", 0.0, 180.0, 1.0;
    }
}

/// The trail textures of the original's `textures/trails`, by name; the first is none (the
/// plain `trail.png`, one white pixel).
pub const TEXTURES: &[&str] = &[
    "", "abrosexual", "agender", "aroace", "aromantic", "asexual", "bigender", "bisexual",
    "demiboy", "demigender", "demigirl", "gay", "genderfluid", "genderqueer", "hide", "hide_two",
    "intersex", "lesbian", "neptunic", "nonbinary", "omnisexual", "pansexual", "polysexual",
    "rainbow", "transgender", "unpleasant",
];

pub fn texture_index(name: &str) -> usize {
    let name = name.trim();
    TEXTURES.iter().position(|t| *t == name).unwrap_or(0)
}

/// What one trail of a player is drawn with (the original's `ResolvedTrailSettings` for a wing).
#[derive(Clone, Debug, PartialEq)]
pub struct Side {
    pub color: u32,
    /// Index into [`TEXTURES`], 0 for the plain trail.
    pub texture: usize,
}

impl TrailConfig {
    /// `TrailPackConfigManager.getTrailColor` and `getTexture` for one wing.
    pub fn side(&self, left: bool) -> Side {
        let color = if self.use_color_both || left { self.color } else { self.color_right };
        let texture = if !left && self.pride_right != 0 { self.pride_right } else { self.pride };
        Side { color, texture }
    }

    /// `ClientConfig.getHiddenPlayerConfig`: what others get when "Show Your Trail to Others"
    /// is off.
    pub fn hidden(&self) -> Self {
        Self {
            enable_trail: false,
            trail_moves_with_elytra_angle: false,
            max_width: 0.0,
            trail_lifetime: 0.0,
            glowing_trails: false,
            translucent_trails: false,
            wireframe_trails: false,
            always_show_trail_during_twirl: false,
            ..self.clone()
        }
    }

    /// `ClientPlayerConfigStore.putSafeInitial`: a config received from another player, made
    /// safe with this player's limits.
    pub fn made_safe(mut self, max_width: f64, max_lifetime: f64) -> Self {
        let clamp = |v: f64, hi: f64| if v.is_finite() { v.clamp(0.0, hi.max(0.0)) } else { 0.0 };
        let floor = |v: f64| if v.is_finite() { v.max(0.0) } else { 0.0 };
        self.max_width = clamp(self.max_width, max_width);
        self.trail_lifetime = clamp(self.trail_lifetime, max_lifetime);
        self.trail_min_speed = floor(self.trail_min_speed);
        self.start_ramp_distance = floor(self.start_ramp_distance);
        self.end_ramp_distance = floor(self.end_ramp_distance);
        self.random_width_variation = floor(self.random_width_variation);
        for (key, ..) in NUM_FIELDS {
            if let Some(v) = self.num_mut(key)
                && !v.is_finite()
            {
                *v = 0.0;
            }
        }
        if self.pride >= TEXTURES.len() {
            self.pride = 0;
        }
        if self.pride_right >= TEXTURES.len() {
            self.pride_right = 0;
        }
        self
    }

    /// The text a client sends its server and the server passes on: `key=value` pairs, as the
    /// original sends an NBT tag of the same keys. Unknown keys are skipped and missing ones keep
    /// `fallback`'s value when read, as `fromTag`'s `getOr` does.
    pub fn encode(&self) -> String {
        let mut out = String::new();
        for (key, ..) in BOOL_FIELDS {
            let v = self.bool_of(key).unwrap_or(false);
            out.push_str(&format!("{key}={};", u8::from(v)));
        }
        for (key, ..) in NUM_FIELDS {
            let v = self.num_of(key).unwrap_or(0.0);
            out.push_str(&format!("{key}={v};"));
        }
        out.push_str(&format!("color={};", self.color as i32));
        out.push_str(&format!("colorRight={};", self.color_right as i32));
        out.push_str(&format!("prideTrail={};", TEXTURES[self.pride.min(TEXTURES.len() - 1)]));
        out.push_str(&format!(
            "prideTrailRight={};",
            TEXTURES[self.pride_right.min(TEXTURES.len() - 1)]
        ));
        out
    }

    /// Reads [`Self::encode`]'s text (or a preset's values) over `fallback`.
    pub fn decode(text: &str, fallback: &TrailConfig) -> TrailConfig {
        let mut map = BTreeMap::new();
        for pair in text.split(';').take(256) {
            if let Some((k, v)) = pair.split_once('=') {
                map.insert(k.trim().to_owned(), v.trim().to_owned());
            }
        }
        fallback.with_values(&map)
    }

    /// This config with the values in `map` (the original's JSON keys) laid over it, as a preset
    /// or a received config is.
    pub fn with_values(&self, map: &BTreeMap<String, String>) -> TrailConfig {
        let mut out = self.clone();
        for (key, value) in map {
            if let Some(slot) = out.bool_mut(key) {
                match value.as_str() {
                    "1" | "true" => *slot = true,
                    "0" | "false" => *slot = false,
                    _ => {}
                }
            } else if let Some(slot) = out.num_mut(key) {
                if let Ok(v) = value.parse::<f64>()
                    && v.is_finite()
                {
                    *slot = v;
                }
            } else if key == "color" {
                if let Some(c) = parse_color(value) {
                    out.color = c;
                }
            } else if key == "colorRight" {
                if let Some(c) = parse_color(value) {
                    out.color_right = c;
                }
            } else if key == "prideTrail" {
                out.pride = texture_index(value);
            } else if key == "prideTrailRight" {
                out.pride_right = texture_index(value);
            }
        }
        out
    }
}

/// A colour as the original's configs write it: a signed ARGB int, or `#AARRGGBB` / `#RRGGBB`.
pub fn parse_color(value: &str) -> Option<u32> {
    let value = value.trim();
    if let Some(hex) = value.strip_prefix('#') {
        let raw = u32::from_str_radix(hex, 16).ok()?;
        return Some(if hex.len() <= 6 { 0xFF00_0000 | raw } else { raw });
    }
    value.parse::<i64>().ok().map(|v| v as u32)
}

/// A built-in preset: its name, as the original's file is called, and its values.
pub struct Preset {
    pub name: &'static str,
    pub label: &'static str,
    pub values: &'static [(&'static str, &'static str)],
}

impl Preset {
    pub fn apply(&self, base: &TrailConfig) -> TrailConfig {
        let map = self
            .values
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        base.with_values(&map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_the_originals() {
        let c = TrailConfig::default();
        assert!(c.enable_trail && c.translucent_trails && !c.glowing_trails);
        assert_eq!(c.max_width, 0.05);
        assert_eq!(c.trail_lifetime, 2.5);
        assert_eq!(c.trail_min_speed, 0.8);
        assert_eq!(c.end_ramp_distance, 10.0);
        assert_eq!(c.color, 0xFFFF_FFFF);
        assert_eq!(BOOL_FIELDS.len() + NUM_FIELDS.len() + 4, 46);
    }

    #[test]
    fn encode_decode_round_trip() {
        let mut c = TrailConfig::default();
        c.max_width = 0.3;
        c.glowing_trails = true;
        c.color = 0x80FF_0000;
        c.pride = texture_index("rainbow");
        c.pride_right = texture_index("gay");
        let back = TrailConfig::decode(&c.encode(), &TrailConfig::default());
        assert_eq!(back, c);
    }

    #[test]
    fn missing_keys_keep_the_fallback() {
        let mut fallback = TrailConfig::default();
        fallback.max_width = 1.25;
        let got = TrailConfig::decode("glowingTrails=1;junk=7;maxWidth=nan", &fallback);
        assert!(got.glowing_trails);
        assert_eq!(got.max_width, 1.25);
    }

    #[test]
    fn colours_parse_as_the_presets_write_them() {
        assert_eq!(parse_color("#99FFFFFF"), Some(0x99FF_FFFF));
        assert_eq!(parse_color("-1711276033"), Some(0x99FF_FFFF));
        assert_eq!(parse_color("-1"), Some(0xFFFF_FFFF));
        assert_eq!(parse_color("#29E078"), Some(0xFF29_E078));
    }

    #[test]
    fn safe_limits_clamp_width_and_lifetime() {
        let mut c = TrailConfig::default();
        c.max_width = 50.0;
        c.trail_lifetime = 100.0;
        c.trail_min_speed = -3.0;
        let s = c.made_safe(5.0, 10.0);
        assert_eq!((s.max_width, s.trail_lifetime, s.trail_min_speed), (5.0, 10.0, 0.0));
    }

    #[test]
    fn right_side_falls_back_to_left() {
        let mut c = TrailConfig::default();
        c.use_color_both = false;
        c.color_right = 0xFF00_00FF;
        c.pride = 3;
        assert_eq!(c.side(false), Side { color: 0xFF00_00FF, texture: 3 });
        c.use_color_both = true;
        assert_eq!(c.side(false).color, 0xFFFF_FFFF);
    }

    #[test]
    fn hidden_config_shows_nothing() {
        let h = TrailConfig::default().hidden();
        assert!(!h.enable_trail);
        assert_eq!(h.max_width, 0.0);
    }
}
