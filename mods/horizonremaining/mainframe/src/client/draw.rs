//! Drawing the desktop: its ground, windows, dock, menu and lock.

use super::*;

impl Ui {
    pub(super) fn ghosts(&self, open: impl Fn(i32) -> bool) {
        if !self.wall {
            crate::ghosts::windows(self.computer.unwrap_or(0), open);
        }
    }

    // Drawing ------------------------------------------------------------------------------------------

    pub(super) fn draw_ground(&self, draw: &mut dyn DrawContext) {
        let [sw, sh] = self.size;
        draw.fill([0.0, 0.0, sw, sh], 0xFF1B_2226);
        // A wall carved bricks, bricks, polished tuff as high as it takes, bricks, carved bricks. The sprite
        // has a row of four blocks of each, 16 dots a block, shown at twice that.
        let mut course = |from: f32, height: f32, y: f32| {
            for x in 0..(sw / 128.0).ceil() as i32 {
                draw.sprite("mainframe:desk", [0.0, from, 64.0, height], [x as f32 * 128.0, y, 128.0, height * 2.0], None);
            }
        };
        let middle = (sh - 128.0).max(0.0);
        for n in 0..(middle / 32.0).ceil() as i32 {
            course(if n % 2 == 0 { 32.0 } else { 48.0 }, 16.0, 64.0 + n as f32 * 32.0);
        }
        course(0.0, 32.0, 0.0);
        // Half a block left over is one more course of bricks, not half a stone.
        if middle % 32.0 >= 16.0 {
            course(24.0, 8.0, sh - 80.0);
        }
        course(16.0, 16.0, sh - 64.0);
        course(0.0, 16.0, sh - 32.0);
    }

    /// Somebody else's computer, before its password.
    pub(super) fn draw_lock(&self, draw: &mut dyn DrawContext) {
        self.draw_ground(draw);
        let [x, y] = [((self.size[0] - 190.0) / 2.0).floor(), ((self.size[1] - 104.0) / 2.0).floor()];
        panel(draw, [x, y, 190.0, 104.0], SLATE);
        panel(draw, [x, y, 190.0, TITLE], COPPER);
        let mut middle = |text: &str, y: f32, colour: u32| {
            let w = draw.text_width(text);
            draw.text(text, [x + ((190.0 - w) / 2.0).floor(), y], colour, true);
        };
        middle(&format!("#{}", self.computer.unwrap_or(0)), y + 3.0, TEXT);
        middle("It belongs to somebody else.", y + 41.0, TEXT);
        middle("Type its network's password.", y + 52.0, FADED);
        match self.locked {
            2 => middle("That isn't it.", y + 89.0, COPPER_LIT[1]),
            3 => middle("Wait a moment, and try again.", y + 89.0, COPPER_LIT[1]),
            _ => {}
        }
        icon(draw, "lock", [x + 87.0, y + 20.0]);
        draw.fill([x + 20.0, y + 68.0, 150.0, 15.0], INK);
        outline(draw, [x + 20.0, y + 68.0, 150.0, 15.0], SLATE[1]);
        let dots = "*".repeat(self.typed.chars().count().min(22));
        let cursor = if beat(1000) < 0.5 { "_" } else { "" };
        draw.text(&format!("{dots}{cursor}"), [x + 25.0, y + 72.0], TEXT, false);
    }

    pub(super) fn draw(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext) {
        let Some(layout) = &self.layout else { return };
        if layout.panel.0 > 0 {
            // A turtle has no desktop: the world stays in sight around it.
            draw.fill([0.0, 0.0, self.size[0], self.size[1]], 0x7010_1518);
        } else {
            self.draw_ground(draw);
        }
        let hover = if matches!(self.grab, None | Some(Grab::Item { .. })) { self.hit(self.mouse) } else { Hit::Desk };
        for (n, app) in layout.apps.iter().enumerate() {
            let mut r = self.app_rect(n);
            match self.grab {
                Some(Grab::Icon { n: held, hold, moving: true, .. }) if held == n => {
                    if let Some(to) = self.cell_at(self.mouse) {
                        draw.fill(self.cell_rect(to), 0x40FF_BE97);
                    }
                    [r[0], r[1]] = [(self.mouse[0] - hold[0]).floor(), (self.mouse[1] - hold[1]).floor()];
                }
                Some(Grab::Icon { n: held, .. }) if held == n => draw.fill(r, 0x40FF_BE97),
                _ if hover == Hit::App(n) => draw.fill(r, 0x40FF_BE97),
                _ => {}
            }
            let above = ((r[3] - 26.0) / 2.0).floor().max(0.0);
            icon(draw, &app.icon, [r[0] + (r[2] - 16.0) / 2.0, r[1] + above]);
            let w = draw.text_width(&app.name);
            draw.text(&app.name, [r[0] + ((r[2] - w) / 2.0).floor(), r[1] + above + 17.0], TEXT, true);
        }
        for w in layout.windows.iter().filter(|w| w.hidden.0 == 0) {
            self.draw_window(host, draw, w, layout.focus.0 == w.id.0, hover);
        }
        if let Some(Grab::Size { id, cells, .. }) = self.grab
            && let Some(f) = self.window(id).map(|w| self.frame(w))
        {
            let [w, h] = [cells[0] as f32 * CELL_W + 2.0 * EDGE, cells[1] as f32 * CELL_H + TITLE + EDGE];
            outline(draw, [f[0], f[1], w, h], COPPER_LIT[1]);
            label(draw, &format!("{} x {}", cells[0], cells[1]), [self.mouse[0] + 8.0, self.mouse[1] - 14.0], self.size);
        }
        if layout.panel.0 == 0 {
            self.draw_dock(draw, layout, hover);
        }
        if self.menu {
            self.draw_menu(draw, layout, hover);
        }
        if self.pop.is_some() {
            panel(draw, self.pop_rect(), SLATE);
            for (n, text) in self.pop_rows().iter().enumerate() {
                let r = self.pop_row(n);
                if hover == Hit::PopRow(n) {
                    panel(draw, r, COPPER);
                }
                draw.text(text, [r[0] + 5.0, r[1] + 3.0], TEXT, true);
            }
        }
        self.draw_dragged(host, draw);
        if self.carrying().is_none()
            && let (None, Hit::Cell(id, _)) = (&self.grab, hover)
            && let Some(p) = self.shape_at(id, self.mouse)
        {
            let text = hint(host, p, &self.bag);
            // Not over an open menu.
            let menu = self.views.get(&id).is_some_and(|v| v.plates.iter().any(|p| p.kind.0 == 1));
            if !text.is_empty() && !menu {
                say(draw, &text, self.mouse, self.size);
            }
        }
        let shape = match (self.grab, hover) {
            (Some(Grab::Move { .. } | Grab::Size { .. }), _) | (_, Hit::Corner(_)) => CursorShape::ResizeAll,
            (Some(Grab::Press(_) | Grab::Item { .. } | Grab::Icon { .. }), _) => CursorShape::PointingHand,
            (None, Hit::Cell(..)) if self.carrying().is_some() => CursorShape::PointingHand,
            (None, Hit::App(_) | Hit::Close(_) | Hit::Hide(_) | Hit::Full(_) | Hit::Gps | Hit::Menu | Hit::Task(_) | Hit::MenuRow(_)) => CursorShape::PointingHand,
            _ => CursorShape::Arrow,
        };
        draw.request_cursor(shape);
    }

    pub(super) fn draw_dragged(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext) {
        let Some((id, place)) = self.dragged() else { return };
        let Some(p) = self.views.get(&id).and_then(|v| v.plates.iter().find(|p| p.place.0 == place)) else { return };
        let one = matches!(self.grab, Some(Grab::Item { button: 1, .. }));
        item(host, draw, p, [self.mouse[0] - 8.0, self.mouse[1] - 8.0], &self.bag, one);
    }

    pub(super) fn draw_window(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, w: &WindowInfo, focused: bool, hover: Hit) {
        let f = self.frame(w);
        let (tone, lit) = if focused { (COPPER, COPPER_LIT) } else { (OXIDE, OXIDE_LIT) };
        draw.fill([f[0] + 2.0, f[1] + 2.0, f[2], f[3]], 0x5000_0000);
        panel(draw, f, SLATE);
        panel(draw, [f[0], f[1], f[2], TITLE], tone);
        // Rivets, at both ends of the title.
        draw.fill([f[0] + 3.0, f[1] + 6.0, 2.0, 2.0], tone[2]);
        let id = w.id.0;
        let whole = id == self.panel();
        let buttons = [Hit::Close(id), Hit::Full(id), Hit::Hide(id)];
        for (n, hit) in buttons.into_iter().enumerate().take(if whole { 1 } else { 3 }) {
            let r = Self::button(f, n);
            let down = self.grab == Some(Grab::Press(hit));
            panel(draw, r, if hover == hit || down { lit } else { tone });
            glyph(draw, n, r, w.full.0 != 0);
        }
        let room = Self::button(f, 2)[0] - f[0] - 12.0;
        let title = cut(draw, if whole { &self.layout.as_ref().expect("a panel's layout").name } else { &w.title }, room);
        draw.text(&title, [f[0] + 8.0, f[1] + 3.0], if focused { TEXT } else { FADED }, focused);

        let (x0, y0) = (f[0] + EDGE, f[1] + TITLE);
        let (width, height) = (w.width.0 as f32 * CELL_W, w.height.0 as f32 * CELL_H);
        draw.fill([x0, y0, width, height], 0xFF11_1111);
        let Some(view) = self.views.get(&id) else { return };
        // Its new size and its text at that size may come apart: never draw past the frame.
        if draw.push_clip([x0, y0, width, height]).is_err() {
            return;
        }
        let mouse = matches!(hover, Hit::Cell(at, _) if at == id).then(|| [self.mouse[0] - x0, self.mouse[1] - y0]);
        let away = self.dragged().filter(|(from, _)| *from == id).map(|(_, place)| place);
        view.draw(host, draw, [x0, y0], focused, mouse, &self.lands, &self.bag, away);
        let _ = draw.pop_clip();
        if w.full.0 == 0 && !whole {
            // The corner to size it by.
            let (x, y) = (f[0] + f[2], f[1] + f[3]);
            draw.fill([x - 8.0, y - 2.0, 7.0, 1.0], lit[0]);
            draw.fill([x - 2.0, y - 8.0, 1.0, 7.0], lit[0]);
        }
    }

    pub(super) fn draw_dock(&self, draw: &mut dyn DrawContext, layout: &Layout, hover: Hit) {
        let d = self.dock();
        panel(draw, [d[0], d[1], d[2], d[3] + 1.0], SLATE);
        let slot = |draw: &mut dyn DrawContext, r: [f32; 4], sprite: &str, tone: Tone| {
            panel(draw, r, tone);
            icon(draw, sprite, [r[0] + 2.0, r[1] + 2.0]);
        };
        slot(draw, self.slot(0), "menu", if self.menu || hover == Hit::Menu { COPPER } else { SLATE_LIT });
        for (n, w) in self.tasks().into_iter().enumerate() {
            let r = self.slot(n + 1);
            let hit = Hit::Task(w.id.0);
            let tone = match (layout.focus.0 == w.id.0 && w.hidden.0 == 0, hover == hit) {
                (true, false) => COPPER,
                (true, true) => COPPER_LIT,
                (false, true) => OXIDE_LIT,
                (false, false) if w.hidden.0 != 0 => SLATE,
                (false, false) => OXIDE,
            };
            slot(draw, r, &w.icon, tone);
            if hover == hit {
                let width = draw.text_width(&w.title);
                label(draw, &w.title, [r[0] + (r[2] - width) / 2.0, d[1] - 14.0], self.size);
            }
        }
        // The computer's name, in the corner.
        let width = draw.text_width(&layout.name);
        draw.text(&layout.name, [self.size[0] - width - 6.0, self.size[1] - 13.0], FADED, true);
        if layout.gps.0 > 0 {
            // A light: on with its station, blinking while it waits for the others.
            let (r, works) = (self.gps_rect(), layout.gps.0 > 1);
            panel(draw, r, match (works, hover == Hit::Gps) { (true, false) => OXIDE, (true, true) => OXIDE_LIT, (false, false) => SLATE, _ => SLATE_LIT });
            draw.fill([r[0] + 4.0, r[1] + 5.0, 4.0, 4.0], INK);
            if works || beat(1000) < 0.5 {
                draw.fill([r[0] + 5.0, r[1] + 6.0, 2.0, 2.0], if works { 0xFFA8_F0B0 } else { 0xFFF2_C85C });
            }
            draw.text("GPS", [r[0] + 11.0, r[1] + 3.0], TEXT, true);
            if hover == Hit::Gps {
                let text = if works { "Part of a GPS station" } else { "GPS: waiting for the other bases" };
                let width = draw.text_width(text);
                label(draw, text, [r[0] + r[2] - width, r[1] - 16.0], self.size);
            }
        }
    }

    pub(super) fn draw_menu(&self, draw: &mut dyn DrawContext, layout: &Layout, hover: Hit) {
        panel(draw, self.menu_rect(), SLATE);
        let programs = self.programs();
        let apps = layout.apps.iter().take(programs).map(|a| (a.icon.as_str(), a.name.as_str()));
        for (n, (sprite, name)) in apps.chain([("reboot", "Restart"), ("power", "Shut down")]).enumerate() {
            let r = self.menu_row(n);
            if hover == Hit::MenuRow(n) {
                panel(draw, r, COPPER);
            }
            if n == programs {
                draw.fill([r[0], r[1] - 1.0, r[2], 1.0], SLATE[1]);
            }
            icon(draw, sprite, [r[0] + 2.0, r[1] + 1.0]);
            draw.text(name, [r[0] + 22.0, r[1] + 5.0], TEXT, true);
        }
    }
}
