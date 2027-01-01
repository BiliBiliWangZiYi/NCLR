//! `GuiCameraPresetEditor`: the saved free camera views, each with Recall, Rename, Set Here and Remove.

use std::cell::Cell;

use mod_api::{ClientHost, DrawContext, Text};

use crate::malilib::gfx::{Cx, Dim, Gfx, KeyEvent, MouseEvent};
use crate::malilib::widgets::{Button, EditBox};
use crate::{flags, presets};

#[derive(Clone, Copy)]
enum Act {
    Show,
    Clear,
    Create,
    Recall(i64),
    Rename(i64),
    SetHere(i64),
    Remove(i64),
}

pub struct PresetScreen {
    show_all: bool,
    scroll: usize,
    selected: Option<i64>,
    /// The rename box, over the list.
    rename: Option<(i64, EditBox, String)>,
    width: i32,
    height: i32,
}

const WHITE: u32 = 0xFFFF_FFFF;
/// `browserEntryHeight`.
const ROW: i32 = 22;

impl PresetScreen {
    pub fn new() -> Self {
        PresetScreen { show_all: false, scroll: 0, selected: None, rename: None, width: 0, height: 0 }
    }

    fn shown(&self, host: &dyn ClientHost) -> Vec<presets::Preset> {
        let dim = host.dimension();
        presets::all(host).into_iter().filter(|p| self.show_all || p.dim == dim).collect()
    }

    fn rows(&self) -> usize {
        ((self.height - 80 - 8) / ROW).max(1) as usize
    }

    /// Every button where it is: the two top ones' row, then each preset's.
    fn buttons(&self, cx: &Cx) -> Vec<(Act, String, Dim)> {
        let mut out = Vec::new();
        let wide = |label: &str| cx.width(&Text::literal(label.to_string())) + 10;
        let show = format!("Show: {}", if self.show_all { "All" } else { "Dimension" });
        out.push((Act::Show, show.clone(), Dim::new(12, 24, wide(&show), 20)));
        let browser = self.width - 20;
        let mut x = browser - 22 - ("Clear".len() as i32 + 15);
        out.push((Act::Clear, "Clear".into(), Dim::new(x, 24, wide("Clear"), 20)));
        x -= wide("Clear") + 2 + 4;
        x -= "Create New".len() as i32 + 15;
        out.push((Act::Create, "Create New".into(), Dim::new(x, 24, wide("Create New"), 20)));
        for (row, preset) in self.shown(cx.host).iter().skip(self.scroll).take(self.rows()).enumerate() {
            let y = 48 + row as i32 * ROW;
            let mut right = 10 + browser - 14 - 2;
            let id = preset.id;
            for (act, label) in [
                (Act::Remove(id), "Remove"),
                (Act::SetHere(id), "Set Here"),
                (Act::Rename(id), "Rename"),
                (Act::Recall(id), "Recall"),
            ] {
                // `ButtonGeneric(.., -1, rightAlign)`: the label and 10 wide, ending at `right`.
                right -= wide(label);
                out.push((act, label.into(), Dim::new(right, y + 1, wide(label), 20)));
                right -= 2;
            }
        }
        out
    }

    /// The rename box's "OK", "Reset" and "Cancel".
    fn popup(&self, cx: &Cx) -> [(Dim, &'static str); 3] {
        let (x, y) = (self.width / 2 - 100, self.height / 2 + 8);
        let wide = |label: &str| cx.width(&Text::literal(label.to_string())) + 10;
        let (ok, reset, cancel) = (wide("OK"), wide("Reset"), wide("Cancel"));
        [
            (Dim::new(x, y, ok, 20), "OK"),
            (Dim::new(x + ok + 2, y, reset, 20), "Reset"),
            (Dim::new(x + ok + reset + 4, y, cancel, 20), "Cancel"),
        ]
    }

    pub fn render(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
        let [w, h] = draw.size();
        (self.width, self.height) = (w as i32, h as i32);
        let cx = Cx { host, width: self.width, height: self.height };
        let buttons = self.buttons(&cx);
        let shown = self.shown(host);
        let popup = self.rename.is_some().then(|| self.popup(&cx));
        let (tooltip, hover, lines) = (Cell::new(None), Cell::new(None), Cell::new(None));
        let mut g = Gfx {
            cx: &cx,
            draw,
            mouse_x: mouse[0] as i32,
            mouse_y: mouse[1] as i32,
            a: 0.0,
            tooltip: &tooltip,
            hover: &hover,
            lines: &lines,
            list: (0, self.height),
        };
        g.fill(0, 0, self.width, self.height, 0xb000_0000);
        g.text(&Text::literal("Free Camera Preset Editor"), 20, 10, WHITE);
        let row_width = self.width - 34;
        let mut info = None;
        for (row, preset) in shown.iter().skip(self.scroll).take(self.rows()).enumerate() {
            let y = 48 + row as i32 * ROW;
            let over = Dim::new(10, y, row_width, ROW).contains(mouse[0].into(), mouse[1].into());
            let chosen = self.selected == Some(preset.id);
            let fill = if chosen || over {
                0x70FF_FFFF
            } else if row % 2 == 1 {
                0x20FF_FFFF
            } else {
                0x50FF_FFFF
            };
            g.fill(10, y, 10 + row_width, y + ROW, fill);
            if chosen {
                g.outline(10, y, row_width, ROW, 0xFFE0_E0E0);
            }
            g.text(&Text::literal(preset.styled()), 14, y + 7, WHITE);
            // Left of the buttons, the row tells the preset.
            if over && mouse[0] < (self.width - 230) as f32 {
                let [x, py, z] = preset.pos;
                info = Some(vec![
                    Text::literal(format!("Preset ID: \u{a7}b#{:02}\u{a7}r", preset.id)),
                    Text::literal(format!("Name: \u{a7}a{}\u{a7}r", preset.name)),
                    Text::literal(format!("Dimension: \u{a7}e{}\u{a7}r", preset.dim)),
                    Text::literal(format!("Position - x: \u{a7}7{x:.3}\u{a7}r, y: \u{a7}7{py:.3}\u{a7}r, z: \u{a7}7{z:.3}\u{a7}r")),
                    Text::literal(format!("Yaw: \u{a7}7{:.3}\u{a7}r, Pitch: \u{a7}7{:.3}\u{a7}r", preset.yaw, preset.pitch)),
                ]);
            }
        }
        for (act, label, dim) in &buttons {
            let b = Button { dim: *dim, active: true, focused: false };
            b.render(&mut g, &Text::literal(label.clone()));
            if popup.is_none() && dim.contains(mouse[0].into(), mouse[1].into()) {
                let text = match act {
                    Act::Show => Some("Toggle between showing all presets; or\nonly those within your current dimension"),
                    Act::Recall(_) => Some("Recall this position for Free Camera.\n\u{a7}6NOTE: If the chunk is not loaded,\n\u{a7}6you won't be able see anything rendered."),
                    _ => None,
                };
                info = text.map(|t| t.split('\n').map(|l| Text::literal(l.to_string())).collect());
            }
        }
        if let (Some(popup), Some((_, field, _))) = (popup, self.rename.as_mut()) {
            info = None;
            let (x, y) = (self.width / 2 - 110, self.height / 2 - 40);
            g.fill(x, y, x + 220, y + 76, 0xF000_0000);
            g.outline(x, y, 220, 76, 0xFF99_9999);
            g.text(&Text::literal("Rename Free Camera Preset"), x + 10, y + 8, WHITE);
            field.dim = Dim::new(x + 10, y + 22, 200, 20);
            field.render(&mut g, None);
            for (dim, label) in popup {
                Button { dim, active: true, focused: false }.render(&mut g, &Text::literal(label));
            }
        }
        if let Some(lines) = info {
            let _ = draw.gui_tooltip(&lines, mouse);
        }
    }

    fn finish_rename(&mut self, host: &dyn ClientHost) {
        if let Some((id, field, _)) = self.rename.take() {
            presets::rename(host, id, &field.value());
        }
    }

    pub fn mouse_clicked(&mut self, host: &dyn ClientHost, e: &MouseEvent) {
        let cx = Cx { host, width: self.width, height: self.height };
        if self.rename.is_some() {
            let popup = self.popup(&cx);
            for (dim, label) in popup {
                if e.button == 0 && dim.contains(e.x, e.y) {
                    cx.play_down_sound();
                    match label {
                        "OK" => self.finish_rename(host),
                        "Reset" => {
                            if let Some((_, field, old)) = self.rename.as_mut() {
                                field.set_value(old);
                            }
                        }
                        _ => self.rename = None,
                    }
                    return;
                }
            }
            if let Some((_, field, _)) = self.rename.as_mut() {
                field.mouse_clicked(&cx, e);
            }
            return;
        }
        let hit = self.buttons(&cx).into_iter().find(|b| e.button == 0 && b.2.contains(e.x, e.y));
        let Some((act, ..)) = hit else {
            // A row is selected, or let go.
            let row = (e.y as i32 - 48).div_euclid(ROW);
            if row >= 0
                && let Some(p) = self.shown(host).get(self.scroll + row as usize)
            {
                self.selected = if self.selected == Some(p.id) { None } else { Some(p.id) };
            }
            return;
        };
        cx.play_down_sound();
        match act {
            Act::Show => (self.show_all, self.scroll) = (!self.show_all, 0),
            Act::Clear => {
                let dim = host.dimension().to_string();
                presets::clear(host, (!self.show_all).then_some(dim.as_str()));
                flags::message(if self.show_all {
                    "Deleted all presets".into()
                } else {
                    format!("Deleted all presets from dimension: '\u{a7}a{dim}\u{a7}r'")
                });
            }
            Act::Create => presets::hotkey(host, "freeCameraPresetAdd"),
            Act::Recall(id) => flags::message(presets::recall_id(host, id)),
            Act::Rename(id) => {
                if let Some(p) = presets::all(host).into_iter().find(|p| p.id == id) {
                    let mut field = EditBox::new(&p.name, 200, 20);
                    field.set_focused(&cx, true);
                    self.rename = Some((id, field, p.name));
                }
            }
            Act::SetHere(id) => presets::set_here(host, id),
            Act::Remove(id) => presets::remove(host, id),
        }
    }

    pub fn mouse_scrolled(&mut self, host: &dyn ClientHost, amount: f64) {
        let most = self.shown(host).len().saturating_sub(self.rows());
        let step = if amount > 0.0 { -1 } else { 1 };
        self.scroll = self.scroll.saturating_add_signed(step).min(most);
    }

    /// False when the key is for the game: Escape with no rename box closes the screen.
    pub fn key_pressed(&mut self, host: &dyn ClientHost, e: &KeyEvent) -> bool {
        let cx = Cx { host, width: self.width, height: self.height };
        let Some((_, field, _)) = self.rename.as_mut() else { return false };
        match e.name() {
            "escape" => self.rename = None,
            "enter" | "keypad.enter" => self.finish_rename(host),
            _ => {
                field.key_pressed(&cx, e);
            }
        }
        true
    }

    pub fn char_typed(&mut self, host: &dyn ClientHost, c: char) {
        let cx = Cx { host, width: self.width, height: self.height };
        if let Some((_, field, _)) = self.rename.as_mut() {
            field.char_typed(&cx, c);
        }
    }
}
