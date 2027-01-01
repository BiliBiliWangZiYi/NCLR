//! The Tools tab: item guide, shopping list, crafter, build planner, ability trees and Tetris.
//! After WynnExtras' crafting helper, shopping list, build planner and tree viewer (GPL-3.0).
use crate::compat::ClientCompat as _;
use crate::handy::Shelf;
use crate::craft;
use crate::gear::{self, Gear, HIGHEST, SKILLS, Sums};
use crate::menu::Form;
use crate::paint::{GOLD, GREY, PANEL, WHITE};
use crate::tetris::Tetris;
use crate::tree::{CLASSES, Trees};
use crate::ui::Hits;
use mod_api::client::widgets::Outcome;
use mod_api::{ClientHost, ConfigPath, DrawContext};
use std::collections::HashMap;

const SHOP: &str = "shopping.tsv";
const BUILD: &str = "build.txt";
const TREES: &str = "trees.txt";
const LINE: f32 = 10.0;
const SLOTS: [&str; 23] = [
    "helmet", "chestplate", "leggings", "boots", "ring", "ring", "bracelet", "necklace", "weapon", "weapon_tome", "weapon_tome", "armour_tome",
    "armour_tome", "armour_tome", "armour_tome", "mysticism_tome", "mysticism_tome", "marathon_tome", "marathon_tome", "expertise_tome",
    "expertise_tome", "guild_tome", "lootrun_tome",
];
/// The slots before the tomes.
const GEAR: usize = 9;
const RED: u32 = 0xFFFF_7070;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Items,
    Shopping,
    Crafter,
    Build,
    Abilities,
    Tetris,
}
const PAGES: [(Page, &str); 6] = [
    (Page::Items, "Items"),
    (Page::Shopping, "Shopping"),
    (Page::Crafter, "Crafter"),
    (Page::Build, "Build"),
    (Page::Abilities, "Abilities"),
    (Page::Tetris, "Tetris"),
];

#[derive(Clone, Debug, PartialEq)]
enum Do {
    Open(Page),
    Pick(usize),
    NextKind,
    /// Change how many of an item are wanted.
    Want(String, i32),
    Forget(String),
    Copy(String),
    Craft(String),
    Wear(String),
    CraftKind(i32),
    CraftLevel(i32),
    Stars,
    Buy,
    Clear,
    /// Put a suggested name into the box being typed in.
    Fill(usize, String),
    Level(i32),
    Put(usize, i32),
    Tomes,
    Class(usize),
    Node(String),
    Reset,
    Player,
    Character(usize),
    Play,
}

/// What the player wants to buy, with how many.
#[derive(Default)]
pub struct Shop(pub Vec<(String, u32)>);

impl Shop {
    pub fn load(text: &str) -> Self {
        let row = |line: &str| {
            let (count, name) = line.split_once('\t')?;
            Some((name.to_owned(), count.parse().ok().filter(|n| *n > 0)?))
        };
        Self(text.lines().filter_map(row).collect())
    }
    pub fn save(&self) -> String {
        self.0.iter().map(|(name, count)| format!("{count}\t{name}")).collect::<Vec<_>>().join("\n")
    }
    pub fn add(&mut self, name: &str, more: i32) {
        match self.0.iter_mut().find(|(old, _)| old == name) {
            Some((_, count)) => *count = count.saturating_add_signed(more).max(1),
            None if more > 0 => self.0.push((name.to_owned(), more as u32)),
            None => {}
        }
    }
    /// `12 Name` or `Name`, as typed after `/wynntils want`.
    pub fn order(&mut self, typed: &str) -> Option<String> {
        let (count, name) = typed.split_once(' ').and_then(|(n, rest)| Some((n.parse::<i32>().ok()?, rest))).unwrap_or((1, typed));
        let name = known(name)?;
        self.add(name, count.clamp(1, 100_000));
        Some(format!("On the shopping list: {name}"))
    }
}

/// An item's or ingredient's own spelling of a typed name.
fn known(typed: &str) -> Option<&'static str> {
    let wanted = crate::items::clean(typed).to_lowercase();
    let names = || gear::all().iter().map(|g| g.name).chain(craft::ingredients().iter().map(|i| i.name));
    let find = |fits: &dyn Fn(&str) -> bool| names().find(|name| fits(&name.to_lowercase()));
    if wanted.is_empty() {
        return None;
    }
    find(&|name| name == wanted).or_else(|| find(&|name| name.starts_with(&wanted)))
}

fn named(name: &str) -> Option<Item> {
    let gear = gear::all().iter().find(|gear| gear.name == name).map(Item::Gear);
    gear.or_else(|| craft::ingredients().iter().find(|entry| entry.name == name).map(Item::Ingredient))
}

#[derive(Clone, Copy, PartialEq)]
enum Item {
    Gear(&'static Gear),
    Ingredient(&'static craft::Entry),
}

impl PartialEq for Gear {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}
impl PartialEq for craft::Entry {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Item {
    fn name(self) -> &'static str {
        match self {
            Item::Gear(gear) => gear.name,
            Item::Ingredient(entry) => entry.name,
        }
    }
    fn draw(self, host: &dyn ClientHost, draw: &mut dyn DrawContext, at: [f32; 2], size: f32) {
        let (kind, tier) = match self {
            Item::Gear(gear) => (gear.kind, gear.tier),
            Item::Ingredient(_) => ("ingredient", ""),
        };
        if let Some(stack) = crate::sprites::stack(host, self.name(), kind, tier) {
            let _ = draw.item_stack(&stack, at, size);
        }
    }
    fn level(self) -> i32 {
        match self {
            Item::Gear(gear) => gear.level,
            Item::Ingredient(entry) => entry.level,
        }
    }
    fn colour(self) -> u32 {
        match self {
            Item::Ingredient(_) => 0xFFB0_E890,
            Item::Gear(gear) => match gear.tier {
                "mythic" => 0xFFC0_60F0,
                "fabled" => 0xFFFF_6060,
                "legendary" => 0xFF60_F0F0,
                "rare" => 0xFFFF_80FF,
                "unique" => 0xFFFF_FF70,
                "set" => 0xFF60_FF60,
                _ => WHITE,
            },
        }
    }
    fn lines(self) -> Vec<String> {
        match self {
            Item::Gear(gear) => gear.lines(),
            Item::Ingredient(entry) => craft::describe(entry.name),
        }
    }
}

const KINDS: [&str; 17] = [
    "Everything", "helmet", "chestplate", "leggings", "boots", "ring", "bracelet", "necklace", "spear", "wand", "bow", "dagger", "relik", "weapon", "gear", "tome",
    "ingredient",
];

/// Items that fit each word of a search: a part of the name, tier, skill or a stat, or a level as
/// `90`, `90+`, `>90`, `<100` or `90-100`. A stat that is named sorts the list; from a lowest
/// level on it goes up.
fn found(typed: &str, kind: &str) -> Vec<Item> {
    enum Word {
        Level(i32, i32),
        Text(String),
    }
    let mut typed = typed.to_lowercase();
    for sign in [">=", "<=", ">", "<"] {
        typed = typed.replace(&format!("{sign} "), sign);
    }
    let parts: Vec<&str> = typed.split_whitespace().collect();
    let numbered = |word: &&str| word.starts_with(|c: char| c.is_ascii_digit() || c == '<' || c == '>');
    // `lvl 90` says the same as `90`.
    let named = |i: usize| matches!(parts[i], "lvl" | "lv" | "lv." | "level") && parts.get(i + 1).is_some_and(numbered);
    let words: Vec<Word> = (0..parts.len())
        .filter(|i| !named(*i))
        .map(|i| parts[i])
        .map(|word| {
            let level = |text: &str| text.parse::<i32>().ok();
            if let Some(least) = word.strip_prefix(">=").or_else(|| word.strip_suffix('+')).and_then(level) {
                Word::Level(least, i32::MAX)
            } else if let Some(most) = word.strip_prefix("<=").and_then(level) {
                Word::Level(0, most)
            } else if let Some(exact) = level(word) {
                Word::Level(exact, exact)
            } else if let Some(least) = word.strip_prefix('>').and_then(level) {
                Word::Level(least + 1, i32::MAX)
            } else if let Some(most) = word.strip_prefix('<').and_then(level) {
                Word::Level(0, most - 1)
            } else if let Some((least, most)) = word.split_once('-').and_then(|(a, b)| Some((level(a)?, level(b)?))) {
                Word::Level(least, most)
            } else {
                Word::Text(word.to_owned())
            }
        })
        .collect();
    let mut out: Vec<(i32, Item)> = Vec::new();
    let text: Vec<&str> = words.iter().filter_map(|w| if let Word::Text(text) = w { Some(text.as_str()) } else { None }).collect();
    let in_level = |level: i32| words.iter().all(|w| if let Word::Level(least, most) = w { (*least..=*most).contains(&level) } else { true });
    let whole = text.join(" ");
    if kind != "ingredient" {
        for gear in gear::all() {
            let right = match kind {
                "Everything" | "gear" => true,
                "weapon" => gear.is_weapon(),
                "tome" => gear.is_tome(),
                kind => gear.kind == kind,
            };
            if !right || !in_level(gear.level) {
                continue;
            }
            let name = gear.name.to_lowercase();
            if name.contains(&whole) {
                out.push((i32::from(name.starts_with(&whole)) * 1_000_000, Item::Gear(gear)));
                continue;
            }
            let stat = gear.stats().filter(|(stat, _)| stat.to_lowercase().contains(&whole)).map(|(_, [_, best])| best).max();
            if let Some(best) = stat {
                out.push((best, Item::Gear(gear)));
                continue;
            }
            let words = || gear.stats().map(|(stat, _)| stat).chain([gear.tier, gear.kind, gear.majors()]);
            if text.iter().all(|w| name.contains(w) || words().any(|other| other.to_lowercase().contains(w))) {
                out.push((0, Item::Gear(gear)));
            }
        }
    }
    if ["Everything", "ingredient"].contains(&kind) {
        for entry in craft::ingredients().iter().filter(|e| in_level(e.level)) {
            let name = entry.name.to_lowercase();
            if text.iter().all(|w| name.contains(w) || entry.words.contains(w) || entry.skills.contains(w)) {
                out.push((i32::from(name.starts_with(&whole)) * 1_000_000, Item::Ingredient(entry)));
            }
        }
    }
    let climbs = words.iter().any(|w| matches!(w, Word::Level(least, _) if *least > 0));
    out.sort_by_key(|(rank, item)| (std::cmp::Reverse(*rank), if climbs { item.level() } else { -item.level() }, item.name()));
    out.into_iter().map(|(_, item)| item).collect()
}

/// How many of a name the player has: carried, and in the bank pages seen so far.
pub trait Stock {
    fn carried(&self, name: &str) -> u32;
    fn banked(&self, name: &str) -> u32;
}

pub struct Tools {
    page: Page,
    hits: Hits<Do>,
    loaded: bool,
    pub shop: Shop,
    pub trees: Trees,
    pub tetris: Tetris,
    guide: Form,
    kind: usize,
    /// What the last search was and gave.
    asked: Option<(String, usize)>,
    results: Vec<Item>,
    picked: Option<Item>,
    crafter: Form,
    craft_kind: usize,
    craft_level: usize,
    stars: usize,
    build: Form,
    /// The build page shows the tome slots.
    tomes: bool,
    level: i32,
    put: [i32; 5],
    summed: Option<(String, Sums)>,
    player: Form,
    scrolls: [f32; 6],
    /// The picked item's text: where it starts, and how far it is and can be scrolled.
    detail: [f32; 3],
    most: f32,
}

impl Default for Tools {
    fn default() -> Self {
        let hints = ["Helmet", "Chestplate", "Leggings", "Boots", "Ring", "Ring", "Bracelet", "Necklace", "Weapon", "Weapon tome", "Weapon tome", "Armour tome", "Armour tome", "Armour tome", "Armour tome", "Mysticism tome", "Mysticism tome", "Marathon tome", "Marathon tome", "Expertise tome", "Expertise tome", "Guild tome", "Lootrun tome"];
        Self {
            page: Page::Items,
            hits: Hits::default(),
            loaded: false,
            shop: Shop::default(),
            trees: Trees::default(),
            tetris: Tetris::default(),
            guide: Form::new(&[(60, "Name, stat, tier, >90")]),
            kind: 0,
            asked: None,
            results: Vec::new(),
            picked: None,
            crafter: Form::new(&[(40, "Ingredient"); 6]),
            craft_kind: 0,
            craft_level: usize::MAX,
            stars: 2,
            build: Form::new(&hints.map(|hint| (40, hint))),
            tomes: false,
            level: HIGHEST,
            put: [0; 5],
            summed: None,
            player: Form::new(&[(16, "Player")]),
            scrolls: [0.0; 6],
            detail: [0.0; 3],
            most: 0.0,
        }
    }
}

fn save(host: &dyn ClientHost, file: &str, text: &str) {
    if let Ok(path) = ConfigPath::new(file) {
        let _ = host.data_files().write(&path, text.as_bytes());
    }
}

/// Lines in a dark box, scrolled. Gives how far they can scroll.
fn lines(draw: &mut dyn DrawContext, view: [f32; 4], list: &[(String, u32)], scroll: f32) -> f32 {
    let [x, y, _, height] = view;
    draw.fill(view, 0xC010_1218);
    let most = (list.len() as f32 * LINE + 8.0 - height).max(0.0);
    if draw.push_clip(view).is_ok() {
        for (i, (line, colour)) in list.iter().enumerate() {
            let top = y + 4.0 + i as f32 * LINE - scroll.min(most);
            if top > y - LINE && top < y + height {
                draw.text(line, [x + 4.0, top], *colour, true);
            }
        }
        let _ = draw.pop_clip();
    }
    most
}

impl Tools {
    pub fn load(&mut self, host: &dyn ClientHost) {
        if std::mem::replace(&mut self.loaded, true) {
            return;
        }
        let read = |file: &str| {
            let bytes = host.data_files().read(&ConfigPath::new(file).ok()?).ok()?;
            Some(String::from_utf8_lossy(&bytes).into_owned())
        };
        self.shop = Shop::load(&read(SHOP).unwrap_or_default());
        self.trees.load(&read(TREES).unwrap_or_default());
        self.read_build(&read(BUILD).unwrap_or_default());
    }

    fn read_build(&mut self, text: &str) {
        let rows = text.lines();
        let mut numbers: Vec<i32> = Vec::new();
        for (row, line) in rows.enumerate() {
            // The numbers stand between gear and tomes, as builds had no tomes at first.
            match row {
                0..GEAR => self.build.set(row, line),
                GEAR => numbers = line.split(' ').filter_map(|n| n.parse().ok()).collect(),
                _ if row <= SLOTS.len() => self.build.set(row - 1, line),
                _ => {}
            }
        }
        if let [level, put @ ..] = &numbers[..] {
            self.level = (*level).clamp(1, HIGHEST);
            for (slot, n) in self.put.iter_mut().zip(put) {
                *slot = (*n).clamp(0, 100);
            }
        }
    }

    fn build_text(&self) -> String {
        let mut names: Vec<String> = (0..SLOTS.len()).map(|i| self.build.value(i).trim().to_owned()).collect();
        let numbers = [self.level].into_iter().chain(self.put).map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
        names.insert(GEAR, numbers);
        names.join("\n")
    }

    /// Answers `/wynntils build ...`.
    pub fn build_order(&mut self, host: &dyn ClientHost, order: &str) -> String {
        const BUILDS: &str = "builds.tsv";
        self.load(host);
        let bytes = ConfigPath::new(BUILDS).ok().and_then(|path| host.data_files().read(&path).ok()).unwrap_or_default();
        let mut shelf = Shelf::load(&String::from_utf8_lossy(&bytes));
        let (verb, name) = order.trim().split_once(' ').unwrap_or((order.trim(), ""));
        let name = name.trim();
        match verb {
            "save" if !name.is_empty() => {
                if !shelf.put(name, self.build_text().replace('\t', " ").replace('\n', "\t")) {
                    return "No more builds fit: delete one first".to_owned();
                }
                save(host, BUILDS, &shelf.save());
                format!("The planner's build is saved as \"{name}\"")
            }
            "load" | "delete" if shelf.get(name).is_none() => format!("No build is called \"{name}\". Saved: {}", shelf.names()),
            "load" => {
                let text = shelf.get(name).unwrap_or_default().replace('\t', "\n");
                self.read_build(&text);
                save(host, BUILD, &self.build_text());
                format!("\"{name}\" is in the planner now (Tools tab)")
            }
            "delete" => {
                shelf.take(name);
                save(host, BUILDS, &shelf.save());
                format!("\"{name}\" is deleted")
            }
            _ => format!("/wynntils build save <name>, load <name>, delete <name>. Saved: {}", shelf.names()),
        }
    }

    pub fn shop_changed(&self, host: &dyn ClientHost) {
        save(host, SHOP, &self.shop.save());
    }

    fn index(&self) -> usize {
        PAGES.iter().position(|(page, _)| *page == self.page).unwrap_or(0)
    }

    /// The best item for a build slot under a typed name: the exact name at the highest level the
    /// build may wear, else none.
    fn worn(&self, slot: usize) -> Option<&'static Gear> {
        let name = self.build.value(slot).trim().to_lowercase();
        let same = || gear::all().iter().filter(|g| fits_slot(g, slot) && g.name.to_lowercase() == name);
        if name.is_empty() {
            return None;
        }
        same().filter(|g| g.level <= self.level).max_by_key(|g| g.level).or_else(|| same().min_by_key(|g| g.level))
    }

    pub fn form(&mut self) -> Option<&mut Form> {
        match self.page {
            Page::Items => Some(&mut self.guide),
            Page::Crafter => Some(&mut self.crafter),
            Page::Build => Some(&mut self.build),
            Page::Abilities => Some(&mut self.player),
            Page::Shopping | Page::Tetris => None,
        }
    }

    pub fn scrolled(&mut self, at: [f32; 2], steps: f64) {
        let [left, now, most] = self.detail;
        if self.page == Page::Items && self.picked.is_some() && at[0] >= left {
            self.detail[1] = (now - steps as f32 * 20.0).clamp(0.0, most);
            return;
        }
        let index = self.index();
        self.scrolls[index] = (self.scrolls[index] - steps as f32 * 20.0).clamp(0.0, self.most);
    }

    /// Whether the open page took the key.
    pub fn key(&mut self, host: &dyn ClientHost, key: &str, modifiers: u32) -> bool {
        if self.page == Page::Tetris {
            return self.tetris.key(key, host.millis());
        }
        let page = self.page;
        let Some(form) = self.form().filter(|f| f.widgets.focused().is_some()) else { return false };
        let outcome = form.widgets.key_pressed(host, key, modifiers);
        if let Outcome::Submitted(_) = outcome
            && page == Page::Abilities
        {
            self.act(host, Do::Player);
        }
        self.edited(host);
        key != "key.keyboard.escape"
    }

    pub fn typed(&mut self, host: &dyn ClientHost, c: char) -> bool {
        let used = self.form().is_some_and(|f| f.widgets.char_typed(host, c).handled());
        if self.page == Page::Items {
            self.scrolls[0] = 0.0;
        }
        self.edited(host);
        used
    }

    fn edited(&mut self, host: &dyn ClientHost) {
        if self.page == Page::Build {
            save(host, BUILD, &self.build_text());
        }
    }

    pub fn pressed(&mut self, host: &dyn ClientHost, at: [f32; 2], button: i32, modifiers: u32) {
        // Suggestions lie over the boxes, so they are asked first.
        if button == 0
            && let Some(action) = self.hits.at(at)
        {
            self.act(host, action);
            return;
        }
        if let Some(form) = self.form() {
            let _ = form.widgets.mouse_pressed(host, at, button, modifiers);
        }
    }

    fn act(&mut self, host: &dyn ClientHost, action: Do) {
        match action {
            Do::Open(page) => self.page = page,
            Do::Pick(index) => {
                self.picked = self.results.get(index).copied();
                self.detail[1] = 0.0;
            }
            Do::NextKind => {
                self.kind = (self.kind + 1) % KINDS.len();
                self.scrolls[0] = 0.0;
            }
            Do::Want(name, more) => {
                self.shop.add(&name, more);
                self.shop_changed(host);
            }
            Do::Forget(name) => {
                self.shop.0.retain(|(old, _)| *old != name);
                self.shop_changed(host);
            }
            Do::Copy(name) => {
                host.set_clipboard_text(&name);
            }
            Do::Craft(name) => {
                let free = (0..6).find(|i| self.crafter.value(*i).is_empty()).unwrap_or(5);
                self.crafter.set(free, &name);
                self.page = Page::Crafter;
            }
            Do::Wear(name) => {
                let gear = gear::all().iter().find(|g| g.name == name);
                let fits: Vec<usize> = (0..SLOTS.len()).filter(|i| gear.is_some_and(|g| fits_slot(g, *i))).collect();
                if let Some(slot) = fits.iter().find(|i| self.build.value(**i).is_empty()).or(fits.first()) {
                    self.build.set(*slot, &name);
                    self.tomes = *slot >= GEAR;
                    self.page = Page::Build;
                }
            }
            Do::CraftKind(by) => {
                self.craft_kind = (self.craft_kind as i32 + by).rem_euclid(craft::KINDS.len() as i32) as usize;
                self.craft_level = usize::MAX;
            }
            Do::CraftLevel(by) => self.craft_level = self.craft_level.saturating_add_signed(by as isize),
            Do::Stars => self.stars = (self.stars + 1) % 3,
            Do::Buy => {
                for i in 0..6 {
                    if let Some(name) = known(self.crafter.value(i)) {
                        self.shop.add(name, 1);
                    }
                }
                self.shop_changed(host);
                self.page = Page::Shopping;
            }
            Do::Tomes => self.tomes = !self.tomes,
            Do::Clear => match self.page {
                Page::Crafter => (0..6).for_each(|i| self.crafter.set(i, "")),
                Page::Shopping => {
                    self.shop.0.clear();
                    self.shop_changed(host);
                }
                _ => {
                    (0..SLOTS.len()).for_each(|i| self.build.set(i, ""));
                    self.put = [0; 5];
                }
            },
            Do::Fill(index, name) => {
                if let Some(form) = self.form() {
                    form.set(index, &name);
                    form.widgets.set_focus(host, None);
                }
            }
            Do::Level(by) => self.level = (self.level + by).clamp(1, HIGHEST),
            Do::Put(skill, by) => {
                let least = self.summed.as_ref().map_or(0, |(_, sums)| sums.least[skill]);
                self.put[skill] = (self.put[skill].max(least) + by).clamp(0, 100);
            }
            Do::Class(class) => {
                self.trees.class = class;
                self.trees.line.clear();
                self.trees.wish(true);
            }
            Do::Node(id) => self.trees.toggle(&id),
            Do::Reset => self.trees.clear(),
            Do::Player => {
                let name = self.player.value(0).trim().to_owned();
                if !name.is_empty() {
                    self.trees.of_player(&name);
                }
            }
            Do::Character(index) => self.trees.show_character(index),
            Do::Play => self.tetris.start(host.millis()),
        }
        if self.page == Page::Build {
            save(host, BUILD, &self.build_text());
        }
        if self.page == Page::Abilities {
            save(host, TREES, &self.trees.save());
        }
    }

    pub fn draw(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, body: [f32; 4], mouse: [f32; 2], stock: &dyn Stock) {
        self.load(host);
        self.hits.clear();
        let [x, y, width, height] = body;
        let each = (width / PAGES.len() as f32).min(80.0);
        for (i, (page, label)) in PAGES.into_iter().enumerate() {
            self.hits.button(draw, [x + i as f32 * each, y, each - 2.0, 16.0], label, Do::Open(page), mouse, page != self.page);
        }
        let body = [x, y + 20.0, width, height - 20.0];
        let index = self.index();
        let scroll = self.scrolls[index];
        self.most = match self.page {
            Page::Items => self.draw_items(host, draw, body, mouse, scroll),
            Page::Shopping => self.draw_shop(host, draw, body, mouse, scroll, stock),
            Page::Crafter => self.draw_crafter(host, draw, body, mouse, scroll),
            Page::Build => self.draw_build(host, draw, body, mouse, scroll),
            Page::Abilities => self.draw_trees(host, draw, body, mouse, scroll),
            Page::Tetris => {
                self.tetris.tick(host.millis());
                self.tetris.draw(draw, body);
                self.hits.button(draw, [x + 4.0, y + 80.0, 60.0, 16.0], "New game", Do::Play, mouse, true);
                0.0
            }
        };
        self.scrolls[index] = scroll.min(self.most);
    }

    fn draw_items(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, [x, y, width, height]: [f32; 4], mouse: [f32; 2], scroll: f32) -> f32 {
        /// Room for an item's picture.
        const TALL: f32 = 18.0;
        self.guide.place(0, [x, y, 170.0, 16.0]);
        self.guide.draw(draw, host, mouse);
        self.hits.button(draw, [x + 174.0, y, 80.0, 16.0], KINDS[self.kind], Do::NextKind, mouse, true);
        let asked = (self.guide.value(0).trim().to_owned(), self.kind);
        if self.asked.as_ref() != Some(&asked) {
            self.results = found(&asked.0, KINDS[asked.1]);
            self.asked = Some(asked);
        }
        draw.text(&format!("{} found", self.results.len()), [x + 260.0, y + 4.0], GREY, true);
        let wide = if self.picked.is_some() { (width * 0.5).floor() } else { width };
        let view = [x, y + 20.0, wide - 4.0, height - 20.0];
        let most = (self.results.len() as f32 * TALL - view[3]).max(0.0);
        let scroll = scroll.min(most);
        let first = (scroll / TALL) as usize;
        if draw.push_clip(view).is_ok() {
            for (i, item) in self.results.iter().enumerate().skip(first).take((view[3] / TALL) as usize + 2) {
                let top = view[1] + i as f32 * TALL - scroll;
                let rect = [x, top, view[2], TALL - 1.0];
                draw.fill(rect, if self.picked == Some(*item) { 0xC040_5060 } else { PANEL });
                item.draw(host, draw, [x + 1.0, top + 0.5], 16.0);
                draw.text(item.name(), [x + 21.0, top + 5.0], item.colour(), true);
                let level = format!("Lv. {}", item.level());
                draw.text(&level, [x + view[2] - 4.0 - draw.text_width(&level), top + 5.0], GREY, true);
                self.hits.within(view, rect, Do::Pick(i));
            }
            let _ = draw.pop_clip();
        }
        if let Some(item) = self.picked {
            let left = x + wide;
            let name = item.name().to_owned();
            let mut list = vec![(name.clone(), item.colour())];
            list.extend(item.lines().into_iter().map(|line| (line, WHITE)));
            let most = lines(draw, [left, y + 20.0, width - wide, height - 40.0], &list, self.detail[1]);
            item.draw(host, draw, [x + width - 36.0, y + 22.0], 32.0);
            self.detail = [left, self.detail[1].min(most), most];
            let use_it = match item {
                Item::Gear(_) => ("Wear in build", Do::Wear(name.clone())),
                Item::Ingredient(_) => ("Craft with it", Do::Craft(name.clone())),
            };
            let third = (width - wide) / 3.0;
            let acts = [("Shopping", Do::Want(name.clone(), 1)), use_it, ("Copy name", Do::Copy(name))];
            for (i, (label, action)) in acts.into_iter().enumerate() {
                self.hits.button(draw, [left + i as f32 * third, y + height - 17.0, third - 2.0, 16.0], label, action, mouse, true);
            }
        }
        most
    }

    fn draw_shop(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, [x, y, width, height]: [f32; 4], mouse: [f32; 2], scroll: f32, stock: &dyn Stock) -> f32 {
        const TALL: f32 = 18.0;
        let help = "Add from Items, or: /wynntils want 12 Name. Framed green in menus";
        draw.text(help, [x + 2.0, y + 4.0], GREY, true);
        self.hits.button(draw, [x + width - 60.0, y, 60.0, 16.0], "Clear", Do::Clear, mouse, !self.shop.0.is_empty());
        let view = [x, y + 20.0, width, height - 20.0];
        let most = (self.shop.0.len() as f32 * TALL - view[3]).max(0.0);
        if draw.push_clip(view).is_err() {
            return most;
        }
        for (i, (name, count)) in self.shop.0.iter().enumerate() {
            let top = view[1] + i as f32 * TALL - scroll.min(most);
            if top + TALL < view[1] || top + TALL > view[1] + view[3] + TALL {
                continue;
            }
            draw.fill([x, top, width, TALL - 1.0], PANEL);
            let (carried, banked) = (stock.carried(name), stock.banked(name));
            let enough = carried + banked >= *count;
            if let Some(item) = named(name) {
                item.draw(host, draw, [x + 1.0, top + 0.5], 16.0);
            }
            draw.text(name, [x + 21.0, top + 5.0], if enough { 0xFF80_FF80 } else { WHITE }, true);
            let state = format!("{} of {count}  ({carried} on you, {banked} in the bank)", carried + banked);
            let right = x + width - 158.0;
            draw.text(&state, [right - 6.0 - draw.text_width(&state), top + 5.0], GREY, true);
            let acts = [
                (0.0, 18.0, "-", Do::Want(name.clone(), -1)),
                (20.0, 18.0, "+", Do::Want(name.clone(), 1)),
                (40.0, 26.0, "+10", Do::Want(name.clone(), 10)),
                (68.0, 40.0, "Copy", Do::Copy(name.clone())),
                (110.0, 46.0, "Remove", Do::Forget(name.clone())),
            ];
            for (at, wide, label, action) in acts {
                self.hits.button(draw, [right + at, top, wide, TALL - 2.0], label, action, mouse, top >= view[1] - 2.0);
            }
        }
        let _ = draw.pop_clip();
        most
    }

    /// Names that go on from what is typed in the focused box, to click.
    fn suggest(&mut self, draw: &mut dyn DrawContext, boxes: usize, names: impl Fn(usize) -> Vec<&'static str>) {
        const MOST: usize = 8;
        let Some(form) = self.form() else { return };
        let focused = form.widgets.focused();
        let Some(index) = (0..boxes).find(|i| form.is(*i, focused)) else { return };
        let typed = form.value(index).trim().to_lowercase();
        let [x, y, w, h] = form.rect(index);
        if typed.is_empty() {
            return;
        }
        let mut fitting: Vec<&str> = names(index).into_iter().filter(|name| name.to_lowercase().contains(&typed)).collect();
        fitting.sort_by_key(|name| (!name.to_lowercase().starts_with(&typed), name.len()));
        fitting.dedup();
        if fitting.first().is_none_or(|name| name.to_lowercase() == typed) {
            return;
        }
        let list = &fitting[..fitting.len().min(MOST)];
        let [_, height] = draw.size();
        let tall = list.len() as f32 * LINE + 4.0;
        let top = if y + h + tall > height { y - tall } else { y + h };
        draw.fill([x, top, w, tall], 0xFF20_2630);
        for (i, name) in list.iter().enumerate() {
            let rect = [x, top + 2.0 + i as f32 * LINE, w, LINE];
            draw.text(name, [x + 4.0, rect[1] + 1.0], WHITE, true);
            self.hits.area(rect, Do::Fill(index, (*name).to_owned()));
        }
    }

    fn draw_crafter(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, [x, y, width, height]: [f32; 4], mouse: [f32; 2], scroll: f32) -> f32 {
        let kind = craft::KINDS[self.craft_kind];
        let levels = craft::levels(kind);
        self.craft_level = self.craft_level.min(levels.len().saturating_sub(1));
        let level = levels.get(self.craft_level).copied().unwrap_or([0, 0]);
        let half = (width * 0.5).floor();
        self.hits.button(draw, [x, y, 18.0, 16.0], "<", Do::CraftKind(-1), mouse, true);
        self.hits.button(draw, [x + 100.0, y, 18.0, 16.0], ">", Do::CraftKind(1), mouse, true);
        draw.text(kind, [x + 59.0 - draw.text_width(kind) / 2.0, y + 4.0], GOLD, true);
        self.hits.button(draw, [x + 124.0, y, 18.0, 16.0], "-", Do::CraftLevel(-1), mouse, self.craft_level > 0);
        self.hits.button(draw, [x + 206.0, y, 18.0, 16.0], "+", Do::CraftLevel(1), mouse, self.craft_level + 1 < levels.len());
        let shown = format!("Lv. {}-{}", level[0], level[1]);
        draw.text(&shown, [x + 174.0 - draw.text_width(&shown) / 2.0, y + 4.0], WHITE, true);
        let box_wide = (half - 8.0) / 2.0;
        draw.text("Ingredients, as they lie on the table", [x + 2.0, y + 24.0], GREY, true);
        for i in 0..6 {
            self.crafter.place(i, [x + (i % 2) as f32 * (box_wide + 2.0), y + 36.0 + (i / 2) as f32 * 20.0, box_wide, 16.0]);
        }
        self.crafter.draw(draw, host, mouse);
        let below = y + 100.0;
        let stars = format!("Materials: {} star{}", self.stars + 1, if self.stars > 0 { "s" } else { "" });
        self.hits.button(draw, [x, below, 110.0, 16.0], &stars, Do::Stars, mouse, true);
        self.hits.button(draw, [x + 112.0, below, 50.0, 16.0], "Clear", Do::Clear, mouse, true);
        self.hits.button(draw, [x, below + 18.0, 162.0, 16.0], "To the shopping list", Do::Buy, mouse, (0..6).any(|i| !self.crafter.value(i).is_empty()));

        let names: [String; 6] = std::array::from_fn(|i| self.crafter.value(i).trim().to_owned());
        let named: [&str; 6] = std::array::from_fn(|i| {
            let same = craft::ingredients().iter().find(|e| e.name.eq_ignore_ascii_case(&names[i]));
            same.map_or(names[i].as_str(), |entry| entry.name)
        });
        let mut list = vec![("This would make".to_owned(), GOLD)];
        match craft::plan(kind, level, craft::TIERS[self.stars], &named) {
            Ok(made) => list.extend(made.into_iter().map(|line| (line, WHITE))),
            Err(why) => list.push((why, RED)),
        }
        let most = lines(draw, [x + half, y, width - half, height], &list, scroll);
        self.suggest(draw, 6, |_| craft::ingredients().iter().map(|entry| entry.name).collect());
        most
    }

    fn draw_build(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, [x, y, width, height]: [f32; 4], mouse: [f32; 2], scroll: f32) -> f32 {
        let left = 150.0_f32.min(width * 0.4);
        const AWAY: f32 = -1000.0;
        let (rows, pitch) = if self.tomes { (SLOTS.len() - GEAR, 13.0) } else { (GEAR, 14.0) };
        for i in 0..SLOTS.len() {
            let row = if self.tomes { i.checked_sub(GEAR) } else { Some(i).filter(|i| *i < GEAR) };
            self.build.place(i, row.map_or([AWAY, AWAY, left, 13.0], |row| [x, y + row as f32 * pitch, left, pitch - 1.0]));
        }
        self.build.draw(draw, host, mouse);
        let worn: Vec<Option<&Gear>> = (0..SLOTS.len()).map(|i| self.worn(i)).collect();
        let text = self.build_text();
        if self.summed.as_ref().is_none_or(|(old, _)| *old != text) {
            let worn: Vec<&Gear> = worn.iter().flatten().copied().collect();
            self.summed = Some((text, gear::sums(&worn, self.level, self.put)));
        }
        let mut top = y + rows as f32 * pitch + 1.0;
        self.hits.button(draw, [x + left - 78.0, top, 38.0, 14.0], if self.tomes { "Gear" } else { "Tomes" }, Do::Tomes, mouse, true);
        self.hits.button(draw, [x, top, 14.0, 14.0], "-", Do::Level(-1), mouse, self.level > 1);
        self.hits.button(draw, [x + 56.0, top, 14.0, 14.0], "+", Do::Level(1), mouse, self.level < HIGHEST);
        let shown = format!("Lv. {}", self.level);
        draw.text(&shown, [x + 35.0 - draw.text_width(&shown) / 2.0, top + 3.0], WHITE, true);
        self.hits.button(draw, [x + left - 38.0, top, 38.0, 14.0], "Clear", Do::Clear, mouse, true);
        top += 16.0;
        let Some((_, sums)) = &self.summed else { return 0.0 };
        for (i, skill) in SKILLS.iter().enumerate().filter(|_| !self.tomes) {
            let line = top + i as f32 * 11.0;
            let put = self.put[i].max(sums.least[i]);
            draw.text(&skill[..3], [x + 2.0, line + 1.0], GREY, true);
            draw.text(&format!("{put} -> {}", sums.skills[i]), [x + 28.0, line + 1.0], WHITE, true);
            self.hits.button(draw, [x + left - 38.0, line, 18.0, 10.0], "-", Do::Put(i, -5), mouse, put > sums.least[i]);
            self.hits.button(draw, [x + left - 18.0, line, 18.0, 10.0], "+", Do::Put(i, 5), mouse, put < 100);
        }
        let wide = width - left - 6.0;
        let half = (wide / 2.0).floor();
        let mut first = vec![(format!("{} of {} skill points", sums.spent, gear::points_at(self.level)), GOLD)];
        first.extend(sums.trouble.iter().map(|line| (line.clone(), RED)));
        let unknown = (0..SLOTS.len()).filter(|i| worn[*i].is_none() && !self.build.value(*i).trim().is_empty());
        first.extend(unknown.map(|i| (format!("Unknown {}: {}", SLOTS[i].replace('_', " "), self.build.value(i)), RED)));
        first.extend(sums.lines.iter().map(|line| (line.clone(), WHITE)));
        first.push(("Best rolls, no powders".to_owned(), GREY));
        let stats: Vec<(String, u32)> = sums.stats.iter().map(|line| (line.clone(), WHITE)).collect();
        lines(draw, [x + left + 6.0, y, half - 2.0, height], &first, 0.0);
        let most = lines(draw, [x + left + 6.0 + half, y, half, height], &stats, scroll);
        self.suggest(draw, SLOTS.len(), |slot| gear::all().iter().filter(|g| fits_slot(g, slot)).map(|g| g.name).collect());
        most
    }

    fn draw_trees(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, [x, y, width, height]: [f32; 4], mouse: [f32; 2], scroll: f32) -> f32 {
        self.trees.wish(false);
        for (i, class) in CLASSES.iter().enumerate() {
            let again = i != self.trees.class || self.trees.tree().is_none();
            self.hits.button(draw, [x + i as f32 * 54.0, y, 52.0, 16.0], class, Do::Class(i), mouse, again);
        }
        self.hits.button(draw, [x + 272.0, y, 40.0, 16.0], "Reset", Do::Reset, mouse, true);
        self.player.place(0, [x + 316.0, y, (width - 316.0 - 42.0).clamp(20.0, 110.0), 16.0]);
        self.player.draw(draw, host, mouse);
        let [px, _, pw, _] = self.player.rect(0);
        self.hits.button(draw, [px + pw + 2.0, y, 38.0, 16.0], "Show", Do::Player, mouse, !self.player.value(0).trim().is_empty());
        let (line, colour) = self.trees.status();
        draw.text(&line, [x + 2.0, y + 20.0], colour, true);
        let characters = self.trees.characters();
        let side = if characters.is_empty() { 0.0 } else { 84.0 };
        for (label, i) in characters {
            let top = y + 32.0 + i as f32 * 15.0;
            if top + 14.0 < y + height {
                self.hits.button(draw, [x, top, side - 4.0, 14.0], &label, Do::Character(i), mouse, true);
            }
        }
        let view = [x + side, y + 32.0, width - side, height - 32.0];
        match self.trees.tree() {
            Some(tree) => tree.draw(draw, view, mouse, scroll, self.trees.picked(), &mut self.hits, |id| Do::Node(id.to_owned())),
            None => 0.0,
        }
    }
}

fn fits_slot(gear: &Gear, slot: usize) -> bool {
    if SLOTS[slot] == "weapon" { gear.is_weapon() } else { gear.kind == SLOTS[slot] }
}

/// Counts of clean names.
pub fn tally(names: impl Iterator<Item = (String, u32)>) -> HashMap<String, u32> {
    names.fold(HashMap::new(), |mut all, (name, count)| {
        *all.entry(name).or_default() += count;
        all
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searches_find_names_levels_and_stats() {
        let warp = found("warp >100", "wand");
        assert_eq!((warp[0].name(), warp[0].level()), ("Warp", 119));
        let fast = found("walk speed", "boots");
        let best = |item: Item| if let Item::Gear(g) = item { g.stats().find(|(n, _)| *n == "Walk Speed %").map_or(0, |(_, r)| r[1]) } else { 0 };
        assert!(fast.len() > 20 && best(fast[0]) >= best(fast[1]) && best(fast[0]) > 20);
        assert!(found("mythic", "ring").iter().all(|i| i.colour() == 0xFFC0_60F0));
        assert!(found("90-95", "Everything").iter().all(|i| (90..=95).contains(&i.level())));
        for typed in [">90", "lvl > 90", ">=91", "91+"] {
            let above = found(typed, "Everything");
            assert_eq!(above[0].level(), 91, "{typed}");
            assert!(above.is_sorted_by_key(|i| i.level()), "{typed}");
        }
        assert!(found("level 90", "Everything").iter().all(|i| i.level() == 90));
        assert!(found("<50", "Everything")[0].level() == 49);
        assert!(found("zzzzqq", "Everything").is_empty());
    }

    #[test]
    fn the_shopping_list_takes_orders() {
        let mut shop = Shop::default();
        assert!(shop.order("12 accursed eff").unwrap().ends_with("Accursed Effigy"));
        shop.order("Accursed Effigy");
        assert_eq!(shop.order("nothing like this"), None);
        assert_eq!(Shop::load(&shop.save()).0, [("Accursed Effigy".to_owned(), 13)]);
        shop.add("Accursed Effigy", -50);
        assert_eq!(shop.0[0].1, 1);
    }

    #[test]
    fn a_build_is_kept() {
        let mut tools = Tools { level: 100, put: [0, 5, 0, 0, 0], ..Tools::default() };
        tools.build.set(8, "warp");
        tools.build.set(21, "Brute's Tome of Allegiance");
        let mut again = Tools::default();
        again.read_build(&tools.build_text());
        assert_eq!(again.worn(21).map(|g| gear::sums(&[g], 105, [0; 5]).skills), Some([4, 0, 0, 0, 0]));
        again.read_build("Abandoned Tunic\n\n\n\n\n\n\n\nwarp\n100 0 5 0 0 0");
        assert_eq!((again.level, again.put, again.worn(8).map(|g| g.level)), (100, [0, 5, 0, 0, 0], Some(99)));
    }
}
