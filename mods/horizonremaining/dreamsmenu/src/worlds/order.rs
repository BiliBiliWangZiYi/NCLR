// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! How the player wants the worlds in order, which of them are shown, and what is kept of that.
use crate::config::{entries, pieces, quoted, string};
use mod_api::{ClientHost, ConfigPath};
use std::{
    collections::HashSet,
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicU32, Ordering as Memory},
    },
};

const FILE: &str = "dreamsmenu/favourite-worlds.json";
const WEEK: i64 = 7 * 24 * 60 * 60 * 1000;

pub const SORTS: [&str; 4] = ["last_played", "name", "created", "size"];
pub const NAME: usize = 1;
pub const CREATED: usize = 2;
pub const SIZE: usize = 3;
pub const MODES: [&str; 5] = ["survival", "creative", "adventure", "spectator", "hardcore"];
pub const STATES: [&str; 4] = ["cheats", "other_version", "warnings", "this_week"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prefs {
    /// One of `SORTS`.
    pub sort: usize,
    pub ascending: bool,
    /// Which of `MODES` are shown, all if none is picked; and which of `STATES` a world must have.
    pub modes: [bool; 5],
    pub states: [bool; 4],
    pub favourites_only: bool,
    pub favourites: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The same again turns the order round.
    Sort(usize),
    Mode(usize),
    State(usize),
    FavouritesOnly,
    Clear,
}

/// What the order and the filters go by.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub folder: String,
    pub name: String,
    /// In milliseconds since 1970, as `created` is.
    pub played: i64,
    pub mode: Option<usize>,
    pub cheats: bool,
    pub other_version: bool,
    pub warnings: bool,
    pub created: Option<i64>,
    pub size: Option<i64>,
}

static PREFS: Mutex<Option<Prefs>> = Mutex::new(None);
static REVISION: AtomicU32 = AtomicU32::new(0);

fn lock() -> MutexGuard<'static, Option<Prefs>> {
    PREFS.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn prefs() -> Prefs {
    lock().clone().unwrap_or_default()
}

/// Another number whenever the choices were changed.
pub fn revision() -> u32 {
    REVISION.load(Memory::Relaxed)
}

pub fn load(host: &dyn ClientHost) {
    let Ok(path) = ConfigPath::new(FILE) else { return };
    let Ok(bytes) = host.config_files().read(&path) else { return };
    *lock() = std::str::from_utf8(&bytes).ok().and_then(Prefs::parse);
}

/// Changes the choices and writes them down.
pub fn change(host: &dyn ClientHost, change: impl FnOnce(&mut Prefs)) {
    let text = {
        let mut held = lock();
        let prefs = held.get_or_insert_default();
        change(prefs);
        prefs.write()
    };
    REVISION.fetch_add(1, Memory::Relaxed);
    let Ok(path) = ConfigPath::new(FILE) else { return };
    if let Err(e) = host.config_files().write(&path, text.as_bytes()) {
        eprintln!("dreamsmenu: the order of the worlds can't be saved: {e:?}");
    }
}

impl Prefs {
    /// How many filters are on.
    pub fn filters(&self) -> usize {
        self.modes.iter().chain(&self.states).filter(|on| **on).count() + usize::from(self.favourites_only)
    }

    pub fn is_favourite(&self, folder: &str) -> bool {
        self.favourites.iter().any(|f| f == folder)
    }

    pub fn toggle_favourite(&mut self, folder: &str) {
        if self.is_favourite(folder) {
            self.favourites.retain(|f| f != folder);
        } else {
            self.favourites.push(folder.to_owned());
        }
    }

    pub fn apply(&mut self, change: Change) {
        match change {
            Change::Sort(sort) if sort == self.sort => self.ascending = !self.ascending,
            Change::Sort(sort) => (self.sort, self.ascending) = (sort, sort == NAME),
            Change::Mode(i) => self.modes[i] = !self.modes[i],
            Change::State(i) => self.states[i] = !self.states[i],
            Change::FavouritesOnly => self.favourites_only = !self.favourites_only,
            Change::Clear => (self.modes, self.states, self.favourites_only) = Default::default(),
        }
    }

    fn accepts(&self, world: &Facts, now: i64) -> bool {
        let has = [world.cheats, world.other_version, world.warnings, world.played > 0 && now - world.played <= WEEK];
        (!self.favourites_only || self.is_favourite(&world.folder))
            && (self.modes == [false; 5] || world.mode.is_some_and(|m| self.modes[m]))
            && self.states.iter().zip(has).all(|(wanted, has)| !wanted || has)
    }

    fn parse(text: &str) -> Option<Self> {
        let mut prefs = Self::default();
        let mut ascending = None;
        let strings = |value: &str| -> Vec<String> {
            pieces(value, ['[', ']']).unwrap_or_default().into_iter().map(string).collect()
        };
        for (key, value) in entries(text)? {
            match key.as_str() {
                "sort" => prefs.sort = SORTS.iter().position(|s| *s == string(&value)).unwrap_or(0),
                "ascending" => ascending = Some(value == "true"),
                "modes" => prefs.modes = MODES.map(|m| strings(&value).iter().any(|v| v == m)),
                "states" => prefs.states = STATES.map(|s| strings(&value).iter().any(|v| v == s)),
                "favouritesOnly" => prefs.favourites_only = value == "true",
                "favourites" => prefs.favourites = strings(&value),
                _ => {}
            }
        }
        prefs.ascending = ascending.unwrap_or(prefs.sort == NAME);
        Some(prefs)
    }

    fn write(&self) -> String {
        let list = |all: Vec<&str>| format!("[{}]", all.into_iter().map(quoted).collect::<Vec<_>>().join(", "));
        let picked = |names: &[&'static str], on: &[bool]| {
            list(names.iter().zip(on).filter(|(_, on)| **on).map(|(name, _)| *name).collect())
        };
        let lines = [
            ("sort", quoted(SORTS[self.sort])),
            ("ascending", self.ascending.to_string()),
            ("modes", picked(&MODES, &self.modes)),
            ("states", picked(&STATES, &self.states)),
            ("favouritesOnly", self.favourites_only.to_string()),
            ("favourites", list(self.favourites.iter().map(String::as_str).collect())),
        ];
        let lines: Vec<_> = lines.iter().map(|(key, value)| format!("  \"{key}\": {value}")).collect();
        format!("{{\n{}\n}}\n", lines.join(",\n"))
    }
}

/// Which of the worlds are shown, in their order. Favourites come first, and a world whose size or
/// age isn't known goes last.
pub fn shown(worlds: &[Facts], query: &str, prefs: &Prefs, now: i64) -> Vec<usize> {
    let query = query.to_lowercase();
    let favourites: HashSet<&str> = prefs.favourites.iter().map(String::as_str).collect();
    let names: Vec<String> = worlds.iter().map(|w| w.name.to_lowercase()).collect();
    let matches = |i: usize| names[i].contains(&query) || worlds[i].folder.to_lowercase().contains(&query);
    let mut out: Vec<usize> = (0..worlds.len()).filter(|&i| matches(i) && prefs.accepts(&worlds[i], now)).collect();
    out.sort_by(|&i, &j| {
        let (a, b) = (&worlds[i], &worlds[j]);
        let turned = |order: std::cmp::Ordering| if prefs.ascending { order } else { order.reverse() };
        let known = |a: Option<i64>, b: Option<i64>| match (a, b) {
            (Some(a), Some(b)) => turned(a.cmp(&b)),
            _ => a.is_none().cmp(&b.is_none()),
        };
        let chosen = match prefs.sort {
            NAME => turned(names[i].cmp(&names[j])),
            CREATED => known(a.created, b.created),
            SIZE => known(a.size, b.size),
            _ => turned(a.played.cmp(&b.played)),
        };
        let loved = |w: &Facts| !favourites.contains(w.folder.as_str());
        loved(a).cmp(&loved(b)).then(chosen).then(b.played.cmp(&a.played)).then_with(|| a.folder.cmp(&b.folder))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 24 * 60 * 60 * 1000;

    fn worlds() -> Vec<Facts> {
        let world = |folder: &str, name: &str, days_ago: i64, mode| Facts {
            folder: folder.into(),
            name: name.into(),
            played: (100 - days_ago) * DAY,
            mode: Some(mode),
            ..Facts::default()
        };
        vec![
            Facts { size: Some(5), ..world("a", "Zoo", 1, 0) },
            Facts { cheats: true, ..world("b", "apple", 30, 1) },
            Facts { size: Some(90), cheats: true, ..world("c", "Mine", 3, 4) },
        ]
    }

    fn order(query: &str, prefs: &Prefs) -> Vec<usize> {
        shown(&worlds(), query, prefs, 100 * DAY)
    }

    #[test]
    fn each_order_goes_both_ways() {
        let mut prefs = Prefs::default();
        assert_eq!(order("", &prefs), [0, 2, 1]);
        prefs.apply(Change::Sort(0));
        assert_eq!(order("", &prefs), [1, 2, 0]);
        prefs.apply(Change::Sort(NAME));
        assert_eq!(order("", &prefs), [1, 2, 0]);
        prefs.apply(Change::Sort(SIZE));
        assert_eq!(order("", &prefs), [2, 0, 1]);
        prefs.apply(Change::Sort(SIZE));
        assert_eq!(order("", &prefs), [0, 2, 1], "an unknown size stays last");
        prefs.toggle_favourite("b");
        assert_eq!(order("", &prefs), [1, 0, 2]);
    }

    #[test]
    fn the_search_and_the_filters_go_together() {
        let mut prefs = Prefs::default();
        assert_eq!(order("MI", &prefs), [2]);
        assert_eq!(order("b", &prefs), [1], "by its folder");
        prefs.apply(Change::State(0));
        assert_eq!(order("", &prefs), [2, 1]);
        prefs.apply(Change::State(3));
        assert_eq!(order("", &prefs), [2]);
        prefs.apply(Change::Mode(0));
        assert!(order("", &prefs).is_empty() && prefs.filters() == 3);
        prefs.apply(Change::Clear);
        prefs.apply(Change::Mode(0));
        prefs.apply(Change::Mode(1));
        assert_eq!(order("", &prefs), [0, 1]);
    }

    #[test]
    fn the_choices_are_kept() {
        let mut prefs = Prefs { favourites: vec!["Новый \"мир\", 2]".into(), "w".into()], ..Prefs::default() };
        for change in [Change::Sort(NAME), Change::Mode(4), Change::State(2), Change::FavouritesOnly] {
            prefs.apply(change);
        }
        assert_eq!(Prefs::parse(&prefs.write()), Some(prefs));
        assert_eq!(Prefs::parse("{}"), Some(Prefs::default()));
        assert_eq!(Prefs::parse(r#"{"sort": "name", "modes": 7}"#).map(|p| (p.sort, p.ascending)), Some((NAME, true)));
        assert_eq!(Prefs::parse("nonsense"), None);
    }
}
