// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The face editor: where the eyes, brows and mouth of the worn skin are, and their colours.
use super::{
    Color, DRAWN, Face, Mood, color, desk,
    edit::Edit,
    grid::{self, Grid, Sight},
    parts::{self, CELLS},
    rig::{self, Brows, Hat, LEFT_BROW, LEFT_EYE, MOUTH, NAMES, Opens, RIGHT_BROW, RIGHT_EYE, SIZE, is_brow},
    talk,
};
use crate::{
    kit::{self, Rect},
    lang::{game, tr, trf},
    skin::{ICON_TEXT, MARGIN, PAD, Pane, SELECTED, Scroll, YELLOW, write},
    ui::{BODY, Button, ERROR, Go, MUTED, Page, Ui, View, WHITE, approach, faded, half, soft},
};
use std::{sync::Arc, time::Instant};

const TOP: f32 = 39.0;
const BOTTOM: f32 = 66.0;
const ROW: f32 = 18.0;
const STATUS_SECONDS: f32 = 4.0;
const NO_COLOR: color::Rgb = [0x60; 3];
/// The names of the colours' texts, in the rig's order.
const COLORS: [&str; 3] = ["brow", "white", "pupil"];
const PALETTE: [color::Rgb; 16] = [
    [0x00, 0x00, 0x00], [0x3B, 0x24, 0x14], [0x6B, 0x44, 0x23], [0x9C, 0x6B, 0x3A],
    [0xD9, 0xB8, 0x67], [0xB5, 0x44, 0x1E], [0xC0, 0x39, 0x2B], [0xE0, 0x7A, 0xA0],
    [0x7B, 0x4F, 0xA3], [0x3D, 0x6F, 0xD6], [0x5C, 0xC8, 0xFF], [0x3E, 0x9B, 0x4F],
    [0x80, 0x80, 0x80], [0xC8, 0xC8, 0xC8], [0xFF, 0xFF, 0xFF], [0xFF, 0xD0, 0x40],
];
const EMOTIONS: [&str; 25] = [
    "neutral", "joy", "laugh", "giggle", "pride", "cute", "sad", "shame", "offended", "anger", "mild_anger", "shock", "fear",
    "disgust", "thought", "distrust", "surprise", "curiosity", "realization", "very_sad", "suspicion", "resentment", "playful",
    "mad", "brows_up",
];

pub fn page() -> Box<dyn Page> {
    Box::new(Editor { pane: 1.0, hsv: [0.0, 1.0, 1.0], ..Editor::default() })
}

/// The skin being edited, and what its rig makes of it.
pub struct Work {
    key: String,
    skin: Arc<Vec<u8>>,
    pub edit: Edit,
    pub face: Face,
    /// The face with what of the hat moves, and the hat's layer.
    pub layers: [[Color; CELLS]; 2],
    /// The skin's own colours of the brows, whites and pupils.
    auto: [Option<color::Rgb>; 3],
}

impl Work {
    fn new((key, skin): (String, Arc<Vec<u8>>)) -> Option<Self> {
        let edit = Edit::new(rig::load(&key));
        let face = Face::new(&skin, edit.rig())?;
        let mut work = Self { key, face, layers: parts::layers(&skin, edit.rig()), auto: [None; 3], skin, edit };
        work.renew();
        Some(work)
    }

    /// Follows a change of the rig.
    fn renew(&mut self) {
        let rig = self.edit.rig();
        if let Some(face) = Face::new(&self.skin, rig) {
            self.face = face;
        }
        self.layers = parts::layers(&self.skin, rig);
        let plain = rig::Rig { colors: [None; 3], ..rig.clone() };
        self.auto = Face::new(&self.skin, &plain).map_or([None; 3], |face| face.parts.colors());
        desk::try_on(Some(rig.clone()));
    }

    fn color(&self, which: usize) -> Option<color::Rgb> {
        self.edit.rig().colors[which].or(self.auto[which])
    }
}

#[derive(Default)]
struct Editor {
    work: Option<Work>,
    grid: Grid,
    on_colors: bool,
    more: bool,
    /// The colour being chosen, and where it is in the picker.
    which: usize,
    hsv: [f32; 3],
    hex: String,
    emotion: usize,
    talks: bool,
    mood: Mood,
    time: f32,
    failed: Option<Instant>,
    /// How far the page and the pane's contents have come up, from 0 to 1.
    shown: f32,
    pane: f32,
    scroll: Scroll,
    leaving: bool,
    /// Escape was used up by something on the page.
    stays: bool,
}

/// Where things are on the page.
struct Layout {
    panel: Rect,
    /// The room beside the panel, from left to right.
    zone: [f32; 2],
    /// The face's place, and how big one of its pixels is.
    face: Rect,
    cell: f32,
}

impl Layout {
    fn new(w: f32, h: f32) -> Self {
        let wide = (w * 0.34).round().clamp(148.0, 206.0);
        let model = (w * 0.28).round().clamp(84.0, 280.0);
        let zone = [MARGIN + wide + 8.0, w - model];
        let room = (zone[1] - zone[0]).max(40.0);
        let tall = (h - TOP - BOTTOM).max(SIZE as f32 * 2.0);
        let cell = ((room - 30.0).min(tall) / SIZE as f32).floor().clamp(2.0, 56.0);
        let size = cell * SIZE as f32;
        let face = [zone[0] + half(room - size), TOP + half(tall - size), size, size];
        Self { panel: [MARGIN, MARGIN, wide, h - 2.0 * MARGIN], zone, face, cell }
    }
}

fn say(key: &str) -> String {
    tr(&format!("face.{key}"))
}

fn swatch(ui: &mut Ui<'_>, [x, y]: [f32; 2], size: f32, color: color::Rgb, alpha: f32) {
    ui.fill([x - 1.0, y - 1.0, size + 2.0, size + 2.0], faded(0xFF00_0000, alpha));
    ui.fill([x, y, size, size], faded(color::solid(color), alpha));
}

fn card(ui: &mut Ui<'_>, rect: Rect, alpha: f32) {
    for (rect, color) in kit::card(rect) {
        ui.fill(rect, faded(color, alpha));
    }
}

/// The one after `now` in a list, and after the last the first.
fn next<T: Copy + PartialEq>(all: [T; 3], now: T) -> T {
    all[(all.iter().position(|v| *v == now).unwrap_or(0) + 1) % all.len()]
}

impl Page for Editor {
    fn draw(&mut self, ui: &mut Ui<'_>) -> Go {
        self.time += ui.dt;
        self.shown = approach(self.shown, if self.leaving { 0.0 } else { 1.0 }, ui.dt / if self.leaving { 0.18 } else { 0.3 });
        self.pane = approach(self.pane, 1.0, ui.dt / 0.16);
        if self.leaving && self.shown <= 0.0 {
            return Go::Back;
        }
        if self.work.is_none() {
            self.work = desk::worn().and_then(Work::new);
            self.follow_color();
        }
        let layout = Layout::new(ui.w, ui.h);
        let alpha = soft(self.shown);
        card(ui, layout.panel, alpha);
        let [x, y, wide, _] = layout.panel;
        let title = ui.cut(&say("title"), wide - 2.0 * PAD, "...");
        write(ui, &title, [x + PAD, y + PAD], WHITE, alpha);
        match self.work.take() {
            Some(mut work) => {
                self.keys(ui, &mut work);
                self.panel(ui, &layout, &mut work, alpha);
                self.face(ui, &layout, &mut work, alpha);
                self.work = Some(work);
            }
            None => self.wait(ui, &layout, alpha),
        }
        Go::Stay
    }

    fn view(&self) -> View {
        View::Face
    }

    fn escape(&mut self) -> Go {
        if !std::mem::take(&mut self.stays) {
            let work = self.work.take();
            self.finish(work.as_ref());
            self.work = work;
        }
        Go::Stay
    }

    fn closed(&mut self, _: &dyn mod_api::ClientHost) {
        desk::try_on(None);
    }
}

impl Editor {
    /// Keeps what was changed, and leaves.
    fn finish(&mut self, work: Option<&Work>) {
        let is_kept = work.is_none_or(|w| !w.edit.is_changed() || rig::save(&w.key, w.edit.rig()));
        self.failed = (!is_kept).then(Instant::now);
        self.leaving |= is_kept;
    }

    fn wait(&mut self, ui: &mut Ui<'_>, layout: &Layout, alpha: f32) {
        let [x, y, wide, _] = layout.panel;
        let text = ui.cut(&say("loading"), wide - 2.0 * PAD, "...");
        write(ui, &text, [x + PAD, y + PAD + 16.0], MUTED, alpha);
        let back = Button::new([x + PAD, y + PAD + 34.0, wide - 2.0 * PAD, 20.0], game("gui.back")).icon("back");
        self.leaving |= ui.button(&back.active(!self.leaving).alpha(alpha));
    }

    fn keys(&mut self, ui: &mut Ui<'_>, work: &mut Work) {
        if ui.key("escape").is_some() {
            self.stays = std::mem::take(&mut self.grid.picks) || ui.stop_typing();
        }
        if self.leaving || ui.is_typing() {
            return;
        }
        let has = |held: u32, bit: u32| held & bit != 0;
        let undo = ui.key("z").filter(|&held| has(held, 2));
        if undo.is_some_and(|held| has(held, 1)) || ui.key("y").is_some_and(|held| has(held, 2)) {
            self.step(work, Edit::redo);
        } else if undo.is_some() {
            self.step(work, Edit::undo);
        }
        for (key, way) in [("left", [-1, 0]), ("right", [1, 0]), ("up", [0, -1]), ("down", [0, 1])] {
            let Some(held) = ui.key(key).filter(|_| work.edit.is_markable(work.edit.selected)) else { continue };
            if if has(held, 1) { work.edit.grow(way) } else { work.edit.nudge(way) } {
                work.renew();
            }
        }
    }

    fn step(&mut self, work: &mut Work, step: fn(&mut Edit) -> bool) {
        if step(&mut work.edit) {
            work.renew();
            self.show_color(work);
        }
    }

    /// The panel on the left, with its tabs, what is on them and the buttons to leave.
    fn panel(&mut self, ui: &mut Ui<'_>, layout: &Layout, work: &mut Work, alpha: f32) {
        let [x, y, wide, tall] = layout.panel;
        let (left, inner, live) = (x + PAD, wide - 2.0 * PAD, !self.leaving);
        let each = half(inner - 4.0);
        let top = y + PAD + 18.0;
        let labels = [say("tab.pixels"), say("tab.colours")];
        let is_named = labels.iter().all(|label| ui.width(label) + 28.0 <= each);
        for (i, (label, icon)) in labels.into_iter().zip(["grid", "palette"]).enumerate() {
            let rect = [left + i as f32 * (each + 4.0), top, each, ROW];
            let is_open = self.on_colors == (i == 1);
            let button = if is_named { Button::new(rect, label) } else { Button::new(rect, "").tip(label) };
            if ui.button(&button.icon(icon).active(live).alpha(alpha)) && !is_open {
                (self.on_colors, self.pane, self.scroll, self.grid.picks) = (i == 1, 0.0, Scroll::default(), false);
            }
            if is_open {
                ui.fill([rect[0] + 4.0, top + ROW - 3.0, each - 8.0, 2.0], faded(SELECTED, alpha));
            }
        }
        let end = y + tall - PAD - ROW;
        let area = [left, top + 26.0, inner, (end - 8.0 - top - 26.0).max(1.0)];
        let mut scroll = std::mem::take(&mut self.scroll);
        scroll.show(ui, area, alpha * soft(self.pane), live, |ui, pane| {
            if self.on_colors { self.colors(ui, pane, work) } else { self.pixels(ui, pane, work) }
        });
        self.scroll = scroll;
        let cancel = Button::new([left, end, each, ROW], game("gui.cancel")).active(live).alpha(alpha);
        self.leaving |= ui.button(&cancel);
        let done = Button::new([left + inner - each, end, each, ROW], game("gui.done")).primary(true).active(live).alpha(alpha);
        if ui.button(&done) {
            self.finish(Some(work));
        }
    }

    fn pixels(&mut self, ui: &mut Ui<'_>, pane: &mut Pane, work: &mut Work) {
        for (part, below) in [(LEFT_EYE, 2.0), (RIGHT_EYE, 10.0), (LEFT_BROW, 2.0), (RIGHT_BROW, 10.0), (MOUTH, 10.0)] {
            if part_row(ui, pane, part, work.edit.selected == part) {
                work.edit.selected = part;
            }
            pane.y += 20.0 + below;
        }
        pane.words(ui, &say("hint.mark"), BODY, 5);
        pane.y += 4.0;
        let mut changed = false;
        if !work.edit.is_markable(work.edit.selected) {
            let is_off = work.edit.rig().brows == Brows::None;
            pane.words(ui, &say(if is_off { "brows.notice.none" } else { "brows.notice.auto" }), YELLOW, 3);
            pane.y += 2.0;
            changed |= wide_button(ui, pane, "pencil", say("brows.mark"), 24.0) && work.edit.set_brows(Brows::Zone);
        }
        changed |= wide_button(ui, pane, "reset", say("reset_part"), 20.0) && work.edit.reset_part();
        changed |= wide_button(ui, pane, "reset", say("reset_all"), 26.0) && work.edit.reset();
        if changed {
            work.renew();
            self.show_color(work);
        }
        let rect = [pane.x, pane.y, pane.w, ROW];
        self.more ^= pane.row(ui, rect, false);
        ui.icon("gear", [pane.x + 7.0, pane.y + 1.0], 16.0, pane.alpha);
        write(ui, &say("more"), [pane.x + ICON_TEXT, pane.y + 5.0], WHITE, pane.alpha);
        write(ui, if self.more { "v" } else { ">" }, [pane.x + pane.w - 14.0, pane.y + 5.0], MUTED, pane.alpha);
        pane.y += 22.0;
        if self.more {
            self.rest(ui, pane, work);
        }
        pane.y += 4.0;
    }

    /// What is under "More".
    fn rest(&mut self, ui: &mut Ui<'_>, pane: &mut Pane, work: &mut Work) {
        let rig = work.edit.rig().clone();
        let brows = match rig.brows {
            Brows::Zone => "brows.zone",
            Brows::Auto => "brows.auto",
            Brows::None => "brows.none",
        };
        let hat = match rig.hat {
            Hat::Merge => "hat.merge",
            Hat::Hide => "hat.hide",
            Hat::Keep => "hat.keep",
        };
        let opens = match rig.opens {
            Opens::Vertical => "mouth.vertical",
            Opens::Horizontal => "mouth.horizontal",
            Opens::Both => "mouth.both",
        };
        let mut changed = wide_button(ui, pane, "brow", say(brows), 20.0)
            && work.edit.set_brows(next([Brows::Zone, Brows::Auto, Brows::None], rig.brows));
        changed |= wide_button(ui, pane, "hat", say(hat), 20.0) && work.edit.set_hat(next([Hat::Merge, Hat::Hide, Hat::Keep], rig.hat));
        if wide_button(ui, pane, "mouth", say(opens), 26.0) {
            changed |= work.edit.set_opens(next([Opens::Vertical, Opens::Horizontal, Opens::Both], rig.opens));
            self.talks = true;
        }
        if changed {
            work.renew();
        }
        self.preview(ui, pane, work);
        pane.words(ui, &say("more.view"), MUTED, 1);
        pane.y += 3.0;
        let sight = match self.grid.sight {
            Sight::Original => "stage.original",
            Sight::Bare => "stage.base",
            Sight::Parts => "stage.parts",
        };
        if wide_button(ui, pane, "layers", say(sight), 22.0) {
            self.grid.sight = next([Sight::Original, Sight::Bare, Sight::Parts], self.grid.sight);
        }
    }

    /// The face moving, with an emotion to choose.
    fn preview(&mut self, ui: &mut Ui<'_>, pane: &mut Pane, work: &Work) {
        pane.words(ui, &say("more.preview"), MUTED, 1);
        pane.y += 3.0;
        let (x, y, w) = (pane.x, pane.y, pane.w);
        let button = |rect: Rect, icon: &str, tip: &str| Button::new(rect, "").icon(icon).tip(say(tip)).active(pane.live);
        let count = EMOTIONS.len();
        if pane.button(ui, button([x, y, 20.0, ROW], "back", "emotion_prev")) {
            self.emotion = (self.emotion + count - 1) % count;
        }
        let name = say(&format!("emotion.{}", EMOTIONS[self.emotion]));
        let is_next = pane.button(ui, Button::new([x + 22.0, y, w - 44.0, ROW], name).active(pane.live));
        if pane.button(ui, button([x + w - 20.0, y, 20.0, ROW], "next", "emotion_next")) || is_next {
            self.emotion = (self.emotion + 1) % count;
        }
        pane.y += 20.0;
        self.talks ^= wide_button(ui, pane, "talk", say(if self.talks { "talking_on" } else { "talking_off" }), 22.0);
        let said = if self.talks { talk::sample(self.time) } else { [0.0; 2] };
        let picture = self.mood.show_saying(&work.face, EMOTIONS[self.emotion], self.time, said).picture();
        let size = (w - 20.0).clamp(48.0, 96.0);
        ui.fill([x - 1.0, pane.y - 1.0, size + 2.0, size + 2.0], faded(0xFF00_0000, pane.alpha));
        grid::picture(ui, &picture, DRAWN, [x, pane.y, size], pane.alpha);
        if work.edit.rig().hat == Hat::Keep {
            grid::picture(ui, &work.layers[1], SIZE as usize, [x, pane.y, size], pane.alpha);
        }
        pane.y += size + 8.0;
    }

    fn colors(&mut self, ui: &mut Ui<'_>, pane: &mut Pane, work: &mut Work) {
        for which in 0..COLORS.len() {
            if color_row(ui, pane, work, which, self.which == which) {
                (self.which, self.grid.picks) = (which, false);
                self.show_color(work);
            }
            pane.y += 24.0;
        }
        pane.y += 6.0;
        self.picker(ui, pane, work);
        self.hex_row(ui, pane, work);
        let each_row = ((pane.w + 2.0) / 16.0).floor().max(4.0) as usize;
        for (i, color) in PALETTE.into_iter().enumerate() {
            let at = [pane.x + (i % each_row * 16) as f32, pane.y + (i / each_row * 16) as f32];
            let rect = [at[0], at[1], 14.0, 14.0];
            if pane.button(ui, Button::new(rect, "").quiet().tip(color::hex(color)).active(pane.live)) {
                self.choose(work, Some(color));
            }
            swatch(ui, [at[0] + 1.0, at[1] + 1.0], 12.0, color, pane.alpha);
        }
        pane.y += (PALETTE.len().div_ceil(each_row) * 16) as f32 + 6.0;
        let end = pane.y + 18.0;
        let rect = [pane.x, pane.y, pane.w, 20.0];
        self.grid.picks ^= pane.button(ui, Button::new(rect, say("color.pick")).icon("eyedropper").active(pane.live));
        if self.grid.picks {
            ui.fill([pane.x, end, pane.w, 2.0], faded(YELLOW, pane.alpha));
        }
        pane.y += 26.0;
    }

    /// The square of shades and the bar of hues.
    fn picker(&mut self, ui: &mut Ui<'_>, pane: &mut Pane, work: &mut Work) {
        const COLUMNS: usize = 40;
        let size = (pane.w - 16.0).clamp(40.0, 84.0);
        let (x, y, alpha) = (pane.x + 1.0, pane.y + 1.0, pane.alpha);
        let (shades, hues) = ([x, y, size, size], [x + size + 4.0, y, 10.0, size]);
        let share = |at: f32, from: f32| ((at - from) / (size - 1.0)).clamp(0.0, 1.0);
        let to = if !pane.live {
            None
        } else if let Some([mx, my]) = ui.dragged(shades) {
            Some([self.hsv[0], share(mx, x), 1.0 - share(my, y)])
        } else {
            ui.dragged(hues).map(|[_, my]| [share(my, y) * 0.9999, self.hsv[1], self.hsv[2]])
        };
        if let Some(hsv) = to {
            self.hsv = hsv;
            if work.edit.set_color(self.which, Some(color::from_hsv(hsv)), true) {
                work.renew();
            }
            self.write_hex(work);
        } else if !ui.is_typing() {
            work.edit.end_drag();
        }
        let [hue, full, light] = self.hsv;
        let wide = size / COLUMNS as f32;
        for i in 0..COLUMNS {
            let top = color::solid(color::from_hsv([hue, i as f32 / (COLUMNS - 1) as f32, 1.0]));
            ui.draw.fill_gradient([x + i as f32 * wide, y, wide, size], faded(top, alpha), faded(0xFF00_0000, alpha));
        }
        for i in 0..6 {
            let [top, bottom] = [i, i + 1].map(|k| faded(color::solid(color::from_hsv([k as f32 / 6.0, 1.0, 1.0])), alpha));
            ui.draw.fill_gradient([hues[0], y + i as f32 * size / 6.0, 10.0, size / 6.0], top, bottom);
        }
        for [x, y, w, h] in [shades, hues] {
            ui.outline([x - 1.0, y - 1.0, w + 2.0, h + 2.0], faded(0xFF00_0000, alpha));
        }
        let at = [x + (full * (size - 1.0)).round(), y + ((1.0 - light) * (size - 1.0)).round()];
        let line = faded(if light > 0.6 && full < 0.4 { 0xFF00_0000 } else { WHITE }, alpha);
        ui.fill([at[0] - 3.0, at[1], 7.0, 1.0], line);
        ui.fill([at[0], at[1] - 3.0, 1.0, 7.0], line);
        let at = y + (hue * (size - 1.0)).round();
        ui.fill([hues[0] - 2.0, at, 14.0, 1.0], faded(WHITE, alpha));
        ui.fill([hues[0] - 2.0, at + 1.0, 14.0, 1.0], faded(0xFF00_0000, alpha));
        pane.y += size + 8.0;
    }

    /// The colour in writing, and the button for the skin's own.
    fn hex_row(&mut self, ui: &mut Ui<'_>, pane: &mut Pane, work: &mut Work) {
        let wide = pane.w.min(68.0);
        let before = self.hex.clone();
        ui.field([pane.x, pane.y, wide, ROW], &say("color.hex"), &mut self.hex, 7, pane.alpha);
        if self.hex != before {
            let digits: String = self.hex.chars().filter(char::is_ascii_hexdigit).take(6).collect();
            self.hex = if self.hex.starts_with('#') { format!("#{digits}") } else { digits };
            if let Some(color) = color::from_hex(&self.hex) {
                self.hsv = color::to_hsv(color);
                if work.edit.set_color(self.which, Some(color), true) {
                    work.renew();
                }
            }
        }
        let is_own = work.edit.rig().colors[self.which].is_none();
        let rect = [pane.x + wide + 4.0, pane.y, pane.w - wide - 4.0, ROW];
        if pane.button(ui, Button::new(rect, say("color.auto")).active(pane.live && !is_own)) {
            self.choose(work, None);
        }
        pane.y += 24.0;
    }

    fn choose(&mut self, work: &mut Work, color: Option<color::Rgb>) {
        if work.edit.set_color(self.which, color, false) {
            work.renew();
        }
        self.show_color(work);
    }

    /// Moves the picker to the colour there is.
    fn show_color(&mut self, work: &Work) {
        if let Some(color) = work.color(self.which) {
            self.hsv = color::to_hsv(color);
        }
        self.write_hex(work);
    }

    fn write_hex(&mut self, work: &Work) {
        self.hex = work.color(self.which).map(color::hex).unwrap_or_default();
    }

    fn follow_color(&mut self) {
        if let Some(work) = self.work.take() {
            self.show_color(&work);
            self.work = Some(work);
        }
    }

    /// The face in the middle, to mark the parts on.
    fn face(&mut self, ui: &mut Ui<'_>, layout: &Layout, work: &mut Work, alpha: f32) {
        let [x, y, size, _] = layout.face;
        let left = layout.zone[0].max(x - PAD);
        let right = layout.zone[1].min(x + size + PAD);
        card(ui, [left, y - 16.0 - PAD, right - left, size + 59.0 + 2.0 * PAD], alpha);
        let heading = if self.grid.picks { say("color.picking") } else { trf("face.marking", &[&part_name(work.edit.selected)]) };
        let heading = ui.cut(&heading, right - left - 2.0 * PAD, "...");
        write(ui, &heading, [left + PAD, y - 16.0], if self.grid.picks { YELLOW } else { WHITE }, alpha);
        let picked = self.grid.draw(ui, [x, y], layout.cell, work, alpha, !self.leaving);
        if picked.is_changed {
            work.renew();
        }
        if let Some(color) = picked.color {
            self.choose(work, Some(color));
        }
        // On a small window the face is narrower than two buttons, which then stay on its card.
        let each = (half(size) - 2.0).clamp(46.0, 80.0).min(half(right - left) - 6.0);
        let (middle, below) = (x + half(size), y + size + 10.0);
        let undo = Button::new([middle - each - 2.0, below, each, ROW], say("undo")).icon("undo").active(work.edit.can_undo() && !self.leaving);
        let redo = Button::new([middle + 2.0, below, each, ROW], say("redo")).icon("redo").active(work.edit.can_redo() && !self.leaving);
        if ui.button(&undo.alpha(alpha)) {
            self.step(work, Edit::undo);
        }
        if ui.button(&redo.alpha(alpha)) {
            self.step(work, Edit::redo);
        }
        if self.failed.is_some_and(|at| at.elapsed().as_secs_f32() < STATUS_SECONDS) {
            let text = ui.cut(&say("save_failed"), right - left - 2.0 * PAD, "...");
            write(ui, &text, [left + PAD, y + size + 35.0], ERROR, alpha);
        }
        self.grid.magnify(ui, [x, y], layout.cell, work, alpha);
    }
}

fn part_name(part: usize) -> String {
    say(&format!("p.{}", NAMES[part]))
}

fn part_row(ui: &mut Ui<'_>, pane: &Pane, part: usize, on: bool) -> bool {
    let rect @ [x, y, w, h] = [pane.x, pane.y, pane.w, 20.0];
    let pressed = pane.row(ui, rect, false);
    let color = grid::PART_COLORS[part];
    if on {
        ui.fill(rect, faded(color::solid(color), 0.25 * pane.alpha));
        ui.fill([x, y, 2.0, h], faded(color::solid(color), pane.alpha));
    }
    let icon = match part {
        MOUTH => "mouth",
        part if is_brow(part) => "brow",
        _ => "eye",
    };
    ui.icon(icon, [x + 7.0, y + 2.0], 16.0, pane.alpha);
    let name = ui.cut(&part_name(part), w - ICON_TEXT - 20.0, "...");
    write(ui, &name, [x + ICON_TEXT, y + 6.0], WHITE, pane.alpha);
    swatch(ui, [x + w - 14.0, y + 6.0], 8.0, color, pane.alpha);
    pressed
}

fn color_row(ui: &mut Ui<'_>, pane: &Pane, work: &Work, which: usize, on: bool) -> bool {
    let [x, y, w] = [pane.x, pane.y, pane.w];
    let pressed = pane.row(ui, [x, y, w, 22.0], on);
    ui.icon(if which == rig::BROW { "brow" } else { "eye" }, [x + 7.0, y + 3.0], 16.0, pane.alpha);
    let state = work.edit.rig().colors[which].map_or_else(|| say("color.auto"), color::hex);
    let right = x + w - 6.0 - ui.width(&state);
    let name = ui.cut(&say(&format!("color.{}", COLORS[which])), right - 18.0 - x - ICON_TEXT, "...");
    write(ui, &name, [x + ICON_TEXT, y + 7.0], WHITE, pane.alpha);
    swatch(ui, [right - 14.0, y + 6.0], 10.0, work.color(which).unwrap_or(NO_COLOR), pane.alpha);
    write(ui, &state, [right, y + 7.0], MUTED, pane.alpha);
    pressed
}

/// A button as wide as the pane, with `step` to what is below it.
fn wide_button(ui: &mut Ui<'_>, pane: &mut Pane, icon: &str, label: String, step: f32) -> bool {
    let button = Button::new([pane.x, pane.y, pane.w, ROW], label).icon(icon).active(pane.live);
    pane.y += step;
    pane.button(ui, button)
}
