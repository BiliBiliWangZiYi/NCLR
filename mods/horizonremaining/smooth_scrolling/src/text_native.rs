// SPDX-License-Identifier: GPL-3.0-only
// Native TextField adapter for ChatScreen and CommandBlockEditScreen.
use super::{Game, HudBatch, Measure, Screen};
use horizon_client::{hud::HudAtlas, preedit, screen_draw::TextField, ui};
use smooth_scrolling_core::{settings, text_input::TextInputMotion};
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};
use winit::event::{MouseScrollDelta, WindowEvent};

#[derive(Clone, Copy)]
struct View {
    left: f32,
    right: f32,
    y: f32,
    bottom: f32,
    shift: f32,
    width: i32,
    widened_width: i32,
    bordered: bool,
    box_rect: [f32; 4],
    focused: bool,
    start: Option<usize>,
}

#[derive(Default)]
struct FieldState {
    owner: Option<(usize, Option<Instant>)>,
    motion: TextInputMotion,
    value: String,
    cursor: usize,
    displayed: usize,
    last: Option<Instant>,
    paint: Option<View>,
    visible: Option<View>,
    click: Option<(f32, i32)>,
}

thread_local! {
    static FIELD: RefCell<FieldState> = RefCell::default();
    static HORIZONTAL: Cell<f64> = const { Cell::new(0.0) };
}

fn prefix(value: &str, chars: usize) -> &str {
    &value[..value.char_indices().nth(chars).map_or(value.len(), |(byte, _)| byte)]
}

fn active_field<'a>(game: &'a Game<'_>) -> Option<(&'a TextField, Option<Instant>)> {
    match game.screen {
        Screen::Chat => game.ui.chat_screen.as_ref().map(|s| (&s.input, game.ui.chat_opened)),
        Screen::CommandBlock => game
            .command_block_screen
            .as_ref()
            .map(|s| (&s.command.input, Some(s.opened))),
        _ => None,
    }
}

impl FieldState {
    fn observe(&mut self, field: &TextField, measure: &Measure, opened: Option<Instant>) {
        let owner = Some((std::ptr::from_ref(field).addr(), opened));
        let options = settings::current().text_input;
        let displayed_width = measure.width_str(prefix(&field.value, field.display)).max(0) as u32;
        if self.owner != owner {
            *self = Self { owner, ..Self::default() };
            self.motion.snap_to(displayed_width);
            self.displayed = field.display;
        }
        if self.cursor != field.cursor || self.value != field.value || self.displayed != field.display {
            if options.custom_cursor_update {
                let cursor = measure.width_str(prefix(&field.value, field.cursor)).max(0) as u32;
                let width = measure.width_str(&field.value).max(0) as u32;
                self.motion.cursor_moved(cursor, field.inner_width().max(0) as u32, width, options);
            } else {
                self.motion.sync_host_display(displayed_width);
            }
            self.value.clone_from(&field.value);
            self.cursor = field.cursor;
            self.displayed = field.display;
        }
    }
}

pub fn capture(game: &Game<'_>, event: &WindowEvent) {
    HORIZONTAL.set(0.0);
    if !matches!(game.screen, Screen::Chat | Screen::CommandBlock) || game.pad_synthetic_input() {
        return;
    }
    let WindowEvent::MouseWheel { delta, .. } = event else { return };
    let raw = match delta {
        MouseScrollDelta::LineDelta(x, _) => f64::from(*x),
        MouseScrollDelta::PixelDelta(position) => position.x / 30.0,
    };
    let amount = if game.settings.discrete_scroll {
        horizon_client::mouse::java_signum(raw)
    } else {
        raw
    };
    HORIZONTAL.set(amount * f64::from(game.settings.mouse_wheel_sensitivity));
}

pub fn vertical_wheel(game: &Game<'_>, vertical: f32) -> bool {
    wheel(game, HORIZONTAL.replace(0.0), f64::from(vertical))
}

pub fn horizontal_wheel(game: &Game<'_>, scroll: [f64; 2]) {
    HORIZONTAL.set(0.0);
    if matches!(game.screen, Screen::Chat | Screen::CommandBlock) && scroll[1] == 0.0 {
        wheel(game, scroll[0], 0.0);
    }
}

fn wheel(game: &Game<'_>, horizontal: f64, vertical: f64) -> bool {
    let options = settings::current().text_input;
    if preedit::composing()
        || !horizontal.is_finite()
        || !vertical.is_finite()
        || (horizontal == 0.0 && vertical == 0.0)
    {
        return false;
    }
    let Some((field, opened)) = active_field(game) else { return false };
    if !field.contains(f64::from(game.cursor.0), f64::from(game.cursor.1)) {
        return false;
    }
    let measure = Measure(&game.gui.atlas.font);
    FIELD.with_borrow_mut(|state| {
        state.observe(field, &measure, opened);
        let width = measure.width_str(&field.value).max(0) as u32;
        state.motion.scroll(
            horizontal,
            vertical,
            width,
            smooth_scrolling_core::touchpad::event_is_touchpad(),
            options,
        );
        if width > 0 && options.pixels_per_notch != 0.0 {
            smooth_scrolling_core::touchpad::set_wheel_accepted(true);
        }
    });
    true
}

pub fn begin_frame(game: &mut Game<'_>) {
    FIELD.with_borrow_mut(|state| {
        if preedit::composing() {
            *state = FieldState::default();
            return;
        }
        let measure = Measure(&game.gui.atlas.font);
        let (field, opened) = match game.screen {
            Screen::Chat => {
                let Some(screen) = game.ui.chat_screen.as_mut() else {
                    *state = FieldState::default();
                    return;
                };
                (&mut screen.input, game.ui.chat_opened)
            }
            Screen::CommandBlock => {
                let Some(screen) = game.command_block_screen.as_mut() else {
                    *state = FieldState::default();
                    return;
                };
                (&mut screen.command.input, Some(screen.opened))
            }
            _ => {
                *state = FieldState::default();
                return;
            }
        };
        let options = settings::current().text_input;
        let now = Instant::now();
        let previous = state.last;
        state.observe(field, &measure, opened);
        let elapsed = previous.map(|last| now.saturating_duration_since(last)).unwrap_or_default();
        if elapsed > Duration::from_millis(500) {
            state
                .motion
                .snap_to(measure.width_str(prefix(&field.value, field.display)).max(0) as u32);
        }
        state.last = Some(now);
        let goal = state.motion.frame(elapsed.as_secs_f32() * 20.0, options);
        let width = measure.width_str(&field.value).max(0) as u32;
        let shown = measure.plain(&field.value, goal.min(width) as i32, false);
        let prefix_width = measure.width_str(prefix(&field.value, shown)).max(0) as u32;
        let shift = state.motion.draw_offset(prefix_width);
        field.display = shown;
        state.displayed = shown;
        let rest = &field.value[prefix(&field.value, shown).len()..];
        let overflows_right =
            shown + measure.plain(rest, field.inner_width(), false) < field.value.chars().count();
        if shift.abs() < 0.01 && !overflows_right {
            state.visible = None;
            return;
        }
        let (left, right, y, bottom) = if field.bordered {
            let ty = field.y + (field.height - 8) / 2;
            (
                (field.x + 4) as f32,
                (field.x + field.width - 4) as f32,
                (ty - 1) as f32,
                (ty + 10) as f32,
            )
        } else {
            (
                field.x as f32,
                (field.x + field.width) as f32,
                (field.y - 1) as f32,
                (field.y + field.height) as f32,
            )
        };
        let widened_width = field.width + (-shift).ceil().max(0.0) as i32 + 16;
        state.paint = Some(View {
            left,
            right,
            y,
            bottom,
            shift,
            width: field.width,
            widened_width,
            bordered: field.bordered,
            box_rect: [field.x as f32, field.y as f32, field.width as f32, field.height as f32],
            focused: field.focused,
            start: None,
        });
        // Include the glyph straddling the right edge while preserving syntax colors.
        field.width = widened_width;
    });
}

pub fn mark_paint(batch: &HudBatch) {
    FIELD.with_borrow_mut(|state| {
        if let Some(view) = state.paint.as_mut() {
            view.start = Some(batch.vertices.len());
        }
    });
}

fn find_pattern_backwards(batch: &HudBatch, pattern: &HudBatch) -> Option<usize> {
    let pat_len = pattern.vertices.len();
    let end = batch.vertices.len();
    if pat_len == 0 || end < pat_len {
        return None;
    }
    let mut pos = end - pat_len;
    loop {
        if batch.vertices[pos..pos + pat_len]
            .iter()
            .zip(&pattern.vertices)
            .all(|(a, b)| a.pos == b.pos && a.uv == b.uv)
        {
            return Some(pos);
        }
        if pos < 6 {
            return None;
        }
        pos -= 6;
    }
}

pub fn end_paint(batch: &mut HudBatch, atlas: &HudAtlas) {
    FIELD.with_borrow_mut(|state| {
        let Some(view) = state.paint else { return };
        let mut start = match view.start {
            Some(s) => s,
            None if view.bordered => {
                let sprite = if view.focused {
                    "gui/sprites/widget/text_field_highlighted"
                } else {
                    "gui/sprites/widget/text_field"
                };
                let [bx, by, _, bh] = view.box_rect;
                let mut widened_border = HudBatch::scratch([1, 1]);
                ui::nine_slice(
                    &mut widened_border,
                    atlas,
                    sprite,
                    bx,
                    by,
                    view.widened_width as f32,
                    bh,
                    u32::MAX,
                );
                let Some(pos) = find_pattern_backwards(batch, &widened_border) else {
                    state.visible = None;
                    return;
                };
                pos
            }
            None => return,
        };
        if view.bordered {
            let sprite = if view.focused {
                "gui/sprites/widget/text_field_highlighted"
            } else {
                "gui/sprites/widget/text_field"
            };
            let [bx, by, bw, bh] = view.box_rect;
            let mut orig_border = HudBatch::scratch([1, 1]);
            ui::nine_slice(&mut orig_border, atlas, sprite, bx, by, bw, bh, u32::MAX);
            let border_len = orig_border.vertices.len();
            if border_len == 0 || start + border_len > batch.vertices.len() {
                state.visible = None;
                return;
            }
            batch.vertices[start..start + border_len].copy_from_slice(&orig_border.vertices);
            start += border_len;
        }
        let belongs = |quad: &[horizon_client::hud::HudVertex]| {
            quad.iter()
                .all(|v| v.pos[1] >= view.y - 0.5 && v.pos[1] <= view.bottom + 0.5)
        };
        let mut quads = batch.vertices[start..].chunks_exact(6);
        let Some(first) = quads.position(belongs) else {
            state.visible = Some(view);
            return;
        };
        let start = start + first * 6;
        let end = start + 6 + quads.take_while(|quad| belongs(quad)).count() * 6;
        let tail = batch.vertices.split_off(end);
        let mut later_blends = Vec::new();
        for (range, blend) in &mut batch.blends {
            if range.end > end as u32 {
                later_blends.push((range.start.max(end as u32)..range.end, *blend));
                range.end = range.end.min(end as u32);
            }
        }
        batch.blends.retain(|(range, _)| !range.is_empty());
        for vertex in &mut batch.vertices[start..] {
            vertex.pos[0] += view.shift;
        }
        batch.clip_since(start, view.left, view.y, view.right, view.bottom);
        let new_end = batch.vertices.len() as u32;
        batch.vertices.extend(tail);
        for (range, blend) in later_blends {
            batch
                .blends
                .push((new_end + range.start - end as u32..new_end + range.end - end as u32, blend));
        }
        if batch.blur_at >= end as u32 {
            batch.blur_at = new_end + batch.blur_at - end as u32;
        }
        state.visible = Some(view);
    });
}

pub fn original_width(field: &TextField) -> i32 {
    FIELD.with_borrow(|state| state.paint.map_or(field.width, |view| view.width))
}

pub fn restore_frame(game: &mut Game<'_>) {
    FIELD.with_borrow_mut(|state| {
        let Some(view) = state.paint.take() else { return };
        match game.screen {
            Screen::Chat => {
                if let Some(screen) = &mut game.ui.chat_screen {
                    screen.input.width = view.width;
                }
            }
            Screen::CommandBlock => {
                if let Some(screen) = &mut game.command_block_screen {
                    screen.command.input.width = view.width;
                }
            }
            _ => {}
        }
    });
}

pub fn begin_click(game: &mut Game<'_>) {
    if preedit::composing() {
        return;
    }
    FIELD.with_borrow_mut(|state| {
        let Some(view) = state.visible else { return };
        let cursor = game.cursor;
        let field = match game.screen {
            Screen::Chat => game.ui.chat_screen.as_mut().map(|s| &mut s.input),
            Screen::CommandBlock => game
                .command_block_screen
                .as_mut()
                .map(|s| &mut s.command.input),
            _ => None,
        };
        let Some(field) = field else { return };
        if field.value != state.value
            || field.display != state.displayed
            || !field.contains(f64::from(cursor.0), f64::from(cursor.1))
        {
            return;
        }
        let orig_width = field.width;
        field.width += (-view.shift).ceil().max(0.0) as i32 + 1;
        state.click = Some((cursor.0, orig_width));
        game.cursor.0 -= view.shift;
    });
}

pub fn end_click(game: &mut Game<'_>) {
    FIELD.with_borrow_mut(|state| {
        let Some((x, width)) = state.click.take() else { return };
        game.cursor.0 = x;
        match game.screen {
            Screen::Chat => {
                if let Some(screen) = &mut game.ui.chat_screen {
                    screen.input.width = width;
                }
            }
            Screen::CommandBlock => {
                if let Some(screen) = &mut game.command_block_screen {
                    screen.command.input.width = width;
                }
            }
            _ => {}
        }
    });
}
