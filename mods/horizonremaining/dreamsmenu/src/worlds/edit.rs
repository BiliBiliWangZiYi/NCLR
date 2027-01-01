// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The panel in place of the game's screen for editing a world.
use super::{Act, Ask, list};
use crate::{
    kit::Rect,
    lang::{game, tr},
    ui::{Button, MUTED, Ui, WHITE, half},
};

const PAD: f32 = 15.0;
const GAP: f32 = 4.0;
const TALL: f32 = 210.0;
const ROW: f32 = 24.0;
const LONGEST: usize = 128;
const TITLE: f32 = 1.3;
const SMALL: f32 = 0.85;

#[derive(Default)]
pub struct View {
    pub name: String,
    typing: bool,
}

impl View {
    pub fn new(name: String) -> Self {
        Self { name, typing: true }
    }

    /// `offers_regions`: the button for the mods' biomes, which only Horizon has, is there too.
    pub fn draw(&mut self, ui: &mut Ui<'_>, folder: &str, [has_icon, offers_regions]: [bool; 2], asks: &mut Vec<Ask>) {
        let words = |key: &str| game(&format!("selectWorld.edit.{key}"));
        let pairs = [
            [(words("resetIcon"), Act::ResetIcon, has_icon), (words("openFolder"), Act::Folder, true)],
            [(words("backup"), Act::Backup, true), (words("backupFolder"), Act::Backups, true)],
        ];
        let widths = pairs.each_ref().map(|pair| pair.each_ref().map(|(label, ..)| ui.width(label)));
        let frame @ [x, y, w, _] = frame([ui.w, ui.h], widths, offers_regions);
        let (left, inner) = (x + PAD, w - 2.0 * PAD);
        list::backed(ui, frame);
        let title = ui.cut(&words("title"), inner / TITLE, "...");
        ui.draw.text_scaled(&title, [left, y + PAD], WHITE, true, TITLE);
        let small = ui.cut(folder, inner / SMALL, "...");
        ui.draw.text_scaled(&small, [left, y + PAD + 14.0], MUTED, false, SMALL);

        let mut top = y + PAD + 28.0;
        let entered = self.field(ui, [left, top, inner, 20.0]);
        let named = !self.name.trim().is_empty();
        let mut press = |ui: &mut Ui<'_>, rect: Rect, label: String, act: Act, active: bool| {
            if ui.button(&Button::new(rect, label).active(active).primary(act == Act::Save)) {
                asks.push(Ask::Press(folder.to_owned(), act));
            }
        };
        top += ROW;
        press(ui, [left, top, inner, 20.0], words("save"), Act::Save, named);
        top += 30.0;
        for (pair, widths) in pairs.into_iter().zip(widths) {
            let first = column(inner, widths);
            let places = [[left, first], [left + first + GAP, inner - first - GAP]];
            for ((label, act, active), [x, w]) in pair.into_iter().zip(places) {
                press(ui, [x, top, w, 20.0], label, act, active);
            }
            top += ROW;
        }
        press(ui, [left, top, inner, 20.0], words("optimize"), Act::Optimize, true);
        if offers_regions {
            top += ROW;
            press(ui, [left, top, inner, 20.0], game("horizon.biome_regions.adopt.button"), Act::Regions, true);
        }
        top += 30.0;
        press(ui, [left, top, inner, 20.0], tr("space.back"), Act::Cancel, true);
        if ui.key("escape").is_some() {
            asks.push(Ask::Press(folder.to_owned(), Act::Cancel));
        } else if entered && named {
            asks.push(Ask::Press(folder.to_owned(), Act::Save));
        }
    }

    /// The field with the name; whether enter was pressed in it.
    fn field(&mut self, ui: &mut Ui<'_>, rect: Rect) -> bool {
        // The keyboard goes on to the buttons, and enter with it.
        let leaves = !ui.input().pressed.is_empty() || ui.key("tab").is_some();
        if self.typing && !leaves {
            ui.type_into(rect);
        } else {
            ui.stop_typing();
        }
        let entered = ui.field(rect, &game("selectWorld.enterName"), &mut self.name, LONGEST, 1.0);
        self.typing = ui.is_typing();
        entered
    }
}

fn frame([w, h]: [f32; 2], widths: [[f32; 2]; 2], offers_regions: bool) -> Rect {
    let need = widths.map(|[a, b]| a + b).into_iter().fold(0.0, f32::max) + 24.0 + 2.0 * PAD;
    let wide = (w * 0.4).floor().clamp(202.0, 262.0).max(need).min(w - 32.0);
    let tall = TALL + if offers_regions { ROW } else { 0.0 };
    [16.0, half(h - tall).max(6.0), wide, tall]
}

/// How wide the first of two buttons side by side is, by the words on them.
fn column(inner: f32, [first, second]: [f32; 2]) -> f32 {
    let (room, need) = (inner - GAP, first + second + 20.0);
    if need <= room { first + 10.0 + half(room - need) } else { (room * (first + 10.0) / need).round() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_fits_the_screen() {
        for size @ [w, h] in [[320.0, 240.0], [427.0, 240.0], [960.0, 540.0]] {
            for regions in [false, true] {
                let [x, y, wide, tall] = frame(size, [[60.0, 200.0], [70.0, 260.0]], regions);
                assert!(x + wide <= w && y + tall <= h, "{size:?}");
            }
        }
        assert_eq!(frame([427.0, 240.0], [[50.0, 60.0]; 2], false), [16.0, 15.0, 202.0, 210.0]);
    }

    #[test]
    fn the_longer_words_get_the_wider_button() {
        assert_eq!(column(172.0, [50.0, 50.0]), 84.0);
        assert_eq!(column(172.0, [40.0, 80.0]), 64.0);
        let first = column(172.0, [100.0, 200.0]);
        assert!(first > 50.0 && first < 84.0);
    }
}
