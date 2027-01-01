//! The parts of ukulib's `Ukutils` and `MixinMinecraft` (MPL-2.0, uku3lig/ukulib 2.2.1) this
//! mod uses: key mappings with an action run on each press, and toggle binds.

use mod_api::{ClientHost, KeyRegistration, Registrar, Text, text::TextStyle};
use std::sync::Mutex;

/// A `KeyMapping` as Horizon registers it: the id the mod's clicks are read by, the
/// translation key, the default key and the category's translation key.
pub struct KeyMapping {
    pub id: &'static str,
    pub name: &'static str,
    pub default_key: &'static str,
    pub category: &'static str,
}

pub type Action = fn(&mut dyn ClientHost);

/// `Ukutils.keybindings`: the key mappings and their actions.
static KEYBINDINGS: Mutex<Vec<(&'static KeyMapping, Action)>> = Mutex::new(Vec::new());

fn style(color: &str) -> TextStyle {
    let mut s = TextStyle::default();
    s.bold = Some(true);
    s.color = Some(color.to_owned());
    s
}

/// `CommonComponents.OPTION_ON.copy().withStyle(BOLD, GREEN)`.
fn on() -> Text {
    Text::translate("options.on", Vec::new()).with_style(style("green"))
}

/// `CommonComponents.OPTION_OFF.copy().withStyle(BOLD, RED)`.
fn off() -> Text {
    Text::translate("options.off", Vec::new()).with_style(style("red"))
}

/// `registerKeybinding(keyMapping, action)`: `PlatformUkutils.registerKeyBindingInternal` is
/// Fabric's `KeyMappingHelper.registerKeyMapping`, which is Horizon's `register_key_mapping`.
pub fn register_keybinding(r: &mut dyn Registrar, key_mapping: &'static KeyMapping, action: Action) {
    r.register_key_mapping(
        KeyRegistration::new(key_mapping.id, key_mapping.default_key)
            .label(key_mapping.name)
            .category(key_mapping.category),
    );
    let mut map = KEYBINDINGS.lock().unwrap_or_else(|e| e.into_inner());
    map.retain(|(k, _)| k.id != key_mapping.id);
    map.push((key_mapping, action));
}

/// `registerToggleBind(keyBinding, getter, setter, message)`: the action flips the value and
/// tells the player `message + " " + ON/OFF`.
pub fn register_toggle_bind(r: &mut dyn Registrar, key_binding: &'static KeyMapping, action: Action) {
    register_keybinding(r, key_binding, action);
}

/// The body of the toggle action `registerToggleBind` builds, for the getter and setter the
/// caller passes.
pub fn toggle(
    client: &mut dyn ClientHost,
    getter: impl FnOnce(&mut dyn ClientHost) -> bool,
    setter: impl FnOnce(&mut dyn ClientHost, bool),
    message: Text,
) {
    let new_value = !getter(client);
    setter(client, new_value);
    if client.local_player().is_some() {
        let _ = client.show_action_bar(message.append(Text::literal(" ")).append(if new_value { on() } else { off() }));
    }
}

/// `MixinMinecraft.processKeybindings`, at the end of `Minecraft.tick`: each mapping's action
/// once per press.
pub fn process_keybindings(client: &mut dyn ClientHost, mod_id: &str) {
    let bindings: Vec<(&'static KeyMapping, Action)> =
        KEYBINDINGS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for (bind, action) in bindings {
        while client.consume_click(mod_id, bind.id) {
            action(client);
        }
    }
}
