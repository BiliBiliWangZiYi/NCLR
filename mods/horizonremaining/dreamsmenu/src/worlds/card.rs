// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The card beside the planet of one world.
use super::{Ask, World, list};
use crate::{
    kit::Rect,
    lang::{game, tr, trf},
    ui::{BODY, Button, ERROR, MUTED, Ui, WHITE, half},
};

const PAD: f32 = 15.0;
const LINE: f32 = 11.0;
const LINES: f32 = 62.0;
const BUTTONS: f32 = 68.0;
const RED: u32 = 0xFFFF_5555;

fn width(w: f32) -> f32 {
    (w * 0.34).floor().clamp(172.0, 222.0)
}

/// Beside the list it is narrower.
pub fn docked_width(w: f32) -> f32 {
    ((w * 0.24).floor() + 10.0).clamp(142.0, 182.0)
}

/// How many lines fit in a screen so high.
fn room(h: f32) -> usize {
    ((h - 12.0 - LINES - 10.0 - BUTTONS - PAD) / LINE).max(1.0) as usize
}

fn lines(ui: &Ui<'_>, world: &World, wrap: f32) -> Vec<(String, u32)> {
    let mut said = Vec::new();
    if let Some(reason) = &world.reason {
        said.push((reason.clone(), ERROR));
    }
    if !world.version.is_empty() {
        let color = if world.newer { RED } else { BODY };
        said.push((format!("{} {}", game("selectWorld.version"), world.version), color));
    }
    if world.experimental {
        said.push((game("selectWorld.experimental"), 0xFFFF_FF55));
    }
    if world.cheats {
        said.push((tr("space.cheats"), MUTED));
    }
    said.push((trf("space.last_played", &[&world.last_played]), MUTED));
    said.push((
        match world.days {
            ..=0 => tr("space.fresh"),
            1 => tr("space.day_one"),
            days => trf("space.days", &[&days]),
        },
        BODY,
    ));
    said.into_iter().flat_map(|(text, color)| ui.split(&text, wrap).into_iter().map(move |row| (row, color))).collect()
}

/// `docked`: at the right, beside the list.
pub fn draw(ui: &mut Ui<'_>, world: &World, docked: bool, asks: &mut Vec<Ask>) {
    let wide = if docked { docked_width(ui.w) } else { width(ui.w) };
    let inner = wide - 2.0 * PAD;
    let mut lines = lines(ui, world, inner);
    lines.truncate(room(ui.h));
    let tall = LINES + lines.len() as f32 * LINE + 10.0 + BUTTONS + PAD;
    let x = if docked { ui.w - 12.0 - wide } else { 16.0 };
    let y = half(ui.h - tall).max(6.0);
    let left = x + PAD;
    list::backed(ui, [x, y, wide, tall]);
    ui.fill([left - 1.0, y + PAD - 1.0, 34.0, 34.0], 0x41FF_FFFF);
    list::icon(ui, &world.folder, [left, y + PAD]);
    let beside = left + 40.0;
    let title = ui.cut(&world.name, inner - 40.0, "...");
    ui.text(&title, [beside, y + PAD + 6.0], WHITE);
    let (mode, color) = if world.hardcore { (tr("space.hardcore"), RED) } else { (world.mode.clone(), BODY) };
    let mode = ui.cut(&mode, inner - 40.0, "...");
    ui.text(&mode, [beside, y + PAD + 19.0], color);
    ui.fill([left, y + LINES - 9.0, inner, 1.0], 0x2BFF_FFFF);
    for (i, (line, color)) in lines.iter().enumerate() {
        ui.text(line, [left, y + LINES + i as f32 * LINE], *color);
    }
    let top = y + tall - PAD - BUTTONS;
    let short = half(inner - 4.0);
    let right = [left + short + 4.0, inner - short - 4.0];
    let mut buttons = vec![
        ([left, top, inner, 20.0], world.play.clone(), Ask::Play, world.playable),
        ([left, top + 24.0, short, 20.0], tr("space.edit"), Ask::Edit, world.editable),
        ([right[0], top + 24.0, right[1], 20.0], tr("space.recreate"), Ask::Recreate, world.editable),
        ([left, top + 48.0, if docked { inner } else { short }, 20.0], tr("space.delete"), Ask::Delete, true),
    ];
    if !docked {
        buttons.push(([right[0], top + 48.0, right[1], 20.0], tr("space.back"), Ask::Back, true));
    }
    press(ui, buttons, asks);
    // What is under the card isn't under the mouse.
    ui.pressed([x, y, wide, tall], 0);
}

/// Only its buttons, where the card itself has no room.
pub fn actions(ui: &mut Ui<'_>, world: Option<&World>, [x, y, w]: [f32; 3], asks: &mut Vec<Ask>) {
    let short = half(w - 4.0);
    let (right, rest) = (x + short + 4.0, w - short - 4.0);
    let playable = world.is_some_and(|w| w.playable);
    let editable = world.is_some_and(|w| w.editable);
    let play = world.map_or_else(|| tr("space.play"), |w| w.play.clone());
    let buttons = vec![
        ([x, y, short, 20.0], play, Ask::Play, playable),
        ([right, y, rest, 20.0], tr("space.edit"), Ask::Edit, editable),
        ([x, y + 24.0, short, 20.0], tr("space.recreate"), Ask::Recreate, editable),
        ([right, y + 24.0, rest, 20.0], tr("space.delete"), Ask::Delete, world.is_some()),
    ];
    press(ui, buttons, asks);
}

fn press(ui: &mut Ui<'_>, buttons: Vec<(Rect, String, Ask, bool)>, asks: &mut Vec<Ask>) {
    for (rect, label, ask, active) in buttons {
        if ui.button(&Button::new(rect, label).active(active).primary(ask == Ask::Play)) {
            asks.push(ask);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_fits_the_screen() {
        for h in [240.0, 300.0, 540.0] {
            let tall = LINES + room(h) as f32 * LINE + 10.0 + BUTTONS + PAD;
            assert!(6.0 + tall <= h, "{h}");
        }
        assert!(16.0 + width(320.0) < 320.0);
    }
}
