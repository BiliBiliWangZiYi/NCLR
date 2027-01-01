// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of
// the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// PaperDollHandler.java

use std::sync::Mutex;

use mod_api::{CameraType, ClientHost, DrawContext, HudMode};

use crate::client::util::paper_doll_renderer::{self, LivingEntityRenderState};
use crate::config::client_config::ClientConfig;
use crate::config::display_action::DisplayAction;
use crate::horizon::local_player::Player;

const SPIN_BACK_SPEED: f32 = 10.0;

struct State {
    remaining_display_ticks: i32,
    ticks_since_last_ridden: i32,
    y_rot_offset: f32,
    y_rot_offset_o: f32,
}

static STATE: Mutex<State> =
    Mutex::new(State { remaining_display_ticks: 0, ticks_since_last_ridden: 0, y_rot_offset: 0.0, y_rot_offset_o: 0.0 });

/// `Mth.clamp(float, float, float)`.
fn clamp(value: f32, min: f32, max: f32) -> f32 {
    if value < min { min } else { value.min(max) }
}

/// `Mth.wrapDegrees(float)`.
fn wrap_degrees(degrees: f32) -> f32 {
    let mut wrapped = degrees % 360.0;
    if wrapped >= 180.0 {
        wrapped -= 360.0;
    }
    if wrapped < -180.0 {
        wrapped += 360.0;
    }
    wrapped
}

/// `Mth.rotLerp(float, float, float)`.
fn rot_lerp(alpha: f32, from: f32, to: f32) -> f32 {
    from + alpha * wrap_degrees(to - from)
}

pub fn on_end_client_tick(host: &mut dyn ClientHost) {
    let Some(player) = Player::get(&*host) else { return };
    if host.is_paused() {
        return;
    }

    let config = ClientConfig::get();
    let mut state = STATE.lock().unwrap();
    // update display ticks
    let always_displayed = config.is_always_displayed();
    if !always_displayed {
        let display_time = config.display_time;
        let max_ticks_since_last_ridden = 0.max(display_time - 1);
        if DisplayAction::is_active(&player, host, state.ticks_since_last_ridden < max_ticks_since_last_ridden) {
            state.remaining_display_ticks = display_time;
        } else if state.remaining_display_ticks > 0 {
            state.remaining_display_ticks -= 1;
        }

        // don't show paper doll in sneaking position after unmounting a vehicle / mount
        if player.is_passenger(&*host) {
            state.ticks_since_last_ridden = 0;
        } else if state.ticks_since_last_ridden < max_ticks_since_last_ridden {
            state.ticks_since_last_ridden += 1;
        }
    }

    // reset rotation when no longer shown
    if state.remaining_display_ticks > 0 || always_displayed {
        tick_y_rot_offset(&mut state, &config, &player);
    } else {
        state.y_rot_offset = 0.0;
        state.y_rot_offset_o = 0.0;
    }
}

fn tick_y_rot_offset(state: &mut State, config: &ClientConfig, player: &Player) {
    state.y_rot_offset_o = state.y_rot_offset;
    // Apply rotation change from original entity.
    let max_rotation_yaw = config.head_movement.max_rotation_yaw as f32;
    state.y_rot_offset = clamp(
        state.y_rot_offset + (player.y_head_rot() - player.y_head_rot_o()) * 0.5,
        -max_rotation_yaw,
        max_rotation_yaw,
    );

    // Rotate back to origin; never overshoot zero.
    if state.y_rot_offset != 0.0 {
        let next_y_rot_offset = state.y_rot_offset - (state.y_rot_offset / SPIN_BACK_SPEED);
        if state.y_rot_offset < 0.0 {
            state.y_rot_offset = 0.0f32.min(next_y_rot_offset);
        } else if state.y_rot_offset > 0.0 {
            state.y_rot_offset = 0.0f32.max(next_y_rot_offset);
        }
    }
}

/// `extractPaperDoll(guiGraphics, deltaTracker)`; `partial_tick` is
/// `deltaTracker.getGameTimeDeltaPartialTick(false)`. (`Profiler.get().push/pop("paperDoll")`: Horizon's
/// HUD layers have no profiler section to push.)
pub fn extract_paper_doll(draw: &mut dyn DrawContext, host: &dyn ClientHost, partial_tick: f32) {
    let Some(player) = Player::get(host) else { return };
    if host.hud_mode() == HudMode::AllVisible && !player.is_invisible() && !player.is_spectator(host) {
        let config = ClientConfig::get();
        if host.camera_type() == CameraType::FirstPerson || !config.first_person_only {
            let remaining_display_ticks = STATE.lock().unwrap().remaining_display_ticks;
            if remaining_display_ticks > 0 || config.is_always_displayed() {
                let scale = config.scale * 5;
                let size = scale * 7 / 2;
                let [gui_width, gui_height] = draw.size();
                let positioner =
                    config.anchor_point.create_positioner(gui_width as i32, gui_height as i32, size, size);
                let rectangle = positioner.get_rectangle(config.offset_x, config.offset_y);
                paper_doll_renderer::extract_entity_in_inventory(
                    draw,
                    host,
                    rectangle.left(),
                    rectangle.top(),
                    rectangle.right(),
                    rectangle.bottom(),
                    scale,
                    0.0,
                    &player,
                    partial_tick,
                );
            }
        }
    }
}

pub fn get_default_rotation_degrees() -> f32 {
    let config = ClientConfig::get();
    let is_right = config.anchor_point.is_right();
    let default_rotation_degrees = config.head_movement.default_rotation as f32;
    if is_right { default_rotation_degrees } else { -default_rotation_degrees }
}

pub fn get_entity_x_rot(state: &LivingEntityRenderState) -> f32 {
    let config = ClientConfig::get();
    if !config.head_movement.rotation_axis.pitch() || state.pose == "fall_flying" {
        7.5
    } else {
        let max_rotation_pitch = config.head_movement.max_rotation_pitch as f32;
        // `Math.clamp(float, float, float)`
        state.x_rot.clamp(-max_rotation_pitch, max_rotation_pitch)
    }
}

pub fn get_entity_y_rot(partial_tick: f32) -> f32 {
    // The head rotation is used for doll rotation as it updates a lot more precisely than the body rotation.
    if ClientConfig::get().head_movement.rotation_axis.yaw() {
        let state = STATE.lock().unwrap();
        rot_lerp(partial_tick, state.y_rot_offset_o, state.y_rot_offset)
    } else {
        0.0
    }
}
