//! The menu itself: its state, what it draws, and what a click, a key or a dropped file does.

use crate::ID;
use crate::model::{
    self, Badge, ButtonStyle, CountPlace, Entry, Libraries, Options, Package, Row, Setting, Sorting, Translate,
    Value,
};
use crate::paint::{self,
    BLUE, FAINT, GOLD, GREEN, INK, ORANGE, Painter, RED, Rect, SOFT, WHITE, inside,
};
use mod_api::{DrawContext, Text};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// What the menu asks the game to do, carried out by `mixins/frame.rs`.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Open the Mods screen.
    Open,
    /// Leave it.
    Back,
    /// The game's Key Binds screen.
    KeyBinds,
    /// Read the mod registry, for updates.
    Browse,
    /// Read mod `.0`'s settings again.
    Refresh(usize),
    /// Close every menu and have this mod open its own settings.
    Own(String),
    /// Press setting `.1` of mod `.0`.
    Press(usize, usize),
    /// Move the slider of setting `.1` of mod `.0`.
    Slide(usize, usize, f32),
    Link(String),
    Copy(String),
    ModsFolder,
    ConfigFolder,
    /// The game's credits.
    Credits,
    Sound,
}

/// What a mod's manifest says that the game's own list leaves out.
#[derive(Clone, Debug, Default)]
pub struct Extra {
    pub badges: Vec<Badge>,
    pub parent: Option<String>,
    pub hidden: bool,
    pub links: Vec<(String, String)>,
}

/// The mods with a settings window of their own: they open it when the time, in milliseconds, is
/// written to the file `open` of their folder in `config`.
const OWN: [&str; 1] = ["hql"];
/// Whether `entry` can open it: a mod that is off, or that its own switch turned off, can't.
fn opens_itself(entry: &Entry) -> bool {
    let off = entry.settings.iter().any(|s| s.key == "enabled" && s.value == Value::Toggle(false));
    OWN.contains(&entry.id.as_str()) && entry.on && entry.problem.is_none() && !off
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Page {
    #[default]
    Mods,
    /// The settings of the mod at this place in the game's list.
    Settings(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pane {
    List,
    Details,
    Settings,
}

#[derive(Clone, Debug, PartialEq)]
enum Action {
    Ask(Request),
    Show(Page),
    Select(String),
    Fold(String),
    Filters,
    Search,
    Slider(usize, usize, Rect),
    Bar(Pane),
    Install,
    Dismiss,
    /// Swallows the click.
    Nothing,
}

#[derive(Clone, Debug, PartialEq)]
enum Drag {
    Slider(usize, usize, Rect),
    /// Which pane's bar, and how far down its handle it was taken.
    Bar(Pane, f32),
}

#[derive(Clone, Copy, Debug, Default)]
struct Scroll {
    at: f32,
    content: f32,
    view: Rect,
    handle: Option<Rect>,
}

impl Scroll {
    fn set(&mut self, at: f32) {
        self.at = at.clamp(0.0, (self.content - self.view[3]).max(0.0)).round();
    }
}

#[derive(Clone, Debug)]
enum Dialog {
    Confirm(Vec<(PathBuf, Package)>),
    /// What happened, and the translation key of what comes next.
    Done(String, &'static str),
}

#[derive(Default)]
pub struct Menu {
    /// The game's list arrived at least once: the menu may take the screen over.
    pub ready: bool,
    pub stale: bool,
    pub in_world: bool,
    /// The free place after the icons of the title's main page or the pause menu; none elsewhere.
    pub row_end: Option<[f32; 2]>,
    pub extras: HashMap<String, Extra>,
    pub entries: Vec<Entry>,
    pub options: Options,
    pub game_dir: PathBuf,
    /// HQL's theme, when that mod is on.
    pub theme: paint::Theme,
    requests: Vec<Request>,
    page: Page,
    selected: Option<String>,
    open: HashSet<String>,
    filters: bool,
    query: String,
    caret: usize,
    all_selected: bool,
    focused: bool,
    typed: Option<Instant>,
    scrolls: [Scroll; 3],
    zones: Vec<(Rect, Action)>,
    drag: Option<Drag>,
    dialog: Option<Dialog>,
    rows: Vec<Row>,
    browsed: bool,
    /// Another screen was opened from here and leads back: nothing is to be reset then.
    away: bool,
}

/// Mod Menu finds these under its own names; the rest of the key is the translation's.
pub const LINKS: &[&str] = &[
    "bluesky", "buymeacoffee", "coindrop", "crowdin", "curseforge", "discord", "donate", "flattr",
    "github_releases", "github_sponsors", "kofi", "liberapay", "mastodon", "modrinth",
    "opencollective", "patreon", "paypal", "reddit", "source", "twitch", "twitter", "wiki",
    "youtube",
];

const ROW: f32 = 37.0;
const COMPACT: f32 = 21.0;

impl Menu {
    pub fn ask(&mut self, request: Request) {
        self.requests.push(request);
    }
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// The Mods screen has just opened.
    pub fn opened(&mut self) {
        if std::mem::take(&mut self.away) {
            self.stale = true;
            return;
        }
        self.page = Page::Mods;
        self.query.clear();
        (self.caret, self.focused, self.all_selected) = (0, false, false);
        self.drag = None;
        self.dialog = None;
        self.stale = true;
        self.scrolls = Default::default();
        if let Some(own) = self.own() {
            self.ask(Request::Refresh(own));
        }
        if self.options.update_checker && !self.browsed {
            self.browsed = true;
            self.ask(Request::Browse);
        }
    }

    fn own(&self) -> Option<usize> {
        self.entries.iter().find(|e| e.id == ID)?.index
    }

    /// Takes the game's list. An entry keeps the icon it had when none comes with it.
    pub fn sync(&mut self, mut entries: Vec<Entry>, game_dir: PathBuf) {
        let hql = entries.iter().any(|e| e.id == "hql" && e.on);
        let theme = hql.then(|| std::fs::read_to_string(game_dir.join("config/hql/theme")).ok()).flatten();
        self.theme = theme.and_then(|text| paint::Theme::read(&text)).unwrap_or_default();
        for entry in &mut entries {
            if entry.icon.is_none() {
                entry.icon = self.entries.iter().find(|e| e.id == entry.id).and_then(|e| e.icon.clone());
            }
            if let Some(extra) = self.extras.get(&entry.id) {
                entry.badges.extend(&extra.badges);
                entry.parent.clone_from(&extra.parent);
                entry.hidden = extra.hidden;
                entry.links.extend(extra.links.iter().cloned());
            }
        }
        if let Some(own) = entries.iter().find(|e| e.id == ID) {
            self.options = Options::read(&own.settings);
        }
        if !self.options.update_checker {
            entries.iter_mut().for_each(|e| e.update = None);
        }
        self.entries = entries;
        self.game_dir = game_dir;
        // The first list may come before the kept option values: they are read, then it is sent again.
        self.stale = !std::mem::replace(&mut self.ready, true);
        if self.stale
            && let Some(own) = self.own()
        {
            self.ask(Request::Refresh(own));
        }
    }

    /// Names and descriptions in the player's language, where a mod gives them.
    fn localise(&mut self, tr: &Translate<'_>) {
        for entry in &mut self.entries {
            if self.options.translate_names
                && let Some(name) = tr(&format!("modmenu.nameTranslation.{}", entry.id))
            {
                entry.name = name;
            }
            if self.options.translate_descriptions
                && let Some(text) = tr(&format!("modmenu.descriptionTranslation.{}", entry.id))
            {
                entry.description = text;
            }
        }
    }

    fn current(&self) -> Option<&Entry> {
        let id = self.selected.as_ref()?;
        self.entries.iter().find(|e| e.id == *id)
    }
    fn has_updates(&self) -> bool {
        self.entries.iter().any(|e| e.update.is_some())
    }

    // Drawing.

    pub fn draw(&mut self, draw: &mut dyn DrawContext, tr: &Translate<'_>, mouse: [f32; 2]) {
        self.localise(tr);
        paint::set_theme(self.theme);
        let size = draw.size();
        // A dialog takes the pointer from what is under it.
        let away = [-1.0, -1.0];
        let mut p = Painter::new(draw, tr, if self.dialog.is_some() { away } else { mouse });
        p.backdrop(size, self.in_world);
        match self.page {
            Page::Mods => self.draw_mods(&mut p, size),
            Page::Settings(index) => self.draw_settings(&mut p, size, index),
        }
        if self.dialog.is_some() {
            p.mouse = mouse;
            p.tooltip = None;
            self.draw_dialog(&mut p, size);
        }
        self.zones = p.finish(size);
    }

    /// Mod Menu's own arrangement: the title and the search over the list, the selected mod on
    /// the right, the buttons at the bottom.
    fn draw_mods(&mut self, p: &mut Painter<'_, Action>, [w, h]: [f32; 2]) {
        self.rows = model::rows(&self.entries, &self.options, &self.query, &self.open, p.tr);
        let shown = |id: &String| self.rows.iter().any(|r| self.entries[r.entry].id == *id);
        if !self.selected.as_ref().is_some_and(shown) {
            self.selected = self.rows.first().map(|r| self.entries[r.entry].id.clone());
            self.scrolls[Pane::Details as usize].at = 0.0;
        }
        let pane = (w / 2.0).floor() - 8.0;
        let title = p.say("modmenu.title");
        p.centred(&title, [0.0, 8.0, pane, 8.0], WHITE);

        let room = (pane - 52.0).clamp(20.0, 200.0);
        let left = ((pane - room) / 2.0).floor() - 11.0;
        self.draw_search(p, [left, 22.0, room, 20.0]);
        let toggle = [left + room + 2.0, 22.0, 20.0, 20.0];
        p.button(toggle, "", Action::Filters);
        for (i, long) in [10.0, 6.0, 2.0].into_iter().enumerate() {
            let colour = if self.filters { ORANGE } else { WHITE };
            let at = [toggle[0] + 10.0 - long / 2.0, 28.0 + i as f32 * 3.0, long, 1.0];
            p.fill(at, colour);
        }
        if p.hover(toggle) {
            p.tooltip = Some(p.say("modmenu.toggleFilterOptions"));
        }

        let mut top = 48.0;
        if self.filters {
            self.draw_filters(p, pane);
            top += 34.0;
        }
        let bottom = h - 36.0;
        p.panel([0.0, top, pane, bottom - top]);
        self.draw_list(p, [4.0, top + 2.0, pane - 6.0, bottom - top - 4.0]);
        self.draw_details(p, [w - pane, 48.0, pane, bottom - 48.0]);

        let each = ((w - 20.0) / 3.0).min(150.0).floor();
        let left = ((w - 3.0 * each - 8.0) / 2.0).floor();
        let at = |i: f32| [left + i * (each + 4.0), h - 28.0, each, 20.0];
        let (mods, config, done) =
            (p.say("modmenu.modsFolder"), p.say("modmenu.configsFolder"), p.say("gui.done"));
        p.button(at(0.0), &mods, Action::Ask(Request::ModsFolder));
        if p.hover(at(0.0)) {
            p.tooltip = Some(format!(
                "{mods}\n{} {}",
                p.say("modmenu.dropInfo.line1"),
                p.say("modmenu.dropInfo.line2")
            ));
        }
        p.button(at(1.0), &config, Action::Ask(Request::ConfigFolder));
        if p.hover(at(1.0)) {
            p.tooltip = Some(config);
        }
        p.primary(at(2.0), &done, Action::Ask(Request::Back));
    }

    fn draw_search(&mut self, p: &mut Painter<'_, Action>, field: Rect) {
        p.input(field, self.focused);
        p.zone(field, Action::Search);
        let inner = [field[0] + 5.0, field[1], field[2] - 10.0, field[3]];
        let y = field[1] + 6.0;
        let (focused, caret, all) = (self.focused, self.caret, self.all_selected);
        let lit = self.typed.is_none_or(|t| t.elapsed().as_millis() / 500 % 2 == 0);
        p.clipped(inner, |p| {
            if self.query.is_empty() && !focused {
                let hint = p.say("modmenu.search");
                p.text_in(&hint, inner[0], y, inner[2], FAINT);
                return;
            }
            let before: String = self.query.chars().take(caret).collect();
            // Keeps the caret in sight in a long search.
            let shift = (p.width(&before) - inner[2] + 2.0).max(0.0);
            if all {
                let wide = p.width(&self.query);
                p.fill([inner[0] - shift, y - 1.0, wide, 10.0], 0xFF8A_4A1E);
            }
            p.text(&self.query, inner[0] - shift, y, WHITE);
            if focused && lit {
                let at = inner[0] - shift + p.width(&before);
                p.fill([at, y - 1.0, 1.0, 10.0], ORANGE);
            }
        });
    }

    /// The sorting and libraries buttons, and how many mods show.
    fn draw_filters(&self, p: &mut Painter<'_, Action>, pane: f32) {
        let sorting = match self.options.sorting {
            Sorting::Ascending => "ascending",
            Sorting::Descending => "descending",
            Sorting::HasUpdate => "has_update",
        };
        let libraries = match self.options.libraries {
            Libraries::Shown => "true",
            Libraries::Hidden => "false",
            Libraries::WithConfig => "with_config",
        };
        let half = ((pane - 12.0) / 2.0).min(150.0).floor();
        let left = ((pane - 2.0 * half - 4.0) / 2.0).floor();
        for (i, (option, value)) in
            [("sorting", sorting), ("show_libraries", libraries)].into_iter().enumerate()
        {
            let name = p.say(&format!("option.modmenu.{option}"));
            let value = p.say(&format!("option.modmenu.{option}.{value}"));
            let rect = [left + i as f32 * (half + 4.0), 46.0, half, 18.0];
            let label = format!("{name}: {value}");
            p.button(rect, &label, self.own_setting(option));
            if p.hover(rect) {
                p.tooltip = Some(label);
            }
        }
        let summary = self.summary(p);
        p.centred(&summary, [0.0, 69.0, pane, 8.0], SOFT);
    }

    /// Presses one of the menu's own options.
    fn own_setting(&self, key: &str) -> Action {
        let own = self.entries.iter().find(|e| e.id == ID);
        own.and_then(|own| Some((own.index?, own.settings.iter().position(|s| s.key == key)?)))
            .map_or(Action::Nothing, |(i, j)| Action::Ask(Request::Press(i, j)))
    }

    fn summary(&self, p: &Painter<'_, Action>) -> String {
        let libraries =
            self.rows.iter().filter(|r| self.entries[r.entry].is(Badge::Library)).count();
        let mods = self.rows.len() - libraries;
        let form = |n: usize| if n == 1 { "1" } else { "n" };
        if libraries == 0 {
            p.say_with(&format!("modmenu.showingMods.{}", form(mods)), &[mods.to_string()])
        } else if mods == 0 {
            p.say_with(
                &format!("modmenu.showingLibraries.{}", form(libraries)),
                &[libraries.to_string()],
            )
        } else {
            p.say_with(
                &format!("modmenu.showingModsLibraries.{}.{}", form(mods), form(libraries)),
                &[mods.to_string(), libraries.to_string()],
            )
        }
    }

    fn scrolled(
        &mut self,
        p: &mut Painter<'_, Action>,
        pane: Pane,
        view: Rect,
        content: f32,
    ) -> (f32, f32) {
        let scroll = &mut self.scrolls[pane as usize];
        (scroll.view, scroll.content) = (view, content);
        scroll.set(scroll.at);
        scroll.handle = p.bar(view, content, scroll.at);
        if let Some([hx, hy, hw, hh]) = scroll.handle {
            p.zone([hx - 2.0, hy, hw + 3.0, hh], Action::Bar(pane));
        }
        (scroll.at, if scroll.handle.is_some() { view[2] - 6.0 } else { view[2] })
    }

    fn draw_list(&mut self, p: &mut Painter<'_, Action>, view: Rect) {
        let high = if self.options.compact_list { COMPACT } else { ROW };
        let (at, w) = self.scrolled(p, Pane::List, view, self.rows.len() as f32 * high);
        p.clipped(view, |p| {
            for (i, row) in self.rows.iter().enumerate() {
                let y = view[1] + i as f32 * high - at;
                if y + high > view[1] && y < view[1] + view[3] {
                    self.draw_row(p, row, [view[0], y, w, high - 1.0]);
                }
            }
        });
    }

    fn draw_row(&self, p: &mut Painter<'_, Action>, row: &Row, rect: Rect) {
        let e = &self.entries[row.entry];
        let [mut x, y, w, h] = rect;
        let right = x + w - 3.0;
        let compact = self.options.compact_list;
        p.card(rect, self.selected.as_ref() == Some(&e.id));
        p.zone(rect, Action::Select(e.id.clone()));
        x += 2.0 + row.depth as f32 * 12.0;
        if row.children > 0 {
            let open = !self.query.is_empty() || self.open.contains(&e.id);
            let fold = [x, y, 10.0, h];
            let colour = if p.hover(fold) { ORANGE } else { SOFT };
            p.arrow(x + 1.0, y + (h / 2.0).floor() - 4.0, open, colour);
            p.zone(fold, Action::Fold(e.id.clone()));
            x += 11.0;
        }
        let size = if compact { 18.0 } else { 32.0 };
        let icon = [x, y + ((h - size) / 2.0).floor(), size, size];
        p.icon(e.icon.as_ref(), &e.name, [icon[0], icon[1]], size);
        if self.options.quick_configure
            && e.configurable()
            && let Some(index) = e.index
        {
            if p.hover(icon) {
                p.fill(icon, 0xB01B_0D07);
                p.sliders(icon, ORANGE);
                p.tooltip = Some(p.say("modmenu.configure"));
            }
            p.zone(icon, Action::Show(Page::Settings(index)));
        }
        x += size + 4.0;

        let room = right - x;
        let colour = match (&e.problem, e.on) {
            (Some(_), _) => RED,
            (None, true) => WHITE,
            (None, false) => FAINT,
        };
        let mark = if e.update.is_some() { 8.0 } else { 0.0 };
        let name = p.text_in(&e.name, x, y + 2.0, room - mark, colour);
        if mark > 0.0 {
            p.fill([x + name + 3.0, y + 4.0, 4.0, 4.0], ORANGE);
        }
        self.draw_badges(p, e, x + name + mark + 4.0, y, right);
        if compact {
            p.text_in(&e.version, x, y + 11.0, room, FAINT);
            return;
        }
        let mut lines = model::wrap(e.summary(), room, &|s| p.width(s));
        if lines.len() > 2 {
            let rest = lines.split_off(1).join(" ");
            lines.push(rest);
        }
        for (i, line) in lines.iter().enumerate() {
            p.text_in(line, x, y + 13.0 + i as f32 * 10.0, room, SOFT);
        }
    }

    fn draw_badges(&self, p: &mut Painter<'_, Action>, e: &Entry, mut x: f32, y: f32, right: f32) {
        if self.options.hide_badges {
            return;
        }
        for badge in &e.badges {
            let label = p.say(badge.key());
            if x + p.width(&label) + 6.0 > right {
                break;
            }
            x += p.badge(x, y, &label, badge_colour(*badge)) + 3.0;
        }
    }

    fn draw_details(&mut self, p: &mut Painter<'_, Action>, [x, y, w, h]: Rect) {
        let Some(e) = self.current().cloned() else {
            let empty = p.say("modmenu.horizon.nothing");
            p.centred(&empty, [x, y, w, h], SOFT);
            return;
        };
        p.icon(e.icon.as_ref(), &e.name, [x, y], 32.0);
        let tx = x + 36.0;
        let mut right = x + w - 6.0;
        if let (true, false, Some(index)) =
            (e.configurable(), self.options.hide_config_buttons, e.index)
        {
            let rect = [right - 20.0, y, 20.0, 20.0];
            p.primary(rect, "", Action::Show(Page::Settings(index)));
            p.sliders(rect, INK);
            if p.hover(rect) {
                p.tooltip = Some(p.say("modmenu.configure"));
            }
            right -= 24.0;
        }
        let room = right - tx;
        let name = p.text_in(&e.name, tx, y + 1.0, room, WHITE);
        let title = [tx, y, name, 10.0];
        p.zone(title, Action::Ask(Request::Copy(e.id.clone())));
        if p.hover(title) {
            p.tooltip = Some(p.say_with("modmenu.modIdToolTip", std::slice::from_ref(&e.id)));
        }
        self.draw_badges(p, &e, tx + name + 4.0, y - 1.0, right);
        if !e.version.is_empty() {
            let numeric = e.version.starts_with(|c: char| c.is_ascii_digit());
            let version = if numeric { format!("v{}", e.version) } else { e.version.clone() };
            p.text_in(&version, tx, y + 12.0, room, SOFT);
        }
        if !e.authors.is_empty() {
            let by = p.say_with("modmenu.authorPrefix", &[e.authors.join(", ")]);
            let wide = p.text_in(&by, tx, y + 23.0, room, SOFT);
            if p.hover([tx, y + 22.0, wide, 10.0]) {
                p.tooltip = Some(by);
            }
        }

        // Mod Menu's two link buttons, always there, dimmed without a link.
        let half = ((w - 10.0) / 2.0).min(200.0).floor();
        for (i, (key, url)) in
            [("modmenu.website", &e.homepage), ("modmenu.issues", &e.issues)].into_iter().enumerate()
        {
            let rect = [x + i as f32 * (half + 4.0), y + 37.0, half, 20.0];
            let label = p.say(key);
            match url {
                Some(url) => p.button(rect, &label, Action::Ask(Request::Link(url.clone()))),
                None => p.disabled(rect, &label),
            }
        }
        let panel = [x, y + 61.0, w, h - 61.0];
        p.panel(panel);
        let view = [x, panel[1] + 3.0, w - 2.0, panel[3] - 6.0];
        let lines = self.detail_lines(p, &e, w - 18.0);
        let (at, _) = self.scrolled(p, Pane::Details, view, lines.len() as f32 * 10.0 + 2.0);
        p.clipped(view, |p| {
            for (i, (text, colour, action)) in lines.into_iter().enumerate() {
                let y = view[1] + 1.0 + i as f32 * 10.0 - at;
                if y + 10.0 <= view[1] || y >= view[1] + view[3] {
                    continue;
                }
                let left = x + 5.0;
                p.text(&text, left, y, colour);
                if let Some(action) = action {
                    let wide = p.width(&text);
                    let rect = [left, y - 1.0, wide, 10.0];
                    let line = if p.hover(rect) { WHITE } else { colour };
                    p.fill([left, y + 8.0, wide, 1.0], line);
                    p.zone(rect, action);
                }
            }
        });
    }

    /// The scrolling text of the details: each line, its colour, and what a click on it does.
    fn detail_lines(
        &self,
        p: &Painter<'_, Action>,
        e: &Entry,
        width: f32,
    ) -> Vec<(String, u32, Option<Action>)> {
        let mut out: Vec<(String, u32, Option<Action>)> = Vec::new();
        let mut put = |text: &str, colour: u32, action: Option<Action>| {
            for line in model::wrap(text, width, &|s| p.width(s)) {
                out.push((line, colour, action.clone()));
            }
        };
        let link = |url: &str| Some(Action::Ask(Request::Link(url.to_owned())));
        if let Some(problem) = &e.problem {
            put(problem, RED, None);
            put(" ", SOFT, None);
        } else if !e.on {
            put(&p.say("modmenu.horizon.off"), GOLD, None);
            put(" ", SOFT, None);
        }
        for (key, args) in &e.warnings {
            put(&p.say_with(key, args), GOLD, None);
            put(" ", SOFT, None);
        }
        if let Some((version, page)) = &e.update {
            put(&p.say("modmenu.hasUpdate"), BLUE, None);
            let text = p.say_with("modmenu.install_version", std::slice::from_ref(version));
            put(&text, BLUE, if page.is_empty() { None } else { link(page) });
            put(" ", SOFT, None);
        }
        let child = |c: &&Entry| c.parent.as_ref() == Some(&e.id) && c.update.is_some();
        if self.entries.iter().find(child).is_some() {
            put(&p.say("modmenu.childHasUpdate"), BLUE, None);
            put(" ", SOFT, None);
        }
        if !e.description.is_empty() {
            put(&e.description, WHITE, None);
            put(" ", SOFT, None);
        }
        if !self.options.hide_links && !e.links.is_empty() {
            put(&p.say("modmenu.links"), SOFT, None);
            for (key, url) in &e.links {
                put(&p.say(key), ORANGE, link(url));
            }
            put(" ", SOFT, None);
        }
        if !self.options.hide_license && !e.license.is_empty() {
            put(&p.say("modmenu.license"), SOFT, None);
            match &e.license_url {
                Some(url) => put(&e.license, ORANGE, link(url)),
                None => put(&e.license, WHITE, None),
            }
            put(" ", SOFT, None);
        }
        if !self.options.hide_credits && (!e.authors.is_empty() || !e.credits.is_empty()) {
            put(&p.say("modmenu.credits"), SOFT, None);
            for author in &e.authors {
                put(author, WHITE, None);
            }
            if !e.credits.is_empty() {
                put(&e.credits, WHITE, None);
            }
            if e.is(Badge::Minecraft) {
                put(&p.say("modmenu.viewCredits"), ORANGE, Some(Action::Ask(Request::Credits)));
            }
        }
        out
    }

    fn draw_settings(&mut self, p: &mut Painter<'_, Action>, [w, h]: [f32; 2], index: usize) {
        let done = p.say("gui.done");
        let wide = 200.0_f32.min(w - 20.0);
        let button = [((w - wide) / 2.0).floor(), h - 28.0, wide, 20.0];
        p.primary(button, &done, Action::Show(Page::Mods));
        let Some(e) = self.entries.iter().find(|e| e.index == Some(index)).cloned() else {
            return;
        };
        p.centred(&e.name, [0.0, 12.0, w, 8.0], WHITE);
        if e.has_keys {
            let label = p.say("controls.keybinds.title");
            let wide = (p.width(&label) + 14.0).min(w / 4.0);
            let rect = [w - wide - 6.0, 6.0, wide, 20.0];
            p.button(rect, &label, Action::Ask(Request::KeyBinds));
        }
        p.panel([0.0, 32.0, w, h - 68.0]);

        // Headings where the section changes, as the settings were registered.
        let mut lines: Vec<(Option<String>, usize)> = Vec::new();
        let mut last = None;
        for (j, setting) in e.settings.iter().enumerate() {
            if setting.category != last {
                last.clone_from(&setting.category);
                if let Some(category) = &last {
                    lines.push((Some(category.clone()), j));
                }
            }
            lines.push((None, j));
        }
        let column = 340.0_f32.min(w - 16.0);
        let left = ((w - column) / 2.0).floor();
        let view = [left, 34.0, column + 6.0, h - 72.0];
        let (at, _) = self.scrolled(p, Pane::Settings, view, lines.len() as f32 * 22.0);
        let column = column - 4.0;
        p.clipped(view, |p| {
            for (i, (heading, j)) in lines.into_iter().enumerate() {
                let y = view[1] + i as f32 * 22.0 - at;
                if y + 22.0 <= view[1] || y >= view[1] + view[3] {
                    continue;
                }
                match heading {
                    Some(key) => {
                        let text = p.say(&key);
                        p.centred(&text, [left, y + 9.0, column, 8.0], ORANGE);
                    }
                    None => {
                        draw_setting(p, &e.settings[j], [left, y, column, 21.0], (index, j));
                    }
                }
            }
        });
    }

    fn draw_dialog(&mut self, p: &mut Painter<'_, Action>, [w, h]: [f32; 2]) {
        let Some(dialog) = &self.dialog else { return };
        p.fill([0.0, 0.0, w, h], 0xB010_0704);
        p.zone([0.0, 0.0, w, h], Action::Nothing);
        let wide = (w - 20.0).min(280.0);
        let mut lines = Vec::new();
        match dialog {
            Dialog::Confirm(files) => {
                lines.extend(model::wrap(&p.say("modmenu.dropConfirm"), wide - 20.0, &|s| p.width(s)));
                lines.push(String::new());
                let name = |(path, _): &(PathBuf, Package)| file_name(path);
                lines.extend(files.iter().take(6).map(name));
                if files.len() > 6 {
                    lines.push(format!("+{}", files.len() - 6));
                }
            }
            Dialog::Done(text, next) => {
                let text = format!("{text}\n\n{}", p.say(next));
                lines.extend(model::wrap(&text, wide - 20.0, &|s| p.width(s)));
            }
        }
        let high = lines.len() as f32 * 10.0 + 46.0;
        let (x, y) = (((w - wide) / 2.0).floor(), ((h - high) / 2.0).floor());
        p.fill([x - 1.0, y - 1.0, wide + 2.0, high + 2.0], ORANGE);
        p.fill([x, y, wide, high], 0xFF2A_1710);
        for (i, line) in lines.iter().enumerate() {
            p.text_in(line, x + 10.0, y + 10.0 + i as f32 * 10.0, wide - 20.0, WHITE);
        }
        let half = (wide - 24.0) / 2.0;
        let row = y + high - 28.0;
        if matches!(dialog, Dialog::Confirm(_)) {
            let (yes, no) = (p.say("gui.yes"), p.say("gui.no"));
            p.primary([x + 10.0, row, half, 18.0], &yes, Action::Install);
            p.button([x + 14.0 + half, row, half, 18.0], &no, Action::Dismiss);
        } else {
            let done = p.say("gui.done");
            p.primary([x + 10.0, row, wide - 20.0, 18.0], &done, Action::Dismiss);
        }
    }

    /// The button this mod adds to the title and pause screens, and the count in the title's
    /// corner. Gives the button's box, for its click.
    pub fn draw_shortcut(
        &self,
        draw: &mut dyn DrawContext,
        tr: &Translate<'_>,
        mouse: [f32; 2],
        title: bool,
    ) -> Option<Rect> {
        let place_in_row = self.row_end?;
        let size = draw.size();
        paint::set_theme(self.theme);
        let mut p: Painter<'_, Action> = Painter::new(draw, tr, mouse);
        let n = model::count(&self.entries, &self.options);
        let egg = self.options.easter_eggs && (n == 69 || n == 420);
        let place = self.options.count_place;
        if title && matches!(place, CountPlace::Corner | CountPlace::Both) {
            let secret = format!("modmenu.mods.{n}.secret");
            let key = match (egg, n) {
                (true, _) => secret.as_str(),
                (_, 1) => "modmenu.mods.1",
                _ => "modmenu.mods.n",
            };
            let text = p.say_with(key, &[n.to_string()]);
            p.draw.text(text.trim(), [2.0, size[1] - 20.0], WHITE, true);
        }
        let style = if title { self.options.title_button } else { self.options.pause_button };
        if style == ButtonStyle::Hidden {
            return None;
        }
        let mut label = p.say("modmenu.title");
        if matches!(place, CountPlace::Button | CountPlace::Both) {
            let secret = format!("modmenu.loaded.{n}.secret");
            let key = if egg { secret.as_str() } else { "modmenu.loaded.short" };
            label = format!("{label} {}", p.say_with(key, &[n.to_string()])).trim().to_owned();
        }
        if style == ButtonStyle::Icon {
            return Some(self.draw_row_icon(draw, place_in_row, label, mouse));
        }
        let rect = [6.0, 6.0, p.width(&label) + 18.0, 20.0];
        p.button(rect, "", Action::Nothing);
        p.centred(&label, rect, WHITE);
        if self.options.update_badge && self.has_updates() {
            p.fill([rect[0] + rect[2] - 4.0, 4.0, 6.0, 6.0], ORANGE);
        }
        Some(rect)
    }

    /// One more icon in the screen's row: the game's own button with Mod Menu's sign on it.
    fn draw_row_icon(
        &self,
        draw: &mut dyn DrawContext,
        [x, y]: [f32; 2],
        label: String,
        mouse: [f32; 2],
    ) -> Rect {
        let rect = [x, y, 20.0, 20.0];
        let hover = inside(rect, mouse);
        // Neither text can be nested too deep, the only thing these two refuse.
        let _ = draw.widget_button(rect, &Text::literal(""), true, hover);
        draw.sprite("modmenu:gui/sprites/mods", [0.0, 0.0, 20.0, 20.0], rect, None);
        if self.options.update_badge && self.has_updates() {
            draw.fill([x + 15.0, y - 1.0, 6.0, 6.0], paint::ink(ORANGE));
        }
        if hover {
            let _ = draw.gui_tooltip(&[Text::literal(label)], mouse);
        }
        rect
    }

    // Input.

    pub fn press(&mut self, mouse: [f32; 2], button: i32) {
        if button == 3 {
            self.escape();
            return;
        }
        if button != 0 {
            return;
        }
        let hit = self.zones.iter().rev().find(|(rect, _)| inside(*rect, mouse));
        let action = hit.map(|(_, action)| action.clone());
        self.focused = action == Some(Action::Search);
        self.all_selected = false;
        let Some(action) = action else { return };
        if !matches!(action, Action::Search | Action::Bar(_) | Action::Nothing | Action::Ask(Request::Press(..))) {
            self.ask(Request::Sound);
        }
        match action {
            Action::Nothing => {}
            Action::Ask(request) => {
                if matches!(request, Request::Press(..)) {
                    self.ask(Request::Sound);
                }
                self.away |=
                    matches!(request, Request::Link(_) | Request::KeyBinds | Request::Credits);
                self.ask(request);
                self.stale = true;
            }
            Action::Show(page) => self.show(page),
            Action::Select(id) => self.select(id),
            Action::Fold(id) => {
                if !self.open.remove(&id) {
                    self.open.insert(id);
                }
            }
            Action::Filters => self.filters = !self.filters,
            Action::Search => {
                self.caret = self.query.chars().count();
                self.typed = Some(Instant::now());
            }
            Action::Slider(i, j, rect) => {
                self.drag = Some(Drag::Slider(i, j, rect));
                self.drag(mouse);
            }
            Action::Bar(pane) => {
                if let Some(handle) = self.scrolls[pane as usize].handle {
                    self.drag = Some(Drag::Bar(pane, mouse[1] - handle[1]));
                }
            }
            Action::Install => self.install(),
            Action::Dismiss => self.dialog = None,
        }
    }

    pub fn drag(&mut self, mouse: [f32; 2]) {
        match self.drag.clone() {
            Some(Drag::Slider(i, j, [x, _, w, _])) => {
                let at = ((mouse[0] - x - 3.0) / (w - 6.0)).clamp(0.0, 1.0);
                self.ask(Request::Slide(i, j, at));
                self.stale = true;
            }
            Some(Drag::Bar(pane, held)) => {
                let scroll = &mut self.scrolls[pane as usize];
                if let Some(handle) = scroll.handle {
                    let travel = (scroll.view[3] - handle[3]).max(1.0);
                    let at = (mouse[1] - held - scroll.view[1]) / travel;
                    scroll.set(at * (scroll.content - scroll.view[3]));
                }
            }
            None => {}
        }
    }
    pub fn release(&mut self) {
        self.drag = None;
    }
    pub fn wheel(&mut self, mouse: [f32; 2], amount: f32) {
        if self.dialog.is_some() {
            return;
        }
        let panes: &[Pane] = match self.page {
            Page::Mods => &[Pane::List, Pane::Details],
            Page::Settings(_) => &[Pane::Settings],
        };
        for &pane in panes {
            let scroll = &mut self.scrolls[pane as usize];
            if inside(scroll.view, mouse) {
                scroll.set(scroll.at - amount * 20.0);
            }
        }
    }

    fn show(&mut self, page: Page) {
        if let Page::Settings(index) = page
            && let Some(entry) = self.entries.iter().find(|e| e.index == Some(index)).filter(|e| opens_itself(e))
        {
            return self.ask(Request::Own(entry.id.clone()));
        }
        self.page = page;
        self.scrolls[Pane::Settings as usize].at = 0.0;
        self.focused = false;
        self.stale = true;
        if let Page::Settings(index) = page {
            self.ask(Request::Refresh(index));
        }
    }
    fn select(&mut self, id: String) {
        if self.selected.as_ref() != Some(&id) {
            self.scrolls[Pane::Details as usize].at = 0.0;
        }
        self.selected = Some(id);
    }
    /// Escape: closes what is on top, one thing at a time.
    fn escape(&mut self) {
        self.away = false;
        if self.dialog.take().is_some() {
        } else if self.page != Page::Mods {
            self.show(Page::Mods);
        } else {
            self.ask(Request::Back);
        }
    }

    /// The up and down keys.
    fn step(&mut self, down: bool) {
        let at = self.rows.iter().position(|r| Some(&self.entries[r.entry].id) == self.selected.as_ref());
        let next = match (at, down) {
            (Some(at), true) => (at + 1).min(self.rows.len() - 1),
            (Some(at), false) => at.saturating_sub(1),
            (None, _) => 0,
        };
        let Some(row) = self.rows.get(next) else { return };
        self.select(self.entries[row.entry].id.clone());
        let high = if self.options.compact_list { COMPACT } else { ROW };
        let scroll = &mut self.scrolls[Pane::List as usize];
        let top = next as f32 * high;
        if top < scroll.at {
            scroll.set(top);
        } else if top + high > scroll.at + scroll.view[3] {
            scroll.set(top + high - scroll.view[3]);
        }
    }

    /// A key press. `paste` and `copy` reach the clipboard.
    pub fn key(
        &mut self,
        key: &str,
        control: bool,
        paste: &dyn Fn() -> Option<String>,
        copy: &dyn Fn(&str),
    ) {
        let key = key.strip_prefix("key.keyboard.").unwrap_or(key);
        match key {
            "escape" => return self.escape(),
            "enter" | "keypad.enter" if matches!(self.dialog, Some(Dialog::Confirm(_))) => {
                return self.install();
            }
            "enter" | "keypad.enter" if self.dialog.is_some() => {
                self.dialog = None;
                return;
            }
            _ if self.dialog.is_some() || self.page != Page::Mods => return,
            "up" => return self.step(false),
            "down" => return self.step(true),
            "enter" | "keypad.enter" => {
                let current = self.current().filter(|e| e.configurable()).and_then(|e| e.index);
                if let Some(index) = current {
                    self.show(Page::Settings(index));
                }
                return;
            }
            "f" if control => {
                (self.focused, self.all_selected) = (true, !self.query.is_empty());
                return;
            }
            _ => {}
        }
        if !self.focused {
            return;
        }
        self.typed = Some(Instant::now());
        let length = self.query.chars().count();
        let all = std::mem::take(&mut self.all_selected);
        match key {
            "a" if control => {
                self.all_selected = length > 0;
                self.caret = length;
            }
            "c" if control => {
                copy(&self.query);
                self.all_selected = all;
            }
            "x" if control => {
                copy(&self.query);
                self.set_query(String::new(), 0);
            }
            "v" if control => {
                self.all_selected = all;
                for c in paste().unwrap_or_default().chars() {
                    self.insert(c);
                }
            }
            "backspace" | "delete" if all => self.set_query(String::new(), 0),
            "backspace" if self.caret > 0 => self.remove(self.caret - 1),
            "delete" if self.caret < length => self.remove(self.caret),
            "left" => self.caret = self.caret.saturating_sub(1),
            "right" => self.caret = (self.caret + 1).min(length),
            "home" => self.caret = 0,
            "end" => self.caret = length,
            _ => self.all_selected = all,
        }
    }
    fn set_query(&mut self, query: String, caret: usize) {
        (self.query, self.caret) = (query, caret);
        self.scrolls[Pane::List as usize].at = 0.0;
    }
    fn remove(&mut self, at: usize) {
        let kept = self.query.chars().enumerate().filter(|(i, _)| *i != at).map(|(_, c)| c).collect();
        self.set_query(kept, at);
    }
    fn insert(&mut self, c: char) {
        if std::mem::take(&mut self.all_selected) {
            self.set_query(String::new(), 0);
        }
        if c.is_control() || self.query.chars().count() >= 64 {
            return;
        }
        let mut letters: Vec<char> = self.query.chars().collect();
        letters.insert(self.caret, c);
        self.set_query(letters.into_iter().collect(), self.caret + 1);
    }
    /// A typed character; typing on the list starts a search.
    pub fn typed(&mut self, c: char) {
        if self.dialog.is_some() || self.page != Page::Mods || c.is_control() {
            return;
        }
        if !self.focused {
            (self.focused, self.caret) = (true, self.query.chars().count());
        }
        self.typed = Some(Instant::now());
        self.insert(c);
    }

    // Dropped files.

    /// A file dropped on the window. Files dropped together are asked about together.
    pub fn dropped(&mut self, path: &Path) {
        let kind = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("hmod"))
            .then(|| std::fs::read(path).ok())
            .flatten()
            .and_then(|bytes| model::package(&bytes));
        match (kind, &mut self.dialog) {
            (Some(kind), Some(Dialog::Confirm(files))) => files.push((path.to_owned(), kind)),
            (Some(kind), _) => self.dialog = Some(Dialog::Confirm(vec![(path.to_owned(), kind)])),
            (None, Some(Dialog::Confirm(_))) => {}
            (None, _) => {
                self.dialog = Some(Dialog::Done(file_name(path), "modmenu.horizon.not_a_mod"));
            }
        }
    }

    /// Copies the files the player accepted. A file already there is never replaced.
    fn install(&mut self) {
        let Some(Dialog::Confirm(files)) = self.dialog.take() else { return };
        let mut report = Vec::new();
        for (path, kind) in files {
            let folder = self.game_dir.join(match kind {
                Package::Native => "horizon-native-mods",
                Package::Other => "horizon-mods",
            });
            let name = file_name(&path);
            let result = std::fs::create_dir_all(&folder).and_then(|()| {
                let mut from = std::fs::File::open(&path)?;
                let mut to = std::fs::File::create_new(folder.join(&name))?;
                std::io::copy(&mut from, &mut to)
            });
            report.push(match result {
                Ok(_) => format!("{name}: OK"),
                Err(error) => format!("{name}: {error}"),
            });
        }
        self.dialog = Some(Dialog::Done(report.join("\n"), "modmenu.horizon.next"));
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn badge_colour(badge: Badge) -> u32 {
    match badge {
        Badge::Library => GREEN,
        Badge::Client => BLUE,
        Badge::Deprecated => RED,
        Badge::Modpack => 0xFFD8_A6FF,
        Badge::Minecraft => GOLD,
    }
}

fn draw_setting(
    p: &mut Painter<'_, Action>,
    setting: &Setting,
    rect: Rect,
    (index, j): (usize, usize),
) {
    let [x, y, w, h] = rect;
    p.card(rect, false);
    let wide = (w * 0.45).min(130.0).floor();
    let control = [x + w - wide - 4.0, y + 2.0, wide, h - 4.0];
    let label = p.say(&setting.label);
    p.text_in(&label, x + 6.0, y + 6.0, w - wide - 16.0, WHITE);
    let press = Action::Ask(Request::Press(index, j));
    match &setting.value {
        Value::Toggle(on) => match (p.tr)(&format!("{}.{on}", setting.label)) {
            // Mod Menu names both sides of its switches.
            Some(text) => {
                let lit = *on != setting.key.starts_with("hide_");
                p.switch(x + w - 30.0, y + 4.0, lit);
                let short = model::fit(&text, wide - 36.0, &|s| p.width(s));
                let left = x + w - 36.0 - p.width(&short);
                p.text(&short, left, y + 6.0, SOFT);
                p.zone(rect, press);
            }
            None => {
                p.switch(x + w - 30.0, y + 4.0, *on);
                p.zone(rect, press);
            }
        },
        Value::Choice { options, index } => {
            let text = options.get(*index).map(|key| p.say(key)).unwrap_or_default();
            p.button(control, &text, press);
        }
        Value::Range { .. } => {
            let text = setting.value.number();
            let room = 34.0;
            let track = [control[0], control[1], wide - room, control[3]];
            p.slider(track, setting.value.fraction());
            p.text_in(&text, track[0] + track[2] + 5.0, y + 6.0, room - 5.0, SOFT);
            p.zone(track, Action::Slider(index, j, track));
        }
        Value::Text(text) => {
            p.text_in(text, control[0], y + 6.0, wide, SOFT);
        }
        Value::Color(rgb) => {
            p.swatch([x + w - 30.0, y + 3.0, 24.0, 13.0], *rgb);
            p.zone(rect, press);
        }
    }
    if p.hover(rect)
        && let Some(tip) = setting.tooltip.as_deref().and_then(p.tr)
    {
        p.tooltip = Some(tip);
    }
}
