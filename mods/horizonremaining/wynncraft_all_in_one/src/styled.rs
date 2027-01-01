//! Styled text with its colours written out as `§` codes, for what only a colour tells.
use mod_api::Text;
use mod_api::text::{TextContent, TextStyle};
use std::ops::Range;

const COLOURS: [(&str, &str, char); 16] = [
    ("black", "#000000", '0'), ("dark_blue", "#0000aa", '1'), ("dark_green", "#00aa00", '2'),
    ("dark_aqua", "#00aaaa", '3'), ("dark_red", "#aa0000", '4'), ("dark_purple", "#aa00aa", '5'),
    ("gold", "#ffaa00", '6'), ("gray", "#aaaaaa", '7'), ("dark_gray", "#555555", '8'),
    ("blue", "#5555ff", '9'), ("green", "#55ff55", 'a'), ("aqua", "#55ffff", 'b'),
    ("red", "#ff5555", 'c'), ("light_purple", "#ff55ff", 'd'), ("yellow", "#ffff55", 'e'),
    ("white", "#ffffff", 'f'),
];

/// Some words in one style, with nothing left to inherit.
#[derive(Clone)]
pub struct Piece {
    pub text: String,
    pub style: TextStyle,
}

impl Piece {
    pub fn joined(pieces: impl IntoIterator<Item = Self>) -> Text {
        let mut out = Text::literal("");
        out.children = pieces.into_iter().filter(|piece| !piece.text.is_empty()).map(|piece| Text::literal(piece.text).with_style(piece.style)).collect();
        out
    }

    /// The text with `new` in place of `range`, counted over all pieces.
    pub fn replaced(pieces: Vec<Self>, range: Range<usize>, new: Text) -> Text {
        let mut out = Text::literal("");
        let mut new = Some(new);
        let mut start = 0;
        for piece in pieces {
            let end = start + piece.text.len();
            let cut = |from: usize, to: usize| Text::literal(&piece.text[from - start..to - start]).with_style(piece.style.clone());
            if start < range.start {
                out.children.push(cut(start, end.min(range.start)));
            }
            if end > range.start {
                out.children.extend(new.take());
            }
            if end > range.end {
                out.children.push(cut(start.max(range.end), end));
            }
            start = end;
        }
        out
    }
}

/// The text in pieces. None when some of it is not plain words.
pub fn pieces(text: &Text) -> Option<Vec<Piece>> {
    fn walk(text: &Text, above: &TextStyle, out: &mut Vec<Piece>) -> Option<()> {
        let TextContent::Literal(literal) = &text.content else { return None };
        let mut style = text.style.clone();
        macro_rules! inherit {
            ($($field:ident)*) => { $(if style.$field.is_none() { style.$field = above.$field.clone(); })* };
        }
        inherit!(color shadow_color bold italic underlined strikethrough obfuscated click hover insertion font);
        if !literal.is_empty() {
            out.push(Piece { text: literal.clone(), style: style.clone() });
        }
        text.children.iter().try_for_each(|child| walk(child, &style, out))
    }
    let mut out = Vec::new();
    walk(text, &TextStyle::default(), &mut out)?;
    Some(out)
}

pub fn coded(text: &Text) -> String {
    let mut out = String::new();
    write(text, None, &mut out);
    out
}

fn write(text: &Text, inherited: Option<char>, out: &mut String) {
    let own = text.style.color.as_deref().map(|colour| {
        let named = COLOURS.iter().find(|(name, hex, _)| *name == colour || hex.eq_ignore_ascii_case(colour));
        named.map_or('r', |(_, _, code)| *code)
    });
    let colour = own.or(inherited);
    if let TextContent::Literal(literal) = &text.content
        && !literal.is_empty()
    {
        out.push('§');
        out.push(colour.unwrap_or('r'));
        out.push_str(literal);
    }
    for child in &text.children {
        write(child, colour, out);
    }
}

const RGB: &str = "0123456789abcdef";

fn argb(code: Option<char>) -> u32 {
    let at = code.and_then(|code| RGB.find(code)).unwrap_or(15);
    0xFF00_0000 | u32::from_str_radix(&COLOURS[at].1[1..], 16).unwrap_or(0xFF_FFFF)
}

/// The colour of the first words, whether the text is styled or holds `§` codes.
pub fn first(text: &Text) -> u32 {
    fn look(text: &Text, inherited: u32) -> Option<u32> {
        let mut colour = match text.style.color.as_deref() {
            Some(name) => COLOURS.iter().find(|(known, ..)| *known == name).map_or(name, |(_, hex, _)| hex).trim_start_matches('#').get(..6)
                .and_then(|hex| u32::from_str_radix(hex, 16).ok()).map_or(inherited, |rgb| 0xFF00_0000 | rgb),
            None => inherited,
        };
        if let TextContent::Literal(literal) = &text.content {
            let mut chars = literal.chars();
            while let Some(c) = chars.next() {
                if c == '§' {
                    colour = argb(chars.next());
                } else if c.is_ascii_graphic() {
                    return Some(colour);
                }
            }
        }
        text.children.iter().find_map(|child| look(child, colour))
    }
    look(text, 0xFFFF_FFFF).unwrap_or(0xFFFF_FFFF)
}

/// The colour of the last words of a coded text.
pub fn last(coded: &str) -> u32 {
    argb(coded.split('§').rfind(|part| part.chars().skip(1).any(|c| c.is_ascii_graphic())).and_then(|part| part.chars().next()))
}

/// Whether `sign` stands in the text in just this colour, given as `#rrggbb`.
pub fn has(text: &Text, colour: &str, sign: char) -> bool {
    fn look(text: &Text, inherited: Option<&str>, colour: &str, sign: char) -> bool {
        let own = text.style.color.as_deref().or(inherited);
        let here = matches!(&text.content, TextContent::Literal(literal) if literal.contains(sign));
        here && own.is_some_and(|own| own.eq_ignore_ascii_case(colour)) || text.children.iter().any(|child| look(child, own, colour, sign))
    }
    look(text, None, colour, sign)
}

/// The first player name in aqua: how `/party list` marks the leader.
pub fn leader(coded: &str) -> Option<String> {
    let name = |part: &str| part.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>();
    coded.split("§b").skip(1).map(name).find(|n| crate::party::is_player_name(n))
}

/// 1 to 4 for a loot chest's title, by how many of its stars are lit.
pub fn chest_tier(coded: &str) -> Option<usize> {
    let (_, stars) = coded.split_once("Loot Chest ")?;
    let lit = stars.split("§8").next()?.matches('✫').count();
    (1..=4).contains(&lit).then_some(lit)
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
    fn the_leader_is_the_name_in_aqua() {
        let line = part("Party members: ", "yellow").append(part("Alpha, ", "white")).append(part("Bravo_1", "#55FFFF"));
        assert_eq!(leader(&coded(&line)).as_deref(), Some("Bravo_1"));
        assert_eq!(leader(&coded(&part("Party members: Alpha", "yellow"))), None);
    }

    #[test]
    fn a_chests_lit_stars_are_its_tier() {
        assert_eq!(chest_tier("Loot Chest §7[§f✫§8✫✫✫§7]"), Some(1));
        assert_eq!(chest_tier("Loot Chest §3[§b✫✫✫✫§3]"), Some(4));
        let title = Text::literal("Loot Chest ")
            .append(part("[", "dark_purple"))
            .append(part("✫✫✫", "light_purple"))
            .append(part("✫", "dark_gray"));
        assert_eq!(chest_tier(&coded(&title)), Some(3));
        assert_eq!(chest_tier("Chest"), None);
    }
}
