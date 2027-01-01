//! What the mouse and keys do.

use super::*;

impl Ui {
    pub(super) fn open(&mut self, n: usize) {
        if let Some(id) = self.layout.as_ref().and_then(|l| l.apps.get(n)).map(|a| a.id.clone()) {
            self.act("open", 0, [0; 3], &id);
        }
    }

    pub(super) fn full(&mut self, id: i32) {
        let cells = [((self.size[0] - 2.0 * EDGE) / CELL_W) as i32, ((self.size[1] - DOCK - TITLE - EDGE) / CELL_H) as i32];
        self.act("full", id, [cells[0].clamp(MIN_COLUMNS, MAX_COLUMNS), cells[1].clamp(MIN_ROWS, MAX_ROWS), 0], "");
    }

    /// A button was pressed and released on the same thing.
    pub(super) fn pressed(&mut self, hit: Hit) {
        match hit {
            Hit::App(n) => self.open(n),
            Hit::Gps => {
                if let Some(n) = self.layout.as_ref().and_then(|l| l.apps.iter().position(|a| a.id == "gps")) {
                    self.open(n);
                }
            }
            Hit::Close(id) if id == self.panel() => self.leave = true,
            Hit::Close(id) => self.act("close", id, [0; 3], ""),
            Hit::Hide(id) => self.act("hide", id, [0; 3], ""),
            Hit::Full(id) => self.full(id),
            Hit::Task(id) => {
                let front = self.layout.as_ref().is_some_and(|l| l.focus.0 == id) && self.window(id).is_some_and(|w| w.hidden.0 == 0);
                if front { self.act("hide", id, [0; 3], "") } else { self.focus(id) }
            }
            Hit::PopRow(n) => {
                let what = self.pop_rows().get(n).copied();
                if let (Some(what), Some((id, _))) = (what, self.pop.take()) {
                    match what {
                        "Line up icons" => self.line_up(),
                        "Show on monitor" => self.act("wall", 1, [0; 3], ""),
                        "Take off monitor" => self.act("wall", 0, [0; 3], ""),
                        "Eject" => self.act("eject", 0, [0; 3], &id),
                        _ => self.act("open", 0, [0; 3], &id),
                    }
                }
            }
            Hit::MenuRow(n) => {
                self.menu = false;
                let apps = self.menu_rows() - 2;
                match n.checked_sub(apps) {
                    None => self.open(n),
                    Some(0) => self.act("power", 0, [0; 3], "reboot"),
                    Some(_) => self.act("power", 0, [0; 3], "shutdown"),
                }
            }
            _ => {}
        }
    }

    pub(super) fn down(&mut self, at: [f32; 2], button: i32) {
        let hit = self.hit(at);
        if let Some((id, from, of)) = self.carrying() {
            let on = matches!(hit, Hit::Cell(over, _) if over == id);
            if let Some(to) = self.item_place(id, at).filter(|p| on && p.of.0 == of && button <= 1).map(|p| p.place.0) {
                if to != from {
                    self.act("item", of, [from, to, button], "");
                }
                // The right button leaves one there, and goes on with the rest.
                if button == 0 || to == from {
                    self.carried = None;
                }
                return;
            }
            self.carried = None;
        }
        if self.menu && !matches!(hit, Hit::MenuRow(_) | Hit::Menu | Hit::Dock) {
            self.menu = false;
        }
        if !matches!(hit, Hit::PopRow(_)) {
            self.pop = None;
        }
        match hit {
            Hit::App(n) if button == 1 => {
                self.pop = self.layout.as_ref().and_then(|l| l.apps.get(n)).map(|a| (a.id.clone(), at));
            }
            Hit::Desk if button == 1 => self.pop = Some((String::new(), at)),
            Hit::Cell(id, cell) => {
                self.focus(id);
                // An item waits: let go on its own place it's a click, and on another one it goes there.
                if button <= 1
                    && let Some(p) = self.item_place(id, at).filter(|p| self.holds(p))
                {
                    self.grab = Some(Grab::Item { id, place: p.place.0, of: p.of.0, button, cell, start: at });
                    return;
                }
                self.act("mouse_click", id, [button + 1, cell[0], cell[1]], "");
                self.grab = Some(Grab::Cells { id, last: cell });
            }
            _ if button != 0 => {}
            Hit::Menu => self.menu = !self.menu,
            Hit::Title(id) => {
                self.focus(id);
                if let Some(w) = self.window(id).filter(|w| w.full.0 == 0 && w.id.0 != self.panel()) {
                    let f = self.frame(w);
                    self.grab = Some(Grab::Move { id, hold: [at[0] - f[0], at[1] - f[1]] });
                }
            }
            Hit::Corner(id) => {
                self.focus(id);
                if let Some(w) = self.window(id) {
                    let f = self.frame(w);
                    let cells = [w.width.0, w.height.0];
                    self.grab = Some(Grab::Size { id, hold: [f[0] + f[2] - at[0], f[1] + f[3] - at[1]], cells });
                }
            }
            Hit::Frame(id) => self.focus(id),
            Hit::Desk | Hit::Dock => {}
            Hit::App(n) => {
                let r = self.app_rect(n);
                self.grab = Some(Grab::Icon { n, start: at, hold: [at[0] - r[0], at[1] - r[1]], moving: false });
            }
            hit => self.grab = Some(Grab::Press(hit)),
        }
    }

    pub(super) fn drag(&mut self, at: [f32; 2], button: i32) {
        match self.grab {
            Some(Grab::Move { id, hold }) => {
                if let Some(w) = self.window_mut(id) {
                    (w.x, w.y) = (VarInt((at[0] - hold[0]).round() as i32), VarInt((at[1] - hold[1]).round() as i32));
                }
                // What it shows is what the computer gets.
                if let Some(f) = self.window(id).map(|w| self.frame(w))
                    && let Some(w) = self.window_mut(id)
                {
                    (w.x, w.y) = (VarInt(f[0] as i32), VarInt(f[1] as i32));
                }
            }
            Some(Grab::Size { id, hold, .. }) => {
                if let Some(f) = self.window(id).map(|w| self.frame(w)) {
                    let columns = ((at[0] + hold[0] - f[0] - 2.0 * EDGE) / CELL_W).round() as i32;
                    let rows = ((at[1] + hold[1] - f[1] - TITLE - EDGE) / CELL_H).round() as i32;
                    let cells = [columns.clamp(MIN_COLUMNS, MAX_COLUMNS), rows.clamp(MIN_ROWS, MAX_ROWS)];
                    self.grab = Some(Grab::Size { id, hold, cells });
                }
            }
            Some(Grab::Icon { n, start, hold, moving: false }) if (at[0] - start[0]).hypot(at[1] - start[1]) > 3.0 => {
                self.grab = Some(Grab::Icon { n, start, hold, moving: true });
            }
            Some(Grab::Cells { id, last }) => {
                let Some(cell) = self.edge_cell(id, at) else { return };
                if cell != last {
                    self.act("mouse_drag", id, [button + 1, cell[0], cell[1]], "");
                    self.grab = Some(Grab::Cells { id, last: cell });
                }
            }
            _ => {}
        }
    }

    pub(super) fn up(&mut self, at: [f32; 2], button: i32) {
        match self.grab.take() {
            Some(Grab::Move { id, .. }) => {
                if let Some([x, y]) = self.window(id).map(|w| [w.x.0, w.y.0]) {
                    self.act("move", id, [x, y, 0], "");
                }
            }
            Some(Grab::Size { id, cells, .. }) => {
                if self.window(id).is_some_and(|w| [w.width.0, w.height.0] != cells) {
                    self.act("size", id, [cells[0], cells[1], 0], "");
                }
            }
            Some(Grab::Cells { id, .. }) => {
                if let Some(cell) = self.edge_cell(id, at) {
                    self.act("mouse_up", id, [button + 1, cell[0], cell[1]], "");
                }
            }
            Some(Grab::Item { id, place, of, button, cell, .. }) => {
                let on = matches!(self.hit(at), Hit::Cell(over, _) if over == id);
                let to = self.item_place(id, at).filter(|_| on).map(|p| (p.place.0, p.of.0));
                match to {
                    // A click: its program hears of it, and with the left button it's in the player's hand. A monitor has only that one.
                    Some((to, _)) if to == place => {
                        let button = if self.wall { 1 } else { button };
                        self.act("mouse_click", id, [button + 1, cell[0], cell[1]], "");
                        self.act("mouse_up", id, [button + 1, cell[0], cell[1]], "");
                        if button == 0 {
                            self.carried = Some((id, place, of));
                        }
                    }
                    // The right button leaves the rest where it was.
                    Some((to, same)) if same == of => self.act("item", of, [place, to, button], ""),
                    _ => {}
                }
            }
            Some(Grab::Icon { n, moving: true, .. }) => {
                if let Some(cell) = self.cell_at(at) {
                    self.place_icon(n, cell);
                }
            }
            Some(Grab::Icon { n, .. }) if self.hit(at) == Hit::App(n) => self.pressed(Hit::App(n)),
            Some(Grab::Press(hit)) if self.hit(at) == hit => self.pressed(hit),
            _ => {}
        }
    }

    pub(super) fn lock_key(&mut self, key: Key<'_>) {
        let mut add = |text: &str| {
            let room = 64 - self.typed.chars().count().min(64);
            self.typed.extend(text.chars().filter(|c| !c.is_control()).take(room));
        };
        match key {
            Key::Char(c) => add(c.encode_utf8(&mut [0; 4])),
            Key::Paste(text) => add(text),
            Key::Down { code: 259, .. } => drop(self.typed.pop()),
            Key::Down { code: 257 | 335, repeat: false, .. } if !self.typed.is_empty() => {
                let told = std::mem::take(&mut self.typed);
                self.act("unlock", 0, [0; 3], &told);
                // Whatever is answered is news.
                self.locked = 1;
            }
            _ => {}
        }
    }

    /// What was picked up, while it's still there.
    pub(super) fn carrying(&self) -> Option<(i32, i32, i32)> {
        let there = |&(id, place, of): &(i32, i32, i32)| {
            let shown = self.window(id).is_some_and(|w| w.hidden.0 == 0);
            shown && self.views.get(&id).is_some_and(|v| v.plates.iter().any(|p| p.place.0 == place && p.of.0 == of && self.holds(p)))
        };
        self.carried.filter(there)
    }

    /// The place whose item is under the pointer now.
    pub(super) fn dragged(&self) -> Option<(i32, i32)> {
        if let Some((id, place, _)) = self.carrying() {
            return Some((id, place));
        }
        let Some(Grab::Item { id, place, start, .. }) = self.grab else { return None };
        let far = (self.mouse[0] - start[0]).abs() + (self.mouse[1] - start[1]).abs();
        (far > 3.0).then_some((id, place))
    }
}
