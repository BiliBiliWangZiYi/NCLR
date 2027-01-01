// SPDX-License-Identifier: GPL-3.0-only
// Pinned Horizon adapter, compiled in the creative screen module.
use super::{Creative, Game, HudBatch, ItemStack, Screen};
use smooth_scrolling_core::{creative::{CreativeGrid, CreativeMotion, ITEM_SCISSOR, ROW_PX}, settings};
use std::{
    cell::RefCell,
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Default)]
struct GridState {
    items: Option<Arc<[ItemStack]>>,
    tab: usize,
    owner: usize,
    position: CreativeMotion,
    target: f64,
    emitted: f32,
    last: Option<Instant>,
    grid: Option<CreativeGrid>,
    painted: bool,
    painting: bool,
    drawing: bool,
}

thread_local! {
    static GRID: RefCell<GridState> = RefCell::default();
}

/// Take the wheel at the host's bundle-to-grid routing decision.
pub fn wheel(game: &Game<'_>, amount: f32) -> bool {
    GRID.with_borrow_mut(|state| {
        if game.screen != Screen::Creative || game.creative_screen.tab().inventory
            || game.creative_screen.scroll != state.emitted || game.creative_screen.scrolling
            || state.owner != std::ptr::from_ref(&game.creative_screen).addr() { return false }
        let items = game.creative_screen.items(&game.pack.names);
        let rows = items.len().div_ceil(9).saturating_sub(5) as u32;
        if rows == 0 || !amount.is_finite() || state.tab != game.creative_screen.selected
            || state.items.as_ref().is_none_or(|previous| !Arc::ptr_eq(previous, &items)) { return false }
        let config = settings::current().creative;
        let touchpad = smooth_scrolling_core::touchpad::event_is_touchpad();
        state.target = state.position.scroll(state.target, f64::from(amount), rows, touchpad, config);
        smooth_scrolling_core::touchpad::set_wheel_accepted(config.pixels_per_notch != 0.0);
        true
    })
}

pub fn frame(game: &mut Game<'_>) {
    GRID.with_borrow_mut(|state| {
        state.painted = false;
        if game.creative_screen.tab().inventory {
            *state = GridState::default();
            return;
        }
        let items = game.creative_screen.items(&game.pack.names);
        let rows = items.len().div_ceil(9).saturating_sub(5) as u32;
        if rows == 0 {
            *state = GridState::default();
            return;
        }
        let owner = std::ptr::from_ref(&game.creative_screen).addr();
        let tab = game.creative_screen.selected;
        let now = Instant::now();
        let elapsed = state.last.map(|last| now.saturating_duration_since(last));
        let reset = state.owner != owner || state.tab != tab
            || state.items.as_ref().is_none_or(|previous| !Arc::ptr_eq(previous, &items))
            || elapsed.is_none_or(|duration| duration > Duration::from_millis(500));
        if reset {
            *state = GridState { owner, tab, items: Some(items), ..Default::default() };
        }
        let current = game.creative_screen.scroll;
        if reset || current != state.emitted {
            state.target = f64::from(current) * f64::from(rows) * f64::from(ROW_PX);
            // A drag updates the goal immediately. Java still eases the
            // drawn rows toward it on every frame while the thumb is held.
            if reset || !game.creative_screen.scrolling {
                state.position.sync(state.target);
            }
        }
        let ticks = elapsed.unwrap_or_default().as_secs_f32() * 20.0;
        let grid = state.position.grid(state.target, ticks, rows, settings::current().creative);
        state.grid = Some(grid);
        state.drawing = true;
        // The game's click, hotkey and pickup paths all resolve relative to
        // Creative::first_row. Give them the same integer base as the draw.
        state.emitted = grid.first_row as f32 / rows as f32;
        game.creative_screen.scroll = state.emitted;
        state.last = Some(now);
    });
}

fn active_grid(game: &Game<'_>) -> Option<CreativeGrid> {
    if game.screen != Screen::Creative || game.creative_screen.tab().inventory {
        return None;
    }
    GRID.with_borrow(|state| {
        if state.owner != std::ptr::from_ref(&game.creative_screen).addr()
            || state.tab != game.creative_screen.selected || state.emitted != game.creative_screen.scroll
        { return None }
        state.grid
    })
}

pub fn pick(game: &Game<'_>, batch: &HudBatch, x: f32, y: f32) -> Option<usize> {
    let grid = active_grid(game)?;
    let (ox, oy) = Game::creative_origin(batch);
    grid.slot_at(x - ox - 8.0, y - oy - 17.0).map(|slot| Creative::DISPLAY + slot)
}

fn grid_origin(game: &Game<'_>, batch: &HudBatch, x: f32, y: f32) -> Option<(f32, f32)> {
    active_grid(game)?;
    if !GRID.with_borrow(|state| state.drawing) { return None }
    let (ox, oy) = Game::creative_origin(batch);
    let (rx, ry) = (x - ox - 9.0, y - oy - 18.0);
    if (0.0..162.0).contains(&rx) && (0.0..90.0).contains(&ry) && rx % 18.0 == 0.0 && ry % 18.0 == 0.0 {
        Some((ox, oy))
    } else {
        None
    }
}

pub fn suppress_highlight(game: &Game<'_>, batch: &HudBatch, x: f32, y: f32) -> bool {
    grid_origin(game, batch, x, y).is_some() && !GRID.with_borrow(|state| state.painting)
}

/// Replace only the item-tab grid calls. Keep the surrounding native screen,
/// decorations and tooltip pipeline. A draw attempt occurs at the first
/// occupied cell, so we never have to reconstruct the screen around it.
pub fn paint(game: &Game<'_>, batch: &mut HudBatch, x: f32, y: f32) -> bool {
    let Some((ox, oy)) = grid_origin(game, batch, x, y) else { return false };
    let Some(grid) = active_grid(game) else { return false };
    let Some(items) = GRID.with_borrow_mut(|state| {
        if state.painted { return None }
        state.painted = true;
        state.painting = true;
        state.items.clone()
    }) else { return true };
    let hit = pick(game, batch, game.cursor.0, game.cursor.1);
    let start = batch.vertices.len();
    for row in 0..grid.visible_rows() as usize {
        for column in 0..9 {
            let slot = row * 9 + column;
            let item = grid.first_row as usize * 9 + slot;
            let Some(stack) = items.get(item).filter(|stack| stack.count > 0) else { continue };
            let x = ox + 9.0 + column as f32 * 18.0;
            let y = oy + 18.0 + row as f32 * 18.0 + grid.offset_y;
            let over = hit == Some(Creative::DISPLAY + slot);
            if over { game.draw_slot_highlight(batch, false, x, y); }
            game.draw_item_model(batch, stack, x, y);
            game.draw_item_decorations(batch, stack, x, y, None);
            if over {
                game.draw_slot_highlight(batch, true, x, y);
            }
        }
    }
    let [cx0, cy0, cx1, cy1] = ITEM_SCISSOR;
    batch.clip_since(start, ox + cx0, oy + cy0, ox + cx1, oy + cy1);
    GRID.with_borrow_mut(|state| state.painting = false);
    true
}

pub fn position_thumb(game: &Game<'_>, batch: &mut HudBatch) {
    if !GRID.with_borrow_mut(|state| std::mem::take(&mut state.drawing)) { return }
    if active_grid(game).is_none() { return }
    let original = game.creative_screen.scroller_offset();
    let shown = GRID.with_borrow(|state| {
        let rows = state.items.as_ref().map_or(0, |items| items.len().div_ceil(9).saturating_sub(5));
        ((Creative::SCROLL_HEIGHT - 17.0) * state.position.normalized_position(rows as u32)).trunc()
    });
    if shown == original { return }
    let Some(sprite) = game.gui.atlas.sprites.get("gui/sprites/container/creative_inventory/scroller") else { return };
    let (ox, oy) = Game::creative_origin(batch);
    let position = [ox + Creative::SCROLL_X, oy + Creative::SCROLL_Y + original];
    if let Some(quad) = batch.vertices.chunks_exact_mut(6).rev().find(|quad| {
        quad[0].pos == position && quad[0].uv == [sprite.u0, sprite.v0] && quad[2].uv == [sprite.u1, sprite.v1]
    }) {
        for vertex in quad { vertex.pos[1] += shown - original; }
    }
}

/// Substitute the panel quad before screen-specific overlays draw. The
/// borders retain their original pixels while the grid tiles vertically.
pub fn paint_background(game: &Game<'_>, batch: &mut HudBatch) {
    let Some(grid) = active_grid(game) else { return };
    if !GRID.with_borrow(|state| state.drawing) || grid.background_offset_y == 0.0 { return }
    let background = if game.creative_screen.tab().search {
        "gui/container/creative_inventory/tab_item_search"
    } else {
        "gui/container/creative_inventory/tab_items"
    };
    let Some(sprite) = game.gui.atlas.sprites.get(background) else { return };
    let (ox, oy) = Game::creative_origin(batch);
    let (width, height) = (Creative::WIDTH, Creative::HEIGHT);
    let du = (sprite.u1 - sprite.u0) / sprite.w as f32;
    let dv = (sprite.v1 - sprite.v0) / sprite.h as f32;
    let Some(index) = batch.vertices.chunks_exact(6).rposition(|vertices| {
        vertices[0].pos == [ox, oy] && vertices[2].pos == [ox + width, oy + height]
            && vertices[0].uv == [sprite.u0, sprite.v0]
    }) else { return };
    let start = index * 6;
    let end = start + 6;
    let mut quad = [batch.vertices[start]; 6];
    quad.copy_from_slice(&batch.vertices[start..end]);
    let [cx0, cy0, cx1, cy1] = ITEM_SCISSOR;
    let mut vertices = Vec::with_capacity(36);
    let mut piece = |left: f32, top: f32, right: f32, bottom: f32, source_y: f32| {
        if right <= left || bottom <= top { return }
        vertices.extend(quad.map(|mut vertex| {
            let x = if vertex.pos[0] == ox { left } else { right };
            let y = if vertex.pos[1] == oy { top } else { bottom };
            vertex.pos = [ox + x, oy + y];
            vertex.uv = [sprite.u0 + x * du, sprite.v0 + (source_y + y - top) * dv];
            vertex
        }));
    };
    piece(0.0, 0.0, width, cy0, 0.0);
    piece(0.0, cy1, width, height, cy1);
    piece(0.0, cy0, cx0, cy1, cy0);
    piece(cx1, cy0, width, cy1, cy0);
    let (seam, source_y, second_y) =
        grid.background_split(settings::current().resource_pack_compatibility);
    piece(cx0, cy0, cx1, seam, source_y);
    piece(cx0, seam, cx1, cy1, second_y);
    let extra = (vertices.len() - 6) as u32;
    batch.vertices.splice(start..end, vertices);
    for (range, _) in &mut batch.blends {
        if range.start >= end as u32 {
            range.start += extra;
            range.end += extra;
        } else if range.end >= end as u32 {
            range.end += extra;
        }
    }
    if batch.blur_at >= end as u32 { batch.blur_at += extra; }
}

pub fn partial_row_tooltip(game: &mut Game<'_>, batch: &mut HudBatch) {
    let Some(slot) = pick(game, batch, game.cursor.0, game.cursor.1) else { return };
    if slot < Creative::DISPLAY + 45 { return }
    let Some(grid) = active_grid(game) else { return };
    let index = grid.first_row as usize * 9 + slot - Creative::DISPLAY;
    let Some(stack) = game.creative_screen.shown(&game.pack.names, index) else { return };
    if game.tooltip_with_carried(&stack) {
        let tabs = game.creative_tooltip_tabs(&stack, true);
        game.draw_stack_tooltip_with(batch, &stack, true, game.cursor.0, game.cursor.1, tabs);
    }
}
