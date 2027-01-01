//! The pet that is out: told by the player list, the chat and the menu of pets, which is also where
//! its looks and what it holds are learnt.

use crate::data::{Data, Kind, plain};
use crate::json::{Json, quoted};
use crate::ui::World;

/// How long the player list may be behind what the chat said, in milliseconds.
const BEHIND: u64 = 4000;
/// How often the open menu is read, in milliseconds.
const LOOK: u64 = 250;

/// "§6Golden Dragon§d ✦" as "§6Golden Dragon": its last colour before the name, and the name.
fn clean(mut text: &str) -> String {
    // "[152✦] Golden Dragon": some have a number of their own before the name.
    while plain(text).trim_start().starts_with('[') && let Some((_, rest)) = text.split_once(']') {
        text = rest;
    }
    let text = text.split('✦').next().unwrap_or("");
    let (mut colour, mut chars) = ('f', text.chars());
    while let Some(c) = chars.next() {
        match c {
            '§' => colour = chars.next().filter(char::is_ascii_hexdigit).unwrap_or(colour),
            c if c.is_whitespace() => {}
            _ => break,
        }
    }
    format!("§{colour}{}", plain(text).trim())
}
/// "[Lvl 87] Golden Dragon": the level and the name.
fn leveled(text: &str) -> Option<(u32, String)> {
    let (before, name) = text.split_once("] ")?;
    let before = plain(before);
    let level = before.rsplit_once("[Lvl ")?.1.trim().parse().ok()?;
    Some((level, clean(name))).filter(|n| n.1.chars().count() > 2)
}

/// A pet as the menu last showed it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    /// What tells it from another of the same kind.
    pub id: String,
    pub name: String,
    pub level: u32,
    pub held: String,
    pub max: bool,
    pub snbt: String,
}
/// What an item of the menu says of a pet, and whether that one is out.
pub fn shown(lines: &[String]) -> Option<(Kept, bool)> {
    let (first, lore) = lines.split_first()?;
    let (level, name) = leveled(first)?;
    let held = lore.iter().find(|line| plain(line).starts_with("Held Item: ")).and_then(|line| line.split_once(": "));
    let says = |words: &str| lore.iter().any(|line| plain(line).contains(words));
    let kept = Kept { id: name.clone(), name, level, held: held.map(|h| clean(h.1)).unwrap_or_default(), max: says("MAX LEVEL"), snbt: String::new() };
    Some((kept, says("Click to despawn")))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Out {
    pub name: String,
    /// 0 when nothing told it.
    pub level: u32,
}
/// What of the pet shows: its level and name on a line, the rest under it.
#[derive(Clone, Copy)]
pub struct Wants {
    pub name: bool,
    pub level: bool,
    pub xp: bool,
    pub item: bool,
}

#[derive(Default)]
pub struct Pets {
    file: String,
    all: Vec<Kept>,
    pub out: Option<Out>,
    /// How far the next level is, as the player list has it now.
    xp: Option<String>,
    changed: bool,
    told: Option<u64>,
    looked: u64,
    /// What the menu last showed.
    seen: Vec<Vec<String>>,
}
impl Pets {
    /// Goes by the profile whose file is `file`.
    pub fn at(&mut self, world: &dyn World, file: String) {
        if self.file == file {
            return;
        }
        self.save(world);
        *self = Self { file, ..Self::default() };
        let Some(json) = world.load(&self.file).and_then(|text| Json::parse(&text)) else { return };
        let read = |of: &Json| {
            let text = |key: &str| of.get(key).and_then(Json::text).unwrap_or_default().to_owned();
            let level = of.get("level").and_then(Json::number).unwrap_or(0.0) as u32;
            Kept { id: text("id"), name: text("name"), level, held: text("held"), max: of.get("max").is_some_and(Json::is_true), snbt: text("snbt") }
        };
        // An older version kept the number for the name.
        let named = |k: &Kept| !k.name.is_empty() && !plain(&k.name).starts_with('[');
        self.all = json.get("pets").and_then(Json::list).unwrap_or_default().iter().map(read).filter(named).collect();
        self.out = json.get("out").map(read).filter(named).map(|k| Out { name: k.name, level: k.level });
    }
    pub fn save(&mut self, world: &dyn World) {
        if !std::mem::take(&mut self.changed) || self.file.is_empty() {
            return;
        }
        let write = |k: &Kept| format!("{{\"id\":{},\"name\":{},\"level\":{},\"held\":{},\"max\":{},\"snbt\":{}}}", quoted(&k.id), quoted(&k.name), k.level, quoted(&k.held), k.max, quoted(&k.snbt));
        let out = self.out.as_ref().map_or("{}".to_owned(), |o| format!("{{\"name\":{},\"level\":{}}}", quoted(&o.name), o.level));
        let all: Vec<_> = self.all.iter().map(write).collect();
        world.keep(&self.file, &format!("{{\"out\":{out},\"pets\":[\n{}\n]}}\n", all.join(",\n")));
    }
    fn put(&mut self, out: Option<Out>) {
        if self.out != out {
            (self.out, self.xp, self.changed) = (out, None, true);
        }
    }
    pub fn looks(&mut self, now: u64) -> bool {
        let due = now.saturating_sub(self.looked) >= LOOK;
        if due {
            self.looked = now;
        }
        due
    }
    /// The items of the open menu; `more` gives the own number of one and the item as text.
    pub fn learn(&mut self, now: u64, items: Vec<Vec<String>>, more: &dyn Fn(usize) -> (Option<String>, String)) {
        if self.seen == items {
            return;
        }
        for (n, lines) in items.iter().enumerate() {
            let Some((mut kept, out)) = shown(lines) else { continue };
            if out {
                self.put(Some(Out { name: kept.name.clone(), level: kept.level }));
                self.told = Some(now);
            }
            if self.seen.get(n) == Some(lines) {
                continue;
            }
            let (id, snbt) = more(n);
            (kept.id, kept.snbt) = (id.unwrap_or(kept.id), snbt);
            match self.all.iter_mut().find(|k| k.id == kept.id) {
                Some(old) => self.changed |= std::mem::replace(old, kept.clone()) != kept,
                None => {
                    self.all.push(kept);
                    self.changed = true;
                }
            }
        }
        self.seen = items;
    }
    /// A message of the chat, with its colours as `§` codes.
    pub fn hear(&mut self, now: u64, line: &str) {
        let said = plain(line);
        let said = said.trim();
        // What comes after `word`, with its colours where they don't part it.
        let after = |word: &str| line.split_once(word).or_else(|| said.split_once(word)).map_or("", |s| s.1).to_owned();
        let until = |text: String| text.split('!').next().unwrap_or("").to_owned();
        if said.starts_with("You despawned your ") {
            self.put(None);
        } else if said.starts_with("You summoned your ") {
            let name = clean(&until(after("summoned your ")));
            let level = self.known(&name, 0).map_or(0, |k| k.level);
            self.put(Some(Out { name, level }));
        } else if said.starts_with("Autopet equipped your ") {
            let Some((level, name)) = leveled(&until(after("equipped your "))) else { return };
            self.put(Some(Out { name, level }));
        } else if let Some((name, level)) = said.strip_prefix("Your ").and_then(|s| s.split_once(" leveled up to level ")) {
            let level = level.trim_end_matches('!').trim().parse().ok();
            if let (Some(out), Some(level)) = (&mut self.out, level) && plain(&out.name) == name.trim() {
                (out.level, self.changed) = (level, true);
            }
            return;
        } else {
            return;
        }
        self.told = Some(now);
    }
    /// The lines under "Pet:" in the player list.
    pub fn list(&mut self, now: u64, lines: &[&str]) {
        let Some(first) = lines.first() else {
            // Not there: how far the next level is, nobody tells.
            self.xp = None;
            return;
        };
        if self.told.is_some_and(|at| now.saturating_sub(at) < BEHIND) {
            return;
        }
        let Some((level, name)) = leveled(first) else {
            if plain(first).to_lowercase().contains("no pet") {
                self.put(None);
            }
            return;
        };
        self.put(Some(Out { name, level }));
        let rest = lines.get(1).map(|line| plain(line)).unwrap_or_default();
        self.xp = if rest.contains("MAX LEVEL") {
            Some("§aMAX LEVEL".into())
        } else {
            rest.split_once('(').and_then(|r| r.1.split_once(')')).map(|r| format!("§7XP : §b{}", r.0.trim().replace('.', ",")))
        };
    }
    /// The one of the menu that `name` is: of the same rarity and of the nearest level.
    fn known(&self, name: &str, level: u32) -> Option<&Kept> {
        let same = self.all.iter().filter(|k| plain(&k.name) == plain(name));
        same.min_by_key(|k| (k.name != name, k.level.abs_diff(level)))
    }
    /// What the block says under the pet, and the item to show, as text.
    pub fn card(&self, data: &Data, wants: Wants) -> Option<(Vec<String>, String)> {
        let out = self.out.as_ref()?;
        let kept = self.known(&out.name, out.level);
        let mut lines = Vec::new();
        let level = if wants.level && out.level > 0 { format!("§7[Lvl {}] ", out.level) } else { String::new() };
        let first = level + if wants.name { &out.name } else { "" };
        if !first.is_empty() {
            lines.push(first.trim_end().to_owned());
        }
        if wants.xp {
            let most = kept.filter(|k| k.max && k.level == out.level).map(|_| "§aMAX LEVEL".to_owned());
            lines.extend(self.xp.clone().or(most));
        }
        if wants.item {
            lines.extend(kept.map(|k| k.held.clone()).filter(|h| !h.is_empty()));
        }
        // One the menu hasn't shown yet looks as they all do.
        let common = || {
            let is = |name: &str| name.split_once("] ").is_some_and(|n| n.1.trim() == out.name);
            data.items.iter().find(|i| i.kind == Kind::Pet && is(i.name)).map(|i| i.snbt.to_owned())
        };
        let snbt = kept.map(|k| k.snbt.clone()).filter(|s| !s.is_empty()).or_else(common);
        Some((lines, snbt.unwrap_or_default()))
    }
}
