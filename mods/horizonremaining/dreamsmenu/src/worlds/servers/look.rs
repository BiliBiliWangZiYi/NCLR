// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! How a server's answer looks: its bars, what it says of itself and its picture.
use super::{Server, Status};
use crate::{
    kit::Rect,
    lang::{game, tr, trf},
    ui::{ERROR, MUTED, Ui},
    worlds::{icons, list},
};
use mod_api::DrawContext;

pub const BARS: f32 = 14.0;
pub const LINE: f32 = 9.0;
const UNFILLED: u32 = 0x40FF_FFFF;
const DARK: u32 = 0xFF55_5555;
const COUNT: u32 = 0xFFAA_AAAA;

/// A part of what a server says of itself, in its own colour if it has one.
pub type Piece = (String, Option<u32>);

fn filled(ms: u64) -> usize {
    match ms {
        ..150 => 5,
        150..300 => 4,
        300..600 => 3,
        600..1000 => 2,
        _ => 1,
    }
}

fn color(filled: usize) -> u32 {
    match filled {
        1 => 0xFFF2_5555,
        2 => 0xFFF2_A030,
        3 => 0xFFF2_E055,
        _ => 0xFF55_E060,
    }
}

/// The five bars; while the server hasn't answered they run up and down.
pub fn bars(ui: &mut Ui<'_>, server: &Server, [x, y]: [f32; 2], now: u128) {
    let bar = |i: usize| [x + 3.0 * i as f32, y + 8.0 - 2.0 * i as f32, 2.0, 2.0 + 2.0 * i as f32];
    if server.status == Status::Pinging {
        let step = (now / 110 & 7) as usize;
        let at = if step > 4 { 8 - step } else { step };
        for i in 0..5 {
            let on = i == at || i + 1 == at;
            ui.fill(bar(i), if on { 0xFFA8_B4CC } else { UNFILLED });
        }
        return;
    }
    let filled = if server.status == Status::Online { server.ms.map_or(0, filled) } else { 0 };
    for i in 0..5 {
        ui.fill(bar(i), if i < filled { color(filled) } else { UNFILLED });
    }
    if filled == 0 {
        ui.text("x", [x + 4.0, y + 1.0], 0xFFFF_5555);
    }
}

/// What the bars mean.
pub fn status(server: &Server) -> (String, u32) {
    match (server.status, server.ms) {
        (Status::Pinging, _) => (game("multiplayer.status.pinging"), MUTED),
        (Status::Online, Some(ms)) => (crate::lang::fill(&game("multiplayer.status.ping"), &[&ms]), 0xFFBC_C6D6),
        (Status::OtherVersion, _) => (game("multiplayer.status.incompatible"), ERROR),
        _ => (game("multiplayer.status.no_connection"), MUTED),
    }
}

/// The line under its name over its star.
pub fn summary(server: &Server) -> String {
    if server.lan {
        return game("lanServer.title");
    }
    match (server.status, server.players, server.ms) {
        (Status::Pinging, ..) => game("multiplayer.status.pinging"),
        (Status::OtherVersion, ..) => game("multiplayer.status.incompatible"),
        (Status::Unreachable, ..) => game("multiplayer.status.cannot_connect"),
        (Status::Online, Some([on, most]), Some(ms)) => trf("space.servers.hover.online", &[&on, &most, &ms]),
        (Status::Online, Some([on, most]), None) => trf("space.servers.hover.players", &[&on, &most]),
        (Status::Online, None, Some(ms)) => trf("space.servers.hover.ping", &[&ms]),
        (Status::Online, None, None) => game("multiplayer.status.online"),
    }
}

/// How many play there, ending at `right`; how wide that is.
pub fn players(ui: &mut Ui<'_>, server: &Server, [right, y]: [f32; 2]) -> f32 {
    let Some([on, most]) = server.players else { return 0.0 };
    let parts = [(on.to_string(), COUNT), ("/".to_owned(), DARK), (most.to_string(), COUNT)];
    let wide: f32 = parts.iter().map(|(text, _)| ui.width(text)).sum();
    let mut x = right - wide;
    for (text, color) in parts {
        ui.text(&text, [x, y], color);
        x += ui.width(&text);
    }
    if ui.over([right - wide, y - 1.0, wide, 10.0]) && !server.names.is_empty() {
        ui.tips(server.names.clone());
    }
    wide
}

/// Its own words, or why there are none.
pub fn words(ui: &mut Ui<'_>, server: &Server, [x, y]: [f32; 2], wide: f32, plain: u32) {
    let said = match server.status {
        Status::Pinging => vec![vec![(game("multiplayer.status.pinging"), Some(MUTED))]],
        Status::Unreachable => split(&[(game("multiplayer.status.cannot_connect"), Some(ERROR))], wide, 2, &|t| ui.width(t)),
        _ => split(&server.motd, wide, 2, &|t| ui.width(t)),
    };
    for (i, line) in said.into_iter().enumerate() {
        let mut at = x;
        for (text, color) in line {
            ui.text(&text, [at, y + LINE * i as f32], color.unwrap_or(plain));
            at += ui.width(&text);
        }
    }
}

/// Breaks pieces into at most so many lines, at the spaces where there are any.
fn split(pieces: &[Piece], wide: f32, most: usize, width: &dyn Fn(&str) -> f32) -> Vec<Vec<Piece>> {
    let mut lines = vec![Vec::new()];
    let mut used = 0.0;
    for (text, color) in pieces {
        for (i, part) in text.split('\n').enumerate() {
            if i > 0 {
                lines.push(Vec::new());
                used = 0.0;
            }
            for word in part.split_inclusive(' ') {
                if used > 0.0 && used + width(word.trim_end()) > wide {
                    lines.push(Vec::new());
                    used = 0.0;
                }
                if lines.len() > most {
                    lines.truncate(most);
                    return lines;
                }
                let mut word = word.to_owned();
                // One longer than a line.
                while width(word.trim_end()) > wide && word.pop().is_some() {}
                used += width(&word);
                let line = lines.last_mut().expect("there is always one");
                match line.last_mut() {
                    Some((before, same)) if same == color => before.push_str(&word),
                    _ => line.push((word, *color)),
                }
            }
        }
    }
    lines.truncate(most);
    lines
}

pub fn icon(ui: &mut Ui<'_>, server: &Server, at: [f32; 2]) {
    list::icon(ui, &icon_key(server), at);
}

/// What its picture is asked for by.
pub fn icon_key(server: &Server) -> String {
    format!("{}{}", icons::SERVER, server.address)
}

/// The clock of what moves by itself.
pub fn now() -> u128 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis()
}

/// The address as the player lets it be seen.
pub fn address(server: &Server, hides: bool) -> String {
    if hides { game("selectServer.hiddenAddress") } else { server.shown.clone() }
}

pub fn sprite(draw: &mut dyn DrawContext, name: &str, [x, y]: [f32; 2]) {
    draw.sprite(&format!("server_list/{name}"), [0.0, 0.0, 32.0, 32.0], [x, y, 32.0, 32.0], None);
}

/// Words after which the game's own wouldn't do.
pub fn servers(key: &str) -> String {
    tr(&format!("space.servers.{key}"))
}

pub fn framed(ui: &mut Ui<'_>, rect: Rect, is_picked: bool) {
    if is_picked {
        ui.fill(rect, 0x2BFF_FFFF);
        ui.outline(rect, 0x66FF_FFFF);
    } else if ui.over(rect) {
        ui.fill(rect, 0x16FF_FFFF);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slower_server_has_fewer_bars() {
        assert_eq!([0, 149, 150, 299, 300, 600, 999, 1000, 9999].map(filled), [5, 5, 4, 4, 3, 2, 2, 1, 1]);
    }

    #[test]
    fn words_keep_their_colours_over_lines() {
        let width = |t: &str| t.chars().count() as f32;
        let red = Some(0xFFFF_0000);
        let pieces = [("one two ".to_owned(), None), ("three".to_owned(), red), ("\nfour".to_owned(), red)];
        assert_eq!(
            split(&pieces, 8.0, 3, &width),
            [vec![("one two ".to_owned(), None)], vec![("three".to_owned(), red)], vec![("four".to_owned(), red)]]
        );
        assert_eq!(split(&pieces, 8.0, 1, &width).len(), 1);
        assert_eq!(split(&[("abcdefgh".to_owned(), None)], 5.0, 2, &width), [vec![("abcde".to_owned(), None)]]);
        assert_eq!(split(&[], 5.0, 2, &width).len(), 1);
    }
}
