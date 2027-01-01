//! The places players tell in the chat, each marked with the name of who told it, and the player's
//! own, told to the party by `/sendcoord`.

use crate::etherwarp::marked;
use crate::party::is_name;
use mod_api::{WorldDepth, WorldLine, WorldQuad};

const RGB: u32 = 0xFF_FF55;
/// How long one may stay, in milliseconds, each with its text; the last until it is reached.
pub const STAYS: [(&str, u64); 6] = [
    ("hql.coords.30s", 30_000),
    ("hql.coords.1m", 60_000),
    ("hql.coords.2m", 120_000),
    ("hql.coords.5m", 300_000),
    ("hql.coords.10m", 600_000),
    ("hql.coords.ever", u64::MAX),
];
/// The one of them it starts as.
pub const USUAL: usize = 3;
/// How many there are at most.
const MOST: usize = 20;
/// Who was further than the first and comes nearer than the second has reached it.
const AWAY: f64 = 12.0;
const THERE: f64 = 4.0;

type Block = [i32; 3];

/// How long a title may be.
const LONGEST: usize = 32;
/// `/sendcoord`, and the title after it if there is one.
pub fn order(command: &str) -> Option<Option<String>> {
    let command = command.trim().trim_start_matches('/');
    let (word, rest) = command.split_once(char::is_whitespace).unwrap_or((command, ""));
    let title: String = rest.chars().filter(|c| !matches!(c, '[' | ']' | '§') && !c.is_control()).take(LONGEST).collect();
    word.eq_ignore_ascii_case("sendcoord").then(|| Some(title.trim().to_owned()).filter(|t| !t.is_empty()))
}
/// How a place is told: "X: 92 Y: 84 Z: 36", after its title in brackets.
pub fn tell(title: Option<&str>, [x, y, z]: Block) -> String {
    title.map(|t| format!("[{t}] ")).unwrap_or_default() + &format!("X: {x} Y: {y} Z: {z}")
}
/// The title a message starts with, and the rest.
fn titled(said: &str) -> (Option<&str>, &str) {
    let parts = said.trim_start().strip_prefix('[').and_then(|s| s.split_once(']'));
    match parts.filter(|(t, _)| !t.trim().is_empty() && t.chars().count() <= LONGEST && place(&format!("[{t}]")).is_none()) {
        Some((title, rest)) => (Some(title.trim()), rest),
        None => (None, said),
    }
}
/// The colour of the corpse a title names.
fn corpse(title: &str) -> Option<u32> {
    crate::haul::CORPSES.iter().find(|c| title.eq_ignore_ascii_case(&format!("{} Corpse", c.0))).map(|c| c.3)
}
/// The block the feet are in; on a slab or a path, the one over it.
pub fn block(feet: [f64; 3]) -> Block {
    [feet[0].floor() as i32, (feet[1] + 0.01).floor() as i32, feet[2].floor() as i32]
}

/// Who wrote a line of the chat, what, and whether they are surely on the same island.
fn wrote(line: &str) -> Option<(&str, &str, bool)> {
    let (head, said) = line.trim().split_once(": ")?;
    let far = ["Party >", "P >", "Guild >", "G >", "Officer >", "O >", "Co-op >", "Coop >", "From "].iter().find_map(|c| head.strip_prefix(c));
    if head.starts_with("To ") || head.starts_with("[NPC]") || head.starts_with("[BOSS]") {
        return None;
    }
    // Ranks and levels are between brackets, some with a space: "[Elite Member]".
    let (mut depth, mut names) = (0, far.unwrap_or(head).to_owned());
    names.retain(|c| {
        depth += i32::from(c == '[');
        let keep = depth == 0;
        depth -= i32::from(c == ']');
        keep
    });
    let mut words = names.split_whitespace().filter(|w| is_name(w));
    let name = words.next()?.to_owned();
    // A sentence isn't a name.
    if words.next().is_some() {
        return None;
    }
    let at = head.rfind(&name)?;
    Some((&head[at..at + name.len()], said, far.is_none()))
}
/// The number `text` starts with, and the rest.
fn number(text: &str) -> Option<(f64, &str)> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let long = digits.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(digits.len());
    let (whole, rest) = text.split_at(text.len() - digits.len() + long);
    // A full stop may end the sentence.
    Some((whole.trim_end_matches('.').parse().ok()?, rest))
}
/// The three numbers `text` starts with, each after its letter or, `bare`, without.
fn three(text: &str, bare: bool) -> Option<([f64; 3], &str)> {
    let (mut rest, mut at) = (text, [0.0; 3]);
    for (n, letter) in ['x', 'y', 'z'].into_iter().enumerate() {
        if n > 0 {
            let next = rest.trim_start_matches([' ', ',', ';', '/', '|']);
            if next.len() == rest.len() {
                return None;
            }
            rest = next;
        }
        if !bare {
            rest = rest.strip_prefix([letter, letter.to_ascii_uppercase()])?.trim_start_matches([' ', ':', '=']);
        }
        (at[n], rest) = number(rest)?;
    }
    Some((at, rest))
}
/// The place a message tells: "x: 92, y: 84, z: 36" anywhere in it, or nothing but "92 84 36".
pub fn place(said: &str) -> Option<Block> {
    let starts = said.char_indices().filter(|(n, c)| {
        matches!(c, 'x' | 'X') && !said[..*n].ends_with(|c: char| c.is_alphanumeric())
    });
    let named = starts.filter_map(|(n, _)| three(&said[n..], false)).map(|t| t.0).next();
    let alone = || {
        let (at, rest) = three(said.trim().trim_matches(['(', ')', '[', ']']), true)?;
        // "1 2 3" is a countdown.
        (rest.trim().is_empty() && at.iter().any(|n| n.abs() >= 10.0)).then_some(at)
    };
    let at = named.or_else(alone)?;
    let sound = at[0].abs() < 30_000.0 && at[2].abs() < 30_000.0 && (-64.0..=400.0).contains(&at[1]);
    sound.then(|| at.map(|n| n.floor() as i32))
}

pub struct Mark {
    pub name: String,
    pub at: Block,
    rgb: u32,
    /// The island it is on, when that is known.
    area: Option<String>,
    since: u64,
    left: bool,
}
#[derive(Default)]
pub struct Marks(Vec<Mark>);
impl Marks {
    /// The last place of `name`: the one before goes.
    pub fn add(&mut self, name: &str, at: Block, area: Option<String>, now: u64) {
        self.0.retain(|m| m.name != name);
        self.push(name, at, area, now);
    }
    /// A place with a title: others may have the same one elsewhere. A corpse is in a Mineshaft.
    pub fn title(&mut self, title: &str, at: Block, area: Option<String>, now: u64) {
        self.0.retain(|m| m.name != title || (0..3).any(|n| (m.at[n] - at[n]).abs() > 3));
        let area = if corpse(title).is_some() { Some("Mineshaft".into()) } else { area };
        self.push(title, at, area, now);
    }
    /// Forgets the corpses that `known` says are marked already.
    pub fn settle(&mut self, known: impl Fn(Block) -> bool) {
        self.0.retain(|m| corpse(&m.name).is_none() || !known(m.at));
    }
    fn push(&mut self, name: &str, at: Block, area: Option<String>, now: u64) {
        if self.0.len() >= MOST {
            self.0.remove(0);
        }
        self.0.push(Mark { name: name.to_owned(), at, rgb: corpse(name).unwrap_or(RGB), area, since: now, left: false });
    }
    /// Hears a message, without its colours, on the island `area`; `own` is the player's name.
    pub fn hear(&mut self, line: &str, own: &str, area: &str, now: u64) {
        let Some((name, said, near)) = wrote(line) else { return };
        let (title, rest) = titled(said);
        let Some(at) = place(rest) else { return };
        // Someone of the party may be elsewhere, on an island nobody tells.
        let area = (near || name == own).then(|| area.to_owned());
        match title {
            Some(title) => self.title(title, at, area, now),
            None => self.add(name, at, area, now),
        }
    }
    /// The player's feet are at `feet`, on the island `area`; each mark stays for `stays`.
    pub fn tick(&mut self, feet: [f64; 3], area: &str, now: u64, stays: u64) {
        self.0.retain_mut(|m| {
            if m.area.as_ref().is_none_or(|a| a == area) {
                let away = far(m.at, feet);
                m.left |= away > AWAY;
                if m.left && away < THERE {
                    return false;
                }
            }
            now.saturating_sub(m.since) < stays
        });
    }
    pub fn any(&self) -> bool {
        !self.0.is_empty()
    }
    /// Those to show on the island `area`.
    pub fn on<'a>(&'a self, area: &'a str) -> impl Iterator<Item = &'a Mark> {
        self.0.iter().filter(move |m| m.area.as_ref().is_none_or(|a| a == area))
    }
}
fn far(at: Block, from: [f64; 3]) -> f64 {
    let d: [f64; 3] = std::array::from_fn(|n| f64::from(at[n]) + if n == 1 { 0.0 } else { 0.5 } - from[n]);
    d[0].hypot(d[1]).hypot(d[2])
}
impl Mark {
    /// Its block, seen through walls, and a beam over it.
    pub fn shape(&self) -> (Vec<WorldQuad>, Vec<WorldLine>) {
        let (quads, mut lines) = marked(self.at, [0.0, 0.0, 0.0, 1.0, 1.0, 1.0], self.rgb, 0x50, WorldDepth::Tested);
        let [x, y, z] = self.at.map(f64::from);
        lines.push(WorldLine::new([x + 0.5, y + 1.0, z + 0.5], [x + 0.5, y + 60.0, z + 0.5], 0xB000_0000 | self.rgb, 3.0, WorldDepth::Tested));
        (quads, lines)
    }
    /// Its title or the name of who told it, and how far it is, its colour, and where that is written.
    pub fn label(&self, camera: [f64; 3]) -> (String, u32, [f64; 3]) {
        let [x, y, z] = self.at.map(f64::from);
        (format!("{} {:.0}m", self.name, far(self.at, camera)), 0xFF00_0000 | self.rgb, [x + 0.5, y + 1.8, z + 0.5])
    }
}
