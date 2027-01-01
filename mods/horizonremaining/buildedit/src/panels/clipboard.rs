//! The copied blocks: what they are, a picture that can be turned, and what is done with them.
use crate::api::{Cx, Panel};
use crate::editor::form::Hint;
use crate::editor::{form, theme, thumbnail, wish, Wish};
use crate::world::clip::Clip;
use crate::world::turn::Turn;
use std::sync::{Arc, mpsc};

#[derive(Default)]
pub struct Held {
    picture: thumbnail::Turning,
    /// The number of blocks of the clip at this address.
    count: (usize, u64),
    /// The clip being turned and where its result comes: large ones take a while.
    turning: Option<(Arc<Clip>, mpsc::Receiver<Clip>)>,
}
/// The picture's height at most, and below which the panel scrolls.
const HIGH: [f32; 2] = [120.0, 300.0];
/// Menu rows to turn and mirror a clip.
pub fn turns(ui: &mut egui::Ui) -> Option<Turn> {
    let mut chosen = None;
    let rows = [
        ("Rotate 90° right", Turn::quarter(1)),
        ("Rotate 90° left", Turn::quarters(1, 3)),
        ("Rotate 180°", Turn::quarters(1, 2)),
        ("Tip about X", Turn::quarter(0)),
        ("Tip about Z", Turn::quarter(2)),
        ("Flip X", Turn::flip(0)),
        ("Flip Y", Turn::flip(1)),
        ("Flip Z", Turn::flip(2)),
    ];
    for (i, (name, turn)) in rows.into_iter().enumerate() {
        if [3, 5].contains(&i) {
            ui.separator();
        }
        if ui.button(name).clicked() {
            chosen = Some(turn);
            ui.close();
        }
    }
    chosen
}
impl Held {
    /// Works the turned clip out on a thread.
    fn turn(&mut self, turn: Turn, clip: &Arc<Clip>, cx: &Cx<'_>) {
        let (send, receive) = mpsc::channel();
        let (old, states) = (clip.clone(), cx.states.clone());
        std::thread::spawn(move || send.send(old.turned(turn, &states)));
        self.turning = Some((clip.clone(), receive));
    }
}
impl Panel for Held {
    fn id(&self) -> &'static str {
        "clipboard"
    }
    fn title(&self) -> &'static str {
        "Clipboard"
    }
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        match self.turning.as_ref().map(|(_, r)| r.try_recv()) {
            Some(Ok(new)) => {
                // Unless something else was copied meanwhile.
                if let Some((old, _)) = self.turning.take()
                    && cx.clipboard.as_ref().is_some_and(|c| Arc::ptr_eq(c, &old))
                {
                    *cx.clipboard = Some(Arc::new(new));
                }
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => self.turning = None,
            _ => {}
        }
        let Some(clip) = cx.clipboard.clone() else {
            self.picture = Default::default();
            form::note(ui, "Nothing copied yet. Select blocks and copy them, or take a blueprint.");
            if ui.button("Open blueprints").clicked() {
                wish(Wish::Show("blueprints"));
            }
            return;
        };
        let here = Arc::as_ptr(&clip) as usize;
        if self.count.0 != here {
            self.count = (here, clip.edit.blocks());
        }
        let mut turned = None;
        let mut clear = false;
        let t = theme::now();
        ui.allocate_ui_with_layout(egui::vec2(form::room(ui), theme::ROW), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            clear = form::small(ui, "close", "Clear", "Empties the clipboard. The world stays as it is.").clicked();
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let name = if ["", "Paste"].contains(&&*clip.edit.name) { "Copied blocks" } else { &clip.edit.name };
                ui.add(egui::Label::new(egui::RichText::new(name).font(theme::bold(theme::BODY)).color(t.text)).truncate());
            });
        });
        ui.spacing_mut().item_spacing.y = 2.0;
        let [x, y, z] = clip.size;
        ui.label(egui::RichText::new(format!("{x} x {y} x {z}, {}", crate::editor::count(self.count.1))).font(theme::body(theme::SMALL)).color(t.weak));
        ui.spacing_mut().item_spacing.y = theme::APART;
        // The picture takes what the buttons below leave.
        let wide = form::room(ui);
        let high = (ui.available_height() - 2.0 * (theme::TALL + theme::APART) - 4.0).clamp(HIGH[0], HIGH[1]);
        let r = self.picture.show(ui, cx, &clip, egui::vec2(wide, high));
        r.context_menu(|ui| {
            ui.add_enabled_ui(self.turning.is_none(), |ui| turned = turns(ui));
        });
        r.explain("Copied blocks", "", "Drag to turn the picture, scroll with Ctrl to see it closer, double click to see it as at first. This changes nothing about the blocks.");
        ui.add_enabled_ui(self.turning.is_none(), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = theme::GAP;
                for (icon, name, what, turn) in [
                    ("turn_left", "Rotate left", "Turns the copied blocks by a quarter, seen from above.", Turn::quarters(1, 3)),
                    ("turn_right", "Rotate right", "Turns the copied blocks by a quarter, seen from above.", Turn::quarter(1)),
                    ("flip", "Flip", "Mirrors the copied blocks along X. More ways are in the menu beside it.", Turn::flip(0)),
                ] {
                    if form::icon_button(ui, icon, name, "", what, false, theme::TALL).clicked() {
                        turned = Some(turn);
                    }
                }
                let more = form::icon_button(ui, "more", "More ways", "", "Tips the copied blocks over, or mirrors them along another axis.", false, theme::TALL);
                egui::Popup::menu(&more).show(|ui| turned = turns(ui).or(turned));
            });
        });
        form::halves(ui, |ui| {
            if form::quiet(ui, "Save...").hint("Keeps the copied blocks as a blueprint.").clicked() {
                crate::ops::files::save_clip(clip.clone());
            }
        }, |ui| {
            if form::primary(ui, true, "Paste", "").hint("Holds the blocks over the world, to put them down where you want them.").clicked() {
                wish(Wish::Action("paste".into()));
            }
        });
        if let Some(turn) = turned {
            self.turn(turn, &clip, cx);
        }
        if clear {
            *cx.clipboard = None;
        }
    }
}
