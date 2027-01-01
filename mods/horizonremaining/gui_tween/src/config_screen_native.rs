// SPDX-License-Identifier: MIT
//! Custom Horizon settings screen for GUI Tween, compiled into `game::interface::options`.
//!
//! Renders categorized settings with sliders, toggles, easing/preset cyclers, per-row Reset
//! buttons, tooltips, keyboard/wheel/scrollbar navigation, a DonationAlerts support card, and
//! a Save/Cancel draft workflow. Active only while `Page::NativeSettings` targets `gui_tween`,
//! so other mods' settings screens (such as Smooth Scrolling) are never affected.

use super::{Game, Screen};
use gui_tween_core::config_schema::{Category, Draft, EntryKind, wrap_lines};
use horizon_client::{
    font::Patch,
    hud::{HudAtlas, HudBatch, PACK_ICON_SIZE, rgba},
    options_ui::Page,
    pack_screen,
    text::Text,
    ui,
};
use std::cell::RefCell;
use std::time::Instant;
use winit::keyboard::KeyCode;

const MOD_ID: &str = "gui_tween";
/// Dedicated HUD atlas pack-icon slot for GUI Tween's header icon (distinct from slot 63).
const ICON_SPRITE: &str = "horizon/pack-icon62";

const HEADER_H: f32 = 32.0;
const FOOTER_H: f32 = 36.0;
const TOP_PAD: f32 = 8.0;
const BOTTOM_PAD: f32 = 12.0;
const SECTION_H: f32 = 22.0;
const SECTION_GAP: f32 = 6.0;
const ROW_H: f32 = 24.0;
const WIDGET_H: f32 = 20.0;
const ROW_GAP: f32 = 6.0;
const FOOTER_GAP: f32 = 8.0;
const SCROLL_RATE: f32 = 24.0;
const DONATE_TOP_GAP: f32 = 10.0;
const DONATE_CARD_H: f32 = 66.0;

// Visual palette matching Horizon's dark purple mod-settings aesthetic.
const COL_BANNER_BG: u32 = rgba(28, 22, 46, 215);
const COL_ACCENT: u32 = rgba(155, 118, 255, 255);
const COL_BANNER_TEXT: u32 = rgba(225, 218, 255, 255);
const COL_ICON_BORDER: u32 = rgba(155, 118, 255, 220);
const COL_CARD_BG: u32 = rgba(26, 20, 44, 225);
const COL_CARD_BORDER: u32 = rgba(116, 86, 204, 215);
const COL_SUBTITLE: u32 = rgba(198, 192, 218, 255);
const COL_DONATE_BTN: u32 = rgba(58, 38, 108, 235);
const COL_DONATE_BTN_HOVER: u32 = rgba(78, 52, 142, 245);
const COL_DONATE_ORANGE: u32 = rgba(255, 145, 36, 255);
const COL_WHITE: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

enum Item {
    Heading {
        title: &'static str,
        y: f32,
    },
    Row {
        index: usize,
        y: f32,
    },
    DonateCard {
        y: f32,
    },
}

struct Layout {
    width: f32,
    height: f32,
    col_x: f32,
    col_w: f32,
    control_w: f32,
    reset_w: f32,
    bar_x: f32,
    list_top: f32,
    list_bottom: f32,
    content_h: f32,
    items: Vec<Item>,
    cancel_rect: Rect,
    save_rect: Rect,
}

impl Layout {
    fn compute(width: f32, height: f32, draft: &Draft) -> Self {
        let col_w = (width - 28.0).clamp(160.0, 440.0).floor();
        let col_x = ((width - col_w) * 0.5).floor();
        let reset_w = if col_w >= 260.0 { 58.0 } else { 46.0 };
        let control_w = (col_w - reset_w - ROW_GAP).max(80.0);
        let bar_x = (col_x + col_w + 4.0).min(width - 8.0);
        let list_top = HEADER_H;
        let list_bottom = (height - FOOTER_H).max(list_top + 1.0);

        let mut items = Vec::with_capacity(draft.entries().len() + 10);
        let mut y = TOP_PAD;
        let mut current_cat: Option<Category> = None;
        for (index, entry) in draft.entries().iter().enumerate() {
            if current_cat != Some(entry.category) {
                if current_cat.is_some() {
                    y += SECTION_GAP;
                }
                items.push(Item::Heading {
                    title: entry.category.title(),
                    y,
                });
                y += SECTION_H + 2.0;
                current_cat = Some(entry.category);
            }
            items.push(Item::Row { index, y });
            y += ROW_H;
        }
        y += DONATE_TOP_GAP;
        items.push(Item::DonateCard { y });
        y += DONATE_CARD_H + BOTTOM_PAD;

        let footer_y = height - FOOTER_H + ((FOOTER_H - WIDGET_H) * 0.5).floor();
        let half_w = ((col_w - FOOTER_GAP) * 0.5).floor();
        let cancel_rect = Rect {
            x: col_x,
            y: footer_y,
            w: half_w,
            h: WIDGET_H,
        };
        let save_rect = Rect {
            x: col_x + half_w + FOOTER_GAP,
            y: footer_y,
            w: col_w - half_w - FOOTER_GAP,
            h: WIDGET_H,
        };

        Self {
            width,
            height,
            col_x,
            col_w,
            control_w,
            reset_w,
            bar_x,
            list_top,
            list_bottom,
            content_h: y,
            items,
            cancel_rect,
            save_rect,
        }
    }

    fn control_rect(&self, item_y: f32, scroll: f32) -> Rect {
        Rect {
            x: self.col_x,
            y: self.list_top + item_y - scroll,
            w: self.control_w,
            h: WIDGET_H,
        }
    }

    fn reset_rect(&self, item_y: f32, scroll: f32) -> Rect {
        Rect {
            x: self.col_x + self.control_w + ROW_GAP,
            y: self.list_top + item_y - scroll,
            w: self.reset_w,
            h: WIDGET_H,
        }
    }

    fn donate_card_rect(&self, item_y: f32, scroll: f32) -> Rect {
        Rect {
            x: self.col_x,
            y: self.list_top + item_y - scroll,
            w: self.col_w,
            h: DONATE_CARD_H,
        }
    }

    fn donate_button_rect(&self, card: Rect) -> Rect {
        let btn_w = (card.w - 24.0).clamp(130.0, 236.0).floor();
        let btn_x = (card.x + (card.w - btn_w) * 0.5).floor();
        Rect {
            x: btn_x,
            y: card.y + card.h - 27.0,
            w: btn_w,
            h: WIDGET_H,
        }
    }
}

#[derive(Default)]
struct ScreenState {
    draft: Option<Draft>,
    scroll: ui::Scroll,
    scroll_target: f32,
    last_frame: Option<Instant>,
    dragging_slider: Option<usize>,
    icon_revision: Option<u64>,
    icon_rgba: Option<std::sync::Arc<[u8]>>,
}

thread_local! {
    static STATE: RefCell<ScreenState> = RefCell::new(ScreenState::default());
}

fn is_active(game: &Game<'_>) -> bool {
    matches!(
        game.ui.options.page(),
        Page::NativeMod(idx)
            if game
                .settings
                .mods
                .installed
                .get(idx)
                .is_some_and(|m| m.id == MOD_ID)
    )
}

fn ensure_draft<'a>(state: &'a mut ScreenState, game: &Game<'_>) -> &'a mut Draft {
    state.draft.get_or_insert_with(|| {
        state.scroll = ui::Scroll::default();
        state.scroll_target = 0.0;
        state.last_frame = Some(Instant::now());
        state.dragging_slider = None;
        Draft::from_reader(|key| game.stored_setting(MOD_ID, key))
    })
}

fn clear_draft(state: &mut ScreenState) {
    state.draft = None;
    state.dragging_slider = None;
    state.scroll.release();
    state.scroll_target = state.scroll.amount;
    state.last_frame = None;
}

fn ensure_header_icon(state: &mut ScreenState, game: &mut Game<'_>) -> bool {
    let revision = game.gui.atlas.revision;
    if state.icon_revision == Some(revision) {
        return game.gui.atlas.sprites.contains_key(ICON_SPRITE);
    }
    let Some(rect) = game.gui.atlas.sprites.get(ICON_SPRITE).copied() else {
        return false;
    };
    let rgba = state
        .icon_rgba
        .get_or_insert_with(|| {
            pack_screen::load_icon(gui_tween_core::ICON_PNG)
                .unwrap_or_else(|| std::sync::Arc::from(Vec::new()))
        })
        .clone();
    if rgba.len() != (PACK_ICON_SIZE * PACK_ICON_SIZE * 4) as usize {
        return false;
    }
    game.map_patches.push(Patch {
        x: (rect.u0 * game.gui.atlas.width as f32).round() as u32,
        y: (rect.v0 * game.gui.atlas.height as f32).round() as u32,
        width: PACK_ICON_SIZE,
        height: PACK_ICON_SIZE,
        rgba: rgba.to_vec(),
    });
    state.icon_revision = Some(revision);
    true
}

fn draw_border(batch: &mut HudBatch, atlas: &HudAtlas, r: Rect, color: u32) {
    batch.fill(atlas, r.x, r.y, r.w, 1.0, color);
    batch.fill(atlas, r.x, r.y + r.h - 1.0, r.w, 1.0, color);
    batch.fill(atlas, r.x, r.y + 1.0, 1.0, (r.h - 2.0).max(0.0), color);
    batch.fill(
        atlas,
        r.x + r.w - 1.0,
        r.y + 1.0,
        1.0,
        (r.h - 2.0).max(0.0),
        color,
    );
}

fn draw_alert_badge(batch: &mut HudBatch, atlas: &HudAtlas, x: f32, y: f32) {
    // 16x16 orange rounded-feel badge with a crisp white bell icon inside.
    batch.fill(atlas, x, y, 16.0, 16.0, COL_DONATE_ORANGE);
    batch.fill(atlas, x + 7.0, y + 3.0, 2.0, 1.0, COL_WHITE);
    batch.fill(atlas, x + 5.0, y + 4.0, 6.0, 2.0, COL_WHITE);
    batch.fill(atlas, x + 4.0, y + 6.0, 8.0, 4.0, COL_WHITE);
    batch.fill(atlas, x + 3.0, y + 10.0, 10.0, 2.0, COL_WHITE);
    batch.fill(atlas, x + 7.0, y + 12.0, 2.0, 2.0, COL_WHITE);
}

fn draw_donate_card(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    card: Rect,
    btn: Rect,
    btn_hover: bool,
) {
    batch.fill(atlas, card.x, card.y, card.w, card.h, COL_CARD_BG);
    draw_border(batch, atlas, card, COL_CARD_BORDER);
    batch.fill(atlas, card.x, card.y, 2.0, card.h, COL_ACCENT);

    let icon_x = card.x + 10.0;
    let icon_y = card.y + 10.0;
    draw_alert_badge(batch, atlas, icon_x, icon_y);

    let text_x = icon_x + 22.0;
    batch.text(atlas, "Support the developer", text_x, card.y + 8.0, COL_WHITE, true);
    batch.text(
        atlas,
        "Support further development of the Horizon port.",
        text_x,
        card.y + 20.0,
        COL_SUBTITLE,
        true,
    );

    let btn_fill = if btn_hover {
        COL_DONATE_BTN_HOVER
    } else {
        COL_DONATE_BTN
    };
    batch.fill(atlas, btn.x, btn.y, btn.w, btn.h, btn_fill);
    draw_border(batch, atlas, btn, COL_ACCENT);

    let label = "Donate via DonationAlerts";
    let label_w = HudBatch::text_width(atlas, label);
    let dot_w = 5.0;
    let gap = 5.0;
    let total_w = dot_w + gap + label_w;
    let start_x = (btn.x + (btn.w - total_w) * 0.5).floor();
    let dot_y = btn.y + ((btn.h - dot_w) * 0.5).floor();
    batch.fill(atlas, start_x, dot_y, dot_w, dot_w, COL_DONATE_ORANGE);
    batch.text(
        atlas,
        label,
        start_x + dot_w + gap,
        btn.y + ((btn.h - 8.0) * 0.5).floor(),
        COL_WHITE,
        true,
    );
}

fn leave_page(game: &mut Game<'_>) {
    let events = game.ui.options.back(&mut game.settings);
    let _ = game.handle_option_events(events);
}

fn save_and_leave(game: &mut Game<'_>, draft: &Draft) {
    for (key, value) in draft.to_storage_pairs() {
        game.store_setting(MOD_ID, key, &value);
    }
    super::gui_tween_host::reload_settings(game);
    leave_page(game);
}

pub fn draw(game: &mut Game<'_>, batch: &mut HudBatch) -> Option<()> {
    if !is_active(game) {
        STATE.with_borrow_mut(|state| {
            if state.draft.is_some() {
                clear_draft(state);
            }
        });
        return None;
    }

    let in_world = game.title.is_none();
    let cursor = game.cursor;

    STATE.with_borrow_mut(|state| {
        let has_icon = ensure_header_icon(state, game);
        let atlas = &game.gui.atlas;
        let layout = {
            let draft = ensure_draft(state, game);
            Layout::compute(batch.width, batch.height, draft)
        };
        let max_scroll = (layout.content_h - (layout.list_bottom - layout.list_top)).max(0.0);
        state.scroll_target = state.scroll_target.clamp(0.0, max_scroll);
        let now = Instant::now();
        let dt = state
            .last_frame
            .replace(now)
            .map_or(0.0, |prev| now.saturating_duration_since(prev).as_secs_f32())
            .min(0.1);
        if state.scroll.held() {
            state.scroll_target = state.scroll.amount.clamp(0.0, max_scroll);
        } else if dt > 0.0 {
            let retain = 0.5_f32.powf(dt * 20.0);
            let diff = state.scroll.amount - state.scroll_target;
            if diff.abs() < 0.15 {
                state.scroll.amount = state.scroll_target;
            } else {
                state.scroll.amount = state.scroll_target + diff * retain;
            }
        }
        state
            .scroll
            .clamp(layout.list_top, layout.list_bottom, layout.content_h);
        let scroll = state.scroll.amount;
        let dragging = state.dragging_slider;
        let draft = state.draft.as_ref().expect("draft initialized");

        // List background & top/bottom separators.
        ui::list_background(batch, atlas, layout.list_top, layout.list_bottom, in_world);
        ui::separators(batch, atlas, layout.list_top, layout.list_bottom, in_world);

        // Header: centered 18x18 icon + title.
        let title = "GUI Tween Settings";
        let title_w = HudBatch::text_width(atlas, title);
        let icon_size = 18.0;
        let header_gap = 7.0;
        let header_w = if has_icon {
            icon_size + header_gap + title_w
        } else {
            title_w
        };
        let header_x = ((layout.width - header_w) * 0.5).floor();
        if has_icon {
            let icon_y = ((HEADER_H - icon_size) * 0.5).floor();
            batch.sprite_scaled(
                atlas,
                ICON_SPRITE,
                header_x,
                icon_y,
                icon_size,
                icon_size,
                COL_WHITE,
            );
            draw_border(
                batch,
                atlas,
                Rect {
                    x: header_x - 1.0,
                    y: icon_y - 1.0,
                    w: icon_size + 2.0,
                    h: icon_size + 2.0,
                },
                COL_ICON_BORDER,
            );
            batch.text(
                atlas,
                title,
                header_x + icon_size + header_gap,
                ((HEADER_H - 8.0) * 0.5).floor(),
                COL_WHITE,
                true,
            );
        } else {
            batch.text(
                atlas,
                title,
                header_x,
                ((HEADER_H - 8.0) * 0.5).floor(),
                COL_WHITE,
                true,
            );
        }

        // Scrollable content region (clipped between header and footer separators).
        let clip_start = batch.vertices.len();
        let in_list = cursor.1 >= layout.list_top && cursor.1 < layout.list_bottom;
        let mut hovered_tip: Option<&'static str> = None;

        for item in &layout.items {
            match *item {
                Item::Heading { title, y } => {
                    let sy = layout.list_top + y - scroll;
                    if sy + SECTION_H < layout.list_top || sy > layout.list_bottom {
                        continue;
                    }
                    batch.fill(atlas, layout.col_x, sy, layout.col_w, 20.0, COL_BANNER_BG);
                    batch.fill(atlas, layout.col_x, sy, 2.0, 20.0, COL_ACCENT);
                    ui::centered_text(
                        batch,
                        atlas,
                        &Text::literal(title),
                        layout.col_x,
                        sy + 6.0,
                        layout.col_w,
                        COL_BANNER_TEXT,
                    );
                }
                Item::Row { index, y } => {
                    let ctrl = layout.control_rect(y, scroll);
                    if ctrl.y + ctrl.h < layout.list_top || ctrl.y > layout.list_bottom {
                        continue;
                    }
                    let reset = layout.reset_rect(y, scroll);
                    let ctrl_hover = in_list && ctrl.contains(cursor.0, cursor.1);
                    let reset_hover = in_list && reset.contains(cursor.0, cursor.1);
                    if ctrl_hover {
                        hovered_tip = Some(draft.entries()[index].tooltip);
                    }

                    let label = Text::literal(draft.display_label(index));
                    if let Some(ratio) = draft.slider_ratio(index) {
                        ui::slider(
                            batch,
                            atlas,
                            ctrl.x,
                            ctrl.y,
                            ctrl.w,
                            &label,
                            ratio,
                            ctrl_hover,
                            true,
                            dragging == Some(index),
                        );
                    } else {
                        ui::button(
                            batch,
                            atlas,
                            ctrl.x,
                            ctrl.y,
                            ctrl.w,
                            ctrl.h,
                            &label,
                            true,
                            ctrl_hover,
                        );
                    }

                    let reset_active = !draft.is_default(index);
                    ui::button(
                        batch,
                        atlas,
                        reset.x,
                        reset.y,
                        reset.w,
                        reset.h,
                        &Text::literal("Reset"),
                        reset_active,
                        reset_active && reset_hover,
                    );
                }
                Item::DonateCard { y } => {
                    let card = layout.donate_card_rect(y, scroll);
                    if card.y + card.h < layout.list_top || card.y > layout.list_bottom {
                        continue;
                    }
                    let btn = layout.donate_button_rect(card);
                    let btn_hover = in_list && btn.contains(cursor.0, cursor.1);
                    if btn_hover {
                        hovered_tip = Some(gui_tween_core::DONATION_URL);
                    }
                    draw_donate_card(batch, atlas, card, btn, btn_hover);
                }
            }
        }
        batch.clip_since(
            clip_start,
            0.0,
            layout.list_top,
            layout.width,
            layout.list_bottom,
        );

        // Scrollbar.
        ui::scrollbar(
            batch,
            atlas,
            layout.bar_x,
            layout.list_top,
            layout.list_bottom,
            layout.content_h,
            scroll,
        );

        // Fixed footer: Exit without saving | Save and exit.
        let cancel_hover = layout.cancel_rect.contains(cursor.0, cursor.1);
        let save_hover = layout.save_rect.contains(cursor.0, cursor.1);
        ui::button(
            batch,
            atlas,
            layout.cancel_rect.x,
            layout.cancel_rect.y,
            layout.cancel_rect.w,
            layout.cancel_rect.h,
            &Text::literal("Exit without saving"),
            true,
            cancel_hover,
        );
        ui::button(
            batch,
            atlas,
            layout.save_rect.x,
            layout.save_rect.y,
            layout.save_rect.w,
            layout.save_rect.h,
            &Text::literal("Save and exit"),
            true,
            save_hover,
        );

        // Hover tooltip drawn above the clipped list.
        if let Some(tip) = hovered_tip {
            let max_w = (layout.width * 0.42).clamp(150.0, 260.0);
            let lines: Vec<Text> = wrap_lines(tip, max_w, |s| HudBatch::text_width(atlas, s))
                .into_iter()
                .map(Text::literal)
                .collect();
            ui::tooltip(batch, atlas, &lines, cursor);
        }
    });

    Some(())
}

pub fn mouse(game: &mut Game<'_>, pressed: bool, right: bool) -> Option<horizon_client::Result<()>> {
    if !is_active(game) {
        return None;
    }

    if !pressed {
        if !right {
            game.dragging = false;
            STATE.with_borrow_mut(|state| {
                state.dragging_slider = None;
                state.scroll.release();
            });
        }
        return Some(Ok(()));
    }

    let (w, h) = game.gui_size();
    let cursor = game.cursor;

    enum Outcome {
        None,
        Click,
        Cancel,
        Save(Draft),
        Donate,
    }

    let outcome = STATE.with_borrow_mut(|state| {
        let layout = {
            let draft = ensure_draft(state, game);
            Layout::compute(w, h, draft)
        };
        state
            .scroll
            .clamp(layout.list_top, layout.list_bottom, layout.content_h);

        if !right {
            if layout.cancel_rect.contains(cursor.0, cursor.1) {
                clear_draft(state);
                return Outcome::Cancel;
            }
            if layout.save_rect.contains(cursor.0, cursor.1) {
                let draft = state.draft.take().expect("draft initialized");
                state.dragging_slider = None;
                state.scroll.release();
                return Outcome::Save(draft);
            }
            if state.scroll.press(
                cursor,
                layout.bar_x,
                layout.list_top,
                layout.list_bottom,
                layout.content_h,
            ) {
                return Outcome::None;
            }
        }

        if cursor.1 < layout.list_top || cursor.1 >= layout.list_bottom {
            return Outcome::None;
        }

        let scroll = state.scroll.amount;
        for item in &layout.items {
            match *item {
                Item::Heading { .. } => {}
                Item::Row { index, y } => {
                    let ctrl = layout.control_rect(y, scroll);
                    if ctrl.contains(cursor.0, cursor.1) {
                        let draft = state.draft.as_mut().expect("draft initialized");
                        if matches!(draft.entries()[index].kind, EntryKind::Range { .. }) {
                            if !right {
                                let ratio = ui::slider_value(ctrl.x, ctrl.w, cursor.0);
                                draft.set_slider_ratio(index, ratio);
                                state.dragging_slider = Some(index);
                                return Outcome::Click;
                            }
                        } else {
                            draft.activate(index, !right);
                            return Outcome::Click;
                        }
                    }
                    let reset = layout.reset_rect(y, scroll);
                    if !right && reset.contains(cursor.0, cursor.1) {
                        let draft = state.draft.as_mut().expect("draft initialized");
                        if !draft.is_default(index) {
                            draft.reset_entry(index);
                            return Outcome::Click;
                        }
                    }
                }
                Item::DonateCard { y } => {
                    let card = layout.donate_card_rect(y, scroll);
                    let btn = layout.donate_button_rect(card);
                    if !right && btn.contains(cursor.0, cursor.1) {
                        return Outcome::Donate;
                    }
                }
            }
        }
        Outcome::None
    });

    if !right {
        game.dragging = STATE.with_borrow(|s| s.dragging_slider.is_some() || s.scroll.held());
    }

    match outcome {
        Outcome::None => {}
        Outcome::Click => game.audio.play_button_click(),
        Outcome::Cancel => {
            game.audio.play_button_click();
            leave_page(game);
        }
        Outcome::Save(draft) => {
            game.audio.play_button_click();
            save_and_leave(game, &draft);
        }
        Outcome::Donate => {
            game.audio.play_button_click();
            game.confirm_untrusted_link(gui_tween_core::DONATION_URL, Screen::Options);
        }
    }

    Some(Ok(()))
}

pub fn drag(game: &mut Game<'_>) -> Option<horizon_client::Result<()>> {
    if !is_active(game) {
        return None;
    }

    let (w, h) = game.gui_size();
    let cursor = game.cursor;

    STATE.with_borrow_mut(|state| {
        let Some(draft) = state.draft.as_mut() else {
            return;
        };
        let layout = Layout::compute(w, h, draft);
        if state.scroll.held() {
            state
                .scroll
                .drag(cursor.1, layout.list_top, layout.list_bottom, layout.content_h);
            state.scroll_target = state.scroll.amount;
            return;
        }
        if let Some(index) = state.dragging_slider {
            let ratio = ui::slider_value(layout.col_x, layout.control_w, cursor.0);
            draft.set_slider_ratio(index, ratio);
        }
    });

    Some(Ok(()))
}

pub fn scroll(game: &mut Game<'_>, amount: f32) -> Option<horizon_client::Result<()>> {
    if !is_active(game) {
        return None;
    }

    let (w, h) = game.gui_size();
    STATE.with_borrow_mut(|state| {
        let layout = {
            let draft = ensure_draft(state, game);
            Layout::compute(w, h, draft)
        };
        let max_scroll = (layout.content_h - (layout.list_bottom - layout.list_top)).max(0.0);
        if state.scroll.held() {
            state.scroll_target = state.scroll.amount.clamp(0.0, max_scroll);
        } else {
            state.scroll_target = (state.scroll_target - amount * SCROLL_RATE).clamp(0.0, max_scroll);
        }
    });

    Some(Ok(()))
}

pub fn key(game: &mut Game<'_>, key: KeyCode) -> Option<horizon_client::Result<()>> {
    if !is_active(game) {
        return None;
    }

    if key == KeyCode::Escape {
        STATE.with_borrow_mut(clear_draft);
        leave_page(game);
        return Some(Ok(()));
    }

    let (w, h) = game.gui_size();
    STATE.with_borrow_mut(|state| {
        let layout = {
            let draft = ensure_draft(state, game);
            Layout::compute(w, h, draft)
        };
        let max_scroll = (layout.content_h - (layout.list_bottom - layout.list_top)).max(0.0);
        let page_step = (layout.list_bottom - layout.list_top - ROW_H).max(ROW_H);
        match key {
            KeyCode::ArrowDown => state.scroll_target += ROW_H,
            KeyCode::ArrowUp => state.scroll_target -= ROW_H,
            KeyCode::PageDown => state.scroll_target += page_step,
            KeyCode::PageUp => state.scroll_target -= page_step,
            KeyCode::Home => state.scroll_target = 0.0,
            KeyCode::End => state.scroll_target = max_scroll,
            _ => return,
        }
        state.scroll_target = state.scroll_target.clamp(0.0, max_scroll);
    });

    Some(Ok(()))
}
