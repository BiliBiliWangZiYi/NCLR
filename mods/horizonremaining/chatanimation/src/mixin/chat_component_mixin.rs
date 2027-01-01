//! `mixin.ChatComponentMixin`.
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};

use crate::chat_animation::{self, current_time_millis};
use crate::config::easing_style::EasingStyle;
use crate::config::mod_config::ModConfig;
use crate::util::timestamped_message_line;

/// `@Unique lastMessageTime`.
static LAST_MESSAGE_TIME: AtomicI64 = AtomicI64::new(0);

/// `calculateDisplacement()`, given `@Shadow chatScrollbarPos` and `getLineHeight()`.
pub fn calculate_displacement(chat_scrollbar_pos: usize, line_height: i32) -> f32 {
    let config = ModConfig::get();
    if !config.enable_message_animation || chat_scrollbar_pos != 0 {
        return 0.0;
    }

    let fade_time = config.fade_time_message as f32;

    let fade_offset_y_scale = 0.8f32;
    let max_displacement = line_height as f32 * fade_offset_y_scale;
    let lifetime = current_time_millis() - LAST_MESSAGE_TIME.load(Ordering::Relaxed);
    let alpha = (lifetime as f32 / fade_time).min(1.0);

    max_displacement - (alpha * max_displacement)
}

/// `addMessage` TAIL: store when the last message was added.
pub fn add_message() {
    LAST_MESSAGE_TIME.store(current_time_millis(), Ordering::Relaxed);
}

/// What `forEachLine` reads to place the lines.
pub struct Layout {
    pub screen_height: i32,
    pub scale: f32,
    pub line_height: i32,
    pub line_spacing: f64,
    pub text_opacity: f32,
}

/// The chat being drawn.
struct Frame {
    /// `chatScrollbarPos`.
    scroll: usize,
    first_vertex: usize,
    /// How far down the chat is drawn, displacement included.
    offset: f32,
    /// The y of the lowest line's bottom edge, and a line's height, in GUI pixels.
    bottom: f32,
    row: f32,
    /// What each line's alpha is multiplied by, the lowest first.
    factors: Vec<f32>,
}

static FRAME: Mutex<Frame> =
    Mutex::new(Frame { scroll: 0, first_vertex: 0, offset: 0.0, bottom: 0.0, row: 1.0, factors: Vec::new() });

/// Before the chat draws: `lines` are its texts with their y and alpha.
pub fn before_draw(layout: &Layout, lines: &[(i32, f32, String)], first_vertex: usize) {
    let chat_bottom = ((layout.screen_height - 40) as f32 / layout.scale).floor() as i32;
    let to_text = (8.0 * (layout.line_spacing + 1.0) - 4.0 * layout.line_spacing + 0.5).floor() as i32;
    let row = layout.line_height.max(1);
    let index = |y: i32| usize::try_from((chat_bottom - (y + to_text)).div_euclid(row)).ok();
    let mut frame = FRAME.lock().unwrap();
    frame.first_vertex = first_vertex;
    frame.bottom = chat_bottom as f32 * layout.scale;
    frame.row = row as f32 * layout.scale;
    frame.scroll = lines
        .iter()
        .find(|(y, ..)| index(*y) == Some(0))
        .map_or(0, |(_, _, text)| timestamped_message_line::scrolled(text));
    frame.factors.clear();
    for (y, alpha, _) in lines {
        let Some(i) = index(*y) else { continue };
        let original = (alpha / layout.text_opacity).clamp(0.0, 1.0);
        if original <= 0.0 {
            continue;
        }
        if frame.factors.len() <= i {
            frame.factors.resize(i + 1, 1.0);
        }
        // The text's alpha comes rounded to 1/255: a full one is exactly full.
        let original = if original > 0.99 { 1.0 } else { original };
        frame.factors[i] = modify_chat_opacity(original, i + frame.scroll) / original;
    }
}

/// `wrapRender`: the chat's inner `extractRenderState` call drawn moved by `calculateDisplacement()`.
pub fn wrap_render(offset: [f32; 2], line_height: i32) -> [f32; 2] {
    let mut frame = FRAME.lock().unwrap();
    let moved = chat_animation::wrap(offset, calculate_displacement(frame.scroll, line_height));
    frame.offset = moved[1];
    moved
}

/// Where the chat's vertices start in the frame's batch.
pub fn first_vertex() -> usize {
    FRAME.lock().unwrap().first_vertex
}

/// The alpha factor of the line drawn at height `y`, `None` where nothing changes.
pub fn line_factor(y: f32) -> Option<f32> {
    let frame = FRAME.lock().unwrap();
    let line = (frame.bottom + frame.offset - y) / frame.row;
    if line < 0.0 {
        return None;
    }
    frame.factors.get(line as usize).copied().filter(|f| *f != 1.0)
}

/// `modifyChatOpacity` (`forEachLine`'s `opacity` STORE, `@Local GuiMessage.Line line`).
fn modify_chat_opacity(original: f32, line: usize) -> f32 {
    let age = timestamped_message_line::age(line);
    let alpha = original * chat_animation::get_opacity_factor(age) as f32;
    EasingStyle::Sine.apply(alpha as f64) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_new_line_fades() {
        timestamped_message_line::add_line("old".into(), 0);
        timestamped_message_line::add_line("new".into(), current_time_millis());
        let layout = Layout { screen_height: 240, scale: 1.0, line_height: 9, line_spacing: 0.0, text_opacity: 1.0 };
        before_draw(&layout, &[(183, 1.0, "old".into()), (192, 1.0, "new".into())], 12);
        assert_eq!(first_vertex(), 12);
        assert!(line_factor(195.0).is_some_and(|f| f < 0.5), "the newest line, 191 to 200");
        assert_eq!(line_factor(186.0), None, "the line above it is old");
        assert_eq!(line_factor(210.0), None, "below the chat");
    }
}
