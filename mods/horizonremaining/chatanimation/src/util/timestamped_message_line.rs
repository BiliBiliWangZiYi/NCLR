//! `util.TimestampedMessageLine` with `GuiMessageLineMixin`'s `chatAnimation$addedTime` field.
//!
//! Horizon's chat lines can't take a field, so each line's text and time are kept beside them in the
//! same order, newest first. A rewrap makes every line again, so the newest entries always match.
use std::collections::VecDeque;
use std::sync::Mutex;

use crate::chat_animation::current_time_millis;

/// More lines than a chat page can show or a player scrolls through while one fades in.
const KEPT: usize = 1024;
static LINES: Mutex<VecDeque<(String, i64)>> = Mutex::new(VecDeque::new());

/// `chatAnimation$setAddedTime(time)` on a new line.
pub fn add_line(text: String, time: i64) {
    let mut lines = LINES.lock().unwrap();
    lines.truncate(KEPT - 1);
    lines.push_front((text, time));
}

/// How many lines the chat is scrolled up, from the text of its lowest shown line.
pub fn scrolled(lowest: &str) -> usize {
    LINES.lock().unwrap().iter().position(|(text, _)| text == lowest).unwrap_or(0)
}

/// `age(line)` of the line `index` lines above the newest (very old for a line it never saw).
pub fn age(index: usize) -> f32 {
    let lines = LINES.lock().unwrap();
    lines.get(index).map_or(f32::MAX, |(_, time)| (current_time_millis() - time) as f32)
}
