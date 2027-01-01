//! Short lines at the lower edge of the world view that say what just happened.
use super::theme;
use egui::{Rect, vec2};
use std::sync::Mutex;
use std::time::Instant;

struct Toast {
    text: String,
    /// When it came, and when it was last said.
    came: Instant,
    said: Instant,
}
static ALL: Mutex<Vec<Toast>> = Mutex::new(Vec::new());
/// More would hide the world.
const MOST: usize = 2;

/// "Painter: 120 blocks" and "Painter: 95 blocks" are the same news.
fn head(text: &str) -> &str {
    text.split(|c: char| c.is_ascii_digit()).next().unwrap_or(text)
}
/// Seconds to read it.
fn life(text: &str) -> f32 {
    2.2 + text.len() as f32 * 0.03
}
pub fn push(mut text: String) {
    if let Some(c) = text.get(..1) {
        let c = c.to_uppercase();
        text.replace_range(..1, &c);
    }
    let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    all.retain(|t| t.said.elapsed().as_secs_f32() < life(&t.text));
    if let Some(t) = all.iter_mut().find(|t| head(&t.text) == head(&text)) {
        (t.text, t.said) = (text, now);
        return;
    }
    // The older ones make way.
    for t in all.iter_mut() {
        let gone = std::time::Duration::from_secs_f32((life(&t.text) - 0.9).max(0.0));
        t.said = t.said.min(now.checked_sub(gone).unwrap_or(now));
    }
    all.push(Toast { text, came: now, said: now });
    let n = all.len().saturating_sub(MOST);
    all.drain(..n);
}
/// What is shown now, the newest last.
#[cfg(test)]
pub fn texts() -> Vec<String> {
    ALL.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|t| t.text.clone()).collect()
}
/// The picture that goes with what is said.
fn icon(text: &str) -> &'static str {
    match text.split([' ', ':']).next().unwrap_or_default() {
        "Undone" => "undo",
        "Redone" => "redo",
        "Copied" => "copy",
        "Saved" => "save",
        "Selected" => "box_select",
        w if w.ends_with("ed") => "check",
        _ if text.ends_with("in the clipboard") => "copy",
        _ => "info",
    }
}
/// At the lower edge of the world view, made like the panels, the newest at the bottom.
pub fn show(ctx: &egui::Context, world: Rect) {
    const ICON: f32 = 14.0;
    let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    all.retain(|t| t.said.elapsed().as_secs_f32() < life(&t.text));
    let t = theme::now();
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("buildedit toasts")));
    let mut bottom = world.bottom() - 14.0;
    for toast in all.iter().rev() {
        let left = life(&toast.text) - toast.said.elapsed().as_secs_f32();
        let shown = (toast.came.elapsed().as_secs_f32() / 0.12).min(left / 0.25).clamp(0.0, 1.0);
        let text = p.layout(toast.text.clone(), theme::body(theme::BODY), t.text, (world.width() - 80.0).clamp(120.0, 420.0));
        let size = vec2(11.0 + ICON + 8.0 + text.size().x + 13.0, (text.size().y + 13.0).round());
        let card = Rect::from_min_size(egui::pos2((world.center().x - size.x / 2.0).round(), (bottom - size.y).round()), size);
        p.rect_filled(card, theme::CARD, t.float.gamma_multiply(shown));
        let square = Rect::from_center_size(egui::pos2(card.left() + 11.0 + ICON / 2.0, card.center().y), vec2(ICON, ICON));
        super::icons::draw(&p, square, icon(&toast.text), "", t.weak.gamma_multiply(shown));
        p.galley_with_override_text_color(egui::pos2(square.right() + 8.0, (card.center().y - text.size().y / 2.0).round()), text, t.text.gamma_multiply(shown));
        bottom -= (size.y + 5.0) * shown;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_same_news_is_one_line() {
        for t in ["copied 5 blocks", "Copied 12 blocks", "Undone: Paste", "Nothing to undo", "Selected 3 blocks"] {
            super::push(t.into());
        }
        let all = super::texts();
        assert!(all.len() <= super::MOST && all.contains(&"Selected 3 blocks".into()) && !all.contains(&"copied 5 blocks".into()), "{all:?}");
    }
}
