//! Texts with `§` codes, and the numbers written in them.

use mod_api::Text;
use mod_api::text::{TextContent, TextRelation};
use mod_api::text::TextStyle;

pub const CODES: [u32; 16] = [
    0x000000, 0x0000AA, 0x00AA00, 0x00AAAA, 0xAA0000, 0xAA00AA, 0xFFAA00, 0xAAAAAA, 0x555555, 0x5555FF, 0x55FF55, 0x55FFFF, 0xFF5555, 0xFF55FF, 0xFFFF55, 0xFFFFFF,
];

/// The hour, the minute and the second where the player is.
#[cfg(windows)]
pub fn wall() -> [u16; 3] {
    // Windows' SYSTEMTIME: year, month, day of the week, day, hour, minute, second, millisecond.
    unsafe extern "system" {
        safe fn GetLocalTime(out: &mut [u16; 8]);
    }
    let mut now = [0; 8];
    GetLocalTime(&mut now);
    [now[4], now[5], now[6]]
}
#[cfg(not(windows))]
pub fn wall() -> [u16; 3] {
    #[cfg(not(target_arch = "wasm32"))]
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) % 86_400;
    #[cfg(target_arch = "wasm32")]
    let now = crate::clock::unix_secs() % 86_400;
    [now / 3600, now / 60 % 60, now % 60].map(|n| n as u16)
}
/// `text` without its `§` codes.
pub fn plain(text: &str) -> String {
    if !text.contains('§') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}
/// `&a` as the game writes it: `§a`.
pub fn amp(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    chars.iter().enumerate().map(|(n, c)| if *c == '&' && chars.get(n + 1).is_some_and(|c| "0123456789abcdefklmnorABCDEFKLMNOR".contains(*c)) { '§' } else { *c }).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub text: String,
    /// None where the text says nothing of it.
    pub rgb: Option<u32>,
    pub bold: bool,
    pub marks: [bool; 4],
}
/// `text` cut at its `§` codes.
pub fn spans(text: &str) -> Vec<Span> {
    let new = |rgb| Span { text: String::new(), rgb, bold: false, marks: [false; 4] };
    let (mut out, mut now) = (Vec::new(), new(None));
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '§' {
            now.text.push(c);
            continue;
        }
        let Some(code) = chars.next().map(|c| c.to_ascii_lowercase()) else { break };
        if !now.text.is_empty() {
            out.push(now.clone());
            now.text.clear();
        }
        if let Some(n) = code.to_digit(16) {
            now = new(Some(CODES[n as usize]));
        } else if code == 'r' {
            now = new(None);
        } else if code == 'l' {
            now.bold = true;
        } else if let Some(n) = "onmk".find(code) {
            now.marks[n] = true;
        }
    }
    if !now.text.is_empty() {
        out.push(now);
    }
    out
}
/// A text of the game's, from one with `§` codes.
pub fn styled(line: &str) -> Text {
    spans(line).into_iter().fold(Text::literal(""), |text, span| {
        let mut style = TextStyle::default();
        style.color = Some(format!("#{:06X}", span.rgb.unwrap_or(0xFF_FFFF)));
        style.bold = Some(span.bold);
        let [italic, underlined, struck, obfuscated] = span.marks.map(Some);
        (style.italic, style.underlined, style.strikethrough, style.obfuscated) = (italic, underlined, struck, obfuscated);
        text.append(Text::literal(span.text).with_style(style))
    })
}
/// A line of a tooltip, in the colours its text has: the game draws nothing of one whose own colour is 0.
pub fn tip(line: &str) -> (Text, u32) {
    (styled(line), u32::MAX)
}
/// The code of the game's colour nearest to `rgb`.
fn code(rgb: u32) -> char {
    let far = |of: u32| -> i32 { [16, 8, 0].iter().map(|at| ((rgb >> at & 0xFF) as i32 - (of >> at & 0xFF) as i32).pow(2)).sum() };
    let n = (0..CODES.len()).min_by_key(|&n| far(CODES[n])).unwrap_or(15);
    char::from_digit(n as u32, 16).unwrap_or('f')
}
/// `new` with what a click on `old` does and the pointer over it shows.
pub fn alike(mut new: Text, old: &Text) -> Text {
    fn find<T>(text: &Text, of: &dyn Fn(&Text) -> Option<T>) -> Option<T> {
        of(text).or_else(|| text.children.iter().find_map(|child| find(child, of)))
    }
    new.style.click = find(old, &|t| t.style.click.clone());
    new.style.hover = find(old, &|t| t.style.hover.clone());
    new
}
/// A text of the game's as one line with `§` codes.
pub fn flat(text: &Text) -> String {
    fn walk(text: &Text, look: (Option<char>, bool), last: &mut (Option<char>, bool), out: &mut String) {
        const NAMES: [&str; 16] = [
            "black", "dark_blue", "dark_green", "dark_aqua", "dark_red", "dark_purple", "gold", "gray", "dark_gray", "blue", "green", "aqua", "red", "light_purple", "yellow", "white",
        ];
        let own = text.style.color.as_deref().and_then(|name| match name.strip_prefix('#') {
            Some(hex) => u32::from_str_radix(hex, 16).ok().map(code),
            None => char::from_digit(NAMES.iter().position(|n| *n == name)? as u32, 16),
        });
        let look = (own.or(look.0), text.style.bold.unwrap_or(look.1));
        if let TextContent::Literal(line) = &text.content && !line.is_empty() {
            if look != *last {
                if let Some(c) = look.0 {
                    out.extend(['§', c]);
                } else {
                    out.push_str("§r");
                }
                if look.1 {
                    out.push_str("§l");
                }
                *last = look;
            }
            out.push_str(line);
        }
        text.visit_children(|child, of| {
            // What shows under the pointer isn't of the line.
            if !matches!(of, TextRelation::HoverText | TextRelation::HoverEntityName) {
                walk(child, look, last, out);
            }
        });
    }
    let mut out = String::new();
    walk(text, (None, false), &mut (None, false), &mut out);
    out
}

/// "XIV" as 14, "14" as well; 0 for anything else.
pub fn roman(text: &str) -> u32 {
    if let Ok(n) = text.parse() {
        return n;
    }
    let worth = |c| match c { 'I' => 1, 'V' => 5, 'X' => 10, 'L' => 50, 'C' => 100, 'D' => 500, 'M' => 1000, _ => 0 };
    let (mut sum, mut most) = (0, 0);
    for n in text.chars().rev().map(worth) {
        if n == 0 {
            return 0;
        }
        if n < most { sum -= n } else { (sum, most) = (sum + n, n) }
    }
    sum
}
/// 1234567 as "1 234 567".
pub fn long(n: f64) -> String {
    let digits = format!("{:.0}", n.abs());
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(c);
    }
    if n <= -0.5 { format!("-{out}") } else { out }
}
/// 1234567 as "1,2M".
pub fn short(n: f64) -> String {
    let (of, end) = match n.abs() { a if a >= 1e9 => (1e9, "B"), a if a >= 1e6 => (1e6, "M"), a if a >= 1e3 => (1e3, "k"), _ => return format!("{n:.0}") };
    format!("{:.1}{end}", n / of).replace('.', ",")
}
/// 4.25 as "4,3" with one decimal place.
pub fn cut(n: f64, places: usize) -> String {
    format!("{n:.places$}").replace('.', ",")
}
/// The number a text starts with, its commas left out.
pub fn number(text: &str) -> Option<f64> {
    let text: String = text.trim().chars().take_while(|c| c.is_ascii_digit() || ",.-".contains(*c)).filter(|c| *c != ',').collect();
    text.trim_end_matches('.').parse().ok()
}
/// Seconds as "1h 2m 3s".
pub fn span(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match (h, m) { (0, 0) => format!("{s}s"), (0, _) => format!("{m}m {s}s"), _ => format!("{h}h {m}m {s}s") }
}
/// What stands between `start` and `end`; an empty `end` is the end of the text.
pub fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let rest = text.split_once(start)?.1;
    if end.is_empty() { Some(rest) } else { Some(rest.split_once(end)?.0) }
}
/// The name of who wrote a message of the party's, and what they wrote.
pub fn party(line: &str) -> Option<(&str, &str)> {
    let (who, said) = line.strip_prefix("Party > ")?.split_once(": ")?;
    let who = who.rsplit("] ").next()?.split(' ').next()?;
    Some((who, said))
}pub fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for part in bytes.chunks(3) {
        let all = part.iter().chain([0; 2].iter()).take(3).fold(0u32, |n, b| n << 8 | u32::from(*b));
        for n in 0..4 {
            out.push(if n > part.len() { '=' } else { char::from(SIGNS[(all >> (18 - 6 * n) & 63) as usize]) });
        }
    }
    out
}
