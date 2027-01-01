//! The options on the mod's page in Options > Mods: the Java edition's, with its limits, defaults and
//! texts. In multiplayer the server's own values decide the rules, and each player's the display.
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

use mod_api::{Host, Registrar, SettingSpec};

use crate::ID;
use crate::balance::Variety;

#[derive(Clone, Copy)]
enum Kind {
    Toggle,
    /// Least, most and step.
    Range(i32, i32, i32),
}

pub struct Setting {
    key: &'static str,
    /// The Java option whose texts it uses.
    option: &'static str,
    heading: &'static str,
    kind: Kind,
    default: i32,
    value: AtomicI32,
}

impl Setting {
    const fn toggle(key: &'static str, option: &'static str, heading: &'static str, on: bool) -> Self {
        let default = on as i32;
        Self { key, option, heading, kind: Kind::Toggle, default, value: AtomicI32::new(default) }
    }

    const fn range(
        key: &'static str,
        option: &'static str,
        heading: &'static str,
        [least, most, step]: [i32; 3],
        default: i32,
    ) -> Self {
        let kind = Kind::Range(least, most, step);
        Self { key, option, heading, kind, default, value: AtomicI32::new(default) }
    }

    pub fn get(&self) -> i32 {
        self.value.load(Ordering::Relaxed)
    }

    pub fn on(&self) -> bool {
        self.get() != 0
    }

    /// A value as the game keeps it, held to the limits.
    fn parse(&self, text: &str) -> Option<i32> {
        match self.kind {
            Kind::Toggle => match text.trim() {
                "true" | "1" => Some(1),
                "false" | "0" => Some(0),
                _ => None,
            },
            Kind::Range(least, most, _) => {
                let value = text.trim().parse::<f64>().ok().filter(|value| value.is_finite())?;
                Some((value.round() as i32).clamp(least, most))
            }
        }
    }

    fn spec(&self) -> SettingSpec {
        let label = format!("text.autoconfig.dynamicnutrition.option.{}", self.option);
        let tooltip = format!("{label}.@Tooltip");
        let spec = match self.kind {
            Kind::Toggle => SettingSpec::toggle(self.key, label, self.default != 0),
            Kind::Range(least, most, step) => {
                let [least, most, step, default] = [least, most, step, self.default].map(f64::from);
                SettingSpec::range(self.key, label, least, most, step, default)
            }
        };
        spec.tooltip(tooltip)
    }

    fn heading(&self) -> String {
        format!("text.autoconfig.dynamicnutrition.category.{}", self.heading)
    }
}

const PERCENT: [i32; 3] = [0, 100, 5];

const fn strength(key: &'static str, option: &'static str) -> Setting {
    Setting::range(key, option, "effects", PERCENT, 50)
}

pub static HUD: Setting = Setting::toggle("hud_enabled", "hudEnabled", "hud", true);
pub static HUD_X: Setting = Setting::range("hud_offset_x", "hudOffsetX", "hud", [-120, 120, 1], 0);
pub static HUD_Y: Setting = Setting::range("hud_offset_y", "hudOffsetY", "hud", [-80, 40, 1], 0);
pub static PREVIEW: Setting = Setting::toggle("meal_preview_enabled", "mealPreviewEnabled", "hud", true);
pub static ANNOUNCE: Setting =
    Setting::toggle("announce_status_changes", "announceStatusChanges", "hud", true);

pub static BUTTON: Setting = Setting::toggle("button_enabled", "buttonEnabled", "inventory", true);
pub static BUTTON_X: Setting =
    Setting::range("button_offset_x", "buttonOffsetX", "inventory", [-160, 4, 1], 0);
pub static BUTTON_Y: Setting =
    Setting::range("button_offset_y", "buttonOffsetY", "inventory", [-4, 150, 1], 0);
pub static TOOLTIP: Setting = Setting::toggle("tooltip_enabled", "tooltipEnabled", "inventory", true);
pub static FINDER_TOOLTIPS: Setting =
    Setting::toggle("finder_tooltips_enabled", "finderTooltipsEnabled", "inventory", true);
pub static BROWSER_UNVALUED: Setting =
    Setting::toggle("browser_unvalued_foods", "browserUnvaluedFoods", "inventory", false);
pub static EFFECT_HOVER: Setting =
    Setting::toggle("effect_hover_enabled", "effectHoverEnabled", "inventory", true);

pub static VARIETY: Setting = Setting::toggle("variety_enabled", "varietyEnabled", "variety", true);
pub static WINDOW: Setting = Setting::range("variety_window", "varietyWindow", "variety", [1, 32, 1], 8);
pub static PENALTY: Setting =
    Setting::range("variety_penalty_percent", "varietyPenaltyPercent", "variety", [1, 100, 1], 20);
pub static FLOOR: Setting =
    Setting::range("variety_floor_percent", "varietyFloorPercent", "variety", [1, 100, 1], 30);

pub static EFFECTS: Setting = Setting::toggle("effects_enabled", "effectsEnabled", "effects", true);
pub static EFFECT_ICONS: Setting =
    Setting::toggle("show_effects_on_hud", "showEffectsOnHud", "effects", true);
/// In the order of `effects::ALL`.
pub static STRENGTHS: [Setting; 10] = [
    strength("speed_percent", "speedPercent"),
    strength("slowness_percent", "slownessPercent"),
    strength("strength_percent", "strengthPercent"),
    strength("weakness_percent", "weaknessPercent"),
    strength("resistance_percent", "resistancePercent"),
    strength("hunger_percent", "hungerPercent"),
    strength("regeneration_percent", "regenerationPercent"),
    strength("blindness_percent", "blindnessPercent"),
    strength("haste_percent", "hastePercent"),
    strength("mining_fatigue_percent", "miningFatiguePercent"),
];

pub static DRAIN: Setting =
    Setting::range("hunger_drain_percent", "hungerDrainPercent", "hunger", [10, 200, 5], 100);
pub static SATIETY: Setting =
    Setting::range("satiety_percent", "satietyPercent", "hunger", PERCENT, 100);
pub static ACTIVITY: Setting =
    Setting::range("activity_decay_percent", "activityDecayPercent", "hunger", PERCENT, 100);
pub static KETOSIS: Setting = Setting::toggle("ketosis_enabled", "ketosisEnabled", "hunger", true);

/// In the order the page shows them.
fn all() -> impl Iterator<Item = &'static Setting> {
    let first = [
        &HUD, &HUD_X, &HUD_Y, &PREVIEW, &ANNOUNCE, &BUTTON, &BUTTON_X, &BUTTON_Y, &TOOLTIP,
        &FINDER_TOOLTIPS, &BROWSER_UNVALUED, &EFFECT_HOVER, &VARIETY, &WINDOW, &PENALTY, &FLOOR,
        &EFFECTS, &EFFECT_ICONS,
    ];
    let last = [&DRAIN, &SATIETY, &ACTIVITY, &KETOSIS];
    first.into_iter().chain(&STRENGTHS).chain(last)
}

pub fn variety() -> Variety {
    Variety {
        enabled: VARIETY.on(),
        window: WINDOW.get(),
        penalty_percent: PENALTY.get(),
        floor_percent: FLOOR.get(),
    }
}

pub fn register(registrar: &mut dyn Registrar) {
    for setting in all() {
        let kept = registrar.register_setting(setting.spec()).map_err(|why| why.to_string());
        let placed = registrar.categorize_setting(setting.key, &setting.heading());
        // One that is refused keeps its default.
        for why in [kept.err(), placed.err().map(|why| why.to_string())].into_iter().flatten() {
            eprintln!("{ID}: the setting {}: {why}", setting.key);
        }
    }
}

static LOADED: AtomicBool = AtomicBool::new(false);
static CHANGES: AtomicI32 = AtomicI32::new(0);

/// Goes up with every change, so the server knows to tell its players.
pub fn revision() -> i32 {
    CHANGES.load(Ordering::Relaxed)
}

/// Read what the player chose, once: either half of the game may be the first to run.
pub fn load(host: &dyn Host) {
    if !LOADED.swap(true, Ordering::Relaxed) {
        read(host);
    }
}

pub fn read(host: &dyn Host) {
    for setting in all() {
        let written = host.setting(ID, setting.key);
        if let Some(value) = written.and_then(|text| setting.parse(&text)) {
            setting.value.store(value, Ordering::Relaxed);
        }
    }
    CHANGES.fetch_add(1, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    const LANG: &str = include_str!("../assets/dynamicnutrition/lang/en_us.json");

    #[test]
    fn the_game_takes_every_setting_and_each_text_has_a_translation() {
        let mut keys = HashSet::new();
        for setting in all() {
            let spec = setting.spec();
            assert_eq!(spec.check(), Ok(()), "{}", setting.key);
            assert!(keys.insert(setting.key), "{} twice", setting.key);
            for text in [spec.label, spec.tooltip.unwrap(), setting.heading()] {
                assert!(LANG.contains(&format!("\"{text}\":")), "no text for {text}");
            }
            if let Kind::Range(least, most, step) = setting.kind {
                assert_eq!((setting.default - least) % step, 0, "{}", setting.key);
                assert_eq!((most - least) % step, 0, "{}", setting.key);
            }
        }
        assert_eq!(keys.len(), 32);
    }

    #[test]
    fn a_written_value_is_held_to_the_limits() {
        assert_eq!(["6.0\n", "99", "-3", "x"].map(|text| WINDOW.parse(text)), [Some(6), Some(32), Some(1), None]);
        assert_eq!(["true", "false", "maybe"].map(|text| HUD.parse(text)), [Some(1), Some(0), None]);
    }
}
