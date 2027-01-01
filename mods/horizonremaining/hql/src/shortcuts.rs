//! The player's own shortcuts: a command run by a shorter one, by a key, or by either.

use crate::ui::World;
use std::sync::{Mutex, MutexGuard, PoisonError};

const FILE: &str = "shortcuts.txt";
/// How many there may be, and how long what is written in them.
const MOST: usize = 100;
pub const LONGEST: usize = 200;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shortcut {
    /// Both without their slash.
    pub command: String,
    pub alias: String,
    /// The key as the game names it, none when empty, and what is held with it.
    pub key: String,
    pub held: u32,
    /// What is written on that key.
    pub label: String,
}
/// What the controls of the list do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edit {
    /// The player's own, or the warps there are already.
    Warps(bool),
    Add,
    Remove(usize),
    /// Writes in the command, or in what stands for it.
    Write(usize, bool),
    Key(usize),
}
struct State {
    read: bool,
    changed: bool,
    all: Vec<Shortcut>,
}
static STATE: Mutex<State> = Mutex::new(State { read: false, changed: false, all: Vec::new() });
fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn read(text: &str) -> Vec<Shortcut> {
    let one = |line: &str| {
        let mut parts = line.split('\t').map(str::to_owned);
        let (command, alias, key) = (parts.next()?, parts.next()?, parts.next()?);
        Some(Shortcut { command, alias, key, held: parts.next()?.trim().parse().ok()?, label: String::new() }).filter(|s| !s.command.is_empty())
    };
    text.lines().filter_map(one).take(MOST).collect()
}
pub fn write(all: &[Shortcut]) -> String {
    all.iter().map(|s| format!("{}\t{}\t{}\t{}\n", s.command, s.alias, s.key, s.held)).collect()
}
/// At each tick: reads them once, writes them when they changed, and finds what is on their keys.
pub fn follow(world: &dyn World, label: &dyn Fn(&str) -> Option<String>) {
    let mut state = state();
    if !std::mem::replace(&mut state.read, true) {
        state.all = world.load(FILE).map(|text| read(&text)).unwrap_or_default();
    }
    for one in state.all.iter_mut().filter(|s| !s.key.is_empty() && s.label.is_empty()) {
        let with: String = [(1, "Shift+"), (2, "Ctrl+"), (4, "Alt+")].into_iter().filter(|m| one.held & m.0 != 0).map(|m| m.1).collect();
        one.label = with + &label(&one.key).unwrap_or_else(|| one.key.rsplit('.').next().unwrap_or("-").to_uppercase());
    }
    if std::mem::take(&mut state.changed) {
        world.keep(FILE, &write(&state.all));
    }
}
pub fn all() -> Vec<Shortcut> {
    state().all.clone()
}
/// One more, empty, before the others: false when there are too many.
pub fn add() -> bool {
    let mut state = state();
    let fits = state.all.len() < MOST;
    if fits {
        state.all.insert(0, Shortcut::default());
    }
    fits
}
pub fn remove(n: usize) {
    let mut state = state();
    if n < state.all.len() {
        state.all.remove(n);
        state.changed = true;
    }
}
/// What was written in one of them: the command, or what stands for it.
pub fn put(n: usize, alias: bool, text: &str) {
    let mut state = state();
    if let Some(one) = state.all.get_mut(n) {
        let text = text.trim().trim_start_matches('/').trim_start();
        if alias {
            one.alias = text.chars().filter(|c| !c.is_whitespace()).collect();
        } else {
            text.clone_into(&mut one.command);
        }
        state.changed = true;
    }
}
/// Gives one its key, taken from the one that had it; an empty name for none.
pub fn bind(n: usize, key: &str, held: u32) {
    let mut state = state();
    for (at, one) in state.all.iter_mut().enumerate() {
        if at == n {
            (one.key, one.held) = (key.to_owned(), held);
            one.label.clear();
        } else if !key.is_empty() && one.key == key && one.held == held {
            one.key.clear();
            one.label.clear();
        }
    }
    state.changed = true;
}
/// What a command the player typed stands for, with all that follows it.
pub fn stands(typed: &str) -> Option<String> {
    let typed = typed.trim().trim_start_matches('/');
    let (first, rest) = typed.split_once(char::is_whitespace).unwrap_or((typed, ""));
    // The one that opens the settings always does.
    if first.is_empty() || first.eq_ignore_ascii_case("hql") {
        return None;
    }
    let state = state();
    let one = state.all.iter().find(|s| !s.command.is_empty() && s.alias.to_lowercase() == first.to_lowercase())?;
    Some(format!("{} {}", one.command, rest.trim()).trim_end().to_owned())
}
/// The command of a key that was pressed.
pub fn pressed(key: &str, held: u32) -> Option<String> {
    state().all.iter().find(|s| s.key == key && s.held == held & 7 && !s.command.is_empty()).map(|s| s.command.clone())
}
/// Whether any has a key with these held.
pub fn keyed(held: u32) -> bool {
    state().all.iter().any(|s| !s.key.is_empty() && s.held == held & 7 && !s.command.is_empty())
}
