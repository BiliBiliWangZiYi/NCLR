// SPDX-License-Identifier: GPL-3.0-only
//! Localized labels, tooltips, value formatting, and support banner copy for the
//! native Smooth Scrolling settings screen.

use crate::setting_controls::{Control, Field};

pub const DONATE_URL: &str = "https://www.donationalerts.com/r/sivorytks";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Ru,
}

impl Lang {
    pub fn from_code(code: &str) -> Self {
        let lower = code.trim().to_ascii_lowercase();
        if lower == "ru" || lower.starts_with("ru_") || lower.starts_with("ru-") {
            Self::Ru
        } else {
            Self::En
        }
    }
}

pub fn screen_title(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Smooth Scrolling Settings",
        Lang::Ru => "Настройки Smooth Scrolling",
    }
}

pub fn group_label(group: &str, lang: Lang) -> &'static str {
    match (group, lang) {
        ("Hotbar", Lang::En) => "Hotbar",
        ("Hotbar", Lang::Ru) => "Панель быстрого доступа",
        ("Chat", Lang::En) => "Chat",
        ("Chat", Lang::Ru) => "Чат",
        ("Creative Screen", Lang::En) => "Creative Screen",
        ("Creative Screen", Lang::Ru) => "Экран творческого режима",
        ("Entry List", Lang::En) => "Entry List",
        ("Entry List", Lang::Ru) => "Список записей",
        ("Text Input Field", Lang::En) => "Text Input Field",
        ("Text Input Field", Lang::Ru) => "Поле ввода текста",
        ("Touchpad", Lang::En) => "Touchpad",
        ("Touchpad", Lang::Ru) => "Тачпад",
        ("Universal", Lang::En) => "Universal Smooth Scrolling",
        ("Universal", Lang::Ru) => "Универсальная плавная прокрутка",
        ("Misc", Lang::En) => "Misc",
        ("Misc", Lang::Ru) => "Разное",
        _ => "",
    }
}

pub fn field_label(key: &str, lang: Lang) -> &'static str {
    match (key, lang) {
        ("hotbar_smoothness_percent", Lang::En) => "Smoothness",
        ("hotbar_smoothness_percent", Lang::Ru) => "Плавность",
        ("hotbar_rollover", Lang::En) => "Rollover",
        ("hotbar_rollover", Lang::Ru) => "Циклическая прокрутка",
        ("hotbar_static_selector", Lang::En) => "Static Selector",
        ("hotbar_static_selector", Lang::Ru) => "Статичный селектор",

        ("chat_smoothness_percent", Lang::En) => "Smoothness",
        ("chat_smoothness_percent", Lang::Ru) => "Плавность",
        ("chat_opening_smoothness_percent", Lang::En) => "Opening Smoothness",
        ("chat_opening_smoothness_percent", Lang::Ru) => "Плавность открытия",
        ("chat_pixels_per_notch", Lang::En) => "Scrolling Speed",
        ("chat_pixels_per_notch", Lang::Ru) => "Скорость прокрутки",
        ("suggestions_smoothness_percent", Lang::En) => "Suggestion Smoothness",
        ("suggestions_smoothness_percent", Lang::Ru) => "Плавность подсказок",
        ("suggestions_pixels_per_notch", Lang::En) => "Suggestion Speed",
        ("suggestions_pixels_per_notch", Lang::Ru) => "Скорость подсказок",

        ("creative_smoothness_percent", Lang::En) => "Smoothness",
        ("creative_smoothness_percent", Lang::Ru) => "Плавность",
        ("creative_pixels_per_notch", Lang::En) => "Speed",
        ("creative_pixels_per_notch", Lang::Ru) => "Скорость",
        ("resource_pack_compatibility", Lang::En) => "Pack Compatibility Mode",
        ("resource_pack_compatibility", Lang::Ru) => "Режим совместимости ресурс-паков",

        ("entry_list_smoothness_percent", Lang::En) => "Smoothness",
        ("entry_list_smoothness_percent", Lang::Ru) => "Плавность",
        ("entry_list_pixels_per_notch", Lang::En) => "Speed",
        ("entry_list_pixels_per_notch", Lang::Ru) => "Скорость",

        ("text_input_smoothness_percent", Lang::En) => "Smoothness",
        ("text_input_smoothness_percent", Lang::Ru) => "Плавность",
        ("text_input_pixels_per_notch", Lang::En) => "Speed",
        ("text_input_pixels_per_notch", Lang::Ru) => "Скорость",
        ("text_input_cursor_margin_percent", Lang::En) => "Cursor Margin",
        ("text_input_cursor_margin_percent", Lang::Ru) => "Отступ курсора",
        ("text_input_custom_cursor_update", Lang::En) => "Custom Cursor Update",
        ("text_input_custom_cursor_update", Lang::Ru) => "Плавное слежение курсора",

        ("touchpad_deceleration_percent", Lang::En) => "Inertia Deceleration",
        ("touchpad_deceleration_percent", Lang::Ru) => "Затухание инерции",
        ("touchpad_stop_threshold", Lang::En) => "Inertia Stop Threshold",
        ("touchpad_stop_threshold", Lang::Ru) => "Порог остановки инерции",
        ("touchpad_start_threshold", Lang::En) => "Inertia Start Threshold",
        ("touchpad_start_threshold", Lang::Ru) => "Порог запуска инерции",
        ("touchpad_wheel_threshold", Lang::En) => "Touchpad Threshold",
        ("touchpad_wheel_threshold", Lang::Ru) => "Порог тачпада",
        ("touchpad_time_threshold_seconds", Lang::En) => "Touchpad Time Threshold",
        ("touchpad_time_threshold_seconds", Lang::Ru) => "Порог времени тачпада",
        ("touchpad_expect_merged", Lang::En) => "Expect Merged Scroll Values",
        ("touchpad_expect_merged", Lang::Ru) => "Слитые события прокрутки",

        ("universal_enabled", Lang::En) => "Universal Smooth Scrolling",
        ("universal_enabled", Lang::Ru) => "Универсальная прокрутка",
        ("universal_graphics", Lang::En) => "Horizon Graphics",
        ("universal_graphics", Lang::Ru) => "Графика Horizon",
        ("universal_controller", Lang::En) => "Controller Menus",
        ("universal_controller", Lang::Ru) => "Меню контроллера",
        ("universal_shaders", Lang::En) => "Shader Settings",
        ("universal_shaders", Lang::Ru) => "Настройки шейдеров",
        ("universal_extras", Lang::En) => "Horizon Extras",
        ("universal_extras", Lang::Ru) => "Дополнения Horizon",
        ("universal_mods", Lang::En) => "Mod Interfaces",
        ("universal_mods", Lang::Ru) => "Интерфейсы модов",
        ("universal_controller_input", Lang::En) => "Controller Scrolling",
        ("universal_controller_input", Lang::Ru) => "Прокрутка контроллером",
        ("universal_smoothness_percent", Lang::En) => "Universal Smoothness",
        ("universal_smoothness_percent", Lang::Ru) => "Плавность универсальной",
        ("universal_speed_percent", Lang::En) => "Animation Speed",
        ("universal_speed_percent", Lang::Ru) => "Скорость прокрутки",

        ("mask_debug", Lang::En) => "Enable mask debug",
        ("mask_debug", Lang::Ru) => "Отладка маски",
        _ => "",
    }
}

pub fn field_tooltip(key: &str, lang: Lang) -> &'static str {
    match (key, lang) {
        ("hotbar_smoothness_percent", Lang::En) =>
            "Animation damping of the hotbar selector (0% disables animation; higher values ease more slowly).",
        ("hotbar_smoothness_percent", Lang::Ru) =>
            "Плавность анимации рамки хотбара (0% — без анимации, больше — плавнее и медленнее).",
        ("hotbar_rollover", Lang::En) =>
            "Wrap the selector smoothly across the edges between slots 1 and 9 instead of sliding across the whole bar.",
        ("hotbar_rollover", Lang::Ru) =>
            "Плавный перенос рамки через край между 1-м и 9-м слотами вместо проезда через весь хотбар.",
        ("hotbar_static_selector", Lang::En) =>
            "Moves the hotbar items behind a stationary selector frame. Experimental feature.",
        ("hotbar_static_selector", Lang::Ru) =>
            "Сдвигает саму панель предметов, оставляя рамку выбора на месте (экспериментально).",

        ("chat_smoothness_percent", Lang::En) =>
            "Animation damping for scrolling chat history and newly arriving chat messages.",
        ("chat_smoothness_percent", Lang::Ru) =>
            "Плавность прокрутки истории чата и появления новых сообщений.",
        ("chat_opening_smoothness_percent", Lang::En) =>
            "Animation damping when opening or closing the chat overlay.",
        ("chat_opening_smoothness_percent", Lang::Ru) =>
            "Плавность анимации открытия и закрытия окна чата.",
        ("chat_pixels_per_notch", Lang::En) =>
            "Distance scrolled per wheel notch in chat history. Auto keeps vanilla chat speed.",
        ("chat_pixels_per_notch", Lang::Ru) =>
            "Смещение за один шаг колеса в истории чата. Авто использует стандартный шаг.",
        ("suggestions_smoothness_percent", Lang::En) =>
            "Animation damping for command suggestion lists in chat and command blocks.",
        ("suggestions_smoothness_percent", Lang::Ru) =>
            "Плавность прокрутки списка подсказок команд в чате и командном блоке.",
        ("suggestions_pixels_per_notch", Lang::En) =>
            "Pixels scrolled per wheel notch in command suggestions. Auto keeps vanilla stepping.",
        ("suggestions_pixels_per_notch", Lang::Ru) =>
            "Шаг прокрутки списка подсказок в пикселях. Авто сохраняет стандартное поведение.",

        ("creative_smoothness_percent", Lang::En) =>
            "Animation damping for the Creative inventory item grid and scrollbar thumb.",
        ("creative_smoothness_percent", Lang::Ru) =>
            "Плавность прокрутки сетки предметов и ползунка в инвентаре творческого режима.",
        ("creative_pixels_per_notch", Lang::En) =>
            "Pixels scrolled per wheel notch in Creative tabs. 18 px aligns with one row; 0 disables wheel scrolling.",
        ("creative_pixels_per_notch", Lang::Ru) =>
            "Шаг прокрутки в творческом режиме (18 px — ровно одна строка; 0 — отключить прокрутку).",
        ("resource_pack_compatibility", Lang::En) =>
            "Improves compatibility with some resource packs at the cost of a 1 px border seam overlap.",
        ("resource_pack_compatibility", Lang::Ru) =>
            "Улучшает совместимость с некоторыми ресурс-паками ценой небольшого шва в 1 пиксель.",

        ("entry_list_smoothness_percent", Lang::En) =>
            "Animation damping for resource packs, worlds, multiplayer, and classic option lists.",
        ("entry_list_smoothness_percent", Lang::Ru) =>
            "Плавность прокрутки списков миров, серверов, ресурс-паков и классических настроек.",
        ("entry_list_pixels_per_notch", Lang::En) =>
            "Pixels scrolled per wheel notch in entry lists. Auto keeps Horizon's default step.",
        ("entry_list_pixels_per_notch", Lang::Ru) =>
            "Шаг прокрутки списков за один щелчок колеса. Авто использует стандартный шаг.",

        ("text_input_smoothness_percent", Lang::En) =>
            "Animation damping for horizontal text scrolling in search boxes, chat input, and Anvil.",
        ("text_input_smoothness_percent", Lang::Ru) =>
            "Плавность горизонтальной прокрутки в полях ввода текста (чат, поиск, наковальня).",
        ("text_input_pixels_per_notch", Lang::En) =>
            "Horizontal distance scrolled per wheel notch inside focused text fields (0 disables wheel pan).",
        ("text_input_pixels_per_notch", Lang::Ru) =>
            "Горизонтальный шаг прокрутки колесом внутри текстовых полей (0 отключает прокрутку).",
        ("text_input_cursor_margin_percent", Lang::En) =>
            "Extra margin kept visible ahead of the caret when scrolling through long text.",
        ("text_input_cursor_margin_percent", Lang::Ru) =>
            "Отступ перед кареткой при автоматической прокрутке длинного текста.",
        ("text_input_custom_cursor_update", Lang::En) =>
            "Disable this if you notice issues when moving the caret with arrow keys.",
        ("text_input_custom_cursor_update", Lang::Ru) =>
            "Отключите этот параметр, если возникают проблемы при перемещении курсора стрелками.",

        ("touchpad_deceleration_percent", Lang::En) =>
            "How slowly touchpad inertia coasts after lifting fingers (Off disables inertia).",
        ("touchpad_deceleration_percent", Lang::Ru) =>
            "Насколько медленно затухает инерция тачпада (Выкл отключает инерцию).",
        ("touchpad_stop_threshold", Lang::En) =>
            "Speed threshold below which touchpad coasting inertia stops.",
        ("touchpad_stop_threshold", Lang::Ru) =>
            "Минимальная скорость, ниже которой инерция тачпада полностью останавливается.",
        ("touchpad_start_threshold", Lang::En) =>
            "Minimum scroll delta required to trigger touchpad coasting inertia.",
        ("touchpad_start_threshold", Lang::Ru) =>
            "Минимальное движение прокрутки, необходимое для запуска инерции тачпада.",
        ("touchpad_wheel_threshold", Lang::En) =>
            "Scroll delta below this threshold is classified as precision touchpad input.",
        ("touchpad_wheel_threshold", Lang::Ru) =>
            "События меньше этого порога считаются плавным жестом точного тачпада.",
        ("touchpad_time_threshold_seconds", Lang::En) =>
            "Time window between rapid events to inherit precision touchpad classification.",
        ("touchpad_time_threshold_seconds", Lang::Ru) =>
            "Временное окно между быстрыми событиями для продолжения классификации как тачпад.",
        ("touchpad_expect_merged", Lang::En) =>
            "Handles merged rapid mouse-wheel deltas on Windows. Makes mouse/touchpad detection less strict.",
        ("touchpad_expect_merged", Lang::Ru) =>
            "Учитывает объединение быстрых щелчков колеса в Windows (послабляет разделение мыши и тачпада).",

        ("universal_enabled", Lang::En) =>
            "Master toggle for Universal Smooth Scrolling across Horizon settings, native menus, vanilla screens, and compatible mod lists.",
        ("universal_enabled", Lang::Ru) =>
            "Главный переключатель универсальной плавной прокрутки во всех меню Horizon, ванильных экранах и совместимых модах.",
        ("universal_graphics", Lang::En) =>
            "Smooth scrolling in Horizon Graphics (General, Quality, Performance, Advanced Graphics, HDR, presets, and search results).",
        ("universal_graphics", Lang::Ru) =>
            "Плавная прокрутка в настройках графики Horizon (Общие, Качество, Производительность, Расширенные, HDR и поиск).",
        ("universal_controller", Lang::En) =>
            "Smooth scrolling in Controller Settings, Controller Bindings, Radial Menu pages, and radial action pickers.",
        ("universal_controller", Lang::Ru) =>
            "Плавная прокрутка в настройках контроллера, привязках кнопок, радиальном меню и выборе действий.",
        ("universal_shaders", Lang::En) =>
            "Smooth scrolling in the Shader Packs list and individual shader pack option sub-screens.",
        ("universal_shaders", Lang::Ru) =>
            "Плавная прокрутка в списке шейдерпаков и внутренних настройках выбранного шейдерпака.",
        ("universal_extras", Lang::En) =>
            "Smooth scrolling in Horizon Extras, PvP & HUD, Music Settings, AI Agent, Replay Studio, Resource Pack Options, and Online Pack Browser.",
        ("universal_extras", Lang::Ru) =>
            "Плавная прокрутка в Дополнениях Horizon, PvP и HUD, Музыке, ИИ-агенте, Replay Studio, опциях ресурс-паков и браузере паков.",
        ("universal_mods", Lang::En) =>
            "Smooth scrolling in Installed Mods (list and details panel), Mod Browser, Mod Project, Smooth Scrolling settings, and third-party mod screens.",
        ("universal_mods", Lang::Ru) =>
            "Плавная прокрутка в списке установленных модов (список и описание), браузере модов и экранах сторонних модов.",
        ("universal_controller_input", Lang::En) =>
            "Smooth scrolling driven by controller right-stick input and automatic focus scrolling during gamepad navigation.",
        ("universal_controller_input", Lang::Ru) =>
            "Плавная прокрутка правым стиком контроллера и при автоматическом следовании фокуса в меню.",
        ("universal_smoothness_percent", Lang::En) =>
            "Damping for universal scrollable screens. Auto inherits Entry List Smoothness (default 50%).",
        ("universal_smoothness_percent", Lang::Ru) =>
            "Плавность универсальной прокрутки. Авто наследует плавность списка записей (по умолчанию 50%).",
        ("universal_speed_percent", Lang::En) =>
            "Scales wheel scroll distance on universal screens (100% keeps each screen's native step; Auto equals 100%).",
        ("universal_speed_percent", Lang::Ru) =>
            "Множитель шага прокрутки колесом на универсальных экранах (100% — стандартный шаг; Авто = 100%).",

        ("mask_debug", Lang::En) =>
            "Draws translucent debug overlays showing active Smooth Scrolling scissor masks.",
        ("mask_debug", Lang::Ru) =>
            "Показывает полупрозрачную подсветку границ обрезки и масок Smooth Scrolling.",
        _ => "",
    }
}

pub fn reset_label(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Reset",
        Lang::Ru => "Сброс",
    }
}

pub fn save_label(failed: bool, lang: Lang) -> &'static str {
    match (failed, lang) {
        (false, Lang::En) => "Save and exit",
        (false, Lang::Ru) => "Сохранить и выйти",
        (true, Lang::En) => "Save failed — retry",
        (true, Lang::Ru) => "Ошибка сохранения — повторить",
    }
}

pub fn cancel_label(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Exit without saving",
        Lang::Ru => "Выйти без сохранения",
    }
}

pub fn support_title(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Support the developer",
        Lang::Ru => "Поддержать разработчика",
    }
}

pub fn support_subtitle(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Support further development of the Horizon port.",
        Lang::Ru => "Поддержите дальнейшее развитие порта для Horizon.",
    }
}

pub fn support_button(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Donate via DonationAlerts",
        Lang::Ru => "Поддержать через DonationAlerts",
    }
}

pub fn support_tooltip(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Voluntary donation via system browser (opens confirmation first):",
        Lang::Ru => "Добровольная поддержка в системном браузере (с подтверждением):",
    }
}

pub fn confirm_title(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Open external link?",
        Lang::Ru => "Открыть внешнюю ссылку?",
    }
}

pub fn confirm_body(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "This opens DonationAlerts in your system browser.",
        Lang::Ru => "Ссылка откроет DonationAlerts в системном браузере.",
    }
}

pub fn confirm_open_label(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Open in Browser",
        Lang::Ru => "Открыть",
    }
}

pub fn confirm_copy_label(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Copy Link",
        Lang::Ru => "Скопировать",
    }
}

pub fn confirm_cancel_label(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Cancel",
        Lang::Ru => "Отмена",
    }
}

pub fn confirm_copied_notice(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Link copied to clipboard.",
        Lang::Ru => "Ссылка скопирована в буфер обмена.",
    }
}

fn trim_decimal(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn format_value(field: &Field, raw: &str, lang: Lang) -> String {
    let label = field_label(field.key, lang);
    let value = match field.control {
        Control::Toggle(_) => match (raw == "true", lang) {
            (true, Lang::En) => "ON".to_string(),
            (false, Lang::En) => "OFF".to_string(),
            (true, Lang::Ru) => "ВКЛ".to_string(),
            (false, Lang::Ru) => "ВЫКЛ".to_string(),
        },
        Control::Range { .. } => {
            let number = raw.parse::<f64>().unwrap_or_default();
            if field.key == "touchpad_deceleration_percent" {
                if number == 0.0 {
                    match lang {
                        Lang::En => "Off".to_string(),
                        Lang::Ru => "Выкл".to_string(),
                    }
                } else if (number - 100.0).abs() < 1e-4 {
                    match lang {
                        Lang::En => "Weeeeee!".to_string(),
                        Lang::Ru => "Без замедления".to_string(),
                    }
                } else {
                    format!("{number:.1}%")
                }
            } else if field.key == "universal_smoothness_percent" {
                if number == 0.0 {
                    match lang {
                        Lang::En => "Auto".to_string(),
                        Lang::Ru => "Авто".to_string(),
                    }
                } else {
                    format!("{number:.1}%")
                }
            } else if field.key == "universal_speed_percent" {
                if number == 0.0 {
                    match lang {
                        Lang::En => "Auto".to_string(),
                        Lang::Ru => "Авто".to_string(),
                    }
                } else {
                    format!("{number:.0}%")
                }
            } else if field.key.ends_with("_smoothness_percent") {
                if number == 0.0 {
                    match lang {
                        Lang::En => "Off".to_string(),
                        Lang::Ru => "Выкл".to_string(),
                    }
                } else {
                    format!("{number:.1}%")
                }
            } else if field.key == "text_input_cursor_margin_percent" {
                format!("{number:.1}%")
            } else if field.key.ends_with("_pixels_per_notch") {
                if number == 0.0 {
                    match (field.key, lang) {
                        ("creative_pixels_per_notch" | "text_input_pixels_per_notch", Lang::En) => {
                            "No Scrolling".to_string()
                        }
                        ("creative_pixels_per_notch" | "text_input_pixels_per_notch", Lang::Ru) => {
                            "Нет прокрутки".to_string()
                        }
                        (_, Lang::En) => "Auto".to_string(),
                        (_, Lang::Ru) => "Авто".to_string(),
                    }
                } else {
                    format!("{number:.1} px")
                }
            } else if field.key.ends_with("_seconds") {
                let unit = match lang {
                    Lang::En => "s",
                    Lang::Ru => "с",
                };
                format!("{} {unit}", trim_decimal(number, 3))
            } else if field.key == "touchpad_wheel_threshold" {
                trim_decimal(number, 2)
            } else {
                trim_decimal(number, 3)
            }
        }
    };
    format!("{label}: {value}")
}

pub fn wrap_tooltip(text: &str, max_chars: usize) -> Vec<String> {
    let max_chars = max_chars.max(12);
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut current_len = 0usize;
    for word in text.split_whitespace() {
        let word_len = word.chars().count();
        if current_len > 0 && current_len + 1 + word_len > max_chars {
            lines.push(std::mem::take(&mut current));
            current_len = 0;
        }
        if current_len > 0 {
            current.push(' ');
            current_len += 1;
        }
        if word_len <= max_chars {
            current.push_str(word);
            current_len += word_len;
        } else {
            for ch in word.chars() {
                if current_len >= max_chars {
                    lines.push(std::mem::take(&mut current));
                    current_len = 0;
                }
                current.push(ch);
                current_len += 1;
            }
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{setting_controls::FIELDS, settings::Settings};
    use std::collections::BTreeSet;

    #[test]
    fn language_selection_maps_russian_and_english_codes() {
        assert_eq!(Lang::from_code("ru_ru"), Lang::Ru);
        assert_eq!(Lang::from_code("RU-RU"), Lang::Ru);
        assert_eq!(Lang::from_code("ru"), Lang::Ru);
        assert_eq!(Lang::from_code("en_us"), Lang::En);
        assert_eq!(Lang::from_code(""), Lang::En);
    }

    #[test]
    fn every_implemented_field_and_group_has_en_and_ru_copy() {
        let mut groups = BTreeSet::new();
        let defaults = Settings::default();
        for field in FIELDS {
            groups.insert(field.group);
            for lang in [Lang::En, Lang::Ru] {
                assert!(!field_label(field.key, lang).is_empty(), "{}", field.key);
                assert!(!field_tooltip(field.key, lang).is_empty(), "{}", field.key);
                let text = format_value(field, &field.raw(defaults), lang);
                assert!(text.contains(':'), "{text}");
            }
        }
        assert_eq!(groups.len(), 8);
        for group in groups {
            assert!(!group_label(group, Lang::En).is_empty(), "{group}");
            assert!(!group_label(group, Lang::Ru).is_empty(), "{group}");
        }
    }

    #[test]
    fn special_slider_zero_max_and_cyrillic_wrapping_work() {
        let find = |key: &str| FIELDS.iter().find(|f| f.key == key).unwrap();
        assert_eq!(format_value(find("chat_pixels_per_notch"), "0", Lang::Ru), "Скорость прокрутки: Авто");
        assert_eq!(format_value(find("creative_pixels_per_notch"), "0", Lang::En), "Speed: No Scrolling");
        assert_eq!(format_value(find("touchpad_deceleration_percent"), "0", Lang::En), "Inertia Deceleration: Off");
        assert_eq!(format_value(find("touchpad_deceleration_percent"), "100", Lang::Ru), "Затухание инерции: Без замедления");
        assert_eq!(format_value(find("touchpad_time_threshold_seconds"), "0.02", Lang::Ru), "Порог времени тачпада: 0.02 с");
        assert_eq!(format_value(find("hotbar_rollover"), "true", Lang::Ru), "Циклическая прокрутка: ВКЛ");
        assert_eq!(format_value(find("universal_smoothness_percent"), "0", Lang::En), "Universal Smoothness: Auto");
        assert_eq!(format_value(find("universal_smoothness_percent"), "0", Lang::Ru), "Плавность универсальной: Авто");
        assert_eq!(format_value(find("universal_speed_percent"), "100", Lang::En), "Animation Speed: 100%");
        assert_eq!(format_value(find("universal_speed_percent"), "0", Lang::Ru), "Скорость прокрутки: Авто");

        let wrapped = wrap_tooltip(support_subtitle(Lang::Ru), 28);
        assert!(wrapped.len() >= 2);
        assert!(wrapped.iter().all(|line| line.chars().count() <= 28));

        for lang in [Lang::En, Lang::Ru] {
            assert!(!confirm_title(lang).is_empty());
            assert!(!confirm_body(lang).is_empty());
            assert!(!confirm_open_label(lang).is_empty());
            assert!(!confirm_copy_label(lang).is_empty());
            assert!(!confirm_cancel_label(lang).is_empty());
            assert!(!confirm_copied_notice(lang).is_empty());
        }
    }
}
