use super::*;
use crate::lang::{number, resolve};

impl Lesson {
    pub(super) fn recipe(self) -> Option<&'static Method> {
        match self {
            Self::Recipe(i) => Some(&methods()[i]),
            _ => None,
        }
    }
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Stone => "knap",
            Self::Fire => "drill",
            Self::Recipe(i) => methods()[i].action,
        }
    }
}
pub(super) fn icons(m: &Method) -> [&str; 4] {
    let raw = m.inputs[0].ids[0].as_str();
    let result = m.outputs[0].ids[0].as_str();
    let tool = m.inputs.last().unwrap().ids[0].as_str();
    if m.cooking() {
        [tool, raw, "civilization:hearth", result]
    } else {
        [raw, tool, tool, result]
    }
}

pub(super) fn title(h: &dyn ClientHost, id: &str) -> String {
    icon(h, id)
        .map(|item| h.hover_name(&ItemStack::of(item)))
        .unwrap_or_default()
}
fn item(p: &mut Page, h: &dyn ClientHost, id: &str, x: f32, y: f32, size: f32) {
    if let Some(k) = icon(h, id) {
        p.d.item(k, [x, y], size);
    }
}

impl Player {
    pub(super) fn recipe_controls(
        &self,
        h: &dyn ClientHost,
        p: &mut Page,
        [x, y, w, height]: Rect,
        m: &Method,
        step: usize,
        phase: f32,
    ) {
        let raw = &m.inputs[0].ids[0];
        let result = &m.outputs[0];
        if m.cooking() {
            let mut hover = None;
            for (n, (i, other)) in methods()
                .iter()
                .enumerate()
                .filter(|(i, r)| r.action == m.action && self.allowed.contains(i))
                .enumerate()
            {
                let id = &other.inputs[0].ids[0];
                let dx = x + w - 4. - (3 - n % 3) as f32 * 22.;
                let dy = y + 20. + (n / 3) as f32 * 22.;
                let r = [dx, dy, 20., 20.];
                let hot = inside(r, p.mouse);
                if hot {
                    hover = Some(id);
                }
                p.d.fill(
                    r,
                    if hot {
                        0xffeead65
                    } else if self.lesson == Lesson::Recipe(i) {
                        0xffffdb90
                    } else {
                        0xff415655
                    },
                );
                item(p, h, id, dx + 2., dy + 2., 16.);
                p.hits.push((r, Action::Demo(Lesson::Recipe(i))));
            }
            let name = title(h, hover.unwrap_or(raw));
            let label = p.fit(&name, w * 0.39);
            p.text(x + w - 7. - p.d.text_width(&label), y + 6., &label, LIGHT);
            let mut i = 0;
            for action in ["ash", "spit", "plate"] {
                let Some(&recipe) = self
                    .allowed
                    .iter()
                    .filter(|&&r| methods()[r].action == action)
                    .min_by_key(|&&r| !methods()[r].inputs[0].has(raw))
                else {
                    continue;
                };
                let lesson = Lesson::Recipe(recipe);
                p.button(
                    [x + 6., y + 20. + i as f32 * 19., 58., 17.],
                    &tr(h, &format!("demo.{action}")),
                    Action::Demo(lesson),
                    m.action == action,
                );
                i += 1;
            }
            let t = crate::hearth::cooking::preview_progress(step, phase);
            let timer = mod_api::Text::translate(
                "journal.civilization.demo.timer",
                vec![number((m.amount as f32 * t) as u32), number(m.amount)],
            );
            p.text(x + 7., y + 84., &resolve(h, timer), LIGHT);
            p.d.fill([x + 7., y + 96., 55., 3.], 0xff466062);
            p.d.fill([x + 7., y + 96., 55. * t, 3.], 0xffefad50);
        } else {
            for (i, input) in m.inputs.iter().enumerate() {
                let y = y + 24. + 29. * i as f32;
                item(p, h, &input.ids[0], x + 8., y, 21.);
                p.text(
                    x + 32.,
                    y + 6.,
                    &p.fit(&title(h, &input.ids[0]), w * 0.27),
                    LIGHT,
                );
            }
        }
        let output = if m.outputs.len() > 1 {
            format!(
                "{} + {}",
                title(h, &result.ids[0]),
                title(h, &m.outputs[1].ids[0])
            )
        } else if result.count > 1 {
            format!("{} x{}", title(h, &result.ids[0]), result.count)
        } else {
            title(h, &result.ids[0])
        };
        item(p, h, &result.ids[0], x + 6., y + height - 22., 18.);
        p.text(
            x + 27.,
            y + height - 16.,
            &p.fit(&output, w * 0.36),
            0xffffd689,
        );
        let hint = tr(h, "orbit");
        p.text(
            x + w - 7. - p.d.text_width(&hint),
            y + height - 16.,
            &hint,
            0xffbdd3c5,
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hearth_links_preserve_the_recipe_and_return_to_the_same_page() {
        let mut j = Journal::test_catalog();
        let mut counts = [0; 4];
        let translations = ["zh_cn", "en_us"].map(|lang| {
            let path = format!("assets/civilization/lang/{lang}.json");
            mod_api::serde_json::from_slice::<mod_api::serde_json::Value>(
                &std::fs::read(path).unwrap(),
            )
            .unwrap()
        });
        for (i, m) in methods()
            .iter()
            .enumerate()
            .filter(|(_, m)| m.hearth_demo())
        {
            counts[match m.action {
                "ash" => 0,
                "spit" => 1,
                "plate" => 2,
                _ => 3,
            }] += 1;
            let fire = index("civilization:hearth");
            j.select(fire, true);
            let page = j
                .choices()
                .iter()
                .position(|v| std::ptr::eq(*v, m))
                .unwrap();
            j.turn(page as isize);
            let links = j.lessons();
            assert_eq!(
                links.iter().map(|l| l.title()).collect::<Vec<_>>(),
                ["drill", "cook", "demo.harden"]
            );
            let lesson = links[if m.cooking() { 1 } else { 2 }];
            assert!(lesson == Lesson::Recipe(i));
            j.apply(Action::Demo(lesson), false);
            j.demo_key("right");
            j.demo_key("escape");
            assert_eq!((j.selected, j.uses, j.method), (fire, true, page));
            for text in &translations {
                for step in 0..4 {
                    let label = format!("journal.civilization.demo.{}.{step}", lesson.key());
                    assert!(
                        text[&label].as_str().is_some_and(|s| !s.is_empty()),
                        "{label}"
                    );
                }
            }
        }
        assert_eq!(counts, [7, 8, 12, 1]);
        assert!(j.book.records.is_empty());
    }
    #[test]
    fn only_hearth_and_knapping_stones_have_links() {
        let mut j = Journal::test_catalog();
        assert!(j.lessons().is_empty());
        for (i, entry) in entries().iter().enumerate() {
            for uses in [false, true] {
                j.select(Some(i), uses);
                let links = j.lessons();
                match entry.name {
                    "hearth" => assert_eq!(links.len(), 3),
                    "flint" | "basalt_chunk" | "limestone_chunk" | "obsidian_shard"
                    | "quartzite_pebble" => assert!(links == [Lesson::Stone], "{}", entry.name),
                    _ => assert!(links.is_empty(), "{}", entry.name),
                }
            }
        }
    }

    #[test]
    fn inventory_crafts_use_the_grid() {
        let mut special = 0;
        for m in methods().iter().filter(|m| m.crafting()) {
            assert!(!m.hearth_demo());
            special += usize::from(m.action != "craft");
            let grid = m.grid();
            for (i, input) in m.inputs.iter().enumerate() {
                let counts: Vec<_> = grid
                    .iter()
                    .flatten()
                    .filter(|(group, _)| *group == i)
                    .map(|(_, n)| *n)
                    .collect();
                assert_eq!(counts.iter().sum::<u32>(), input.count);
                if m.action == "pack" && i == 1 {
                    assert_eq!(counts, [crate::hearth::bundling::STACK]);
                } else {
                    assert!(counts.iter().all(|n| *n == 1));
                }
            }
        }
        assert_eq!(special, 8 + crate::paleo::haft::HEADS.len());
    }
}
