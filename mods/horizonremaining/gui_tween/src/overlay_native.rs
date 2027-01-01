// SPDX-License-Identifier: MIT
//! Chat and boss bar effects driven by the client HUD.

use super::{Game, Screen, gui_tween_host};
use crate::game::chat::ChatExit;
use gui_tween_core::{
    ease::{shake, tween_timed},
    settings::{self, OverlaySettings},
};
use horizon_client::{
    hud::{Blend, HudBatch, HudVertex},
    hud_layout::{self, GuiDraw},
    hud_overlays::{self, BossBar, BossBarPlace},
};
use std::{cell::RefCell, ops::Range};

fn fade(v: &mut HudVertex, factor: f32) {
    let a = (((v.color >> 24) & 0xff) as f32 * factor.clamp(0.0, 1.0)) as u32;
    v.color = (v.color & 0x00ff_ffff) | (a << 24);
}

#[derive(Default)]
struct Chat {
    panel: Option<usize>,
    snapshot: Vec<HudVertex>,
    blends: Vec<(Range<u32>, Blend)>,
    size: [f32; 2],
    close: Option<(f32, f32)>,
    received: u64,
    arrival: f32,
    message: Option<String>,
    render: Option<MessageFrame>,
    /// Original `game.ui.chat.smooth` value saved before GUI Tween overrides it.
    saved_chat_smooth: Option<bool>,
}

struct MessageFrame {
    start: usize,
    bounds: [f32; 4],
    dx: f32,
    alpha: f32,
}

thread_local! { static CHAT: RefCell<Chat> = RefCell::new(Chat::default()); }

fn panel_ticks(game: &Game<'_>) -> f32 {
    game.ui
        .chat_opened
        .map_or(0.0, |time| time.elapsed().as_secs_f32() * 20.0)
}

fn panel_pose(tick: f32, s: OverlaySettings) -> (f32, f32) {
    (
        tween_timed(12.0, 0.0, tick, s.chat_move, s.chat_move_ease),
        tween_timed(0.01, 1.0, tick, s.chat_fade, s.chat_fade_ease),
    )
}

fn move_panel(vertices: &mut [HudVertex], (dy, alpha): (f32, f32)) {
    if dy == 0.0 && alpha == 1.0 {
        return;
    }
    for v in vertices {
        v.pos[1] += dy;
        fade(v, alpha);
    }
}

pub fn panel_begin(game: &Game<'_>, batch: &HudBatch) {
    let s = settings::current();
    CHAT.with_borrow_mut(|chat| {
        chat.close = None;
        chat.panel =
            (s.enable && (s.overlay.chat_open || s.overlay.chat_close) && !game.ui.in_bed_chat)
                .then_some(batch.vertices.len());
    });
}

pub fn panel_end(game: &Game<'_>, batch: &mut HudBatch) {
    let s = settings::current().overlay;
    CHAT.with_borrow_mut(|chat| {
        let Some(start) = chat.panel.take() else {
            return;
        };
        let end = batch.vertices.len();
        if s.chat_close {
            chat.snapshot.clear();
            chat.snapshot.extend_from_slice(&batch.vertices[start..end]);
            chat.blends.clear();
            chat.blends
                .extend(batch.blends.iter().filter_map(|(range, blend)| {
                    let left = range.start.max(start as u32);
                    let right = range.end.min(end as u32);
                    (left < right).then(|| (left - start as u32..right - start as u32, *blend))
                }));
            chat.size = [batch.width, batch.height];
        }
        if s.chat_open {
            move_panel(
                &mut batch.vertices[start..end],
                panel_pose(panel_ticks(game), s),
            );
        }
    });
}

pub fn close_chat(game: &Game<'_>, reason: ChatExit) {
    let s = settings::current();
    if game.screen != Screen::Chat || game.ui.in_bed_chat || reason == ChatExit::Interrupted {
        return;
    }
    CHAT.with_borrow_mut(|chat| {
        chat.close = None;
        if s.enable
            && s.overlay.chat_close
            && s.overlay.chat_close_speed > 0.0
            && !chat.snapshot.is_empty()
        {
            let duration = s.overlay.chat_move.max(s.overlay.chat_fade);
            let age = if s.overlay.chat_open {
                panel_ticks(game).min(duration)
            } else {
                duration
            };
            chat.close = Some((gui_tween_host::hud_ticks(), age));
        }
    });
}

pub fn message_begin(game: &mut Game<'_>, batch: &HudBatch, offset: [f32; 2]) {
    let s = settings::current();
    let active = s.enable && s.overlay.chat_message && !gui_tween_host::smooth_scrolling_chat_arrival();
    if !active {
        CHAT.with_borrow_mut(|state| {
            if let Some(orig) = state.saved_chat_smooth.take() {
                game.ui.chat.smooth = orig;
            }
        });
        return;
    }
    let now = gui_tween_host::hud_ticks();
    let chat = &mut game.ui.chat;
    // The latest row uses GUI Tween's motion even when Horizon's chat extra is enabled;
    // remember the original value so turning `chat_message` off restores it.
    CHAT.with_borrow_mut(|state| {
        state.saved_chat_smooth.get_or_insert(chat.smooth);
        chat.smooth = false;
        if state.received != chat.received {
            state.received = chat.received;
            state.arrival = now;
            state.message = chat.recent_lines(1).into_iter().next();
        }
        let elapsed = now - state.arrival;
        if elapsed >= s.overlay.message_move.max(s.overlay.message_fade) {
            return;
        }
        let scale = chat.options.scale as f32;
        let bottom = ((batch.height as i32 - 40) as f32 / scale).floor() * scale;
        if state.message.as_deref().is_none_or(|message| {
            chat.message_at(
                batch.height as i32,
                f64::from(5.0 * scale),
                f64::from(bottom - 1.0),
            ) != Some(message)
        }) {
            return;
        }
        let width = chat.options.width_px() as f32;
        state.render = Some(MessageFrame {
            start: batch.vertices.len(),
            bounds: [
                offset[0] - 1.0,
                bottom + offset[1] - chat.options.line_height() as f32 * scale,
                offset[0] + width + 10.0 * scale,
                bottom + offset[1],
            ],
            dx: tween_timed(
                -width,
                0.0,
                elapsed,
                s.overlay.message_move,
                s.overlay.message_move_ease,
            ),
            alpha: tween_timed(
                0.0,
                1.0,
                elapsed,
                s.overlay.message_fade,
                s.overlay.message_fade_ease,
            ),
        });
    });
}

pub fn message_end(game: &Game<'_>, batch: &mut HudBatch) {
    let s = settings::current();
    CHAT.with_borrow_mut(|chat| {
        if let Some(frame) = chat.render.take() {
            let [left, top, right, bottom] = frame.bounds;
            for quad in batch.vertices[frame.start..].chunks_mut(6) {
                let centre =
                    |axis: usize| quad.iter().map(|v| v.pos[axis]).sum::<f32>() / quad.len() as f32;
                let (x, y) = (centre(0), centre(1));
                if x >= left && x <= right && y >= top && y < bottom {
                    for v in quad {
                        v.pos[0] += frame.dx;
                        fade(v, frame.alpha);
                    }
                }
            }
        }
        let Some((started, age)) = chat.close else {
            return;
        };
        let tick = age - (gui_tween_host::hud_ticks() - started) * s.overlay.chat_close_speed;
        if tick <= 0.0
            || !s.enable
            || !s.overlay.chat_close
            || game.screen != Screen::Playing
            || chat.size != [batch.width, batch.height]
        {
            chat.close = None;
            return;
        }
        let start = batch.vertices.len();
        batch.vertices.extend_from_slice(&chat.snapshot);
        move_panel(&mut batch.vertices[start..], panel_pose(tick, s.overlay));
        batch.blends.extend(
            chat.blends
                .iter()
                .map(|(r, blend)| (r.start + start as u32..r.end + start as u32, *blend)),
        );
    });
}

struct TrackedBar {
    id: u128,
    live: Option<usize>,
    bar: BossBar,
    appeared: f32,
    removed: Option<f32>,
    hurt: Option<f32>,
}
thread_local! { static BARS: RefCell<Vec<TrackedBar>> = const { RefCell::new(Vec::new()) }; }

pub fn clear_world() {
    BARS.with_borrow_mut(Vec::clear);
    CHAT.with_borrow_mut(|chat| {
        chat.close = None;
        chat.render = None;
        chat.snapshot.clear();
        chat.blends.clear();
    });
}

fn boss_pose(entry: &TrackedBar, now: f32, s: OverlaySettings) -> (f32, f32, [f32; 2]) {
    let (scale, alpha) = if let Some(removed) = entry.removed {
        (
            tween_timed(1.0, 0.0, now - removed, s.boss_hide_move, s.boss_hide_ease),
            tween_timed(
                1.0,
                0.0,
                now - removed,
                s.boss_hide_fade,
                s.boss_hide_fade_ease,
            ),
        )
    } else if s.boss_show {
        (
            tween_timed(
                0.0,
                1.0,
                now - entry.appeared,
                s.boss_show_move,
                s.boss_show_ease,
            ),
            tween_timed(
                0.0,
                1.0,
                now - entry.appeared,
                s.boss_show_fade,
                s.boss_show_fade_ease,
            ),
        )
    } else {
        (1.0, 1.0)
    };
    let offset = entry
        .hurt
        .filter(|_| s.boss_shake && s.boss_shake_duration > 0.0)
        .map_or([0.0; 2], |hurt| {
            let age = now - hurt;
            if age >= s.boss_shake_duration {
                return [0.0; 2];
            }
            [
                shake(0, age, s.boss_shake_duration, s.boss_shake_strength),
                shake(1, age, s.boss_shake_duration, s.boss_shake_strength),
            ]
        });
    (scale, alpha, offset)
}

pub fn draw_boss_bars(game: &Game<'_>, batch: &mut HudBatch) -> bool {
    use crate::game::api_values::TryIntoApi;
    let s = settings::current();
    if game.player.is_none()
        || !s.enable
        || !(s.overlay.boss_show || s.overlay.boss_hide || s.overlay.boss_shake)
    {
        BARS.with_borrow_mut(Vec::clear);
        return false;
    }
    let now = gui_tween_host::hud_ticks();
    let millis = horizon_client::boss_overlay::now_millis();
    let live_bars = game.boss_overlay.bars(millis);
    BARS.with_borrow_mut(|tracked| {
        for entry in &mut *tracked {
            entry.live = None;
        }
        for (index, bar) in live_bars.into_iter().enumerate() {
            let Some(info) = game.boss_overlay.mod_bar(index, millis) else {
                continue;
            };
            if let Some(entry) = tracked.iter_mut().find(|entry| entry.id == info.uuid) {
                if entry.removed.take().is_some() {
                    entry.appeared = now;
                }
                if bar.progress < entry.bar.progress {
                    entry.hurt = Some(now);
                }
                entry.bar = bar;
                entry.live = Some(index);
            } else {
                tracked.push(TrackedBar {
                    id: info.uuid,
                    live: Some(index),
                    bar,
                    appeared: now,
                    removed: None,
                    hurt: None,
                });
            }
        }
        tracked.retain_mut(|entry| {
            if entry.live.is_some() {
                return true;
            }
            let started = *entry.removed.get_or_insert(now);
            entry.hurt = None;
            s.overlay.boss_hide
                && now - started < s.overlay.boss_hide_move.max(s.overlay.boss_hide_fade)
        });
        if tracked.is_empty() {
            return false;
        }
        let bars: Vec<_> = tracked.iter().map(|entry| entry.bar.clone()).collect();
        let customized = mod_api::__private::listened(mod_api::HookId::CustomizeBossEventProgress);
        let mut placements: Vec<(usize, BossBarPlace)> = Vec::new();
        let draws = hud_overlays::boss_overlay(
            batch.width as i32,
            batch.height as i32,
            &bars,
            &game.gui.atlas.font,
            |index, at| {
                if let Some(live) = tracked[index].live.filter(|_| customized)
                    && let Some(info) = game.boss_overlay.mod_bar(live, millis)
                    && let Ok(bar) = info.try_into_api()
                {
                    let mut cancel = false;
                    game.native_customize_boss_event_progress(
                        &bar,
                        &mut at.x,
                        &mut at.y,
                        &mut at.increment,
                        &mut cancel,
                    );
                    if cancel {
                        return false;
                    }
                }
                placements.push((index, *at));
                true
            },
        );
        let mut draws = draws.as_slice();
        for (index, at) in placements {
            let Some(title) = draws
                .iter()
                .position(|draw| matches!(draw, GuiDraw::Text { .. }))
            else {
                break;
            };
            let (scale, alpha, [dx, dy]) = boss_pose(&tracked[index], now, s.overlay);
            let sprite_start = batch.vertices.len();
            hud_layout::paint(batch, &game.gui.atlas, &draws[..title]);
            let title_start = batch.vertices.len();
            let centre = at.x as f32 + 91.0;
            for v in &mut batch.vertices[sprite_start..title_start] {
                v.pos[0] = centre + (v.pos[0] - centre) * scale + dx;
                v.pos[1] += dy;
            }
            hud_layout::paint(batch, &game.gui.atlas, &draws[title..=title]);
            for v in &mut batch.vertices[title_start..] {
                fade(v, alpha);
            }
            draws = &draws[title + 1..];
        }
        true
    })
}
