// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The data packs and the experiments of a new world.
use super::{
    Ask, Frame, HEADING_TALL, HOVERED, LEAD, backed, done_or_back, heading,
    scroll::{Scroll, Shown},
    small_switch, title,
};
use crate::{
    kit::Rect,
    lang::{game, tr},
    ui::{BODY, Button, ERROR, MUTED, Ui, WHITE, click_sound, faded, half, inside},
    worlds::icons,
};

const ROW: f32 = 30.0;
const ICON: f32 = 24.0;
/// How wide the words beside the mouse may be.
const TIP: f32 = 200.0;
/// An experiment's lines that are shown.
const LINES: usize = 3;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pack {
    pub id: String,
    pub title: String,
    /// What it says of itself, and that with where it comes from.
    pub about: String,
    pub more: String,
    /// Why it may not work with this version.
    pub unfit: Option<String>,
    /// What can be done with it.
    pub moves_up: bool,
    pub moves_down: bool,
    pub leaves: bool,
}

/// The packs that could be taken and those that are, the strongest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Packs {
    pub available: Vec<Pack>,
    pub selected: Vec<Pack>,
}

/// What `icons` calls the pack's picture; no world's folder is named so.
pub fn icon(id: &str) -> String {
    format!("pack/{id}")
}

#[derive(Clone, Copy)]
enum Row<'a> {
    Heading(&'static str, usize),
    Pack(&'a Pack, bool),
}

pub fn draw(ui: &mut Ui<'_>, frame: Frame, packs: &Packs, scroll: &mut Scroll, asks: &mut Vec<Ask>) {
    let alpha = frame.alpha;
    title(ui, frame, &game("dataPack.title"));
    let folder = Button::new([frame.left, frame.top(), frame.inner, 20.0], game("pack.openFolder"));
    if ui.button(&folder.tip(game("pack.folderInfo")).alpha(alpha)) {
        asks.push(Ask::Folder);
    }
    let hint = ui.split(&game("pack.dropInfo"), frame.inner);
    let under = hint.len() as f32 * 10.0 + 3.0;
    for (i, line) in hint.iter().enumerate() {
        ui.text(line, [frame.left, frame.footer() - under + i as f32 * 10.0], faded(MUTED, alpha));
    }
    let mut rows = vec![Row::Heading("pack.available.title", packs.available.len())];
    rows.extend(packs.available.iter().map(|pack| Row::Pack(pack, false)));
    rows.push(Row::Heading("pack.selected.title", packs.selected.len()));
    rows.extend(packs.selected.iter().map(|pack| Row::Pack(pack, true)));
    let heights: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(i, row)| match row {
            Row::Heading(..) if i > 0 => LEAD + HEADING_TALL,
            Row::Heading(..) => HEADING_TALL,
            Row::Pack(..) => ROW,
        })
        .collect();
    let [x, y, w, h] = frame.list(28.0);
    for shown in scroll.rows(ui, [x, y, w, h - under], &heights, alpha) {
        match rows[shown.index] {
            Row::Heading(key, count) => heading(ui, shown.rect, &format!("{} ({count})", game(key)), alpha),
            Row::Pack(pack, selected) => row(ui, pack, selected, &shown, alpha, asks),
        }
    }
    ui.end_clip();
    if done_or_back(ui, frame, "gui.done", true, asks) {
        asks.push(Ask::Done);
    }
}

fn row(ui: &mut Ui<'_>, pack: &Pack, selected: bool, shown: &Shown, alpha: f32, asks: &mut Vec<Ask>) {
    let [x, y, w, _] = shown.rect;
    backed(ui, shown.rect, shown.hovered, false, alpha);
    if alpha > 0.5 {
        let side = icons::SIDE as f32;
        let name = icons::name(&icon(&pack.id)).unwrap_or_else(|| "misc/unknown_pack".into());
        ui.draw.sprite(&name, [0.0, 0.0, side, side], [x + 2.0, y + 3.0, ICON, ICON], None);
    }
    let wide = w - 32.0 - if selected { 58.0 } else { 22.0 };
    let (above, below) = if pack.unfit.is_some() { (ERROR, ERROR) } else { (WHITE, MUTED) };
    let name = ui.cut(&pack.title, wide, "...");
    ui.text(&name, [x + 30.0, y + 5.0], faded(above, alpha));
    let about = pack.unfit.as_ref().unwrap_or(&pack.about).replace('\n', " ");
    let about = ui.cut(&about, wide, "...");
    ui.text(&about, [x + 30.0, y + 16.0], faded(below, alpha));
    let id = || pack.id.clone();
    let buttons = if selected {
        vec![
            ("x", pack.leaves, Ask::Leave(id())),
            ("▼", pack.moves_down, Ask::Move { id: id(), up: false }),
            ("▲", pack.moves_up, Ask::Move { id: id(), up: true }),
        ]
    } else {
        vec![("+", true, Ask::Take(id()))]
    };
    for (i, (sign, active, ask)) in buttons.into_iter().enumerate() {
        let place = [x + w - 20.0 - i as f32 * 18.0, y + 7.0, 16.0, 16.0];
        if small_button(ui, place, sign, active, shown.hovered, alpha) {
            asks.push(ask);
        }
    }
    if shown.hovered {
        let mut tip = vec![pack.title.clone()];
        tip.extend(ui.split(&pack.more, TIP));
        tip.extend(pack.unfit.iter().flat_map(|why| ui.split(why, TIP)));
        ui.tips(tip);
    }
}

fn small_button(ui: &mut Ui<'_>, rect @ [x, y, w, _]: Rect, sign: &str, active: bool, hovered: bool, alpha: f32) -> bool {
    let lit = active && hovered && inside(rect, ui.mouse);
    ui.fill(rect, faded(if lit { 0xFF4A_4A4A } else { 0xFF30_3030 }, alpha));
    ui.fill([x, y, w, 1.0], faded(0xFF19_1919, alpha));
    let color = match () {
        () if !active => 0xFF55_5555,
        () if lit => WHITE,
        () => BODY,
    };
    ui.centered(sign, [x + half(w), y + 4.0], faded(color, alpha));
    let pressed = active && ui.clicked(rect);
    if pressed {
        click_sound(ui.host);
    }
    pressed
}

#[derive(Clone, Debug, PartialEq)]
pub struct Experiment {
    pub id: String,
    pub name: String,
    pub about: String,
    pub on: bool,
}

#[derive(Default)]
pub struct Experiments {
    /// Those that are on, with what was changed here.
    on: Vec<String>,
    scroll: Scroll,
}

impl Experiments {
    pub fn new(experiments: &[Experiment]) -> Self {
        Self { on: experiments.iter().filter(|e| e.on).map(|e| e.id.clone()).collect(), ..Self::default() }
    }

    fn turn(&mut self, id: &str) {
        let before = self.on.len();
        self.on.retain(|on| on != id);
        if self.on.len() == before {
            self.on.push(id.to_owned());
        }
    }

    pub fn draw(&mut self, ui: &mut Ui<'_>, frame: Frame, experiments: &[Experiment], asks: &mut Vec<Ask>) {
        let alpha = frame.alpha;
        title(ui, frame, &game("selectWorld.experiments"));
        let mut said = vec![(ui.split(&game("selectWorld.experiments.info"), frame.inner - 8.0), ERROR)];
        if experiments.is_empty() {
            said.push((ui.split(&tr("create.no_experiments"), frame.inner - 8.0), MUTED));
        }
        let about: Vec<_> = experiments
            .iter()
            .map(|e| ui.split(&e.about, frame.inner - 40.0).into_iter().take(LINES).collect::<Vec<_>>())
            .collect();
        let mut heights: Vec<_> = said.iter().map(|(lines, _)| lines.len() as f32 * 10.0 + 8.0).collect();
        heights.extend(about.iter().map(|lines| lines.len() as f32 * 10.0 + 22.0));
        let [x, y, w, h] = frame.list(0.0);
        for Shown { index, rect: row @ [x, y, w, tall], hovered } in self.scroll.rows(ui, [x, y, w, h - 13.0], &heights, alpha) {
            if let Some((lines, color)) = said.get(index) {
                for (i, line) in lines.iter().enumerate() {
                    ui.text(line, [x + 2.0, y + 2.0 + i as f32 * 10.0], faded(*color, alpha));
                }
                continue;
            }
            let (experiment, lines) = (&experiments[index - said.len()], &about[index - said.len()]);
            let on = self.on.contains(&experiment.id);
            if hovered {
                ui.fill([x, y, w, tall - 2.0], faded(HOVERED, alpha));
            }
            let name = ui.cut(&experiment.name, w - 34.0, "...");
            ui.text(&name, [x + 4.0, y + 4.0], faded(if on { WHITE } else { BODY }, alpha));
            for (i, line) in lines.iter().enumerate() {
                ui.text(line, [x + 4.0, y + 16.0 + i as f32 * 10.0], faded(MUTED, alpha));
            }
            small_switch(ui, [x + w - 26.0, y + 4.0], on, alpha);
            if ui.clicked(row) {
                click_sound(ui.host);
                self.turn(&experiment.id);
            }
        }
        ui.end_clip();
        if done_or_back(ui, frame, "gui.done", true, asks) {
            // In the list's order, not in the one they were turned on in.
            let on = experiments.iter().filter(|e| self.on.contains(&e.id));
            asks.push(Ask::Experiments(on.map(|e| e.id.clone()).collect()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn experiments_are_turned_on_and_off() {
        let one = |id: &str, on| Experiment { id: id.into(), name: String::new(), about: String::new(), on };
        let mut view = Experiments::new(&[one("a", true), one("b", false)]);
        view.turn("b");
        view.turn("a");
        assert_eq!(view.on, ["b"]);
    }
}
