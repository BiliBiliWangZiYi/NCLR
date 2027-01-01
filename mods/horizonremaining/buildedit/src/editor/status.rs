//! The bottom bar: what the mouse does with the tool in hand, or a message; at the right the
//! selection, the block under the mouse and the flight speed.
use super::form::{self, Hint, Number, card};
use super::theme::{self, BODY};
use super::{config, icons, keys};
use crate::api::{About, Cx};
use egui::{Align, Label, Layout, Rect, RichText, Sense, Ui, vec2};

pub struct Shown {
    pub tool: Option<About>,
    /// The tool has a size that Alt and the wheel change.
    pub sized: bool,
    pub placing: bool,
    /// The block under the mouse.
    pub under: Option<String>,
}
const APART: f32 = 22.0;
pub fn show(ui: &mut Ui, cx: &mut Cx<'_>, s: &Shown) {
    let t = theme::now();
    let hints = config::with(|c| c.key_hints);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        speed(ui);
        ui.add_space(APART - 7.0);
        collision(ui);
        ui.add_space(APART - 7.0);
        if let Some(under) = &s.under {
            ui.add(Label::new(RichText::new(under).color(t.weak)).truncate());
            ui.add_space(APART - 7.0);
        }
        if let Some(b) = cx.selection.bounds() {
            let [x, y, z] = b.size();
            ui.label(strong(&format!("{x} x {y} x {z}, {} blocks", grouped(cx.selection.count()))));
            ui.label(RichText::new("Selected").color(t.weak));
            ui.add_space(APART - 7.0);
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            // What finds no room ends at the texts on the right.
            ui.shrink_clip_rect(ui.max_rect());
            if hints {
                for (id, what) in verbs(s) {
                    hand(ui, id, what);
                }
                mouse(ui, "mouse_middle");
                ui.label(strong("Zoom"));
                ui.add_space(APART - 7.0);
                if s.sized && !s.placing {
                    card::key(ui, "Alt");
                    mouse(ui, "mouse_middle");
                    ui.label(strong("Size"));
                }
            }
        });
    });
}
fn strong(text: &str) -> RichText {
    RichText::new(text).font(theme::bold(BODY)).color(theme::now().text)
}
fn mouse(ui: &mut Ui, picture: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(13.0, 18.0), Sense::hover());
    icons::tones(ui.painter(), Rect::from_center_size(rect.center(), vec2(24.0, 24.0)), picture, "", theme::now().weak, egui::Color32::WHITE);
}
/// The binding of an action as keys and a mouse, and what it does.
fn hand(ui: &mut Ui, id: &str, what: &str) {
    let key = keys::show(id);
    if key.is_empty() || what.is_empty() {
        return;
    }
    let mut parts: Vec<&str> = key.split('+').collect();
    let last = parts.pop().unwrap_or_default();
    parts.iter().for_each(|k| card::key(ui, k));
    match last {
        "Left Mouse" => mouse(ui, "mouse_left"),
        "Right Mouse" => mouse(ui, "mouse_right"),
        "Middle Mouse" => mouse(ui, "mouse_middle"),
        k => card::key(ui, k),
    }
    ui.label(strong(what));
    ui.add_space(APART - 7.0);
}
/// What the mouse does right now.
fn verbs(s: &Shown) -> Vec<(&'static str, &'static str)> {
    match s {
        Shown { placing: true, .. } => vec![("confirm", "Place"), ("delete", "Cancel"), ("rotate", "Turn"), ("arcball", "Orbit")],
        Shown { tool: Some(a), .. } => vec![("use", a.verb), ("rotate", "Turn"), ("arcball", "Orbit"), ("pick", "Pick block")],
        _ => vec![("rotate", "Turn"), ("arcball", "Orbit"), ("pan", "Pan"), ("pick", "Pick block")],
    }
}
/// Whether blocks stop the player.
fn collision(ui: &mut Ui) {
    let on = config::with(|c| c.collide);
    let t = theme::now();
    let value = ui.painter().layout_no_wrap(if on { "On" } else { "Off" }.into(), theme::bold(BODY), t.text);
    let name = ui.painter().layout_no_wrap("Block collision".into(), theme::body(BODY), t.weak);
    let (rect, r) = ui.allocate_exact_size(vec2(value.size().x + name.size().x + 7.0, 24.0), Sense::click());
    let y = rect.center().y;
    let ink = if r.hovered() { egui::Color32::WHITE } else { t.text };
    ui.painter().galley_with_override_text_color(egui::pos2(rect.right() - value.size().x, y - value.size().y / 2.0), value, ink);
    ui.painter().galley(egui::pos2(rect.left(), y - name.size().y / 2.0), name, t.weak);
    if r.explain("Block collision", &keys::show("collision"), "Off: you fly through blocks, as in spectator mode. On: blocks stop you, as in creative mode.").clicked() {
        super::wish(super::Wish::Action("collision".into()));
    }
}
/// The flight speed; a click opens it as a setting, with the smoothing of tools.
fn speed(ui: &mut Ui) {
    let t = theme::now();
    let (mut fly, mut steady) = config::with(|c| (c.fly_speed, c.smoothing));
    let old = (fly, steady);
    let value = ui.painter().layout_no_wrap(format!("{}%", grouped(fly.round() as u64)), theme::bold(BODY), t.text);
    let name = ui.painter().layout_no_wrap("Flight speed".into(), theme::body(BODY), t.weak);
    let (rect, r) = ui.allocate_exact_size(vec2(value.size().x + name.size().x + 7.0, 24.0), Sense::click());
    let (live, y) = (r.hovered(), rect.center().y);
    ui.painter().galley_with_override_text_color(egui::pos2(rect.right() - value.size().x, y - value.size().y / 2.0), value, if live { egui::Color32::WHITE } else { t.text });
    ui.painter().galley(egui::pos2(rect.left(), y - name.size().y / 2.0), name, t.weak);
    let r = r.explain("Flight speed", "", "How fast you fly; 100% is the game's own speed. Click to set it.");
    egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).width(250.0).show(|ui| {
        egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
            form::form(|| {
                Number::new(&mut fly, 1.0..=5000.0, "Flight speed").most(100_000.0).unit("%").decimals(0).log().default(100.0).big(ui);
                Number::new(&mut steady, 0.0..=1.0, "Steady hand").hold().percent().default(0.0).big(ui).hint("Lets tools follow the mouse more slowly, for smooth long strokes.");
            });
        });
    });
    if (fly, steady) != old {
        config::with(|k| (k.fly_speed, k.smoothing) = (fly.clamp(1.0, 100_000.0), steady));
    }
}
/// `1 234 567`
pub fn grouped(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn groups() {
        assert_eq!((super::grouped(1234567), super::grouped(12)), ("1 234 567".into(), "12".into()));
    }
}
