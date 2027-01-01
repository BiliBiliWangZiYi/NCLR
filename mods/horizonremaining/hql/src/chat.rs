//! The chat's tabs, All, Guild, Party and Co-op, and the short signs before the names of those who
//! write there. The game itself leaves out the messages a tab doesn't want: `mixins/chat_filter.rs`
//! gives it `filter`, and a mark nobody sees, put before each message, is what it looks for.

use crate::data::plain;
use crate::paint::{self, Painter, Rect, inside};
use mod_api::{Text, text::TextContent};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use crate::clock::Instant;

/// A character of the game's font without any width.
pub const MARK: char = '\u{200c}';
/// Each tab: its name, what `/chat` calls it, and what the messages it shows have in them.
pub const TABS: [(&str, &str, Option<&str>); 4] =
    [("All", "all", None), ("Guild", "g", Some("\u{200c}g")), ("Party", "p", Some("\u{200c}p")), ("Coop", "coop", Some("\u{200c}co"))];
/// What Hypixel writes before a name, and the sign in its place.
const WORDS: [(&str, &str); 3] = [("Party > ", "§9§lP > "), ("Guild > ", "§2§lG > "), ("Co-op > ", "§b§lCoop > ")];

/// Whether the tabs are on, and the one chosen.
static ON: AtomicBool = AtomicBool::new(false);
static STACKS: AtomicBool = AtomicBool::new(false);
static TAB: AtomicUsize = AtomicUsize::new(0);
/// When a tab was last pressed: what the server then refuses is told.
static PRESSED: Mutex<Option<Instant>> = Mutex::new(None);

pub fn turn(on: bool) {
    ON.store(on, Relaxed);
}
pub fn tab() -> usize {
    TAB.load(Relaxed)
}
/// What a message must hold to show; `None` for all of them.
pub fn filter() -> Option<&'static str> {
    if ON.load(Relaxed) { TABS[tab()].2 } else { None }
}
/// Where the tabs are, on a screen this high: between the messages and the line one writes on.
pub fn places(high: f32) -> [Rect; 4] {
    std::array::from_fn(|n| [2.0 + n as f32 * 38.0, high - 27.0, 36.0, 12.0])
}
/// A click in the open chat; the command it runs when it was on a tab.
pub fn press(at: [f32; 2], high: f32) -> Option<String> {
    let n = places(high).iter().position(|place| inside(*place, at)).filter(|_| ON.load(Relaxed))?;
    TAB.store(n, Relaxed);
    *PRESSED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    Some(format!("chat {}", TABS[n].1))
}
pub fn draw(p: &mut Painter<'_, ()>) {
    if !ON.load(Relaxed) {
        return;
    }
    for (n, place) in places(p.draw.size()[1]).into_iter().enumerate() {
        let lit = tab() == n;
        p.framed(place, if lit { paint::ORANGE } else { paint::EDGE }, if lit || p.hover(place) { paint::RAISED } else { paint::WINDOW });
        p.centred(TABS[n].0, place, if lit { paint::PEACH } else { paint::WHITE });
    }
}
/// Whether `line` says that the tab just pressed can't be: then all shows again.
pub fn refused(line: &str) -> bool {
    let mut pressed = PRESSED.lock().unwrap_or_else(PoisonError::into_inner);
    let fresh = pressed.is_some_and(|at| at.elapsed().as_secs() < 3);
    let line = line.trim().to_lowercase();
    let no = fresh && line.starts_with("you") && !line.starts_with("you are now in the") && ["party", "guild", "co-op", "coop"].iter().any(|w| line.contains(w));
    if no {
        *pressed = None;
        TAB.store(0, Relaxed);
    }
    no
}

/// Whether a message that came before is to be counted and not repeated: the lines and the blanks
/// around a longer one stay.
pub fn stacks(line: &str) -> bool {
    STACKS.load(Relaxed) && plain(line).chars().any(char::is_alphanumeric)
}
pub fn stack(on: bool) {
    STACKS.store(on, Relaxed);
}

/// Takes the first `left` characters that show off `text`; false when it can't.
fn eat(text: &mut Text, left: &mut usize) -> bool {
    match &mut text.content {
        TextContent::Literal(line) => {
            let (mut chars, mut colour, mut eaten) = (line.char_indices(), None, 0);
            while *left > 0 {
                let Some((at, c)) = chars.next() else {
                    eaten = line.len();
                    break;
                };
                if c == '§' {
                    colour = chars.next().map(|c| c.1);
                    continue;
                }
                *left -= 1;
                eaten = at + c.len_utf8();
            }
            let rest = line[eaten..].to_owned();
            // What follows had the last colour.
            *line = match colour {
                Some(colour) if !rest.is_empty() && !rest.starts_with('§') => format!("§{colour}{rest}"),
                _ => rest,
            };
        }
        _ => return false,
    }
    text.children.iter_mut().all(|child| *left == 0 || eat(child, left))
}
/// Marks a message of the party, the guild or the co-op, with its short sign when `short`; whether
/// it was one.
pub fn change(message: &mut Text, short: bool) -> bool {
    let line = plain(&message.plain());
    let Some((word, sign)) = WORDS.iter().find(|w| line.starts_with(w.0)) else { return false };
    let mut old = std::mem::replace(message, Text::literal(""));
    let mut cut = old.clone();
    if short && eat(&mut cut, &mut word.chars().count()) {
        // Right after the mark comes the tab's letter.
        *message = std::mem::replace(message, Text::literal("")).append(Text::literal(MARK.to_string())).append(paint::styled(sign));
        old = cut;
    } else {
        *message = std::mem::replace(message, Text::literal("")).append(Text::literal(MARK.to_string()));
    }
    *message = std::mem::replace(message, Text::literal("")).append(old);
    true
}
