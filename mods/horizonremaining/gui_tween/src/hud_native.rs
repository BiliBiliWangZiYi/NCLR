// SPDX-License-Identifier: MIT
//! Horizon HUD layer integration. Item transforms are scoped to hotbar model draws.

use super::{Game, gui_tween_host};
use gui_tween_core::{
    ease::{shake, tween_timed},
    hotbar::{Hotbar, ValueChange},
    settings,
};
use horizon_client::{
    hud::{HudBatch, HudVertex, Rect},
    items::ItemStack,
};
use std::cell::RefCell;

const HOTBAR: &str = "minecraft:hotbar";
const ITEM_NAME: &str = "minecraft:selected_item_name";
const EXPERIENCE: &str = "minecraft:contextual_info_bar";
const HEALTH: &str = "minecraft:player_health";
const ARMOR_SPRITES: [&str; 3] = ["hud/armor_empty", "hud/armor_half", "hud/armor_full"];

#[derive(Default)]
struct Hud {
    hotbar: Hotbar,
    experience: ValueChange,
    armor: ValueChange,
    max_health: f32,
    absorption: f32,
    selected: Option<usize>,
    selection_x: f32,
    wheel: Option<(usize, i32)>,
    scroll_dir: i32,
    last_tick: Option<f32>,
    layer_start: Option<usize>,
    drawing_hotbar: bool,
}

thread_local! { static HUD: RefCell<Hud> = RefCell::new(Hud::default()); }

pub fn clear_world() {
    HUD.with_borrow_mut(|hud| *hud = Hud::default());
}

pub fn trigger_lack() {
    let s = settings::current();
    if !s.enable || !s.hud_lack {
        return;
    }
    let now = gui_tween_host::hud_ticks();
    HUD.with_borrow_mut(|hud| hud.hotbar.trigger_lack(now));
}

fn stack_at<'a>(game: &'a Game<'_>, slot: usize) -> Option<&'a ItemStack> {
    if slot == 9 {
        game.offhand.as_ref()
    } else {
        game.inventory.get(slot)?.as_ref()
    }
}

fn pulse_item(game: &Game<'_>, stack: &ItemStack) -> bool {
    game.items().get(&stack.item).is_some_and(|info| {
        info.block.is_some() || horizon_client::item_sync::food(stack, info.food).is_some()
    })
}

pub fn interaction(game: &Game<'_>, key: mod_api::InteractionKey, off_hand: bool, canceled: bool) {
    if canceled || !settings::current().enable || game.player.is_none() || game.spectator() {
        return;
    }
    let slot = if off_hand { 9 } else { game.selected };
    let Some(stack) = stack_at(game, slot) else {
        return;
    };
    HUD.with_borrow_mut(|hud| match key {
        mod_api::InteractionKey::Attack => hud.hotbar.attack(slot),
        mod_api::InteractionKey::Use => hud.hotbar.use_item(slot, pulse_item(game, stack)),
        _ => {}
    });
}

pub fn wheel(game: &Game<'_>, wheel: i32) {
    if !game.spectator() && wheel != 0 {
        HUD.with_borrow_mut(|hud| {
            hud.wheel = Some((
                horizon_client::mouse::ScrollWheelHandler::next_selection(
                    f64::from(wheel),
                    game.selected as i32,
                    9,
                ) as usize,
                -wheel.signum(),
            ))
        });
    }
}

pub fn health(inputs: &mod_api::client::hud_layout::HealthInputs) {
    let now = gui_tween_host::hud_ticks();
    HUD.with_borrow_mut(|hud| {
        hud.armor.observe(inputs.armor, now);
        hud.max_health = inputs.max_health;
        hud.absorption = inputs.absorption;
    });
}

pub fn begin(game: &Game<'_>, layer: &str, batch: &HudBatch, canceled: bool) {
    if !matches!(layer, HOTBAR | ITEM_NAME | EXPERIENCE | HEALTH) {
        return;
    }
    let s = settings::current();
    let now = gui_tween_host::hud_ticks();
    HUD.with_borrow_mut(|hud| {
        let active = s.enable && !canceled && game.player.is_some() && !game.spectator();
        hud.layer_start = active.then_some(batch.vertices.len());
        hud.drawing_hotbar = active && layer == HOTBAR;
        if !active {
            return;
        }
        match layer {
            HOTBAR => {
                let elapsed = hud.last_tick.replace(now).map_or(0.0, |then| now - then);
                let selected = game.selected;
                let target = selected as f32 * 20.0;
                let has_item = stack_at(game, selected).is_some();
                if elapsed > 10.0 {
                    hud.hotbar.reset_transient(selected, has_item);
                    hud.selected = Some(selected);
                    hud.selection_x = target;
                    hud.scroll_dir = 0;
                    hud.wheel = None;
                }
                match hud.selected.replace(selected) {
                    None => hud.selection_x = target,
                    Some(old) if old != selected => {
                        hud.scroll_dir = hud
                            .wheel
                            .take()
                            .filter(|&(slot, _)| slot == selected)
                            .map_or(0, |(_, dir)| dir);
                    }
                    _ => {}
                }
                let smooth = gui_tween_host::smooth_scrolling_hotbar();
                let zoom_paused = !smooth && s.hud_selector && hud.scroll_dir != 0;
                if !zoom_paused {
                    hud.hotbar.advance_zoom(elapsed, &s.hud);
                }
                hud.hotbar.select(selected, has_item, now, s.hud_zoom_rewind);
                let using_slot = game.using.and_then(|(slot, _)| {
                    let slot = if slot == usize::MAX || slot == 40 {
                        9
                    } else {
                        slot
                    };
                    stack_at(game, slot).map(|stack| (slot, pulse_item(game, stack)))
                });
                hud.hotbar.advance(elapsed.clamp(0.0, 2.0), using_slot);
                if smooth || !s.hud_selector {
                    hud.selection_x = target;
                    hud.scroll_dir = 0;
                } else {
                    let distance = target - hud.selection_x;
                    let turn = match hud.scroll_dir {
                        -1 if distance > 0.0 => -180.5,
                        1 if distance < 0.0 => 180.5,
                        _ => 0.0,
                    };
                    let speed = s.hud.selector_speed.max(0.0);
                    let next = hud.selection_x + (distance + turn) * (1.0 - (-speed * elapsed).exp());
                    hud.selection_x = if next <= -20.0 {
                        next + 182.0
                    } else if next >= 182.0 {
                        next - 182.0
                    } else {
                        next
                    };
                    if (hud.selection_x - target).abs() < 0.05 {
                        hud.selection_x = target;
                        hud.scroll_dir = 0;
                    }
                }
            }
            EXPERIENCE => hud.experience.observe(game.experience.level, now),
            _ => {}
        }
    });
}

pub fn item(game: &Game<'_>, stack: &ItemStack) -> Option<(f32, f32, f32)> {
    let s = settings::current();
    HUD.with_borrow(|hud| {
        if !hud.drawing_hotbar {
            return None;
        }
        // The HUD and Smooth Scrolling's static-selector path both borrow the original stack.
        let slot =
            (0..10).find(|&slot| stack_at(game, slot).is_some_and(|s| std::ptr::eq(stack, s)))?;
        let zoom = if s.hud_zoom {
            hud.hotbar.zoom(slot, &s.hud)
        } else {
            1.0
        };
        let (use_scale, angle) = hud.hotbar.item_motion(slot, &s.hud);
        Some((
            zoom,
            if s.hud_use { use_scale } else { 1.0 },
            if s.hud_attack { angle } else { 0.0 },
        ))
    })
}

pub fn end(game: &Game<'_>, layer: &str, batch: &mut HudBatch) {
    if !matches!(layer, HOTBAR | ITEM_NAME | EXPERIENCE | HEALTH) {
        return;
    }
    let s = settings::current();
    let now = gui_tween_host::hud_ticks();
    HUD.with_borrow_mut(|hud| {
        let Some(start) = hud.layer_start.take() else {
            return;
        };
        hud.drawing_hotbar = false;
        match layer {
            HOTBAR => {
                gui_tween_host::flush_pending(batch);
                let shake = if s.hud_lack {
                    hud.hotbar.lack(now, &s.hud)
                } else {
                    [0.0; 2]
                };
                let smooth = gui_tween_host::smooth_scrolling_hotbar();
                if smooth && shake != [0.0; 2] {
                    shake_smooth_selector(game, batch, start, shake);
                } else if !smooth && (s.hud_selector || shake != [0.0; 2]) {
                    selector(
                        game,
                        batch,
                        start,
                        hud.selection_x.floor(),
                        hud.scroll_dir,
                        shake,
                    );
                }
            }
            ITEM_NAME if s.hud_name => {
                let (dy, alpha) = hud.hotbar.name(now, &s.hud);
                let factor = alpha.clamp(0.0, 1.0);
                for v in &mut batch.vertices[start..] {
                    v.pos[1] += dy;
                    let opacity = (((v.color >> 24) & 0xff) as f32 * factor) as u32;
                    v.color = (v.color & 0x00ff_ffff) | (opacity << 24);
                }
            }
            EXPERIENCE if s.hud_experience => {
                if let Some((_, level, elapsed)) = hud.experience.active(now, s.hud.exp_duration) {
                    if level > 0 {
                        let scale = tween_timed(
                            s.hud.exp_scale,
                            1.0,
                            elapsed,
                            s.hud.exp_duration,
                            s.hud.exp_ease,
                        );
                        let width =
                            HudBatch::text_width(&game.gui.atlas, &level.to_string()) as i32;
                        let pivot_x = (batch.width as i32 - width) / 2;
                        let centre = [
                            pivot_x as f32 + width as f32 / 2.0,
                            batch.height.floor() - 30.5,
                        ];
                        for v in batch.vertices[start..].iter_mut().filter(|v| v.text == 1) {
                            scale_vertex(v, centre, scale);
                        }
                    }
                }
            }
            HEALTH if s.hud_armor => {
                if let Some((old, new, elapsed)) = hud.armor.active(now, s.hud.armor_duration) {
                    armor(
                        game,
                        batch,
                        start,
                        old,
                        new,
                        elapsed,
                        hud.max_health,
                        hud.absorption,
                        &s.hud,
                    );
                }
            }
            _ => {}
        }
    });
}

fn scale_vertex(v: &mut HudVertex, [x, y]: [f32; 2], scale: f32) {
    v.pos[0] = x + (v.pos[0] - x) * scale;
    v.pos[1] = y + (v.pos[1] - y) * scale;
}

fn sprite_matches(quad: &[HudVertex], sprite: &Rect) -> bool {
    quad[0].uv == [sprite.u0, sprite.v0] && quad[2].uv == [sprite.u1, sprite.v1]
}

fn shake_smooth_selector(game: &Game<'_>, batch: &mut HudBatch, start: usize, offset: [f32; 2]) {
    let Some(sprite) = game
        .gui
        .atlas
        .sprites
        .get("gui/sprites/hud/hotbar_selection")
    else {
        return;
    };
    let top = batch.height.floor() - 23.0;
    for quad in batch.vertices[start..].chunks_exact_mut(6) {
        // Smooth Scrolling can split the selector and crop each half horizontally.
        if quad[0].pos[1] == top
            && quad[2].pos[1] == top + 23.0
            && quad[0].uv[1] == sprite.v0
            && quad[2].uv[1] == sprite.v1
            && quad[0].uv[0] >= sprite.u0
            && quad[2].uv[0] <= sprite.u1
        {
            for v in quad {
                v.pos[0] += offset[0];
                v.pos[1] += offset[1];
            }
        }
    }
}

fn selector(
    game: &Game<'_>,
    batch: &mut HudBatch,
    start: usize,
    x: f32,
    scroll: i32,
    shake: [f32; 2],
) {
    let Some(sprite) = game
        .gui
        .atlas
        .sprites
        .get("gui/sprites/hud/hotbar_selection")
    else {
        return;
    };
    let left = (batch.width as i32 / 2 - 92) as f32;
    let top = batch.height.floor() - 23.0;
    let vanilla_x = left + game.selected as f32 * 20.0;
    let Some(index) = batch.vertices[start..]
        .chunks_exact(6)
        .position(|q| q[0].pos == [vanilla_x, top] && sprite_matches(q, sprite))
    else {
        return;
    };
    let at = start + index * 6;
    let end = at + 6;
    let original: [HudVertex; 6] = batch.vertices[at..end].try_into().expect("six vertices");
    let draw = |x: f32, clip: bool| {
        let (lo, hi) = if clip {
            ((2.0 - x).max(0.0), (182.0 - x).min(24.0))
        } else {
            (0.0, 24.0)
        };
        (lo < hi).then(|| {
            original.map(|mut v| {
                let edge = if v.pos[0] == vanilla_x { lo } else { hi };
                v.pos[0] = left + x + edge + shake[0];
                v.pos[1] += shake[1];
                v.uv[0] = sprite.u0 + (sprite.u1 - sprite.u0) * (edge / 24.0);
                v
            })
        })
    };
    let mirror = (scroll != 0)
        .then(|| {
            if x < 0.0 {
                Some(x + 182.0)
            } else if x > 158.0 && x != 160.0 {
                Some(x - 182.0)
            } else {
                None
            }
        })
        .flatten();
    let primary = draw(x, mirror.is_some());
    let ghost = mirror.and_then(|x| draw(x, true));
    if let Some(first) = primary.or(ghost) {
        batch.vertices[at..end].copy_from_slice(&first);
    }
    if let Some(second) = primary.and(ghost) {
        batch.vertices.splice(end..end, second);
        for (range, _) in &mut batch.blends {
            if range.start >= end as u32 {
                range.start += 6;
                range.end += 6;
            } else if range.end > end as u32 {
                range.end += 6;
            }
        }
        if batch.blur_at >= end as u32 {
            batch.blur_at += 6;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn armor(
    game: &Game<'_>,
    batch: &mut HudBatch,
    start: usize,
    old: i32,
    new: i32,
    elapsed: f32,
    max_health: f32,
    absorption: f32,
    cfg: &settings::HudParams,
) {
    let atlas = &game.gui.atlas;
    let sprites = ARMOR_SPRITES.map(|name| atlas.sprites.get(&format!("gui/sprites/{name}")));
    let left = (batch.width as i32 / 2 - 91) as f32;
    let scale = tween_timed(
        cfg.armor_up_scale,
        1.0,
        elapsed,
        cfg.armor_duration,
        cfg.armor_up_ease,
    );
    let offset = [
        shake(0, elapsed, cfg.armor_duration, cfg.armor_down_strength),
        shake(1, elapsed, cfg.armor_duration, cfg.armor_down_strength),
    ];
    if new == 0 && old > 0 {
        let health = max_health.max(
            game.health_hud
                .display_health
                .max(game.health_hud.last_health) as f32,
        );
        let rows = ((health + absorption.ceil()) / 20.0).ceil();
        let top = batch.height.floor() - 49.0 - (rows - 1.0) * (12.0 - rows).max(3.0);
        for slot in 0..10 {
            let fill = (old - slot * 2).clamp(0, 2) as usize;
            let [dx, dy] = if fill == 0 { [0.0; 2] } else { offset };
            batch.sprite_scaled(
                atlas,
                &format!("gui/sprites/{}", ARMOR_SPRITES[fill]),
                left + (slot * 8) as f32 + dx,
                top + dy,
                9.0,
                9.0,
                u32::MAX,
            );
        }
        return;
    }
    for quad in batch.vertices[start..].chunks_exact_mut(6) {
        let Some(fill) = sprites
            .iter()
            .position(|rect| rect.is_some_and(|r| sprite_matches(quad, r)))
        else {
            continue;
        };
        let [x, y] = quad[0].pos;
        if new > old && fill != 0 {
            for v in quad {
                scale_vertex(v, [x + 4.5, y + 4.5], scale);
            }
        } else if new < old {
            let previous = (old - ((x - left) / 8.0).round() as i32 * 2).clamp(0, 2) as usize;
            let (Some(source), Some(target)) = (sprites[fill], sprites[previous]) else {
                continue;
            };
            for v in quad {
                v.uv[0] = if v.uv[0] == source.u0 {
                    target.u0
                } else {
                    target.u1
                };
                v.uv[1] = if v.uv[1] == source.v0 {
                    target.v0
                } else {
                    target.v1
                };
                if previous != 0 {
                    v.pos[0] += offset[0];
                    v.pos[1] += offset[1];
                }
            }
        }
    }
}
