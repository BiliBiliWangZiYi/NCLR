//! The main menu. Operations come from `ops::all()` by their menu; whatever a package has not
//! brought yet has no entry.
use super::layout::{self, Tab};
use super::form::{self, Hint, Number};
use super::{Wish, config, keys, theme, wish};
use crate::api::{Cx, Operation, Panel};
use egui::containers::menu::{MenuButton, MenuConfig};
use egui::{Button, Ui};
use egui_dock::DockState;

/// A menu row with its key; does the action `id` when clicked.
fn row(ui: &mut Ui, on: bool, name: &str, id: &str) {
    if ui.add_enabled(on, Button::new(name).shortcut_text(keys::show(id))).clicked() {
        wish(Wish::Action(id.to_owned()));
    }
}
fn operations(ui: &mut Ui, ops: &[Box<dyn Operation>], menu: &str) -> usize {
    let mut n = 0;
    for o in ops.iter().filter(|o| o.menu() == menu) {
        // The long list in parts: fill, replace, dress, water and snow, updates, shape, the rest.
        if ["Replace", "Noise fill", "Drain", "Trigger updates", "Hollow", "Generate colour field"].contains(&o.name()) {
            ui.separator();
        }
        let r = ui.add(Button::new(o.name()).shortcut_text(keys::show(&format!("operation.{}", o.id()))));
        if r.clicked() {
            wish(Wish::Action(format!("operation.{}", o.id())));
        }
        r.explain(o.name(), "", o.describe());
        n += 1;
    }
    n
}
fn mark(ui: &mut Ui, on: &mut bool, name: &str, id: &str) {
    form::tick(ui, on, name, &keys::show(id));
}
/// A menu of the bar, its entries close together.
fn menu(ui: &mut Ui, name: &str, stays: bool, add: impl FnOnce(&mut Ui)) {
    let close = if stays { egui::PopupCloseBehavior::CloseOnClickOutside } else { egui::PopupCloseBehavior::CloseOnClick };
    MenuButton::new(name).config(MenuConfig::new().close_behavior(close)).ui(ui, |ui| {
        form::entries(ui);
        ui.set_min_width(190.0);
        add(ui);
    });
}

pub fn show(ui: &mut Ui, cx: &mut Cx<'_>, ops: &[Box<dyn Operation>], panels: &[Box<dyn Panel>], dock: &DockState<Tab>) {
    let t = theme::now();
    let bar = ui.max_rect();
    let end = egui::MenuBar::new().config(MenuConfig::new()).ui(ui, |ui| {
        ui.set_height(bar.height());
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.spacing_mut().button_padding = egui::vec2(10.0, 5.0);
        // Names on the bare bar; the open one stands on a ground.
        ui.visuals_mut().widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
        ui.visuals_mut().widgets.hovered.weak_bg_fill = t.field;
        ui.visuals_mut().widgets.open.weak_bg_fill = t.field;
        let any = |menu: &str| ops.iter().any(|o| o.menu() == menu);
        menu(ui, "File", false, |ui| {
            if operations(ui, ops, "File") > 0 {
                ui.separator();
            }
            if ui.button("Open reference image...").clicked() {
                wish(Wish::OpenImage);
            }
            ui.separator();
            if ui.button("Close editor").clicked() {
                wish(Wish::Close);
            }
        });
        menu(ui, "Edit", false, |ui| {
            row(ui, true, "Search...", "search");
            let some = !cx.selection.is_empty();
            row(ui, true, "Previous tool", "last_tool");
            row(ui, some, "Repeat operation", "repeat");
            ui.separator();
            let (undo, redo) = cx.history.names();
            row(ui, !undo.is_empty(), "Undo", "undo");
            row(ui, !redo.is_empty(), "Redo", "redo");
            ui.separator();
            row(ui, some, "Cut", "cut");
            row(ui, some, "Copy", "copy");
            row(ui, cx.clipboard.is_some(), "Paste", "paste");
            row(ui, some, "Duplicate", "duplicate");
            row(ui, some, "Delete", "delete");
            ui.separator();
            let mut copies = config::with(|c| c.cut_copies);
            if form::tick(ui, &mut copies, "Cut fills the clipboard", "").hint("On: what is cut can be pasted. Off: Cut only takes the blocks away and the clipboard keeps what it holds.").changed() {
                config::with(|c| c.cut_copies = copies);
            }
            if any("Edit") {
                ui.separator();
                operations(ui, ops, "Edit");
            }
        });
        menu(ui, "Select", false, |ui| {
            let some = !cx.selection.is_empty();
            row(ui, some, "Grow by a step", "grow");
            row(ui, some, "Shrink by a step", "shrink");
            ui.separator();
            operations(ui, ops, "Select");
        });
        // Settings in it: only a click elsewhere closes it.
        menu(ui, "View", true, |ui| view(ui, cx));
        if any("Operations") {
            menu(ui, "Operations", false, |ui| {
                operations(ui, ops, "Operations");
            });
        }
        if panels.iter().any(|p| p.id() == "masks") {
            menu(ui, "Tool masks", false, |ui| {
                if ui.button("Edit tool mask").clicked() {
                    wish(Wish::Show("masks"));
                }
                if ui.add_enabled(cx.mask.is_some(), Button::new("Clear tool mask")).clicked() {
                    *cx.mask = None;
                }
            });
        }
        menu(ui, "Window", true, |ui| {
            let mut rail = config::with(|c| c.rail);
            if form::tick(ui, &mut rail, "Tools", "").changed() {
                config::with(|c| c.rail = rail);
            }
            let mut names = config::with(|c| c.rail_names);
            if form::tick(ui, &mut names, "Names under icons", "").changed() {
                config::with(|c| c.rail_names = names);
            }
            for (id, title) in [("options", "Tool options")].into_iter().chain(panels.iter().filter(|p| !p.floats()).map(|p| (p.id(), p.title()))) {
                if ["keybinds", "style"].contains(&id) {
                    continue;
                }
                let there = layout::shown(dock, id);
                if form::tick(ui, &mut there.clone(), title, "").clicked() {
                    wish(Wish::Toggle(id));
                    // One that opens must not lie under the menu.
                    if !there {
                        ui.close();
                    }
                }
            }
            ui.separator();
            form::sub(ui, "Layout", |ui| {
                if ui.button("Save as default").clicked() {
                    wish(Wish::Layout(super::Arrange::Keep));
                }
                if ui.button("Restore default").clicked() {
                    wish(Wish::Layout(super::Arrange::Restore));
                }
                if ui.button("Restore first layout").clicked() {
                    wish(Wish::Layout(super::Arrange::First));
                }
                ui.separator();
                if ui.button("Copy layout").clicked() {
                    wish(Wish::Layout(super::Arrange::Copy));
                }
                if ui.button("Paste layout").clicked() {
                    wish(Wish::Layout(super::Arrange::Paste));
                }
            });
        });
        menu(ui, "Help", false, |ui| {
            if ui.button("First steps").clicked() {
                super::welcome::again();
            }
            if ui.button("Mouse and keys").clicked() {
                wish(Wish::Show("keybinds"));
            }
            if ui.button("Style editor").clicked() {
                wish(Wish::Show("style"));
            }
            ui.separator();
            ui.weak(concat!("BuildEdit ", env!("CARGO_PKG_VERSION")));
        });
        ui.cursor().left()
    }).inner;
    search(ui, bar, bar.right() - end - 16.0);
}
fn view(ui: &mut Ui, cx: &mut Cx<'_>) {
    if ui.button("New view").clicked() {
        wish(Wish::NewView);
        ui.close();
    }
    row(ui, !cx.selection.is_empty() || cx.placement.is_some(), "Go to selection", "go_to");
    ui.separator();
    let mut c = config::with(|c| c.clone());
    let old = c.clone();
    mark(ui, &mut c.show_selection, "Show selection", "show_selection");
    mark(ui, &mut c.show_measures, "Measurements", "show_measures");
    mark(ui, &mut c.show_grid, "Selection grid", "show_grid");
    mark(ui, &mut c.show_biomes, "Show biomes", "show_biomes");
    mark(ui, &mut c.show_annotations, "Show annotations", "show_annotations");
    mark(ui, &mut c.show_ruler, "Show ruler", "show_ruler");
    crate::entities::hands::with(|h| {
        mark(ui, &mut h.options.displays, "Show dots of displays", "show_displays");
        mark(ui, &mut h.options.markers, "Show dots of markers", "show_markers");
    });
    crate::ingame::change(|s| {
        form::tick(ui, &mut s.show_collision, "Show collision shapes", "");
        form::tick(ui, &mut s.show_light, "Show light blocks", "");
        form::tick(ui, &mut s.show_voids, "Show structure voids", "");
    });
    ui.separator();
    form::tick(ui, &mut c.show_keys, "Show key presses", "");
    form::tick(ui, &mut c.key_hints, "Show key hints", "");
    ui.separator();
    form::sub(ui, "Camera", |ui| {
        ui.horizontal(|ui| {
            ui.label("Tools with");
            for (h, n) in [(config::Hand::Right, "Right button"), (config::Hand::Left, "Left button")] {
                crate::editor::form::choice(ui, &mut c.tools_with, h, n);
            }
        });
        pad(ui, |ui| _ = Number::new(&mut c.turn_speed, 0.2..=3.0, "Turning speed").percent().default(1.0).small(ui).hint("At 100% the world stays under the mouse as you turn it."));
        form::tick(ui, &mut c.invert_rotation, "Invert rotation", "");
        form::tick(ui, &mut c.arcball_center, "Arcball round the Middle of the view", "");
        form::tick(ui, &mut c.collide, "Block collision", &super::keys::show("collision"));
        form::tick(ui, &mut c.vanilla_movement, "Use vanilla movement keys", "");
        form::tick(ui, &mut c.enhanced_flight, "Force enhanced flight", "");
        ui.add_enabled_ui(c.enhanced_flight, |ui| {
            ui.horizontal(|ui| {
                ui.label("Direction");
                for (d, n) in [(config::Direction::Horizontal, "Horizontal"), (config::Direction::Camera, "Camera")] {
                    crate::editor::form::choice(ui, &mut c.direction, d, n);
                }
            });
            pad(ui, |ui| _ = Number::new(&mut c.momentum, 0.0..=1.0, "Momentum").percent().default(0.0).small(ui).hint("How long you glide on after you let go of a key."));
        });
    });
    pad(ui, |ui| {
        Number::new(&mut c.ui_scale, 0.5..=2.0, "UI scale").hold().percent().step(0.25).default(1.0).small(ui).hint("How large the windows of the editor are.");
        Number::new(&mut c.min_brightness, 0.0..=1.0, "Least brightness").hold().percent().step(0.05).default(0.0).small(ui).hint("The least light everything is drawn with, to work in caves and at night. In your own worlds only.");
        // Only where the game can be made to draw it.
        if config::WATER.load(std::sync::atomic::Ordering::Relaxed) {
            Number::new(&mut c.fluid_opacity, 0.0..=1.0, "Water opacity").hold().percent().step(0.05).default(1.0).small(ui).hint("How solid water looks, to see the ground under it. In your own worlds only, and not under shader packs.");
        }
    });
    let all = std::iter::once(None).chain(super::versions::all().map(|v| Some(v.to_owned())));
    let title = |v: &Option<String>| v.clone().unwrap_or_else(|| "Any".into());
    form::sub(ui, format!("Block version: {}", title(&c.block_version)), |ui| {
        for v in all {
            let name = title(&v);
            crate::editor::form::choice(ui, &mut c.block_version, v, name);
        }
    }).hint("Marks the blocks that this version of the game does not have.");
    if c != old {
        config::with(|k| *k = c);
    }
}
/// Rows of a form in a menu.
fn pad(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new().inner_margin(egui::Margin { left: 9, right: 4, top: 4, bottom: 4 }).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = theme::APART;
        ui.set_width(230.0);
        add(ui);
    });
}
/// The search field at the right of the bar, as long as there is `room`; it opens the search window.
fn search(ui: &mut Ui, bar: egui::Rect, room: f32) {
    let t = theme::now();
    let (wide, name) = if room >= 290.0 { (290.0, "Search tools, blocks and settings") } else if room >= 140.0 { (140.0, "Search") } else { (32.0, "") };
    let rect = egui::Rect::from_min_size(egui::pos2(bar.right() - wide, bar.center().y - 13.0), egui::vec2(wide, 26.0));
    let r = ui.interact(rect, egui::Id::unique("buildedit find"), egui::Sense::click());
    ui.painter().rect_filled(rect, 4.0, if r.hovered() { t.hover } else { t.ground });
    super::icons::draw(ui.painter(), egui::Rect::from_center_size(rect.left_center() + egui::vec2(16.0, 0.0), egui::vec2(14.0, 14.0)), "search", "", t.weak);
    ui.painter().text(rect.left_center() + egui::vec2(31.0, 0.0), egui::Align2::LEFT_CENTER, name, theme::body(theme::BODY), t.weak);
    let key = keys::show(FIND);
    if !key.is_empty() && wide > 32.0 {
        let key = ui.painter().layout_no_wrap(key.replace('+', " "), theme::bold(11.0), t.text);
        let cap = egui::Rect::from_min_size(egui::pos2(rect.right() - key.size().x - 15.0, rect.center().y - 9.0), egui::vec2(key.size().x + 10.0, 18.0));
        ui.painter().rect_filled(cap, 3.0, t.field);
        ui.painter().galley(cap.center() - key.size() / 2.0, key, t.text);
    }
    if r.clicked() {
        wish(Wish::Action(FIND.into()));
    }
    r.explain("Search", FIND, "Finds tools, settings, blocks, windows and commands by a few letters of their name.");
}
/// The action that opens the search.
pub const FIND: &str = "search";
