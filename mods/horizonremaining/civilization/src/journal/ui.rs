use super::{
    Book,
    catalog::*,
    knowledge::{Guide, HEARTH, Skill},
};
use mod_api::{ClientHost, DrawContext, Identifier, ItemKey, ItemStack, ScreenView};
use std::sync::Mutex;

mod demo;
mod discoveries;
mod field;
mod grid;
#[cfg(test)]
mod progression_tests;
mod transfer;
mod tree;
pub(crate) use demo::submit_preview;
pub(crate) use transfer::frame;
mod search;
pub(crate) use search::{preedit, typed};
type Rect = [f32; 4];
#[derive(Clone, Copy)]
enum Action {
    Demo(demo::Lesson),
    Fill(mod_api::MenuRef),
    Control(demo::Control),
    Open,
    Close,
    Tab(Tab),
    Guide(usize),
    Answer,
    Overview,
    Zoom(i8),
    ExpandMap,
    ShowAllLinks(bool),
    Node(Skill),
    Trace(usize),
    Search,
    ClearSearch,
    Select(usize),
    Mode(bool),
    Turn(isize),
    StepField(isize),
    Back,
    Link(usize, usize, usize),
}
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Tab {
    #[default]
    Mine,
    Clues,
    Tree,
    All,
}
#[derive(Clone, Copy, Default)]
struct Location {
    tab: Tab,
    guide: usize,
    expanded: bool,
    text_page: usize,
    overview: bool,
    node: Option<Skill>,
    route: usize,
}
#[derive(Default)]
struct Journal {
    book: Book,
    synced: bool,
    guides: Vec<Guide>,
    tree: tree::Tree,
    map: tree::Map,
    recent: std::collections::BTreeSet<usize>,
    nav: Location,
    text_pages: usize,
    debug: bool,
    open: bool,
    player: Option<demo::Player>,
    pending: Option<transfer::Request>,
    error: Option<&'static str>,
    grid: grid::Grid,
    search: search::Search,
    typing: bool,
    selected: Option<usize>,
    uses: bool,
    method: usize,
    alternatives: [usize; 4],
    history: Vec<(Location, Option<usize>, bool, usize)>,
    hits: Vec<(Rect, Action)>,
    language: Option<String>,
    names: Vec<String>,
    aliases: Vec<String>,
    icons: Vec<Option<ItemKey>>,
}
static STATE: Mutex<Option<Journal>> = Mutex::new(None);
fn with<T>(f: impl FnOnce(&mut Journal) -> T) -> T {
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(state.get_or_insert_with(Journal::default))
}
pub(crate) fn debug_enabled() -> bool {
    static DEBUG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DEBUG.get_or_init(|| std::env::var("CIVILIZATION_JOURNAL_DEBUG").as_deref() == Ok("1"))
}

// Tooltip callbacks may run during drawing. Never recursively lock the journal.
pub(crate) fn tooltip_known(id: &str) -> bool {
    STATE
        .try_lock()
        .is_ok_and(|s| s.as_ref().is_some_and(|j| j.book.has(id)))
}

pub(super) fn sync(book: Book, first: bool) -> Vec<Skill> {
    with(|s| s.sync(book, first))
}
impl Journal {
    fn sync(&mut self, book: Book, first: bool) -> Vec<Skill> {
        let old = self.guides.get(self.nav.guide).copied();
        let route = self.routes().get(self.nav.route).map(|&i| self.guides[i]);
        // Suppress a wall of "new" marks on login. Afterwards only changes
        // since this session's previous snapshot get a margin mark.
        if self.synced {
            for (i, e) in entries().iter().enumerate() {
                if book.records.get(&e.id) > self.book.records.get(&e.id) {
                    self.recent.insert(i);
                }
            }
        }
        let guides = book.guides();
        let tree = tree::Tree::new(&guides);
        // Opening the journal can build guides before the login snapshot arrives.
        // A first-find event is a live change even if it arrived before login.
        let discoveries = if self.synced || first {
            self.tree.discoveries(&tree)
        } else {
            Vec::new()
        };
        self.synced = true;
        self.guides = guides;
        self.map.cancel();
        self.grid.cancel();
        self.tree = tree;
        self.book = book;
        self.hits.clear();
        self.history.clear();
        if let Some(i) = self.guides.iter().position(|g| Some(*g) == old) {
            self.nav.guide = i;
        } else {
            self.nav.expanded = false;
            self.nav.guide = self.guides.iter().position(|g| !g.done).unwrap_or(0);
            self.nav.text_page = 0;
        }
        if self.nav.tab == Tab::Tree {
            if self.routes().is_empty() {
                self.nav.node = self.first_node();
            }
            self.nav.route = self
                .routes()
                .iter()
                .position(|&i| {
                    let g = self.guides[i];
                    route.is_some_and(|r| (r.method, r.topic) == (g.method, g.topic))
                })
                .unwrap_or(0);
        }
        if self.open && self.selected.is_none_or(|i| !self.visible_item(i)) {
            self.filter();
        } else if self.open {
            self.match_input();
        }
        discoveries
    }
}
pub(crate) fn reset() {
    with(|s| *s = Journal::default())
}
pub(crate) fn close() {
    with(|s| {
        s.open = false;
        s.pending = None;
        s.player = None;
        s.map.cancel();
        s.grid.cancel();
        s.blur();
        s.hits.clear()
    })
}
pub(crate) fn open() -> bool {
    with(|s| s.open)
}
fn active(screen: &ScreenView) -> bool {
    matches!(screen.id, "inventory" | "creative")
}
fn inside([x, y, w, h]: Rect, [px, py]: [f32; 2]) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}
fn tr(h: &dyn ClientHost, key: &str) -> String {
    h.translate(&format!("journal.civilization.{key}"))
        .unwrap_or_else(|| key.to_owned())
}
fn icon(h: &dyn ClientHost, id: &str) -> Option<ItemKey> {
    h.item_key(&Identifier::parse(id).ok()?)
}

impl Journal {
    #[cfg(test)]
    fn test_catalog() -> Self {
        let mut j = Self {
            debug: true,
            ..Self::default()
        };
        j.apply(Action::Tab(Tab::All), false);
        j.select(None, false);
        j
    }
    fn rank(&self, i: usize) -> &'static str {
        let id = &entries()[i].id;
        match self.book.records.get(id) {
            Some(2) => "master",
            Some(_) => "seen",
            _ => "unknown",
        }
    }
    fn visible(&self) -> Vec<usize> {
        let query = self.search.value().to_lowercase();
        let pinyin = query.replace([' ', '\''], "");
        entries()
            .iter()
            .enumerate()
            .filter(|(i, e)| {
                self.visible_item(*i)
                    && (query.is_empty()
                        || e.name.contains(&query)
                        || self.names[*i].to_lowercase().contains(&query)
                        || (!pinyin.is_empty() && self.aliases[*i].contains(&pinyin)))
            })
            .map(|(i, _)| i)
            .collect()
    }
    fn choices(&self) -> Vec<&'static Method> {
        let Some(i) = self.selected else {
            return vec![];
        };
        methods()
            .iter()
            .filter(|m| m.related(&entries()[i].id, self.uses) && self.visible_method(m))
            .collect()
    }
    fn select(&mut self, idx: Option<usize>, uses: bool) {
        let selected = idx.filter(|&i| self.visible_item(i));
        self.grid.reveal |= self.selected != selected;
        self.selected = selected;
        if self.nav.tab == Tab::Mine
            && let Some(i) = self.selected
        {
            self.recent.remove(&i);
        }
        self.method = 0;
        self.uses = uses;
        if self.choices().is_empty() {
            self.uses = !uses
        }
        self.match_input();
    }
    // When looking up a use, show that particular member of an interchangeable group.
    fn match_input(&mut self) {
        self.pending = None;
        self.error = None;
        self.alternatives = [0; 4];
        if let Some(i) = self.selected
            && let Some(m) = self.choices().get(self.method)
        {
            for (slot, g) in m.inputs.iter().enumerate() {
                self.alternatives[slot] = g
                    .ids
                    .iter()
                    .position(|id| self.uses && *id == entries()[i].id)
                    .unwrap_or_else(|| self.preferred(g));
            }
        }
    }
    fn jump(&mut self, i: usize) {
        if !self.visible_item(i) {
            return;
        }
        if self.selected != Some(i) || self.in_field() {
            self.remember();
        }
        if self.in_field() {
            self.nav = Location::default();
        }
        self.select(Some(i), false)
    }
    fn filter(&mut self) {
        self.grid = grid::Grid::default();
        self.history.clear();
        self.select(self.visible().first().copied(), false);
    }
    fn show(&mut self) {
        self.open = true;
        self.nav = Location::default();
        self.map = tree::Map::default();
        self.debug = debug_enabled();
        self.guides = self.book.guides();
        self.tree = tree::Tree::new(&self.guides);
        self.search.clear();
        self.blur();
        self.filter();
    }
    fn turn(&mut self, step: isize) {
        if self.in_field() {
            self.turn_field(step);
            return;
        }
        let n = self.choices().len();
        if n > 0 {
            self.method = (self.method as isize + step).rem_euclid(n as isize) as usize;
            self.match_input()
        }
    }
    fn apply(&mut self, a: Action, right: bool) {
        self.blur();
        self.map.cancel();
        self.grid.cancel();
        self.error = None;
        self.pending = None;
        match a {
            Action::Fill(menu) => {
                let method = if self.nav.tab == Tab::Clues && self.nav.expanded {
                    self.guides.get(self.nav.guide).and_then(|g| g.recipe())
                } else {
                    self.choices().get(self.method).copied()
                };
                if !right && let Some(m) = method.filter(|m| m.crafting()) {
                    let alternatives = if self.nav.tab == Tab::Clues {
                        std::array::from_fn(|i| {
                            m.inputs.get(i).map_or(0, |slot| self.preferred(slot))
                        })
                    } else {
                        self.alternatives
                    };
                    self.pending = Some(transfer::Request {
                        menu,
                        method: m,
                        alternatives,
                    });
                }
            }
            Action::Demo(lesson) => self.play(lesson),
            Action::Control(c) => self.control(c),
            Action::Open => self.show(),
            Action::Close => self.open = false,
            Action::Tab(tab) => {
                if tab == Tab::All && !self.debug {
                    return;
                }
                self.nav = Location {
                    tab,
                    ..Location::default()
                };
                self.search.clear();
                self.filter();
                self.nav.guide = self.guides.iter().position(|g| !g.done).unwrap_or(0);
                if tab == Tab::Tree {
                    self.nav.overview = true;
                    self.nav.node = self.first_node();
                }
            }
            Action::Overview => {
                self.history.clear();
                self.nav.overview = true;
            }
            Action::ExpandMap => self.map.expand(self.nav.node),
            Action::Zoom(0) => self.map.reset(),
            Action::Zoom(step) => self.map.zoom_at(self.map.center(), step as f32),
            Action::ShowAllLinks(show) => self.map.all_links = show,
            Action::Guide(i) => self.read_guide(i),
            Action::Answer => {
                self.nav.expanded = !self.nav.expanded;
                self.nav.text_page = 0;
            }
            Action::Node(node) if !self.tree.known(node) => {}
            Action::Node(node) => {
                self.nav.overview = false;
                self.nav.node = Some(node);
                self.nav.route = 0;
            }
            Action::Trace(i) => self.trace(i),
            Action::Search => {
                self.typing = true;
                if right {
                    self.search.clear();
                    self.filter()
                }
            }
            Action::ClearSearch => {
                self.search.clear();
                self.filter();
            }
            Action::Select(i) => self.jump(i),
            Action::Mode(uses) => self.select(self.selected, uses),
            Action::Turn(d) => self.turn(d),
            Action::StepField(d) => self.step_field(d),
            Action::Back => {
                if let Some((nav, i, uses, n)) = self.history.pop() {
                    self.nav = nav;
                    self.select(i, uses);
                    self.method = n;
                    self.match_input()
                } else if self.nav.tab == Tab::Tree {
                    self.nav.overview = true;
                }
            }
            Action::Link(i, slot, count) => {
                if right && count > 1 {
                    if let Some(m) = self.choices().get(self.method) {
                        let group = &m.inputs[slot];
                        let curr = self.alternatives[slot];
                        if let Some(next) = (1..=group.ids.len())
                            .map(|n| (curr + n) % group.ids.len())
                            .find(|&n| self.can_link(&group.ids[n]))
                        {
                            self.alternatives[slot] = next;
                        }
                    }
                } else {
                    self.jump(i)
                }
            }
        }
        self.hits.clear();
    }
    fn prepare(&mut self, h: &dyn ClientHost) {
        // The player can switch languages without leaving the world.
        let language = h.client_session().client_language();
        if self.language != language {
            self.language = language;
            self.names.clear();
            self.aliases.clear();
            self.icons.clear();
        }
        if self.names.is_empty() {
            for e in entries() {
                let key = icon(h, &e.id);
                self.names.push(
                    key.map(|key| h.hover_name(&ItemStack::of(key)))
                        .unwrap_or_else(|| e.name.into()),
                );
                self.aliases.push(
                    h.translate(&format!("journal.civilization.pinyin.{}", e.name))
                        .unwrap_or_default(),
                );
                self.icons.push(key);
            }
        }
    }
}
pub(crate) fn key(
    h: &dyn ClientHost,
    screen: &ScreenView,
    key: &str,
    repeat: bool,
    modifiers: u32,
) -> bool {
    if !active(screen) {
        return false;
    }
    let key = key.strip_prefix("key.keyboard.").unwrap_or(key);
    with(|s| {
        if !s.open {
            if repeat || !matches!(key, "j" | "r" | "u") {
                return false;
            }
            let hover = h
                .screen_hovered_item()
                .and_then(|item| index(&item.id(h)))
                .filter(|&i| s.book.has(&entries()[i].id));
            if hover.is_none() && (key != "j" || screen.id == "creative") {
                return false;
            }
            s.prepare(h);
            s.show();
            if let Some(i) = hover {
                s.select(Some(i), key == "u");
            }
            return true;
        }
        if s.player.is_some() {
            if !repeat {
                s.demo_key(key);
            }
            return true;
        }
        if s.typing {
            s.edit_key(h, key, modifiers);
            return true;
        }
        if s.on_map() && s.map_key(key, screen.mouse, repeat) {
            return true;
        }
        if !s.in_field() && s.grid.key(key) {
            return true;
        }
        if !repeat {
            match key {
                "j" | "escape" | "e" => s.apply(Action::Close, false),
                "right" => s.turn(1),
                "left" => s.turn(-1),
                "up" => s.apply(Action::StepField(-1), false),
                "down" => s.apply(Action::StepField(1), false),
                "backspace" => s.apply(Action::Back, false),
                "enter" if s.nav.tab == Tab::Tree => {
                    if let Some(&i) = s.routes().get(s.nav.route) {
                        s.apply(Action::Guide(i), false);
                    }
                }
                "r" | "u" if !s.in_field() => s.select(s.selected, key == "u"),
                _ => {}
            }
        }
        true
    })
}
pub(crate) fn click(h: &dyn ClientHost, screen: &ScreenView, button: i32, modifiers: u32) -> bool {
    if !active(screen) {
        return false;
    }
    with(|s| {
        let was = s.open;
        if s.on_map() && button == 0 && s.map.press(screen.mouse) {
            return true;
        }
        if was && button == 0 && s.player.is_none() && !s.in_field() && s.grid.press(screen.mouse) {
            s.blur();
            return true;
        }
        if let Some(&(_, a)) = s
            .hits
            .iter()
            .rev()
            .find(|(rect, _)| inside(*rect, screen.mouse))
        {
            if matches!(button, 0 | 1) {
                s.apply(a, button == 1);
                if s.typing {
                    s.search.focus(h, screen.mouse, button, modifiers);
                }
            }
        } else {
            s.blur()
        }
        was || s.open
    })
}
pub(crate) fn drag(button: i32, mouse: [f32; 2], delta: [f32; 2]) -> bool {
    with(|s| {
        if button == 0 {
            if let Some(player) = &mut s.player {
                player.drag(delta);
            } else if s.on_map() {
                s.map.drag(mouse);
            } else if s.open && !s.in_field() {
                s.grid.drag(mouse);
            }
        }
        s.open
    })
}
pub(crate) fn release(button: i32, mouse: [f32; 2]) -> bool {
    with(|s| {
        if button == 0 {
            if let Some(player) = &mut s.player {
                player.release();
            } else if s.open && !s.in_field() {
                s.grid.drag(mouse);
                s.grid.cancel();
            } else if s.on_map()
                && let Some(node) = s.map.release(&s.tree, mouse)
            {
                s.apply(Action::Node(node), false);
            }
        }
        s.open
    })
}
pub(crate) fn scroll(screen: &ScreenView, amount: f64) -> bool {
    if !active(screen) {
        return false;
    }
    with(|s| {
        if s.open && s.player.is_none() && amount != 0. {
            if s.on_map() {
                s.map.zoom_at(screen.mouse, amount as f32);
                return true;
            }
            if !s.in_field() && inside(s.grid.bounds, screen.mouse) {
                s.grid.scroll(-amount as f32);
                return true;
            }
            let step = if amount > 0. { -1 } else { 1 };
            if s.in_field()
                && s.hits.iter().any(|(r, a)| {
                    (matches!(a, Action::Node(_))
                        || (s.nav.tab == Tab::Clues && matches!(a, Action::Guide(_))))
                        && inside(*r, screen.mouse)
                })
            {
                s.apply(Action::StepField(step), false)
            } else {
                s.turn(step)
            }
        }
        s.open
    })
}

const INK: u32 = 0xff38281d;
const MUTED: u32 = 0xff75593a;
const PAPER: u32 = 0xffffedc5;
const DARK: u32 = 0xff443024;
const GREEN: u32 = 0xff26594c;
const RUST: u32 = 0xff923f24;
const LIGHT: u32 = 0xfffff1cd;
struct Page<'a> {
    d: &'a mut dyn DrawContext,
    mouse: [f32; 2],
    hits: Vec<(Rect, Action)>,
}
impl Page<'_> {
    fn text(&mut self, x: f32, y: f32, s: &str, c: u32) {
        self.d.text(s, [x, y], c, false)
    }
    fn fit(&self, s: &str, w: f32) -> String {
        if self.d.text_width(s) <= w {
            return s.into();
        }
        let mut line = String::new();
        for ch in s.chars() {
            if self.d.text_width(&format!("{line}{ch}..")) > w {
                break;
            }
            line.push(ch);
        }
        line + ".."
    }
    fn middle(&mut self, [x, y, w, h]: Rect, s: &str, color: u32) {
        let label = self.fit(s, w - 3.);
        self.text(
            x + ((w - self.d.text_width(&label)) / 2.).floor(),
            y + ((h - 8.) / 2.).floor(),
            &label,
            color,
        )
    }
    fn wrap(&self, s: &str, w: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = String::new();
        for ch in s.chars() {
            line.push(ch);
            if self.d.text_width(&line) > w {
                let split = line.len() - ch.len_utf8();
                let at = line.rfind(' ').filter(|i| *i > 0).unwrap_or_else(|| {
                    if "，。！？、".contains(ch) {
                        line[..split]
                            .char_indices()
                            .next_back()
                            .map(|(i, _)| i)
                            .unwrap_or(split)
                    } else {
                        split
                    }
                });
                let rest = line.split_off(at);
                lines.push(line.trim().to_owned());
                line = rest.trim_start().to_owned();
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        lines
    }
    fn paragraph(&mut self, [x, y, w, h]: Rect, s: &str) -> f32 {
        let mut bottom = y;
        for line in self.wrap(s, w).iter().take((h / 10.) as usize) {
            self.text(x, bottom, line, INK);
            bottom += 10.;
        }
        bottom
    }
    fn button(&mut self, r: Rect, label: &str, a: Action, selected: bool) {
        let over = inside(r, self.mouse);
        self.d.fill(
            r,
            if over {
                RUST
            } else if selected {
                GREEN
            } else {
                0xffe6cc98
            },
        );
        self.middle(r, label, if selected || over { LIGHT } else { INK });
        self.hits.push((r, a))
    }
    fn arrows(&mut self, x: f32, y: f32, w: f32, i: usize, n: usize) {
        if n < 2 {
            return;
        }
        self.button([x, y, 15., 13.], "<", Action::Turn(-1), false);
        self.button([x + w - 15., y, 15., 13.], ">", Action::Turn(1), false);
        self.middle([x + 15., y, w - 30., 13.], &format!("{}/{n}", i + 1), INK);
    }
}
pub(crate) fn draw(h: &dyn ClientHost, screen: &ScreenView, d: &mut dyn DrawContext) {
    if !active(screen) {
        return;
    }
    let [width, height] = d.size();
    let mut page = Page {
        d,
        mouse: screen.mouse,
        hits: vec![],
    };
    with(|s| {
        if !s.open {
            let label = format!("{}  J", tr(h, "title"));
            let w = (page.d.text_width(&label) + 12.).max(74.);
            let r = [6., height - 24., w, 18.];
            page.d.fill([5., height - 25., w + 2., 20.], DARK);
            page.button(r, &label, Action::Open, true);
        } else {
            s.prepare(h);
            page.d.fill([0., 0., width, height], 0xcf100f10);
            s.draw(h, &mut page, [width, height], screen.id == "inventory");
        }
        s.hits = page.hits;
    });
}
impl Journal {
    fn draw(&mut self, h: &dyn ClientHost, p: &mut Page, [sw, sh]: [f32; 2], inventory: bool) {
        let window = [6., 6., sw - 12., sh - 12.];
        let [x, y, w, height] = window;
        let t = |key: &str| tr(h, key);
        p.d.fill([x - 3., y - 3., w + 6., height + 6.], 0xff231b15);
        p.d.fill([x, y, w, height], PAPER);
        p.d.fill([x, y, w, 23.], DARK);
        if let Some(player) = &mut self.player {
            player.draw(h, p, window);
            return;
        }
        p.d.fill([x + 8., y - 2., 5., 26.], 0xffbc5430);
        let tabs = [
            (Tab::Mine, "mine"),
            (Tab::Clues, "clues"),
            (Tab::Tree, "tree"),
            (Tab::All, "all"),
        ];
        let n = if self.debug { 4 } else { 3 };
        let tab_w = ((w - 114.) / n as f32).min(57.).floor();
        let start = x + w - 25. - n as f32 * tab_w;
        let title = p.fit(&t("title"), start - x - 23.);
        p.text(x + 19., y + 8., &title, LIGHT);
        let label = t("count").replace("%s", &self.book.count().to_string());
        if start - x > 28. + p.d.text_width(&title) + p.d.text_width(&label) {
            p.text(
                start - p.d.text_width(&label) - 6.,
                y + 8.,
                &label,
                0xffdbb87e,
            );
        }
        for (i, &(tab, key)) in tabs.iter().take(n).enumerate() {
            p.button(
                [start + i as f32 * tab_w, y + 4., tab_w - 2., 15.],
                &t(key),
                Action::Tab(tab),
                self.nav.tab == tab,
            );
        }
        p.button([x + w - 22., y + 4., 17., 15.], "X", Action::Close, false);
        match self.nav.tab {
            Tab::Tree if self.nav.overview => {
                self.draw_overview(h, p, [x, y + 23., w, height - 23.])
            }
            Tab::Tree => self.draw_tree(h, p, window),
            Tab::Clues => self.draw_clues(h, p, window, inventory),
            Tab::Mine | Tab::All => self.draw_discoveries(h, p, window, inventory),
        }
    }
}

#[cfg(test)]
mod tests;
