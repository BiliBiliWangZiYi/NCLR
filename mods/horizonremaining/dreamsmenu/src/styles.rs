// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The page with the animation styles, each shown by the player's portrait.
use crate::{
    config,
    kit::Rect,
    lang::{game, tr},
    portrait,
    ui::{Button, Go, MUTED, Page, Ui, WHITE, click_sound, faded, half, inside, soft},
};
use std::sync::Mutex;

/// The styles' names, in the order they are listed.
pub const ALL: [&str; 10] =
    ["classic", "heroic", "feminine", "chill", "aristocratic", "childish", "energetic", "lone_wolf", "comic", "none"];

const ACCENT: u32 = 0xFF7C_BF8E;
const ROW: f32 = 20.0;
const GAP: f32 = 2.0;
/// Between a card's edge and what is on it.
const PAD: f32 = 15.0;

/// What the player in the scene is to show.
pub enum Show {
    /// A style, by its name.
    Style(String),
    Clip(String),
}

static SHOW: Mutex<Option<Show>> = Mutex::new(None);

pub fn show(what: Show) {
    *SHOW.lock().unwrap_or_else(|e| e.into_inner()) = Some(what);
}
pub fn take_show() -> Option<Show> {
    SHOW.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// The style worn, by its name.
pub fn worn() -> &'static str {
    config::read(|c| ALL.into_iter().find(|id| *id == c.animation_style)).unwrap_or(ALL[0])
}

pub fn name(id: &str) -> String {
    tr(&format!("style.{id}"))
}

pub fn page() -> Box<dyn Page> {
    Box::<Styles>::default()
}

#[derive(Default)]
struct Styles {
    scroll: f32,
    /// The style the mouse was last on.
    over: Option<&'static str>,
}

impl Page for Styles {
    fn draw(&mut self, ui: &mut Ui<'_>) -> Go {
        let (w, h) = (ui.w, ui.h);
        let wide = (w * 0.4).round().max(164.0).min(234.0);
        ui.card([12.0, 12.0, wide, h - 24.0]);
        ui.text(&tr("styles.title"), [27.0, 27.0], WHITE);
        let top = 12.0 + PAD + 8.0 + 10.0;
        let done = h - 12.0 - PAD - 20.0;
        let list = [12.0 + PAD, top, wide - 2.0 * PAD, (done - 8.0 - top).max(48.0)];
        self.list(ui, list);
        let button = Button::new([list[0], done, list[2], 20.0], game("gui.done"));
        if ui.button(&button) {
            return Go::Back;
        }
        let left = 12.0 + wide + 8.0;
        preview(ui, [left, 12.0, w - 12.0 - left, h - 24.0], self.over.unwrap_or_else(worn));
        Go::Stay
    }
    fn has_backdrop(&self) -> bool {
        false
    }
    fn closed(&mut self, host: &dyn mod_api::ClientHost) {
        config::save(host);
    }
}

impl Styles {
    fn list(&mut self, ui: &mut Ui<'_>, list: Rect) {
        let [x, y, w, h] = list;
        let whole = ALL.len() as f32 * (ROW + GAP);
        self.scroll = (self.scroll - ui.scrolled(list) * 22.0).clamp(0.0, (whole - h).max(0.0));
        if !inside(list, ui.mouse) {
            self.over = None;
        }
        let bar = if whole > h { 4.0 } else { 0.0 };
        ui.fill(list, 0x6600_0000);
        ui.clip(list);
        for (i, id) in ALL.into_iter().enumerate() {
            let row = [x + 2.0, y + i as f32 * (ROW + GAP) - self.scroll.floor(), w - 4.0 - bar, ROW];
            if row[1] + ROW <= y || row[1] >= y + h {
                continue;
            }
            let (on, over) = (id == worn(), ui.over(row));
            ui.fill(row, if on { 0x553C_6B4A } else if over { 0x44FF_FFFF } else { 0x22FF_FFFF });
            if on {
                ui.fill([row[0], row[1], 2.0, ROW], ACCENT);
            }
            let label = ui.cut(&name(id), row[2] - 12.0, "...");
            ui.text(&label, [row[0] + 8.0, row[1] + 6.0], if on { WHITE } else { MUTED });
            if over {
                self.over = Some(id);
            }
            if ui.clicked(row) {
                click_sound(ui.host);
                config::change(ui.host, |c| c.animation_style = id.to_owned());
                show(Show::Style(id.to_owned()));
            }
        }
        ui.end_clip();
        if whole > h {
            let track = h - 4.0;
            let knob = (track * h / whole).floor().max(12.0);
            let at = y + 2.0 + ((track - knob) * self.scroll / (whole - h)).floor();
            ui.fill([x + w - 4.0, at, 2.0, knob], 0x88FF_FFFF);
        }
    }
}

/// A card with a style's name, the player doing it, and what comes when.
pub fn preview(ui: &mut Ui<'_>, card @ [x, y, w, h]: Rect, id: &str) {
    ui.card(card);
    let wide = w - 2.0 * PAD;
    let middle = x + half(w);
    let label = ui.cut(&name(id), wide, "...");
    ui.centered(&label, [middle, y + PAD], WHITE);
    let top = y + PAD + 15.0;
    let bottom = y + h - PAD - 24.0;
    if wide < 1.0 || bottom <= top {
        return;
    }
    let place = [x + PAD, top, wide, bottom - top];
    let step = portrait::ask(id, place, ui.mouse, ui.scale);
    let size = [place[2], place[3]].map(|v| (v * ui.scale).round());
    ui.draw.sprite(portrait::PICTURE, [0.0, 0.0, size[0], size[1]], place, None);
    let shade = soft((step.time / 0.3).clamp(0.0, 1.0));
    if shade > 0.012 {
        let caption = ui.cut(&step.caption, wide, "...");
        ui.centered(&caption, [middle, y + h - PAD - 21.0], faded(MUTED, shade));
    }
    let n = step.count as f32;
    if step.count < 2 {
        return;
    }
    let (mut size, mut gap) = (4.0, 3.0);
    while n * (size + gap) - gap > wide && gap > 1.0 {
        gap -= 1.0;
    }
    if n * (size + gap) - gap > wide {
        size = 2.0;
    }
    let left = middle - half(n * (size + gap) - gap);
    for i in 0..step.count {
        let dot = [left + i as f32 * (size + gap), y + h - PAD - 4.0 - size / 2.0, size, size];
        ui.fill(dot, if i == step.index { ACCENT } else { 0x44FF_FFFF });
    }
}
