//! The config screen Fabric mods built on Puzzles Lib open from Mod Menu: Puzzles Lib's
//! `FabricConfigurationScreen` over Forge Config API Port's `ConfigurationScreen` (26.3), for Horizon.
//! Widgets and drawing come from the `cloth` crate (vanilla Button, EditBox, slider).
//!
//! Every value type a mod here defines is covered: booleans, enums, ints (slider under 256 steps,
//! else a box), doubles and string lists. Undo, Reset, the section and list screens, tooltips and
//! saving work as in Java. Restart prompts never show (the wrapper clears them).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::thread::LocalKey;

use cloth::gfx::{Cx, Dim, Gfx, KeyEvent, MouseEvent, colored, styled};
use cloth::widgets::{Button, EditBox, Slider};
use mod_api::{ClientHost, DrawContext, Flow, Host, ScreenRenderPostEvent, Text};
use puzzleslib::config::{ConfigHolder, ConfigSpec, ConfigType, Entry, Kind, Value, fmt_double, title_case};

const HEADER: i32 = 33;
const ITEM: i32 = 25;
const SCROLL_RATE: f64 = 12.5;
const WHITE: u32 = 0xFFFF_FFFF;
const TEXT_COLOR: u32 = 0xFFE0_E0E0;
const ERROR_COLOR: u32 = 0xFFFF_0000;

/// Whether the server config can be edited: not loaded without a world, fixed on a remote server.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Server {
    NotLoaded,
    Online,
    Editable,
}

fn ui(key: &str) -> Text {
    Text::translate(format!("neoforge.configuration.uitext.{key}"), vec![])
}

/// `getTranslationComponent`: the entry's `.translation("armorposer.config.<key>")`.
fn label(key: &str) -> Text {
    // The sections are named "General", their translations "armorposer.config.general".
    let mut name = key.to_owned();
    name[..1].make_ascii_lowercase();
    Text::translate_with_fallback(format!("armorposer.config.{name}"), title_case(key), vec![])
}

/// `getTooltipComponent`: the name in bold, then the `.tooltip` translation (the comment without
/// one), then the range when the tooltip is translated.
fn tooltip_of(key: &str, comment: &str, range: Option<String>) -> Vec<Text> {
    let mut out = vec![styled(label(key), |s| s.bold = Some(true))];
    out.push(Text::literal(""));
    out.push(Text::translate_with_fallback(format!("armorposer.config.{key}.tooltip"), comment, vec![]));
    if let Some(range) = range {
        out.push(Text::literal(""));
        out.push(colored(Text::translate("neoforge.configuration.uitext.rangetooltip", vec![Text::literal(range)]), "gray"));
    }
    out
}

fn section_tooltip(holder: &ConfigHolder, section: &str) -> Vec<Text> {
    let key = key_of(section);
    tooltip_of(key, holder.section_comment(section).unwrap_or(""), None)
}

fn tooltip(entry: &Entry, key: &str) -> Vec<Text> {
    // Only the lines a `ValueSpec`'s comment holds; the range lines are the file's own.
    let comment = entry.comment_lines();
    let comment: Vec<&str> = comment
        .iter()
        .map(String::as_str)
        .filter(|l| !l.starts_with(" Default: ") && !l.starts_with(" Range: "))
        .collect();
    let range = match entry.kind {
        Kind::Int { min, max } => Some(format!("{min} ~ {max}")),
        Kind::Double { min, max } => Some(format!("{} ~ {}", fmt_double(min), fmt_double(max))),
        _ => None,
    };
    tooltip_of(key, &comment.join("\n"), range)
}

fn key_of(path: &str) -> &str {
    path.rsplit_once('.').map_or(path, |(_, k)| k)
}

fn section_of(path: &str) -> &str {
    path.rsplit_once('.').map_or("", |(s, _)| s)
}

/// `Integer.decode`.
fn decode(s: &str) -> Option<i64> {
    let (sign, s) = match s.strip_prefix('-') {
        Some(r) => (-1, r),
        None => (1, s.strip_prefix('+').unwrap_or(s)),
    };
    if s.starts_with(['-', '+']) {
        return None;
    }
    let v = if let Some(h) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).or_else(|| s.strip_prefix('#')) {
        i64::from_str_radix(h, 16).ok()?
    } else if s.len() > 1 && s.starts_with('0') {
        i64::from_str_radix(&s[1..], 8).ok()?
    } else {
        s.parse().ok()?
    };
    let v = sign * v;
    i32::try_from(v).ok().map(i64::from)
}

/// What a box's text means for `entry`, when it is valid.
fn parse(entry: &Entry, text: &str) -> Option<Value> {
    match entry.kind {
        Kind::Int { min, max } => decode(text).filter(|v| (min..=max).contains(v)).map(Value::Int),
        Kind::Double { min, max } => {
            let t = text.trim().trim_end_matches(['d', 'D', 'f', 'F']);
            t.parse::<f64>().ok().filter(|v| (min..=max).contains(v)).map(Value::Double)
        }
        _ => None,
    }
}

enum Step {
    Values(Vec<(&'static str, Value)>),
    List(Vec<String>),
}

enum Control {
    Header,
    Cycle(Button, &'static str),
    Slider(Slider, &'static str, i64, i64),
    Number(EditBox, &'static str),
    /// A list element; `orig` is what `source.get()` gives until the next rebuild.
    Item(EditBox, usize, String),
    Section(Button, String),
    List(Button, &'static str),
    Add(Button),
    File(Button, ConfigType),
}

impl Control {
    fn dim_mut(&mut self) -> Option<&mut Dim> {
        match self {
            Control::Header => None,
            Control::Cycle(b, _) | Control::Section(b, _) | Control::List(b, _) | Control::Add(b) | Control::File(b, _) => {
                Some(&mut b.dim)
            }
            Control::Slider(s, ..) => Some(&mut s.dim),
            Control::Number(e, _) | Control::Item(e, ..) => Some(&mut e.dim),
        }
    }
}

/// `ListLabelWidget`.
struct Mover {
    up: Button,
    down: Button,
    del: Button,
    idx: usize,
}

struct Row {
    label: Option<Text>,
    mover: Option<Mover>,
    tip: Vec<Text>,
    control: Control,
    y: i32,
}

impl Row {
    fn new(label: Option<Text>, tip: Vec<Text>, control: Control) -> Self {
        Row { label, mover: None, tip, control, y: 0 }
    }
}

/// One `OptionsSubScreen`: the file list, a section or a list of values.
struct Page {
    config: Option<ConfigType>,
    section: String,
    list: Option<&'static str>,
    items: Vec<String>,
    title: Text,
    rows: Vec<Row>,
    undo: Vec<Step>,
    /// `undoButton != null`: the footer has Undo, Reset and Done.
    undoable: bool,
    changed: bool,
    scroll: f64,
    focus: Option<usize>,
    children: HashMap<String, Page>,
    undo_button: Button,
    reset_button: Button,
    done: Button,
}

impl Page {
    fn new(config: Option<ConfigType>, section: String, title: Text) -> Self {
        Page {
            config,
            section,
            list: None,
            items: Vec::new(),
            title,
            rows: Vec::new(),
            undo: Vec::new(),
            undoable: false,
            changed: false,
            scroll: 0.0,
            focus: None,
            children: HashMap::new(),
            undo_button: Button::new(120),
            reset_button: Button::new(120),
            done: Button::new(200),
        }
    }
}

pub struct ConfigScreen {
    holder: &'static ConfigHolder,
    /// The mod's display name.
    name: String,
    server: Server,
    /// The open screens' chain from the root: the root page, then the keys of the open children.
    root: Page,
    path: Vec<String>,
    /// Java goes straight to the only config, and back from it leaves the screen.
    single: bool,
    width: i32,
    height: i32,
    closed: bool,
    pending_save: Vec<ConfigType>,
    scrolling_bar: bool,
}

fn spec_of(holder: &'static ConfigHolder, config: ConfigType) -> Option<&'static ConfigSpec> {
    holder.specs().iter().find(|s| s.config_type == config)
}

fn entry_of(holder: &'static ConfigHolder, config: ConfigType, path: &str) -> Option<&'static Entry> {
    spec_of(holder, config)?.entries.iter().find(|e| e.path == path)
}

fn list_of(holder: &ConfigHolder, path: &str) -> Vec<String> {
    match holder.get(path) {
        Value::List(l) => l,
        _ => Vec::new(),
    }
}

fn crumb(parent: &Text, key: &str) -> Text {
    let sep = styled(ui("breadcrumb.separator"), |s| {
        s.color = Some("gold".into());
        s.bold = Some(true);
    });
    Text::translate(
        "neoforge.configuration.uitext.breadcrumb.order",
        vec![parent.clone(), sep, label(key)],
    )
}

/// `rebuild()`: the page's widgets from the current values.
fn rebuild(holder: &'static ConfigHolder, _server: Server, page: &mut Page) {
    page.rows.clear();
    page.focus = None;
    let Some(config) = page.config else {
        // `ConfigurationScreen.addOptions`, in `ModConfig.Type` order.
        for config in [ConfigType::Common, ConfigType::Client] {
            if spec_of(holder, config).is_none() {
                continue;
            }
            let group = if config == ConfigType::Common { "common" } else { "client" };
            let text = styled(ui(group), |s| s.underlined = Some(true));
            page.rows.push(Row::new(Some(text), Vec::new(), Control::Header));
            let button = Button::new(310);
            let tip = vec![colored(
                Text::translate("neoforge.configuration.uitext.filenametooltip", vec![Text::literal(holder.file_name(config))]),
                "gray",
            )];
            page.rows.push(Row::new(None, tip, Control::File(button, config)));
        }
        return;
    };
    let Some(spec) = spec_of(holder, config) else { return };
    if page.list.is_some() {
        let count = page.items.len();
        for (idx, value) in page.items.iter().enumerate() {
            let mut b = EditBox::new(value, 150, 20);
            b.text_color = TEXT_COLOR;
            let mut row = Row::new(
                Some(Text::translate("neoforge.configuration.uitext.listelement", vec![Text::literal(idx.to_string())])),
                Vec::new(),
                Control::Item(b, idx, value.clone()),
            );
            let mut up = Button::new(20);
            let mut down = Button::new(20);
            up.active = idx > 0;
            down.active = idx + 1 < count;
            row.mover = Some(Mover { up, down, del: Button::new(20), idx });
            page.rows.push(row);
        }
        page.rows.push(Row::new(None, Vec::new(), Control::Add(Button::new(150))));
        page.undoable = true;
        return;
    }
    let mut sections: Vec<&str> = Vec::new();
    for entry in &spec.entries {
        let section = section_of(entry.path);
        if section != page.section {
            // The immediate subsection of this page that holds the entry, at its first entry's place.
            let rest = if page.section.is_empty() {
                Some(section)
            } else {
                section.strip_prefix(page.section.as_str()).and_then(|r| r.strip_prefix('.'))
            };
            if let Some(rest) = rest {
                let child = &section[..section.len() - rest.len() + rest.find('.').unwrap_or(rest.len())];
                if !sections.contains(&child) {
                    sections.push(child);
                    page.rows.push(Row::new(
                        Some(Text::translate("neoforge.configuration.uitext.section", vec![label(key_of(child))])),
                        section_tooltip(holder, child),
                        Control::Section(Button::new(150), child.to_owned()),
                    ));
                }
            }
            continue;
        }
        let key = key_of(entry.path);
        let tip = tooltip(entry, key);
        let value = holder.get(entry.path);
        let name = label(key);
        let control = match (&entry.kind, &value) {
            (Kind::Bool, _) | (Kind::Enum { .. }, _) => Control::Cycle(Button::new(150), entry.path),
            (Kind::Int { min, max }, Value::Int(v)) if max - min < 256 => {
                let mut s = Slider::new(slider_position(*v, *min, *max));
                s.dim.width = 150;
                Control::Slider(s, entry.path, *min, *max)
            }
            (Kind::Int { .. }, Value::Int(v)) => Control::Number(number_box(&v.to_string()), entry.path),
            (Kind::Double { .. }, Value::Double(v)) => Control::Number(number_box(&fmt_double(*v)), entry.path),
            (Kind::List, _) => {
                page.rows.push(Row::new(
                    Some(Text::translate("neoforge.configuration.uitext.section", vec![label(key)])),
                    tip,
                    Control::List(Button::new(150), entry.path),
                ));
                continue;
            }
            _ => continue,
        };
        page.undoable = true;
        page.rows.push(Row::new(Some(name), tip, control));
    }
}

fn number_box(value: &str) -> EditBox {
    let mut b = EditBox::new(value, 150, 20);
    b.text_color = TEXT_COLOR;
    b
}

/// `OptionInstance.IntRange.toSliderValue`.
fn slider_position(v: i64, min: i64, max: i64) -> f64 {
    if v <= min {
        0.0
    } else if v >= max {
        1.0
    } else {
        (v as f64 + 0.5 - min as f64) / (max + 1 - min) as f64
    }
}

fn slider_value(position: f64, min: i64, max: i64) -> i64 {
    let p = position.min(0.99999);
    (p * (max + 1 - min) as f64 + min as f64).floor() as i64
}

fn page_at<'a>(mut page: &'a mut Page, path: &[String]) -> &'a mut Page {
    for key in path {
        page = page.children.get_mut(key).expect("an open page");
    }
    page
}

impl ConfigScreen {
    pub fn new(holder: &'static ConfigHolder, name: &str, server: Server) -> Self {
        let title = Text::translate_with_fallback("armorposer.configuration.title", name, vec![]);
        let mut screen = ConfigScreen {
            holder,
            name: name.to_owned(),
            server,
            root: Page::new(None, String::new(), title),
            path: Vec::new(),
            single: holder.specs().len() == 1,
            width: 0,
            height: 0,
            closed: false,
            pending_save: Vec::new(),
            scrolling_bar: false,
        };
        rebuild(holder, server, &mut screen.root);
        if screen.single {
            let only = holder.specs()[0].config_type;
            if only != ConfigType::Server || server == Server::Editable {
                screen.open_file(only);
            } else {
                screen.single = false;
            }
        }
        screen
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    fn page(&mut self) -> &mut Page {
        page_at(&mut self.root, &self.path)
    }

    fn open_file(&mut self, config: ConfigType) {
        let kind = if config == ConfigType::Common { "title.common" } else { "title.client" };
        let title = Text::translate(format!("neoforge.configuration.uitext.{kind}"), vec![Text::literal(self.name.clone())]);
        let mut page = Page::new(Some(config), String::new(), title);
        rebuild(self.holder, self.server, &mut page);
        let key = self.holder.file_name(config);
        // A config screen opened from the file list is a new one each time.
        self.root.children.insert(key.clone(), page);
        self.path = vec![key];
    }

    /// Opens (or returns to the cached) section or list screen under the open page.
    fn open_child(&mut self, key: &str, list: Option<&'static str>) {
        let (holder, server) = (self.holder, self.server);
        let page = self.page();
        let config = page.config;
        let title = crumb(&page.title, key_of(key));
        let child = page.children.entry(key.to_owned()).or_insert_with(|| {
            let mut child = Page::new(config, key.to_owned(), title);
            if let Some(path) = list {
                child.list = Some(path);
                child.items = list_of(holder, path);
            }
            child
        });
        rebuild(holder, server, child);
        self.path.push(key.to_owned());
    }

    /// `onClose` of the open screen.
    fn back(&mut self) {
        if self.path.is_empty() {
            self.closed = true;
            return;
        }
        let holder = self.holder;
        let page = self.page();
        let (changed, config, list, items) = (page.changed, page.config, page.list, page.items.clone());
        if changed && let Some(path) = list {
            holder.set(path, Value::List(items));
        }
        self.path.pop();
        if changed {
            if self.path.is_empty() {
                if let Some(config) = config {
                    self.pending_save.push(config);
                }
            } else {
                self.page().changed = true;
            }
        }
        if self.path.is_empty() && self.single {
            self.closed = true;
            return;
        }
        let (holder, server) = (self.holder, self.server);
        let page = self.page();
        rebuild(holder, server, page);
    }

    /// Writes the files a closed config screen changed; call from a hook that may write.
    pub fn apply(&mut self, host: &mut dyn ClientHost) {
        let host: &dyn Host = host;
        for config in self.pending_save.drain(..) {
            self.holder.save(host, config);
        }
    }

    fn rebuild_open(&mut self) {
        let (holder, server) = (self.holder, self.server);
        let page = self.page();
        rebuild(holder, server, page);
    }

    /// `undoManager.add`: a new value, with the old one kept for Undo.
    fn set_value(&mut self, path: &'static str, value: Value) {
        let holder = self.holder;
        let old = holder.get(path);
        holder.set(path, value);
        let page = self.page();
        page.undo.push(Step::Values(vec![(path, old)]));
        page.changed = true;
    }

    fn set_items(&mut self, items: Vec<String>) {
        let page = self.page();
        let old = std::mem::replace(&mut page.items, items);
        page.undo.push(Step::List(old));
        page.changed = true;
    }

    fn undo(&mut self) {
        let holder = self.holder;
        let page = self.page();
        match page.undo.pop() {
            Some(Step::Values(values)) => {
                for (path, value) in values {
                    holder.set(path, value);
                }
            }
            Some(Step::List(items)) => page.items = items,
            None => return,
        }
        page.changed = true;
        self.rebuild_open();
    }

    /// The section's values (no lists, no subsections) that differ from their defaults.
    fn non_default(holder: &'static ConfigHolder, page: &Page) -> Vec<&'static Entry> {
        let Some(spec) = page.config.and_then(|c| spec_of(holder, c)) else { return Vec::new() };
        spec.entries
            .iter()
            .filter(|e| section_of(e.path) == page.section && !matches!(e.kind, Kind::List))
            .filter(|e| holder.get(e.path) != e.default)
            .collect()
    }

    fn can_reset(holder: &'static ConfigHolder, page: &Page) -> bool {
        match (page.list, page.config) {
            (Some(path), Some(c)) => entry_of(holder, c, path).is_some_and(|e| e.default != Value::List(page.items.clone())),
            _ => !Self::non_default(holder, page).is_empty(),
        }
    }

    fn reset(&mut self) {
        let holder = self.holder;
        let page = self.page();
        if let (Some(path), Some(c)) = (page.list, page.config) {
            if let Some(Value::List(d)) = entry_of(holder, c, path).map(|e| e.default.clone()) {
                self.set_items(d);
            }
        } else {
            let mut old = Vec::new();
            for e in Self::non_default(holder, page) {
                old.push((e.path, holder.get(e.path)));
                holder.set(e.path, e.default.clone());
            }
            page.undo.push(Step::Values(old));
            page.changed = true;
        }
        self.rebuild_open();
    }

    fn list_bottom(&self) -> i32 {
        self.height - HEADER
    }

    fn max_scroll(&self, rows: usize) -> f64 {
        f64::from((rows as i32 * ITEM + 4 - (self.height - 2 * HEADER)).max(0))
    }

    fn scrollbar_x(&self) -> i32 {
        self.width / 2 + 163
    }

    /// Positions the open page's widgets for this frame.
    fn layout(&mut self) {
        let (width, height) = (self.width, self.height);
        let rows = self.page().rows.len();
        let max = self.max_scroll(rows);
        let page = self.page();
        page.scroll = page.scroll.clamp(0.0, max);
        let left = width / 2 - 155;
        let top = HEADER + 4 - page.scroll as i32;
        for (i, row) in page.rows.iter_mut().enumerate() {
            let y = top + i as i32 * ITEM;
            row.y = y;
            let full = matches!(row.control, Control::File(..) | Control::Header);
            if let Some(dim) = row.control.dim_mut() {
                dim.x = if full { left } else { left + 160 };
                dim.y = y;
            }
            if let Some(m) = &mut row.mover {
                m.up.dim = Dim::new(left, y, 20, 20);
                m.down.dim = Dim::new(left + 22, y, 20, 20);
                m.del.dim = Dim::new(left + 130, y, 20, 20);
            }
        }
        let y = height - 27;
        if page.undoable {
            let x = (width - 376) / 2;
            page.undo_button.dim = Dim::new(x, y, 120, 20);
            page.reset_button.dim = Dim::new(x + 128, y, 120, 20);
            page.done.dim = Dim::new(x + 256, y, 120, 20);
        } else {
            page.done.dim = Dim::new((width - 200) / 2, y, 200, 20);
        }
    }

    pub fn render(
        &mut self,
        host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        mouse: [f32; 2],
        ticks: f32,
        in_world: bool,
    ) {
        let [w, h] = draw.size();
        (self.width, self.height) = (w as i32, h as i32);
        self.layout();
        let (width, height, bottom) = (self.width, self.height, self.list_bottom());
        let holder = self.holder;
        let rows = self.page().rows.len();
        let max = self.max_scroll(rows);
        let bar_x = self.scrollbar_x();
        let page = page_at(&mut self.root, &self.path);
        let cx = Cx { host, width, height };
        let (unused, hover, lines) = (Cell::new(None), Cell::new(None), Cell::new(None));
        let mut g = Gfx {
            cx: &cx,
            draw,
            mouse_x: mouse[0] as i32,
            mouse_y: mouse[1] as i32,
            a: ticks,
            tooltip: &unused,
            hover: &hover,
            lines: &lines,
            list: (HEADER, bottom),
        };
        g.draw.blur_behind();
        g.draw.draw_menu_background([0.0, 0.0, width as f32, height as f32], in_world);
        let prefix = if in_world { "gui/inworld_" } else { "gui/" };
        let scrolled = page.scroll as i32;
        g.blit(&format!("{prefix}menu_list_background"), 0, HEADER, [width as f32, (bottom + scrolled) as f32], width, bottom - HEADER, [32, 32], WHITE);
        g.centered_text(&page.title, width / 2, 12, WHITE);

        let mut tip: Option<Vec<Text>> = None;
        let inside = g.in_list();
        if g.enable_scissor(0, HEADER, width, bottom) {
            let left = width / 2 - 155;
            let (items, list) = (page.items.len(), page.list);
            for row in &mut page.rows {
                let y = row.y;
                if y + 20 < HEADER || y > bottom {
                    continue;
                }
                let mut over = false;
                if let Some(text) = &row.label {
                    match (&row.control, &row.mover) {
                        (Control::Header, _) => g.scrolling_text(text, left, left + 310, y, y + 20, WHITE),
                        (_, Some(_)) => g.text(text, left + 44, y + 5, WHITE),
                        _ => {
                            g.text(text, left, y + 5, WHITE);
                            over |= g.mouse_over(Dim::new(left, y, 150, 20));
                        }
                    }
                }
                if let Some(m) = &mut row.mover {
                    m.del.active = items > 0;
                    if m.idx > 0 {
                        m.up.render(&mut g, &ui("listelementup"));
                    }
                    if m.idx + 1 < items {
                        m.down.render(&mut g, &ui("listelementdown"));
                    }
                    m.del.render(&mut g, &ui("listelementremove"));
                }
                if let Some(d) = row.control.dim_mut() {
                    over |= g.mouse_over(*d);
                }
                match &mut row.control {
                    Control::Header => {}
                    Control::Cycle(b, path) => {
                        let text = match (holder.get(path), entry_of(holder, page.config.expect("a config"), path).map(|e| &e.kind)) {
                            (Value::Bool(v), _) => Text::translate(if v { "options.on" } else { "options.off" }, vec![]),
                            (Value::Enum(i), Some(Kind::Enum { names })) => Text::literal(names.get(i).copied().unwrap_or("")),
                            _ => Text::literal(""),
                        };
                        b.render(&mut g, &text);
                    }
                    Control::Slider(s, path, ..) => {
                        let v = match holder.get(path) {
                            Value::Int(v) => v,
                            _ => 0,
                        };
                        s.render(&mut g, &Text::literal(v.to_string()));
                    }
                    Control::Number(e, _) | Control::Item(e, ..) => e.render(&mut g, None),
                    Control::Section(b, _) | Control::List(b, _) => b.render(&mut g, &Text::literal("Edit...")),
                    Control::Add(b) => {
                        if list.is_some() {
                            b.render(&mut g, &ui("newlistelement"));
                        }
                    }
                    Control::File(b, config) => {
                        let kind = if *config == ConfigType::Common { "type.common" } else { "type.client" };
                        let name = Text::translate("neoforge.configuration.uitext.section", vec![ui(kind)]);
                        b.render(&mut g, &name);
                    }
                }
                if over && inside && !row.tip.is_empty() {
                    tip = Some(row.tip.clone());
                }
            }
            g.disable_scissor();
        }
        g.blit(&format!("{prefix}header_separator"), 0, HEADER - 2, [0.0, 0.0], width, 2, [32, 2], WHITE);
        g.blit(&format!("{prefix}footer_separator"), 0, bottom, [0.0, 0.0], width, 2, [32, 2], WHITE);
        if max > 0.0 {
            let view = bottom - HEADER;
            let thumb = (view * view / (rows as i32 * ITEM + 4)).clamp(32, (view - 8).max(32));
            let y = (page.scroll as i32 * (view - thumb) / max as i32).max(0) + HEADER;
            g.blit_sprite("widget/scroller_background", bar_x, HEADER, 6, view);
            g.blit_sprite("widget/scroller", bar_x, y, 6, thumb);
        }
        if page.undoable {
            page.undo_button.active = !page.undo.is_empty();
            page.reset_button.active = Self::can_reset(holder, page);
            for (button, key, tooltip) in
                [(&page.undo_button, "undo", "undo.tooltip"), (&page.reset_button, "reset", "reset.tooltip")]
            {
                button.render(&mut g, &ui(key));
                if g.mouse_over(button.dim) {
                    tip = Some(vec![ui(tooltip)]);
                }
            }
        }
        page.done.render(&mut g, &Text::translate("gui.done", vec![]));
        if let Some(lines) = tip {
            // `Tooltip.create`: wrapped at 170.
            let wrapped: Vec<Text> = lines
                .iter()
                .flat_map(|l| match host.text_split(l, 170) {
                    Ok(v) if !v.is_empty() => v,
                    _ => vec![l.clone()],
                })
                .collect();
            let _ = g.draw.gui_tooltip(&wrapped, mouse);
        }
    }

    pub fn mouse_clicked(&mut self, host: &dyn ClientHost, e: &MouseEvent) {
        if self.width == 0 || self.closed {
            return;
        }
        self.layout();
        let cx = Cx { host, width: self.width, height: self.height };
        let bottom = f64::from(self.list_bottom());
        let holder = self.holder;
        let page = self.page();
        if page.done.clicked(&cx, e) {
            return self.back();
        }
        if page.undoable {
            page.undo_button.active = !page.undo.is_empty();
            page.reset_button.active = Self::can_reset(holder, page);
            if page.undo_button.clicked(&cx, e) {
                return self.undo();
            }
            if page.reset_button.clicked(&cx, e) {
                return self.reset();
            }
        }
        if e.y < f64::from(HEADER) || e.y >= bottom {
            return;
        }
        let rows = self.page().rows.len();
        let bar = f64::from(self.scrollbar_x());
        if e.button == 0 && e.x >= bar && e.x < bar + 6.0 && self.max_scroll(rows) > 0.0 {
            self.scrolling_bar = true;
            return;
        }
        let page = self.page();
        page.focus = None;
        for row in &mut page.rows {
            if let Control::Number(b, _) | Control::Item(b, ..) = &mut row.control {
                b.set_focused(&cx, false);
            }
        }
        let items = page.items.clone();
        for i in 0..page.rows.len() {
            let row = &mut page.rows[i];
            if let Some(m) = &mut row.mover {
                let idx = m.idx;
                let mut next = items.clone();
                if idx > 0 && m.up.clicked(&cx, e) {
                    next.swap(idx - 1, idx);
                } else if idx + 1 < items.len() && m.down.clicked(&cx, e) {
                    next.swap(idx, idx + 1);
                } else if m.del.clicked(&cx, e) {
                    next.remove(idx);
                }
                if next != items {
                    self.set_items(next);
                    return self.rebuild_open();
                }
            }
            match &mut row.control {
                Control::Header => {}
                Control::Cycle(b, path) => {
                    if b.clicked(&cx, e) {
                        let (path, step) = (*path, if e.has_shift_down() { -1 } else { 1 });
                        return self.cycle(path, step);
                    }
                }
                Control::Slider(s, path, min, max) => {
                    if s.mouse_clicked(&cx, e) {
                        let (path, value) = (*path, slider_value(s.value, *min, *max));
                        page.focus = Some(i);
                        if holder.get(path) != Value::Int(value) {
                            self.set_value(path, Value::Int(value));
                        }
                        return;
                    }
                }
                Control::Number(b, _) | Control::Item(b, ..) => {
                    if b.mouse_clicked(&cx, e) {
                        b.set_focused(&cx, true);
                        page.focus = Some(i);
                        return;
                    }
                }
                Control::Section(b, key) => {
                    if b.clicked(&cx, e) {
                        let key = key.clone();
                        return self.open_child(&key, None);
                    }
                }
                Control::List(b, path) => {
                    if b.clicked(&cx, e) {
                        let path = *path;
                        return self.open_child(path, Some(path));
                    }
                }
                Control::Add(b) => {
                    if b.clicked(&cx, e) {
                        let mut next = items.clone();
                        next.push(String::new());
                        self.set_items(next);
                        return self.rebuild_open();
                    }
                }
                Control::File(b, config) => {
                    if b.clicked(&cx, e) {
                        let config = *config;
                        return self.open_file(config);
                    }
                }
            }
        }
    }

    fn cycle(&mut self, path: &'static str, step: i64) {
        let holder = self.holder;
        let Some(config) = self.page().config else { return };
        let next = match (holder.get(path), entry_of(holder, config, path).map(|e| &e.kind)) {
            (Value::Bool(v), _) => Value::Bool(!v),
            (Value::Enum(i), Some(Kind::Enum { names })) => {
                Value::Enum((i as i64 + step).rem_euclid(names.len() as i64) as usize)
            }
            _ => return,
        };
        self.set_value(path, next);
    }

    pub fn mouse_released(&mut self) {
        self.scrolling_bar = false;
        let holder = self.holder;
        for row in &mut self.page().rows {
            if let Control::Slider(s, path, min, max) = &mut row.control {
                s.mouse_released();
                if let Value::Int(v) = holder.get(path) {
                    s.value = slider_position(v, *min, *max);
                }
            }
        }
    }

    pub fn mouse_dragged(&mut self, host: &dyn ClientHost, e: &MouseEvent) {
        if self.closed || e.button != 0 {
            return;
        }
        let cx = Cx { host, width: self.width, height: self.height };
        let holder = self.holder;
        if self.scrolling_bar {
            let view = self.height - 2 * HEADER;
            let rows = self.page().rows.len();
            let max = self.max_scroll(rows);
            let thumb = (view * view / (rows as i32 * ITEM + 4)).clamp(32, (view - 8).max(32));
            let ratio = max / f64::from((view - thumb).max(1));
            let y = e.y - f64::from(HEADER) - f64::from(thumb) / 2.0;
            self.page().scroll = (y * ratio).clamp(0.0, max);
            return;
        }
        let page = self.page();
        let Some(i) = page.focus else { return };
        match page.rows.get_mut(i).map(|r| &mut r.control) {
            Some(Control::Slider(s, path, min, max)) => {
                if s.mouse_dragged(e) {
                    let (path, value) = (*path, slider_value(s.value, *min, *max));
                    if holder.get(path) != Value::Int(value) {
                        self.set_value(path, Value::Int(value));
                    }
                }
            }
            Some(Control::Number(b, _) | Control::Item(b, ..)) => b.mouse_dragged(&cx, e),
            _ => {}
        }
    }

    pub fn mouse_scrolled(&mut self, x: f64, y: f64, dy: f64) {
        if self.closed || dy == 0.0 || y < f64::from(HEADER) || y >= f64::from(self.list_bottom()) {
            return;
        }
        self.layout();
        // `CycleButton.mouseScrolled`: the wheel over one cycles it.
        let over = self.page().rows.iter_mut().find_map(|r| match &r.control {
            Control::Cycle(b, path) if b.dim.contains(x, y) => Some(*path),
            _ => None,
        });
        if let Some(path) = over {
            return self.cycle(path, if dy > 0.0 { -1 } else { 1 });
        }
        let rows = self.page().rows.len();
        let max = self.max_scroll(rows);
        let page = self.page();
        page.scroll = (page.scroll - dy * SCROLL_RATE).clamp(0.0, max);
    }

    pub fn key_pressed(&mut self, host: &dyn ClientHost, key: &str, modifiers: u32) {
        if self.closed {
            return;
        }
        let e = KeyEvent { key, modifiers };
        if e.name() == "escape" {
            return self.back();
        }
        self.edit(host, |b, cx| b.key_pressed(cx, &e), Some(&e));
    }

    pub fn char_typed(&mut self, host: &dyn ClientHost, c: char) {
        self.edit(host, |b, cx| b.char_typed(cx, c), None);
    }

    /// Hands the focused widget an input, then does what its responder does.
    fn edit(&mut self, host: &dyn ClientHost, f: impl FnOnce(&mut EditBox, &Cx) -> bool, key: Option<&KeyEvent>) {
        let cx = Cx { host, width: self.width, height: self.height };
        let holder = self.holder;
        let page = self.page();
        let config = page.config;
        let Some(i) = page.focus else { return };
        match page.rows.get_mut(i).map(|r| &mut r.control) {
            Some(Control::Number(b, path)) => {
                let path = *path;
                let before = b.value();
                f(b, &cx);
                if b.value().chars().count() > 32 {
                    b.set_value(&before);
                }
                if b.value() == before {
                    return;
                }
                let value = config.and_then(|c| entry_of(holder, c, path)).and_then(|entry| parse(entry, &b.value()));
                b.text_color = if value.is_some() { TEXT_COLOR } else { ERROR_COLOR };
                if let Some(value) = value
                    && holder.get(path) != value
                {
                    self.set_value(path, value);
                }
            }
            Some(Control::Item(b, idx, orig)) => {
                let (idx, orig) = (*idx, orig.clone());
                let before = b.value();
                f(b, &cx);
                let max = (orig.chars().count() + 5).clamp(128, 192);
                if b.value().chars().count() > max {
                    b.set_value(&before);
                }
                let value = b.value();
                if value != before && value != orig {
                    let mut next = page.items.clone();
                    next[idx] = value;
                    self.set_items(next);
                }
            }
            Some(Control::Slider(s, path, min, max)) => {
                if let Some(e) = key
                    && s.key_pressed(e)
                {
                    let (path, value) = (*path, slider_value(s.value, *min, *max));
                    if holder.get(path) != Value::Int(value) {
                        self.set_value(path, Value::Int(value));
                    }
                }
            }
            _ => {}
        }
    }
}

/// Holds a mod's config screen while its Horizon mod screen is open and hands it the hooks,
/// as `cloth::host` does for Cloth screens.
pub struct ModScreen {
    id: &'static str,
    screen: Option<ConfigScreen>,
    from_mods_page: bool,
}

pub type Slot = LocalKey<RefCell<ModScreen>>;

impl ModScreen {
    pub const fn new(id: &'static str) -> Self {
        ModScreen { id, screen: None, from_mods_page: false }
    }
}

pub fn opened_from_mods_page(slot: &'static Slot) {
    slot.with_borrow_mut(|m| m.from_mods_page = true);
}

pub fn take_opened_from_mods_page(slot: &'static Slot) -> bool {
    slot.with_borrow_mut(|m| std::mem::take(&mut m.from_mods_page))
}

fn with_screen(
    slot: &'static Slot,
    host: &dyn ClientHost,
    make: fn(&dyn ClientHost) -> ConfigScreen,
    f: impl FnOnce(&mut ConfigScreen),
) -> bool {
    let id = slot.with_borrow(|m| m.id);
    if host.mod_screen() != Some(id) {
        return false;
    }
    slot.with_borrow_mut(|m| f(m.screen.get_or_insert_with(|| make(host))));
    true
}

/// `screen_render_post`.
pub fn render(slot: &'static Slot, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>, make: fn(&dyn ClientHost) -> ConfigScreen) {
    let mouse = event.screen.mouse;
    let in_world = host.local_player().is_some();
    with_screen(slot, host, make, |s| {
        let ticks = event.draw.game_time_delta_ticks();
        s.render(host, event.draw, mouse, ticks, in_world);
    });
}

/// An input hook: the game never acts on the input while the screen is open.
pub fn input(slot: &'static Slot, host: &dyn ClientHost, make: fn(&dyn ClientHost) -> ConfigScreen, f: impl FnOnce(&mut ConfigScreen)) -> Flow {
    if with_screen(slot, host, make, f) { Flow::Cancel } else { Flow::Continue }
}

/// A hook that may write (`render_frame_post`): saves and closes a finished screen.
pub fn apply(slot: &'static Slot, host: &mut dyn ClientHost) {
    let (id, closed) = slot.with_borrow_mut(|m| {
        let closed = m.screen.as_mut().is_some_and(|s| {
            s.apply(&mut *host);
            s.is_closed()
        });
        if closed {
            m.screen = None;
        }
        (m.id, closed)
    });
    if closed {
        host.mod_screen_close(id);
    }
}

/// `screen_closing`.
pub fn closed(slot: &'static Slot) {
    let _ = slot.try_with(|s| {
        if let Ok(mut m) = s.try_borrow_mut() {
            m.screen = None;
            m.from_mods_page = false;
        }
    });
}
