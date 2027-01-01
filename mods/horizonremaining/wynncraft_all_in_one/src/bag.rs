//! What Wynntils adds to item slots: tiers and charges on the icons, locks, favourites, an
//! emerald count and a search box.
use crate::compat::ClientCompat as _;
use crate::compat::MenuCompat as _;
use crate::MOD_ID;
use crate::{craft, feeds, mount};
use crate::items;
use crate::menu::Form;
use crate::paint::{GOLD, Paint, Picture, WHITE, outlined};
use crate::rules::pressed_by;
use crate::settings::{COPY_KEY, SHARE_KEY, chosen, number, on};
use crate::tooltip::{SELECT_KEY, Sheet};
use crate::world::inside;
use mod_api::client::widgets::Outcome;
use mod_api::{ClientHost, DrawContext, EquipmentSlot, Identifier, ItemStack, MenuClick, MenuRef, MenuSlotBacking, MouseButton, ScreenView};
use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

pub const LOCK_KEY: &str = "lock_slot";
pub const FAVOURITE_KEY: &str = "favourite";
pub const MARKET_KEY: &str = "market_search";
const CONTROL: u32 = 2;
const SHIFT: u32 = 1;
const HOTBAR: std::ops::Range<usize> = 0..9;
/// Presses it takes to leave a loot chest with a favourite in it.
const CLOSES: u32 = 3;

const GREEN: u32 = 0x55_FF55;
const AQUA: u32 = 0x55_FFFF;
const DARK_AQUA: u32 = 0x00_AAAA;
const RED: u32 = 0xFF_5555;
const DARK_RED: u32 = 0xAA_0000;
const ORANGE: u32 = 0xFF_AA00;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// The name without its styling and markers.
    pub name: String,
    /// Written over the icon: a tier or a destination.
    pub text: Option<(String, u32)>,
    pub uses: Option<u32>,
    pub emeralds: u32,
    /// The kind of an unidentified item, as a place in `gear.png`.
    pub unknown: Option<[i32; 2]>,
    pub level: Option<u32>,
    pub durability: Option<(u32, u32)>,
    pub roll: Option<f32>,
    /// How full a pouch is.
    pub full: Option<f32>,
    /// An unidentified mythic.
    pub mythic: bool,
    /// Pouches and potions, whose right click does something useful even when locked.
    pub opens: bool,
    words: String,
}

/// Text without its `§` codes, pen moves and symbols.
fn bare(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(if c.is_ascii() || c == 'À' { c } else { ' ' });
        }
    }
    items::clean(&out)
}

fn numbers(text: &str) -> Option<(u32, u32)> {
    let (a, b) = text.split_once('/')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

fn roman(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| matches!(c, 'I' | 'V' | 'X'))
}

fn destination(place: &str) -> String {
    static PLACES: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    let places = PLACES.get_or_init(|| {
        crate::table_destinations::DATA.lines().filter_map(|line| line.split_once('\t')).collect()
    });
    places.get(place).map_or_else(|| place.chars().filter(|c| *c != ' ').take(3).collect(), |short| (*short).to_owned())
}

/// What a slot shows of an item, from its id, name and lore.
pub fn look(id: &str, count: u32, name: &str, lore: &[String]) -> Look {
    let unidentified = name.contains('\u{E008}');
    let plain = bare(name);
    let lines: Vec<String> = lore.iter().map(|line| bare(line)).collect();
    let mut look = Look { name: plain.clone(), ..Look::default() };
    look.words = std::iter::once(&plain).chain(&lines).map(|t| t.to_lowercase()).collect::<Vec<_>>().join("\n");

    let (title, charges) = match plain.rsplit_once('[') {
        Some((title, rest)) => (title.trim(), rest.strip_suffix(']').and_then(numbers)),
        None => (plain.as_str(), None),
    };
    let last = title.rsplit(' ').next().unwrap_or_default();
    if let Some(place) = title.strip_suffix(" Teleportation Scroll") {
        let colour = match charges {
            Some((3.., _)) => AQUA,
            Some((2, _)) => 0x7B_B2FF,
            Some((1, _)) => 0xB5_5ABD,
            _ => RED,
        };
        look.text = Some((destination(place), colour));
    } else if let Some(tier) = plain.strip_prefix("Emerald Pouch [Tier ").and_then(|t| t.strip_suffix(']')) {
        look.text = Some((tier.to_owned(), GREEN));
        let amount = lore.first().map(|line| pouch(line)).unwrap_or_default();
        look.emeralds = amount;
        look.full = pouch_holds(tier).map(|most| amount as f32 / most as f32);
        look.opens = true;
    } else if let (Some((element, _)), true) = (title.split_once(" Powder "), roman(last)) {
        let colour = match element {
            "Earth" => 0x00_AA00,
            "Thunder" => 0xFF_FF55,
            "Water" => AQUA,
            "Fire" => RED,
            _ => 0xFF_FFFF,
        };
        look.text = Some((last.to_owned(), colour));
    } else if title.starts_with("Corkian Amplifier ") && roman(last) {
        look.text = Some((last.to_owned(), AQUA));
    } else if let Some(tier) = tool_tier(title) {
        look.text = Some((tier.to_owned(), DARK_AQUA));
    } else if let Some((key, colour)) = dungeon_key(title) {
        look.text = Some((key, colour));
    } else if let Some(potential) = lines.iter().find_map(|line| line.strip_suffix(" Potential")) {
        look.text = Some((potential.to_owned(), DARK_AQUA));
    } else {
        look.uses = charges.map(|(left, _)| left);
        look.opens = title.contains("Potions of ");
    }
    look.emeralds += match (id, title) {
        ("minecraft:emerald", "Emerald") => count,
        ("minecraft:emerald_block", "Emerald Block") => count * 64,
        ("minecraft:experience_bottle", "Liquid Emerald") => count * 64 * 64,
        _ => 0,
    };
    if unidentified && let Some(kind) = title.strip_prefix("Unidentified ") {
        look.unknown = gear_icon(kind);
    }
    look.level = lines.iter().find_map(|line| {
        let (_, rest) = line.split_once("Combat Level")?;
        rest.trim().parse().ok().or_else(|| line.split(' ').next()?.parse().ok())
    });
    look.durability = lines.iter().find_map(|line| {
        let (_, rest) = line.split_once("Durability")?;
        numbers(rest.split(' ').find(|part| part.contains('/'))?)
    });
    look.roll = items::overall(&items::rolls(name, lore)).filter(|(_, exact)| *exact).map(|(quality, _)| quality);
    look
}

/// The first number of "40,233² (9¼² 52²½ 41²)".
fn pouch(line: &str) -> u32 {
    let plain = bare(line);
    let digits: String = plain.chars().take_while(|c| c.is_ascii_digit() || *c == ',').filter(|c| *c != ',').collect();
    digits.parse().unwrap_or(0)
}

/// How many emeralds a pouch of a tier takes.
fn pouch_holds(tier: &str) -> Option<u32> {
    const NUMERALS: [&str; 10] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];
    let tier = 1 + NUMERALS.iter().position(|n| *n == tier)? as u32;
    let rows = [54, 9, 27][tier as usize % 3];
    Some(match tier {
        7.. => (tier - 6) * 64 * 4096,
        4.. => rows * 4096,
        _ => rows * 64,
    })
}

/// An item as it can be shared: identified gear, a tome or a charm.
pub fn shareable(host: &dyn ClientHost, stack: &ItemStack) -> Option<crate::share::Item> {
    let lore = stack.lore(host);
    let perfect: Vec<usize> = lore.iter().enumerate().filter(|(_, line)| crate::tooltip::is_full_roll(line)).map(|(i, _)| i).collect();
    let lines: Vec<String> = lore.iter().map(|line| line.plain()).collect();
    crate::share::of(&read(host, stack).name, &lines, &perfect)
}

fn tool_tier(title: &str) -> Option<&str> {
    let (tool, tier) = title.rsplit_once(" T")?;
    let known = ["Axe", "Rod", "Scythe", "Pickaxe"].iter().any(|kind| tool.ends_with(kind));
    (known && tier.parse::<u32>().is_ok()).then_some(tier)
}

fn dungeon_key(title: &str) -> Option<(String, u32)> {
    const DUNGEONS: [&str; 11] = [
        "Decrepit Sewers", "Infested Pit", "Underworld Crypt", "Timelost Sanctum", "Lost Sanctuary",
        "Sand-Swept Tomb", "Ice Barrows", "Undergrowth Ruins", "Galleon's Graveyard", "Fallen Factory",
        "Eldritch Outlook",
    ];
    let name = title.strip_suffix(" Key")?;
    let whole = name.strip_prefix("Broken ").unwrap_or(name);
    let dungeon = whole.strip_prefix("Corrupted ").unwrap_or(whole);
    let colour = if dungeon == name { ORANGE } else { DARK_RED };
    DUNGEONS.contains(&dungeon).then(|| (dungeon.split(' ').filter_map(|w| w.chars().next()).collect(), colour))
}

fn gear_icon(kind: &str) -> Option<[i32; 2]> {
    const KINDS: [&str; 14] = [
        "Helmet", "Chestplate", "Leggings", "Boots", "Wand", "Spear", "Dagger", "Bow", "Relik", "Ring", "Bracelet",
        "Necklace", "Tome", "Charm",
    ];
    let index = KINDS.iter().position(|known| kind.contains(known))? as i32;
    Some([index % 4 * 16, index / 4 * 16])
}

/// Emeralds, blocks, liquid emeralds and stacks of them.
fn units(emeralds: u32) -> [u32; 4] {
    [emeralds % 64, emeralds / 64 % 64, emeralds / 4096 % 64, emeralds / 262_144]
}

fn short(amount: f64) -> String {
    match amount {
        1_000_000.0.. => format!("{:.1}M", amount / 1_000_000.0),
        1_000.0.. => format!("{:.1}k", amount / 1_000.0),
        _ if amount.fract() == 0.0 => format!("{amount}"),
        _ => format!("{amount:.1}"),
    }
}

/// A menu with pages: where its next page button is and how that is named.
fn pages(title: &str) -> Option<(usize, &'static str)> {
    const STORAGE: &str = "\u{E00F}\u{CFF68}";
    if let Some((_, page)) = title.split_once(STORAGE) {
        return page.starts_with(|c| ('\u{F000}'..='\u{F005}').contains(&c)).then_some((52, "Page "));
    }
    if title.contains('\u{E004}') && title.contains('\u{CFFEE}') {
        return Some((69, "Scroll Down"));
    }
    let ends = |end: &str| title.ends_with(end);
    if ends(": Members") || title == "Available Islands" {
        Some((28, "Next Page"))
    } else if ends(": Territories") || ends(": Badges") || title.contains(": Bank (") {
        Some((27, "Next Page"))
    } else if ["Player's Jukebox", "Select a Song", "Select Songs"].contains(&title) {
        Some((8, "Next Page"))
    } else {
        None
    }
}

/// Titles of the blacksmith's and the identifier's window.
const SELLERS: [&str; 2] = ["\u{CFFF8}\u{E016}", "\u{CFFF8}\u{E018}"];
/// Where the blacksmith's and the identifier's confirm button is.
const CONFIRM: usize = 17;
pub const CRAFTS: [&str; 9] = ["none", "armouring", "tailoring", "weaponsmithing", "woodworking", "jeweling", "cooking", "alchemism", "scribing"];

/// What the wheel presses: a page button that says which way it leads.
fn wheel(names: &[Option<&str>], up: bool) -> Option<usize> {
    let words: &[&str] = if up { &["Previous Page", "Scroll Up"] } else { &["Next Page", "Scroll Down"] };
    let named = |wanted: &dyn Fn(&str) -> bool| names.iter().position(|name| name.is_some_and(wanted));
    named(&|name| words.iter().any(|word| name.contains(word)))
        // In a bank both are named by the page they lead to, with an arrow.
        .or_else(|| named(&|name| name.starts_with("Page ") && name.ends_with(if up { '<' } else { '>' })))
}

const TRADES: &str = "\u{CFFE8}\u{E013}";
const PARTY_FINDER: &str = "\u{CFFE1}\u{E00C}";

pub struct Bag {
    menu: Option<MenuRef>,
    slots: Vec<Option<(ItemStack, Look)>>,
    /// For each menu slot, its place in the player's inventory.
    own: Vec<Option<usize>>,
    pub locks: BTreeSet<usize>,
    pub favourites: BTreeSet<String>,
    pub changed: bool,
    /// Items picked for comparing, until the menu closes.
    picked: Vec<ItemStack>,
    due: bool,
    /// Whether a menu was drawn since the last tick.
    drawn: bool,
    closes: u32,
    paged: Option<(usize, &'static str)>,
    turn_page: bool,
    search: Form,
    title: String,
    craft: Option<Result<Vec<String>, String>>,
    mounts: Vec<mount::Plan>,
    /// Names on the shopping list.
    pub wanted: BTreeSet<String>,
    /// A name to type for the trade market when it asks.
    pub market: Option<String>,
    pub warning: Option<&'static str>,
    /// A page button to press.
    turn: Option<usize>,
    /// Picked to be shown in chat.
    pub shared: Option<crate::share::Item>,
}

impl Default for Bag {
    fn default() -> Self {
        Self {
            shared: None,
            turn: None,
            menu: None,
            slots: Vec::new(),
            own: Vec::new(),
            locks: BTreeSet::new(),
            favourites: BTreeSet::new(),
            changed: false,
            picked: Vec::new(),
            due: false,
            drawn: false,
            closes: 0,
            paged: None,
            turn_page: false,
            title: String::new(),
            craft: None,
            mounts: Vec::new(),
            wanted: BTreeSet::new(),
            market: None,
            warning: None,
            search: Form::new(&[(40, "Search")]),
        }
    }
}

impl Bag {
    pub fn load(&mut self, locks: &str, favourites: &str) {
        self.locks = locks.lines().filter_map(|line| line.parse().ok()).collect();
        self.favourites = favourites.lines().filter(|line| !line.is_empty()).map(str::to_owned).collect();
    }

    pub fn save(&self) -> (String, String) {
        let locks: Vec<String> = self.locks.iter().map(usize::to_string).collect();
        let favourites: Vec<&str> = self.favourites.iter().map(String::as_str).collect();
        (locks.join("\n"), favourites.join("\n"))
    }

    /// The hotbar and page turns. An open menu is only readable while its screen is drawn, so
    /// `draw_screen` reads that.
    pub fn tick(&mut self, host: &mut dyn ClientHost) {
        self.due = true;
        match self.menu.filter(|_| std::mem::take(&mut self.drawn)) {
            Some(menu) => self.next_page(host, menu),
            None => self.refresh(host, None),
        }
    }

    fn next_page(&mut self, host: &mut dyn ClientHost, menu: MenuRef) {
        if let Some(slot) = self.turn.take().filter(|slot| self.look(*slot).is_some()) {
            let _ = menu.click(host, &[MenuClick::Pickup { slot: Some(slot), button: MouseButton::Left }]);
        }
        if std::mem::take(&mut self.turn_page)
            && let Some((next, name)) = self.paged
            && self.slots.get(next).and_then(Option::as_ref).is_some_and(|(_, look)| look.name.contains(name))
        {
            let _ = menu.click(host, &[MenuClick::Pickup { slot: Some(next), button: MouseButton::Left }]);
        }
    }

    fn refresh(&mut self, host: &dyn ClientHost, menu: Option<MenuRef>) {
        if menu != self.menu {
            self.closes = 0;
            self.turn_page = false;
            self.paged = None;
            self.picked.clear();
            self.slots.clear();
            self.search.set(0, "");
            self.search.widgets.set_focus(host, None);
        }
        self.menu = menu;
        let stacks: Vec<Option<ItemStack>> = match menu {
            Some(menu) => {
                let count = menu.slot_count(host).unwrap_or(0);
                self.own = (0..count)
                    .map(|i| match menu.slot_backing(host, i) {
                        Some(MenuSlotBacking::Player(index)) => Some(index),
                        _ => None,
                    })
                    .collect();
                (0..count).map(|i| menu.slot(host, i).flatten()).collect()
            }
            None => {
                let stacks = host.local_inventory().unwrap_or_default();
                self.own = (0..stacks.len()).map(Some).collect();
                stacks
            }
        };
        self.slots.resize_with(stacks.len(), || None);
        for (slot, stack) in self.slots.iter_mut().zip(stacks) {
            match stack {
                Some(stack) if slot.as_ref().is_some_and(|(old, _)| *old == stack) => {}
                Some(stack) => {
                    let look = read(host, &stack);
                    *slot = Some((stack, look));
                }
                None => *slot = None,
            }
        }
    }

    /// How many of each item the player carries, by clean name.
    /// The emeralds the player carries, pouches and all.
    pub fn money(&self) -> u32 {
        self.slots.iter().zip(&self.own).filter(|(_, own)| own.is_some()).filter_map(|(slot, _)| slot.as_ref()).map(|(_, look)| look.emeralds).sum()
    }

    pub fn carried(&self) -> HashMap<String, u32> {
        let own = self.slots.iter().zip(&self.own).filter(|(_, own)| own.is_some());
        crate::tools::tally(own.filter_map(|(slot, _)| slot.as_ref()).map(|(stack, look)| (items::clean(&look.name), stack.count())))
    }

    pub fn stacks(&self) -> Vec<Option<ItemStack>> {
        self.slots.iter().map(|slot| slot.as_ref().map(|(stack, _)| stack.clone())).collect()
    }

    fn look(&self, slot: usize) -> Option<&Look> {
        self.slots.get(slot)?.as_ref().map(|(_, look)| look)
    }

    fn locked(&self, slot: usize) -> bool {
        self.own.get(slot).copied().flatten().is_some_and(|own| self.locks.contains(&own))
    }

    fn matches(&self, look: &Look) -> bool {
        let wanted = self.search.value(0).trim().to_lowercase();
        !wanted.is_empty() && wanted.split(' ').all(|word| look.words.contains(word))
    }

    fn total(&self, mine: bool) -> u32 {
        let slots = self.slots.iter().zip(&self.own);
        slots.filter(|(_, own)| own.is_some() == mine).filter_map(|(slot, _)| slot.as_ref()).map(|(_, l)| l.emeralds).sum()
    }

    pub fn draw_hotbar(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext) {
        let [width, height] = draw.size();
        for (slot, own) in self.own.iter().enumerate() {
            if let Some(own) = own.filter(|own| HOTBAR.contains(own)) {
                let at = [(width / 2.0).floor() - 88.0 + own as f32 * 20.0, height - 19.0];
                self.draw_slot(host, draw, slot, at, false);
            }
        }
    }

    pub fn draw_screen(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, screen: &ScreenView<'_>) {
        let Some(menu) = host.screen_menu() else { return };
        self.drawn = true;
        if std::mem::take(&mut self.due) || self.menu != Some(menu) {
            self.title = screen.title.map(|title| title.plain()).unwrap_or_default();
            self.refresh(host, Some(menu));
            self.mounts = if mount::is_stable(&self.title) && on(host, "mounts") {
                let held = |slot: &Option<(ItemStack, Look)>| {
                    let (stack, _) = slot.as_ref()?;
                    let lore = stack.lore(host).iter().map(|line| line.plain()).collect();
                    Some((stack.display_name_plain(host).unwrap_or_default(), lore))
                };
                mount::plans(&self.slots.iter().map(held).collect::<Vec<_>>(), mount::level(host))
            } else {
                Vec::new()
            };
            self.craft = if craft::is_table(&self.title) && on(host, "craft_preview") {
                let held = |slot: &Option<(ItemStack, Look)>| {
                    let (stack, _) = slot.as_ref()?;
                    let lore = stack.lore(host).iter().map(|line| line.plain()).collect();
                    Some((stack.display_name_plain(host).unwrap_or_default(), stack.count(), lore))
                };
                craft::preview(&self.slots.iter().map(held).collect::<Vec<_>>())
            } else {
                None
            };
        }
        let Some(boxes) = menu.slot_boxes(host) else { return };
        if !self.mounts.is_empty() {
            mount::draw(host, draw, &self.mounts, &boxes, screen.rect[0], screen.rect[1]);
        }
        let level = host.modifiers().bits & CONTROL != 0;
        for (slot, place) in boxes.iter().enumerate() {
            if let Some([x, y, ..]) = place {
                self.draw_slot(host, draw, slot, [*x, *y], level);
            }
        }
        self.draw_emeralds(host, draw, screen.rect);
        if let Some(preview) = &self.craft {
            craft::draw(draw, preview, screen.rect[0], screen.rect[1]);
        }
        if self.title.contains(TRADES) && on(host, "trade_totals") {
            self.draw_trades(host, draw, screen.rect);
        }
        self.paged = screen.title.and_then(|title| pages(&title.plain())).filter(|_| on(host, "container_search"));
        if self.paged.is_some() {
            let [x, y, w, _] = screen.rect;
            let y = if self.paged.is_some_and(|(slot, _)| slot == 52) { y - 20.0 } else { y };
            self.search.place(0, [x + w - 100.0, y - 18.0, 100.0, 16.0]);
            self.search.draw(draw, host, screen.mouse);
        }
        if self.closes > 0 {
            let line = format!("There is a favourite in here! Close {} more to leave it", CLOSES - self.closes);
            let [x, y, w, _] = screen.rect;
            draw.text(&line, [x + (w - draw.text_width(&line)) / 2.0, y - 12.0], GOLD, true);
        }
    }

    fn draw_slot(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, slot: usize, [x, y]: [f32; 2], level: bool) {
        let mut paint = Paint::new();
        if let Some(look) = self.look(slot) {
            if let Some([u, v]) = look.unknown.filter(|_| on(host, "unidentified")) {
                let gear = Picture { path: "gear.png", size: [64, 192], src: [u, v, 16, 16] };
                paint.frame(&gear, [x + 2.0, y + 2.0, 12.0, 12.0]);
            }
            if self.favourites.contains(&look.name) {
                let star = Picture { path: "favorite.png", size: [18, 18], src: [0, 0, 18, 18] };
                paint.frame(&star, [x + 10.0, y, 9.0, 9.0]);
            }
        }
        if self.locked(slot) {
            let lock = Picture { path: "lock.png", size: [16, 16], src: [0, 0, 16, 16] };
            paint.frame(&lock, [x + 12.0, y - 4.0, 8.0, 8.0]);
        }
        if let Some(look) = self.look(slot) {
            let marks = on(host, "roll_marks");
            let mark = look.roll.filter(|_| marks).and_then(|roll| match roll {
                1.0.. => Some(ORANGE),
                0.95.. => Some(AQUA),
                0.8.. => Some(GREEN),
                0.0 => Some(DARK_RED),
                _ => None,
            });
            let text = look.text.clone().filter(|_| on(host, "slot_text")).or(mark.map(|rgb| ("✦".to_owned(), rgb)));
            if let Some((text, rgb)) = text {
                let scale = if text.chars().count() > 2 { 0.65 } else { 0.8 };
                let wide = draw.text_width(&text) * scale;
                outlined(draw, &text, [x + wide / 2.0, y + 4.0 * scale + 0.5], scale, rgb, 1.0);
            }
            let corner = match (level, look.level, look.uses) {
                (true, Some(level), _) => Some(level.to_string()),
                (_, _, Some(uses)) if on(host, "uses") => Some(uses.to_string()),
                _ => None,
            };
            if let Some(text) = corner {
                draw.text(&text, [x + 17.0 - draw.text_width(&text), y + 9.0], WHITE, true);
            }
            let wear = look.durability.filter(|(now, most)| now < most && on(host, "durability_bar"));
            let bar = wear.map(|(now, most)| {
                let share = now as f32 / most as f32;
                (share, if share > 0.5 { GREEN } else if share > 0.2 { ORANGE } else { RED })
            });
            if let Some((share, rgb)) = bar.or(look.full.filter(|_| on(host, "pouch_bar")).map(|share| (share, GREEN))) {
                draw.fill([x + 1.0, y + 14.0, 14.0, 2.0], 0xFF00_0000);
                draw.fill([x + 1.0, y + 14.0, (14.0 * share.clamp(0.0, 1.0)).round(), 1.0], 0xFF00_0000 | rgb);
            }
            if let Some((now, most)) = look.durability.filter(|(_, most)| *most > 0 && on(host, "durability_text")) {
                let share = now as f32 / most as f32;
                let rgb = if share > 0.5 { GREEN } else if share > 0.2 { ORANGE } else { RED };
                outlined(draw, &format!("{:.0}%", share * 100.0), [x + 8.0, y + 13.5], 0.5, rgb, 1.0);
            }
            if self.own.get(slot) == Some(&None) && self.wanted.contains(&items::clean(&look.name)) {
                for edge in [[x, y, 16.0, 1.0], [x, y + 15.0, 16.0, 1.0], [x, y, 1.0, 16.0], [x + 15.0, y, 1.0, 16.0]] {
                    draw.fill(edge, 0xFF60_FF60);
                }
            }
            let craft = CRAFTS[chosen(host, "craft_marks").min(CRAFTS.len() - 1)];
            if craft != CRAFTS[0] && look.words.split('\n').skip(1).any(|line| line.contains(craft)) {
                draw.fill([x, y, 16.0, 16.0], 0x6014_59CC);
            }
            if self.is_seller() && on(host, "sell_guard") && self.is_valuable(host, slot) {
                draw.fill([x, y, 16.0, 16.0], 0x80FF_2020);
            }
            let picked = self.slots[slot].as_ref().is_some_and(|(stack, _)| self.picked.contains(stack));
            if picked || self.matches(look) {
                let frame = if picked { 0xFF55_AAFF } else { 0xFFFF_00FF };
                for edge in [[x - 1.0, y - 1.0, 18.0, 1.0], [x - 1.0, y + 16.0, 18.0, 1.0], [x - 1.0, y, 1.0, 16.0], [x + 16.0, y, 1.0, 16.0]] {
                    draw.fill(edge, frame);
                }
            }
        }
        paint.draw(draw);
    }

    /// What the player's own trades have brought and may still bring.
    fn draw_trades(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, [x, y, ..]: [f32; 4]) {
        let mut sums = [0; 4];
        for (stack, _) in self.slots.iter().flatten() {
            let lore: Vec<String> = stack.lore(host).iter().map(|line| line.plain()).collect();
            if let Some([gone, all, each]) = feeds::sale(&lore) {
                for (sum, more) in sums.iter_mut().zip([gone * each, all * each, gone, all.saturating_sub(gone)]) {
                    *sum += more;
                }
            }
        }
        let [got, total, sold, left] = sums;
        let money = |sum: u64| {
            let [e, eb, le, stx] = units(u32::try_from(sum).unwrap_or(u32::MAX));
            format!("{stx}stx {le}le {eb}eb {e}e")
        };
        let lines = [format!("Sold: {}", money(got)), format!("All: {}", money(total)), format!("{sold} gone, {left} waiting")];
        let width = lines.iter().map(|line| draw.text_width(line)).fold(0.0, f32::max);
        let left = (x - width - 40.0).max(4.0);
        draw.fill([left - 4.0, y, width + 8.0, 36.0], 0xE010_1218);
        for (i, line) in lines.iter().enumerate() {
            draw.text(line, [left, y + 4.0 + i as f32 * 10.0], if i == 0 { GOLD } else { WHITE }, true);
        }
    }

    fn draw_emeralds(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, [x, y, _, h]: [f32; 4]) {
        const CELL: f32 = 28.0;
        let mode = chosen(host, "emeralds");
        if mode == 2 {
            return;
        }
        let raw = host.modifiers().bits & SHIFT != 0;
        let mine = self.total(true);
        let theirs = self.total(false);
        let sums = if self.is_inventory(host) { [(mine, y), (0, 0.0)] } else { [(theirs, y), (mine, y + h - 3.0 * CELL - 2.0)] };
        for (sum, top) in sums {
            if sum == 0 {
                continue;
            }
            let amounts = if raw {
                [1.0, 64.0, 4096.0, 262_144.0].map(|unit| short(f64::from(sum) / unit))
            } else {
                units(sum).map(|n| n.to_string())
            };
            if mode == 1 {
                let line = if raw { format!("{sum}²") } else { format!("{}stx {}¼² {}²½ {}²", amounts[3], amounts[2], amounts[1], amounts[0]) };
                let top = if top == y { y - 10.0 } else { y + h + 2.0 };
                draw.text(&line, [x + 2.0, top], WHITE, true);
                continue;
            }
            let shown = (0..4).rev().filter(|i| *i < 3 || sum >= 262_144);
            for (row, i) in shown.enumerate() {
                let at = [x - CELL, top + row as f32 * CELL];
                let mut paint = Paint::new();
                let back = Picture { path: "emeralds.png", size: [24, 24], src: [0, 0, 24, 24] };
                paint.frame(&back, [at[0], at[1], CELL, CELL]);
                paint.draw(draw);
                let id = ["minecraft:emerald", "minecraft:emerald_block", "minecraft:experience_bottle", "minecraft:experience_bottle"][i];
                if let Some(item) = Identifier::parse(id).ok().and_then(|id| host.item_key(&id)) {
                    let spread: &[[f32; 2]] = if i == 3 { &[[3.0, 4.0], [6.0, 6.0], [9.0, 8.0]] } else { &[[6.0, 6.0]] };
                    for [dx, dy] in spread {
                        let _ = draw.item(item, [at[0] + dx, at[1] + dy], 16.0);
                    }
                }
                let wide = draw.text_width(&amounts[i]);
                outlined(draw, &amounts[i], [at[0] + CELL - 3.0 - wide / 2.0, at[1] + CELL - 7.0], 1.0, 0xFF_FFFF, 1.0);
            }
        }
    }

    fn is_inventory(&self, host: &dyn ClientHost) -> bool {
        self.menu.and_then(|menu| menu.inventory_type(host)).is_none_or(|kind| kind == "inventory")
    }

    /// Whether the key was used here instead of by the screen.
    pub fn key(&mut self, host: &dyn ClientHost, screen: &ScreenView<'_>, key: &str, modifiers: u32) -> bool {
        const ESCAPE: &str = "key.keyboard.escape";
        let Some(menu) = host.screen_menu() else { return false };
        if self.paged.is_some() && self.search.widgets.focused().is_some() {
            if let Outcome::Submitted(_) = self.search.widgets.key_pressed(host, key, modifiers) {
                self.turn_page = true;
            }
            if key != ESCAPE {
                return true;
            }
        }
        let bound = |id: &str| {
            host.mod_key(MOD_ID, id).is_some_and(|(wanted, with)| pressed_by(key, modifiers, &wanted, with.bits))
        };
        let hovered = menu.hovered_slot(host);
        if bound(LOCK_KEY) {
            if let Some(own) = hovered.and_then(|slot| self.own.get(slot).copied().flatten()) {
                if !self.locks.remove(&own) {
                    self.locks.insert(own);
                }
                self.changed = true;
            }
            return true;
        }
        if bound(FAVOURITE_KEY) {
            if let Some(name) = hovered.and_then(|slot| self.look(slot)).map(|look| look.name.clone()).filter(|n| !n.is_empty()) {
                if !self.favourites.remove(&name) {
                    self.favourites.insert(name);
                }
                self.changed = true;
            }
            return true;
        }
        if bound(SELECT_KEY) {
            let stack = hovered.and_then(|slot| self.slots.get(slot)?.as_ref()).map(|(stack, _)| stack.clone());
            if let Some(stack) = stack.filter(|stack| gear_kind(host, stack).is_some()) {
                match self.picked.iter().position(|picked| *picked == stack) {
                    Some(at) => drop(self.picked.remove(at)),
                    None => self.picked.push(stack),
                }
            }
            return true;
        }
        if bound(MARKET_KEY) {
            let name = hovered.and_then(|slot| self.look(slot)).map(|look| wanted_name(&look.name)).filter(|name| !name.is_empty());
            if name.is_some() {
                self.warning = Some("Now press Search in the trade market");
                self.market = name;
            }
            return true;
        }
        if bound(COPY_KEY) {
            if let Some((stack, _)) = hovered.and_then(|slot| self.slots.get(slot)?.as_ref()) {
                let name = stack.display_name_plain(host).unwrap_or_default();
                let lore = stack.lore(host);
                let lines = std::iter::once(name).chain(lore.iter().map(|line| line.plain()));
                let lines: Vec<String> = lines.map(|line| bare(&line)).filter(|line| !line.is_empty()).collect();
                self.warning = Some(if host.set_clipboard_text(&lines.join("\n")) { "Item copied as text" } else { "The item could not be copied" });
            }
            return true;
        }
        if bound(SHARE_KEY) {
            if let Some((stack, _)) = hovered.and_then(|slot| self.slots.get(slot)?.as_ref()) {
                self.shared = shareable(host, stack);
                if self.shared.is_none() {
                    self.warning = Some("Only identified gear, tomes and charms can be shared");
                }
            }
            return true;
        }
        if game_key(host, "key.drop", key) {
            return hovered.is_some_and(|slot| self.locked(slot));
        }
        if key == ESCAPE || game_key(host, "key.inventory", key) {
            return self.keeps_open(host, screen);
        }
        false
    }

    /// Whether a loot chest with a favourite in it should stay open once more.
    fn keeps_open(&mut self, host: &dyn ClientHost, screen: &ScreenView<'_>) -> bool {
        let chest = screen.title.is_some_and(|title| title.plain().contains("Loot Chest"));
        let left = (self.own.iter().enumerate())
            .any(|(slot, own)| own.is_none() && self.look(slot).is_some_and(|l| self.favourites.contains(&l.name)));
        if !(chest && left && on(host, "favourite_guard")) {
            return false;
        }
        self.closes += 1;
        self.closes < CLOSES
    }

    pub fn typed(&mut self, host: &dyn ClientHost, c: char) -> bool {
        self.paged.is_some() && host.screen_menu().is_some() && self.search.widgets.char_typed(host, c).handled()
    }

    pub fn pressed(&mut self, host: &dyn ClientHost, at: [f32; 2], button: i32, modifiers: u32) -> bool {
        const RIGHT: i32 = 1;
        let Some(menu) = host.screen_menu() else { return false };
        if self.paged.is_some() {
            let over = inside(self.search.rect(0), at);
            if !over {
                self.search.widgets.set_focus(host, None);
            } else if self.search.widgets.mouse_pressed(host, at, button, modifiers).handled() {
                return true;
            }
        }
        let hovered = menu.hovered_slot(host);
        if self.title.contains(PARTY_FINDER)
            && modifiers & SHIFT == 0
            && on(host, "guild_raid_guard")
            && hovered.and_then(|slot| self.look(slot)).is_some_and(|look| look.name.to_lowercase().contains("guild raid"))
        {
            self.warning = Some("Hold Shift to change the guild raid setting");
            return true;
        }
        if hovered == Some(CONFIRM)
            && self.is_seller()
            && modifiers & CONTROL == 0
            && on(host, "sell_guard")
            && (0..self.slots.len()).any(|slot| slot != CONFIRM && self.is_valuable(host, slot))
        {
            self.warning = Some("Something valuable is in here: hold Ctrl to go on");
            return true;
        }
        let Some(slot) = hovered.filter(|slot| self.locked(*slot)) else { return false };
        let allowed = button == RIGHT && self.look(slot).is_some_and(|look| look.opens);
        on(host, "lock_all") && !allowed
    }

    /// Turns the page of a menu with the wheel, one page a notch.
    pub fn scrolled(&mut self, host: &dyn ClientHost, by: f64) -> bool {
        if by == 0.0 || !on(host, "scroll_pages") {
            return false;
        }
        let names: Vec<Option<&str>> = self.slots.iter().zip(&self.own)
            .map(|(slot, own)| slot.as_ref().filter(|_| own.is_none()).map(|(_, look)| look.name.as_str()))
            .collect();
        let button = wheel(&names, by > 0.0);
        self.turn = button.or(self.turn);
        button.is_some()
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    /// The emerald pouch to open: the one with something in it, else the largest.
    pub fn pouch(&self) -> Result<usize, &'static str> {
        let tier = |look: &Look| look.name.strip_prefix("Emerald Pouch [Tier ").and_then(|rest| rest.strip_suffix(']')?.parse::<u32>().ok());
        let pouches = self.slots.iter().zip(&self.own).filter_map(|(slot, own)| {
            let (_, look) = slot.as_ref()?;
            Some(((*own)?, tier(look)?, look.emeralds))
        });
        let pouches: Vec<(usize, u32, u32)> = pouches.collect();
        let mut full = pouches.iter().filter(|(.., emeralds)| *emeralds > 0);
        match (full.next(), full.next()) {
            (Some((slot, ..)), None) => Ok(*slot),
            (Some(_), Some(_)) => Err("More than one pouch has emeralds in it"),
            _ => pouches.iter().max_by_key(|(_, tier, _)| *tier).map(|(slot, ..)| *slot).ok_or("You carry no emerald pouch"),
        }
    }

    fn is_seller(&self) -> bool {
        SELLERS.iter().any(|title| self.title.contains(title))
    }

    /// Too good to sell or hand over by accident: a mythic, or a very good roll.
    fn is_valuable(&self, host: &dyn ClientHost, slot: usize) -> bool {
        let least = number(host, "valuable_roll") as f32 / 100.0;
        self.own.get(slot) == Some(&None)
            && self.look(slot).is_some_and(|look| {
                look.mythic || look.roll.is_some_and(|roll| roll >= least) || items::tier(&items::clean(&look.name)).is_some_and(|(tier, _)| tier == "mythic")
            })
    }

    /// Whether the item in the player's hand may not be dropped.
    pub fn holds(&self, host: &dyn ClientHost) -> bool {
        host.local_selected_slot().is_some_and(|slot| self.locks.contains(&usize::from(slot)))
    }
}

impl Bag {
    /// The gear that is worn or held, as the build planner knows it.
    pub fn worn(&self, host: &dyn ClientHost) -> Vec<&'static crate::gear::Gear> {
        const ACCESSORIES: std::ops::Range<usize> = 9..13;
        let slots = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet, EquipmentSlot::MainHand];
        let worn = slots.into_iter().filter_map(|slot| host.local_equipment(slot));
        let accessories = host.local_inventory().unwrap_or_default().into_iter().take(ACCESSORIES.end).skip(ACCESSORIES.start).flatten();
        worn.chain(accessories)
            .filter_map(|stack| {
                let name = items::clean(&bare(&stack.display_name_plain(host)?));
                // Two items can share a name: the major ID in the text tells which one this is.
                let lore: Vec<String> = stack.lore(host).iter().map(|line| line.plain()).collect();
                let same = || crate::gear::all().iter().filter(|gear| gear.name == name);
                let told = |gear: &&crate::gear::Gear| !gear.majors().is_empty() && lore.iter().any(|line| line.contains(gear.majors()));
                same().find(told).or_else(|| same().find(|gear| gear.majors().is_empty()))
            })
            .collect()
    }

    /// Worn gear, tools and accessories that wear out: name, what is left and the most.
    pub fn wear(&self, host: &dyn ClientHost) -> Vec<(String, u32, u32)> {
        const ACCESSORIES: std::ops::Range<usize> = 9..13;
        let slots = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet, EquipmentSlot::MainHand];
        let worn = slots.into_iter().filter_map(|slot| host.local_equipment(slot));
        let accessories = host.local_inventory().unwrap_or_default().into_iter().take(ACCESSORIES.end).skip(ACCESSORIES.start).flatten();
        let looks = worn.chain(accessories).map(|stack| read(host, &stack));
        looks.filter_map(|look| look.durability.map(|(now, most)| (items::clean(&look.name), now, most))).collect()
    }

    /// The name of an unidentified mythic lying in the open menu.
    pub fn mythic(&self) -> Option<&str> {
        let slots = self.slots.iter().zip(&self.own).filter(|(_, own)| own.is_none());
        slots.filter_map(|(slot, _)| slot.as_ref()).map(|(_, look)| look).find(|look| look.mythic).map(|look| look.name.as_str())
    }

    /// The worn and picked items of the same kind as the one under the mouse.
    pub fn rivals(&self, host: &dyn ClientHost, stack: &ItemStack) -> Vec<Sheet> {
        const ACCESSORIES: std::ops::Range<usize> = 9..13;
        let Some(kind) = gear_kind(host, stack) else { return Vec::new() };
        let worn: Vec<ItemStack> = match kind {
            "helmet" => host.local_equipment(EquipmentSlot::Head).into_iter().collect(),
            "chestplate" => host.local_equipment(EquipmentSlot::Chest).into_iter().collect(),
            "leggings" => host.local_equipment(EquipmentSlot::Legs).into_iter().collect(),
            "boots" => host.local_equipment(EquipmentSlot::Feet).into_iter().collect(),
            "ring" | "bracelet" | "necklace" => {
                let mut slots = host.local_inventory().unwrap_or_default();
                slots.truncate(ACCESSORIES.end);
                slots.into_iter().skip(ACCESSORIES.start).flatten().collect()
            }
            _ => host.local_equipment(EquipmentSlot::MainHand).into_iter().collect(),
        };
        let fits = |other: &&ItemStack| *other != stack && gear_kind(host, other) == Some(kind);
        // A picked item is weighed against the other picked ones only.
        let worn = worn.iter().filter(|_| !self.picked.contains(stack)).filter(fits);
        let worn: Vec<&ItemStack> = worn.collect();
        let picked = self.picked.iter().filter(fits).filter(|other| !worn.contains(other)).take(number(host, "compare_most") as usize);
        let tag = |tag| if on(host, "compare_tags") { tag } else { "" };
        let picked = picked.map(|other| Sheet::of(host, other, tag("Selected")));
        worn.iter().map(|other| Sheet::of(host, other, tag("Equipped"))).chain(picked).collect()
    }
}

/// An item's name as the trade market finds it.
fn wanted_name(name: &str) -> String {
    let name = name.strip_prefix("Unidentified ").unwrap_or(name);
    name.split(" [").next().unwrap_or_default().trim().to_owned()
}

fn gear_kind(host: &dyn ClientHost, stack: &ItemStack) -> Option<&'static str> {
    items::kind(&stack.display_name_plain(host)?)
}

pub fn game_key(host: &dyn ClientHost, mapping: &str, key: &str) -> bool {
    host.all_keybinds().iter().any(|bind| bind.owner.is_empty() && bind.id == mapping && bind.key == key)
}

fn read(host: &dyn ClientHost, stack: &ItemStack) -> Look {
    let name = stack.display_name_plain(host).unwrap_or_default();
    let lore: Vec<String> = stack.lore(host).iter().map(|line| line.plain()).collect();
    let coded = stack.display_name(host).map(|name| crate::styled::coded(&name)).unwrap_or_default();
    Look { mythic: coded.contains("§5Unidentified "), ..look(&stack.item().id(host), stack.count(), &name, &lore) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(name: &str, lore: &[&str]) -> Look {
        look("minecraft:potion", 1, name, &lore.iter().map(|l| (*l).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn captured_items_show_their_tier_or_charges() {
        assert_eq!(of("Cinfras Teleportation Scroll [3/3]", &[]).text, Some(("Cin".into(), AQUA)));
        assert_eq!(of("Unknown Place Teleportation Scroll [0/3]", &[]).text, Some(("Unk".into(), RED)));
        let pouch = of("Emerald Pouch [Tier 7]", &["§7§6§l40,233² §7(9¼² 52²½ 41²)"]);
        assert_eq!((pouch.text, pouch.emeralds, pouch.opens), (Some(("7".into(), GREEN)), 40_233, true));
        assert_eq!(units(40_233), [41, 52, 9, 0]);
        let potion = of("§c[+2200 ❤] §dPotions of Healing §4[23/30]", &[]);
        assert_eq!((potion.uses, potion.opens, potion.text), (Some(23), true, None));
        let mount = of("\u{CF000}Horse Whistle\u{CF000}", &["\u{D0001}320 Potential", "\u{E006}\u{CFFFF}9 Combat Level\u{CFFBB}\u{D006B}"]);
        assert_eq!((mount.text, mount.level), (Some(("320".into(), DARK_AQUA)), Some(9)));
        assert_eq!(of("Spear", &["\u{CFFFF} Combat Level\u{CFFFB}\u{D0081}75"]).level, Some(75));
    }

    #[test]
    fn other_items_follow_wynntils_patterns() {
        assert_eq!(of("§2\u{E001} Earth Powder IV", &[]).text, Some(("IV".into(), 0x00_AA00)));
        assert_eq!(of("§6Sand-Swept Tomb Key", &[]).text, Some(("ST".into(), ORANGE)));
        assert_eq!(of("§4Corrupted Ice Barrows Key", &[]).text, Some(("IB".into(), DARK_RED)));
        assert_eq!(of("§6Rusty Key", &[]).text, None);
        assert_eq!(of("\u{CF000}§fGerm Pickaxe T12\u{CF000}", &["\u{E000}§7 Durability 40/200"]).durability, Some((40, 200)));
        assert_eq!(of("\u{CF000}§fGerm Pickaxe T12\u{CF000}", &[]).text, Some(("12".into(), DARK_AQUA)));
        let boxed = of("\u{CF000}§f\u{E008}\u{D0002}§dUnidentified Spear\u{CF000}", &[]);
        assert_eq!(boxed.unknown, Some([16, 16]));
        assert_eq!(of("Unidentified Spear", &[]).unknown, None);
        assert_eq!(look("minecraft:experience_bottle", 3, "§aLiquid Emerald", &[]).emeralds, 12_288);
        assert_eq!(look("minecraft:emerald", 3, "Shiny Emerald", &[]).emeralds, 0);
    }

    #[test]
    fn the_wheel_finds_the_page_buttons() {
        let names = [Some("Sword"), Some("Page 1 <"), Some("Page 3 >"), None];
        assert_eq!((wheel(&names, true), wheel(&names, false)), (Some(1), Some(2)));
        assert_eq!(wheel(&[Some("Next Page")], false), Some(0));
        assert_eq!(wheel(&[Some("Next Page"), Some("Page of a book")], true), None);
    }

    #[test]
    fn only_paged_menus_get_a_search_box() {
        assert_eq!(pages("\u{CFFF0}\u{E00F}\u{CFF68}\u{F001}"), Some((52, "Page ")));
        assert_eq!(pages("Some Guild: Members"), Some((28, "Next Page")));
        assert_eq!(pages("Loot Chest 3"), None);
    }

    #[test]
    fn locks_and_favourites_survive_saving() {
        let mut bag = Bag::default();
        bag.load("3\nx\n35\n", "Bob's Mythic Spear\n\n");
        let (locks, favourites) = bag.save();
        assert_eq!((locks.as_str(), favourites.as_str()), ("3\n35", "Bob's Mythic Spear"));
    }
}
