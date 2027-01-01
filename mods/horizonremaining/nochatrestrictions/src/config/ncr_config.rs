//! `NCRConfig.java`: `config/NoChatRestrictions.json`, read once with the defaults filled in, logged and
//! written back (Gson pretty printing), exactly like `loadConfig`.
//!
//! The file is opened with `std::fs` in the game folder (the working directory) because Horizon's
//! `config_files()` only serves files named after the mod id (`nochatrestrictions.*`, ids are lowercase),
//! never `NoChatRestrictions.json`. Like Java's `getInstance()`, the first use loads it.

use std::path::PathBuf;
use std::sync::OnceLock;

use crate::core::ncr_core::LOGGER;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NCRConfig {
    pub enable_mod: bool,
    pub allow_telemetry: bool,
    pub allow_profanity_filter: bool,
}

static INSTANCE: OnceLock<NCRConfig> = OnceLock::new();

const FILE_NAME: &str = "NoChatRestrictions.json";

impl NCRConfig {
    fn get_default() -> NCRConfig {
        NCRConfig { enable_mod: true, allow_telemetry: false, allow_profanity_filter: false }
    }

    /// `getInstance`: loads on first use.
    pub fn get_instance() -> NCRConfig {
        *INSTANCE.get_or_init(|| Self::load_config(FILE_NAME))
    }

    /// `loadConfig`.
    fn load_config(file_name: &str) -> NCRConfig {
        LOGGER.debug(&format!("Reading config file {file_name}..."));
        let config = match read_file(file_name) {
            Ok(config) => config.unwrap_or_else(Self::get_default),
            Err(file) => {
                // Java throws a RuntimeException here; Horizon keeps the corrupt file untouched
                // and runs with the defaults.
                LOGGER.fatal(&format!("Could not read config file: {file}"));
                LOGGER.fatal(
                    "This likely indicates the file is corrupted. You can try deleting it to fix this problem.",
                );
                return Self::get_default();
            }
        };

        LOGGER.info(&format!("Mod Enabled: {}", config.enable_mod));
        LOGGER.info(&format!("Telemetry Allowed: {}", config.allow_telemetry));
        LOGGER.info(&format!("Profanity Filter Allowed: {}", config.allow_profanity_filter));

        LOGGER.debug(&format!("Writing config file {file_name} back to disk..."));
        write_file(file_name, &config);
        config
    }
}

/// `getConfigFile`: `<game folder>/config/<file>`.
fn get_config_file(file_name: &str) -> PathBuf {
    PathBuf::from("config").join(file_name)
}

/// `readFile`: `Ok(None)` when the file is missing, `Err(path)` when it can't be parsed. The file's
/// entries override the defaults; keys outside the record are ignored (Gson).
fn read_file(file_name: &str) -> Result<Option<NCRConfig>, String> {
    let file = get_config_file(file_name);
    if !file.is_file() {
        return Ok(None);
    }
    let shown = file.display().to_string();
    let bytes = std::fs::read(&file).map_err(|_| shown.clone())?;
    let text = String::from_utf8(bytes).map_err(|_| shown.clone())?;
    let entries = parse_object(&text).ok_or_else(|| shown.clone())?;
    let mut config = NCRConfig::get_default();
    for (key, value) in entries {
        let slot = match key.as_str() {
            "enableMod" => &mut config.enable_mod,
            "allowTelemetry" => &mut config.allow_telemetry,
            "allowProfanityFilter" => &mut config.allow_profanity_filter,
            _ => continue,
        };
        match value {
            Json::Bool(b) => *slot = b,
            // Gson turns the strings "true"/"false" into a boolean; anything else is a parse error.
            Json::Str(s) if s.eq_ignore_ascii_case("true") => *slot = true,
            Json::Str(s) if s.eq_ignore_ascii_case("false") => *slot = false,
            _ => return Err(shown),
        }
    }
    Ok(Some(config))
}

/// `writeFile`: `GSON.toJson(config)` with pretty printing (two spaces, no trailing newline).
fn write_file(file_name: &str, config: &NCRConfig) {
    let file = get_config_file(file_name);
    let text = format!(
        "{{\n  \"enableMod\": {},\n  \"allowTelemetry\": {},\n  \"allowProfanityFilter\": {}\n}}",
        config.enable_mod, config.allow_telemetry, config.allow_profanity_filter
    );
    let written = file
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&file, text));
    if let Err(e) = written {
        LOGGER.fatal(&format!("Could not write config file: {}", file.display()));
        LOGGER.fatal(&format!("Full stacktrace below: {e}"));
    }
}

#[derive(Debug, PartialEq)]
enum Json {
    Bool(bool),
    Str(String),
    Other,
}

/// The top-level entries of a JSON object (`JsonParser.parseReader(..).getAsJsonObject()`), or
/// `None` when the text isn't one. Values that aren't booleans or strings are `Json::Other`.
fn parse_object(text: &str) -> Option<Vec<(String, Json)>> {
    let mut p = Parser { s: text.as_bytes(), i: 0 };
    p.ws();
    p.eat(b'{')?;
    let mut out = Vec::new();
    p.ws();
    if p.peek() == Some(b'}') {
        p.i += 1;
    } else {
        loop {
            p.ws();
            let key = p.string()?;
            p.ws();
            p.eat(b':')?;
            p.ws();
            let value = p.value()?;
            out.push((key, value));
            p.ws();
            match p.next()? {
                b',' => continue,
                b'}' => break,
                _ => return None,
            }
        }
    }
    p.ws();
    (p.i == p.s.len()).then_some(out)
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }
    fn next(&mut self) -> Option<u8> {
        let c = self.peek()?;
        self.i += 1;
        Some(c)
    }
    fn eat(&mut self, c: u8) -> Option<()> {
        (self.next()? == c).then_some(())
    }
    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.i += 1;
        }
    }
    fn string(&mut self) -> Option<String> {
        self.eat(b'"')?;
        let mut out = Vec::new();
        loop {
            match self.next()? {
                b'"' => break,
                b'\\' => match self.next()? {
                    b'n' => out.push(b'\n'),
                    b't' => out.push(b'\t'),
                    b'r' => out.push(b'\r'),
                    b'b' => out.push(8),
                    b'f' => out.push(12),
                    b'u' => {
                        let hex = self.s.get(self.i..self.i + 4)?;
                        self.i += 4;
                        let c = char::from_u32(u32::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?)
                            .unwrap_or('\u{fffd}');
                        out.extend(c.to_string().bytes());
                    }
                    c => out.push(c),
                },
                c => out.push(c),
            }
        }
        String::from_utf8(out).ok()
    }
    fn value(&mut self) -> Option<Json> {
        match self.peek()? {
            b'"' => self.string().map(Json::Str),
            b'{' | b'[' => {
                self.skip_nested()?;
                Some(Json::Other)
            }
            _ => {
                let start = self.i;
                while !matches!(self.peek(), None | Some(b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r')) {
                    self.i += 1;
                }
                match &self.s[start..self.i] {
                    b"true" => Some(Json::Bool(true)),
                    b"false" => Some(Json::Bool(false)),
                    b"null" => Some(Json::Other),
                    n if !n.is_empty() && n.iter().all(|c| matches!(c, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')) => {
                        Some(Json::Other)
                    }
                    _ => None,
                }
            }
        }
    }
    fn skip_nested(&mut self) -> Option<()> {
        let mut depth = 0usize;
        loop {
            match self.peek()? {
                b'"' => {
                    self.string()?;
                    continue;
                }
                b'{' | b'[' => depth += 1,
                b'}' | b']' => depth -= 1,
                _ => {}
            }
            self.i += 1;
            if depth == 0 {
                return Some(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_users_file() {
        let text = "{\n  \"enableMod\": true,\n  \"allowTelemetry\": false,\n  \"allowProfanityFilter\": false\n}";
        let entries = parse_object(text).unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0], ("enableMod".to_string(), Json::Bool(true)));
        assert_eq!(entries[2], ("allowProfanityFilter".to_string(), Json::Bool(false)));
    }

    #[test]
    fn rejects_garbage_and_skips_nested() {
        assert!(parse_object("not json").is_none());
        assert!(parse_object("{\"a\": }").is_none());
        let e = parse_object("{\"x\": {\"y\": [1, 2, {\"z\": \"}\"}]}, \"enableMod\": false}").unwrap();
        assert_eq!(e[1], ("enableMod".to_string(), Json::Bool(false)));
    }
}
