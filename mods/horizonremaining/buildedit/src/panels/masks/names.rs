//! The blocks of a condition: slots to fill by hand, from the world, or with whole groups.
use crate::api::Cx;
use crate::editor::form::Hint;
use crate::editor::{form, icons, theme, widgets};
use crate::masks::{Set, groups, words};
use crate::world::states::States;
use egui::{Align2, Rect, Response, Sense, Ui, vec2};
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

pub const SIZE: f32 = 28.0;

/// The next click in the world gives its block to a condition.
struct Pipette {
    id: egui::Id,
    /// When its button was last on screen: once that is gone, clicks belong to the tools again.
    seen: Instant,
    found: Option<u32>,
}
static PIPETTE: Mutex<Option<Pipette>> = Mutex::new(None);
fn pipette() -> std::sync::MutexGuard<'static, Option<Pipette>> {
    PIPETTE.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Whether a click in the world is waited for: it goes to [`picked`], not to the tool.
pub fn picking() -> bool {
    pipette().as_ref().is_some_and(|p| p.found.is_none() && p.seen.elapsed() < Duration::from_millis(500))
}
/// The block that was clicked; None beside all blocks, which ends it too.
pub fn picked(state: Option<u32>, states: &States) {
    crate::editor::say(match state {
        Some(s) => format!("{} added", widgets::name(states, s)),
        None => "There is no block there".into(),
    });
    let mut p = pipette();
    match (p.as_mut(), state) {
        (Some(p), Some(_)) => p.found = state,
        _ => *p = None,
    }
}
/// Escape: true if a click was waited for.
pub fn stop_picking() -> bool {
    let was = picking();
    *pipette() = None;
    was
}
fn arm(id: egui::Id) {
    let mut p = pipette();
    *p = if p.as_ref().is_some_and(|p| p.id == id) { None } else { Some(Pipette { id, seen: Instant::now(), found: None }) };
}
/// Whether the pipette of `id` waits, and what it found.
fn waits(id: egui::Id) -> (bool, Option<u32>) {
    let mut p = pipette();
    let Some(mine) = p.as_mut().filter(|p| p.id == id) else { return (false, None) };
    mine.seen = Instant::now();
    let found = mine.found;
    if found.is_some() {
        *p = None;
    }
    (found.is_none(), found)
}

/// The states blocks were taken in, for "Exact state" switched on later.
#[derive(Clone, Default)]
struct Taken(HashMap<String, u32>);
/// How a set names `state`: any state of its block, or just this one.
fn name(ui: &Ui, states: &States, state: u32, exact: bool) -> String {
    let id = states.of(state).map_or_else(String::new, |b| b.id.clone());
    ui.data_mut(|d| d.get_temp_mut_or_default::<Taken>(egui::Id::NULL).0.insert(id.clone(), state));
    if exact { states.text(state) } else { id }
}
fn turn(ui: &Ui, states: &States, name: &mut String, exact: bool) {
    let id = name.split('[').next().unwrap_or(name).to_owned();
    if group(name) || exact == name.contains('[') {
        return;
    }
    if !exact {
        if let Some(s) = states.parse(name) {
            ui.data_mut(|d| d.get_temp_mut_or_default::<Taken>(egui::Id::NULL).0.insert(id.clone(), s));
        }
        *name = id;
    } else if let Some(s) = ui.data_mut(|d| d.get_temp_mut_or_default::<Taken>(egui::Id::NULL).0.get(&id).copied()).or_else(|| states.block(&id).map(|b| b.default)) {
        *name = states.text(s);
    }
}
fn group(name: &str) -> bool {
    name.starts_with(['#', '@'])
}
fn several(states: &States, name: &str) -> bool {
    !group(name) && states.block(name.split('[').next().unwrap_or(name)).is_some_and(|b| b.states.len() > 1)
}
/// Whether any of these blocks has more than one state.
pub fn turns(states: &States, names: &[String]) -> bool {
    names.iter().any(|n| several(states, n))
}
pub fn exact(names: &[String]) -> bool {
    names.iter().any(|n| n.contains('['))
}
pub fn turn_all(ui: &Ui, states: &States, names: &mut [String], exact: bool) {
    names.iter_mut().for_each(|n| turn(ui, states, n, exact));
}

/// A block alone, or a group with its name beside the picture of its first block.
fn slot(ui: &mut Ui, states: &States, name: &str) -> Response {
    let t = theme::now();
    if !group(name) {
        let state = states.parse(name).unwrap_or(0);
        let r = widgets::framed(ui, widgets::item_of(states, state).as_deref(), SIZE);
        // Just this state: a small mark at the corner.
        if name.contains('[') {
            ui.painter().circle_filled(r.rect.right_bottom() - vec2(5.0, 5.0), 3.0, t.accent);
        }
        return r;
    }
    let first = Set::new(vec![name.to_owned()], states).ok().and_then(|s| states.blocks.iter().find(|b| b.item && b.states.iter().any(|i| s.has(*i))).map(|b| b.default));
    let mut text = egui::text::LayoutJob::simple_singleline(widgets::words(&words::name(name, states)), theme::body(theme::BODY), t.text);
    let side = if first.is_some() { 28.0 } else { 9.0 };
    text.wrap = egui::text::TextWrapping::truncate_at_width((form::room(ui).max(ui.max_rect().width().min(200.0)) - side - 9.0).max(20.0));
    let text = ui.painter().layout_job(text);
    let (rect, r) = ui.allocate_exact_size(vec2(text.size().x + side + 9.0, SIZE), Sense::click());
    ui.painter().rect_filled(rect, 4.0, if r.hovered() || r.has_focus() { t.hover } else { t.field });
    if let Some(s) = first {
        widgets::put(ui, states, s, rect.left_center() + vec2(15.0, 0.0), 18.0);
    }
    ui.painter().galley(egui::pos2(rect.left() + side, rect.center().y - text.size().y / 2.0), text, t.text);
    r
}
/// The slots, "+", and with `words` buttons for the block in hand, the pipette and the groups; in
/// a condition's card those are pictures in the same line.
pub fn show(ui: &mut Ui, cx: &mut Cx<'_>, id: egui::Id, names: &mut Vec<String>, exact: bool, words: bool) {
    let states = cx.states.clone();
    let before = names.clone();
    let mut new: Vec<u32> = Vec::new();
    let (waiting, found) = waits(id);
    new.extend(found);
    let slots = |ui: &mut Ui, names: &mut Vec<String>| {
        let mut gone = None;
        for i in 0..names.len() {
            let own = id.with(("slot", i));
            if let Some(s) = widgets::chosen(own) {
                names[i] = name(ui, &states, s, exact || names[i].contains('['));
            }
            let r = slot(ui, &states, &names[i]);
            if r.secondary_clicked() {
                gone = Some(i);
            }
            let said = widgets::words(&words::name(&names[i], &states));
            form::card::show(&r, |ui| {
                form::card::head(ui, &said, "");
                if !group(&names[i]) {
                    ui.weak(&names[i]);
                }
                form::card::sentence(ui, "Click to change it. A right click takes it out.");
            });
            egui::Popup::menu(&r).show(|ui| {
                form::entries(ui);
                if !group(&names[i]) && ui.button("Choose another block").clicked() {
                    widgets::choose(own);
                }
                if several(&states, &names[i]) {
                    let mut on = names[i].contains('[');
                    if form::tick(ui, &mut on, "Exact state", "").hint(EXACT).changed() {
                        turn(ui, &states, &mut names[i], on);
                    }
                }
                if ui.button("Take out").clicked() {
                    gone = Some(i);
                }
            });
        }
        if let Some(i) = gone {
            names.remove(i);
        }
        // "+" and what stands behind it stay together.
        if !words && ui.available_size_before_wrap().x < SIZE + 3.0 * theme::ROW + 8.0 {
            ui.end_row();
        }
        if widgets::add(ui, SIZE, "Add a block", "Opens the list of all blocks. You can also drag blocks here.").clicked() {
            widgets::choose(id);
        }
    };
    let area = if words {
        let r = ui.horizontal_wrapped(|ui| {
            slots(ui, names);
            if names.is_empty() {
                ui.label(egui::RichText::new("Add or drag a block").weak());
            }
        }).response;
        ui.horizontal_wrapped(|ui| {
            if form::quiet(ui, "Chosen block").hint(HAND).clicked() {
                new.push(*cx.active);
            }
            if form::icon_button(ui, "pipette", "Pick from the world", "", PIPE, waiting, theme::TALL).clicked() {
                arm(id);
            }
            let r = form::quiet(ui, "Groups      ").hint(GROUPS);
            icons::draw(ui.painter(), Rect::from_center_size(r.rect.right_center() - vec2(13.0, 0.0), vec2(10.0, 10.0)), "down", "", theme::now().weak);
            menu(&r, names);
        });
        r
    } else {
        slots(ui, names);
        ui.spacing_mut().item_spacing.x = 0.0;
        if form::small(ui, "shape_cube", "Chosen block", HAND).clicked() {
            new.push(*cx.active);
        }
        let pipe = if waiting { form::icon_button(ui, "pipette", "Pick from the world", "", PIPE, true, theme::ROW) } else { form::small(ui, "pipette", "Pick from the world", PIPE) };
        if pipe.clicked() {
            arm(id);
        }
        let r = form::small(ui, "tag", "Groups", GROUPS);
        menu(&r, names);
        // The whole card takes what is dropped.
        ui.interact(ui.min_rect(), id.with("area"), Sense::hover())
    };
    if waiting {
        ui.label(egui::RichText::new("Click a block in the world").weak());
    }
    new.extend(widgets::chosen(id));
    if let Some(d) = widgets::dropped(ui, &area.interact(Sense::hover())) {
        new.extend(d.0);
    }
    for s in new {
        names.push(name(ui, &states, s, exact));
    }
    if *names != before {
        let mut seen = std::collections::HashSet::new();
        names.retain(|n| seen.insert(n.clone()));
    }
}
pub const EXACT: &str = "On: only blocks turned and set just like the one you chose, such as stairs that face north. Off: all blocks of that type.";
const HAND: &str = "Adds the block you hold, the one your tools lay.";
const PIPE: &str = "Your next click in the world adds the block you click.";
const GROUPS: &str = "Adds all blocks of a kind at once, such as every sort of leaves.";
/// All groups as a menu with ticks.
fn menu(r: &Response, names: &mut Vec<String>) {
    egui::Popup::menu(r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        form::entries(ui);
        egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
            for g in groups::ALL {
                let word = format!("@{}", g.word);
                let mut on = names.contains(&word);
                if form::tick(ui, &mut on, g.name, "").changed() {
                    if on { names.push(word) } else { names.retain(|n| *n != word) }
                }
            }
        });
    });
}
/// A field with a picture and a name that is on or off, two of them in a row.
pub fn tile(ui: &mut Ui, wide: f32, on: &mut bool, icon: &str, name: &str, what: &str) -> Response {
    let (rect, mut r) = ui.allocate_exact_size(vec2(wide, 26.0), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, name));
    let t = theme::now();
    let live = r.hovered() || r.has_focus();
    ui.painter().rect_filled(rect, 4.0, if *on { t.accent } else if live { t.hover } else { t.field });
    let ink = if *on { t.on_accent } else { t.text };
    icons::draw(ui.painter(), Rect::from_center_size(rect.left_center() + vec2(15.0, 0.0), vec2(16.0, 16.0)), icon, "", ink);
    let left = rect.left() + 28.0;
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.text(egui::pos2(left, rect.center().y), Align2::LEFT_CENTER, name, theme::body(theme::BODY), ink);
    r.explain(name, "", what)
}
