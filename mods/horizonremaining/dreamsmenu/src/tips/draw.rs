// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Draws the tips over everything else, and takes the clicks on them.
use super::{ACT, MOST, Slot, TOASTS, Tip, Tips, markup::{self, Run}, tips};
use crate::{
    cutscene, kit,
    kit::Rect,
    lang::{game, tr},
    loading,
    ui::{WHITE, half, inside},
    worlds,
};
use mod_api::{ClientHost, DrawContext, GuiDraw, Text, text::TextStyle};
use std::{sync::atomic::Ordering, time::Instant};

pub const WIDTH: f32 = 172.0;
pub const MARGIN: f32 = 4.0;
/// A window narrower than this has room for two.
const NARROW: f32 = 320.0;
const GAP: f32 = 4.0;
/// The height of a place for one of the game's own toasts.
const TOAST: f32 = 32.0;
const PAD: f32 = 15.0;
const ICON: f32 = 16.0;
const LINE: f32 = 10.0;
const BUTTON: f32 = 14.0;
/// Where the cross is that closes a tip.
const CLOSE: Rect = [146.0, 13.0, 11.0, 11.0];
/// The planets' own buttons are above this.
const SPACE_TOP: f32 = 36.0;
/// And the button that locks the difficulty is, in the options.
const LOCK_TOP: f32 = 57.0;
const LOCK_REACH: f32 = 155.0;

const BODY: u32 = 0xFFBC_C6D6;
const STRONG: u32 = 0xFFFF_D34D;
const MUTED: u32 = 0xFF8E_9AB0;

const CINEMA: ([&str; 8], &[(char, u32)]) = (
    ["KWKWKWKW", "KWKWKWKW", "GGGGGGGG", "GBBBBBBG", "GBBBBBBG", "GBBBBBBG", "GBBBBBBG", "GGGGGGGG"],
    &[('K', 0xFF1B_1F2B), ('W', 0xFFE8_ECF4), ('G', 0xFF8E_9AB0), ('B', 0xFF2B_3550)],
);
const MUSIC: ([&str; 8], &[(char, u32)]) = (
    ["...MMMMM", "...MMMMM", "...MM..M", "...MM...", ".MMMM...", "MMMMM...", "MMMMM...", ".MMM...."],
    &[('M', 0xFFFF_8AD8)],
);

/// Where everything on a tip is, from its left top.
pub struct Layout {
    /// The words it was made for: another language has others.
    words: [String; 3],
    title: Vec<Vec<Run>>,
    header: f32,
    body: Vec<Vec<Run>>,
    body_y: f32,
    button: Rect,
    height: f32,
}

/// Bold letters are a pixel wider.
pub fn width(draw: &dyn DrawContext, text: &str, strong: bool) -> f32 {
    draw.text_width(text) + if strong { text.chars().count() as f32 } else { 0.0 }
}

impl Layout {
    fn new(draw: &dyn DrawContext, words: [String; 3]) -> Self {
        let inner = WIDTH - PAD * 2.0;
        let measure = |text: &str, strong: bool| width(draw, text, strong);
        let title = format!("**{}**", words[0].replace("**", ""));
        let mut title = markup::wrap(&title, inner - ICON - 6.0 - CLOSE[2] - 1.0, measure);
        title.truncate(2);
        let header = (title.len() as f32 * LINE).max(ICON);
        let body = if words[1].is_empty() { Vec::new() } else { markup::wrap(&words[1], inner, measure) };
        let body_y = PAD + header + if body.is_empty() { 0.0 } else { 7.0 };
        let button_y = body_y + body.len() as f32 * LINE + 10.0;
        let button = [PAD, button_y, (draw.text_width(&words[2]) + 12.0).min(inner), BUTTON];
        Self { words, title, header, body, body_y, button, height: button_y + BUTTON + PAD }
    }
}

impl Slot {
    fn words(&self) -> [String; 3] {
        let id = self.tip.id();
        [tr(&format!("{id}.title")), tr(&format!("{id}.text")), game(self.tip.act().1)]
    }
    fn measure(&mut self, draw: &dyn DrawContext) -> f32 {
        let words = self.words();
        if self.layout.as_ref().is_none_or(|known| known.words != words) {
            self.layout = Some(Layout::new(draw, words));
        }
        self.height()
    }
    fn height(&self) -> f32 {
        self.layout.as_ref().map_or(0.0, |layout| layout.height)
    }
    fn place(&self, aside: f32, w: f32) -> Rect {
        let x = (w - MARGIN - WIDTH + self.away(aside) * (WIDTH + 12.0)).round();
        [x, self.y.unwrap_or(self.goal).round(), WIDTH, self.height()]
    }
}

/// How much is taken at the top of the open screen.
fn reserved(screen: Option<&str>, in_world: bool, w: f32) -> f32 {
    match screen {
        _ if worlds::is_up() && !in_world => SPACE_TOP,
        Some("options") if in_world && half(w) + LOCK_REACH > w - MARGIN - WIDTH => LOCK_TOP,
        _ => MARGIN,
    }
}

/// Where the game's own toasts have the last of the `slots` they use, one bit each, there is room under it.
fn below_toasts(slots: u32) -> f32 {
    MARGIN + (u32::BITS - slots.leading_zeros()) as f32 * TOAST
}

/// `hides`: the player hid what is over the world.
pub fn draw(host: &dyn ClientHost, draw: &mut dyn DrawContext, hides: bool) {
    let mut tips = tips();
    let now = Instant::now();
    let last = tips.last.replace(now);
    if tips.slots.is_empty() {
        return;
    }
    let in_world = host.local_player().is_some();
    if cutscene::thrown::is_up() || cutscene::holds() || loading::covers_world() || in_world && hides {
        (tips.last, tips.live) = (None, false);
        return;
    }
    let dt = last.map_or(0.0, |last| (now - last).as_secs_f32());
    let [w, h] = draw.size();
    tips.width = w;
    let screen = host.current_screen().map(|screen| screen.id);
    let screen = screen.as_deref().filter(|id| !in_world || !matches!(*id, "" | "playing" | "none"));
    let free = !in_world || screen.is_some();
    let top = reserved(screen, in_world, w).max(below_toasts(TOASTS.load(Ordering::Relaxed)));
    tips.arrange(draw, [w, h], top, dt);
    let mouse = if free && !tips.waits() { crate::pointer() } else { [-1.0; 2] };
    let aside = tips.aside;
    for slot in &mut tips.slots {
        slot.hovered = !slot.closing && !slot.hidden && slot.enter > 0.5 && inside(slot.place(aside, w), mouse);
    }
    tips.update(dt, free);
    tips.live = free && !tips.waits();
    let aside = tips.aside;
    let shown = tips.slots.iter().filter(|slot| !slot.hidden || slot.closing);
    shown.for_each(|slot| card(draw, slot, slot.place(aside, w), mouse));
    let held = tips.slots.iter().filter(|slot| slot.hidden && !slot.closing).count();
    let last = tips.slots.iter().rfind(|slot| !slot.hidden && !slot.closing);
    if let Some(slot) = last.filter(|_| held > 0) {
        badge(draw, slot.place(aside, w), h, held);
    }
}

impl Tips {
    /// Finds everyone's place, one under the other from `top` on.
    fn arrange(&mut self, draw: &dyn DrawContext, [w, h]: [f32; 2], top: f32, dt: f32) {
        let base = self.base.get_or_insert(top);
        *base += (top - *base) * (1.0 - (-10.0 * dt.min(0.25)).exp());
        let (mut at, mut full, mut shown) = (*base, false, 0);
        for slot in &mut self.slots {
            let height = slot.measure(draw);
            if slot.closing {
                if !slot.hidden {
                    at = at.max(slot.y.unwrap_or(at) + height + GAP);
                }
                continue;
            }
            let most = if w < NARROW { 2 } else { MOST };
            full |= shown > 0 && at + height > h - MARGIN || shown >= most;
            slot.hidden = full;
            if !full {
                slot.goal = at;
                at += height + GAP;
                shown += 1;
            }
        }
    }
}

fn card(draw: &mut dyn DrawContext, slot: &Slot, rect: Rect, mouse: [f32; 2]) {
    let Some(layout) = &slot.layout else { return };
    let [x, y, w, h] = rect;
    draw.fill(rect, 0xB00B_0F1E);
    kit::card(rect).into_iter().for_each(|(rect, color)| draw.fill(rect, color));
    let (rows, palette) = if slot.tip == Tip::Cutscene { CINEMA } else { MUSIC };
    for (row, line) in rows.iter().enumerate() {
        for (column, c) in line.chars().enumerate() {
            if let Some((_, color)) = palette.iter().find(|(name, _)| *name == c) {
                draw.fill([x + PAD + column as f32 * 2.0, y + PAD + row as f32 * 2.0, 2.0, 2.0], *color);
            }
        }
    }
    let lines = layout.title.len() as f32;
    let top = y + PAD + half(layout.header - lines * LINE) + if lines == 1.0 { 1.0 } else { 0.0 };
    for (i, line) in layout.title.iter().enumerate() {
        write(draw, line, [x + PAD + ICON + 6.0, top + i as f32 * LINE], [WHITE; 2], true);
    }
    let live = !slot.closing && slot.enter > 0.5;
    let over = |[ox, oy, w, h]: Rect| live && inside([x + ox, y + oy, w, h], mouse);
    cross(draw, [x + CLOSE[0], y + CLOSE[1]], over(CLOSE));
    for (i, line) in layout.body.iter().enumerate() {
        write(draw, line, [x + PAD, y + layout.body_y + i as f32 * LINE], [BODY, STRONG], true);
    }
    let [bx, by, bw, bh] = layout.button;
    button(draw, [x + bx, y + by, bw, bh], &layout.words[2], over(layout.button));
    let long = ((w - 8.0) * slot.remaining()).round();
    if long > 0.0 && !slot.closing {
        draw.fill([x + 4.0, y + h - 3.0, long, 1.0], if slot.hovered { 0x40FF_D34D } else { 0x70FF_D34D });
    }
}

/// Draws a line of words, the strong ones bold; `colors` are for the others and for them.
pub fn write(draw: &mut dyn DrawContext, line: &[Run], [mut x, y]: [f32; 2], colors: [u32; 2], shadow: bool) {
    for run in line {
        let color = colors[usize::from(run.strong)];
        if run.strong {
            let mut style = TextStyle::default();
            style.bold = Some(true);
            let text = Text::literal(run.text.as_str()).with_style(style);
            drop(draw.gui_paint(&[GuiDraw::Text { text, x: x as i32, y: y as i32, color, shadow }]));
        } else {
            draw.text(&run.text, [x, y], color, shadow);
        }
        x += width(draw, &run.text, run.strong);
    }
}

fn cross(draw: &mut dyn DrawContext, [x, y]: [f32; 2], over: bool) {
    if over {
        draw.fill([x, y, CLOSE[2], CLOSE[3]], 0x33FF_FFFF);
    }
    let color = if over { WHITE } else { MUTED };
    for i in 0..7 {
        let i = i as f32;
        draw.fill([x + 2.0 + i, y + 2.0 + i, 1.0, 1.0], color);
        if i != 3.0 {
            draw.fill([x + 8.0 - i, y + 2.0 + i, 1.0, 1.0], color);
        }
    }
}

fn button(draw: &mut dyn DrawContext, rect: Rect, label: &str, over: bool) {
    let [x, y, w, h] = rect;
    draw.fill(rect, 0xFF20_5828);
    draw.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], if over { 0xFF4C_9A5C } else { 0xFF40_8850 });
    draw.fill([x + 1.0, y + 1.0, w - 2.0, 1.0], if over { 0xFF78_E088 } else { 0xFF60_C870 });
    let mut label = label.to_owned();
    while draw.text_width(&label) > w - 6.0 && label.pop().is_some() {}
    let left = x + half(w - draw.text_width(&label));
    draw.text(&label, [left, y + half(h - 8.0)], 0xFFF0_F0F0, true);
}

/// How many there is no room for, under the last one that is shown.
fn badge(draw: &mut dyn DrawContext, [x, y, w, h]: Rect, bottom: f32, count: usize) {
    let text = format!("+{count}");
    let (wide, tall) = (draw.text_width(&text) + 10.0, 11.0);
    let left = x + w - 6.0 - wide;
    let top = if y + h + 2.0 + tall > bottom - 1.0 { y + h - tall - 6.0 } else { y + h + 2.0 };
    draw.fill([left, top, wide, tall], 0xD00B_0F1E);
    for edge in [[left, top, wide, 1.0], [left, top + tall - 1.0, wide, 1.0], [left, top, 1.0, tall], [left + wide - 1.0, top, 1.0, tall]] {
        draw.fill(edge, 0x40FF_FFFF);
    }
    draw.text(&text, [left + 5.0, top + 2.0], STRONG, true);
}

/// A button of the mouse went down or up. True if that was on a tip, and nobody else is to know.
pub fn press(button: i32, down: bool) -> bool {
    let mut tips = tips();
    if !down {
        return tips.swallowed.take_if(|swallowed| *swallowed == button).is_some();
    }
    if !tips.live {
        return false;
    }
    let (mouse, w, aside) = (crate::pointer(), tips.width, tips.aside);
    let on = |slot: &&mut Slot| !slot.closing && !slot.hidden && slot.enter >= 0.5 && inside(slot.place(aside, w), mouse);
    let Some(slot) = tips.slots.iter_mut().find(on) else { return false };
    let [x, y, ..] = slot.place(aside, w);
    let over = |[ox, oy, w, h]: Rect| inside([x + ox, y + oy, w, h], mouse);
    let acts = slot.layout.as_ref().is_some_and(|layout| over(layout.button));
    if button == 0 && (acts || over(CLOSE)) {
        slot.closing = true;
        if acts {
            *ACT.lock().unwrap_or_else(|e| e.into_inner()) = Some(slot.tip.act().0);
        }
    }
    tips.swallowed = Some(button);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tips_stand_under_the_games_own_toasts() {
        assert_eq!(below_toasts(0), MARGIN);
        assert_eq!(below_toasts(0b1), MARGIN + 32.0);
        // The free place above a toast is not enough for a tip.
        assert_eq!(below_toasts(0b10), MARGIN + 64.0);
    }
}
