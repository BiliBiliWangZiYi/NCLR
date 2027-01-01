//! `BetterHurtCam.java`.

use crate::config::bhc_config::BHCConfig;
use crate::ukulib::config_manager::ConfigManager;
use crate::ukulib::java::format_2f;
use crate::ukulib::ukutils::{self, KeyMapping};
use mod_api::{ClientHost, Registrar, Text, text::TextStyle};
use std::sync::Mutex;

/// `KeyMapping.Category.register(Identifier.fromNamespaceAndPath("betterhurtcam", "key"))`.
const CATEGORY: &str = "key.category.betterhurtcam.key";

static TOGGLE: KeyMapping =
    KeyMapping { id: "toggle", name: "key.betterhurtcam.toggle", default_key: "key.keyboard.f8", category: CATEGORY };
static PLUS: KeyMapping =
    KeyMapping { id: "plus", name: "key.betterhurtcam.plus", default_key: "key.keyboard.f7", category: CATEGORY };
static MINUS: KeyMapping =
    KeyMapping { id: "minus", name: "key.betterhurtcam.minus", default_key: "key.keyboard.f6", category: CATEGORY };

/// `manager`: `ConfigManager.createDefault(BHCConfig.class, "betterhurtcam")`.
static MANAGER: Mutex<Option<ConfigManager<BHCConfig>>> = Mutex::new(None);

/// `getManager()`, as a scope: the closure gets the manager, its config read on first use.
pub fn get_manager<R>(f: impl FnOnce(&mut ConfigManager<BHCConfig>) -> R) -> R {
    let mut guard = MANAGER.lock().unwrap_or_else(|e| e.into_inner());
    let manager = guard.get_or_insert_with(|| ConfigManager::create_default("betterhurtcam"));
    f(manager)
}

/// `getManager().getConfig()`, copied out.
pub fn config(host: &dyn ClientHost) -> BHCConfig {
    get_manager(|m| m.get_config(host).clone())
}

pub fn on_initialize(r: &mut dyn Registrar) {
    ukutils::register_toggle_bind(r, &TOGGLE, |client| {
        ukutils::toggle(
            client,
            |c| get_manager(|m| m.get_config(c).is_enabled()),
            |c, b| get_manager(|m| m.get_config(c).set_enabled(b)),
            Text::literal("Hurtcam"),
        );
    });

    ukutils::register_keybinding(r, &PLUS, |client| {
        get_manager(|m| {
            m.get_config(client).modify_multiplier(0.1);
            m.save_config(client);
        });
        if client.local_player().is_some() {
            let _ = client.show_action_bar(get_multiplier_text(client));
        }
    });

    ukutils::register_keybinding(r, &MINUS, |client| {
        get_manager(|m| {
            m.get_config(client).modify_multiplier(-0.1);
            m.save_config(client);
        });
        if client.local_player().is_some() {
            let _ = client.show_action_bar(get_multiplier_text(client));
        }
    });
}

fn get_multiplier_text(host: &dyn ClientHost) -> Text {
    let mult_value = format_2f(config(host).get_multiplier());
    let mut style = TextStyle::default();
    style.bold = Some(true);
    style.color = Some("dark_aqua".to_owned());
    let mult_text = Text::literal(mult_value).with_style(style);
    Text::literal("Hurtcam multiplier modified to ").append(mult_text)
}
