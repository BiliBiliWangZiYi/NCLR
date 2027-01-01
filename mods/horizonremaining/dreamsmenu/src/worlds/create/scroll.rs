// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! A list that is scrolled smoothly.
use crate::{
    kit::Rect,
    ui::{Ui, faded, inside},
};

const BAR: f32 = 3.0;
const STEP: f32 = 24.0;

#[derive(Default)]
pub struct Scroll {
    at: f32,
    pub(super) to: f32,
    /// How far under the knob's top it is held.
    grip: Option<f32>,
}

/// A row that can be seen now.
pub struct Shown {
    pub index: usize,
    pub rect: Rect,
    pub hovered: bool,
}

fn most(whole: f32, tall: f32) -> f32 {
    (whole - tall).max(0.0)
}

/// The knob's distance from the top, and its height.
fn knob(at: f32, whole: f32, tall: f32) -> [f32; 2] {
    let high = (tall * tall / whole.max(1.0)).floor().min(tall).max(12.0);
    let most = most(whole, tall);
    [if most > 0.0 { ((tall - high) * at / most).floor() } else { 0.0 }, high]
}

impl Scroll {
    /// Brings the row into view at once.
    pub fn reveal(&mut self, index: usize, heights: &[f32], tall: f32) {
        let top: f32 = heights.iter().take(index).sum();
        let bottom = top + heights.get(index).copied().unwrap_or(0.0);
        let to = if top < self.to { top } else { self.to.max(bottom - tall) };
        self.to = to.clamp(0.0, most(heights.iter().sum(), tall));
        self.at = self.to;
    }

    /// The rows to draw now, clipped to `area` until the caller ends the clip.
    pub fn rows(&mut self, ui: &mut Ui<'_>, area @ [x, y, w, h]: Rect, heights: &[f32], alpha: f32) -> Vec<Shown> {
        let whole: f32 = heights.iter().sum();
        let most = most(whole, h);
        self.to = (self.to - ui.scrolled(area) * STEP).clamp(0.0, most);
        self.at = self.at.min(most);
        let scrolls = most > 0.0;
        let held = scrolls.then(|| ui.dragged([x + w - BAR - 2.0, y, BAR + 2.0, h])).flatten();
        if let Some([_, my]) = held {
            let [top, high] = knob(self.at, whole, h);
            let under = my - y - top;
            let grip = *self.grip.get_or_insert(if (0.0..high).contains(&under) { under } else { (high / 2.0).floor() });
            self.at = ((my - y - grip) / (h - high).max(1.0)).clamp(0.0, 1.0) * most;
            self.to = self.at;
        } else {
            self.grip = None;
            self.at += (self.to - self.at) * (1.0 - 5.0e-4f32.powf(ui.dt));
            if (self.to - self.at).abs() < 0.3 {
                self.at = self.to;
            }
        }
        if scrolls {
            let [top, high] = knob(self.at, whole, h);
            let color = if held.is_some() { 0xFFE0_E0E0 } else { 0xAAC4_C4C4 };
            ui.fill([x + w - BAR, y, BAR, h], faded(0x33FF_FFFF, alpha));
            ui.fill([x + w - BAR, y + top, BAR, high], faded(color, alpha));
        }
        ui.clip(area);
        let wide = if scrolls { w - 6.0 } else { w };
        let mut top = y - self.at.floor();
        let mut shown = Vec::new();
        for (index, &tall) in heights.iter().enumerate() {
            let rect = [x, top, wide, tall];
            if top + tall > y && top < y + h {
                shown.push(Shown { index, rect, hovered: held.is_none() && ui.over(area) && inside([x, top, w, tall], ui.mouse) });
            }
            top += tall;
        }
        shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_knob_goes_from_end_to_end() {
        assert_eq!(knob(0.0, 400.0, 100.0), [0.0, 25.0]);
        assert_eq!(knob(300.0, 400.0, 100.0), [75.0, 25.0]);
        assert_eq!(knob(0.0, 50.0, 100.0), [0.0, 100.0]);
        assert_eq!(knob(9900.0, 10_000.0, 100.0), [88.0, 12.0]);
    }

    #[test]
    fn a_row_is_revealed_and_no_more() {
        let heights = [20.0; 10];
        let mut scroll = Scroll::default();
        scroll.reveal(2, &heights, 60.0);
        assert_eq!(scroll.to, 0.0);
        scroll.reveal(9, &heights, 60.0);
        assert_eq!((scroll.to, scroll.at), (140.0, 140.0));
        scroll.reveal(8, &heights, 60.0);
        assert_eq!(scroll.to, 140.0);
        scroll.reveal(1, &heights, 60.0);
        assert_eq!(scroll.to, 20.0);
    }
}
