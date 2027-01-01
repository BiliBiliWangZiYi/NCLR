// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The game rules of a new world.
use super::{Ask, Frame, HEADING_TALL, LEAD, backed, done_or_back, heading, matches, scroll::Scroll, small_switch, title};
use crate::{
    kit::Rect,
    lang::{fill, game, tr},
    ui::{BODY, ERROR, MUTED, Ui, WHITE, click_sound, faded, inside},
};

const ROW: f32 = 22.0;
/// The categories in the original's order; others come after them.
const CATEGORIES: [&str; 7] = ["player", "mobs", "spawning", "drops", "updates", "chat", "misc"];
const LONGEST_SEARCH: usize = 48;
const LONGEST_NUMBER: usize = 11;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    Switch(bool),
    Number(i32),
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Switch(on) => on.fmt(f),
            Self::Number(number) => number.fmt(f),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub id: String,
    pub category: String,
    pub name: String,
    pub about: Option<String>,
    pub value: Value,
    pub default: Value,
    /// The least and the most a number may be.
    pub range: [i32; 2],
}

impl Rule {
    /// The value written so, if it can be one of this rule's.
    fn read(&self, text: &str) -> Option<Value> {
        let [least, most] = self.range;
        text.parse().ok().filter(|number| (least..=most).contains(number)).map(Value::Number)
    }
}

/// How many of them aren't as they are in any world.
pub fn changed(rules: &[Rule]) -> usize {
    rules.iter().filter(|rule| rule.value != rule.default).count()
}

fn is_number(text: &str) -> bool {
    text.strip_prefix('-').unwrap_or(text).bytes().all(|b| b.is_ascii_digit())
}

#[derive(Default)]
pub struct View {
    /// In the order they are shown in, with what was changed here.
    rules: Vec<Rule>,
    query: String,
    scroll: Scroll,
    editing: Option<Editing>,
}

/// The number that is typed, of the rule with this place.
struct Editing {
    rule: usize,
    text: String,
    /// Nothing was typed yet: what is typed takes the old number's place.
    fresh: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    /// The category of the rule there.
    Heading(usize),
    Rule(usize),
}

impl View {
    pub fn new(rules: &[Rule]) -> Self {
        let mut rules = rules.to_vec();
        let rank = |category: &str| {
            let name = category.strip_prefix("minecraft:").unwrap_or(category);
            CATEGORIES.iter().position(|c| *c == name).unwrap_or(CATEGORIES.len())
        };
        rules.sort_by(|a, b| (rank(&a.category), &a.category, &a.id).cmp(&(rank(&b.category), &b.category, &b.id)));
        Self { rules, ..Self::default() }
    }

    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        let mut last = None;
        for (i, rule) in self.rules.iter().enumerate() {
            if !matches(&format!("{} {}", rule.name, rule.id), &self.query) {
                continue;
            }
            if last != Some(&rule.category) {
                last = Some(&rule.category);
                rows.push(Row::Heading(i));
            }
            rows.push(Row::Rule(i));
        }
        rows
    }

    /// Whether what is typed can't be the rule's value.
    fn is_wrong(&self) -> bool {
        self.editing.as_ref().is_some_and(|e| self.rules[e.rule].read(&e.text).is_none())
    }

    pub fn draw(&mut self, ui: &mut Ui<'_>, frame: Frame, told: &[Rule], asks: &mut Vec<Ask>) {
        title(ui, frame, &game("selectWorld.gameRules"));
        if self.editing.is_some() && ["escape", "enter", "keypad.enter"].iter().any(|name| ui.key(name).is_some()) {
            self.editing = None;
            ui.stop_typing();
            ui.input().keys.clear();
        }
        // A press ends the typing; on another number it begins again.
        if !ui.is_typing() {
            self.editing = None;
        }
        let query = self.query.clone();
        ui.field([frame.left, frame.top(), frame.inner, 18.0], &tr("create.search_rules"), &mut self.query, LONGEST_SEARCH, frame.alpha);
        if self.query != query {
            self.editing = None;
        }
        let rows = self.rows();
        let area = frame.list(26.0);
        if rows.is_empty() {
            ui.text(&tr("create.no_rules"), [area[0] + 4.0, area[1] + 8.0], faded(MUTED, frame.alpha));
        }
        let heights: Vec<_> = rows
            .iter()
            .enumerate()
            .map(|(i, row)| match row {
                Row::Heading(_) if i > 0 => LEAD + HEADING_TALL,
                Row::Heading(_) => HEADING_TALL,
                Row::Rule(_) => ROW,
            })
            .collect();
        for shown in self.scroll.rows(ui, area, &heights, frame.alpha) {
            match rows[shown.index] {
                Row::Heading(i) => {
                    let name = game(&format!("gamerule.category.{}", self.rules[i].category.replace(':', ".")));
                    heading(ui, shown.rect, &name, frame.alpha);
                }
                Row::Rule(i) => self.rule(ui, i, shown.rect, shown.hovered, frame.alpha),
            }
        }
        ui.end_clip();
        if done_or_back(ui, frame, "gui.done", !self.is_wrong(), asks) {
            let before = |rule: &Rule| told.iter().find(|r| r.id == rule.id).map(|r| r.value);
            let changed = self.rules.iter().filter(|rule| before(rule) != Some(rule.value));
            asks.push(Ask::Rules(changed.map(|rule| (rule.id.clone(), rule.value)).collect()));
        }
    }

    fn rule(&mut self, ui: &mut Ui<'_>, i: usize, row @ [x, y, w, _]: Rect, hovered: bool, alpha: f32) {
        backed(ui, row, hovered, false, alpha);
        let rule = &mut self.rules[i];
        let edited = self.editing.as_ref().is_some_and(|e| e.rule == i);
        let is_default = rule.value == rule.default && !edited;
        let wide = if matches!(rule.value, Value::Switch(_)) { 24.0 } else { 46.0 };
        let reset = x + w - 14.0;
        let control = [reset - 4.0 - wide, y + 4.0, wide, 14.0];
        let name = ui.cut(&rule.name, control[0] - x - 8.0, "...");
        ui.text(&name, [x + 4.0, y + 7.0], faded(if is_default { BODY } else { WHITE }, alpha));
        if !is_default {
            let place = [reset - 2.0, y, 16.0, ROW];
            let lit = inside(place, ui.mouse) && hovered;
            ui.text("↺", [reset + 2.0, y + 7.0], faded(if lit { WHITE } else { MUTED }, alpha));
            if ui.clicked(place) {
                click_sound(ui.host);
                rule.value = rule.default;
                self.editing = None;
                return;
            }
        }
        match rule.value {
            Value::Switch(on) => {
                small_switch(ui, [control[0], control[1]], on, alpha);
                if ui.clicked([control[0] - 2.0, y, wide + 4.0, ROW]) {
                    click_sound(ui.host);
                    rule.value = Value::Switch(!on);
                }
            }
            Value::Number(number) => {
                if !edited && ui.clicked([control[0] - 2.0, y, wide + 4.0, ROW]) {
                    self.editing = Some(Editing { rule: i, text: number.to_string(), fresh: true });
                    ui.type_into(control);
                }
                self.number(ui, i, control, alpha);
            }
        }
        if hovered && !edited {
            let rule = &self.rules[i];
            let mut tip = vec![rule.name.clone()];
            tip.extend(rule.about.iter().flat_map(|about| ui.split(about, 150.0)));
            tip.push(rule.id.strip_prefix("minecraft:").unwrap_or(&rule.id).to_owned());
            tip.push(fill(&game("editGamerule.default"), &[&rule.default]));
            ui.tips(tip);
        }
    }

    fn number(&mut self, ui: &mut Ui<'_>, i: usize, control @ [x, y, w, h]: Rect, alpha: f32) {
        let rule = &mut self.rules[i];
        let Some(editing) = self.editing.as_mut().filter(|e| e.rule == i) else {
            ui.fill(control, faded(0xFF19_1919, alpha));
            ui.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], faded(0xFF10_1010, alpha));
            let text = ui.cut(&rule.value.to_string(), w - 6.0, "...");
            return ui.text(&text, [x + 4.0, y + 3.0], faded(WHITE, alpha));
        };
        // The list may have moved under it.
        ui.type_into(control);
        let types = !ui.input().typed.is_empty() || ui.key("backspace").is_some();
        let before = editing.text.clone();
        if types && std::mem::take(&mut editing.fresh) {
            editing.text.clear();
        }
        ui.field(control, "", &mut editing.text, LONGEST_NUMBER, alpha);
        if !is_number(&editing.text) {
            editing.text = before;
        }
        match rule.read(&editing.text) {
            Some(value) => rule.value = value,
            None => ui.outline(control, faded(ERROR, alpha)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(id: &str, category: &str, value: Value) -> Rule {
        Rule {
            id: format!("minecraft:{id}"),
            category: format!("minecraft:{category}"),
            name: id.replace('_', " "),
            about: None,
            value,
            default: Value::Number(3),
            range: [0, 100],
        }
    }

    #[test]
    fn rules_are_grouped_and_searched() {
        let given = [("b", "misc"), ("tick_speed", "updates"), ("keep_all", "player"), ("a", "misc"), ("own", "zzz")];
        let mut view = View::new(&given.map(|(id, category)| rule(id, category, Value::Number(3))));
        let ids: Vec<_> = view.rules.iter().map(|r| r.id.trim_start_matches("minecraft:")).collect();
        assert_eq!(ids, ["keep_all", "tick_speed", "a", "b", "own"]);
        assert_eq!(view.rows()[..3], [Row::Heading(0), Row::Rule(0), Row::Heading(1)]);
        assert_eq!(view.rows().len(), 9);
        view.query = "speed tick".into();
        assert_eq!(view.rows(), [Row::Heading(1), Row::Rule(1)]);
        view.query = "nothing".into();
        assert!(view.rows().is_empty());
    }

    #[test]
    fn numbers_stay_in_their_range() {
        let number = rule("n", "misc", Value::Number(3));
        assert_eq!(number.read("100"), Some(Value::Number(100)));
        for wrong in ["", "-", "101", "-1", "99999999999"] {
            assert_eq!(number.read(wrong), None, "{wrong}");
        }
        assert!(is_number("-") && is_number("-12") && !is_number("1-") && !is_number("x"));
        assert_eq!(changed(&[number, rule("m", "misc", Value::Switch(true))]), 1);
    }
}
