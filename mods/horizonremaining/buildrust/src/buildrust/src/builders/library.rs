//! The blueprints of the world and the players' books of them (`BptRootIndex`, `BptPlayerIndex`), and the library
//! block that copies between the two (`TileBlueprintLibrary`).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Lines per page (`BuildRustBuilders.LIBRARY_PAGE_SIZE`).
pub const PAGE_SIZE: usize = 12;
/// Ticks either copy takes.
pub const JOB_TICKS: u32 = 100;
/// Characters of a name shown on a line (`MAX_BLUEPRINTS_NAME_SIZE`).
pub const NAME_CHARS: usize = 14;

/// Every blueprint of the world, by the file key it has in the books. The blueprints themselves are kept by number.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Shelf {
    /// The last number handed out (`maxBpt`); 0 is a blank item's.
    pub last: u32,
    pub entries: BTreeMap<String, Entry>,
    /// The keys in each player's book.
    pub books: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub number: u32,
    pub name: String,
}

impl Shelf {
    /// `storeBluePrint`: the number of a new blueprint.
    pub fn store(&mut self, name: &str) -> u32 {
        self.last += 1;
        let entry = Entry {
            number: self.last,
            name: name.to_string(),
        };
        self.entries.insert(self.key_for(name), entry);
        self.last
    }

    /// `<name>.bpt`, or the first free `<name>_<n>.bpt`.
    fn key_for(&self, name: &str) -> String {
        let base = if name.is_empty() { "unnamed" } else { name };
        let numbered = (0..).map(|n| format!("{base}_{n}.bpt"));
        std::iter::once(format!("{base}.bpt"))
            .chain(numbered)
            .find(|key| !self.entries.contains_key(key))
            .unwrap_or_default()
    }

    /// A player's book; a new one holds everything there is so far.
    fn book(&mut self, owner: &str) -> &mut BTreeSet<String> {
        let all = &self.entries;
        self.books
            .entry(owner.to_string())
            .or_insert_with(|| all.keys().cloned().collect())
    }

    /// `addBlueprint`.
    fn add(&mut self, owner: &str, number: u32) {
        let key = self.entries.iter().find(|(_, e)| e.number == number);
        if let Some(key) = key.map(|(key, _)| key.clone()) {
            self.book(owner).insert(key);
        }
    }

    /// `getNextPage`: the entries after `after`, or the first ones.
    fn after(&mut self, owner: &str, after: Option<&str>) -> Vec<String> {
        let later = |key: &&String| after.is_none_or(|after| key.as_str() > after);
        let book = self.book(owner).iter();
        book.filter(later).take(PAGE_SIZE).cloned().collect()
    }

    /// `getPrevPage`, in the order it is read.
    fn before(&mut self, owner: &str, before: &str) -> Vec<String> {
        let book = self.book(owner).iter().rev();
        let earlier = book.filter(|key| key.as_str() < before);
        let mut page: Vec<_> = earlier.take(PAGE_SIZE).cloned().collect();
        page.reverse();
        page
    }
}

/// A line of the page: the entry's key and the name shown.
type Line = (String, String);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Library {
    /// The player who placed it; the book is theirs.
    pub owner: String,
    /// Only the owner opens it.
    pub locked: bool,
    pub page: Vec<Line>,
    pub selected: Option<usize>,
    /// Ticks the blueprint in slot 0 has been read for.
    pub progress_in: u32,
    /// Ticks the item in slot 2 has been written for.
    pub progress_out: u32,
}

/// What the glue does with the four slots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    /// Slot 0 goes to slot 1: its blueprint is in the book.
    Stored,
    /// Slot 2 goes to slot 3 as a copy of this entry; None is a blank one.
    Written(Option<Entry>),
}

impl Library {
    fn show(&mut self, shelf: &Shelf, keys: Vec<String>) {
        let line = |key: String| {
            let name = shelf.entries.get(&key)?.name.clone();
            Some((key, name))
        };
        self.page = keys.into_iter().filter_map(line).collect();
        self.selected = None;
    }

    /// The first page.
    pub fn open(&mut self, shelf: &mut Shelf) {
        let keys = shelf.after(&self.owner, None);
        self.show(shelf, keys);
    }

    /// A press of `>`: past the last page comes an empty one, then the first again.
    pub fn next_page(&mut self, shelf: &mut Shelf) {
        let last = self.page.last().map(|(key, _)| key.clone());
        let keys = shelf.after(&self.owner, last.as_deref());
        self.show(shelf, keys);
    }

    /// A press of `<`. The original has the page before (`getPrevPage`) but never uses it, and goes one line
    /// down instead.
    pub fn previous_page(&mut self, shelf: &mut Shelf) {
        let keys = match self.page.first() {
            Some((first, _)) => shelf.before(&self.owner, first),
            None => Vec::new(),
        };
        if keys.is_empty() {
            self.open(shelf);
        } else {
            self.show(shelf, keys);
        }
    }

    pub fn select(&mut self, line: usize) {
        if line < self.page.len() {
            self.selected = Some(line);
        }
    }

    /// `deleteSelectedBpt`: out of the book, not out of the world.
    pub fn delete_selected(&mut self, shelf: &mut Shelf) {
        let Some((key, _)) = self.selected.and_then(|line| self.page.get(line)) else {
            return;
        };
        shelf.book(&self.owner).remove(key);
        let first = self.page[0].0.clone();
        let before = shelf.before(&self.owner, &first).pop();
        let keys = shelf.after(&self.owner, before.as_deref());
        self.show(shelf, keys);
    }

    /// `updateEntity`. `slots`: the number of the blueprint in slot 0, and whether slots 1 to 3 hold something.
    pub fn tick(
        &mut self,
        slots: (Option<u32>, [bool; 3]),
        shelf: impl FnOnce() -> Shelf,
    ) -> Vec<Act> {
        let (input, [stored, blank, written]) = slots;
        let count = |ticks: u32, running: bool| match running {
            true => (ticks + 1).min(JOB_TICKS),
            false => 0,
        };
        self.progress_in = count(self.progress_in, input.is_some());
        self.progress_out = count(self.progress_out, blank);
        let reads = input.filter(|_| self.progress_in == JOB_TICKS && !stored);
        let writes = self.progress_out == JOB_TICKS && !written;
        let mut acts = Vec::new();
        if reads.is_none() && !writes {
            return acts;
        }
        let shelf = shelf();
        if writes {
            let line = self.selected.and_then(|line| self.page.get(line));
            let entry = line.and_then(|(key, _)| shelf.entries.get(key));
            acts.push(Act::Written(entry.cloned()));
            self.progress_out = 0;
        }
        if reads.is_some() {
            acts.push(Act::Stored);
            self.progress_in = 0;
        }
        acts
    }

    /// The blueprint read from slot 0 goes in the book.
    pub fn keep(&mut self, shelf: &mut Shelf, number: u32) {
        shelf.add(&self.owner, number);
        self.open(shelf);
    }
}

/// What can be clicked on the screen (`GuiBlueprintLibrary`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Previous,
    Next,
    Delete,
    Lock,
}

impl Button {
    pub const ALL: [Button; 4] = [Button::Previous, Button::Next, Button::Delete, Button::Lock];

    /// Its left, top, width and height.
    pub fn place(self) -> [f32; 4] {
        match self {
            Button::Previous => [100.0, 23.0, 20.0, 20.0],
            Button::Next => [122.0, 23.0, 20.0, 20.0],
            Button::Delete => [100.0, 114.0, 25.0, 20.0],
            Button::Lock => [127.0, 114.0, 40.0, 20.0],
        }
    }
}

/// What a click at `at` sends: a button's index, or its line's number after the buttons.
pub fn click([x, y]: [f32; 2]) -> Option<i32> {
    let inside = |b: &Button| {
        let [left, top, width, height] = b.place();
        (left..left + width).contains(&x) && (top..top + height).contains(&y)
    };
    if let Some(button) = Button::ALL.iter().position(inside) {
        return Some(button as i32);
    }
    let line = ((y - 24.0) / 9.0).floor();
    let on_page = (8.0..=88.0).contains(&x) && (0.0..PAGE_SIZE as f32).contains(&line);
    on_page.then(|| Button::ALL.len() as i32 + line as i32)
}
