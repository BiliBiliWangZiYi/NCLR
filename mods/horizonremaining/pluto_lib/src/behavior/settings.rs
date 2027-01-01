//! Declared settings: the bridge between the pure settings surface
//! (`pure::settings_api`) and this platform's game (G-H22 — the
//! surface was missing from this crate's vendoring entirely; the
//! pure half is now vendored verbatim from the Sunrise crate, the
//! only edition that carried it).
//!
//! A consumer fills the pure registry from its own register hook like
//! any other PlutoLib registry, then calls
//! `pluto_lib::register_declared(registrar, "<its mod id>")` with the
//! registrar the game lent THAT hook, and forwards the
//! `setting_changed` hook to `pluto_lib::setting_changed`. The
//! registrar step cannot ride this package's own register hook: the
//! game binds every setting to the mod whose registrar registered it
//! (the page the Mods screen draws, the owner the change hook is
//! delivered to), so registering a consumer's settings from here
//! would put them on PlutoLib's page under PlutoLib's name.
//!
//! Reshapes against the Sunrise bridge, each forced by this pin's
//! API shape (horizon-mod-vocab `content/mod_settings.rs`,
//! `host/config.rs`, `hooks/setting_changed.rs`):
//!
//! - No `SettingKey` is issued here: `SettingsRegistrar::
//!   register_setting` returns only `Result<(), SettingError>`.
//!   The bridge records the host spec of every setting it registers
//!   instead ([`SETTING_SPECS`]); the spec is the conversion half of
//!   the pure handle — its `read`/`store` translate between the
//!   game's kept text and the typed value.
//! - The change event carries no value (`SettingChangedEvent {
//!   mod_id, key }`): the new value is read back through the client
//!   host's typed reads (`setting_bool` and siblings), which answer
//!   the calling mod's settings — the hook is delivered only to the
//!   owner and the consumer forwards its own host, so the reads land
//!   on the owner's settings by construction.
//! - Writes publish as text: `Host::set_setting` keeps the value
//!   `SettingSpec::store` spells. The raw write does not fire
//!   `setting_changed` (the host doc says so), so — unlike the
//!   Sunrise bridge — no echo bookkeeping is needed: the pure
//!   `Settings::set` already fired `SettingsEvents::CHANGED` when
//!   the mod wrote.
//! - A config screen factory has no registrar counterpart at this
//!   pin (the generated `Registrar` has no config-screen
//!   supertrait): a declared screen stays unconnected here, as
//!   recorded with G-H22. Config files likewise have no registrar
//!   registration on this API and are not drained by
//!   [`register_declared`].

use std::sync::Mutex;

use crate::pure::settings_api::{self, SettingKind, SettingSpec, SettingValue};

/// The host specs of the settings registered through
/// [`register_declared`], by (mod id, key): the bridge's conversion
/// half of each pure `Setting` handle.
static SETTING_SPECS: Mutex<Vec<(String, String, mod_api::SettingSpec)>> = Mutex::new(Vec::new());

/// Writes mods queued through `Settings::set` that the bridge has
/// not published yet. The pure queue is drained into this one
/// whenever a host is lent; an entry is published only while a host
/// lent to its owner is in hand (the host keeps a setting only for
/// the mod whose scope is active), and stays queued otherwise.
static PENDING_WRITES: Mutex<Vec<settings_api::SettingChange>> = Mutex::new(Vec::new());

fn host_setting_spec(spec: &SettingSpec) -> mod_api::SettingSpec {
    let host = match &spec.kind {
        SettingKind::Toggle { default } => mod_api::SettingSpec::toggle(spec.key.clone(), spec.label.clone(), *default),
        SettingKind::Choice { options, default } => mod_api::SettingSpec::choice(spec.key.clone(), spec.label.clone(), options.clone(), *default),
        SettingKind::Range { min, max, step, default } => mod_api::SettingSpec::range(spec.key.clone(), spec.label.clone(), *min, *max, *step, *default),
        SettingKind::Color { default } => mod_api::SettingSpec::color(spec.key.clone(), spec.label.clone(), *default),
    };
    match &spec.tooltip {
        Some(tooltip) => host.tooltip(tooltip.clone()),
        None => host,
    }
}

fn pure_setting_value(mod_id: &str, key: &str, value: mod_api::SettingValue) -> SettingValue {
    match value {
        mod_api::SettingValue::Toggle(on) => SettingValue::Toggle(on),
        mod_api::SettingValue::Choice(index) => SettingValue::Choice(index),
        mod_api::SettingValue::Range(v) => SettingValue::Range(v),
        mod_api::SettingValue::Color(rgb) => SettingValue::Color(rgb),
        // The host's value enum is non-exhaustive; a kind this version
        // does not know reads as the setting's declared default.
        _ => settings_api::default_value_of(mod_id, key).unwrap_or(SettingValue::Toggle(false)),
    }
}

fn host_spec(mod_id: &str, key: &str) -> Option<mod_api::SettingSpec> {
    SETTING_SPECS.lock().ok()?.iter().find(|(owner, name, _)| owner == mod_id && name == key).map(|(_, _, spec)| spec.clone())
}

fn pure_spec(mod_id: &str, key: &str) -> Option<SettingSpec> {
    settings_api::registered_for(mod_id).into_iter().find(|spec| spec.key == key)
}

/// Registers one mod's declared settings with the game, through that
/// mod's own registrar. A consumer calls this from its register
/// hook, after filling the pure registry; PlutoLib's own register
/// hook calls it for `"pluto_lib"`. A spec the game refuses (its
/// `check` failed, or the key is registered already) is skipped: the
/// setting then reads as its default and never appears on the mod's
/// page.
pub fn register_declared(registrar: &mut dyn mod_api::Registrar, mod_id: &str) {
    for spec in settings_api::registered_for(mod_id) {
        let host = host_setting_spec(&spec);
        if registrar.register_setting(host.clone()).is_ok() {
            if let Ok(mut specs) = SETTING_SPECS.lock() {
                specs.retain(|(owner, name, _)| !(owner == &spec.mod_id && name == &spec.key));
                specs.push((spec.mod_id.clone(), spec.key.clone(), host));
            }
        }
    }
    // A declared config screen (settings_api::registered_screen_for)
    // has no registrar counterpart at this pin and stays unconnected;
    // see the module docs and the G-H22 record.
}

/// The `setting_changed` hook body, and the forwarder a consumer's
/// own `setting_changed` hook calls (`pluto_lib::setting_changed`):
/// the game delivers a change only to the setting's owner, so the
/// bridge hears a consumer's changes through the consumer's hook.
/// The new value lands in the pure mirror and
/// `SettingsEvents::CHANGED` fires. The owner's queued writes are
/// published first (except one for the very key that just changed —
/// the player's flip is newer than anything the mod queued).
pub fn setting_changed(host: &mut dyn mod_api::ClientHost, event: &mut mod_api::SettingChangedEvent<'_>) {
    publish_pending(host, event.mod_id, Some(event.key));
    if let Some(value) = read_current(host, event.mod_id, event.key) {
        settings_api::host_value(event.mod_id, event.key, value, true);
    }
    // Fill the owner's remaining mirror entries from the same host
    // while the owner's scope is active: seeding only fills, so a
    // value the game already reported is never overwritten.
    seed_mod(host, event.mod_id);
}

/// A session starts (PlutoLib's own `client_player_logging_in`):
/// fill the settings mirror with the values the game holds, and
/// publish PlutoLib's own queued writes. Reads for other mods go
/// through the host's text read, which answers only for the mod
/// whose scope is active — PlutoLib's own settings are therefore
/// always seeded, and a consumer's are seeded from its own
/// forwarded hooks ([`setting_changed`]) at the latest.
pub fn session_started(host: &mut dyn mod_api::ClientHost) {
    seed_mod(host, "pluto_lib");
    publish_pending(host, "pluto_lib", None);
}

/// Reads one setting's current value through the lent client host:
/// the typed read for its declared kind first (the hook contract's
/// own route), the kept text — parsed by the recorded host spec —
/// when the typed read has nothing. `None` when the setting is not
/// declared in the pure registry (a host-registered setting with no
/// pure handle has no mirror to fill).
fn read_current(host: &dyn mod_api::ClientHost, mod_id: &str, key: &str) -> Option<SettingValue> {
    let spec = pure_spec(mod_id, key)?;
    let typed = match &spec.kind {
        SettingKind::Toggle { .. } => host.setting_bool(key).map(SettingValue::Toggle),
        SettingKind::Choice { .. } => host.setting_choice(key).map(|index| SettingValue::Choice(index as usize)),
        SettingKind::Range { .. } => host.setting_f64(key).map(SettingValue::Range),
        SettingKind::Color { .. } => host.setting_color(key).map(SettingValue::Color),
    };
    if let Some(value) = typed {
        return Some(value);
    }
    let host_spec = host_spec(mod_id, key)?;
    let text = host.setting(mod_id, key)?;
    Some(pure_setting_value(mod_id, key, host_spec.read(Some(&text))))
}

/// Fills every declared setting of one mod from the lent host,
/// silently and only where the mirror holds nothing yet (the pure
/// `host_value` seeding rule).
fn seed_mod(host: &dyn mod_api::ClientHost, mod_id: &str) {
    for spec in settings_api::registered_for(mod_id) {
        if let Some(value) = read_current(host, mod_id, &spec.key) {
            settings_api::host_value(mod_id, &spec.key, value, false);
        }
    }
}

/// Publishes the queued writes of one mod through the lent host.
/// The pure queue is drained into the bridge's own first, so writes
/// of other mods survive for a host of their own; a write whose
/// recorded spec cannot spell its value as kept text is dropped
/// (the Sunrise bridge dropped a write with no issued key the same
/// way).
fn publish_pending(host: &dyn mod_api::ClientHost, mod_id: &str, except_key: Option<&str>) {
    if let Ok(mut pending) = PENDING_WRITES.lock() {
        pending.extend(settings_api::take_pending_writes());
        let mut rest = Vec::new();
        for change in pending.drain(..) {
            if change.mod_id != mod_id || except_key == Some(change.key.as_str()) {
                rest.push(change);
                continue;
            }
            let Some(spec) = host_spec(&change.mod_id, &change.key) else { continue };
            let host_value = match change.value {
                SettingValue::Toggle(on) => mod_api::SettingValue::Toggle(on),
                SettingValue::Choice(index) => mod_api::SettingValue::Choice(index),
                SettingValue::Range(v) => mod_api::SettingValue::Range(v),
                SettingValue::Color(rgb) => mod_api::SettingValue::Color(rgb),
            };
            if let Some(text) = spec.store(host_value) {
                host.set_setting(&change.mod_id, &change.key, &text);
            }
        }
        *pending = rest;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_spec_conversion_keeps_kind_label_and_tooltip() {
        let pure = SettingSpec {
            mod_id: "bridge_test".into(),
            key: "speed".into(),
            label: "bridge_test.setting.speed".into(),
            tooltip: Some("bridge_test.setting.speed.about".into()),
            kind: SettingKind::Range { min: 0.5, max: 4.0, step: 0.5, default: 1.5 },
        };
        let host = host_setting_spec(&pure);
        assert_eq!(host.key, "speed");
        assert_eq!(host.label, "bridge_test.setting.speed");
        assert_eq!(host.tooltip.as_deref(), Some("bridge_test.setting.speed.about"));
        // The recorded spec is the conversion half: kept text round-trips.
        assert_eq!(host.store(mod_api::SettingValue::Range(2.5)).as_deref(), Some("2.5"));
        assert_eq!(host.read(Some("2.5")), mod_api::SettingValue::Range(2.5));
        assert_eq!(host.read(Some("9.0")), mod_api::SettingValue::Range(1.5), "out of range reads as the default");
        assert_eq!(pure_setting_value("bridge_test", "speed", host.read(Some("2.5"))), SettingValue::Range(2.5));
    }

    #[test]
    fn host_spec_conversion_for_a_choice_keeps_its_options() {
        let pure = SettingSpec {
            mod_id: "bridge_test".into(),
            key: "mode".into(),
            label: "l".into(),
            tooltip: None,
            kind: SettingKind::Choice { options: vec!["a".into(), "b".into()], default: 1 },
        };
        let host = host_setting_spec(&pure);
        assert_eq!(host.tooltip, None);
        assert_eq!(host.read(None), mod_api::SettingValue::Choice(1));
        assert_eq!(host.store(mod_api::SettingValue::Choice(0)).as_deref(), Some("0"));
        assert_eq!(host.store(mod_api::SettingValue::Choice(2)), None, "past the options is not kept");
    }
}
