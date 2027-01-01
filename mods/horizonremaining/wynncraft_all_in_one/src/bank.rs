//! Remembers each bank page as it is opened, so all of them can be searched from the menu.
//! After WynnExtras' bank overlay (GPL-3.0).
use crate::live::Live;
use crate::menu::Form;
use crate::paint::{GOLD, GREY};
use crate::tooltip::{Sheet, draw_fitted, draw_row};
use crate::nbt;
use mod_api::{Compound, Tag, ClientHost, ConfigPath, DrawContext, ItemStack};
use std::collections::BTreeMap;

const INDEX: &str = "bank_pages.txt";
const TITLES: &str = "bank_names.txt";
const LONGEST: usize = 24;
const SLOTS: usize = 45;
const COLUMNS: usize = 9;
const CELL: f32 = 18.0;
const NEXT: usize = 52;
const BACK: usize = 51;

/// Which storage, whose it is ("" for the account's) and the page.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key {
    store: u8,
    owner: String,
    page: u32,
}

const NAMES: [&str; 6] = ["Account bank", "Character bank", "Block bank", "Housing bank", "Misc bucket", "Bookshelf"];
/// The storages every character has its own of.
const OWNED: [u8; 1] = [1];

impl Key {
    fn file(&self) -> String {
        format!("bank_{}_{}_{}.dat", self.store, self.owner, self.page)
    }
    fn line(&self) -> String {
        format!("{}\t{}\t{}", self.store, self.owner, self.page)
    }
    fn parse(line: &str) -> Option<Self> {
        let mut parts = line.split('\t');
        let store = parts.next()?.parse().ok().filter(|s| usize::from(*s) < NAMES.len())?;
        let owner = parts.next().filter(|o| o.is_empty() || is_character(o))?.to_owned();
        Some(Self { store, owner, page: parts.next()?.parse().ok()? })
    }
}

/// The compass in the hotbar has the character's id in its lore: eight small letters and digits.
pub fn is_character(text: &str) -> bool {
    text.len() == 8 && text.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// Which storage a menu title is for.
fn store(title: &str) -> Option<u8> {
    let (_, rest) = title.split_once("\u{E00F}\u{CFF68}")?;
    let code = u32::from(rest.chars().next()?).checked_sub(0xF000)?;
    u8::try_from(code).ok().filter(|code| usize::from(*code) < NAMES.len())
}

/// The page, told by the buttons that lead to its neighbours.
fn page(next: Option<&str>, back: Option<&str>) -> u32 {
    let number = |name: &str| {
        let (_, rest) = name.split_once("Page ")?;
        rest.chars().take_while(char::is_ascii_digit).collect::<String>().parse::<u32>().ok()
    };
    match (next.and_then(number), back.and_then(number)) {
        (Some(next), _) if next > 1 => next - 1,
        (_, Some(back)) => back + 1,
        _ => 1,
    }
}

struct Item {
    slot: usize,
    stack: ItemStack,
    name: String,
    /// Name and lore in small letters.
    words: String,
}

#[derive(Default)]
pub struct Bank {
    pages: BTreeMap<Key, Vec<Item>>,
    /// What the player calls a page.
    names: BTreeMap<Key, String>,
    last: Option<Key>,
    loaded: bool,
    /// What the open page looked like last time: it is kept once it has stayed the same.
    seen: Option<(Key, Vec<Option<ItemStack>>)>,
    kept: bool,
    pub search: Option<Form>,
    character: String,
}

fn item(host: &dyn ClientHost, slot: usize, stack: ItemStack) -> Item {
    let mut words = stack.display_name_plain(host).unwrap_or_default();
    let name = crate::items::clean(&words);
    for line in stack.lore(host) {
        words.push('\n');
        words.push_str(&line.plain());
    }
    Item { slot, stack, name, words: words.to_lowercase() }
}

impl Bank {
    pub fn load(&mut self, host: &dyn ClientHost) {
        if std::mem::replace(&mut self.loaded, true) {
            return;
        }
        let files = host.data_files();
        let read = |name: &str| files.read(&ConfigPath::new(name).ok()?).ok();
        let index = read(INDEX).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
        let names = read(TITLES).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
        self.names = names.lines().filter_map(|line| line.rsplit_once('\t')).filter_map(|(key, name)| Some((Key::parse(key)?, name.to_owned()))).collect();
        for key in index.lines().filter_map(Key::parse) {
            let Some(Tag::Compound(root)) = read(&key.file()).and_then(|bytes| nbt::read(&bytes)) else {
                continue;
            };
            let items = (0..SLOTS).filter_map(|slot| match root.get(&slot.to_string().as_str().into())? {
                Tag::Compound(stack) => Some(item(host, slot, ItemStack::from_nbt(host, stack)?)),
                _ => None,
            });
            let items = items.collect();
            self.pages.entry(key).or_insert(items);
        }
    }

    /// Looks at an open menu, a few times a second.
    pub fn see(&mut self, host: &dyn ClientHost, title: &str, slots: &[Option<ItemStack>], live: &mut Live) {
        let Some(store) = store(title).filter(|_| slots.len() > NEXT) else {
            self.seen = None;
            return;
        };
        if let Some(id) = character(host) {
            self.character = id;
        }
        let owned = OWNED.contains(&store);
        if owned && self.character.is_empty() {
            return;
        }
        let name = |slot: usize| slots[slot].as_ref().and_then(|s| s.display_name_plain(host));
        let page = page(name(NEXT).as_deref(), name(BACK).as_deref());
        let key = Key { store, owner: if owned { self.character.clone() } else { String::new() }, page };
        self.last = Some(key.clone());
        let now = (key, slots.iter().take(SLOTS).cloned().collect::<Vec<_>>());
        // Slots arrive one by one, so a page counts once it has been the same twice.
        if self.seen.as_ref() != Some(&now) {
            self.seen = Some(now);
            self.kept = false;
            return;
        }
        if std::mem::replace(&mut self.kept, true) {
            return;
        }
        self.load(host);
        let (key, stacks) = now;
        let items: Vec<Item> = stacks.into_iter().enumerate().filter_map(|(slot, stack)| Some(item(host, slot, stack?))).collect();
        if !self.write(host, &key, &items) {
            live.say("This bank page could not be saved".to_owned(), host.millis());
        }
        self.pages.insert(key, items);
    }

    fn write(&self, host: &dyn ClientHost, key: &Key, items: &[Item]) -> bool {
        let mut root = Compound::default();
        for item in items {
            if let Some(stack) = item.stack.to_nbt(host) {
                root.insert(item.slot.to_string().as_str().into(), Tag::Compound(stack));
            }
        }
        let mut bytes = Vec::new();
        nbt::write(&mut bytes, &Tag::Compound(root));
        let put = |name: &str, bytes: &[u8]| ConfigPath::new(name).is_ok_and(|path| host.data_files().write(&path, bytes).is_ok());
        let mut lines: Vec<String> = self.pages.keys().map(Key::line).collect();
        if !self.pages.contains_key(key) {
            lines.push(key.line());
        }
        put(&key.file(), &bytes) && put(INDEX, lines.join("\n").as_bytes())
    }

    /// How many of an item lie on the pages seen so far.
    pub fn count(&self, name: &str) -> u32 {
        self.pages.values().flatten().filter(|item| item.name == name).map(|item| item.stack.count()).sum()
    }

    fn label(&self, key: &Key) -> String {
        let whose = match key.owner.as_str() {
            "" => String::new(),
            owner if owner == self.character => " (this character)".to_owned(),
            owner => format!(" ({owner})"),
        };
        let name = self.names.get(key).map(|name| format!(": {name}")).unwrap_or_default();
        format!("{}{whose}, page {}{name}", NAMES[usize::from(key.store)], key.page)
    }

    /// Names the page that was open last, or takes its name away. Gives what to answer.
    pub fn name(&mut self, host: &dyn ClientHost, typed: &str) -> String {
        self.load(host);
        let Some(key) = self.last.clone() else { return "Open the bank page first".to_owned() };
        let name: String = typed.trim().chars().filter(|c| !c.is_control()).take(LONGEST).collect();
        if name.is_empty() { self.names.remove(&key) } else { self.names.insert(key.clone(), name) };
        let lines: Vec<String> = self.names.iter().map(|(key, name)| format!("{}\t{name}", key.line())).collect();
        let saved = ConfigPath::new(TITLES).is_ok_and(|path| host.data_files().write(&path, lines.join("\n").as_bytes()).is_ok());
        if saved { self.label(&key) } else { "The name could not be saved".to_owned() }
    }

    /// What the open page is called.
    pub fn open_name(&self) -> Option<&str> {
        self.names.get(&self.seen.as_ref()?.0).map(String::as_str)
    }

    /// Every page with something that fits the search. Gives how far it can scroll.
    pub fn draw(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, body: [f32; 4], mouse: [f32; 2], scroll: f32) -> f32 {
        const TITLE: f32 = 12.0;
        const GAP: f32 = 8.0;
        self.load(host);
        let [x, y, width, height] = body;
        let search = self.search.get_or_insert_with(|| Form::new(&[(60, "Search names and stats")]));
        search.place(0, [x, y, 200.0_f32.min(width), 18.0]);
        search.draw(draw, host, mouse);
        let wanted = search.value(0).to_lowercase();
        let wanted: Vec<&str> = wanted.split_whitespace().collect();
        let fits = |item: &Item| wanted.iter().all(|word| item.words.contains(word));
        let shown: Vec<(&Key, &Vec<Item>)> = self.pages.iter().filter(|(_, items)| wanted.is_empty() || items.iter().any(fits)).collect();
        let found: usize = shown.iter().map(|(_, items)| items.iter().filter(|i| fits(i)).count()).sum();
        let count = if self.pages.is_empty() {
            "Open your bank once: every page you look at is remembered here".to_owned()
        } else {
            format!("{found} items on {} pages", shown.len())
        };
        draw.text(&count, [x + 208.0, y + 5.0], GREY, true);

        let wide = COLUMNS as f32 * CELL + GAP;
        let tall = TITLE + (SLOTS / COLUMNS) as f32 * CELL + GAP;
        let across = ((width / wide) as usize).max(1);
        let view = [x, y + 24.0, width, height - 24.0];
        let most = (shown.len().div_ceil(across) as f32 * tall - view[3]).max(0.0);
        let scroll = scroll.min(most);
        let mut hovered = None;
        let _ = draw.push_clip(view);
        for (i, (key, items)) in shown.into_iter().enumerate() {
            let left = x + (i % across) as f32 * wide;
            let top = view[1] + (i / across) as f32 * tall - scroll;
            if top + tall < view[1] || top > view[1] + view[3] {
                continue;
            }
            draw.text(&self.label(key), [left, top + 1.0], GOLD, true);
            draw.fill([left, top + TITLE, wide - GAP, tall - TITLE - GAP], 0xC010_1218);
            for item in items {
                let at = [left + (item.slot % COLUMNS) as f32 * CELL + 1.0, top + TITLE + (item.slot / COLUMNS) as f32 * CELL + 1.0];
                draw.item_stack(&item.stack, at, 16.0);
                if !fits(item) {
                    draw.fill([at[0], at[1], 16.0, 16.0], 0xC010_1218);
                } else if item.stack.count() > 1 {
                    let count = item.stack.count().to_string();
                    draw.text(&count, [at[0] + 17.0 - draw.text_width(&count), at[1] + 9.0], 0xFFFF_FFFF, true);
                }
                let under = |i: usize, size: f32| mouse[i] >= at[i] && mouse[i] < at[i] + size;
                if under(0, 16.0) && under(1, 16.0) && mouse[1] >= view[1] {
                    hovered = Some(&item.stack);
                }
            }
        }
        let _ = draw.pop_clip();
        if let Some(stack) = hovered {
            let sheet = Sheet::of(host, stack, "");
            let screen = draw.size();
            if sheet.height() as f32 + 10.0 > screen[1] {
                draw_fitted(draw, sheet, mouse, screen);
            } else {
                draw_row(draw, vec![sheet], screen);
            }
        }
        most
    }
}

fn character(host: &dyn ClientHost) -> Option<String> {
    const COMPASS: usize = 7;
    let stack = host.local_inventory()?.into_iter().nth(COMPASS)??;
    stack.lore(host).iter().map(|line| crate::feeds::clean(&line.plain())).find(|line| is_character(line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storages_and_pages_are_told_apart() {
        assert_eq!(store("\u{CFFF0}\u{E00F}\u{CFF68}\u{F001}"), Some(1));
        assert_eq!(store("\u{CFFF0}\u{E00F}\u{CFF68}\u{F006}"), None);
        assert_eq!(store("Loot Chest"), None);
        assert_eq!(page(Some("§f§lPage 3§a >§2>"), Some("§f§lPage 1§a <")), 2);
        assert_eq!(page(None, Some("§f§lPage 4§a <")), 5);
        assert_eq!(page(Some("Locked"), None), 1);
    }

    #[test]
    fn keys_survive_saving() {
        for (store, owner) in [(0, ""), (1, "ab12cd34")] {
            let key = Key { store, owner: owner.into(), page: 7 };
            assert_eq!(Key::parse(&key.line()), Some(key));
        }
        assert_eq!(Key::parse("1\t../evil\t2"), None);
        assert_eq!(Key::parse("9\t\t2"), None);
    }
}
