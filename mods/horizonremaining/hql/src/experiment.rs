//! The experimentation table: remembers what each game showed, marks what to click next and tells
//! which clicks would lose.

use crate::paint;
use mod_api::{DrawContext, ItemStack};
use std::collections::{BTreeMap, HashMap};

const GREEN: u32 = 0xFF1F_D83C;
const YELLOW: u32 = 0xFFFF_D21F;

/// Marks a slot whose item is at `x`, `y`; `kept` holds the items that were uncovered.
pub fn draw(draw: &mut dyn DrawContext, mark: Mark, n: usize, [x, y]: [f32; 2], kept: &HashMap<usize, ItemStack>) {
    let mut framed = |edge: u32, fill: u32| {
        draw.fill([x, y, 16.0, 16.0], edge);
        draw.fill([x + 1.0, y + 1.0, 14.0, 14.0], fill);
    };
    match mark {
        Mark::Now => framed(0xFFFF_FFFF, GREEN),
        Mark::Then => framed(0xFF8A_6A00, YELLOW),
        Mark::Twice => {
            framed(YELLOW, YELLOW);
            draw.fill([x + 3.0, y + 3.0, 10.0, 10.0], GREEN);
        }
        Mark::Number(number, now) => {
            framed(if now { 0xFFFF_FFFF } else { 0xFF60_6060 }, if now { 0xFF2E_B848 } else { 0xE020_2020 });
            let text = number.to_string();
            let left = (x + (17.0 - draw.text_width(&text)) / 2.0).floor();
            draw.text(&text, [left, y + 4.0], paint::WHITE, true);
        }
        Mark::Hidden(paired) => {
            framed(if paired { 0xFF2E_D84E } else { 0xFF60_6060 }, if paired { 0xFF1C_4A26 } else { 0xFF20_2020 });
            if let Some(stack) = kept.get(&n) {
                draw.gui_draw_item_with(stack, [x, y], None);
            }
        }
    }
}
/// What the item at `x`, `y` is worth, small, over the top of its slot: its count is at the bottom.
pub fn label(draw: &mut dyn DrawContext, value: f64, [x, y]: [f32; 2]) {
    let text = crate::data::short(value);
    let wide = (draw.text_width(&text) * 0.5).ceil();
    let left = x + ((16.0 - wide) / 2.0).floor();
    draw.fill([left - 1.0, y - 1.0, wide + 2.0, 6.0], 0xD000_0000);
    draw.text_scaled(&text, [left, y], paint::GOLD, false, 0.5);
}
/// Whether a slot of the game shows what it hides.
pub fn uncovered(n: usize, cell: &Cell) -> bool {
    (9..45).contains(&n) && !covered(cell)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Game {
    Chronomatron,
    Ultrasequencer,
    Superpairs,
}
/// The game whose menu has this title: "Chronomatron (Grand)"; not the menus where one is chosen.
pub fn titled(title: &str) -> Option<Game> {
    let (name, stake) = title.trim().split_once(" (")?;
    let stake = stake.strip_suffix(')')?;
    if stake.is_empty() || !stake.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    match name {
        "Chronomatron" => Some(Game::Chronomatron),
        "Ultrasequencer" => Some(Game::Ultrasequencer),
        "Superpairs" => Some(Game::Superpairs),
        _ => None,
    }
}

/// What a slot shows: the item's id without its namespace, its plain name, and whether it shines.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub item: String,
    pub name: String,
    pub shines: bool,
}
/// How a slot is marked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// The one to click now, the one after, and one that is both.
    Now,
    Then,
    Twice,
    /// Its place in the order, and whether it is now's.
    Number(usize, bool),
    /// Covered again: what it hid is drawn. Whether its other half is known.
    Hidden(bool),
}

/// The chain that gives three clicks at the Superpairs, from the lines of a stake: "Chain of 9: +3 Clicks".
pub fn goal(lines: &[String]) -> Option<usize> {
    let line = lines.iter().find(|l| l.contains("+3 Click"))?;
    line.split_once(':')?.0.split_whitespace().last()?.parse().ok()
}
/// Tells of them for a while, right over the menu.
pub fn tell(p: &mut paint::Painter<'_, ()>, [x, y, w, _]: paint::Rect, title: &str, line: &str) {
    let wide = p.width(title).max(p.width(line)) + 16.0;
    let at = [(x + (w - wide) / 2.0).floor(), (y - 34.0).max(2.0), wide, 28.0];
    p.framed(at, GREEN, paint::WINDOW);
    p.centred(title, [at[0], at[1] + 3.0, wide, 11.0], GREEN);
    p.centred(line, [at[0], at[1] + 14.0, wide, 11.0], paint::WHITE);
}
/// How long that stays, and how long after the last click of a round the next may take to come.
pub const LOG: &str = "chronomatron.txt";
pub const TELLS: u64 = 6000;
const LOST: u64 = 2000;

/// The slot that says what goes on.
const SAYS: usize = 49;
/// The slot whose count is the round of the Chronomatron.
pub const ROUND: usize = 4;
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Phase {
    #[default]
    Before,
    Shows,
    Plays,
}
#[derive(Default)]
pub struct Table {
    pub game: Option<Game>,
    phase: Phase,
    /// Which round the menu says it is, 0 when it does not: as many notes are to be clicked.
    pub round: usize,
    /// The game's milliseconds, and the chain that gives three clicks at the Superpairs, 0 when unknown.
    pub now: u64,
    pub goal: usize,
    /// Whether that was told, and is to be.
    told: bool,
    news: bool,
    /// When the last right click was.
    clicked: u64,
    /// The colour of each button, as first seen: one just clicked is empty until the server puts it
    /// back, and what the pointer holds may lie on another meanwhile.
    board: BTreeMap<usize, String>,
    /// What went on, for when something goes wrong.
    pub log: Vec<String>,
    last: String,
    /// The colours in the order they are to be clicked, and those of the round before.
    chain: Vec<String>,
    base: Vec<String>,
    /// Those that shone in this round, and the slot that shines now.
    heard: Vec<String>,
    lit: Option<usize>,
    /// Whether the player clicked in this round.
    touched: bool,
    /// The slot of each number.
    order: BTreeMap<usize, usize>,
    /// How many were clicked.
    done: usize,
    /// What each uncovered slot held.
    seen: BTreeMap<usize, Cell>,
}
/// The colour of a button, lit or not.
fn colour(item: &str) -> Option<&str> {
    ["_stained_glass", "_terracotta", "_wool", "_concrete"].iter().find_map(|end| item.strip_suffix(end))
}
/// The slot of the button that shines: enchanted, or of clay among glass.
fn shining(cells: &[Option<Cell>]) -> Option<(usize, &str)> {
    let buttons = || cells.iter().enumerate().skip(9).take(36).filter_map(|(n, c)| Some((n, c.as_ref()?)));
    let glass = buttons().any(|(_, c)| c.item.ends_with("_stained_glass"));
    let lit = |c: &Cell| c.shines || glass && c.item.ends_with("_terracotta");
    buttons().filter(|(_, c)| lit(c)).find_map(|(n, c)| Some((n, colour(&c.item)?)))
}
fn covered(cell: &Cell) -> bool {
    cell.item.contains("stained_glass")
}

impl Table {
    pub fn leave(&mut self) {
        *self = Self::default();
    }
    /// Looks at the menu's own slots.
    pub fn look(&mut self, game: Game, cells: &[Option<Cell>]) {
        if self.game != Some(game) {
            *self = Self { game: Some(game), round: self.round, now: self.now, goal: self.goal, ..Self::default() };
        }
        let says = cells.get(SAYS).and_then(Option::as_ref).map_or("", |c| c.name.as_str());
        let phase = match says {
            _ if says.starts_with("Remember the pattern") => Phase::Shows,
            _ if says.starts_with("Timer") => Phase::Plays,
            // The menu is being filled.
            _ => self.phase,
        };
        for (n, cell) in cells.iter().enumerate().skip(9).take(36) {
            if game == Game::Chronomatron && let Some(colour) = cell.as_ref().and_then(|c| colour(&c.item)) {
                self.board.entry(n).or_insert_with(|| colour.to_owned());
            }
        }
        // The next round comes at once after the last click. It didn't: the server missed that one.
        if phase == Phase::Plays && self.done > 0 && self.done >= self.asked() && self.now.saturating_sub(self.clicked) > LOST {
            self.done -= 1;
            self.note(format!("no round came, back to click {}", self.done + 1));
        }
        if game == Game::Chronomatron {
            let lit = shining(cells).map(|(n, colour)| format!("{n} {colour}")).unwrap_or_default();
            let state = format!("round {}, {}, lit: {lit}", self.round, says.split(':').next().unwrap_or_default());
            if state != self.last {
                self.last.clone_from(&state);
                self.note(state);
            }
        }
        if phase != self.phase {
            let whole = self.done > 0 && self.done >= self.asked();
            if phase == Phase::Shows && self.phase == Phase::Plays && whole {
                self.reach(self.asked());
            }
            // What was heard before the menu said so belongs to the first round.
            if phase == Phase::Shows && self.phase == Phase::Plays {
                // One clicked to its end was right.
                self.base = if self.done < self.chain.len() { Vec::new() } else { self.chain.clone() };
                (self.heard, self.lit) = (Vec::new(), None);
            }
            if phase == Phase::Shows {
                self.order.clear();
            } else if phase == Phase::Plays {
                self.learn();
            }
            (self.phase, self.done, self.touched) = (phase, 0, false);
        }
        if game == Game::Chronomatron {
            self.reach(self.round.saturating_sub(1));
        }
        let shown = cells.iter().enumerate().skip(9).take(36).filter_map(|(n, c)| Some((n, c.as_ref()?)));
        match game {
            // The last note, the new one, shines only as the player's turn begins.
            Game::Chronomatron if phase != Phase::Plays || !self.touched => {
                let Some((n, colour)) = shining(cells) else {
                    self.lit = None;
                    return;
                };
                if self.lit != Some(n) {
                    self.heard.push(self.board.get(&n).map_or(colour, String::as_str).to_owned());
                    self.lit = Some(n);
                    if phase == Phase::Plays {
                        self.learn();
                    }
                }
            }
            Game::Ultrasequencer if phase == Phase::Shows => {
                self.order.extend(shown.filter_map(|(n, c)| Some((c.name.trim().parse().ok()?, n))));
            }
            Game::Superpairs => self.seen.extend(shown.filter(|(_, c)| !covered(c)).map(|(n, c)| (n, c.clone()))),
            _ => {}
        }
    }
    /// Each round shows what the one before did, and one more: only the last note is news. When the
    /// round before is not known, as many of the last notes as the round has: the button that was
    /// clicked last may shine once more before the first.
    fn learn(&mut self) {
        let Some(last) = self.heard.last() else { return };
        if !self.base.is_empty() && (self.round == 0 || self.round == self.base.len() + 1) {
            self.chain.clone_from(&self.base);
            self.chain.push(last.clone());
        } else {
            let old = if self.round == 0 { 0 } else { self.heard.len().saturating_sub(self.round) };
            self.chain = self.heard[old..].to_vec();
        }
    }
    /// How many clicks this round takes.
    fn asked(&self) -> usize {
        if self.game == Some(Game::Chronomatron) { self.chain.len() } else { self.order.len() }
    }
    /// A chain this long was clicked.
    fn reach(&mut self, long: usize) {
        if self.goal > 0 && long >= self.goal && !self.told {
            (self.told, self.news) = (true, true);
        }
    }
    /// Whether the three clicks were just won. Says it once a game.
    pub fn news(&mut self) -> bool {
        std::mem::take(&mut self.news)
    }
    fn next(&self, after: usize) -> Option<usize> {
        self.order.values().nth(self.done + after).copied()
    }
    pub fn note(&mut self, text: String) {
        if self.log.len() < 2000 {
            self.log.push(format!("{} {text}", self.now));
        }
    }
    /// Whether each click on slot `n` is one of a game where a wrong one loses.
    pub fn strict(&self, n: usize) -> bool {
        matches!(self.game, Some(Game::Chronomatron | Game::Ultrasequencer)) && (9..45).contains(&n)
    }
    /// Whether a click on slot `n` would be right, as far as is known.
    pub fn may(&self, n: usize) -> bool {
        match (self.game, self.phase) {
            (_, Phase::Before) => true,
            (_, Phase::Shows) => false,
            (Some(Game::Chronomatron), _) => self.chain.is_empty() || self.board.get(&n).is_some_and(|on| Some(on) == self.chain.get(self.done)),
            (Some(Game::Ultrasequencer), _) => self.order.is_empty() || self.next(0) == Some(n),
            _ => true,
        }
    }
    /// Notes a click and whether it goes to the server.
    pub fn clicks(&mut self, n: usize, goes: bool) {
        let name = |on: Option<&String>| on.map_or("?", String::as_str).to_owned();
        let text = format!("click on {n} {}, wanted {} ({} of {}): {}", name(self.board.get(&n)), name(self.chain.get(self.done)), self.done + 1, self.asked(), if goes { "sent" } else { "kept" });
        self.note(text);
    }
    /// A click on slot `n`: whether it is right. One that is counts.
    pub fn click(&mut self, n: usize) -> bool {
        // Only while it is the player's turn, and only if the order is known.
        if self.phase != Phase::Plays || !(9..45).contains(&n) {
            return true;
        }
        self.touched = true;
        let right = match self.game {
            Some(Game::Chronomatron) if !self.chain.is_empty() => {
                self.board.get(&n).is_some_and(|on| Some(on) == self.chain.get(self.done))
            }
            Some(Game::Ultrasequencer) if !self.order.is_empty() => self.next(0) == Some(n),
            _ => return true,
        };
        if right {
            (self.done, self.clicked) = (self.done + 1, self.now);
        }
        right
    }
    /// The marks to draw, and on which slots.
    pub fn marks(&self, cells: &[Option<Cell>]) -> Vec<(usize, Mark)> {
        let shown = || cells.iter().enumerate().skip(9).take(36).filter_map(|(n, c)| Some((n, c.as_ref()?)));
        match self.game {
            Some(Game::Chronomatron) if self.phase == Phase::Plays => {
                let [now, then] = [0, 1].map(|n| self.chain.get(self.done + n));
                let mark = |on: &String| match Some(on) {
                    on if on == now => Some(if now == then { Mark::Twice } else { Mark::Now }),
                    on if on == then => Some(Mark::Then),
                    _ => None,
                };
                self.board.iter().filter_map(|(n, on)| Some((*n, mark(on)?))).collect()
            }
            Some(Game::Ultrasequencer) if self.phase == Phase::Plays => {
                self.order.iter().skip(self.done).enumerate().map(|(i, (number, slot))| (*slot, Mark::Number(*number, i == 0))).collect()
            }
            Some(Game::Superpairs) => {
                let hidden: Vec<_> = shown().filter(|(n, c)| covered(c) && self.seen.contains_key(n)).map(|(n, _)| n).collect();
                let paired = |n: usize| self.seen.iter().any(|(m, cell)| *m != n && *cell == self.seen[&n]);
                hidden.into_iter().map(|n| (n, Mark::Hidden(paired(n)))).collect()
            }
            _ => Vec::new(),
        }
    }
}
