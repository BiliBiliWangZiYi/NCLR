// SPDX-License-Identifier: MPL-2.0
// A port to Horizon of Elytra Contrails by dbrighthd (https://github.com/dbrighthd/elytratrails).

//! The mod's page on Options > Mods: the original's config screen as Horizon settings. Labels
//! are translation keys, the English words themselves; `assets/elytra_contrails/lang/ru_ru.json`
//! translates them. "Your Trail" settings have plain keys, "Other's Trails" the same with `o_`.

use crate::config::{BOOL_FIELDS, NUM_FIELDS, TEXTURES, TrailConfig};
use crate::presets::PRESETS;
use crate::trail::Global;
use crate::twirl::{EASES, Ease, TwirlSetup, axis_of_setting};
use mod_api::*;

pub const MOD_ID: &str = "elytra_contrails";

/// The particles the "Particle" setting offers (the original takes any particle by its id).
pub const PARTICLES: &[&str] = &[
    "minecraft:poof",
    "minecraft:cloud",
    "minecraft:white_ash",
    "minecraft:end_rod",
    "minecraft:firework",
    "minecraft:snowflake",
    "minecraft:flame",
    "minecraft:soul_fire_flame",
    "minecraft:electric_spark",
    "minecraft:glow",
    "minecraft:cherry_leaves",
    "minecraft:spore_blossom_air",
    "minecraft:white_smoke",
    "minecraft:wax_on",
];

const PARTICLE_LABELS: &[&str] = &[
    "Poof", "Cloud", "White Ash", "End Rod", "Firework", "Snowflake", "Flame", "Soul Fire Flame",
    "Electric Spark", "Glow", "Cherry Leaves", "Spore Blossom", "White Smoke", "Wax On",
];

const AXES: &[&str] = &["Y", "X", "Z", "Random"];

/// `maxWidth` → `max_width`.
pub fn snake(key: &str) -> String {
    let mut out = String::new();
    for c in key.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

fn texture_label(name: &str) -> String {
    if name.is_empty() {
        return "None".into();
    }
    let mut out = String::new();
    for (i, part) in name.split('_').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let mut chars = part.chars();
        if let Some(c) = chars.next() {
            out.push(c.to_ascii_uppercase());
            out.extend(chars);
        }
    }
    out
}

/// The settings of one trail config, with `prefix` before each key and label.
fn trail_specs(prefix: &str, label: &str) -> Vec<SettingSpec> {
    let d = TrailConfig::default();
    let mut v = Vec::new();
    let presets: Vec<String> = std::iter::once("Choose a preset...".to_owned())
        .chain(PRESETS.iter().map(|p| p.label.to_owned()))
        .collect();
    v.push(
        SettingSpec::choice(format!("{prefix}preset"), format!("{label}Apply Preset"), presets, 0)
            .tooltip("Sets this trail's settings to a preset's. Your own changes after it stay."),
    );
    for (key, l, tip) in BOOL_FIELDS {
        let value = d.bool_of(key).unwrap_or(false);
        v.push(SettingSpec::toggle(format!("{prefix}{}", snake(key)), format!("{label}{l}"), value).tooltip(*tip));
    }
    v.push(
        SettingSpec::color(format!("{prefix}color"), format!("{label}Trail Color"), d.color & 0xFF_FFFF)
            .tooltip("Color of the trail (applies to both trails unless \"Use Same Color for Both Sides\" is off)"),
    );
    v.push(
        SettingSpec::range(format!("{prefix}color_alpha"), format!("{label}Trail Alpha"), 0.0, 255.0, 1.0, 255.0)
            .tooltip("Opacity of the trail color, 0 to 255"),
    );
    v.push(
        SettingSpec::color(format!("{prefix}color_right"), format!("{label}Right Trail Color"), d.color_right & 0xFF_FFFF)
            .tooltip("Color of the right trail (\"Use Same Color for Both Sides\" must be OFF)"),
    );
    v.push(
        SettingSpec::range(format!("{prefix}color_right_alpha"), format!("{label}Right Trail Alpha"), 0.0, 255.0, 1.0, 255.0)
            .tooltip("Opacity of the right trail color, 0 to 255"),
    );
    let textures: Vec<String> = TEXTURES.iter().map(|t| texture_label(t)).collect();
    v.push(
        SettingSpec::choice(format!("{prefix}pride_trail"), format!("{label}Trail Texture"), textures.clone(), 0)
            .tooltip("A flag texture for the trail. Leave at None for a plain trail."),
    );
    let mut right = textures;
    right[0] = "Same as left".into();
    v.push(
        SettingSpec::choice(format!("{prefix}pride_trail_right"), format!("{label}Right Trail Texture"), right, 0)
            .tooltip("A different texture for the right trail."),
    );
    for (key, l, tip, min, max, step) in NUM_FIELDS {
        let value = d.num_of(key).unwrap_or(0.0).clamp(*min, *max);
        v.push(
            SettingSpec::range(format!("{prefix}{}", snake(key)), format!("{label}{l}"), *min, *max, *step, value)
                .tooltip(*tip),
        );
    }
    v
}

fn global_specs() -> Vec<SettingSpec> {
    let g = Global::default();
    let eases: Vec<&str> = EASES.iter().map(|e| e.id()).collect();
    vec![
        SettingSpec::toggle("enable_all_trails", "Enable Trails", g.enable_all_trails)
            .tooltip("Turns every trail on or off. A key can toggle it too."),
        SettingSpec::toggle("enable_twirls", "Enable Twirls", true)
            .tooltip("Twirl in flight with the twirl keys (set them in Options > Controls)."),
        SettingSpec::choice("twirl_one_ease", "Twirl One Ease Type", eases.clone(), Ease::Back.index() as usize)
            .tooltip("How the first twirl speeds up and slows down."),
        SettingSpec::range("twirl_one_time", "Twirl One Time", 0.1, 5.0, 0.01, 0.67)
            .tooltip("How long the first twirl takes, in seconds."),
        SettingSpec::choice("twirl_one_axis", "Twirl One Axis", AXES.to_vec(), 0)
            .tooltip("The axis the first twirl turns about. Y rolls along your flight."),
        SettingSpec::choice("twirl_two_ease", "Twirl Two Ease Type", eases, Ease::Sine.index() as usize)
            .tooltip("How the second twirl speeds up and slows down."),
        SettingSpec::range("twirl_two_time", "Twirl Two Time", 0.1, 5.0, 0.01, 0.67)
            .tooltip("How long the second twirl takes, in seconds."),
        SettingSpec::choice("twirl_two_axis", "Twirl Two Axis", AXES.to_vec(), 0)
            .tooltip("The axis the second twirl turns about. Y rolls along your flight."),
        SettingSpec::toggle("camera_roll_first_person", "Camera Roll in First Person", false)
            .tooltip("The camera rolls with your twirl in first person (Y axis twirls)."),
        SettingSpec::toggle("camera_roll_third_person", "Camera Roll in Third Person", false)
            .tooltip("The camera rolls with your twirl in third person (Y axis twirls)."),
        SettingSpec::range("max_sample_per_second", "Max Samples Per Second", 1.0, 240.0, 1.0, g.max_sample_per_second)
            .tooltip("How many trail points are recorded each second. Fewer is lighter but less smooth."),
        SettingSpec::toggle("always_snap_trail", "Always Snap Trail to Wingtip", g.always_snap_trail)
            .tooltip("The newest piece of trail follows the wingtip every frame, between samples."),
        SettingSpec::toggle("use_splines", "Smooth Trails (Splines)", g.use_splines)
            .tooltip("Curves the trail smoothly between its points."),
        SettingSpec::toggle("fade_first_person_trail", "Fade First Person Trail", g.fade_first_person_trail)
            .tooltip("Hides the newest part of your own trail in first person, so it does not block your view."),
        SettingSpec::range("first_person_fade_time", "First Person Fade Time", 0.0, 2.0, 0.05, g.first_person_fade_time)
            .tooltip("How long (seconds) your trail stays hidden in first person."),
        SettingSpec::toggle("try_near_trail_fade", "Fade Trails Near Camera", g.try_near_trail_fade)
            .tooltip("Trails fade out when they are very close to the camera."),
        SettingSpec::toggle("apply_wind", "Wind", g.apply_wind)
            .tooltip("Trails drift in a gentle wind."),
        SettingSpec::range("wind_time_scale", "Wind Time Scale", 0.0, 10.0, 0.05, g.wind_time_scale)
            .tooltip("How fast the wind changes."),
        SettingSpec::range("wind_scale", "Wind Scale", 0.0, 10.0, 0.05, g.wind_scale)
            .tooltip("How large the wind's gusts are."),
        SettingSpec::range("wind_speed", "Wind Speed", 0.0, 10.0, 0.05, g.wind_speed)
            .tooltip("How strong the wind is."),
        SettingSpec::toggle("sync_with_server", "Show Other Players' Own Trails", true)
            .tooltip("Draw other players' trails as they set them (needs the mod on the server). Off: everyone uses your Other's Trails settings."),
        SettingSpec::toggle("share_trail", "Share Your Trail", true)
            .tooltip("Send your trail settings to the server, so others see your trail as you set it."),
        SettingSpec::toggle("show_trail_to_other_players", "Show Your Trail to Others", true)
            .tooltip("Off: other players see no trail from you."),
        SettingSpec::range("max_online_width", "Max Width of Others' Trails", 0.0, 50.0, 0.1, 5.0)
            .tooltip("Other players' trails are never wider than this."),
        SettingSpec::range("max_online_lifetime", "Max Duration of Others' Trails", 0.0, 60.0, 0.5, 10.0)
            .tooltip("Other players' trails never last longer than this (seconds)."),
        SettingSpec::toggle("use_same_defaults_for_others", "Use Your Trail for Others", false)
            .tooltip("Others whose settings are not known use your trail settings, not Other's Trails."),
        SettingSpec::toggle("enable_particles", "Flight Particles", false)
            .tooltip("Particles appear around you while you fly fast, to show your speed."),
        SettingSpec::choice("particle", "Particle", PARTICLE_LABELS.to_vec(), 0)
            .tooltip("Which particle flight shows."),
        SettingSpec::range("particle_spawns_per_tick", "Particles Per Tick", 0.0, 20.0, 1.0, 3.0)
            .tooltip("How many particles appear each tick."),
        SettingSpec::range("particles_block_radius", "Particle Radius", 0.0, 32.0, 1.0, 10.0)
            .tooltip("How far around you particles appear (blocks)."),
        SettingSpec::range("particles_velocity_ahead", "Particles Ahead", 0.0, 10.0, 0.1, 3.0)
            .tooltip("How many ticks of flight ahead of you the particles are centered."),
        SettingSpec::range("particles_velocity_backwards", "Particles Backwards Speed", 0.0, 10.0, 0.1, 0.0)
            .tooltip("How fast the particles move back past you."),
        SettingSpec::toggle("arrow_trails", "Arrow Trails", false)
            .tooltip("Arrows in flight leave trails (the original's Arrow Trails pack)."),
        SettingSpec::toggle("xp_trails", "Experience Orb Trails", false)
            .tooltip("Experience orbs leave green trails (the original's Exp Trails pack)."),
        SettingSpec::toggle("allay_trails", "Allay Trails", false)
            .tooltip("Allays leave glowing trails (the original's Allay Trails pack)."),
        SettingSpec::toggle("skip_length_check", "Skip Length Check", g.skip_length_check)
            .tooltip("Keep trails even when a piece of them is over 20 blocks long (a teleport)."),
        SettingSpec::toggle("debug_render", "Debug Render", g.debug_render)
            .tooltip("Shows the trail's points as dots."),
        SettingSpec::toggle("hide_trail_during_debug_render", "Hide Trail During Debug Render", g.hide_trail_during_debug_render)
            .tooltip("Only the dots are drawn while Debug Render is on."),
    ]
}

/// Every setting, in the order the page lists them.
pub fn all_specs() -> Vec<SettingSpec> {
    let mut v = global_specs();
    v.extend(trail_specs("", ""));
    v.extend(trail_specs("o_", "Other's "));
    v
}

pub fn register(r: &mut dyn Registrar) {
    for spec in all_specs() {
        let _ = r.register_setting(spec);
    }
}

/// Everything the settings say, read once a client tick.
#[derive(Clone, Debug)]
pub struct Prefs {
    pub global: Global,
    pub mine: TrailConfig,
    pub others: TrailConfig,
    pub enable_twirls: bool,
    pub twirl_one: (u32, u32, f64),
    pub twirl_two: (u32, u32, f64),
    pub camera_roll_first: bool,
    pub camera_roll_third: bool,
    pub sync_with_server: bool,
    pub share_trail: bool,
    pub show_trail_to_others: bool,
    pub max_online_width: f64,
    pub max_online_lifetime: f64,
    pub use_same_defaults_for_others: bool,
    pub particles: bool,
    pub particle: usize,
    pub particle_spawns_per_tick: u32,
    pub particles_block_radius: i32,
    pub particles_velocity_ahead: f64,
    pub particles_velocity_backwards: f64,
    pub arrow_trails: bool,
    pub xp_trails: bool,
    pub allay_trails: bool,
}

impl Prefs {
    pub fn twirl(&self, index: u8) -> TwirlSetup {
        let (ease, axis, seconds) = if index == 1 { self.twirl_one } else { self.twirl_two };
        TwirlSetup { ease: Ease::from_index(ease as u8), seconds, axis: axis_of_setting(axis) }
    }

    /// The config others see from this player (`getLocalPlayerConfigToSend`).
    pub fn to_send(&self) -> TrailConfig {
        if self.show_trail_to_others { self.mine.clone() } else { self.mine.hidden() }
    }

    /// The config for a player whose own is not known (`getLocalPlayerConfigOthers`).
    pub fn others_default(&self) -> &TrailConfig {
        if self.use_same_defaults_for_others { &self.mine } else { &self.others }
    }
}

fn read_trail(host: &dyn ClientHost, prefix: &str) -> TrailConfig {
    let d = TrailConfig::default();
    let mut c = d.clone();
    for (key, ..) in BOOL_FIELDS {
        let value = host.setting_bool(&format!("{prefix}{}", snake(key)));
        if let (Some(value), Some(slot)) = (value, c.bool_mut(key)) {
            *slot = value;
        }
    }
    for (key, ..) in NUM_FIELDS {
        let value = host.setting_f64(&format!("{prefix}{}", snake(key)));
        if let (Some(value), Some(slot)) = (value, c.num_mut(key))
            && value.is_finite()
        {
            *slot = value;
        }
    }
    let argb = |rgb: Option<u32>, alpha: Option<f64>, fallback: u32| {
        let rgb = rgb.unwrap_or(fallback & 0xFF_FFFF) & 0xFF_FFFF;
        let a = alpha.unwrap_or(255.0).clamp(0.0, 255.0).round() as u32;
        (a << 24) | rgb
    };
    c.color = argb(
        host.setting_color(&format!("{prefix}color")),
        host.setting_f64(&format!("{prefix}color_alpha")),
        d.color,
    );
    c.color_right = argb(
        host.setting_color(&format!("{prefix}color_right")),
        host.setting_f64(&format!("{prefix}color_right_alpha")),
        d.color_right,
    );
    c.pride = host.setting_choice(&format!("{prefix}pride_trail")).unwrap_or(0) as usize;
    c.pride_right = host.setting_choice(&format!("{prefix}pride_trail_right")).unwrap_or(0) as usize;
    if c.pride >= TEXTURES.len() {
        c.pride = 0;
    }
    if c.pride_right >= TEXTURES.len() {
        c.pride_right = 0;
    }
    c
}

pub fn read(host: &dyn ClientHost) -> Prefs {
    let g = Global::default();
    let b = |key: &str, d: bool| host.setting_bool(key).unwrap_or(d);
    let f = |key: &str, d: f64| host.setting_f64(key).filter(|v| v.is_finite()).unwrap_or(d);
    let c = |key: &str, d: u32| host.setting_choice(key).unwrap_or(d);
    Prefs {
        global: Global {
            enable_all_trails: b("enable_all_trails", g.enable_all_trails),
            max_sample_per_second: f("max_sample_per_second", g.max_sample_per_second),
            fade_first_person_trail: b("fade_first_person_trail", g.fade_first_person_trail),
            first_person_fade_time: f("first_person_fade_time", g.first_person_fade_time),
            always_snap_trail: b("always_snap_trail", g.always_snap_trail),
            try_near_trail_fade: b("try_near_trail_fade", g.try_near_trail_fade),
            use_splines: b("use_splines", g.use_splines),
            apply_wind: b("apply_wind", g.apply_wind),
            wind_time_scale: f("wind_time_scale", g.wind_time_scale),
            wind_scale: f("wind_scale", g.wind_scale),
            wind_speed: f("wind_speed", g.wind_speed),
            skip_length_check: b("skip_length_check", g.skip_length_check),
            debug_render: b("debug_render", g.debug_render),
            hide_trail_during_debug_render: b("hide_trail_during_debug_render", g.hide_trail_during_debug_render),
        },
        mine: read_trail(host, ""),
        others: read_trail(host, "o_"),
        enable_twirls: b("enable_twirls", true),
        twirl_one: (c("twirl_one_ease", Ease::Back.index().into()), c("twirl_one_axis", 0), f("twirl_one_time", 0.67)),
        twirl_two: (c("twirl_two_ease", Ease::Sine.index().into()), c("twirl_two_axis", 0), f("twirl_two_time", 0.67)),
        camera_roll_first: b("camera_roll_first_person", false),
        camera_roll_third: b("camera_roll_third_person", false),
        sync_with_server: b("sync_with_server", true),
        share_trail: b("share_trail", true),
        show_trail_to_others: b("show_trail_to_other_players", true),
        max_online_width: f("max_online_width", 5.0),
        max_online_lifetime: f("max_online_lifetime", 10.0),
        use_same_defaults_for_others: b("use_same_defaults_for_others", false),
        particles: b("enable_particles", false),
        particle: (c("particle", 0) as usize).min(PARTICLES.len() - 1),
        particle_spawns_per_tick: f("particle_spawns_per_tick", 3.0).max(0.0) as u32,
        particles_block_radius: f("particles_block_radius", 10.0).max(0.0).floor() as i32,
        particles_velocity_ahead: f("particles_velocity_ahead", 3.0),
        particles_velocity_backwards: f("particles_velocity_backwards", 0.0),
        arrow_trails: b("arrow_trails", false),
        xp_trails: b("xp_trails", false),
        allay_trails: b("allay_trails", false),
    }
}

/// Writes one setting through its spec, so it is kept as the page keeps it.
fn write(host: &dyn ClientHost, specs: &[SettingSpec], key: &str, value: SettingValue) {
    if let Some(spec) = specs.iter().find(|s| s.key == key)
        && let Some(text) = spec.store(value)
    {
        host.set_setting(MOD_ID, key, &text);
    }
}

/// Writes a whole trail config into the `prefix` settings.
fn write_trail(host: &dyn ClientHost, specs: &[SettingSpec], prefix: &str, c: &TrailConfig) {
    for (key, ..) in BOOL_FIELDS {
        if let Some(v) = c.bool_of(key) {
            write(host, specs, &format!("{prefix}{}", snake(key)), SettingValue::Toggle(v));
        }
    }
    for (key, ..) in NUM_FIELDS {
        if let Some(v) = c.num_of(key) {
            write(host, specs, &format!("{prefix}{}", snake(key)), SettingValue::Range(v));
        }
    }
    write(host, specs, &format!("{prefix}color"), SettingValue::Color(c.color & 0xFF_FFFF));
    write(host, specs, &format!("{prefix}color_alpha"), SettingValue::Range(f64::from(c.color >> 24)));
    write(host, specs, &format!("{prefix}color_right"), SettingValue::Color(c.color_right & 0xFF_FFFF));
    write(host, specs, &format!("{prefix}color_right_alpha"), SettingValue::Range(f64::from(c.color_right >> 24)));
    write(host, specs, &format!("{prefix}pride_trail"), SettingValue::Choice(c.pride));
    write(host, specs, &format!("{prefix}pride_trail_right"), SettingValue::Choice(c.pride_right));
}

/// Applies a preset picked on the page: sets the trail's settings to it and puts the picker
/// back. Returns whether one was applied.
pub fn apply_presets(host: &dyn ClientHost, prefs: &Prefs) -> bool {
    let mut applied = false;
    let mut specs: Option<Vec<SettingSpec>> = None;
    for (prefix, current) in [("", &prefs.mine), ("o_", &prefs.others)] {
        let key = format!("{prefix}preset");
        let chosen = host.setting_choice(&key).unwrap_or(0) as usize;
        if chosen == 0 {
            continue;
        }
        let specs = specs.get_or_insert_with(all_specs);
        if let Some(preset) = PRESETS.get(chosen - 1) {
            let next = preset.apply(current);
            write_trail(host, specs, prefix, &next);
            applied = true;
        }
        write(host, specs, &key, SettingValue::Choice(0));
    }
    applied
}
