//! Two depths of advice. Expanding one answer never broadens the index.
use super::*;

pub(super) fn cycle(at: usize, step: isize, len: usize) -> usize {
    (at as isize + step).rem_euclid(len.max(1) as isize) as usize
}
impl Journal {
    pub(super) fn in_field(&self) -> bool {
        matches!(self.nav.tab, Tab::Tree | Tab::Clues)
    }
    pub(super) fn can_link(&self, id: &str) -> bool {
        self.nav.tab == Tab::All || self.book.has(id)
    }
    pub(super) fn visible_item(&self, i: usize) -> bool {
        self.can_link(&entries()[i].id)
    }
    pub(super) fn visible_method(&self, m: &Method) -> bool {
        self.nav.tab == Tab::All || self.book.published(m)
    }
    pub(super) fn preferred(&self, g: &Slot) -> usize {
        if self.nav.tab == Tab::All {
            return 0;
        }
        g.ids
            .iter()
            .position(|id| self.book.has(id))
            .or_else(|| {
                g.ids.iter().position(|id| {
                    id == "civilization:quartzite_pebble" || id == crate::tinder::FLUFF
                })
            })
            .unwrap_or(0)
    }
    pub(super) fn remember(&mut self) {
        self.history
            .push((self.nav, self.selected, self.uses, self.method));
    }
    pub(super) fn read_guide(&mut self, i: usize) {
        let Some(g) = self.guides.get(i).copied() else {
            return;
        };
        if self.nav.tab != Tab::Clues {
            self.remember();
        }
        self.nav = Location {
            tab: Tab::Clues,
            guide: i,
            expanded: g.done,
            ..Location::default()
        };
        self.text_pages = 1;
    }
    fn questions(&self) -> Vec<usize> {
        self.guides
            .iter()
            .enumerate()
            .filter(|(_, g)| !g.done)
            .map(|(i, _)| i)
            .collect()
    }
    pub(super) fn step_field(&mut self, step: isize) {
        if self.nav.tab == Tab::Tree {
            let nodes = self.nodes();
            let at = nodes
                .iter()
                .position(|s| Some(*s) == self.nav.node)
                .unwrap_or(0);
            self.nav.node = nodes.get(cycle(at, step, nodes.len())).copied();
            self.nav.route = 0;
        } else {
            let ids = self.questions();
            let at = ids.iter().position(|i| *i == self.nav.guide).unwrap_or(0);
            if let Some(&next) = ids.get(cycle(at, step, ids.len())) {
                self.read_guide(next);
            }
        }
    }
    pub(super) fn turn_field(&mut self, step: isize) {
        if self.nav.tab == Tab::Tree {
            self.nav.route = cycle(self.nav.route, step, self.routes().len());
        } else if self.text_pages > 1 {
            self.nav.text_page = cycle(self.nav.text_page, step, self.text_pages);
        } else {
            self.step_field(step);
        }
    }
    pub(super) fn name_of(&self, id: &str) -> &str {
        index(id)
            .and_then(|i| self.names.get(i))
            .map(String::as_str)
            .unwrap_or("")
    }
    pub(super) fn guide_text(&self, h: &dyn ClientHost, g: Guide, part: &str) -> String {
        let topic = if part == "answer" && g.topic == "drill" && self.use_nest() {
            "drill_nest"
        } else if part == "answer"
            && matches!(g.topic, "spark" | "ignite")
            && self.book.has(crate::tinder::PUNK)
        {
            "spark_punk"
        } else if part == "answer"
            && matches!(g.topic, "spark" | "ignite")
            && self.book.has(crate::tinder::AMADOU)
            && !self.book.has(crate::tinder::FLUFF)
        {
            "spark_amadou"
        } else {
            g.topic
        };
        self.format_guide(g, part, tr(h, &format!("guide.{topic}.{part}")))
    }
    pub(super) fn format_guide(&self, g: Guide, part: &str, mut text: String) -> String {
        if let Some(m) = g.recipe() {
            let first = &m.inputs[0];
            let raw = &first.ids[self.preferred(first)];
            text = text
                .replace("%s", &m.amount.to_string())
                .replace("{raw}", self.name_of(raw))
                .replace("{result}", self.name_of(&m.outputs[0].ids[0]));
            if text.contains("{tool}")
                && let Some(tool) = m.inputs.get(1)
            {
                text = text.replace("{tool}", self.name_of(&tool.ids[self.preferred(tool)]));
            }
            let variants = matches!(
                g.topic,
                "haft" | "edge" | "knap" | "kit" | "sew" | "join" | "tackle" | "process" | "bond"
            ) && self
                .guides
                .iter()
                .any(|other| !other.done && other.topic == g.topic && other.method != g.method);
            if part == "title" && (m.cooking() || variants) && self.book.has(raw) {
                text = format!("{} · {}", self.name_of(raw), text);
            }
        }
        text
    }
    pub(super) fn guide_title(&self, h: &dyn ClientHost, g: Guide) -> String {
        if g.done {
            if let Some(m) = g.recipe() {
                if matches!(m.action, "angle" | "spearfish") {
                    return format!(
                        "{} · {}",
                        tr(h, m.action),
                        self.name_of(&m.outputs[0].ids[0])
                    );
                }
                if m.cooking() {
                    return format!(
                        "{} · {}",
                        tr(h, &format!("demo.{}", m.action)),
                        self.name_of(&m.outputs[0].ids[0])
                    );
                }
                if !matches!(m.action, "spark" | "drill") {
                    return self.name_of(&m.outputs[0].ids[0]).to_owned();
                }
            }
            return tr(h, g.topic);
        }
        self.guide_text(h, g, "title")
    }
    pub(super) fn draw_related(
        &self,
        h: &dyn ClientHost,
        p: &mut Page,
        [x, y, w, height]: Rect,
        id: &str,
    ) {
        let mut links: Vec<_> = self
            .guides
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, g)| g.related(id))
            .collect();
        links.sort_by_key(|(_, g)| g.done);
        if links.is_empty() {
            p.paragraph([x, y + 10., w, 45.], &tr(h, "observe"));
            p.button(
                [x, y + 70., 92., 17.],
                &tr(h, "clues"),
                Action::Tab(Tab::Clues),
                false,
            );
            return;
        }
        p.text(x, y + 3., &tr(h, "related"), MUTED);
        let rows = ((height - 14.) / 20.) as usize;
        for (row, (i, g)) in links.into_iter().take(rows).enumerate() {
            let rect = [x, y + 17. + row as f32 * 20., w, 17.];
            let over = inside(rect, p.mouse);
            p.d.fill(rect, if over { GREEN } else { 0xfff1d8a4 });
            let mark = if g.done {
                "master"
            } else if g.ready {
                "explore"
            } else {
                "clue"
            };
            let badge = tr(h, mark);
            let bw = p.d.text_width(&badge) + 9.;
            p.text(
                x + 4.,
                rect[1] + 4.,
                &badge,
                if over { LIGHT } else { RUST },
            );
            p.text(
                x + bw,
                rect[1] + 4.,
                &p.fit(&self.guide_title(h, g), w - bw - 3.),
                if over { LIGHT } else { INK },
            );
            p.hits.push((rect, Action::Guide(i)));
        }
    }

    pub(super) fn draw_clues(
        &mut self,
        h: &dyn ClientHost,
        p: &mut Page,
        [x, y, w, height]: Rect,
        inventory: bool,
    ) {
        let t = |k: &str| tr(h, k);
        let left = (w * 0.35).floor();
        let a = x + left + 10.;
        let right = w - left - 19.;
        p.d.fill([x, y + 23., left, height - 23.], 0xfff2dcae);
        p.d.fill([x + left, y + 23., 2., height - 23.], 0xffbd9561);
        let questions = self.questions();
        let at = questions
            .iter()
            .position(|&i| i == self.nav.guide)
            .unwrap_or(0);
        let capacity = (((height - 67.) / 19.) as usize).max(1);
        let start = at / capacity * capacity;
        let bottom = y + height;
        p.text(x + 9., y + 32., &t("questions"), MUTED);
        for (n, &i) in questions.iter().skip(start).take(capacity).enumerate() {
            let g = self.guides[i];
            let r = [x + 5., y + 46. + n as f32 * 19., left - 10., 17.];
            let active = i == self.nav.guide;
            let over = inside(r, p.mouse);
            if active || over {
                p.d.fill(r, if over { RUST } else { GREEN });
            }
            let color = if active || over { LIGHT } else { INK };
            p.text(
                r[0] + 4.,
                r[1] + 4.,
                if g.ready { ">" } else { "·" },
                if active || over { LIGHT } else { RUST },
            );
            let title = self.guide_title(h, g);
            p.text(r[0] + 15., r[1] + 4., &p.fit(&title, r[2] - 18.), color);
            p.hits.push((r, Action::Guide(i)));
        }
        // Page controls skip a full list, while the wheel moves one question.
        let pages = questions.len().div_ceil(capacity);
        if pages > 1 {
            let to =
                |step| Action::Guide(questions[cycle(start / capacity, step, pages) * capacity]);
            p.button([x + 6., bottom - 21., 15., 13.], "<", to(-1), false);
            p.middle(
                [x + 22., bottom - 21., left - 44., 13.],
                &format!("{}/{}", start / capacity + 1, pages),
                INK,
            );
            p.button([x + left - 21., bottom - 21., 15., 13.], ">", to(1), false);
        }
        let back = !self.history.is_empty();
        if back {
            p.button(
                [a + right - 40., y + 28., 40., 15.],
                &t("back"),
                Action::Back,
                false,
            );
        }
        let Some(&g) = self
            .guides
            .get(self.nav.guide)
            .filter(|g| !g.done || self.nav.expanded)
        else {
            p.paragraph([a, y + 70., right, 60.], &t("no_clues"));
            return;
        };
        let full = self.nav.expanded;
        let label = if g.done {
            "master"
        } else if full {
            "method_label"
        } else if g.ready {
            "explore"
        } else {
            "clue"
        };
        p.text(a, y + 32., &t(label), GREEN);
        let title = self.guide_title(h, g);
        p.text(a, y + 50., &p.fit(&title, right), RUST);
        p.d.fill([a, y + 63., right, 1.], 0xffcfb489);
        let mut content = self.guide_text(h, g, if full { "answer" } else { "hint" });
        if full && let Some(m) = g.recipe() {
            if m.cooking() {
                content.push_str(&t("cook_end"));
                if m.outputs.len() > 1 {
                    content.push_str(&t("guide.cone_extra"));
                }
            }
            if matches!(m.action, "cut" | "crush") {
                content.push_str(&t("wear"));
            }
        }
        let recipe = g.recipe().filter(|_| full);
        let lines = p.wrap(&content, right);
        let end = bottom - if recipe.is_some() { 60. } else { 30. };
        let rows = (((end - y - 71.) / 10.) as usize).max(1);
        self.text_pages = lines.len().div_ceil(rows).max(1);
        self.nav.text_page = self.nav.text_page.min(self.text_pages - 1);
        let page = self.nav.text_page;
        for (i, line) in lines.iter().skip(rows * page).take(rows).enumerate() {
            p.text(a, y + 71. + i as f32 * 10., line, INK);
        }
        if let Some(m) = recipe {
            let mut dx = a;
            for (out, groups) in [(false, &m.inputs), (true, &m.outputs)] {
                if out {
                    p.text(dx, bottom - 51., "->", RUST);
                    dx += 16.;
                }
                for group in groups {
                    let id = &group.ids[self.preferred(group)];
                    if let Some(i) = index(id) {
                        let r = [dx, bottom - 58., 22., 22.];
                        let hot = inside(r, p.mouse);
                        p.d.fill(r, if hot { 0xffd2ac70 } else { 0xffebd5a5 });
                        if let Some(k) = self.icons[i] {
                            p.d.item(k, [dx + 2., bottom - 56.], 17.);
                        }
                        if group.count > 1 {
                            p.d.text(
                                &group.count.to_string(),
                                [dx + 14., bottom - 45.],
                                0xffffffff,
                                true,
                            );
                        }
                        if self.visible_item(i) {
                            p.hits.push((r, Action::Select(i)));
                        }
                        if hot {
                            let name = p.fit(&self.names[i], right);
                            p.d.fill([a, bottom - 69., right, 11.], PAPER);
                            p.text(a, bottom - 68., &name, GREEN);
                        }
                    }
                    dx += 24.;
                }
            }
            if inventory
                && m.crafting()
                && let Some(menu) = h.screen_menu()
            {
                p.button(
                    [a + right - 19., bottom - 56., 19., 18.],
                    "+",
                    Action::Fill(menu),
                    true,
                );
            }
        }
        let lesson = self.guide_lesson(g, full);
        let mut dx = a;
        if !g.done {
            let bw = if right < 200. { 77. } else { 90. };
            p.button(
                [dx, bottom - 26., bw, 18.],
                &t(if full { "fold" } else { "answer" }),
                Action::Answer,
                !full,
            );
            dx += bw + 3.;
        }
        if let Some(l) = lesson {
            let bw = (a + right - dx - if self.text_pages > 1 { 59. } else { 0. }).min(86.);
            p.button(
                [dx, bottom - 26., bw, 18.],
                &t("watch"),
                Action::Demo(l),
                false,
            );
        }
        p.arrows(a + right - 57., bottom - 24., 57., page, self.text_pages);
        if let Some(key) = self.error {
            p.d.fill([a, bottom - 75., right, 15.], PAPER);
            p.text(a, bottom - 72., &p.fit(&t(key), right), RUST);
        }
    }
}
