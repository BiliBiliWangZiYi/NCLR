// SPDX-License-Identifier: GPL-3.0-only
// Compiled into the draw_chat mirror by the pinned Horizon SDK.
use super::{Game, HudBatch};
use horizon_client::hud_layout::{self, GuiDraw};
use smooth_scrolling_core::chat::{ChatFrame, ChatLayout, history_wheel_lines, rounded_thumb_shift};
use smooth_scrolling_core::horizon_chat::{ARRIVALS, ChatOpening, FOCUSED, HistorySnapshot, HistoryView};
use smooth_scrolling_core::settings;
use std::{
    cell::{Cell, RefCell},
    time::Instant,
};

#[derive(Clone, Copy)]
struct OpeningDraw {
    first: usize,
    view: HistoryView,
    mask_frame: ChatFrame,
    arrival: Option<ChatFrame>,
    opaque: bool,
    active: bool,
}

thread_local! {
    static OPENING: RefCell<ChatOpening> = RefCell::default();
    static OPENING_DRAW: Cell<Option<OpeningDraw>> = const { Cell::new(None) };
    static FOCUSED_OPENING: Cell<Option<(HistoryView, HistoryView)>> = const { Cell::new(None) };
}

pub fn begin_opening(game: &mut Game<'_>, batch: &HudBatch, ticks: f32, focused: bool, offset: [f32; 2]) {
    FOCUSED_OPENING.set(None);
    OPENING_DRAW.set(None);
    let chat = &mut game.ui.chat;
    if chat.queue != 0 || chat.search_prompt || chat.abilities.any_restriction() || game.ui.in_bed_chat {
        OPENING.with_borrow_mut(|opening| *opening = Default::default());
        ARRIVALS.with_borrow_mut(|arrivals| *arrivals = Default::default());
        return;
    }
    let scale = chat.options.scale as f32;
    let line_height = chat.options.line_height().max(1) as u32;
    let rows = chat.lines_per_page(focused);
    let visible_lines = chat.lines.iter().take(rows)
        .filter(|line| focused || ticks.floor() - (line.added as f32) < 200.0).count();
    let layout = ChatLayout {
        line_height, scale, visible_lines,
        bottom: (((batch.height as i32 - 40) as f32 + offset[1]) / scale).floor() as i32,
    };
    let config = settings::current();
    let id = std::ptr::from_ref(&*chat).addr();
    let now = Instant::now();
    let frame = OPENING.with_borrow_mut(|opening| opening.frame(id, now, layout, config.chat));
    // Observe arrivals on both sides of a focus change. The first draw after
    // submit can already contain the server echo.
    let arrival = ARRIVALS.with_borrow_mut(|arrivals| {
        arrivals.frame(id, chat.received, now, layout, |count| {
            chat.messages.iter().take(count).take_while(|m| m.repeats == 1)
                .map(|m| m.wrapped).sum::<usize>().min(chat.lines.len())
        })
    }).filter(|_| chat.scroll == 0);
    let height = (visible_lines as u32 * line_height) as f32 * scale;
    let base_y = ((batch.height as i32 - 40) as f32 / scale).floor() * scale + offset[1];
    let bottom = base_y + frame.bottom_offset_px;
    let mask = frame.mask_height_px as f32 * scale;
    let right = (chat.options.width_px() as f32 / scale).ceil().mul_add(scale, 8.0 * scale);
    let nominal = HistoryView { first: chat.scroll, shift: 0.0, top: base_y - height, bottom: base_y, right };
    let view = HistoryView { shift: frame.bottom_offset_px, top: bottom - mask, bottom, ..nominal };
    // The mask can round to its target while ceil still selects an extra
    // row. Keep clipping until the motion itself reaches the target.
    let active = frame.needs_mask();
    let opaque = !focused && chat.scroll == 0 && config.chat.opening_smoothness_percent != 0.0;
    if !active && !opaque && arrival.is_none() && !config.mask_debug { return }
    if focused && active && offset == [0.0; 2] {
        FOCUSED_OPENING.set(Some((view, nominal)));
    }
    OPENING_DRAW.set(Some(OpeningDraw {
        first: batch.vertices.len(), view, mask_frame: frame, arrival, opaque, active,
    }));

}

pub fn end_opening(game: &mut Game<'_>, batch: &mut HudBatch) {
    let Some(draw) = OPENING_DRAW.take() else { return };
    if draw.active {
        for vertex in &mut batch.vertices[draw.first..] {
            vertex.pos[1] += draw.view.shift;
        }
        batch.clip_since(draw.first, 0.0, draw.view.top, batch.width, draw.view.bottom);
    }
    if settings::current().mask_debug && draw.view.bottom > draw.view.top {
        // ABGR (Unorm8x4): matches Java ARGB(50, 255, 255, 0) yellow.
        batch.fill(&game.gui.atlas, 0.0, draw.view.top, batch.width, draw.view.bottom - draw.view.top, 0x3200_ffff);
    }
}

pub fn wheel(game: &mut Game<'_>, amount: f32) -> bool {
    if !amount.is_finite() || amount == 0.0 || game.ui.in_bed_chat || game.pvp.chat_search
        || game.ui.chat_screen.is_none()
    { return false }
    let shift = game.has_shift_down();
    let chat = &mut game.ui.chat;
    if chat.queue != 0 || chat.abilities.any_restriction() { return false }
    let max = chat.lines.len().saturating_sub(chat.lines_per_page(true));
    if max == 0 { return false }
    let id = std::ptr::from_ref(&*chat).addr();
    let old = chat.scroll;
    let delta = history_wheel_lines(amount, shift);
    let touchpad = smooth_scrolling_core::touchpad::event_is_touchpad();
    let logical = FOCUSED.with_borrow_mut(|state| state.wheel(id, old, delta, max,
        chat.options.line_height().max(1) as u32, touchpad));
    chat.scroll_by(logical as i32 - old as i32, true);
    smooth_scrolling_core::touchpad::set_wheel_accepted(true);
    true
}

/// In the pinned Chat::layout, the scrollbar is the first fill to the right
/// of the history. Each layout starts with a pose push and ends with a pop.
fn scrollbar(draws: &[GuiDraw], width: i32) -> Option<usize> {
    draws.iter().position(|cmd| matches!(cmd, GuiDraw::Fill { x0, .. } if *x0 == width + 4))
}

pub fn paint(game: &mut Game<'_>, batch: &mut HudBatch, ticks: f32, offset: [f32; 2]) -> bool {
    let chat = &mut game.ui.chat;
    // These overlays have their own cursor routing. Let Horizon draw the
    // complete view while one of them owns the chat area.
    if offset != [0.0, 0.0] || chat.queue != 0 || chat.search_prompt
        || chat.abilities.any_restriction() || game.ui.in_bed_chat
        || game.ui.chat_screen.as_ref().is_some_and(|s| s.suggestions_visible())
    {
        FOCUSED.with_borrow_mut(|state| *state = Default::default());
        return false;
    }
    let scale = chat.options.scale as f32;
    let height = batch.height as i32;
    let rows = chat.lines_per_page(true);
    let line_height = chat.options.line_height().max(1) as u32;
    let width = (chat.options.width_px() as f32 / scale).ceil() as i32;
    let layout = ChatLayout {
        line_height,
        bottom: ((height - 40) as f32 / scale).floor() as i32,
        scale,
        visible_lines: rows,
    };
    let id = std::ptr::from_ref(&*chat).addr();
    let logical = chat.scroll;
    let snapshot = HistorySnapshot {
        id, target: logical, received: chat.received, total: chat.lines.len(),
        layout, right: (width + 8) as f32 * scale,
    };
    let view = FOCUSED.with_borrow_mut(|state| state.frame(snapshot, Instant::now(), |count| {
        chat.messages.iter().take(count).take_while(|m| m.repeats == 1)
            .map(|m| m.wrapped).sum::<usize>().min(chat.lines.len())
    }));
    let arrival = OPENING_DRAW.get().and_then(|draw| draw.arrival);
    let view = view.or_else(|| arrival.map(|frame| HistoryView {
        first: frame.first_line,
        shift: frame.first_line_offset_px as f32 * scale,
        top: layout.bottom as f32 * scale - (rows as u32 * line_height) as f32 * scale,
        bottom: layout.bottom as f32 * scale,
        right: snapshot.right,
    }));
    FOCUSED.with_borrow_mut(|state| state.visible = view);
    let Some(view) = view else {
        // Keep Java 3.0.2's Math.round scrollbar thumb placement even after
        // history motion settles so the thumb never snaps back by 1 px.
        if chat.lines.len() > rows {
            let track = (rows as u32 * line_height) as f32;
            let total = chat.lines.len() as f32;
            let shift = rounded_thumb_shift(logical, logical as f32, track, total, scale);
            if shift != 0.0 {
                let mut normal = chat.layout(height, ticks, true);
                if let Some(bar_start) = scrollbar(&normal, width) {
                    let mut bar = normal.split_off(bar_start);
                    bar.insert(0, normal[0].clone());
                    normal.push(GuiDraw::Pop);
                    hud_layout::paint(batch, &game.gui.atlas, &normal);
                    let start = batch.vertices.len();
                    hud_layout::paint(batch, &game.gui.atlas, &bar);
                    for v in &mut batch.vertices[start..] {
                        v.pos[1] += shift;
                    }
                    return true;
                }
            }
        }
        return false;
    };
    let mut normal = chat.layout(height, ticks, true);
    let bar = scrollbar(&normal, width).map(|bar_start| {
        let mut bar = normal.split_off(bar_start);
        bar.insert(0, normal.remove(0));
        bar
    });

    let saved_height = chat.options.height_focused;
    chat.scroll = view.first;
    if view.shift > 0.0 {
        chat.options.height_focused += f64::from(line_height) / 160.0;
    }
    let mut history = chat.layout(height, ticks, true);
    chat.scroll = logical;
    chat.options.height_focused = saved_height;
    if let Some(index) = scrollbar(&history, width) {
        history.truncate(index);
        history.push(GuiDraw::Pop);
    }
    let start = batch.vertices.len();
    hud_layout::paint(batch, &game.gui.atlas, &history);
    for v in &mut batch.vertices[start..] {
        v.pos[1] += view.shift;
    }
    batch.clip_since(start, 0.0, view.top, batch.width, view.bottom);

    if let Some(bar) = bar {
        let start = batch.vertices.len();
        hud_layout::paint(batch, &game.gui.atlas, &bar);
        let position = view.first as f32 + view.shift / (scale * line_height as f32);
        let track = (rows as u32 * line_height) as f32;
        let total = chat.lines.len() as f32;
        let shift = rounded_thumb_shift(logical, position, track, total, scale);
        for v in &mut batch.vertices[start..] {
            v.pos[1] += shift;
        }
    }
    true
}

#[derive(Clone, Copy)]
struct Pointer {
    cursor: (f32, f32),
    logical: usize,
    height: f64,
    view: HistoryView,
}

thread_local! {
    static POINTER: Cell<Option<Pointer>> = const { Cell::new(None) };
    static ICON_START: Cell<Option<usize>> = const { Cell::new(None) };
}

pub fn begin_pointer(game: &mut Game<'_>) {
    let chat = &mut game.ui.chat;
    if game.pvp.chat_search || chat.queue != 0
        || game.ui.chat_screen.as_ref().is_none_or(|s| s.suggestions_visible()) {
        return;
    }
    let (x, y) = game.cursor;
    let history = FOCUSED.with_borrow(|state| state.visible);
    let opening = FOCUSED_OPENING.get();
    let Some(mut view) = history.or(opening.map(|(_, nominal)| nominal)) else { return };
    let mut hidden = false;
    if let Some((mask, nominal)) = opening {
        let contains = mask.contains(x, y);
        hidden = !contains && nominal.contains(x, y);
        if !contains && !hidden { return }
        view.top = mask.top;
        view.bottom = mask.bottom;
        view.shift += mask.shift;
    } else if !view.contains(x, y) {
        return;
    }
    POINTER.set(Some(Pointer { cursor: game.cursor, logical: chat.scroll, height: chat.options.height_focused, view }));
    if hidden {
        game.cursor.1 = -1.0;
        return;
    }
    chat.scroll = view.first;
    if history.is_some() {
        chat.options.height_focused += f64::from(chat.options.line_height()) / 160.0;
    }
    game.cursor.1 -= view.shift;
}

pub fn restore_cursor(game: &mut Game<'_>) {
    if let Some(p) = POINTER.get() {
        game.cursor = p.cursor;
    }
}

pub fn end_pointer(game: &mut Game<'_>) {
    if let Some(p) = POINTER.take() {
        game.cursor = p.cursor;
        game.ui.chat.scroll = p.logical;
        game.ui.chat.options.height_focused = p.height;
    }
}

pub fn icon_start(batch: &HudBatch) {
    ICON_START.set(POINTER.get().map(|_| batch.vertices.len()));
}

pub fn icon_end(batch: &mut HudBatch) {
    if let (Some(start), Some(p)) = (ICON_START.take(), POINTER.get()) {
        for v in &mut batch.vertices[start..] {
            v.pos[1] += p.view.shift;
        }
        batch.clip_since(start, 0.0, p.view.top, batch.width, p.view.bottom);
    }
}

pub fn paint_unfocused(game: &mut Game<'_>, batch: &mut HudBatch, ticks: f32, offset: [f32; 2]) {
    FOCUSED.with_borrow_mut(|state| *state = Default::default());
    let chat = &mut game.ui.chat;
    let native_smooth = chat.smooth;
    let logical_scroll = chat.scroll;
    let original_height = chat.options.height_unfocused;
    let line_height = chat.options.line_height().max(1);
    let page_rows = chat.lines_per_page(false);
    let scale = chat.options.scale as f32;
    let mut shift = 0.0;
    let mut layout_ticks = ticks;
    let draw = OPENING_DRAW.get();
    if let Some(draw) = draw {
        if let Some(arrival) = draw.arrival {
            chat.scroll = arrival.first_line.min(chat.lines.len());
            shift = arrival.first_line_offset_px as f32 * scale;
        }
        if draw.opaque {
            // Java selects ceil(mask + fractional scroll) rows at full alpha.
            let rows = draw.arrival.map_or(draw.mask_frame.lines_to_draw, |arrival| {
                draw.mask_frame.rows_with_offset(arrival.first_line_offset_px, line_height as u32)
            });
            let height = rows as f64 * f64::from(line_height);
            chat.options.height_unfocused = (height + 0.5 - 20.0) / 160.0;
            chat.smooth = false;
            layout_ticks = 0.0;
        } else if shift > 0.0 {
            chat.options.height_unfocused += f64::from(line_height) / 160.0;
        }
    }
    chat.draw_at(batch, &game.gui.atlas, layout_ticks, false, offset);
    chat.smooth = native_smooth;
    chat.scroll = logical_scroll;
    chat.options.height_unfocused = original_height;
    if let Some(draw) = draw.filter(|draw| draw.arrival.is_some()) {
        for vertex in &mut batch.vertices[draw.first..] {
            vertex.pos[1] += shift;
        }
        let bottom = draw.view.bottom - draw.view.shift;
        let top = if draw.opaque {
            draw.view.top - draw.view.shift
        } else {
            bottom - page_rows as f32 * line_height as f32 * scale
        };
        if !draw.opaque || !draw.active {
            batch.clip_since(draw.first, 0.0, top, batch.width, bottom);
        }
    }
    end_opening(game, batch);
}
