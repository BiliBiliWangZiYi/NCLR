//! Parts to do with blocks that all windows share: slots with drag and drop, the "Select block"
//! window, lists to search. Names, numbers and switches are in `form.rs`.
//!
//! - [`slot`]: a block to choose. Click opens "Select block", a drop sets it, right click takes
//!   the active block.
//! - [`mix`]: several blocks to choose, with shares.
//! - [`block`]: a block's picture that can be dragged into slots or the world.
use super::{config, form, theme};
pub use form::slider;
pub use super::library::{choose, choosing, chosen, find, picker, stop_choosing, tagged};
use form::Hint;
use crate::api::{Cx, icon};
use crate::tuning;
use crate::world::states::States;
use egui::{Response, Sense, Stroke, StrokeKind, Ui, vec2};

/// Blocks on their way under the mouse: one, or a palette (dropped on the world: a random mix).
#[derive(Clone, PartialEq, Debug)]
pub struct Dragged(pub Vec<u32>);

/// The item whose picture stands for a block; None for air.
pub fn item_of(states: &States, state: u32) -> Option<String> {
    let b = states.of(state)?;
    if b.item {
        return Some(b.id.clone());
    }
    let (space, id) = b.id.split_once(':').unwrap_or(("minecraft", &b.id));
    let other = match id {
        "air" | "cave_air" | "void_air" => return None,
        "water" | "bubble_column" => "water_bucket",
        "lava" => "lava_bucket",
        "powder_snow" => "powder_snow_bucket",
        "fire" | "soul_fire" => "flint_and_steel",
        "redstone_wire" => "redstone",
        "tripwire" => "string",
        "carrots" => "carrot",
        "potatoes" => "potato",
        "beetroots" => "beetroot",
        "cocoa" => "cocoa_beans",
        "nether_portal" => "obsidian",
        "end_portal" | "end_gateway" => "ender_eye",
        "sweet_berry_bush" => "sweet_berries",
        "cave_vines" | "cave_vines_plant" => "glow_berries",
        "kelp_plant" => "kelp",
        "weeping_vines_plant" => "weeping_vines",
        "twisting_vines_plant" => "twisting_vines",
        "big_dripleaf_stem" => "big_dripleaf",
        "bamboo_sapling" => "bamboo",
        "tall_seagrass" => "seagrass",
        "pumpkin_stem" | "attached_pumpkin_stem" => "pumpkin_seeds",
        "melon_stem" | "attached_melon_stem" => "melon_seeds",
        "torchflower_crop" => "torchflower_seeds",
        "pitcher_crop" => "pitcher_pod",
        "piston_head" | "moving_piston" => "piston",
        "frosted_ice" => "ice",
        _ if id.ends_with("candle_cake") => "cake",
        _ if id.starts_with("potted_") => "flower_pot",
        _ if id.contains("wall_") => return Some(format!("{space}:{}", id.replacen("wall_", "", 1))),
        _ => "barrier",
    };
    Some(format!("minecraft:{other}"))
}
/// A block's name with the properties that differ from its default.
pub fn name(states: &States, state: u32) -> String {
    states.of(state).map_or_else(String::new, |b| b.name.clone())
}

/// A block's picture in a frame, `size` points square: hover names it, dragging carries it.
pub fn block(ui: &mut Ui, states: &States, state: u32, size: f32) -> Response {
    picture(ui, states, &[state], size)
}
fn picture(ui: &mut Ui, states: &States, all: &[u32], size: f32) -> Response {
    let state = all.first().copied().unwrap_or(0);
    let (rect, r) = ui.allocate_exact_size(vec2(size, size), Sense::click_and_drag());
    if ui.is_rect_visible(rect) {
        frame(ui, &r);
        draw(ui, states, state, rect.shrink((size * 0.08).round()));
    }
    if r.drag_started() || r.dragged() {
        r.dnd_set_drag_payload(Dragged(all.to_vec()));
    }
    let newer = newer(ui, states, state, r.rect);
    form::card::show(&r, |ui| {
        form::card::head(ui, &name(states, state), "");
        ui.weak(states.text(state));
        if let Some(v) = newer {
            ui.colored_label(ui.visuals().error_fg_color, format!("Since {v}"));
        }
    });
    r
}
/// Marks a block newer than the version chosen in the settings; says since when there is one.
pub fn newer(ui: &Ui, states: &States, state: u32, rect: egui::Rect) -> Option<String> {
    let chosen = config::with(|c| c.block_version.clone());
    let since = chosen.and_then(|v| super::versions::missing(states, state, &v))?;
    let (c, d) = (rect.right_top(), rect.width() * 0.35);
    ui.painter().add(egui::Shape::convex_polygon(vec![c, c + vec2(0.0, d), c - vec2(d, 0.0)], ui.visuals().error_fg_color, Stroke::NONE));
    Some(since.to_string())
}
/// A block of the palette, a ring round it when it is the one in hand. Its right-click menu, `more`
/// and its properties, changes `state` itself.
pub fn cell(ui: &mut Ui, states: &States, id: egui::Id, state: &mut u32, size: f32, on: bool, more: impl FnOnce(&mut Ui)) -> Response {
    let (_, rect) = ui.allocate_space(vec2(size, size));
    let r = ui.interact(rect, id, Sense::click_and_drag());
    if ui.is_rect_visible(rect) {
        theme::tile(ui, rect, r.hovered() || r.has_focus() || r.context_menu_opened(), on);
        put(ui, states, *state, rect.center(), (size * 0.84).round());
    }
    if r.drag_started() || r.dragged() {
        r.dnd_set_drag_payload(Dragged(vec![*state]));
    }
    menu(&r, states, state, |ui, _| more(ui));
    if r.context_menu_opened() { r } else { named(r, states, *state, "Click to take it in hand. Right click to change it, such as the way it faces.") }
}
/// Blocks in a row that changes by itself: it stands still while the menu of one is open.
pub fn still(ui: &Ui, key: egui::Id, all: Vec<u32>) -> Vec<u32> {
    ui.data(|d| d.get_temp(key)).unwrap_or(all)
}
/// After [`still`], with the row as it is now.
pub fn rest(ui: &Ui, key: egui::Id, open: bool, all: Vec<u32>) {
    ui.data_mut(|d| if open { _ = d.insert_temp(key, all) } else { d.remove::<Vec<u32>>(key) });
}
/// A block of the last used ones was changed: it stays the one block.
pub fn changed(states: &States, was: u32, now: u32) {
    let (was, now) = (states.text(was), states.text(now));
    config::with(|c| c.recent.iter_mut().filter(|t| **t == was).for_each(|t| t.clone_from(&now)));
}
/// A block's picture on whole pixels.
pub fn put(ui: &Ui, states: &States, state: u32, middle: egui::Pos2, size: f32) {
    let rect = egui::Rect::from_min_size((middle - vec2(size, size) / 2.0).round(), vec2(size, size));
    draw(ui, states, state, rect);
}
/// The block as it is: one that was changed (waterlogged, turned, open) or that is no item is shown
/// as it stands in the world, any other one by its item's picture.
pub fn draw(ui: &Ui, states: &States, state: u32, rect: egui::Rect) {
    let plain = states.of(state).is_none_or(|b| b.default == state && b.item && states.get(state, "waterlogged") != Some("true"));
    if plain { item(ui, states, state, rect) } else { stands(ui, states, state, rect) }
}
/// The block as it stands in the world, with all its properties.
pub fn stands(ui: &Ui, states: &States, state: u32, rect: egui::Rect) {
    if item_of(states, state).is_none() || form::learn::learns() || !super::thumbnail::real(ui, state, rect) {
        item(ui, states, state, rect);
    }
}
fn item(ui: &Ui, states: &States, state: u32, rect: egui::Rect) {
    match item_of(states, state) {
        Some(item) => _ = ui.painter().add(egui::PaintCallback { rect, callback: std::sync::Arc::new(crate::api::Icon(item)) }),
        None => super::icons::draw(ui.painter(), rect.shrink(rect.width() * 0.2), "close", "", theme::now().weak),
    }
}
/// The card of a block: its name, its id, and what more there is to say.
pub fn named(r: Response, states: &States, state: u32, more: &str) -> Response {
    if r.contains_pointer() {
        form::card::show(&r, |ui| {
            form::card::head(ui, &name(states, state), "");
            ui.weak(states.text(state));
            if !more.is_empty() {
                form::card::sentence(ui, more);
            }
        });
    }
    r
}
/// The empty place at the end of blocks that takes another one.
pub fn add(ui: &mut Ui, size: f32, name: &str, what: &str) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let t = theme::now();
    let live = r.hovered() || r.has_focus();
    ui.painter().rect(rect, 4.0, if live { t.field } else { egui::Color32::TRANSPARENT }, Stroke::new(1.0, if live { t.weak } else { t.line }), StrokeKind::Inside);
    super::icons::draw(ui.painter(), egui::Rect::from_center_size(rect.center(), vec2(16.0, 16.0)), "add", "", if live { t.text } else { t.weak });
    r.explain(name, "", what)
}
/// An item's picture in a frame, or an empty one.
pub fn framed(ui: &mut Ui, item: Option<&str>, size: f32) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(size, size), Sense::click_and_drag());
    if ui.is_rect_visible(rect) {
        frame(ui, &r);
        match item {
            Some(item) => {
                ui.painter().add(egui::PaintCallback { rect: rect.shrink(size * 0.08), callback: std::sync::Arc::new(crate::api::Icon(item.to_owned())) });
            }
            None => {
                super::icons::draw(ui.painter(), rect.shrink(size * 0.28), "close", "", theme::now().weak);
            }
        }
    }
    r
}
/// [`framed`], and an empty frame for nothing.
pub fn framed_or_bare(ui: &mut Ui, item: Option<&str>, size: f32) -> Response {
    if item.is_some() {
        return framed(ui, item, size);
    }
    let (_, r) = ui.allocate_exact_size(vec2(size, size), Sense::click_and_drag());
    frame(ui, &r);
    r
}
/// The field a picture stands on; its edge shows the mouse and the keyboard.
fn frame(ui: &Ui, r: &Response) {
    theme::tile(ui, r.rect, r.hovered() || r.has_focus(), false);
}
/// Blocks dropped on `r`, with a frame while they hover over it.
pub fn dropped(ui: &Ui, r: &Response) -> Option<Dragged> {
    if r.dnd_hover_payload::<Dragged>().is_some() {
        ui.painter().rect_stroke(r.rect, 4.0, Stroke::new(2.0, theme::now().accent), StrokeKind::Inside);
    }
    r.dnd_release_payload::<Dragged>().map(|d| (*d).clone())
}

/// A block to choose; true when it changed. `salt` tells the slots of a window apart.
pub fn slot(ui: &mut Ui, cx: &mut Cx<'_>, salt: impl std::hash::Hash + std::fmt::Debug, state: &mut u32) -> bool {
    slot_sized(ui, cx, salt, state, tuning::SLOT)
}
pub fn slot_sized(ui: &mut Ui, cx: &mut Cx<'_>, salt: impl std::hash::Hash + std::fmt::Debug, state: &mut u32, size: f32) -> bool {
    let id = ui.make_persistent_id(salt);
    let before = *state;
    let r = block(ui, cx.states, *state, size);
    if let Some(s) = chosen(id) {
        *state = s;
    }
    if let Some(Dragged(b)) = dropped(ui, &r)
        && let Some(&s) = b.first()
    {
        *state = s;
    }
    if r.clicked() {
        choose(id);
    }
    menu(&r, cx.states, state, |ui, state| {
        if ui.button("Choose another block").clicked() {
            choose(id);
            ui.close();
        }
        if ui.button("Use the chosen block").clicked() {
            *state = *cx.active;
            ui.close();
        }
    });
    *state != before
}
/// The right-click menu of a block that was chosen for something: `more`, then its properties, such
/// as the way it faces. It stays open while those are changed.
pub fn menu(r: &Response, states: &States, state: &mut u32, more: impl FnOnce(&mut Ui, &mut u32)) {
    egui::Popup::context_menu(r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).width(230.0).show(|ui| {
        // The block itself, as it will stand.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (_, rect) = ui.allocate_space(vec2(48.0, 48.0));
            theme::tile(ui, rect, false, false);
            stands(ui, states, *state, rect.shrink(4.0));
            ui.add(egui::Label::new(egui::RichText::new(name(states, *state)).font(theme::bold(theme::BODY))).truncate());
        });
        ui.add_space(4.0);
        ui.scope(|ui| {
            form::entries(ui);
            more(ui, state);
        });
        if states.states.get(*state as usize).is_some_and(|s| !s.properties.is_empty()) {
            ui.separator();
            egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
                ui.set_width(214.0);
                ui.spacing_mut().item_spacing.y = theme::APART;
                form::form(|| rows(ui, states, state, true));
            });
        }
    });
}
/// Blocks with their shares: "+" adds one, right click changes or removes it, a drop adds all it carries.
pub fn mix(ui: &mut Ui, cx: &mut Cx<'_>, salt: impl std::hash::Hash + std::fmt::Debug, all: &mut Vec<(u32, f32)>) -> bool {
    let id = ui.make_persistent_id(salt);
    let before = all.clone();
    let mut gone = None;
    let area = ui.horizontal_wrapped(|ui| {
        for (i, (state, share)) in all.iter_mut().enumerate() {
            ui.push_id((id, i), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(tuning::SLOT + 10.0);
                    let r = block(ui, cx.states, *state, tuning::SLOT);
                    menu(&r, cx.states, state, |ui, _| {
                        if ui.button("Remove").clicked() {
                            gone = Some(i);
                            ui.close();
                        }
                    });
                    if r.clicked() {
                        choose(id.with(i));
                    }
                    if let Some(s) = chosen(id.with(i)) {
                        *state = s;
                    }
                    form::number_field(ui, id.with(("share", i)), tuning::SLOT + 10.0, "", share, 0.0..=100.0, 1.0).hint("Its share of the mix, next to the shares of the others");
                });
            });
        }
        if form::small(ui, "add", "Add a block", "You can also drop blocks here. Right click one to change it or take it out.").clicked() {
            choose(id);
        }
    });
    if let Some(i) = gone {
        all.remove(i);
    }
    if let Some(s) = chosen(id) {
        all.push((s, 1.0));
    }
    if let Some(Dragged(b)) = dropped(ui, &area.response.interact(Sense::hover())) {
        all.extend(b.into_iter().map(|s| (s, 1.0)));
    }
    *all != before
}

/// "3*16+1" and the like, for number fields.
pub fn calculate(text: &str) -> Option<f64> {
    fn sum(t: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<f64> {
        let mut v = product(t)?;
        while let Some(&c @ ('+' | '-')) = t.peek() {
            t.next();
            let r = product(t)?;
            v = if c == '+' { v + r } else { v - r };
        }
        Some(v)
    }
    fn product(t: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<f64> {
        let mut v = one(t)?;
        while let Some(&c @ ('*' | '/')) = t.peek() {
            t.next();
            let r = one(t)?;
            v = if c == '*' { v * r } else { v / r };
        }
        Some(v)
    }
    fn one(t: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<f64> {
        match t.peek()? {
            '-' => {
                t.next();
                one(t).map(|v| -v)
            }
            '(' => {
                t.next();
                let v = sum(t)?;
                (t.next()? == ')').then_some(v)
            }
            _ => {
                let mut n = String::new();
                while let Some(&c) = t.peek().filter(|c| c.is_ascii_digit() || **c == '.') {
                    n.push(c);
                    t.next();
                }
                n.parse().ok()
            }
        }
    }
    let plain: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let mut t = plain.chars().peekable();
    sum(&mut t).filter(|v| t.peek().is_none() && v.is_finite())
}
/// `signal_fire` as "Signal fire".
pub fn words(id: &str) -> String {
    let s = id.trim_start_matches("minecraft:").replace('_', " ");
    s.chars().next().map_or(String::new(), |c| c.to_uppercase().collect::<String>() + &s[c.len_utf8()..])
}
/// A block's properties as rows of a panel; true when one changed.
pub fn properties(ui: &mut Ui, states: &States, state: &mut u32) -> bool {
    rows(ui, states, state, false)
}
/// What a property means, for its card.
fn about(key: &str) -> &'static str {
    match key {
        "facing" => "The way the block faces.",
        "half" => "Whether it stands in the lower or the upper half of its place.",
        "shape" => "Whether it runs straight on or round a corner.",
        "waterlogged" => "Water stands in the same place as the block.",
        "axis" => "The direction it lies along.",
        "type" => "Which part of the place it fills.",
        "lit" => "Whether it burns or glows.",
        "open" => "Whether it stands open.",
        "powered" => "Whether redstone drives it.",
        "north" | "south" | "east" | "west" | "up" | "down" => "How it joins its neighbour on this side.",
        "persistent" => "Leaves that never wither, however far a log is.",
        _ => "One of the block's own properties, as the game stores it.",
    }
}
/// The order of the properties: what is seen at once comes first.
fn rank(key: &str) -> usize {
    ["facing", "axis", "rotation", "type", "half", "shape", "waterlogged"].iter().position(|k| *k == key).unwrap_or(9)
}
/// `open`: every value is a button of its own. In a menu it must be: only one can be open at a
/// time, so that a drop-down would close the menu it stands in.
fn rows(ui: &mut Ui, states: &States, state: &mut u32, open: bool) -> bool {
    let before = *state;
    let Some(s) = states.states.get(*state as usize) else { return false };
    let all = states.of(*state).map(|b| b.states.clone()).unwrap_or_default();
    let mut properties: Vec<_> = s.properties.iter().collect();
    properties.sort_by_key(|p| rank(&p.0));
    for (key, value) in properties {
        let mut values: Vec<&str> = Vec::new();
        for v in all.iter().filter_map(|&s| states.get(s, key)) {
            if !values.contains(&v) {
                values.push(v);
            }
        }
        if &**key == "facing" {
            values.sort_by_key(|v| ["north", "east", "south", "west", "up", "down"].iter().position(|w| w == v));
        }
        let title = words(key);
        let mut now = &**value;
        let numbers = values.iter().map(|v| v.parse().ok()).collect::<Option<Vec<i64>>>().filter(|l| l.len() > 5);
        if values.len() == 2 && values.contains(&"true") {
            let mut on = now == "true";
            form::check(ui, &mut on, &title).hint(about(key));
            now = if on { "true" } else { "false" };
        } else if let Some(all) = numbers {
            // Ages, notes and levels: a number to pull.
            let mut n = now.parse().unwrap_or(0);
            let (low, high) = (all.iter().min().copied().unwrap_or(0), all.iter().max().copied().unwrap_or(0));
            form::slider(ui, &mut n, low..=high, &title).hint(about(key));
            now = values.iter().find(|v| v.parse() == Ok(n)).copied().unwrap_or(now);
        } else if open {
            ui.label(&title);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for v in values {
                    if form::chosen(ui, v == now, words(v)).clicked() {
                        now = v;
                    }
                }
            });
        } else {
            let named: Vec<(&str, String)> = values.iter().map(|v| (*v, words(v))).collect();
            let named: Vec<(&str, &str)> = named.iter().map(|v| (v.0, v.1.as_str())).collect();
            form::pick(ui, &title, &mut now, &named);
        }
        if now != &**value {
            *state = states.with(*state, key, now).unwrap_or(*state);
        }
    }
    *state != before
}

/// A drop-down with a search field. The entry chosen.
pub fn search(ui: &mut Ui, salt: impl std::hash::Hash + std::fmt::Debug, shown: &str, all: &[String]) -> Option<usize> {
    let id = ui.make_persistent_id(&salt);
    let mut out = None;
    form::list_with(ui, id.with("list"), shown, theme::TALL, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        let mut text: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        let r = form::search(ui, &mut text, "Search");
        if !r.has_focus() && text.is_empty() {
            r.request_focus();
        }
        let find = text.to_lowercase();
        // Enter takes the first one found.
        let enter = !find.is_empty() && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        // As high as all entries need, however few are found.
        let high = (all.len() as f32 * (theme::ROW + theme::GAP)).min(300.0);
        egui::ScrollArea::vertical().min_scrolled_height(high).max_height(high).auto_shrink([true, false]).show(ui, |ui| {
            for (i, name) in all.iter().enumerate().filter(|n| n.1.to_lowercase().contains(&find)) {
                if crate::editor::form::chosen(ui, name == shown, name).clicked() || enter && out.is_none() {
                    out = Some(i);
                }
            }
            if all.is_empty() {
                form::note(ui, "Nothing saved yet");
            }
        });
        if out.is_some() {
            text.clear();
            ui.close();
        }
        ui.data_mut(|d| d.insert_temp(id, text));
    });
    out
}
/// A drop-down with a search field over a grid of items' pictures. The entry chosen.
pub fn items(ui: &mut Ui, salt: impl std::hash::Hash + std::fmt::Debug, shown: &str, all: &[String]) -> Option<usize> {
    const ACROSS: usize = 7;
    let id = ui.make_persistent_id(&salt);
    let mut out = None;
    form::list_with(ui, id.with("list"), words(shown), theme::TALL, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        let gap = 0.5 * theme::GAP;
        ui.set_width(ACROSS as f32 * (tuning::SLOT + gap) + 8.0);
        let mut text: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        let r = form::search(ui, &mut text, "Name of the item");
        if !r.has_focus() && text.is_empty() {
            r.request_focus();
        }
        let find: Vec<String> = text.to_lowercase().split_whitespace().map(str::to_owned).collect();
        let found: Vec<usize> = (0..all.len()).filter(|&i| find.iter().all(|w| all[i].contains(w.as_str()))).collect();
        if !find.is_empty() && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            out = found.first().copied();
        }
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        // As high for one item as for all.
        egui::ScrollArea::vertical().min_scrolled_height(280.0).max_height(280.0).auto_shrink(false).show_rows(ui, tuning::SLOT, found.len().div_ceil(ACROSS), |ui, rows| {
            for row in rows {
                ui.horizontal(|ui| {
                    for &i in found.iter().skip(row * ACROSS).take(ACROSS) {
                        let r = framed(ui, Some(&all[i]), tuning::SLOT);
                        if all[i] == shown {
                            ui.painter().rect_stroke(r.rect, 4.0, Stroke::new(2.0, theme::now().accent), StrokeKind::Inside);
                        }
                        form::card::show(&r, |ui| {
                            form::card::head(ui, &words(&all[i]), "");
                            ui.weak(&all[i]);
                        });
                        if r.clicked() {
                            out = Some(i);
                        }
                    }
                });
            }
        });
        if found.is_empty() {
            form::note(ui, "No item is called that");
        }
        if out.is_some() {
            text.clear();
            ui.close();
        }
        ui.data_mut(|d| d.insert_temp(id, text));
    });
    out
}
/// What is dragged, beside the mouse.
pub fn carried(ctx: &egui::Context, states: &States) {
    let (Some(d), Some(at)) = (egui::DragAndDrop::payload::<Dragged>(ctx), ctx.pointer_latest_pos()) else { return };
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("buildedit carried")));
    for (i, item) in d.0.iter().take(4).filter_map(|&s| item_of(states, s)).enumerate() {
        let rect = egui::Rect::from_min_size(at + vec2(8.0 + 12.0 * i as f32, 8.0 + 4.0 * i as f32), vec2(24.0, 24.0));
        p.add(egui::PaintCallback { rect, callback: std::sync::Arc::new(crate::api::Icon(item)) });
    }
}
/// The small picture without a frame, as [`icon`], for text rows.
pub fn small(ui: &mut Ui, states: &States, state: u32) {
    if let Some(i) = item_of(states, state) {
        icon(ui, &i, 16.0);
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn numbers_may_be_worked_out() {
        let c = super::calculate;
        assert_eq!((c("3 * 16+1"), c("-(2+2)/8"), c("7")), (Some(49.0), Some(-0.5), Some(7.0)));
        assert_eq!((c("3*"), c("a"), c("1/0")), (None, None, None));
    }
    /// Only one menu can be open at a time: whatever stands in this one may not open another.
    #[test]
    fn the_menu_of_a_block_changes_its_properties() {
        use crate::editor::form::testing::Hand;
        let states = crate::world::states::sample();
        let (mut state, mut open) = (states.block("oak_stairs").unwrap().default, false);
        let mut at = std::collections::HashMap::new();
        let mut h = Hand::new();
        let mut show = |h: &mut Hand| {
            h.frame(|ui| {
                let r = ui.allocate_response(egui::vec2(40.0, 40.0), egui::Sense::click());
                super::menu(&r, &states, &mut state, |_, _| {});
                open = r.context_menu_opened();
            });
            h.words(&mut at);
            (states.text(state), open, at.clone())
        };
        show(&mut h);
        h.right(25.0, 25.0);
        (0..3).for_each(|_| _ = show(&mut h));
        for (word, id) in [("South", "facing=south,half=bottom"), ("Top", "facing=south,half=top"), ("North", "facing=north,half=top")] {
            let (_, open, at) = show(&mut h);
            assert!(open, "the menu closed before {word}");
            let p: egui::Pos2 = at[word];
            h.down(p.x, p.y);
            show(&mut h);
            h.up(p.x, p.y);
            show(&mut h);
            assert_eq!(show(&mut h).0, format!("minecraft:oak_stairs[{id}]"));
        }
    }
}
