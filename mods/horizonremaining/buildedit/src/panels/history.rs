//! Every edit with its size; the one in force is white, what was undone is dim. A click goes to that
//! step, which can be taken back by a click on the step before; right click turns the camera to it.
use crate::editor::form::Hint;
use crate::editor::{form, icons, theme};
use crate::api::{Cx, Panel};
use crate::editor::{Wish, wish};

pub struct Past;
impl Panel for Past {
    fn id(&self) -> &'static str {
        "history"
    }
    fn title(&self) -> &'static str {
        "History"
    }
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let (undo, redo) = cx.history.steps();
        let mut go = None;
        let t = theme::now();
        if undo.is_empty() && redo.is_empty() {
            form::note(ui, "Nothing is built yet. Every step will be listed here, and a click goes back to it.");
        }
        // The newest is on top, so what was undone lies over the step in force.
        let all: Vec<_> = undo.iter().chain(redo.iter().rev()).enumerate().collect();
        let now = undo.len() as i64;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, s) in all.into_iter().rev() {
                let i = i as i64 + 1;
                let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::click());
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let p = ui.painter().with_clip_rect(ui.clip_rect().expand2(egui::vec2(6.0, 0.0)));
                if i == now || r.hovered() {
                    p.rect_filled(rect.expand2(egui::vec2(6.0, 0.0)), 4.0, if i == now { t.field } else { t.field.gamma_multiply(0.5) });
                }
                let faint = if i > now { 0.45 } else { 1.0 };
                let picture = egui::Rect::from_center_size(rect.left_center() + egui::vec2(12.5, 0.0), egui::Vec2::splat(theme::ICON));
                icons::draw(&p, picture, icon(&s.name), &s.name, t.icon.gamma_multiply(faint));
                // On the raised row a little lighter, to be read over snow as well.
                let weak = if i == now { theme::mix(t.weak, t.text, 0.4) } else { t.weak.gamma_multiply(faint) };
                // Biomes and entities change no blocks.
                let count = count(s.blocks);
                let count = p.layout_no_wrap(count, theme::body(theme::BODY), weak);
                let mut name = egui::text::LayoutJob::simple_singleline(s.name.to_string(), theme::body(theme::BODY), t.text.gamma_multiply(faint));
                name.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 44.0 - count.size().x).max(20.0));
                let name = p.layout_job(name);
                p.galley(egui::pos2(rect.left() + 31.0, rect.center().y - name.size().y / 2.0), name, t.text);
                p.galley(egui::pos2(rect.right() - 4.0 - count.size().x, rect.center().y - count.size().y / 2.0), count, t.weak);
                if r.clicked() && i != now {
                    go = Some(i - now);
                }
                if r.secondary_clicked() && s.dimension == cx.dimension && let Some(at) = s.middle {
                    wish(Wish::LookAt(at));
                }
                r.explain(&s.name, "", if i == now { "The world is at this step. Right click to look at its place." } else if i > now { "Taken back. Click to do everything up to here again. Right click to look at its place." } else { "Click to go back to this step: everything above it is taken back, and stays in the list. Right click to look at its place." });
            }
        });
        if let Some(n) = go {
            cx.history.jump(n);
        }
    }
}
/// The picture of what made an edit: the tool or operation of that name.
fn icon(name: &str) -> &'static str {
    // "Elevation: Raise" is made by the tool Elevation.
    let id = name.split(':').next().unwrap_or(name).to_lowercase().replace(' ', "_");
    icons::ids().find(|i| *i == id || i.trim_end_matches("_draw") == id).unwrap_or(match id.as_str() {
        i if i.contains("paste") || i.contains("duplicate") => "paste",
        i if i.contains("cut") || i.contains("delete") => "delete",
        i if i.contains("copy") => "copy",
        i if i.contains("entit") => "display_entity",
        i if i.contains("biome") => "biome_painter",
        i if i.contains("replace") => "painter",
        i if i.contains("fill") || i.contains("select") => "box_select",
        _ => "custom",
    })
}
/// "1 block", "1 312 blocks"; nothing for biomes and entities, which change none.
fn count(blocks: u64) -> String {
    match blocks {
        0 => String::new(),
        1 => "1 block".into(),
        n => format!("{} blocks", crate::editor::grouped(n)),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_step_has_the_picture_of_its_tool() {
        assert_eq!(["Elevation: Raise", "Create entity", "Move entity", "Fill walls"].map(super::icon), ["elevation", "display_entity", "display_entity", "box_select"]);
        assert_eq!([0, 1, 2].map(super::count), ["", "1 block", "2 blocks"]);
    }
}
