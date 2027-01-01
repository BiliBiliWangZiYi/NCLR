// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of
// the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Translated from Puzzles Lib's config system (`fuzs.puzzleslib.common.api.config.v3`: `ConfigHolder`,
// `ConfigCore`, `@Config`, `ConfigDataSet`; Fuzss, MPL-2.0), which on Fabric stores each config with
// Forge Config API Port as `config/<mod id>-client.toml` / `-server.toml` and shows it through
// Mod Menu's config screen.
//
// Horizon counterparts used:
// - the TOML file: `Host::config_files()` (the mod's own files in the game's `config/` folder,
//   "as Fabric and NeoForge mods keep theirs"), same file name, sections, keys, comments and value
//   spelling as Forge Config API Port writes;
// - the config screen: Horizon's Options > Mods > <mod> > Config page (`Registrar::register_setting`),
//   kept in step with the file both ways.
//
// A Java mod's `ClientConfig` / `ServerConfig` class becomes a `ConfigSpec`: one `Entry` per
// `@Config` field, with the same section, key, default, comment and range.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{ConfigPath, Host, Registrar, SettingSpec};

/// `ModConfig.Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigType {
    /// `ModConfig.Type.COMMON`, `<mod id>-common.toml`.
    Common,
    Client,
    Server,
}

impl ConfigType {
    fn suffix(self) -> &'static str {
        match self {
            ConfigType::Common => "common",
            ConfigType::Client => "client",
            ConfigType::Server => "server",
        }
    }
}

/// A config value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Double(f64),
    /// An enum constant's ordinal.
    Enum(usize),
    List(Vec<String>),
}

/// An unannotated `int`'s range.
pub const INT_ANY: (i64, i64) = (i32::MIN as i64, i32::MAX as i64);

/// What kind of value an entry holds, with its bounds.
#[derive(Clone, Debug)]
pub enum Kind {
    Bool,
    /// `@Config.IntRange`; `i32::MIN..=i32::MAX` when unannotated (see [`INT_ANY`]).
    Int { min: i64, max: i64 },
    /// `@Config.DoubleRange`.
    Double { min: f64, max: f64 },
    /// An enum; `names` are the constants' `name()`s in declaration order.
    Enum { names: &'static [&'static str] },
    /// A `List<String>` (backing a `ConfigDataSet`).
    List,
}

/// One `@Config` field.
#[derive(Clone, Debug)]
pub struct Entry {
    /// `section.key` as in the TOML file, or just `key` for a top-level value.
    pub path: &'static str,
    /// `@Config(description = ...)`, one string per line.
    pub comment: &'static [&'static str],
    pub kind: Kind,
    pub default: Value,
    /// The settings page's slider bounds for a number whose config range is open-ended (Horizon's
    /// sliders need finite ends; the file keeps the config's own range).
    pub slider: Option<(f64, f64)>,
    /// A value defined without Puzzles Lib's `Default Value:` comment line.
    pub no_default_line: bool,
}

impl Entry {
    pub fn new(path: &'static str, comment: &'static [&'static str], kind: Kind, default: Value) -> Self {
        Self { path, comment, kind, default, slider: None, no_default_line: false }
    }

    /// See [`Entry::no_default_line`].
    pub fn no_default_line(mut self) -> Self {
        self.no_default_line = true;
        self
    }

    /// The value's comment as Forge Config API Port holds it: the description, `Default Value:`,
    /// then NeoForge's range or allowed-values lines. One string per `#` line of the file.
    pub fn comment_lines(&self) -> Vec<String> {
        let mut out: Vec<String> = self.comment.iter().map(|l| l.to_string()).collect();
        if !self.no_default_line {
            out.push(format!("Default Value: {}", default_text(self, &self.default)));
        }
        match &self.kind {
            // `defineInRange`: every number has its range lines, the unbounded ones too.
            Kind::Int { min, max } => {
                out.push(format!(" Default: {}", default_text(self, &self.default)));
                out.push(if *max == INT_ANY.1 {
                    format!(" Range: > {min}")
                } else if *min == INT_ANY.0 && *max != INT_ANY.1 {
                    format!(" Range: < {max}")
                } else {
                    format!(" Range: {min} ~ {max}")
                });
            }
            Kind::Double { min, max } if (*min, *max) != (f64::MIN, f64::MAX) => {
                out.push(format!(" Default: {}", default_text(self, &self.default)));
                out.push(format!(" Range: {} ~ {}", fmt_double(*min), fmt_double(*max)));
            }
            Kind::Enum { names } => out.push(format!("Allowed Values: {}", names.join(", "))),
            _ => {}
        }
        out
    }

    /// See [`Entry::slider`].
    pub fn slider(mut self, min: f64, max: f64) -> Self {
        self.slider = Some((min, max));
        self
    }

    fn section(&self) -> Option<&'static str> {
        self.path.rsplit_once('.').map(|(s, _)| s)
    }

    fn key(&self) -> &'static str {
        self.path.rsplit_once('.').map_or(self.path, |(_, k)| k)
    }
}

/// A `ConfigCore` class: every entry of one config file.
#[derive(Clone, Debug)]
pub struct ConfigSpec {
    pub config_type: ConfigType,
    pub entries: Vec<Entry>,
}

/// `ConfigHolder`: the mod's client and server configs, read and written as their TOML files and
/// shown on the mod's settings page.
pub struct ConfigHolder {
    mod_id: &'static str,
    specs: Vec<ConfigSpec>,
    values: Mutex<HashMap<&'static str, Value>>,
    /// Per config type: the text last read from or written to its file; `None` until first read.
    files: Mutex<HashMap<&'static str, String>>,
    section_comments: &'static [(&'static str, &'static str)],
    own_screen: bool,
}

/// The settings-page key of an entry: the TOML path, which already fits Horizon's key rules.
fn setting_key(entry: &Entry) -> &'static str {
    entry.path
}

/// How Forge Config Screens titles an entry: its key, words capitalised.
pub fn title_case(key: &str) -> String {
    key.split(['_', '.'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl ConfigHolder {
    pub fn new(mod_id: &'static str, specs: Vec<ConfigSpec>) -> Self {
        let mut values = HashMap::new();
        for spec in &specs {
            for entry in &spec.entries {
                values.insert(entry.path, entry.default.clone());
            }
        }
        Self { section_comments: &[], own_screen: false, 
            mod_id,
            specs,
            values: Mutex::new(values),
            files: Mutex::new(HashMap::new()),
        }
    }

    fn label_key(&self, entry: &Entry) -> String {
        format!("{}.config.{}", self.mod_id, entry.path)
    }

    fn option_key(&self, entry: &Entry, name: &str) -> String {
        format!("{}.config.{}.{}", self.mod_id, entry.path, name.to_ascii_lowercase())
    }

    fn category_key(&self, entry: &Entry, config_type: ConfigType) -> String {
        format!("{}.config.{}", self.mod_id, entry.section().unwrap_or(config_type.suffix()))
    }

    fn setting_spec(&self, entry: &Entry) -> Option<SettingSpec> {
        let key = setting_key(entry);
        let label = self.label_key(entry);
        let spec = match (&entry.kind, &entry.default) {
            (Kind::Bool, Value::Bool(d)) => SettingSpec::toggle(key, label, *d),
            (Kind::Int { min, max }, Value::Int(d)) => {
                let (lo, hi) = entry.slider.unwrap_or((*min as f64, *max as f64));
                SettingSpec::range(key, label, lo, hi, 1.0, *d as f64)
            }
            (Kind::Double { min, max }, Value::Double(d)) => {
                SettingSpec::range(key, label, *min, *max, ((max - min) / 100.0).max(f64::EPSILON), *d)
            }
            (Kind::Enum { names }, Value::Enum(d)) => SettingSpec::choice(
                key,
                label,
                names.iter().map(|n| self.option_key(entry, n)).collect::<Vec<_>>(),
                *d,
            ),
            _ => return None,
        };
        Some(if entry.comment.is_empty() { spec } else { spec.tooltip(format!("{}.tooltip", self.label_key(entry))) })
    }

    /// `ConfigHolder` registration: every entry that the settings page can show (all but lists),
    /// under a heading per TOML section. Call from `Hooks::register`.
    pub fn register(&self, r: &mut dyn Registrar) {
        if self.own_screen {
            return;
        }
        for spec in &self.specs {
            for entry in &spec.entries {
                let Some(setting) = self.setting_spec(entry) else { continue };
                if r.register_setting(setting).is_ok() {
                    let _ = r.categorize_setting(setting_key(entry), &self.category_key(entry, spec.config_type));
                }
            }
        }
    }

    /// The settings page's text, `en_us`: each entry titled from its key as Forge Config Screens
    /// does, its comment as the tooltip, enum constants titled from their names.
    pub fn translations(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for spec in &self.specs {
            for entry in &spec.entries {
                out.push((self.label_key(entry), title_case(entry.key())));
                if !entry.comment.is_empty() {
                    out.push((format!("{}.tooltip", self.label_key(entry)), entry.comment.join("\n")));
                }
                if let Kind::Enum { names } = entry.kind {
                    for n in names {
                        out.push((self.option_key(entry, n), title_case(n)));
                    }
                }
                let category = self.category_key(entry, spec.config_type);
                let title = title_case(entry.section().unwrap_or(spec.config_type.suffix()));
                if !out.iter().any(|(k, _)| *k == category) {
                    out.push((category, title));
                }
            }
        }
        out
    }

    fn file_path(&self, config_type: ConfigType) -> Option<ConfigPath> {
        ConfigPath::new(&format!("{}-{}.toml", self.mod_id, config_type.suffix())).ok()
    }

    /// Keeps the values, the settings page and the TOML files in step. Call every tick on each
    /// side. The first call reads each file that exists and puts its values on the settings page;
    /// after that the settings page is read, and a file is rewritten whenever its text changes.
    pub fn sync(&self, host: &dyn Host) {
        let files = host.config_files();
        for spec in &self.specs {
            let suffix = spec.config_type.suffix();
            let first = !self.files.lock().unwrap().contains_key(suffix);
            if first {
                let read = self
                    .file_path(spec.config_type)
                    .and_then(|p| files.read(&p).ok())
                    .and_then(|b| String::from_utf8(b).ok());
                if let Some(text) = &read {
                    let parsed = parse_toml(text);
                    let mut values = self.values.lock().unwrap();
                    for entry in &spec.entries {
                        if let Some(value) = parsed.get(entry.path).and_then(|raw| from_toml(entry, raw)) {
                            if !self.own_screen
                                && let Some(setting) = self.setting_spec(entry)
                                && let Some(stored) = setting.store(to_setting_value(&value))
                            {
                                host.set_setting(self.mod_id, setting_key(entry), &stored);
                            }
                            values.insert(entry.path, value);
                        }
                    }
                }
                let missing = read.is_none();
                self.files.lock().unwrap().insert(suffix, read.unwrap_or_default());
                // Forge Config API Port writes a config that isn't there yet.
                if self.own_screen && missing {
                    self.save(host, spec.config_type);
                }
            }
            if self.own_screen {
                continue;
            }
            // The settings page is the source of truth after the first read.
            {
                let mut values = self.values.lock().unwrap();
                for entry in &spec.entries {
                    let Some(setting) = self.setting_spec(entry) else { continue };
                    let stored = host.setting(self.mod_id, setting_key(entry));
                    // A file value outside the slider stays as the file has it until the slider moves.
                    let value = from_setting_value(entry, setting.read(stored.as_deref()));
                    if stored.is_some() || !values.contains_key(entry.path) {
                        values.insert(entry.path, value);
                    }
                }
            }
            let text = self.render(spec);
            let changed = self.files.lock().unwrap().get(suffix) != Some(&text);
            if changed && let Some(path) = self.file_path(spec.config_type) {
                if files.write(&path, text.as_bytes()).is_ok() {
                    self.files.lock().unwrap().insert(suffix, text);
                }
            }
        }
    }

    /// The file as Forge Config API Port writes it: sections in first-use order, a tab before
    /// every line inside one, `#` comments, then `#Range:` / `#Allowed Values:` lines.
    fn render(&self, spec: &ConfigSpec) -> String {
        let values = self.values.lock().unwrap();
        // Every section with its parents, in the order first used.
        let mut sections: Vec<&str> = Vec::new();
        for entry in &spec.entries {
            let Some(section) = entry.section() else { continue };
            for end in section.match_indices('.').map(|(i, _)| i).chain([section.len()]) {
                if !sections.contains(&&section[..end]) {
                    sections.push(&section[..end]);
                }
            }
        }
        let mut out = String::new();
        self.render_section(spec, &values, &sections, "", &mut out);
        out
    }

    /// One section's values, then its subsections, as NightConfig writes them.
    fn render_section(
        &self,
        spec: &ConfigSpec,
        values: &HashMap<&'static str, Value>,
        sections: &[&str],
        section: &str,
        out: &mut String,
    ) {
        let depth = if section.is_empty() { 0 } else { section.split('.').count() };
        let indent = "\t".repeat(depth);
        for entry in spec.entries.iter().filter(|e| e.section().unwrap_or("") == section) {
            for line in entry.comment_lines() {
                out.push_str(&format!("{indent}#{line}\n"));
            }
            let value = values.get(entry.path).unwrap_or(&entry.default);
            out.push_str(&format!("{indent}{} = {}\n", entry.key(), to_toml(entry, value)));
        }
        for child in sections.iter().filter(|c| c.rsplit_once('.').map_or("", |(p, _)| p) == section) {
            if !out.is_empty() {
                out.push('\n');
            }
            if let Some(c) = self.section_comment(child) {
                out.push_str(&format!("{indent}#{c}\n"));
            }
            out.push_str(&format!("{indent}[{child}]\n"));
            self.render_section(spec, values, sections, child, out);
        }
    }

    /// The mod has its own config screen (`configscreen`): no settings-page rows, and the TOML file
    /// alone holds the values. Without this the settings page overwrites what the screen changes.
    pub fn with_own_screen(mut self) -> Self {
        self.own_screen = true;
        self
    }

    /// `@Config(description = ...)` of a nested category, by section name.
    pub fn with_section_comments(mut self, comments: &'static [(&'static str, &'static str)]) -> Self {
        self.section_comments = comments;
        self
    }

    pub fn section_comment(&self, section: &str) -> Option<&'static str> {
        self.section_comments.iter().find(|(s, _)| *s == section).map(|(_, c)| *c)
    }

    /// The specs, in registration order, for the config screen.
    pub fn specs(&self) -> &[ConfigSpec] {
        &self.specs
    }

    /// `<mod id>-client.toml` / `-server.toml`.
    pub fn file_name(&self, config_type: ConfigType) -> String {
        format!("{}-{}.toml", self.mod_id, config_type.suffix())
    }

    /// A value by its `section.key`.
    pub fn get(&self, path: &str) -> Value {
        self.value(path)
    }

    /// `ConfigValue.set`: in memory until [`ConfigHolder::save`].
    pub fn set(&self, path: &'static str, value: Value) {
        self.values.lock().unwrap().insert(path, value);
    }

    /// `ModConfigSpec.save()`: writes the config's file, keeping its layout and comments; only the
    /// lines of changed values differ.
    pub fn save(&self, host: &dyn Host, config_type: ConfigType) {
        let Some(spec) = self.specs.iter().find(|s| s.config_type == config_type) else { return };
        let Some(path) = self.file_path(config_type) else { return };
        let files = host.config_files();
        let old = files.read(&path).ok().and_then(|b| String::from_utf8(b).ok());
        let text = old.and_then(|t| self.patch(spec, &t)).unwrap_or_else(|| self.render(spec));
        if files.write(&path, text.as_bytes()).is_ok() {
            self.files.lock().unwrap().insert(config_type.suffix(), text);
        }
    }

    /// `text` with the changed values' lines rewritten; `None` when a value is missing from it.
    fn patch(&self, spec: &ConfigSpec, text: &str) -> Option<String> {
        let values = self.values.lock().unwrap();
        let mut section = String::new();
        let mut seen = 0;
        let mut out = String::with_capacity(text.len());
        for line in text.split_inclusive('\n') {
            let trimmed = line.trim();
            if let Some(s) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                section = s.trim().to_owned();
            } else if !trimmed.starts_with('#')
                && let Some((key, raw)) = trimmed.split_once('=')
            {
                let key = key.trim();
                let full = if section.is_empty() { key.to_owned() } else { format!("{section}.{key}") };
                if let Some(entry) = spec.entries.iter().find(|e| e.path == full) {
                    seen += 1;
                    let value = values.get(entry.path).unwrap_or(&entry.default);
                    if from_toml(entry, raw).as_ref() != Some(value) {
                        let indent = &line[..line.len() - line.trim_start().len()];
                        let end = &line[line.trim_end().len()..];
                        out.push_str(&format!("{indent}{key} = {}{end}", to_toml(entry, value)));
                        continue;
                    }
                }
            }
            out.push_str(line);
        }
        (seen == spec.entries.len()).then_some(out)
    }

    fn value(&self, path: &str) -> Value {
        self.values.lock().unwrap().get(path).cloned().unwrap_or(Value::Bool(false))
    }

    pub fn get_bool(&self, path: &str) -> bool {
        matches!(self.value(path), Value::Bool(true))
    }

    pub fn get_int(&self, path: &str) -> i32 {
        match self.value(path) {
            Value::Int(v) => v as i32,
            _ => 0,
        }
    }

    pub fn get_double(&self, path: &str) -> f64 {
        match self.value(path) {
            Value::Double(v) => v,
            _ => 0.0,
        }
    }

    /// An enum value's ordinal.
    pub fn get_enum(&self, path: &str) -> usize {
        match self.value(path) {
            Value::Enum(v) => v,
            _ => 0,
        }
    }

    pub fn get_list(&self, path: &str) -> Vec<String> {
        match self.value(path) {
            Value::List(v) => v,
            _ => Vec::new(),
        }
    }
}

fn default_text(entry: &Entry, value: &Value) -> String {
    match value {
        Value::Enum(_) => to_toml(entry, value).trim_matches('"').to_owned(),
        Value::List(l) => format!("[{}]", l.join(", ")),
        _ => to_toml(entry, value),
    }
}

pub fn fmt_double(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 { format!("{v:.1}") } else { v.to_string() }
}

fn to_toml(entry: &Entry, value: &Value) -> String {
    match (value, &entry.kind) {
        (Value::Bool(b), _) => b.to_string(),
        (Value::Int(i), _) => i.to_string(),
        (Value::Double(d), _) => fmt_double(*d),
        (Value::Enum(i), Kind::Enum { names }) => format!("\"{}\"", names.get(*i).copied().unwrap_or("")),
        (Value::Enum(i), _) => i.to_string(),
        (Value::List(l), _) => {
            format!("[{}]", l.iter().map(|s| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))).collect::<Vec<_>>().join(", "))
        }
    }
}

fn to_setting_value(value: &Value) -> mod_api::SettingValue {
    match value {
        Value::Bool(b) => mod_api::SettingValue::Toggle(*b),
        Value::Int(i) => mod_api::SettingValue::Range(*i as f64),
        Value::Double(d) => mod_api::SettingValue::Range(*d),
        Value::Enum(i) => mod_api::SettingValue::Choice(*i),
        Value::List(_) => mod_api::SettingValue::Toggle(false),
    }
}

fn from_setting_value(entry: &Entry, value: mod_api::SettingValue) -> Value {
    match (&entry.kind, value) {
        (Kind::Bool, mod_api::SettingValue::Toggle(b)) => Value::Bool(b),
        (Kind::Int { .. }, mod_api::SettingValue::Range(v)) => Value::Int(v.round() as i64),
        (Kind::Double { .. }, mod_api::SettingValue::Range(v)) => Value::Double(v),
        (Kind::Enum { .. }, mod_api::SettingValue::Choice(i)) => Value::Enum(i),
        _ => entry.default.clone(),
    }
}

/// A raw TOML value as text, parsed for `entry`; `None` (keep the default) when it doesn't fit,
/// as Forge Config API Port corrects an invalid value to the default.
fn from_toml(entry: &Entry, raw: &str) -> Option<Value> {
    let raw = raw.trim();
    let unquote = |s: &str| -> Option<String> {
        let s = s.trim();
        s.strip_prefix('"').and_then(|s| s.strip_suffix('"')).map(|s| s.replace("\\\"", "\"").replace("\\\\", "\\"))
    };
    match &entry.kind {
        Kind::Bool => raw.parse::<bool>().ok().map(Value::Bool),
        Kind::Int { min, max } => raw.parse::<i64>().ok().filter(|v| (*min..=*max).contains(v)).map(Value::Int),
        Kind::Double { min, max } => raw.parse::<f64>().ok().filter(|v| (*min..=*max).contains(v)).map(Value::Double),
        Kind::Enum { names } => {
            let name = unquote(raw)?;
            names.iter().position(|n| *n == name).map(Value::Enum)
        }
        Kind::List => {
            let inner = raw.strip_prefix('[')?.strip_suffix(']')?.trim();
            if inner.is_empty() {
                return Some(Value::List(Vec::new()));
            }
            inner.split(',').map(unquote).collect::<Option<Vec<_>>>().map(Value::List)
        }
    }
}

/// `section.key -> raw value text` for the simple TOML Forge Config API Port writes.
fn parse_toml(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut section = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(s) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = s.trim().to_owned();
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let path = if section.is_empty() { k.trim().to_owned() } else { format!("{section}.{}", k.trim()) };
            out.insert(path, v.trim().to_owned());
        }
    }
    out
}

/// `ConfigDataSet<Item>` built from a `hidden_items`-style list: `namespace:path` ids (namespace
/// defaults to `minecraft`), `#namespace:path` tags, `*` wildcards, and `!` exclusions.
pub struct ConfigDataSet {
    include: Vec<Pattern>,
    exclude: Vec<Pattern>,
}

enum Pattern {
    Id(String),
    Tag(String),
}

fn normalize(id: &str) -> String {
    if id.contains(':') { id.to_owned() } else { format!("minecraft:{id}") }
}

fn wildcard(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == text;
    }
    let mut rest = text;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            let Some(r) = rest.strip_prefix(part) else { return false };
            rest = r;
        } else if i == parts.len() - 1 {
            return rest.ends_with(part);
        } else if let Some(at) = rest.find(part) {
            rest = &rest[at + part.len()..];
        } else {
            return false;
        }
    }
    true
}

impl ConfigDataSet {
    /// `ConfigDataSet.from(registry, values)`.
    pub fn from(values: &[String]) -> Self {
        let mut include = Vec::new();
        let mut exclude = Vec::new();
        for v in values {
            let v = v.trim();
            let (list, v) = match v.strip_prefix('!') {
                Some(v) => (&mut exclude, v),
                None => (&mut include, v),
            };
            list.push(match v.strip_prefix('#') {
                Some(tag) => Pattern::Tag(normalize(tag)),
                None => Pattern::Id(normalize(v)),
            });
        }
        Self { include, exclude }
    }

    fn matches(pattern: &Pattern, host: &dyn Host, registry: &str, id: &str) -> bool {
        match pattern {
            Pattern::Id(p) => wildcard(p, id),
            Pattern::Tag(tag) => {
                let Ok(registry) = mod_api::Identifier::parse(registry) else { return false };
                let Ok(id) = mod_api::Identifier::parse(id) else { return false };
                let entry = mod_api::RegistryEntry::new(registry, id);
                host.registry_entry_in_tag(&entry, tag).unwrap_or(false)
            }
        }
    }

    /// `contains(value)` for the entry `id` of `registry` (`minecraft:item`).
    pub fn contains(&self, host: &dyn Host, registry: &str, id: &str) -> bool {
        self.include.iter().any(|p| Self::matches(p, host, registry, id))
            && !self.exclude.iter().any(|p| Self::matches(p, host, registry, id))
    }
}
