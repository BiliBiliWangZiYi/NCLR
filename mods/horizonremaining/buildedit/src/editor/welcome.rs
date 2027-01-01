//! The card of the first start: how to get about, in a few lines. Help shows it again.
use super::{config, form, keys, theme};
use egui::{Align2, RichText, vec2};
use std::sync::atomic::{AtomicBool, Ordering};

static AGAIN: AtomicBool = AtomicBool::new(false);
pub fn again() {
    AGAIN.store(true, Ordering::Relaxed);
}
#[cfg(test)]
pub fn is_open() -> bool {
    AGAIN.load(Ordering::Relaxed) || config::with(|c| !c.welcomed)
}
fn close() {
    AGAIN.store(false, Ordering::Relaxed);
    config::with(|c| c.welcomed = true);
}
/// What to do and how, with the keys as they are bound now.
fn steps() -> Vec<(&'static str, String)> {
    let key = |id: &str| keys::show(id);
    let step = ["forward", "left", "back", "right"].map(key).join(" ");
    vec![
        ("Look around", format!("Hold {} and drag{}", key("rotate"), if key("rotate") == "Left Mouse" { ", on a trackpad with one finger" } else { "" })),
        ("Orbit", format!("Point at what you build, hold {} and drag. The best way to get about", key("arcball"))),
        ("Move", "Scroll: forward to where the mouse points, or back".into()),
        ("Fly", format!("{step}, {} up, {} down", key("up"), key("down"))),
        ("Pick a tool", "Click one at the left. Its options appear beside it".into()),
        ("Use the tool", format!("{} in the world{}. {} takes a block", key("use"), if key("use") == "Right Mouse" { " (two fingers on a trackpad)" } else { "" }, key("pick"))),
        ("Arrows", "Pull them with Left Mouse. A click on a white square brings its arrows".into()),
        ("Undo a step", key("undo")),
        ("Find anything", format!("{}, then type a few letters", key("search"))),
    ]
}
pub fn show(ctx: &egui::Context, world: egui::Rect) {
    if !AGAIN.load(Ordering::Relaxed) && config::with(|c| c.welcomed) {
        return;
    }
    // Escape shuts this card and leaves the editor open.
    let mut done = !super::form::float::stays(ctx, egui::Id::unique("buildedit first steps"));
    egui::Window::new("First steps").id(egui::Id::unique("buildedit first steps")).title_bar(false).resizable(false).pivot(Align2::RIGHT_BOTTOM).fixed_pos(world.right_bottom() - vec2(14.0, 14.0)).show(ctx, |ui| {
        ui.set_width(400.0_f32.min(world.width() - 40.0).max(200.0));
        ui.add_space(4.0);
        ui.label(RichText::new("First steps").font(theme::bold(theme::NAME)));
        ui.add_space(6.0);
        for (what, how) in steps() {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(vec2(112.0, theme::ROW), egui::Layout::left_to_right(egui::Align::Min), |ui| {
                    ui.set_min_width(112.0);
                    ui.label(RichText::new(what).color(theme::now().weak));
                });
                ui.add(egui::Label::new(how).wrap());
            });
        }
        ui.add_space(6.0);
        let mut hand = config::with(|c| c.tools_with);
        if form::pick(ui, "Use tools with", &mut hand, &[(config::Hand::Right, "Right button"), (config::Hand::Left, "Left button")]) {
            config::with(|c| c.tools_with = hand);
        }
        ui.add_space(6.0);
        form::note(ui, "Rest the mouse on anything to read what it does.");
        ui.add_space(8.0);
        ui.allocate_ui_with_layout(vec2(ui.available_width(), theme::TALL), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            done |= form::primary(ui, true, "Start building", "").clicked();
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| form::note(ui, "Help shows this again."));
        });
    });
    if done {
        close();
    }
}
