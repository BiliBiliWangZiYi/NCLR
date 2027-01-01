//! `client/NewKeyBindsScreen`, `NewKeyBindsList`, `FreeKeysList`, `api/SortOrder`, `api/DisplayMode`
//! and Searchables' `AutoCompletingEditBox` around the box.

use std::cmp::Ordering;

use mod_api::text::TextStyle;
use mod_api::{ClientHost, CursorShape, DrawContext, RegisteredKeyBind, Text};
use searchables::{AutoComplete, Completion, Highlighter, SearchableComponent, SearchableType, Style};

use crate::gfx::{Cx, Dim, Gfx, KeyEvent, MouseEvent, styled};
use crate::widgets::{Button, EditBox};

const WHITE: u32 = 0xFFFF_FFFF;
const YELLOW: u32 = 0xFFFF_FF00;
const ITEM: i32 = 20;
const ROW_WIDTH: i32 = 340;
const HEADER: i32 = 48;
const FOOTER: i32 = 56;
const UNBOUND: &str = "key.keyboard.unknown";
const CATEGORIES: [&str; 8] =
    ["movement", "misc", "multiplayer", "gameplay", "inventory", "creative", "spectator", "debug"];

/// `InputConstants`: every named key with its SDL code, as `getValue` gives it in 26.3.
pub const KEYS: &[(&str, u32)] = &[
    ("key.keyboard.a", 4), ("key.keyboard.b", 5), ("key.keyboard.c", 6), ("key.keyboard.d", 7),
    ("key.keyboard.e", 8), ("key.keyboard.f", 9), ("key.keyboard.g", 10), ("key.keyboard.h", 11),
    ("key.keyboard.i", 12), ("key.keyboard.j", 13), ("key.keyboard.k", 14), ("key.keyboard.l", 15),
    ("key.keyboard.m", 16), ("key.keyboard.n", 17), ("key.keyboard.o", 18), ("key.keyboard.p", 19),
    ("key.keyboard.q", 20), ("key.keyboard.r", 21), ("key.keyboard.s", 22), ("key.keyboard.t", 23),
    ("key.keyboard.u", 24), ("key.keyboard.v", 25), ("key.keyboard.w", 26), ("key.keyboard.x", 27),
    ("key.keyboard.y", 28), ("key.keyboard.z", 29), ("key.keyboard.1", 30), ("key.keyboard.2", 31),
    ("key.keyboard.3", 32), ("key.keyboard.4", 33), ("key.keyboard.5", 34), ("key.keyboard.6", 35),
    ("key.keyboard.7", 36), ("key.keyboard.8", 37), ("key.keyboard.9", 38), ("key.keyboard.0", 39),
    ("key.keyboard.enter", 40), ("key.keyboard.escape", 41), ("key.keyboard.backspace", 42),
    ("key.keyboard.tab", 43), ("key.keyboard.space", 44), ("key.keyboard.minus", 45),
    ("key.keyboard.equal", 46), ("key.keyboard.left.bracket", 47), ("key.keyboard.right.bracket", 48),
    ("key.keyboard.backslash", 49), ("key.keyboard.semicolon", 51), ("key.keyboard.apostrophe", 52),
    ("key.keyboard.grave.accent", 53), ("key.keyboard.comma", 54), ("key.keyboard.period", 55),
    ("key.keyboard.slash", 56), ("key.keyboard.caps.lock", 57), ("key.keyboard.f1", 58),
    ("key.keyboard.f2", 59), ("key.keyboard.f3", 60), ("key.keyboard.f4", 61), ("key.keyboard.f5", 62),
    ("key.keyboard.f6", 63), ("key.keyboard.f7", 64), ("key.keyboard.f8", 65), ("key.keyboard.f9", 66),
    ("key.keyboard.f10", 67), ("key.keyboard.f11", 68), ("key.keyboard.f12", 69),
    ("key.keyboard.print.screen", 70), ("key.keyboard.scroll.lock", 71), ("key.keyboard.pause", 72),
    ("key.keyboard.insert", 73), ("key.keyboard.home", 74), ("key.keyboard.page.up", 75),
    ("key.keyboard.delete", 76), ("key.keyboard.end", 77), ("key.keyboard.page.down", 78),
    ("key.keyboard.right", 79), ("key.keyboard.left", 80), ("key.keyboard.down", 81),
    ("key.keyboard.up", 82), ("key.keyboard.num.lock", 83), ("key.keyboard.keypad.divide", 84),
    ("key.keyboard.keypad.multiply", 85), ("key.keyboard.keypad.subtract", 86),
    ("key.keyboard.keypad.add", 87), ("key.keyboard.keypad.enter", 88), ("key.keyboard.keypad.1", 89),
    ("key.keyboard.keypad.2", 90), ("key.keyboard.keypad.3", 91), ("key.keyboard.keypad.4", 92),
    ("key.keyboard.keypad.5", 93), ("key.keyboard.keypad.6", 94), ("key.keyboard.keypad.7", 95),
    ("key.keyboard.keypad.8", 96), ("key.keyboard.keypad.9", 97), ("key.keyboard.keypad.0", 98),
    ("key.keyboard.keypad.period", 99), ("key.keyboard.menu", 101), ("key.keyboard.keypad.equal", 103),
    ("key.keyboard.f13", 104), ("key.keyboard.f14", 105), ("key.keyboard.f15", 106),
    ("key.keyboard.f16", 107), ("key.keyboard.f17", 108), ("key.keyboard.f18", 109),
    ("key.keyboard.f19", 110), ("key.keyboard.f20", 111), ("key.keyboard.f21", 112),
    ("key.keyboard.f22", 113), ("key.keyboard.f23", 114), ("key.keyboard.f24", 115),
    ("key.keyboard.help", 117), ("key.keyboard.select", 119), ("key.keyboard.again", 121),
    ("key.keyboard.undo", 122), ("key.keyboard.cut", 123), ("key.keyboard.copy", 124),
    ("key.keyboard.paste", 125), ("key.keyboard.find", 126), ("key.keyboard.keypad.comma", 133),
    ("key.keyboard.international1", 135), ("key.keyboard.international3", 137),
    ("key.keyboard.lang1", 144), ("key.keyboard.lang2", 145), ("key.keyboard.lang3", 146),
    ("key.keyboard.lang4", 147), ("key.keyboard.lang5", 148),
    ("key.keyboard.keypad.left.parenthesis", 182), ("key.keyboard.keypad.right.parenthesis", 183),
    ("key.keyboard.keypad.backspace", 187), ("key.keyboard.keypad.hash", 204),
    ("key.keyboard.keypad.memory.store", 208), ("key.keyboard.keypad.memory.recall", 209),
    ("key.keyboard.keypad.memory.clear", 210), ("key.keyboard.keypad.memory.add", 211),
    ("key.keyboard.keypad.memory.subtract", 212), ("key.keyboard.keypad.clear", 216),
    ("key.keyboard.keypad.clear.entry", 217), ("key.keyboard.left.control", 224),
    ("key.keyboard.left.shift", 225), ("key.keyboard.left.alt", 226), ("key.keyboard.left.win", 227),
    ("key.keyboard.right.control", 228), ("key.keyboard.right.shift", 229),
    ("key.keyboard.right.alt", 230), ("key.keyboard.right.win", 231),
    ("key.mouse.left", 1), ("key.mouse.middle", 2), ("key.mouse.right", 3), ("key.mouse.4", 4),
    ("key.mouse.5", 5),
];

fn value_of(key: &str) -> Option<u32> {
    KEYS.iter().find(|k| k.0 == key).map(|k| k.1)
}

/// The names of the keys as Controls shows them, which only the game knows.
pub type Names = Vec<(String, String)>;

struct Binding {
    info: RegisteredKeyBind,
    /// The index of its category among [`Screen::categories`].
    category: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    Category(usize),
    Key(usize),
    Header,
    Input(usize),
}

/// What Searchables asks of an entry.
struct Data {
    category: Option<String>,
    key: Option<String>,
    name: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    None,
    Az,
    Za,
    KeyAz,
    KeyZa,
}

impl Sort {
    fn cycle(self) -> Self {
        match self {
            Self::None => Self::Az,
            Self::Az => Self::Za,
            Self::Za => Self::KeyAz,
            Self::KeyAz => Self::KeyZa,
            Self::KeyZa => Self::None,
        }
    }

    fn display(self) -> Text {
        let key = match self {
            Self::None => "options.sortNone",
            Self::Az => "options.sortAZ",
            Self::Za => "options.sortZA",
            Self::KeyAz => "options.sortKeyAZ",
            Self::KeyZa => "options.sortKeyZA",
        };
        tr("options.sort").append(Text::literal(": ")).append(tr(key))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Display {
    All,
    Unbound,
    Conflicting,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus {
    None,
    Search,
    Free,
    Sort,
    ShowNone,
    Conflicting,
    Reset,
    Done,
    Change(usize),
    ResetKey(usize),
}

/// A rebinding to hand to the game.
pub struct Change {
    pub owner: String,
    pub id: String,
    pub key: String,
    pub modifiers: u32,
}

pub struct Screen {
    names: Names,
    bindings: Vec<Binding>,
    /// Their translated labels.
    categories: Vec<String>,
    keys_list: Vec<Entry>,
    free_list: Vec<Entry>,
    shown: Vec<Entry>,
    show_free: bool,
    scroll: f64,
    search: EditBox,
    ty: SearchableType<Data>,
    completion: Completion,
    highlighter: Highlighter,
    complete: AutoComplete,
    display: Display,
    sort: Sort,
    confirm_reset: bool,
    selected: Option<usize>,
    focus: Focus,
    dragging_bar: Option<f64>,
    buttons: [Button; 6],
    width: i32,
    height: i32,
    mouse: [f64; 2],
    pub changes: Vec<Change>,
    pub done: bool,
    started: bool,
}

const FREE: usize = 0;
const SORT: usize = 1;
const NONE: usize = 2;
const CONFLICTING: usize = 3;
const RESET: usize = 4;
const DONE: usize = 5;

fn tr(key: &str) -> Text {
    Text::translate(key, vec![])
}

fn searchable() -> SearchableType<Data> {
    SearchableType::default()
        .component(SearchableComponent::new("category", |d: &Data| d.category.clone()))
        .component(SearchableComponent::new("key", |d: &Data| d.key.clone()))
        .default_component(SearchableComponent::new("name", |d: &Data| d.name.clone()))
}

impl Screen {
    pub fn new(host: &dyn ClientHost, names: Names) -> Self {
        let mut cx = Cx { host, width: 0, height: 0 };
        let infos = host.all_keybinds();
        // `KeyMapping.Category.SORT_ORDER`: vanilla's, then the others as they registered.
        let mut categories: Vec<String> = CATEGORIES
            .iter()
            .map(|c| cx.string(&tr(&format!("key.category.minecraft.{c}"))))
            .collect();
        let bindings: Vec<Binding> = infos
            .into_iter()
            .map(|info| {
                let label = if info.category.is_empty() { info.owner_title.clone() } else { info.category.clone() };
                let category = categories.iter().position(|c| *c == label).unwrap_or_else(|| {
                    categories.push(label.clone());
                    categories.len() - 1
                });
                Binding { info, category }
            })
            .collect();
        // `Arrays.sort(keyMappings)`
        let mut order: Vec<usize> = (0..bindings.len()).collect();
        order.sort_by(|&a, &b| {
            let (a, b) = (&bindings[a], &bindings[b]);
            a.category.cmp(&b.category).then_with(|| a.info.label.cmp(&b.info.label))
        });
        let mut keys_list = Vec::new();
        let mut last = None;
        for i in order {
            let category = bindings[i].category;
            if last != Some(category) {
                last = Some(category);
                keys_list.push(Entry::Category(category));
            }
            keys_list.push(Entry::Key(i));
        }
        cx.width = 0;
        let mut search = EditBox::new("", ROW_WIDTH, 20);
        search.set_focused(&cx, true);
        let mut buttons: [Button; 6] = Default::default();
        for (i, width) in [74, 74, 74, 74, 150, 150].into_iter().enumerate() {
            buttons[i] = Button::new(width);
        }
        let mut screen = Screen {
            names,
            bindings,
            categories,
            shown: keys_list.clone(),
            keys_list,
            free_list: Vec::new(),
            show_free: false,
            scroll: 0.0,
            search,
            ty: searchable(),
            completion: Completion::default(),
            highlighter: Highlighter::default(),
            complete: AutoComplete::new(0, 42, ROW_WIDTH, 11),
            display: Display::All,
            sort: Sort::None,
            confirm_reset: false,
            selected: None,
            focus: Focus::Search,
            dragging_bar: None,
            buttons,
            width: 0,
            height: 0,
            mouse: [-1.0, -1.0],
            changes: Vec::new(),
            done: false,
            started: false,
        };
        // `search.autoComplete().accept("")`
        screen.suggest(&cx, "", 0);
        screen.started = true;
        screen
    }

    fn key_name(&self, cx: &Cx, key: &str) -> String {
        if key == UNBOUND {
            return cx.string(&tr("key.keyboard.unknown"));
        }
        self.names
            .iter()
            .find(|n| n.0 == key)
            .map(|n| n.1.clone())
            .unwrap_or_else(|| cx.string(&tr(key)))
    }

    /// `KeyMapping.getTranslatedKeyMessage`, with Horizon's modifiers in front.
    fn key_message(&self, cx: &Cx, info: &RegisteredKeyBind) -> String {
        let mut out = String::new();
        if info.key != UNBOUND {
            for (bit, name) in [(1, "key.keyboard.left.shift"), (2, "key.keyboard.left.control"), (4, "key.keyboard.left.alt")] {
                if info.modifiers & bit != 0 {
                    out += &self.key_name(cx, name);
                    out += " + ";
                }
            }
        }
        out + &self.key_name(cx, &info.key)
    }

    fn is_default(info: &RegisteredKeyBind) -> bool {
        info.key == info.default_key && info.modifiers == info.default_modifiers
    }

    fn can_reset(&self) -> bool {
        self.bindings.iter().any(|b| !Self::is_default(&b.info))
    }

    /// The other mappings bound to the same key.
    fn collisions(&self, i: usize) -> Vec<&str> {
        let own = &self.bindings[i].info;
        if own.key == UNBOUND {
            return Vec::new();
        }
        let own_default = Self::is_default(own);
        self.bindings
            .iter()
            .enumerate()
            .filter(|(j, b)| {
                let other = &b.info;
                *j != i
                    && other.key == own.key
                    && other.modifiers == own.modifiers
                    && !(own_default && Self::is_default(other))
            })
            .map(|(_, b)| b.info.label.as_str())
            .collect()
    }

    fn data(&self, cx: &Cx, entry: Entry) -> Data {
        match entry {
            Entry::Category(c) => Data { category: Some(self.categories[c].clone()), key: None, name: None },
            Entry::Key(i) => {
                let b = &self.bindings[i];
                Data {
                    category: Some(self.categories[b.category].clone()),
                    key: (b.info.key != UNBOUND).then(|| self.key_message(cx, &b.info)),
                    name: Some(b.info.label.clone()),
                }
            }
            Entry::Header => Data { category: None, key: None, name: None },
            Entry::Input(k) => Data { category: None, key: None, name: Some(KEYS[k].0.to_owned()) },
        }
    }

    fn all(&self) -> &[Entry] {
        if self.show_free { &self.free_list } else { &self.keys_list }
    }

    /// The box's responders: highlight, completion ranges, suggestions.
    fn suggest(&mut self, cx: &Cx, value: &str, cursor: usize) {
        self.highlighter.accept(&self.ty, value);
        self.completion.accept(value);
        let entries: Vec<Data> = self.all().iter().map(|&e| self.data(cx, e)).collect();
        self.complete.accept(&self.ty, &self.completion, &entries, value, cursor);
    }

    /// The box's value changed.
    fn changed(&mut self, cx: &Cx) {
        let value = self.search.value();
        self.suggest(cx, &value, self.search.cursor());
        self.filter(cx);
    }

    /// `filterKeys`
    fn filter(&mut self, cx: &Cx) {
        let search = self.search.value();
        self.scroll = 0.0;
        if search.is_empty() && self.display == Display::All && self.sort == Sort::None {
            self.shown = self.all().to_vec();
            return;
        }
        let keys = !self.show_free;
        let mut shown: Vec<Entry> = self
            .all()
            .to_vec()
            .into_iter()
            .filter(|&e| self.ty.matches(&self.data(cx, e), &search))
            .filter(|&e| {
                if !keys {
                    return true;
                }
                let Entry::Key(i) = e else { return false };
                match self.display {
                    Display::All => true,
                    Display::Unbound => self.bindings[i].info.key == UNBOUND,
                    Display::Conflicting => {
                        let own = &self.bindings[i].info;
                        let value = value_of(&own.key);
                        self.bindings.iter().enumerate().any(|(j, b)| {
                            j != i && b.info.key != UNBOUND && value.is_some() && value_of(&b.info.key) == value
                        })
                    }
                }
            })
            .collect();
        if keys {
            shown.retain(|e| matches!(e, Entry::Key(_)));
            let sort = self.sort;
            if sort != Sort::None {
                let mut keyed: Vec<(String, String, Entry)> = shown
                    .into_iter()
                    .map(|e| {
                        let Entry::Key(i) = e else { unreachable!() };
                        let info = &self.bindings[i].info;
                        (self.key_message(cx, info), info.label.clone(), e)
                    })
                    .collect();
                keyed.sort_by(|a, b| match sort {
                    Sort::None => Ordering::Equal,
                    Sort::Az => a.1.cmp(&b.1),
                    Sort::Za => b.1.cmp(&a.1),
                    Sort::KeyAz => a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)),
                    Sort::KeyZa => b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)),
                });
                shown = keyed.into_iter().map(|k| k.2).collect();
            }
        }
        self.shown = shown;
    }

    /// `FreeKeysList.recalculate`
    fn recalculate_free(&mut self, cx: &Cx) {
        let mut free: Vec<(String, usize)> = (0..KEYS.len())
            .filter(|&k| !self.bindings.iter().any(|b| b.info.key == KEYS[k].0))
            .map(|k| (self.key_name(cx, KEYS[k].0), k))
            .collect();
        free.sort();
        self.free_list = std::iter::once(Entry::Header).chain(free.into_iter().map(|f| Entry::Input(f.1))).collect();
    }

    fn set_key(&mut self, i: usize, key: &str, modifiers: u32) {
        let info = &mut self.bindings[i].info;
        info.key = key.to_owned();
        info.modifiers = modifiers;
        self.changes.push(Change { owner: info.owner.clone(), id: info.id.clone(), key: key.to_owned(), modifiers });
    }

    fn set_to_default(&mut self, i: usize) {
        let (key, modifiers) = {
            let info = &self.bindings[i].info;
            (info.default_key.clone(), info.default_modifiers)
        };
        self.set_key(i, &key, modifiers);
    }

    fn list_bottom(&self) -> i32 {
        self.height - FOOTER
    }

    fn list_height(&self) -> i32 {
        self.list_bottom() - HEADER
    }

    fn content_height(&self) -> i32 {
        self.shown.len() as i32 * ITEM + 4
    }

    fn max_scroll(&self) -> f64 {
        f64::from((self.content_height() - self.list_height()).max(0))
    }

    fn row_left(&self) -> i32 {
        self.width / 2 - ROW_WIDTH / 2
    }

    fn scrollbar_x(&self) -> i32 {
        self.row_left() + ROW_WIDTH + 8
    }

    fn row_y(&self, row: usize) -> i32 {
        HEADER + 2 - self.scroll as i32 + row as i32 * ITEM
    }

    fn change_dim(&self, y: i32) -> (Dim, Dim) {
        let reset_x = self.scrollbar_x() - 50 - 10;
        (Dim::new(reset_x - 5 - 75, y, 75, 20), Dim::new(reset_x, y, 50, 20))
    }

    fn layout(&mut self, width: i32, height: i32) {
        if (self.width, self.height) == (width, height) {
            return;
        }
        (self.width, self.height) = (width, height);
        self.search.dim = Dim::new((width - ROW_WIDTH) / 2, 19, ROW_WIDTH, 20);
        self.complete.x = width / 2 - ROW_WIDTH / 2;
        let x = (width - 312) / 2;
        let (top, bottom) = (height - 50, height - 26);
        for (i, at) in
            [(FREE, (x, top)), (SORT, (x + 78, top)), (NONE, (x + 160, top)), (CONFLICTING, (x + 238, top))]
        {
            (self.buttons[i].dim.x, self.buttons[i].dim.y) = at;
        }
        (self.buttons[RESET].dim.x, self.buttons[RESET].dim.y) = (x, bottom);
        (self.buttons[DONE].dim.x, self.buttons[DONE].dim.y) = (x + 160, bottom);
        self.scroll = self.scroll.min(self.max_scroll());
    }

    fn button_message(&self, i: usize) -> Text {
        match i {
            FREE => tr("options.toggleFree"),
            SORT => self.sort.display(),
            NONE => tr(if self.display == Display::Unbound { "options.showAll" } else { "options.showNone" }),
            CONFLICTING => tr(if self.display == Display::Conflicting {
                "options.showAll"
            } else {
                "options.showConflicts"
            }),
            RESET => tr(if self.confirm_reset { "options.confirmReset" } else { "controls.resetAll" }),
            _ => tr("gui.done"),
        }
    }

    pub fn render(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
        let [w, h] = draw.size();
        let (width, height) = (w as i32, h as i32);
        let cx = Cx { host, width, height };
        self.layout(width, height);
        self.mouse = [f64::from(mouse[0]), f64::from(mouse[1])];
        let in_world = host.local_player().is_some();
        let free = self.show_free;
        let can_reset = self.can_reset();
        self.buttons[SORT].active = !free;
        self.buttons[NONE].active = !free;
        self.buttons[CONFLICTING].active = !free;
        self.buttons[RESET].active = !free && can_reset;
        for (i, focus) in
            [Focus::Free, Focus::Sort, Focus::ShowNone, Focus::Conflicting, Focus::Reset, Focus::Done]
                .into_iter()
                .enumerate()
        {
            self.buttons[i].focused = self.focus == focus;
        }
        let unused = std::cell::Cell::new(None);
        let (hover, lines) = (std::cell::Cell::new(None), std::cell::Cell::new(None));
        let mut tooltip: Option<Vec<Text>> = None;
        {
            let mut g = Gfx {
                cx: &cx,
                draw: &mut *draw,
                mouse_x: mouse[0] as i32,
                mouse_y: mouse[1] as i32,
                a: 0.0,
                tooltip: &unused,
                hover: &hover,
                lines: &lines,
                list: (HEADER, self.list_bottom()),
            };
            g.draw.blur_behind();
            g.draw.draw_menu_background([0.0, 0.0, w, h], in_world);
            let title = tr("controls.keybinds.title");
            g.centered_text(&title, width / 2, 6, WHITE);
            self.render_list(&mut g, in_world, &mut tooltip);
            for i in 0..6 {
                let message = self.button_message(i);
                self.buttons[i].render(&mut g, &message);
            }
            let highlighter = &self.highlighter;
            let format = |shown: &str, offset: usize| {
                highlighter
                    .format(shown, offset)
                    .into_iter()
                    .map(|(part, style)| {
                        let text = if style == Style::Invalid {
                            styled(Text::literal(part), |s: &mut TextStyle| s.underlined = Some(true))
                        } else {
                            Text::literal(part)
                        };
                        (text, style.color())
                    })
                    .collect()
            };
            self.search.render(&mut g, &format, &tr("options.search"));
            if self.search.is_focused() {
                for row in self.complete.rows(mouse[0] as i32, mouse[1] as i32) {
                    g.fill(row.x, row.y, row.x + row.width, row.y + row.height, row.fill);
                    g.text(&Text::literal(row.text), row.x + 2, row.y + 1, row.color);
                }
            }
        }
        if let Some(lines) = tooltip {
            let wrapped: Vec<Text> = lines
                .iter()
                .flat_map(|l| host.text_split(l, 170).unwrap_or_else(|_| vec![l.clone()]))
                .collect();
            if !wrapped.is_empty() {
                let _ = draw.gui_tooltip(&wrapped, mouse);
            }
        }
    }

    fn render_list(&mut self, g: &mut Gfx, in_world: bool, tooltip: &mut Option<Vec<Text>>) {
        let (top, bottom, width) = (HEADER, self.list_bottom(), self.width);
        if bottom <= top {
            return;
        }
        let prefix = if in_world { "inworld_" } else { "" };
        g.blit(&format!("gui/{prefix}menu_list_background"), 0, top, [0.0, 0.0], width, bottom - top, [32, 32], WHITE);
        let mouse_in_list = g.in_list();
        if g.enable_scissor(0, top, width, bottom) {
            let rows: Vec<(usize, Entry)> = self.shown.iter().copied().enumerate().collect();
            for (row, entry) in rows {
                let y = self.row_y(row);
                if y + ITEM <= top || y >= bottom {
                    continue;
                }
                let left = self.row_left();
                match entry {
                    Entry::Category(c) => {
                        let label = styled(Text::literal(self.categories[c].clone()), |s: &mut TextStyle| {
                            s.bold = Some(true);
                            s.underlined = Some(true);
                        });
                        let widget = g.cx.width(&label) + 8;
                        g.text(&label, width / 2 - widget / 2 + 4, y + 12, WHITE);
                    }
                    Entry::Key(i) => self.render_key(g, i, y, mouse_in_list, tooltip),
                    // `HeaderEntry` draws its text with no alpha: nothing shows.
                    Entry::Header => {}
                    Entry::Input(k) => {
                        let (name, value) = KEYS[k];
                        g.text(&Text::literal(format!("{name} - {value}")), left + 2, y + 6, WHITE);
                        let shown = self.key_name(g.cx, name);
                        let x = left + 2 + (ROW_WIDTH - 4) - g.cx.str_width(&shown) - 10;
                        let _ = g.draw.gui_tooltip(&[Text::literal(shown)], [x as f32, (y + 15) as f32]);
                    }
                }
            }
            g.disable_scissor();
        }
        let prefix = if in_world { "inworld_" } else { "" };
        g.blit(&format!("gui/{prefix}header_separator"), 0, top - 2, [0.0, 0.0], width, 2, [32, 2], WHITE);
        g.blit(&format!("gui/{prefix}footer_separator"), 0, bottom, [0.0, 0.0], width, 2, [32, 2], WHITE);
        let max = self.max_scroll();
        if max > 0.0 {
            let (x, y, thumb) = self.thumb();
            g.blit_sprite("widget/scroller_background", x, top, 6, bottom - top);
            g.blit_sprite("widget/scroller", x, y, 6, thumb);
            if g.mouse_over(Dim::new(x, top, 6, bottom - top)) {
                g.request_cursor(if self.dragging_bar.is_some() {
                    CursorShape::ResizeNs
                } else {
                    CursorShape::PointingHand
                });
            }
        }
    }

    /// The scrollbar thumb's x, y and height.
    fn thumb(&self) -> (i32, i32, i32) {
        let height = self.list_height();
        let thumb = (height * height / self.content_height().max(1)).clamp(32, (height - 8).max(32));
        let max = self.max_scroll().max(1.0);
        let y = (self.scroll as i32 * (height - thumb) / max as i32).max(0) + HEADER;
        (self.scrollbar_x(), y, thumb)
    }

    fn render_key(&self, g: &mut Gfx, i: usize, y: i32, in_list: bool, tooltip: &mut Option<Vec<Text>>) {
        let info = &self.bindings[i].info;
        let (change_dim, reset_dim) = self.change_dim(y);
        let collisions = self.collisions(i);
        let mut message = Text::literal(self.key_message(g.cx, info));
        let yellow = |t: &mut TextStyle| t.color = Some("yellow".into());
        if !collisions.is_empty() {
            message = styled(Text::literal("[ "), yellow)
                .append(styled(message, |s| s.color = Some("white".into())))
                .append(styled(Text::literal(" ]"), yellow));
        }
        if self.selected == Some(i) {
            message = styled(Text::literal("> "), yellow)
                .append(styled(message, |s| {
                    s.color = Some("white".into());
                    s.underlined = Some(true);
                }))
                .append(styled(Text::literal(" <"), yellow));
        }
        let mut change = Button::new(75);
        change.dim = change_dim;
        change.focused = self.focus == Focus::Change(i);
        let mut reset = Button::new(50);
        reset.dim = reset_dim;
        reset.focused = self.focus == Focus::ResetKey(i);
        reset.active = !Self::is_default(info);
        reset.render(g, &tr("controls.reset"));
        change.render(g, &message);
        g.text(&Text::literal(info.label.clone()), self.row_left() + 2, y + 6, WHITE);
        if !collisions.is_empty() {
            let x = change_dim.x - 6;
            g.fill(x, y + 1, x + 3, y + 18, YELLOW);
        }
        if in_list && g.mouse_over(change_dim) {
            let mut lines = vec![Text::literal(self.categories[self.bindings[i].category].clone())];
            if !collisions.is_empty() {
                lines.push(Text::translate(
                    "controls.keybinds.duplicateKeybinds",
                    vec![Text::literal(collisions.join(", "))],
                ));
            }
            *tooltip = Some(lines);
        }
    }

    fn set_focus(&mut self, cx: &Cx, focus: Focus) {
        self.focus = focus;
        self.search.set_focused(cx, focus == Focus::Search);
    }

    fn cx<'a>(&self, host: &'a dyn ClientHost) -> Cx<'a> {
        Cx { host, width: self.width, height: self.height }
    }

    fn insert_suggestion(&mut self, cx: &Cx, suggestion: searchables::CompletionSuggestion) {
        // `deleteChars(range)`: `setValue`, then the cursor to the range's start.
        let value = self.search.value();
        let range = suggestion.replacement.clone();
        if !value.is_empty() && !range.is_empty() {
            self.search.set_value(&range.delete(&value));
            self.changed(cx);
            self.search.move_cursor(cx, range.start);
        }
        self.search.insert_text(cx, &suggestion.to_insert());
        self.changed(cx);
    }

    /// A press of one of the six buttons.
    fn press(&mut self, cx: &Cx, button: usize) {
        match button {
            FREE => {
                if !self.show_free {
                    self.recalculate_free(cx);
                }
                self.show_free = !self.show_free;
                self.filter(cx);
                self.set_focus(cx, Focus::None);
            }
            SORT => {
                self.sort = self.sort.cycle();
                self.filter(cx);
            }
            NONE => {
                self.display = if self.display == Display::Unbound { Display::All } else { Display::Unbound };
                self.filter(cx);
            }
            CONFLICTING => {
                self.display =
                    if self.display == Display::Conflicting { Display::All } else { Display::Conflicting };
                self.filter(cx);
            }
            RESET => {
                self.confirm_reset = !self.confirm_reset;
                if !self.confirm_reset {
                    for i in 0..self.bindings.len() {
                        if !Self::is_default(&self.bindings[i].info) {
                            self.set_to_default(i);
                        }
                    }
                }
            }
            _ => self.done = true,
        }
    }

    pub fn mouse_clicked(&mut self, host: &dyn ClientHost, e: &MouseEvent) {
        let cx = self.cx(host);
        // `KeyBindsScreen.mouseClicked`: the button becomes the key.
        if let Some(i) = self.selected.take() {
            let key = match e.button {
                0 => "key.mouse.left".to_owned(),
                1 => "key.mouse.right".to_owned(),
                2 => "key.mouse.middle".to_owned(),
                n => format!("key.mouse.{}", n + 1),
            };
            self.set_key(i, &key, 0);
            return;
        }
        let (x, y) = (e.x, e.y);
        // `AutoCompletingEditBox`
        let focused = self.search.is_focused();
        let over_list = focused && self.complete.is_mouse_over(x, y);
        if self.search.dim.contains(x, y) || over_list {
            if focused && e.button == 0 && over_list {
                if let Some(Some(suggestion)) = self.complete.mouse_clicked(x, y) {
                    self.insert_suggestion(&cx, suggestion);
                }
            } else if e.button == 1 {
                self.search.set_value("");
                self.changed(&cx);
                self.set_focus(&cx, Focus::Search);
            } else if e.button == 0 {
                self.set_focus(&cx, Focus::Search);
                self.search.mouse_clicked(&cx, e);
            }
            return;
        }
        if e.button == 0 {
            let max = self.max_scroll();
            if max > 0.0 {
                let (bx, by, thumb) = self.thumb();
                if Dim::new(bx, HEADER, 6, self.list_height()).contains(x, y) {
                    if y < f64::from(by) || y >= f64::from(by + thumb) {
                        let track = f64::from((self.list_height() - thumb).max(1));
                        self.scroll = ((y - f64::from(HEADER) - f64::from(thumb) / 2.0) / track * max).clamp(0.0, max);
                    }
                    self.dragging_bar = Some(y);
                    return;
                }
            }
        }
        if y >= f64::from(HEADER) && y < f64::from(self.list_bottom()) {
            let row = ((y - f64::from(self.row_y(0))) / f64::from(ITEM)).floor();
            if row >= 0.0
                && let Some(&Entry::Key(i)) = self.shown.get(row as usize)
            {
                let (change, reset) = self.change_dim(self.row_y(row as usize));
                if e.button == 0 && change.contains(x, y) {
                    cx.play_down_sound();
                    self.set_focus(&cx, Focus::Change(i));
                    self.selected = Some(i);
                    return;
                }
                if e.button == 0 && reset.contains(x, y) && !Self::is_default(&self.bindings[i].info) {
                    cx.play_down_sound();
                    self.set_focus(&cx, Focus::ResetKey(i));
                    self.set_to_default(i);
                    return;
                }
            }
        }
        let focuses =
            [Focus::Free, Focus::Sort, Focus::ShowNone, Focus::Conflicting, Focus::Reset, Focus::Done];
        for (i, focus) in focuses.into_iter().enumerate() {
            let active = match i {
                SORT | NONE | CONFLICTING => !self.show_free,
                RESET => !self.show_free && self.can_reset(),
                _ => true,
            };
            self.buttons[i].active = active;
            if self.buttons[i].clicked(&cx, e) {
                self.set_focus(&cx, focus);
                self.press(&cx, i);
                return;
            }
        }
        // Nothing took the click: the box loses its focus.
        if self.search.is_focused() {
            self.set_focus(&cx, Focus::None);
        }
    }

    pub fn mouse_released(&mut self) {
        self.dragging_bar = None;
    }

    pub fn mouse_dragged(&mut self, host: &dyn ClientHost, e: &MouseEvent) {
        let cx = self.cx(host);
        if let Some(last) = self.dragging_bar {
            let max = self.max_scroll();
            let (_, _, thumb) = self.thumb();
            let track = f64::from((self.list_height() - thumb).max(1));
            self.scroll = (self.scroll + (e.y - last) * (max / track).max(1.0)).clamp(0.0, max);
            self.dragging_bar = Some(e.y);
        } else if self.search.is_focused() {
            self.search.mouse_dragged(&cx, e);
        }
    }

    pub fn mouse_scrolled(&mut self, x: f64, y: f64, delta: f64) {
        if self.search.is_focused() && self.complete.mouse_scrolled(x, y, delta, self.search.dim.contains(x, y)) {
            return;
        }
        if y >= f64::from(HEADER) && y < f64::from(self.list_bottom()) {
            self.scroll = (self.scroll - delta * f64::from(ITEM) / 2.0).clamp(0.0, self.max_scroll());
        }
    }

    pub fn key_pressed(&mut self, host: &dyn ClientHost, key: &str, modifiers: u32) {
        let cx = self.cx(host);
        let e = KeyEvent { key, modifiers };
        let escape = e.name() == "escape";
        if !self.search.is_focused() && self.selected.is_none() && e.has_control_down() && e.name() == "f" {
            self.set_focus(&cx, Focus::Search);
            return;
        }
        if self.search.is_focused() && escape {
            self.set_focus(&cx, Focus::None);
            return;
        }
        if let Some(i) = self.selected.take() {
            // `handleKeyPress`
            let key = if escape { UNBOUND } else { key };
            self.set_key(i, key, 0);
            return;
        }
        if escape {
            self.done = true;
            return;
        }
        if self.search.is_focused() {
            match e.name() {
                "up" => self.complete.scroll(-1),
                "down" => self.complete.scroll(1),
                "enter" | "keypad.enter" => {
                    if let Some(suggestion) = self.complete.chosen() {
                        self.insert_suggestion(&cx, suggestion);
                    }
                }
                "page.down" => self.complete.page(true),
                "page.up" => self.complete.page(false),
                _ => {
                    let before = self.search.value();
                    self.search.key_pressed(&cx, &e);
                    if self.search.value() != before {
                        self.changed(&cx);
                    }
                }
            }
            return;
        }
        // Enter and Space press the focused button.
        if e.is_selection() {
            match self.focus {
                Focus::Change(i) => {
                    cx.play_down_sound();
                    self.selected = Some(i);
                }
                Focus::ResetKey(i) if !Self::is_default(&self.bindings[i].info) => {
                    cx.play_down_sound();
                    self.set_to_default(i);
                }
                Focus::Free | Focus::Sort | Focus::ShowNone | Focus::Conflicting | Focus::Reset | Focus::Done => {
                    let i = match self.focus {
                        Focus::Free => FREE,
                        Focus::Sort => SORT,
                        Focus::ShowNone => NONE,
                        Focus::Conflicting => CONFLICTING,
                        Focus::Reset => RESET,
                        _ => DONE,
                    };
                    if self.buttons[i].active {
                        cx.play_down_sound();
                        self.press(&cx, i);
                    }
                }
                _ => {}
            }
        }
    }

    pub fn char_typed(&mut self, host: &dyn ClientHost, c: char) {
        let cx = self.cx(host);
        if self.selected.is_none() && self.search.char_typed(&cx, c) && self.started {
            self.changed(&cx);
        }
    }
}
