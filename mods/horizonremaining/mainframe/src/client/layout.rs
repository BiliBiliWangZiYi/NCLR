//! Where everything is on the desktop, and what is under the pointer.

use super::*;

impl Ui {
    pub(super) fn window(&self, id: i32) -> Option<&WindowInfo> {
        self.layout.as_ref()?.windows.iter().find(|w| w.id.0 == id)
    }

    pub(super) fn window_mut(&mut self, id: i32) -> Option<&mut WindowInfo> {
        self.layout.as_mut()?.windows.iter_mut().find(|w| w.id.0 == id)
    }

    /// A window's frame, kept where its title can be reached on this screen.
    pub(super) fn frame(&self, w: &WindowInfo) -> [f32; 4] {
        let (width, height) = (w.width.0 as f32 * CELL_W + 2.0 * EDGE, w.height.0 as f32 * CELL_H + TITLE + EDGE);
        if w.id.0 == self.panel() {
            return [((self.size[0] - width) / 2.0).max(0.0).floor(), ((self.size[1] - height) / 2.0).max(0.0).floor(), width, height];
        }
        let x = (w.x.0 as f32).min(self.size[0] - 48.0).max(48.0 - width);
        let y = (w.y.0 as f32).min(self.size[1] - DOCK - TITLE).max(0.0);
        [x, y, width, height]
    }

    /// The window that is a turtle's whole screen, or 0 on a computer.
    pub(super) fn panel(&self) -> i32 {
        self.layout.as_ref().map_or(0, |l| l.panel.0)
    }

    /// A turtle's panel takes the size this screen has room for.
    pub(super) fn fit_panel(&mut self) {
        let Some(w) = self.window(self.panel()).filter(|_| self.size[0] > 0.0) else { return };
        let room = [((self.size[0] - 2.0 * EDGE) / CELL_W) as i32, ((self.size[1] - TITLE - EDGE) / CELL_H) as i32];
        let cells = [room[0].clamp(MIN_COLUMNS, 64), room[1].clamp(MIN_ROWS, 24)];
        let (id, now) = (w.id.0, [w.width.0, w.height.0]);
        if now != cells && self.fitted != cells {
            self.act("size", id, [cells[0], cells[1], 0], "");
        }
        self.fitted = cells;
    }

    /// The close, full and hide buttons, from the right.
    pub(super) fn button(frame: [f32; 4], n: usize) -> [f32; 4] {
        [frame[0] + frame[2] - (n as f32 + 1.0) * (BUTTON + 2.0) - 1.0, frame[1] + 3.0, BUTTON, BUTTON]
    }

    pub(super) fn dock(&self) -> [f32; 4] {
        let n = self.layout.as_ref().map_or(0, |l| l.windows.len());
        let width = (n as f32 + 1.0) * (SLOT + 1.0) + 3.0 + if n > 0 { 5.0 } else { 0.0 };
        [((self.size[0] - width) / 2.0).floor(), self.size[1] - DOCK, width, DOCK]
    }

    /// Slot 0 is the menu; the windows follow, oldest first.
    /// The GPS sign, left of the computer's name (about 6 pixels a character).
    pub(super) fn gps_rect(&self) -> [f32; 4] {
        let name = self.layout.as_ref().map_or(0, |l| l.name.chars().count()) as f32 * 6.0;
        [self.size[0] - name - 46.0, self.size[1] - 17.0, 33.0, 14.0]
    }
    pub(super) fn slot(&self, n: usize) -> [f32; 4] {
        let d = self.dock();
        [d[0] + 2.0 + n as f32 * (SLOT + 1.0) + if n > 0 { 5.0 } else { 0.0 }, d[1] + 2.0, SLOT, SLOT]
    }

    pub(super) fn tasks(&self) -> Vec<&WindowInfo> {
        let mut all: Vec<_> = self.layout.iter().flat_map(|l| &l.windows).collect();
        all.sort_by_key(|w| w.id.0);
        all
    }

    /// The desktop's grid: columns, rows and a place's height. Always seven rows, unless the screen is too low for them.
    pub(super) fn grid(&self) -> (usize, usize, f32) {
        let room = (self.size[1] - DOCK - 6.0).max(0.0);
        let rows = ((room / ICON_LEAST) as usize).clamp(1, ROWS);
        let columns = (((self.size[0] - 1.0) / (APP + 2.0)) as usize).max(1);
        (columns, rows, (room / rows as f32).floor().max(ICON_LEAST))
    }

    pub(super) fn cell_rect(&self, cell: usize) -> [f32; 4] {
        let (_, rows, each) = self.grid();
        [1.0 + (cell / rows) as f32 * (APP + 2.0), 4.0 + (cell % rows) as f32 * each, APP, each - 1.0]
    }

    /// An icon's place on the screen.
    pub(super) fn app_rect(&self, n: usize) -> [f32; 4] {
        let id = self.layout.as_ref().and_then(|l| l.apps.get(n)).map(|a| a.id.as_str());
        self.cell_rect(id.and_then(|id| self.cells.get(id)).copied().unwrap_or(n))
    }

    /// The place on the grid at a point.
    pub(super) fn cell_at(&self, at: [f32; 2]) -> Option<usize> {
        let (columns, rows, _) = self.grid();
        (0..columns * rows).find(|c| inside(at, self.cell_rect(*c)))
    }

    /// Give each icon its place: where a player put it, else where it is already, else the first that's free. So none
    /// moves when another comes or goes.
    pub(super) fn settle(&mut self) {
        if self.size[0] <= 0.0 {
            return;
        }
        let (columns, rows, _) = self.grid();
        let Some(layout) = &self.layout else { return };
        let before = std::mem::take(&mut self.cells);
        let mut taken = vec![false; (columns * rows).max(layout.apps.len())];
        let mut put = |id: &str, cell: Option<usize>, cells: &mut HashMap<String, usize>| {
            if let Some(cell) = cell.filter(|c| !cells.contains_key(id) && taken.get(*c) == Some(&false)) {
                taken[cell] = true;
                cells.insert(id.to_string(), cell);
            }
        };
        for app in &layout.apps {
            put(&app.id, usize::try_from(app.cell.0 - 1).ok(), &mut self.cells);
        }
        for app in &layout.apps {
            put(&app.id, before.get(&app.id).copied(), &mut self.cells);
        }
        for app in &layout.apps {
            for cell in 0..columns * rows + layout.apps.len() {
                put(&app.id, Some(cell), &mut self.cells);
                if self.cells.contains_key(&app.id) {
                    break;
                }
            }
        }
    }

    /// Leave an icon on another place, whose own icon takes the one it leaves. The computer keeps where all of them are, or
    /// the others would fill the place left the next time.
    pub(super) fn place_icon(&mut self, n: usize, to: usize) {
        let Some(layout) = &mut self.layout else { return };
        let Some((id, from)) = layout.apps.get(n).and_then(|a| Some((a.id.clone(), *self.cells.get(&a.id)?))) else { return };
        if from == to {
            return;
        }
        for cell in self.cells.values_mut().filter(|c| **c == to) {
            *cell = from;
        }
        self.cells.insert(id, to);
        let mut all = Vec::new();
        for app in &mut layout.apps {
            if let Some(cell) = self.cells.get(&app.id) {
                app.cell = VarInt(*cell as i32 + 1);
                all.push(format!("{}={}", app.id, cell + 1));
            }
        }
        self.act("icons", 0, [0; 3], &all.join(","));
    }

    /// Every icon back in order.
    pub(super) fn line_up(&mut self) {
        self.cells.clear();
        for app in self.layout.iter_mut().flat_map(|l| &mut l.apps) {
            app.cell = VarInt(0);
        }
        self.settle();
        self.act("icons", 0, [0; 3], "");
    }

    /// How many of the desktop's icons are programs. The disks come after them.
    pub(super) fn programs(&self) -> usize {
        self.layout.as_ref().map_or(0, |l| l.apps.iter().take_while(|a| a.icon != "disk").count())
    }

    /// The menu's rows: the programs, then restart and shut down.
    pub(super) fn menu_rows(&self) -> usize {
        self.programs() + 2
    }

    /// What an icon's own menu offers.
    pub(super) fn pop_rows(&self) -> &'static [&'static str] {
        let disk = |id: &str| self.layout.iter().flat_map(|l| &l.apps).any(|a| a.id == id && a.icon == "disk");
        match &self.pop {
            None => &[],
            Some((id, _)) if id.is_empty() => match self.layout.as_ref().map_or(0, |l| l.wall.0) {
                0 => &["Line up icons"],
                1 => &["Line up icons", "Show on monitor"],
                _ => &["Line up icons", "Take off monitor"],
            },
            Some((id, _)) if disk(id) => &["Open", "Eject"],
            Some(_) => &["Open"],
        }
    }

    pub(super) fn pop_rect(&self) -> [f32; 4] {
        let at = self.pop.as_ref().map_or([0.0; 2], |p| p.1);
        let wide = self.pop.as_ref().is_some_and(|p| p.0.is_empty());
        let [w, h] = [if wide { 100.0 } else { 58.0 }, self.pop_rows().len() as f32 * POP_ROW + 6.0];
        [at[0].min(self.size[0] - w).floor(), at[1].min(self.size[1] - h).floor(), w, h]
    }

    pub(super) fn pop_row(&self, n: usize) -> [f32; 4] {
        let m = self.pop_rect();
        [m[0] + 3.0, m[1] + 3.0 + n as f32 * POP_ROW, m[2] - 6.0, POP_ROW]
    }

    pub(super) fn menu_rect(&self) -> [f32; 4] {
        let height = self.menu_rows() as f32 * MENU_ROW + 6.0;
        [self.slot(0)[0] - 2.0, self.size[1] - DOCK - height - 2.0, MENU_W, height]
    }

    pub(super) fn menu_row(&self, n: usize) -> [f32; 4] {
        let m = self.menu_rect();
        [m[0] + 3.0, m[1] + 3.0 + n as f32 * MENU_ROW, m[2] - 6.0, MENU_ROW]
    }

    pub(super) fn hit(&self, at: [f32; 2]) -> Hit {
        if self.pop.is_some() && inside(at, self.pop_rect()) {
            return (0..self.pop_rows().len()).find(|n| inside(at, self.pop_row(*n))).map_or(Hit::Dock, Hit::PopRow);
        }
        if self.menu {
            if let Some(n) = (0..self.menu_rows()).find(|n| inside(at, self.menu_row(*n))) {
                return Hit::MenuRow(n);
            }
            if inside(at, self.menu_rect()) {
                return Hit::Dock;
            }
        }
        if self.layout.as_ref().is_some_and(|l| l.gps.0 > 0) && inside(at, self.gps_rect()) {
            return Hit::Gps;
        }
        if self.panel() == 0 && inside(at, self.dock()) {
            if inside(at, self.slot(0)) {
                return Hit::Menu;
            }
            let task = self.tasks().iter().enumerate().find(|(n, _)| inside(at, self.slot(n + 1))).map(|(_, w)| w.id.0);
            return task.map_or(Hit::Dock, Hit::Task);
        }
        for w in self.layout.iter().flat_map(|l| l.windows.iter().rev()).filter(|w| w.hidden.0 == 0) {
            let f = self.frame(w);
            if !inside(at, f) {
                continue;
            }
            let id = w.id.0;
            let buttons = if id == self.panel() { 1 } else { 3 };
            for (n, hit) in [Hit::Close(id), Hit::Full(id), Hit::Hide(id)].into_iter().enumerate().take(buttons) {
                if inside(at, Self::button(f, n)) {
                    return hit;
                }
            }
            if at[1] < f[1] + TITLE {
                return Hit::Title(id);
            }
            if let Some(cell) = self.cell(w, at).filter(|c| c[0] >= 1 && c[0] <= w.width.0 && c[1] <= w.height.0) {
                return Hit::Cell(id, cell);
            }
            // The frame's bottom right, a little along both edges.
            let near = at[0] >= f[0] + f[2] - 10.0 && at[1] >= f[1] + f[3] - 10.0;
            return if near && w.full.0 == 0 && id != self.panel() { Hit::Corner(id) } else { Hit::Frame(id) };
        }
        let apps = self.layout.as_ref().map_or(0, |l| l.apps.len());
        (0..apps).find(|n| inside(at, self.app_rect(*n))).map_or(Hit::Desk, Hit::App)
    }

    /// The cell of a window at a point, from 1; it may lie outside the window.
    pub(super) fn cell(&self, w: &WindowInfo, at: [f32; 2]) -> Option<[i32; 2]> {
        let f = self.frame(w);
        Some([((at[0] - f[0] - EDGE) / CELL_W).floor() as i32 + 1, ((at[1] - f[1] - TITLE) / CELL_H).floor() as i32 + 1])
    }

    /// The shape on top at a point of a window, if items are dragged from it or to it.
    pub(super) fn item_place(&self, id: i32, at: [f32; 2]) -> Option<&Plate> {
        self.shapes_at(id, at).find(|s| s.kind.0 != MARK).filter(|s| s.place.0 != 0)
    }
    pub(super) fn shape_at(&self, id: i32, at: [f32; 2]) -> Option<&Plate> {
        self.shapes_at(id, at).next()
    }
    /// From the top one down.
    pub(super) fn shapes_at(&self, id: i32, at: [f32; 2]) -> impl Iterator<Item = &Plate> {
        let p = self.window(id).map(|w| self.frame(w)).map(|f| [at[0] - f[0] - EDGE, at[1] - f[1] - TITLE]);
        let on = move |s: &&Plate| p.is_some_and(|p| inside(p, [s.x, s.y, s.width, s.height].map(|v| v.0 as f32)));
        self.views.get(&id).into_iter().flat_map(|v| v.plates.iter().rev()).filter(on)
    }

    /// Whether there's an item in a place.
    pub(super) fn holds(&self, p: &Plate) -> bool {
        if p.kind.0 == BAG { self.bag.get(p.value.0 as usize).is_some_and(Option::is_some) } else { !p.name.is_empty() }
    }

    /// The window's cell nearest to a point.
    pub(super) fn edge_cell(&self, id: i32, at: [f32; 2]) -> Option<[i32; 2]> {
        let w = self.window(id)?;
        let [x, y] = self.cell(w, at)?;
        Some([x.clamp(1, w.width.0), y.clamp(1, w.height.0)])
    }
}
