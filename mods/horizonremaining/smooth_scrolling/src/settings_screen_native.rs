// SPDX-License-Identifier: GPL-3.0-only
use super::{Game, HudBatch, Result, Screen, smooth_settings};
use horizon_client::{
    desktop,
    font::Patch,
    hud::{HudAtlas, PACK_ICON_SIZE, rgba},
    options_ui::{Event, Page},
    pack_screen,
    text::Text,
    ui,
};
use smooth_scrolling_core::{
    config_ui::{
        self, DONATE_URL, Lang, cancel_label, confirm_body, confirm_cancel_label,
        confirm_copied_notice, confirm_copy_label, confirm_open_label, confirm_title,
        field_tooltip, format_value, group_label, reset_label, save_label, screen_title,
        support_button, support_subtitle, support_title, support_tooltip, wrap_tooltip,
    },
    setting_controls::{Control, FIELDS},
    settings::{self, Settings},
    touchpad,
    universal_scroll::{ScrollDomain, UniversalMotion},
};
use std::{cell::RefCell, sync::Arc, time::Instant};
use winit::keyboard::KeyCode;

const ICON_SLOT_SPRITE: &str = "horizon/pack-icon63";
const ROW: f32 = 24.0;
const HEADING: f32 = 22.0;
const BUTTON: f32 = 20.0;
const RESET_WIDE: f32 = 58.0;
const RESET_NARROW: f32 = 46.0;
const GAP: f32 = 6.0;
const TOP: f32 = 32.0;
const FOOTER: f32 = 36.0;
const CARD_PAD_TOP: f32 = 10.0;
const CARD_PAD_BOTTOM: f32 = 10.0;

thread_local! {
    static DRAFT: RefCell<Option<Draft>> = const { RefCell::new(None) };
    static ICON_RGBA: Option<Arc<[u8]>> = pack_screen::load_icon(smooth_scrolling_core::ICON_PNG);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Value(usize),
    Reset(usize),
    Donate,
    Save,
    Cancel,
}

impl Action {
    fn count() -> usize {
        2 * FIELDS.len() + 3
    }

    fn index(self) -> usize {
        match self {
            Self::Value(i) => 2 * i,
            Self::Reset(i) => 2 * i + 1,
            Self::Donate => 2 * FIELDS.len(),
            Self::Cancel => 2 * FIELDS.len() + 1,
            Self::Save => 2 * FIELDS.len() + 2,
        }
    }

    fn at(index: usize) -> Self {
        let donate = 2 * FIELDS.len();
        if index == donate + 2 {
            Self::Save
        } else if index == donate + 1 {
            Self::Cancel
        } else if index == donate {
            Self::Donate
        } else if index % 2 == 0 {
            Self::Value(index / 2)
        } else {
            Self::Reset(index / 2)
        }
    }

    fn scrollable(self) -> bool {
        !matches!(self, Self::Save | Self::Cancel)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum DragMode {
    Slider(usize),
    Scrollbar { last_y: f32 },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConfirmAction {
    Open,
    Copy,
    Cancel,
}

impl ConfirmAction {
    const ALL: [Self; 3] = [Self::Open, Self::Copy, Self::Cancel];

    fn index(self) -> usize {
        match self {
            Self::Open => 0,
            Self::Copy => 1,
            Self::Cancel => 2,
        }
    }

    fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Open => confirm_open_label(lang),
            Self::Copy => confirm_copy_label(lang),
            Self::Cancel => confirm_cancel_label(lang),
        }
    }
}

struct Draft {
    baseline: Vec<String>,
    values: Vec<String>,
    scroll: f32,
    motion: UniversalMotion,
    drag: Option<DragMode>,
    focused: Option<Action>,
    last_cursor: Option<(f32, f32)>,
    save_failed: bool,
    confirm_donate: bool,
    copied_notice: bool,
    confirm_focus: Option<ConfirmAction>,
}

impl Draft {
    fn new() -> Self {
        let config = settings::current();
        let values: Vec<_> = FIELDS.iter().map(|field| field.raw(config)).collect();
        let mut motion = UniversalMotion::default();
        motion.sync(0.0);
        Self {
            baseline: values.clone(),
            values,
            scroll: 0.0,
            motion,
            drag: None,
            focused: None,
            last_cursor: None,
            save_failed: false,
            confirm_donate: false,
            copied_notice: false,
            confirm_focus: None,
        }
    }

    fn sync_scroll(&mut self, value: f32) {
        self.scroll = value;
        self.motion.sync(f64::from(value));
    }

    fn jump_scroll(&mut self, target: f32, max: f32) {
        let config = settings::current();
        let smoothness = if config.universal.domain_enabled(ScrollDomain::Mods) {
            config.universal.effective_smoothness(config.entry_list.smoothness_percent)
        } else {
            0.0
        };
        let next = self.motion.accept_jump(
            f64::from(self.scroll),
            f64::from(target),
            0.0,
            f64::from(max),
            true,
            smoothness,
        );
        self.scroll = next as f32;
    }

    fn set_range(&mut self, i: usize, value: f64) {
        if let Control::Range { max, step, .. } = FIELDS[i].control {
            let snapped = ((value / step).round() * step).clamp(0.0, max);
            self.values[i] = snapped.to_string();
        }
    }

    fn slider_at(&mut self, i: usize, mouse_x: f32, track: Rect) {
        if let Control::Range { max, .. } = FIELDS[i].control {
            let denom = (track.w - 8.0).max(1.0);
            let fraction = f64::from(((mouse_x - track.x - 4.0) / denom).clamp(0.0, 1.0));
            self.set_range(i, fraction * max);
        }
    }
}

#[derive(Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    fn contains(self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

struct Layout {
    left: f32,
    width: f32,
    reset_w: f32,
    bottom: f32,
    headings: Vec<(&'static str, f32)>,
    rows: Vec<f32>,
    card: Rect,
    donate_btn: Rect,
    subtitle_lines: Vec<String>,
    content_height: f32,
}

impl Layout {
    fn new((width, height): (f32, f32), lang: Lang) -> Self {
        let width_content = (width - 28.0).clamp(160.0, 440.0);
        let left = ((width - width_content) * 0.5).floor();
        let reset_w = if width_content >= 260.0 {
            RESET_WIDE
        } else {
            RESET_NARROW
        };
        let bottom = (height - FOOTER).max(TOP + 24.0);
        let mut headings = Vec::new();
        let mut rows = Vec::new();
        let mut y = TOP + 4.0;
        let mut previous = "";
        for field in FIELDS {
            if field.group != previous {
                headings.push((field.group, y));
                y += HEADING;
                previous = field.group;
            }
            rows.push(y);
            y += ROW;
        }
        y += CARD_PAD_TOP;

        let max_chars = ((width_content - 44.0) / 5.8).floor().max(18.0) as usize;
        let mut subtitle_lines = wrap_tooltip(support_subtitle(lang), max_chars);
        if subtitle_lines.len() > 2 {
            subtitle_lines.truncate(2);
        }
        let card_h = 22.0 + (subtitle_lines.len().max(1) as f32) * 11.0 + 32.0;
        let card = Rect {
            x: left,
            y,
            w: width_content,
            h: card_h,
        };
        let btn_w = (card.w - 20.0).min(240.0).max(150.0).min(card.w - 12.0);
        let donate_btn = Rect {
            x: (card.x + (card.w - btn_w) * 0.5).floor(),
            y: card.y + card.h - 27.0,
            w: btn_w,
            h: BUTTON,
        };
        y += card_h + CARD_PAD_BOTTOM;
        Self {
            left,
            width: width_content,
            reset_w,
            bottom,
            headings,
            rows,
            card,
            donate_btn,
            subtitle_lines,
            content_height: y - TOP,
        }
    }

    fn max_scroll(&self) -> f32 {
        (self.content_height - (self.bottom - TOP)).max(0.0)
    }

    fn scrollbar_x(&self) -> f32 {
        self.left + self.width + 6.0
    }

    fn rect(&self, action: Action, scroll: f32) -> Rect {
        match action {
            Action::Value(i) => Rect {
                x: self.left,
                y: self.rows[i] - scroll,
                w: self.width - self.reset_w - GAP,
                h: BUTTON,
            },
            Action::Reset(i) => Rect {
                x: self.left + self.width - self.reset_w,
                y: self.rows[i] - scroll,
                w: self.reset_w,
                h: BUTTON,
            },
            Action::Donate => Rect {
                x: self.donate_btn.x,
                y: self.donate_btn.y - scroll,
                w: self.donate_btn.w,
                h: self.donate_btn.h,
            },
            Action::Cancel => {
                let btn_w = (self.width - GAP) * 0.5;
                Rect {
                    x: self.left,
                    y: self.bottom + 8.0,
                    w: btn_w,
                    h: BUTTON,
                }
            }
            Action::Save => {
                let btn_w = (self.width - GAP) * 0.5;
                Rect {
                    x: self.left + btn_w + GAP,
                    y: self.bottom + 8.0,
                    w: btn_w,
                    h: BUTTON,
                }
            }
        }
    }

    fn at(&self, cursor: (f32, f32), scroll: f32) -> Option<Action> {
        (0..Action::count()).map(Action::at).find(|action| {
            (!action.scrollable() || (TOP..self.bottom).contains(&cursor.1))
                && self.rect(*action, scroll).contains(cursor)
        })
    }

    fn show_focus(&self, draft: &mut Draft) {
        let Some(focused) = draft.focused else {
            return;
        };
        let (y, h) = match focused {
            Action::Value(i) | Action::Reset(i) => (self.rows[i], BUTTON),
            Action::Donate => (self.card.y, self.card.h),
            Action::Save | Action::Cancel => return,
        };
        let max = self.max_scroll();
        let target = (draft.motion.target() as f32)
            .max(y + h + 4.0 - self.bottom)
            .min(y - TOP - 4.0)
            .clamp(0.0, max);
        draft.jump_scroll(target, max);
    }
}

pub fn reset() {
    DRAFT.with_borrow_mut(|slot| *slot = None);
}

pub fn active(game: &Game<'_>) -> bool {
    game.screen == Screen::Options
        && matches!(
            game.ui.options.page(),
            Page::NativeMod(i)
                if game.settings.mods.installed.get(i).is_some_and(|row| row.id == "smooth_scrolling")
        )
}

fn with_draft<T>(f: impl FnOnce(&mut Draft) -> T) -> T {
    DRAFT.with_borrow_mut(|slot| f(slot.get_or_insert_with(Draft::new)))
}

fn is_field_default(i: usize, raw: &str) -> bool {
    let default_raw = FIELDS[i].raw(Settings::default());
    match FIELDS[i].control {
        Control::Toggle(_) => raw == default_raw,
        Control::Range { .. } => {
            let a = raw.parse::<f64>().unwrap_or(f64::NAN);
            let b = default_raw.parse::<f64>().unwrap_or(f64::NAN);
            (a - b).abs() < 1e-6
        }
    }
}

fn draw_header(batch: &mut HudBatch, atlas: &HudAtlas, title: &str, layout: &Layout) {
    let title_w = HudBatch::text_width(atlas, title);
    let icon_rect = atlas.sprites.get(ICON_SLOT_SPRITE).copied();
    let icon_rgba = ICON_RGBA.with(|icon| icon.clone());
    let has_icon = icon_rect.is_some() && icon_rgba.is_some();
    let icon_size = 18.0;
    let icon_gap = if has_icon { 7.0 } else { 0.0 };
    let total_w = (if has_icon { icon_size } else { 0.0 }) + icon_gap + title_w;
    let start_x = ((batch.width - total_w) * 0.5).floor();

    if let (Some(pixels), Some(rect)) = (icon_rgba, icon_rect) {
        batch.patches.push(Patch {
            x: (rect.u0 * atlas.width as f32).round() as u32,
            y: (rect.v0 * atlas.height as f32).round() as u32,
            width: PACK_ICON_SIZE,
            height: PACK_ICON_SIZE,
            rgba: pixels.to_vec(),
        });
        let ix = start_x;
        let iy = 7.0;
        batch.fill(atlas, ix - 1.0, iy - 1.0, icon_size + 2.0, icon_size + 2.0, rgba(154, 114, 245, 220));
        batch.rect_uv(ix, iy, icon_size, icon_size, rect, u32::MAX);
    }

    let text_x = start_x + if has_icon { icon_size + icon_gap } else { 0.0 };
    batch.text(atlas, title, text_x, 12.0, rgba(255, 255, 255, 255), true);
    batch.fill(
        atlas,
        layout.left,
        TOP - 3.0,
        layout.width,
        1.0,
        rgba(154, 114, 245, 95),
    );
}

fn draw_support_badge(batch: &mut HudBatch, atlas: &HudAtlas, x: f32, y: f32) {
    // Horizon purple outer frame with stylized DonationAlerts amber badge + white bell silhouette.
    batch.fill(atlas, x, y, 16.0, 16.0, rgba(154, 114, 245, 235));
    batch.fill(atlas, x + 1.0, y + 1.0, 14.0, 14.0, rgba(245, 130, 32, 255));
    batch.fill(atlas, x + 2.0, y + 2.0, 12.0, 4.0, rgba(255, 168, 56, 255));
    // White bell/spark emblem
    batch.fill(atlas, x + 7.0, y + 3.0, 2.0, 2.0, rgba(255, 255, 255, 255));
    batch.fill(atlas, x + 5.0, y + 5.0, 6.0, 4.0, rgba(255, 255, 255, 255));
    batch.fill(atlas, x + 4.0, y + 9.0, 8.0, 2.0, rgba(255, 255, 255, 255));
    batch.fill(atlas, x + 7.0, y + 11.0, 2.0, 2.0, rgba(255, 255, 255, 255));
}

fn draw_support_card(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    layout: &Layout,
    scroll: f32,
    lang: Lang,
    hover: bool,
) {
    let card = Rect {
        y: layout.card.y - scroll,
        ..layout.card
    };
    let btn = layout.rect(Action::Donate, scroll);

    // Horizon dark glass card with violet accent border and left bar
    let border = if hover {
        rgba(176, 142, 255, 230)
    } else {
        rgba(130, 96, 214, 175)
    };
    batch.fill(atlas, card.x, card.y, card.w, card.h, border);
    batch.fill(
        atlas,
        card.x + 1.0,
        card.y + 1.0,
        card.w - 2.0,
        card.h - 2.0,
        rgba(24, 21, 36, 224),
    );
    batch.fill(
        atlas,
        card.x + 1.0,
        card.y + 1.0,
        3.0,
        card.h - 2.0,
        rgba(154, 114, 245, 255),
    );

    let badge_x = card.x + 10.0;
    let badge_y = card.y + 10.0;
    draw_support_badge(batch, atlas, badge_x, badge_y);

    let text_x = badge_x + 22.0;
    let text_right = card.x + card.w - 8.0;
    let text_clip_start = batch.vertices.len();
    batch.text(
        atlas,
        support_title(lang),
        text_x,
        card.y + 8.0,
        rgba(235, 224, 255, 255),
        true,
    );
    for (idx, line) in layout.subtitle_lines.iter().enumerate() {
        batch.text(
            atlas,
            line,
            text_x,
            card.y + 20.0 + (idx as f32) * 11.0,
            rgba(182, 176, 204, 255),
            false,
        );
    }
    batch.clip_since(text_clip_start, text_x, card.y + 2.0, text_right, card.y + card.h - 2.0);

    // Horizon purple-accented DonationAlerts CTA button
    let btn_border = if hover {
        rgba(216, 194, 255, 255)
    } else {
        rgba(154, 114, 245, 235)
    };
    let btn_fill = if hover {
        rgba(92, 62, 152, 245)
    } else {
        rgba(64, 42, 112, 235)
    };
    batch.fill(atlas, btn.x, btn.y, btn.w, btn.h, btn_border);
    batch.fill(atlas, btn.x + 1.0, btn.y + 1.0, btn.w - 2.0, btn.h - 2.0, btn_fill);

    let cta = support_button(lang);
    let cta_w = HudBatch::text_width(atlas, cta);
    let dot_space = 8.0;
    let cta_x = btn.x + ((btn.w - (cta_w + dot_space)) * 0.5).max(4.0);
    let btn_clip = batch.vertices.len();
    batch.fill(
        atlas,
        cta_x,
        btn.y + (btn.h - 4.0) * 0.5,
        4.0,
        4.0,
        rgba(245, 148, 36, 255),
    );
    batch.text(
        atlas,
        cta,
        cta_x + dot_space,
        btn.y + 6.0,
        rgba(255, 255, 255, 255),
        true,
    );
    batch.clip_since(btn_clip, btn.x + 2.0, btn.y + 1.0, btn.x + btn.w - 2.0, btn.y + btn.h - 1.0);
}

pub fn draw(game: &Game<'_>, batch: &mut HudBatch) {
    let atlas = &game.gui.atlas;
    let lang = Lang::from_code(&game.settings.language);
    let layout = Layout::new((batch.width, batch.height), lang);
    let in_world = game.player.is_some();

    ui::list_background(batch, atlas, TOP, layout.bottom, in_world);
    ui::separators(batch, atlas, TOP, layout.bottom, in_world);
    draw_header(batch, atlas, screen_title(lang), &layout);

    with_draft(|draft| {
        let max = layout.max_scroll();
        let held = matches!(draft.drag, Some(DragMode::Scrollbar { .. }));
        let config = settings::current();
        let smoothness = if config.universal.domain_enabled(ScrollDomain::Mods) {
            config.universal.effective_smoothness(config.entry_list.smoothness_percent)
        } else {
            0.0
        };
        let next = draft.motion.frame(
            f64::from(draft.scroll.clamp(0.0, max)),
            0.0,
            f64::from(max),
            held,
            true,
            smoothness,
            Instant::now(),
        );
        draft.scroll = (next as f32).clamp(0.0, max);
        if draft
            .last_cursor
            .is_some_and(|prev| (prev.0 - game.cursor.0).abs() > 0.5 || (prev.1 - game.cursor.1).abs() > 0.5)
        {
            draft.focused = None;
        }
        draft.last_cursor = Some(game.cursor);
        let hovered_action = if draft.confirm_donate {
            None
        } else {
            layout.at(game.cursor, draft.scroll)
        };
        let content_start = batch.vertices.len();

        for &(heading, y) in &layout.headings {
            let hy = y - draft.scroll;
            if hy + HEADING < TOP || hy > layout.bottom {
                continue;
            }
            let title = group_label(heading, lang);
            batch.fill(
                atlas,
                layout.left,
                hy + 2.0,
                layout.width,
                16.0,
                rgba(32, 28, 48, 175),
            );
            batch.fill(
                atlas,
                layout.left,
                hy + 2.0,
                2.0,
                16.0,
                rgba(154, 114, 245, 235),
            );
            let tw = HudBatch::text_width(atlas, title);
            batch.text(
                atlas,
                title,
                layout.left + (layout.width - tw) * 0.5,
                hy + 6.0,
                rgba(222, 208, 255, 255),
                true,
            );
        }

        let reset_text = Text::literal(reset_label(lang));
        for (i, field) in FIELDS.iter().enumerate() {
            let vr = layout.rect(Action::Value(i), draft.scroll);
            if vr.y + vr.h < TOP || vr.y > layout.bottom {
                continue;
            }
            let raw = &draft.values[i];
            let label = Text::literal(format_value(field, raw, lang));
            let val_hover = hovered_action == Some(Action::Value(i))
                || draft.focused == Some(Action::Value(i));
            match field.control {
                Control::Range { max, .. } => {
                    let frac = (raw.parse::<f64>().unwrap_or_default() / max).clamp(0.0, 1.0) as f32;
                    let dragging = draft.drag == Some(DragMode::Slider(i));
                    ui::slider(batch, atlas, vr.x, vr.y, vr.w, &label, frac, val_hover, true, dragging);
                }
                Control::Toggle(_) => {
                    ui::button(batch, atlas, vr.x, vr.y, vr.w, vr.h, &label, true, val_hover);
                }
            }

            let rr = layout.rect(Action::Reset(i), draft.scroll);
            let can_reset = !is_field_default(i, raw);
            let reset_hover = can_reset
                && (hovered_action == Some(Action::Reset(i))
                    || draft.focused == Some(Action::Reset(i)));
            ui::button(batch, atlas, rr.x, rr.y, rr.w, rr.h, &reset_text, can_reset, reset_hover);
        }

        let donate_hover = hovered_action == Some(Action::Donate)
            || draft.focused == Some(Action::Donate);
        draw_support_card(batch, atlas, &layout, draft.scroll, lang, donate_hover);

        batch.clip_since(content_start, 0.0, TOP, batch.width, layout.bottom);

        ui::scrollbar(
            batch,
            atlas,
            layout.scrollbar_x(),
            TOP,
            layout.bottom,
            layout.content_height,
            draft.scroll,
        );

        let save = save_label(draft.save_failed, lang);
        for (action, label) in [(Action::Cancel, cancel_label(lang)), (Action::Save, save)] {
            let r = layout.rect(action, draft.scroll);
            let hl = !draft.confirm_donate
                && (draft.focused == Some(action) || hovered_action == Some(action));
            ui::button(batch, atlas, r.x, r.y, r.w, r.h, &Text::literal(label), true, hl);
        }

        if draft.confirm_donate {
            draw_confirm_modal(batch, atlas, game.cursor, lang, draft.copied_notice, draft.confirm_focus);
        } else {
            // Render explanation tooltip unclipped above everything else.
            let visible_focus = draft.focused.filter(|&act| {
                if !act.scrollable() {
                    return true;
                }
                let r = layout.rect(act, draft.scroll);
                r.y + r.h > TOP && r.y < layout.bottom
            });
            let tip_action = if draft.drag.is_none() {
                hovered_action.or(visible_focus)
            } else {
                None
            };
            let tip_cursor = if hovered_action.is_some() {
                game.cursor
            } else if let Some(act) = tip_action {
                let r = layout.rect(act, draft.scroll);
                (r.x + r.w * 0.5, r.y + r.h)
            } else {
                game.cursor
            };
            if let Some(act) = tip_action {
                let lines: Vec<Text> = match act {
                    Action::Value(i) => {
                        let body = field_tooltip(FIELDS[i].key, lang);
                        wrap_tooltip(body, 42)
                            .into_iter()
                            .map(|line| Text::literal(line).with_color(0xd8d2e8))
                            .collect()
                    }
                    Action::Donate => vec![
                        Text::literal(support_tooltip(lang)).with_color(0xd8c9ff),
                        Text::literal(DONATE_URL).with_color(0xf5a84b),
                    ],
                    _ => Vec::new(),
                };
                if !lines.is_empty() {
                    ui::tooltip(batch, atlas, &lines, tip_cursor);
                }
            }
        }
    });
}

struct ConfirmModal {
    box_rect: Rect,
    body_lines: Vec<String>,
    buttons: [(ConfirmAction, Rect); 3],
}

impl ConfirmModal {
    fn new((width, height): (f32, f32), lang: Lang, copied_notice: bool) -> Self {
        let box_w = (width - 24.0).clamp(210.0, 360.0);
        let max_body_chars = ((box_w - 28.0) / 5.8).floor().max(20.0) as usize;
        let body_lines = wrap_tooltip(confirm_body(lang), max_body_chars);
        let single_row = box_w >= 320.0;
        let notice_h = if copied_notice { 16.0 } else { 4.0 };
        let btn_area_h = if single_row { 28.0 } else { 52.0 };
        let box_h = 26.0 + 16.0 + (body_lines.len() as f32) * 11.0 + notice_h + btn_area_h + 10.0;
        let box_x = ((width - box_w) * 0.5).floor();
        let box_y = ((height - box_h) * 0.5).floor();
        let box_rect = Rect {
            x: box_x,
            y: box_y,
            w: box_w,
            h: box_h,
        };

        let buttons = if single_row {
            let w_open = 114.0;
            let w_copy = 94.0;
            let w_cancel = 82.0;
            let total = w_open + GAP + w_copy + GAP + w_cancel;
            let bx = box_x + ((box_w - total) * 0.5).floor();
            let by = box_y + box_h - 30.0;
            [
                (
                    ConfirmAction::Open,
                    Rect {
                        x: bx,
                        y: by,
                        w: w_open,
                        h: BUTTON,
                    },
                ),
                (
                    ConfirmAction::Copy,
                    Rect {
                        x: bx + w_open + GAP,
                        y: by,
                        w: w_copy,
                        h: BUTTON,
                    },
                ),
                (
                    ConfirmAction::Cancel,
                    Rect {
                        x: bx + w_open + GAP + w_copy + GAP,
                        y: by,
                        w: w_cancel,
                        h: BUTTON,
                    },
                ),
            ]
        } else {
            let half_w = ((box_w - 24.0 - GAP) * 0.5).floor();
            let row1_y = box_y + box_h - 54.0;
            let row2_y = box_y + box_h - 28.0;
            [
                (
                    ConfirmAction::Open,
                    Rect {
                        x: box_x + 12.0,
                        y: row1_y,
                        w: half_w,
                        h: BUTTON,
                    },
                ),
                (
                    ConfirmAction::Copy,
                    Rect {
                        x: box_x + 12.0 + half_w + GAP,
                        y: row1_y,
                        w: half_w,
                        h: BUTTON,
                    },
                ),
                (
                    ConfirmAction::Cancel,
                    Rect {
                        x: box_x + 12.0,
                        y: row2_y,
                        w: box_w - 24.0,
                        h: BUTTON,
                    },
                ),
            ]
        };

        Self {
            box_rect,
            body_lines,
            buttons,
        }
    }

    fn button_at(&self, cursor: (f32, f32)) -> Option<ConfirmAction> {
        self.buttons
            .iter()
            .find_map(|&(action, rect)| rect.contains(cursor).then_some(action))
    }
}

fn draw_confirm_modal(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    cursor: (f32, f32),
    lang: Lang,
    copied_notice: bool,
    focused: Option<ConfirmAction>,
) {
    let modal = ConfirmModal::new((batch.width, batch.height), lang, copied_notice);
    let b = modal.box_rect;

    batch.fill(atlas, 0.0, 0.0, batch.width, batch.height, rgba(8, 6, 16, 175));
    batch.fill(atlas, b.x, b.y, b.w, b.h, rgba(154, 114, 245, 240));
    batch.fill(atlas, b.x + 1.0, b.y + 1.0, b.w - 2.0, b.h - 2.0, rgba(22, 18, 34, 248));
    batch.fill(atlas, b.x + 1.0, b.y + 1.0, b.w - 2.0, 3.0, rgba(154, 114, 245, 255));

    let text_clip_start = batch.vertices.len();
    let title = confirm_title(lang);
    let tw = HudBatch::text_width(atlas, title);
    batch.text(
        atlas,
        title,
        b.x + (b.w - tw) * 0.5,
        b.y + 11.0,
        rgba(255, 255, 255, 255),
        true,
    );

    let url_w = HudBatch::text_width(atlas, DONATE_URL);
    batch.text(
        atlas,
        DONATE_URL,
        b.x + ((b.w - url_w) * 0.5).max(8.0),
        b.y + 27.0,
        rgba(245, 168, 75, 255),
        true,
    );

    let mut y = b.y + 42.0;
    for line in &modal.body_lines {
        let lw = HudBatch::text_width(atlas, line);
        batch.text(
            atlas,
            line,
            b.x + ((b.w - lw) * 0.5).max(8.0),
            y,
            rgba(216, 210, 232, 255),
            false,
        );
        y += 11.0;
    }

    if copied_notice {
        let notice = confirm_copied_notice(lang);
        let nw = HudBatch::text_width(atlas, notice);
        batch.text(
            atlas,
            notice,
            b.x + ((b.w - nw) * 0.5).max(8.0),
            y + 3.0,
            rgba(130, 232, 162, 255),
            true,
        );
    }
    batch.clip_since(text_clip_start, b.x + 4.0, b.y + 4.0, b.x + b.w - 4.0, b.y + b.h - 4.0);

    let hovered = modal.button_at(cursor);
    for (action, r) in modal.buttons {
        let hl = hovered == Some(action) || focused == Some(action);
        ui::button(
            batch,
            atlas,
            r.x,
            r.y,
            r.w,
            r.h,
            &Text::literal(action.label(lang)),
            true,
            hl,
        );
    }
}

fn close(game: &mut Game<'_>) -> Result<()> {
    reset();
    game.dragging = false;
    let events = game.ui.options.back(&mut game.settings);
    game.handle_option_events(events)
}

fn activate_confirm(game: &mut Game<'_>, action: ConfirmAction) -> Result<()> {
    game.handle_option_events(vec![Event::ButtonClick])?;
    match action {
        ConfirmAction::Open => {
            if let Err(error) = desktop::open_uri(DONATE_URL) {
                log::warn!("Smooth Scrolling: cannot open donation URL: {error}");
                game.handle_option_events(vec![Event::CopyText(DONATE_URL.into())])?;
                with_draft(|draft| {
                    draft.copied_notice = true;
                });
            } else {
                with_draft(|draft| {
                    draft.confirm_donate = false;
                    draft.copied_notice = false;
                    draft.confirm_focus = None;
                    draft.focused = None;
                });
            }
        }
        ConfirmAction::Copy => {
            game.handle_option_events(vec![Event::CopyText(DONATE_URL.into())])?;
            with_draft(|draft| {
                draft.copied_notice = true;
            });
        }
        ConfirmAction::Cancel => {
            with_draft(|draft| {
                draft.confirm_donate = false;
                draft.copied_notice = false;
                draft.confirm_focus = None;
                draft.focused = None;
            });
        }
    }
    Ok(())
}

fn activate(game: &mut Game<'_>, action: Action, from_mouse: bool) -> Result<()> {
    if action == Action::Cancel {
        return close(game);
    }
    if action == Action::Donate {
        with_draft(|draft| {
            draft.confirm_donate = true;
            draft.copied_notice = false;
            draft.confirm_focus = Some(ConfirmAction::Cancel);
            draft.focused = None;
        });
        return game.handle_option_events(vec![Event::ButtonClick]);
    }
    if action == Action::Save {
        let saved = with_draft(|draft| {
            let edits = draft
                .values
                .iter()
                .enumerate()
                .filter(|(i, value)| **value != draft.baseline[*i]);
            match smooth_settings::save_draft(game, edits) {
                Ok(()) => true,
                Err(error) => {
                    log::warn!("Smooth Scrolling: cannot save settings: {error}");
                    draft.save_failed = true;
                    false
                }
            }
        });
        game.handle_option_events(vec![Event::ButtonClick])?;
        return if saved { close(game) } else { Ok(()) };
    }

    let lang = Lang::from_code(&game.settings.language);
    let layout = Layout::new(game.gui_size(), lang);
    let mut clicked = false;
    with_draft(|draft| match action {
        Action::Value(i) => match FIELDS[i].control {
            Control::Toggle(_) => {
                draft.values[i] = (draft.values[i] != "true").to_string();
                clicked = true;
            }
            Control::Range { .. } if from_mouse => {
                let track = layout.rect(action, draft.scroll);
                draft.drag = Some(DragMode::Slider(i));
                draft.slider_at(i, game.cursor.0, track);
                game.dragging = true;
                clicked = true;
            }
            _ => {}
        },
        Action::Reset(i) if !is_field_default(i, &draft.values[i]) => {
            draft.values[i] = FIELDS[i].raw(Settings::default());
            clicked = true;
        }
        _ => {}
    });
    if clicked {
        game.handle_option_events(vec![Event::ButtonClick])?;
    }
    Ok(())
}

pub fn mouse(game: &mut Game<'_>, pressed: bool, right: bool) -> Result<()> {
    if right {
        return Ok(());
    }
    if !pressed {
        game.dragging = false;
        with_draft(|draft| draft.drag = None);
        return Ok(());
    }
    let lang = Lang::from_code(&game.settings.language);
    let (confirm_open, copied_notice) = with_draft(|draft| (draft.confirm_donate, draft.copied_notice));
    if confirm_open {
        let modal = ConfirmModal::new(game.gui_size(), lang, copied_notice);
        if let Some(action) = modal.button_at(game.cursor) {
            return activate_confirm(game, action);
        }
        if !modal.box_rect.contains(game.cursor) {
            with_draft(|draft| {
                draft.confirm_donate = false;
                draft.copied_notice = false;
                draft.confirm_focus = None;
                draft.focused = None;
            });
        }
        return Ok(());
    }
    let layout = Layout::new(game.gui_size(), lang);
    let sb_x = layout.scrollbar_x();
    if layout.max_scroll() > 0.0
        && game.cursor.0 >= sb_x - 2.0
        && game.cursor.0 <= sb_x + 8.0
        && game.cursor.1 >= TOP
        && game.cursor.1 < layout.bottom
    {
        with_draft(|draft| {
            draft.focused = None;
            draft.drag = Some(DragMode::Scrollbar {
                last_y: game.cursor.1,
            });
        });
        game.dragging = true;
        return Ok(());
    }
    let action = with_draft(|draft| {
        draft.focused = None;
        layout.at(game.cursor, draft.scroll)
    });
    action.map_or(Ok(()), |action| activate(game, action, true))
}

pub fn drag(game: &Game<'_>) {
    let lang = Lang::from_code(&game.settings.language);
    let layout = Layout::new(game.gui_size(), lang);
    with_draft(|draft| {
        if draft.confirm_donate {
            return;
        }
        match draft.drag {
            Some(DragMode::Slider(i)) => {
                draft.slider_at(i, game.cursor.0, layout.rect(Action::Value(i), draft.scroll));
            }
            Some(DragMode::Scrollbar { last_y }) => {
                let max = layout.max_scroll();
                if max <= 0.0 {
                    return;
                }
                if game.cursor.1 < TOP {
                    draft.sync_scroll(0.0);
                } else if game.cursor.1 > layout.bottom {
                    draft.sync_scroll(max);
                } else {
                    let h = layout.bottom - TOP;
                    let bar = (h * h / layout.content_height).trunc().clamp(32.0, (h - 8.0).max(1.0));
                    let span = (h - bar).max(1.0);
                    let next = (draft.scroll + (game.cursor.1 - last_y) * (max / span)).clamp(0.0, max);
                    draft.sync_scroll(next);
                }
                draft.drag = Some(DragMode::Scrollbar {
                    last_y: game.cursor.1,
                });
            }
            None => {}
        }
    });
}

pub fn scroll(game: &Game<'_>, amount: f32) {
    if amount.is_finite() {
        let lang = Lang::from_code(&game.settings.language);
        let layout = Layout::new(game.gui_size(), lang);
        let is_controller = game.pad_stick_scroll();
        let is_touchpad = !is_controller && touchpad::event_is_touchpad();
        with_draft(|draft| {
            if draft.confirm_donate || matches!(draft.drag, Some(DragMode::Scrollbar { .. })) {
                return;
            }
            let max = layout.max_scroll();
            if max <= 0.0 {
                return;
            }
            let config = settings::current();
            let allows = config.universal.allows(ScrollDomain::Mods, is_controller);
            let smoothness = if allows {
                config.universal.effective_smoothness(config.entry_list.smoothness_percent)
            } else {
                0.0
            };
            let speed_mult = if is_controller || is_touchpad {
                1.0
            } else {
                config.universal.speed_multiplier()
            };
            let previous = f64::from(draft.scroll.clamp(0.0, max));
            let working = if smoothness > 0.0 {
                draft.motion.working_offset(previous, 0.0, f64::from(max), true)
            } else {
                previous
            };
            let accepted = (working - f64::from(amount * ROW)).clamp(0.0, f64::from(max));
            let (next, scrolled) = draft.motion.accept_target(
                previous,
                working,
                accepted,
                0.0,
                f64::from(max),
                true,
                is_touchpad,
                smoothness,
                speed_mult,
            );
            draft.scroll = (next as f32).clamp(0.0, max);
            if scrolled && !is_controller {
                touchpad::set_wheel_accepted(true);
            }
        });
    }
}

pub fn key(game: &mut Game<'_>, key: KeyCode) -> Result<()> {
    let confirm_state = with_draft(|draft| (draft.confirm_donate, draft.confirm_focus));
    if confirm_state.0 {
        if key == KeyCode::Escape {
            return activate_confirm(game, ConfirmAction::Cancel);
        }
        if matches!(key, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) {
            let act = confirm_state.1.unwrap_or(ConfirmAction::Cancel);
            return activate_confirm(game, act);
        }
        if matches!(
            key,
            KeyCode::Tab
                | KeyCode::ArrowLeft
                | KeyCode::ArrowRight
                | KeyCode::ArrowUp
                | KeyCode::ArrowDown
        ) {
            let backward = matches!(key, KeyCode::ArrowLeft | KeyCode::ArrowUp)
                || (key == KeyCode::Tab && game.has_shift_down());
            with_draft(|draft| {
                let count = ConfirmAction::ALL.len();
                let next = match draft.confirm_focus {
                    Some(act) if backward => (act.index() + count - 1) % count,
                    Some(act) => (act.index() + 1) % count,
                    None if backward => count - 1,
                    None => 0,
                };
                draft.confirm_focus = Some(ConfirmAction::ALL[next]);
            });
        }
        return Ok(());
    }
    if key == KeyCode::Escape {
        return close(game);
    }
    if matches!(key, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) {
        let action = with_draft(|draft| draft.focused);
        return action.map_or(Ok(()), |action| activate(game, action, false));
    }
    let lang = Lang::from_code(&game.settings.language);
    let layout = Layout::new(game.gui_size(), lang);
    with_draft(|draft| match key {
        KeyCode::Tab | KeyCode::ArrowDown | KeyCode::ArrowUp => {
            let backward = key == KeyCode::ArrowUp || key == KeyCode::Tab && game.has_shift_down();
            let count = Action::count();
            let next = match draft.focused {
                Some(action) if backward => (action.index() + count - 1) % count,
                Some(action) => (action.index() + 1) % count,
                None if backward => count - 1,
                None => 0,
            };
            draft.focused = Some(Action::at(next));
            layout.show_focus(draft);
        }
        KeyCode::ArrowLeft | KeyCode::ArrowRight => {
            if let Some(Action::Value(i)) = draft.focused
                && let Control::Range { step, .. } = FIELDS[i].control
            {
                let value = draft.values[i].parse::<f64>().unwrap_or_default();
                draft.set_range(i, value + if key == KeyCode::ArrowRight { step } else { -step });
            }
        }
        KeyCode::PageUp => {
            let max = layout.max_scroll();
            let target = ((draft.motion.target() as f32) - layout.bottom + TOP).clamp(0.0, max);
            draft.jump_scroll(target, max);
        }
        KeyCode::PageDown => {
            let max = layout.max_scroll();
            let target = ((draft.motion.target() as f32) + layout.bottom - TOP).clamp(0.0, max);
            draft.jump_scroll(target, max);
        }
        _ => {}
    });
    Ok(())
}
