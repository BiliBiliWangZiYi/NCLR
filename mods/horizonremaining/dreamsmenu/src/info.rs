// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The page that tells whose mod this is, which a button on the title screen opens. It is the port's
//! own, and looks like the game's screens with tabs; everything else follows the original.
use crate::{
    audio::tracks,
    kit::Rect,
    lang::{game, tr, trf},
    texts,
    ui::{Button, Go, Page, Ui, WHITE, half},
};

pub const MODRINTH: &str = "https://modrinth.com/mod/dreams-menu";
pub const CURSEFORGE: &str = "https://www.curseforge.com/minecraft/mc-mods/dreams-menu";
pub const PATREON: &str = "https://www.patreon.com/cw/MrDmCreeepeR";

/// Who made the port, and where its problems are told.
const PORT: &str = "kwent: github.com/kwent1/dreams-menu-horizon";

const LINKS: [(&str, &str); 3] = [("Modrinth", MODRINTH), ("CurseForge", CURSEFORGE), ("Patreon", PATREON)];
const TABS: [&str; 3] = ["port.tab.about", "port.tab.license", "port.tab.credits"];

/// The recording in the ban scene: its title, author, licence and page.
const SCREAM: [&str; 4] = ["male scream pain torture.wav", "martian", "CC0", "freesound.org/s/530471"];

const LINE: f32 = 10.0;
/// How tall the row of tabs is, and the row of buttons.
const HEADER: f32 = 24.0;
const FOOTER: f32 = 33.0;
/// Between the text and the lines above and below it.
const MARGIN: f32 = 8.0;
const SCROLLER: f32 = 6.0;

#[derive(Default)]
pub struct Info {
    tab: usize,
    scroll: f32,
}

/// What a tab says. The licence stays as its author wrote it.
fn words(tab: usize) -> String {
    match tab {
        0 => format!("{}\n\n{PORT}", tr("port.about")),
        1 => texts::LICENSE.to_owned(),
        _ => format!("{}\n\n{}\n\n{}", tr("port.credits"), tr("audio.credits"), sounds()),
    }
}

/// Who made the music and the recording, and under which licence. A player's own files have none.
fn sounds() -> String {
    let music = tracks::by_title().into_iter().filter(|t| !t.licence.is_empty());
    let line = |title: &str, author: &str, licence: &str, credit: &str| {
        format!("{}\n{credit}", trf("audio.credits.line", &[&title, &author, &licence]))
    };
    let lines = music.map(|t| line(&t.title, &t.author, &t.licence, &t.credit));
    let [title, author, licence, credit] = SCREAM;
    lines.chain([line(title, author, licence, credit)]).collect::<Vec<_>>().join("\n\n")
}

fn tab(width: f32, i: usize) -> Rect {
    let wide = ((width.min(400.0) - 28.0) / TABS.len() as f32).floor();
    let left = half(width - wide * TABS.len() as f32);
    [left + i as f32 * wide, 0.0, wide, HEADER]
}

/// The links' places, and Done's after them.
fn button([w, h]: [f32; 2], i: usize) -> Rect {
    let count = LINKS.len() as f32 + 1.0;
    let wide = ((w - 16.0 - (count - 1.0) * 4.0) / count).floor().min(98.0);
    let left = half(w - count * wide - (count - 1.0) * 4.0);
    [left + i as f32 * (wide + 4.0), h - 26.0, wide, 20.0]
}

/// The text's place.
fn page([w, h]: [f32; 2]) -> Rect {
    let wide = (w - 40.0).min(310.0);
    [half(w - wide), HEADER, wide, h - HEADER - FOOTER]
}

/// A line the game has between its rows and its lists.
fn separator(ui: &mut Ui<'_>, name: &str, y: f32, from: f32, to: f32) {
    let mut x = from;
    while x < to {
        let wide = (to - x).min(32.0);
        ui.draw.sprite(name, [0.0, 0.0, wide, 2.0], [x, y, wide, 2.0], None);
        x += wide;
    }
}

impl Info {
    fn draw_text(&mut self, ui: &mut Ui<'_>) {
        let page @ [x, y, wide, tall] = page([ui.w, ui.h]);
        let lines = ui.split(&words(self.tab), wide);
        let whole = lines.len() as f32 * LINE + MARGIN * 2.0;
        let most = (whole - tall).max(0.0);
        self.scroll -= ui.scrolled([0.0, y, ui.w, tall]) * LINE * 2.0;
        if most > 0.0 {
            self.draw_scroller(ui, [x + wide + 6.0, y, SCROLLER, tall], whole, most);
        }
        self.scroll = self.scroll.clamp(0.0, most);
        ui.clip([0.0, y, ui.w, tall]);
        for (i, line) in lines.iter().enumerate() {
            let top = y + MARGIN + i as f32 * LINE - self.scroll.round();
            if top > y - LINE && top < y + page[3] {
                ui.draw.text(line, [x, top], WHITE, true);
            }
        }
        ui.end_clip();
    }

    fn draw_scroller(&mut self, ui: &mut Ui<'_>, bar: Rect, whole: f32, most: f32) {
        let [x, y, wide, tall] = bar;
        let knob = (tall * tall / whole).floor().max(32.0).min(tall - 8.0);
        if let Some([_, at]) = ui.dragged(bar) {
            self.scroll = (at - y - knob / 2.0) / (tall - knob) * most;
        }
        let top = y + ((tall - knob) * self.scroll.clamp(0.0, most) / most).floor();
        ui.draw.gui_nine_slice("gui/sprites/widget/scroller_background", bar, WHITE);
        ui.draw.gui_nine_slice("gui/sprites/widget/scroller", [x, top, wide, knob], WHITE);
    }
}

impl Page for Info {
    fn draw(&mut self, ui: &mut Ui<'_>) -> Go {
        let size @ [w, h] = [ui.w, ui.h];
        ui.draw.tiled_sprite("gui/menu_list_background", [0.0, HEADER, w, h - HEADER - FOOTER], 32.0, WHITE);
        let (first, last) = (tab(w, 0), tab(w, TABS.len() - 1));
        separator(ui, "gui/header_separator", HEADER - 2.0, 0.0, first[0]);
        separator(ui, "gui/header_separator", HEADER - 2.0, last[0] + last[2], w);
        separator(ui, "gui/footer_separator", h - FOOTER, 0.0, w);
        for (i, name) in TABS.iter().enumerate() {
            if ui.tab(tab(w, i), &tr(name), i == self.tab) {
                (self.tab, self.scroll) = (i, 0.0);
            }
        }
        self.draw_text(ui);
        for (i, (name, url)) in LINKS.into_iter().enumerate() {
            if ui.button(&Button::new(button(size, i), name).vanilla()) {
                // The game asks before it opens anything.
                let _ = url;
            }
        }
        if ui.button(&Button::new(button(size, LINKS.len()), game("gui.done")).vanilla()) {
            return Go::Back;
        }
        Go::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_fits_beside_each_other() {
        for size @ [w, h] in [[320.0, 240.0], [427.0, 240.0], [533.0, 300.0], [960.0, 540.0]] {
            let rows = [(0..TABS.len()).map(|i| tab(w, i)).collect::<Vec<_>>(), (0..=LINKS.len()).map(|i| button(size, i)).collect()];
            for row in rows {
                assert!(row[0][0] >= 0.0 && row.last().is_some_and(|r| r[0] + r[2] <= w), "{size:?} {row:?}");
                assert!(row.windows(2).all(|r| r[0][0] + r[0][2] <= r[1][0]), "{size:?} {row:?}");
            }
            let [x, y, wide, tall] = page(size);
            assert!(x >= 0.0 && x + wide + 6.0 + SCROLLER <= w && y + tall <= h - FOOTER, "{size:?}");
            assert!(button(size, 0)[1] >= y + tall);
        }
    }
}
