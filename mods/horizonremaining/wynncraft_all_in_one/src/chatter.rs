//! What players say, shown elsewhere: over their heads (the idea of WynnBubbles), in a list of
//! older lines, on the clipboard, and without the line breaks Wynncraft adds.
use crate::paint::faded;
use crate::styled::{self, Piece};
use crate::talk::Kind;
use mod_api::text::{TextClick, TextHover};
use mod_api::{DrawContext, Text};
use std::collections::VecDeque;

const LINE: f32 = 9.0;

fn is_mark(c: char) -> bool {
    ('\u{E000}'..='\u{F8FF}').contains(&c) || ('\u{CF000}'..='\u{D0FFF}').contains(&c)
}

fn words(text: &str) -> String {
    let words: String = crate::feeds::bare(text).chars().map(|c| if is_mark(c) || c == '\n' { ' ' } else { c }).collect();
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Joins the lines Wynncraft broke a message into. Each begins with a mark and a space.
pub fn unwrap(text: &mut Text) -> bool {
    let Some(mut pieces) = styled::pieces(text) else { return false };
    #[derive(PartialEq)]
    enum At {
        Words,
        Break,
        Marks,
    }
    let mut at = At::Words;
    let mut changed = false;
    // Taken back when no mark follows a line break, as the message then has lines of its own.
    let mut broken: Option<(usize, usize)> = None;
    for i in 0..pieces.len() {
        let mut out = String::new();
        for c in std::mem::take(&mut pieces[i].text).chars() {
            match at {
                At::Words if c == '\n' => {
                    at = At::Break;
                    broken = Some((i, out.len()));
                }
                At::Words => out.push(c),
                At::Break | At::Marks if is_mark(c) => at = At::Marks,
                At::Marks => {
                    (at, broken, changed) = (At::Words, None, true);
                    out.push(' ');
                    if c != ' ' {
                        out.push(c);
                    }
                }
                At::Break => {
                    at = At::Words;
                    if let Some((piece, place)) = broken.take() {
                        if piece == i { out.insert(place, '\n') } else { pieces[piece].text.insert(place, '\n') }
                    }
                    out.push(c);
                }
            }
        }
        pieces[i].text = out;
    }
    if changed {
        *text = Piece::joined(pieces);
    }
    changed
}

/// Lets a click on the line copy it, except where a click already does something.
pub fn copyable(text: &mut Text) {
    let plain = words(&text.plain());
    if plain.is_empty() || text.style.click.is_some() {
        return;
    }
    text.style.click = Some(TextClick::CopyToClipboard(plain));
    if text.style.hover.is_none() {
        text.style.hover = Some(TextHover::Text(Box::new(Text::literal("Click to copy this line"))));
    }
}

/// Who says it and what, from a player's chat line. A nickname gives way to the name behind it.
pub fn said(text: &Text) -> Option<(String, String)> {
    let plain = words(&text.plain());
    let (before, said) = plain.split_once(": ")?;
    let shown = before.trim_end_matches(" shouts").trim();
    let name = crate::talk::hidden_name(text).unwrap_or_else(|| shown.rsplit(' ').next().unwrap_or(shown).to_owned());
    (crate::party::is_player_name(&name) && !said.is_empty()).then(|| (name, said.to_owned()))
}

pub struct Bubble {
    pub name: String,
    pub lines: Vec<String>,
    pub colour: u32,
    pub until: u64,
}

#[derive(Default)]
pub struct Chatter {
    pub bubbles: Vec<Bubble>,
    heard: VecDeque<(u32, String)>,
}

impl Chatter {
    pub fn hear(&mut self, text: &Text) {
        const MOST: usize = 300;
        let line = words(&text.plain());
        if line.is_empty() {
            return;
        }
        self.heard.push_back((styled::first(text), line));
        if self.heard.len() > MOST {
            self.heard.pop_front();
        }
    }

    /// The newest lines with these words, oldest first.
    pub fn find(&self, words: &str) -> Vec<String> {
        const MOST: usize = 8;
        let words = words.trim().to_lowercase();
        let mut found: Vec<String> = self.heard.iter().rev().filter(|(_, line)| line.to_lowercase().contains(&words)).take(MOST).map(|(_, line)| line.clone()).collect();
        found.reverse();
        found
    }

    /// Puts what a player says over their head, for longer the more there is to read.
    pub fn says(&mut self, text: &Text, kind: Kind, now: u64) {
        const WIDE: usize = 32;
        let colour = match kind {
            Kind::Local => 0xFFFF_FFFF,
            Kind::Party => 0xFFFF_FF55,
            Kind::Guild => 0xFF55_FFFF,
            _ => return,
        };
        let Some((name, said)) = said(text) else { return };
        let until = now + 3000 + 60 * (said.chars().count() as u64).min(120);
        self.bubbles.retain(|bubble| bubble.name != name && bubble.until > now);
        self.bubbles.push(Bubble { name, lines: wrapped(&said, WIDE, |line| line.chars().count()), colour, until });
    }

    /// The last lines, newest at the bottom, over the hotbar's left.
    pub fn draw(&self, draw: &mut dyn DrawContext) {
        const WIDE: f32 = 320.0;
        let [_, height] = draw.size();
        let top = 20.0;
        let mut y = height - 40.0;
        for (colour, line) in self.heard.iter().rev() {
            let rows = wrapped(line, WIDE as usize, |row| draw.text_width(row) as usize);
            for row in rows.iter().rev() {
                y -= LINE;
                if y < top {
                    return;
                }
                draw.fill([0.0, y, WIDE + 8.0, LINE], faded(0, 0.6));
                draw.text(row, [4.0, y + 1.0], *colour, true);
            }
        }
    }
}

fn wrapped(text: &str, most: usize, size: impl Fn(&str) -> usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last_mut().expect("begins with one");
        let longer = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if line.is_empty() || size(&longer) <= most {
            *line = longer;
        } else {
            lines.push(word.to_owned());
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_lines_are_joined_but_own_lines_stay() {
        let mut line = Text::literal("\u{CFFFC}\u{E001} Bob: one").append(Text::literal("\n")).append(Text::literal("\u{CFFFC}\u{E001}\u{D0006}")).append(Text::literal(" two\nthree"));
        assert!(unwrap(&mut line));
        assert_eq!(line.plain(), "\u{CFFFC}\u{E001} Bob: one two\nthree");
        let mut own = Text::literal("a\n").append(Text::literal("b"));
        assert!(!unwrap(&mut own));
        assert_eq!(own.plain(), "a\nb");
    }

    #[test]
    fn a_speaker_gets_a_bubble() {
        let line = |text: &str| Text::literal(text.to_owned());
        assert_eq!(said(&line("\u{E040}\u{E059} Bob_1: hi: you")), Some(("Bob_1".into(), "hi: you".into())));
        assert_eq!(said(&line("[+20 XP]")), None);
        let mut chatter = Chatter::default();
        chatter.says(&line("Bob: hello there, does anyone want to come along to the dungeon"), Kind::Local, 0);
        chatter.says(&line("Bob: no?"), Kind::Party, 10);
        chatter.says(&line("Ann: far away"), Kind::Global, 10);
        assert_eq!(chatter.bubbles.len(), 1);
        assert_eq!(chatter.bubbles[0].lines, ["no?"]);
        assert_eq!(wrapped("aa bb cc", 5, str::len), ["aa bb", "cc"]);
    }

    #[test]
    fn a_line_can_be_copied_once() {
        let mut line = Text::literal("\u{E040} Bob:  hi");
        copyable(&mut line);
        assert_eq!(line.style.click, Some(TextClick::CopyToClipboard("Bob: hi".into())));
        line.style.click = Some(TextClick::RunCommand("/a".into()));
        copyable(&mut line);
        assert_eq!(line.style.click, Some(TextClick::RunCommand("/a".into())));
    }
}
