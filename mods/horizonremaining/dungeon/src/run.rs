//! The run: who plays it, its puzzles and blessings, its score, and when things happened.
//! After NoammAddons' DungeonListener and ScoreTracker.

use crate::cfg;
use crate::rooms::{Grid, State};
use crate::text::{plain, roman};
use crate::wire::Pin;
use mod_api::EntityRef;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Class {
    Archer,
    Berserk,
    Healer,
    Mage,
    Tank,
    #[default]
    Empty,
}
impl Class {
    pub const ALL: [Self; 6] = [Self::Archer, Self::Berserk, Self::Healer, Self::Mage, Self::Tank, Self::Empty];
    pub const NAMES: [&str; 6] = ["Archer", "Berserk", "Healer", "Mage", "Tank", "Empty"];
    pub fn named(name: &str) -> Self {
        Self::NAMES.iter().position(|n| n.eq_ignore_ascii_case(name)).map_or(Self::Empty, |n| Self::ALL[n])
    }
    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }
    pub fn argb(self) -> u32 {
        const IDS: [&str; 6] = ["class.archer", "class.berserk", "class.healer", "class.mage", "class.tank", "class.empty"];
        0xFF00_0000 | cfg::argb(IDS[self as usize])
    }
    /// Its colour as the code nearest to it, for the chat.
    pub fn code(self) -> &'static str {
        ["§c", "§6", "§d", "§b", "§2", "§f"][self as usize]
    }
}

/// One of the party.
#[derive(Clone, Debug, Default)]
pub struct Mate {
    pub name: String,
    pub class: Class,
    pub level: u32,
    pub dead: bool,
    pub own: bool,
    pub entity: Option<EntityRef>,
    /// Whose face to draw for them.
    pub uuid: Option<u128>,
    /// Their own number, once they were seen in the world.
    pub seen: Option<u128>,
    /// Where the map shows them, from where they come, and since when.
    pub pin: Option<Pin>,
    from: Option<Pin>,
    since: u64,
    /// How long the head takes to get there.
    lasts: u64,
    /// Where they stand in the world and since when that is known, while the game shows them.
    place: Option<([f64; 3], u64)>,
    pub solo: Vec<&'static str>,
    pub shared: Vec<&'static str>,
    pub deaths: Vec<String>,
}
/// Whose face to draw: the player list's when its skin is there (its names are the server's own, its
/// skins the players'), else that of who was seen in the world.
pub fn face(listed: Option<(u128, bool)>, seen: Option<u128>) -> Option<u128> {
    listed.filter(|l| l.1).map(|l| l.0).or(seen).or(listed.map(|l| l.0))
}
/// Who a line of the player list is about.
pub fn who(flat: &str) -> Option<String> {
    mate(plain(flat).trim_end()).map(|m| m.0.to_owned())
}
/// How long a head takes at most to where the map says it goes; and at each tick, to where the game shows
/// the player. How long that counts more than the map, which is late.
const GLIDE: u64 = 350;
const TICK: u64 = 50;
const LIVE: u64 = 250;
impl Mate {
    fn goes(&mut self, pin: Pin, now: u64, lasts: u64) {
        self.from = self.shown(now).or(Some(pin));
        (self.pin, self.since, self.lasts) = (Some(pin), now, lasts);
    }
    /// The map says where they are: it counts for those the game does not show.
    fn pinned(&mut self, pin: Pin, now: u64) {
        if self.place.is_some_and(|p| now.saturating_sub(p.1) < LIVE) {
            return;
        }
        self.place = None;
        // As long as the map took to tell of it.
        self.goes(pin, now, now.saturating_sub(self.since).clamp(TICK, GLIDE));
    }
    /// The game shows them `at` a place of the world, at each tick.
    pub fn stands(&mut self, at: [f64; 3], pin: Pin, now: u64) {
        self.place = Some((at, now));
        self.goes(pin, now, TICK);
    }
    /// Where to draw them on the map now.
    pub fn shown(&self, now: u64) -> Option<Pin> {
        let (to, from) = (self.pin?, self.from?);
        let how = (now.saturating_sub(self.since) as f32 / self.lasts.max(1) as f32).min(1.0);
        let turn = (to.yaw - from.yaw + 180.0).rem_euclid(360.0) - 180.0;
        let at = std::array::from_fn(|n| from.at[n] + (to.at[n] - from.at[n]) * how);
        Some(Pin { kind: to.kind, at, yaw: from.yaw + turn * how })
    }
}

/// The puzzles, by the names of their rooms and the one the player list gives them.
pub const PUZZLES: [(&str, &str); 11] = [
    ("Higher Blaze", "Higher Or Lower"),
    ("Lower Blaze", "Higher Or Lower"),
    ("Teleport Maze", "Teleport Maze"),
    ("Three Weirdos", "Three Weirdos"),
    ("Creeper Beams", "Creeper Beams"),
    ("Tic Tac Toe", "Tic Tac Toe"),
    ("Water Board", "Water Board"),
    ("Ice Path", "Ice Path"),
    ("Ice Fill", "Ice Fill"),
    ("Boulder", "Boulder"),
    ("Quiz", "Quiz"),
];
#[derive(Clone, Debug, PartialEq)]
pub struct Puzzle {
    /// As the player list names it; none while it is not known.
    pub name: Option<&'static str>,
    pub state: State,
}
/// Power, life, wisdom, stone and time.
pub const BLESSINGS: [&str; 5] = ["Power", "Life", "Wisdom", "Stone", "Time"];

/// A moment, in ticks of the server and in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub tick: u64,
    pub at: u64,
}
#[derive(Clone, Debug, Default)]
pub struct Run {
    pub team: Vec<Mate>,
    pub puzzles: Vec<Puzzle>,
    pub blessings: [u32; 5],
    /// Started by the word of Mort, or as the map comes.
    pub started: bool,
    pub ended: bool,
    pub start: Option<Moment>,
    pub blood: Option<Moment>,
    /// The Watcher has nothing left to send, then is done with.
    pub spawned: Option<Moment>,
    pub cleared: Option<Moment>,
    pub boss: Option<Moment>,
    pub end: Option<Moment>,
    pub opener: Option<String>,
    pub wither_keys: i32,
    pub blood_keys: i32,
    // The score.
    pub secrets: u32,
    percent: f64,
    done: u32,
    completed: u32,
    blood_done: bool,
    pub crypts: u32,
    pub deaths: u32,
    pub mimic: bool,
    pub prince: bool,
    pub bats: Vec<String>,
    pub seconds: u32,
    pub score: u32,
    pub best: u32,
    secrets_score: u32,
    clear_score: u32,
    full_score: u32,
}

/// The name of who is in front of ` (Archer L)` on a line of the player list, with the rest.
fn mate(line: &str) -> Option<(&str, &str, u32)> {
    let mut rest = line.strip_prefix('[')?.split_once("] ")?;
    rest.0.parse::<u32>().ok()?;
    while let Some(after) = rest.1.strip_prefix('[') {
        rest = after.split_once("] ")?;
    }
    let (name, after) = rest.1.split_once(' ')?;
    if name.is_empty() || name.len() > 16 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return None;
    }
    let class = after.strip_suffix(')')?.rsplit_once('(')?.1;
    let (class, level) = class.split_once(' ').unwrap_or((class, ""));
    class.bytes().all(|b| b.is_ascii_alphanumeric()).then(|| (name, class, roman(level)))
}
fn number<T: std::str::FromStr>(text: &str) -> Option<T> {
    let text = text.trim_start();
    text[..text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len())].trim_end_matches('.').parse().ok()
}

/// How long a floor may take, and the share of the secrets it wants.
fn rules(floor: u8, master: bool) -> (u32, f64) {
    let n = usize::from(floor.min(7));
    if master {
        ([480, 480, 480, 480, 480, 480, 600, 840][n], 1.0)
    } else {
        ([600, 600, 600, 600, 720, 600, 720, 840][n], [0.3, 0.3, 0.4, 0.5, 0.6, 0.7, 0.85, 1.0][n])
    }
}
fn late(over: f32) -> f32 {
    let (mut left, mut lost) = (over, 0.0);
    for (cap, part) in [(20.0, 2.0), (20.0, 3.5), (10.0, 4.0), (10.0, 5.0), (f32::MAX, 6.0)] {
        if left > 0.0 {
            lost += left.min(cap) / part;
            left -= cap;
        }
    }
    lost
}
/// How many bats count.
const BATS: usize = 5;

impl Run {
    /// The player's own place in the team.
    pub fn own(&self) -> Option<&Mate> {
        self.team.iter().find(|m| m.own)
    }
    pub fn class(&self) -> Class {
        self.own().map_or(Class::Empty, |m| m.class)
    }
    pub fn others(&self) -> impl Iterator<Item = &Mate> {
        self.team.iter().filter(|m| !m.own)
    }
    pub fn mate(&self, name: &str) -> Option<&Mate> {
        self.team.iter().find(|m| m.name == name)
    }
    /// Reads the player list, with its colours; its foot tells the blessings.
    pub fn read_tab(&mut self, lines: &[String], foot: &str, own: &str) {
        let mut puzzles = false;
        for flat in lines {
            let line = plain(flat);
            let line = line.trim_end();
            if let Some((name, class, level)) = mate(line) {
                let (dead, class) = (class == "DEAD", Class::named(class));
                let known = self.team.iter().position(|m| m.name == name).unwrap_or_else(|| {
                    self.team.push(Mate { name: name.to_owned(), own: name == own, ..Mate::default() });
                    self.team.len() - 1
                });
                let known = &mut self.team[known];
                known.dead = dead;
                if !dead {
                    (known.class, known.level) = (class, level);
                }
            } else if let Some(count) = line.trim_start().strip_prefix("Puzzles: (") {
                puzzles = true;
                if self.puzzles.is_empty() && let Some(n) = number::<usize>(count) {
                    self.puzzles = vec![Puzzle { name: None, state: State::Unopened }; n.min(9)];
                }
            } else if let Some((name, mark)) = line.trim_start().split_once(": [").filter(|_| puzzles) {
                self.puzzle(name, mark);
            } else if let Some(n) = line.trim_start().strip_prefix("Crypts: ").and_then(number) {
                self.crypts = n;
            } else if let Some(n) = line.trim_start().strip_prefix("Completed Rooms: ").and_then(number) {
                self.completed = n;
            } else if let Some(said) = line.trim_start().strip_prefix("Secrets Found: ") {
                if said.contains('%') {
                    self.percent = number(said).unwrap_or(self.percent);
                } else {
                    self.secrets = number(said).unwrap_or(self.secrets);
                }
            }
        }
        let foot = plain(foot);
        for (n, name) in BLESSINGS.iter().enumerate() {
            if let Some((_, after)) = foot.split_once(&format!("Blessing of {name} ")) {
                let level = roman(after.split(|c: char| !"IVXL".contains(c)).next().unwrap_or(""));
                if level > 0 {
                    self.blessings[n] = level;
                }
            }
        }
    }
    fn puzzle(&mut self, name: &str, mark: &str) {
        let state = match mark.chars().next() {
            Some('✦') if name.contains("???") => State::Unopened,
            Some('✦') => State::Discovered,
            Some('✖') => State::Failed,
            Some('✔') => State::Green,
            _ => return,
        };
        let Some(name) = PUZZLES.iter().find(|p| p.0 == name || p.1 == name).map(|p| p.1) else { return };
        let known = self.puzzles.iter().position(|p| p.name == Some(name)).or_else(|| self.puzzles.iter().position(|p| p.name.is_none()));
        // The blaze is done before the player list says so.
        if let Some(n) = known.filter(|n| !(self.puzzles[*n].state == State::Cleared && state == State::Discovered)) {
            self.puzzles[n] = Puzzle { name: Some(name), state };
        }
    }
    /// Reads a line of the scoreboard.
    pub fn read_row(&mut self, row: &str) {
        if let Some(said) = row.strip_prefix("Cleared: ")
            && let Some(n) = number(said)
        {
            if n != self.done && self.cleared.is_some() {
                self.blood_done = true;
            }
            self.done = n;
        } else if let Some(said) = row.strip_prefix("Time Elapsed: ") {
            let part = |unit: char| said.split_whitespace().find_map(|w| w.strip_suffix(unit)?.parse::<u32>().ok()).unwrap_or(0);
            self.seconds = part('h') * 3600 + part('m') * 60 + part('s');
        }
    }
    /// Who is where on the map.
    pub fn read_pins(&mut self, pins: &[Pin], now: u64) {
        let mut living = self.team.iter_mut().filter(|m| !m.own && !m.dead);
        let mut own = None;
        for pin in pins {
            if pin.kind == 1 {
                own = Some(*pin);
            } else if let Some(mate) = living.next() {
                mate.pinned(*pin, now);
            }
        }
        if let (Some(pin), Some(mate)) = (own, self.team.iter_mut().find(|m| m.own)) {
            mate.pinned(pin, now);
        }
    }
    pub fn bat(&mut self, who: &str) -> bool {
        let new = self.bats.len() < BATS && !self.bats.iter().any(|b| b.eq_ignore_ascii_case(who));
        if new {
            self.bats.push(who.to_owned());
        }
        new
    }
    fn rooms(&self) -> f64 {
        (f64::from(self.completed) / (f64::from(self.done) / 100.0) + 0.4).floor()
    }
    pub fn all_secrets(&self) -> u32 {
        let all = f64::from(self.secrets) / (self.percent / 100.0);
        if all.is_finite() { all.round() as u32 } else { 0 }
    }
    /// Counts the score anew; gives the best before when there is a better one.
    pub fn count(&mut self, floor: u8, master: bool, boss: bool, paul: bool) -> Option<u32> {
        if !self.started {
            return None;
        }
        let (limit, share) = rules(floor, master);
        let bonus = self.crypts.min(5) + if self.mimic && floor > 5 { 2 } else { 0 } + u32::from(self.prince) + self.bats.len() as u32 + if paul { 10 } else { 0 };
        let speed = if self.seconds <= limit { 100 } else { (100.0 - late((self.seconds - limit) as f32 * 100.0 / limit as f32)).max(0.0) as u32 };
        let done = f64::from(self.completed + u32::from(!self.blood_done) + u32::from(!boss)) / self.rooms();
        let part = |of: f64| if done.is_finite() { (done * of).clamp(0.0, of) as i32 } else { 0 };
        self.secrets_score = (self.percent / share / 100.0 * 40.0).floor().clamp(0.0, 40.0) as u32;
        let lost = self.puzzles.iter().filter(|p| !matches!(p.state, State::Green | State::Cleared)).count() as i32 * 10;
        let failed = self.puzzles.iter().filter(|p| p.state == State::Failed).count() as i32 * 10;
        let deaths = (self.deaths as i32 * 2 - 1).max(0);
        self.clear_score = (part(60.0) + (20 + part(80.0) - lost - deaths).clamp(20, 100)) as u32;
        self.full_score = (60 + (100 - failed - deaths).clamp(20, 100)) as u32;
        self.score = self.secrets_score + self.clear_score + bonus + speed;
        let before = self.best;
        self.best = before.max(self.score);
        (self.best > before).then_some(before)
    }
    /// How many secrets are left to find for 300, by what is taken for done.
    pub fn until_300(&self, floor: u8, master: bool) -> u32 {
        if self.score >= 300 {
            return 0;
        }
        let taken = |n| cfg::ticked("map.assume", n);
        let mut rest = self.score - self.secrets_score;
        if taken(0) {
            rest += self.full_score.saturating_sub(self.clear_score);
        }
        if taken(1) {
            rest += 5 - self.crypts.min(5);
        }
        if taken(2) && !self.mimic && floor > 5 {
            rest += 2;
        }
        if taken(3) && !self.prince {
            rest += 1;
        }
        if taken(4) {
            rest += (BATS.saturating_sub(self.bats.len())).min(self.team.len()) as u32;
        }
        let all = self.all_secrets();
        if rest + 40 < 300 {
            return all;
        }
        let wanted = (f64::from(all) * rules(floor, master).1).ceil();
        let needed = f64::from(300u32.saturating_sub(rest).min(40)) / 40.0;
        ((needed * wanted).ceil() as u32).saturating_sub(self.secrets)
    }
    /// The names of who is in a room.
    pub fn inside(&self, grid: &Grid, room: usize, feet: [f64; 3]) -> Vec<String> {
        let at = |m: &Mate| if m.own { Some(feet) } else { m.place.map(|p| p.0).or(m.pin.map(|p| grid.layout.in_world(p.at))) };
        self.team.iter().filter(|m| at(m).and_then(|at| grid.at(at)) == Some(room)).map(|m| m.name.clone()).collect()
    }
    /// A room was cleared by `who`.
    pub fn credit(&mut self, room: &'static str, who: &[String]) {
        for mate in self.team.iter_mut().filter(|m| who.contains(&m.name)) {
            let list = if who.len() == 1 { &mut mate.solo } else { &mut mate.shared };
            if !list.contains(&room) {
                list.push(room);
            }
        }
    }
}

/// Who died, "You" for the player, and of what.
pub fn death(line: &str) -> Option<(&str, &str)> {
    let said = line.strip_prefix(" ☠ ")?.strip_suffix('.')?;
    if said.contains("reconnected") {
        return None;
    }
    let (who, how) = match said.strip_prefix("You were ") {
        Some(how) => ("You", how),
        None => said.split_once(' ')?,
    };
    Some((who, how.strip_suffix(" and became a ghost").unwrap_or(how)))
}
/// The line that ends a run.
pub fn over(line: &str) -> bool {
    let line = line.trim_start();
    let line = line.strip_prefix("Master Mode ").unwrap_or(line).trim_start();
    let line = line.strip_prefix("The ").unwrap_or(line);
    line.strip_prefix("Catacombs - ").is_some_and(|f| f == "Entrance" || f.strip_prefix("Floor ").is_some_and(|n| (1..=3).contains(&n.len())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_player_list_tells_the_team_and_the_puzzles() {
        let mut run = Run::default();
        let lines: Vec<String> = [
            "§8[§e210§8] §r§bSteve §r§f(§r§dMage XLVI§r§f)", "[132] [MVP+] Alex ♲ (Archer L)", "[99] Bob (DEAD)", "§b§lPuzzles: §f(3)", " Quiz: [✔]", " Higher Or Lower: [✦]", " ???: [✦]", " Secrets Found: §b12",
            " Secrets Found: §e40.5%", " Crypts: §64", " Completed Rooms: §d10",
        ]
        .map(String::from)
        .to_vec();
        run.read_tab(&lines, "§5Blessing of Power XII\n§5Blessing of Time V", "Steve");
        assert_eq!(run.team.iter().map(|m| (m.name.as_str(), m.class, m.level, m.dead, m.own)).collect::<Vec<_>>(), [("Steve", Class::Mage, 46, false, true), ("Alex", Class::Archer, 50, false, false), ("Bob", Class::Empty, 0, true, false)]);
        assert_eq!(run.puzzles.iter().map(|p| (p.name, p.state)).collect::<Vec<_>>(), [(Some("Quiz"), State::Green), (Some("Higher Or Lower"), State::Discovered), (None, State::Unopened)]);
        assert_eq!((run.secrets, run.crypts, run.all_secrets(), run.blessings), (12, 4, 30, [12, 0, 0, 0, 5]));
    }
    #[test]
    fn a_full_run_scores_300() {
        let mut run = Run { started: true, percent: 100.0, completed: 30, done: 100, crypts: 5, blood_done: true, seconds: 500, ..Run::default() };
        assert_eq!(run.count(7, true, true, false), Some(0));
        assert_eq!(run.score, 305);
        run.deaths = 1;
        assert_eq!(run.count(7, true, true, false), None);
        assert_eq!((run.score, run.best), (304, 305));
        run.seconds = 900;
        run.count(7, true, true, false);
        assert_eq!(run.score, 300);
    }
    #[test]
    fn a_head_follows_who_is_shown() {
        let pin = |x: f32| Pin { kind: 0, at: [x, 10.0], yaw: 0.0 };
        let mut run = Run { team: vec![Mate { name: "Alex".into(), ..Mate::default() }], ..Run::default() };
        let at = |run: &Run, now| run.team[0].shown(now).unwrap().at[0];
        // Known by the map alone, it glides from one place to the other.
        run.read_pins(&[pin(10.0)], 1000);
        run.read_pins(&[pin(20.0)], 1200);
        assert_eq!((at(&run, 1200), at(&run, 1300), at(&run, 1400)), (10.0, 15.0, 20.0));
        // Shown by the game, it is there a tick later, whatever the map says.
        run.team[0].stands([0.0; 3], pin(40.0), 1500);
        run.read_pins(&[pin(20.0)], 1510);
        assert_eq!(at(&run, 1550), 40.0);
        // Out of sight, the map tells again.
        run.read_pins(&[pin(60.0)], 2000);
        assert_eq!((at(&run, 2000), at(&run, 2350)), (40.0, 60.0));
    }
    #[test]
    fn lines_of_the_chat_are_known() {
        assert_eq!(death(" ☠ You were killed by Bonzo and became a ghost."), Some(("You", "killed by Bonzo")));
        assert_eq!(death(" ☠ Steve disconnected from the Dungeon and became a ghost."), Some(("Steve", "disconnected from the Dungeon")));
        assert!(over("                Master Mode The Catacombs - Floor VII") && over("   The Catacombs - Entrance") && !over("The Catacombs"));
    }
}
