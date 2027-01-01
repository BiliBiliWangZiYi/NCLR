//! The defaults of a tool's settings: for the marks at sliders, for the double click, and for the
//! small arrow beside a name that sets one setting back.
//!
//! A tool made anew runs its options unseen: once as they are now, and once more for each setting
//! that isn't as at first, with that one set back. The control that reads differently then belongs
//! to it, and shows its default. So a setting only some modes have is found too.
use super::card::{self, Hint};
use super::theme;
use crate::editor::icons;
use egui::{Id, Rect, Sense, Ui, pos2, vec2};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// What a control says.
#[derive(Clone, PartialEq, Debug)]
pub enum Says {
    Numbers(Vec<f64>),
    Word(String),
}
#[derive(Default)]
struct Study {
    /// The settings at first.
    first: Value,
    /// Which settings differ, and all that are words: these decide which controls there are.
    of: Option<Vec<Value>>,
    defaults: HashMap<String, Says>,
}
thread_local! {
    static SCOPE: RefCell<String> = const { RefCell::new(String::new()) };
    /// What the controls said on this unseen run.
    static NOTES: RefCell<Option<HashMap<String, Says>>> = const { RefCell::new(None) };
    static STUDIES: RefCell<HashMap<String, Study>> = RefCell::new(HashMap::new());
    static RUNS: Cell<u64> = const { Cell::new(0) };
}
/// Settings in `add` belong to `name`; scopes lie in each other.
pub fn scope<R>(name: &str, add: impl FnOnce() -> R) -> R {
    let old = SCOPE.with_borrow_mut(|s| {
        let old = s.len();
        if old > 0 || !name.is_empty() {
            s.push('/');
            s.push_str(name);
        }
        old
    });
    let r = add();
    SCOPE.with_borrow_mut(|s| s.truncate(old));
    r
}
/// The scopes around what is drawn now, with `/` between them.
pub(super) fn scopes() -> String {
    SCOPE.with_borrow(Clone::clone)
}
pub fn learns() -> bool {
    NOTES.with_borrow(Option::is_some)
}
/// Whether defaults are known for what is drawn now.
pub fn knows() -> bool {
    SCOPE.with_borrow(|s| s.split('/').nth(1).is_some_and(|t| STUDIES.with_borrow(|a| a.contains_key(t))))
}
/// A control called `name` says `now`: its default, if that is another.
pub fn default(name: &str, now: impl FnOnce() -> Says) -> Option<Says> {
    let key = || SCOPE.with_borrow(|s| format!("{s}/{name}"));
    if learns() {
        let (key, now) = (key(), now());
        // Two of one name cannot be told apart.
        NOTES.with_borrow_mut(|n| n.iter_mut().for_each(|n| _ = n.entry(key.clone()).or_insert_with(|| now.clone())));
        return None;
    }
    let tool = SCOPE.with_borrow(|s| s.split('/').nth(1).map(str::to_owned))?;
    let known = STUDIES.with_borrow(|s| s.get(&tool)?.defaults.get(&key()).cloned())?;
    (known != now()).then_some(known)
}

/// The settings that differ, as ways into them.
fn differing(first: &Value, now: &Value, at: &str, out: &mut Vec<String>) {
    let name = |k: &str| format!("{at}/{}", k.replace('~', "~0").replace('/', "~1"));
    match (first, now) {
        (Value::Object(a), Value::Object(b)) => b.iter().for_each(|(k, v)| if let Some(f) = a.get(k) { differing(f, v, &name(k), out) }),
        // Of three numbers all are set back at once.
        _ if first != now => out.push(at.to_owned()),
        _ => {}
    }
}
fn words(v: &Value, out: &mut Vec<Value>) {
    match v {
        Value::Object(a) => a.values().for_each(|v| words(v, out)),
        Value::Array(a) => {
            out.push(a.len().into());
            a.iter().for_each(|v| words(v, out));
        }
        Value::Number(_) => {}
        v => out.push(v.clone()),
    }
}
/// The settings as at first, if `name` has been looked at.
pub fn first(name: &str) -> Option<Value> {
    STUDIES.with_borrow(|s| s.get(name).map(|s| s.first.clone()))
}
/// Learns the defaults of `name`, whose settings are `now`. `new` makes it as at first; `settings`,
/// `set` and `show` are its own.
pub fn study<T>(ui: &mut Ui, name: &str, now: &Value, new: impl FnOnce() -> Option<T>, settings: impl Fn(&T) -> Value, set: impl Fn(&mut T, &Value), mut show: impl FnMut(&mut T, &mut Ui)) {
    // One child each frame, whether there is something to learn or not: children count into the ids
    // of what follows, and a text field whose id changes loses the keys.
    let mut lab = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(-9000.0, -9000.0), vec2(260.0, 4000.0))).id_salt("lab").invisible().sizing_pass());
    let ui = &mut lab;
    let known = STUDIES.with_borrow_mut(|s| s.remove(name));
    let begins = known.is_none();
    let mut known = known.unwrap_or_default();
    let mut ways = Vec::new();
    differing(&known.first, now, "", &mut ways);
    let mut of: Vec<Value> = ways.iter().map(|w| w.as_str().into()).collect();
    words(now, &mut of);
    if known.of.as_ref() != Some(&of)
        && let Some(mut t) = new()
    {
        let mut run = |ui: &mut Ui, t: &mut T| {
            let n = RUNS.replace(RUNS.get() + 1);
            let mut unseen = ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect()).id_salt(("learn", name, n)));
            NOTES.set(Some(HashMap::new()));
            scope(name, || show(t, &mut unseen));
            NOTES.take().unwrap_or_default()
        };
        if begins {
            known.first = settings(&t);
            run(ui, &mut t);
            ways.clear();
            differing(&known.first, now, "", &mut ways);
            of = ways.iter().map(|w| w.as_str().into()).collect();
            words(now, &mut of);
        }
        known.defaults.clear();
        if !ways.is_empty() {
            set(&mut t, now);
            let said = run(ui, &mut t);
            for w in &ways {
                let mut back = now.clone();
                if let (Some(to), Some(v)) = (back.pointer_mut(w), known.first.pointer(w)) {
                    *to = v.clone();
                }
                set(&mut t, &back);
                for (key, v) in run(ui, &mut t) {
                    if said.get(&key).is_some_and(|s| *s != v) {
                        known.defaults.entry(key).or_insert(v);
                    }
                }
            }
        }
        known.of = Some(of);
    }
    STUDIES.with_borrow_mut(|s| s.insert(name.to_owned(), known));
}

/// The side of the small arrow, and how far it stands from the name.
const ARROW: f32 = 15.0;
/// Where it stands beside a name that ends at `name.right()`; never beyond `end`.
pub(super) fn beside(name: Rect, end: f32) -> Rect {
    let x = (name.right() + 4.0).min(end - ARROW - 1.0).max(name.left());
    Rect::from_min_size(pos2(x, name.center().y - ARROW / 2.0), vec2(ARROW, ARROW))
}
/// The arrow that sets a setting back; true when it was clicked. It covers nothing it lies on.
pub(super) fn arrow(ui: &mut Ui, id: Id, at: Rect, name: Rect, to: &str) -> bool {
    if !ui.is_enabled() {
        return false;
    }
    let r = ui.interact(at.expand(2.0), id.with("reset"), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Reset to {to}")));
    let t = theme::now();
    let live = r.hovered() || r.has_focus();
    if at.left() < name.right() {
        ui.painter().rect_filled(at.expand2(vec2(2.0, 1.0)), 3.0, if ui.layer_id().order == egui::Order::Background { t.panel } else { t.float });
    }
    icons::draw(ui.painter(), at, "reset", "", if live { egui::Color32::WHITE } else { t.weak });
    if r.contains_pointer() {
        card::cover(ui.ctx(), &r);
    }
    let r = r.explain(&format!("Reset to {to}"), "", "");
    r.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::form::{self, testing::Hand};
    use serde_json::json;

    #[derive(Clone)]
    struct Tool(Value);
    fn show(t: &mut Tool, ui: &mut Ui) {
        let (mut size, mut deep) = (t.0["size"].as_i64().unwrap(), t.0["deep"].as_i64().unwrap());
        let mut round = t.0["round"].as_bool().unwrap();
        form::slider(ui, &mut size, 0..=100, "Size");
        form::check(ui, &mut round, "Round");
        // Only there while it is round.
        if round {
            form::slider(ui, &mut deep, 0..=100, "Depth");
        }
        t.0 = json!({ "size": size, "deep": deep, "round": round });
    }
    #[test]
    fn each_control_finds_the_default_of_its_own_setting() {
        let first = json!({ "size": 5, "deep": 3, "round": false });
        let mut t = Tool(json!({ "size": 5, "deep": 80, "round": true }));
        let mut h = Hand::new();
        let mut at = |t: &mut Tool| {
            let mut out = Vec::new();
            h.frame(|ui| {
                let now = t.0.clone();
                study(ui, "a tool", &now, || Some(Tool(first.clone())), |t| t.0.clone(), |t, v| t.0 = v.clone(), show);
                scope("a tool", || out = ["Size", "Round", "Depth"].map(|n| default(n, || Says::Word("?".into()))).into());
                scope("a tool", || show(t, ui));
            });
            out
        };
        // Depth is only there while it is round, which it isn't at first.
        assert_eq!(at(&mut t), [None, Some(Says::Word("off".into())), Some(Says::Numbers(vec![3.0]))]);
        t.0 = json!({ "size": 9, "deep": 3, "round": true });
        assert_eq!(at(&mut t), [Some(Says::Numbers(vec![5.0])), Some(Says::Word("off".into())), None]);
        t.0 = first.clone();
        assert_eq!(at(&mut t), [None, None, None]);
    }
}
