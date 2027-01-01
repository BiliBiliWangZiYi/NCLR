//! The tool rail at the left and the options of the tool in hand.
use super::form::{self, Hint, card, learn};
use super::{config, icons, keys, presets, theme};
use crate::api::{Cx, Tool};
use egui::{Rect, RichText, Sense, Ui, vec2};

/// Tools by id, in the order of the rail. One that is missing here comes last.
const GROUPS: &[(&str, &[&str])] = &[
    ("Select", &["box_select", "magic_select", "freehand_select", "lasso_select", "ruler", "annotation"]),
    ("Paint", &["painter", "noise_painter", "gradient_painter", "biome_painter", "script_brush", "freehand_draw", "clentaminator"]),
    ("Build", &["shape", "path", "modelling", "text", "stamp", "modify", "floodfill", "fluid_ball", "display_entity"]),
    ("Terrain", &["elevation", "slope", "sculpt_draw", "smooth", "roughen", "rock", "weld", "melt", "extrude", "blend", "distort", "shatter"]),
];
fn plain(id: &str) -> &str {
    id.trim_end_matches("_tool")
}
/// Group and place in it; custom tools make a group of their own at the end.
fn spot(t: &dyn Tool) -> (usize, usize, &'static str) {
    if t.about().is_some() {
        return (GROUPS.len() + 1, 0, t.name());
    }
    let id = plain(t.id());
    GROUPS.iter().enumerate().find_map(|(g, (_, l))| l.iter().position(|t| *t == id).map(|i| (g, i, ""))).unwrap_or((GROUPS.len(), 0, ""))
}
pub fn sort(tools: &mut [Box<dyn Tool>]) {
    tools.sort_by_key(|t| spot(&**t));
}

/// Whether a tool changes blocks at all.
pub fn lays(t: &dyn Tool) -> bool {
    spot(t).0 != 0
}
/// The width of the rail, without and with names.
const WIDE: [f32; 2] = [92.0, 134.0];
const CELLS: [egui::Vec2; 2] = [vec2(37.0, 35.0), vec2(58.0, 44.0)];
pub fn wide() -> f32 {
    WIDE[usize::from(config::with(|c| c.rail_names))]
}
/// What stands under a tool: the group's heading says the rest.
fn short<'a>(id: &str, name: &'a str) -> &'a str {
    match id {
        "box_select" => "Box",
        "magic_select" => "Magic",
        "freehand_select" => "Freehand",
        "lasso_select" => "Lasso",
        "annotation" => "Note",
        "noise_painter" => "Noise",
        "gradient_painter" => "Gradient",
        "biome_painter" => "Biome",
        "script_brush" => "Script",
        "freehand_draw" => "Draw",
        "modelling" => "Model",
        "floodfill" => "Flood fill",
        "display_entity" => "Entity",
        "sculpt_draw" => "Sculpt",
        _ => name,
    }
}
/// The rail; `tools` in the order of [`sort`].
pub fn rail(ui: &mut Ui, tools: &[Box<dyn Tool>], tool: &mut Option<usize>) {
    let t = theme::now();
    let same = |a: &Box<dyn Tool>, b: &Box<dyn Tool>| spot(&**a).0 == spot(&**b).0;
    let names = config::with(|c| c.rail_names);
    let full = CELLS[usize::from(names)];
    let (row_wide, head) = (2.0 * full.x + 2.0, if names { 24.0 } else { 15.0 });
    let lines: usize = tools.chunk_by(same).map(|g| g.len().div_ceil(2)).sum();
    let high = tools.chunk_by(same).count() as f32 * head + lines as f32 * (full.y + 2.0);
    // On a low window the tools stand closer before they scroll.
    let squeeze = ((ui.available_height() - high) / lines.max(1) as f32).floor().clamp(-9.0, 0.0);
    let cell = full + vec2(0.0, squeeze);
    egui::ScrollArea::vertical().auto_shrink(false).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let mut i = 0;
        for (n, of) in tools.chunk_by(same).enumerate() {
            if names {
                let (line, _) = ui.allocate_exact_size(vec2(row_wide, head), Sense::hover());
                let name = GROUPS.get(spot(&*of[0]).0).map_or("Custom", |g| g.0);
                if n > 0 {
                    ui.painter().hline(line.x_range().shrink(3.0), line.top() + 3.5, egui::Stroke::new(1.0, t.weak.gamma_multiply(0.45)));
                }
                ui.painter().text(line.left_center() + vec2(3.0, 3.0), egui::Align2::LEFT_CENTER, name, theme::bold(11.0), t.weak);
            } else if n > 0 {
                let (line, _) = ui.allocate_exact_size(vec2(row_wide, head), Sense::hover());
                ui.painter().hline(line.x_range(), line.center().y, egui::Stroke::new(1.0, t.line));
            }
            for two in of.chunks(2) {
                let (row, _) = ui.allocate_exact_size(vec2(row_wide, cell.y + 2.0), Sense::hover());
                for (k, held) in two.iter().enumerate() {
                    one(ui, &**held, Rect::from_min_size(row.min + vec2(k as f32 * (cell.x + 2.0), 0.0), cell), i, tool);
                    i += 1;
                }
            }
        }
    });
}
fn one(ui: &Ui, t: &dyn Tool, rect: Rect, i: usize, tool: &mut Option<usize>) {
    let r = ui.interact(rect, egui::Id::unique(("buildedit tool", t.id())), Sense::click());
    let on = *tool == Some(i);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, t.name()));
    if r.clicked() {
        *tool = if on { None } else { Some(i) };
    }
    let c = theme::now();
    let live = r.hovered() || r.has_focus();
    if on || live {
        ui.painter().rect_filled(rect, 4.0, if on { c.accent } else { c.field });
    }
    let names = rect.width() > 40.0;
    let middle = if names { egui::pos2(rect.center().x, rect.top() + (rect.height() - 13.0) / 2.0) } else { rect.center() };
    icons::draw(ui.painter(), Rect::from_center_size(middle, egui::Vec2::splat(if names { 22.0 } else { theme::TOOL })), t.id(), t.name(), if on { c.on_accent } else { c.icon });
    if names {
        form::under(ui, rect, short(plain(t.id()), t.name()), if on { c.on_accent } else { c.text });
    }
    if r.contains_pointer() {
        card::show(&r, |ui| {
            let about = t.describe();
            card::head(ui, t.name(), &keys::show(&format!("tool.{}", t.id())));
            card::sentence(ui, about.what);
            card::hands(ui, about.hands);
            if !t.settings()["radius"].is_null() {
                card::hands_more(ui, &[("mouse_middle", "Scroll with Alt to change the size")]);
            }
        });
    }
}

/// Tools whose options begin with a heading of their own.
const HEADED: [&str; 14] = [
    "painter", "noise_painter", "biome_painter", "script_brush", "freehand_draw", "fluid_ball", "smooth", "roughen", "weld", "melt", "blend", "distort", "shatter", "clentaminator",
];
/// The options of the tool in hand; `new` makes all tools as they are at first.
pub fn options(ui: &mut Ui, t: &mut dyn Tool, cx: &mut Cx<'_>, new: impl FnOnce() -> Option<Box<dyn Tool>>) {
    let c = theme::now();
    let id = t.id();
    ui.push_id(id.to_owned(), |ui| {
        let now = t.settings();
        if !now.is_null() {
            learn::study(ui, id, &now, new, |t| t.settings(), |t, v| t.set_settings(v), |t, ui| {
                // A tool changes what it holds as its options change; not for these unseen runs.
                let held = cx.placement.take();
                form::glossary::within(id, || form::form(|| t.options(ui, cx)));
                *cx.placement = held;
            });
        }
        ui.add_space(3.0);
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.horizontal(|ui| {
            ui.label(RichText::new(t.name()).font(theme::bold(theme::NAME)).color(c.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| form::help(ui, id));
        });
        ui.add(egui::Label::new(RichText::new(t.describe().what).color(c.weak)).wrap());
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.y = theme::APART;
        if !now.is_null() {
            let first = learn::first(id);
            // What a tool builds with belongs to its preset.
            let kept = if spot(t).0 == 0 { now.clone() } else { cx.mix.in_preset(now.clone(), cx.states) };
            let first = first.map(|f| if f == now { kept.clone() } else { f });
            if let Some(v) = presets::row_with(ui, id, &kept, first.as_ref()) {
                t.set_settings(&v);
                cx.mix.from_preset(&v, cx.active, cx.states);
            }
            ui.add_space(4.0);
        }
        form::how_to(ui, id);
        // Where the block only serves "Fill", it comes last.
        let (listed, last) = (t.lists_blocks(), super::bar::BARE.contains(&id));
        if !listed && !last {
            super::bar::show(ui, Some(&mut *t), cx);
        }
        if !HEADED.contains(&id) {
            form::section(ui, "Settings");
        }
        form::glossary::within(id, || learn::scope(id, || form::form(|| t.options(ui, cx))));
        if !listed && last {
            ui.add_space(6.0);
            super::bar::show(ui, Some(&mut *t), cx);
        }
        // Whatever changes blocks keeps to the mask.
        if lays(t) {
            form::group_with(ui, "Mask", if cx.mask.is_some() { "On" } else { "None" }, false, |ui| {
                form::note(ui, "Rules for which blocks any tool may change, such as a height, a kind of block or only the surface.");
                if form::quiet(ui, "Edit mask").hint("Opens the window with the rules of the mask.").clicked() {
                    super::wish(super::Wish::Show("masks"));
                }
            });
        }
        ui.add_space(12.0);
    });
}

#[cfg(test)]
mod tests {
    use crate::editor::{form, icons};
    #[test]
    fn every_tool_has_its_place_its_picture_and_its_words() {
        let mut all = crate::tools::all();
        super::sort(&mut all);
        assert_eq!(all.first().map(|t| t.id()), Some("box_select"));
        for t in &all {
            assert!(super::spot(&**t).0 < super::GROUPS.len(), "{} has no place", t.id());
            assert!(icons::has(super::plain(t.id())), "{} has no picture", t.id());
            let a = t.describe();
            assert!(form::explains(a.what) && a.what.ends_with('.') && a.what.len() < 170, "{}: {:?}", t.id(), a.what);
            assert!(!a.verb.is_empty() && a.hands.iter().all(|h| (h.0 == "use" || icons::has(h.0)) && h.1.len() > 3), "{}", t.id());
        }
    }
    #[test]
    fn every_operation_says_what_it_does() {
        for o in crate::ops::all() {
            assert!(form::explains(o.describe()) && o.describe().ends_with('.'), "{}: {:?}", o.id(), o.describe());
        }
    }
}
