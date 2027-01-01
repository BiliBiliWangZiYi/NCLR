// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The card with a server's words, and the buttons under it.
use super::Lost;
use crate::{kit::Rect, ui::{Button, Ui, WHITE, BODY}};

const PAD: f32 = 15.0;
const LINE: f32 = 11.0;
const ROW: f32 = 24.0;
const HEADER: f32 = 40.0;

/// How far the text is scrolled.
#[derive(Default)]
pub struct Scroller {
    offset: f32,
    content: f32,
    view: f32,
}

impl Scroller {
    fn resize(&mut self, content: f32, view: f32) {
        (self.content, self.view) = (content, view);
        self.to(self.offset);
    }
    fn to(&mut self, offset: f32) {
        self.offset = offset.clamp(0.0, self.most());
    }
    fn most(&self) -> f32 {
        (self.content - self.view).max(0.0)
    }
    fn scrolls(&self) -> bool {
        self.content > self.view + 0.5
    }
    pub fn wheel(&mut self, steps: f32) {
        self.to(self.offset - steps * 3.0 * LINE);
    }
    /// Whether the key moves the text.
    pub fn key(&mut self, name: &str) -> bool {
        let page = (self.view - 12.0).max(1.0);
        let to = match name.strip_prefix("key.keyboard.").unwrap_or(name) {
            "page.up" => self.offset - page,
            "page.down" => self.offset + page,
            "home" => 0.0,
            "end" => self.most(),
            _ => return false,
        };
        let scrolls = self.scrolls();
        self.to(to);
        scrolls
    }
    /// Where the knob begins, and how long it is.
    fn knob(&self, track: f32) -> [f32; 2] {
        let long = (track * self.view / self.content).max(10.0);
        [(track - long) * self.offset / self.most(), long]
    }
}

#[derive(Debug, PartialEq)]
struct Layout {
    card: Rect,
    text: Rect,
    buttons: Vec<Rect>,
}

fn card_width(w: f32) -> f32 {
    (w - 24.0).min((w * 0.6).floor().clamp(240.0, 400.0)).max(120.0)
}

/// `words` are the widths of the buttons' labels.
fn layout([w, h]: [f32; 2], lines: usize, words: &[f32]) -> Layout {
    let wide = card_width(w);
    let content = lines as f32 * LINE;
    let below = words.len() as f32 * ROW;
    let available = h - 20.0 - below - 8.0 - HEADER - PAD;
    let view = content.min(available.max(22.0));
    let tall = HEADER + view + PAD;
    let top = ((h - tall - 8.0 - below) / 2.0).floor().max(8.0);
    let left = ((w - wide) / 2.0).floor();
    let button = |(i, words): (usize, &f32)| {
        let across = (words + 28.0).clamp(120.0, wide);
        [((w - across) / 2.0).floor(), top + tall + 8.0 + i as f32 * ROW, across, 20.0]
    };
    Layout {
        card: [left, top, wide, tall],
        text: [left + PAD, top + HEADER, wide - 2.0 * PAD, view],
        buttons: words.iter().enumerate().map(button).collect(),
    }
}

/// Draws it; where its buttons are.
pub fn draw(ui: &mut Ui<'_>, lost: &Lost, scroller: &mut Scroller) -> Vec<Rect> {
    let lines = ui.split(&lost.words, (card_width(ui.w) - 2.0 * PAD).max(40.0));
    let words: Vec<_> = lost.buttons.iter().map(|b| ui.width(&b.label)).collect();
    let at = layout([ui.w, ui.h], lines.len(), &words);
    let [x, y, w, _] = at.card;
    let [left, top, wide, view] = at.text;
    scroller.resize(lines.len() as f32 * LINE, view);
    ui.card(at.card);
    ui.text(&lost.title, [x + PAD, y + PAD], WHITE);
    ui.fill([x + PAD, y + 30.0, w - 2.0 * PAD, 1.0], 0x33FF_FFFF);
    ui.clip(at.text);
    for (i, line) in lines.iter().enumerate() {
        let ly = (top - scroller.offset + i as f32 * LINE).round();
        if ly + 9.0 >= top && ly <= top + view {
            ui.text(line, [left, ly], BODY);
        }
    }
    ui.end_clip();
    if scroller.scrolls() {
        let bar = left + wide + 3.0;
        let [from, long] = scroller.knob(view).map(f32::round);
        ui.fill([bar, top, 3.0, view], 0x22FF_FFFF);
        ui.fill([bar, top + from, 3.0, long], 0x99FF_FFFF);
    }
    for (rect, button) in at.buttons.iter().zip(&lost.buttons) {
        ui.button(&Button::new(*rect, button.label.as_str()).active(button.active));
    }
    at.buttons
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_stays_on_the_screen() {
        for size in [[320.0, 240.0], [534.0, 300.0], [640.0, 360.0], [960.0, 540.0]] {
            for lines in [1, 4, 100] {
                let at = layout(size, lines, &[90.0, 400.0]);
                let last = at.buttons[1];
                assert!(at.card[1] >= 8.0 && last[1] + last[3] <= size[1], "{size:?} {lines} {at:?}");
                assert!(at.buttons.iter().all(|b| b[0] >= 0.0 && b[0] + b[2] <= size[0]));
                assert!(at.card[1] + at.card[3] < at.buttons[0][1]);
            }
        }
    }

    #[test]
    fn the_text_scrolls_no_further_than_its_end() {
        let mut scroller = Scroller::default();
        scroller.resize(200.0, 80.0);
        scroller.wheel(1.0);
        assert_eq!(scroller.offset, 0.0);
        scroller.wheel(-1.0);
        assert_eq!(scroller.offset, 33.0);
        assert!(scroller.key("key.keyboard.end") && scroller.offset == 120.0);
        assert_eq!(scroller.knob(80.0), [48.0, 32.0]);
        assert!(scroller.key("key.keyboard.page.up") && scroller.offset == 52.0);
        assert!(!scroller.key("key.keyboard.a"));
        scroller.resize(40.0, 80.0);
        assert!(scroller.offset == 0.0 && !scroller.key("key.keyboard.end"));
    }
}
