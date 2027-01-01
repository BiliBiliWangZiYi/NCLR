//! Map interactions use the same projection as the renderer. The camera lives
//! outside navigation history so visiting a method never resets the view.
use super::{
    layout::{BRANCHES, CARD, Point, SIZE, center},
    *,
};
use draw::{GOLD, OCHRE, RULE, state};

const GREY: u32 = 0xff747873;

struct Press {
    origin: Point,
    pan: Point,
    node: Option<Skill>,
    moved: bool,
    scrollbar: Option<usize>,
}

pub(in crate::journal::ui) struct Map {
    canvas: Rect,
    fit: f32,
    zoom: f32,
    pan: Point,
    press: Option<Press>,
    // Keyboard focus lasts until the pointer moves.
    keyboard: Option<Point>,
    pub(in crate::journal::ui) all_links: bool,
}

impl Default for Map {
    fn default() -> Self {
        Self {
            canvas: [0.; 4],
            fit: 1.,
            zoom: 1.,
            pan: [0.; 2],
            press: None,
            keyboard: None,
            all_links: false,
        }
    }
}

impl Map {
    fn frame(&mut self, canvas: Rect) {
        if self.canvas == canvas {
            return;
        }
        self.cancel();
        self.canvas = canvas;
        let [_, _, w, h] = canvas;
        self.fit = ((w - 16.) / SIZE[0])
            .min((h - 14.) / SIZE[1])
            .clamp(0.1, 2.);
        self.constrain();
    }

    fn fitted(&self) -> bool {
        (self.zoom - 1.).abs() < 0.001 && self.pan.iter().all(|p| p.abs() < 0.5)
    }

    pub(in crate::journal::ui) fn expand(&mut self, focus: Option<Skill>) {
        self.reset();
        self.zoom = 2.;
        if let Some(s) = focus {
            let at = center(s);
            self.pan = std::array::from_fn(|i| {
                let edge = (SIZE[i] * self.scale() - self.canvas[i + 2]).max(0.) / 2. + 12.;
                (-at[i] * self.scale()).clamp(-edge, edge)
            });
        }
    }

    pub(in crate::journal::ui) fn reset(&mut self) {
        self.cancel();
        self.zoom = 1.;
        self.pan = [0.; 2];
        self.keyboard = None;
    }

    pub(in crate::journal::ui) fn cancel(&mut self) {
        self.press = None;
    }

    pub(in crate::journal::ui) fn center(&self) -> Point {
        let [x, y, w, h] = self.canvas;
        [x + w / 2., y + h / 2.]
    }

    fn scale(&self) -> f32 {
        self.fit * self.zoom
    }

    pub(super) fn project(&self, [u, v]: Point) -> Point {
        let [x, y] = self.center();
        [
            x + self.pan[0] + u * self.scale(),
            y + self.pan[1] + v * self.scale(),
        ]
    }

    pub(super) fn card(&self, skill: Skill) -> Rect {
        let [x, y] = self.project(center(skill));
        let [w, h] = CARD.map(|v| (v * self.scale()).round());
        [(x - w / 2.).round(), (y - h / 2.).round(), w, h]
    }

    fn at(&self, mouse: Point) -> Option<Skill> {
        if !inside(self.canvas, mouse) || self.bar_at(mouse).is_some() {
            return None;
        }
        Skill::ALL
            .into_iter()
            .find(|&s| inside(self.card(s), mouse))
    }

    fn limit(&self, axis: usize) -> f32 {
        // Leave a margin for panning around the outermost cards.
        let viewport = self.canvas[axis + 2];
        let span = SIZE[axis] * self.scale();
        (span - viewport).max(0.) / 2. + viewport * 0.35
    }

    fn constrain(&mut self) {
        for axis in 0..2 {
            let limit = self.limit(axis);
            self.pan[axis] = self.pan[axis].clamp(-limit, limit);
        }
    }

    // Track, thumb and the distance the map travels per pixel of thumb drag.
    fn scrollbar(&self, axis: usize) -> Option<(Rect, Rect, f32)> {
        let viewport = self.canvas[axis + 2];
        if SIZE[axis] * self.scale() <= viewport {
            return None;
        }
        let other = 1 - axis;
        let mut track = self.canvas;
        track[axis + 2] -= 5.;
        track[other] += track[other + 2] - 4.;
        track[other + 2] = 4.;
        let limit = self.limit(axis);
        let ratio = (viewport + 2. * limit) / track[axis + 2];
        let mut thumb = track;
        thumb[axis] += (limit - self.pan[axis]) / ratio;
        thumb[axis + 2] = viewport / ratio;
        Some((track, thumb, ratio))
    }

    fn bar_at(&self, mouse: Point) -> Option<usize> {
        (0..2).find(|&i| self.scrollbar(i).is_some_and(|(r, _, _)| inside(r, mouse)))
    }

    pub(in crate::journal::ui) fn zoom_at(&mut self, mouse: Point, steps: f32) {
        if !inside(self.canvas, mouse) || !steps.is_finite() {
            return;
        }
        self.cancel();
        let zoom = (self.zoom * 1.25_f32.powf(steps)).clamp(0.6, 3.);
        let center = self.center();
        for i in 0..2 {
            let at = mouse[i] - center[i];
            self.pan[i] = at + (self.pan[i] - at) * (zoom / self.zoom);
        }
        self.zoom = zoom;
        self.constrain();
    }

    pub(in crate::journal::ui) fn press(&mut self, mouse: Point) -> bool {
        if !inside(self.canvas, mouse) {
            return false;
        }
        self.keyboard = None;
        let scrollbar = self.bar_at(mouse);
        if let Some(i) = scrollbar
            && let Some((_, thumb, ratio)) = self.scrollbar(i)
            && !inside(thumb, mouse)
        {
            self.pan[i] -= (mouse[i] - thumb[i] - thumb[i + 2] / 2.) * ratio;
            self.constrain();
        }
        self.press = Some(Press {
            origin: mouse,
            pan: self.pan,
            node: self.at(mouse),
            moved: scrollbar.is_some(),
            scrollbar,
        });
        true
    }

    pub(in crate::journal::ui) fn drag(&mut self, [x, y]: Point) {
        let Some(press) = &mut self.press else { return };
        let dx = x - press.origin[0];
        let dy = y - press.origin[1];
        press.moved |= dx * dx + dy * dy >= 9.;
        if press.moved {
            let original = press.pan;
            if let Some(i) = press.scrollbar {
                if let Some((_, _, ratio)) = self.scrollbar(i) {
                    self.pan[i] = original[i] - [dx, dy][i] * ratio;
                }
            } else {
                self.pan = [original[0] + dx, original[1] + dy];
            }
            self.constrain();
        }
    }

    pub(in crate::journal::ui) fn release(&mut self, tree: &Tree, mouse: Point) -> Option<Skill> {
        self.drag(mouse);
        let press = self.press.take()?;
        press
            .node
            .filter(|&s| !press.moved && tree.known(s) && self.at(mouse) == Some(s))
    }

    fn reveal(&mut self, skill: Skill) {
        let card = self.card(skill);
        for i in 0..2 {
            let a = self.canvas[i] + 4.;
            let b = (self.canvas[i] + self.canvas[i + 2] - card[i + 2] - 4.).max(a);
            self.pan[i] += card[i].clamp(a, b) - card[i];
        }
        self.constrain();
    }
}

impl Journal {
    pub(in crate::journal::ui) fn on_map(&self) -> bool {
        self.open && self.nav.tab == Tab::Tree && self.nav.overview && self.player.is_none()
    }

    pub(in crate::journal::ui) fn map_key(
        &mut self,
        key: &str,
        mouse: Point,
        repeat: bool,
    ) -> bool {
        match key {
            "up" | "left" | "down" | "right" => {
                self.map.cancel();
                self.step_field(if matches!(key, "up" | "left") { -1 } else { 1 });
                self.map.keyboard = Some(mouse);
                if let Some(node) = self.nav.node {
                    self.map.reveal(node);
                }
            }
            "enter" => {
                let hover = self
                    .map
                    .at(mouse)
                    .filter(|_| self.map.keyboard != Some(mouse));
                if !repeat && let Some(s) = hover.or(self.nav.node) {
                    self.apply(Action::Node(s), false);
                }
            }
            "equal" | "keypad.add" => self.apply(Action::Zoom(1), false),
            "minus" | "keypad.subtract" => self.apply(Action::Zoom(-1), false),
            "0" | "home" => self.apply(Action::Zoom(0), false),
            _ => return false,
        }
        true
    }
}

impl Journal {
    pub(in crate::journal::ui) fn draw_overview(
        &mut self,
        h: &dyn ClientHost,
        p: &mut Page,
        [x, y, w, height]: Rect,
    ) {
        let canvas = [x, y + 22., w, height - 39.];
        self.map.frame(canvas);
        self.map_bar(h, p, [x, y, w, 22.]);

        let dragging = self.map.press.as_ref().is_some_and(|p| p.moved);
        let hover = self.map.at(p.mouse);
        if dragging || inside(canvas, p.mouse) {
            let bar = self
                .map
                .press
                .as_ref()
                .map_or_else(|| self.map.bar_at(p.mouse), |p| p.scrollbar);
            p.d.request_cursor(match bar {
                Some(0) => mod_api::CursorShape::ResizeEw,
                Some(_) => mod_api::CursorShape::ResizeNs,
                None if !dragging && hover.is_some_and(|s| self.tree.known(s)) => {
                    mod_api::CursorShape::PointingHand
                }
                _ => mod_api::CursorShape::ResizeAll,
            });
        }
        let focus = if dragging {
            None
        } else if self.map.keyboard == Some(p.mouse) {
            self.nav.node
        } else {
            self.map.keyboard = None;
            hover
        };
        if p.d.push_clip(canvas).is_ok() {
            self.map_paper(p);
            for s in Skill::ALL {
                let [x, y, w, h] = self.map.card(s);
                p.d.fill([x + 1., y + 2., w, h], 0xffd5b477);
                if focus == Some(s) {
                    p.d.fill([x - 2., y - 2., w + 4., h + 4.], 0xffd88726);
                }
            }
            self.map_links(p, focus);
            for s in Skill::ALL {
                let muted = focus.is_some_and(|f| {
                    f != s
                        && !BRANCHES
                            .iter()
                            .any(|l| l.ends.contains(&f) && l.ends.contains(&s))
                });
                self.map_node(h, p, s, focus == Some(s), muted);
            }
            for i in 0..2 {
                if let Some((track, thumb, _)) = self.map.scrollbar(i) {
                    let active = inside(track, p.mouse)
                        || self
                            .map
                            .press
                            .as_ref()
                            .is_some_and(|v| v.scrollbar == Some(i));
                    p.d.fill(track, 0xffe6cc98);
                    p.d.fill(thumb, if active { RUST } else { MUTED });
                }
            }
            let _ = p.d.pop_clip();
        }

        let bottom = y + height - 17.;
        p.d.fill([x, bottom, w, 17.], 0xfff1d8a8);
        p.d.fill([x, bottom, w, 1.], RULE);
        if let Some(skill) = focus {
            let count = |end: usize| {
                BRANCHES
                    .iter()
                    .filter(|l| l.ends[end] == skill)
                    .count()
                    .to_string()
            };
            let links = tr(h, "tree.connections")
                .replace("{sources}", &count(1))
                .replace("{uses}", &count(0));
            let tw = p.d.text_width(&links);
            p.text(x + w - tw - 8., bottom + 5., &links, MUTED);
            let room = w - tw - 24.;
            let (name, ink) = if let Some(n) = self.tree.get(skill) {
                let g = self.guides[n.routes[0]];
                let detail = format!(
                    "{}  ·  {}  ·  {}",
                    self.caption(h, n.routes[0]),
                    tr(h, state(g)),
                    self.guide_title(h, g)
                );
                (detail, if g.done { GREEN } else { RUST })
            } else {
                let locked = tr(h, "tree.locked");
                let title = format!("{}  ·  {}", tr(h, skill.title()), locked);
                (
                    if p.d.text_width(&title) <= room {
                        title
                    } else {
                        locked
                    },
                    DARK,
                )
            };
            p.label([x + 8., bottom + 1., room, 16.], &name, ink);
        } else {
            let hint = tr(h, "tree.controls");
            let tw = p.d.text_width(&hint).min(w - 12.);
            p.label(
                [x + ((w - tw) / 2.).floor(), bottom + 1., tw, 16.],
                &hint,
                MUTED,
            );
        }
    }

    fn map_bar(&self, h: &dyn ClientHost, p: &mut Page, [x, y, w, height]: Rect) {
        p.d.fill([x, y, w, height], 0xfff1d8a8);
        p.d.fill([x, y + height - 1., w, 1.], RULE);
        let end = x + w - 5.;
        let mut u = x + 7.;
        let count = self.tree.mastered().count();
        let learned = if w >= 348. {
            tr(h, "tree.learned").replace("%s", &count.to_string())
        } else {
            format!("{}/{}", count, Skill::ALL.len())
        };
        let legend = [
            (GREEN, learned),
            (OCHRE, tr(h, "tree.open")),
            (GREY, tr(h, "unknown")),
        ];
        let labels: f32 = legend.iter().map(|(_, title)| p.d.text_width(title)).sum();
        let arrow = if w >= 348. { 14. } else { 10. };
        let scale = ((end - 180. - u - 3. * (arrow + 7.)) / labels).min(1.);
        for (ink, title) in legend {
            p.arm(u, u + arrow - 4., y + 10., ink != OCHRE, ink);
            p.arrow(u + arrow - 4., u + arrow, y + 10., ink);
            let tw = p.d.text_width(&title) * scale;
            p.label([u + arrow + 2., y + 3., tw, 15.], &title, ink);
            u += tw + arrow + 7.;
        }
        let top = y + 3.;
        let all = self.map.all_links;
        p.button(
            [end - 177., top, 32., 15.],
            &tr(h, "tree.main"),
            Action::ShowAllLinks(false),
            !all,
        );
        p.button(
            [end - 144., top, 47., 15.],
            &tr(h, "tree.all_links"),
            Action::ShowAllLinks(true),
            all,
        );
        p.button([end - 91., top, 15., 15.], "-", Action::Zoom(-1), false);
        p.middle(
            [end - 76., top, 30., 15.],
            &format!("{:.0}%", self.map.zoom * 100.),
            INK,
        );
        p.button([end - 46., top, 15., 15.], "+", Action::Zoom(1), false);
        let (label, action) = if self.map.fitted() {
            ("tree.expand", Action::ExpandMap)
        } else {
            ("tree.fit", Action::Zoom(0))
        };
        p.button([end - 29., top, 29., 15.], &tr(h, label), action, false);
    }

    fn map_paper(&self, p: &mut Page) {
        let [x, y, w, height] = self.map.canvas;
        let [cx, cy] = self.map.project([0.; 2]);
        // Faint ruled paper moves with the drawing, giving even a blank
        // patch of a magnified map a visual reference while dragging.
        let step = (40. * self.map.scale()).max(12.);
        let mut u = x + (cx - x).rem_euclid(step);
        while u < x + w {
            p.d.fill([u.round(), y, 1., height], 0x0b955c24);
            u += step;
        }
        let mut v = y + (cy - y).rem_euclid(step);
        while v < y + height {
            p.d.fill([x, v.round(), w, 1.], 0x10955c24);
            v += step;
        }
    }

    fn map_links(&self, p: &mut Page, focus: Option<Skill>) {
        // A grey line describes a possibility, even if both endpoints are
        // known. Only a personal Link can turn it green or label it a clue.
        for layer in 0..=2 {
            for line in &self.tree.lines {
                let branch = line.branch;
                let hot = focus.is_some_and(|s| branch.ends.contains(&s));
                let extra = line.secondary;
                let order = if hot {
                    2
                } else if extra {
                    0
                } else {
                    1
                };
                // A new alternative can change the emphasis of a main
                // branch, but must never break the overall chain.
                if layer != order || (order == 0 && !branch.main && !self.map.all_links) {
                    continue;
                }
                let subdued = !hot && (focus.is_some() || extra);
                let done = line.done;
                let solid = done != Some(false);
                let ink = match (done, subdued) {
                    (None, true) => 0xffbebaa4,
                    (None, false) if hot => 0xff535c60,
                    (None, false) => 0xff858a82,
                    (Some(true), true) => 0xff91a582,
                    (Some(false), true) => 0xffca925e,
                    (Some(true), false) => GREEN,
                    (Some(false), false) => OCHRE,
                };
                let path = branch.path.map(|pt| self.map.project(pt).map(f32::round));
                let size = (self.map.scale() * 1.5).round().max(1.);
                let stroke = if hot { size + 1. } else { size };
                // A paper-coloured gap where routes cross prevents a false
                // junction. Keep the ends against the card intact.
                for segment in path.windows(2) {
                    let [x, y] = segment[0];
                    let [u, v] = segment[1];
                    let pad = (stroke * 0.5).floor() + 1.;
                    if x < u {
                        p.d.fill([x, y - pad, u - x, stroke + 2.], PAPER);
                    } else if y != v {
                        p.d.fill([x - pad, y.min(v), stroke + 2., (y - v).abs()], PAPER);
                    }
                }
                for segment in path.windows(2) {
                    let [[x, y], [u, v]] = [segment[0], segment[1]];
                    let len = (x - u).abs() + (y - v).abs();
                    if len == 0. {
                        continue;
                    }
                    let mut at = 0.;
                    let dash = if solid { len } else { 3. * size };
                    while at < len {
                        let run = if solid { len + 1. } else { dash.min(len - at) };
                        let offset = (stroke * 0.5).floor();
                        let r = if y == v {
                            [x + at, y - offset, run, stroke]
                        } else {
                            [x - offset, y.min(v) + at, stroke, run]
                        };
                        p.d.fill(r, ink);
                        at += dash + 2. * size;
                    }
                }
                let [u, v] = path[5];
                let head = (self.map.scale() * 5.8).round().max(2.) as usize;
                for k in 0..head {
                    let d = k as f32;
                    p.d.fill([u - 1. - d, v - d, 1., 2. * d + 1.], ink);
                }
            }
        }
    }

    fn map_node(&self, h: &dyn ClientHost, p: &mut Page, skill: Skill, hot: bool, muted: bool) {
        let r @ [x, y, w, height] = self.map.card(skill);
        let [a, b, span, rows] = self.map.canvas;
        if x > a + span + 3. || x + w < a - 3. || y > b + rows + 3. || y + height < b - 3. {
            return;
        }
        let node = self.tree.get(skill);
        let guide = node.map(|n| self.guides[n.routes[0]]);
        let z = self.map.scale() * 2.;
        let (ink, face) = match guide {
            None if muted => (0xff919287, 0xffe3dfce),
            None => (0xff656e70, 0xffe3e3da),
            Some(g) if muted => (if g.done { 0xff607361 } else { 0xff89684b }, 0xfff6e5bb),
            Some(g) if g.done => (GREEN, 0xfffff9df),
            Some(g) => (if g.ready { RUST } else { OCHRE }, 0xffffdfaa),
        };
        let border = z.round().max(1.);
        let band = (10. * z).round();
        let base = y + height - band;
        p.d.fill(r, ink);
        p.d.fill(
            [
                x + border,
                y + border,
                w - 2. * border,
                height - band - border,
            ],
            if hot && node.is_some() { GOLD } else { face },
        );
        let size = (height - band - border).max(1.);
        let cx = x + w / 2.;
        let cy = (y + border + base) / 2.;
        // The global plan has no method data. Only look up an item for a
        // learned entry; an unknown skill only uses its broad skill title.
        if let Some(g) = guide.filter(|g| g.done)
            && let Some(key) = self.mark(g).and_then(|k| self.icons[k])
        {
            p.d.item(key, [(cx - size / 2.).round(), y + border], size);
        } else {
            let mark = match guide {
                Some(g) if g.done => "+",
                Some(g) if g.ready => "!",
                _ => "?",
            };
            let scale = size / 10.;
            let tx = cx - p.d.text_width(mark) * scale / 2.;
            p.d.text_scaled(mark, [tx, cy - 4. * scale], ink, false, scale);
        }
        if node.is_some_and(|n| n.learned > 0 && n.learned < n.routes.len()) {
            p.d.text_scaled("+", [x + w - 8. * z, y + 2. * z], RUST, false, z);
        }
        let title = node.map_or_else(|| tr(h, skill.title()), |n| self.caption(h, n.routes[0]));
        let tw = p.d.text_width(&title).max(1.);
        let scale = ((w - 4. * z) / tw).min(z);
        p.d.text_scaled(
            &title,
            [cx - tw * scale / 2., base + (band - 8. * scale) / 2.],
            if node.is_none() { 0xfff9f8f2 } else { LIGHT },
            false,
            scale,
        );
    }
}
