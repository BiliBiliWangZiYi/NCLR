//! Our own screens over four of Wynncraft's menus: the seaskipper, the guild log, the trade
//! market's results and the content book. After Wynntils' screens (LGPL-3.0). One press or wheel
//! notch of the player is one click in the menu below; nothing is clicked by itself, so pages are
//! searchable once the player has turned to them.
use crate::compat::ClientCompat as _;
use crate::items::clean;
use crate::map::{self, Seen};
use crate::menu::Form;
use crate::paint::{GOLD, GREEN, GREY, Paint, WHITE, outlined};
use crate::settings::on;
use crate::tooltip::{self, Sheet};
use crate::ui::Hits;
use crate::world::{self, Ship, View, inside, zoom_of};
use crate::{market, styled};
use mod_api::client::widgets::Outcome;
use mod_api::{ClientHost, DrawContext, ItemStack, MenuClick, MenuRef, MouseButton, ScreenView};
use std::collections::{BTreeMap, HashMap};

const LINE: f32 = 10.0;
const TALL: f32 = 18.0;
const BACK: u32 = 0xFF14_181F;
const LIT: u32 = 0xFF2A_3340;
/// The slots Wynncraft fills; the player's own come after.
const SLOTS: usize = 54;
const RIGHT: i32 = 1;
const RED: u32 = 0xFFFF_5555;
const SHIFT: u32 = 1;
const SHIP_ZOOM: f32 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Ships,
    Log,
    Results,
    Book,
}

/// The title of the trade market today. "Search Results" is the one Wynntils' screen knows.
const MARKET: &str = "\u{CFFE8}\u{E011}";

pub fn which(title: &str) -> Option<Which> {
    if title.contains("V.S.S. Seaskipper") {
        Some(Which::Ships)
    } else if title.split_once(" Log: ").is_some_and(|(guild, _)| guild.ends_with(['s', '\''])) {
        Some(Which::Log)
    } else if clean(title) == "Search Results" || title.contains(MARKET) {
        Some(Which::Results)
    } else {
        title.contains("\u{CFFEE}\u{E004}").then_some(Which::Book)
    }
}

impl Which {
    fn setting(self) -> &'static str {
        match self {
            Which::Ships => "ship_screen",
            Which::Log => "log_screen",
            Which::Results => "market_screen",
            Which::Book => "book_screen",
        }
    }
    /// Buttons of the menu: slot, label and whether a right click does something of its own.
    fn buttons(self) -> &'static [(usize, &'static str, bool)] {
        match self {
            Which::Ships => &[],
            Which::Log => &[
                (0, "Back", false), (2, "General", false), (3, "Objectives", false), (4, "Wars", false), (5, "Economy", false),
                (6, "Bank", false), (7, "HR bank", false), (18, "<", false), (45, ">", false),
            ],
            // Read from the menu, whose buttons have moved before.
            Which::Results => &[],
            Which::Book => &[(66, "Filter", true), (67, "Sort", true), (68, "Progress", false), (58, "Dialogue", false), (65, "<", false), (69, ">", false)],
        }
    }
    /// The slots of the two page buttons.
    fn turns(self, title: &str) -> Option<[usize; 2]> {
        match self {
            Which::Ships => None,
            Which::Log => Some([18, 45]),
            Which::Results if title.contains(MARKET) => Some([51, 53]),
            Which::Results => Some([26, 35]),
            Which::Book => Some([65, 69]),
        }
    }
}

/// One line of a screen, read from an item.
#[derive(Clone, Debug, Default, PartialEq)]
struct Entry {
    page: u32,
    slot: usize,
    name: String,
    colour: u32,
    /// Below or right of the name.
    text: String,
    note: u32,
    price: u64,
    count: u64,
    words: String,
}

/// Whether a slot of the trade market is a button rather than something listed.
fn beside(title: &str, slot: usize) -> bool {
    if title.contains(MARKET) { slot >= 45 } else { slot % 9 >= 7 }
}

/// `Page 3` out of the names of the two page buttons, which name the page they lead to.
fn page(back: &str, next: &str) -> Option<u32> {
    let number = |name: &str| clean(name).split_once("Page ").and_then(|(_, rest)| rest.split(' ').next()?.parse::<u32>().ok());
    number(back).map(|n| n + 1).or_else(|| number(next).map(|n| n.saturating_sub(1))).map(|n| n.max(1))
}

/// `Selchar Pass for 20²`
fn pass(name: &str) -> Option<(String, u64)> {
    let name = clean(name);
    let (place, price) = name.split_once(" Pass for ")?;
    Some((place.to_owned(), price.trim().parse().ok()?))
}

/// The chosen line of a filter or sort button: the one in white.
fn chosen(lore: &[String]) -> Option<String> {
    lore.iter().find_map(|line| {
        let mut parts = line.split('§').filter(|part| part.len() > 1);
        parts.next()?.strip_prefix('f')?.trim().starts_with('-').then(|| clean(&plain(line)).trim_start_matches(['-', ' ']).to_owned())
    })
}

/// Without the `§` codes, which `clean` would leave a letter of.
fn plain(coded: &str) -> String {
    let mut out = String::new();
    let mut chars = coded.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

fn entry(which: Which, slot: usize, coded: &str, lore: &[String]) -> Option<Entry> {
    let name = clean(&plain(coded));
    let lines: Vec<String> = lore.iter().map(|line| plain(line)).collect();
    let neat: Vec<String> = lines.iter().map(|line| clean(line)).filter(|line| !line.is_empty()).collect();
    if name.is_empty() || slot >= SLOTS {
        return None;
    }
    let mut entry = Entry { slot, colour: WHITE, note: GREY, words: format!("{name}\n{}", neat.join("\n")).to_lowercase(), ..Entry::default() };
    match which {
        Which::Ships => {
            (entry.name, entry.price) = pass(&name)?;
        }
        Which::Log => {
            let (_, date) = name.split_once(" ago ")?;
            // The age changes while the menu is open; the date tells the entries apart.
            entry.name = date.trim_matches(['(', ')']).to_owned();
            entry.text = neat.join(" ");
            entry.note = WHITE;
        }
        Which::Results => {
            if neat.is_empty() {
                return None;
            }
            (entry.count, entry.price) = market::lot(&lines).unwrap_or((1, 0));
            entry.name = name;
        }
        Which::Book => {
            let (name, kind) = name.rsplit_once(" [")?;
            // World events and some caves name their place before it.
            const STATES: [&str; 5] = ["Currently ", "Can be ", "Cannot be ", "Already ", "Event "];
            let state = |line: &&String| STATES.iter().any(|state| clean(&plain(line)).split(" - ").any(|part| part.starts_with(state)));
            let status = lore.iter().take(2).find(state).or(lore.first()).map(String::as_str).unwrap_or_default();
            let level = neat.iter().find_map(|line| {
                let line = line.strip_prefix("Recommended ").unwrap_or(line).strip_prefix("Combat Lv")?;
                Some(format!("Lv. {}", line.rsplit(' ').next()?))
            });
            let about = ["Distance: ", "Length: ", "Difficulty: "].into_iter().filter_map(|about| neat.iter().find_map(|line| line.strip_prefix(about)).map(str::to_owned));
            entry.name = name.to_owned();
            entry.text = [kind.trim_end_matches(']').to_owned(), clean(&plain(status))].into_iter().chain(level).chain(about).collect::<Vec<_>>().join(", ");
            entry.note = styled::last(status);
        }
    }
    Some(entry)
}

#[derive(Clone, Debug, PartialEq)]
enum Do {
    /// Click this slot, left or as the player pressed.
    Slot(usize, bool),
    /// An entry seen on a page.
    Row(u32, usize),
    Ship(&'static str),
    Buy,
    Cheap,
    Routes,
    Everywhere,
    /// Between this screen and Wynncraft's own.
    Swap,
}

pub struct Panel {
    /// What the content book said of the quests seen in it.
    pub quests: HashMap<String, bool>,
    which: Option<Which>,
    menu: Option<MenuRef>,
    title: String,
    /// By page and slot. The log has no page numbers, so its entries go by when they were seen.
    seen: BTreeMap<(u32, usize), Entry>,
    stacks: Vec<Option<ItemStack>>,
    names: Vec<String>,
    /// What the filter and sort buttons are set to.
    options: BTreeMap<usize, String>,
    /// Slot, label and whether a right click does something of its own.
    buttons: Vec<(usize, String, bool)>,
    reread: bool,
    page: u32,
    /// The page being turned to, for menus that don't number them.
    next: u32,
    /// Pages the player has turned here stay while the menu is opened anew, until this tick.
    turned: u32,
    click: Option<(usize, MouseButton)>,
    original: bool,
    cheap: bool,
    routes: bool,
    everywhere: bool,
    picked: Option<&'static str>,
    view: View,
    level: f32,
    dragging: bool,
    form: Form,
    hits: Hits<Do>,
    scroll: f32,
    most: f32,
    line: String,
    /// The gambits the player has chosen in the raid menu.
    pub gambits: Vec<&'static str>,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            quests: HashMap::new(),
            which: None,
            menu: None,
            title: String::new(),
            seen: BTreeMap::new(),
            stacks: Vec::new(),
            names: Vec::new(),
            options: BTreeMap::new(),
            buttons: Vec::new(),
            reread: false,
            page: 1,
            next: 1,
            turned: 0,
            click: None,
            original: false,
            cheap: false,
            routes: false,
            everywhere: false,
            picked: None,
            view: View { rect: [0.0; 4], centre: [0.0; 2], zoom: 1.0, turn: 0.0 },
            level: SHIP_ZOOM,
            dragging: false,
            form: Form::new(&[(40, "Search what you have seen")]),
            hits: Hits::default(),
            scroll: 0.0,
            most: 0.0,
            line: String::new(),
            gambits: Vec::new(),
        }
    }
}

/// The gambits in the text of the player's own head in the raid menu.
pub fn gambits(lore: &[String]) -> Vec<&'static str> {
    const CIRCLED: [&str; 2] = ["Farsighted", "Myopic"];
    CIRCLED.into_iter().filter(|name| lore.iter().any(|line| line.contains(name) && line.contains("Gambit"))).collect()
}

const RAID_MENU: &str = "\u{CFFE1}\u{E00C}";
const HEADS: std::ops::Range<usize> = 18..22;

impl Panel {
    /// Whether our screen covers the menu.
    pub fn covers(&self, host: &dyn ClientHost) -> bool {
        !self.original && self.wanted(host).is_some()
    }

    fn wanted(&self, host: &dyn ClientHost) -> Option<Which> {
        self.which.filter(|which| self.menu.is_some() && host.screen_menu() == self.menu && on(host, which.setting()))
    }

    /// Reads the open menu.
    pub fn read(&mut self, host: &dyn ClientHost, title: &str, stacks: Vec<Option<ItemStack>>, own: &str, now: u32) {
        let menu = host.screen_menu();
        let which = which(title);
        let lore = |stack: &ItemStack| stack.lore(host).iter().map(styled::coded).collect::<Vec<_>>();
        if title.contains(RAID_MENU) {
            let mine = |stack: &&ItemStack| stack.display_name_plain(host).is_some_and(|name| clean(&name).ends_with(own) && !own.is_empty());
            if let Some(head) = stacks.iter().take(HEADS.end).skip(HEADS.start).flatten().find(mine) {
                self.gambits = gambits(&lore(head));
            }
        }
        if menu != self.menu || which != self.which || title != self.title {
            if which != self.which || title != self.title || now > self.turned {
                self.clear();
                self.form.set(0, "");
                self.original = false;
                self.picked = None;
                self.line.clear();
                self.level = SHIP_ZOOM;
                self.view.rect = [0.0; 4];
            }
            self.form.widgets.set_focus(host, None);
            (self.menu, self.which, self.title, self.stacks) = (menu, which, title.to_owned(), Vec::new());
        }
        let Some(which) = which.filter(|_| std::mem::take(&mut self.reread) || stacks != self.stacks) else { return };
        let name = |slot: usize| stacks.get(slot)?.as_ref()?.display_name(host).map(|name| styled::coded(&name));
        self.names = (0..stacks.len()).map(|slot| name(slot).unwrap_or_default()).collect();
        let named = |slot: usize| self.names.get(slot).map(|name| plain(name)).unwrap_or_default();
        let turns = which.turns(title).unwrap_or_default();
        self.page = match which {
            Which::Results => page(&named(turns[0]), &named(turns[1])).unwrap_or(self.next),
            _ => 1,
        };
        self.next = self.page;
        let read: Vec<Entry> = (stacks.iter().enumerate().take(SLOTS))
            .filter(|(slot, _)| which != Which::Results || !beside(title, *slot))
            .filter_map(|(slot, stack)| Some(Entry { page: self.page, colour: styled::first(&stack.as_ref()?.display_name(host)?), ..entry(which, slot, &self.names[slot], &lore(stack.as_ref()?))? }))
            .collect();
        if which == Which::Book {
            self.quests.extend(read.iter().filter_map(|entry| Some((entry.name.clone(), startable(&entry.text)?))));
        }
        match which {
            Which::Log => {
                for entry in read {
                    if !self.seen.values().any(|old| old.name == entry.name && old.text == entry.text) {
                        let next = self.seen.len();
                        self.seen.insert((1, next), entry);
                    }
                }
            }
            _ => {
                let page = self.page;
                self.seen.retain(|(old, _), _| *old != page && which == Which::Results);
                self.seen.extend(read.into_iter().map(|entry| ((page, entry.slot), entry)));
            }
        }
        self.buttons = which.buttons().iter().map(|(slot, label, right)| (*slot, (*label).to_owned(), *right)).collect();
        if which == Which::Results {
            for slot in (0..SLOTS).filter(|slot| beside(title, *slot) && !turns.contains(slot)) {
                let label = clean(&named(slot));
                if !label.is_empty() && self.buttons.iter().all(|(_, other, _)| *other != label) {
                    self.buttons.push((slot, label, true));
                }
            }
            self.buttons.extend([(turns[0], "<".to_owned(), false), (turns[1], ">".to_owned(), false)]);
        }
        let options = self.buttons.iter().filter(|(.., right)| *right);
        self.options = options.filter_map(|(slot, ..)| Some((*slot, chosen(&lore(stacks.get(*slot)?.as_ref()?))?))).collect();
        self.stacks = stacks;
    }

    fn clear(&mut self) {
        self.seen.clear();
        self.scroll = 0.0;
        self.next = 1;
    }

    /// The click the player asked for, made outside of drawing.
    pub fn tick(&mut self, host: &mut dyn ClientHost) {
        if let Some((slot, button)) = self.click.take()
            && let Some(menu) = self.menu
            && self.stacks.get(slot).is_some_and(Option::is_some)
        {
            let _ = menu.click(host, &[MenuClick::Pickup { slot: Some(slot), button }]);
        }
    }

    fn found(&self) -> Vec<&Entry> {
        let typed = self.form.value(0).trim().to_lowercase();
        let fits = |entry: &&Entry| typed.split(' ').all(|word| entry.words.contains(word));
        let mut out: Vec<&Entry> = self.seen.values().filter(fits).collect();
        if self.cheap && self.which == Some(Which::Results) {
            out.sort_by_key(|entry| if entry.price == 0 { u64::MAX } else { entry.price });
        } else {
            out.sort_by_key(|entry| entry.page != self.page);
        }
        out
    }

    pub fn draw(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, screen: &ScreenView<'_>, seen: &mut Seen, at: Option<([f64; 3], f32)>, gui_scale: f32) {
        self.hits.clear();
        let Some(which) = self.wanted(host) else { return };
        let mouse = screen.mouse;
        if self.original {
            self.hits.button(draw, [4.0, 4.0, 90.0, 16.0], "Mod's screen", Do::Swap, mouse, true);
            return;
        }
        let [width, height] = draw.size();
        let wide = (width - 16.0).min(if which == Which::Ships { 700.0 } else { 440.0 });
        let area = [((width - wide) / 2.0).round(), 8.0, wide, height - 16.0];
        let [x, y, w, h] = area;
        draw.fill([0.0, 0.0, width, height], 0xD000_0000);
        draw.fill([x - 1.0, y - 1.0, w + 2.0, h + 2.0], 0xFF5A_6472);
        draw.fill(area, BACK);
        self.hits.button(draw, [x + w - 62.0, y + 3.0, 58.0, 16.0], "Original", Do::Swap, mouse, true);
        let title = match which {
            Which::Ships => "V.S.S. Seaskipper".to_owned(),
            Which::Book => "Content Book".to_owned(),
            Which::Results => "Trade Market".to_owned(),
            _ => clean(&self.title),
        };
        draw.text(&title, [x + 6.0, y + 7.0], GOLD, true);
        if which == Which::Ships {
            self.draw_ships(host, draw, [x + 4.0, y + 22.0, w - 8.0, h - 26.0], mouse, seen, at, gui_scale);
            return;
        }
        let after = x + 12.0 + draw.text_width(&title);
        self.form.place(0, [after, y + 3.0, (x + w - 68.0 - after).clamp(20.0, 170.0), 16.0]);
        self.form.draw(draw, host, mouse);
        let (mut tip, top) = self.draw_buttons(draw, which, [x + 4.0, y + 22.0, w - 8.0], mouse);
        let body = [x + 4.0, top, w - 8.0, y + h - 14.0 - top];
        let rows = self.draw_rows(draw, which, body, mouse);
        tip = tip.or(rows);
        let count = format!("{} seen{}", self.seen.len(), if which == Which::Results { format!(", page {}", self.page) } else { String::new() });
        draw.text(if self.line.is_empty() { &count } else { &self.line }, [x + 6.0, y + h - 11.0], GREY, true);
        if let Some(stack) = tip.and_then(|slot| self.stacks.get(slot)?.as_ref()) {
            let mut sheet = Sheet::of(host, stack, "");
            if rows.is_some() && which == Which::Book {
                sheet.hint(host, "Right-Click To Open The Wiki");
            }
            tooltip::draw_beside(draw, sheet, mouse, [width, height]);
        }
    }

    /// Gives the slot of the button under the mouse and where the buttons end.
    fn draw_buttons(&mut self, draw: &mut dyn DrawContext, which: Which, [x, y, wide]: [f32; 3], mouse: [f32; 2]) -> (Option<usize>, f32) {
        const ROW: f32 = 18.0;
        let (mut left, mut top) = (x, y);
        let mut under = None;
        for (slot, label, right) in &self.buttons {
            let there = self.stacks.get(*slot).is_some_and(Option::is_some);
            let label = match (right, there) {
                (true, true) => self.options.get(slot).map_or(label.clone(), |on| format!("{label}: {on}")),
                _ => label.clone(),
            };
            let size = draw.text_width(&label) + 8.0;
            if left > x && left + size > x + wide {
                (left, top) = (x, top + ROW);
            }
            let rect = [left, top, size, 16.0];
            self.hits.button(draw, rect, &label, Do::Slot(*slot, *right), mouse, there);
            if there && inside(rect, mouse) {
                under = Some(*slot);
            }
            left += rect[2] + 2.0;
        }
        if which == Which::Results {
            let label = if self.cheap { "Cheapest first" } else { "As listed" };
            let size = draw.text_width(label) + 8.0;
            if left + size > x + wide {
                top += ROW;
            }
            self.hits.button(draw, [x + wide - size, top, size, 16.0], label, Do::Cheap, mouse, true);
        }
        (under, top + ROW + 2.0)
    }

    /// Gives the slot of the entry under the mouse, when it is on the open page.
    fn draw_rows(&mut self, draw: &mut dyn DrawContext, which: Which, view: [f32; 4], mouse: [f32; 2]) -> Option<usize> {
        const DATE: f32 = 126.0;
        let [x, y, w, h] = view;
        let entries: Vec<Entry> = self.found().into_iter().cloned().collect();
        let texts: Vec<Vec<String>> = match which {
            Which::Log => entries.iter().map(|entry| wrapped(&entry.text, w - DATE - 10.0, &|text| draw.text_width(text))).collect(),
            Which::Book => entries.iter().map(|entry| vec![cut(&entry.text, w - 28.0, &|text| draw.text_width(text))]).collect(),
            _ => vec![Vec::new(); entries.len()],
        };
        let tall = |i: usize| match which {
            Which::Log => texts[i].len().max(1) as f32 * LINE + 4.0,
            Which::Book => TALL + 4.0,
            _ => TALL,
        };
        let whole: f32 = (0..entries.len()).map(tall).sum();
        self.most = (whole - h).max(0.0);
        self.scroll = self.scroll.clamp(0.0, self.most);
        if draw.push_clip(view).is_err() {
            return None;
        }
        let mut under = None;
        let mut top = y - self.scroll;
        for (i, entry) in entries.iter().enumerate() {
            let rect = [x, top, w, tall(i) - 1.0];
            top += tall(i);
            if top < y || rect[1] > y + h {
                continue;
            }
            let here = entry.page == self.page && which != Which::Log;
            let over = inside(rect, mouse) && inside(view, mouse);
            draw.fill(rect, if over { LIT } else { 0xFF1B_2029 });
            let line = rect[1] + 5.0;
            if which == Which::Log {
                draw.text(&entry.name, [x + 4.0, rect[1] + 2.0], GREY, true);
                for (n, text) in texts[i].iter().enumerate() {
                    draw.text(text, [x + DATE, rect[1] + 2.0 + n as f32 * LINE], entry.note, true);
                }
                continue;
            }
            if over && here {
                under = Some(entry.slot);
            }
            self.hits.within(view, rect, Do::Row(entry.page, entry.slot));
            if here && let Some(stack) = self.stacks.get(entry.slot).and_then(Option::as_ref) {
                let _ = draw.item_stack(stack, [x + 1.0, rect[1] + if which == Which::Book { 2.0 } else { 0.0 }], 16.0);
            }
            if which == Which::Book {
                draw.text(&entry.name, [x + 22.0, rect[1] + 1.0], entry.colour, true);
                draw.text(&texts[i][0], [x + 22.0, rect[1] + 11.0], entry.note, true);
                continue;
            }
            draw.text(&entry.name, [x + 22.0, line], if here { entry.colour } else { GREY }, true);
            let mut price = match (entry.price, entry.count) {
                (0, _) => String::new(),
                (price, ..=1) => market::counted(price),
                (price, count) => format!("{count} x {}", market::counted(price)),
            };
            if !here {
                price = format!("{price}  page {}", entry.page);
            }
            draw.text(&price, [x + w - 6.0 - draw.text_width(&price), line], GOLD, true);
        }
        let _ = draw.pop_clip();
        if self.most > 0.0 {
            let size = (h * h / whole).max(10.0);
            draw.fill([x + w - 2.0, y + (h - size) * self.scroll / self.most, 2.0, size], 0xFF80_8890);
        }
        under
    }

    fn price(&self, place: &str) -> Option<(usize, u64)> {
        self.seen.values().find(|entry| entry.name == place).map(|entry| (entry.slot, entry.price))
    }

    /// Wynncraft writes a pass in red while its quest isn't done.
    fn locked(&self, place: &str) -> bool {
        self.seen.values().any(|entry| entry.name == place && entry.colour == RED)
    }

    fn draw_ships(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], mouse: [f32; 2], seen: &mut Seen, at: Option<([f64; 3], f32)>, gui_scale: f32) {
        const LIST: f32 = 150.0;
        const FOOT: f32 = 18.0;
        let map = [x + LIST + 4.0, y, w - LIST - 4.0, h];
        if self.view.rect[2] == 0.0 {
            self.view.centre = at.map_or([0.0; 2], |(at, _)| [at[0], at[2]]);
        }
        self.view.rect = map;
        self.view.zoom = zoom_of(self.level, gui_scale);
        let here = at.and_then(|(at, _)| world::ships().iter().find(|ship| ship.contains([at[0], at[2]])));
        map::draw_ground(draw, &self.view, gui_scale, seen);
        let mut under = None;
        if draw.push_clip(map).is_ok() {
            for ship in world::ships() {
                let price = self.price(ship.name);
                let mine = here.is_some_and(|here| here.name == ship.name);
                if price.is_none() && !mine && !self.everywhere {
                    continue;
                }
                let [cx, cz] = ship.centre();
                let spot = self.view.to_screen(cx, cz);
                if self.routes && price.is_some() && let Some(from) = here {
                    let [fx, fz] = from.centre();
                    map::line(draw, self.view.to_screen(fx, fz), spot, 1.0, 0x90FF_FFFF);
                }
                let [west, north, east, south] = ship.rect.map(f64::from);
                let ([x0, y0], [x1, y1]) = (self.view.to_screen(west, north), self.view.to_screen(east, south));
                let picked = self.picked == Some(ship.name);
                let rgb = if mine { 0x55_FFFF } else if picked { 0xFF_D35C } else if self.locked(ship.name) { 0xFF_5555 } else if price.is_some() { 0x55_FF55 } else { 0x90_9090 };
                draw.fill([x0, y0, x1 - x0, y1 - y0], 0x3000_0000 | rgb);
                for edge in [[x0, y0, x1 - x0, 1.0], [x0, y1, x1 - x0, 1.0], [x0, y0, 1.0, y1 - y0], [x1, y0, 1.0, y1 - y0]] {
                    draw.fill(edge, 0xFF00_0000 | rgb);
                }
                let mut paint = Paint::new();
                paint.icon(world::icon("seaskipper"), spot, 1.0, 0.0, if price.is_some() || mine { WHITE } else { 0x80FF_FFFF });
                paint.draw(draw);
                outlined(draw, ship.name, [spot[0], spot[1] + 13.0], 1.0, rgb, 1.0);
                if price.is_some() {
                    self.hits.within(map, [spot[0] - 9.0, spot[1] - 9.0, 18.0, 18.0], Do::Ship(ship.name));
                }
                if inside([spot[0] - 9.0, spot[1] - 9.0, 18.0, 18.0], mouse) && inside(map, mouse) {
                    under = Some((ship, price));
                }
            }
            if let Some((at, yaw)) = at {
                map::draw_pointer(host, draw, &self.view, at, yaw);
            }
            let _ = draw.pop_clip();
        }
        let mut entries: Vec<(&'static Ship, u64)> = world::ships().iter().filter_map(|ship| Some((ship, self.price(ship.name)?.1))).collect();
        entries.sort_by_key(|(ship, price)| (*price, ship.name));
        let list = [x, y, LIST, h - FOOT * 2.0 - 2.0];
        self.most = (entries.len() as f32 * TALL - list[3]).max(0.0);
        self.scroll = self.scroll.clamp(0.0, self.most);
        if entries.is_empty() {
            draw.text("No passes to see here", [x + 4.0, y + 4.0], GREY, true);
        }
        if draw.push_clip(list).is_ok() {
            for (i, (ship, price)) in entries.iter().enumerate() {
                let rect = [x, y + i as f32 * TALL - self.scroll, LIST, TALL - 1.0];
                let picked = self.picked == Some(ship.name);
                draw.fill(rect, if picked || inside(rect, mouse) && inside(list, mouse) { LIT } else { 0xFF1B_2029 });
                draw.text(ship.name, [x + 4.0, rect[1] + 5.0], if picked { GOLD } else if self.locked(ship.name) { RED } else { WHITE }, true);
                let price = if *price == 0 { "free".to_owned() } else { format!("{price}e") };
                draw.text(&price, [x + LIST - 4.0 - draw.text_width(&price), rect[1] + 5.0], GREEN | 0xFF00_0000, true);
                self.hits.within(list, rect, Do::Ship(ship.name));
            }
            let _ = draw.pop_clip();
        }
        let foot = y + h - FOOT * 2.0;
        self.hits.button(draw, [x, foot, LIST, 16.0], &self.picked.map_or("Choose a place".to_owned(), |place| format!("Go to {place}")), Do::Buy, mouse, self.picked.is_some());
        let boat = self.names.iter().position(|name| clean(&plain(name)) == "Boat");
        self.hits.button(draw, [x, foot + FOOT, 48.0, 16.0], "Boat", Do::Slot(boat.unwrap_or(0), false), mouse, boat.is_some());
        self.hits.button(draw, [x + 50.0, foot + FOOT, 49.0, 16.0], if self.routes { "- Routes" } else { "+ Routes" }, Do::Routes, mouse, true);
        self.hits.button(draw, [x + 101.0, foot + FOOT, 49.0, 16.0], if self.everywhere { "- All" } else { "+ All" }, Do::Everywhere, mouse, true);
        if let Some((ship, price)) = under {
            let cost = price.map_or("not from here".to_owned(), |(_, price)| format!("{price} emeralds{}", if self.locked(ship.name) { ", locked" } else { "" }));
            outlined(draw, &format!("{}, Lv. {}, {cost}", ship.name, ship.level), [map[0] + map[2] / 2.0, map[1] + 9.0], 1.0, 0xFF_FFFF, 1.0);
        }
    }

    /// Whether the press was meant for our screen.
    pub fn pressed(&mut self, host: &dyn ClientHost, at: [f32; 2], button: i32, modifiers: u32, now: u32) -> bool {
        const KEPT: u32 = 60;
        if self.wanted(host).is_none() {
            return false;
        }
        let action = self.hits.at(at);
        if self.original {
            self.original = action != Some(Do::Swap);
            return action == Some(Do::Swap);
        }
        if inside(self.form.rect(0), at) && self.which != Some(Which::Ships) {
            let _ = self.form.widgets.mouse_pressed(host, at, button, modifiers);
            return true;
        }
        self.form.widgets.set_focus(host, None);
        let with = if button == RIGHT { MouseButton::Right } else { MouseButton::Left };
        self.line.clear();
        match action {
            Some(Do::Slot(slot, right)) => {
                let turns = self.which.and_then(|which| which.turns(&self.title)).unwrap_or_default();
                if turns.contains(&slot) {
                    self.turned = now + KEPT;
                    self.next = if slot == turns[1] { self.page + 1 } else { self.page.saturating_sub(1).max(1) };
                } else {
                    self.clear();
                    // What is still in the menu is read again even if the server changes nothing.
                    self.reread = true;
                }
                self.click = Some((slot, if right { with } else { MouseButton::Left }));
            }
            Some(Do::Row(..)) if self.which == Some(Which::Book) && button == RIGHT && modifiers & SHIFT != 0 => {
                self.line = "To fast travel, press Original first".to_owned();
            }
            Some(Do::Row(_, slot)) if self.which == Some(Which::Book) && button == RIGHT => {
                let named = self.seen.values().find(|entry| entry.slot == slot);
                if !named.is_some_and(|entry| host.open_url(&wiki(&entry.name, &entry.text))) {
                    self.line = "The wiki can't be opened right now".to_owned();
                }
            }
            Some(Do::Row(page, slot)) if page == self.page => self.click = Some((slot, with)),
            Some(Do::Row(page, _)) => self.line = format!("That one is on page {page}: turn there first"),
            Some(Do::Ship(place)) if self.picked == Some(place) => self.buy(place),
            Some(Do::Ship(place)) => {
                self.picked = Some(place);
                if let Some(ship) = world::ships().iter().find(|ship| ship.name == place) {
                    self.view.centre = ship.centre();
                }
            }
            Some(Do::Buy) => {
                if let Some(place) = self.picked {
                    self.buy(place);
                }
            }
            Some(Do::Cheap) => self.cheap = !self.cheap,
            Some(Do::Routes) => self.routes = !self.routes,
            Some(Do::Everywhere) => self.everywhere = !self.everywhere,
            Some(Do::Swap) => self.original = true,
            None => self.dragging = self.which == Some(Which::Ships) && inside(self.view.rect, at),
        }
        true
    }

    fn buy(&mut self, place: &str) {
        self.click = self.price(place).map(|(slot, _)| (slot, MouseButton::Left));
    }

    pub fn released(&mut self, host: &dyn ClientHost) -> bool {
        self.dragging = false;
        self.covers(host)
    }

    pub fn dragged(&mut self, host: &dyn ClientHost, by: [f32; 2]) -> bool {
        if self.dragging {
            self.view.drag(by);
        }
        self.covers(host)
    }

    pub fn scrolled(&mut self, host: &dyn ClientHost, at: [f32; 2], steps: f64, gui_scale: f32) -> bool {
        const FAST: f32 = 24.0;
        if !self.covers(host) {
            return false;
        }
        if self.which == Some(Which::Ships) && inside(self.view.rect, at) {
            self.level = (self.level + 2.0 * steps as f32).clamp(1.0, 100.0);
            self.view.zoom_at(at, zoom_of(self.level, gui_scale));
            return true;
        }
        let end = if steps < 0.0 { self.scroll >= self.most } else { self.scroll <= 0.0 };
        if let (true, Some(Which::Book)) = (end, self.which) {
            self.click = Some((if steps < 0.0 { 69 } else { 65 }, MouseButton::Left));
        }
        self.scroll = (self.scroll - steps as f32 * FAST).clamp(0.0, self.most);
        true
    }

    /// Whether the key must not reach the menu below, where it could move an item.
    pub fn key(&mut self, host: &dyn ClientHost, key: &str, modifiers: u32, closes: bool) -> bool {
        const ESCAPE: &str = "key.keyboard.escape";
        if !self.covers(host) {
            return false;
        }
        if self.form.widgets.focused().is_some() {
            if key == ESCAPE {
                return false;
            }
            if let Outcome::Submitted(_) = self.form.widgets.key_pressed(host, key, modifiers) {
                self.form.widgets.set_focus(host, None);
            }
            self.scroll = 0.0;
            return true;
        }
        key != ESCAPE && !closes
    }

    pub fn typed(&mut self, host: &dyn ClientHost, c: char) -> bool {
        self.covers(host) && {
            let _ = self.form.widgets.char_typed(host, c);
            self.scroll = 0.0;
            true
        }
    }
}

/// Whether a quest of the content book can be started or goes on. None for other activities.
fn startable(text: &str) -> Option<bool> {
    let (kind, status) = text.split_once(", ")?;
    matches!(kind, "Quest" | "Mini-Quest" | "Storyline Quest").then(|| status.starts_with("Currently ") || status.starts_with("Can be "))
}

/// The page of an activity. The wiki follows its own redirects. Mini-quests share one page.
fn wiki(name: &str, kind: &str) -> String {
    let page = if kind.starts_with("Mini-Quest") {
        let post = if name.starts_with("Gather") { "Gathering" } else { "Slaying" };
        format!("Quests#{post}_Posts")
    } else {
        let safe = |byte: u8| byte.is_ascii_alphanumeric() || b"-_.()".contains(&byte);
        name.replace(' ', "_").bytes().map(|byte| if safe(byte) { char::from(byte).to_string() } else { format!("%{byte:02X}") }).collect()
    };
    format!("https://wynncraft.wiki.gg/wiki/{page}")
}

fn cut(text: &str, wide: f32, width: &dyn Fn(&str) -> f32) -> String {
    if width(text) <= wide {
        return text.to_owned();
    }
    let mut short = text.to_owned();
    while !short.is_empty() && width(&format!("{short}...")) > wide {
        short.pop();
    }
    short + "..."
}

fn wrapped(text: &str, wide: f32, width: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match out.last_mut() {
            Some(line) if width(&format!("{line} {word}")) <= wide => {
                line.push(' ');
                line.push_str(word);
            }
            _ => out.push(word.to_owned()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menus_are_known_by_title() {
        assert_eq!(which("V.S.S. Seaskipper"), Some(Which::Ships));
        assert_eq!(which("Avicia's Log: Public Bank"), Some(Which::Log));
        assert_eq!(which("Search Results"), Some(Which::Results));
        assert_eq!(which("\u{CFFE8}\u{E011}"), Some(Which::Results));
        assert_eq!(which("\u{CFFEE}\u{E004}"), Some(Which::Book));
        assert_eq!((which("Loot Chest"), which("Quest Log: a")), (None, None));
    }

    #[test]
    fn items_become_entries() {
        let lore = |lines: &[&str]| lines.iter().map(|l| (*l).to_owned()).collect::<Vec<_>>();
        let ship = entry(Which::Ships, 3, "§bSelchar§b Pass §7for §b24²", &[]).unwrap();
        assert_eq!((ship.name.as_str(), ship.price, ship.slot), ("Selchar", 24, 3));
        let log = entry(Which::Log, 9, "§33 days ago §8(12/21/26 08:15 PM EST)", &lore(&["", "§bSalted§7 joined", "§7the guild", ""])).unwrap();
        assert_eq!((log.name.as_str(), log.text.as_str()), ("12/21/26 08:15 PM EST", "Salted joined the guild"));
        assert_eq!(entry(Which::Log, 2, "§bGeneral", &lore(&["§7Events"])), None);
        let book = entry(Which::Book, 0, "§eKing's Recruit §7[Quest]", &lore(&["§7§aCan be started", " ", "§7Slaying Post §3[Combat Lv. 50]§7 at", "§a✔À§7 Combat Lv. Min: 1", "§7Distance: §aNear", "§dRewards:"])).unwrap();
        assert_eq!((book.name.as_str(), book.text.as_str()), ("King's Recruit", "Quest, Can be started, Lv. 1, Near"));
        assert_eq!(book.note, 0xFF55_FF55);
        let event = entry(Which::Book, 0, "§7§rAmbush §7[World Event]", &lore(&["§bOlux Swamp", "§7§aEvent has started", "§a✔À§7 Recommended Combat Lv: 56"])).unwrap();
        assert_eq!((event.text.as_str(), event.note), ("World Event, Event has started, Lv. 56", 0xFF55_FF55));
        assert_eq!((beside(MARKET, 44), beside(MARKET, 45), beside("Search Results", 7)), (false, true, true));
    }

    #[test]
    fn pages_and_options_are_read() {
        assert_eq!((page("", "Page 2 >>>"), page("Page 2 <<<", "Page 4 >>>"), page("", "Next Page")), (Some(1), Some(3), None));
        let lore = ["§7Pick one", "§7- §8Quests", "§f- §7Caves"].map(str::to_owned);
        assert_eq!(chosen(&lore).as_deref(), Some("Caves"));
    }

    #[test]
    fn wiki_pages_are_named() {
        assert_eq!(wiki("King's Recruit", "Quest, x"), "https://wynncraft.wiki.gg/wiki/King%27s_Recruit");
        assert_eq!(wiki("Slay Slimes", "Mini-Quest, x"), "https://wynncraft.wiki.gg/wiki/Quests#Slaying_Posts");
    }

    #[test]
    fn text_is_wrapped_between_words() {
        assert_eq!(wrapped("aa bb cc", 5.0, &|text| text.len() as f32), ["aa bb", "cc"]);
    }

    #[test]
    fn only_gambits_with_a_reach_count() {
        let lore = ["§a- §7Myopic's Gambit", "§a- §7Glutton's Gambit"].map(str::to_owned);
        assert_eq!(gambits(&lore), ["Myopic"]);
    }

    #[test]
    fn ships_have_places() {
        assert!(world::ships().len() > 15 && world::ships().iter().all(|ship| ship.contains(ship.centre())));
    }

    #[test]
    fn the_book_tells_which_quests_can_be_started() {
        assert_eq!(startable("Quest, Can be started, Lv. 1"), Some(true));
        assert_eq!(startable("Mini-Quest, Currently in progress"), Some(true));
        assert_eq!(startable("Quest, Cannot be started, Lv. 90"), Some(false));
        assert_eq!(startable("Quest, Already completed"), Some(false));
        assert_eq!(startable("Cave, Can be explored"), None);
    }
}
