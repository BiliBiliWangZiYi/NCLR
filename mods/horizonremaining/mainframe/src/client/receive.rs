//! What the server sends.

use super::*;

impl Ui {
    pub fn receive(&mut self, update: Update) {
        let computer = update.computer.0 as u32;
        if self.computer != Some(computer) {
            *self = Ui { computer: Some(computer), size: self.size, mouse: self.mouse, wall: self.wall, ..Ui::default() };
        }
        if update.locked.0 != self.locked {
            (self.locked, self.typed) = (update.locked.0, String::new());
        }
        if self.locked > 0 {
            self.ghosts(|_| false);
            (self.layout, self.grab, self.menu) = (None, None, false);
            self.views.clear();
            return;
        }
        // A computer's program may only fill the player's clipboard right after they did something there.
        if let Some(text) = update.copied
            && self.asked.is_some_and(|at| at.elapsed() < COPY_TIME)
        {
            // Ctrl+C may have copied it already.
            self.copied = (self.put.take().as_ref() != Some(&text)).then_some(text);
            (self.copied_at, self.asked) = (self.asked, None);
        }
        if update.leave.0 != 0 && self.asked.is_some_and(|at| at.elapsed() < COPY_TIME) {
            self.leave = true;
        }
        if update.gone.0 != 0 {
            self.ghosts(|_| false);
            (self.layout, self.grab, self.menu) = (None, None, false);
            self.views.clear();
            return;
        }
        let mut fitted = Vec::new();
        if let Some(mut layout) = update.layout {
            if layout.turtles.0 == 0 {
                layout.apps.retain(|a| a.id != "turtles");
            }
            self.pop.take_if(|(id, _)| !id.is_empty() && !layout.apps.iter().any(|a| a.id == *id));
            // The window being moved stays under the pointer.
            if let Some(Grab::Move { id, .. }) = self.grab
                && let Some(here) = self.window(id).map(|w| (w.x, w.y))
                && let Some(w) = layout.windows.iter_mut().find(|w| w.id.0 == id)
            {
                (w.x, w.y) = here;
            }
            // One that opens now is kept within this screen, whatever the size it asks for; on a monitor, if this player touched it.
            let mine = !self.wall || self.asked.is_some_and(|at| at.elapsed() < COPY_TIME);
            if let Some(before) = self.layout.as_ref().filter(|_| mine) {
                let panel = layout.panel;
                let new = layout.windows.iter_mut().filter(|w| w.id != panel && !before.windows.iter().any(|b| b.id == w.id) && w.full.0 == 0);
                let room = [((self.size[0] - 2.0 * EDGE) / CELL_W) as i32, ((self.size[1] - DOCK - TITLE - EDGE) / CELL_H) as i32];
                for w in new.filter(|_| self.size[0] > 0.0) {
                    let cells = [w.width.0.min(room[0]).max(MIN_COLUMNS), w.height.0.min(room[1]).max(MIN_ROWS)];
                    let most = [self.size[0] - cells[0] as f32 * CELL_W - 2.0 * EDGE, self.size[1] - DOCK - cells[1] as f32 * CELL_H - TITLE - EDGE];
                    let at = [w.x.0.min(most[0] as i32).max(0), w.y.0.min(most[1] as i32).max(0)];
                    for (kind, old, new) in [("size", [w.width.0, w.height.0], cells), ("move", [w.x.0, w.y.0], at)] {
                        if old != new {
                            fitted.push((kind, w.id.0, [new[0], new[1], 0]));
                        }
                    }
                    [w.width.0, w.height.0, w.x.0, w.y.0] = [cells[0], cells[1], at[0], at[1]];
                }
            }
            self.ghosts(|id| layout.windows.iter().any(|w| w.id.0 == id));
            self.views.retain(|id, _| layout.windows.iter().any(|w| w.id.0 == *id));
            // An icon being dragged is known by its number.
            let same = self.layout.as_ref().is_some_and(|l| l.apps.iter().map(|a| &a.id).eq(layout.apps.iter().map(|a| &a.id)));
            self.grab.take_if(|g| !same && matches!(g, Grab::Icon { .. }));
            self.layout = Some(layout);
            self.settle();
        }
        for (kind, id, to) in fitted {
            self.act(kind, id, to, "");
        }
        for content in update.contents {
            self.content(content);
        }
    }

    pub(super) fn content(&mut self, c: Content) {
        let view = self.views.entry(c.window.0).or_default();
        let size = [c.width.0.clamp(0, MAX_COLUMNS), c.height.0.clamp(0, MAX_ROWS)];
        if view.size != size {
            view.size = size;
            view.rows = vec![Row::default(); size[1] as usize];
        }
        for row in c.rows {
            if let Some(slot) = usize::try_from(row.y.0).ok().and_then(|y| view.rows.get_mut(y)) {
                *slot = row;
            }
        }
        view.cursor = [c.cursor_x.0, c.cursor_y.0, c.blink.0, c.cursor_colour.0];
        if !c.palette.is_empty() {
            view.palette = c.palette.iter().map(|c| 0xFF00_0000 | c.0 as u32).collect();
        }
        if let Some(plates) = c.plates {
            view.plates = plates.all;
        }
        if let Some(place) = c.place {
            view.place = place;
        }
        if let Some(picture) = c.picture {
            view.picture = picture;
        }
        if let Some(chosen) = c.chosen {
            view.chosen = chosen;
        }
        if let Some(map) = c.map {
            let n = |i: usize| map.ghosts.get(i).map_or(0, |v| v.0);
            let station = (map.ghosts.len() == 5).then(|| crate::ghosts::Station { computer: self.computer.unwrap_or(0), window: c.window.0, at: [n(0), n(1), n(2)], front: [n(3), n(4)] });
            if !self.wall {
                crate::ghosts::ask(self.computer.unwrap_or(0), c.window.0, station, &map.dimension);
            }
            view.map.set(map);
        }
    }
}
