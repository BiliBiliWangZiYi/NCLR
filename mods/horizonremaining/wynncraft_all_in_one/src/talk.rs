//! Who a chat line is from, chat tabs, nicknames, and Wynncraft's two old scripts. Patterns and
//! alphabets follow Wynntils (LGPL-3.0).
use mod_api::Text;
use mod_api::text::{TextContent, TextHover};
use crate::world::inside;
use mod_api::{CursorShape, DrawContext};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// The game's own lines; as a tab, everything.
    #[default]
    All,
    Global,
    Local,
    Guild,
    Party,
    Private,
    Shout,
}

pub const TABS: [(Kind, &str); 7] = [
    (Kind::All, "All"),
    (Kind::Global, "Global"),
    (Kind::Local, "Local"),
    (Kind::Guild, "Guild"),
    (Kind::Party, "Party"),
    (Kind::Private, "Private"),
    (Kind::Shout, "Shout"),
];

fn first_colour(text: &Text) -> Option<&str> {
    fn look<'a>(text: &'a Text, inherited: Option<&'a str>) -> Option<Option<&'a str>> {
        let own = text.style.color.as_deref().or(inherited);
        let here = matches!(&text.content, TextContent::Literal(literal) if !literal.trim().is_empty());
        if here { Some(own) } else { text.children.iter().find_map(|child| look(child, own)) }
    }
    look(text, None).flatten()
}

pub fn kind(message: &Text) -> Kind {
    /// The pen move every marked channel begins with.
    const MARK: char = '\u{CFFFC}';
    let plain = message.plain();
    let plain = plain.trim_start();
    let colour = first_colour(message).unwrap_or("white").to_ascii_lowercase();
    let is = |name: &str, hex: &str| colour == name || colour == hex;
    if plain.starts_with(MARK) {
        return if is("aqua", "#55ffff") {
            Kind::Guild
        } else if is("yellow", "#ffff55") {
            Kind::Party
        } else if colour == "#ddcc99" {
            Kind::Private
        } else if colour == "#bd45ff" && plain.contains("shouts:") {
            Kind::Shout
        } else {
            Kind::All
        };
    }
    // A level badge: two signs that frame it, then its digits.
    let mut signs = plain.chars();
    let framed = signs.by_ref().take(2).filter(|c| ('\u{E040}'..='\u{E059}').contains(c)).count() == 2;
    if !(framed && signs.next().is_some_and(|c| ('\u{E060}'..='\u{E069}').contains(&c))) {
        Kind::All
    } else if is("gray", "#aaaaaa") {
        Kind::Global
    } else if is("white", "#ffffff") {
        Kind::Local
    } else {
        Kind::All
    }
}

/// The lines the mod shows itself, so a tab can take some away and bring them back.
#[derive(Default)]
pub struct Tabs {
    pub tab: Kind,
    /// Tabs that got a line while another one was open.
    unread: Vec<Kind>,
    /// Where the buttons are, while the chat is open.
    buttons: Vec<([f32; 4], Kind)>,
    /// A clicked tab, until the next tick opens it.
    pub wanted: Option<Kind>,
    lines: VecDeque<(u64, Kind, Text)>,
    next: u64,
}

/// What must happen to the chat, by tag.
#[derive(Default)]
pub struct Change {
    pub remove: Vec<String>,
    pub add: Vec<(String, Text)>,
}

fn tag(id: u64) -> String {
    format!("line{id}")
}

impl Tabs {
    fn shows(&self, kind: Kind) -> bool {
        self.tab == Kind::All || self.tab == kind
    }

    /// Keeps a line; gives its tag, and whether the open tab shows it. `always` is for what the
    /// player must see in any tab.
    pub fn keep(&mut self, line: Text, kind: Kind, always: bool) -> (String, bool) {
        const MOST: usize = 100;
        let id = self.next;
        self.next += 1;
        self.lines.push_back((id, kind, line));
        if self.lines.len() > MOST {
            self.lines.pop_front();
        }
        let shown = always || self.shows(kind);
        if !shown && !self.unread.contains(&kind) {
            self.unread.push(kind);
        }
        (tag(id), shown)
    }

    pub fn open(&mut self, tab: Kind) -> Change {
        if tab == self.tab {
            return Change::default();
        }
        self.tab = tab;
        self.unread.retain(|kind| tab != Kind::All && *kind != tab);
        let remove = self.lines.iter().map(|(id, ..)| tag(*id)).collect();
        let shown = self.lines.iter().filter(|(_, kind, _)| self.shows(*kind));
        Change { remove, add: shown.map(|(id, _, line)| (tag(*id), line.clone())).collect() }
    }

    /// The row of buttons above the box the player types in.
    pub fn draw(&mut self, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
        const HIGH: f32 = 12.0;
        let y = draw.size()[1] - 38.0;
        let mut x = 2.0;
        self.buttons.clear();
        for (kind, name) in TABS {
            let wide = draw.text_width(name) + 12.0;
            let rect = [x, y, wide, HIGH];
            let (open, over) = (kind == self.tab, inside(rect, mouse));
            draw.fill(rect, if open { 0xE030_3038 } else if over { 0xB000_0000 } else { 0x8000_0000 });
            draw.text(name, [x + 6.0, y + 2.0], colour(kind), true);
            if open {
                draw.fill([x, y + HIGH - 1.0, wide, 1.0], colour(kind));
            } else if self.unread.contains(&kind) {
                draw.fill([x + wide - 4.0, y + 2.0, 2.0, 2.0], 0xFFFF_5555);
            }
            if over {
                draw.request_cursor(CursorShape::PointingHand);
            }
            self.buttons.push((rect, kind));
            x += wide + 2.0;
        }
    }

    pub fn pressed(&mut self, at: [f32; 2]) -> bool {
        self.wanted = self.buttons.iter().find(|(rect, _)| inside(*rect, at)).map(|(_, kind)| *kind);
        self.wanted.is_some()
    }

    pub fn next(&self) -> Kind {
        let at = TABS.iter().position(|(tab, _)| *tab == self.tab).unwrap_or(0);
        TABS[(at + 1) % TABS.len()].0
    }
}

/// The colour Wynncraft writes such lines in.
fn colour(kind: Kind) -> u32 {
    match kind {
        Kind::All => 0xFF55_FF55,
        Kind::Global => 0xFFAA_AAAA,
        Kind::Local => 0xFFFF_FFFF,
        Kind::Guild => 0xFF55_FFFF,
        Kind::Party => 0xFFFF_FF55,
        Kind::Private => 0xFFDD_CC99,
        Kind::Shout => 0xFFBD_45FF,
    }
}

pub fn named(name: &str) -> Option<Kind> {
    TABS.iter().find(|(_, tab)| tab.eq_ignore_ascii_case(name.trim())).map(|(kind, _)| *kind)
}

pub fn name(kind: Kind) -> &'static str {
    TABS.iter().find(|(tab, _)| *tab == kind).map_or("All", |(_, name)| name)
}

/// `Nick's real name is User` as `(Nick, User)`.
fn real_name(hover: &str) -> Option<(&str, &str)> {
    let (nick, name) = hover.split_once(" real name is ").or_else(|| hover.split_once(" real username is "))?;
    let nick = nick.trim_end_matches('s').trim_end_matches('\'').trim();
    let name = name.split_whitespace().next()?;
    (!nick.is_empty() && crate::party::is_player_name(name)).then_some((nick, name))
}

/// The real name behind the first nickname.
pub fn hidden_name(text: &Text) -> Option<String> {
    let own = match &text.style.hover {
        Some(TextHover::Text(hover)) => real_name(&crate::feeds::bare(&hover.plain())).map(|(_, name)| name.to_owned()),
        _ => None,
    };
    own.or_else(|| text.children.iter().find_map(hidden_name))
}

/// Writes the real name for each nickname, or after it.
pub fn reveal(text: &mut Text, keep_nick: bool) -> bool {
    fn swap(text: &mut Text, nick: &str, name: &str) -> bool {
        if let TextContent::Literal(literal) = &mut text.content
            && literal.contains(nick)
        {
            *literal = literal.replacen(nick, name, 1);
            return true;
        }
        text.children.iter_mut().any(|child| swap(child, nick, name))
    }
    let known = match &text.style.hover {
        Some(TextHover::Text(hover)) => {
            let hover = crate::feeds::bare(&hover.plain());
            real_name(&hover).map(|(nick, name)| (nick.to_owned(), if keep_nick { format!("{nick} ({name})") } else { name.to_owned() }))
        }
        _ => None,
    };
    if let Some((nick, name)) = known
        && swap(text, &nick, &name)
    {
        return true;
    }
    text.children.iter_mut().fold(false, |changed, child| reveal(child, keep_nick) | changed)
}

const WYNNIC_A: u32 = '⒜' as u32;
const WYNNIC_ONE: u32 = '⑴' as u32;
const GAVELLIAN_A: u32 = 'ⓐ' as u32;
/// How the Wynnic marks for a full stop and the like are written.
const MARKS: [(char, char); 3] = [('.', '０'), ('!', '１'), ('?', '２')];
const NUMBERS: [u32; 12] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 50, 100];

fn letter(c: char, first: u32) -> Option<char> {
    let place = (c as u32).checked_sub(first).filter(|n| *n < 26)?;
    char::from_u32('a' as u32 + place)
}

/// Both scripts in English letters. None when the text has neither.
pub fn read(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut sum = 0;
    let mut found = false;
    for c in text.chars() {
        if let Some(n) = (c as u32).checked_sub(WYNNIC_ONE).and_then(|n| NUMBERS.get(n as usize)) {
            sum += n;
            found = true;
            continue;
        }
        if sum > 0 {
            out.push_str(&std::mem::take(&mut sum).to_string());
        }
        let known = letter(c, WYNNIC_A).or_else(|| letter(c, GAVELLIAN_A));
        let known = known.or_else(|| MARKS.iter().find(|(_, mark)| *mark == c).map(|(plain, _)| *plain));
        found |= known.is_some();
        out.push(known.unwrap_or(c));
    }
    if sum > 0 {
        out.push_str(&sum.to_string());
    }
    found.then_some(out)
}

/// Turns every part in an old script into English, with the original in its hover text.
pub fn translate(text: &mut Text) -> bool {
    let mut changed = false;
    if let TextContent::Literal(literal) = &mut text.content
        && let Some(english) = read(literal)
    {
        let old = std::mem::replace(literal, english);
        text.style.hover.get_or_insert_with(|| TextHover::Text(Box::new(Text::literal(old))));
        changed = true;
    }
    text.children.iter_mut().fold(changed, |changed, child| translate(child) | changed)
}

fn wynnic(text: &str) -> String {
    const MOST: u32 = 5000;
    let mut out = String::new();
    let mut digits = String::new();
    let number = |digits: &mut String, out: &mut String| {
        if digits.is_empty() {
            return;
        }
        match std::mem::take(digits).parse::<u32>() {
            Ok(mut n) if n <= MOST => {
                for (i, worth) in NUMBERS.iter().enumerate().rev() {
                    while n >= *worth {
                        out.extend(char::from_u32(WYNNIC_ONE + i as u32));
                        n -= worth;
                    }
                }
            }
            _ => out.push('∞'),
        }
    };
    for c in text.to_lowercase().chars() {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        number(&mut digits, &mut out);
        let mark = MARKS.iter().find(|(plain, _)| *plain == c).map(|(_, mark)| *mark);
        out.push(mark.unwrap_or_else(|| in_script(c, WYNNIC_A)));
    }
    number(&mut digits, &mut out);
    out
}

fn in_script(c: char, first: u32) -> char {
    if c.is_ascii_lowercase() { char::from_u32(first + (c as u32 - 'a' as u32)).unwrap_or(c) } else { c }
}

/// Writes `[[words]]` in Wynnic and `<<words>>` in Gavellian. None when there are no brackets.
pub fn write(message: &str) -> Option<String> {
    let gavellian = |text: &str| text.to_lowercase().chars().map(|c| in_script(c, GAVELLIAN_A)).collect::<String>();
    let mut out = String::new();
    let mut rest = message;
    let mut found = false;
    while let Some(start) = rest.find("[[").into_iter().chain(rest.find("<<")).min() {
        let old = rest[start..].starts_with("[[");
        let inside = &rest[start + 2..];
        let Some(end) = inside.find(if old { "]]" } else { ">>" }) else { break };
        out.push_str(&rest[..start]);
        out.push_str(&if old { wynnic(&inside[..end]) } else { gavellian(&inside[..end]) });
        rest = &inside[end + 2..];
        found = true;
    }
    out.push_str(rest);
    found.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::text::TextStyle;

    fn part(text: &str, colour: &str) -> Text {
        let mut style = TextStyle::default();
        style.color = Some(colour.to_owned());
        Text::literal(text).with_style(style)
    }

    #[test]
    fn a_line_is_known_by_colour_and_mark() {
        let line = |text: &str, colour: &str| kind(&Text::literal("").append(part(text, colour)));
        assert_eq!(line("\u{CFFFC}\u{E006}\u{CFFFF}\u{E002}\u{CFFFE} Bob: hi", "aqua"), Kind::Guild);
        assert_eq!(line("\u{CFFFC}\u{E001}\u{D0006} Bob: hi", "#FFFF55"), Kind::Party);
        assert_eq!(line("\u{CFFFC}\u{E007}\u{CFFFF}\u{E002}\u{CFFFE} A \u{E003} B: hi", "#ddcc99"), Kind::Private);
        assert_eq!(line("\u{CFFFC}\u{E015}\u{CFFFF}\u{E002}\u{CFFFE} Bob shouts: hi", "#bd45ff"), Kind::Shout);
        assert_eq!(line("\u{E040}\u{E059}\u{E061}\u{E062} Bob: hi", "gray"), Kind::Global);
        assert_eq!(line("\u{E040}\u{E059}\u{E061}\u{E062} Bob: hi", "white"), Kind::Local);
        assert_eq!(line("[+20 XP]", "gray"), Kind::All);
        assert_eq!(kind(&Text::literal("plain")), Kind::All);
    }

    #[test]
    fn a_tab_takes_lines_away_and_brings_them_back() {
        let mut tabs = Tabs::default();
        assert!(tabs.keep(Text::literal("a"), Kind::Guild, false).1);
        assert!(tabs.keep(Text::literal("b"), Kind::Global, false).1);
        let change = tabs.open(Kind::Guild);
        assert_eq!((change.remove.len(), change.add.len()), (2, 1));
        assert!(!tabs.keep(Text::literal("c"), Kind::Global, false).1);
        assert!(tabs.keep(Text::literal("type or cancel"), Kind::All, true).1);
        assert!(tabs.open(Kind::Guild).remove.is_empty());
        assert_eq!(tabs.unread, [Kind::Global]);
        assert_eq!(tabs.open(Kind::All).add.len(), 4);
        assert!(tabs.unread.is_empty());
    }

    #[test]
    fn nicknames_give_way_to_names() {
        let nick = || {
            let mut nick = Text::literal("Cool Guy");
            nick.style.hover = Some(TextHover::Text(Box::new(Text::literal("Cool Guy's real name is Real_1"))));
            Text::literal("[Lv. 5] ").append(nick).append(Text::literal(": Cool Guy here"))
        };
        let (mut plain, mut both) = (nick(), nick());
        assert!(reveal(&mut plain, false) && reveal(&mut both, true));
        assert_eq!(plain.plain(), "[Lv. 5] Real_1: Cool Guy here");
        assert_eq!(both.plain(), "[Lv. 5] Cool Guy (Real_1): Cool Guy here");
        assert_eq!(real_name("James' real username is James_2"), Some(("James", "James_2")));
        assert!(!reveal(&mut Text::literal("Bob: hi"), false));
    }

    #[test]
    fn scripts_go_there_and_back() {
        assert_eq!(write("say [[hi 157!]] or <<Ok>>.").as_deref(), Some("say ⒣⒤ ⑿⑾⑺１ or ⓞⓚ."));
        assert_eq!(read("⒣⒤ ⑿⑾⑺１ ⓞⓚ").as_deref(), Some("hi 157! ok"));
        assert_eq!((write("a [[b"), read("a (b)")), (None, None));
        assert_eq!(write("[[9999]]").as_deref(), Some("∞"));
        let mut line = Text::literal("Bob: ").append(Text::literal("⒜⒝"));
        assert!(translate(&mut line));
        assert_eq!(line.plain(), "Bob: ab");
    }
}
