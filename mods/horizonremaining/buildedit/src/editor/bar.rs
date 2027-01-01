//! The blocks at the top of the tool options: those of the tool in hand with their shares, or the
//! block in hand and the last used ones. Click takes one in hand, right click shows its properties,
//! a share is typed, dragged or turned with the wheel, "+" adds one.
use super::form::{self, Hint};
use super::widgets::{self, Dragged};
use super::{config, theme};
use crate::api::{Cx, Tool};
use egui::{Id, Rect, Response, Sense, Stroke, Ui, vec2};

const CELL: f32 = 40.0;
/// The one in hand, when it is the only one.
const LARGE: f32 = 52.0;
/// Of the ones used before.
const SMALL: f32 = 28.0;
const GAP: f32 = 4.0;
/// The width of a block with a field for its share.
const SHARED: f32 = 50.0;

/// Tools that work with what is there and place no block of yours. With a selection the blocks
/// are shown all the same, for "Fill".
pub const BARE: [&str; 20] = [
    "box_select", "magic_select", "freehand_select", "lasso_select",
    "elevation", "melt", "distort", "roughen", "blend", "slope", "sculpt_draw", "smooth", "extrude", "fluid_ball", "biome_painter", "stamp", "annotation", "ruler", "display_entity", "script_brush",
];
/// What a frame asks for.
enum Wish {
    Take(usize),
    Set(usize, u32),
    Remove(usize),
    Share(usize, f32),
    Even,
    Add(Vec<u32>),
}
pub fn show(ui: &mut Ui, mut tool: Option<&mut dyn Tool>, cx: &mut Cx<'_>) {
    if tool.as_ref().is_some_and(|t| BARE.contains(&t.id())) && cx.selection.is_empty() {
        return;
    }
    let area = Id::unique("buildedit blocks");
    let states = cx.states.clone();
    let own = tool.as_mut().and_then(|t| t.blocks()).map(|b| b.all(&states));
    let is_own = own.is_some();
    let many = is_own || cx.mix.on();
    let mut blocks: Vec<(u32, f32)> = own.unwrap_or_else(|| cx.mix.parts.iter().map(|p| (p.state, p.share)).collect());
    let shares = blocks.len() > 1 && blocks.iter().all(|b| b.1.is_finite());
    // Shares made elsewhere may count from 1. Those written here stay as they were typed.
    if shares && blocks.iter().map(|b| b.1).sum::<f32>() < 20.0 {
        even(&mut blocks);
    }
    let sum = blocks.iter().map(|b| b.1).sum::<f32>().max(1e-3);
    // The one in hand; else the one of the tool that was clicked last.
    let key = area.with(tool.as_ref().map(|t| t.id()));
    let last = ui.data(|d| d.get_temp::<usize>(key)).filter(|i| *i < blocks.len()).unwrap_or(0);
    let chosen = if is_own { blocks.iter().position(|b| b.0 == *cx.active).unwrap_or(last) } else { cx.mix.chosen };
    let mut wish = None;
    form::section(ui, if many { "Blocks" } else { "Block" });
    let whole = ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        for (i, (state, share)) in blocks.iter().enumerate() {
            let size = if many { CELL } else { LARGE };
            let wide = if shares { SHARED } else { size };
            let (cell, _) = ui.allocate_exact_size(vec2(wide, size + if shares { theme::ROW + 3.0 } else { 0.0 }), Sense::hover());
            let spot = Rect::from_min_size(cell.min + vec2((wide - size) / 2.0, 0.0), vec2(size, size));
            let on = !many || chosen == i;
            let r = one(ui, cx, *state, spot, area.with(("block", i)), on, on);
            if shares {
                let place = Rect::from_min_max(egui::pos2(cell.left(), spot.bottom() + 3.0), cell.max);
                let mut value = (share * 10.0).round() / 10.0;
                let real = share / sum * 100.0;
                {
                    // Without a place of its own: the row goes on beside the block, not below.
                    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(place));
                    let field = form::number_field(ui, area.with(("share", i)), wide, "", &mut value, 0.0..=100.0, 1.0);
                    if field.changed() {
                        wish = Some(Wish::Share(i, value));
                    }
                    field.hint(format!("The share of this block: type a number or drag. Together the shares make {sum:.0}, so {real:.0}% of the blocks are this one."));
                }
            }
            if let Some(s) = widgets::chosen(r.id).or_else(|| widgets::dropped(ui, &r).and_then(|d| d.0.first().copied())) {
                wish = Some(Wish::Set(i, s));
            }
            if r.clicked() {
                // The one in hand already is changed.
                if on { widgets::choose(r.id) } else { wish = Some(Wish::Take(i)) }
            }
            let mut now = *state;
            widgets::menu(&r, &states, &mut now, |ui, _| {
                if ui.button("Change block").clicked() {
                    widgets::choose(r.id);
                    ui.close();
                }
                if !many && ui.button("Mix with another block").clicked() {
                    widgets::choose(area.with("add"));
                    ui.close();
                }
                if is_own && ui.button("Use the chosen block").clicked() {
                    wish = Some(Wish::Set(i, *cx.active));
                    ui.close();
                }
                if shares && ui.button("Same share for all").clicked() {
                    wish = Some(Wish::Even);
                    ui.close();
                }
                if blocks.len() > 1 && ui.button("Remove").clicked() {
                    wish = Some(Wish::Remove(i));
                    ui.close();
                }
            });
            if now != *state {
                widgets::changed(&states, *state, now);
                wish = Some(Wish::Set(i, now));
            }
            widgets::named(r, &states, *state, if shares {
                "Click to take it in hand, right click for its properties and more."
            } else if many {
                "Click to take it in hand, right click for its properties and more."
            } else {
                "The block in hand. Click to choose another one, right click for more."
            });
        }
        if many {
            if widgets::add(ui, CELL, "Add a block", "Lays one more block along with these, by its share. You can also drop blocks here.").clicked() {
                widgets::choose(area.with("add"));
            }
            // A tool with blocks of its own has its options for how they are laid.
            if !is_own {
                let (place, _) = ui.allocate_exact_size(vec2(CELL, CELL), Sense::hover());
                laid(ui, cx, place);
            }
        } else {
            // The name and what can be done with it, beside the picture.
            let at = egui::pos2(ui.cursor().left() + 6.0, ui.min_rect().top());
            let room = Rect::from_min_max(at, egui::pos2(ui.max_rect().right(), at.y + LARGE));
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(room).layout(egui::Layout::top_down(egui::Align::Min)));
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add(egui::Label::new(egui::RichText::new(widgets::name(&states, *cx.active)).font(theme::bold(theme::BODY))).truncate());
            ui.horizontal(|ui| {
                if form::quiet(ui, "Change").hint("Opens the library of all blocks. A click on the picture does the same.").clicked() {
                    widgets::choose(area.with(("block", 0)));
                }
                if form::quiet(ui, "Mix").hint("Makes a mix: this block and the next are laid together, by chance, in patches or as a gradient.").clicked() {
                    widgets::choose(area.with("add"));
                }
            });
        }
    }).response;
    if !many {
        let wide = form::room(ui);
        let fit = ((wide + GAP) / (SMALL + GAP)).floor().max(1.0);
        let size = ((wide + GAP) / fit - GAP).floor();
        let recent: Vec<u32> = config::with(|c| c.recent.clone()).iter().filter_map(|t| states.parse(t)).filter(|s| s != cx.active).take(fit as usize).collect();
        let row = area.with("recent row");
        let (mut recent, mut open) = (widgets::still(ui, row, recent), false);
        if !recent.is_empty() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for (i, s) in recent.iter_mut().enumerate() {
                    let (spot, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
                    let r = one(ui, cx, *s, spot, area.with(("recent", i)), false, false);
                    if r.clicked() {
                        wish = Some(Wish::Set(0, *s));
                    }
                    let was = *s;
                    widgets::menu(&r, &states, s, |_, _| {});
                    if *s != was {
                        widgets::changed(&states, was, *s);
                        wish = Some(Wish::Set(0, *s));
                    }
                    open |= r.context_menu_opened();
                    if !r.context_menu_opened() {
                        widgets::named(r, &states, *s, "Used before. Click to take it in hand, right click to change it.");
                    }
                }
            });
        }
        widgets::rest(ui, row, open, recent);
    }
    // The one in hand is changed right here.
    if let Some((state, _)) = blocks.get(chosen) && states.states.get(*state as usize).is_some_and(|s| !s.properties.is_empty()) {
        let mut now = *state;
        let few = states.states[*state as usize].properties.len() <= 4;
        let title = if many { format!("{} properties", widgets::name(&states, now)) } else { "Properties".into() };
        ui.add_space(2.0);
        egui::Frame::new().stroke(Stroke::new(1.0, theme::now().line)).corner_radius(5.0).inner_margin(egui::Margin::symmetric(9, 6)).show(ui, |ui| {
            ui.set_width(form::room(ui));
            ui.spacing_mut().item_spacing.y = theme::APART;
            let mut rows = |ui: &mut Ui| form::form(|| widgets::properties(ui, &states, &mut now));
            if few {
                rows(ui);
            } else {
                egui::CollapsingHeader::new(title).id_salt("block properties").show(ui, rows);
            }
        });
        if now != *state {
            widgets::changed(&states, *state, now);
            wish = Some(Wish::Set(chosen, now));
        }
    }
    let new = widgets::chosen(area.with("add")).map(|s| vec![s]);
    if let Some(b) = new.or_else(|| if many { widgets::dropped(ui, &whole).map(|d| d.0) } else { None }) {
        wish = Some(Wish::Add(b));
    }
    ui.add_space(theme::GAP);
    let Some(wish) = wish else { return };
    if let Wish::Take(i) | Wish::Set(i, _) = wish {
        ui.data_mut(|d| d.insert_temp(key, i));
    }
    if let Some(b) = tool.and_then(|t| t.blocks()) {
        let mut new = blocks;
        match wish {
            Wish::Take(i) => {
                *cx.active = new[i].0;
                return;
            }
            Wish::Set(i, s) => new[i].0 = s,
            Wish::Remove(i) => _ = new.remove(i),
            Wish::Share(i, v) => new[i].1 = v,
            Wish::Even => level(&mut new),
            Wish::Add(all) => for s in all {
                let part = if new.is_empty() { 100.0 } else { new.iter().map(|b| b.1).sum::<f32>() / new.len() as f32 };
                new.push((s, part));
            },
        }
        b.put(new, &states);
        return;
    }
    match wish {
        Wish::Take(i) => cx.mix.choose(i, cx.active),
        Wish::Set(i, s) => {
            cx.mix.choose(i, cx.active);
            *cx.active = s;
        }
        Wish::Remove(i) => cx.mix.remove(i, cx.active),
        Wish::Share(..) | Wish::Even => {
            if let Wish::Share(i, v) = wish { blocks[i].1 = v } else { level(&mut blocks) }
            cx.mix.parts.iter_mut().zip(blocks).for_each(|(p, n)| p.share = n.1);
        }
        Wish::Add(all) => all.into_iter().for_each(|s| cx.mix.add(s, cx.active)),
    }
}
/// The button that shows how the mix is laid, and the card to change it.
fn laid(ui: &mut Ui, cx: &mut Cx<'_>, place: Rect) {
    use crate::mix::Way;
    let t = theme::now();
    let r = ui.interact(place, Id::unique("buildedit mix way"), Sense::click());
    let open = egui::Popup::is_id_open(ui, egui::Popup::default_response_id(&r));
    if r.hovered() || r.has_focus() || open {
        ui.painter().rect_filled(place, 5.0, if open { t.hover } else { t.field });
    }
    let icon = match cx.mix.way { Way::Chance => "way_chance", Way::Patches => "way_patches", Way::Gradient => "gradient_painter" };
    super::icons::draw(ui.painter(), Rect::from_center_size(place.center(), vec2(20.0, 20.0)), icon, "", t.icon);
    let r = r.explain(&format!("Laid {}", cx.mix.way.words()), "", "How the blocks lie among each other: by chance, in patches or as a gradient. Click to change it, or to save the mix.");
    egui::Popup::menu(&r).style(egui::style::StyleModifier::default()).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).width(276.0).show(|ui| {
        egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
            ui.set_width(256.0);
            ui.spacing_mut().item_spacing.y = theme::APART;
            form::form(|| cx.mix.options(ui));
            ui.add_space(6.0);
            crate::mix::save_row(ui, cx);
        });
    });
}
/// `real`: shown with its properties, the way it will stand in the world.
fn one(ui: &Ui, cx: &mut Cx<'_>, state: u32, rect: Rect, id: Id, on: bool, real: bool) -> Response {
    let r = ui.interact(rect, id, Sense::click_and_drag());
    theme::tile(ui, rect, r.hovered() || r.has_focus(), on);
    if real {
        widgets::stands(ui, cx.states, state, rect.shrink(rect.width() * 0.08));
    } else {
        widgets::put(ui, cx.states, state, rect.center(), (rect.width() * 0.84).round());
    }
    if r.dragged() {
        r.dnd_set_drag_payload(Dragged(vec![state]));
    }
    r
}
/// The same share for every block.
fn level(all: &mut [(u32, f32)]) {
    let n = all.len().max(1) as f32;
    all.iter_mut().for_each(|b| b.1 = 100.0 / n);
}
/// Shares that add up to 100.
fn even(all: &mut [(u32, f32)]) {
    let sum: f32 = all.iter().map(|b| b.1.max(0.0)).sum();
    if sum.is_finite() && sum > 1e-3 {
        all.iter_mut().for_each(|b| b.1 = b.1.max(0.0) * 100.0 / sum);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn shares_can_make_a_hundred() {
        let mut all = vec![(1, 1.0), (2, 3.0)];
        super::even(&mut all);
        assert_eq!(all, [(1, 25.0), (2, 75.0)]);
        super::level(&mut all);
        assert_eq!(all, [(1, 50.0), (2, 50.0)]);
    }
}
