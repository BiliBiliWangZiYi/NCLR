//! `core/hud/HudEditScreen.java` with `HudEntryRow`: every registered HUD element drawn where it
//! sits, to drag, resize and nudge, a list to hide elements while editing, and the settings of the
//! selected one.

use std::collections::HashSet;
use std::sync::Mutex;

use mod_api::ClientHost;
use mod_api::client::hud_layout::Blend;

use crate::editor::lit_cells;
use crate::font_table as ft;
use crate::gfx::{self, Face, Ui, alpha, fade, text_width};
use crate::hud::{self, Element, Space};
use crate::option::Kind;
use crate::popover::surface;
use crate::screen::{Rect, Screen, capsule, card, label_in, toggle};
use crate::theme as th;

const MARGIN: f32 = 14.0;
const PANEL_W: f32 = 236.0;
const LIST_W: f32 = 196.0;
const PAD: f32 = 12.0;
const LIST_ROW: f32 = 22.0;
const CAP: f32 = 0.59043;

/// Elements hidden on this screen, and where the two windows were dragged to.
struct Memory {
    hidden: Option<HashSet<String>>,
    panel: Option<[f32; 2]>,
    list: Option<[f32; 2]>,
    minimized: bool,
}

static MEMORY: Mutex<Memory> = Mutex::new(Memory { hidden: None, panel: None, list: None, minimized: false });

fn memory() -> std::sync::MutexGuard<'static, Memory> {
    MEMORY.lock().unwrap_or_else(|e| e.into_inner())
}

fn hidden(id: &str) -> bool {
    memory().hidden.as_ref().is_some_and(|h| h.contains(id))
}

fn set_hidden(id: &str, value: bool) {
    let mut m = memory();
    let set = m.hidden.get_or_insert_with(HashSet::new);
    if value {
        set.insert(id.to_string());
    } else {
        set.remove(id);
    }
}

/// One element as it is this frame.
#[derive(Clone)]
struct Placed {
    option: usize,
    id: String,
    name: String,
    element: Element,
    space: Space,
    at: [f32; 2],
}

impl Placed {
    fn rect(&self) -> Rect {
        Rect::new(self.at[0], self.at[1], self.element.width(self.space.scale), self.element.height(self.space.scale))
    }
}

#[derive(Clone, Copy)]
enum Gesture {
    Move { grab: [f32; 2] },
    Resize { left: f32, top: f32, scale: f32, reach: f32 },
    Panel { grab: [f32; 2] },
    List { grab: [f32; 2] },
}

#[derive(Default)]
struct Windows {
    panel: Option<Rect>,
    reset: Rect,
    list: Rect,
    show_all: Rect,
    minimize: Rect,
    entries: Vec<(String, Rect, Rect)>,
    rows: Vec<(usize, Rect)>,
}

pub struct HudEditor {
    selected: Option<String>,
    gesture: Option<(String, Gesture, Space)>,
    pressed_button: Option<Rect>,
    undo: Vec<(String, Space, Space)>,
    redo: Vec<(String, Space, Space)>,
    windows: Windows,
    done: bool,
    scale: f32,
    size: [f32; 2],
}

impl HudEditor {
    pub fn new(selected: Option<String>) -> HudEditor {
        HudEditor {
            selected,
            gesture: None,
            pressed_button: None,
            undo: Vec::new(),
            redo: Vec::new(),
            windows: Windows::default(),
            done: false,
            scale: 1.0,
            size: [0.0, 0.0],
        }
    }

    pub fn is_done(&self) -> bool {
        self.done
    }

    /// The settings window, where the popovers of its rows open.
    pub fn panel(&self) -> Rect {
        self.windows.panel.unwrap_or(Rect::new(0.0, 0.0, self.size[0], self.size[1]))
    }

    fn placed(&self, screen: &Screen) -> Vec<Placed> {
        let mut out = Vec::new();
        let mut index = 0;
        for group in &screen.page.groups {
            for o in &group.options {
                if let Kind::Grid { get, hud: Some(spec), .. } = &o.kind {
                    let element = Element::of(&get());
                    let space = hud::get(&spec.id, &element);
                    out.push(Placed { option: index, id: spec.id.clone(), name: spec.name.clone(), element, at: space.position(&element, self.size), space });
                }
                index += 1;
            }
        }
        out
    }

    fn shown(&self, screen: &Screen) -> Vec<Placed> {
        self.placed(screen).into_iter().filter(|p| !hidden(&p.id)).collect()
    }

    fn handle(&self, p: &Placed) -> [f32; 2] {
        let r = p.rect();
        [r.right() + 2.0 * self.scale, r.bottom() + 2.0 * self.scale]
    }

    fn handle_at<'a>(&self, all: &'a [Placed], mouse: [f32; 2]) -> Option<&'a Placed> {
        let reach = 11.0 * self.scale / 2.0;
        all.iter().rev().find(|p| {
            let h = self.handle(p);
            (mouse[0] - h[0]).abs() <= reach && (mouse[1] - h[1]).abs() <= reach
        })
    }

    fn at<'a>(&self, all: &'a [Placed], mouse: [f32; 2]) -> Option<&'a Placed> {
        let min = 14.0 * self.scale;
        all.iter().rev().find(|p| {
            let r = p.rect();
            let (w, h) = (r.w.max(min), r.h.max(min));
            Rect::new(r.x - (w - r.w) / 2.0, r.y - (h - r.h) / 2.0, w, h).contains(mouse)
        })
    }

    fn in_window(&self, mouse: [f32; 2]) -> bool {
        self.windows.list.contains(mouse) || self.windows.panel.is_some_and(|p| p.contains(mouse))
    }

    fn record(&mut self, id: &str, before: Space, after: Space) {
        if before != after {
            self.redo.clear();
            self.undo.push((id.to_string(), before, after));
            if self.undo.len() > 100 {
                self.undo.remove(0);
            }
        }
    }

    // ---- drawing ----

    pub fn render(&mut self, host: &dyn ClientHost, ui: &mut Ui, screen: &mut Screen, mouse: [f32; 2], dt: f32) {
        self.size = ui.size();
        self.scale = screen.ui_scale();
        let s = self.scale;
        let [width, height] = self.size;
        ui.rect(0.0, 0.0, width, height, alpha(0, 0.15));
        if host.local_player().is_none() {
            reference_hud(ui, width, height);
        }
        let all = self.shown(screen);
        let idle = self.gesture.is_none() && !self.in_window(mouse) && !screen.has_popover();
        let handle = if idle { self.handle_at(&all, mouse).map(|p| p.id.clone()) } else { None };
        let pointed = if idle {
            handle.clone().or_else(|| self.at(&all, mouse).map(|p| p.id.clone()))
        } else {
            self.gesture.as_ref().map(|g| g.0.clone())
        };
        for p in &all {
            let r = p.rect();
            let visible = match screen.option(p.option).map(|o| &o.kind) {
                Some(Kind::Grid { hud: Some(spec), .. }) => (spec.visible)(host),
                _ => false,
            };
            let lit = pointed.as_deref() == Some(p.id.as_str()) || self.selected.as_deref() == Some(p.id.as_str());
            let edge = if lit { th::ACCENT } else { alpha(0xFFFFFF, if visible { 0.85 } else { 0.35 }) };
            let outer = r.grown(2.0 * s);
            let line = 1.0 / ui.g;
            ui.rect(outer.x, outer.y, outer.w, line, edge);
            ui.rect(outer.x, outer.bottom() - line, outer.w, line, edge);
            ui.rect(outer.x, outer.y, line, outer.h, edge);
            ui.rect(outer.right() - line, outer.y, line, outer.h, edge);
            if let Some(Kind::Grid { get, .. }) = screen.option(p.option).map(|o| &o.kind)
                && let Some(frame) = get().current_frame()
            {
                lit_cells(ui, frame, r.x, r.y, p.element.cell_pixels(p.space.scale));
            }
            if lit {
                let h = self.handle(p);
                let side = 5.0 * s;
                let active = handle.as_deref() == Some(p.id.as_str()) || matches!(&self.gesture, Some((id, Gesture::Resize { .. }, _)) if *id == p.id);
                let (edge, fill) = if active { (th::ACCENT, 0xFFFF_FFFF) } else { (0xFFFF_FFFF, th::ACCENT) };
                ui.round(h[0] - side / 2.0, h[1] - side / 2.0, side, side, side * 0.25, edge);
                ui.round(h[0] - side / 2.0 + line, h[1] - side / 2.0 + line, side - 2.0 * line, side - 2.0 * line, side * 0.2, fill);
            }
        }
        // The guides of a dragged element that sits on an anchor.
        if let Some((id, Gesture::Move { .. }, _)) = &self.gesture
            && let Some(p) = all.iter().find(|p| &p.id == id)
        {
            let line = 1.0 / ui.g;
            let color = fade(th::ACCENT, 0.7);
            if p.space.offset_x == 0.0 {
                ui.rect((p.space.anchor_x * width).min(width - line), 0.0, line, height, color);
            }
            if p.space.offset_y == 0.0 {
                ui.rect(0.0, (p.space.anchor_y * height).min(height - line), width, line, color);
            }
        }
        self.draw_list(ui, screen, mouse);
        self.draw_panel(host, ui, screen, mouse, dt);
    }

    fn place(&self, wanted: [f32; 2], w: f32, h: f32) -> [f32; 2] {
        let margin = (MARGIN * self.scale).round();
        let clamp = |v: f32, size: f32, screen: f32| v.clamp(margin, (screen - margin - size).max(margin)).round();
        [clamp(wanted[0], w, self.size[0]), clamp(wanted[1], h, self.size[1])]
    }

    fn draw_list(&mut self, ui: &mut Ui, screen: &Screen, mouse: [f32; 2]) {
        let s = self.scale;
        let all = self.placed(screen);
        if all.is_empty() {
            self.windows.list = Rect::default();
            return;
        }
        let (stored, minimized) = {
            let m = memory();
            (m.list, m.minimized)
        };
        let pad = PAD * s;
        let header_top = (PAD + 8.0) * s;
        let title_row = (13.0 * s).max((18.0 * s).round());
        let sub_size = 10.0 * s;
        let subtitle = gfx::wrap(Face::Regular, "Hide entries on this screen to click ones under them", sub_size, (LIST_W * s).round() - 2.0 * pad);
        let header = if minimized {
            header_top + title_row + pad
        } else {
            header_top + title_row + 6.0 * s + subtitle.len() as f32 * 13.0 * s + 10.0 * s
        };
        let button = (18.0 * s).round();
        let width = if minimized { pad * 2.0 + text_width(Face::Bold, "HUD Elements", 13.0 * s) + 8.0 * s + button } else { (LIST_W * s).round() };
        let row = LIST_ROW * s;
        let body = if minimized { 0.0 } else { all.len() as f32 * row + pad };
        let h = header + body;
        let margin = (MARGIN * s).round();
        let at = self.place(stored.unwrap_or([margin, margin]), width, h);
        let list = Rect::new(at[0], at[1], width.round(), h.round());
        self.windows.list = list;
        surface(ui, list, s);
        grabber(ui, list, s);
        ui.text(Face::Bold, "HUD Elements", list.x + pad, list.y + header_top + title_row / 2.0 + 13.0 * s * CAP / 2.0, 13.0 * s, th::LABEL);
        self.windows.minimize = Rect::new(list.right() - pad - button, list.y + header_top + (title_row - button) / 2.0, button, button);
        let r = self.windows.minimize;
        capsule(ui, r, r.h / 2.0, if r.contains(mouse) { 1.0 } else { 0.0 }, s);
        let side = r.h * 0.42;
        ui.icon(if minimized { ft::ICON_PLUS } else { ft::ICON_MINUS }, r.cx() - side / 2.0, r.cy() - side / 2.0, side, th::LABEL);
        self.windows.entries.clear();
        self.windows.show_all = Rect::default();
        if minimized {
            return;
        }
        let text = (button * 0.5).clamp(10.0 * s, 17.0 * s);
        let w = (text_width(Face::Regular, "Show All", text) + button).round();
        let show = Rect::new(r.x - 8.0 * s - w, r.y, w, button);
        let any = all.iter().any(|p| hidden(&p.id));
        self.windows.show_all = show;
        capsule(ui, show, show.h / 2.0, if any && show.contains(mouse) { 1.0 } else { 0.0 }, s);
        label_in(ui, Face::Regular, "Show All", show, text, if any { th::LABEL } else { th::TERTIARY_LABEL });
        for (i, line) in subtitle.iter().enumerate() {
            let y = list.y + header_top + title_row + 6.0 * s + i as f32 * 13.0 * s;
            ui.text(Face::Regular, line, list.x + pad, y + sub_size * 0.8, sub_size, th::SECONDARY_LABEL);
        }
        let group = Rect::new(list.x + pad, list.y + header, list.w - 2.0 * pad, all.len() as f32 * row);
        card(ui, group, 6.0 * s);
        for (i, p) in all.iter().enumerate() {
            let r = Rect::new(group.x, group.y + i as f32 * row, group.w, row);
            let off = hidden(&p.id);
            if self.selected.as_deref() == Some(p.id.as_str()) {
                ui.round(r.x, r.y, r.w, r.h, 5.0 * s, th::selected_row(1.0));
            } else if r.contains(mouse) {
                ui.round(r.x, r.y, r.w, r.h, 5.0 * s, th::selected_row(0.45));
            }
            if i > 0 {
                ui.rect(r.x, r.y, r.w, 1.0 / ui.g, th::SEPARATOR);
            }
            let size = 11.0 * s;
            let track = Rect::new(r.right() - 8.0 * s - 30.0 * s, r.cy() - 6.5 * s, 30.0 * s, 13.0 * s);
            let name = gfx::truncate(Face::Regular, &p.name, size, track.x - r.x - 16.0 * s);
            ui.text(Face::Regular, &name, r.x + 8.0 * s, r.cy() + size * CAP / 2.0, size, if off { th::TERTIARY_LABEL } else { th::LABEL });
            toggle(ui, track, if off { 0.0 } else { 1.0 }, 0.0, s);
            self.windows.entries.push((p.id.clone(), r, track));
        }
    }

    fn draw_panel(&mut self, host: &dyn ClientHost, ui: &mut Ui, screen: &mut Screen, mouse: [f32; 2], dt: f32) {
        let s = self.scale;
        let selected = self.selected.clone().and_then(|id| self.placed(screen).into_iter().find(|p| p.id == id));
        self.windows.panel = None;
        self.windows.rows.clear();
        let Some(p) = selected else {
            return;
        };
        let pad = PAD * s;
        let header = (PAD + 8.0 + 2.0 + 10.0) * s + 15.0 * s + 11.0 * s;
        let width = (PANEL_W * s).round();
        // The element's two options: its animation, and the environment blend.
        let mut options = vec![p.option];
        let mut index = 0;
        for group in &screen.page.groups {
            for o in &group.options {
                if o.name == "Environment Blend" {
                    options.push(index);
                }
                index += 1;
            }
        }
        let row_w = width - 2.0 * pad;
        let heights: Vec<f32> = options.iter().filter_map(|&i| screen.option(i)).map(|o| Screen::full_row_height(o, row_w, s)).collect();
        let body: f32 = heights.iter().sum();
        let height = header + body + pad;
        let margin = (MARGIN * s).round();
        let stored = memory().panel;
        let right = p.at[0] + p.rect().w / 2.0 < self.size[0] / 2.0;
        let mut at = self.place(stored.unwrap_or([if right { self.size[0] - margin - width } else { margin }, margin]), width, height);
        // The two windows do not sit on one another.
        let list = self.windows.list;
        if at[0] < list.right() + 6.0 * s && list.x < at[0] + width + 6.0 * s && at[1] < list.bottom() + 6.0 * s && list.y < at[1] + height + 6.0 * s {
            at = self.place([list.right() + 6.0 * s, at[1]], width, height);
        }
        let panel = Rect::new(at[0], at[1], width, height.round());
        self.windows.panel = Some(panel);
        surface(ui, panel, s);
        grabber(ui, panel, s);
        let button = (18.0 * s).round();
        let text = (button * 0.5).clamp(10.0 * s, 17.0 * s);
        let w = (text_width(Face::Regular, "Reset Position", text) + button).round();
        let reset = Rect::new(panel.right() - pad - w, panel.y + (PAD + 8.0) * s, w, button);
        self.windows.reset = reset;
        let changed = !p.space.is_default(&p.element);
        capsule(ui, reset, reset.h / 2.0, if changed && reset.contains(mouse) { 1.0 } else { 0.0 }, s);
        label_in(ui, Face::Regular, "Reset Position", reset, text, if changed { th::LABEL } else { th::TERTIARY_LABEL });
        let title = 15.0 * s;
        let top = panel.y + (PAD + 8.0) * s;
        let name = gfx::truncate(Face::Bold, &p.name, title, reset.x - 8.0 * s - panel.x - pad);
        ui.text(Face::Bold, &name, panel.x + pad, top + title * 0.8, title, th::LABEL);
        let sub = 11.0 * s;
        let subtitle = format!("{}  \u{b7}  {}%", screen.page.name, (p.space.scale * 100.0).round() as i32);
        ui.text(Face::Regular, &subtitle, panel.x + pad, top + title + 2.0 * s + sub * 0.8, sub, th::SECONDARY_LABEL);
        let group = Rect::new(panel.x + pad, panel.y + header, row_w, body);
        card(ui, group, 6.0 * s);
        let mut y = group.y;
        for (&i, h) in options.iter().zip(heights) {
            let r = Rect::new(group.x, y, row_w, h);
            let hovering = !screen.has_popover();
            screen.draw_row(ui, host, i, r, s, dt, hovering);
            self.windows.rows.push((i, r));
            y += h;
        }
    }

    // ---- input ----

    pub fn mouse_pressed(&mut self, _host: &dyn ClientHost, screen: &mut Screen, mouse: [f32; 2], button: i32) {
        let s = self.scale;
        if let Some(panel) = self.windows.panel
            && panel.contains(mouse)
        {
            if button != 0 {
                return;
            }
            if self.windows.reset.contains(mouse) {
                self.pressed_button = Some(self.windows.reset);
            } else if mouse[1] < panel.y + (PAD + 8.0 + 30.0) * s {
                self.gesture = Some((String::new(), Gesture::Panel { grab: [mouse[0] - panel.x, mouse[1] - panel.y] }, Space::default_of(&Element { cells_w: 1, cells_h: 1, size: 1.0, default_offset: [0.0, 0.0] })));
            } else {
                screen.press_rows(mouse, &self.windows.rows);
            }
            return;
        }
        if self.windows.list.contains(mouse) {
            if button != 0 {
                return;
            }
            if self.windows.minimize.contains(mouse) {
                self.pressed_button = Some(self.windows.minimize);
            } else if self.windows.show_all.contains(mouse) {
                self.pressed_button = Some(self.windows.show_all);
            } else if let Some((id, _, track)) = self.windows.entries.iter().find(|(_, r, _)| r.contains(mouse)) {
                if track.grown(2.0 * s).contains(mouse) {
                    let off = !hidden(id);
                    set_hidden(id, off);
                    if off && self.selected.as_ref() == Some(id) {
                        self.selected = None;
                    }
                } else {
                    set_hidden(id, false);
                    self.selected = Some(id.clone());
                }
            } else {
                let list = self.windows.list;
                self.gesture = Some((String::new(), Gesture::List { grab: [mouse[0] - list.x, mouse[1] - list.y] }, Space::default_of(&Element { cells_w: 1, cells_h: 1, size: 1.0, default_offset: [0.0, 0.0] })));
            }
            return;
        }
        if button != 0 {
            return;
        }
        let all = self.shown(screen);
        if let Some(p) = self.handle_at(&all, mouse).cloned() {
            self.selected = Some(p.id.clone());
            let reach = (mouse[0] - p.at[0] + mouse[1] - p.at[1]).max(1.0);
            self.gesture = Some((p.id.clone(), Gesture::Resize { left: p.at[0], top: p.at[1], scale: p.space.scale, reach }, p.space));
        } else if let Some(p) = self.at(&all, mouse).cloned() {
            self.selected = Some(p.id.clone());
            let r = p.rect();
            let grab = [(mouse[0] - r.x).clamp(0.0, r.w), (mouse[1] - r.y).clamp(0.0, r.h)];
            self.gesture = Some((p.id.clone(), Gesture::Move { grab }, p.space));
        } else {
            self.selected = None;
        }
    }

    pub fn mouse_dragged(&mut self, _host: &dyn ClientHost, screen: &mut Screen, mouse: [f32; 2]) {
        let Some((id, gesture, _)) = self.gesture.clone() else {
            screen.drag_rows(mouse);
            return;
        };
        match gesture {
            Gesture::Panel { grab } => memory().panel = Some([mouse[0] - grab[0], mouse[1] - grab[1]]),
            Gesture::List { grab } => memory().list = Some([mouse[0] - grab[0], mouse[1] - grab[1]]),
            Gesture::Move { grab } => {
                if let Some(p) = self.placed(screen).into_iter().find(|p| p.id == id) {
                    let mut space = p.space;
                    space.set_screen_position(&p.element, self.size, [mouse[0] - grab[0], mouse[1] - grab[1]]);
                    hud::set(&id, space);
                }
            }
            Gesture::Resize { left, top, scale, reach } => {
                if let Some(p) = self.placed(screen).into_iter().find(|p| p.id == id) {
                    let now = (mouse[0] - left + mouse[1] - top).max(0.0);
                    let mut space = p.space;
                    space.set_scale(&p.element, scale * now / reach);
                    space.set_screen_position(&p.element, self.size, [left, top]);
                    hud::set(&id, space);
                }
            }
        }
    }

    pub fn mouse_released(&mut self, host: &dyn ClientHost, screen: &mut Screen, _button: i32) {
        if let Some(button) = self.pressed_button.take() {
            let mouse = screen.pointer();
            if !button.contains(mouse) {
                return;
            }
            if button == self.windows.reset {
                if let Some(id) = self.selected.clone()
                    && let Some(p) = self.placed(screen).into_iter().find(|p| p.id == id)
                {
                    hud::reset(&id, &p.element);
                    self.record(&id, p.space, Space::default_of(&p.element));
                }
            } else if button == self.windows.minimize {
                let mut m = memory();
                m.minimized = !m.minimized;
            } else if button == self.windows.show_all {
                memory().hidden = None;
            }
            return;
        }
        match self.gesture.take() {
            Some((id, Gesture::Move { .. } | Gesture::Resize { .. }, before)) => {
                if let Some(p) = self.placed(screen).into_iter().find(|p| p.id == id) {
                    self.record(&id, before, p.space);
                }
            }
            Some(_) => {}
            None => screen.release_rows(host),
        }
    }

    pub fn mouse_scrolled(&mut self, _host: &dyn ClientHost, screen: &mut Screen, mouse: [f32; 2], vertical: f64) {
        if self.in_window(mouse) {
            return;
        }
        let all = self.shown(screen);
        if let Some(p) = self.at(&all, mouse).cloned() {
            self.selected = Some(p.id.clone());
            let mut space = p.space;
            space.set_scale(&p.element, space.scale + vertical as f32 * p.element.scale_step());
            hud::set(&p.id, space);
            self.record(&p.id, p.space, space);
        }
    }

    pub fn key_pressed(&mut self, host: &dyn ClientHost, screen: &mut Screen, key: &str) {
        let held = |name: &str| host.is_key_down(&format!("key.keyboard.left.{name}")) || host.is_key_down(&format!("key.keyboard.right.{name}"));
        if key == "key.keyboard.escape" {
            self.leave(screen);
            return;
        }
        if key == "key.keyboard.z" && held("alt") {
            let back = !held("shift");
            let change = if back { self.undo.pop() } else { self.redo.pop() };
            if let Some((id, before, after)) = change {
                hud::set(&id, if back { before } else { after });
                self.selected = Some(id.clone());
                if back { &mut self.redo } else { &mut self.undo }.push((id, before, after));
            }
            return;
        }
        let step = if held("shift") { 5.0 } else { 0.5 };
        let delta = match key {
            "key.keyboard.left" => [-step, 0.0],
            "key.keyboard.right" => [step, 0.0],
            "key.keyboard.up" => [0.0, -step],
            "key.keyboard.down" => [0.0, step],
            _ => return,
        };
        if let Some(id) = self.selected.clone()
            && let Some(p) = self.placed(screen).into_iter().find(|p| p.id == id)
        {
            let mut space = p.space;
            space.nudge(&p.element, self.size, delta[0], delta[1]);
            hud::set(&id, space);
            self.record(&id, p.space, space);
        }
    }

    /// `HudEditScreen.removed`: the layout and every config are saved.
    fn leave(&mut self, screen: &Screen) {
        screen.save();
        self.done = true;
    }
}

fn grabber(ui: &mut Ui, window: Rect, s: f32) {
    let (w, h) = (30.0 * s, 4.0 * s);
    ui.round(window.cx() - w / 2.0, window.y + 6.0 * s, w, h, h / 2.0, th::TERTIARY_LABEL);
}

/// `extractReferenceHud`: stands in for the game's HUD outside a world.
fn reference_hud(ui: &mut Ui, width: f32, height: f32) {
    let (w, h) = (width.floor(), height.floor());
    let left = (w / 2.0).floor() - 91.0;
    let white = 0xFFFF_FFFF;
    let mut sprite = |name: &'static str, x: f32, y: f32, sw: f32, sh: f32, blend: Blend| ui.sprite(name, x, y, sw, sh, white, blend);
    sprite("minecraft:hud/hotbar", left, h - 22.0, 182.0, 22.0, Blend::Textured);
    sprite("minecraft:hud/hotbar_offhand_left", left - 29.0, h - 23.0, 29.0, 24.0, Blend::Textured);
    sprite("minecraft:hud/hotbar_selection", left - 1.0, h - 23.0, 24.0, 23.0, Blend::Textured);
    sprite("minecraft:hud/experience_bar_background", left, h - 29.0, 182.0, 5.0, Blend::Textured);
    for i in 0..10 {
        sprite("minecraft:hud/heart/container", left + i as f32 * 8.0, h - 39.0, 9.0, 9.0, Blend::Textured);
        sprite("minecraft:hud/food_empty", (w / 2.0).floor() + 91.0 - 9.0 - i as f32 * 8.0, h - 39.0, 9.0, 9.0, Blend::Textured);
    }
    sprite("minecraft:hud/crosshair", ((w - 15.0) / 2.0).floor(), ((h - 15.0) / 2.0).floor(), 15.0, 15.0, Blend::Crosshair);
}
