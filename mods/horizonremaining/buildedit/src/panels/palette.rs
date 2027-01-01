//! Recently used blocks, and the user's own groups of blocks below them. A group is dragged by
//! its name into tools and masks, or into the world for a random mix.
use crate::editor::form::Hint;
use crate::api::{Cx, Panel};
use crate::editor::config::{self, Group};
use crate::editor::theme::{self, GAP};
use crate::editor::widgets::{self, Dragged};
use crate::editor::form;
use crate::tuning::RECENT;
use egui::{Sense, vec2};

#[derive(Default)]
pub struct Palette {
    /// The group being named, and the text so far.
    naming: Option<(usize, String)>,
    /// The block in hand, and those of a like colour.
    alike: Option<(u32, usize, Vec<u32>)>,
}
impl Palette {
    fn create(&mut self, groups: &mut Vec<Group>, i: usize) {
        groups.insert(i, Group { name: "New group".into(), blocks: Vec::new() });
        self.naming = Some((i, "New group".into()));
    }
    fn menu(&mut self, ui: &mut egui::Ui, groups: &mut Vec<Group>, at: Option<usize>) {
        if ui.button("Add group").clicked() {
            self.create(groups, at.map_or(groups.len(), |i| i + 1));
            ui.close();
        }
        let Some(i) = at else { return };
        if ui.button("Rename").clicked() {
            self.naming = Some((i, groups[i].name.clone()));
            ui.close();
        }
        if ui.button("Delete group").clicked() {
            groups.remove(i);
            self.naming = None;
            ui.close();
        }
    }
}
impl Panel for Palette {
    fn id(&self) -> &'static str {
        "palette"
    }
    fn title(&self) -> &'static str {
        "Palette"
    }
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let (recent, mut groups) = config::with(|c| (c.recent.clone(), c.palette.clone()));
        let before = groups.clone();
        let recent: Vec<u32> = recent.iter().take(RECENT).filter_map(|t| cx.states.parse(t)).collect();
        // As many cells as fit, stretched to the whole width.
        let room = ui.available_width();
        let across = ((room + BETWEEN) / (36.0 + BETWEEN)).floor().max(1.0);
        let cell = (((room + BETWEEN) / across - BETWEEN) * 2.0).floor() / 2.0;
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        head(ui, "Recently used", |_| {});
        tray(ui, |ui| {
            if recent.is_empty() {
                empty(ui, "Blocks you use are listed here");
            }
            blocks(ui, cx, "recent", recent, cell);
        });
        let many = across as usize * 2;
        if self.alike.as_ref().is_none_or(|a| (a.0, a.1) != (*cx.active, many)) {
            self.alike = Some((*cx.active, many, crate::ops::shade::alike(cx, *cx.active, many)));
        }
        if let Some((_, _, all)) = self.alike.as_ref().filter(|a| !a.2.is_empty()) {
            head(ui, "Similar colours", |_| {}).hint("Blocks that come close in colour to the one in your hand, the closest first. Good for walls that are not all the same.");
            tray(ui, |ui| blocks(ui, cx, "alike", all.clone(), cell));
        }
        let mut new = false;
        head(ui, "My groups", |ui| new = form::small(ui, "add", "New group", "A named set of blocks to keep. Drag its name onto a tool or into the world for a random mix.").clicked());
        if new {
            let end = groups.len();
            self.create(&mut groups, end);
        }
        if groups.is_empty() {
            tray(ui, |ui| empty(ui, "Keep the blocks of a build together"));
        }
        for i in 0..groups.len() {
            let Some(name) = groups.get(i).map(|g| g.name.clone()) else { break };
            let id = ui.make_persistent_id(("add to", i, &name));
            let states: Vec<u32> = groups[i].blocks.iter().filter_map(|t| cx.states.parse(t)).collect();
            if i > 0 {
                ui.add_space(GAP);
            }
            if let Some((n, text)) = self.naming.as_mut().filter(|n| n.0 == i) {
                let wide = ui.available_width();
                let r = form::line(ui, ("group", i), egui::TextEdit::singleline(text), wide);
                r.request_focus();
                if r.lost_focus() || r.clicked_elsewhere() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    groups[*n].name = text.trim().to_owned();
                    self.naming = None;
                }
                ui.add_space(3.0);
            } else {
                let r = line(ui, &name, theme::body(theme::BODY), |ui| {
                    let more = form::small(ui, "more", "More", "Rename or delete this group, or add another one.");
                    egui::Popup::menu(&more).show(|ui| self.menu(ui, &mut groups, Some(i)));
                    if form::small(ui, "add", "Add blocks", "Opens the list of all blocks. You can also drop blocks here.").clicked() {
                        widgets::choose(id);
                    }
                });
                if r.drag_started() || r.dragged() {
                    r.dnd_set_drag_payload(Dragged(states.clone()));
                }
                r.hint("Drag it into the world or onto a tool for a random mix of its blocks. Right click for more.").context_menu(|ui| self.menu(ui, &mut groups, Some(i)));
            }
            let Some(g) = groups.get_mut(i) else { break };
            let mut gone = None;
            let area = tray(ui, |ui| {
                if g.blocks.is_empty() {
                    empty(ui, "Drop blocks here, or press +");
                }
                ui.horizontal_wrapped(|ui| {
                    for (n, text) in g.blocks.iter_mut().enumerate() {
                        let Some(was) = cx.states.parse(text) else { continue };
                        let mut s = was;
                        let r = widgets::cell(ui, cx.states, egui::Id::unique(("palette group", i, n)), &mut s, cell, *cx.active == was, |ui| {
                            if ui.button("Remove").clicked() {
                                gone = Some(n);
                                ui.close();
                            }
                        });
                        if s != was {
                            *text = cx.states.text(s);
                        }
                        if r.clicked() || (s != was && *cx.active == was) {
                            *cx.active = s;
                        }
                    }
                });
            });
            if let Some(n) = gone {
                g.blocks.remove(n);
            }
            let picked = widgets::chosen(id).into_iter().chain(widgets::dropped(ui, &area).into_iter().flat_map(|d| d.0));
            for t in picked.map(|s| cx.states.text(s)) {
                if !g.blocks.contains(&t) {
                    g.blocks.push(t);
                }
            }
        }
        ui.add_space(GAP);
        crate::mix::palette(ui, cx);
        let (_, r) = ui.allocate_exact_size(ui.available_size().max(vec2(20.0, GAP)), Sense::click());
        r.context_menu(|ui| self.menu(ui, &mut groups, None));
        if groups != before {
            config::with(|c| c.palette = groups);
        }
    }
}
/// Between two blocks.
const BETWEEN: f32 = 4.0;
/// The ground a set of blocks lies on, as wide as the panel.
fn tray(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    egui::Frame::new().show(ui, |ui| {
        ui.set_min_size(vec2(ui.available_width(), 32.0));
        ui.spacing_mut().item_spacing = vec2(BETWEEN, BETWEEN);
        add(ui);
    }).response
}
/// What an empty tray is for.
fn empty(ui: &mut egui::Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    ui.painter().text(rect.left_center() + vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, text, theme::body(theme::SMALL), theme::now().weak);
}
fn blocks(ui: &mut egui::Ui, cx: &mut Cx<'_>, what: &str, all: Vec<u32>, cell: f32) {
    let key = egui::Id::unique(("palette", what));
    let mut all = widgets::still(ui, key, all);
    let mut open = false;
    ui.horizontal_wrapped(|ui| {
        for (i, s) in all.iter_mut().enumerate() {
            let was = *s;
            let r = widgets::cell(ui, cx.states, key.with(i), s, cell, *cx.active == was, |_| {});
            open |= r.context_menu_opened();
            if *s != was {
                widgets::changed(cx.states, was, *s);
            }
            // One that was changed is wanted: it goes in hand too.
            if r.clicked() || *s != was {
                *cx.active = *s;
            }
        }
    });
    widgets::rest(ui, key, open, all);
}
/// The name of a part of the panel, with room above it and its buttons at the right.
pub fn head(ui: &mut egui::Ui, name: &str, buttons: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    if ui.min_rect().height() > 4.0 {
        ui.add_space(theme::APART + 4.0);
    }
    line(ui, name, theme::bold(theme::BODY), buttons)
}
fn line(ui: &mut egui::Ui, name: &str, font: egui::FontId, buttons: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    let t = theme::now();
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click_and_drag());
    // Without a place of its own: the row keeps its height.
    let mut side = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::right_to_left(egui::Align::Center)));
    buttons(&mut side);
    let right = side.min_rect().left();
    let mut text = egui::text::LayoutJob::simple_singleline(name.to_owned(), font, t.text);
    text.wrap = egui::text::TextWrapping::truncate_at_width((right.min(rect.right()) - rect.left() - 8.0).max(20.0));
    let text = ui.painter().layout_job(text);
    ui.painter().galley(egui::pos2(rect.left() + 2.0, rect.center().y - text.size().y / 2.0), text, t.text);
    r
}
