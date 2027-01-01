// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The card beside the star of one server.
use super::{Ask, Server, Status, look, question};
use crate::{
    kit::Rect,
    lang::{game, tr},
    ui::{Button, ERROR, MUTED, Ui, WHITE, half},
    worlds::list,
};
use std::time::Duration;

const PAD: f32 = 15.0;
const BUTTONS: f32 = 109.0;
const NAME: f32 = 1.2;

/// Where the card goes, and how far apart its rows of buttons are. `beside`: where it starts next
/// to the list, which has a button to go back itself.
fn place([w, h]: [f32; 2], beside: Option<f32>) -> (Rect, f32) {
    let (x, wide, rows) = match beside {
        Some(x) => (x, (w - x - 12.0).min(216.0), 3.0),
        None => (16.0, (w * 0.34).floor().clamp(176.0, 226.0), 4.0),
    };
    let step = if BUTTONS + rows * 24.0 - 4.0 + PAD > h - 8.0 { 22.0 } else { 24.0 };
    let tall = BUTTONS + (rows - 1.0) * step + 20.0 + PAD;
    ([x, (half(h) - half(tall)).max(4.0), wide, tall], step)
}

/// Where it goes next to the list.
pub fn beside(size: [f32; 2], x: f32) -> Rect {
    place(size, Some(x)).0
}

/// `asked`: the name in the question whether to delete it, and for how long that is there.
pub fn draw(ui: &mut Ui<'_>, server: &Server, hides: bool, beside: Option<f32>, asked: Option<(&str, Duration)>, asks: &mut Vec<Ask>) {
    let (rect @ [x, y, wide, _], step) = place([ui.w, ui.h], beside);
    let (left, inner) = (x + PAD, wide - 2.0 * PAD);
    let row = |i: f32| y + BUTTONS + step * i;
    list::backed(ui, rect);
    if let Some(asked) = asked {
        question(ui, asked, [left, y + PAD, inner], [row(0.0), row(1.0)], asks);
        ui.pressed(rect, 0);
        return;
    }
    if server.lan { local(ui, server, hides, [left, y, inner]) } else { saved(ui, server, hides, [left, y, inner]) }
    let short = half(inner - 4.0);
    let third = ((inner - 8.0) / 3.0).floor();
    let own = !server.lan;
    let mut buttons = vec![
        ([left, row(0.0), inner, 20.0], tr("space.join"), Ask::Join(server.key.clone()), true),
        ([left, row(1.0), short, 20.0], game("selectServer.edit"), Ask::Edit, own),
        ([left + short + 4.0, row(1.0), inner - short - 4.0, 20.0], game("selectServer.delete"), Ask::Delete, own),
        ([left, row(2.0), third, 20.0], look::servers("up"), Ask::Move(false), own),
        ([left + third + 4.0, row(2.0), third, 20.0], look::servers("down"), Ask::Move(true), own),
        ([left + 2.0 * third + 8.0, row(2.0), inner - 2.0 * third - 8.0, 20.0], game("selectServer.refresh"), Ask::Refresh, own),
    ];
    if beside.is_none() {
        buttons.push(([left, row(3.0), inner, 20.0], tr("space.back"), Ask::Back, true));
    }
    let mut pressed = false;
    for (rect, label, ask, active) in buttons {
        if ui.button(&Button::new(rect, label).active(active).primary(matches!(ask, Ask::Join(_)))) {
            asks.push(ask);
            pressed = true;
        }
    }
    // Enter that wasn't on a button; the list has its own keys.
    if !pressed && beside.is_none() && ["enter", "keypad.enter"].iter().any(|key| ui.key(key).is_some()) {
        asks.push(Ask::Join(server.key.clone()));
    }
    // What is under the card isn't under the mouse.
    ui.pressed(rect, 0);
}

fn saved(ui: &mut Ui<'_>, server: &Server, hides: bool, [left, y, inner]: [f32; 3]) {
    let right = left + inner;
    look::icon(ui, server, [left, y + PAD]);
    let name = ui.cut(&server.name, (inner - 40.0) / NAME, "...");
    ui.draw.text_scaled(&name, [left + 40.0, y + 17.0], WHITE, true, NAME);
    let address = ui.cut(&look::address(server, hides), inner - 40.0, "...");
    ui.text(&address, [left + 40.0, y + 33.0], MUTED);
    look::bars(ui, server, [left, y + 54.0], look::now());
    let players = look::players(ui, server, [right, y + 55.0]);
    let (said, color) = look::status(server);
    let said = ui.cut(&said, inner - 24.0 - players, "...");
    ui.text(&said, [left + 20.0, y + 55.0], color);
    look::words(ui, server, [left, y + 69.0], inner, 0xFFBC_C6D6);
    if !server.version.is_empty() {
        let version = ui.cut(&server.version, inner, "...");
        ui.text(&version, [left, y + 91.0], if server.status == Status::OtherVersion { ERROR } else { MUTED });
    }
}

fn local(ui: &mut Ui<'_>, server: &Server, hides: bool, [left, y, inner]: [f32; 3]) {
    let name = ui.cut(&server.name, inner / NAME, "...");
    ui.draw.text_scaled(&name, [left, y + 17.0], WHITE, true, NAME);
    ui.text(&game("lanServer.title"), [left, y + 33.0], MUTED);
    let address = ui.cut(&look::address(server, hides), inner, "...");
    ui.text(&address, [left, y + 55.0], MUTED);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_fits_the_screen() {
        for size @ [w, h] in [[320.0, 240.0], [427.0, 240.0], [534.0, 300.0], [960.0, 540.0]] {
            let ([x, y, wide, tall], _) = place(size, None);
            assert!(x + wide <= w && y + tall <= h, "{size:?}");
        }
        assert_eq!(place([427.0, 240.0], None).1, 24.0);
        assert_eq!(place([427.0, 220.0], None).1, 22.0);
    }
}
