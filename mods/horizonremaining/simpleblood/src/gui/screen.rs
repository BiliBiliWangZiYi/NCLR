//! `BloodConfigScreen.java`, with `TileShapeChange.java` and `ChoiceScreen.java`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use mod_api::{ClientHost, DrawContext};
use serde_json::Value;

use super::backup::{self, Dialog};
use super::gfx::{Cx, Gfx, alpha, t, tf};
use super::pages::{self, Builder, Page};
use super::picker::ColourPicker;
use super::scene::SceneView;
use super::widget::{self, ACCENT, CHANGED, DESC, EDGE, Get, Key, Kind, PANEL, Run, TEXT, W, anim};
use super::{ANY_BLOOD_SAVED, Act, Ask, Reshape, SkinJob, act, ask, presets, sounds, take_acts};
use crate::MODID;
use crate::config::{self, Config};
use crate::skin::{self, Outcome};
use crate::surface::preview::Caption;

const TITLE_H: i32 = 24;
const FOOTER_H: i32 = 24;
const PAGE_HEAD: i32 = 38;
const PREVIEW_DELAY: f32 = 0.12;

/// The parts of the root, in the order they are drawn.
const TOP: usize = 0;
const TABS: usize = 1;
const HEADER: usize = 2;
const LIST: usize = 3;
const PANE: usize = 4;
const FOOT: usize = 5;

/// The row the panel on the right is about.
struct Shown {
    id: u64,
    name: String,
    desc: String,
    changed: Get<bool>,
    reset: Option<Run>,
    plays: bool,
    preview: Option<pages::Preview>,
}

impl Shown {
    fn of(w: &W) -> Option<Self> {
        let row = w.row()?;
        let is_default = row.is_default.clone();
        Some(Shown {
            id: w.id,
            name: row.name.clone(),
            desc: row.desc.clone(),
            changed: Rc::new(move || is_default.as_ref().is_some_and(|d| !d())),
            reset: row.reset.clone(),
            preview: row.preview.clone(),
            plays: w.kids.get(1).is_some_and(|side| side.kids.iter().any(|k| matches!(k.kind, Kind::Play(_)))),
        })
    }
}

fn own_colour() -> i32 {
    config::get().player.client_player_blood_color & 0xFF_FFFF
}

type Then = Box<dyn FnOnce(&mut Screen, &Cx)>;

/// `ChoiceScreen`
struct Choice {
    title: String,
    text: String,
    choices: Vec<(String, Then)>,
    lines: i32,
}

const BUTTON_W: i32 = 200;
const BUTTON_H: i32 = 20;
const GAP: i32 = 4;
const LINE: i32 = 11;

impl Choice {
    fn top(&self, height: i32) -> i32 {
        let above = LINE + 10 + self.lines * LINE + 14;
        let total = above + self.choices.len() as i32 * (BUTTON_H + GAP);
        ((height - total) / 2).max(10) + above
    }
    fn button_at(&self, cx: &Cx, mx: f64, my: f64) -> Option<usize> {
        let (x0, top) = ((cx.width - BUTTON_W) / 2, self.top(cx.height));
        (0..self.choices.len()).find(|i| {
            let y = top + *i as i32 * (BUTTON_H + GAP);
            mx >= x0 as f64 && mx < (x0 + BUTTON_W) as f64 && my >= y as f64 && my < (y + BUTTON_H) as f64
        })
    }
    fn draw(&mut self, g: &mut Gfx, mx: i32, my: i32) {
        let (width, height) = (g.width(), g.height());
        let wrapped = g.wrap(&self.text, 340.min(width - 40));
        self.lines = wrapped.len() as i32;
        let top = self.top(height);
        let mut y = top - 14 - self.lines * LINE - 10 - LINE;
        g.text_centered(&self.title, width / 2, y, 0xFFFFFFFF);
        y += LINE + 10;
        for line in &wrapped {
            g.text_centered(line, width / 2, y, 0xFFD0D0D0);
            y += LINE;
        }
        let over = self.button_at(&g.cx, mx as f64, my as f64);
        for (i, (label, _)) in self.choices.iter().enumerate() {
            let y = top + i as i32 * (BUTTON_H + GAP);
            g.button((width - BUTTON_W) / 2, y, BUTTON_W, BUTTON_H, true, over == Some(i));
            g.text_centered(label, width / 2, y + (BUTTON_H - 8) / 2, 0xFFFFFFFF);
        }
    }
}

pub struct Screen {
    /// The settings as they were when the screen opened.
    before: Arc<Config>,
    before_json: Value,
    pages: Vec<Page>,
    page: usize,
    size: [i32; 2],
    margin: i32,
    sidebar: i32,
    pane_w: i32,
    root: W,
    search: String,
    picker: Option<ColourPicker>,
    popup: Option<W>,
    choice: Option<Choice>,
    saved: bool,
    shown: Option<Shown>,
    hover_row: Option<u64>,
    preview_hover: f32,
    scenes: HashMap<pages::Scene, SceneView>,
    slow: bool,
    ticks: u32,
    /// Seconds since the scenes' last tick.
    since: f32,
    changed: usize,
    changed_at: f32,
    last: f32,
    toast: Option<(String, f32)>,
    dialog: Option<Dialog>,
}

fn json(config: &Config) -> Value {
    serde_json::to_value(config).unwrap_or_default()
}

/// `differences`: settings that are not the same, but for what the skin's colour noted down.
fn differences(a: &Value, b: &Value) -> usize {
    let (Value::Object(x), Value::Object(y)) = (a, b) else { return (a != b) as usize };
    let skin = |k: &String| ["skinColourAdopted", "skinKindAdopted"].contains(&k.as_str());
    let mine = x.iter().filter(|(k, _)| !skin(k)).map(|(k, v)| y.get(k).map_or(1, |w| differences(v, w)));
    mine.sum::<usize>() + y.keys().filter(|k| !skin(k) && !x.contains_key(*k)).count()
}

fn blank(text: &str) -> bool {
    text.trim().is_empty()
}

impl Screen {
    fn new(cx: &Cx) -> Self {
        let before = config::get();
        let mut out = Screen {
            before_json: json(&before),
            before,
            pages: pages::all(cx),
            page: 0,
            size: [cx.width, cx.height],
            margin: 8,
            sidebar: 100,
            pane_w: 180,
            root: W::container(),
            search: String::new(),
            picker: None,
            popup: None,
            choice: None,
            saved: false,
            shown: None,
            hover_row: None,
            preview_hover: 0.0,
            scenes: HashMap::new(),
            slow: false,
            ticks: 0,
            since: 0.0,
            changed: 0,
            changed_at: -1.0,
            last: anim::now(),
            toast: None,
            dialog: None,
        };
        out.layout(cx);
        out
    }

    fn toast(&mut self, text: String) {
        self.toast = Some((text, anim::now() + 2.2));
    }
    fn searching(&self) -> bool {
        !blank(&self.search)
    }
    fn has_pane(&self) -> bool {
        self.searching() || self.pages[self.page].pane
    }
    fn groups(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for page in &self.pages {
            if !out.contains(&page.group) {
                out.push(page.group.clone());
            }
        }
        out
    }

    /// `init`
    fn layout(&mut self, cx: &Cx) {
        let (width, height) = (cx.width, cx.height);
        self.size = [width, height];
        self.root = W::container().at(0, 0, width, height);
        widget::close_list();
        self.popup = None;
        self.margin = if width < 520 { 6 } else { 8 };
        let titles = self.pages.iter().map(|p| cx.text_width(&p.title) + 22);
        let longest = titles.chain(self.groups().iter().map(|g| cx.text_width(g) + 18)).max().unwrap_or(0);
        self.sidebar = (longest + 8).max(if width < 520 { 82 } else { 96 }).min(width / 5);
        let m = self.margin;
        let tabs = W::scroll(3).at(m, TITLE_H + m, self.sidebar, height - TITLE_H - FOOTER_H - m * 2);
        let foot = W::container().at(0, height - FOOTER_H, width, FOOTER_H);
        for part in [W::container(), tabs, W::container(), W::scroll(0), W::container(), foot] {
            self.root.add(part);
        }
        self.layout_content();
        self.build_top(cx);
        self.build_tabs(cx);
        self.build_footer(cx);
        self.build_pane(cx);
        self.build_page(cx, true);
        if let Some(picker) = &mut self.picker {
            picker.layout(width, height);
        }
    }

    fn layout_content(&mut self) {
        let [width, height] = self.size;
        let m = self.margin;
        let content_x = m + self.sidebar + m;
        let content_w = width - content_x - m;
        let pane = self.has_pane();
        let (x, w);
        if pane {
            self.pane_w = ((content_w as f32 * 0.42 + 0.5).floor() as i32).min(360).max(130);
            w = (content_w - self.pane_w - m).min(440);
            let extra = content_w - w - m - self.pane_w;
            let grow = extra.min(360 - self.pane_w).max(0);
            self.pane_w += grow;
            x = content_x + (extra - grow).max(0) / 2;
        } else {
            self.pane_w = 0;
            (x, w) = (content_x, content_w);
        }
        let kids = &mut self.root.kids;
        (kids[LIST].x, kids[LIST].w) = (x, w);
        (kids[HEADER].x, kids[HEADER].w) = (x, w);
        let box_ = &mut kids[PANE];
        box_.visible = pane;
        (box_.x, box_.y) = (x + w + m, TITLE_H + m);
        (box_.w, box_.h) = (self.pane_w, height - TITLE_H - m - FOOTER_H - m);
    }

    fn build_top(&mut self, cx: &Cx) {
        let (width, m) = (self.size[0], self.margin);
        let sw = 150.min(width / 4);
        let search = W::field(
            t(cx.host, "simpleblood.screen.search_every_setting"),
            &self.search,
            Some(Rc::new(|s| act(Act::Search(s)))),
        );
        let top = &mut self.root.kids[TOP];
        top.clear();
        (top.x, top.y, top.w, top.h) = (0, 0, width, TITLE_H + m + PAGE_HEAD);
        top.add(search.at(width - m - sw, (TITLE_H - 16) / 2, sw, 16));
    }

    fn build_tabs(&mut self, _: &Cx) {
        let searching = self.searching();
        let open = (!searching).then(|| self.pages[self.page].group.clone());
        let groups = self.groups();
        let tabs = &mut self.root.kids[TABS];
        tabs.clear();
        let (mut y, inner, mut shown) = (2, tabs.w - 4, None);
        for group in groups {
            let first = self.pages.iter().position(|p| p.group == group).unwrap_or(0);
            let is_open = open.as_ref() == Some(&group);
            let click: Run = Rc::new(move || act(Act::Page(first)));
            tabs.add(W::new(Kind::Category { text: group.clone(), open: is_open, click }).at(2, y, inner, 17));
            y += 18;
            if !is_open {
                continue;
            }
            for (i, page) in self.pages.iter().enumerate().filter(|(_, p)| p.group == group) {
                let on = i == self.page && !searching;
                let click: Run = Rc::new(move || act(Act::Page(i)));
                let tab = Kind::Tab { text: page.title.clone(), click, selected: Rc::new(move || on), sel: 0.0 };
                tabs.add(W::new(tab).at(2, y, inner, 15).tip(vec![page.hint.clone()]));
                if i == self.page {
                    shown = Some(y);
                }
                y += 15;
            }
            y += 3;
        }
        if let Some(y) = shown {
            tabs.scroll_to((y + 30 - tabs.h) as f32);
        }
    }

    fn build_footer(&mut self, cx: &Cx) {
        let (width, m) = (self.size[0], self.margin);
        let words = |key: &str| t(cx.host, &format!("simpleblood.screen.{key}"));
        let foot = &mut self.root.kids[FOOT];
        foot.clear();
        let (bh, y0) = (16, foot.y + (FOOTER_H - 16) / 2);
        let bw = if width < 520 { 54 } else { 70 };
        let done_x = width - m - bw;
        foot.add(W::button(words("done"), Rc::new(|| act(Act::Done))).accent(true).at(done_x, y0, bw, bh));
        let cancel = W::button(words("cancel"), Rc::new(|| act(Act::Cancel)));
        foot.add(cancel.at(done_x - 6 - bw, y0, bw, bh).tip(vec![words("close_and_put_everything_back")]));
        let undo = words("undo");
        let uw = cx.text_width(&undo) + 16;
        let ux = m + 4 + cx.text_width(&tf(cx.host, "simpleblood.screen.unsaved_changes", &["999"])) + 10;
        let undo = W::button(undo, Rc::new(|| act(Act::Undo)));
        foot.add(undo.at(ux, y0, uw, bh).tip(vec![words("back_to_how_things_were")]));
    }

    fn build_pane(&mut self, cx: &Cx) {
        let back = W::button(t(cx.host, "simpleblood.screen.back_to_default"), Rc::new(|| act(Act::BackToDefault)));
        let pane = &mut self.root.kids[PANE];
        pane.clear();
        pane.add(W { h: 14, visible: false, ..back });
        let replay = W::button(t(cx.host, "simpleblood.screen.replay"), Rc::new(|| act(Act::Replay)));
        pane.add(W { h: 14, visible: false, ..replay });
        let slow = W::button(t(cx.host, "simpleblood.screen.slow"), Rc::new(|| act(Act::Slow)));
        let tip = vec![t(cx.host, "simpleblood.screen.plays_the_scene_at_a")];
        pane.add(W { h: 14, visible: false, ..slow.tip(tip) });
    }

    fn build_page(&mut self, cx: &Cx, with_header: bool) {
        self.layout_content();
        let (height, m) = (self.size[1], self.margin);
        let list_top = TITLE_H + m + PAGE_HEAD;
        let searching = self.searching();
        let [top, _, header, list, ..] = &mut self.root.kids[..] else { return };
        list.clear();
        if with_header {
            header.clear();
        }
        header.y = list_top;
        list.y = list_top;
        list.h = height - list_top - FOOTER_H - m;
        let mut b = Builder::new(cx, list, header, !with_header);
        if searching {
            pages::search(&mut b, &self.pages, &self.search);
        } else {
            (self.pages[self.page].build)(&mut b);
        }
        let header_h = b.header_height();
        if with_header {
            header.h = header_h;
        }
        list.y = list_top + header.h;
        list.h = height - list.y - FOOTER_H - m;
        if with_header {
            (self.shown, self.hover_row) = (None, None);
            top.kids.truncate(1);
            let label = t(cx.host, "simpleblood.screen.reset_page");
            let mut reset = W::new(Kind::Reset(label, Rc::new(|| act(Act::ResetPage)), 0))
                .tip(vec![t(cx.host, "simpleblood.screen.puts_every_amber_setting_on")]);
            reset.y = TITLE_H + m + 10 + (18 - reset.h) / 2;
            reset.visible = false;
            top.add(reset);
        }
    }

    /// The settings of this page that are not their default.
    fn page_changes(&self) -> Vec<Run> {
        let mut rows = Vec::new();
        self.root.kids[LIST].rows(&mut rows);
        rows.into_iter().filter_map(W::row).filter(|r| r.changed()).filter_map(|r| r.reset.clone()).collect()
    }

    /// `TileShapeChange.confirm`: asks when blood is saved anywhere and the change reshapes it.
    fn confirm(&mut self, cx: &Cx, kind: Reshape, action: Then, cancel: Then) {
        let blood = || ANY_BLOOD_SAVED.get().is_none_or(|any| any());
        if !kind.any() || !blood() {
            return action(self, cx);
        }
        let words = |key: &str| t(cx.host, &format!("simpleblood.gui.confirm_reshape.{key}"));
        // One of the answers runs the action.
        let action = Rc::new(RefCell::new(Some(action)));
        let chosen = |resize: Option<bool>| -> Then {
            let action = action.clone();
            Box::new(move |s: &mut Screen, cx: &Cx| {
                if let Some(resize) = resize {
                    ask(Ask::OtherSizes { resize });
                }
                if let Some(action) = action.take() {
                    action(s, cx);
                }
                ask(Ask::Unload);
            })
        };
        let mut choices = Vec::new();
        let text = if kind.pixel_size {
            choices.push((words("resize"), chosen(Some(true))));
            choices.push((words("keep"), chosen(Some(false))));
            let more = if kind.shapes { format!(" {}", words("shapes_too")) } else { String::new() };
            words("text_pixel_size") + &more
        } else {
            choices.push((words("keep"), chosen(None)));
            words("text_shapes")
        };
        choices.push((words("cancel"), cancel));
        self.choice = Some(Choice { title: words("title"), text, choices, lines: 0 });
    }
    fn choose(&mut self, cx: &Cx, i: usize) {
        let Some(mut choice) = self.choice.take() else { return };
        self.layout(cx);
        (choice.choices.swap_remove(i).1)(self, cx);
        self.process(cx);
    }

    fn close(&mut self) {
        if !self.saved {
            config::save(&config::get());
            self.saved = true;
        }
        ask(Ask::Close);
    }

    /// `restore`: the settings the screen opened with.
    fn restore(&mut self) {
        let now = config::get();
        let mut old = (*self.before).clone();
        old.player.skin_colour_adopted = now.player.skin_colour_adopted;
        old.player.skin_kind_adopted = now.player.skin_kind_adopted.clone();
        config::set(old);
    }

    /// Settings from elsewhere, once asked about what they reshape.
    fn take_over(&mut self, cx: &Cx, new: Config, toast: String) {
        let kind = Reshape::between(&config::get(), &new);
        let action: Then = Box::new(move |s, cx| {
            config::set(new);
            ask(Ask::Unload);
            s.toast(toast);
            s.build_page(cx, true);
        });
        self.confirm(cx, kind, action, Box::new(|_, _| {}));
    }

    /// What the controls asked for.
    fn process(&mut self, cx: &Cx) {
        self.skin_done(cx);
        for _ in 0..8 {
            let acts = take_acts();
            if acts.is_empty() {
                break;
            }
            for one in acts {
                self.carry_out(cx, one);
            }
        }
    }

    /// `skinDone`
    fn skin_done(&mut self, cx: &Cx) {
        for outcome in skin::take_done() {
            let key = match outcome {
                Outcome::Saved => "saved_now_upload_it_as",
                Outcome::Uploaded => "uploaded_others_see_it_after",
                Outcome::NoColour => "your_skin_has_no_colour",
                Outcome::AlreadyThere => "your_skin_already_has_this",
                Outcome::NotLoggedIn => "not_logged_in_to_a",
                Outcome::TooSoon => "too_many_tries_wait_a",
                Outcome::Failed => "could_not_change_your_skin",
            };
            self.toast(t(cx.host, &format!("simpleblood.gui.skin_done.{key}")));
        }
    }

    fn carry_out(&mut self, cx: &Cx, what: Act) {
        let words = |key: &str| t(cx.host, &format!("simpleblood.{key}"));
        match what {
            Act::Rebuild => self.build_page(cx, true),
            Act::Refresh => self.build_page(cx, false),
            Act::Toast(text) => self.toast(text),
            Act::Picker(rgb, set, note) => {
                widget::close_list();
                self.picker = Some(ColourPicker::new(cx, rgb, set, note));
            }
            Act::Hsv(rgb) => {
                if let Some(picker) = &mut self.picker {
                    picker.typed(rgb);
                }
            }
            Act::ClosePicker => self.picker = None,
            Act::Popup(mob) => {
                widget::close_list();
                self.popup = Some(mob.popup(cx));
            }
            Act::ClosePopup => {
                widget::close_list();
                self.popup = None;
            }
            Act::Page(i) => self.select_page(cx, i),
            Act::Search(text) => {
                let was = self.searching();
                self.search = text;
                if self.searching() || was {
                    widget::close_list();
                    self.layout_content();
                    self.build_tabs(cx);
                    self.build_page(cx, true);
                }
            }
            Act::Done => self.save(),
            Act::Cancel => {
                let kind = Reshape::between(&config::get(), &self.before);
                let action: Then = Box::new(|s, _| {
                    s.restore();
                    s.saved = true;
                    s.close();
                });
                self.confirm(cx, kind, action, Box::new(|_, _| {}));
            }
            Act::Undo => {
                let kind = Reshape::between(&config::get(), &self.before);
                let undone = words("screen.undone");
                let action: Then = Box::new(move |s, cx| {
                    s.restore();
                    ask(Ask::Unload);
                    s.toast(undone);
                    s.build_page(cx, true);
                });
                self.confirm(cx, kind, action, Box::new(|_, _| {}));
            }
            Act::ResetPage => self.reset_page(cx),
            Act::BackToDefault => {
                if let Some(reset) = self.shown.as_ref().and_then(|s| s.reset.clone()) {
                    reset();
                    self.build_page(cx, false);
                }
            }
            Act::Replay => {
                let kind = self.shown.as_ref().and_then(|s| s.preview.as_ref()).map(|p| p.scene);
                if let Some(view) = kind.and_then(|k| self.scenes.get_mut(&k)) {
                    view.scene.trigger();
                }
            }
            Act::Slow => self.slow = !self.slow,
            Act::Drip => ask(Ask::Drip),
            Act::Spray => ask(Ask::Spray),
            Act::Clear => {
                ask(Ask::Clear);
                self.toast(words("gui.overview.all_clean"));
            }
            Act::Save if self.dialog.is_none() => {
                let title = words("backup.save_simple_blood_settings");
                self.dialog = Some(Dialog::save(&title, &backup::folder().join(backup::new_name())));
            }
            Act::Load if self.dialog.is_none() => {
                self.dialog = Some(Dialog::open(&words("backup.load_simple_blood_settings"), &backup::folder()));
            }
            Act::Save | Act::Load => {}
            Act::Copy => {
                self.toast(words("backup.no_settings_copied"));
            }
            Act::Paste => match backup::parse(&String::new()) {
                Some(new) => self.take_over(cx, new, words("backup.copied_settings_loaded")),
                None => self.toast(words("backup.no_settings_copied")),
            },
            Act::OpenFolder => backup::open_folder(&backup::folder()),
            Act::ResetAll => self.take_over(cx, Config::defaults(), words("gui.backup.back_to_defaults")),
            Act::Preset(i) => {
                let preset = &presets::ALL[i];
                let mut after = (*config::get()).clone();
                (preset.apply)(&mut after);
                let toast = tf(cx.host, "simpleblood.gui.presets.applied", &[&t(cx.host, preset.name)]);
                self.take_over(cx, after, toast);
            }
            Act::Reshape(kind, change) => {
                let action: Then = Box::new(move |_, _| {
                    change();
                    ask(Ask::Unload);
                });
                self.confirm(cx, kind, action, Box::new(|_, _| {}));
            }
            Act::Skin(SkinJob::Save) => ask(Ask::Skin { colour: own_colour(), upload: false }),
            Act::Skin(job) => {
                let (title, text) = if job == SkinJob::Upload {
                    ("confirm_upload.change_your_minecraft_skin", "confirm_upload.text")
                } else {
                    ("confirm_remove.take_your_blood_colour_out", "confirm_remove.text")
                };
                let yes: Then = Box::new(move |_, _| {
                    let colour = if job == SkinJob::Upload { own_colour() } else { skin::NONE };
                    ask(Ask::Skin { colour, upload: true });
                });
                self.choice = Some(Choice {
                    title: words(&format!("gui.{title}")),
                    text: words(&format!("gui.{text}")),
                    choices: vec![(t(cx.host, "gui.yes"), yes), (t(cx.host, "gui.no"), Box::new(|_, _| {}))],
                    lines: 0,
                });
            }
        }
    }

    /// `TileShapeChange.reset`: what reshapes blood waits for the answer.
    fn reset_page(&mut self, cx: &Cx) {
        let before = config::get();
        self.page_changes().iter().for_each(|reset| reset());
        let (mut shapes, mut kind) = (Vec::new(), Reshape::default());
        for one in take_acts() {
            match one {
                Act::Reshape(k, change) => {
                    kind = kind.and(k);
                    shapes.push(change);
                }
                other => act(other),
            }
        }
        let done = t(cx.host, "simpleblood.screen.page_reset");
        let action: Then = Box::new(move |s, cx| {
            shapes.iter().for_each(|change| change());
            if !shapes.is_empty() {
                ask(Ask::Unload);
            }
            s.toast(done);
            s.build_page(cx, false);
        });
        let cancel: Then = Box::new(move |s, cx| {
            config::set((*before).clone());
            s.build_page(cx, true);
        });
        self.confirm(cx, kind, action, cancel);
    }

    fn select_page(&mut self, cx: &Cx, i: usize) {
        widget::close_list();
        self.popup = None;
        let mut again = false;
        if self.searching() {
            self.search.clear();
            if let Some(Kind::Field(f)) = self.root.kids[TOP].kids.first_mut().map(|w| &mut w.kind) {
                f.put("");
            }
            again = true;
        }
        if i == self.page && !again {
            return;
        }
        self.page = i;
        self.build_tabs(cx);
        self.build_page(cx, true);
    }

    fn save(&mut self) {
        config::save(&config::get());
        self.saved = true;
        self.close();
    }

    /// What a file window gave back.
    fn file_picked(&mut self, cx: &Cx) {
        let Some(answer) = self.dialog.as_ref().and_then(Dialog::picked) else { return };
        let save = self.dialog.take().is_some_and(|d| d.save);
        let words = |key: &str| t(cx.host, &format!("simpleblood.backup.{key}"));
        let named = |key: &str, path: &Path| tf(cx.host, &format!("simpleblood.backup.{key}"), &[&backup::file_name(path)]);
        let Some(mut path) = answer else {
            return self.toast(words(if save { "not_saved" } else { "nothing_loaded" }));
        };
        if save {
            if !backup::file_name(&path).to_lowercase().ends_with(".json") {
                path = PathBuf::from(format!("{}.json", path.display()));
            }
            let done = backup::write(&path);
            return self.toast(named(if done { "saved" } else { "could_not_save" }, &path));
        }
        match backup::read(&path) {
            Some(new) => self.take_over(cx, new, named("loaded", &path)),
            None => self.toast(named("holds_no_settings", &path)),
        }
    }

    fn changed_count(&mut self, now: f32) -> usize {
        if self.changed_at < 0.0 || now - self.changed_at >= 0.5 {
            self.changed_at = now;
            self.changed = differences(&json(&config::get()), &self.before_json);
        }
        self.changed
    }

    /// `tick`: the scenes seen within a second go on, twenty times a second.
    fn tick_scenes(&mut self, dt: f32) {
        self.since += dt;
        for view in self.scenes.values_mut() {
            view.unseen += dt;
        }
        while self.since >= 0.05 {
            self.since -= 0.05;
            let due = !self.slow || self.ticks % 3 == 0;
            self.ticks = self.ticks.wrapping_add(1);
            for view in self.scenes.values_mut().filter(|v| due && v.unseen < 1.0) {
                view.scene.tick();
            }
        }
    }

    fn draw_preview(&mut self, g: &mut Gfx, mx: i32, my: i32, dt: f32) {
        let m = self.margin;
        let (x, y, w, h) = {
            let p = &self.root.kids[PANE];
            (p.x, p.y, p.w, p.h)
        };
        panel(g, x, y, x + w, y + h);
        for button in &mut self.root.kids[PANE].kids {
            button.visible = false;
        }
        let list = &self.root.kids[LIST];
        let (fx, fy) = (mx as f64, my as f64);
        let mut rows = Vec::new();
        list.rows(&mut rows);
        let dragging = |w: &&&W| matches!(w.kids.first().map(|k| &k.kind), Some(Kind::Slider(s)) if s.dragging);
        let active = rows.iter().find(dragging).filter(|_| self.picker.is_none());
        let is_active = active.is_some();
        let over_list = self.picker.is_none() && !widget::any_open() && list.contains(fx, fy);
        let mut fresh = false;
        let source = active.or_else(|| rows.iter().rev().find(|w| over_list && w.contains(fx, fy)));
        let id = source.map(|w| w.id);
        if id != self.hover_row {
            (self.hover_row, self.preview_hover) = (id, 0.0);
        } else {
            self.preview_hover += dt;
        }
        if let Some(row) = source
            && (is_active || self.preview_hover >= PREVIEW_DELAY)
            && self.shown.as_ref().map(|s| s.id) != id
        {
            self.shown = Shown::of(row);
            fresh = true;
        }
        if self.shown.is_none() {
            self.shown = rows.first().and_then(|w| Shown::of(w));
            fresh = self.shown.is_some();
        }
        let Some(shown) = &self.shown else { return };
        let (ix, iw, bottom) = (x + 5, w - 10, y + h);
        let mut y = y + 5;
        if let Some(row) = &shown.preview {
            let view = self.scenes.entry(row.scene).or_insert_with(|| SceneView::new(row.scene));
            view.scene.in_world = g.cx.host.local_player().is_some();
            view.follow(row);
            if fresh {
                view.scene.trigger();
            }
            let tall = iw.min(h - 118).max(60);
            view.draw(g, [ix, y, iw, tall], dt);
            let words = |key: &str| t(g.cx.host, &format!("simpleblood.screen.{key}"));
            let (live, replay_w, slow_w) = (words("live_preview"), g.text_width(&words("replay")) + 12, g.text_width(&words("slow")) + 12);
            g.fill(ix + 3, y + 3, ix + 9 + g.text_width(&live), y + 15, 0xA0000000);
            g.text(&live, ix + 6, y + 5, 0xFFE2DED8);
            y += tall + 4;
            let slow_x = ix + iw - slow_w;
            let replay_x = slow_x - 4 - replay_w;
            for (i, x, w) in [(1, replay_x, replay_w), (2, slow_x, slow_w)] {
                let button = &mut self.root.kids[PANE].kids[i];
                (button.x, button.y, button.w, button.visible) = (x, y, w, true);
                if let Kind::Button(b) = &mut button.kind {
                    b.accent = i == 2 && self.slow;
                }
            }
            let caption = match view.scene.caption() {
                Caption::Plain(keys) => {
                    keys.iter().map(|k| t(g.cx.host, &format!("simpleblood.preview.{k}"))).collect::<String>()
                }
                Caption::Lasted(what, real, seconds) => {
                    let what = t(g.cx.host, &format!("simpleblood.preview.{what}"));
                    tf(g.cx.host, "simpleblood.preview.lasted", &[&what, &real.to_string(), &seconds.to_string()])
                }
            };
            g.text_clipped(&caption, ix + 1, y + 3, replay_x - ix - 6, DESC);
            y += 20;
            g.fill(ix, y - 3, ix + iw, y - 2, 0x20FFFFFF);
        }
        let changed = (shown.changed)();
        g.text_clipped(&shown.name, ix + 1, y + 2, iw - 2, if changed { CHANGED } else { TEXT });
        y += 14;
        for line in g.wrap(&shown.desc, iw - 2) {
            if y + 10 > bottom - 22 {
                break;
            }
            g.text(&line, ix + 1, y, 0xFFC9C5BF);
            y += 10;
        }
        let files = sounds::files();
        if shown.plays && sounds::playing().is_some() && !files.is_empty() {
            y += 3;
            g.text_clipped(&tf(g.cx.host, "simpleblood.screen.playing", &[&files]), ix + 1, y, iw - 2, ACCENT);
            y += 10;
        }
        if changed && shown.reset.is_some() {
            let back = &mut self.root.kids[PANE].kids[0];
            let label = if let Kind::Button(b) = &back.kind { g.text_width(&b.text) } else { 0 };
            back.w = iw.min(label + 14);
            (back.x, back.y) = (ix, (y + 4).min(bottom - 19));
            back.visible = true;
        }
        let _ = m;
    }

    fn draw(&mut self, g: &mut Gfx, mouse: [f32; 2]) {
        let [width, height] = self.size;
        let (mx, my) = (mouse[0].floor() as i32, mouse[1].floor() as i32);
        let in_world = g.cx.host.local_player().is_some();
        let whole = [0.0, 0.0, width as f32, height as f32];
        if let Some(choice) = &mut self.choice {
            g.draw.blur_behind();
            g.draw.draw_menu_background(whole, in_world);
            return choice.draw(g, mx, my);
        }
        if in_world {
            g.gradient(0, 0, width, height, 0x60000000, 0x80000000);
        } else {
            g.draw.blur_behind();
            g.draw.draw_menu_background(whole, false);
        }
        let now = anim::now();
        let dt = (now - self.last).min(0.1);
        self.last = now;
        let general = config::get().general.clone();
        anim::ENABLED.set(general.menu_animations);
        widget::SLIDER_SOUNDS.set(general.slider_sounds);
        let words = |key: &str| t(g.cx.host, &format!("simpleblood.screen.{key}"));
        let (m, searching) = (self.margin, self.searching());

        g.fill(0, 0, width, TITLE_H, 0xD0161619);
        g.fill(0, TITLE_H - 1, width, TITLE_H, EDGE);
        let name = words("simple_blood");
        g.text(&name, m + 2, (TITLE_H - 8) / 2, TEXT);
        let page = &self.pages[self.page];
        let (title, hint) = if searching {
            (words("search"), words("settings_on_every_page"))
        } else {
            (page.title.clone(), page.hint.clone())
        };
        let whereabouts = if searching { title.clone() } else { format!("{}  /  {title}", page.group) };
        g.text(&whereabouts, m + 2 + g.text_width(&name) + 12, (TITLE_H - 8) / 2, 0xFF8C8882);
        let resettable = !searching && page.searchable;

        let place = |w: &W| (w.x, w.y, w.w, w.h);
        let (tx, ty, tw, th) = place(&self.root.kids[TABS]);
        panel(g, tx, ty, tx + tw, ty + th);
        let (lx, ly, lw, lh) = place(&self.root.kids[LIST]);
        panel(g, lx, TITLE_H + m, lx + lw, ly + lh);
        self.tick_scenes(dt);
        for (volume, pitch) in self.scenes.values_mut().flat_map(|v| std::mem::take(&mut v.scene.clanks)) {
            let mut sound = mod_api::SoundPlay::ui("minecraft:block.chain.hit");
            (sound.volume, sound.pitch) = (volume, pitch);
            let _ = g.cx.host.play_local_sound(&sound, 0);
        }
        if self.has_pane() {
            self.draw_preview(g, mx, my, dt);
        }
        let foot_y = height - FOOTER_H;
        g.fill(0, foot_y, width, height, 0xD0161619);
        g.fill(0, foot_y, width, foot_y + 1, EDGE);
        let text = match self.changed_count(now) {
            0 => words("no_unsaved_changes"),
            n => {
                let key = if n == 1 { "unsaved_change" } else { "unsaved_changes" };
                tf(g.cx.host, &format!("simpleblood.screen.{key}"), &[&n.to_string()])
            }
        };
        let colour = if self.changed == 0 { 0xFF8C8882 } else { CHANGED };
        g.text(&text, m + 4, foot_y + (FOOTER_H - 8) / 2, colour);

        let hy = TITLE_H + m + 10;
        let changes = if resettable { self.page_changes().len() } else { 0 };
        let mut title_w = lw - 20;
        if let Some(reset) = self.root.kids[TOP].kids.get_mut(1)
            && let Kind::Reset(label, _, count) = &mut reset.kind
        {
            *count = changes;
            let fit = reset_width(&g.cx, label, changes);
            reset.visible = changes > 0;
            reset.w = fit;
            reset.x = lx + lw - 10 - fit;
            if changes > 0 {
                title_w -= fit + 8;
            }
        }
        g.text_clipped(&title, lx + 10, hy, title_w, TEXT);
        g.text_clipped(&hint, lx + 10, hy + 11, title_w, DESC);
        let head = self.root.kids[HEADER].h.max(0);
        g.fill(lx + 10, ly - 2 - head, lx + lw - 10, ly - 1 - head, 0x30FFFFFF);

        let (fx, fy) = (mx as f64, my as f64);
        let list_open = widget::any_open();
        let covered = self.picker.is_some() || list_open || self.popup.is_some();
        widget::hover_top(match (&mut self.picker, &mut self.popup) {
            (Some(picker), _) => picker.hovered(fx, fy),
            _ if list_open => Vec::new(),
            (_, Some(popup)) => popup.hovered(fx, fy),
            _ => self.root.hovered(fx, fy),
        });
        for part in &mut self.root.kids {
            part.render(g, mx, my, dt);
        }
        if let Some(popup) = &mut self.popup {
            g.fill(0, 0, width, height, 0x90000000);
            popup.render(g, mx, my, dt);
        }
        if widget::any_open() {
            widget::render_open(g, mx, my);
        }
        if let Some((text, until)) = self.toast.as_ref().filter(|(_, until)| now < *until) {
            let a = ((until - now) / 0.4).min(1.0);
            let w = g.text_width(text) + 12;
            let (x, y) = ((width - w) / 2, foot_y - 22);
            g.fill(x, y, x + w, y + 16, alpha(0xF0222226, a));
            g.outline(x, y, x + w, y + 16, alpha(ACCENT, a));
            g.text(text, x + 6, y + 4, alpha(TEXT, a));
        }
        let tip = |w: &mut W| {
            let over = w.hovered(fx, fy).last().copied();
            over.and_then(|id| w.find(id)).map(|w| w.tooltip.clone()).unwrap_or_default()
        };
        if !covered {
            let lines = tip(&mut self.root);
            g.tooltip(&lines, mx, my);
        } else if let Some(picker) = &mut self.picker {
            picker.render(g, mx, my, dt);
        } else if let Some(popup) = self.popup.as_mut().filter(|_| !list_open) {
            let lines = tip(popup);
            g.tooltip(&lines, mx, my);
        }
    }

    fn click(&mut self, cx: &Cx, mx: f64, my: f64, button: i32) {
        if let Some(choice) = &self.choice {
            if let Some(i) = choice.button_at(cx, mx, my).filter(|_| button == widget::LEFT) {
                self.choose(cx, i);
            }
        } else if let Some(picker) = &mut self.picker {
            picker.clicked(cx, mx, my, button);
        } else if widget::any_open() {
            widget::click_open(cx, mx, my);
        } else if let Some(popup) = &mut self.popup {
            if popup.contains(mx, my) {
                click_in(popup, cx, mx, my, button);
            } else {
                self.popup = None;
            }
        } else {
            click_in(&mut self.root, cx, mx, my, button);
        }
        self.process(cx);
    }
    /// The part that takes the mouse and the keys: the panel in front, or the screen.
    fn front(&mut self) -> &mut W {
        self.popup.as_mut().unwrap_or(&mut self.root)
    }
    fn release(&mut self, cx: &Cx) {
        match &mut self.picker {
            Some(picker) => picker.released(cx),
            None => drop(self.front().mouse_released(cx)),
        }
        self.process(cx);
    }
    fn drag(&mut self, cx: &Cx, mx: f64, my: f64) {
        match &mut self.picker {
            Some(picker) => picker.dragged(cx, mx, my),
            None => drop(self.front().mouse_dragged(cx, mx, my)),
        }
        self.process(cx);
    }
    fn scroll(&mut self, mx: f64, my: f64, delta: f64) {
        if self.choice.is_none() && self.picker.is_none() && self.popup.is_none() {
            widget::close_list();
            self.root.mouse_scrolled(mx, my, delta);
        }
    }
    fn key(&mut self, cx: &Cx, key: Key) {
        let escape = key.name == "escape";
        if let Some(choice) = &self.choice {
            if escape {
                self.choose(cx, choice.choices.len() - 1);
            }
        } else if let Some(picker) = &mut self.picker {
            picker.key(cx, key);
        } else if widget::any_open() && escape {
            widget::close_list();
        } else if let Some(popup) = &mut self.popup {
            if escape {
                self.popup = None;
            } else {
                popup.key_pressed(cx, key);
            }
        } else if !self.root.key_pressed(cx, key) && escape {
            self.save();
        }
        self.process(cx);
    }
    fn char_typed(&mut self, cx: &Cx, c: char) {
        match &mut self.picker {
            _ if self.choice.is_some() => {}
            Some(picker) => picker.typed_char(c),
            None => drop(self.root.char_typed(c)),
        }
        self.process(cx);
    }
}

fn click_in(w: &mut W, cx: &Cx, mx: f64, my: f64, button: i32) {
    w.blur();
    w.mouse_clicked(cx, mx, my, button);
    w.focus_at(mx, my);
}

/// `ResetButton.fitWidth`
fn reset_width(cx: &Cx, label: &str, n: usize) -> i32 {
    cx.text_width(&widget::reset_label(label, n)) + 27
}

fn panel(g: &mut Gfx, x1: i32, y1: i32, x2: i32, y2: i32) {
    g.fill(x1, y1, x2, y2, PANEL);
    g.outline(x1, y1, x2, y2, EDGE);
    g.fill(x1 + 1, y1 + 1, x2 - 1, y1 + 2, 0x18FFFFFF);
}

thread_local! {
    static SCREEN: RefCell<Option<Screen>> = const { RefCell::new(None) };
}

pub fn ours(host: &dyn ClientHost) -> bool {
    host.mod_screen().as_deref() == Some(MODID)
}

pub fn render(host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
    crate::local_civil::sync(host);
    let [width, height] = draw.size().map(|v| v as i32);
    let cx = Cx { host, width, height };
    SCREEN.with_borrow_mut(|s| {
        let s = s.get_or_insert_with(|| Screen::new(&cx));
        if s.size != [width, height] {
            s.layout(&cx);
        }
        s.file_picked(&cx);
        s.draw(&mut Gfx { cx, draw }, mouse);
        s.process(&cx);
    });
}

fn with(host: &dyn ClientHost, f: impl FnOnce(&mut Screen, &Cx)) {
    crate::local_civil::sync(host);
    SCREEN.with_borrow_mut(|s| {
        if let Some(s) = s {
            let [width, height] = s.size;
            f(s, &Cx { host, width, height });
        }
    });
}

pub fn clicked(host: &dyn ClientHost, [x, y]: [f32; 2], button: i32) {
    with(host, |s, cx| s.click(cx, x as f64, y as f64, button));
}
pub fn released(host: &dyn ClientHost) {
    with(host, |s, cx| s.release(cx));
}
pub fn dragged(host: &dyn ClientHost, [x, y]: [f32; 2]) {
    with(host, |s, cx| s.drag(cx, x as f64, y as f64));
}
pub fn scrolled(host: &dyn ClientHost, [x, y]: [f32; 2], delta: f64) {
    with(host, |s, _| s.scroll(x as f64, y as f64, delta));
}
pub fn typed(host: &dyn ClientHost, c: char) {
    with(host, |s, cx| s.char_typed(cx, c));
}
/// `Keys`: "control" is the command key on a Mac.
pub fn key(host: &dyn ClientHost, key: &str, modifiers: u32) {
    let (shift, alt) = (modifiers & 1 != 0, modifiers & 4 != 0);
    let ctrl = modifiers & if cfg!(target_os = "macos") { 8 } else { 2 } != 0;
    let name = key.strip_prefix("key.keyboard.").unwrap_or(key);
    let plain = |letter: &str| ctrl && !shift && !alt && name == letter;
    let key = Key {
        name,
        ctrl,
        shift,
        paste: plain("v"),
        select_all: plain("a"),
        copy: plain("c"),
        cut: plain("x"),
    };
    with(host, |s, cx| s.key(cx, key));
}

/// `removed`
fn removed(host: &dyn ClientHost) {
    if SCREEN.take().is_some() {
        widget::stop_hover_tracking();
        widget::close_list();
        sounds::stop(&Cx { host, width: 0, height: 0 });
        drop(take_acts());
    }
}
pub fn tick(host: &dyn ClientHost) {
    crate::local_civil::sync(host);
    if !ours(host) {
        removed(host);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn differences_are_counted() {
        let a = Config::defaults();
        let mut b = a.clone();
        assert_eq!(differences(&json(&a), &json(&b)), 0);
        b.surfaces.resolution = 8;
        b.general.blood_amount += 1;
        b.player.skin_colour_adopted = 5;
        assert_eq!(differences(&json(&a), &json(&b)), 2);
    }

    #[test]
    fn looks_can_be_put_on() {
        for preset in &presets::ALL {
            let mut once = Config::defaults();
            (preset.apply)(&mut once);
            let mut twice = once.clone();
            (preset.apply)(&mut twice);
            assert!(once == twice, "{}", preset.name);
        }
    }
}
