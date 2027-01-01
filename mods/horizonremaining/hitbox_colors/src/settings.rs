//! The mod's page in Options > Mods and its key in Controls.
use crate::config::{CUSTOM, CUSTOM_DEFAULT, Color, Config, Named, PRESETS, ReachFor, Show, key};
use mod_api::{KeyConflictContext, KeyRegistration, Registrar, SettingSpec, SettingValue};

pub const TOGGLE_KEY: &str = "toggle";
const TOGGLE_LABEL: &str = "hitbox_colors.key.toggle";
const KEY_CATEGORY: &str = "hitbox_colors.category.keys";

const BOXES: &str = "hitbox_colors.category.boxes";
const REACH: &str = "hitbox_colors.category.reach";
const FILE: &str = "hitbox_colors.category.file";

/// One row: its spec, its heading and, for a custom colour, the choice and option that show it.
struct Row {
    spec: SettingSpec,
    category: &'static str,
    shown_when: Option<(&'static str, usize)>,
}

fn label(key: &str) -> String {
    format!("hitbox_colors.setting.{key}")
}

/// The page's rows, top to bottom.
fn rows() -> Vec<Row> {
    let d = Config::default();
    let row = |spec: SettingSpec, category| {
        let tooltip = format!("{}.tooltip", spec.label);
        Row { spec: spec.tooltip(tooltip), category, shown_when: None }
    };
    let toggle = |key, default| SettingSpec::toggle(key, label(key), default);
    let range = |key, min, max, step, default| SettingSpec::range(key, label(key), min, max, step, default);
    // A choice's default option: the one the config's defaults keep.
    let picked = |key: &str| {
        let kept = d.rows().into_iter().find(|(k, _)| *k == key);
        kept.and_then(|(_, option)| option.parse().ok()).unwrap_or(0)
    };
    // A colour's choice: `before`, the presets and Custom.
    let color = |key, before: &[&str]| {
        let presets = PRESETS.iter().map(|(name, _)| *name).chain(["custom"]);
        let options = before.iter().copied().chain(presets).map(|name| format!("hitbox_colors.color.{name}"));
        SettingSpec::choice(key, label(key), options, picked(key))
    };
    let custom = |key, choice, first: usize| {
        let Color::Rgb(rgb) = CUSTOM_DEFAULT else { unreachable!("a plain colour") };
        Row { shown_when: Some((choice, first + CUSTOM)), ..row(SettingSpec::color(key, label(key), rgb), BOXES) }
    };
    let named = |key, options: Vec<&str>| {
        let options = options.into_iter().map(|name| format!("hitbox_colors.{key}.{name}"));
        SettingSpec::choice(key, label(key), options, picked(key))
    };
    vec![
        row(toggle(key::ENABLED, d.enabled), BOXES),
        row(color(key::BOX_COLOR, &[]), BOXES),
        custom(key::BOX_CUSTOM, key::BOX_COLOR, 0),
        row(range(key::OPACITY, 10.0, 100.0, 5.0, d.opacity.into()), BOXES),
        row(range(key::LINE_WIDTH, 0.5, 10.0, 0.5, d.line_width.into()), BOXES),
        row(toggle(key::EYE_LINE, d.eye_line), BOXES),
        row(toggle(key::VIEW_ARROW, d.view_arrow), BOXES),
        row(named(key::SHOW, Show::ALL.iter().map(|v| v.key()).collect()), BOXES),
        row(toggle(key::REACH_COLORS, d.reach_colors), REACH),
        row(named(key::REACH_FOR, ReachFor::ALL.iter().map(|v| v.key()).collect()), REACH),
        row(color(key::IN_REACH_COLOR, &[]), REACH),
        Row { category: REACH, ..custom(key::IN_REACH_CUSTOM, key::IN_REACH_COLOR, 0) },
        row(color(key::AIM_COLOR, &["same"]), REACH),
        Row { category: REACH, ..custom(key::AIM_CUSTOM, key::AIM_COLOR, 1) },
        row(toggle(key::RESET, false), FILE),
    ]
}

pub fn register(r: &mut dyn Registrar) {
    for Row { spec, category, shown_when } in rows() {
        let key = spec.key.clone();
        // `rows` is checked by the tests: nothing here is refused.
        let _ = r.register_setting(spec);
        let _ = r.categorize_setting(&key, category);
        if let Some((choice, option)) = shown_when {
            let _ = r.show_setting_when_choice(&key, choice, SettingValue::Choice(option));
        }
    }
    r.register_key_mapping(
        // Unbound until the player picks a key.
        KeyRegistration::new(TOGGLE_KEY, "key.keyboard.unknown")
            .label(TOGGLE_LABEL)
            .category(KEY_CATEGORY)
            .context(KeyConflictContext::InGame),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::SettingKind;

    const LANG: &str = include_str!("../assets/hitbox_colors/lang/en_us.json");

    #[test]
    fn the_page_is_valid_and_its_defaults_are_the_configs() {
        let config = Config::default().rows();
        for Row { spec, .. } in rows() {
            spec.check().unwrap_or_else(|e| panic!("{}: {e}", spec.key));
            if let Some((_, kept)) = config.iter().find(|(key, _)| *key == spec.key) {
                assert_eq!(spec.read(Some(kept)), spec.default_value(), "{}", spec.key);
            }
        }
    }

    /// Every kept row text is one the page's setting accepts and writes itself.
    #[test]
    fn the_page_takes_every_row_as_kept() {
        let config = Config {
            box_color: Color::Rgb(0x12_34AB),
            in_reach_color: Color::Rgb(0xAB_CDEF),
            aim_color: Some(Color::Rgb(0x01_0203)),
            opacity: 33,
            line_width: 2.3,
            ..Config::default()
        };
        let page = rows();
        let kept = config.rows();
        assert_eq!(kept.len(), page.len());
        for (key, text) in kept {
            let spec = &page.iter().find(|r| r.spec.key == key).unwrap().spec;
            assert_eq!(spec.store(spec.read(Some(&text))).as_deref(), Some(&*text), "{key}");
        }
    }

    #[test]
    fn every_text_has_an_english_label() {
        let has = |key: &str| assert!(LANG.contains(&format!("\"{key}\":")), "no text for {key}");
        for Row { spec, category, .. } in rows() {
            has(&spec.label);
            has(spec.tooltip.as_deref().unwrap());
            has(category);
            if let SettingKind::Choice { options, .. } = &spec.kind {
                options.iter().for_each(|o| has(o));
            }
        }
        has(TOGGLE_LABEL);
        has(KEY_CATEGORY);
    }
}
