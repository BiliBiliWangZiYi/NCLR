//! ukulib's `TomlConfigSerializer` (MPL-2.0, uku3lig/ukulib 2.2.1): the config class as
//! `config/<name>.toml`, written with toml4j's `TomlWriter` and read with its `Toml`.
//!
//! toml4j maps fields by reflection; here a config type lists its fields through
//! [`TomlFields`] in declaration order, which is the order `TomlWriter` writes them in.

use mod_api::{ClientHost, ConfigPath};

/// A value as toml4j writes it for this mod's field types.
#[derive(Clone, Debug, PartialEq)]
pub enum TomlValue {
    Bool(bool),
    Float(f64),
    Str(String),
}

impl TomlValue {
    /// `TomlWriter`'s `ValueWriter`s: booleans and numbers by `toString()`, strings quoted.
    fn write(&self) -> String {
        match self {
            TomlValue::Bool(b) => b.to_string(),
            TomlValue::Float(f) => super::java::double_to_string(*f),
            TomlValue::Str(s) => {
                let mut out = String::from("\"");
                for c in s.chars() {
                    match c {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        '\n' => out.push_str("\\n"),
                        '\t' => out.push_str("\\t"),
                        '\r' => out.push_str("\\r"),
                        c => out.push(c),
                    }
                }
                out.push('"');
                out
            }
        }
    }
}

/// What reflection gives toml4j: the fields in order, and setting one from a parsed value.
pub trait TomlFields: Sized {
    /// `ReflectionUtils.newInstance(configClass)`: the field initialisers.
    fn make_default() -> Self;
    fn fields(&self) -> Vec<(&'static str, TomlValue)>;
    /// Sets field `key`; Err for a value of the wrong type (Gson's `JsonSyntaxException`).
    fn set(&mut self, key: &str, value: TomlValue) -> Result<(), ()>;
}

pub struct TomlConfigSerializer {
    file: String,
}

impl TomlConfigSerializer {
    pub fn new(name: &str) -> Self {
        Self { file: format!("{name}.toml") }
    }

    fn path(&self) -> Option<ConfigPath> {
        ConfigPath::new(&self.file).ok()
    }

    pub fn deserialize<T: TomlFields>(&self, host: &dyn ClientHost) -> T {
        let files = host.config_files();
        let bytes = self.path().and_then(|p| files.read(&p).ok());
        let Some(bytes) = bytes else {
            // Not a regular file: write and use the default.
            let default = T::make_default();
            self.serialize(host, &default);
            return default;
        };
        match String::from_utf8(bytes).map_err(|_| ()).and_then(|text| read::<T>(&text)) {
            Ok(config) => config,
            Err(()) => {
                eprintln!("[betterhurtcam] A corrupted configuration file was found, overwriting it with the default config");
                let default = T::make_default();
                self.serialize(host, &default);
                default
            }
        }
    }

    pub fn serialize<T: TomlFields>(&self, host: &dyn ClientHost, config: &T) {
        let Some(path) = self.path() else { return };
        if let Err(e) = host.config_files().write(&path, write(config).as_bytes()) {
            eprintln!("[betterhurtcam] Could not write config: {e:?}");
        }
    }

    pub fn make_default<T: TomlFields>(&self) -> T {
        T::make_default()
    }
}

/// `new TomlWriter().write(config, file)`: one `key = value` line per field.
pub fn write<T: TomlFields>(config: &T) -> String {
    let mut out = String::new();
    for (key, value) in config.fields() {
        out.push_str(key);
        out.push_str(" = ");
        out.push_str(&value.write());
        out.push('\n');
    }
    out
}

/// `new Toml().read(file).to(configClass)` for a flat file of keys: missing keys keep the
/// field's initial value, unknown keys are ignored, a syntax error is Err.
pub fn read<T: TomlFields>(text: &str) -> Result<T, ()> {
    let mut config = T::make_default();
    for raw in text.lines() {
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            // A table: not part of a flat config class; toml4j would ignore it for these fields.
            continue;
        }
        let (key, value) = line.split_once('=').ok_or(())?;
        let key = key.trim().trim_matches('"');
        let value = parse_value(value.trim())?;
        if config.fields().iter().any(|(k, _)| *k == key) {
            config.set(key, value)?;
        }
    }
    Ok(config)
}

fn strip_comment(line: &str) -> &str {
    let mut in_str = false;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        match c {
            '\\' if in_str && !escaped => {
                escaped = true;
                continue;
            }
            '"' if !escaped => in_str = !in_str,
            '#' if !in_str => return &line[..i],
            _ => {}
        }
        escaped = false;
    }
    line
}

fn parse_value(v: &str) -> Result<TomlValue, ()> {
    match v {
        "true" => return Ok(TomlValue::Bool(true)),
        "false" => return Ok(TomlValue::Bool(false)),
        _ => {}
    }
    if let Some(inner) = v.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next().ok_or(())? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    _ => return Err(()),
                }
            } else {
                out.push(c);
            }
        }
        return Ok(TomlValue::Str(out));
    }
    if let Some(inner) = v.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return Ok(TomlValue::Str(inner.to_string()));
    }
    let cleaned = v.replace('_', "");
    cleaned.parse::<f64>().map(TomlValue::Float).map_err(|_| ())
}
