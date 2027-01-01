// Layout port of Tweakeroo GuiConfigs and MaLiLib configuration widgets.
// Copyright masa and contributors, LGPL-3.0-or-later. See data/tweakeroo/port/*/license.txt.
use crate::{Config, Entry, catalog, key_name};
use serde_json::{Value, json};
use std::sync::OnceLock;

const GROUPS: [&str; 7] = [
    "All", "Generic", "Fixes", "Lists", "Tweaks", "Hotkeys", "Disable",
];
const TABS: [&str; 7] = [
    "malilib.gui.title.all",
    "tweakeroo.gui.button.config_gui.generic",
    "tweakeroo.gui.button.config_gui.fixes",
    "tweakeroo.gui.button.config_gui.lists",
    "tweakeroo.gui.button.config_gui.tweaks",
    "tweakeroo.gui.button.config_gui.generic_hotkeys",
    "tweakeroo.gui.button.config_gui.disables",
];

pub enum Draw {
    Fill([f32; 4], u32),
    Text(String, [f32; 2], u32),
    Button {
        rect: [f32; 4],
        text: String,
        color: u32,
        enabled: bool,
        hovered: bool,
    },
    Tooltip(Vec<String>, [f32; 2]),
    Icon {
        src: [f32; 4],
        dst: [f32; 4],
    },
}
#[derive(Clone, Debug)]
enum Hit {
    Tab(usize),
    Value(usize),
    Bind(usize),
    Reset(usize),
    Settings(usize),
    Setting(usize, &'static str),
    Search,
    Close,
    ListEdit(usize),
    ListAction(usize, ListAction),
}
#[derive(Clone, Copy, Debug)]
enum ListAction {
    Add,
    Remove,
    Down,
    Up,
    Reset,
}
struct ListEditor {
    entry: usize,
    items: Vec<String>,
    scroll: usize,
    visible: usize,
    focus: Option<usize>,
    cursor: usize,
    select_all: bool,
    control: bool,
}
impl ListEditor {
    fn new(entry: usize, value: &Value) -> Self {
        Self {
            entry,
            items: value
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            scroll: 0,
            visible: 0,
            focus: None,
            cursor: 0,
            select_all: false,
            control: false,
        }
    }
    fn select(&mut self, row: usize) {
        self.focus = Some(row);
        self.cursor = self.items[row].len();
        self.select_all = false;
    }
    fn character(&mut self, c: char) {
        if self.control || c.is_control() {
            return;
        }
        if let Some(row) = self.focus {
            let value = &mut self.items[row];
            if self.select_all {
                value.clear();
                self.cursor = 0;
                self.select_all = false;
            }
            value.insert(self.cursor, c);
            self.cursor += c.len_utf8();
        }
    }
    fn key(&mut self, key: &str, down: bool) {
        if matches!(
            key,
            "LEFT_CONTROL" | "RIGHT_CONTROL" | "LEFT_SUPER" | "RIGHT_SUPER"
        ) {
            self.control = down;
            return;
        }
        if !down {
            return;
        }
        let Some(row) = self.focus else {
            return;
        };
        let value = &mut self.items[row];
        match key {
            "A" if self.control => self.select_all = true,
            "HOME" => {
                self.cursor = 0;
                self.select_all = false;
            }
            "END" => {
                self.cursor = value.len();
                self.select_all = false;
            }
            "LEFT" => {
                self.cursor = if self.select_all {
                    0
                } else {
                    value[..self.cursor]
                        .char_indices()
                        .next_back()
                        .map_or(0, |(i, _)| i)
                };
                self.select_all = false;
            }
            "RIGHT" => {
                self.cursor = if self.select_all {
                    value.len()
                } else {
                    self.cursor
                        + value[self.cursor..]
                            .chars()
                            .next()
                            .map_or(0, char::len_utf8)
                };
                self.select_all = false;
            }
            "BACKSPACE" | "DELETE" if self.select_all => {
                value.clear();
                self.cursor = 0;
                self.select_all = false;
            }
            "BACKSPACE" if self.cursor > 0 => {
                let prev = value[..self.cursor].char_indices().next_back().unwrap().0;
                value.drain(prev..self.cursor);
                self.cursor = prev;
            }
            "DELETE" if self.cursor < value.len() => {
                value.remove(self.cursor);
            }
            "TAB" => {
                let next = (row + 1) % self.items.len();
                self.select(next);
            }
            _ => (),
        }
    }
    fn action(&mut self, row: usize, action: ListAction) {
        match action {
            ListAction::Add => {
                let row = row.min(self.items.len());
                self.items.insert(row, String::new());
                self.select(row);
            }
            ListAction::Remove if row < self.items.len() => {
                self.items.remove(row);
                self.focus = None;
            }
            ListAction::Down if row + 1 < self.items.len() => {
                self.items.swap(row, row + 1);
                self.select(row + 1);
            }
            ListAction::Up if row > 0 && row < self.items.len() => {
                self.items.swap(row, row - 1);
                self.select(row - 1);
            }
            ListAction::Reset if row < self.items.len() => {
                self.items[row] = catalog()[self.entry].default[row]
                    .as_str()
                    .unwrap_or("")
                    .into();
                self.select(row);
            }
            _ => (),
        }
        if let Some(row) = self.focus {
            self.scroll = self.scroll.min(row);
            if row >= self.scroll + self.visible {
                self.scroll = row.saturating_sub(self.visible.saturating_sub(1));
            }
        }
    }
}
#[derive(Default)]
enum Focus {
    #[default]
    None,
    Search,
    Edit(usize, String),
    Bind(usize, Vec<String>),
    Settings(usize),
}
#[derive(Clone, Copy)]
struct Scrollbar {
    list: bool,
    track: [f32; 4],
    thumb: f32,
    max: usize,
}
pub struct Ui {
    bars: Vec<Scrollbar>,
    drag: Option<(bool, f32)>,
    pub tab: usize,
    pub scroll: usize,
    pub search: String,
    pub open: bool,
    pub close: bool,
    focus: Focus,
    hits: Vec<([f32; 4], Hit)>,
    visible: usize,
    count: usize,
    language: String,
    done_label: String,
    list: Option<ListEditor>,
}
impl Default for Ui {
    fn default() -> Self {
        Self {
            bars: Vec::new(),
            drag: None,
            tab: 4,
            scroll: 0,
            search: String::new(),
            open: false,
            close: false,
            focus: Focus::None,
            hits: Vec::new(),
            visible: 0,
            count: 0,
            language: "en_us".into(),
            done_label: "Done".into(),
            list: None,
        }
    }
}

fn dictionary() -> &'static Value {
    static DICT: OnceLock<Value> = OnceLock::new();
    DICT.get_or_init(|| {
        let mut languages = json!({});
        for (_, language, source) in crate::locales::SOURCES {
            let values: Value = serde_json::from_str(source).expect("pinned translation file");
            if !languages[language].is_object() {
                languages[language] = json!({});
            }
            languages[language]
                .as_object_mut()
                .unwrap()
                .extend(values.as_object().unwrap().clone());
        }
        languages
    })
}
fn translate(language: &str, key: &str) -> String {
    dictionary()[language][key]
        .as_str()
        .or_else(|| dictionary()["en_us"][key].as_str())
        .unwrap_or(key)
        .into()
}
fn comment(e: &Entry, language: &str) -> String {
    let group = match e.group.as_str() {
        "Tweaks" => "feature_toggle",
        "Hotkeys" => "hotkeys",
        "Disable" => "disable",
        "Fixes" => "fixes",
        "Lists" => "lists",
        _ => "generic",
    };
    let key = format!("tweakeroo.config.{group}.comment.{}", e.name);
    let value = translate(language, &key);
    if value == key { String::new() } else { value }
}
fn inside(p: [f32; 2], r: [f32; 4]) -> bool {
    p[0] >= r[0] && p[1] >= r[1] && p[0] < r[0] + r[2] && p[1] < r[1] + r[3]
}
fn show(v: &Value) -> String {
    v.as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| v.to_string())
}

impl Ui {
    fn rows(&self) -> Vec<usize> {
        let query = self.search.to_lowercase();
        let mut rows: Vec<_> = catalog()
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                (self.tab == 0 || e.group == GROUPS[self.tab])
                    && (query.is_empty()
                        || e.name.to_lowercase().contains(&query)
                        || comment(e, &self.language).to_lowercase().contains(&query))
            })
            .map(|(i, _)| i)
            .collect();
        rows.sort_by(|a, b| {
            catalog()[*a]
                .name
                .to_lowercase()
                .cmp(&catalog()[*b].name.to_lowercase())
        });
        rows
    }
    #[allow(clippy::too_many_arguments)] // A widget's complete paint and input description.
    fn button(
        &mut self,
        out: &mut Vec<Draw>,
        rect: [f32; 4],
        text: String,
        color: u32,
        enabled: bool,
        mouse: [f32; 2],
        hit: Hit,
    ) {
        if enabled {
            self.hits.push((rect, hit));
        }
        out.push(Draw::Button {
            rect,
            text,
            color,
            enabled,
            hovered: inside(mouse, rect),
        });
    }
    pub fn draw(
        &mut self,
        cfg: &Config,
        size: [f32; 2],
        mouse: [f32; 2],
        measure: impl Fn(&str) -> f32,
    ) -> Vec<Draw> {
        let [w, h] = size;
        self.hits.clear();
        self.bars.clear();
        let mut out = vec![
            Draw::Fill([0., 0., w, h], 0xB0000000),
            Draw::Text(
                translate(&self.language, "tweakeroo.gui.title.configs").replace("%s", "0.30.2"),
                [10., 10.],
                0xffffffff,
            ),
        ];
        let mut x = 10.;
        for (i, tab) in TABS.iter().enumerate() {
            let tab = translate(&self.language, tab);
            let width = measure(&tab) + 10.;
            self.button(
                &mut out,
                [x, 26., width, 20.],
                tab,
                0xffffffff,
                i != self.tab,
                mouse,
                Hit::Tab(i),
            );
            x += width + 2.;
        }
        let rows = self.rows();
        self.visible = ((h - 105.).max(0.) / 22.).floor() as usize;
        self.count = rows.len();
        self.scroll = self.scroll.min(rows.len().saturating_sub(self.visible));
        let label = rows
            .iter()
            .map(|i| measure(&catalog()[*i].name))
            .fold(0., f32::max);
        let config_width = match self.tab {
            1 => 170.,
            2 => 60.,
            3 => 200.,
            _ => 260.,
        };
        let value_x = (24. + label).min((w - config_width - 65.).max(110.));
        out.push(Draw::Fill([10., 50., w - 20., 20.], 0xff000000));
        let search = if self.search.is_empty() && !matches!(self.focus, Focus::Search) {
            "Search...".into()
        } else {
            format!(
                "{}{}",
                self.search,
                if matches!(self.focus, Focus::Search) {
                    "_"
                } else {
                    ""
                }
            )
        };
        out.push(Draw::Text(
            search,
            [14., 56.],
            if self.search.is_empty() {
                0xff808080
            } else {
                0xffffffff
            },
        ));
        self.hits.push(([10., 50., w - 20., 20.], Hit::Search));
        let mut tooltip = None;
        for (line, i) in rows
            .iter()
            .skip(self.scroll)
            .take(self.visible)
            .copied()
            .enumerate()
        {
            let e = &catalog()[i];
            let y = 74. + line as f32 * 22.;
            out.push(Draw::Fill(
                [10., y, w - 28., 22.],
                if (line + self.scroll).is_multiple_of(2) {
                    0x20ffffff
                } else {
                    0x30ffffff
                },
            ));
            out.push(Draw::Text(e.name.clone(), [14., y + 7.], 0xffffffff));
            if inside(mouse, [14., y, (value_x - 18.).max(0.), 22.])
                && !comment(e, &self.language).is_empty()
            {
                tooltip = Some(comment(e, &self.language));
            }
            let val = cfg.values.get(&e.name).unwrap_or(&e.default);
            let reset_changed = val != &e.default
                || e.hotkey
                    .as_ref()
                    .is_some_and(|d| cfg.hotkeys.get(&e.name) != Some(d));
            let color = if e.kind == "Boolean" {
                if val.as_bool().unwrap_or(false) {
                    0xff55ff55
                } else {
                    0xffff5555
                }
            } else {
                0xffffffff
            };
            if e.hotkey.is_some() {
                let bw = if e.kind == "Boolean" { 60. } else { 0. };
                if bw > 0. {
                    self.button(
                        &mut out,
                        [value_x, y + 1., bw, 20.],
                        show(val),
                        color,
                        true,
                        mouse,
                        Hit::Value(i),
                    );
                }
                let keys = cfg.hotkeys.get(&e.name).map(String::as_str).unwrap_or("");
                let text = match &self.focus {
                    Focus::Bind(n, k) if *n == i => format!("> {} <", k.join(" + ")),
                    _ => {
                        if keys.is_empty() {
                            "NONE".into()
                        } else {
                            keys.replace(',', " + ")
                        }
                    }
                };
                let bx = value_x + if bw > 0. { bw + 2. } else { 0. };
                self.button(
                    &mut out,
                    [bx, y + 1., config_width - (bx - value_x) - 22., 20.],
                    text,
                    0xffffffff,
                    true,
                    mouse,
                    Hit::Bind(i),
                );
                let icon = [value_x + config_width - 20., y + 1., 20., 20.];
                let settings = cfg.key_settings.get(&e.name).unwrap_or(&e.key_defaults);
                out.push(Draw::Fill(
                    icon,
                    if settings != &e.key_defaults {
                        0xffffbb33
                    } else {
                        0xffffffff
                    },
                ));
                let [ix, iy, _, _] = icon;
                out.push(Draw::Fill([ix + 1., iy + 1., 18., 18.], 0xff000000));
                let action = match settings["activate_on"].as_str().unwrap_or("PRESS") {
                    "RELEASE" => 1.,
                    "BOTH" => 2.,
                    _ => 0.,
                };
                for (u, v) in [
                    (0., action * 18.),
                    (
                        18.,
                        if settings["allow_extra_keys"].as_bool().unwrap_or(false) {
                            0.
                        } else {
                            18.
                        },
                    ),
                    (
                        36.,
                        if settings["order_sensitive"].as_bool().unwrap_or(true) {
                            18.
                        } else {
                            0.
                        },
                    ),
                    (
                        54.,
                        if settings["exclusive"].as_bool().unwrap_or(false) {
                            18.
                        } else {
                            0.
                        },
                    ),
                    (
                        72.,
                        if settings["cancel"].as_bool().unwrap_or(true) {
                            18.
                        } else {
                            0.
                        },
                    ),
                ] {
                    out.push(Draw::Icon {
                        src: [u, v, 18., 18.],
                        dst: [ix + 1., iy + 1., 18., 18.],
                    });
                }
                self.hits.push((icon, Hit::Settings(i)));
            } else {
                let editing = matches!(&self.focus,Focus::Edit(n,_) if *n==i);
                let text = match &self.focus {
                    Focus::Edit(n, s) if *n == i => format!("{s}_"),
                    _ => {
                        if e.kind == "StringList" {
                            format!("[ {} entries ]", val.as_array().map_or(0, Vec::len))
                        } else {
                            show(val)
                        }
                    }
                };
                if matches!(e.kind.as_str(), "Boolean" | "OptionList" | "StringList") && !editing {
                    self.button(
                        &mut out,
                        [value_x, y + 1., config_width, 20.],
                        text,
                        color,
                        true,
                        mouse,
                        Hit::Value(i),
                    );
                } else {
                    out.push(Draw::Fill(
                        [value_x, y + 1., config_width, 20.],
                        if editing { 0xffffffff } else { 0xffa0a0a0 },
                    ));
                    out.push(Draw::Fill(
                        [value_x + 1., y + 2., config_width - 2., 18.],
                        0xff000000,
                    ));
                    out.push(Draw::Text(text, [value_x + 4., y + 7.], 0xffffffff));
                    self.hits
                        .push(([value_x, y + 1., config_width, 20.], Hit::Value(i)));
                }
            }
            self.button(
                &mut out,
                [value_x + config_width + 2., y + 1., 48., 20.],
                translate(&self.language, "malilib.gui.button.reset"),
                0xffffffff,
                reset_changed,
                mouse,
                Hit::Reset(i),
            );
        }
        if self.count > self.visible && self.visible > 0 {
            let track = (self.visible as f32) * 22.;
            let thumb = (track * self.visible as f32 / self.count as f32).max(8.);
            let top =
                74. + (track - thumb) * self.scroll as f32 / (self.count - self.visible) as f32;
            out.push(Draw::Fill([w - 16., 74., 6., track], 0xff000000));
            let active = matches!(self.drag, Some((false, _)));
            let hot = active || inside(mouse, [w - 20., 74., 14., track]);
            out.push(Draw::Fill(
                [w - 16., top, 6., thumb],
                if hot { 0xffc0c0c0 } else { 0xff909090 },
            ));
            self.bars.push(Scrollbar {
                list: false,
                track: [w - 20., 74., 14., track],
                thumb,
                max: self.count - self.visible,
            });
        }
        self.button(
            &mut out,
            [w / 2. - 50., h - 26., 100., 20.],
            self.done_label.clone(),
            0xffffffff,
            true,
            mouse,
            Hit::Close,
        );
        if let Focus::Settings(i) = self.focus {
            self.hits.clear();
            let fields = [
                ("activate_on", "activate_on"),
                ("context", "context"),
                ("allow_empty", "allow_empty_keybind"),
                ("allow_extra_keys", "allow_extra_keys"),
                ("order_sensitive", "order_sensitive"),
                ("exclusive", "exclusive"),
                ("cancel", "cancel_further"),
            ];
            let label_width = fields
                .iter()
                .map(|(_, label)| {
                    measure(&translate(
                        &self.language,
                        &format!("malilib.gui.label.keybind_settings.{label}"),
                    ))
                })
                .fold(0., f32::max);
            let width = label_width + 140.;
            let x = (w - width) / 2.;
            let y = (h - 184.) / 2.;
            out.push(Draw::Fill([0., 0., w, h], 0x80000000));
            out.push(Draw::Fill([x, y, width, 184.], 0xff606060));
            out.push(Draw::Fill([x + 1., y + 1., width - 2., 182.], 0xff000000));
            out.push(Draw::Text(
                translate(
                    &self.language,
                    "malilib.gui.title.keybind_settings.advanced",
                )
                .replace("%s", &catalog()[i].name),
                [x + 10., y + 8.],
                0xffffffff,
            ));
            let settings = cfg
                .key_settings
                .get(&catalog()[i].name)
                .unwrap_or(&catalog()[i].key_defaults);
            for (n, (field, label)) in fields.iter().enumerate() {
                let yy = y + 24. + n as f32 * 22.;
                out.push(Draw::Text(
                    translate(
                        &self.language,
                        &format!("malilib.gui.label.keybind_settings.{label}"),
                    ),
                    [x + 10., yy + 6.],
                    0xffffffff,
                ));
                let value = &settings[*field];
                self.button(
                    &mut out,
                    [x + label_width + 20., yy, 100., 20.],
                    show(value),
                    if value == true {
                        0xff55ff55
                    } else if value == false {
                        0xffff5555
                    } else {
                        0xffffffff
                    },
                    true,
                    mouse,
                    Hit::Setting(i, field),
                );
            }
        } else if self.list.is_none()
            && let Some(tooltip) = tooltip
        {
            out.push(Draw::Tooltip(
                tooltip.lines().map(str::to_owned).collect(),
                mouse,
            ));
        }
        if self.list.is_some() {
            self.draw_list(&mut out, size, mouse, &measure);
        }
        out
    }

    fn draw_list(
        &mut self,
        out: &mut Vec<Draw>,
        [w, h]: [f32; 2],
        mouse: [f32; 2],
        measure: &impl Fn(&str) -> f32,
    ) {
        self.hits.clear();
        let list = self.list.as_mut().unwrap();
        let width = 400_f32.min((w - 20.).max(200.));
        let height = (h - 90.).max(64.);
        let x = (w - width) / 2.;
        let y = (h - height) / 2.;
        let reset = translate(&self.language, "malilib.gui.button.reset.caps");
        let reset_width = measure(&reset) + 8.;
        let field_width = (width - 174.).max(40.);
        list.visible = ((height - 34.) / 22.).floor().max(1.) as usize;
        list.scroll = list
            .scroll
            .min(list.items.len().saturating_sub(list.visible));
        out.push(Draw::Fill([x, y, width, height], 0xff808080));
        out.push(Draw::Fill(
            [x + 1., y + 1., width - 2., height - 2.],
            0xff000000,
        ));
        out.push(Draw::Text(
            translate(&self.language, "malilib.gui.title.string_list_edit")
                .replace("%s", &catalog()[list.entry].name),
            [x + 10., y + 6.],
            0xffffffff,
        ));
        for row in list.scroll..(list.scroll + list.visible).min(list.items.len().max(1)) {
            let yy = y + 24. + (row - list.scroll) as f32 * 22.;
            let fx = x + 30.;
            let dummy = list.items.is_empty();
            if !dummy {
                out.push(Draw::Fill(
                    [x + 10., yy, width - 24., 22.],
                    if row.is_multiple_of(2) {
                        0x20ffffff
                    } else {
                        0x30ffffff
                    },
                ));
                out.push(Draw::Text(
                    format!("{:3}:", row + 1),
                    [x + 12., yy + 6.],
                    0xc0c0c0c0,
                ));
                let focused = list.focus == Some(row);
                out.push(Draw::Fill(
                    [fx, yy + 1., field_width - 4., 18.],
                    if focused { 0xffa0a0a0 } else { 0xff606060 },
                ));
                out.push(Draw::Fill(
                    [fx + 1., yy + 2., field_width - 6., 16.],
                    0xff000000,
                ));
                let item = &list.items[row];
                // Scroll the visible substring around the cursor, without splitting UTF-8.
                let cursor = if focused { list.cursor } else { 0 };
                let mut start = 0;
                while measure(&item[start..cursor]) > field_width - 16. && start < cursor {
                    start += item[start..].chars().next().unwrap().len_utf8();
                }
                let mut end = start;
                for (offset, c) in item[start..].char_indices() {
                    let next = start + offset + c.len_utf8();
                    if measure(&item[start..next]) > field_width - 12. {
                        break;
                    }
                    end = next;
                }
                if focused && list.select_all {
                    out.push(Draw::Fill(
                        [fx + 3., yy + 3., measure(&item[start..end]), 14.],
                        0xff3030a0,
                    ));
                }
                out.push(Draw::Text(
                    item[start..end].into(),
                    [fx + 3., yy + 6.],
                    0xffffffff,
                ));
                if focused {
                    out.push(Draw::Fill(
                        [fx + 3. + measure(&item[start..cursor]), yy + 4., 1., 12.],
                        0xffffffff,
                    ));
                }
                self.hits
                    .push(([fx, yy + 1., field_width - 4., 18.], Hit::ListEdit(row)));
                let changed =
                    item.as_str() != catalog()[list.entry].default[row].as_str().unwrap_or("");
                let rect = [fx + field_width + 2., yy, reset_width, 20.];
                out.push(Draw::Button {
                    rect,
                    text: reset.clone(),
                    color: 0xffffffff,
                    enabled: changed,
                    hovered: inside(mouse, rect),
                });
                if changed {
                    self.hits
                        .push((rect, Hit::ListAction(row, ListAction::Reset)));
                }
            }
            let bx = if dummy {
                fx
            } else {
                fx + field_width + reset_width + 6.
            };
            for (col, action, v, enabled) in [
                (0, ListAction::Add, 30., true),
                (1, ListAction::Remove, 45., !dummy),
                (
                    2,
                    ListAction::Down,
                    15.,
                    !dummy && row + 1 < list.items.len(),
                ),
                (3, ListAction::Up, 0., !dummy && row > 0),
            ] {
                if !enabled {
                    continue;
                }
                let rect = [bx + col as f32 * 18., yy + 4., 15., 15.];
                out.push(Draw::Icon {
                    src: [if inside(mouse, rect) { 123. } else { 108. }, v, 15., 15.],
                    dst: rect,
                });
                self.hits.push((rect, Hit::ListAction(row, action)));
            }
        }
        if list.items.len() > list.visible {
            let track = list.visible as f32 * 22.;
            let thumb = (track * list.visible as f32 / list.items.len() as f32).max(8.);
            let top = y
                + 24.
                + (track - thumb) * list.scroll as f32 / (list.items.len() - list.visible) as f32;
            out.push(Draw::Fill(
                [x + width - 10., y + 24., 6., track],
                0xff303030,
            ));
            let hot = matches!(self.drag, Some((true, _)))
                || inside(mouse, [x + width - 14., y + 24., 14., track]);
            out.push(Draw::Fill(
                [x + width - 10., top, 6., thumb],
                if hot { 0xffc0c0c0 } else { 0xff909090 },
            ));
            self.bars.push(Scrollbar {
                list: true,
                track: [x + width - 14., y + 24., 14., track],
                thumb,
                max: list.items.len() - list.visible,
            });
        }
    }
    fn close_list(&mut self, cfg: &mut Config) {
        if let Some(list) = self.list.take() {
            cfg.set(&catalog()[list.entry].name, json!(list.items));
        }
    }
    fn commit(&mut self, cfg: &mut Config) {
        if let Focus::Edit(i, s) = std::mem::take(&mut self.focus) {
            let e = &catalog()[i];
            let v = match e.kind.as_str() {
                "Integer" | "Double" | "StringList" => serde_json::from_str(&s).ok(),
                _ => Some(json!(s)),
            };
            if let Some(v) = v {
                cfg.set(&e.name, v);
            }
        }
    }
    fn bar(&self) -> Option<Scrollbar> {
        let list = self.list.is_some();
        self.bars.iter().copied().find(|b| b.list == list)
    }
    fn drag_to(&mut self, bar: Scrollbar, grab: f32, y: f32) {
        let free = (bar.track[3] - bar.thumb).max(1.);
        let fraction = ((y - grab - bar.track[1]) / free).clamp(0., 1.);
        let value = (fraction * bar.max as f32).round() as usize;
        match self.list.as_mut() {
            Some(list) => list.scroll = value.min(bar.max),
            None => self.scroll = value.min(bar.max),
        }
    }
    /// Starts a scrollbar drag. Returns false if the press missed the bar.
    fn grab(&mut self, mouse: [f32; 2]) -> bool {
        let Some(bar) = self.bar().filter(|b| inside(mouse, b.track)) else {
            return false;
        };
        let current = match &self.list {
            Some(list) => list.scroll,
            None => self.scroll,
        };
        let top = bar.track[1]
            + (bar.track[3] - bar.thumb) * current as f32 / bar.max.max(1) as f32;
        // Grab the thumb where it was hit, or centre it on the cursor if the track was hit.
        let grab = if mouse[1] >= top && mouse[1] <= top + bar.thumb {
            mouse[1] - top
        } else {
            bar.thumb / 2.
        };
        self.drag = Some((bar.list, grab));
        self.drag_to(bar, grab, mouse[1]);
        true
    }
    pub fn drag(&mut self, mouse: [f32; 2]) -> bool {
        let Some((list, grab)) = self.drag else {
            return false;
        };
        if let Some(bar) = self.bars.iter().copied().find(|b| b.list == list) {
            self.drag_to(bar, grab, mouse[1]);
        }
        true
    }
    pub fn release(&mut self) -> bool {
        self.drag.take().is_some()
    }
    pub fn click(&mut self, cfg: &mut Config, mouse: [f32; 2], right: bool) {
        if !right && !matches!(self.focus, Focus::Settings(_)) && self.grab(mouse) {
            return;
        }
        let Some(hit) = self
            .hits
            .iter()
            .rev()
            .find(|(r, _)| inside(mouse, *r))
            .map(|(_, h)| h.clone())
        else {
            self.commit(cfg);
            return;
        };
        if let Some(list) = self.list.as_mut() {
            match hit {
                Hit::ListEdit(row) => list.select(row),
                Hit::ListAction(row, action) => list.action(row, action),
                _ => (),
            }
            return;
        }
        let in_settings = matches!(self.focus, Focus::Settings(_));
        if !in_settings {
            self.commit(cfg);
        }
        match hit {
            Hit::ListEdit(_) | Hit::ListAction(_, _) => (),
            Hit::Tab(tab) => {
                self.tab = tab;
                self.scroll = 0;
            }
            Hit::Search => self.focus = Focus::Search,
            Hit::Close => self.close = true,
            Hit::Bind(i) => self.focus = Focus::Bind(i, Vec::new()),
            Hit::Settings(i) => {
                if right {
                    cfg.key_settings.remove(&catalog()[i].name);
                    cfg.dirty = true;
                } else {
                    self.focus = Focus::Settings(i);
                }
            }
            Hit::Setting(i, field) => {
                let settings = cfg
                    .key_settings
                    .entry(catalog()[i].name.clone())
                    .or_insert_with(|| catalog()[i].key_defaults.clone());
                if let Some(value) = settings[field].as_bool() {
                    settings[field] = json!(!value);
                } else {
                    let choices = if field == "context" {
                        vec!["INGAME", "GUI", "ANY"]
                    } else {
                        vec!["PRESS", "RELEASE", "BOTH"]
                    };
                    let index = choices
                        .iter()
                        .position(|v| Some(*v) == settings[field].as_str())
                        .unwrap_or(0);
                    settings[field] = json!(choices[(index + 1) % choices.len()]);
                }
                cfg.dirty = true;
            }
            Hit::Reset(i) => {
                let e = &catalog()[i];
                cfg.set(&e.name, e.default.clone());
                if let Some(k) = &e.hotkey {
                    cfg.hotkeys.insert(e.name.clone(), k.clone());
                    cfg.dirty = true;
                }
            }
            Hit::Value(i) => {
                let e = &catalog()[i];
                match e.kind.as_str() {
                    "StringList" => {
                        self.list = Some(ListEditor::new(
                            i,
                            cfg.values.get(&e.name).unwrap_or(&e.default),
                        ))
                    }
                    "Boolean" => cfg.toggle(&e.name),
                    "OptionList" if !e.choices.is_empty() => {
                        let pos = e
                            .choices
                            .iter()
                            .position(|v| v == cfg.string(&e.name))
                            .unwrap_or(0);
                        let next =
                            (pos + if right { e.choices.len() - 1 } else { 1 }) % e.choices.len();
                        cfg.set(&e.name, json!(e.choices[next]));
                    }
                    _ => {
                        self.focus =
                            Focus::Edit(i, show(cfg.values.get(&e.name).unwrap_or(&e.default)))
                    }
                }
            }
        }
    }
    pub fn key(&mut self, cfg: &mut Config, key: &str, down: bool) {
        let key = key_name(key);
        if let Some(list) = self.list.as_mut() {
            if down && key == "ESCAPE" {
                self.close_list(cfg);
            } else if down && matches!(key.as_str(), "ENTER" | "KP_ENTER") {
                list.focus = None;
            } else if down && key == "PAGE_DOWN" {
                self.wheel(-(self.list.as_ref().unwrap().visible as f64));
            } else if down && key == "PAGE_UP" {
                self.wheel(self.list.as_ref().unwrap().visible as f64);
            } else {
                list.key(&key, down);
            }
            return;
        }
        if let Focus::Bind(i, keys) = &mut self.focus {
            if down {
                if key == "ESCAPE" {
                    cfg.hotkeys
                        .insert(catalog()[*i].name.clone(), String::new());
                    cfg.dirty = true;
                    self.focus = Focus::None;
                } else if !keys.contains(&key) {
                    keys.push(key);
                }
            } else if !keys.is_empty() {
                cfg.hotkeys
                    .insert(catalog()[*i].name.clone(), keys.join(","));
                cfg.dirty = true;
                self.focus = Focus::None;
            }
            return;
        }
        if !down {
            return;
        }
        if key == "ESCAPE" {
            if matches!(self.focus, Focus::None) {
                self.close = true;
            } else {
                self.commit(cfg);
            }
        } else if key == "ENTER" || key == "KP_ENTER" {
            self.commit(cfg);
        } else if key == "BACKSPACE" {
            match &mut self.focus {
                Focus::Search => {
                    self.search.pop();
                    self.scroll = 0;
                }
                Focus::Edit(_, s) => {
                    s.pop();
                }
                _ => (),
            }
        } else if key == "PAGE_DOWN" {
            self.wheel(-(self.visible as f64));
        } else if key == "PAGE_UP" {
            self.wheel(self.visible as f64);
        }
    }
    pub fn character(&mut self, c: char) {
        if let Some(list) = self.list.as_mut() {
            list.character(c);
            return;
        }
        if c.is_control() {
            return;
        }
        match &mut self.focus {
            Focus::Search => {
                self.search.push(c);
                self.scroll = 0;
            }
            Focus::Edit(_, s) => s.push(c),
            _ => (),
        }
    }
    pub fn wheel(&mut self, delta: f64) {
        if let Some(list) = self.list.as_mut() {
            list.scroll = (list.scroll as i64 - delta.round() as i64).max(0) as usize;
            list.scroll = list
                .scroll
                .min(list.items.len().saturating_sub(list.visible));
            return;
        }
        if matches!(self.focus, Focus::Settings(_)) {
            return;
        }
        self.scroll = (self.scroll as i64 - delta.round() as i64).max(0) as usize;
        self.scroll = self.scroll.min(self.count.saturating_sub(self.visible));
    }
    pub fn finish(&mut self, cfg: &mut Config) {
        self.close_list(cfg);
        self.commit(cfg);
        self.open = false;
        self.close = false;
    }
    pub fn set_language(&mut self, language: &str, done: &str) {
        self.language = language.to_ascii_lowercase();
        self.done_label = done.into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clicking_a_toggle_and_reset_changes_configuration() {
        let mut ui = Ui::default();
        let mut cfg = Config::from_json(json!({}));
        ui.search = "tweakZoom".into();
        ui.draw(&cfg, [900., 400.], [0., 0.], |s| s.len() as f32 * 6.);
        let rect = ui
            .hits
            .iter()
            .find(|(_, h)| matches!(h,Hit::Value(i) if catalog()[*i].name=="tweakZoom"))
            .unwrap()
            .0;
        ui.click(&mut cfg, [rect[0] + 1., rect[1] + 1.], false);
        assert!(cfg.enabled("tweakZoom"));
        ui.draw(&cfg, [900., 400.], [0., 0.], |s| s.len() as f32 * 6.);
        let rect = ui
            .hits
            .iter()
            .find(|(_, h)| matches!(h,Hit::Reset(i) if catalog()[*i].name=="tweakZoom"))
            .unwrap()
            .0;
        ui.click(&mut cfg, [rect[0] + 1., rect[1] + 1.], false);
        assert!(!cfg.enabled("tweakZoom"));
    }
    fn click_hit(ui: &mut Ui, cfg: &mut Config, test: impl Fn(&Hit) -> bool) {
        ui.draw(cfg, [600., 400.], [0., 0.], |s| {
            s.chars().count() as f32 * 6.
        });
        let rect = ui
            .hits
            .iter()
            .find(|(_, hit)| test(hit))
            .expect("visible widget")
            .0;
        ui.click(cfg, [rect[0] + 1., rect[1] + 1.], false);
    }
    #[test]
    fn list_dialog_edits_unicode_reorders_and_persists_on_escape() {
        let mut cfg = Config::from_json(json!({}));
        let mut ui = Ui {
            tab: 3,
            search: "blockTypeBreakRestrictionBlackList".into(),
            ..Ui::default()
        };
        click_hit(&mut ui, &mut cfg, |h| matches!(h, Hit::Value(_)));
        assert!(ui.list.is_some());
        click_hit(&mut ui, &mut cfg, |h| {
            matches!(h, Hit::ListAction(0, ListAction::Add))
        });
        for c in "stone🪨".chars() {
            ui.character(c);
        }
        ui.key(&mut cfg, "left", true);
        ui.key(&mut cfg, "backspace", true);
        ui.character('é');
        click_hit(&mut ui, &mut cfg, |h| {
            matches!(h, Hit::ListAction(0, ListAction::Add))
        });
        for c in "minecraft:dirt".chars() {
            ui.character(c);
        }
        click_hit(&mut ui, &mut cfg, |h| {
            matches!(h, Hit::ListAction(0, ListAction::Down))
        });
        ui.key(&mut cfg, "escape", true);
        assert!(!ui.close, "Escape must return to the configuration screen");
        assert!(ui.list.is_none());
        let list = cfg.list("blockTypeBreakRestrictionBlackList");
        assert_eq!(list[0], "stoné🪨");
        assert_eq!(list[1], "minecraft:dirt");
        assert_eq!(
            Config::from_json(cfg.json()).list("blockTypeBreakRestrictionBlackList"),
            list
        );
    }
    #[test]
    fn list_dialog_handles_empty_list_reset_scrolling_and_screen_removal() {
        let mut cfg = Config::from_json(json!({}));
        cfg.set("blockTypeBreakRestrictionBlackList", json!([]));
        let mut ui = Ui {
            tab: 3,
            search: "blockTypeBreakRestrictionBlackList".into(),
            ..Ui::default()
        };
        click_hit(&mut ui, &mut cfg, |h| matches!(h, Hit::Value(_)));
        click_hit(&mut ui, &mut cfg, |h| {
            matches!(h, Hit::ListAction(0, ListAction::Add))
        });
        ui.character('x');
        ui.key(&mut cfg, "left.control", true);
        ui.key(&mut cfg, "a", true);
        ui.key(&mut cfg, "left.control", false);
        ui.character('y');
        assert_eq!(ui.list.as_ref().unwrap().items, ["y"]);
        click_hit(&mut ui, &mut cfg, |h| {
            matches!(h, Hit::ListAction(0, ListAction::Reset))
        });
        let default = catalog()
            .iter()
            .find(|e| e.name == "blockTypeBreakRestrictionBlackList")
            .unwrap()
            .default[0]
            .as_str()
            .unwrap_or("")
            .to_owned();
        assert_eq!(ui.list.as_ref().unwrap().items, [default]);
        click_hit(&mut ui, &mut cfg, |h| {
            matches!(h, Hit::ListAction(0, ListAction::Remove))
        });
        assert!(ui.list.as_ref().unwrap().items.is_empty());
        for _ in 0..30 {
            ui.list.as_mut().unwrap().action(0, ListAction::Add);
        }
        ui.draw(&cfg, [600., 400.], [0., 0.], |s| s.len() as f32 * 6.);
        let parent = ui.scroll;
        ui.wheel(-100.);
        assert!(ui.list.as_ref().unwrap().scroll > 0);
        assert_eq!(ui.scroll, parent);
        ui.finish(&mut cfg);
        assert_eq!(cfg.list("blockTypeBreakRestrictionBlackList").len(), 30);
        assert!(ui.list.is_none());
    }
}
