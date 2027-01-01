// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! What the original changes on the title screen: everything stands on the left, so the player can be
//! seen, and there is a button for the sound and one for the player's looks.
use crate::{config, lang::{tr, trf}, ui};
use mod_api::{ClientHost, DrawContext, Text};
use std::{sync::Mutex, time::{Duration, Instant}};

/// The middle of the title's buttons.
pub fn middle(width: f32) -> f32 {
    (width * 0.26).round().max(136.0)
}

/// How far they move to the right (never, so it is below 0).
pub fn shift(width: f32) -> f32 {
    middle(width) - (width / 2.0).floor()
}

/// How far up they go, `top` and `bottom` being theirs, to stay off the lines at the bottom.
pub fn lift(height: f32, top: f32, bottom: f32) -> f32 {
    (bottom - (height - 46.0)).min(top - 84.0).max(0.0)
}

/// A box: its left and top, and how wide and tall it is.
type Box4 = [f32; 4];
const SMALL: f32 = 20.0;
const ROW: f32 = 24.0;

/// Where the buttons of the title go, before all of them move to the left and up.
#[derive(Debug, PartialEq)]
pub struct Arranged {
    /// Each of the game's own, in its order.
    pub boxes: Vec<Box4>,
    /// The button for the sound.
    pub sound: Option<Box4>,
    /// The one about this port, in a row of its own under the others.
    pub about: Box4,
}

/// The small buttons stand at the ends of the last two rows: the language and the accessibility
/// beside Options and Quit, and under them the friends and the sound beside the button about this
/// port. Horizon gives them a row of their own above those, which closes. `game` has the buttons as
/// the game places them, by name.
pub fn arrange(game: &[(&str, Box4)], middle: f32) -> Arranged {
    let mut boxes: Vec<Box4> = game.iter().map(|b| b.1).collect();
    let is_last = |name: &str| matches!(name, "menu.options" | "menu.quit");
    let small: Vec<usize> = (0..game.len()).filter(|&i| game[i].1[2] == SMALL).collect();
    let bottom = boxes.iter().map(|b| b[1] + b[3]).fold(0.0, f32::max);
    let Some(last) = game.iter().find(|b| is_last(b.0)).map(|b| b.1[1]) else {
        return Arranged { boxes, sound: None, about: [middle - 100.0, bottom + 4.0, 200.0, 20.0] };
    };
    let row = small.iter().map(|&i| boxes[i][1]).fold(last, f32::min);
    for (i, (name, _)) in game.iter().enumerate() {
        if is_last(name) {
            boxes[i][1] = row;
        }
    }
    let [left, right] = [middle - 100.0 - ROW, middle + 104.0];
    let sound = [right, row + ROW, SMALL, 20.0];
    // One the game may add some day goes on to the right.
    let mut further = right;
    for i in small {
        let at = match game[i].0 {
            "options.language" => [left, row],
            "gui.friends.open" => [left, row + ROW],
            "options.accessibility" => [right, row],
            _ => {
                further += ROW;
                [further, row]
            }
        };
        (boxes[i][0], boxes[i][1]) = (at[0], at[1]);
    }
    Arranged { boxes, sound: Some(sound), about: [middle - 100.0, row + ROW, 200.0, 20.0] }
}

/// Where the button for the player's looks belongs, by the player's feet.
static FEET: Mutex<Option<[f32; 2]>> = Mutex::new(None);
/// Where the button for the sound belongs, beside the small ones.
static SOUND: Mutex<Option<Box4>> = Mutex::new(None);
/// Where the button about this port belongs.
static ABOUT: Mutex<Option<Box4>> = Mutex::new(None);
/// Every button of the title but the one for the looks.
static TAKEN: Mutex<Vec<Box4>> = Mutex::new(Vec::new());

pub fn set_feet(at: Option<[f32; 2]>) {
    *FEET.lock().unwrap_or_else(|e| e.into_inner()) = at;
}
pub fn set_sound(at: Option<Box4>) {
    *SOUND.lock().unwrap_or_else(|e| e.into_inner()) = at;
}
pub fn set_about(at: Option<Box4>) {
    *ABOUT.lock().unwrap_or_else(|e| e.into_inner()) = at;
}
pub fn set_taken(boxes: Vec<Box4>) {
    *TAKEN.lock().unwrap_or_else(|e| e.into_inner()) = boxes;
}

pub fn about() -> Option<Box4> {
    *ABOUT.lock().unwrap_or_else(|e| e.into_inner())
}

fn looks(draw: &dyn DrawContext, [w, h]: [f32; 2]) -> Option<Box4> {
    let [x, y] = (*FEET.lock().unwrap_or_else(|e| e.into_inner()))?;
    let wide = draw.text_width(&tr("skin.button")) + 20.0;
    let left = (x.round() - (wide / 2.0).floor()).min(w - wide - 4.0).max(4.0);
    let taken = TAKEN.lock().unwrap_or_else(|e| e.into_inner());
    Some(clear([left, (y.round() + 4.0).min(h - 36.0), wide, 20.0], &taken, w))
}

/// A button, moved off the `taken` boxes: to the right if the window is wide enough, else up.
fn clear(place: Box4, taken: &[Box4], width: f32) -> Box4 {
    let hits = |[x, y, w, h]: Box4| {
        taken.iter().filter(move |t| x < t[0] + t[2] + 4.0 && t[0] < x + w + 4.0 && y < t[1] + t[3] + 4.0 && t[1] < y + h + 4.0)
    };
    let mut aside = place;
    aside[0] = hits(place).map(|t| t[0] + t[2] + 4.0).fold(place[0], f32::max);
    if aside[0] + aside[2] <= width - 4.0 && hits(aside).next().is_none() {
        return aside;
    }
    let mut up = place;
    // A row at a time; the title has fewer than these.
    for _ in 0..8 {
        match hits(up).map(|t| t[1]).reduce(f32::min) {
            Some(top) => up[1] = top - up[3] - 4.0,
            None => break,
        }
    }
    up
}

fn sound() -> Option<Box4> {
    *SOUND.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a click in the scene would do with snow, and when that was last so.
#[derive(Clone, Copy, PartialEq)]
enum Snow {
    PickUp,
    Aim,
    LetGo,
}

static SNOW: Mutex<Option<(Snow, Instant)>> = Mutex::new(None);

fn snow(now: Snow) {
    *SNOW.lock().unwrap_or_else(|e| e.into_inner()) = Some((now, Instant::now()));
}
/// The mouse is over snow the player can pick up.
pub fn set_snow(over: bool) {
    let aiming = SNOW.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|(s, at)| s != Snow::PickUp && at.elapsed() < HINT);
    if over && !aiming {
        snow(Snow::PickUp);
    }
}
/// The player aims a snowball, the mouse button still down or not.
pub fn set_aiming(held: bool) {
    snow(if held { Snow::LetGo } else { Snow::Aim });
}
/// The hint stays this long after its reason went.
const HINT: Duration = Duration::from_millis(120);

#[derive(Default)]
pub struct Title {
    /// How far the hint about the snow has come up.
    hint: f32,
    /// Where the button for the looks was last drawn.
    looks: Option<Box4>,
}

#[derive(PartialEq)]
pub enum Click {
    Missed,
    Taken,
    Looks,
    About,
}

/// What a click on one of the mod's own buttons does: the one about this port, or the one for the
/// sound, which is `Taken`.
pub fn own_button(mouse: [f32; 2]) -> Option<Click> {
    let over = |rect: Option<Box4>| rect.is_some_and(|rect| ui::inside(rect, mouse));
    if over(about()) {
        Some(Click::About)
    } else {
        over(sound()).then_some(Click::Taken)
    }
}

impl Title {
    pub fn draw(&mut self, draw: &mut dyn DrawContext, size: [f32; 2], mouse: [f32; 2], dt: f32) {
        self.hint(draw, size, mouse, dt);
        self.looks = looks(draw, size);
        if let Some(rect) = self.looks {
            drop(draw.widget_button(rect, &Text::literal(tr("skin.button")), true, ui::inside(rect, mouse)));
        }
        if let Some(rect) = about() {
            let whole = tr("port.button");
            let label = if draw.text_width(&whole) + 6.0 > rect[2] { tr("port.tab.about") } else { whole };
            drop(draw.widget_button(rect, &Text::literal(label), true, ui::inside(rect, mouse)));
        }
        let Some(rect) = sound() else { return };
        let over = ui::inside(rect, mouse);
        drop(draw.widget_button(rect, &Text::literal(""), true, over));
        let on = config::read(config::Config::is_heard);
        let (x, y) = (rect[0] + 4.0, rect[1] + 5.0);
        let body = if on { 0xFFE8_E8E8 } else { 0xFF8E_8E8E };
        for (at, top, bottom) in [(0.0, 3.0, 6.0), (1.0, 3.0, 6.0), (2.0, 3.0, 6.0), (3.0, 2.0, 7.0), (4.0, 1.0, 8.0), (5.0, 0.0, 9.0)] {
            draw.fill([x + at, y + top, 1.0, bottom - top], body);
        }
        if on {
            draw.fill([x + 7.0, y + 3.0, 1.0, 3.0], 0xFFB8_C4D8);
            draw.fill([x + 9.0, y + 1.0, 1.0, 7.0], 0xFFB8_C4D8);
        } else {
            for i in 0..5 {
                let i = i as f32;
                draw.fill([x + 7.0 + i, y + 2.0 + i, 1.0, 1.0], 0xFFFF_6B6B);
                draw.fill([x + 11.0 - i, y + 2.0 + i, 1.0, 1.0], 0xFFFF_6B6B);
            }
        }
        if over {
            let [music, scene] = config::read(|c| [c.music, c.ambience]);
            let state = |on| tr(if on { "settings.on" } else { "settings.off" });
            let tip = [("settings.sound.music", music), ("settings.sound.ambience", scene)]
                .map(|(key, on)| Text::literal(trf(key, &[&state(on)])));
            drop(draw.gui_tooltip(&tip, mouse));
        }
    }

    fn hint(&mut self, draw: &mut dyn DrawContext, [w, h]: [f32; 2], [mx, my]: [f32; 2], dt: f32) {
        let last = *SNOW.lock().unwrap_or_else(|e| e.into_inner());
        let on = last.is_some_and(|(_, at)| at.elapsed() < HINT);
        self.hint += (if on { 1.0 } else { 0.0 } - self.hint) * (dt * 36.0).min(1.0);
        let Some((what, _)) = last.filter(|_| self.hint >= 0.02) else { return };
        let text = tr(match what {
            Snow::PickUp => "styles.snowball_hint",
            Snow::Aim => "styles.snowball_aim",
            Snow::LetGo => "styles.snowball_release",
        });
        let wide = draw.text_width(&text) + 10.0;
        let (x, y) = ((mx.floor() + 12.0).min(w - wide - 2.0), (my.floor() + 12.0).min(h - 16.0));
        draw.fill([x, y, wide, 14.0], ui::faded(0xB000_0000, self.hint));
        for y in [y, y + 13.0] {
            draw.fill([x, y, wide, 1.0], ui::faded(0x28FF_FFFF, self.hint));
        }
        draw.text(&text, [x + 5.0, y + 3.0], ui::faded(0xFFF0_F4FF, self.hint), false);
    }

    pub fn click(&self, host: &dyn ClientHost, mouse: [f32; 2]) -> Click {
        if self.looks.is_some_and(|rect| ui::inside(rect, mouse)) {
            ui::click_sound(host);
            return Click::Looks;
        }
        let Some(own) = own_button(mouse) else { return Click::Missed };
        ui::click_sound(host);
        if own == Click::Taken {
            config::change(host, config::Config::switch_sound);
        }
        own
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stands_where_the_original_does() {
        assert_eq!((middle(427.0), shift(427.0)), (136.0, -77.0));
        assert_eq!((middle(640.0), shift(640.0)), (166.0, -154.0));
        // Six rows on a low window go up, but never into the logo.
        assert_eq!(lift(240.0, 108.0, 224.0), 24.0);
        assert_eq!(lift(240.0, 90.0, 236.0), 6.0);
        assert_eq!(lift(480.0, 168.0, 300.0), 0.0);
    }

    #[test]
    fn the_button_for_the_looks_keeps_off_the_others() {
        let taken = [[36.0, 180.0, 98.0, 20.0], [240.0, 180.0, 68.0, 20.0], [36.0, 204.0, 200.0, 20.0]];
        // Beside them, or over them where the window ends.
        assert_eq!(clear([282.0, 186.0, 80.0, 20.0], &taken, 427.0), [312.0, 186.0, 80.0, 20.0]);
        assert_eq!(clear([282.0, 186.0, 120.0, 20.0], &taken, 427.0), [282.0, 156.0, 120.0, 20.0]);
        assert_eq!(clear([342.0, 186.0, 80.0, 20.0], &taken, 427.0), [342.0, 186.0, 80.0, 20.0]);
        assert_eq!(clear([282.0, 150.0, 120.0, 20.0], &taken, 427.0), [282.0, 150.0, 120.0, 20.0]);
    }

    /// Horizon's title at 427 x 240.
    const GAME: [(&str, Box4); 9] = [
        ("menu.singleplayer", [113.0, 88.0, 200.0, 20.0]),
        ("menu.multiplayer", [113.0, 112.0, 200.0, 20.0]),
        ("menu.online", [113.0, 136.0, 200.0, 20.0]),
        ("horizon.mods", [113.0, 160.0, 200.0, 20.0]),
        ("gui.friends.open", [179.0, 184.0, 20.0, 20.0]),
        ("options.language", [203.0, 184.0, 20.0, 20.0]),
        ("options.accessibility", [227.0, 184.0, 20.0, 20.0]),
        ("menu.options", [113.0, 208.0, 98.0, 20.0]),
        ("menu.quit", [215.0, 208.0, 98.0, 20.0]),
    ];

    #[test]
    fn the_small_buttons_stand_at_the_ends_of_the_last_rows() {
        let Arranged { boxes, sound, about } = arrange(&GAME, 213.0);
        assert_eq!(boxes[..4], GAME.map(|b| b.1)[..4]);
        assert_eq!([boxes[5][0], boxes[7][0], boxes[8][0], boxes[6][0]], [89.0, 113.0, 215.0, 317.0]);
        assert!(boxes[5..].iter().all(|b| b[1] == 184.0));
        assert_eq!((boxes[4], sound), ([89.0, 208.0, 20.0, 20.0], Some([317.0, 208.0, 20.0, 20.0])));
        assert_eq!(about, [113.0, 208.0, 200.0, 20.0]);
    }

    #[test]
    fn options_and_quit_stay_without_small_buttons() {
        let arranged = arrange(&[GAME[0], GAME[7], GAME[8]], 213.0);
        assert_eq!(arranged.boxes, [GAME[0].1, GAME[7].1, GAME[8].1]);
        assert_eq!(arranged.about, [113.0, 232.0, 200.0, 20.0]);
    }
}
