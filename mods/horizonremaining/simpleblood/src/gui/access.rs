//! `ConfigAccess.java`, `BloodButton.java`, `FabricConfigAccessHook.java`: the ways to the settings.

use std::sync::PoisonError;

use mod_api::{ClientHost, Command, DrawContext, Text};

use super::gfx::{Cx, Gfx, t};
use super::{Ask, REPLIES, ask, screen};
use crate::config;

const ROOT: &str = "simpleblood";
/// `BloodClearing.MIN_RADIUS`, `MAX_RADIUS`
const RADIUS: std::ops::RangeInclusive<f64> = 1.0..=64.0;

pub fn commands() -> [Command; 5] {
    ["simpleblood", "simpleblood clear", "simpleblood clear look", "simpleblood clear <radius:number>", "simpleblood reset"]
        .map(Command::new)
}

/// True when the line was one of these.
pub fn run(line: &str) -> bool {
    match line.trim_start_matches('/').split_whitespace().collect::<Vec<_>>()[..] {
        [ROOT] => ask(Ask::Open),
        [ROOT, "clear"] => {
            ask(Ask::Clear);
            super::reply("simpleblood.command.cleared", vec![]);
        }
        [ROOT, "clear", "look"] => ask(Ask::ClearLooking),
        [ROOT, "clear", radius] => match radius.parse::<f64>() {
            Ok(r) if RADIUS.contains(&r) => ask(Ask::ClearAround(r)),
            // `DoubleArgumentType`: too small, too big.
            Ok(r) if r < *RADIUS.start() => super::reply("argument.double.low", vec!["1.0".into(), format!("{r:?}")]),
            Ok(r) if r > *RADIUS.end() => super::reply("argument.double.big", vec!["64.0".into(), format!("{r:?}")]),
            _ => return false,
        },
        [ROOT, "reset"] => super::reply("simpleblood.command.reset", vec![]),
        _ => return false,
    }
    true
}

pub fn tick(host: &mut dyn ClientHost) {
    let replies = std::mem::take(&mut *REPLIES.lock().unwrap_or_else(PoisonError::into_inner));
    for (key, args) in replies {
        let args = args.into_iter().map(Text::literal).collect();
        if let Err(e) = host.chat_line(Text::translate(key, args)) {
            log::warn!("Simple Blood: could not answer in the chat: {e:?}");
        }
    }
    screen::tick(host);
}

thread_local! {
    /// The GUI's size when the button was last drawn.
    static SIZE: std::cell::Cell<[i32; 2]> = const { std::cell::Cell::new([0; 2]) };
}

const W: i32 = 44;
const H: i32 = 20;
const BASE: u32 = 0xFF9E1818;
const LIGHT: u32 = 0xFFC42A2A;
const DARK: u32 = 0xFF6E0C0C;

/// Where `place` finds room on the title and pause screens: the grid's right side, at its top.
fn spot(id: &str, [width, height]: [i32; 2]) -> Option<[i32; 2]> {
    if !config::get().general.menu_button {
        return None;
    }
    let y = match id {
        "title" => height / 4 + 48,
        "paused" => (height - 166) / 4 + 122,
        _ => return None,
    };
    Some([width / 2 + 108, y])
}

fn over([x, y]: [i32; 2], mouse: [f32; 2]) -> bool {
    mouse[0] >= x as f32 && mouse[0] < (x + W) as f32 && mouse[1] >= y as f32 && mouse[1] < (y + H) as f32
}

pub fn draw_button(host: &dyn ClientHost, draw: &mut dyn DrawContext, id: &str, mouse: [f32; 2]) {
    let [width, height] = draw.size().map(|v| v as i32);
    SIZE.set([width, height]);
    let Some([x, y]) = spot(id, [width, height]) else { return };
    let hovered = over([x, y], mouse);
    let g = &mut Gfx { cx: Cx { host, width, height }, draw };
    g.button(x, y, W, H, true, hovered);
    g.text_centered(&t(host, "simpleblood.button.blood"), x + W / 2, y + (H - 8) / 2, 0xFFFFFFFF);
    let mut px = |x: i32, y: i32, argb: u32| g.fill(x, y, x + 1, y + 1, argb);
    for (dx, dy, colour) in [
        (3, 2, BASE), (4, 2, LIGHT),
        (2, 3, DARK), (3, 3, BASE), (4, 3, BASE), (5, 3, DARK),
        (3, 4, DARK), (4, 4, BASE),
        (7, 2, DARK),
        (6, H - 5, DARK), (8, H - 4, BASE), (7, H - 3, DARK),
    ] {
        px(x + dx, y + dy, colour);
    }
    let dx = x + W - 5;
    let len = if hovered { 10 } else { 6 };
    for i in 1..=len {
        px(dx, y + i, if i < 3 { DARK } else { BASE });
    }
    px(dx - 1, y + len + 1, BASE);
    px(dx, y + len + 1, LIGHT);
    px(dx - 1, y + len + 2, DARK);
    px(dx, y + len + 2, BASE);
    px(dx + 3, y + 3, DARK);
    if hovered {
        g.tooltip(&[t(host, "simpleblood.button.simple_blood_settings")], mouse[0] as i32, mouse[1] as i32);
    }
}

pub fn click_button(host: &dyn ClientHost, id: &str, mouse: [f32; 2], button: i32) -> bool {
    let size = SIZE.get();
    let hit = button == 0 && spot(id, size).is_some_and(|at| over(at, mouse));
    if hit {
        Cx { host, width: size[0], height: size[1] }.click();
        ask(Ask::Open);
    }
    hit
}
