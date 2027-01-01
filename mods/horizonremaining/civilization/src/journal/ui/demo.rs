//! A client-only timeline. No world, player, or discovery state is mutated.
use super::*;
mod scene;
pub(crate) use scene::submit_preview;
mod recipes;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Lesson {
    Stone,
    Fire,
    Recipe(usize),
}
#[derive(Clone, Copy)]
pub(super) enum Control {
    Toggle,
    Replay,
    Skip(i32),
    Seek(usize),
    Exit,
    Orbit,
}
pub(super) struct Player {
    lesson: Lesson,
    allowed: Vec<usize>,
    stone: Option<StoneSample>,
    tinder: &'static str,
    time: u64,
    last: Option<u64>,
    paused: bool,
    yaw: f32,
    pitch: f32,
    dragging: bool,
}
const CUES: [u64; 5] = [0, 4000, 8000, 14000, 18000];
const END: u64 = CUES[4];
impl Player {
    pub(super) fn new(lesson: Lesson) -> Self {
        Self {
            lesson,
            allowed: Vec::new(),
            stone: None,
            tinder: crate::tinder::FLUFF,
            time: 0,
            last: None,
            paused: false,
            yaw: match lesson {
                Lesson::Recipe(i) if methods()[i].cooking() => 155.,
                _ => -24.,
            },
            pitch: 27.,
            dragging: false,
        }
    }
    fn tick(&mut self, now: u64) {
        if let Some(last) = self.last.replace(now)
            && !self.paused
        {
            self.time = (self.time + now.saturating_sub(last).min(200)).min(END);
            self.paused = self.time == END;
        }
    }
    fn step(&self) -> usize {
        CUES[1..4].partition_point(|&ms| ms <= self.time)
    }
    fn control(&mut self, c: Control) {
        self.last = None;
        match c {
            Control::Toggle if self.time < END => self.paused = !self.paused,
            Control::Toggle | Control::Replay => {
                self.time = 0;
                self.paused = false;
            }
            Control::Skip(d) => self.time = CUES[(self.step() as i32 + d).clamp(0, 3) as usize],
            Control::Seek(i) => self.time = CUES[i],
            Control::Orbit => self.dragging = true,
            Control::Exit => {}
        }
    }
    pub(super) fn draw(&mut self, h: &dyn ClientHost, p: &mut Page, [x, y, w, height]: Rect) {
        self.tick(h.millis());
        let t = |key: &str| tr(h, key);
        let step = self.step();
        let phase = (self.time - CUES[step]) as f32 / (CUES[step + 1] - CUES[step]) as f32;
        let key = self.lesson.key();
        let m = self.lesson.recipe();
        p.text(x + 9., y + 8., &t("demo"), LIGHT);
        p.middle(
            [x + 60., y + 4., w - 120., 15.],
            &t(self.lesson.title()),
            LIGHT,
        );
        let act = Action::Control;
        p.button(
            [x + w - 50., y + 4., 45., 15.],
            &t("back"),
            act(Control::Exit),
            false,
        );
        let bottom = y + height;
        let r = [x + 5., y + 27., w - 10., height - 98.];
        p.d.fill(r, 0xff203537);
        p.hits.push((r, act(Control::Orbit)));
        scene::draw(h, p, r, self, step, phase);
        p.text(
            x + 12.,
            y + 33.,
            &format!("{:02} / 04", step + 1),
            0xfff0cc87,
        );
        if let Some(method) = m {
            self.recipe_controls(h, p, r, method, step, phase);
        } else {
            let hint = t("orbit");
            p.text(
                x + w - 12. - p.d.text_width(&hint),
                y + 33.,
                &hint,
                0xffbdd3c5,
            );
        }
        let span = (w - 8.) / 4.;
        for i in 0..4 {
            let r = [x + 5. + span * i as f32, bottom - 70., span - 2., 8.];
            let line = [r[0], r[1] + 2., r[2], 4.];
            p.d.fill(line, if inside(r, p.mouse) { RUST } else { 0xffcfb489 });
            if i <= step {
                p.d.fill(
                    [
                        line[0],
                        line[1],
                        line[2] * if i == step { phase } else { 1. },
                        4.,
                    ],
                    GREEN,
                );
            }
            p.hits.push((r, act(Control::Seek(i))));
        }
        let ids = match self.lesson {
            Lesson::Recipe(i) => recipes::icons(&methods()[i]),
            Lesson::Stone => {
                let stone = self.stone.as_ref().unwrap();
                let result = stone.method.outputs[0].ids[0].as_str();
                [
                    stone.method.inputs[0].ids[0].as_str(),
                    result,
                    stone.hammer,
                    result,
                ]
            }
            Lesson::Fire => [
                "civilization:hearth",
                "civilization:fireboard",
                "civilization:fire_bow",
                self.tinder,
            ],
        };
        if let Some(item) = icon(h, ids[step]) {
            p.d.item(item, [x + 9., bottom - 59.], 22.);
        }
        let caption = if step == 3 && m.is_some_and(|m| m.inputs[0].has("civilization:pine_cone")) {
            t("demo.cone")
        } else {
            let mut line = t(&format!("demo.{key}.{step}"));
            if let Some(sample) = &self.stone {
                line = line
                    .replace("{raw}", &recipes::title(h, ids[0]))
                    .replace("{hammer}", &recipes::title(h, ids[2]))
                    .replace("{result}", &recipes::title(h, ids[3]))
                    .replace("%s", &sample.method.amount.to_string());
            } else if self.lesson == Lesson::Fire {
                line = line.replace("{tinder}", &recipes::title(h, self.tinder));
            }
            line.replace("%s", &m.map_or(0, |m| m.amount).to_string())
        };
        p.paragraph([x + 38., bottom - 58., w - 47., 30.], &caption);
        let bw = ((w - 22.) / 4.).floor();
        for (i, (label, control)) in [
            ("prev", Control::Skip(-1)),
            (
                if self.paused && self.time < END {
                    "resume"
                } else if self.time == END {
                    "replay"
                } else {
                    "pause"
                },
                Control::Toggle,
            ),
            ("next", Control::Skip(1)),
            ("restart", Control::Replay),
        ]
        .into_iter()
        .enumerate()
        {
            p.button(
                [x + 5. + (bw + 4.) * i as f32, bottom - 23., bw, 17.],
                &t(label),
                act(control),
                i == 1,
            )
        }
    }
}
impl Lesson {
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Stone => "knap",
            Self::Fire => "drill",
            Self::Recipe(i) if methods()[i].cooking() => "cook",
            Self::Recipe(_) => "demo.harden",
        }
    }
}

struct StoneSample {
    method: &'static Method,
    hammer: &'static str,
    material: &'static str,
}
impl Journal {
    pub(super) fn use_nest(&self) -> bool {
        self.nav.tab != Tab::All
            && self.book.has(crate::hearth::NEST)
            && !self.book.has(crate::tinder::FLUFF)
    }
    fn stone_sample(&self) -> Option<StoneSample> {
        let (focused, exact) = if self.nav.tab == Tab::Clues {
            let recipe = self.guides.get(self.nav.guide)?.recipe();
            (
                recipe.map(|m| m.inputs[0].ids[0].as_str()),
                recipe.filter(|_| self.nav.expanded),
            )
        } else {
            (
                self.selected.map(|i| entries()[i].id.as_str()),
                self.choices().get(self.method).copied(),
            )
        };
        // Keep the generic demonstration on a flake until the player chooses
        // a particular shape in a full answer or revisits a proven method.
        let method = exact.filter(|m| m.action == "hits").or_else(|| {
            methods()
                .iter()
                .filter(|m| m.action == "hits" && m.outputs[0].ids[0].ends_with("_flake"))
                .min_by_key(|m| {
                    let raw = m.inputs[0].ids[0].as_str();
                    (Some(raw) != focused, !self.book.has(raw))
                })
        })?;
        let group = &method.inputs[1];
        let hammer = if self.nav.tab != Tab::Clues && exact.is_some_and(|m| m.action == "hits") {
            self.alternatives[1]
        } else {
            focused
                .and_then(|id| group.ids.iter().position(|v| v == id))
                .unwrap_or_else(|| self.preferred(group))
        };
        Some(StoneSample {
            method,
            hammer: &group.ids[hammer],
            material: crate::knapping::material_name(&method.inputs[0].ids[0])?,
        })
    }
    pub(super) fn guide_lesson(&self, g: Guide, full: bool) -> Option<Lesson> {
        if full && g.topic == "start" {
            return Some(Lesson::Stone);
        }
        let m = g.recipe()?;
        match m.action {
            "hits" if full || self.book.can_knap() => Some(Lesson::Stone),
            "drill" if full || self.book.can_drill() => Some(Lesson::Fire),
            _ if m.hearth_demo() && (self.book.can_demo(m) || (full && !m.cooking())) => {
                g.method.map(Lesson::Recipe)
            }
            _ => None,
        }
    }
    fn recipe_visible(&self, m: &Method) -> bool {
        self.nav.tab == Tab::All || self.book.can_demo(m)
    }
    pub(super) fn lessons(&self) -> Vec<Lesson> {
        let Some(i) = self.selected else {
            return vec![];
        };
        let id = &entries()[i].id;
        let mut out = vec![];
        let all = self.nav.tab == Tab::All;
        let fire_item = id == HEARTH
            || (!all
                && matches!(
                    id.as_str(),
                    "civilization:fireboard" | "civilization:fire_bow"
                ));
        if fire_item && (all || self.book.can_drill()) {
            out.push(Lesson::Fire);
        }
        let current = self.choices().get(self.method).copied();
        for cooking in [true, false] {
            let group = methods().iter().enumerate().filter(|(_, m)| {
                m.hearth_demo()
                    && m.cooking() == cooking
                    && self.recipe_visible(m)
                    && (id == HEARTH || (!all && (m.related(id, true) || m.related(id, false))))
            });
            if let Some((i, _)) =
                group.min_by_key(|(_, m)| !current.is_some_and(|c| std::ptr::eq(*m, c)))
            {
                out.push(Lesson::Recipe(i));
            }
        }
        if (all || self.book.can_knap())
            && methods()
                .iter()
                .any(|m| m.action == "hits" && m.related(id, true))
        {
            out.push(Lesson::Stone);
        }
        out
    }
    pub(super) fn play(&mut self, lesson: Lesson) {
        // Freeze the allowed ingredient list for this preview. Navigation inside
        // the scene must obey the same rules as opening it from the journal.

        let permitted = if let Some(view) = &self.player {
            matches!(lesson,Lesson::Recipe(i) if view.allowed.contains(&i))
        } else if self.nav.tab == Tab::Clues {
            self.guides
                .get(self.nav.guide)
                .is_some_and(|&g| self.guide_lesson(g, self.nav.expanded) == Some(lesson))
        } else {
            self.lessons().contains(&lesson)
        };
        if permitted {
            let mut player = Player::new(lesson);
            if lesson.recipe().is_some_and(Method::cooking) {
                player.allowed = if let Some(view) = &self.player {
                    view.allowed.clone()
                } else {
                    methods()
                        .iter()
                        .enumerate()
                        .filter(|(_, m)| m.cooking() && self.recipe_visible(m))
                        .map(|(i, _)| i)
                        .collect()
                };
            }
            if lesson == Lesson::Stone {
                player.stone = self.stone_sample();
                if player.stone.is_none() {
                    return;
                }
            }
            if self.use_nest() {
                player.tinder = crate::hearth::NEST;
            }
            self.player = Some(player);
        }
    }
    pub(super) fn control(&mut self, c: Control) {
        if matches!(c, Control::Exit) {
            self.player = None;
        } else if let Some(player) = &mut self.player {
            player.control(c);
        }
    }
    pub(super) fn demo_key(&mut self, key: &str) {
        let c = match key {
            "space" => Control::Toggle,
            "left" => Control::Skip(-1),
            "right" => Control::Skip(1),
            "r" => Control::Replay,
            "escape" | "backspace" | "j" | "e" => Control::Exit,
            _ => return,
        };
        self.apply(Action::Control(c), false)
    }
}
impl Player {
    pub(super) fn drag(&mut self, [dx, dy]: [f32; 2]) {
        if self.dragging {
            self.yaw = (self.yaw + dx * 0.9) % 360.;
            self.pitch = (self.pitch + dy * 0.5).clamp(12., 60.);
        }
    }

    pub(super) fn release(&mut self) {
        self.dragging = false;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pause_seek_finish_replay() {
        let mut p = Player::new(Lesson::Stone);
        p.tick(12);
        p.tick(112);
        p.control(Control::Toggle);
        p.tick(5000);
        p.tick(6000);
        assert_eq!(p.time, 100);
        p.control(Control::Skip(1));
        assert_eq!(p.time, CUES[1]);
        p.control(Control::Seek(3));
        p.control(Control::Toggle);
        for i in 0..=40 {
            p.tick(i * 100);
        }
        assert!(p.paused && p.time == END);
        p.control(Control::Toggle);
        assert!(!p.paused && p.time == 0);
    }
}

#[cfg(test)]
mod discovery_tests {
    use super::*;
    fn journal(ids: &[&str]) -> Journal {
        let mut j = Journal::default();
        for &id in ids {
            j.book.records.insert(id.to_owned(), 1);
        }
        j.show();
        j
    }

    #[test]
    fn previews_take_the_actual_stones_and_tinder() {
        let hammer = "civilization:quartzite_pebble";
        let mut j = journal(&["civilization:obsidian_shard", hammer]);
        j.select(index(hammer), true);
        j.play(Lesson::Stone);
        let sample = j.player.as_ref().unwrap().stone.as_ref().unwrap();
        assert_eq!(sample.material, "obsidian");
        assert_eq!(sample.hammer, hammer);
        assert!(sample.method.outputs[0].has("civilization:obsidian_flake"));
        let mut j = journal(&[
            HEARTH,
            "civilization:fireboard",
            "civilization:fire_bow",
            crate::hearth::NEST,
        ]);
        j.select(index(HEARTH), false);
        j.play(Lesson::Fire);
        assert_eq!(j.player.as_ref().unwrap().tinder, crate::hearth::NEST);
    }

    #[test]
    fn a_shape_answer_and_its_review_use_the_actual_blank_and_hit_count() {
        let raw = "civilization:basalt_chunk";
        let flake = "civilization:basalt_flake";
        let blank = "civilization:basalt_axe_head";
        let mut j = journal(&[raw]);
        for learned in [false, true] {
            j.book
                .records
                .insert(if learned { blank } else { flake }.into(), 2);
            j.show();
            let i = j.guides.iter().position(|g| g.topic == "shape").unwrap();
            j.read_guide(i);
            if !learned {
                assert!(j.stone_sample().unwrap().method.outputs[0].has(flake));
                j.apply(Action::Answer, false);
            }
            j.play(Lesson::Stone);
            let sample = j.player.as_ref().unwrap().stone.as_ref().unwrap();
            assert!(sample.method.outputs[0].has(blank));
            assert_eq!(sample.method.amount, 5);
            assert!(crate::knapping::visual_stage(4, 5) < 4);
            j.demo_key("escape");
        }
    }

    #[test]
    fn cooked_food_switcher_never_introduces_a_new_tool_or_food() {
        let mut j = journal(&[HEARTH, crate::hearth::cooking::SPIT, "minecraft:porkchop"]);
        j.select(index(HEARTH), false);
        let lesson = j.lessons()[0];
        j.play(lesson);
        let view = j.player.as_ref().unwrap();
        assert_eq!(view.allowed.len(), 1);
        assert!(view.lesson.recipe().unwrap().inputs[0].has("minecraft:porkchop"));
        assert_eq!(view.lesson.key(), "spit");
        for (i, m) in methods().iter().enumerate().filter(|(_, m)| m.cooking()) {
            j.apply(Action::Demo(Lesson::Recipe(i)), false);
            assert!(j.player.as_ref().unwrap().lesson == lesson, "{}", m.action);
        }
        j.demo_key("escape");
        j.book
            .records
            .insert(crate::hearth::cooking::STONE.into(), 1);
        j.play(lesson);
        let view = j.player.as_ref().unwrap();
        assert_eq!(view.allowed.len(), 2);
        assert!(
            view.allowed
                .iter()
                .all(|&i| methods()[i].inputs[0].has("minecraft:porkchop"))
        );
    }
}
