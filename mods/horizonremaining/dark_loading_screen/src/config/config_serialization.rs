// Dark Loading Screen for Horizon: a port of A5b84's Dark Loading Screen (LGPL-3.0-or-later).
// Translated from `io/github/a5b84/darkloadingscreen/config/ConfigSerialization.java` (v1.6.20).
//
// Fabric's `FabricLoader.getConfigDir().resolve("dark-loading-screen.json")` is the same file,
// `config/dark-loading-screen.json` in the game folder (the process's working directory). Horizon's
// `config_files()` only takes `<mod id>.*`, so this is plain `std::fs`. Gson becomes the small
// reader/writer below, which reads and writes the same JSON keys and layout.

use super::config::Config;
use crate::util::pad_start;
use crate::LOGGER_PREFIX;

const CONFIG_PATH: &str = "config/dark-loading-screen.json";

/// `ConfigSerialization.read()` from the file.
pub fn read_file() -> Config {
    match std::fs::read_to_string(CONFIG_PATH) {
        Ok(text) => read(Some(&text)),
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                eprintln!("{LOGGER_PREFIX} Couldn't read config at {CONFIG_PATH}, using default config instead: {e}");
            }
            read(None)
        }
    }
}

/// `ConfigSerialization.read()`, from the file's text: the game reads `config/` for us
/// (`config_loading`), as Fabric's `FileReader` did.
pub fn read(text: Option<&str>) -> Config {
    let Some(text) = text else {
        // FileNotFoundException
        return Config::default_config();
    };
    match ConfigDto::from_json(text) {
        Ok(dto) => dto.to_config(),
        Err(e) => {
            eprintln!(
                "{LOGGER_PREFIX} Couldn't read config at {CONFIG_PATH}, using default config instead: {e}"
            );
            Config::default_config()
        }
    }
}

pub fn write(config: &Config) {
    let dto = ConfigDto::from_config(config);
    let result = std::fs::create_dir_all("config").and_then(|()| std::fs::write(CONFIG_PATH, dto.to_json()));
    if let Err(e) = result {
        eprintln!("{LOGGER_PREFIX} Couldn't write config to {CONFIG_PATH}: {e}");
    }
}

/// `record ConfigDto(...)`.
#[derive(Debug, Default, PartialEq)]
struct ConfigDto {
    background: Option<String>,
    bar: Option<String>,
    bar_background: Option<String>,
    border: Option<String>,
    logo: Option<String>,
    fade_in: f32,
    fade_out: f32,
}

impl ConfigDto {
    fn from_config(config: &Config) -> ConfigDto {
        ConfigDto {
            background: Some(stringify_color(config.background_color)),
            bar: Some(stringify_color(config.bar_color)),
            bar_background: Some(stringify_color(config.bar_background_color)),
            border: Some(stringify_color(config.bar_border_color)),
            logo: Some(stringify_color(config.logo_color)),
            fade_in: config.fade_in_duration,
            fade_out: config.fade_out_duration,
        }
    }

    fn to_config(&self) -> Config {
        let d = Config::default_config();
        Config::new(
            parse_color(self.background.as_deref(), d.background_color),
            parse_color(self.bar.as_deref(), d.bar_color),
            parse_color(self.bar_background.as_deref(), d.bar_background_color),
            parse_color(self.border.as_deref(), d.bar_border_color),
            parse_color(self.logo.as_deref(), d.logo_color),
            self.fade_in,
            self.fade_out,
        )
    }

    /// `Gson.toJson` with pretty printing: two-space indent, fields in record order.
    fn to_json(&self) -> String {
        let mut out = String::from("{\n");
        let mut first = true;
        let mut field = |name: &str, value: String| {
            if !first {
                out.push_str(",\n");
            }
            first = false;
            out.push_str(&format!("  \"{name}\": {value}"));
        };
        // Gson skips null fields by default.
        for (name, value) in [
            ("background", &self.background),
            ("bar", &self.bar),
            ("barBackground", &self.bar_background),
            ("border", &self.border),
            ("logo", &self.logo),
        ] {
            if let Some(v) = value {
                field(name, json_string(v));
            }
        }
        field("fadeIn", gson_float(self.fade_in));
        field("fadeOut", gson_float(self.fade_out));
        out.push_str("\n}");
        out
    }

    /// `Gson.fromJson(reader, ConfigDto.class)`: unknown keys are skipped, missing strings stay
    /// null and missing floats stay 0.
    fn from_json(text: &str) -> Result<ConfigDto, String> {
        let mut dto = ConfigDto::default();
        let mut p = json::Parser::new(text);
        p.skip_ws();
        if p.at_end() {
            // Gson returns null for an empty document; `dto.toConfig()` then throws a
            // NullPointerException, which `read` does not catch. Treat it as a parse error.
            return Err("empty document".into());
        }
        p.expect(b'{')?;
        p.skip_ws();
        if p.peek() == Some(b'}') {
            p.bump();
            return Ok(dto);
        }
        loop {
            p.skip_ws();
            let key = p.string()?;
            p.skip_ws();
            p.expect(b':')?;
            p.skip_ws();
            let value = p.value()?;
            match key.as_str() {
                "background" => dto.background = value.as_string()?,
                "bar" => dto.bar = value.as_string()?,
                "barBackground" => dto.bar_background = value.as_string()?,
                "border" => dto.border = value.as_string()?,
                "logo" => dto.logo = value.as_string()?,
                "fadeIn" => dto.fade_in = value.as_float()?,
                "fadeOut" => dto.fade_out = value.as_float()?,
                _ => {}
            }
            p.skip_ws();
            match p.bump() {
                Some(b',') => continue,
                Some(b'}') => break,
                other => return Err(format!("expected ',' or '}}', found {other:?}")),
            }
        }
        Ok(dto)
    }
}

/// `Util.padStart(Integer.toString(color, 16), 6, '0')`.
fn stringify_color(color: i32) -> String {
    let digits = if color < 0 {
        format!("-{:x}", (color as i64).unsigned_abs())
    } else {
        format!("{color:x}")
    };
    pad_start(&digits, 6, '0')
}

/// `Integer.parseInt(value, 16)`, or `fallback` with a warning.
fn parse_color(value: Option<&str>, fallback: i32) -> i32 {
    let Some(value) = value else {
        return fallback;
    };
    match i32::from_str_radix(value, 16) {
        Ok(color) => color,
        Err(_) => {
            eprintln!("{LOGGER_PREFIX} Failed to parse config color '{value}'");
            fallback
        }
    }
}

fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // Gson escapes HTML characters by default.
            '<' | '>' | '&' | '=' | '\'' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// How Gson writes a `float`: Java's `Float.toString`, which always has a fractional part.
fn gson_float(f: f32) -> String {
    if f.is_finite() && f == f.trunc() && f.abs() < 1e7 {
        format!("{f:.1}")
    } else {
        format!("{f}")
    }
}

/// The subset of JSON Gson accepts for this DTO.
mod json {
    pub enum Value {
        Null,
        Str(String),
        Num(f64),
        Other,
    }

    impl Value {
        pub fn as_string(&self) -> Result<Option<String>, String> {
            match self {
                Value::Null => Ok(None),
                Value::Str(s) => Ok(Some(s.clone())),
                // Gson's lenient string adapter accepts numbers as text.
                Value::Num(n) => Ok(Some(trim_number(*n))),
                Value::Other => Err("expected a string".into()),
            }
        }

        pub fn as_float(&self) -> Result<f32, String> {
            match self {
                Value::Num(n) => Ok(*n as f32),
                Value::Str(s) => s.trim().parse::<f32>().map_err(|e| e.to_string()),
                Value::Null => Ok(0.0),
                Value::Other => Err("expected a number".into()),
            }
        }
    }

    fn trim_number(n: f64) -> String {
        if n == n.trunc() { format!("{}", n as i64) } else { format!("{n}") }
    }

    pub struct Parser<'a> {
        bytes: &'a [u8],
        pos: usize,
    }

    impl<'a> Parser<'a> {
        pub fn new(text: &'a str) -> Self {
            Parser { bytes: text.as_bytes(), pos: 0 }
        }
        pub fn at_end(&self) -> bool {
            self.pos >= self.bytes.len()
        }
        pub fn peek(&self) -> Option<u8> {
            self.bytes.get(self.pos).copied()
        }
        pub fn bump(&mut self) -> Option<u8> {
            let b = self.peek();
            self.pos += 1;
            b
        }
        pub fn skip_ws(&mut self) {
            while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
                self.pos += 1;
            }
        }
        pub fn expect(&mut self, b: u8) -> Result<(), String> {
            match self.bump() {
                Some(c) if c == b => Ok(()),
                other => Err(format!("expected '{}', found {other:?}", b as char)),
            }
        }
        pub fn string(&mut self) -> Result<String, String> {
            self.expect(b'"')?;
            let mut out = Vec::new();
            loop {
                match self.bump() {
                    None => return Err("unterminated string".into()),
                    Some(b'"') => break,
                    Some(b'\\') => match self.bump() {
                        Some(b'"') => out.push(b'"'),
                        Some(b'\\') => out.push(b'\\'),
                        Some(b'/') => out.push(b'/'),
                        Some(b'n') => out.push(b'\n'),
                        Some(b'r') => out.push(b'\r'),
                        Some(b't') => out.push(b'\t'),
                        Some(b'b') => out.push(8),
                        Some(b'f') => out.push(12),
                        Some(b'u') => {
                            let hex = self.bytes.get(self.pos..self.pos + 4).ok_or("bad escape")?;
                            self.pos += 4;
                            let code = u32::from_str_radix(std::str::from_utf8(hex).map_err(|e| e.to_string())?, 16)
                                .map_err(|e| e.to_string())?;
                            let c = char::from_u32(code).unwrap_or('\u{fffd}');
                            let mut buf = [0; 4];
                            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                        }
                        other => return Err(format!("bad escape {other:?}")),
                    },
                    Some(c) => out.push(c),
                }
            }
            String::from_utf8(out).map_err(|e| e.to_string())
        }
        pub fn value(&mut self) -> Result<Value, String> {
            match self.peek() {
                Some(b'"') => Ok(Value::Str(self.string()?)),
                Some(b'n') => self.word("null").map(|_| Value::Null),
                Some(b't') => self.word("true").map(|_| Value::Other),
                Some(b'f') => self.word("false").map(|_| Value::Other),
                Some(b'{') | Some(b'[') => {
                    self.skip_nested()?;
                    Ok(Value::Other)
                }
                Some(_) => {
                    let start = self.pos;
                    while matches!(self.peek(), Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')) {
                        self.pos += 1;
                    }
                    let text = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|e| e.to_string())?;
                    text.parse::<f64>().map(Value::Num).map_err(|e| format!("bad number {text:?}: {e}"))
                }
                None => Err("unexpected end".into()),
            }
        }
        fn word(&mut self, w: &str) -> Result<(), String> {
            if self.bytes[self.pos..].starts_with(w.as_bytes()) {
                self.pos += w.len();
                Ok(())
            } else {
                Err(format!("expected {w}"))
            }
        }
        fn skip_nested(&mut self) -> Result<(), String> {
            let mut depth = 0usize;
            loop {
                match self.peek() {
                    None => return Err("unterminated value".into()),
                    Some(b'"') => {
                        self.string()?;
                        continue;
                    }
                    Some(b'{' | b'[') => depth += 1,
                    Some(b'}' | b']') => {
                        depth -= 1;
                        if depth == 0 {
                            self.pos += 1;
                            return Ok(());
                        }
                    }
                    _ => {}
                }
                self.pos += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn players_old_config_reads_back() {
        let text = "{\n  \"background\": \"14181c\",\n  \"bar\": \"e22837\",\n  \"barBackground\": \"14181c\",\n  \"border\": \"303336\",\n  \"logo\": \"ffffff\",\n  \"fadeIn\": 1.0,\n  \"fadeOut\": 2.0\n}";
        let c = read(Some(text));
        assert_eq!(c, Config::default_config());
        assert_eq!(ConfigDto::from_config(&c).to_json(), text);
    }

    #[test]
    fn missing_file_and_bad_colors_fall_back() {
        assert_eq!(read(None), Config::default_config());
        let c = read(Some("{\"bar\": \"zz\", \"fadeIn\": 1, \"fadeOut\": 9}"));
        assert_eq!(c.bar_color, 0xe22837);
        assert_eq!(c.fade_out_duration, 5.0);
        // A missing float is 0, as Gson leaves it.
        assert_eq!(read(Some("{}")).fade_in_duration, 0.0);
    }

    #[test]
    fn colors_print_like_integer_to_string() {
        assert_eq!(stringify_color(0x00ff00), "00ff00");
        assert_eq!(stringify_color(0x1), "000001");
    }
}
