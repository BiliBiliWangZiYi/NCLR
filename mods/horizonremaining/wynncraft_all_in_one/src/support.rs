//! Where players can support the mod: a page in the menu and a button on the title screen.
use crate::compat::ClientCompat as _;
use crate::paint::{GOLD, GREY, WHITE};
use mod_api::{ClientHost, CursorShape, DrawContext, Text};

pub const PAGE: &str = "https://ko-fi.com/csanad213_wynncraft_all_in_one";
pub const LABEL: &str = "Support on Ko-fi";
const TITLE: &str = "Support Wynncraft All in One";

/// The page's text. Answers where its button goes.
pub fn draw_page(draw: &mut dyn DrawContext, [x, y, width, height]: [f32; 4]) -> [f32; 4] {
    const LINES: [(&str, u32); 7] = [
        (TITLE, GOLD),
        ("", WHITE),
        ("This mod is free and open source, and stays that way.", WHITE),
        ("If you like it, you can buy its maker a coffee.", WHITE),
        ("Nothing in the mod is locked behind it.", WHITE),
        ("", WHITE),
        ("Unofficial: not made by Wynncraft, Wynntils or the other mods it has parts from.", GREY),
    ];
    let mut top = y + (height * 0.2).round();
    for (line, colour) in LINES {
        draw.text(line, [x + (width - draw.text_width(line)) / 2.0, top], colour, true);
        top += 12.0;
    }
    [x + width / 2.0 - 75.0, top + 8.0, 150.0, 20.0]
}

fn title_rect(draw: &dyn DrawContext) -> [f32; 4] {
    let wide = draw.text_width(TITLE) + 12.0;
    [draw.size()[0] - wide - 4.0, 4.0, wide, 20.0]
}

/// The button on the title screen. Answers where it is.
pub fn draw_title(draw: &mut dyn DrawContext, mouse: [f32; 2]) -> [f32; 4] {
    let rect = title_rect(draw);
    let over = crate::world::inside(rect, mouse);
    let _ = draw.widget_button(rect, &Text::literal(TITLE), true, over);
    if over {
        draw.request_cursor(CursorShape::PointingHand);
    }
    rect
}

/// The game asks the player before it opens the page.
pub fn open(host: &dyn ClientHost) -> bool {
    host.open_url(PAGE)
}
