//! The options on the mod's page in Options > Mods. They decide what new chunks get, never which blocks exist.
//! In multiplayer the server's own values count.
use std::sync::atomic::{AtomicI32, Ordering};

use mod_api::{Host, Registrar, SettingSpec};

pub struct Setting {
    key: &'static str,
    /// The highest value of a slider in percent, or 1 for a switch.
    most: i32,
    default: i32,
    value: AtomicI32,
}

const STEP: i32 = 10;

impl Setting {
    const fn new(key: &'static str, most: i32, default: i32) -> Self {
        Self { key, most, default, value: AtomicI32::new(default) }
    }

    pub fn get(&self) -> i32 {
        self.value.load(Ordering::Relaxed)
    }

    pub fn on(&self) -> bool {
        self.get() != 0
    }

    /// The part of its highest value it stands at.
    pub fn share(&self) -> f32 {
        self.get() as f32 / self.most as f32
    }

    /// A value as the game keeps it, held to the limits.
    fn parse(&self, text: &str) -> Option<i32> {
        match text.trim() {
            "true" => Some(1),
            "false" => Some(0),
            number => {
                let value = number.parse::<f64>().ok().filter(|value| value.is_finite())?;
                Some((value.round() as i32).clamp(0, self.most))
            }
        }
    }
}

/// One for each stone of `pairs::STONES`, in that order.
pub static STONES: [Setting; 5] = [
    Setting::new("granite", 1, 1),
    Setting::new("diorite", 1, 1),
    Setting::new("andesite", 1, 1),
    Setting::new("tuff", 1, 1),
    Setting::new("dripstone", 1, 1),
];
pub static NETHER: Setting = Setting::new("nether_percent", 100, 50);
pub static CINNABAR: Setting = Setting::new("cinnabar_percent", 300, 100);
pub static LUSH_CAVES: Setting = Setting::new("lush_caves", 1, 1);
pub static SULFUR_CAVES: Setting = Setting::new("sulfur_caves", 1, 1);
pub static GEOLOGY: Setting = Setting::new("geology", 1, 0);

fn all() -> impl Iterator<Item = &'static Setting> {
    STONES.iter().chain([&NETHER, &CINNABAR, &LUSH_CAVES, &SULFUR_CAVES, &GEOLOGY])
}

pub fn register(registrar: &mut dyn Registrar) {
    for setting in all() {
        let label = format!("setting.seamlessores.{}", setting.key);
        let tooltip = format!("{label}.tooltip");
        let spec = if setting.most == 1 {
            SettingSpec::toggle(setting.key, label, setting.default != 0)
        } else {
            let [most, step, default] = [setting.most, STEP, setting.default].map(f64::from);
            SettingSpec::range(setting.key, label, 0.0, most, step, default)
        };
        if let Err(refusal) = registrar.register_setting(spec.tooltip(tooltip)) {
            eprintln!("seamlessores: no setting {}: {refusal:?}", setting.key);
        }
    }
}

/// Read what the player chose.
pub fn read(host: &dyn Host) {
    for setting in all() {
        let written = host.setting("seamlessores", setting.key);
        if let Some(value) = written.and_then(|text| setting.parse(&text)) {
            setting.value.store(value, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_slider_can_stand_at_its_default() {
        for s in all().filter(|s| s.most != 1) {
            assert_eq!((s.default % STEP, s.most % STEP), (0, 0), "{}", s.key);
            assert!(s.default <= s.most, "{}", s.key);
        }
        assert_eq!(STONES.len(), crate::pairs::STONES.len());
    }

    #[test]
    fn a_written_value_is_held_to_the_limits() {
        let read = |text| CINNABAR.parse(text);
        assert_eq!([read("150.0\n"), read("999"), read("-3"), read("lots"), read("NaN")], [Some(150), Some(300), Some(0), None, None]);
        assert_eq!([GEOLOGY.parse("true"), GEOLOGY.parse("false")], [Some(1), Some(0)]);
    }
}
