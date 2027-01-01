//! A searchable grid of the player's finds, with the selected record alongside.
use super::*;

impl Journal {
    fn ingredient(
        &self,
        p: &mut Page,
        tip: &mut Option<String>,
        [x, y]: [f32; 2],
        g: &Slot,
        slot: Option<usize>,
        count: u32,
    ) {
        let idx = slot.map_or(0, |s| self.alternatives[s] % g.ids.len());
        let Some(k) = index(&g.ids[idx]) else { return };
        let r = [x, y, 22., 22.];
        let hot = inside(r, p.mouse);
        if hot {
            *tip = Some(self.names[k].clone());
        }
        p.d.fill(r, if hot { 0xffd2ac70 } else { 0xffebd5a5 });
        if let Some(key) = self.icons[k] {
            p.d.item(key, [x + 2., y + 2.], 17.);
        }
        if count > 1 {
            p.d.text(&count.to_string(), [x + 15., y + 13.], 0xffffffff, true);
        }
        let choices = g.ids.iter().filter(|id| self.can_link(id)).count();
        if choices > 1 {
            p.text(x + 16., y, "+", GREEN);
        }
        p.hits
            .push((r, Action::Link(k, slot.unwrap_or(0), choices)));
    }

    pub(super) fn draw_discoveries(
        &mut self,
        h: &dyn ClientHost,
        p: &mut Page,
        window: Rect,
        inventory: bool,
    ) {
        let [x, y, w, height] = window;
        let t = |key: &str| tr(h, key);
        let mut tip = self.draw_grid(h, p, window);
        let left = self.grid.bounds[2];
        let a = x + left + 10.;
        let right = w - left - 19.;
        let Some(i) = self.selected else {
            let empty = self.search.value().is_empty();
            let top = y + 23. + ((height - 158.) / 2.).floor();
            p.text(a, top, &t(if empty { "intro" } else { "nothing" }), RUST);
            p.paragraph(
                [a, top + 23., right, 80.],
                &t(if empty { "first" } else { "more" }),
            );
            if let Some(n) = self.guides.iter().position(|g| !g.done) {
                p.button(
                    [a, top + 110., 105., 18.],
                    &t("clues"),
                    Action::Guide(n),
                    true,
                );
            }
            return;
        };
        let entry = &entries()[i];
        if let Some(k) = self.icons[i] {
            p.d.item(k, [a, y + 30.], 26.);
        }
        let title = p.fit(
            &self.names[i],
            right - if self.history.is_empty() { 31. } else { 74. },
        );
        p.text(a + 31., y + 33., &title, INK);
        p.text(a + 31., y + 45., &t(self.rank(i)), GREEN);
        if !self.history.is_empty() {
            p.button(
                [a + right - 38., y + 34., 38., 15.],
                &t("back"),
                Action::Back,
                false,
            )
        }
        let links = self.lessons();
        let modes = y + (height - 109.).min(125.);
        let demos = modes - 21.;
        p.paragraph(
            [a, y + 63., right, demos - y - 64.],
            &t(&format!("note.{}", entry.name)),
        );
        let span = (right / links.len().max(3) as f32).floor().min(100.);
        for (n, &lesson) in links.iter().enumerate() {
            let dx = a + span * n as f32;
            let r = [dx, demos, span, 16.];
            let color = if inside(r, p.mouse) { RUST } else { GREEN };
            let label = p.fit(&t(lesson.title()), span - 10.);
            p.text(dx, demos + 4., ">", color);
            p.text(dx + 8., demos + 4., &label, color);
            p.d.fill([dx + 8., demos + 13., p.d.text_width(&label), 1.], color);
            p.hits.push((r, Action::Demo(lesson)));
            if inside(r, p.mouse) {
                tip = Some(t("demo"));
            }
        }
        let pages = self.choices();
        let mut mode_x = a;
        for (j, key) in ["origin", "uses"].iter().enumerate() {
            if methods()
                .iter()
                .any(|m| m.related(&entry.id, j == 1) && self.visible_method(m))
            {
                p.button(
                    [mode_x, modes, 42., 14.],
                    &t(key),
                    Action::Mode(j == 1),
                    self.uses == (j == 1),
                );
                mode_x += 44.;
            }
        }
        p.arrows(a + right - 77., modes, 77., self.method, pages.len());
        let mut related = None;
        if let Some(m) = pages.get(self.method) {
            let mut footer = y + height - 22.;
            let action = t(m.action).replace("%s", &m.amount.to_string());
            let description = t(&format!("do.{}", m.action));
            let end = if m.crafting() {
                p.text(a, modes + 20., &action, RUST);
                for (n, cell) in m.grid().into_iter().enumerate() {
                    let dx = a + (n % 2) as f32 * 24.;
                    let dy = modes + 35. + (n / 2) as f32 * 24.;
                    if let Some((slot, count)) = cell {
                        self.ingredient(p, &mut tip, [dx, dy], &m.inputs[slot], Some(slot), count);
                    } else {
                        p.d.fill([dx, dy, 22., 22.], 0xfff3dfb3);
                    }
                }
                p.text(a + 50., modes + 54., "->", RUST);
                let out = &m.outputs[0];
                self.ingredient(p, &mut tip, [a + 65., modes + 47.], out, None, out.count);
                p.paragraph(
                    [a + 95., modes + 35., right - 95., footer - modes - 30.],
                    &description,
                )
                .max(modes + 81.)
            } else {
                let mut cursor = a;
                for (out, slots) in [(false, &m.inputs), (true, &m.outputs)] {
                    if out {
                        p.text(cursor + 2., modes + 26., "->", RUST);
                        cursor += 18.;
                    }
                    for (slot, g) in slots.iter().enumerate() {
                        self.ingredient(
                            p,
                            &mut tip,
                            [cursor, modes + 17.],
                            g,
                            (!out).then_some(slot),
                            g.count,
                        );
                        cursor += 26.;
                    }
                }
                p.text(a, modes + 42., &action, RUST);
                p.paragraph([a, modes + 54., right, footer - modes - 49.], &description)
            };
            // When another note fits, keep the crafting controls next to the
            // recipe and use the space beneath them for the player's leads.
            if self.nav.tab == Tab::Mine
                && footer - end >= 50.
                && self.guides.iter().any(|g| g.related(&entry.id))
            {
                footer = end + 4.;
                related = Some(footer + 22.);
            }
            let mut width = right;
            if inventory
                && m.crafting()
                && let Some(menu) = h.screen_menu()
            {
                let r = [a + right - 19., footer, 19., 18.];
                p.button(r, "+", Action::Fill(menu), true);
                if inside(r, p.mouse) {
                    tip = Some(t("fill"));
                }
                width -= 23.;
            }
            let help = p.fit(&t(self.error.unwrap_or("help")), width);
            p.text(
                a,
                footer + 7.,
                &help,
                if self.error.is_some() { RUST } else { MUTED },
            );
        } else {
            related = Some(if links.is_empty() { demos } else { modes });
        }
        if let Some(top) = related {
            self.draw_related(h, p, [a, top, right, y + height - top - 5.], &entry.id);
        } else if links.len() < 3
            && let Some(n) = self
                .guides
                .iter()
                .position(|g| !g.done && g.related(&entry.id))
            && self.nav.tab != Tab::All
        {
            p.button(
                [a + right - span, demos, span, 16.],
                &t("clues"),
                Action::Guide(n),
                false,
            );
        }
        if let Some(label) = tip {
            let w = p.d.text_width(&label) + 10.;
            let x = (p.mouse[0] + 8.).min(p.d.size()[0] - w);
            let y = if p.mouse[0] < a && p.mouse[1] < y + 67. {
                p.mouse[1] + 10.
            } else {
                (p.mouse[1] - 17.).max(0.)
            };
            p.d.fill([x, y, w, 14.], DARK);
            p.text(x + 5., y + 3., &label, LIGHT);
        }
    }
}
