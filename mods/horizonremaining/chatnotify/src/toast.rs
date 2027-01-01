//! `gui/toast/NotificationToast.java`, and the parts of vanilla's `ToastManager` it lives in:
//! a 600 ms slide in and out, the in and out sounds, one 32 pixel slot each.

use std::cell::RefCell;
use std::time::Instant;

use mod_api::{ClientHost, DrawContext, GuiDraw, SoundPlay, Text};

use crate::effects;

const WIDTH: i32 = 160;
const HEIGHT: i32 = 32;
const X_MARGIN: i32 = 10;
const Y_MARGIN: i32 = 6;
const LINE_HEIGHT: i32 = 9 + 3;
const SPRITE: &str = "toast/advancement";
const SLIDE: f32 = 600.0;

struct Shown {
    lines: Vec<Text>,
    millis: i64,
    slot: usize,
    since: Instant,
    hiding: Option<Instant>,
}

thread_local! {
    static SHOWN: RefCell<Vec<Shown>> = const { RefCell::new(Vec::new()) };
}

fn sound(host: &dyn ClientHost, id: &str) {
    host.play_local_sound(&SoundPlay::ui(id), 0);
}

pub fn draw(host: &dyn ClientHost, draw: &mut dyn DrawContext, hidden: bool) {
    let now = Instant::now();
    let multiplier = host.gui_options().notification_display_time;
    SHOWN.with_borrow_mut(|shown| {
        // Five slots, the oldest waiting first.
        let mut waiting = effects::toasts();
        while !waiting.is_empty() {
            let Some(slot) = (0..5).find(|s| shown.iter().all(|t| t.slot != *s)) else { break };
            let toast = waiting.remove(0);
            sound(host, "minecraft:ui.toast.in");
            shown.push(Shown {
                lines: host.text_split(&toast.text, WIDTH - X_MARGIN * 2).unwrap_or_default(),
                millis: toast.millis,
                slot,
                since: now,
                hiding: None,
            });
        }
        drop(waiting);
        shown.retain_mut(|toast| {
            let age = now.duration_since(toast.since).as_secs_f32() * 1000.0;
            if toast.hiding.is_none() && age - SLIDE >= toast.millis as f32 * multiplier {
                toast.hiding = Some(now);
                sound(host, "minecraft:ui.toast.out");
            }
            let visible = match toast.hiding {
                Some(at) => {
                    let gone = (now.duration_since(at).as_secs_f32() * 1000.0 / SLIDE).clamp(0.0, 1.0);
                    1.0 - gone * gone
                }
                None => {
                    let come = (age / SLIDE).clamp(0.0, 1.0);
                    come * come
                }
            };
            if toast.hiding.is_some() && visible <= 0.0 {
                return false;
            }
            if !hidden {
                let x = draw.size()[0] - WIDTH as f32 * visible;
                paint(draw, x, (toast.slot as i32 * HEIGHT) as f32, &toast.lines);
            }
            true
        });
    });
}

/// Part `src` of the 160x32 sprite at `at`.
fn part(draw: &mut dyn DrawContext, at: [f32; 2], u: i32, v: i32, x: i32, y: i32, w: i32, h: i32) {
    draw.sprite(
        SPRITE,
        [u as f32, v as f32, w as f32, h as f32],
        [at[0] + x as f32, at[1] + y as f32, w as f32, h as f32],
        None,
    );
}

/// `renderBackgroundRow`.
fn row(draw: &mut dyn DrawContext, at: [f32; 2], v: i32, y: i32, height: i32) {
    let left = if v == 0 { 20 } else { 5 };
    let right = 60.min(WIDTH - left);
    part(draw, at, 0, v, 0, y, left, height);
    let mut x = left;
    while x < WIDTH - right {
        // The second column of the sprite's middle, 64 wide.
        part(draw, at, HEIGHT, v, x, y, 64.min(WIDTH - x - right), height);
        x += 64;
    }
    part(draw, at, WIDTH - right, v, WIDTH - right, y, right, height);
}

fn paint(draw: &mut dyn DrawContext, x: f32, y: f32, lines: &[Text]) {
    let at = [x, y];
    if !draw.push_translation() {
        return;
    }
    draw.translate(at);
    let at = [0.0, 0.0];
    if lines.len() <= 1 {
        part(draw, at, 0, 0, 0, 0, WIDTH, HEIGHT);
    } else {
        let height = HEIGHT + LINE_HEIGHT * (lines.len() as i32 - 2).max(0);
        let top = HEIGHT - 4;
        let bottom = 4.min(height - top);
        row(draw, at, 0, 0, top);
        let mut y = top;
        while y < height - bottom {
            row(draw, at, HEIGHT / 2, y, (HEIGHT / 2).min(height - y - bottom));
            y += 10;
        }
        row(draw, at, HEIGHT - bottom, height - bottom, bottom);
    }
    let first = Y_MARGIN + if lines.len() == 1 { LINE_HEIGHT / 2 } else { 0 };
    let text: Vec<GuiDraw> = lines
        .iter()
        .enumerate()
        .map(|(i, line)| GuiDraw::Text {
            text: line.clone(),
            x: X_MARGIN,
            y: first + LINE_HEIGHT * i as i32,
            color: 0xFFFF_FFFF,
            shadow: false,
        })
        .collect();
    let _ = draw.gui_paint(&text);
    draw.pop_translation();
}
