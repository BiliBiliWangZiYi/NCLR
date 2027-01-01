//! Keep the index stationary while the selected skill's neighbours fan out.
//! Only occupied columns take space. All arrows read left to right.
use super::*;

pub(super) const OCHRE: u32 = 0xff995127;
pub(super) const RULE: u32 = 0xffc7a16b;
pub(super) const GOLD: u32 = 0xfff6cf84;

impl Journal {
    pub(super) fn mark(&self, g: Guide) -> Option<usize> {
        let id = match g.topic {
            "spark" | "ignite" => "civilization:pyrite",
            "drill" => "civilization:fire_bow",
            "bank" | "carry" | "borrow" => HEARTH,
            _ => &g.recipe()?.outputs[0].ids[0],
        };
        index(id).filter(|&i| self.visible_item(i))
    }

    pub(super) fn caption(&self, h: &dyn ClientHost, i: usize) -> String {
        let g = self.guides[i];
        if g.done {
            tr(h, g.skill.unwrap().title())
        } else {
            tr(h, &format!("tree.lead.{}", g.topic))
        }
    }

    pub(in crate::journal::ui) fn draw_tree(
        &self,
        h: &dyn ClientHost,
        p: &mut Page,
        [x, y, w, height]: Rect,
    ) {
        let Some(node) = self.nav.node.and_then(|s| self.tree.get(s)) else {
            return;
        };
        let left = (w * 0.29).floor();
        let a = x + left;
        let width = w - left;
        let mut tip = None;
        self.draw_index(h, p, [x, y + 23., left, height - 23.], &mut tip);
        let mut before = vec![];
        let mut after = vec![];
        for &link in &self.tree.links {
            if self.guides[link.to].skill == Some(node.skill) {
                before.push(link);
            }
            if self.guides[link.from].skill == Some(node.skill) {
                after.push(link);
            }
        }
        let pos = self.nav.route.min(node.routes.len() - 1);
        let i = node.routes[pos];
        let note_height = (height * 0.35).floor().clamp(76., 106.);
        let map = [a + 8., y + 24., width - 16., height - note_height - 24.];
        if before.is_empty() && after.is_empty() {
            self.isolated(h, p, map, i);
        } else {
            let [u, v, span, height] = map;
            let both = !before.is_empty() && !after.is_empty();
            let gap = if both { 18. } else { 27. };
            let center = if both {
                ((span - gap * 2.) / 3.).floor()
            } else {
                (span * 0.41).floor()
            };
            let side = if both {
                ((span - center) / 2.).floor() - gap
            } else {
                span - center - gap
            };
            let cx = if before.is_empty() { u } else { u + side + gap };
            if !before.is_empty() {
                self.neighbors(h, p, [u, v, side, height], (&before, gap, true), &mut tip);
            }
            if !after.is_empty() {
                self.neighbors(
                    h,
                    p,
                    [cx + center + gap, v, side, height],
                    (&after, gap, false),
                    &mut tip,
                );
            }
            p.heading([cx, v, center, 18.], &tr(h, "tree.focus"));
            self.focus_card(h, p, [cx, midline(v, height) - 35., center, 70.], i);
        }
        self.tree_note(
            h,
            p,
            [a, y + height - note_height, width, note_height],
            node,
            pos,
        );
        if let Some(text) = tip {
            let label = p.fit(&text, w - 12.);
            let tw = p.d.text_width(&label) + 10.;
            let sx = (p.mouse[0] + 8.).min(x + w - tw);
            let sy = (p.mouse[1] - 18.).max(y);
            p.d.fill([sx, sy, tw, 14.], DARK);
            p.text(sx + 5., sy + 3., &label, LIGHT);
        }
    }

    fn draw_index(
        &self,
        h: &dyn ClientHost,
        p: &mut Page,
        [x, y, w, height]: Rect,
        tip: &mut Option<String>,
    ) {
        p.d.fill([x, y, w, height], 0xfff1d8a8);
        p.d.fill([x + w - 1., y, 1., height], RULE);
        let back = !self.history.is_empty();
        p.button(
            [x + 4., y + 3., w - if back { 44. } else { 9. }, 13.],
            &tr(h, "tree.overview"),
            Action::Overview,
            true,
        );
        if back {
            p.button(
                [x + w - 37., y + 3., 32., 13.],
                &tr(h, "back"),
                Action::Back,
                false,
            );
        }
        let step = ((height - 33.) / self.tree.nodes.len() as f32)
            .floor()
            .min(20.);
        for (row, n) in self.tree.nodes.iter().enumerate() {
            let i = n.routes[0];
            let g = self.guides[i];
            let top = y + 18. + row as f32 * step;
            let r = [x + 4., top, w - 9., step - 1.];
            let active = Some(n.skill) == self.nav.node;
            let hot = inside(r, p.mouse);
            let accent = if g.done {
                GREEN
            } else if g.ready {
                OCHRE
            } else {
                MUTED
            };
            if active || hot {
                p.d.fill(r, if hot { RUST } else { GREEN });
                if active {
                    p.d.fill([x + 4., top, 2., step - 1.], GOLD);
                }
            }
            let size = (step - 2.).min(16.);
            let mx = x + 7. + ((16. - size) / 2.).floor();
            let my = top + ((step - size) / 2.).floor();
            if g.done
                && let Some(key) = self.mark(g).and_then(|k| self.icons[k])
            {
                p.d.item(key, [mx, my], size);
            } else {
                let badge = [x + 10., top + ((step - 11.) / 2.).floor(), 10., 10.];
                p.d.fill(badge, if active || hot { GOLD } else { accent });
                p.middle(
                    badge,
                    if g.done {
                        "+"
                    } else if g.ready {
                        "!"
                    } else {
                        "?"
                    },
                    if active || hot { DARK } else { LIGHT },
                );
            }
            let label = self.caption(h, i);
            let extra = g.done && n.learned < n.routes.len();
            let ink = if active || hot {
                LIGHT
            } else if g.done {
                INK
            } else {
                accent
            };
            let available = w - if extra { 42. } else { 33. };
            p.label([x + 25., top, available, step - 1.], &label, ink);
            if extra {
                p.middle(
                    [x + w - 16., top, 10., step - 1.],
                    "+",
                    if active || hot { GOLD } else { RUST },
                );
            }
            if hot {
                *tip = Some(format!("{} · {}", self.guide_title(h, g), tr(h, state(g))));
            }
            p.hits.push((r, Action::Node(n.skill)));
        }
        let cy = y + height - 8.;
        let half = (w / 2.).floor();
        p.d.fill([x + 5., cy - 7., w - 11., 1.], RULE);
        for (u, solid, label, color) in [
            (x + 5., true, "tree.proven", GREEN),
            (x + half, false, "tree.open", OCHRE),
        ] {
            p.arm(u, u + 10., cy, solid, color);
            p.arrow(u + 10., u + 14., cy, color);
            p.label([u + 17., cy - 4., half - 22., 8.], &tr(h, label), color);
        }
    }

    fn focus_card(&self, h: &dyn ClientHost, p: &mut Page, r: Rect, i: usize) {
        let [x, y, w, height] = r;
        // The map describes the whole skill. Browsing an untried variant
        // below must not turn a learned skill back into a question.
        let primary = self.routes()[0];
        let current = if self.guides[primary].done && !self.guides[i].done {
            primary
        } else {
            i
        };
        let g = self.guides[current];
        let hot = inside(r, p.mouse);
        let ink = if hot {
            RUST
        } else if g.done {
            GREEN
        } else {
            0xff784328
        };
        p.d.fill([x + 1., y + 2., w, height], 0xffd8b67e);
        p.d.fill(r, DARK);
        p.d.fill(
            [x + 1., y + 1., w - 2., height - 2.],
            if hot { GOLD } else { ink },
        );
        p.d.fill([x + 2., y + 2., w - 4., height - 4.], ink);
        let cx = x + (w / 2.).floor();
        p.d.fill([cx - 14., y + 6., 28., 28.], 0xffffe8b6);
        if g.done
            && let Some(k) = self.mark(g).and_then(|k| self.icons[k])
        {
            p.d.item(k, [cx - 12., y + 8.], 24.);
        } else {
            p.d.text_scaled(
                if g.done { "+" } else { "?" },
                [cx - 6., y + 12.],
                ink,
                false,
                2.,
            );
        }
        let title = self.caption(h, current);
        let lines = p.wrap(&title, w - 6.);
        let top = if lines.len() > 1 { y + 36. } else { y + 41. };
        for (n, line) in lines.iter().take(2).enumerate() {
            p.middle([x, top + 10. * n as f32, w, 10.], line, LIGHT);
        }
        p.middle([x, y + 57., w, 10.], &tr(h, state(g)), GOLD);
        p.hits.push((r, Action::Guide(i)));
    }

    fn neighbors(
        &self,
        h: &dyn ClientHost,
        p: &mut Page,
        [x, y, w, height]: Rect,
        (links, gap, incoming): (&[Link], f32, bool),
        tip: &mut Option<String>,
    ) {
        p.heading(
            [x, y, w, 18.],
            &tr(
                h,
                if incoming {
                    "tree.before"
                } else {
                    "tree.after"
                },
            ),
        );
        let step = ((height - 18.) / links.len() as f32).floor().min(42.);
        let mid = midline(y, height);
        let left = if incoming { x + w } else { x - gap };
        let joint = left + (gap * 0.45).floor();
        let rows: Vec<_> = links
            .iter()
            .map(|link| {
                let peer = if incoming { link.from } else { link.to };
                (
                    link,
                    peer,
                    self.caption(h, peer),
                    tr(h, &format!("tree.via.{}", link.reason)),
                )
            })
            .collect();
        // Keep a shared text margin even in languages with longer names.
        let icons = rows.iter().all(|(_, _, title, reason)| {
            p.d.text_width(title).max(p.d.text_width(reason)) * 0.84 <= w - 27.
        });
        for (row, (link, peer, title, reason)) in rows.into_iter().enumerate() {
            let g = self.guides[peer];
            let solid = self.guides[link.to].done;
            let cy = mid + ((row as f32 - (links.len() - 1) as f32 / 2.) * step).floor();
            let ch = (step - 3.).clamp(19., 34.).min(step - 1.);
            let top = cy - (ch / 2.).floor();
            let rect = [x, top, w, ch];
            let hot = inside(rect, p.mouse);
            let ink = if hot {
                RUST
            } else if solid {
                GREEN
            } else {
                OCHRE
            };
            // The common trunk carries no status. Each outer arm has its own
            // dash pattern, including when a confirmed and a pending path meet.
            p.d.fill([joint, cy.min(mid), 1., (cy - mid).abs() + 1.], MUTED);
            if incoming {
                p.arm(left, joint, cy, solid, ink);
                p.arrow(joint, left + gap, mid, MUTED);
            } else {
                p.d.fill([left, mid, joint - left + 1., 1.], MUTED);
                p.arm(joint, left + gap - 4., cy, solid, ink);
                p.arrow(left + gap - 4., left + gap, cy, ink);
            }
            p.d.fill(rect, ink);
            p.d.fill(
                [x + 1., top + 1., w - 2., ch - 2.],
                if hot {
                    0xffffce85
                } else if g.done {
                    0xfffff8dd
                } else {
                    0xffffe2ab
                },
            );
            let mut dx = x + 5.;
            if icons {
                if g.done
                    && let Some(key) = self.mark(g).and_then(|k| self.icons[k])
                {
                    p.d.item(key, [x + 4., cy - 7.], 14.);
                    dx += 16.;
                } else if !g.done {
                    p.d.fill([x + 6., cy - 5., 10., 10.], ink);
                    p.middle(
                        [x + 6., cy - 5., 10., 10.],
                        if g.ready { "!" } else { "?" },
                        LIGHT,
                    );
                    dx += 16.;
                }
            }
            let tw = x + w - dx - 4.;
            if ch < 19. {
                // Six destinations can share a short column. Keep their hit
                // boxes separate and move the explanation to the hover text.
                p.label([dx, top, tw, ch], &title, INK);
            } else {
                let dy = if ch <= 20. {
                    8.
                } else if ch <= 24. {
                    9.
                } else {
                    10.
                };
                p.label(
                    [dx, cy - dy, tw, if ch <= 20. { 7. } else { 8. }],
                    &title,
                    INK,
                );
                p.label([dx, cy + 1., tw, 7.], &reason, ink);
            }
            if hot {
                *tip = Some(format!(
                    "{reason}  ·  {}  ->  {}  ·  {}",
                    self.guide_title(h, self.guides[link.from]),
                    self.guide_title(h, self.guides[link.to]),
                    tr(h, state(self.guides[link.to]))
                ));
            }
            p.hits.push((rect, Action::Trace(peer)));
        }
    }

    fn isolated(&self, h: &dyn ClientHost, p: &mut Page, [x, y, w, height]: Rect, i: usize) {
        let g = self.guides[i];
        let mut seen = Vec::new();
        if let Some(m) = g.recipe() {
            for slot in &m.inputs {
                if let Some(k) = index(&slot.ids[self.preferred(slot)])
                    && self.visible_item(k)
                    && !seen.contains(&k)
                {
                    seen.push(k);
                }
            }
        }
        if seen.is_empty()
            && g.related(HEARTH)
            && let Some(k) = index(HEARTH).filter(|&k| self.visible_item(k))
        {
            seen.push(k);
        }
        let cw = (w * 0.41).floor();
        let mid = midline(y, height);
        if seen.is_empty() {
            let start = g.topic == "start";
            self.focus_card(h, p, [x, mid - 43., cw, 70.], i);
            let a = x + cw + 13.;
            p.label(
                [a, mid - 38., w - cw - 14., 12.],
                &tr(h, if start { "intro" } else { "tree.solo" }),
                GREEN,
            );
            p.paragraph(
                [a, mid - 18., w - cw - 14., y + height - mid + 12.],
                &tr(h, "tree.practice"),
            );
        } else {
            let col = w - cw - 25.;
            p.heading([x, y, col, 18.], &tr(h, "tree.materials"));
            p.heading([x + w - cw, y, cw, 18.], &tr(h, "tree.focus"));
            let step = 23.;
            let top = mid - (seen.len() as f32 * step / 2.).floor();
            for (row, k) in seen.into_iter().enumerate() {
                let r = [x, top + row as f32 * step, col, 21.];
                let over = inside(r, p.mouse);
                p.d.fill(r, if over { 0xffffcf8b } else { 0xfff1d8a8 });
                if let Some(key) = self.icons[k] {
                    p.d.item(key, [x + 3., r[1] + 2.], 17.);
                }
                p.label([x + 23., r[1], col - 25., r[3]], &self.names[k], INK);
                p.hits.push((r, Action::Select(k)));
            }
            p.arm(x + col + 2., x + w - cw - 5., mid, g.done, MUTED);
            p.arrow(x + w - cw - 5., x + w - cw, mid, MUTED);
            self.focus_card(h, p, [x + w - cw, mid - 35., cw, 70.], i);
        }
    }

    fn tree_note(&self, h: &dyn ClientHost, p: &mut Page, r: Rect, n: &Node, pos: usize) {
        let [x, y, w, height] = r;
        let i = n.routes[pos];
        let g = self.guides[i];
        let a = x + 9.;
        p.d.fill(r, 0xfff5dfb6);
        p.d.fill([x, y, w, 1.], RULE);
        let width = w - 18.;
        let turns = n.routes.len() > 1;
        let label = tr(h, if g.done { "tree.method" } else { state(g) });
        let bw = p.d.text_width(&label) + 8.;
        let tag = [a, y + 5., bw, 12.];
        p.d.fill(tag, if g.done { GREEN } else { OCHRE });
        p.middle(tag, &label, LIGHT);
        p.label(
            [
                a + bw + 5.,
                y + 4.,
                width - bw - 5. - if turns { 77. } else { 0. },
                14.,
            ],
            &self.guide_title(h, g),
            INK,
        );
        p.arrows(x + w - 81., y + 4., 72., pos, n.routes.len());
        let note = if g.done {
            tr(h, &format!("{}.note", n.skill.title()))
        } else {
            self.guide_text(h, g, "hint")
        };
        p.paragraph([a, y + 21., width, height - 45.], &note);
        let bw = (width * 0.4).floor().min(83.);
        p.button(
            [a, y + height - 22., bw, 16.],
            &tr(h, if g.done { "review" } else { "tree.read" }),
            Action::Guide(i),
            true,
        );
        let mut room = width - bw - 4.;
        if g.done
            && let Some(&next) = n.routes.get(n.learned)
        {
            let label = tr(h, "tree.more").replace("%s", &(n.routes.len() - n.learned).to_string());
            let size = (p.d.text_width(&label) + 10.).min(room * 0.52);
            p.button(
                [x + w - 9. - size, y + height - 22., size, 16.],
                &label,
                Action::Guide(next),
                false,
            );
            room -= size + 4.;
        }
        if g.done
            && let Some(k) = self.mark(g)
        {
            p.button(
                [a + bw + 4., y + height - 22., room.min(99.), 16.],
                &self.names[k],
                Action::Select(k),
                false,
            );
        }
    }
}

// Center the cards and their shared connection below the column headings.
fn midline(y: f32, height: f32) -> f32 {
    y + ((height + 18.) / 2.).floor()
}

pub(super) fn state(g: Guide) -> &'static str {
    if g.done {
        "master"
    } else if g.ready {
        "tree.ready"
    } else {
        "clue"
    }
}

impl Page<'_> {
    pub(super) fn label(&mut self, [x, y, w, h]: Rect, s: &str, color: u32) {
        let width = self.d.text_width(s).max(1.);
        let scale = (w / width).min(h / 8.).clamp(0.82, 1.);
        let line = self.fit(s, w / scale);
        self.d.text_scaled(
            &line,
            [x, y + ((h - 8. * scale) / 2.).floor()],
            color,
            false,
            scale,
        );
    }

    fn heading(&mut self, r: Rect, text: &str) {
        self.middle(r, text, MUTED);
        self.d.fill([r[0], r[1] + 16., r[2], 1.], RULE);
    }

    pub(super) fn arm(&mut self, x: f32, end: f32, y: f32, solid: bool, color: u32) {
        if solid {
            self.d.fill([x, y, end - x, 1.], color);
        } else {
            for at in (0..(end - x) as usize).step_by(4) {
                let u = x + at as f32;
                self.d.fill([u, y, (end - u).min(2.), 1.], color);
            }
        }
    }

    pub(super) fn arrow(&mut self, x: f32, end: f32, y: f32, color: u32) {
        self.d.fill([x, y, end - x, 1.], color);
        for n in 1..=3 {
            self.d.fill(
                [end - n as f32, y - n as f32 + 1., 1., (n * 2 - 1) as f32],
                color,
            );
        }
    }
}
