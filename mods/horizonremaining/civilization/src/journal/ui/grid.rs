//! The grid scrolls independently of the search field and the selected record.
//! Positions are in rows, including fractional rows while dragging or using a trackpad.
use super::*;

const GAP: f32 = 2.;
const BAR_WIDTH: f32 = 6.;

#[derive(Default)]
pub(super) struct Grid {
    pub(super) bounds: Rect,
    columns: usize,
    rows: usize,
    offset: f32,
    limit: f32,
    grab: Option<f32>,
    pub(super) reveal: bool,
}

impl Grid {
    fn layout(&mut self, [x, y, w, height]: Rect, items: &[usize], selected: Option<usize>) {
        // Leave enough room for both recipe tabs, the pager and the crafting grid.
        let left = (w * 0.41).floor().min(w - 188.);
        let bounds = [x, y + 23., left, height - 23.];
        let resized = self.bounds != bounds;
        let focus = if self.reveal || resized {
            items.iter().position(|&i| Some(i) == selected)
        } else {
            None
        };
        if resized {
            if self.columns > 0
                && let Some(n) = focus
            {
                let row = (n / self.columns) as f32;
                self.reveal |= row + 1. > self.offset && row < self.offset + self.rows as f32;
            }
            self.cancel();
            self.bounds = bounds;
            let old_columns = self.columns;
            self.columns = (((left - 8.) / 46.) as usize).max(1);
            self.rows = (((self.viewport()[3] + GAP) / 35.) as usize).max(1);
            // Keep the first visible item in view when columns reflow.
            if old_columns != self.columns {
                self.offset = (self.offset * old_columns as f32 / self.columns as f32).floor();
            }
        }
        let total = items.len().div_ceil(self.columns);
        self.limit = total.saturating_sub(self.rows) as f32;
        self.offset = self.offset.min(self.limit);
        // Follow lookups and navigation once. Ordinary redraws must never
        // snap a manually scrolled list back to the selected item.
        if self.reveal
            && let Some(n) = focus
        {
            let row = (n / self.columns) as f32;
            self.offset = self.offset.clamp(row + 1. - self.rows as f32, row);
        }
        self.reveal = false;
    }

    fn viewport(&self) -> Rect {
        let [x, y, w, height] = self.bounds;
        let gutter = if self.limit > 0. { BAR_WIDTH + 3. } else { 0. };
        [x + 5., y + 27., w - 10. - gutter, height - 32.]
    }

    fn tile(&self, n: usize) -> Rect {
        let [x, y, w, height] = self.viewport();
        let dx = (w + GAP) / self.columns as f32;
        let dy = (height + GAP) / self.rows as f32;
        let col = (n % self.columns) as f32;
        let row = (n / self.columns) as f32 - self.offset;
        let u = (dx * col).round();
        let v = (dy * row).round();
        [
            x + u,
            y + v,
            (dx * (col + 1.)).round() - u - GAP,
            (dy * (row + 1.)).round() - v - GAP,
        ]
    }

    pub(super) fn scroll(&mut self, rows: f32) {
        if rows.is_finite() && self.grab.is_none() {
            self.offset = (self.offset + rows).clamp(0., self.limit);
        }
    }

    pub(super) fn key(&mut self, key: &str) -> bool {
        match key {
            "up" => self.scroll(-1.),
            "down" => self.scroll(1.),
            "home" => self.scroll(-self.limit),
            "end" => self.scroll(self.limit),
            _ => return false,
        }
        true
    }

    fn scrollbar(&self) -> Option<(Rect, Rect)> {
        if self.limit <= 0. {
            return None;
        }
        let [x, y, w, height] = self.viewport();
        let track = [x + w + 3., y, BAR_WIDTH, height];
        let visible = self.rows as f32;
        let size = (height * visible / (visible + self.limit)).max(16.);
        let top = y + (height - size) * self.offset / self.limit;
        Some((track, [track[0], top, BAR_WIDTH, size]))
    }

    pub(super) fn press(&mut self, mouse: [f32; 2]) -> bool {
        let Some((track, thumb)) = self.scrollbar() else {
            return false;
        };
        if !inside(track, mouse) {
            return false;
        }
        self.grab = Some(if inside(thumb, mouse) {
            mouse[1] - thumb[1]
        } else {
            // Clicking the track jumps to that position and starts a drag.
            thumb[3] / 2.
        });
        self.drag(mouse);
        true
    }

    pub(super) fn drag(&mut self, mouse: [f32; 2]) {
        if let Some(grab) = self.grab
            && let Some((track, thumb)) = self.scrollbar()
        {
            let fraction = (mouse[1] - grab - track[1]) / (track[3] - thumb[3]);
            self.offset = fraction.clamp(0., 1.) * self.limit;
        }
    }

    pub(super) fn cancel(&mut self) {
        self.grab = None;
    }

    fn draw_scrollbar(&self, p: &mut Page) {
        let Some((track, thumb)) = self.scrollbar() else {
            return;
        };
        let active = self.grab.is_some() || inside(track, p.mouse);
        if active {
            p.d.request_cursor(mod_api::CursorShape::ResizeNs);
        }
        p.d.fill(track, 0xffddbe86);
        p.d.fill(thumb, if active { RUST } else { GREEN });
        for dy in [-1., 1.] {
            p.d.fill(
                [
                    thumb[0] + 1.,
                    (thumb[1] + thumb[3] / 2.).floor() + dy,
                    BAR_WIDTH - 2.,
                    1.,
                ],
                LIGHT,
            );
        }
    }
}

impl Journal {
    pub(super) fn draw_grid(
        &mut self,
        h: &dyn ClientHost,
        p: &mut Page,
        window: Rect,
    ) -> Option<String> {
        let items = self.visible();
        self.grid.layout(window, &items, self.selected);
        let grid = &self.grid;
        let [x, y, w, height] = grid.bounds;
        p.d.fill(grid.bounds, 0xfff2dcae);
        p.d.fill([x + w, y, 2., height], 0xffbd9561);
        self.search
            .draw(h, p, [x + 5., y + 5., w - 10., 17.], self.typing);
        if items.is_empty() && self.search.value().is_empty() {
            p.middle([x + 4., y + 43., w - 8., 16.], &tr(h, "empty"), MUTED);
        }
        grid.draw_scrollbar(p);
        let viewport = grid.viewport();
        p.d.push_clip(viewport).ok()?;
        let first = grid.offset.floor() as usize * grid.columns;
        let end = (grid.offset.ceil() as usize + grid.rows) * grid.columns;
        let mut tip = None;
        for (n, &i) in items.iter().enumerate().take(end).skip(first) {
            let tile = grid.tile(n);
            let [u, v, tw, th] = tile;
            // The scissor only affects the drawing. Match the click area to
            // the part still visible below the search field and above the rim.
            let top = v.max(viewport[1]);
            let bottom = (v + th).min(viewport[1] + viewport[3]);
            if bottom <= top {
                continue;
            }
            let hit = [u, top, tw, bottom - top];
            let hot = grid.grab.is_none() && inside(hit, p.mouse);
            let selected = Some(i) == self.selected;
            let ink = if selected || hot { LIGHT } else { INK };
            p.d.fill(
                tile,
                if hot {
                    RUST
                } else if selected {
                    GREEN
                } else {
                    PAPER
                },
            );
            let rank = self.rank(i);
            if rank == "master" {
                p.d.fill([u + 2., v + 2., 5., 5.], 0xffdb9c32);
                p.d.fill([u + 3., v + 3., 3., 3.], 0xffffde83);
            }
            if self.nav.tab == Tab::Mine && self.recent.contains(&i) {
                p.text(u + tw - 7., v + 2., "*", if hot { LIGHT } else { RUST });
            }
            let name = &self.names[i];
            let label_height = tile_name(p, tile, name, ink);
            if let Some(key) = self.icons[i] {
                let icon = (th - label_height - 3.).min(23.);
                p.d.item(key, [u + ((tw - icon) / 2.).floor(), v + 1.], icon);
            }
            p.hits.push((hit, Action::Select(i)));
            if hot && !selected {
                tip = Some(format!("{} · {}", name, tr(h, rank)));
            }
        }
        let _ = p.d.pop_clip();
        tip
    }
}

// Keep short names at the normal text size. For long names, allow a second
// line before truncating so that similar tools can still be told apart.
fn tile_name(p: &mut Page, [x, y, w, h]: Rect, name: &str, ink: u32) -> f32 {
    let available = w - 4.;
    let line = |p: &mut Page, text: &str, offset: f32, scale: f32| {
        let label = p.fit(text, available / scale);
        let left = x + ((w - p.d.text_width(&label) * scale) / 2.).floor();
        p.d.text_scaled(&label, [left, y + h - offset], ink, false, scale);
    };
    let scale = (available / p.d.text_width(name).max(1.)).min(1.);
    if scale >= 0.82 || (scale >= 0.75 && name.is_ascii() && !name.contains(' ')) {
        line(p, name, 10., scale);
        return 10.;
    }
    // With a scrollbar, splitting a long word can leave just its last letter
    // on the next line. Prefer the space nearest the middle of the name.
    if name.is_ascii()
        && let Some((at, _)) = name
            .match_indices(' ')
            .min_by_key(|(i, _)| i.abs_diff(name.len() / 2))
    {
        let (first, rest) = name.split_at(at);
        let last = rest.trim_start();
        let width = p.d.text_width(first).max(p.d.text_width(last));
        let scale = (available / width).clamp(0.75, 0.82);
        line(p, first, 16., scale);
        line(p, last, 8., scale);
    } else {
        let lines = p.wrap(name, available);
        line(p, &lines[0], 16., 0.82);
        line(p, &lines[1..].concat(), 8., 0.82);
    }
    16.
}
