//! `ConfirmationScreen`: "Unsaved Changes" over two vanilla buttons.

use crate::gfx::{Dim, Gfx, LINE_HEIGHT, click_sound, tr};
use crate::widgets::LEFT;

fn buttons(width: i32, height: i32) -> (Dim, Dim) {
    let (x, y) = ((width - 250) / 2, (height - 100) / 2);
    let button_y = y + 100 - 20 - 10;
    let start = x + (250 - (2 * 80 + 10)) / 2;
    (Dim::new(start, button_y, 80, 20), Dim::new(start + 90, button_y, 80, 20))
}

pub(crate) fn render(g: &mut Gfx, width: i32, height: i32, mouse: [f64; 2]) {
    g.menu_background(width, height);
    g.fill(0, 0, width, height, 0xC010_1010);
    let (x, y) = ((width - 250) / 2, (height - 100) / 2);
    g.fill(x, y, x + 250, y + 100, 0xFF1E_1E1E);
    g.frame(x, y, 250, 100, 0xFF3E_3E3E);
    let title = tr("eclipseui.confirm.unsaved_changes.title");
    let message = tr("eclipseui.confirm.unsaved_changes.message");
    let title_x = x + (250 - g.width(&title)) / 2;
    g.text(&title, title_x, y + 10, 0xFFFF_FFFF, false);
    let message_x = x + (250 - g.width(&message)) / 2;
    g.text(&message, message_x, y + 10 + LINE_HEIGHT + 8, 0xFFAA_AAAA, false);
    let (yes, no) = buttons(width, height);
    g.vanilla_button(yes, &tr("eclipseui.confirm.yes"), yes.contains(mouse[0], mouse[1]));
    g.vanilla_button(no, &tr("eclipseui.confirm.no"), no.contains(mouse[0], mouse[1]));
}

/// The answer of a click: `Some(true)` discards.
pub(crate) fn clicked(host: &dyn mod_api::ClientHost, width: i32, height: i32, mouse: [f64; 2], button: i32) -> Option<bool> {
    let (yes, no) = buttons(width, height);
    let answer = if button != LEFT {
        None
    } else if yes.contains(mouse[0], mouse[1]) {
        Some(true)
    } else if no.contains(mouse[0], mouse[1]) {
        Some(false)
    } else {
        None
    };
    if answer.is_some() {
        click_sound(host);
    }
    answer
}
