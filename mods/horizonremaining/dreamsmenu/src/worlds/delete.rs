// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The question before a world is deleted, in place of the game's.
use super::{Act, Ask, list};
use crate::{
    lang::{fill, game, tr},
    ui::{BODY, Button, MUTED, Ui, WHITE, half},
};
use std::time::Duration;

const PAD: f32 = 15.0;
const TITLE: f32 = 1.2;
/// The second click of a double click that opened the question can't answer it.
pub const CAREFUL: Duration = Duration::from_millis(400);

/// `open_for`: how long the question has been there. `busy`: the world is on its way out.
pub fn draw(ui: &mut Ui<'_>, folder: &str, name: &str, busy: bool, open_for: Duration, asks: &mut Vec<Ask>) {
    let wide = width(ui.w);
    let inner = wide - 2.0 * PAD;
    let title = ui.split(&game("selectWorld.deleteQuestion"), (inner / TITLE).floor());
    let message = ui.split(&fill(&game("selectWorld.deleteWarning"), &[&name]), inner);
    let tall = height(title.len(), message.len());
    let (x, y) = (16.0, half(ui.h - tall).max(6.0));
    let left = x + PAD;
    list::backed(ui, [x, y, wide, tall]);
    for (i, line) in title.iter().enumerate() {
        ui.draw.text_scaled(line, [left, y + PAD + 10.0 * TITLE * i as f32], WHITE, true, TITLE);
    }
    let under = y + PAD + 10.0 * TITLE * title.len() as f32 + 10.0;
    for (i, line) in message.iter().enumerate() {
        ui.text(line, [left, under + 10.0 * i as f32], BODY);
    }
    let bottom = y + tall - PAD - 20.0;
    if busy {
        ui.text(&tr("space.deleting"), [left, bottom - 12.0], MUTED);
    }
    let short = half(inner - 4.0);
    // Drawn first, so that the keyboard comes to it first.
    let keep = Button::new([left + short + 4.0, bottom, inner - short - 4.0, 20.0], game("gui.cancel")).active(!busy);
    let kept = ui.button(&keep);
    let erase = Button::new([left, bottom, short, 20.0], game("selectWorld.deleteButton")).active(!busy && open_for >= CAREFUL);
    if ui.button(&erase) {
        asks.push(Ask::Press(folder.to_owned(), Act::Erase));
    } else if kept || !busy && ["escape", "enter", "keypad.enter"].iter().any(|key| ui.key(key).is_some()) {
        // Enter that wasn't on a button.
        asks.push(Ask::Press(folder.to_owned(), Act::Cancel));
    }
}

fn width(w: f32) -> f32 {
    (w * 0.4).floor().clamp(192.0, 262.0)
}

fn height(title: usize, message: usize) -> f32 {
    PAD + 12.0 * title as f32 + 10.0 + 10.0 * message as f32 + 14.0 + 20.0 + PAD
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_fits_the_screen() {
        assert!(16.0 + width(320.0) < 320.0);
        assert!(6.0 + height(3, 8) <= 240.0);
        assert_eq!(height(2, 3), 128.0);
    }
}
