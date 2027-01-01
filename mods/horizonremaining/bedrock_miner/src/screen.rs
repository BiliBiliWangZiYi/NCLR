//! `gui/GuiConfigs.kt`: the tabs, and the message box shown over the screen.
use std::time::Instant;

use mod_api::{ClientHost, DrawContext, GuiDraw, Text};

use crate::malilib::gfx::MouseEvent;
use crate::malilib::gui::{ConfigScreen, Tab};
use crate::malilib::options::Opt;
use crate::mc::tr;
use crate::options::*;

pub fn mouse(at: [f32; 2], button: i32, modifiers: u32) -> MouseEvent {
    MouseEvent { x: f64::from(at[0]), y: f64::from(at[1]), button: button.max(0) as u32, modifiers }
}

pub fn open(tab: usize) -> ConfigScreen {
    let tab_of = |key: &str, rows: &[&'static Opt]| Tab {
        // The tabs' names live as long as the game; there are five.
        name: Box::leak(tr(&format!("bedrockminer.gui.button.config_gui.{key}"), &[]).into_boxed_str()),
        config_width: 204,
        keybind_search: false,
        rows: rows.to_vec(),
    };
    let tabs = vec![
        tab_of("generic", &GENERIC),
        tab_of("area", &AREA),
        tab_of("automine", &AUTO),
        tab_of("client", &CLIENT),
        tab_of("server", &SERVER_ROWS),
    ];
    let mut screen = ConfigScreen::new(tr("bedrockminer.gui.title.configs", &[]), tabs, tab);
    screen.row_button = Some((&["autoMinePos1", "autoMinePos2"], tr("bedrockminer.gui.button.automine.set_here", &[])));
    screen
}

const BOX_WIDTH: i32 = 400;
const SHOWN_MS: u128 = 5000;

/// `MessageRenderer`: the messages of the last seconds in a box in the middle.
#[derive(Default)]
pub struct Messages(Vec<(String, Instant)>);

impl Messages {
    pub fn add(&mut self, message: String) {
        self.0.push((message, Instant::now()));
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn render(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext) {
        self.0.retain(|m| m.1.elapsed().as_millis() < SHOWN_MS);
        if self.0.is_empty() {
            return;
        }
        let [w, h] = draw.size();
        let cx = crate::malilib::gfx::Cx { host, width: w as i32, height: h as i32 };
        let messages: Vec<Vec<Text>> = self.0.iter().map(|m| cx.split(&Text::literal(m.0.clone()), BOX_WIDTH - 20)).collect();
        let height = messages.iter().map(|m| m.len() as i32 * 10 + 3).sum::<i32>() + 20;
        let (x, mut y) = ((cx.width - BOX_WIDTH) / 2, cx.height / 2 - height / 2);
        let fill = |x0, y0, x1, y1, color| GuiDraw::Fill { x0, y0, x1, y1, color };
        let edge = 0xFF99_9999;
        let mut ops = vec![
            fill(x, y, x + BOX_WIDTH, y + height, edge),
            // The list background under it, at the box's 87% black, is as good as black.
            fill(x + 1, y + 1, x + BOX_WIDTH - 1, y + height - 1, 0xFF04_0404),
        ];
        y += 10;
        for lines in messages {
            for text in lines {
                ops.push(GuiDraw::Text { text, x: x + 10, y, color: 0xFFFF_FFFF, shadow: true });
                y += 10;
            }
            y += 3;
        }
        let _ = draw.gui_paint(&ops);
    }
}
