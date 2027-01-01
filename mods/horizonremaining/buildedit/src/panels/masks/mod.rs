//! The tool mask: all tools change only the blocks it lets through. "Simple", "Blocks" and
//! "Script" are three views of one tree of conditions.
pub mod names;
mod script;
mod simple;
mod tree;

use crate::api::{BlockMask, Cx, Panel};
use crate::editor::form::{self, Hint};
use crate::editor::{presets, say, theme};
use crate::masks::{Node, words};
use crate::world::states::States;
use egui::{RichText, Ui};
pub use names::{picked, picking, stop_picking};
use std::sync::Arc;

/// Where a condition is: which one in its frame, in that frame's frame... `Not` and "Another
/// block" are no step of their own.
type Path = Vec<usize>;

#[derive(Clone, Copy, PartialEq, Debug)]
enum View {
    Simple,
    Blocks,
    Script,
}
pub struct Masks {
    view: View,
    /// Always a frame of conditions, see [`tidy`].
    root: Node,
    simple: simple::Simple,
    /// The text of the tree `simple` was made from; None if ticks cannot say it.
    ticked: Option<String>,
    text: String,
    error: Option<String>,
    on: bool,
    /// The tree behind [`Cx::mask`].
    given: Option<Arc<dyn BlockMask>>,
}
impl Default for Masks {
    fn default() -> Self {
        Self { view: View::Simple, root: Node::And(vec![]), simple: Default::default(), ticked: Some(String::new()), text: String::new(), error: None, on: false, given: None }
    }
}
/// A mask and the view (0 to 2) to show it in, for the tests of the whole editor.
#[cfg(test)]
pub static WANTED: std::sync::Mutex<Option<(usize, &'static str)>> = std::sync::Mutex::new(None);

/// What a card asks for.
enum Change {
    Remove(Path),
    /// Into a frame, at a place among its conditions.
    Add(Path, usize, Node),
    Move(Path, Path, usize),
    Copy(Path),
    /// Into a new frame of its own.
    Wrap(Path),
}
/// The conditions in a frame.
fn list(n: &mut Node) -> Option<&mut Vec<Node>> {
    match n {
        Node::Or(l) | Node::And(l) => Some(l),
        Node::Not(n) | Node::Offset(_, n) => list(n),
        _ => None,
    }
}
fn at<'a>(n: &'a mut Node, path: &[usize]) -> Option<&'a mut Node> {
    let Some((first, rest)) = path.split_first() else { return Some(n) };
    at(list(n)?.get_mut(*first)?, rest)
}
fn change(root: &mut Node, c: Change) {
    let put = |root: &mut Node, frame: &[usize], i: usize, n: Node| {
        if let Some(l) = at(root, frame).and_then(list) {
            l.insert(i.min(l.len()), n);
        }
    };
    let split = |p: &Path| p.split_last().map(|(i, frame)| (*i, frame.to_vec()));
    let take = |root: &mut Node, frame: &[usize], i: usize| at(root, frame).and_then(list).filter(|l| i < l.len()).map(|l| l.remove(i));
    match c {
        Change::Remove(p) => {
            if let Some((i, frame)) = split(&p) {
                take(root, &frame, i);
            }
        }
        Change::Add(frame, i, n) => put(root, &frame, i, n),
        Change::Copy(p) => {
            if let (Some((i, frame)), Some(n)) = (split(&p), at(root, &p).cloned()) {
                put(root, &frame, i + 1, n);
            }
        }
        Change::Wrap(p) => {
            if let Some(n) = at(root, &p) {
                *n = Node::And(vec![std::mem::replace(n, Node::Sky)]);
            }
        }
        Change::Move(from, mut to, mut i) => {
            let Some((last, frame)) = split(&from).filter(|_| !to.starts_with(&from)) else { return };
            let Some(n) = take(root, &frame, last) else { return };
            // What came after it has moved up.
            if to == frame && i > last {
                i -= 1;
            } else if to.len() > frame.len() && to.starts_with(&frame) && to[frame.len()] > last {
                to[frame.len()] -= 1;
            }
            put(root, &to, i, n);
        }
    }
}
/// Conditions without blocks and frames without conditions say nothing.
fn empty(n: &Node) -> bool {
    match n {
        Node::Or(l) | Node::And(l) => l.iter().all(empty),
        Node::Not(n) | Node::Offset(_, n) => empty(n),
        Node::Block(s) | Node::Above(s) | Node::Below(s) | Node::Neighbour(s) | Node::Adjacent(s) | Node::Near(_, s) => s.names.is_empty(),
        _ => false,
    }
}
/// The tree without them, and without frames round a single condition.
fn lean(n: &Node) -> Node {
    let frame = |l: &[Node], join: fn(Vec<Node>) -> Node| {
        let mut l: Vec<Node> = l.iter().filter(|n| !empty(n)).map(lean).collect();
        if l.len() == 1 { l.remove(0) } else { join(l) }
    };
    match n {
        Node::Or(l) => frame(l, Node::Or),
        Node::And(l) => frame(l, Node::And),
        Node::Not(n) => match lean(n) {
            Node::Not(n) => *n,
            n => Node::Not(Box::new(n)),
        },
        Node::Offset(by, n) => Node::Offset(*by, Box::new(lean(n))),
        n => n.clone(),
    }
}
/// The tree as cards show it: a frame at the root and in "Another block", nothing denied twice,
/// and heights turned round instead of denied.
fn tidy(root: &mut Node) {
    fn each(n: &mut Node) {
        if let Node::Not(inner) = n {
            each(inner);
            let new = match &mut **inner {
                Node::Not(n) => Some(std::mem::replace(&mut **n, Node::Sky)),
                Node::Y(how, y) => Some(Node::Y(how.turned(), *y)),
                _ => None,
            };
            if let Some(new) = new {
                *n = new;
            }
            return;
        }
        if let Node::Offset(_, inner) = n
            && !matches!(**inner, Node::Or(_) | Node::And(_))
        {
            **inner = Node::And(vec![std::mem::replace(&mut **inner, Node::Sky)]);
        }
        if let Some(l) = list(n) {
            l.iter_mut().for_each(each);
        }
    }
    each(root);
    let frame = |n: &Node| matches!(n, Node::Or(_) | Node::And(_));
    if !(frame(root) || matches!(&*root, Node::Not(n) if frame(n))) {
        *root = Node::And(vec![std::mem::replace(root, Node::Sky)]);
    }
}
impl Panel for Masks {
    fn id(&self) -> &'static str {
        "masks"
    }
    fn title(&self) -> &'static str {
        "Tool masks"
    }
    fn show(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        #[cfg(test)]
        if let Some((view, text)) = WANTED.lock().unwrap().take() {
            self.clear(cx);
            (self.view, self.text) = ([View::Simple, View::Blocks, View::Script][view], text.into());
            self.take(cx);
            self.on = true;
        }
        // Cleared from the menu.
        if self.given.is_some() && cx.mask.is_none() {
            (self.on, self.given) = (false, None);
        }
        let (before, was_empty) = (self.root.text(), empty(&self.root));
        self.head(ui, cx);
        ui.add_space(theme::GAP);
        form::across(ui, "Mask view", &mut self.view, &[(View::Simple, "Simple"), (View::Blocks, "Blocks"), (View::Script, "Script")], None);
        ui.add_space(theme::GAP);
        let mut read = self.views(ui, cx);
        ui.add_space(theme::GAP);
        if let Some(v) = presets::row(ui, "tool_masks", &serde_json::Value::String(self.text.clone())) {
            self.text = v.as_str().unwrap_or_default().to_owned();
            read = true;
        }
        if read {
            self.take(cx);
        }
        self.written(&before, was_empty, read);
        let now = self.root.text();
        if self.on && !empty(&self.root) {
            if self.given.is_none() || now != before {
                let m: Arc<dyn BlockMask> = Arc::new(lean(&self.root).quick());
                self.given = Some(m.clone());
                *cx.mask = Some(m);
            }
        } else if self.given.take().is_some() {
            *cx.mask = None;
        }
    }
}
impl Masks {
    /// A mask that is a part of something else, not the tools' own.
    pub fn of(text: &str, states: &Arc<States>) -> Self {
        let mut s = Self { text: text.into(), ..Self::default() };
        s.parse(states);
        if simple::Simple::read(&lean(&s.root)).is_none() {
            s.view = View::Blocks;
        }
        s
    }
    /// What it takes, as text; empty for every block.
    pub fn text(&self) -> String {
        if empty(&self.root) { String::new() } else { lean(&self.root).text() }
    }
    /// The three views alone.
    pub fn edit(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        let (before, was_empty) = (self.root.text(), empty(&self.root));
        form::across(ui, "Mask view", &mut self.view, &[(View::Simple, "Simple"), (View::Blocks, "Blocks"), (View::Script, "Script")], None);
        ui.add_space(theme::GAP);
        let read = self.views(ui, cx);
        if read {
            self.take(cx);
        }
        self.written(&before, was_empty, read);
    }
    /// The text of a tree that has changed.
    fn written(&mut self, before: &str, was_empty: bool, read: bool) {
        if self.root.text() != before {
            if !read {
                self.text = self.text();
                self.error = None;
            }
            // The first condition switches the mask on.
            self.on |= was_empty || read;
        }
    }
    /// The view that is chosen; true if the text is to be read.
    fn views(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) -> bool {
        let mut read = false;
        match self.view {
            View::Simple => self.ticks(ui, cx),
            View::Blocks => {
                if let Some(c) = tree::show(ui, cx, &mut self.root) {
                    change(&mut self.root, c);
                    tidy(&mut self.root);
                }
            }
            View::Script => read = script::show(ui, cx, &mut self.text, self.error.as_deref(), &mut self.root),
        }
        read
    }
    /// On or off, "Clear", and what the mask does in words.
    fn head(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        let none = empty(&self.root);
        ui.horizontal(|ui| {
            let mut on = self.on && !none;
            let name = if none { "No mask yet" } else if on { "Mask is on" } else { "Mask is off" };
            ui.add_enabled_ui(!none, |ui| {
                if form::check(ui, &mut on, name).hint("Off: tools change every block again, and the mask stays here for later.").changed() {
                    self.on = on;
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(!none || !self.text.is_empty(), egui::Button::new("Clear")).hint("Takes all conditions away, so that tools change every block.").clicked() {
                    self.clear(cx);
                    say("Mask cleared: tools change every block");
                }
            });
        });
        let t = theme::now();
        egui::Frame::new().fill(t.deep).corner_radius(5).inner_margin(egui::Margin::symmetric(10, 7)).show(ui, |ui| {
            ui.set_width(form::room(ui));
            let live = self.on && !none;
            let said = words::tell(&lean(&self.root), cx.states);
            let said = if live || none { said } else { format!("Off. When on: {}{}", said[..1].to_lowercase(), &said[1..]) };
            ui.add(egui::Label::new(RichText::new(said).color(if live { t.text } else { t.weak })).wrap());
        });
    }
    fn clear(&mut self, cx: &mut Cx<'_>) {
        *self = Self { view: self.view, ..Self::default() };
        *cx.mask = None;
    }
    fn ticks(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        let now = if empty(&self.root) { String::new() } else { lean(&self.root).text() };
        if self.ticked.as_ref() != Some(&now) {
            let Some(s) = simple::Simple::read(&lean(&self.root)) else {
                self.ticked = None;
                form::note(ui, "This mask says more than Simple can show. It keeps working as it is.");
                ui.horizontal(|ui| {
                    if form::quiet(ui, "Show in Blocks").hint("Shows all conditions, to change them there.").clicked() {
                        self.view = View::Blocks;
                    }
                    if form::quiet(ui, "Start over").hint("Takes this mask away and starts an empty one.").clicked() {
                        self.clear(cx);
                    }
                });
                return;
            };
            self.simple = s;
        }
        let before = self.simple.clone();
        if let Some(why) = self.simple.clash(cx.states) {
            form::problem(ui, why);
        }
        self.simple.show(ui, cx);
        if self.simple != before {
            self.root = self.simple.node(cx.states);
        }
        self.ticked = Some(if empty(&self.root) { String::new() } else { lean(&self.root).text() });
    }
    /// The text's tree, if it can be read.
    fn take(&mut self, cx: &mut Cx<'_>) {
        self.parse(cx.states);
    }
    fn parse(&mut self, states: &Arc<States>) {
        if self.text.trim().is_empty() {
            (self.root, self.error) = (Node::And(vec![]), None);
            return;
        }
        match Node::parse(&self.text, states) {
            Ok(mut n) => {
                tidy(&mut n);
                (self.root, self.error) = (n, None);
            }
            Err(e) => self.error = Some(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::states::sample;
    fn of(text: &str) -> Node {
        let mut n = Node::parse(text, &Arc::new(sample())).unwrap();
        tidy(&mut n);
        n
    }
    #[test]
    fn cards_move_between_frames() {
        let mut r = of("sky, or{ surface, top }, !(wall | edge), y > 3");
        for (c, text) in [
            (Change::Move(vec![0], vec![1], 1), "and{ or{ surface, sky, top }, not{ or{ wall, edge } }, y > 3 }"),
            (Change::Move(vec![1, 0], vec![], 0), "and{ wall, or{ surface, sky, top }, not{ or{ edge } }, y > 3 }"),
            (Change::Move(vec![0], vec![], 2), "and{ or{ surface, sky, top }, wall, not{ or{ edge } }, y > 3 }"),
            // Never into itself.
            (Change::Move(vec![0], vec![0], 0), "and{ or{ surface, sky, top }, wall, not{ or{ edge } }, y > 3 }"),
            (Change::Copy(vec![0, 1]), "and{ or{ surface, sky, sky, top }, wall, not{ or{ edge } }, y > 3 }"),
            (Change::Wrap(vec![1]), "and{ or{ surface, sky, sky, top }, and{ wall }, not{ or{ edge } }, y > 3 }"),
            (Change::Remove(vec![2, 0]), "and{ or{ surface, sky, sky, top }, and{ wall }, not{ or{  } }, y > 3 }"),
            (Change::Add(vec![2], 9, Node::Selection), "and{ or{ surface, sky, sky, top }, and{ wall }, not{ or{ selection } }, y > 3 }"),
        ] {
            change(&mut r, c);
            assert_eq!(r.text(), text);
        }
        assert_eq!(lean(&r).text(), "and{ or{ surface, sky, sky, top }, wall, not{ selection }, y > 3 }");
    }
    #[test]
    fn trees_are_tidied_without_another_meaning() {
        assert_eq!(of("!!sky").text(), "and{ sky }");
        assert_eq!(of("!(y > 4)").text(), "and{ y <= 4 }");
        assert_eq!(of("offset(0, 1, 0){ sky }").text(), "and{ offset(0, 1, 0){ and{ sky } } }");
        assert_eq!(of("!(sky | wall)").text(), "not{ or{ sky, wall } }");
        assert_eq!(lean(&of("offset(0, 1, 0){ sky }")).text(), "offset(0, 1, 0){ sky }");
        assert!(empty(&of("block = ()")) && empty(&Node::Not(Box::new(Node::Or(vec![])))));
    }
}
