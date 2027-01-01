// SPDX-License-Identifier: GPL-3.0-only
// Compiled into the pinned Game::chat module (supports Chat and CommandBlock).
use super::{Game, HudBatch, Screen};
use horizon_client::chat::ChatScreen;
use smooth_scrolling_core::{
    settings,
    suggestions::{SuggestionFrame, SuggestionMotion, auto_wheel_row},
};
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
struct Paint {
    rect: [i32; 4],
    offset: i32,
    first: usize,
    limit: usize,
    cursor: (f32, f32),
    start: Option<usize>,
}

#[derive(Default)]
struct SuggestionState {
    identity: Option<(usize, usize, usize)>,
    emitted: usize,
    motion: SuggestionMotion,
    last: Option<Instant>,
    visible: Option<Paint>,
    paint: Option<Paint>,
    click_cursor: Option<(f32, f32)>,
    keyboard: Option<(usize, usize)>,
}

thread_local! {
    static STATE: RefCell<SuggestionState> = RefCell::default();
}

fn active_chat_mut<'a>(game: &'a mut Game<'_>) -> Option<&'a mut ChatScreen> {
    match game.screen {
        Screen::Chat => game.ui.chat_screen.as_mut(),
        Screen::CommandBlock => game.command_block_screen.as_mut().map(|s| &mut s.command),
        _ => None,
    }
}

impl SuggestionState {
    fn observe(&mut self, screen: &ChatScreen) -> bool {
        let Some(list) = &screen.suggestions else {
            *self = Self::default();
            return false;
        };
        let id = (std::ptr::from_ref(screen).addr(), list.list.as_ptr().addr(), list.list.len());
        if self.identity != Some(id) {
            *self = Self {
                identity: Some(id),
                emitted: list.offset,
                motion: SuggestionMotion::new(list.offset as u32),
                ..Default::default()
            };
        } else if list.offset != self.emitted {
            self.motion.after_keyboard(list.offset as u32);
            self.emitted = list.offset;
        }
        true
    }
}

fn contains([x, y, w, h]: [i32; 4], cursor: (f32, f32)) -> bool {
    cursor.0 >= x as f32
        && cursor.0 < (x + w) as f32
        && cursor.1 >= y as f32
        && cursor.1 < (y + h) as f32
}

pub fn wheel(game: &mut Game<'_>, amount: f32) -> bool {
    let mouse = (game.cursor.0.floor() as i32, game.cursor.1.floor() as i32);
    let Some(screen) = active_chat_mut(game) else { return false };
    let Some(list) = &screen.suggestions else { return false };
    if !amount.is_finite() || !contains(list.rect, (mouse.0 as f32, mouse.1 as f32)) {
        return false;
    }
    STATE.with_borrow_mut(|state| {
        state.observe(screen);
        let Some(list) = screen.suggestions.as_mut() else { return false };
        let max = list.list.len().saturating_sub(screen.layout.line_limit);
        let Some(proposal) = state
            .motion
            .wheel_proposal(f64::from(amount), settings::current().suggestions)
        else {
            list.offset = auto_wheel_row(list.offset, f64::from(amount), max);
            state.emitted = list.offset;
            return true;
        };
        list.offset = (proposal.ceil().max(0.0) as usize).min(max);
        let handled = screen.scroll(mouse, 0.0);
        let Some(list) = screen.suggestions.as_mut() else { return handled };
        if handled {
            state.motion.commit_wheel(
                proposal,
                list.offset as u32,
                smooth_scrolling_core::touchpad::event_is_touchpad(),
            );
            if max > 0 {
                smooth_scrolling_core::touchpad::set_wheel_accepted(true);
            }
        }
        list.offset = state.emitted.min(max);
        handled
    })
}

pub fn begin_frame(game: &mut Game<'_>) {
    STATE.with_borrow_mut(|state| {
        let cursor = game.cursor;
        let shift_y = {
            let Some(screen) = active_chat_mut(game) else {
                *state = SuggestionState::default();
                return;
            };
            if !state.observe(screen) {
                return;
            }
            let now = Instant::now();
            let elapsed = state.last.replace(now).map(|before| now.saturating_duration_since(before));
            if elapsed.is_some_and(|time| time > Duration::from_millis(500)) {
                state.motion = SuggestionMotion::new(state.emitted as u32);
            }
            let SuggestionFrame { first_row, row_offset_y } = state.motion.frame(
                elapsed.unwrap_or_default().as_secs_f32() * 20.0,
                settings::current().suggestions,
            );
            let Some(list) = screen.suggestions.as_mut() else { return };
            let limit = screen.layout.line_limit;
            let first = (first_row as usize).min(list.list.len().saturating_sub(limit));
            list.offset = first;
            state.emitted = first;
            if row_offset_y == 0 || first + limit >= list.list.len() {
                state.visible = None;
                return;
            }
            let paint = Paint {
                rect: list.rect,
                offset: row_offset_y,
                first,
                limit,
                cursor,
                start: None,
            };
            screen.layout.line_limit += 1;
            state.paint = Some(paint);
            contains(paint.rect, cursor).then_some(row_offset_y as f32)
        };
        if let Some(dy) = shift_y {
            game.cursor.1 -= dy;
        }
    });
}

pub fn begin_paint(batch: &HudBatch) {
    STATE.with_borrow_mut(|state| {
        if let Some(paint) = state.paint.as_mut() {
            paint.start = Some(batch.vertices.len());
        }
    });
}

pub fn restore_frame(game: &mut Game<'_>) {
    STATE.with_borrow_mut(|state| {
        let Some(paint) = state.paint.take() else { return };
        game.cursor = paint.cursor;
        if let Some(screen) = active_chat_mut(game) {
            screen.layout.line_limit = paint.limit;
            if let Some(list) = screen.suggestions.as_mut() {
                list.offset = paint.first;
            }
        }
    });
}

pub fn end_paint(batch: &mut HudBatch) {
    STATE.with_borrow_mut(|state| {
        let Some(paint) = state.paint else { return };
        let Some(start) = paint.start else { return };
        let start = start.min(batch.vertices.len());
        let start = start - (start % 6);
        let [x, y, w, h] = paint.rect.map(|v| v as f32);
        let Some(first) = batch.vertices[start..].chunks_exact(6).position(|quad| {
            quad[0].pos == [x, y] && quad[2].pos == [x + w, y + 12.0]
        }) else {
            state.visible = None;
            return;
        };
        let start = start + first * 6;
        for vertex in &mut batch.vertices[start..] {
            vertex.pos[1] += paint.offset as f32;
        }
        batch.clip_since(start, 0.0, y, batch.width, y + h);
        state.visible = Some(paint);
    });
}

pub fn begin_click(game: &mut Game<'_>) {
    STATE.with_borrow_mut(|state| {
        let cursor = game.cursor;
        let shift_y = {
            let Some(screen) = active_chat_mut(game) else { return };
            if !state.observe(screen) {
                return;
            }
            let Some(view) = state.visible else { return };
            if !contains(view.rect, cursor) {
                return;
            }
            state.click_cursor = Some(cursor);
            if let Some(list) = screen.suggestions.as_mut() {
                list.rect[3] += 12;
            }
            screen.layout.line_limit += 1;
            view.offset as f32
        };
        game.cursor.1 -= shift_y;
    });
}

pub fn end_click(game: &mut Game<'_>) {
    STATE.with_borrow_mut(|state| {
        let Some(cursor) = state.click_cursor.take() else { return };
        game.cursor = cursor;
        let Some(view) = state.visible.take() else { return };
        if let Some(screen) = active_chat_mut(game) {
            screen.layout.line_limit = view.limit;
            if let Some(list) = screen.suggestions.as_mut()
                && state.identity.is_some_and(|(_, items, _)| items == list.list.as_ptr().addr())
            {
                list.rect = view.rect;
                list.offset = view.first;
            }
        }
    });
}

pub fn begin_key(game: &mut Game<'_>, key: winit::keyboard::KeyCode) {
    use winit::keyboard::KeyCode::{ArrowDown, ArrowUp, Tab};
    if !matches!(key, ArrowDown | ArrowUp | Tab) {
        return;
    }
    STATE.with_borrow_mut(|state| {
        let Some(screen) = active_chat_mut(game) else { return };
        if !state.observe(screen) {
            return;
        }
        if let Some(list) = screen.suggestions.as_mut() {
            let logical = (state.motion.keyboard_start_row() as usize)
                .min(list.list.len().saturating_sub(screen.layout.line_limit));
            state.keyboard = Some((list.offset, logical));
            list.offset = logical;
        }
    });
}

pub fn end_key(game: &mut Game<'_>) {
    STATE.with_borrow_mut(|state| {
        let Some((visual, logical)) = state.keyboard.take() else { return };
        let Some(list) = active_chat_mut(game).and_then(|screen| screen.suggestions.as_mut()) else {
            return;
        };
        if state.identity.is_some_and(|(_, items, _)| items == list.list.as_ptr().addr()) {
            if list.offset != logical {
                state.motion.after_keyboard(list.offset as u32);
            }
            list.offset = visual;
        }
    });
}
