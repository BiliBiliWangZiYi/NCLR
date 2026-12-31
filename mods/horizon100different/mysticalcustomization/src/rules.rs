//! Pure domain rules for Mystical Customization (`mysticalcustomization`).
//!
//! Zero Horizon types and zero external crates so every rule, parser, creator,
//! modifier, loader stage, deferred resolver, and error formatter is unit-tested
//! directly in `tests/logic/`.
//!
//! Clean-room Rust rewrite matching `MysticalCustomization-1.21.1-6.0.2` (MIT).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Mod identifier used in Horizon namespaces and `config/<MOD_ID>/`.
pub const MOD_ID: &str = "mysticalcustomization";

/// Default texture IDs applied by `CropCreator` before JSON overrides.
pub const FLOWER_INGOT_BLANK: &str = "mysticalagriculture:block/flower_ingot";
pub const ESSENCE_INGOT_BLANK: &str = "mysticalagriculture:item/essence_ingot";
pub const SEED_BLANK: &str = "mysticalagriculture:item/mystical_seeds";

/// Crop names treated specially by `CropCreator.isGarbageSeed`.
pub const GARBAGE_SEEDS: &[&str] = &[
    "prudentium",
    "tertium",
    "imperium",
    "supremium",
    "awakened_supremium",
    "insanium",
    "fertilized",
];

/// Config directory file names under `config/mysticalcustomization/`.
pub const FILE_CONFIGURE_TIERS: &str = "configure-tiers.json";
pub const FILE_CONFIGURE_TYPES: &str = "configure-types.json";
pub const FILE_CONFIGURE_CROPS: &str = "configure-crops.json";
pub const FILE_CONFIGURE_MOB_SOUL_TYPES: &str = "configure-mobsoultypes.json";
pub const FILE_CONFIGURE_AUGMENTS: &str = "configure-augments.json";

/// Config subdirectory names under `config/mysticalcustomization/`.
pub const DIR_TIERS: &str = "tiers";
pub const DIR_TYPES: &str = "types";
pub const DIR_CROPS: &str = "crops";
pub const DIR_MOB_SOUL_TYPES: &str = "mobsoultypes";

/// All `configure-*.json` files auto-created with `{}` when missing.
pub const CONFIGURE_FILES: &[&str] = &[
    FILE_CONFIGURE_TIERS,
    FILE_CONFIGURE_TYPES,
    FILE_CONFIGURE_CROPS,
    FILE_CONFIGURE_MOB_SOUL_TYPES,
    FILE_CONFIGURE_AUGMENTS,
];

/// Return whether `id` contains only ASCII lowercase letters, digits, `_`, `-`, `.`, or `:`.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Validated Minecraft-style namespaced identifier (`namespace:path`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResourceId {
    pub namespace: String,
    pub path: String,
}

impl ResourceId {
    /// Create a `ResourceId` from validated namespace and path components.
    pub fn from_namespace_and_path(namespace: &str, path: &str) -> Result<Self, String> {
        if namespace.is_empty()
            || !namespace
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.'))
        {
            return Err(format!(
                "Non [a-z0-9_.-] character in namespace of location: {namespace}:{path}"
            ));
        }
        if !path.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'_' | b'-' | b'.' | b'/')
        }) {
            return Err(format!(
                "Non [a-z0-9/._-] character in path of location: {namespace}:{path}"
            ));
        }
        Ok(Self {
            namespace: namespace.to_owned(),
            path: path.to_owned(),
        })
    }

    /// Create a `mysticalcustomization:<path>` identifier.
    pub fn mod_resource(path: &str) -> Result<Self, String> {
        Self::from_namespace_and_path(MOD_ID, path)
    }

    /// Parse a resource location string, defaulting to `minecraft:` when no `:` is present.
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.split_once(':') {
            Some((ns, path)) => {
                if path.contains(':') {
                    return Err(format!(
                        "Non [a-z0-9/._-] character in path of location: {raw}"
                    ));
                }
                let ns = if ns.is_empty() { "minecraft" } else { ns };
                Self::from_namespace_and_path(ns, path)
            }
            None => Self::from_namespace_and_path("minecraft", raw),
        }
    }

    /// Parse a resource location string, returning `None` on invalid syntax.
    pub fn try_parse(raw: &str) -> Option<Self> {
        Self::parse(raw).ok()
    }

    /// Format as `namespace:path`.
    pub fn as_string(&self) -> String {
        format!("{}:{}", self.namespace, self.path)
    }
}

impl fmt::Display for ResourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.namespace, self.path)
    }
}

/// Match `com.blakebr0.cucumber.helper.ParsingHelper.parseHex`: optional leading `#`, 6 RGB hex digits.
pub fn parse_hex(raw: &str, field: &str) -> Result<u32, String> {
    let hex = raw.strip_prefix('#').unwrap_or(raw);
    if hex.is_empty() || hex.len() > 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!(
            "Invalid hex color value '{raw}' for property '{field}'"
        ));
    }
    u32::from_str_radix(hex, 16)
        .map_err(|_| format!("Invalid hex color value '{raw}' for property '{field}'"))
}

/// Match `FastColor.ARGB32.color(alpha, rgb)` used by `MobSoulType`.
pub fn argb_color(alpha: u8, rgb: u32) -> i32 {
    (((alpha as u32) << 24) | (rgb & 0x00FF_FFFF)) as i32
}

/// Match `CropCreator.isGarbageSeed`.
pub fn is_garbage_seed(name: &str) -> bool {
    GARBAGE_SEEDS.contains(&name)
}

/// Strip trailing `.json` from a file name (matching Java `replace(".json", "")`, case-insensitive check).
/// Returns `None` for non-`.json` names or bare `.json` with an empty stem.
pub fn crop_id_from_filename(filename: &str) -> Option<String> {
    if filename.len() <= 5 || !filename.to_ascii_lowercase().ends_with(".json") {
        return None;
    }
    Some(filename[..filename.len() - 5].to_owned())
}

// ---------------------------------------------------------------------------
// Minimal RFC 8259 JSON parser (pure std, deterministic BTreeMap objects)
// ---------------------------------------------------------------------------

/// A parsed JSON value with deterministic object key ordering.
#[derive(Clone, Debug, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

impl JsonValue {
    /// Return the underlying object map if this value is a JSON object.
    pub fn as_object(&self) -> Option<&BTreeMap<String, JsonValue>> {
        match self {
            Self::Object(map) => Some(map),
            _ => None,
        }
    }

    /// Return the underlying string if this value is a JSON string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    /// Gson-compatible string conversion (`GsonHelper.getAsString`).
    pub fn gson_as_string(&self, key: &str) -> Result<String, String> {
        match self {
            Self::String(s) => Ok(s.clone()),
            Self::Bool(b) => Ok(b.to_string()),
            Self::Number(n) => {
                if n.is_finite() && n.fract() == 0.0 && *n >= i64::MIN as f64 && *n <= i64::MAX as f64 {
                    Ok(format!("{}", *n as i64))
                } else {
                    Ok(n.to_string())
                }
            }
            _ => Err(format!("Expected {key} to be a string")),
        }
    }

    /// Gson-compatible boolean conversion (`GsonHelper.getAsBoolean`).
    /// Accepts booleans and string `"true"`/`"false"` (case-insensitive), matching real ATM10A configs.
    pub fn gson_as_bool(&self, key: &str) -> Result<bool, String> {
        match self {
            Self::Bool(b) => Ok(*b),
            Self::String(s) if s.eq_ignore_ascii_case("true") => Ok(true),
            Self::String(s) if s.eq_ignore_ascii_case("false") => Ok(false),
            _ => Err(format!("Expected {key} to be a Boolean")),
        }
    }

    /// Gson-compatible integer conversion (`GsonHelper.getAsInt`).
    pub fn gson_as_int(&self, key: &str) -> Result<i32, String> {
        match self {
            Self::Number(n) if n.is_finite() && n.fract() == 0.0 && *n >= i32::MIN as f64 && *n <= i32::MAX as f64 => {
                Ok(*n as i32)
            }
            Self::String(s) => s
                .trim()
                .parse::<i32>()
                .map_err(|_| format!("Expected {key} to be an Int")),
            _ => Err(format!("Expected {key} to be an Int")),
        }
    }

    /// Gson-compatible double conversion (`GsonHelper.getAsDouble`).
    pub fn gson_as_double(&self, key: &str) -> Result<f64, String> {
        match self {
            Self::Number(n) if n.is_finite() => Ok(*n),
            Self::String(s) => s
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
                .ok_or_else(|| format!("Expected {key} to be a Double")),
            _ => Err(format!("Expected {key} to be a Double")),
        }
    }

    /// Gson-compatible float conversion (`GsonHelper.getAsFloat`).
    pub fn gson_as_float(&self, key: &str) -> Result<f32, String> {
        let d = self.gson_as_double(key)?;
        let f = d as f32;
        if f.is_finite() {
            Ok(f)
        } else {
            Err(format!("Expected {key} to be a Float"))
        }
    }
}

/// Parse a JSON document into a [`JsonValue`].
pub fn parse_json(input: &str) -> Result<JsonValue, String> {
    let mut parser = JsonParser::new(input);
    let value = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err(format!("Trailing characters at byte {}", parser.pos));
    }
    Ok(value)
}

struct JsonParser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\r' | b'\n')
        {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn expect_byte(&mut self, expected: u8) -> Result<(), String> {
        match self.peek() {
            Some(b) if b == expected => {
                self.pos += 1;
                Ok(())
            }
            Some(b) => Err(format!(
                "Expected '{}' but found '{}' at byte {}",
                expected as char, b as char, self.pos
            )),
            None => Err(format!(
                "Expected '{}' but reached end of input",
                expected as char
            )),
        }
    }

    fn parse_value(&mut self) -> Result<JsonValue, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string().map(JsonValue::String),
            Some(b't') => self.parse_literal("true", JsonValue::Bool(true)),
            Some(b'f') => self.parse_literal("false", JsonValue::Bool(false)),
            Some(b'n') => self.parse_literal("null", JsonValue::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(b) => Err(format!("Unexpected character '{}' at byte {}", b as char, self.pos)),
            None => Err("Unexpected end of JSON input".to_owned()),
        }
    }

    fn parse_literal(&mut self, lit: &str, value: JsonValue) -> Result<JsonValue, String> {
        if self.src[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(value)
        } else {
            Err(format!("Invalid token at byte {}", self.pos))
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue, String> {
        self.expect_byte(b'{')?;
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(map));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            self.expect_byte(b':')?;
            let val = self.parse_value()?;
            map.insert(key, val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(map));
                }
                Some(b) => {
                    return Err(format!(
                        "Expected ',' or '}}' but found '{}' at byte {}",
                        b as char, self.pos
                    ));
                }
                None => return Err("Unterminated JSON object".to_owned()),
            }
        }
    }

    fn parse_array(&mut self) -> Result<JsonValue, String> {
        self.expect_byte(b'[')?;
        self.skip_ws();
        let mut arr = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(arr));
        }
        loop {
            arr.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(arr));
                }
                Some(b) => {
                    return Err(format!(
                        "Expected ',' or ']' but found '{}' at byte {}",
                        b as char, self.pos
                    ));
                }
                None => return Err("Unterminated JSON array".to_owned()),
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect_byte(b'"')?;
        let mut out = String::new();
        let mut chunk_start = self.pos;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                out.push_str(&self.src[chunk_start..self.pos]);
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                out.push_str(&self.src[chunk_start..self.pos]);
                self.pos += 1;
                let esc = self
                    .peek()
                    .ok_or_else(|| "Unterminated escape sequence".to_owned())?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.parse_hex4()?;
                        if (0xD800..=0xDBFF).contains(&code) {
                            if self.src[self.pos..].starts_with("\\u") {
                                self.pos += 2;
                                let low = self.parse_hex4()?;
                                if (0xDC00..=0xDFFF).contains(&low) {
                                    let cp = 0x10000
                                        + (((code - 0xD800) as u32) << 10)
                                        + ((low - 0xDC00) as u32);
                                    if let Some(ch) = char::from_u32(cp) {
                                        out.push(ch);
                                    } else {
                                        return Err("Invalid Unicode surrogate pair".to_owned());
                                    }
                                } else {
                                    return Err("Invalid Unicode low surrogate".to_owned());
                                }
                            } else {
                                return Err("Unpaired Unicode high surrogate".to_owned());
                            }
                        } else if let Some(ch) = char::from_u32(code as u32) {
                            out.push(ch);
                        } else {
                            return Err("Invalid Unicode scalar value".to_owned());
                        }
                    }
                    _ => return Err(format!("Invalid escape '\\{}' at byte {}", esc as char, self.pos - 1)),
                }
                chunk_start = self.pos;
                continue;
            }
            if b < 0x20 {
                return Err(format!("Unescaped control character at byte {}", self.pos));
            }
            self.pos += 1;
        }
        Err("Unterminated JSON string".to_owned())
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err("Incomplete \\u escape".to_owned());
        }
        let s = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
            .map_err(|_| "Invalid \\u escape".to_owned())?;
        let val = u16::from_str_radix(s, 16)
            .map_err(|_| format!("Invalid hex digits '{s}' in \\u escape"))?;
        self.pos += 4;
        Ok(val)
    }

    fn parse_number(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(format!("Invalid number at byte {start}")),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("Invalid fractional number at byte {start}"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("Invalid exponent at byte {start}"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let slice = &self.src[start..self.pos];
        let num = slice
            .parse::<f64>()
            .map_err(|_| format!("Invalid number '{slice}' at byte {start}"))?;
        Ok(JsonValue::Number(num))
    }
}

fn req_object<'a>(obj: &'a BTreeMap<String, JsonValue>, key: &str) -> Result<&'a BTreeMap<String, JsonValue>, String> {
    match obj.get(key) {
        Some(JsonValue::Object(map)) => Ok(map),
        Some(_) => Err(format!("Expected {key} to be a JsonObject")),
        None => Err(format!("Missing {key}, expected to find a JsonObject")),
    }
}

fn req_array<'a>(obj: &'a BTreeMap<String, JsonValue>, key: &str) -> Result<&'a [JsonValue], String> {
    match obj.get(key) {
        Some(JsonValue::Array(arr)) => Ok(arr.as_slice()),
        Some(_) => Err(format!("Expected {key} to be a JsonArray")),
        None => Err(format!("Missing {key}, expected to find a JsonArray")),
    }
}

fn req_string(obj: &BTreeMap<String, JsonValue>, key: &str) -> Result<String, String> {
    match obj.get(key) {
        Some(val) => val.gson_as_string(key),
        None => Err(format!("Missing {key}, expected to find a string")),
    }
}

fn opt_string_default(obj: &BTreeMap<String, JsonValue>, key: &str, default: &str) -> Result<String, String> {
    match obj.get(key) {
        Some(val) => val.gson_as_string(key),
        None => Ok(default.to_owned()),
    }
}

fn req_int(obj: &BTreeMap<String, JsonValue>, key: &str) -> Result<i32, String> {
    match obj.get(key) {
        Some(val) => val.gson_as_int(key),
        None => Err(format!("Missing {key}, expected to find an Int")),
    }
}

fn req_double(obj: &BTreeMap<String, JsonValue>, key: &str) -> Result<f64, String> {
    match obj.get(key) {
        Some(val) => val.gson_as_double(key),
        None => Err(format!("Missing {key}, expected to find a Double")),
    }
}

fn req_float(obj: &BTreeMap<String, JsonValue>, key: &str) -> Result<f32, String> {
    match obj.get(key) {
        Some(val) => val.gson_as_float(key),
        None => Err(format!("Missing {key}, expected to find a Float")),
    }
}

fn req_bool(obj: &BTreeMap<String, JsonValue>, key: &str) -> Result<bool, String> {
    match obj.get(key) {
        Some(val) => val.gson_as_bool(key),
        None => Err(format!("Missing {key}, expected to find a Boolean")),
    }
}

// ---------------------------------------------------------------------------
// Domain models matching Mystical Agriculture 8.0.29 API types
// ---------------------------------------------------------------------------

/// `com.blakebr0.mysticalagriculture.api.lib.LazyIngredient`.
#[derive(Clone, Debug, PartialEq)]
pub enum LazyIngredient {
    Empty,
    Tag(String),
    Item {
        id: ResourceId,
        components: Option<JsonValue>,
    },
}

/// `com.blakebr0.mysticalagriculture.api.crop.CropRecipes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CropRecipes {
    pub seed_crafting: bool,
    pub seed_infusion: bool,
    pub seed_reprocessor: bool,
}

impl Default for CropRecipes {
    fn default() -> Self {
        Self {
            seed_crafting: true,
            seed_infusion: true,
            seed_reprocessor: true,
        }
    }
}

/// `com.blakebr0.mysticalagriculture.api.crop.CropTextures`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CropTextures {
    pub flower: ResourceId,
    pub essence: ResourceId,
    pub seeds: ResourceId,
}

impl Default for CropTextures {
    fn default() -> Self {
        Self {
            flower: ResourceId::parse(FLOWER_INGOT_BLANK).unwrap(),
            essence: ResourceId::parse(ESSENCE_INGOT_BLANK).unwrap(),
            seeds: ResourceId::parse(SEED_BLANK).unwrap(),
        }
    }
}

/// `com.blakebr0.mysticalagriculture.api.crop.CropTier`.
#[derive(Clone, Debug, PartialEq)]
pub struct CropTier {
    pub id: ResourceId,
    pub value: i32,
    pub color: u32,
    pub display_name: Option<String>,
    pub fertilizable: bool,
    pub secondary_seed_drop: bool,
    pub base_secondary_chance: f64,
    pub farmland: Option<ResourceId>,
    pub essence: Option<ResourceId>,
}

impl CropTier {
    /// Construct a tier with Mystical Agriculture's exact defaults.
    pub fn new(id: ResourceId, value: i32, color: u32) -> Self {
        Self {
            id,
            value,
            color,
            display_name: None,
            fertilizable: true,
            secondary_seed_drop: true,
            base_secondary_chance: 0.1,
            farmland: None,
            essence: None,
        }
    }
}

/// `com.blakebr0.mysticalagriculture.api.crop.CropType`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CropType {
    pub id: ResourceId,
    pub stem_texture: ResourceId,
    pub crafting_seed: Option<ResourceId>,
}

impl CropType {
    /// Construct a crop type with its stem texture ID.
    pub fn new(id: ResourceId, stem_texture: ResourceId) -> Self {
        Self {
            id,
            stem_texture,
            crafting_seed: None,
        }
    }
}

/// `com.blakebr0.mysticalagriculture.api.crop.Crop`.
#[derive(Clone, Debug, PartialEq)]
pub struct Crop {
    pub id: ResourceId,
    pub tier: ResourceId,
    pub crop_type: ResourceId,
    pub crafting_material: LazyIngredient,
    pub flower_color: u32,
    pub essence_color: u32,
    pub seed_color: u32,
    pub textures: CropTextures,
    pub display_name: Option<String>,
    pub base_secondary_chance: f64,
    pub respects_effective_farmland: bool,
    pub enabled: bool,
    pub crux: Option<ResourceId>,
    pub has_effect: bool,
    pub required_biomes: BTreeSet<ResourceId>,
    pub essence_item: Option<ResourceId>,
    pub recipes: CropRecipes,
}

impl Crop {
    /// Construct a crop with Mystical Agriculture's exact defaults.
    pub fn new(id: ResourceId, ingredient: LazyIngredient) -> Self {
        Self {
            id,
            tier: ResourceId::from_namespace_and_path("mysticalagriculture", "1").unwrap(),
            crop_type: ResourceId::from_namespace_and_path("mysticalagriculture", "resource").unwrap(),
            crafting_material: ingredient,
            flower_color: 0,
            essence_color: 0,
            seed_color: 0,
            textures: CropTextures::default(),
            display_name: None,
            base_secondary_chance: -1.0,
            respects_effective_farmland: true,
            enabled: true,
            crux: None,
            has_effect: false,
            required_biomes: BTreeSet::new(),
            essence_item: None,
            recipes: CropRecipes::default(),
        }
    }

    /// Set flower, essence, and seed colors together (`Crop.setColor`).
    pub fn set_color(&mut self, color: u32) {
        self.flower_color = color;
        self.essence_color = color;
        self.seed_color = color;
    }

    /// Return the crop path name (`id.path`).
    pub fn name(&self) -> &str {
        &self.id.path
    }
}

/// `com.blakebr0.mysticalagriculture.api.soul.MobSoulType`.
#[derive(Clone, Debug, PartialEq)]
pub struct MobSoulType {
    pub id: ResourceId,
    pub entities: BTreeSet<ResourceId>,
    pub display_name: Option<String>,
    pub soul_requirement: f64,
    pub color: i32,
    pub enabled: bool,
}

impl MobSoulType {
    /// Construct a mob soul type with Mystical Agriculture's exact defaults.
    pub fn new(id: ResourceId, soul_requirement: f64, rgb: i32) -> Self {
        let color = if rgb == -1 { argb_color(204, 0xFF_FFFF) } else { argb_color(204, rgb as u32) };
        Self {
            id,
            entities: BTreeSet::new(),
            display_name: None,
            soul_requirement,
            color,
            enabled: true,
        }
    }

    /// Set color using `FastColor.ARGB32.color(204, rgb)`.
    pub fn set_color(&mut self, rgb: u32) {
        self.color = argb_color(204, rgb);
    }
}

/// `com.blakebr0.mysticalagriculture.api.tinkering.Augment` subset mutated by `AugmentModifier`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Augment {
    pub id: ResourceId,
    pub enabled: bool,
}

impl Augment {
    pub fn new(id: ResourceId) -> Self {
        Self { id, enabled: true }
    }
}

// ---------------------------------------------------------------------------
// ErrorManager matching com.blakebr0.mysticalcustomization.util.ErrorManager
// ---------------------------------------------------------------------------

/// Collects non-fatal and fatal customization errors per category and formats login messages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ErrorManager {
    pub errors: BTreeMap<String, Vec<String>>,
}

impl ErrorManager {
    /// Record an error under `category`.
    pub fn add_error(&mut self, category: &str, message: impl Into<String>) {
        self.errors
            .entry(category.to_owned())
            .or_default()
            .push(message.into());
    }

    /// Record a fatal error under `category` (appends ` See log for more details.` like upstream).
    pub fn add_fatal_error(&mut self, category: &str, message: &str) {
        self.errors
            .entry(category.to_owned())
            .or_default()
            .push(format!("{message} See log for more details."));
    }

    /// Return `true` when no errors were recorded.
    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }

    /// Total number of recorded error entries across all categories.
    pub fn count(&self) -> usize {
        self.errors.values().map(Vec::len).sum()
    }

    /// Format lines sent to players in `ErrorManager.onPlayerLoggedIn`.
    pub fn format_login_messages(&self) -> Vec<String> {
        if self.errors.is_empty() {
            return Vec::new();
        }
        let mut lines = Vec::new();
        lines.push("Mystical Customization errors have occurred:".to_owned());
        for (category, entries) in &self.errors {
            lines.push(format!(" {category}:"));
            for msg in entries {
                lines.push(format!("  - {msg}"));
            }
        }
        lines
    }
}

// ---------------------------------------------------------------------------
// Registry probe trait for host-side validation during onCommonSetup
// ---------------------------------------------------------------------------

/// Read-only view of the host game's registries used during setup resolution.
pub trait RegistryProbe {
    /// Return whether a mod with `mod_id` is loaded (e.g., `mysticalagradditions`).
    fn has_mod(&self, mod_id: &str) -> bool;
    /// Return whether a non-air block exists with `id`.
    fn block_exists(&self, id: &ResourceId) -> bool;
    /// Return whether a block exists and is valid farmland (`FarmBlock` in upstream).
    fn is_farmland(&self, id: &ResourceId) -> bool;
    /// Return whether a non-air item exists with `id`.
    fn item_exists(&self, id: &ResourceId) -> bool;
}

/// Raw JSON config files read from `config/mysticalcustomization/`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfigBundle {
    /// `(filename, json_contents)` pairs in `tiers/`.
    pub tier_files: Vec<(String, String)>,
    /// `(filename, json_contents)` pairs in `types/`.
    pub type_files: Vec<(String, String)>,
    /// `(filename, json_contents)` pairs in `crops/`.
    pub crop_files: Vec<(String, String)>,
    /// `(filename, json_contents)` pairs in `mobsoultypes/`.
    pub mob_soul_type_files: Vec<(String, String)>,
    /// Optional contents of `configure-tiers.json`.
    pub configure_tiers: Option<String>,
    /// Optional contents of `configure-types.json`.
    pub configure_types: Option<String>,
    /// Optional contents of `configure-crops.json`.
    pub configure_crops: Option<String>,
    /// Optional contents of `configure-mobsoultypes.json`.
    pub configure_mob_soul_types: Option<String>,
    /// Optional contents of `configure-augments.json`.
    pub configure_augments: Option<String>,
}

// ---------------------------------------------------------------------------
// Deferred resolution maps + registry engine
// ---------------------------------------------------------------------------

/// In-memory Mystical Customization state covering all 5 loaders and deferred maps.
#[derive(Clone, Debug, Default)]
pub struct CustomizationEngine {
    pub tiers: BTreeMap<ResourceId, CropTier>,
    pub types: BTreeMap<ResourceId, CropType>,
    pub crops: BTreeMap<ResourceId, Crop>,
    pub mob_soul_types: BTreeMap<ResourceId, MobSoulType>,
    pub augments: BTreeMap<ResourceId, Augment>,
    /// `CropTierLoader.FARMLAND_MAP`.
    pub farmland_map: BTreeMap<ResourceId, ResourceId>,
    /// `CropTierLoader.ESSENCE_MAP`.
    pub essence_map: BTreeMap<ResourceId, ResourceId>,
    /// `CropTypeLoader.CRAFTING_SEED_MAP`.
    pub crafting_seed_map: BTreeMap<ResourceId, ResourceId>,
    /// `CropLoader.CRUX_MAP` (`None` explicitly clears a crop's crux block).
    pub crux_map: BTreeMap<ResourceId, Option<ResourceId>>,
    /// `CropLoader.CROP_TIER_MAP`.
    pub crop_tier_map: BTreeMap<ResourceId, ResourceId>,
    /// `CropLoader.CROP_TYPE_MAP`.
    pub crop_type_map: BTreeMap<ResourceId, ResourceId>,
    /// `MobSoulTypeLoader.ENTITY_ADDITIONS_MAP`.
    pub entity_additions_map: BTreeMap<ResourceId, Vec<ResourceId>>,
    /// Reverse ownership map ensuring no entity belongs to two mob soul types.
    entity_owners: BTreeMap<ResourceId, ResourceId>,
    /// Collected configuration errors shown to players on login.
    pub errors: ErrorManager,
}

impl CustomizationEngine {
    /// Create an empty engine with no pre-registered Mystical Agriculture entries.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create an engine seeded with Mystical Agriculture 8.0.29's built-in tiers and types.
    pub fn with_ma_defaults() -> Self {
        let mut engine = Self::new();
        let ma = |path: &str| ResourceId::from_namespace_and_path("mysticalagriculture", path).unwrap();

        for (name, value, color) in [
            ("elemental", 1, 7_638_528),
            ("1", 1, 7_638_528),
            ("2", 2, 35_875),
            ("3", 3, 12_011_776),
            ("4", 4, 32_731),
            ("5", 5, 12_845_056),
        ] {
            let id = ma(name);
            engine.tiers.insert(id.clone(), CropTier::new(id, value, color));
        }

        let res_id = ma("resource");
        engine.types.insert(
            res_id.clone(),
            CropType::new(res_id, ma("block/mystical_resource_crop")),
        );
        let mob_id = ma("mob");
        engine.types.insert(
            mob_id.clone(),
            CropType::new(mob_id, ma("block/mystical_mob_crop")),
        );
        engine
    }

    /// Execute the exact Mystical Customization lifecycle on a [`ConfigBundle`].
    pub fn load_from_bundle(&mut self, bundle: &ConfigBundle, probe: &dyn RegistryProbe) {
        // Phase 1: IMysticalAgriculturePlugin.onRegisterCrops
        self.on_register_crop_tiers(&bundle.tier_files);
        self.on_register_crop_types(&bundle.type_files);
        self.on_register_crops(&bundle.crop_files, probe);

        // Phase 2: IMysticalAgriculturePlugin.onRegisterMobSoulTypes
        self.on_register_mob_soul_types(&bundle.mob_soul_type_files);

        // Phase 3: IMysticalAgriculturePlugin.onPostRegisterCrops
        self.on_post_register_crop_tiers(bundle.configure_tiers.as_deref());
        self.on_post_register_crop_types(bundle.configure_types.as_deref());
        self.on_post_register_crops(bundle.configure_crops.as_deref());

        // Phase 4: IMysticalAgriculturePlugin.onPostRegisterMobSoulTypes
        self.on_post_register_mob_soul_types(bundle.configure_mob_soul_types.as_deref());

        // Phase 5: IMysticalAgriculturePlugin.onPostRegisterAugments
        self.on_post_register_augments(bundle.configure_augments.as_deref());

        // Phase 6: FMLCommonSetupEvent.enqueueWork
        self.on_common_setup(probe);
    }

    /// `CropTierLoader.onRegisterCrops`.
    pub fn on_register_crop_tiers(&mut self, files: &[(String, String)]) {
        for (name, content) in files {
            let Some(stem) = crop_id_from_filename(name) else {
                continue;
            };
            let id = match ResourceId::mod_resource(&stem) {
                Ok(id) => id,
                Err(err) => {
                    self.errors
                        .add_fatal_error("Crop Tier", &format!("An error occurred creating crop tier with id {stem}: {err}"));
                    continue;
                }
            };
            let obj = match parse_root_object(content) {
                Ok(o) => o,
                Err(_) => {
                    self.errors.add_fatal_error(
                        "Crop Tier",
                        &format!("An error occurred creating crop tier with id {id}."),
                    );
                    continue;
                }
            };
            match self.create_crop_tier(id.clone(), &obj) {
                Ok(tier) => {
                    self.tiers.insert(id, tier);
                }
                Err(err) => {
                    self.errors
                        .add_error("Crop Tier", format!("Creating {id}: {err}"));
                }
            }
        }
    }

    /// `CropTypeLoader.onRegisterCrops`.
    pub fn on_register_crop_types(&mut self, files: &[(String, String)]) {
        for (name, content) in files {
            let Some(stem) = crop_id_from_filename(name) else {
                continue;
            };
            let id = match ResourceId::mod_resource(&stem) {
                Ok(id) => id,
                Err(err) => {
                    self.errors
                        .add_fatal_error("Crop Type", &format!("An error occurred creating crop type with id {stem}: {err}"));
                    continue;
                }
            };
            let obj = match parse_root_object(content) {
                Ok(o) => o,
                Err(_) => {
                    self.errors.add_fatal_error(
                        "Crop Type",
                        &format!("An error occurred creating crop type with id {id}."),
                    );
                    continue;
                }
            };
            match self.create_crop_type(&stem, &obj) {
                Ok(crop_type) => {
                    self.types.insert(crop_type.id.clone(), crop_type);
                }
                Err(err) => {
                    self.errors
                        .add_error("Crop Type", format!("Creating {id}: {err}"));
                }
            }
        }
    }

    /// `CropLoader.onRegisterCrops`.
    pub fn on_register_crops(&mut self, files: &[(String, String)], probe: &dyn RegistryProbe) {
        for (name, content) in files {
            let Some(stem) = crop_id_from_filename(name) else {
                continue;
            };
            let id = match ResourceId::mod_resource(&stem) {
                Ok(id) => id,
                Err(err) => {
                    self.errors
                        .add_fatal_error("Crops", &format!("An error occurred creating crop with id {stem}: {err}"));
                    continue;
                }
            };
            let obj = match parse_root_object(content) {
                Ok(o) => o,
                Err(_) => {
                    self.errors.add_fatal_error(
                        "Crops",
                        &format!("An error occurred creating crop with id {id}."),
                    );
                    continue;
                }
            };
            match self.create_crop(id.clone(), &obj, probe) {
                Ok(crop) => {
                    self.crops.insert(id, crop);
                }
                Err(err) => {
                    self.errors.add_error("Crops", err);
                }
            }
        }
    }

    /// `MobSoulTypeLoader.onRegisterMobSoulTypes`.
    pub fn on_register_mob_soul_types(&mut self, files: &[(String, String)]) {
        for (name, content) in files {
            let Some(stem) = crop_id_from_filename(name) else {
                continue;
            };
            let id = match ResourceId::mod_resource(&stem) {
                Ok(id) => id,
                Err(err) => {
                    self.errors.add_fatal_error(
                        "Mob Soul Type",
                        &format!("An error occurred creating mob soul type with id {stem}: {err}"),
                    );
                    continue;
                }
            };
            let obj = match parse_root_object(content) {
                Ok(o) => o,
                Err(_) => {
                    self.errors.add_fatal_error(
                        "Mob Soul Type",
                        &format!("An error occurred creating mob soul type with id {id}."),
                    );
                    continue;
                }
            };
            match self.create_mob_soul_type(id.clone(), &obj) {
                Ok(mst) => {
                    self.mob_soul_types.insert(id, mst);
                }
                Err(err) => {
                    self.errors
                        .add_error("Mob Soul Type", format!("Creating {id}: {err}"));
                }
            }
        }
    }

    /// `CropTierCreator.create`.
    pub fn create_crop_tier(
        &mut self,
        id: ResourceId,
        obj: &BTreeMap<String, JsonValue>,
    ) -> Result<CropTier, String> {
        let value = req_int(obj, "value")?;
        let color_str = opt_string_default(obj, "color", "ffffff")?;
        let color = parse_hex(&color_str, "color")?;
        let mut tier = CropTier::new(id.clone(), value, color);

        if obj.contains_key("name") {
            tier.display_name = Some(req_string(obj, "name")?);
        }
        if obj.contains_key("fertilizable") {
            tier.fertilizable = req_bool(obj, "fertilizable")?;
        }
        if obj.contains_key("secondarySeedDrop") {
            tier.secondary_seed_drop = req_bool(obj, "secondarySeedDrop")?;
        }
        if obj.contains_key("baseSecondaryChance") {
            tier.base_secondary_chance = req_double(obj, "baseSecondaryChance")?;
        }
        let pending_farmland = if obj.contains_key("farmland") {
            Some(ResourceId::parse(&req_string(obj, "farmland")?)?)
        } else {
            None
        };
        let pending_essence = if obj.contains_key("essence") {
            Some(ResourceId::parse(&req_string(obj, "essence")?)?)
        } else {
            None
        };
        if let Some(farmland) = pending_farmland {
            self.farmland_map.insert(id.clone(), farmland);
        }
        if let Some(essence) = pending_essence {
            self.essence_map.insert(id, essence);
        }
        Ok(tier)
    }

    /// `CropTypeCreator.create`.
    pub fn create_crop_type(
        &mut self,
        raw_id: &str,
        obj: &BTreeMap<String, JsonValue>,
    ) -> Result<CropType, String> {
        let textures = req_object(obj, "textures")?;
        let stem = req_string(textures, "stem")?;
        let id = ResourceId::parse(raw_id)?;
        let stem_tex = ResourceId::parse(&stem)?;
        let crop_type = CropType::new(id.clone(), stem_tex);
        if obj.contains_key("craftingSeed") {
            let seed = ResourceId::parse(&req_string(obj, "craftingSeed")?)?;
            self.crafting_seed_map.insert(id, seed);
        }
        Ok(crop_type)
    }

    /// `CropCreator.create`.
    pub fn create_crop(
        &mut self,
        id: ResourceId,
        obj: &BTreeMap<String, JsonValue>,
        probe: &dyn RegistryProbe,
    ) -> Result<Crop, String> {
        let ingredient = match obj.get("ingredient") {
            Some(JsonValue::Object(ing)) => parse_ingredient(ing)?,
            Some(_) => return Err("Expected ingredient to be a JsonObject".to_owned()),
            None => LazyIngredient::Empty,
        };
        let mut crop = Crop::new(id.clone(), ingredient);

        let tier_id = ResourceId::parse(&req_string(obj, "tier")?)?;
        let type_id = ResourceId::parse(&req_string(obj, "type")?)?;

        if obj.contains_key("color") {
            let c = parse_hex(&req_string(obj, "color")?, "color")?;
            crop.set_color(c);
        } else if obj.contains_key("colors") {
            let colors = req_object(obj, "colors")?;
            if colors.contains_key("flower") {
                crop.flower_color = parse_hex(&req_string(colors, "flower")?, "flower")?;
            }
            if colors.contains_key("essence") {
                crop.essence_color = parse_hex(&req_string(colors, "essence")?, "essence")?;
            }
            if colors.contains_key("seeds") {
                crop.seed_color = parse_hex(&req_string(colors, "seeds")?, "seeds")?;
            }
        }

        if obj.contains_key("textures") {
            let tex = req_object(obj, "textures")?;
            if tex.contains_key("flower") {
                crop.textures.flower = ResourceId::parse(&req_string(tex, "flower")?)?;
            }
            if tex.contains_key("essence") {
                crop.textures.essence = ResourceId::parse(&req_string(tex, "essence")?)?;
            }
            if tex.contains_key("seeds") {
                crop.textures.seeds = ResourceId::parse(&req_string(tex, "seeds")?)?;
            }
        }

        if obj.contains_key("name") {
            crop.display_name = Some(req_string(obj, "name")?);
        }
        if obj.contains_key("baseSecondaryChance") {
            crop.base_secondary_chance = req_double(obj, "baseSecondaryChance")?;
        }
        if obj.contains_key("respectsEffectiveFarmland") {
            crop.respects_effective_farmland = req_bool(obj, "respectsEffectiveFarmland")?;
        }
        if obj.contains_key("enabled") {
            crop.enabled = req_bool(obj, "enabled")?;
        }
        let pending_crux = if obj.contains_key("crux") {
            Some(ResourceId::parse(&req_string(obj, "crux")?)?)
        } else {
            None
        };
        if obj.contains_key("glint") {
            crop.has_effect = req_bool(obj, "glint")?;
        }
        if obj.contains_key("biomes") {
            for elem in req_array(obj, "biomes")? {
                let s = elem.gson_as_string("biomes")?;
                crop.required_biomes.insert(ResourceId::parse(&s)?);
            }
        }

        if is_garbage_seed(crop.name()) {
            let essence_path = format!("{}_essence", crop.name());
            if crop.name() == "insanium" {
                if probe.has_mod("mysticalagradditions") {
                    crop.essence_item = Some(ResourceId::from_namespace_and_path(
                        "mysticalagradditions",
                        &essence_path,
                    )?);
                }
            } else {
                crop.essence_item = Some(ResourceId::from_namespace_and_path(
                    "mysticalagriculture",
                    &essence_path,
                )?);
            }
        }

        if obj.contains_key("essence") {
            crop.essence_item = Some(ResourceId::parse(&req_string(obj, "essence")?)?);
        }

        if obj.contains_key("recipes") {
            apply_recipe_config(&mut crop.recipes, req_object(obj, "recipes")?)?;
        }

        // Commit deferred references only after the entire crop definition validates.
        self.crop_tier_map.insert(id.clone(), tier_id);
        self.crop_type_map.insert(id.clone(), type_id);
        if let Some(crux) = pending_crux {
            self.crux_map.insert(id, Some(crux));
        }

        Ok(crop)
    }

    /// `MobSoulTypeCreator.create`.
    pub fn create_mob_soul_type(
        &mut self,
        id: ResourceId,
        obj: &BTreeMap<String, JsonValue>,
    ) -> Result<MobSoulType, String> {
        let souls = req_float(obj, "souls")?;
        let mut mst = MobSoulType::new(id.clone(), souls as f64, -1);

        let pending_entities = if obj.contains_key("entity") {
            vec![ResourceId::parse(&req_string(obj, "entity")?)?]
        } else if obj.contains_key("entities") {
            let mut list = Vec::new();
            for elem in req_array(obj, "entities")? {
                list.push(ResourceId::parse(&elem.gson_as_string("entities")?)?);
            }
            list
        } else {
            return Err("Missing 'entity' or 'entities' property".to_owned());
        };

        if obj.contains_key("color") {
            mst.set_color(parse_hex(&req_string(obj, "color")?, "color")?);
        }
        if obj.contains_key("name") {
            mst.display_name = Some(req_string(obj, "name")?);
        }
        if obj.contains_key("enabled") {
            mst.enabled = req_bool(obj, "enabled")?;
        }
        // Commit deferred entity additions only after all fields validate.
        self.entity_additions_map.insert(id, pending_entities);
        Ok(mst)
    }

    /// `CropTierLoader.onPostRegisterCrops`.
    pub fn on_post_register_crop_tiers(&mut self, json: Option<&str>) {
        let Some(content) = json else { return };
        let obj = match parse_root_object(content) {
            Ok(o) => o,
            Err(_) => {
                self.errors.add_fatal_error(
                    "Crop Tier",
                    "An error occurred while reading configure-tiers.json.",
                );
                return;
            }
        };
        for (raw_id, val) in obj {
            let Some(patch) = val.as_object() else {
                self.errors.add_error(
                    "Crop Tier",
                    format!("Modifying {raw_id}: Expected JsonObject"),
                );
                continue;
            };
            let Some(id) = ResourceId::try_parse(&raw_id) else {
                self.errors.add_error(
                    "Crop Tier",
                    format!("Modifying {raw_id}: Unknown crop tier id: {raw_id}"),
                );
                continue;
            };
            if !self.tiers.contains_key(&id) {
                self.errors.add_error(
                    "Crop Tier",
                    format!("Modifying {raw_id}: Unknown crop tier id: {raw_id}"),
                );
                continue;
            }
            if let Err(err) = self.modify_crop_tier(&id, patch) {
                self.errors
                    .add_error("Crop Tier", format!("Modifying {raw_id}: {err}"));
            }
        }
    }

    /// `CropTierModifier.modify`.
    pub fn modify_crop_tier(
        &mut self,
        id: &ResourceId,
        obj: &BTreeMap<String, JsonValue>,
    ) -> Result<(), String> {
        let mut pending_farmland = None;
        let mut pending_essence = None;
        let tier = self
            .tiers
            .get_mut(id)
            .ok_or_else(|| format!("Unknown crop tier id: {id}"))?;
        if obj.contains_key("name") {
            tier.display_name = Some(req_string(obj, "name")?);
        }
        if obj.contains_key("fertilizable") {
            tier.fertilizable = req_bool(obj, "fertilizable")?;
        }
        if obj.contains_key("secondarySeedDrop") {
            tier.secondary_seed_drop = req_bool(obj, "secondarySeedDrop")?;
        }
        if obj.contains_key("baseSecondaryChance") {
            tier.base_secondary_chance = req_double(obj, "baseSecondaryChance")?;
        }
        if obj.contains_key("farmland") {
            pending_farmland = Some(ResourceId::parse(&req_string(obj, "farmland")?)?);
        }
        if obj.contains_key("essence") {
            pending_essence = Some(ResourceId::parse(&req_string(obj, "essence")?)?);
        }
        if let Some(f) = pending_farmland {
            self.farmland_map.insert(id.clone(), f);
        }
        if let Some(e) = pending_essence {
            self.essence_map.insert(id.clone(), e);
        }
        Ok(())
    }

    /// `CropTypeLoader.onPostRegisterCrops`.
    pub fn on_post_register_crop_types(&mut self, json: Option<&str>) {
        let Some(content) = json else { return };
        let obj = match parse_root_object(content) {
            Ok(o) => o,
            Err(_) => {
                self.errors.add_fatal_error(
                    "Crop Type",
                    "An error occurred while reading configure-types.json.",
                );
                return;
            }
        };
        for (raw_id, val) in obj {
            let Some(patch) = val.as_object() else {
                self.errors.add_error(
                    "Crop Type",
                    format!("Modifying {raw_id}: Expected JsonObject"),
                );
                continue;
            };
            let Some(id) = ResourceId::try_parse(&raw_id) else {
                self.errors.add_error(
                    "Crop Type",
                    format!("Modifying {raw_id}: Unknown crop type id: {raw_id}"),
                );
                continue;
            };
            if !self.types.contains_key(&id) {
                self.errors.add_error(
                    "Crop Type",
                    format!("Modifying {raw_id}: Unknown crop type id: {raw_id}"),
                );
                continue;
            }
            if let Err(err) = self.modify_crop_type(&id, patch) {
                self.errors
                    .add_error("Crop Type", format!("Modifying {raw_id}: {err}"));
            }
        }
    }

    /// `CropTypeModifier.modify`.
    pub fn modify_crop_type(
        &mut self,
        id: &ResourceId,
        obj: &BTreeMap<String, JsonValue>,
    ) -> Result<(), String> {
        if !self.types.contains_key(id) {
            return Err(format!("Unknown crop type id: {id}"));
        }
        if obj.contains_key("craftingSeed") {
            let seed = ResourceId::parse(&req_string(obj, "craftingSeed")?)?;
            self.crafting_seed_map.insert(id.clone(), seed);
        }
        Ok(())
    }

    /// `CropLoader.onPostRegisterCrops`.
    pub fn on_post_register_crops(&mut self, json: Option<&str>) {
        // Resolve deferred tier and type assignments first (matches upstream bytecode order).
        let tier_map = std::mem::take(&mut self.crop_tier_map);
        for (crop_id, tier_id) in tier_map {
            if self.tiers.contains_key(&tier_id) {
                if let Some(crop) = self.crops.get_mut(&crop_id) {
                    crop.tier = tier_id;
                }
            } else {
                self.errors.add_error(
                    "Crops",
                    format!("Creating {crop_id}: Invalid crop tier: {tier_id}"),
                );
            }
        }
        let type_map = std::mem::take(&mut self.crop_type_map);
        for (crop_id, type_id) in type_map {
            if self.types.contains_key(&type_id) {
                if let Some(crop) = self.crops.get_mut(&crop_id) {
                    crop.crop_type = type_id;
                }
            } else {
                self.errors.add_error(
                    "Crops",
                    format!("Creating {crop_id}: Invalid crop type: {type_id}"),
                );
            }
        }

        let Some(content) = json else { return };
        let obj = match parse_root_object(content) {
            Ok(o) => o,
            Err(_) => {
                self.errors.add_fatal_error(
                    "Crops",
                    "An error occurred while reading configure-crops.json.",
                );
                return;
            }
        };
        for (raw_id, val) in obj {
            let Some(patch) = val.as_object() else {
                self.errors.add_error(
                    "Crops",
                    format!("Modifying {raw_id}: Expected JsonObject"),
                );
                continue;
            };
            let Some(id) = ResourceId::try_parse(&raw_id) else {
                self.errors.add_error(
                    "Crops",
                    format!("Modifying {raw_id}: Unknown crop id: {raw_id}"),
                );
                continue;
            };
            if !self.crops.contains_key(&id) {
                self.errors.add_error(
                    "Crops",
                    format!("Modifying {raw_id}: Unknown crop id: {raw_id}"),
                );
                continue;
            }
            if let Err(err) = self.modify_crop(&id, patch) {
                self.errors
                    .add_error("Crops", format!("Modifying {raw_id}: {err}"));
            }
        }
    }

    /// `CropModifier.modify`.
    pub fn modify_crop(
        &mut self,
        id: &ResourceId,
        obj: &BTreeMap<String, JsonValue>,
    ) -> Result<(), String> {
        if !self.crops.contains_key(id) {
            return Err(format!("Unknown crop id: {id}"));
        }
        // Validate all fields before mutating `crop` or `crux_map`.
        let new_name = if obj.contains_key("name") {
            Some(req_string(obj, "name")?)
        } else {
            None
        };
        let new_tier = if obj.contains_key("tier") {
            let raw = req_string(obj, "tier")?;
            let tier_id = ResourceId::parse(&raw)?;
            if !self.tiers.contains_key(&tier_id) {
                return Err(format!("Invalid crop tier id: {raw}"));
            }
            Some(tier_id)
        } else {
            None
        };
        let new_type = if obj.contains_key("type") {
            let raw = req_string(obj, "type")?;
            let type_id = ResourceId::parse(&raw)?;
            if !self.types.contains_key(&type_id) {
                return Err(format!("Invalid crop type id: {raw}"));
            }
            Some(type_id)
        } else {
            None
        };
        let new_ingredient = if obj.contains_key("ingredient") {
            Some(parse_ingredient(req_object(obj, "ingredient")?)?)
        } else {
            None
        };
        let new_chance = if obj.contains_key("baseSecondaryChance") {
            Some(req_double(obj, "baseSecondaryChance")?)
        } else {
            None
        };
        let new_respects = if obj.contains_key("respectsEffectiveFarmland") {
            Some(req_bool(obj, "respectsEffectiveFarmland")?)
        } else {
            None
        };
        let new_enabled = if obj.contains_key("enabled") {
            Some(req_bool(obj, "enabled")?)
        } else {
            None
        };
        let pending_crux: Option<Option<ResourceId>> = match obj.get("crux") {
            Some(JsonValue::Null) => Some(None),
            Some(val) => Some(Some(ResourceId::parse(&val.gson_as_string("crux")?)?)),
            None => None,
        };
        let new_glint = if obj.contains_key("glint") {
            Some(req_bool(obj, "glint")?)
        } else {
            None
        };
        let mut new_biomes = Vec::new();
        if obj.contains_key("biomes") {
            for elem in req_array(obj, "biomes")? {
                new_biomes.push(ResourceId::parse(&elem.gson_as_string("biomes")?)?);
            }
        }
        let new_essence = if obj.contains_key("essence") {
            Some(ResourceId::parse(&req_string(obj, "essence")?)?)
        } else {
            None
        };
        let mut pending_recipes = self.crops.get(id).unwrap().recipes;
        if obj.contains_key("recipes") {
            apply_recipe_config(&mut pending_recipes, req_object(obj, "recipes")?)?;
        }

        let crop = self.crops.get_mut(id).unwrap();
        if let Some(name) = new_name {
            crop.display_name = Some(name);
        }
        if let Some(t) = new_tier {
            crop.tier = t;
        }
        if let Some(t) = new_type {
            crop.crop_type = t;
        }
        if let Some(ing) = new_ingredient {
            crop.crafting_material = ing;
        }
        if let Some(chance) = new_chance {
            crop.base_secondary_chance = chance;
        }
        if let Some(respects) = new_respects {
            crop.respects_effective_farmland = respects;
        }
        if let Some(enabled) = new_enabled {
            crop.enabled = enabled;
        }
        if let Some(glint) = new_glint {
            crop.has_effect = glint;
        }
        for biome in new_biomes {
            crop.required_biomes.insert(biome);
        }
        if let Some(essence) = new_essence {
            crop.essence_item = Some(essence);
        }
        crop.recipes = pending_recipes;
        if let Some(c) = pending_crux {
            self.crux_map.insert(id.clone(), c);
        }
        Ok(())
    }

    /// `MobSoulTypeLoader.onPostRegisterMobSoulTypes`.
    pub fn on_post_register_mob_soul_types(&mut self, json: Option<&str>) {
        if let Some(content) = json {
            match parse_root_object(content) {
                Ok(obj) => {
                    for (raw_id, val) in obj {
                        let Some(patch) = val.as_object() else {
                            self.errors.add_error(
                                "Mob Soul Type",
                                format!("Modifying {raw_id}: Expected JsonObject"),
                            );
                            continue;
                        };
                        let Some(id) = ResourceId::try_parse(&raw_id) else {
                            self.errors.add_error(
                                "Mob Soul Type",
                                format!("Modifying {raw_id}: Unknown mob soul type id: {raw_id}"),
                            );
                            continue;
                        };
                        if !self.mob_soul_types.contains_key(&id) {
                            self.errors.add_error(
                                "Mob Soul Type",
                                format!("Modifying {raw_id}: Unknown mob soul type id: {raw_id}"),
                            );
                            continue;
                        }
                        if let Err(err) = self.modify_mob_soul_type(&id, patch) {
                            self.errors
                                .add_error("Mob Soul Type", format!("Modifying {raw_id}: {err}"));
                        }
                    }
                }
                Err(_) => {
                    self.errors.add_fatal_error(
                        "Mob Soul Type",
                        "An error occurred while reading configure-mobsoultypes.json.",
                    );
                }
            }
        }

        // Apply deferred entity additions with uniqueness enforcement.
        let additions = std::mem::take(&mut self.entity_additions_map);
        for (mst_id, entities) in additions {
            for entity_id in entities {
                if !self.add_entity_to(&mst_id, &entity_id) {
                    self.errors.add_error(
                        "Mob Soul Type",
                        format!(
                            "Modifying {mst_id}: Could not add entity {entity_id}, maybe it's already in use?"
                        ),
                    );
                }
            }
        }
    }

    /// `MobSoulTypeModifier.modify`.
    pub fn modify_mob_soul_type(
        &mut self,
        id: &ResourceId,
        obj: &BTreeMap<String, JsonValue>,
    ) -> Result<(), String> {
        let mut to_remove = Vec::new();
        let mut to_add = Vec::new();
        if obj.contains_key("entities") {
            let entities = req_object(obj, "entities")?;
            if entities.contains_key("remove") {
                for elem in req_array(entities, "remove")? {
                    to_remove.push(ResourceId::parse(&elem.gson_as_string("remove")?)?);
                }
            }
            if entities.contains_key("add") {
                for elem in req_array(entities, "add")? {
                    to_add.push(ResourceId::parse(&elem.gson_as_string("add")?)?);
                }
            }
        }

        let souls = if obj.contains_key("souls") {
            Some(req_float(obj, "souls")? as f64)
        } else {
            None
        };
        let color = if obj.contains_key("color") {
            Some(parse_hex(&req_string(obj, "color")?, "color")?)
        } else {
            None
        };
        let name = if obj.contains_key("name") {
            Some(req_string(obj, "name")?)
        } else {
            None
        };
        let enabled = if obj.contains_key("enabled") {
            Some(req_bool(obj, "enabled")?)
        } else {
            None
        };

        if !self.mob_soul_types.contains_key(id) {
            return Err(format!("Unknown mob soul type id: {id}"));
        }

        for entity_id in to_remove {
            if !self.remove_entity_from(id, &entity_id) {
                self.errors.add_error(
                    "Mob Soul Type",
                    format!(
                        "Could not remove entity {entity_id} from mob soul type {id}, maybe it wasn't added?"
                    ),
                );
            }
        }
        if !to_add.is_empty() {
            self.entity_additions_map
                .entry(id.clone())
                .or_default()
                .extend(to_add);
        }

        let mst = self.mob_soul_types.get_mut(id).unwrap();
        if let Some(s) = souls {
            mst.soul_requirement = s;
        }
        if let Some(c) = color {
            mst.set_color(c);
        }
        if let Some(n) = name {
            mst.display_name = Some(n);
        }
        if let Some(e) = enabled {
            mst.enabled = e;
        }
        Ok(())
    }

    /// Add an entity ID to a mob soul type if no mob soul type owns it yet.
    pub fn add_entity_to(&mut self, mst_id: &ResourceId, entity_id: &ResourceId) -> bool {
        if self.entity_owners.contains_key(entity_id) {
            return false;
        }
        let Some(mst) = self.mob_soul_types.get_mut(mst_id) else {
            return false;
        };
        mst.entities.insert(entity_id.clone());
        self.entity_owners.insert(entity_id.clone(), mst_id.clone());
        true
    }

    /// Remove an entity ID from a mob soul type, returning `false` if it was not present.
    pub fn remove_entity_from(&mut self, mst_id: &ResourceId, entity_id: &ResourceId) -> bool {
        let Some(mst) = self.mob_soul_types.get_mut(mst_id) else {
            return false;
        };
        if mst.entities.remove(entity_id) {
            self.entity_owners.remove(entity_id);
            true
        } else {
            false
        }
    }

    /// `AugmentLoader.onPostRegisterAugments`.
    pub fn on_post_register_augments(&mut self, json: Option<&str>) {
        let Some(content) = json else { return };
        let obj = match parse_root_object(content) {
            Ok(o) => o,
            Err(_) => {
                self.errors.add_fatal_error(
                    "Augment",
                    "An error occurred while reading configure-augments.json.",
                );
                return;
            }
        };
        for (raw_id, val) in obj {
            let Some(patch) = val.as_object() else {
                self.errors.add_error(
                    "Augment",
                    format!("Modifying {raw_id}: Expected JsonObject"),
                );
                continue;
            };
            let Some(id) = ResourceId::try_parse(&raw_id) else {
                self.errors.add_error(
                    "Augment",
                    format!("Modifying {raw_id}: Unknown augment id: {raw_id}"),
                );
                continue;
            };
            if !self.augments.contains_key(&id) {
                self.errors.add_error(
                    "Augment",
                    format!("Modifying {raw_id}: Unknown augment id: {raw_id}"),
                );
                continue;
            }
            if let Err(err) = self.modify_augment(&id, patch) {
                self.errors
                    .add_error("Augment", format!("Modifying {raw_id}: {err}"));
            }
        }
    }

    /// `AugmentModifier.modify`.
    pub fn modify_augment(
        &mut self,
        id: &ResourceId,
        obj: &BTreeMap<String, JsonValue>,
    ) -> Result<(), String> {
        let aug = self
            .augments
            .get_mut(id)
            .ok_or_else(|| format!("Unknown augment id: {id}"))?;
        if obj.contains_key("enabled") {
            aug.enabled = req_bool(obj, "enabled")?;
        }
        Ok(())
    }

    /// `FMLCommonSetupEvent` deferred resolution (`FARMLAND_MAP`, `ESSENCE_MAP`, `CRAFTING_SEED_MAP`, `CRUX_MAP`).
    pub fn on_common_setup(&mut self, probe: &dyn RegistryProbe) {
        let farmland_map = std::mem::take(&mut self.farmland_map);
        for (tier_id, block_id) in farmland_map {
            if probe.is_farmland(&block_id) {
                if let Some(tier) = self.tiers.get_mut(&tier_id) {
                    tier.farmland = Some(block_id);
                }
            } else {
                self.errors.add_error(
                    "Crop Tier",
                    format!("Modifying {tier_id}: Invalid farmland block: {block_id}"),
                );
            }
        }

        let essence_map = std::mem::take(&mut self.essence_map);
        for (tier_id, item_id) in essence_map {
            if probe.item_exists(&item_id) {
                if let Some(tier) = self.tiers.get_mut(&tier_id) {
                    tier.essence = Some(item_id);
                }
            } else {
                self.errors.add_error(
                    "Crop Tier",
                    format!("Modifying {tier_id}: Invalid essence item: {item_id}"),
                );
            }
        }

        let crafting_seed_map = std::mem::take(&mut self.crafting_seed_map);
        for (type_id, item_id) in crafting_seed_map {
            if probe.item_exists(&item_id) {
                if let Some(ct) = self.types.get_mut(&type_id) {
                    ct.crafting_seed = Some(item_id);
                }
            } else {
                self.errors.add_error(
                    "Crop Type",
                    format!("Modifying {type_id}: Invalid crafting seed item: {item_id}"),
                );
            }
        }

        let crux_map = std::mem::take(&mut self.crux_map);
        for (crop_id, maybe_block) in crux_map {
            match maybe_block {
                None => {
                    if let Some(crop) = self.crops.get_mut(&crop_id) {
                        crop.crux = None;
                    }
                }
                Some(block_id) => {
                    if probe.block_exists(&block_id) {
                        if let Some(crop) = self.crops.get_mut(&crop_id) {
                            crop.crux = Some(block_id);
                        }
                    } else {
                        self.errors.add_error(
                            "Crops",
                            format!("Modifying {crop_id}: Invalid crux block: {block_id}"),
                        );
                    }
                }
            }
        }
    }

    /// Output of `/mysticalcustomization tiers` (IDs joined by `\n`).
    pub fn format_tiers(&self) -> String {
        self.tiers
            .keys()
            .map(ResourceId::as_string)
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Output of `/mysticalcustomization types` (IDs joined by `\n`).
    pub fn format_types(&self) -> String {
        self.types
            .keys()
            .map(ResourceId::as_string)
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Output of `/mysticalcustomization crops` (IDs joined by `\n`).
    pub fn format_crops(&self) -> String {
        if self.crops.is_empty() {
            "(none)".to_owned()
        } else {
            self.crops
                .keys()
                .map(ResourceId::as_string)
                .collect::<Vec<_>>()
                .join("\n")
        }
    }

    /// Output of `/mysticalcustomization mobsoultypes` (IDs joined by `\n`).
    pub fn format_mob_soul_types(&self) -> String {
        if self.mob_soul_types.is_empty() {
            "(none)".to_owned()
        } else {
            self.mob_soul_types
                .keys()
                .map(ResourceId::as_string)
                .collect::<Vec<_>>()
                .join("\n")
        }
    }

    /// Output of `/mysticalcustomization errors`.
    pub fn format_errors(&self) -> String {
        if self.errors.is_empty() {
            "Mystical Customization: 0 errors".to_owned()
        } else {
            self.errors.format_login_messages().join("\n")
        }
    }

    /// Output of `/mysticalcustomization status`.
    pub fn format_status(&self) -> String {
        format!(
            "Mystical Customization: {} tiers, {} types, {} crops, {} mob soul types, {} errors",
            self.tiers.len(),
            self.types.len(),
            self.crops.len(),
            self.mob_soul_types.len(),
            self.errors.count()
        )
    }
}

fn parse_root_object(content: &str) -> Result<BTreeMap<String, JsonValue>, String> {
    match parse_json(content)? {
        JsonValue::Object(map) => Ok(map),
        _ => Err("Expected root JSON value to be an object".to_owned()),
    }
}

fn parse_ingredient(obj: &BTreeMap<String, JsonValue>) -> Result<LazyIngredient, String> {
    if obj.contains_key("tag") {
        Ok(LazyIngredient::Tag(req_string(obj, "tag")?))
    } else if obj.contains_key("item") {
        let id = ResourceId::parse(&req_string(obj, "item")?)?;
        let components = match obj.get("components") {
            Some(JsonValue::Object(map)) => {
                for key in map.keys() {
                    let clean = key.strip_prefix('!').unwrap_or(key);
                    ResourceId::parse(clean).map_err(|_| {
                        format!("Invalid component id '{key}' in ingredient components")
                    })?;
                }
                Some(JsonValue::Object(map.clone()))
            }
            Some(_) => {
                return Err("Expected ingredient 'components' to be a JsonObject".to_owned());
            }
            None => None,
        };
        Ok(LazyIngredient::Item { id, components })
    } else {
        Err("Ingredient must have either 'item' or 'tag' property".to_owned())
    }
}

fn apply_recipe_config(recipes: &mut CropRecipes, obj: &BTreeMap<String, JsonValue>) -> Result<(), String> {
    if obj.contains_key("crafting") {
        recipes.seed_crafting = req_bool(obj, "crafting")?;
    }
    if obj.contains_key("infusion") {
        recipes.seed_infusion = req_bool(obj, "infusion")?;
    }
    if obj.contains_key("reprocessor") {
        recipes.seed_reprocessor = req_bool(obj, "reprocessor")?;
    }
    Ok(())
}
