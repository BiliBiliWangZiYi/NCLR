// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of
// the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// PaperDollRenderer.java

use std::sync::Mutex;

use mod_api::{ClientHost, DrawContext, GuiEntity, GuiEntityLook, GuiEntityView};

use crate::client::handler::paper_doll_handler;
use crate::config::client_config::ClientConfig;
use crate::horizon::local_player::Player;

/// `MODEL_ALPHA_KEY`: the `RenderStateExtraData` the state being drawn carries for
/// `SubmitNodeCollectionMixin`; `None` is `OptionalInt.empty()`.
pub static MODEL_ALPHA_KEY: Mutex<Option<i32>> = Mutex::new(None);

/// The angles `extractEntityInInventory` sets on the render state and gives `guiGraphics.entity`,
/// in force while that one entity is drawn. The `extract_entity_in_inventory` mixin
/// (`src/mixins/extract_entity_in_inventory.rs`) hands them to Horizon's `turn`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extracting {
    /// `state.bodyRot`.
    pub body_rot: f32,
    /// `state.yRot`: the head's yaw relative to the body.
    pub y_rot: f32,
    /// `state.xRot`: the head's pitch.
    pub x_rot: f32,
    /// `overrideCameraAngle`'s x rotation, degrees.
    pub camera_x_rot: f32,
}

static EXTRACTING: Mutex<Option<Extracting>> = Mutex::new(None);

/// What the `extract_entity_in_inventory` mixin reads.
pub fn extracting() -> Option<Extracting> {
    *EXTRACTING.lock().unwrap()
}

/// The parts of `LivingEntityRenderState` Paper Doll reads or sets.
pub struct LivingEntityRenderState {
    /// `state.xRot`: `entity.getXRot(partialTick)`.
    pub x_rot: f32,
    /// `state.pose`, as `Pose` names it.
    pub pose: &'static str,
    /// `RenderStateExtraData.set(state, MODEL_ALPHA_KEY, ...)`.
    pub model_alpha: Option<i32>,
}

/// `Mth.lerp(float, float, float)`.
fn lerp(delta: f32, start: f32, end: f32) -> f32 {
    start + delta * (end - start)
}

/// `ARGB.as8BitChannel(float)`.
fn as_8_bit_channel(value: f32) -> i32 {
    (value * 255.0).floor() as i32
}

/// `extractEntityInInventory(guiGraphics, x1, y1, x2, y2, scale, yOffset, livingEntity, partialTick)`
/// (see `InventoryScreen.extractEntityInInventoryFollowsMouse`).
#[allow(clippy::too_many_arguments)]
pub fn extract_entity_in_inventory(
    draw: &mut dyn DrawContext,
    host: &dyn ClientHost,
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
    scale: i32,
    y_offset: f32,
    living_entity: &Player,
    partial_tick: f32,
) {
    // `rotation = new Quaternionf().rotateZ(Mth.PI).mul(overrideCameraAngle)`: Horizon's
    // `emit_gui_geometry` applies `Rz(pi) * Rx(camera pitch)` itself, with the camera pitch `turn` gives.
    let override_camera_angle = 15.0;
    let state = extract_custom_render_state(host, living_entity, partial_tick);
    let body_rot = 180.0 + paper_doll_handler::get_default_rotation_degrees();
    let x_rot = paper_doll_handler::get_entity_x_rot(&state);
    let y_rot = paper_doll_handler::get_entity_y_rot(partial_tick);
    // `boundingBoxWidth/Height /= scale; scale = 1`: Horizon's `pose` draws the GUI entity at scale 1
    // (`model_scale = 0`); `vector3f = (0, boundingBoxHeight / 2 + yOffset, 0)` is the view's `offset_y`
    // added to half the entity's height in `emit_gui_geometry`.
    *EXTRACTING.lock().unwrap() =
        Some(Extracting { body_rot, y_rot, x_rot, camera_x_rot: override_camera_angle });
    *MODEL_ALPHA_KEY.lock().unwrap() = state.model_alpha;
    let view = GuiEntityView::new(
        [x1 as f32, y1 as f32, x2 as f32, y2 as f32],
        scale as f32,
        y_offset,
        GuiEntityLook::Turned { yaw: body_rot - 180.0, pitch: x_rot },
    );
    let _ = draw.entity(&GuiEntity::existing(living_entity.player.entity()), view);
    *EXTRACTING.lock().unwrap() = None;
    *MODEL_ALPHA_KEY.lock().unwrap() = None;
}

fn extract_custom_render_state(host: &dyn ClientHost, living_entity: &Player, partial_tick: f32) -> LivingEntityRenderState {
    let mut state = extract_render_state(host, living_entity, partial_tick);
    // `state.lightCoords = LightCoordsUtil.FULL_BRIGHT`: Horizon draws every GUI entity full bright.
    let alpha = ClientConfig::get().model_transparency;
    if alpha < 1.0 {
        state.model_alpha = Some(as_8_bit_channel(alpha as f32));
    }

    state
}

/// `extractRenderState(livingEntity, partialTick)` (see `InventoryScreen.extractRenderState`).
/// `state.shadowPieces.clear()` and `state.outlineColor = 0`: Horizon's GUI entity draws no shadow and
/// no outline.
fn extract_render_state(host: &dyn ClientHost, living_entity: &Player, partial_tick: f32) -> LivingEntityRenderState {
    let entity = living_entity.player.entity();
    let x_rot = entity.rotation(host).map_or(0.0, |rotation| rotation[1]);
    let x_rot_o = entity.previous_rotation(host).map_or(x_rot, |rotation| rotation[1]);
    LivingEntityRenderState {
        x_rot: lerp(partial_tick, x_rot_o, x_rot),
        pose: entity.pose(host).unwrap_or(if host.local_is_fall_flying() { "fall_flying" } else { "standing" }),
        model_alpha: None,
    }
}
