// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The note over the title when the game is first started with the mod: the menu animates the
//! player's face, which looks wrong on some skins.
use crate::{
    config, cutscene, face, kit,
    kit::Rect,
    lang::{tr, trf},
    loading,
    tips::{self, markup::{self, Run}},
    ui::{BODY, Button, Go, MUTED, OK, Page, Ui, WHITE, approach, faded, half, soft},
};
use mod_api::ClientHost;
use std::sync::atomic::{AtomicBool, Ordering};

const PAD: f32 = 15.0;
const LINE: f32 = 10.0;
/// What the words in yellow are drawn in.
const RISK: u32 = 0xFFFF_FF55;

/// It is opened once, and again at the next start if nothing was answered.
static OPENED: AtomicBool = AtomicBool::new(false);

/// Whether it opens now: true once.
pub fn is_due(host: &dyn ClientHost) -> bool {
    let wanted = config::read(|c| c.enabled && !c.first_launch_done);
    let free = host.local_player().is_none() && !cutscene::holds() && !loading::covers_world();
    wanted && free && !OPENED.swap(true, Ordering::Relaxed)
}

#[derive(Clone, Copy, PartialEq)]
enum Leaves {
    /// To the title.
    Skip,
    /// To the page where the face is set up.
    SetUp,
}

#[derive(Default)]
pub struct FirstLaunch {
    /// How much of the card is there, and how much of the black before the scene is gone.
    alpha: f32,
    gone: f32,
    leaves: Option<Leaves>,
}

/// Where everything is.
struct Layout {
    card: Rect,
    /// The first text, the second, and the row with the switch.
    ys: [f32; 3],
    buttons: [Rect; 2],
}

/// `lines` are the two texts', `beside`: the buttons fit beside each other.
fn layout([w, h]: [f32; 2], lines: [usize; 2], beside: bool) -> Layout {
    let wide = (w - 32.0).clamp(200.0, 340.0);
    let inner = wide - 2.0 * PAD;
    let [first, second] = lines.map(|n| n as f32 * LINE);
    let texts = first + 6.0 + second;
    let whole = PAD + 9.0 + 8.0 + texts + 10.0 + 20.0 + 10.0 + if beside { 20.0 } else { 46.0 } + PAD;
    let tall = whole.min(h - 8.0);
    let (x, y) = (half(w - wide), half(h - tall).max(4.0));
    let text = y + PAD + 9.0 + 8.0;
    let row = text + texts + 10.0;
    let (left, top) = (x + PAD, row + 30.0);
    let each = half(inner - 6.0);
    let buttons = if beside {
        [[left, top, each, 20.0], [left + each + 6.0, top, each, 20.0]]
    } else {
        [[left, top, inner, 20.0], [left, top + 26.0, inner, 20.0]]
    };
    Layout { card: [x, y, wide, tall], ys: [text, text + first + 6.0, row], buttons }
}

impl FirstLaunch {
    fn leave(&mut self, host: &dyn ClientHost, to: Leaves) {
        config::change(host, |c| c.first_launch_done = true);
        self.leaves.get_or_insert(to);
    }

    fn switch(ui: &mut Ui<'_>, rect: Rect, a: f32, live: bool) {
        let [x, y, w, h] = rect;
        let on = config::read(|c| c.face_animations);
        let pressed = ui.button(&Button::new(rect, "").alpha(a).active(true)) && live;
        ui.icon("face", [x + 7.0, y + 2.0], 16.0, a);
        let label = ui.cut(&tr("firstlaunch.switch"), w - 91.0, "…");
        let state = tr(if on { "settings.on" } else { "settings.off" });
        let track = [x + w - 32.0, y + 5.0, 24.0, 10.0];
        if a > 0.04 {
            ui.text(&label, [x + 29.0, y + 6.0], faded(WHITE, a));
            let left = track[0] - 6.0 - ui.width(&state);
            ui.text(&state, [left, y + 6.0], faded(if on { OK } else { MUTED }, a));
        }
        let knob = ui.eased(track, on, 1.0 / 0.15);
        let part = |off: f32, on: f32| (off + (on - off) * knob) as u32;
        let color = 0xFF00_0000 | part(85.0, 76.0) << 16 | part(85.0, 154.0) << 8 | part(85.0, 92.0);
        ui.fill([track[0] - 1.0, y + half(h - 10.0) - 1.0, 26.0, 12.0], faded(0xFF00_0000, a));
        ui.fill(track, faded(color, a));
        ui.fill([track[0] + 1.0 + (knob * 14.0).round(), track[1] + 1.0, 8.0, 8.0], faded(0xFFF0_F0F0, a));
        if pressed {
            config::change(ui.host, |c| {
                c.face_animations = !c.face_animations;
                c.first_launch_done = true;
            });
        }
    }
}

impl Page for FirstLaunch {
    /// It has a black one of its own.
    fn has_backdrop(&self) -> bool {
        false
    }
    fn escape(&mut self) -> Go {
        // `draw` sees the key too, and has somewhere to write the answer.
        Go::Stay
    }
    fn draw(&mut self, ui: &mut Ui<'_>) -> Go {
        if ui.key("escape").is_some() {
            self.leave(ui.host, Leaves::Skip);
        }
        let live = self.leaves.is_none();
        self.alpha = approach(self.alpha, if live { 1.0 } else { 0.0 }, ui.dt / if live { 0.35 } else { 0.2 });
        if !live {
            self.gone = approach(self.gone, 1.0, ui.dt / 0.45);
        }
        if self.gone >= 1.0 {
            // The page for the face takes this one's place.
            return if self.leaves == Some(Leaves::SetUp) { Go::Replace(face::page::page()) } else { Go::Back };
        }
        let whole = [0.0, 0.0, ui.w, ui.h];
        ui.fill(whole, faded(0xFF00_0000, 1.0 - soft(self.gone)));
        let a = soft(self.alpha);
        let wide = (ui.w - 32.0).clamp(200.0, 340.0) - 2.0 * PAD;
        let body = trf("firstlaunch.body1", &[&format!("**{}**", tr("firstlaunch.risk"))]);
        let texts: [Vec<Vec<Run>>; 2] =
            [body, tr("firstlaunch.body2")].map(|text| markup::wrap(&text, wide, |text, strong| tips::width(ui.draw, text, strong)));
        let labels = [tr("firstlaunch.setup"), tr("firstlaunch.skip")];
        let beside = labels.iter().all(|label| ui.width(label) + 44.0 <= half(wide - 6.0));
        let at = layout([ui.w, ui.h], [texts[0].len(), texts[1].len()], beside);
        let [x, y, w, h] = at.card;
        ui.fill([x + 4.0, y + 4.0, w, h], faded(0x6600_0000, a));
        ui.fill(at.card, faded(0xFF2A_2A2C, a));
        for (rect, color) in kit::frame(at.card, faded(0x40FF_FFFF, a)) {
            ui.fill(rect, color);
        }
        if a > 0.04 {
            ui.text(&tr("firstlaunch.title"), [x + PAD, y + PAD], faded(WHITE, a));
            for (lines, top) in texts.iter().zip(at.ys) {
                for (i, line) in lines.iter().enumerate() {
                    let colors = [BODY, RISK].map(|color| faded(color, a));
                    tips::write(ui.draw, line, [x + PAD, top + i as f32 * LINE], colors, false);
                }
            }
        }
        Self::switch(ui, [x + PAD, at.ys[2], wide, 20.0], a, live);
        let [setup, skip] = labels;
        if ui.button(&Button::new(at.buttons[0], setup).icon("pencil").primary(true).alpha(a)) && live {
            self.leave(ui.host, Leaves::SetUp);
        }
        if ui.button(&Button::new(at.buttons[1], skip).icon("next").alpha(a)) && live {
            self.leave(ui.host, Leaves::Skip);
        }
        Go::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_on_the_card() {
        for (size, lines, beside) in [([427.0, 240.0], [1, 1], true), ([320.0, 240.0], [2, 2], false), ([213.0, 240.0], [3, 2], false)] {
            let at = layout(size, lines, beside);
            let [x, y, w, h] = at.card;
            assert!(x >= 0.0 && y >= 4.0 && x + w <= size[0] && y + h <= size[1], "{size:?}");
            assert!(at.buttons.iter().all(|b| b[0] >= x + PAD && b[0] + b[2] <= x + w - PAD + 1.0 && b[1] + b[3] <= y + h), "{size:?}");
            assert!(at.ys[2] + 20.0 < at.buttons[0][1]);
        }
    }
}
