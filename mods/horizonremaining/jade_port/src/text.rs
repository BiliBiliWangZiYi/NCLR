//! `ThemeHelper`'s text colours, `JadeClient.format`, `JadeLanguages` and
//! `DisplayHelper.stripColor`.
use crate::cx;
use crate::json::J;
use crate::render::{decimal, theme};
use crate::ui::MessageType;
use mod_api::Text;
use mod_api::text::{TextContent, TextStyle};
use regex::Regex;
use std::cell::RefCell;
use std::collections::HashMap;

/// `I18n.get`.
pub fn i18n(key: &str) -> String {
    template(key).unwrap_or_else(|| key.into())
}

pub fn template(key: &str) -> Option<String> {
    cx::host(|h| h.translate(key)).flatten()
}

/// `JadeUI.hasTranslation`.
pub fn has(key: &str) -> bool {
    template(key).is_some()
}

pub fn tr(key: &str, args: impl IntoIterator<Item = Text>) -> Text {
    Text::translate(key, args.into_iter().collect())
}

/// An empty component with these appended.
pub fn join(parts: impl IntoIterator<Item = Text>) -> Text {
    let mut out = lit("");
    out.children.extend(parts);
    out
}

pub fn lit(s: impl Into<String>) -> Text {
    Text::literal(s)
}

/// A `MessageFormat` argument.
#[derive(Clone, Debug)]
pub enum Arg {
    N(f64),
    S(String),
}

impl From<i32> for Arg {
    fn from(v: i32) -> Self {
        Arg::N(f64::from(v))
    }
}
impl From<&str> for Arg {
    fn from(v: &str) -> Self {
        Arg::S(v.into())
    }
}
impl From<String> for Arg {
    fn from(v: String) -> Self {
        Arg::S(v)
    }
}

/// `NumberFormat.getInstance`: thousands separators, at most three decimals.
fn number(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    let (int, frac) = s.split_once('.').map_or((s, None), |(a, b)| (a, Some(b)));
    let (sign, int) = int.strip_prefix('-').map_or(("", int), |i| ("-", i));
    let mut out = String::from(sign);
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if let Some(f) = frac {
        out.push('.');
        out.push_str(f);
    }
    out
}

/// `ChoiceFormat.format`.
fn choice(pattern: &str, v: f64) -> Option<String> {
    let mut chosen = None;
    for (i, part) in pattern.split('|').enumerate() {
        let at = part.find(['#', '<', '\u{2264}'])?;
        let sep = part[at..].chars().next()?;
        let limit: f64 = part[..at].trim().parse().ok()?;
        let body = &part[at + sep.len_utf8()..];
        if i == 0 || if sep == '<' { v > limit } else { v >= limit } {
            chosen = Some(body.to_string());
        } else {
            break;
        }
    }
    chosen
}

/// `MessageFormat.format`; `None` for a pattern Java refuses.
pub fn message_format(pattern: &str, args: &[Arg]) -> Option<String> {
    let mut out = String::new();
    let mut chars = pattern.chars().peekable();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        match c {
            '\'' if chars.peek() == Some(&'\'') => {
                chars.next();
                out.push('\'');
            }
            '\'' => quoted = !quoted,
            '{' if !quoted => {
                let (mut depth, mut body) = (1, String::new());
                loop {
                    let c = chars.next()?;
                    depth += i32::from(c == '{') - i32::from(c == '}');
                    if depth == 0 {
                        break;
                    }
                    body.push(c);
                }
                let mut parts = body.splitn(3, ',');
                let index: usize = parts.next()?.trim().parse().ok()?;
                let (kind, style) = (parts.next().map(str::trim), parts.next());
                let Some(arg) = args.get(index) else {
                    out.push_str(&format!("{{{index}}}"));
                    continue;
                };
                match (kind, arg) {
                    (None | Some("number"), Arg::N(v)) => out.push_str(&number(*v)),
                    (None, Arg::S(s)) => out.push_str(s),
                    (Some("choice"), Arg::N(v)) => out.push_str(&choice(style?, *v)?),
                    _ => return None,
                }
            }
            c => out.push(c),
        }
    }
    Some(out)
}

/// `JadeClient.formatString`.
pub fn format_string(key: &str, args: &[Arg]) -> String {
    let pattern = i18n(key);
    message_format(&pattern, args).unwrap_or_else(|| {
        let args = args.iter().map(|a| lit(match a {
            Arg::N(v) => decimal(*v, 2),
            Arg::S(s) => s.clone(),
        }));
        cx::string(&tr(key, args))
    })
}

/// `NarrationHelper.number`.
pub fn narrate_number(i: i32) -> String {
    if i >= 0 { i.to_string() } else { format_string("narration.jade.negative", &[(-i).into()]) }
}

pub fn hex(color: u32) -> String {
    format!("#{:06X}", color & 0xFFFFFF)
}

pub fn colored(mut t: Text, rgb: u32) -> Text {
    t.style.color = Some(hex(rgb));
    t
}

pub fn named(mut t: Text, color: &str) -> Text {
    t.style.color = Some(color.into());
    t
}

fn themed(t: Text, ty: MessageType) -> Text {
    let c = theme().map_or(0xA0A0A0, |t| t.colors.get(ty));
    colored(t, c)
}

pub fn info(t: Text) -> Text {
    themed(t, MessageType::Info)
}
pub fn success(t: Text) -> Text {
    themed(t, MessageType::Success)
}
pub fn warning(t: Text) -> Text {
    themed(t, MessageType::Warning)
}
pub fn danger(t: Text) -> Text {
    themed(t, MessageType::Danger)
}
pub fn failure(t: Text) -> Text {
    themed(t, MessageType::Failure)
}
pub fn title(t: Text) -> Text {
    themed(strip_color(t), MessageType::Title)
}
/// A number shown as `dfCommas` does.
pub fn num(v: f64) -> Text {
    lit(decimal(v, 2))
}

/// `ThemeHelper.seconds`.
pub fn seconds(ticks: i32, tick_rate: f32, one_part: bool) -> Text {
    let mut s = (ticks as f32 / tick_rate).floor() as i32;
    let f = |key: &str, args: &[Arg]| info(lit(format_string(key, args)));
    if s >= 3600 {
        let hours = s / 3600;
        let minutes = s % 3600 / 60;
        return if one_part || minutes == 0 {
            f("jade.hours", &[hours.into()])
        } else {
            f("jade.hours_minutes", &[hours.into(), minutes.into()])
        };
    }
    if s >= 60 {
        let minutes = s / 60;
        s %= 60;
        return if one_part || s == 0 {
            f("jade.minutes", &[minutes.into()])
        } else {
            f("jade.minutes_seconds", &[minutes.into(), s.into()])
        };
    }
    f("jade.seconds", &[s.into()])
}

/// `StringUtil.formatTickDuration`.
pub fn tick_duration(ticks: i32, tick_rate: f32) -> String {
    let s = (ticks as f32 / tick_rate).floor() as i32;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h:02}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

/// `ChatFormatting.stripFormatting`.
pub fn strip_codes(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        let code = |c: &char| c.is_ascii_digit() || matches!(c.to_ascii_lowercase(), 'a'..='f' | 'k'..='o' | 'r');
        if c == '\u{a7}' && chars.peek().is_some_and(code) {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

fn strip_color_codes(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        let code = |c: &char| c.is_ascii_digit() || matches!(c.to_ascii_lowercase(), 'a'..='f');
        if c == '\u{a7}' && chars.peek().is_some_and(code) {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

/// `DisplayHelper.stripColor`. The parts keep their translation, so the text stays the same.
pub fn strip_color(mut t: Text) -> Text {
    t.style.color = None;
    if let TextContent::Literal(s) = &mut t.content {
        *s = strip_color_codes(s);
    }
    t.children = t.children.into_iter().map(strip_color).collect();
    t
}

/// A `Style` from its JSON (`Style.Serializer`).
pub fn style_of(j: &J) -> TextStyle {
    let mut style = TextStyle::default();
    let flag = |k: &str| j.get(k).and_then(J::bool);
    style.color = j.get("color").and_then(J::str).map(String::from);
    style.bold = flag("bold");
    style.italic = flag("italic");
    style.underlined = flag("underlined");
    style.strikethrough = flag("strikethrough");
    style.obfuscated = flag("obfuscated");
    style.font = j.get("font").and_then(J::str).map(String::from);
    style.insertion = j.get("insertion").and_then(J::str).map(String::from);
    style
}

/// `a.applyTo(b)`.
pub fn apply_style(a: TextStyle, b: TextStyle) -> TextStyle {
    let mut out = b;
    out.color = a.color.or(out.color);
    out.shadow_color = a.shadow_color.or(out.shadow_color);
    out.bold = a.bold.or(out.bold);
    out.italic = a.italic.or(out.italic);
    out.underlined = a.underlined.or(out.underlined);
    out.strikethrough = a.strikethrough.or(out.strikethrough);
    out.obfuscated = a.obfuscated.or(out.obfuscated);
    out.click = a.click.or(out.click);
    out.hover = a.hover.or(out.hover);
    out.insertion = a.insertion.or(out.insertion);
    out.font = a.font.or(out.font);
    out
}

// ---- JadeLanguages ---------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TokenType {
    Separator,
    Word,
    LeftBracket,
    RightBracket,
    Symbol,
    Colon,
}

#[derive(Default)]
struct Languages {
    tokens: Vec<(TokenType, Regex)>,
    name_classes: Vec<(String, Regex)>,
    rtl: bool,
    clean: HashMap<String, String>,
}

thread_local! {
    static LANG: RefCell<Languages> = RefCell::default();
}

/// The lenient JSON of `jade.metadata`: `{lang:[en_us],nameClasses:{}}`.
fn lenient(s: &str) -> Option<J> {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            out.push(c);
            while let Some(c) = chars.next() {
                out.push(c);
                match c {
                    '\\' => out.extend(chars.next()),
                    '"' => break,
                    _ => {}
                }
            }
        } else if c.is_alphanumeric() || c == '_' {
            let mut word = String::from(c);
            while let Some(c) = chars.next_if(|c| c.is_alphanumeric() || matches!(c, '_' | '-')) {
                word.push(c);
            }
            if matches!(word.as_str(), "true" | "false" | "null") || word.parse::<f64>().is_ok() {
                out.push_str(&word);
            } else {
                out.push_str(&format!("\"{word}\""));
            }
        } else {
            out.push(c);
        }
    }
    J::parse(&out).ok()
}

/// `JadeLanguages.onResourceManagerReload`; `lang` is the selected language.
pub fn reload_languages(lang: &str) -> Result<(), String> {
    LANG.with_borrow_mut(|l| {
        *l = Languages::default();
        let meta = lenient(&i18n("jade.metadata")).ok_or("jade.metadata is not JSON")?;
        let langs = meta.get("lang").and_then(J::arr).ok_or("jade.metadata has no lang")?;
        if !langs.iter().any(|v| v.str() == Some(lang)) {
            return Ok(());
        }
        l.rtl = meta.get("rtl").and_then(J::bool).unwrap_or(false);
        let full = |v: &J| Regex::new(&format!("^(?:{})$", v.str().unwrap_or_default())).map_err(|e| e.to_string());
        for (k, v) in meta.get("tokens").and_then(J::obj).unwrap_or_default() {
            let ty = match k.as_str() {
                "separator" => TokenType::Separator,
                "left_bracket" => TokenType::LeftBracket,
                "right_bracket" => TokenType::RightBracket,
                "symbol" => TokenType::Symbol,
                "colon" => TokenType::Colon,
                _ => return Err(format!("unknown token type {k}")),
            };
            l.tokens.push((ty, full(v)?));
        }
        l.tokens.sort_by_key(|t| t.0 as u8);
        for (k, v) in meta.get("nameClasses").and_then(J::obj).unwrap_or_default() {
            l.name_classes.push((k.clone(), full(v)?));
        }
        Ok(())
    })
}

/// Titles that some packs replace with a picture from a font.
const HACKY: [&str; 7] = [
    "container.crafter",
    "container.inventory",
    "container.crafting",
    "container.chest",
    "entity.minecraft.chest_boat",
    "event.minecraft.raid",
    "entity.minecraft.ender_dragon",
];

/// `isPuaString`: only private use characters and spaces.
fn is_pua(s: &str) -> bool {
    s.chars().all(|c| {
        matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{ffffd}' | '\u{100000}'..='\u{10fffd}')
            || matches!(c, ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}')
    })
}

/// The part of `onResourceManagerReload` for packs with such titles: what their keys say in the other packs.
/// `files` are the language files, the lowest pack first.
pub fn reload_clean(files: impl FnOnce() -> Vec<Vec<u8>>) {
    let mut all: HashMap<String, String> = HashMap::new();
    if HACKY.iter().any(|k| is_pua(&i18n(k))) {
        let mut hacky_keys: Vec<String> = Vec::new();
        // `Language.UNSUPPORTED_FORMAT_PATTERN`.
        let numbers = Regex::new(r"%(\d+\$)?[\d.]*[df]");
        let plain = |v: &str| numbers.as_ref().map_or_else(|_| v.into(), |r| r.replace_all(v, "%${1}s").into_owned());
        for file in files() {
            let file = J::parse(&String::from_utf8_lossy(&file));
            let entries = file.as_ref().ok().and_then(J::obj).unwrap_or_default();
            let mut of: HashMap<&str, &str> =
                entries.iter().filter_map(|(k, v)| Some((k.as_str(), v.str()?))).collect();
            if HACKY.iter().any(|k| of.get(k).is_some_and(|v| is_pua(v))) {
                of.retain(|k, v| {
                    let pua = is_pua(v);
                    if pua {
                        hacky_keys.push((*k).to_owned());
                    }
                    !pua
                });
            }
            all.extend(of.into_iter().map(|(k, v)| (k.to_owned(), plain(v))));
        }
        all.retain(|k, _| hacky_keys.contains(k));
    }
    LANG.with_borrow_mut(|l| l.clean = all);
}

/// `toCleanTranslation`.
pub fn clean(text: Text) -> Text {
    let known = LANG.with_borrow(|l| match &text.content {
        _ if l.clean.is_empty() => None,
        TextContent::Translatable { key, arguments, .. } if arguments.is_empty() => l.clean.get(key.as_str()).cloned(),
        _ => None,
    });
    let Some(known) = known else { return text };
    let mut out = lit(known).with_style(text.style);
    out.children = text.children.into_iter().map(clean).collect();
    out
}

pub fn is_rtl() -> bool {
    LANG.with_borrow(|l| l.rtl)
}

pub fn name_class(name: &str) -> String {
    LANG.with_borrow(|l| {
        l.name_classes.iter().find(|c| c.1.is_match(name)).map_or_else(|| "other".into(), |c| c.0.clone())
    })
}

pub fn classify(s: &str) -> TokenType {
    if s.chars().all(char::is_whitespace) {
        return TokenType::Separator;
    }
    LANG.with_borrow(|l| {
        if !l.tokens.is_empty() {
            return l.tokens.iter().find(|t| t.1.is_match(s)).map_or(TokenType::Word, |t| t.0);
        }
        match s {
            "(" | "[" | "<" => TokenType::LeftBracket,
            ")" | "]" | ">" => TokenType::RightBracket,
            ":" => TokenType::Colon,
            "|" | "-" | "," | "/" | "&" => TokenType::Symbol,
            _ => TokenType::Word,
        }
    })
}

/// `StringUtils.capitalize`.
pub fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// Counts by key, kept in first-seen order.
pub type Counts = HashMap<String, i32>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_formats_follow_java() {
        assert_eq!(message_format("{0}h {1}m", &[1234.into(), 5.into()]).as_deref(), Some("1,234h 5m"));
        let p = "{0} {1,choice,0#Buckets|1#Bucket|1.0<Buckets}";
        for (v, want) in [(0.0, "a Buckets"), (1.0, "a Bucket"), (1.5, "a Buckets")] {
            assert_eq!(message_format(p, &["a".into(), Arg::N(v)]).as_deref(), Some(want));
        }
        assert_eq!(message_format("it''s '{0}'", &[]).as_deref(), Some("it's {0}"));
        assert_eq!(message_format("{0", &[]), None);
    }

    #[test]
    fn metadata_is_lenient_json() {
        let j = lenient(r#"{lang:[fr_fr],nameClasses:{feminine:"[^ ]*(ion|\\s.+|$)"}}"#).unwrap();
        assert_eq!(j.get("lang").and_then(J::arr).unwrap()[0].str(), Some("fr_fr"));
        assert_eq!(tick_duration(24000, 20.0), "20:00");
    }
}
