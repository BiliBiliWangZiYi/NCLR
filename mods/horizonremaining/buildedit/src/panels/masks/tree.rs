//! "Blocks": the mask as cards in frames, put together by hand.
use super::{Change, Path, list, names, simple};
use crate::api::Cx;
use crate::editor::form::{self, Hint, Number};
use crate::editor::{icons, theme};
use crate::masks::{Compare, Node, Part, Set};
use crate::script::mask::Code;
use crate::world::states::States;
use egui::{Color32, CornerRadius, Frame, Id, Label, Margin, Rect, RichText, Sense, Stroke, Ui, vec2};
use std::sync::Arc;

/// A card on its way under the mouse.
#[derive(Clone)]
struct Moved(Path, String);
/// Where cards and frames lie, to find what a dragged one falls between.
#[derive(Default)]
struct Places {
    /// The cards directly in a frame: whose, which one, where.
    cards: Vec<(Path, usize, Rect)>,
    frames: Vec<(Path, Rect)>,
}
/// How the conditions of a frame go together.
#[derive(Clone, Copy, PartialEq)]
enum Join {
    All,
    Any,
    None,
    NotAll,
}
const JOINS: &[(Join, &str, &str)] = &[(Join::All, "All of these", "Every condition in the frame has to hold."), (Join::Any, "Any of these", "One of the conditions is enough."), (Join::None, "None of these", "No condition in the frame may hold."), (Join::NotAll, "Not all of these", "At least one of the conditions must not hold.")];
fn join(n: &Node) -> Option<Join> {
    match n {
        Node::And(_) => Some(Join::All),
        Node::Or(_) => Some(Join::Any),
        Node::Not(n) => match &**n {
            Node::Or(_) => Some(Join::None),
            Node::And(_) => Some(Join::NotAll),
            _ => None,
        },
        _ => None,
    }
}
fn joined(l: Vec<Node>, j: Join) -> Node {
    match j {
        Join::All => Node::And(l),
        Join::Any => Node::Or(l),
        Join::None => Node::Not(Box::new(Node::Or(l))),
        Join::NotAll => Node::Not(Box::new(Node::And(l))),
    }
}
/// A menu's entries: name, sentence, what is added.
type Entries = Vec<(&'static str, &'static str, Node)>;
/// What can be added, by kind; blocks start with the one in hand.
fn choices(states: &Arc<States>, active: u32) -> Vec<(&'static str, Entries)> {
    let id = states.of(active).map_or("minecraft:stone".into(), |b| b.id.clone());
    let Ok(s) = Set::new(vec![id], states) else { return vec![] };
    let water = Set::new(vec!["minecraft:water".into()], states).unwrap_or_else(|_| s.clone());
    let part = |p| Node::Part(p);
    vec![
        ("Block", vec![
            ("Block is", "The block itself is one of those you choose.", Node::Block(s.clone())),
            ("Block above is", "The block right above it is one of those you choose.", Node::Above(s.clone())),
            ("Block below is", "The block right below it is one of those you choose.", Node::Below(s.clone())),
        ]),
        ("Around it", vec![
            ("Touches", "One of its six neighbours is one of the blocks you choose.", Node::Neighbour(s.clone())),
            ("Beside it", "One of the four blocks at its sides, not above or below.", Node::Adjacent(s)),
            ("Nearby", "One of the blocks you choose is within some distance.", Node::Near(3, water)),
        ]),
        ("Place", vec![
            ("Height", "Its height in the world.", Node::Y(Compare::GreaterEqual, 64)),
            ("Can see the sky", "Nothing is above it up to the sky.", Node::Sky),
            ("In the selection", "It is one of the selected blocks.", Node::Selection),
            ("Random blocks", "A part of all blocks, drawn by lot.", Node::Random(50, 1)),
            ("Random patches", "Patches with soft, natural outlines.", Node::Patches(6, 40, 1)),
        ]),
        ("Shape", vec![
            ("On the surface", "It is solid, and air or water touches it.", Node::Surface),
            ("Top surface", "It is solid and open above.", part(Part::Top)),
            ("Wall", "It is solid and open to a side.", part(Part::Wall)),
            ("Underside", "It is solid and open below.", part(Part::Underside)),
            ("Edge", "It is solid, and two open sides meet at it.", part(Part::Edge)),
            ("Inner corner", "It is not solid and lies where a wall meets a floor or another wall.", part(Part::Nook)),
            ("Slope", "How steep the ground is there.", Node::Slope(Compare::GreaterEqual, 45)),
        ]),
        ("Group", vec![
            (JOINS[0].1, JOINS[0].2, joined(vec![], Join::All)),
            (JOINS[1].1, JOINS[1].2, joined(vec![], Join::Any)),
            (JOINS[2].1, JOINS[2].2, joined(vec![], Join::None)),
            ("Another block", "The conditions inside are asked of a block some steps away.", Node::Offset([0, -1, 0], Box::new(Node::And(vec![])))),
            ("Lua script", "A small program decides. See the Script tab for examples.", Node::Lua(Code::new(Code::FIRST, Default::default(), states))),
        ]),
    ]
}
fn title(n: &Node) -> String {
    match n {
        Node::Block(_) => "Block".into(),
        Node::Above(_) => "Block above".into(),
        Node::Below(_) => "Block below".into(),
        Node::Near(r, _) => format!("Within {r} blocks"),
        Node::Neighbour(_) => "Touches".into(),
        Node::Adjacent(_) => "Beside it".into(),
        Node::Y(..) => "Height is".into(),
        Node::Angle(..) | Node::Slope(..) => "Slope is".into(),
        Node::Selection => "In the selection".into(),
        Node::Sky => "Can see the sky".into(),
        Node::Surface => "On the surface".into(),
        Node::Part(Part::Top) => "Top surface".into(),
        Node::Part(Part::Wall) => "Wall".into(),
        Node::Part(Part::Underside) => "Underside".into(),
        Node::Part(Part::Edge) => "Edge".into(),
        Node::Part(Part::Nook) => "Inner corner".into(),
        Node::Random(..) => "Random blocks".into(),
        Node::Patches(..) => "Random patches".into(),
        Node::Lua(_) => "Lua script".into(),
        Node::Not(n) => title(n),
        n => join(n).and_then(|j| JOINS.iter().find(|a| a.0 == j)).map_or("Another block", |a| a.1).into(),
    }
}
/// The words for yes and no.
fn verbs(n: &Node) -> [&'static str; 2] {
    match n {
        Node::Block(_) | Node::Above(_) | Node::Below(_) | Node::Slope(..) | Node::Angle(..) => ["is", "is not"],
        Node::Offset(..) => ["is", "is not"],
        Node::Neighbour(_) | Node::Adjacent(_) | Node::Near(..) => ["any", "none"],
        _ => ["yes", "no"],
    }
}
fn width(ui: &Ui, text: &str) -> f32 {
    ui.painter().layout_no_wrap(text.to_owned(), theme::body(theme::BODY), Color32::WHITE).size().x
}
fn verb(ui: &mut Ui, n: &mut Node) {
    let mut so = !matches!(n, Node::Not(_));
    let words = verbs(if let Node::Not(n) = &*n { n } else { n });
    if form::across(ui, "Yes or no", &mut so, &[(true, words[0]), (false, words[1])], Some(verb_wide(ui, words))) {
        *n = match std::mem::replace(n, Node::Sky) {
            Node::Not(n) => *n,
            n => Node::Not(Box::new(n)),
        };
    }
}
fn verb_wide(ui: &Ui, words: [&str; 2]) -> f32 {
    2.0 * (width(ui, words[0]).max(width(ui, words[1])) + 14.0) + 4.0
}
/// What the grip and the buttons of a card's head take of its width.
const TOOLS: f32 = 2.0 * (theme::ROW + 4.0) + 32.0;
/// Whether yes and no have room behind the name.
fn beside(ui: &Ui, n: &Node, room: f32) -> bool {
    let words = verbs(if let Node::Not(n) = n { n } else { n });
    ui.painter().layout_no_wrap(title(n), theme::bold(theme::BODY), Color32::WHITE).size().x + verb_wide(ui, words) + 6.0 <= room
}
/// Heights, slopes and chance turn round by their own settings; only what a formula denies shows it.
fn turns(n: &Node) -> bool {
    !matches!(n, Node::Y(..) | Node::Slope(..) | Node::Random(..) | Node::Patches(..) | Node::Lua(_))
}
/// How far away "Another block" looks.
fn steps(n: &mut Node) -> Option<&mut [i32; 3]> {
    match n {
        Node::Offset(by, _) => Some(by),
        Node::Not(n) => steps(n),
        _ => None,
    }
}
fn compare(ui: &mut Ui, how: &mut Compare) {
    use Compare::*;
    let words = |c| match c {
        Less => "below",
        LessEqual => "at most",
        Equal => "exactly",
        NotEqual => "other than",
        GreaterEqual => "at least",
        Greater => "above",
    };
    let id = ui.scope_id().with("compare");
    ui.allocate_ui(vec2(88.0, theme::ROW), |ui| form::combo_box(ui, id, words(*how), |ui| {
        for c in [GreaterEqual, LessEqual, Greater, Less, Equal, NotEqual] {
            form::choice(ui, how, c, words(c));
        }
    }));
}
/// Whether a condition has something to set besides yes and no.
fn asks(n: &Node) -> bool {
    match n {
        Node::Not(n) => asks(n),
        n => !matches!(n, Node::Selection | Node::Sky | Node::Surface | Node::Part(_)),
    }
}
fn settings(ui: &mut Ui, cx: &mut Cx<'_>, n: &mut Node, own: Id) {
    match n {
        Node::Not(n) => settings(ui, cx, n, own),
        Node::Block(s) | Node::Above(s) | Node::Below(s) | Node::Neighbour(s) | Node::Adjacent(s) => blocks(ui, cx, s, own),
        Node::Near(r, s) => {
            blocks(ui, cx, s, own);
            ui.end_row();
            Number::new(r, 1..=16, "Distance").most(32.0).unit("blocks").bare(ui, own.with("within"), 104.0).hint("How far away such a block may be. Large numbers make tools slower.");
        }
        Node::Y(how, y) => {
            compare(ui, how);
            Number::new(y, -2032..=2031, "Height").hold().bare(ui, own.with("height"), 80.0);
            simple::here(ui, cx, y);
        }
        Node::Slope(how, a) => {
            compare(ui, how);
            Number::new(a, 0..=180, "Slope").hold().unit("°").bare(ui, own.with("slope"), 80.0).hint("0° is level ground, 45° rises one block with each block, 90° is a wall.");
        }
        Node::Angle(a, r) => {
            Number::new(a, 0.0..=180.0, "Slope").hold().unit("°").bare(ui, own.with("angle"), 80.0).hint("0° is level ground, 90° is a wall, 180° a ceiling.");
            ui.label("±");
            Number::new(r, 0.0..=180.0, "Range").hold().unit("°").bare(ui, own.with("range"), 80.0).hint("How far the slope may be off.");
        }
        Node::Random(part, seed) => {
            Number::new(part, 1..=99, "Share of blocks").hold().unit("%").bare(ui, own.with("part"), 84.0).hint("How many of all blocks are drawn.");
            simple::again(ui, seed);
        }
        Node::Patches(size, part, seed) => {
            Number::new(size, 1..=64, "Patch size").most(1e6).unit("wide").bare(ui, own.with("size"), 104.0).hint("About how many blocks one patch is wide.");
            Number::new(part, 1..=99, "Share covered").hold().unit("%").bare(ui, own.with("part"), 84.0).hint("How much of the area the patches cover together.");
            simple::again(ui, seed);
        }
        Node::Lua(c) => super::script::lua(ui, cx, own, c),
        _ => {}
    }
}
fn blocks(ui: &mut Ui, cx: &mut Cx<'_>, s: &mut Set, own: Id) {
    let mut l = s.names.clone();
    let exact = names::exact(&l);
    names::show(ui, cx, own, &mut l, exact, false);
    if l != s.names {
        match Set::new(l, cx.states) {
            Ok(new) => *s = new,
            Err(e) => crate::editor::say(e),
        }
    }
}

pub fn show(ui: &mut Ui, cx: &mut Cx<'_>, root: &mut Node) -> Option<Change> {
    let (mut out, mut places) = (None, Places::default());
    // Ids belong to the place in the tree.
    let start = ui.make_persistent_id("mask tree");
    ui.horizontal(|ui| {
        ui.label("Only where");
        head_join(ui, root, start);
    });
    let top = ui.cursor().min;
    inside(ui, cx, root, &Vec::new(), start, &mut out, &mut places);
    places.frames.insert(0, (Vec::new(), Rect::from_min_max(top, egui::pos2(top.x + form::room(ui), ui.min_rect().bottom()))));
    fall(ui, &places, &mut out);
    out
}
fn head_join(ui: &mut Ui, n: &mut Node, own: Id) {
    let Some(mut j) = join(n) else { return };
    let before = j;
    let shown = JOINS.iter().find(|a| a.0 == j).map_or("", |a| a.1).to_lowercase();
    form::combo_box(ui, own.with("join"), shown, |ui| {
        for (this, name, what) in JOINS.iter().filter(|a| a.0 != Join::NotAll || before == Join::NotAll) {
            form::choice(ui, &mut j, *this, *name).hint(what);
        }
    });
    if j != before
        && let Some(l) = list(n)
    {
        let l = std::mem::take(l);
        *n = joined(l, j);
    }
}
/// The cards of a frame and its "Add condition".
fn inside(ui: &mut Ui, cx: &mut Cx<'_>, n: &mut Node, path: &Path, start: Id, out: &mut Option<Change>, places: &mut Places) {
    let Some(l) = list(n) else { return };
    let count = l.len();
    for (i, c) in l.iter_mut().enumerate() {
        let p: Path = path.iter().copied().chain([i]).collect();
        let r = card(ui, cx, c, &p, count, start, out, places);
        places.cards.push((path.clone(), i, r));
    }
    let r = ui.add(egui::Button::new("+  Add condition").min_size(vec2(if path.is_empty() { form::room(ui) } else { 0.0 }, theme::TALL)));
    egui::Popup::menu(&r).show(|ui| {
        form::entries(ui);
        for (kind, all) in choices(cx.states, *cx.active) {
            form::sub(ui, kind, |ui| {
                form::entries(ui);
                for (name, what, new) in all {
                    if ui.button(name).hint(what).clicked() {
                        *out = Some(Change::Add(path.clone(), count, new));
                        ui.close();
                    }
                }
            });
        }
    });
}
#[allow(clippy::too_many_arguments)]
fn card(ui: &mut Ui, cx: &mut Cx<'_>, n: &mut Node, path: &Path, of: usize, start: Id, out: &mut Option<Change>, places: &mut Places) -> Rect {
    let (t, own) = (theme::now(), start.with(path));
    let (group, wide) = (list(n).is_some(), form::room(ui));
    let frame = if group { Frame::new().stroke(Stroke::new(1.0, t.track)).inner_margin(Margin { left: 7, right: 6, top: 4, bottom: 6 }) } else { Frame::new().fill(t.field).inner_margin(Margin { left: 7, right: 6, top: 4, bottom: 6 }) };
    let r = frame.corner_radius(CornerRadius::same(5)).show(ui, |ui| {
        ui.set_width((wide - if group { 15.0 } else { 13.0 }).max(40.0));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let (grip, _) = ui.allocate_exact_size(vec2(12.0, theme::ROW), Sense::hover());
            let g = ui.interact(grip.expand2(vec2(3.0, 0.0)), own.with("grip"), Sense::drag());
            icons::draw(ui.painter(), Rect::from_center_size(grip.center(), vec2(14.0, 14.0)), "grip", "", if g.hovered() || g.dragged() { t.text } else { t.weak });
            if g.drag_started() || g.dragged() {
                g.dnd_set_drag_payload(Moved(path.clone(), title(n)));
            }
            g.explain("Move", "", "Hold and drag to put this condition somewhere else, also into a frame.");
            let left = form::room(ui) - 2.0 * (theme::ROW + 4.0);
            if join(n).is_some() {
                ui.allocate_ui(vec2(left, theme::ROW), |ui| head_join(ui, n, own));
            } else {
                let beside = (group || !asks(n)) && beside(ui, n, left);
                ui.allocate_ui(vec2(left, theme::ROW), |ui| {
                    ui.add(Label::new(RichText::new(title(n)).font(theme::bold(theme::BODY)).color(t.text)).truncate().selectable(false));
                    if beside {
                        verb(ui, n);
                    }
                });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if form::small(ui, "close", "Remove", "Takes this condition out of the mask.").clicked() {
                    *out = Some(Change::Remove(path.clone()));
                }
                let more = form::small(ui, "more", "More", "Copies this condition, moves it or puts it into a frame.");
                egui::Popup::menu(&more).show(|ui| {
                    form::entries(ui);
                    let (last, frame) = (path[path.len() - 1], path[..path.len() - 1].to_vec());
                    if ui.button("Duplicate").clicked() {
                        *out = Some(Change::Copy(path.clone()));
                    }
                    if ui.add_enabled(last > 0, egui::Button::new("Move up")).clicked() {
                        *out = Some(Change::Move(path.clone(), frame.clone(), last - 1));
                    }
                    if ui.add_enabled(last + 1 < of, egui::Button::new("Move down")).clicked() {
                        *out = Some(Change::Move(path.clone(), frame, last + 2));
                    }
                    if ui.button("Put in a frame").clicked() {
                        *out = Some(Change::Wrap(path.clone()));
                    }
                });
            });
        });
        if let Some(by) = steps(n) {
            form::numbers(ui, "Steps", by, -64..=64, 1.0);
        } else if !group {
            let turns = asks(n) && turns(n) || !asks(n) && !beside(ui, n, form::room(ui) + 16.0 - TOOLS);
            if turns || asks(n) {
                simple::row(ui, |ui| {
                    if turns {
                        verb(ui, n);
                    }
                    settings(ui, cx, n, own);
                });
            }
        }
        if group {
            inside(ui, cx, n, path, start, out, places);
        }
    }).response.rect;
    if group {
        places.frames.push((path.clone(), r));
    }
    r
}
/// Shows where the dragged card would come to lie, and lays it there.
fn fall(ui: &Ui, places: &Places, out: &mut Option<Change>) {
    let ctx = ui.ctx();
    let (Some(m), Some(at)) = (egui::DragAndDrop::payload::<Moved>(ctx), ctx.pointer_latest_pos()) else { return };
    let t = theme::now();
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("buildedit mask carried")));
    let text = p.layout_no_wrap(m.1.clone(), theme::body(theme::BODY), t.text);
    let r = Rect::from_min_size(at + vec2(12.0, 6.0), text.size() + vec2(16.0, 8.0));
    p.rect_filled(r, 4.0, t.float);
    p.galley(r.min + vec2(8.0, 4.0), text, t.text);
    // The innermost frame under the mouse; a frame cannot go into itself.
    let Some((group, frame)) = places.frames.iter().filter(|f| f.1.contains(at) && !f.0.starts_with(&m.0)).max_by_key(|f| f.0.len()) else { return };
    let cards: Vec<&Rect> = places.cards.iter().filter(|c| c.0 == *group).map(|c| &c.2).collect();
    let i = cards.iter().filter(|c| c.center().y < at.y).count();
    let y = match (cards.get(i), i.checked_sub(1).and_then(|i| cards.get(i))) {
        (Some(next), _) => next.top() - 2.0,
        (None, Some(last)) => last.bottom() + 2.0,
        _ => frame.top() + 32.0,
    };
    let inner = cards.first().map_or_else(|| frame.shrink(7.0).x_range(), |c| c.x_range());
    ui.painter().hline(inner, y, Stroke::new(2.0, t.accent));
    if ctx.input(|i| i.pointer.any_released()) {
        egui::DragAndDrop::clear_payload(ctx);
        *out = Some(Change::Move(m.0.clone(), group.clone(), i));
    }
}
