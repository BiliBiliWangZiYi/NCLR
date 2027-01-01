// SPDX-License-Identifier: GPL-3.0-only
use super::Game;
use serde_json::{Map, Value};
use smooth_scrolling_core::{
    setting_controls::{Control, Field, FIELDS},
    settings::{self, Settings},
};
use std::{cell::Cell, fs, io::{self, Write}, path::Path};

const MOD_ID: &str = "smooth_scrolling";
thread_local! { static READY: Cell<bool> = const { Cell::new(false) }; }

fn entry<'a>(root: &'a Value, group: &str, key: &str) -> &'a Value {
    if group.is_empty() { &root[key] } else { &root[group][key] }
}

fn read(path: &Path) -> io::Result<(Value, Settings)> {
    let root = match fs::read_to_string(path) {
        Ok(source) => serde_json::from_str::<Value>(source.trim_start_matches('\u{feff}'))?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Value::Object(Map::new()),
        Err(error) => return Err(error),
    };
    if !root.is_object() { return Err(io::Error::other("expected a settings object")) }
    let config = Settings::from_values(
        |group, key| entry(&root, group, key).as_f64().map(|value| value as f32),
        |group, key| entry(&root, group, key).as_bool(),
    ).map_err(|settings::UnsupportedFormat(format)| io::Error::other(format!("unsupported config format {format}")))?;
    Ok((root, config))
}

pub fn reload() {
    READY.set(true);
    let file = Game::game_dir().join("config/smoothscroll.json");
    let config = read(&file).map(|(_, config)| config).unwrap_or_else(|error| {
        log::warn!("Smooth Scrolling: {}: {error}", file.display());
        Settings::default()
    });
    settings::publish(config);
}

pub fn ensure_loaded() {
    if !READY.get() { reload(); }
}

pub fn open_page(game: &Game<'_>, index: usize) {
    if game.settings.mods.installed.get(index).is_none_or(|row| row.id != MOD_ID) { return }
    ensure_loaded();
    super::smooth_config_screen::reset();
    let current = settings::current();
    for field in FIELDS {
        let raw = field.host_raw(current);
        let stored = game.stored_setting(MOD_ID, field.key);
        if stored.as_deref() != Some(&raw) && (stored.is_some() || raw != field.host_raw(Settings::default())) {
            game.store_setting(MOD_ID, field.key, &raw);
        }
    }
}

fn assign(root: &mut Value, field: &Field, raw: &str) -> io::Result<()> {
    let value = match field.control {
        Control::Toggle(_) => Value::Bool(raw.parse().map_err(io::Error::other)?),
        Control::Range { max, .. } => {
            let number: f64 = raw.parse().map_err(io::Error::other)?;
            if !(0.0..=max).contains(&number) { return Err(io::Error::other("range value out of bounds")) }
            Value::from(number)
        }
    };
    let group = root.as_object_mut().ok_or_else(|| io::Error::other("invalid root"))?
        .entry(field.group).or_insert_with(|| Value::Object(Map::new()));
    group.as_object_mut().ok_or_else(|| io::Error::other(format!("invalid {} group", field.group)))?
        .insert(field.name.into(), value);
    Ok(())
}

fn save_edits<'a>(file: &Path, edits: impl IntoIterator<Item = (&'a Field, &'a str)>) -> io::Result<()> {
    let (mut root, previous) = read(file)?;
    // Complete the migration before recording 2.7, so untouched legacy values survive.
    if root.get("Format").and_then(Value::as_f64).is_none_or(|format| format < 2.7)
        || root.get("cfgVersion").is_some() {
        for old in FIELDS { assign(&mut root, old, &old.raw(previous))?; }
        if let Some(obj) = root.as_object_mut() { obj.remove("cfgVersion"); }
    }
    root["Format"] = Value::from(2.7);
    for (field, raw) in edits { assign(&mut root, field, raw)?; }
    fs::create_dir_all(file.parent().ok_or_else(|| io::Error::other("missing config directory"))?)?;
    let temp = file.with_extension(format!("{}.{}.tmp", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
    let mut output = fs::OpenOptions::new().create_new(true).write(true).open(&temp)?;
    let result = (|| {
        serde_json::to_writer_pretty(&mut output, &root)?;
        output.write_all(b"\n")?;
        output.sync_all()?;
        drop(output);
        fs::rename(&temp, file)
    })();
    if result.is_err() { let _ = fs::remove_file(temp); }
    result
}

pub fn attach_mod_icon(game: &mut Game<'_>) {
    if let Some(info) = game.settings.mods.info.get_mut(MOD_ID)
        && info.icon.is_none()
    {
        info.icon = Some(std::sync::Arc::from(smooth_scrolling_core::ICON_PNG));
    }
}

pub fn save_draft<'a>(
    game: &Game<'_>,
    values: impl Iterator<Item = (usize, &'a String)>,
) -> io::Result<()> {
    let file = Game::game_dir().join("config/smoothscroll.json");
    let mut edits = values.map(|(index, raw)| (&FIELDS[index], raw.as_str())).peekable();
    if edits.peek().is_none() { return Ok(()) }
    save_edits(&file, edits)?;
    reload();
    let current = settings::current();
    for field in FIELDS {
        let raw = field.host_raw(current);
        let stored = game.stored_setting(MOD_ID, field.key);
        if stored.as_deref() != Some(&raw) && (stored.is_some() || raw != field.host_raw(Settings::default())) {
            game.store_setting(MOD_ID, field.key, &raw);
        }
    }
    Ok(())
}

pub fn changed(game: &Game<'_>, owner: &str, key: &str) {
    if owner != MOD_ID { return }
    let Some(field) = FIELDS.iter().find(|f| f.key == key) else { return };
    let Some(raw) = game.stored_setting(MOD_ID, key) else { return };
    let file = Game::game_dir().join("config/smoothscroll.json");
    let (units, _) = field.display_units();
    let save = if units == 1.0 {
        save_edits(&file, [(field, raw.as_str())])
    } else {
        raw.parse::<f64>().map_err(io::Error::other)
            .and_then(|number| save_edits(&file, [(field, (number / units).to_string().as_str())]))
    };
    match save {
        Ok(()) => reload(),
        Err(error) => {
            log::warn!("Smooth Scrolling: cannot save {}: {error}", file.display());
            game.store_setting(MOD_ID, key, &field.host_raw(settings::current()));
        }
    }
}
