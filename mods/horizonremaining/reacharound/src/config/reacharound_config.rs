//! `config/ReacharoundConfig.java`, with the parts of GSON `Reacharound.loadConfig`/`saveConfig`
//! use: `gson.fromJson(reader, ReacharoundConfig.class)` and
//! `new GsonBuilder().setPrettyPrinting().create().toJson(config)`, field names and order as in
//! the class.

#[derive(Clone, Debug, PartialEq)]
pub struct ReacharoundConfig {
    pub enabled: bool,
    pub offhand: bool,
    pub render2d: bool,
    pub render3d: bool,

    pub axis: i8,
    pub indicator_2d_style: i8,
    pub indicator_3d_style: i8,

    pub indicator_vertical: String,
    pub indicator_horizontal: String,

    pub indicator_color_2d: i32,
    pub indicator_color_2d_obstructed: i32,

    pub indicator_color_3d_outline: i32,
    pub indicator_color_3d_solid: i32,
    pub indicator_color_3d_obstructed_outline: i32,
    pub indicator_color_3d_obstructed_solid: i32,

    pub indicator_animation_duration: i32,
    pub indicator_animation_interpolation: i8,
    pub indicator_animation_fade_interpolation: i8,

    pub indicator_offset_x: f32,
    pub indicator_offset_y: f32,
    pub indicator_3d_thickness: f32,
}

impl Default for ReacharoundConfig {
    fn default() -> Self {
        Self {
            // Off until the player turns it on: some servers do not allow placement helpers.
            enabled: false,
            offhand: true,
            render2d: false,
            render3d: true,

            axis: 0,
            indicator_2d_style: 0,
            indicator_3d_style: 0,

            indicator_vertical: "|   |".to_owned(),
            indicator_horizontal: "{   }".to_owned(),

            indicator_color_2d: 0xffffffff_u32 as i32,
            indicator_color_2d_obstructed: 0xffff5555_u32 as i32,

            indicator_color_3d_outline: 0xaa000000_u32 as i32,
            indicator_color_3d_solid: 0x44000000_u32 as i32,
            indicator_color_3d_obstructed_outline: 0xaaff5555_u32 as i32,
            indicator_color_3d_obstructed_solid: 0x44ff5555_u32 as i32,

            indicator_animation_duration: 5,
            indicator_animation_interpolation: 2,
            indicator_animation_fade_interpolation: 2,

            indicator_offset_x: 0.0,
            indicator_offset_y: 0.0,
            indicator_3d_thickness: 4.0,
        }
    }
}

/// One field's value as GSON reads and writes it.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Bool(bool),
    Number(f64),
    Str(String),
    Null,
}

impl ReacharoundConfig {
    /// `toJson(config)` with pretty printing: two-space indent, `"name": value`, GSON's HTML-safe
    /// string escaping, floats as Java's `Float.toString`.
    pub fn to_json(&self) -> String {
        let fields: [(&str, String); 21] = [
            ("enabled", self.enabled.to_string()),
            ("offhand", self.offhand.to_string()),
            ("render2d", self.render2d.to_string()),
            ("render3d", self.render3d.to_string()),
            ("axis", self.axis.to_string()),
            ("indicator2DStyle", self.indicator_2d_style.to_string()),
            ("indicator3DStyle", self.indicator_3d_style.to_string()),
            ("indicatorVertical", gson_string(&self.indicator_vertical)),
            ("indicatorHorizontal", gson_string(&self.indicator_horizontal)),
            ("indicatorColor2D", self.indicator_color_2d.to_string()),
            ("indicatorColor2DObstructed", self.indicator_color_2d_obstructed.to_string()),
            ("indicatorColor3DOutline", self.indicator_color_3d_outline.to_string()),
            ("indicatorColor3DSolid", self.indicator_color_3d_solid.to_string()),
            ("indicatorColor3DObstructedOutline", self.indicator_color_3d_obstructed_outline.to_string()),
            ("indicatorColor3DObstructedSolid", self.indicator_color_3d_obstructed_solid.to_string()),
            ("indicatorAnimationDuration", self.indicator_animation_duration.to_string()),
            ("indicatorAnimationInterpolation", self.indicator_animation_interpolation.to_string()),
            ("indicatorAnimationFadeInterpolation", self.indicator_animation_fade_interpolation.to_string()),
            ("indicatorOffsetX", java_float(self.indicator_offset_x)),
            ("indicatorOffsetY", java_float(self.indicator_offset_y)),
            ("indicator3DThickness", java_float(self.indicator_3d_thickness)),
        ];
        let mut out = String::from("{\n");
        for (i, (name, value)) in fields.iter().enumerate() {
            out.push_str("  ");
            out.push_str(&gson_string(name));
            out.push_str(": ");
            out.push_str(value);
            if i + 1 < fields.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push('}');
        out
    }

    /// `fromJson(reader, ReacharoundConfig.class)`: the class's initial values, then each field the
    /// object names. Err when the text is not a JSON object (GSON's `JsonSyntaxException`).
    pub fn from_json(text: &str) -> Result<Self, String> {
        let mut config = Self::default();
        for (name, value) in parse_object(text)? {
            config.set(&name, value)?;
        }
        Ok(config)
    }

    fn set(&mut self, name: &str, value: Json) -> Result<(), String> {
        let wrong = || format!("{name}: unexpected value {value:?}");
        let boolean = |v: &Json| match v {
            Json::Bool(b) => Ok(*b),
            Json::Str(s) if s == "true" || s == "false" => Ok(s == "true"),
            _ => Err(wrong()),
        };
        let number = |v: &Json| match v {
            Json::Number(n) => Ok(*n),
            Json::Str(s) => s.trim().parse::<f64>().map_err(|_| wrong()),
            _ => Err(wrong()),
        };
        let byte = |v: &Json| {
            number(v).and_then(|n| {
                (n.fract() == 0.0 && (-128.0..=127.0).contains(&n)).then_some(n as i8).ok_or_else(wrong)
            })
        };
        let int = |v: &Json| {
            number(v).and_then(|n| {
                (n.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&n))
                    .then_some(n as i32)
                    .ok_or_else(wrong)
            })
        };
        let float = |v: &Json| number(v).map(|n| n as f32);
        let string = |v: &Json| match v {
            Json::Str(s) => Ok(s.clone()),
            Json::Number(n) => Ok(n.to_string()),
            Json::Bool(b) => Ok(b.to_string()),
            Json::Null => Err(wrong()),
        };
        if value == Json::Null {
            // GSON skips a null for a primitive field and stores it in a String one (which
            // Hud would then dereference); a null string is refused here instead.
            if name == "indicatorVertical" || name == "indicatorHorizontal" {
                return Err(wrong());
            }
            return Ok(());
        }
        match name {
            "enabled" => self.enabled = boolean(&value)?,
            "offhand" => self.offhand = boolean(&value)?,
            "render2d" => self.render2d = boolean(&value)?,
            "render3d" => self.render3d = boolean(&value)?,
            "axis" => self.axis = byte(&value)?,
            "indicator2DStyle" => self.indicator_2d_style = byte(&value)?,
            "indicator3DStyle" => self.indicator_3d_style = byte(&value)?,
            "indicatorVertical" => self.indicator_vertical = string(&value)?,
            "indicatorHorizontal" => self.indicator_horizontal = string(&value)?,
            "indicatorColor2D" => self.indicator_color_2d = int(&value)?,
            "indicatorColor2DObstructed" => self.indicator_color_2d_obstructed = int(&value)?,
            "indicatorColor3DOutline" => self.indicator_color_3d_outline = int(&value)?,
            "indicatorColor3DSolid" => self.indicator_color_3d_solid = int(&value)?,
            "indicatorColor3DObstructedOutline" => self.indicator_color_3d_obstructed_outline = int(&value)?,
            "indicatorColor3DObstructedSolid" => self.indicator_color_3d_obstructed_solid = int(&value)?,
            "indicatorAnimationDuration" => self.indicator_animation_duration = int(&value)?,
            "indicatorAnimationInterpolation" => self.indicator_animation_interpolation = byte(&value)?,
            "indicatorAnimationFadeInterpolation" => {
                self.indicator_animation_fade_interpolation = byte(&value)?
            }
            "indicatorOffsetX" => self.indicator_offset_x = float(&value)?,
            "indicatorOffsetY" => self.indicator_offset_y = float(&value)?,
            "indicator3DThickness" => self.indicator_3d_thickness = float(&value)?,
            // GSON skips names the class does not declare.
            _ => {}
        }
        Ok(())
    }
}

/// Java's `Float.toString` for the values a config holds: a decimal point always, no exponent in
/// 10^-3..10^7.
fn java_float(f: f32) -> String {
    if f.is_nan() {
        return "NaN".to_owned();
    }
    if f.is_infinite() {
        return if f > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    let s = format!("{f:?}");
    if s.contains('e') {
        // Rust's `1e10` → Java's `1.0E10`.
        let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
        let m = if m.contains('.') { m.to_owned() } else { format!("{m}.0") };
        return format!("{m}E{e}");
    }
    s
}

/// GSON's string literal with its default HTML-safe escaping.
fn gson_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{c}' => out.push_str("\\f"),
            '<' | '>' | '&' | '=' | '\'' | '\u{2028}' | '\u{2029}' => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A flat JSON object of booleans, numbers, strings and nulls, as the config file holds.
fn parse_object(text: &str) -> Result<Vec<(String, Json)>, String> {
    let mut p = Parser { s: text.as_bytes(), i: 0 };
    p.ws();
    p.expect(b'{')?;
    let mut out = Vec::new();
    p.ws();
    if p.peek() == Some(b'}') {
        return Ok(out);
    }
    loop {
        p.ws();
        let name = p.string()?;
        p.ws();
        p.expect(b':')?;
        p.ws();
        let value = p.value()?;
        out.push((name, value));
        p.ws();
        match p.next() {
            Some(b',') => continue,
            Some(b'}') => return Ok(out),
            _ => return Err(format!("expected , or }} at {}", p.i)),
        }
    }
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
        let c = self.peek();
        self.i += 1;
        c
    }
    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.i += 1;
        }
    }
    fn expect(&mut self, c: u8) -> Result<(), String> {
        (self.next() == Some(c)).then_some(()).ok_or_else(|| format!("expected {} at {}", c as char, self.i))
    }
    fn value(&mut self) -> Result<Json, String> {
        match self.peek() {
            Some(b'"') => self.string().map(Json::Str),
            Some(b't') if self.s[self.i..].starts_with(b"true") => {
                self.i += 4;
                Ok(Json::Bool(true))
            }
            Some(b'f') if self.s[self.i..].starts_with(b"false") => {
                self.i += 5;
                Ok(Json::Bool(false))
            }
            Some(b'n') if self.s[self.i..].starts_with(b"null") => {
                self.i += 4;
                Ok(Json::Null)
            }
            _ => {
                let start = self.i;
                while matches!(self.peek(), Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')) {
                    self.i += 1;
                }
                std::str::from_utf8(&self.s[start..self.i])
                    .ok()
                    .and_then(|n| n.parse::<f64>().ok())
                    .map(Json::Number)
                    .ok_or_else(|| format!("bad value at {start}"))
            }
        }
    }
    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out: Vec<u16> = Vec::new();
        let mut bytes = Vec::new();
        loop {
            match self.next() {
                None => return Err("unterminated string".to_owned()),
                Some(b'"') => break,
                Some(b'\\') => {
                    let flush = |bytes: &mut Vec<u8>, out: &mut Vec<u16>| {
                        out.extend(String::from_utf8_lossy(bytes).encode_utf16());
                        bytes.clear();
                    };
                    flush(&mut bytes, &mut out);
                    match self.next() {
                        Some(b'"') => out.push(u16::from(b'"')),
                        Some(b'\\') => out.push(u16::from(b'\\')),
                        Some(b'/') => out.push(u16::from(b'/')),
                        Some(b'b') => out.push(8),
                        Some(b'f') => out.push(12),
                        Some(b'n') => out.push(10),
                        Some(b'r') => out.push(13),
                        Some(b't') => out.push(9),
                        Some(b'u') => {
                            let hex = self.s.get(self.i..self.i + 4).ok_or("bad escape")?;
                            let hex = std::str::from_utf8(hex).map_err(|_| "bad escape")?;
                            out.push(u16::from_str_radix(hex, 16).map_err(|_| "bad escape")?);
                            self.i += 4;
                        }
                        _ => return Err("bad escape".to_owned()),
                    }
                }
                Some(c) => bytes.push(c),
            }
        }
        out.extend(String::from_utf8_lossy(&bytes).encode_utf16());
        Ok(String::from_utf16_lossy(&out))
    }
}
