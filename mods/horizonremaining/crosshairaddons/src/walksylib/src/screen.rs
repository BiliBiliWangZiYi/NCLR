//! `core/gui/WalksyLibPanelScreen.java` with its widgets (`ScrollPanel`, `OptionGroupHeaderWidget`,
//! `OptionRowWidget`, the toggle, slider and icon rows, `SearchBar`, `ResetButton`, `ModWidget`,
//! `SidebarActionRow`), for one mod's page. All sizes are the Java's, times `uiScale`.
//!
//! Not here: the library's own pages (Teams, Appearance, Key Binds, Changelog), All Mods, and the
//! title's link buttons (a mod cannot open a link on Horizon).

use std::collections::HashMap;

use mod_api::{ClientHost, DrawContext};

use crate::gfx::{self, Face, Ui, alpha, fade, mix, text_width};
use crate::hud;
use crate::hud_edit::HudEditor;
use crate::option::{Kind, Opt, Page};
use crate::popover::{Confirm, Popover, PopoverOutcome};
use crate::theme as th;
use crate::font_table as ft;

const PANEL_FRACTION: f32 = 0.6085;
const MAX_PANEL_FRACTION: f32 = 0.96;
const CAP: f32 = 0.59043;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn contains(&self, p: [f32; 2]) -> bool {
        p[0] >= self.x && p[0] < self.right() && p[1] >= self.y && p[1] < self.bottom()
    }
    pub fn grown(&self, by: f32) -> Rect {
        Rect::new(self.x - by, self.y - by, self.w + by * 2.0, self.h + by * 2.0)
    }
}

/// `MathUtils.approach`: exponential, frame-rate independent.
pub fn approach(value: f32, target: f32, speed: f32, dt: f32) -> f32 {
    let next = value + (target - value) * (1.0 - (-speed * dt).exp());
    if (next - target).abs() < 0.001 { target } else { next }
}

/// A light glass capsule: what `ResetButton.knobStyle` looks like without its shaders.
pub fn capsule(ui: &mut Ui, r: Rect, radius: f32, hover: f32, s: f32) {
    ui.shadow(r.x, r.y, r.w, r.h, radius, 3.0 * s, 1.2 * s, alpha(0, 0.10));
    ui.round(r.x, r.y, r.w, r.h, radius, alpha(0xFFFFFF, 0.62 + 0.25 * hover));
    ui.outline(r.x, r.y, r.w, r.h, radius, 1.0 / ui.g, alpha(0xFFFFFF, 0.95));
}

/// A card of a group: white glass with a light edge.
pub fn card(ui: &mut Ui, r: Rect, radius: f32) {
    ui.round(r.x, r.y, r.w, r.h, radius, alpha(0xFFFFFF, th::tint_alpha(th::CARD_FILL_ALPHA)));
    ui.outline(r.x, r.y, r.w, r.h, radius, 1.0 / ui.g, alpha(0xFFFFFF, th::CARD_EDGE_ALPHA));
}

/// Text centred in a box on its cap height.
pub fn label_in(ui: &mut Ui, face: Face, text: &str, r: Rect, size: f32, color: u32) {
    let w = text_width(face, text, size);
    ui.text(face, text, r.cx() - w / 2.0, r.cy() + size * CAP / 2.0, size, color);
}

/// `ToggleControl`: a 30 by 13 track with a wide white knob that grows while held.
pub fn toggle(ui: &mut Ui, track: Rect, knob: f32, held: f32, s: f32) {
    let off = alpha(0x000000, th::tint_alpha(0.10));
    let on = th::ACCENT;
    ui.round(track.x, track.y, track.w, track.h, track.h / 2.0, mix(off, on, knob.clamp(0.0, 1.0)));
    let inset = 1.2 * s;
    let rest_h = track.h - inset * 2.0;
    let rest_w = rest_h * 1.5;
    let h = rest_h + held * (13.0 * s + 3.5 * 2.0 * s - rest_h);
    let w = h * 1.5;
    let min = track.x + inset + rest_w / 2.0;
    let max = track.right() - inset - rest_w / 2.0;
    let cx = min + (max - min) * knob.clamp(0.0, 1.0);
    let r = Rect::new(cx - w / 2.0, track.cy() - h / 2.0, w, h);
    ui.shadow(r.x, r.y, r.w, r.h, h / 2.0, 2.5 * s, 1.0 * s, alpha(0, 0.18));
    ui.round(r.x, r.y, r.w, r.h, h / 2.0, alpha(0xFFFFFF, 1.0 - 0.55 * held));
    if held > 0.01 {
        ui.outline(r.x, r.y, r.w, r.h, h / 2.0, 0.8 * s, alpha(0xFFFFFF, held));
    }
}

/// `SliderControl`: a 4 high track, the accent fill and the knob.
pub fn slider(ui: &mut Ui, track: Rect, t: f32, held: f32, knob_h: f32, press_h: f32, s: f32) {
    ui.round(track.x, track.y, track.w, track.h, track.h / 2.0, alpha(0x000000, th::TRACK_FILL_ALPHA));
    let rest_h = knob_h * s;
    let travel_min = track.x + rest_h * 1.55 / 2.0;
    let travel_max = track.right() - rest_h * 1.55 / 2.0;
    let cx = travel_min + (travel_max - travel_min) * t.clamp(0.0, 1.0);
    ui.round(track.x, track.y, (cx - track.x).max(0.0), track.h, track.h / 2.0, th::ACCENT);
    let h = rest_h + held * (press_h * s - rest_h);
    let w = h * 1.7;
    let r = Rect::new(cx - w / 2.0, track.cy() - h / 2.0, w, h);
    ui.shadow(r.x, r.y, r.w, r.h, h / 2.0, 2.5 * s, 1.0 * s, alpha(0, 0.18));
    ui.round(r.x, r.y, r.w, r.h, h / 2.0, alpha(0xFFFFFF, 1.0 - 0.55 * held));
    if held > 0.01 {
        ui.outline(r.x, r.y, r.w, r.h, h / 2.0, 0.8 * s, alpha(0xFFFFFF, held));
    }
}

/// Where the slider's value lands for a mouse at `x` on `track`.
pub fn slider_value(track: Rect, x: f32, knob_h: f32, s: f32, min: i32, max: i32, step: i32) -> i32 {
    let half = knob_h * s * 1.55 / 2.0;
    let t = ((x - track.x - half) / (track.w - half * 2.0)).clamp(0.0, 1.0);
    let raw = min as f32 + t * (max - min) as f32;
    let step = step.max(1);
    (min + ((raw - min as f32) / step as f32).round() as i32 * step).clamp(min, max)
}

/// A text box of the slider's value.
pub fn value_field(ui: &mut Ui, r: Rect, text: &str, size: f32, inset: f32, focused: bool, caret_on: bool, color: u32) {
    let radius = r.h / 2.0;
    ui.round(r.x, r.y, r.w, r.h, radius, alpha(th::FIELD_TINT, th::FIELD_TINT_ALPHA));
    ui.outline(r.x, r.y, r.w, r.h, radius, 1.0 / ui.g, if focused { th::ACCENT } else { alpha(0xFFFFFF, 0.6) });
    let baseline = r.cy() + size * 0.7 / 2.0;
    ui.text(Face::Regular, text, r.x + inset, baseline, size, color);
    if focused && caret_on {
        let x = r.x + inset + text_width(Face::Regular, text, size);
        ui.rect(x, r.cy() - size * 0.4, 1.0 / ui.g * 2.0, size * 0.8, color);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Toggle(usize),
    Track(usize),
    Field(usize),
    ResetMark(usize),
    EditHud(usize),
    EditAnimation(usize),
    ListControl(usize),
    Search,
    ResetAll,
    ModRow,
    HudRow,
    Scrollbar,
}

struct Press {
    target: Target,
    rect: Rect,
    /// The list entry whose "-" was pressed.
    removes: Option<usize>,
    start: [f32; 2],
    dragged: bool,
}

#[derive(Default, Clone, Copy)]
struct RowAnim {
    knob: f32,
    held: f32,
    reset: f32,
    hover: f32,
    started: bool,
}

/// One entry of the scrolled list, in content coordinates.
enum Item {
    Header { title: String, rect: Rect },
    Row { opt: usize, rect: Rect },
    /// A group's card, behind its rows.
    Card { rect: Rect, rows: usize },
}

struct Layout {
    s: f32,
    panel: Rect,
    sidebar: Rect,
    search: Rect,
    reset: Rect,
    content: Rect,
    scroll: Rect,
    edge_top: f32,
    subtitle: Vec<String>,
    subtitle_shift: f32,
    mods_header: f32,
    mod_row: Rect,
    hud_row: Rect,
}

pub struct Screen {
    pub page: Page,
    size: [f32; 2],
    scale: f32,
    gui_scale: f32,
    mouse: [f32; 2],
    opened: Option<u64>,
    last: u64,
    closing: Option<u64>,
    closed: bool,
    search: String,
    search_focus: bool,
    caret_clock: f32,
    scroll: f32,
    scroll_target: f32,
    press: Option<Press>,
    anim: HashMap<usize, RowAnim>,
    field: Option<(usize, String, bool)>,
    popover: Option<Popover>,
    hud_edit: Option<HudEditor>,
    item_bar: f32,
}

fn options(page: &Page) -> impl Iterator<Item = &Opt> {
    page.groups.iter().flat_map(|g| g.options.iter())
}

impl Screen {
    pub fn new(page: Page) -> Screen {
        Screen {
            page,
            size: [0.0, 0.0],
            scale: 1.0,
            gui_scale: 1.0,
            mouse: [-1.0, -1.0],
            opened: None,
            last: 0,
            closing: None,
            closed: false,
            search: String::new(),
            search_focus: false,
            caret_clock: 0.0,
            scroll: 0.0,
            scroll_target: 0.0,
            press: None,
            anim: HashMap::new(),
            field: None,
            popover: None,
            hud_edit: None,
            item_bar: 0.0,
        }
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// The HUD editor is up, over this screen.
    pub fn editing_hud(&self) -> bool {
        self.hud_edit.is_some()
    }

    pub fn option(&self, index: usize) -> Option<&Opt> {
        options(&self.page).nth(index)
    }

    /// The registered HUD elements, as they are now.
    pub fn hud_elements(&self) -> Vec<(String, hud::Element)> {
        options(&self.page)
            .filter_map(|o| match &o.kind {
                Kind::Grid { get, hud: Some(spec), .. } => Some((spec.id.clone(), hud::Element::of(&get()))),
                _ => None,
            })
            .collect()
    }

    /// `saveAllModConfigs`.
    pub fn save(&self) {
        (self.page.save)();
        hud::save(&self.hud_elements());
    }

    /// `onClose`: saves, then shrinks away.
    pub fn close(&mut self, host: &dyn ClientHost) {
        if self.closing.is_some() || self.closed {
            return;
        }
        self.save();
        self.popover = None;
        self.closing = Some(host.millis());
    }

    fn row_height(s: f32) -> f32 {
        (22.0 * s).round()
    }

    fn description_lines(o: &Opt, width: f32, s: f32) -> Vec<String> {
        match o.description {
            Some(text) => {
                let control = width * 0.55 - 8.0 * s;
                gfx::wrap(Face::Regular, text, 10.0 * s, control.max(1.0))
            }
            None => Vec::new(),
        }
    }

    pub fn full_row_height(o: &Opt, width: f32, s: f32) -> f32 {
        let base = match &o.kind {
            Kind::List { get, .. } => super::picker::row_height(get().len(), s),
            _ => Self::row_height(s),
        };
        let lines = Self::description_lines(o, width, s).len();
        if lines == 0 {
            base
        } else {
            base + (s * 1.0 + lines as f32 * 10.0 * s * 1.28 + 4.0 * s).round()
        }
    }

    fn layout(&self) -> Layout {
        let s = self.scale;
        let [width, height] = self.size;
        let fraction = MAX_PANEL_FRACTION.min(PANEL_FRACTION * 1.42);
        let (w, h) = ((width * fraction).floor(), (height * fraction).floor());
        let panel = Rect::new(((width - w) / 2.0).floor(), ((height - h) / 2.0).floor(), w, h);
        let margin = (8.0 * s).round();
        let sidebar_min = (128.0 * s).min(w * 0.32);
        let sidebar_w = (w * 0.208).clamp(sidebar_min, (208.0 * s).max(sidebar_min)).floor();
        let sidebar = Rect::new(panel.x + margin, panel.y + margin, sidebar_w, h - margin * 2.0);
        let search_h = (18.0 * s).round();
        let search_w = (160.0 * s).round();
        let search = Rect::new(panel.right() - margin - search_w, panel.y + margin, search_w, search_h);
        let reset_text = (search_h * 0.5).clamp(10.0 * s, 17.0 * s);
        let reset_w = (text_width(Face::Regular, "Reset", reset_text) + search_h).round().max(search_h);
        let reset = Rect::new(search.x - (8.0 * s).round() - reset_w, search.y, reset_w, search_h);
        let content_x = sidebar.right() + margin;
        let content = Rect::new(content_x, sidebar.y, panel.right() - margin - content_x, panel.bottom() - sidebar.y);

        let size = 11.0 * s;
        let mut subtitle = gfx::wrap(Face::Regular, self.page.description, size, content.w);
        subtitle.truncate(3);
        let line = (14.0 * s).round();
        let mut shift = 0.0;
        let mut row_height = 0.0;
        if !subtitle.is_empty() {
            let first = text_width(Face::Regular, &subtitle[0], size).min(content.w);
            if content.x + first > reset.x {
                let bottom = search.bottom() + (4.0 * s).round();
                let top = content.y + (17.0 * s).round() + (2.0 * s).round();
                shift = (bottom - top).max(0.0);
            }
            row_height = size.round() + (subtitle.len() - 1) as f32 * line + (2.0 * s).round() + shift;
        }
        let title_row = (17.0 * s).round() + (6.0 * s).round() + row_height;
        let tabs_y = content.y + title_row + (10.0 * s).round();
        let scroll = Rect::new(content.x, tabs_y, content.w, (content.bottom() - tabs_y).max(1.0));

        // The sidebar's list: "Mods", the mod, then "Edit HUD".
        let pad = (12.0 * s).round();
        let row = (20.0 * s).round();
        let top = sidebar.y + (18.0 * s).round();
        let gap = (8.0 * s).round();
        let mod_y = top + (6.0 * s).round() + gap;
        let mod_row = Rect::new(sidebar.x + pad, mod_y, sidebar.w - pad * 2.0, row);
        let hud_row = Rect::new(mod_row.x, mod_row.bottom() + gap * 2.0, mod_row.w, row);
        Layout {
            s,
            panel,
            sidebar,
            search,
            reset,
            content,
            scroll,
            edge_top: tabs_y - (10.0 * s).round(),
            subtitle,
            subtitle_shift: shift,
            mods_header: top,
            mod_row,
            hud_row,
        }
    }

    /// The scrolled list and its height.
    fn items(&self, l: &Layout) -> (Vec<Item>, f32) {
        let s = l.s;
        let width = (l.scroll.w - (2.5 + 6.0) * s).round().max(1.0);
        let header_h = (18.0 * s).round();
        let group_gap = (14.0 * s).round();
        let needle = self.search.to_lowercase().trim().to_string();
        let searching = !needle.is_empty();
        let mut items = Vec::new();
        let mut y = 0.0;
        let mut index = 0;
        let mut matches: Vec<usize> = Vec::new();
        let mut first = true;
        let push_card = |items: &mut Vec<Item>, y: &mut f32, rows: &[usize], screen: &Screen| {
            let card_at = items.len();
            let top = *y;
            for &i in rows {
                let o = screen.option(i).expect("listed option");
                let h = Self::full_row_height(o, width, s);
                items.push(Item::Row { opt: i, rect: Rect::new(0.0, *y, width, h) });
                *y += h;
            }
            items.insert(card_at, Item::Card { rect: Rect::new(0.0, top, width, *y - top), rows: rows.len() });
        };
        for group in &self.page.groups {
            let mut rows = Vec::new();
            for o in &group.options {
                if (o.shown)() && (!searching || o.name.to_lowercase().contains(&needle)) {
                    rows.push(index);
                }
                index += 1;
            }
            if searching {
                matches.append(&mut rows);
                continue;
            }
            if rows.is_empty() {
                continue;
            }
            if !first {
                y += group_gap;
            }
            first = false;
            items.push(Item::Header { title: group.name.to_string(), rect: Rect::new(0.0, y, width, header_h) });
            y += header_h;
            push_card(&mut items, &mut y, &rows, self);
        }
        if searching && !matches.is_empty() {
            let title = format!("{}  \u{b7}  {}", self.page.name, self.page.category);
            items.push(Item::Header { title, rect: Rect::new(0.0, y, width, header_h) });
            y += header_h;
            push_card(&mut items, &mut y, &matches, self);
        }
        (items, y)
    }

    fn max_scroll(&self, l: &Layout) -> f32 {
        (self.items(l).1 - l.scroll.h).max(0.0)
    }

    fn any_changed(&self) -> bool {
        options(&self.page).any(|o| {
            o.changed()
                || match &o.kind {
                    Kind::Grid { get, hud: Some(spec), .. } => {
                        let element = hud::Element::of(&get());
                        !hud::get(&spec.id, &element).is_default(&element)
                    }
                    _ => false,
                }
        })
    }

    fn reset_all(&mut self) {
        for o in options(&self.page) {
            o.reset();
        }
        for o in options(&self.page) {
            if let Kind::Grid { get, hud: Some(spec), .. } = &o.kind {
                hud::reset(&spec.id, &hud::Element::of(&get()));
            }
        }
        hud::save(&self.hud_elements());
        self.field = None;
    }

    /// Where a row's controls are.
    fn controls(o: &Opt, rect: Rect, s: f32) -> Vec<(Target, Rect)> {
        let label_h = rect.h.min(22.0 * s);
        let right = rect.right() - 8.0 * s;
        let area = rect.x + rect.w * 0.55;
        match &o.kind {
            Kind::Bool { .. } => {
                let (w, h) = (30.0 * s, 13.0 * s);
                vec![(Target::Toggle(0), Rect::new(right - w, rect.y + (label_h - h) / 2.0, w, h))]
            }
            Kind::Int { .. } => {
                let track_right = right - 34.0 * s;
                let field_h = label_h * 0.72;
                let field_x = track_right + 4.0 * s;
                vec![
                    (Target::Track(0), Rect::new(area, rect.y + (label_h - 4.0 * s) / 2.0, track_right - area, 4.0 * s)),
                    (Target::Field(0), Rect::new(field_x, rect.y + (label_h - field_h) / 2.0, right - field_x, field_h)),
                ]
            }
            Kind::List { .. } => super::picker::row_controls(rect, label_h, s).into_iter().map(|r| (Target::ListControl(0), r)).collect(),
            Kind::Grid { hud, .. } => {
                let size = 10.0 * s;
                let h = label_h * 0.8;
                let y = rect.y + (label_h - h) / 2.0;
                let w = text_width(Face::Regular, "Edit Animation", size) + 16.0 * s;
                let edit = Rect::new(right - w, y, w, h);
                let mut out = vec![(Target::EditAnimation(0), edit)];
                if hud.is_some() {
                    let hw = text_width(Face::Regular, "Edit HUD", size) + 16.0 * s;
                    out.push((Target::EditHud(0), Rect::new(edit.x - 8.0 * s - hw, y, hw, h)));
                }
                out
            }
        }
    }

    fn reset_mark(o: &Opt, rect: Rect, s: f32) -> Rect {
        let size = 11.0 * s;
        let icon = size * 1.1;
        let label_h = rect.h.min(22.0 * s);
        let x = rect.x + 8.0 * s + text_width(Face::Regular, o.name, size) + 5.0 * s;
        let baseline = rect.y + label_h / 2.0 + size * CAP * 0.5;
        let y = baseline - size * CAP * 0.5 - icon / 2.0;
        Rect::new(x, y, icon, icon)
    }

    // ---- drawing ----

    pub fn render(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
        let now = host.millis();
        let size = draw.size();
        let g = host.gui_scale().unwrap_or(1).max(1) as f32;
        let [pw, ph] = [size[0] * g, size[1] * g];
        let fit = (pw / 2560.0).min(ph / 1440.0).max(0.25);
        self.size = size;
        self.gui_scale = g;
        self.scale = 2.0 / g * fit * 1.42;
        self.mouse = mouse;
        let opened = *self.opened.get_or_insert(now);
        let dt = if self.last == 0 { 0.0 } else { (now.saturating_sub(self.last) as f32 / 1000.0).min(0.1) };
        self.last = now;
        self.caret_clock += dt;

        let ease = |t: f32| 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3);
        let mut progress = ease((now.saturating_sub(opened)) as f32 / 200.0);
        if let Some(at) = self.closing {
            let t = now.saturating_sub(at) as f32 / 180.0;
            progress = 1.0 - ease(t);
            if t >= 1.0 {
                self.closed = true;
            }
        }

        let mut ui = Ui::new(draw, g);
        if let Some(mut editor) = self.hud_edit.take() {
            editor.render(host, &mut ui, self, mouse, dt);
            if let Some(mut popover) = self.popover.take() {
                let s = self.scale;
                if popover.draw(host, &mut ui, self, editor.panel(), s, mouse, dt) {
                    self.popover = Some(popover);
                }
            }
            ui.flush();
            if !editor.is_done() {
                self.hud_edit = Some(editor);
            } else {
                self.opened = None;
                self.popover = None;
            }
            return;
        }
        ui.blur_behind();
        let l = self.layout();
        ui.pivot = [l.panel.cx(), l.panel.cy()];
        ui.zoom = 0.9 + 0.1 * progress;
        ui.opacity = progress;
        self.draw_shell(&mut ui, &l);
        self.draw_sidebar(&mut ui, host, &l, dt);
        self.draw_title(&mut ui, &l);
        self.draw_search(&mut ui, &l);
        self.draw_list(&mut ui, host, &l, dt);
        if let Some(mut popover) = self.popover.take() {
            ui.opacity = progress;
            let keep = popover.draw(host, &mut ui, self, l.panel, l.s, mouse, dt);
            if keep {
                self.popover = Some(popover);
            }
        }
        ui.flush();
    }

    fn draw_shell(&self, ui: &mut Ui, l: &Layout) {
        let (p, s) = (l.panel, l.s);
        let r = 18.0 * s;
        ui.shadow(p.x, p.y, p.w, p.h, r, 16.0 * s, 6.0 * s, alpha(0, 0.15));
        ui.round(p.x, p.y, p.w, p.h, r, alpha(th::PANEL_TINT, 0.74));
        ui.outline(p.x, p.y, p.w, p.h, r, 1.0 * s, alpha(0, 0.16));
        ui.outline(p.x + s, p.y + s, p.w - 2.0 * s, p.h - 2.0 * s, r - s, 1.0 * s, alpha(0xFFFFFF, 0.55));
        let b = l.sidebar;
        let br = 10.0 * s;
        ui.shadow(b.x, b.y, b.w, b.h, br, 8.0 * s, 2.0 * s, alpha(0, 0.07));
        ui.round(b.x, b.y, b.w, b.h, br, alpha(th::SIDEBAR_TINT, th::SIDEBAR_TINT_ALPHA));
        ui.round(b.x, b.y, b.w, b.h, br, alpha(0xFFFFFF, 0.28));
        ui.outline(b.x, b.y, b.w, b.h, br, 1.0 / ui.g, alpha(0xFFFFFF, 0.75));
    }

    fn draw_sidebar(&mut self, ui: &mut Ui, host: &dyn ClientHost, l: &Layout, dt: f32) {
        let s = l.s;
        let size = 11.0 * s;
        ui.text(Face::Medium, "Mods", l.mod_row.x, l.mods_header + size * 0.797, size, th::SECONDARY_LABEL);
        // The page's row, always selected.
        let r = l.mod_row;
        ui.round(r.x, r.y, r.w, r.h, 5.0 * s, th::selected_row(1.0));
        let icon = 13.0 * s;
        let gap = 6.0 * s;
        ui.image(self.page.icon.0, r.x + gap, r.cy() - icon / 2.0, icon, icon, [self.page.icon.1, self.page.icon.1], 0xFFFF_FFFF);
        let x = r.x + gap + icon + gap;
        let name = gfx::truncate(Face::Regular, self.page.name, size, r.right() - gap - x);
        ui.text(Face::Regular, &name, x, r.cy() + size * CAP / 2.0, size, th::LABEL);
        // Edit HUD.
        let r = l.hud_row;
        let active = self.hud_elements_visible(host);
        let hover = active && r.contains(self.mouse) && self.popover.is_none();
        self.item_bar = approach(self.item_bar, if hover { 1.0 } else { 0.0 }, 14.0, dt);
        if self.item_bar > 0.0 {
            ui.round(r.x, r.y, r.w, r.h, 5.0 * s, th::selected_row(self.item_bar * 0.45));
        }
        let a = if active { 1.0 } else { 0.4 };
        let tint = fade(if active { th::LABEL } else { th::TERTIARY_LABEL }, a);
        ui.icon(ft::ICON_HUD, r.x + gap, r.cy() - icon / 2.0, icon, tint);
        ui.text(Face::Regular, "Edit HUD", x, r.cy() + size * CAP / 2.0, size, tint);
    }

    /// `HudEditScreen.hasAnything`.
    fn hud_elements_visible(&self, _host: &dyn ClientHost) -> bool {
        options(&self.page).any(|o| matches!(&o.kind, Kind::Grid { hud: Some(_), .. }))
    }

    fn draw_title(&self, ui: &mut Ui, l: &Layout) {
        let s = l.s;
        let c = l.content;
        let size = 17.0 * s;
        let baseline = c.y + size * ft::ASCENT;
        ui.text(Face::Bold, self.page.name, c.x, baseline, size, th::LABEL);
        let author_size = 10.0 * s;
        let author = format!("By {}", self.page.authors);
        let x = c.x + text_width(Face::Bold, self.page.name, size) + 6.0 * s;
        if x + text_width(Face::Regular, &author, author_size) <= l.reset.x - 8.0 * s {
            ui.text(Face::Regular, &author, x, baseline, author_size, th::TERTIARY_LABEL);
        }
        let sub = 11.0 * s;
        let top = c.y + size + 2.0 * s + l.subtitle_shift;
        for (i, line) in l.subtitle.iter().enumerate() {
            let y = top + i as f32 * (14.0 * s).round() + sub * ft::ASCENT;
            let line = gfx::truncate(Face::Regular, line, sub, c.w);
            ui.text(Face::Regular, &line, c.x, y, sub, th::SECONDARY_LABEL);
        }
    }

    fn draw_search(&mut self, ui: &mut Ui, l: &Layout) {
        let s = l.s;
        let r = l.search;
        let radius = r.h / 2.0;
        let hover = r.contains(self.mouse) && self.popover.is_none();
        ui.round(r.x, r.y, r.w, r.h, radius, alpha(th::FIELD_TINT, th::FIELD_TINT_ALPHA * if hover { 0.8 } else { 0.65 }));
        ui.outline(r.x, r.y, r.w, r.h, radius, 1.0 / ui.g, if self.search_focus { th::ACCENT } else { alpha(0xFFFFFF, 0.8) });
        let size = (r.h * 0.5).clamp(10.0 * s, 15.0 * s);
        let icon = r.h * 0.55;
        ui.icon(ft::ICON_SEARCH, r.x + r.h * 0.5 - icon / 2.0, r.cy() - icon / 2.0, icon, th::LABEL);
        let x = r.x + r.h;
        let baseline = r.cy() + size * 0.70 * 0.5;
        if self.search.is_empty() && !self.search_focus {
            ui.text(Face::Regular, "Search", x, baseline, size, th::SECONDARY_LABEL);
        } else {
            ui.text(Face::Regular, &self.search, x, baseline, size, th::LABEL);
        }
        if self.search_focus && self.caret_clock.rem_euclid(1.0) < 0.5 {
            let cx = x + text_width(Face::Regular, &self.search, size);
            ui.rect(cx, r.cy() - size * 0.35 - 1.5 * s, (1.0 * s).max(1.0 / ui.g), size * 0.7 + 3.0 * s, th::LABEL);
        }
        // Reset: shown for a mod with a config, live once something differs from its default.
        let changed = self.any_changed();
        let r = l.reset;
        let hover = changed && r.contains(self.mouse) && self.popover.is_none();
        if changed {
            capsule(ui, r, r.h / 2.0, if hover { 1.0 } else { 0.0 }, s);
        } else {
            ui.round(r.x, r.y, r.w, r.h, r.h / 2.0, alpha(0xFFFFFF, 0.25));
        }
        let text = (r.h * 0.5).clamp(10.0 * s, 17.0 * s);
        label_in(ui, Face::Regular, "Reset", r, text, if changed { th::LABEL } else { th::TERTIARY_LABEL });
    }

    fn draw_list(&mut self, ui: &mut Ui, host: &dyn ClientHost, l: &Layout, dt: f32) {
        let s = l.s;
        let (items, total) = self.items(l);
        let max = (total - l.scroll.h).max(0.0);
        self.scroll_target = self.scroll_target.clamp(0.0, max);
        // Scroll Smoothness 150%.
        self.scroll = approach(self.scroll, self.scroll_target, 14.0 * 100.0 / 150.0, dt).clamp(0.0, max);
        let view = l.scroll;
        ui.push_clip(view.x - 3.0 * s, l.edge_top, view.w + 6.0 * s, view.bottom() - l.edge_top);
        let origin = [view.x, view.y - self.scroll];
        let at = |r: Rect| Rect::new(origin[0] + r.x, origin[1] + r.y, r.w, r.h);
        // `ScrollPanel.fadeAt`: rows dissolve in the band above the list.
        let band = (view.y - l.edge_top).max(1.0);
        let fade_at = move |y: f32| ((y - (view.y - band)) / band).clamp(0.0, 1.0);
        let outer = ui.opacity;
        let hovering = self.popover.is_none() && view.contains(self.mouse);
        if items.is_empty() {
            let text = format!("Nothing in this window matches \"{}\"", self.search.trim());
            label_in(ui, Face::Bold, "No options found", Rect::new(view.x, view.y + 20.0 * s, view.w, 12.0 * s), 13.0 * s, th::LABEL);
            label_in(ui, Face::Regular, &text, Rect::new(view.x, view.y + 36.0 * s, view.w, 12.0 * s), 11.0 * s, th::SECONDARY_LABEL);
        }
        let mut row_in_card = 0;
        let mut card_rows = 0;
        for item in &items {
            match item {
                Item::Header { title, rect } => {
                    let r = at(*rect);
                    let size = 13.0 * s;
                    ui.opacity = outer * fade_at(r.cy());
                    let baseline = r.y + (r.h - 3.0 * s) / 2.0 + size * CAP * 0.5;
                    ui.text(Face::Bold, title, r.x, baseline, size, th::LABEL);
                }
                Item::Card { rect, rows } => {
                    ui.opacity = outer;
                    card(ui, at(*rect), 6.0 * s);
                    row_in_card = 0;
                    card_rows = *rows;
                }
                Item::Row { opt, rect } => {
                    let r = at(*rect);
                    row_in_card += 1;
                    if r.bottom() < l.edge_top || r.y > view.bottom() {
                        continue;
                    }
                    ui.opacity = outer * fade_at(r.y + 11.0 * s);
                    self.draw_row(ui, host, *opt, r, s, dt, hovering);
                    if row_in_card < card_rows {
                        ui.rect(r.x, r.bottom(), r.w, 1.0 / ui.g, th::SEPARATOR);
                    }
                }
            }
        }
        ui.opacity = outer;
        ui.pop_clip();
        // The scrollbar.
        if max > 0.0 {
            let inset = 10.0 * s;
            let track = view.h - inset * 2.0;
            let thumb = (track * view.h / total).max(16.0 * s);
            let y = view.y + inset + (track - thumb) * self.scroll / max;
            let x = view.right() - 2.5 * s;
            let held = self.press.as_ref().is_some_and(|p| p.target == Target::Scrollbar);
            ui.round(x, y, 2.5 * s, thumb, 1.25 * s, alpha(0x000000, if held { 0.35 } else { 0.18 }));
        }
    }

    pub fn draw_row(&mut self, ui: &mut Ui, host: &dyn ClientHost, index: usize, r: Rect, s: f32, dt: f32, hovering: bool) {
        let mut anim = self.anim.get(&index).copied().unwrap_or_default();
        let mouse = if hovering { self.mouse } else { [-1.0, -1.0] };
        let press = self.press.as_ref().map(|p| p.target);
        let caret = self.caret_clock.rem_euclid(1.0) < 0.5;
        let field = self.field.clone().filter(|f| f.0 == index);
        let drag = self.press.as_ref().filter(|p| p.dragged).map(|p| p.start);
        let Some(o) = options(&self.page).nth(index) else {
            return;
        };
        let size = 11.0 * s;
        let label_h = r.h.min(22.0 * s);
        let baseline = r.y + label_h / 2.0 + size * CAP * 0.5;
        ui.text(Face::Regular, o.name, r.x + 8.0 * s, baseline, size, th::LABEL);
        // The reset mark beside a changed option.
        anim.reset = approach(anim.reset, if o.changed() { 1.0 } else { 0.0 }, 14.0, dt);
        if anim.reset > 0.0 {
            let mark = Self::reset_mark(o, r, s);
            let hover = mark.grown(3.0 * s).contains(mouse);
            anim.hover = approach(anim.hover, if hover { 1.0 } else { 0.0 }, 14.0, dt);
            let color = mix(th::TERTIARY_LABEL, th::LABEL, anim.hover);
            ui.icon(ft::ICON_RESET, mark.x, mark.y, mark.w, fade(color, anim.reset));
        }
        let controls = Self::controls(o, r, s);
        match &o.kind {
            Kind::Bool { get, .. } => {
                let track = controls[0].1;
                let value = if get() { 1.0 } else { 0.0 };
                let held = press == Some(Target::Toggle(index));
                let target = if held && drag.is_some() {
                    let inset = 1.2 * s + (track.h - 2.4 * s) * 0.75;
                    ((self.mouse[0] - track.x - inset) / (track.w - inset * 2.0)).clamp(0.0, 1.0)
                } else {
                    value
                };
                if !anim.started {
                    anim.knob = target;
                    anim.started = true;
                }
                anim.knob = approach(anim.knob, target, 18.0, dt);
                anim.held = approach(anim.held, if held { 1.0 } else { 0.0 }, 18.0, dt);
                toggle(ui, track, anim.knob, anim.held, s);
            }
            Kind::Int { get, min, max, .. } => {
                let value = get();
                let t = if max > min { (value - min) as f32 / (max - min) as f32 } else { 0.0 };
                let held = press == Some(Target::Track(index));
                if !anim.started {
                    anim.knob = t;
                    anim.started = true;
                }
                anim.knob = approach(anim.knob, t, 22.0, dt);
                anim.held = approach(anim.held, if held { 1.0 } else { 0.0 }, 18.0, dt);
                slider(ui, controls[0].1, anim.knob, anim.held, 12.0, 19.0, s);
                let text = field.as_ref().map_or_else(|| value.to_string(), |f| f.1.clone());
                let f = controls[1].1;
                value_field(ui, f, &text, (11.0 * s).min(f.h * 0.55 * 1.3), 4.0 * s, field.is_some(), caret, th::LABEL);
            }
            Kind::List { get, entries, .. } => {
                let list = get();
                let entries = entries(host);
                super::picker::draw_row(ui, r, label_h, s, &list, &entries, mouse);
            }
            Kind::Grid { get, .. } => {
                let animation = get();
                let edit = controls[0].1;
                let hud_pill = controls.get(1).map(|c| c.1);
                let right = hud_pill.map_or(edit.x, |h| h.x) - 8.0 * s;
                let ps = label_h * 0.8;
                let preview = Rect::new(right - ps, r.y + (label_h - ps) / 2.0, ps, ps);
                capsule(ui, preview, ps * 0.3, 0.0, s);
                if let Some(frame) = animation.current_frame() {
                    super::editor::grid_fitted(ui, frame, preview.grown(-3.0 * s));
                }
                let text = 10.0 * s;
                if let Some(h) = hud_pill {
                    capsule(ui, h, h.h / 2.0, if h.contains(mouse) { 1.0 } else { 0.0 }, s);
                    label_in(ui, Face::Regular, "Edit HUD", h, text, th::LABEL);
                }
                capsule(ui, edit, edit.h / 2.0, if edit.contains(mouse) { 1.0 } else { 0.0 }, s);
                label_in(ui, Face::Regular, "Edit Animation", edit, text, th::LABEL);
            }
        }
        // The description under the row.
        let width = r.w;
        let lines = Self::description_lines(o, width, s);
        let band = if lines.is_empty() { 0.0 } else { (s + lines.len() as f32 * 10.0 * s * 1.28 + 4.0 * s).round() };
        let mut y = r.bottom() - band + s;
        for line in lines {
            let ds = 10.0 * s;
            ui.text(Face::Regular, &line, r.x + 8.0 * s, y + ds * 0.8, ds, th::SECONDARY_LABEL);
            y += ds * 1.28;
        }
        self.anim.insert(index, anim);
    }

    // ---- input ----

    pub fn mouse_pressed(&mut self, host: &dyn ClientHost, mouse: [f32; 2], button: i32) {
        self.mouse = mouse;
        if self.closing.is_some() {
            return;
        }
        if let Some(mut popover) = self.popover.take() {
            let outcome = popover.mouse_pressed(host, self, mouse, button);
            self.after_popover(popover, outcome);
            return;
        }
        if let Some(mut editor) = self.hud_edit.take() {
            editor.mouse_pressed(host, self, mouse, button);
            self.hud_edit = Some(editor);
            return;
        }
        if button != 0 {
            return;
        }
        let l = self.layout();
        let s = l.s;
        // A text box loses focus to a click elsewhere.
        if !l.search.contains(mouse) {
            self.search_focus = false;
        }
        self.field = None;
        let mut hit: Option<(Target, Rect)> = None;
        if l.search.contains(mouse) {
            self.search_focus = true;
            self.caret_clock = 0.0;
            hit = Some((Target::Search, l.search));
        } else if l.reset.contains(mouse) {
            if self.any_changed() {
                hit = Some((Target::ResetAll, l.reset));
            }
        } else if l.mod_row.contains(mouse) {
            hit = Some((Target::ModRow, l.mod_row));
        } else if l.hud_row.contains(mouse) {
            hit = Some((Target::HudRow, l.hud_row));
        } else if l.scroll.contains(mouse) {
            let (items, total) = self.items(&l);
            let max = (total - l.scroll.h).max(0.0);
            if max > 0.0 && mouse[0] >= l.scroll.right() - 2.5 * s - 3.0 * s {
                hit = Some((Target::Scrollbar, l.scroll));
            }
            if hit.is_none() {
                let origin = [l.scroll.x, l.scroll.y - self.scroll];
                let rows: Vec<(usize, Rect)> = items
                    .iter()
                    .filter_map(|item| match item {
                        Item::Row { opt, rect } => Some((*opt, Rect::new(origin[0] + rect.x, origin[1] + rect.y, rect.w, rect.h))),
                        _ => None,
                    })
                    .collect();
                self.press_rows(mouse, &rows);
                return;
            }
        }
        if let Some((target, rect)) = hit {
            self.press = Some(Press { target, rect, removes: None, start: mouse, dragged: false });
        }
    }

    /// A press on whichever of the option rows is under the mouse.
    pub fn press_rows(&mut self, mouse: [f32; 2], rows: &[(usize, Rect)]) {
        self.mouse = mouse;
        self.field = None;
        let s = self.scale;
        for &(index, r) in rows {
            if !r.contains(mouse) {
                continue;
            }
            let Some(o) = self.option(index) else {
                continue;
            };
            let mut hit: Option<(Target, Rect)> = None;
            let mut removes: Option<usize> = None;
            if o.changed() {
                let mark = Self::reset_mark(o, r, s).grown(3.0 * s);
                if mark.contains(mouse) {
                    hit = Some((Target::ResetMark(index), mark));
                }
            }
            if hit.is_none() {
                for (at, (target, c)) in Self::controls(o, r, s).into_iter().enumerate() {
                    let slop = if matches!(target, Target::Toggle(_)) { 2.0 * s } else { 0.0 };
                    // The track answers over the whole height of the row's label line.
                    let area = match target {
                        Target::Track(_) => Rect::new(c.x, r.y, c.w, r.h.min(22.0 * s)),
                        _ => c.grown(slop),
                    };
                    if !area.contains(mouse) {
                        continue;
                    }
                    let target = match target {
                        Target::Toggle(_) => Target::Toggle(index),
                        Target::Track(_) => Target::Track(index),
                        Target::Field(_) => Target::Field(index),
                        Target::ListControl(_) => Target::ListControl(index),
                        Target::EditAnimation(_) => Target::EditAnimation(index),
                        Target::EditHud(_) => Target::EditHud(index),
                        other => other,
                    };
                    if matches!(target, Target::ListControl(_)) && at > 0 {
                        removes = Some(at - 1);
                    }
                    hit = Some((target, c));
                    break;
                }
            }
            if let Some((target, rect)) = hit {
                self.press = Some(Press { target, rect, removes, start: mouse, dragged: false });
                match target {
                    Target::Track(index) => self.drag_slider(index, rect, mouse[0]),
                    Target::Field(index) => {
                        if let Some(Kind::Int { get, .. }) = self.option(index).map(|o| &o.kind) {
                            self.field = Some((index, get().to_string(), true));
                            self.caret_clock = 0.0;
                        }
                    }
                    _ => {}
                }
            }
            return;
        }
    }

    fn remove_entry(&mut self, index: usize, at: usize) {
        if let Some(Kind::List { get, set, .. }) = self.option(index).map(|o| &o.kind) {
            let mut values = get();
            if at < values.len() {
                values.remove(at);
                set(values);
            }
        }
    }

    fn drag_slider(&mut self, index: usize, track: Rect, x: f32) {
        let s = self.scale;
        if let Some(Kind::Int { set, min, max, step, .. }) = self.option(index).map(|o| &o.kind) {
            set(slider_value(track, x, 12.0, s, *min, *max, *step));
        }
    }

    pub fn mouse_dragged(&mut self, host: &dyn ClientHost, mouse: [f32; 2]) {
        self.mouse = mouse;
        if let Some(mut popover) = self.popover.take() {
            popover.mouse_dragged(host, self, mouse);
            self.popover = Some(popover);
            return;
        }
        if let Some(mut editor) = self.hud_edit.take() {
            editor.mouse_dragged(host, self, mouse);
            self.hud_edit = Some(editor);
            return;
        }
        self.drag_rows(mouse);
    }

    pub fn drag_rows(&mut self, mouse: [f32; 2]) {
        self.mouse = mouse;
        let s = self.scale;
        let Some(press) = self.press.as_mut() else {
            return;
        };
        let moved = mouse[1] - press.start[1];
        if (mouse[0] - press.start[0]).abs() > 2.0 * s {
            press.dragged = true;
        }
        let (target, rect) = (press.target, press.rect);
        match target {
            Target::Track(index) => self.drag_slider(index, rect, mouse[0]),
            Target::Scrollbar => {
                let l = self.layout();
                let max = self.max_scroll(&l);
                let total = max + l.scroll.h;
                let track = l.scroll.h - 20.0 * s;
                let thumb = (track * l.scroll.h / total).max(16.0 * s);
                if track > thumb {
                    self.scroll_target = (self.scroll_target + moved * max / (track - thumb)).clamp(0.0, max);
                    self.scroll = self.scroll_target;
                }
                if let Some(p) = self.press.as_mut() {
                    p.start = mouse;
                }
            }
            _ => {}
        }
    }

    pub fn mouse_released(&mut self, host: &dyn ClientHost, button: i32) {
        if let Some(mut popover) = self.popover.take() {
            let outcome = popover.mouse_released(host, self, self.mouse, button);
            self.after_popover(popover, outcome);
            return;
        }
        if let Some(mut editor) = self.hud_edit.take() {
            editor.mouse_released(host, self, button);
            self.hud_edit = Some(editor);
            return;
        }
        if button != 0 {
            return;
        }
        self.release_rows(host);
    }

    pub fn release_rows(&mut self, host: &dyn ClientHost) {
        let Some(press) = self.press.take() else {
            return;
        };
        let mouse = self.mouse;
        let s = self.scale;
        let inside = press.rect.grown(2.0 * s).contains(mouse);
        match press.target {
            Target::Toggle(index) => {
                if let Some(Kind::Bool { get, set, .. }) = self.option(index).map(|o| &o.kind) {
                    if press.dragged {
                        let track = press.rect;
                        set((mouse[0] - track.x) / track.w > 0.5);
                    } else if inside {
                        set(!get());
                    }
                }
            }
            Target::ResetMark(index) if inside => {
                if let Some(o) = self.option(index) {
                    o.reset();
                }
            }
            Target::ResetAll if inside => {
                let message = format!("Are you sure you want to reset all the settings for {} back to default?", self.page.name);
                self.popover = Some(Popover::Confirm(Confirm::new(message, "Reset")));
            }
            Target::HudRow if inside && self.hud_elements_visible(host) => {
                self.save();
                self.hud_edit = Some(HudEditor::new(None));
            }
            Target::EditHud(index) if inside => {
                if let Some(Kind::Grid { hud: Some(spec), .. }) = self.option(index).map(|o| &o.kind) {
                    let id = spec.id.clone();
                    self.save();
                    self.hud_edit = Some(HudEditor::new(Some(id)));
                }
            }
            Target::EditAnimation(index) if inside => {
                self.popover = Some(Popover::Editor(Box::new(super::editor::Editor::new(index))));
            }
            Target::ListControl(index) if inside => {
                if press.removes.is_some() {
                    self.remove_entry(index, press.removes.unwrap_or(0));
                } else {
                    self.popover = Some(Popover::Picker(Box::new(super::picker::Picker::new(index, press.rect))));
                }
            }
            _ => {}
        }
    }

    fn after_popover(&mut self, popover: Popover, outcome: PopoverOutcome) {
        match outcome {
            PopoverOutcome::Keep => self.popover = Some(popover),
            PopoverOutcome::Close => {}
            PopoverOutcome::Confirmed => self.reset_all(),
        }
    }

    pub fn mouse_scrolled(&mut self, host: &dyn ClientHost, mouse: [f32; 2], vertical: f64) {
        self.mouse = mouse;
        if let Some(mut popover) = self.popover.take() {
            popover.mouse_scrolled(host, self, mouse, vertical);
            self.popover = Some(popover);
            return;
        }
        if let Some(mut editor) = self.hud_edit.take() {
            editor.mouse_scrolled(host, self, mouse, vertical);
            self.hud_edit = Some(editor);
            return;
        }
        let l = self.layout();
        if l.scroll.contains(mouse) {
            let max = self.max_scroll(&l);
            self.scroll_target = (self.scroll_target - vertical as f32 * 30.0 * l.s).clamp(0.0, max);
        }
    }

    pub fn key_pressed(&mut self, host: &dyn ClientHost, key: &str) {
        if self.closing.is_some() {
            return;
        }
        if let Some(mut popover) = self.popover.take() {
            let outcome = popover.key_pressed(host, self, key);
            self.after_popover(popover, outcome);
            return;
        }
        if let Some(mut editor) = self.hud_edit.take() {
            editor.key_pressed(host, self, key);
            self.hud_edit = Some(editor);
            return;
        }
        if let Some((index, text, all)) = self.field.clone() {
            match key {
                "key.keyboard.escape" | "key.keyboard.enter" | "key.keyboard.keypad.enter" => self.field = None,
                "key.keyboard.backspace" => {
                    let mut text = if all { String::new() } else { text };
                    text.pop();
                    self.type_field(index, text);
                }
                _ => {}
            }
            return;
        }
        if self.search_focus {
            match key {
                "key.keyboard.backspace" => {
                    self.search.pop();
                    self.scroll_target = 0.0;
                    return;
                }
                "key.keyboard.escape" => {}
                _ => return,
            }
        }
        if key == "key.keyboard.escape" {
            self.close(host);
        }
    }

    /// `ValueField.onTextChanged`: a number that parses is applied, snapped to the range.
    fn type_field(&mut self, index: usize, text: String) {
        if let Some(Kind::Int { set, min, max, step, .. }) = self.option(index).map(|o| &o.kind)
            && let Ok(v) = text.parse::<f64>()
        {
            let step = (*step).max(1);
            let v = v.clamp(*min as f64, *max as f64);
            set(*min + ((v - *min as f64) / step as f64).round() as i32 * step);
        }
        self.field = Some((index, text, false));
    }

    pub fn char_typed(&mut self, host: &dyn ClientHost, c: char) {
        if self.closing.is_some() {
            return;
        }
        if let Some(mut popover) = self.popover.take() {
            popover.char_typed(host, self, c);
            self.popover = Some(popover);
            return;
        }
        if self.hud_edit.is_some() && self.field.is_none() {
            return;
        }
        if let Some((index, text, all)) = self.field.clone() {
            let mut text = if all { String::new() } else { text };
            if (c.is_ascii_digit() || c == '.' || c == '-') && text.len() < 16 {
                text.push(c);
                self.type_field(index, text);
            }
            return;
        }
        if self.search_focus && !c.is_control() && self.search.chars().count() < 32 {
            self.search.push(c);
            self.scroll_target = 0.0;
            self.scroll = 0.0;
        }
    }

    /// The pointer's scale, for popovers that need it.
    pub fn ui_scale(&self) -> f32 {
        self.scale
    }

    pub fn pointer(&self) -> [f32; 2] {
        self.mouse
    }

    pub fn has_popover(&self) -> bool {
        self.popover.is_some()
    }
}
